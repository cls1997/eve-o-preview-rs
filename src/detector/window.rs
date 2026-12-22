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
    .decorations(false)
    .always_on_top(true)
    .visible(false)
    .focused(false)
    .resizable(!cfg.locked)
    .min_inner_size(300., 110.)
    .inner_size(560., 240.)
    .build()?;
    if let [x, y, width, height] = cfg.geometry.as_slice()
        && *width >= 300
        && *height >= 110
        && monitors.iter().any(|m| {
            let a = m.work_area();
            *x >= a.position.x
                && *y >= a.position.y
                && x.saturating_add(160) < a.position.x + a.size.width as i32
                && y.saturating_add(40) < a.position.y + a.size.height as i32
        })
    {
        w.set_size(PhysicalSize::new(*width as u32, *height as u32))?;
        w.set_position(PhysicalPosition::new(*x, *y))?;
    }
    w.show()
}
