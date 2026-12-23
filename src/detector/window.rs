use crate::runtime::State;
use tauri::{
    AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
};
pub fn sync(app: &AppHandle, state: &State, monitors: &[Monitor]) -> tauri::Result<()> {
    let cfg = state.data.lock().config.dashboard.clone();
    if let Some(w) = app.get_webview_window("dashboard") {
        if !cfg.visible {
            w.destroy()?;
        } else if w.is_resizable()? == cfg.locked {
            w.set_resizable(!cfg.locked)?;
            w.set_skip_taskbar(true)?;
        }
        return Ok(());
    }
    if !cfg.visible {
        return Ok(());
    }
    let w = WebviewWindowBuilder::new(
        app,
        "dashboard",
        WebviewUrl::App("index.html?dashboard".into()),
    )
    .title("状态监控")
    .skip_taskbar(true)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .visible(false)
    .focused(false)
    .resizable(!cfg.locked)
    .min_inner_size(120., 36.)
    .inner_size(416., 110.)
    .build()?;
    let weak = std::sync::Arc::downgrade(state);
    crate::platform::observe_dashboard_resize(&w, move |width, height| {
        if let Some(state) = weak.upgrade() {
            let mut m = state.data.lock();
            if !m.config.dashboard.locked && width > 0 && height > 0 {
                m.config.dashboard.manual_resize(width, height);
                m.changed();
            }
        }
    })?;
    if let [x, y, ..] = cfg.geometry.as_slice()
        && monitors.iter().any(|m| {
            let a = m.work_area();
            *x >= a.position.x
                && *y >= a.position.y
                && x.saturating_add(100) < a.position.x + a.size.width as i32
                && y.saturating_add(30) < a.position.y + a.size.height as i32
        })
    {
        let size = if cfg.mode == crate::storage::Density::Compact {
            cfg.compact_size.as_slice()
        } else {
            &cfg.geometry[2..]
        };
        if !cfg.auto()
            && let [width, height] = size
            && *width >= 120
            && *height >= 36
        {
            w.set_size(PhysicalSize::new(*width as u32, *height as u32))?;
        }
        w.set_position(PhysicalPosition::new(*x, *y))?;
    }
    w.show()?;
    w.set_skip_taskbar(true)
}
