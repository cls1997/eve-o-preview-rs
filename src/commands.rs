use crate::{hotkeys, overlays::*, runtime::State, storage::*};
use std::time::Instant;
use tauri::{AppHandle, Emitter, WebviewWindow, ipc::Response};
#[tauri::command]
pub fn status(state: tauri::State<State>) -> serde_json::Value {
    let m = state.data.lock();
    let mut result = serde_json::to_value(&*m).unwrap();
    result["directory"] = serde_json::json!(state.store.0);
    result["positions"] =
        serde_json::json!(m.views.values().map(|v| &v.layout).collect::<Vec<_>>());
    result
}
#[tauri::command]
pub fn view(window: WebviewWindow, state: tauri::State<State>) -> Option<View> {
    state.data.lock().views.get(window.label()).cloned()
}
// Keep the per-source reservation until the capture thread has stopped on every exit.
struct SnapshotGuard<'a>(&'a State, &'a str);
impl Drop for SnapshotGuard<'_> {
    fn drop(&mut self) {
        self.0.data.lock().captures.remove(self.1);
    }
}
pub fn snapshot(
    state: &State,
    source: &str,
    pilot: &str,
    timeout: std::time::Duration,
) -> Result<Vec<u8>, String> {
    use crate::{
        pipeline::Slot,
        platform::{Desktop, WindowCapturer},
    };
    let (client, fps) = {
        let mut m = state.data.lock();
        if m.paused {
            return Err("请先恢复捕获".into());
        }
        let c = m
            .clients
            .iter()
            .find(|c| c.source.id == source && c.id == pilot && !c.conflict && !c.source.minimized)
            .ok_or("客户端离线、最小化或绑定冲突")?
            .clone();
        if m.captures.contains_key(source) {
            return Err("正在获取快照".into());
        }
        m.captures.insert(source.into(), "WGC 快照".into());
        (c, m.config.settings.preview.fps)
    };
    let _guard = SnapshotGuard(state, source);
    let slot = Slot::default();
    let start = Instant::now();
    let capture = Desktop::start(&client.source, slot.clone(), fps)?;
    loop {
        if start.elapsed() >= timeout {
            return Err("获取快照超时".into());
        }
        {
            let m = state.data.lock();
            if m.paused
                || state.stop.load(std::sync::atomic::Ordering::Relaxed)
                || !m
                    .clients
                    .iter()
                    .any(|c| c.source == client.source && c.id == pilot && !c.conflict)
            {
                return Err("窗口已变化或快照已取消".into());
            }
        }
        let frame = slot.read().clone();
        if let Some(f) = frame {
            drop(capture);
            if (f.width, f.height) != (client.source.width, client.source.height) {
                return Err("快照与客户区尺寸不同，请使用无边框窗口并刷新".into());
            }
            return Ok(f.packet(None, 0));
        }
        if capture.finished() {
            return Err("WGC 会话已结束".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
#[tauri::command]
pub async fn frame(
    window: WebviewWindow,
    state: tauri::State<'_, State>,
    source: String,
    pilot: String,
) -> Result<Response, String> {
    if window.label() != "main" {
        return Err("仅框选器允许读取快照".into());
    }
    let s = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        snapshot(&s, &source, &pilot, std::time::Duration::from_secs(4)).map(Response::new)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn save(
    app: AppHandle,
    state: tauri::State<'_, State>,
    config: Config,
    revision: u64,
) -> Result<(), String> {
    config.validate().map_err(|e| e.to_string())?;
    let s = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _edit = s.editing.lock();
        let (old, prev) = {
            let m = s.data.lock();
            if m.readonly {
                return Err("配置只读，请修复后重启".to_string());
            }
            if revision != m.revision {
                return Err("配置已变化，请重新操作".into());
            }
            (m.bindings.clone(), m.config.clone())
        };
        let next = hotkeys::change(&app, &old, &config)?;
        let mut m = s.data.lock();
        if m.revision != revision {
            drop(m);
            let _ = hotkeys::change(&app, &next, &prev);
            return Err("布局发生变化，请重试".into());
        }
        m.config = config;
        m.bindings = next;
        m.changed();
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn action(state: tauri::State<'_, State>, target: String) -> Result<(), String> {
    let s = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || s.dispatch(&target))
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn bind(state: tauri::State<State>, source: String, name: String) {
    let mut m = state.data.lock();
    if name.trim().is_empty() {
        m.manual.remove(&source);
    } else if let Some(title) = m
        .clients
        .iter()
        .find(|c| c.source.id == source)
        .map(|c| c.source.title.clone())
    {
        m.manual.insert(source, (title, name.trim().into()));
    }
}
#[tauri::command]
pub fn dismiss(state: tauri::State<State>) {
    state.data.lock().error.clear();
}
#[tauri::command]
pub async fn overlay_action(
    app: AppHandle,
    window: WebviewWindow,
    state: tauri::State<'_, State>,
    op: String,
    dx: i32,
    dy: i32,
) -> Result<(), String> {
    let v = state
        .data
        .lock()
        .views
        .get(window.label())
        .cloned()
        .ok_or("浮窗已关闭")?;
    if op == "menu" {
        let mut m = state.data.lock();
        if dx == 1 {
            m.menus.insert(window.label().into());
        } else {
            m.menus.remove(window.label());
        }
        return Ok(());
    }
    if op == "editor" {
        panel(&app);
        app.emit_to("main", "edit-roi", &v.client)
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    let mut l = v.layout.clone();
    match op.as_str() {
        "follow" | "move" if !v.locked => {
            let cursor = app.cursor_position().map_err(|e| e.to_string())?;
            let x = (cursor.x as i32).saturating_sub(dx);
            let y = (cursor.y as i32).saturating_sub(dy);
            if op == "follow" {
                return window
                    .set_position(tauri::PhysicalPosition::new(x, y))
                    .map_err(|e| e.to_string());
            }
            let m = app
                .monitor_from_point(x as f64, y as f64)
                .ok()
                .flatten()
                .or_else(|| window.current_monitor().ok().flatten())
                .ok_or("找不到显示器")?;
            let g = &v.settings.layout;
            let others: Vec<_> = state
                .data
                .lock()
                .bounds
                .iter()
                .filter(|(k, _)| k.as_str() != window.label())
                .map(|(_, r)| *r)
                .collect();
            let d = m.scale_factor();
            let [w, h, _] = extent(&v, d);
            let origin = m.work_area().position;
            l.monitor = monitor_name(&m);
            [l.x, l.y] = snap(g, d, [origin.x, origin.y], [x, y, w, h], &others);
            // A drop can snap back to the cached host geometry, so apply it even when unchanged.
            let area = m.work_area();
            let left = origin.x
                + ((l.x as f64 * d).round() as i32).clamp(0, (area.size.width as i32 - w).max(0));
            let top = origin.y
                + ((l.y as f64 * d).round() as i32).clamp(0, (area.size.height as i32 - h).max(0));
            window
                .set_position(tauri::PhysicalPosition::new(left, top))
                .map_err(|e| e.to_string())?;
        }
        "resize" if !v.locked && v.rect.is_none() => {
            l.width = (l.width as i32).saturating_add(dx).clamp(80, 4096) as u32;
        }
        "lock" => l.locked = !l.locked,
        "reset" if !v.locked => l.width = v.settings.preview.width,
        "hide" => {
            let mut m = state.data.lock();
            let c = m
                .config
                .roster
                .characters
                .iter_mut()
                .find(|c| c.id == v.client)
                .ok_or("请先绑定角色")?;
            if v.rect.is_none() {
                c.preview_enabled = false
            } else if let Some(r) = c.rois.iter_mut().find(|r| r.id == v.roi) {
                r.enabled = false
            }
            m.changed();
            return Ok(());
        }
        _ => return Ok(()),
    }
    let mut m = state.data.lock();
    let list = &mut m.config.layouts.overlays;
    list.retain(|p| p.character_id != v.client || p.roi_id != v.roi);
    list.push(l);
    m.changed();
    Ok(())
}

#[tauri::command]
pub fn record_shortcut(
    window: WebviewWindow,
    state: tauri::State<State>,
    token: String,
    channel: tauri::ipc::Channel<String>,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("仅允许主窗口录入快捷键".into());
    }
    {
        if !window.is_focused().unwrap_or(false) {
            return Err("请先聚焦主窗口".into());
        }
        state.data.lock().recorder = Some((token, channel));
    }
    Ok(())
}
#[tauri::command]
pub fn stop_recording(state: tauri::State<State>, token: String) {
    let mut m = state.data.lock();
    if m.recorder.as_ref().is_some_and(|(id, _)| id == &token) {
        m.recorder = None;
    }
}
