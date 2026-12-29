//! The two bundles have separate privacy grants but share global shortcuts.
use std::{
    fs::{self, File, TryLockError},
    io::{self, ErrorKind},
    os::unix::{
        fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
        net::UnixStream,
    },
    path::Path,
    time::Duration,
};

fn claim(path: &Path) -> io::Result<Option<File>> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

// tauri-plugin-single-instance 2.x invokes our panel callback on EOF.
// This also detects already running builds that predate the shared lock.
// Never forward arguments or the working directory to another bundle.
fn wake(path: &Path, uid: u32) -> io::Result<bool> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if !meta.file_type().is_socket() || meta.uid() != uid {
        return Ok(false);
    }
    match UnixStream::connect(path) {
        Ok(_) => Ok(true),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => {
            Ok(false)
        }
        Err(e) => Err(e),
    }
}
pub fn acquire_instance() -> io::Result<Option<File>> {
    let home = std::env::home_dir().ok_or_else(|| io::Error::other("找不到用户目录"))?;
    let uid = fs::metadata(&home)?.uid();
    let dir = home.join("Library/Application Support/io.eveopreview.rs");
    fs::create_dir_all(&dir)?;
    let guard = claim(&dir.join("instance.lock"))?;
    // A concurrent first launch can still be initializing its Tauri socket.
    for attempt in 0..=20 {
        for path in [
            "/tmp/io_eveopreview_rs_si.sock",
            "/tmp/io_eveopreview_check_si.sock",
        ] {
            if wake(Path::new(path), uid)? {
                return Ok(None);
            }
        }
        if guard.is_some() || attempt == 20 {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(guard)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    #[test]
    fn exclusive_until_owner_exits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("instance.lock");
        let guard = claim(&path).unwrap().unwrap();
        assert!(claim(&path).unwrap().is_none());
        drop(guard);
        assert!(claim(&path).unwrap().is_some());
    }
    #[test]
    fn notify_live_socket_only() {
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let path = dir.path().join("instance.sock");
        let uid = fs::metadata(dir.path()).unwrap().uid();
        assert!(!wake(&path, uid).unwrap());
        let listener = UnixListener::bind(&path).unwrap();
        assert!(!wake(&path, uid.wrapping_add(1)).unwrap());
        assert!(wake(&path, uid).unwrap());
        drop(listener);
        assert!(!wake(&path, uid).unwrap());
    }
}
