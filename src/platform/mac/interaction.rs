use std::{
    io::Write,
    sync::{OnceLock, mpsc},
    time::Instant,
};
use tauri::Monitor;

unsafe extern "C" {
    fn eve_display_uuid(x: f64, y: f64, bytes: *mut u8) -> bool;
}

pub struct Display {
    pub monitor: Monitor,
    pub key: String,
}

pub fn display_key(m: &Monitor) -> String {
    let scale = m.scale_factor();
    let x = (m.position().x as f64 + m.size().width as f64 / 2.) / scale;
    let y = (m.position().y as f64 + m.size().height as f64 / 2.) / scale;
    let mut bytes = [0; 16];
    // SAFETY: CoreGraphics synchronously copies a 16-byte CFUUIDBytes on success.
    if unsafe { eve_display_uuid(x, y, bytes.as_mut_ptr()) } {
        format!("mac:{:032x}", u128::from_be_bytes(bytes))
    } else {
        m.name().cloned().unwrap_or_default()
    }
}

impl From<Monitor> for Display {
    fn from(monitor: Monitor) -> Self {
        Self {
            key: display_key(&monitor),
            monitor,
        }
    }
}

impl std::ops::Deref for Display {
    type Target = Monitor;
    fn deref(&self) -> &Monitor {
        &self.monitor
    }
}

pub fn resolve<'a>(screens: &'a [Display], saved: &str) -> Option<&'a Display> {
    screens
        .iter()
        .find(|s| s.key == saved)
        .or_else(|| {
            screens
                .iter()
                .find(|s| s.name().is_some_and(|n| n == saved))
        })
        .or_else(|| screens.first())
}

#[cfg(debug_assertions)]
pub fn check_displays(monitors: Vec<Monitor>) -> bool {
    use crate::storage::Layout;
    let mut screens: Vec<_> = monitors.into_iter().map(Display::from).collect();
    let original: Vec<_> = screens
        .iter()
        .map(|s| (s.key.clone(), *s.position()))
        .collect();
    screens.reverse();
    let ok = !screens.is_empty()
        && original.iter().all(|(key, position)| {
            let layout = Layout {
                monitor: key.clone(),
                ..Default::default()
            };
            let Some(saved) = toml::to_string(&layout)
                .ok()
                .and_then(|s| toml::from_str::<Layout>(&s).ok())
            else {
                return false;
            };
            key.starts_with("mac:")
                && resolve(&screens, &saved.monitor)
                    .is_some_and(|s| s.position() == position && s.key == *key)
        });
    let legacy = screens.first().is_some_and(|first| {
        resolve(
            &screens,
            first.name().map(String::as_str).unwrap_or_default(),
        )
        .is_some_and(|s| s.position() == first.position())
            && resolve(&screens, "mac:missing").is_some_and(|s| s.position() == first.position())
    });
    eprintln!(
        "displays={} reverse_roundtrip={ok} legacy_fallback={legacy}",
        screens.len()
    );
    ok && legacy
}

// Only enabled for a diagnostic launch. Never write from a hotkey or panel callback.
static TRACE: OnceLock<(Instant, mpsc::SyncSender<String>)> = OnceLock::new();
pub fn init(dir: &std::path::Path) -> std::io::Result<()> {
    if !cfg!(debug_assertions)
        || std::env::var_os("EVE_MAC_INTERACTION").as_deref() != Some("1".as_ref())
    {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    let mut file = std::fs::File::create(dir.join("interaction.log"))?;
    let (tx, rx) = mpsc::sync_channel::<String>(512);
    std::thread::Builder::new()
        .name("interaction-log".into())
        .spawn(move || {
            for line in rx {
                if writeln!(file, "{line}").is_err() {
                    break;
                }
            }
        })?;
    let _ = TRACE.set((Instant::now(), tx));
    record(format_args!("start"));
    Ok(())
}

pub fn record(message: std::fmt::Arguments<'_>) {
    if let Some((start, tx)) = TRACE.get() {
        let _ = tx.try_send(format!("ms={} {message}", start.elapsed().as_millis()));
    }
}
