use crate::pipeline::Slot;
use serde::Serialize;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{
    Desktop, Job, Thumbnail, follow_label, host_id, observe_dashboard_resize, set_label,
};
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Source {
    pub id: String,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub minimized: bool,
    #[serde(skip)]
    pub handle: isize,
}
pub trait WindowEnumerator {
    fn list() -> Vec<Source>;
    fn foreground() -> (isize, bool);
}
pub trait WindowSwitcher {
    fn activate(source: &Source) -> Result<(), String>;
}
pub trait WindowCapturer {
    fn start(source: &Source, slot: Slot, fps: u32) -> Result<Self, String>
    where
        Self: Sized;
    fn finished(&self) -> bool;
}
pub trait OverlayRenderer {
    fn attach(host: isize, source: &Source) -> Result<Self, String>
    where
        Self: Sized;
    fn update(&self, w: i32, h: i32, inset: i32, crop: Option<[i32; 4]>) -> bool;
}

#[cfg(all(windows, feature = "simulator"))]
pub use windows::{OPEN, STARTS};
