//! 所有 AppKit 对象由原生层在主线程管理。Rust 仅持有订阅编号。
use super::*;
#[path = "mac/panel.rs"]
mod panel;
use crate::pipeline::serial;
pub use panel::{NativePanel, PanelEvent, panel_events};
use std::{
    collections::HashMap,
    ffi::{CStr, CString, c_char},
    time::Instant,
};

unsafe extern "C" {
    fn eve_list() -> *mut c_char;
    fn eve_status() -> *mut c_char;
    fn eve_free(ptr: *mut c_char);
    fn eve_front() -> isize;
    fn eve_focus(id: isize, title: *const c_char, timings: *mut u32) -> i32;
    #[cfg(feature = "mac-acceptance")]
    fn eve_draw_progress(id: isize, count: *mut u64) -> f64;
    fn eve_permissions() -> u32;
    fn eve_request(screen: bool);
    fn eve_shutdown();
    fn eve_subscribe(
        id: isize,
        host: isize,
        width: u32,
        height: u32,
        fps: u32,
        w: i32,
        h: i32,
    ) -> u64;
    fn eve_limit(token: u64, fps: u32);

    #[cfg(feature = "mac-acceptance")]
    fn eve_preview_token(id: isize) -> u64;
    fn eve_remove(token: u64);
    fn eve_crop(token: u64, edge: i32, rect: *const i32, w: i32, h: i32) -> bool;
    #[cfg(feature = "mac-acceptance")]
    fn eve_test_depth(depth: u32);
    #[cfg(feature = "mac-acceptance")]
    fn eve_probe(id: isize, output: *mut u32);
    fn eve_label(host: isize, name: *const c_char, edge: f64);
    fn eve_pixels(token: u64, out: *mut u8, len: usize) -> i32;
}
fn json<T: serde::de::DeserializeOwned + Default>(get: unsafe extern "C" fn() -> *mut c_char) -> T {
    // SAFETY: native queries return either null or an owned strdup buffer.
    unsafe {
        let ptr = get();
        if ptr.is_null() {
            return T::default();
        }
        let value = serde_json::from_slice(CStr::from_ptr(ptr).to_bytes());
        eve_free(ptr);
        value.unwrap_or_else(|e| {
            tracing::error!(%e);
            T::default()
        })
    }
}
pub fn status() -> (HashMap<String, String>, String) {
    json(eve_status)
}
pub fn permissions() -> u32 {
    // SAFETY: reads system authorization only.
    unsafe { eve_permissions() }
}
pub fn shutdown() {
    // SAFETY: called by Tauri on exit on the main thread.
    unsafe { eve_shutdown() }
}
pub fn request(screen: bool) {
    // SAFETY: system prompts are dispatched to the main thread.
    unsafe { eve_request(screen) }
}
pub struct Desktop;
// EVE also creates hidden 500 × 500 helper windows. Filter within each
// process so that a game in another Space remains eligible.
fn retain_game_sources(list: &mut Vec<Source>) {
    let mut best = HashMap::new();
    let rank = |s: &Source| {
        (
            crate::clients::role(&s.title).is_some(),
            u64::from(s.width) * u64::from(s.height),
        )
    };
    for source in list.iter() {
        let score = rank(source);
        let old = best.entry(source.handle >> 32).or_insert(score);
        *old = (*old).max(score);
    }
    list.retain(|s| {
        let score = rank(s);
        score.0
            || (best[&(s.handle >> 32)] == score
                && !(s.width == s.height && matches!(s.width, 500 | 1000)))
    });
}
#[test]
fn ignore_game_helpers_without_losing_other_spaces() {
    let source = |pid: isize, title: &str, w, h| Source {
        handle: (pid << 32) + w as isize,
        id: String::new(),
        title: title.into(),
        width: w,
        height: h,
        minimized: false,
    };
    let mut list = vec![
        source(1, "", 500, 500),
        source(1, "EVE - A", 2560, 1410),
        source(2, "EVE - B", 2560, 1410),
        source(2, "EVE - C", 1024, 768),
        source(3, "EVE", 1280, 720),
        source(4, "", 500, 500),
    ];
    retain_game_sources(&mut list);
    assert_eq!(
        list.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(),
        ["EVE - A", "EVE - B", "EVE - C", "EVE"]
    );
}
impl WindowEnumerator for Desktop {
    fn list() -> Vec<Source> {
        let mut list: Vec<Source> = json(eve_list);
        for s in &mut list {
            s.handle = s.id.parse().unwrap_or_default();
        }
        list.retain(|s| s.handle > 0 && s.width > 0 && s.height > 0);
        retain_game_sources(&mut list);
        list.sort_by_key(|s| s.handle);
        list
    }
    fn foreground() -> (isize, bool) {
        // SAFETY: no pointers cross this query.
        let id = unsafe { eve_front() };
        (id, id == -1)
    }
}
impl WindowSwitcher for Desktop {
    fn activate(s: &Source) -> Result<(), String> {
        Self::activate_timed(s, &mut [0; 4])
    }
}
impl Desktop {
    #[cfg(feature = "mac-acceptance")]
    pub fn preview_token(s: &Source) -> u64 {
        // SAFETY: this query only returns the numeric preview subscription.
        unsafe { eve_preview_token(s.handle) }
    }
    #[cfg(feature = "mac-acceptance")]
    pub fn test_depth(depth: u32) {
        // SAFETY: native code restricts queue changes to new streams.
        unsafe { eve_test_depth(depth) }
    }
    #[cfg(feature = "mac-acceptance")]
    pub fn probe(s: &Source) -> [u32; 5] {
        let mut out = [0; 5];
        // SAFETY: the native query writes five integers synchronously.
        unsafe { eve_probe(s.handle, out.as_mut_ptr()) }
        out
    }
    #[cfg(feature = "mac-acceptance")]
    pub fn draw_progress(s: &Source) -> (f64, u64) {
        let mut count = 0;
        // SAFETY: the native query writes synchronously to one live u64.
        let age = unsafe { eve_draw_progress(s.handle, &mut count) };
        (age, count)
    }
    pub fn activate_timed(s: &Source, timings: &mut [u32; 4]) -> Result<(), String> {
        static SWITCH: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
        let _guard = SWITCH.try_lock().ok_or("正在切换窗口")?;
        let title = CString::new(s.title.as_str()).map_err(|_| "无效标题")?;
        let started = Instant::now();
        // SAFETY: the title and four output slots stay alive for this synchronous call.
        timings.fill(0);
        let result = unsafe { eve_focus(s.handle, title.as_ptr(), timings.as_mut_ptr()) };
        tracing::info!(
            elapsed_ms = started.elapsed().as_millis(),
            result,
            "Mac 切窗"
        );
        match result {
            1 => Ok(()),
            -1 => Err("请在系统设置中允许辅助功能".into()),
            -2 => Err("无法确认目标窗口获得焦点".into()),
            -3 => Err("目标 EVE 进程已变化".into()),
            -4 => Err("无法唯一匹配辅助功能窗口".into()),
            -5 => Err("无法恢复最小化的窗口".into()),
            -6 => Err("无法指定该进程的主窗口".into()),
            code if code < -1000 => Err(format!("辅助功能设置前台失败（AX {code}）")),
            _ => Err("目标窗口或标题已变化".into()),
        }
    }
}
pub fn host_id(w: &NativePanel) -> isize {
    w.id
}
pub fn set_label(
    w: &NativePanel,
    name: Option<String>,
    scale: f64,
    edge: i32,
) -> Result<(), String> {
    let name = CString::new(name.unwrap_or_default()).map_err(|_| "无效名称")?;
    // SAFETY: host is matched against live NSWindows, string is copied synchronously.
    unsafe { eve_label(host_id(w), name.as_ptr(), edge as f64 / scale) }
    Ok(())
}
struct Subscription(u64);
impl Subscription {
    fn new(
        s: &Source,
        host: isize,
        fps: u32,
        preview_size: Option<[i32; 2]>,
    ) -> Result<Self, String> {
        let [w, h] = preview_size.unwrap_or_default();
        // SAFETY: only numeric IDs, sizes and rate cross this boundary.
        let token = unsafe { eve_subscribe(s.handle, host, s.width, s.height, fps, w, h) };
        if token == 0 {
            Err("窗口已变化或无法创建 Metal 预览".into())
        } else {
            Ok(Self(token))
        }
    }
}
impl Drop for Subscription {
    fn drop(&mut self) {
        // SAFETY: unique owner of the subscription; late callbacks check their stream.
        unsafe { eve_remove(self.0) }
    }
}
pub struct Thumbnail {
    subscription: Subscription,
    fps: u32,
}
impl Thumbnail {
    pub fn limit(&mut self, fps: u32) {
        if self.fps != fps {
            // SAFETY: subscription remains owned by this renderer.
            unsafe { eve_limit(self.subscription.0, fps) }
            self.fps = fps;
        }
    }
}
impl OverlayRenderer for Thumbnail {
    fn attach(
        host: isize,
        s: &Source,
        preview_size: Option<[i32; 2]>,
        fps: u32,
    ) -> Result<Self, String> {
        if host == 0 {
            return Err("浮窗已关闭".into());
        }
        Ok(Self {
            subscription: Subscription::new(s, host, fps, preview_size)?,
            fps,
        })
    }
    fn update(&self, w: i32, h: i32, edge: i32, crop: Option<[i32; 4]>) -> bool {
        let Some(rect) = crop else { return false };
        // SAFETY: native code copies all four coordinates synchronously.
        unsafe { eve_crop(self.subscription.0, edge, rect.as_ptr(), w, h) }
    }
}
pub struct Snapshot {
    subscription: Subscription,
    width: u32,
    height: u32,
    buffer: Vec<u8>,
}
impl Snapshot {
    pub fn new(s: &Source, fps: u32) -> Result<Self, String> {
        let len = u64::from(s.width) * u64::from(s.height);
        if len > 64 * 1024 * 1024 {
            return Err("源图过大".into());
        }
        Ok(Self {
            subscription: Subscription::new(s, 0, fps, None)?,
            width: s.width,
            height: s.height,
            buffer: vec![0; 16 + len as usize * 4],
        })
    }
    pub fn packet(&mut self) -> Result<Option<Vec<u8>>, String> {
        // Reserve the protocol header in the same allocation as the native readback.
        // No intermediate Arc or row-by-row copy for an unscaled editor snapshot.
        let pixels = self.buffer.get_mut(16..).ok_or("快照已取出")?;
        // SAFETY: native copy checks the payload capacity and finishes synchronously.
        match unsafe { eve_pixels(self.subscription.0, pixels.as_mut_ptr(), pixels.len()) } {
            0 => Ok(None),
            1 => {
                let mut packet = std::mem::take(&mut self.buffer);
                crate::pipeline::packet_header(&mut packet, serial(), self.width, self.height, 0);
                Ok(Some(packet))
            }
            _ => Err("快照失败，窗口尺寸或捕获状态已变化".into()),
        }
    }
}
