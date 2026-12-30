use crate::overlays::View;
use std::sync::{OnceLock, mpsc};

type Action = extern "C" fn(isize, isize, i32, i32, i32, f64);
unsafe extern "C" {
    fn eve_panel_create(callback: Action) -> isize;
    fn eve_panel_frame(id: isize, rect: *const i32, scale: f64);
    fn eve_panel_style(id: isize, source: isize, flags: u32, rgb: u32, top: bool);
    fn eve_panel_visible(id: isize, show: bool);
    fn eve_panel_close(id: isize);
}
pub struct PanelEvent {
    pub id: isize,
    pub source: isize,
    pub op: &'static str,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
}
static EVENTS: OnceLock<mpsc::SyncSender<PanelEvent>> = OnceLock::new();
pub fn panel_events() -> mpsc::Receiver<PanelEvent> {
    let (tx, rx) = mpsc::sync_channel(64);
    let _ = EVENTS.set(tx);
    rx
}
extern "C" fn on_action(id: isize, source: isize, code: i32, x: i32, y: i32, scale: f64) {
    let op = match code {
        1 => "activate",
        2 => "move",
        3 => "resize",
        4 => "unlock",
        5 => "lock",
        6 => "inherit_lock",
        7 => "hide",
        8 => "reset",
        9 => "editor",
        10 => "blocked_drag",
        11 => "blocked_resize",
        _ => return,
    };
    if let Some(events) = EVENTS.get() {
        let _ = events.try_send(PanelEvent {
            id,
            source,
            op,
            x,
            y,
            scale,
        });
    }
}
pub struct NativePanel {
    pub(super) id: isize,
    style: Option<(isize, u32, u32, bool)>,
}
impl NativePanel {
    pub fn create() -> Result<Self, String> {
        // SAFETY: the static callback owns no app references. AppKit owns the panel.
        let id = unsafe { eve_panel_create(on_action) };
        if id == 0 {
            return Err("无法创建原生浮窗".into());
        }
        Ok(Self { id, style: None })
    }
    pub fn visible(&self, show: bool) {
        // SAFETY: AppKit resolves the opaque ID on the main queue.
        unsafe { eve_panel_visible(self.id, show) }
    }
    pub fn frame(&mut self, geometry: [i32; 5], scale: f64) {
        // SAFETY: the first four values are read synchronously.
        unsafe { eve_panel_frame(self.id, geometry.as_ptr(), scale) }
        self.style = None;
    }
    pub fn decorate(&mut self, source: isize, v: &View) {
        let flags = v.locked as u32
            | ((v.rect.is_some() as u32) << 1)
            | ((v.layout.locked as u32) << 2)
            | ((v.layout.unlocked as u32) << 3);
        let h = &v.settings.highlight;
        let rgb = if v.active && h.enabled {
            u32::from_str_radix(h.color.trim_start_matches('#'), 16).unwrap_or(0x22c55e)
        } else {
            0x202c37
        };
        let top = v.settings.preview.always_on_top;
        let style = (source, flags, rgb, top);
        if self.style != Some(style) {
            super::interaction::record(format_args!(
                "style source={source} active={} locked={} top={top}",
                v.active, v.locked
            ));
            // SAFETY: all inputs are scalar values, the ID is checked on the main queue.
            unsafe { eve_panel_style(self.id, source, flags, rgb, top) }
            self.style = Some(style);
        }
    }
}
impl Drop for NativePanel {
    fn drop(&mut self) {
        // SAFETY: the main queue detaches the callback before closing, also on shutdown.
        unsafe { eve_panel_close(self.id) }
    }
}
