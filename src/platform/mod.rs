#[cfg(target_os = "macos")]
mod instance;
#[cfg(target_os = "macos")]
#[path = "mac/interaction.rs"]
pub mod interaction;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
use crate::pipeline::Slot;
#[cfg(target_os = "macos")]
pub use instance::acquire_instance;
#[cfg(target_os = "macos")]
pub use macos::*;
use serde::Serialize;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{
    Desktop, Job, Thumbnail, follow_label, host_id, observe_dashboard_resize, set_label,
};
#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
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
#[cfg(windows)]
pub trait WindowCapturer {
    fn start(source: &Source, slot: Slot, fps: u32) -> Result<Self, String>
    where
        Self: Sized;
    fn finished(&self) -> bool;
}
pub trait OverlayRenderer {
    fn attach(
        host: isize,
        source: &Source,
        #[cfg(target_os = "macos")] preview_size: Option<[i32; 2]>,
        #[cfg(target_os = "macos")] fps: u32,
    ) -> Result<Self, String>
    where
        Self: Sized;
    fn update(&self, w: i32, h: i32, inset: i32, crop: Option<[i32; 4]>) -> bool;
}

#[cfg(all(windows, feature = "simulator"))]
pub use windows::{OPEN, STARTS};
