#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(test)]
mod acceptance;
#[cfg(windows)]
mod benchmark;
mod clients;
mod commands;
#[cfg(windows)]
mod detector;
#[cfg(all(target_os = "macos", feature = "mac-acceptance"))]
mod mac_live;
#[cfg(target_os = "macos")]
mod detector {
    #[tauri::command]
    pub fn monitor() -> Result<(), String> {
        Err("Mac 版暂不支持检测".into())
    }
}
mod hotkeys;
mod overlays;
mod pipeline;
mod platform;
mod runtime;
mod storage;
use runtime::{Shared, State};
use tauri::{Manager, menu::MenuBuilder, tray::TrayIconBuilder};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, ShortcutState};
fn main() {
    tracing_subscriber::fmt::init();
    // Hold the lock until teardown, including global shortcut cleanup.
    #[cfg(target_os = "macos")]
    let _instance = match platform::acquire_instance() {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            tracing::info!("已有实例，跳过快捷键注册");
            return;
        }
        Err(error) => {
            tracing::error!(%error,"无法确认实例锁，已停止启动");
            std::process::exit(1);
        }
    };
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            overlays::panel(app)
        }))
        .plugin(
            Builder::new()
                .with_handler(|app, key, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let Some(s) = app.try_state::<State>() else {
                        return;
                    };
                    let s = s.inner().clone();
                    let (recorder, action) = {
                        let m = s.data.lock();
                        (m.recorder.clone(), m.bindings.get(key).cloned())
                    };
                    // Registered shortcuts are consumed by Windows before the WebView sees them.
                    if let Some((token, channel)) = recorder {
                        if channel.send(key.to_string()).is_err() {
                            let mut m = s.data.lock();
                            if m.recorder.as_ref().is_some_and(|(id, _)| id == &token) {
                                m.recorder = None;
                            }
                        }
                        return;
                    }
                    if let Some(id) = action {
                        #[cfg(target_os = "macos")]
                        {
                            let op = match id.split(':').next().unwrap_or_default() {
                                k @ ("next" | "previous" | "account" | "pause" | "lock"
                                | "toggle") => k,
                                _ => "direct",
                            };
                            platform::interaction::record(format_args!("hotkey op={op}"));
                        }
                        std::thread::spawn(move || s.dispatch(&id));
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            commands::record_shortcut,
            commands::stop_recording,
            commands::status,
            commands::request_permission,
            commands::view,
            commands::frame,
            commands::save,
            detector::monitor,
            commands::action,
            commands::bind,
            commands::dismiss,
            commands::overlay_action
        ])
        .setup(|app| {
            #[cfg(windows)]
            let mut path = app.path().document_dir()?.join("EVE-O Preview RS");
            #[cfg(target_os = "macos")]
            let mut path = app.path().app_config_dir()?;
            #[cfg(target_os = "macos")]
            platform::interaction::init(&path)?;
            if cfg!(feature = "simulator") {
                path = app.path().app_config_dir()?.join("simulation");
            }
            #[cfg(windows)]
            if !cfg!(feature = "simulator") {
                storage::Store(path.clone())
                    .migrate(&app.path().app_config_dir()?)
                    .map_err(std::io::Error::other)?;
            }
            #[cfg(all(debug_assertions, target_os = "macos"))]
            if std::env::var_os("EVE_MAC_SMOKE").is_some() {
                let displays_ok = platform::interaction::check_displays(app.available_monitors()?);
                let isolated = tempfile::tempdir()?;
                path = isolated.path().into();
                app.manage(isolated);
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(6));
                    let calls = commands::PANEL_CALLS.load(std::sync::atomic::Ordering::Relaxed);
                    let state = handle.state::<State>();
                    let ok = {
                        let m = state.data.lock();
                        eprintln!(
                            "panel_calls={calls} clients={} streams={} permissions={} errors={}",
                            m.clients.len(),
                            m.captures.len(),
                            platform::permissions(),
                            !m.error.is_empty()
                        );
                        displays_ok
                            && calls > 0
                            && m.error.is_empty()
                            && (!m.clients.is_empty() || m.captures.is_empty())
                    };
                    handle.exit(if ok { 0 } else { 1 });
                });
            }
            #[cfg(all(target_os = "macos", feature = "mac-acceptance"))]
            {
                mac_live::init(&path)?;
                let dir = tempfile::tempdir()?;
                path = dir.path().into();
                app.manage(dir);
            }
            tracing::info!(?path, "configuration");
            let state = Shared::new(storage::Store(path));
            #[cfg(all(target_os = "macos", feature = "mac-acceptance"))]
            {
                let mut m = state.data.lock();
                m.config.settings.preview.hide_when_inactive = false;
                m.config.settings.preview.width = 240;
                m.readonly = true;
            }
            app.manage(state.clone());
            #[cfg(all(windows, feature = "simulator"))]
            benchmark::start(app.handle().clone(), state.clone());
            #[cfg(windows)]
            app.manage(parking_lot::Mutex::new(Some(detector::start(
                state.clone(),
            ))));
            let keys = state.data.lock().config.clone();
            match hotkeys::change(app.handle(), &Default::default(), &keys) {
                Ok(k) => state.data.lock().bindings = k,
                Err(e) => state.data.lock().error = e,
            }
            let menu = MenuBuilder::new(app).text("show", "打开控制面板");
            #[cfg(windows)]
            let menu = menu.text("dashboard", "显示 / 隐藏状态监控");
            let menu = menu
                .text("toggle", "显示 / 隐藏浮窗")
                .text("lock", "锁定 / 解锁全部")
                .text("pause", "暂停 / 恢复捕获")
                .separator()
                .text("exit", "退出")
                .build()?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("EVE-O Preview RS")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => overlays::panel(app),
                    "exit" => app.exit(0),
                    id => app.state::<State>().data.lock().action(id),
                })
                .build(app)?;
            let handle = app.handle().clone();
            std::thread::spawn(move || runtime::run(handle, state));
            Ok(())
        })
        .on_window_event(|w, event| {
            if w.label() == "dashboard" {
                match event {
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let state = w.state::<State>();
                        let mut m = state.data.lock();
                        m.config.dashboard.visible = false;
                        m.changed();
                    }
                    tauri::WindowEvent::Moved(_) => {
                        if let Ok(p) = w.outer_position()
                            && p.x > -30000
                            && w.is_visible().unwrap_or(false)
                        {
                            let state = w.state::<State>();
                            let mut m = state.data.lock();
                            let d = &mut m.config.dashboard;
                            if !d.geometry.starts_with(&[p.x, p.y]) {
                                d.geometry.resize(4, 0);
                                d.geometry[..2].copy_from_slice(&[p.x, p.y]);
                                m.changed();
                            }
                        }
                    }
                    _ => {}
                }
            }
            if w.label() == "main"
                && matches!(
                    event,
                    tauri::WindowEvent::Focused(false)
                        | tauri::WindowEvent::CloseRequested { .. }
                        | tauri::WindowEvent::Destroyed
                )
                && let Some(state) = w.try_state::<State>()
            {
                state.data.lock().recorder = None;
            }
            if w.label() == "main"
                && let tauri::WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                if w.state::<State>()
                    .data
                    .lock()
                    .config
                    .settings
                    .application
                    .close_to_tray
                {
                    let _ = w.hide();
                } else {
                    w.app_handle().exit(0);
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("启动失败");
    app.run(|app, event| {
        #[cfg(target_os = "macos")]
        if matches!(&event, tauri::RunEvent::Reopen { .. }) {
            overlays::panel(app);
        }
        if let tauri::RunEvent::ExitRequested { .. } = event {
            let s = app.state::<State>();
            s.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            #[cfg(target_os = "macos")]
            platform::shutdown();
            #[cfg(windows)]
            if let Some(worker) = app
                .state::<parking_lot::Mutex<Option<std::thread::JoinHandle<()>>>>()
                .lock()
                .take()
            {
                let _ = worker.join();
            }
            s.flush(true);
            let _ = app.global_shortcut().unregister_all();
        }
    });
}
