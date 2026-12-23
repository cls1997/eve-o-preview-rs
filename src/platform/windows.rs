use super::*;
use crate::pipeline::Frame;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use windows_capture::{
    capture::{CaptureControl, Context, GraphicsCaptureApiHandler},
    frame::Frame as RawFrame,
    graphics_capture_api::InternalCaptureControl,
    settings::*,
    window::Window,
};
use windows_sys::Win32::{
    Foundation::*, Graphics::Dwm::*, System::Threading::*, UI::WindowsAndMessaging::*,
};
mod dashboard;
pub use dashboard::observe_dashboard_resize;

pub fn host_id(window: &tauri::WebviewWindow) -> isize {
    window.hwnd().map_or(0, |h| h.0 as isize)
}
#[cfg(feature = "simulator")]
pub static OPEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(feature = "simulator")]
pub static STARTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub struct Desktop(Option<CaptureControl<Handler, String>>);
fn inspect(h: HWND) -> Option<Source> {
    // SAFETY: Win32 validates the borrowed HWND. Buffers and process output live through each call.
    unsafe {
        if IsWindowVisible(h) == 0 || !GetWindow(h, GW_OWNER).is_null() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == std::process::id() {
            return None;
        }
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return None;
        }
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let mut created = FILETIME::default();
        let mut end = created;
        let mut kernel = created;
        let mut user = created;
        let ok = QueryFullProcessImageNameW(proc, 0, path.as_mut_ptr(), &mut len) != 0
            && GetProcessTimes(proc, &mut created, &mut end, &mut kernel, &mut user) != 0;
        CloseHandle(proc);
        if !ok {
            return None;
        }
        let exe = String::from_utf16_lossy(&path[..len as usize]);
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(h, buf.as_mut_ptr(), 512);
        let title = String::from_utf16_lossy(&buf[..n as usize]);
        let mock = cfg!(feature = "simulator")
            && title.starts_with("EVE - Sim ")
            && std::env::var("EVE_SIM_PID").ok().as_deref() == Some(&pid.to_string());
        if cfg!(feature = "simulator") && std::env::var_os("EVE_SIM_PID").is_some() && !mock {
            return None;
        }
        if !mock && !exe.rsplit('\\').next()?.eq_ignore_ascii_case("exefile.exe") {
            return None;
        }
        let mut r = RECT::default();
        if GetClientRect(h, &mut r) == 0 || r.right <= 0 || r.bottom <= 0 {
            return None;
        }
        Some(Source {
            id: format!(
                "{pid}-{}-{}-{}",
                created.dwHighDateTime, created.dwLowDateTime, h as usize
            ),
            title,
            width: r.right as u32,
            height: r.bottom as u32,
            minimized: IsIconic(h) != 0,
            handle: h as isize,
        })
    }
}
unsafe extern "system" fn visit(h: HWND, param: LPARAM) -> i32 {
    if let Some(s) = inspect(h) {
        // SAFETY: EnumWindows calls synchronously with a unique pointer to the caller's Vec.
        unsafe { (*(param as *mut Vec<Source>)).push(s) };
    }
    1
}
impl WindowEnumerator for Desktop {
    fn list() -> Vec<Source> {
        let mut sources: Vec<Source> = Vec::new();
        // SAFETY: synchronous enumeration does not retain the vector pointer.
        unsafe {
            EnumWindows(Some(visit), &mut sources as *mut Vec<Source> as isize);
        }
        sources.sort_by(|a, b| a.id.cmp(&b.id));
        sources
    }
    fn foreground() -> (isize, bool) {
        // SAFETY: PID buffer outlives the call, HWND is borrowed.
        unsafe {
            let h = GetForegroundWindow();
            let mut p = 0;
            GetWindowThreadProcessId(h, &mut p);
            (h as isize, p == std::process::id())
        }
    }
}
impl WindowSwitcher for Desktop {
    fn activate(s: &Source) -> Result<(), String> {
        let h = s.handle as HWND;
        if !inspect(h).is_some_and(|v| v.id == s.id && v.title == s.title) {
            return Err("目标窗口已改变".into());
        }
        // SAFETY: revalidated top-level HWND, never inject input or touch other clients.
        unsafe {
            if IsIconic(h) != 0 {
                ShowWindowAsync(h, SW_RESTORE);
            }
            if SetForegroundWindow(h) == 0 && GetForegroundWindow() != h {
                return Err("Windows 拒绝前台激活，请从浮窗或已注册快捷键切换".into());
            }
        }
        for _ in 0..50 {
            if Self::foreground().0 == s.handle {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(20))
        }
        Err("Windows 未允许切到目标窗口".into())
    }
}
struct Handler {
    slot: Slot,
    next: Instant,
    interval: Duration,
}
impl GraphicsCaptureApiHandler for Handler {
    type Flags = (Slot, u32);
    type Error = String;
    fn new(ctx: Context<Self::Flags>) -> Result<Self, String> {
        Ok(Self {
            slot: ctx.flags.0,
            next: Instant::now(),
            interval: Duration::from_millis(1000 / ctx.flags.1 as u64),
        })
    }
    fn on_frame_arrived(
        &mut self,
        frame: &mut RawFrame,
        _: InternalCaptureControl,
    ) -> Result<(), String> {
        let now = Instant::now();
        if now < self.next {
            return Ok(());
        }
        // Keep the cadence independent of source jitter. After a stall skip missed periods.
        self.next += self.interval;
        if self.next <= now {
            self.next = now + self.interval;
        }
        let mut b = frame.buffer().map_err(|e| e.to_string())?;
        let f = Frame {
            seq: crate::pipeline::serial(),
            width: b.width(),
            height: b.height(),
            stride: b.row_pitch() as usize,
            at: now,
            rgba: Arc::from(&*b.as_raw_buffer()),
        };
        if let Some(mut slot) = self.slot.try_write() {
            *slot = Some(f);
        }
        Ok(())
    }
}
impl WindowCapturer for Desktop {
    fn start(s: &Source, slot: Slot, fps: u32) -> Result<Self, String> {
        let window = Window::from_raw_hwnd(s.handle as *mut _);
        let settings = Settings::new(
            window,
            CursorCaptureSettings::Default,
            DrawBorderSettings::Default,
            SecondaryWindowSettings::Default,
            MinimumUpdateIntervalSettings::Default,
            DirtyRegionSettings::Default,
            ColorFormat::Rgba8,
            (slot, fps),
        );
        Handler::start_free_threaded(settings)
            .map(|v| {
                #[cfg(feature = "simulator")]
                {
                    OPEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    STARTS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
                Self(Some(v))
            })
            .map_err(|e| format!("{e:?}"))
    }
    fn finished(&self) -> bool {
        self.0.as_ref().is_none_or(|v| v.is_finished())
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        if let Some(c) = self.0.take() {
            let stopped = c.stop();
            if let Err(e) = stopped {
                tracing::error!("WGC stop: {e:?}");
            } else {
                #[cfg(feature = "simulator")]
                OPEN.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }
}
pub struct Thumbnail(isize);
impl OverlayRenderer for Thumbnail {
    fn attach(host: isize, s: &Source) -> Result<Self, String> {
        let mut thumb = 0;
        // SAFETY: output is initialized on success and exclusively owned by Thumbnail.
        if unsafe { DwmRegisterThumbnail(host as HWND, s.handle as HWND, &mut thumb) } < 0 {
            return Err("DWM 注册失败".into());
        }
        Ok(Self(thumb))
    }
    fn update(&self, w: i32, h: i32, i: i32, crop: Option<[i32; 4]>) -> bool {
        let [left, top, right, bottom] = crop.unwrap_or_default();
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION
                | DWM_TNP_VISIBLE
                | DWM_TNP_SOURCECLIENTAREAONLY
                | if crop.is_some() {
                    DWM_TNP_RECTSOURCE
                } else {
                    0
                },
            rcSource: RECT {
                left,
                top,
                right,
                bottom,
            },
            rcDestination: RECT {
                left: i,
                top: i,
                right: w - i,
                bottom: h - i,
            },
            fVisible: 1,
            fSourceClientAreaOnly: 1,
            ..Default::default()
        };
        // SAFETY: thumbnail remains registered throughout this borrowed call.
        unsafe { DwmUpdateThumbnailProperties(self.0, &props) >= 0 }
    }
}
impl Drop for Thumbnail {
    fn drop(&mut self) {
        // SAFETY: releases the single owned registration.
        unsafe {
            DwmUnregisterThumbnail(self.0);
        }
    }
}

mod nameplate {
    use super::*;
    use windows_sys::{
        Win32::{Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW},
        core::w,
    };
    const CLASS: *const u16 = w!("EvePreviewNameplate");
    unsafe extern "system" fn paint(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        // SAFETY: the class belongs to this process. Paint resources and the selected
        // font are scoped to WM_PAINT, and no pointers escape this callback.
        unsafe {
            if msg != WM_PAINT {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect);
            FillRect(dc, &rect, GetStockObject(BLACK_BRUSH));
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, 0xffffff);
            let mut text = [0u16; 256];
            let n = GetWindowTextW(hwnd, text.as_mut_ptr(), 256);
            let font = CreateFontW(
                -(rect.bottom * 2 / 3),
                0,
                0,
                0,
                500,
                0,
                0,
                0,
                1,
                0,
                0,
                4,
                0,
                w!("Segoe UI"),
            );
            let old = SelectObject(dc, font);
            DrawTextW(
                dc,
                text.as_ptr(),
                n,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(dc, old);
            DeleteObject(font);
            EndPaint(hwnd, &ps);
            0
        }
    }

    // Called only on the UI thread. The owner destroys its popup automatically.
    fn update(owner: HWND, name: Option<&str>, dpi: f64, edge: i32) -> bool {
        // SAFETY: this private property stores only our owned HWND. All UTF-16
        // buffers live through the synchronous calls. No window receives focus.
        unsafe {
            let old = RemovePropW(owner, CLASS);
            if !old.is_null() {
                DestroyWindow(old);
            }
            let Some(name) = name else { return true };
            let mut r = RECT::default();
            if GetWindowRect(owner, &mut r) == 0 {
                return false;
            }
            let instance = GetModuleHandleW(std::ptr::null());
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(paint),
                hInstance: instance,
                lpszClassName: CLASS,
                ..Default::default()
            });
            let text: Vec<_> = name.encode_utf16().chain([0]).collect();
            let width = ((name
                .chars()
                .map(|c| if c.is_ascii() { 9 } else { 14 })
                .sum::<i32>()
                + 12) as f64
                * dpi)
                .round() as i32;
            let height = ((21. * dpi).round() as i32).min(r.bottom - r.top - 2 * edge);
            let width = width.min(r.right - r.left - 2 * edge);
            if width <= 0 || height <= 0 {
                return false;
            }
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS,
                text.as_ptr(),
                WS_POPUP,
                r.left + edge,
                r.bottom - height - edge,
                width,
                height,
                owner,
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return false;
            }
            if SetLayeredWindowAttributes(hwnd, 0, 215, LWA_ALPHA) == 0
                || SetPropW(owner, CLASS, hwnd) == 0
            {
                DestroyWindow(hwnd);
                return false;
            }
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            true
        }
    }

    pub fn follow(owner: isize, edge: i32) {
        // SAFETY: owner and its popup are accessed on the same UI thread.
        unsafe {
            let hwnd = GetPropW(owner as HWND, CLASS);
            let mut r = RECT::default();
            let mut label = RECT::default();
            if !hwnd.is_null()
                && GetWindowRect(owner as HWND, &mut r) != 0
                && GetWindowRect(hwnd, &mut label) != 0
            {
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    r.left + edge,
                    r.bottom - edge - (label.bottom - label.top),
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }
    }
    #[test]
    fn native_caption_lifecycle() {
        // SAFETY: this test owns the off-screen window and its popup on this thread.
        unsafe {
            let owner = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("test"),
                WS_POPUP,
                -10000,
                -10000,
                320,
                240,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            assert!(!owner.is_null());
            ShowWindow(owner, SW_SHOWNOACTIVATE);
            for name in ["Pilot A", "测试 & B"] {
                assert!(update(owner, Some(name), 1., 4));
                let label = GetPropW(owner, CLASS);
                assert_eq!(GetWindow(label, GW_OWNER), owner);
                assert_ne!(IsWindowVisible(label), 0);
                let mut text = [0u16; 64];
                let len = GetWindowTextW(label, text.as_mut_ptr(), 64);
                assert_eq!(String::from_utf16_lossy(&text[..len as usize]), name);
                let mask = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
                assert_eq!((GetWindowLongW(label, GWL_EXSTYLE) as u32) & mask, mask);
                UpdateWindow(label);
                SetWindowPos(
                    owner,
                    std::ptr::null_mut(),
                    -9000,
                    -9000,
                    0,
                    0,
                    SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                follow(owner as isize, 4);
                let mut r = RECT::default();
                GetWindowRect(label, &mut r);
                assert_eq!([r.left, r.bottom], [-8996, -8764]);
            }
            let label = GetPropW(owner, CLASS);
            assert!(update(owner, None, 1., 4));
            assert_eq!(IsWindow(label), 0);
            assert!(update(owner, Some("pilot"), 1., 4));
            let label = GetPropW(owner, CLASS);
            DestroyWindow(owner);
            assert_eq!(IsWindow(label), 0);
        }
    }
    pub fn set(
        window: &tauri::WebviewWindow,
        name: Option<String>,
        dpi: f64,
        edge: i32,
    ) -> Result<(), String> {
        let win = window.clone();
        window
            .run_on_main_thread(move || {
                let owner = host_id(&win);
                if owner != 0 && !update(owner as HWND, name.as_deref(), dpi, edge) {
                    tracing::warn!("无法更新角色名称标签");
                }
            })
            .map_err(|e| e.to_string())
    }
}
pub use nameplate::{follow as follow_label, set as set_label};

pub struct Job(isize);
impl Job {
    pub fn attach(child: &tokio::process::Child) -> Result<Self, String> {
        use windows_sys::Win32::System::JobObjects::*;
        // SAFETY: own the newly created handle, use the live child handle only during assignment.
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let job = Self(handle as isize);
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&info) as u32,
            ) == 0
                || AssignProcessToJobObject(handle, child.raw_handle().ok_or("进程已退出")?) == 0
            {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(job)
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: unique owner of the non-null job handle.
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0 as _);
        }
    }
}
