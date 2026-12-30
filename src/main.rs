#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(test)]
mod acceptance;
mod benchmark;
mod clients;
mod commands;
mod detector;
mod hotkeys;
mod overlays;
mod pipeline;
mod platform;
mod runtime;
mod storage;
mod updates;
use runtime::{Shared, State};
use tauri::{Manager, menu::MenuBuilder, tray::TrayIconBuilder};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, ShortcutState};
fn main() {
    tracing_subscriber::fmt::init();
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
                        std::thread::spawn(move || s.dispatch(&id));
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            updates::check_update,
            updates::install_update,
            commands::record_shortcut,
            commands::stop_recording,
            commands::status,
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
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;
            let mut path = app.path().document_dir()?.join("EVE-O Preview RS");
            if cfg!(feature = "simulator") {
                path = app.path().app_config_dir()?.join("simulation");
            } else {
                storage::Store(path.clone())
                    .migrate(&app.path().app_config_dir()?)
                    .map_err(std::io::Error::other)?;
            }
            tracing::info!(?path, "configuration");
            let state = Shared::new(storage::Store(path));
            app.manage(state.clone());
            #[cfg(feature = "simulator")]
            benchmark::start(app.handle().clone(), state.clone());
            app.manage(parking_lot::Mutex::new(Some(detector::start(
                state.clone(),
            ))));
            let keys = state.data.lock().config.clone();
            match hotkeys::change(app.handle(), &Default::default(), &keys) {
                Ok(k) => state.data.lock().bindings = k,
                Err(e) => state.data.lock().error = e,
            }
            let menu = MenuBuilder::new(app)
                .text("show", "打开控制面板")
                .text("dashboard", "显示 / 隐藏状态监控")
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
        if let tauri::RunEvent::ExitRequested { .. } = event {
            shutdown(app);
        }
    });
}

fn shutdown(app: &tauri::AppHandle) {
    let s = app.state::<State>();
    s.stop.store(true, std::sync::atomic::Ordering::Relaxed);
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
