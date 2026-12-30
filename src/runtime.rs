use crate::{clients::*, hotkeys::Bindings, overlays::*, platform::*, storage::*};
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::AppHandle;
#[cfg(windows)]
use tauri::Manager;
#[derive(serde::Serialize, Default)]
pub struct Model {
    pub config: Config,
    pub clients: Vec<Client>,
    #[cfg(all(target_os = "macos", feature = "mac-acceptance"))]
    #[serde(skip)]
    pub scans: u64,
    pub active: String,
    #[serde(skip)]
    pub last_game: String,
    pub hidden: bool,
    pub paused: bool,
    pub error: String,
    pub revision: u64,
    pub readonly: bool,
    pub captures: HashMap<String, String>,
    #[serde(skip)]
    pub manual: HashMap<String, (String, String)>,
    #[serde(skip)]
    pub menus: std::collections::HashSet<String>,
    #[serde(skip)]
    pub bounds: HashMap<String, [i32; 4]>,
    #[serde(skip)]
    pub views: HashMap<String, View>,
    #[serde(skip)]
    pub bindings: Bindings,
    #[serde(skip)]
    pub recorder: Option<(String, tauri::ipc::Channel<String>)>,
    #[serde(skip)]
    pub dirty: Option<Instant>,
}
impl Model {
    pub fn changed(&mut self) {
        self.revision += 1;
        self.dirty = Some(Instant::now())
    }
    pub fn action(&mut self, action: &str) {
        match action {
            "dashboard" => {
                self.config.dashboard.visible = !self.config.dashboard.visible;
                self.changed()
            }
            "toggle" => self.hidden = !self.hidden,
            "pause" => self.paused = !self.paused,
            "lock" => {
                self.config.settings.layout.locked = !self.config.settings.layout.locked;
                self.changed()
            }
            _ => {}
        }
    }
}
pub struct Shared {
    pub data: Mutex<Model>,
    #[cfg(windows)]
    pub pool: crate::detector::capture::Pool,
    #[cfg(windows)]
    pub monitor: Mutex<crate::detector::Monitor>,
    pub store: Store,
    pub stop: AtomicBool,
    pub editing: Mutex<()>,
}
pub type State = Arc<Shared>;
impl Shared {
    pub fn new(store: Store) -> State {
        let mut model = Model::default();
        match store.load() {
            Ok(c) => {
                model.config = c;
                model.changed()
            }
            Err(e) => {
                model.readonly = true;
                model.error = format!("{e} · 已保留原文件，请修复后重启")
            }
        }
        Arc::new(Self {
            data: Mutex::new(model),
            #[cfg(windows)]
            pool: Default::default(),
            #[cfg(windows)]
            monitor: Default::default(),
            store,
            stop: AtomicBool::new(false),
            editing: Mutex::new(()),
        })
    }
    pub fn flush(&self, force: bool) {
        let _guard = self.editing.lock();
        let config = {
            let mut state = self.data.lock();
            if state.readonly
                || !state
                    .dirty
                    .is_some_and(|t| force || t.elapsed() >= Duration::from_millis(500))
            {
                return;
            }
            state.dirty = None;
            state.config.clone()
        };
        if let Err(e) = self.store.save(&config) {
            let mut m = self.data.lock();
            m.error = e.to_string();
            m.dirty = Some(Instant::now());
        }
    }
    pub fn dispatch(&self, id: &str) {
        let account_id;
        let (list, active, cmd) = {
            let mut m = self.data.lock();
            if matches!(id, "dashboard" | "toggle" | "pause" | "lock") {
                m.action(id);
                return;
            }
            if let Some(key) = id.strip_prefix("account:") {
                let Some(a) = m.config.hotkeys.accounts.iter().find(|a| a.id == key) else {
                    return;
                };
                account_id = match account_target(&m.clients, a) {
                    Ok(id) => id,
                    Err(e) => {
                        m.error = e;
                        return;
                    }
                };
                (m.clients.clone(), m.last_game.clone(), account_id.as_str())
            } else if let Some((direction, key)) = id.split_once(':') {
                let Some(group) = m.config.rotation.groups.iter().find(|g| g.id == key) else {
                    return;
                };
                let list = members(&m.clients, group);
                if list.is_empty() {
                    return;
                }
                let cmd = match direction {
                    "next" => "next_client",
                    "previous" => "previous_client",
                    _ => return,
                };
                (list, m.last_game.clone(), cmd)
            } else {
                if matches!(id, "next_client" | "previous_client") {
                    return;
                }
                (m.clients.clone(), m.last_game.clone(), id)
            }
        };
        if let Err(e) = activate(&list, cmd, &active) {
            self.data.lock().error = e
        }
    }
}
#[cfg(target_os = "macos")]
fn panel_action(
    app: &AppHandle,
    state: &State,
    hosts: &mut HashMap<String, Host>,
    monitors: &[interaction::Display],
    event: PanelEvent,
) -> Result<(), String> {
    let Some((label, host)) = hosts
        .iter_mut()
        .find(|(_, h)| h.matches(event.id, event.source))
    else {
        return Ok(());
    };
    let (view, source) = {
        let m = state.data.lock();
        let Some(v) = m.views.get(label).filter(|v| v.visible) else {
            return Ok(());
        };
        let Some(c) = m
            .clients
            .iter()
            .find(|c| c.id == v.client && c.source.handle == event.source && !c.conflict)
        else {
            return Ok(());
        };
        (v.clone(), c.source.clone())
    };
    interaction::record(format_args!(
        "panel source={} op={} x={} y={} locked={}",
        event.source, event.op, event.x, event.y, view.locked
    ));
    match event.op {
        "blocked_drag" | "blocked_resize" => Ok(()),
        "activate" => {
            let state = state.clone();
            std::thread::spawn(move || {
                if let Err(e) = Desktop::activate(&source) {
                    state.data.lock().error = e;
                }
            });
            Ok(())
        }
        "move" => {
            host.invalidate_position();
            if view.locked {
                return Ok(());
            }
            let (x, y) = (event.x, event.y);
            let monitor = monitors
                .iter()
                .filter(|m| m.scale_factor() == event.scale)
                .min_by_key(|m| {
                    let p = m.position();
                    let s = m.size();
                    let dx = x as i64 - (x as i64).clamp(p.x as i64, p.x as i64 + s.width as i64);
                    let dy = y as i64 - (y as i64).clamp(p.y as i64, p.y as i64 + s.height as i64);
                    dx.abs() + dy.abs()
                })
                .ok_or("找不到显示器")?;
            let origin = monitor.work_area().position;
            let d = monitor.scale_factor();
            let [w, h, _] = extent(&view, d);
            let others: Vec<_> = state
                .data
                .lock()
                .bounds
                .iter()
                .filter(|(k, _)| *k != label)
                .map(|(_, r)| *r)
                .collect();
            let mut layout = view.layout.clone();
            layout.monitor = monitor.key.clone();
            [layout.x, layout.y] = snap(
                &view.settings.layout,
                d,
                [origin.x, origin.y],
                [x, y, w, h],
                &others,
            );
            crate::commands::save_overlay(state, &view, layout)
        }
        op => crate::commands::overlay_option(app, state, &view, op, event.x),
    }
}
pub fn run(app: AppHandle, state: State) {
    let mut hosts: HashMap<String, Host> = HashMap::new();
    #[cfg(target_os = "macos")]
    let events = panel_events();
    let mut last_seen = Instant::now();
    let mut poll = None;
    let mut monitors = vec![];
    #[cfg(target_os = "macos")]
    let mut can_check_focus = false;
    #[cfg(target_os = "macos")]
    let mut previous_front = None;
    while !state.stop.load(Ordering::Relaxed) {
        #[cfg(target_os = "macos")]
        for event in events.try_iter() {
            if let Err(error) = panel_action(&app, &state, &mut hosts, &monitors, event) {
                state.data.lock().error = error;
            }
        }
        if poll.is_none_or(|t: Instant| t.elapsed() >= Duration::from_secs(1)) {
            let sources = Desktop::list();
            #[cfg(target_os = "macos")]
            {
                can_check_focus = crate::platform::permissions() & 2 != 0;
                let (mut streams, error) = crate::platform::status();
                hosts.retain(|_, host| !host.failed(&streams));
                streams.retain(|_, state| state != "failed");
                let mut model = state.data.lock();
                model.captures = streams;
                if !error.is_empty() {
                    model.error = error;
                }
            }
            #[cfg(windows)]
            {
                monitors = app.available_monitors().unwrap_or_default();
            }
            #[cfg(target_os = "macos")]
            {
                monitors = app
                    .available_monitors()
                    .unwrap_or_default()
                    .into_iter()
                    .map(interaction::Display::from)
                    .collect();
            }
            let mut m = state.data.lock();
            let prev = m.config.roster.characters.len();
            let Model { config, manual, .. } = &mut *m;
            m.clients = refresh(config, sources, manual);
            #[cfg(all(target_os = "macos", feature = "mac-acceptance"))]
            {
                m.scans += 1;
            }
            if prev != m.config.roster.characters.len() {
                m.changed()
            }
            poll = Some(Instant::now());
        }
        #[cfg(windows)]
        if let Err(e) = crate::detector::window::sync(&app, &state, &monitors) {
            let mut m = state.data.lock();
            m.error = e.to_string();
            m.config.dashboard.visible = false;
            m.changed();
        }
        let (fg, ours) = Desktop::foreground();
        #[cfg(target_os = "macos")]
        if previous_front != Some(fg) {
            interaction::record(format_args!("foreground source={fg} ours={ours}"));
            previous_front = Some(fg);
        }
        let (views, clients, menus) = {
            let mut m = state.data.lock();
            m.active = m
                .clients
                .iter()
                .find(|c| c.source.handle == fg && !c.conflict)
                .map(|c| c.id.clone())
                .unwrap_or_default();
            if !m.active.is_empty() {
                m.last_game = m.active.clone();
            }
            if ours || !m.active.is_empty() {
                last_seen = Instant::now();
            }
            let p = &m.config.settings.preview;

            #[cfg(target_os = "macos")]
            let ours = ours || !can_check_focus;
            let visible = !m.hidden
                && (!p.hide_when_inactive
                    || ours
                    || !m.active.is_empty()
                    || last_seen.elapsed() < Duration::from_millis(p.hide_delay_ms as u64));
            let mut views = desired(&m.config, &m.clients, &m.active, visible);
            if m.paused {
                for v in views.values_mut() {
                    v.visible = false;
                }
            }
            m.views = views.clone();
            m.menus.retain(|key| views.contains_key(key));
            (views, m.clients.clone(), m.menus.clone())
        };
        #[cfg(windows)]
        hosts.retain(|k, _| views.contains_key(k) && app.get_webview_window(k).is_some());
        #[cfg(target_os = "macos")]
        hosts.retain(|k, _| views.contains_key(k));
        for (label, v) in &views {
            if !hosts.contains_key(label) && v.visible {
                match Host::create(&app, label) {
                    Ok(host) => {
                        hosts.insert(label.clone(), host);
                    }
                    Err(e) => {
                        state.data.lock().error = e;
                        continue;
                    }
                }
            }
            if let Some(host) = hosts.get_mut(label)
                && let Some(c) = clients.iter().find(|c| c.source.id == v.source)
                && let Err(e) = host.sync(v, &c.source, &monitors, menus.contains(label))
            {
                state.data.lock().error = e;
            }
        }
        state.data.lock().bounds = hosts
            .iter()
            .filter_map(|(k, h)| Some((k.clone(), h.bounds()?)))
            .collect();
        state.flush(false);
        std::thread::sleep(Duration::from_millis(60));
    }
}
