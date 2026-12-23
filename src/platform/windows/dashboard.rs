use std::{cell::RefCell, collections::HashMap};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{GetClientRect, WM_EXITSIZEMOVE, WM_NCDESTROY, WM_SIZING},
    },
};

struct Observer {
    sizing: bool,
    commit: Box<dyn Fn(i32, i32)>,
}
thread_local! {
    static OBSERVERS: RefCell<HashMap<isize,Observer>> = RefCell::new(HashMap::new());
}

// WM_SIZE also fires for automatic fits and DPI changes. Only WM_SIZING
// signals the user's interactive resize, committed once at the end.
unsafe extern "system" fn watch(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    let key = hwnd as isize;
    match msg {
        WM_SIZING => OBSERVERS.with_borrow_mut(|map| {
            if let Some(item) = map.get_mut(&key) {
                item.sizing = true;
            }
        }),
        WM_EXITSIZEMOVE => {
            let mut rect = RECT::default();
            // SAFETY: this is a live window on its owner thread. Output is local.
            let valid = unsafe { GetClientRect(hwnd, &mut rect) } != 0;
            OBSERVERS.with_borrow_mut(|map| {
                if let Some(item) = map.get_mut(&key)
                    && std::mem::take(&mut item.sizing)
                    && valid
                {
                    (item.commit)(rect.right, rect.bottom);
                }
            });
        }
        WM_NCDESTROY => {
            OBSERVERS.with_borrow_mut(|map| {
                map.remove(&key);
            });
            // SAFETY: same owner thread and subclass pair as registration.
            unsafe {
                RemoveWindowSubclass(hwnd, Some(watch), id);
            }
        }
        _ => {}
    }
    // SAFETY: forward the original message exactly once down the subclass chain.
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}
pub fn observe_dashboard_resize(
    window: &tauri::WebviewWindow,
    commit: impl Fn(i32, i32) + Send + 'static,
) -> tauri::Result<()> {
    let window_copy = window.clone();
    window.run_on_main_thread(move || {
        let key = super::host_id(&window_copy);
        // SAFETY: registered on the owning UI thread. No pointer to Rust data
        // escapes. The thread-local callback is dropped on WM_NCDESTROY.
        if key != 0 && unsafe { SetWindowSubclass(key as HWND, Some(watch), 1, 0) } != 0 {
            OBSERVERS.with_borrow_mut(|map| {
                map.insert(
                    key,
                    Observer {
                        sizing: false,
                        commit: Box::new(commit),
                    },
                );
            });
        } else {
            eprintln!("无法监听状态监控面板手动缩放");
        }
    })
}
