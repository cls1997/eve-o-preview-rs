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
use tauri::{AppHandle, Manager};
#[derive(serde::Serialize, Default)]
pub struct Model {
    pub config: Config,
    pub clients: Vec<Client>,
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
    pub pool: crate::detector::capture::Pool,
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
            pool: Default::default(),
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
pub fn run(app: AppHandle, state: State) {
    let mut hosts: HashMap<String, Host> = HashMap::new();
    let mut last_seen = Instant::now();
    let mut poll = None;
    let mut monitors = vec![];
    while !state.stop.load(Ordering::Relaxed) {
        if poll.is_none_or(|t: Instant| t.elapsed() >= Duration::from_secs(1)) {
            let sources = Desktop::list();
            monitors = app.available_monitors().unwrap_or_default();
            let mut m = state.data.lock();
            let prev = m.config.roster.characters.len();
            let Model { config, manual, .. } = &mut *m;
            m.clients = refresh(config, sources, manual);
            if prev != m.config.roster.characters.len() {
                m.changed()
            }
            poll = Some(Instant::now());
        }
        if let Err(e) = crate::detector::window::sync(&app, &state, &monitors) {
            let mut m = state.data.lock();
            m.error = e.to_string();
            m.config.dashboard.visible = false;
            m.changed();
        }
        let (fg, ours) = Desktop::foreground();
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
        hosts.retain(|k, _| views.contains_key(k) && app.get_webview_window(k).is_some());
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
