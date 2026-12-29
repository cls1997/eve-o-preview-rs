use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, HashSet},
    io::Write,
    path::{Path, PathBuf},
};
use thiserror::Error;
#[derive(Debug, Error)]
pub enum Error {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Parse(#[from] toml::de::Error),
    #[error("{0}")]
    Encode(#[from] toml::ser::Error),
    #[error("不支持的配置版本 {0}")]
    Version(u32),
    #[error("配置值或标识符无效")]
    Invalid,
}
macro_rules! model {
 ($name:ident {$($k:ident:$t:ty=$default:expr),* $(,)?})=>{
 #[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
 #[serde(default)]
 pub struct $name {$(pub $k:$t),*}
 impl Default for $name{fn default()->Self{ Self{$($k:$default),*} }}
 }
}
model!(Preview {
    fps: u32 = 10,
    display_fps: u32 = 15,
    width: u32 = 320,
    always_on_top: bool = true,
    show_character_name: bool = true,
    hide_when_inactive: bool = true,
    hide_delay_ms: u32 = 200,
});
model!(Highlight {
    enabled: bool = true,
    color: String = "#22C55E".into(),
    width: u32 = 2
});
model!(Grid {
    grid_enabled: bool = true,
    grid_size: u32 = 8,
    edge_enabled: bool = false,
    edge_distance: u32 = 8,
    locked: bool = false
});
model!(RoiOptions {
    default_scale: f64 = 1.
});
model!(Application {
    close_to_tray: bool = true
});
model!(Settings {
    preview: Preview = Preview::default(),
    highlight: Highlight = Highlight::default(),
    layout: Grid = Grid::default(),
    roi: RoiOptions = RoiOptions::default(),
    application: Application = Application::default()
});
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
impl Rect {
    pub fn valid(self) -> bool {
        self.x >= 0.
            && self.y >= 0.
            && self.w > 0.
            && self.h > 0.
            && self.x < 1.
            && self.y < 1.
            && self.x + self.w <= 1.000000001
            && self.y + self.h <= 1.000000001
    }
}
model!(Roi {
    id: String = String::new(),
    name: String = String::new(),
    enabled: bool = true,
    scale: f64 = 1.,
    rect: Rect = Rect::default()
});
model!(Character{id:String=String::new(),name:String=String::new(),preview_enabled:bool=true,rois:Vec<Roi>=vec![]});
model!(Roster{characters:Vec<Character>=vec![]});
model!(Group{id:String=String::new(),name:String=String::new(),members:Vec<String>=vec![],next:String=String::new(),previous:String=String::new()});
model!(Groups{groups:Vec<Group>=vec![]});
model!(Entry {
    layout: Layout = Layout::default(),
    enabled: bool = true,
    scale: f64 = 1.
});
model!(Profile{name:String=String::new(),entries:Vec<Entry>=vec![],locked:bool=false});
model!(Profiles{current:String=String::new(),profiles:Vec<Profile>=vec![]});
model!(Templates{templates:Vec<Roi>=vec![]});
model!(Layout {
    character_id: String = String::new(),
    kind: String = "preview".into(),
    roi_id: String = String::new(),
    monitor: String = String::new(),
    x: i32 = 0,
    y: i32 = 0,
    width: u32 = 320,
    locked: bool = false,
    unlocked: bool = false
});
impl Layout {
    pub fn effective_locked(&self, global: bool) -> bool {
        self.locked || (global && !self.unlocked)
    }

    pub fn set_locked(&mut self, locked: bool) {
        self.locked = locked;
        self.unlocked = !locked;
    }

    pub fn inherit_lock(&mut self) {
        self.locked = false;
        self.unlocked = false;
    }
}
model!(Layouts{overlays:Vec<Layout>=vec![]});
model!(Account{id:String=String::new(),name:String=String::new(),members:Vec<String>=vec![],shortcut:String=String::new()});
model!(Keys{accounts:Vec<Account>=vec![],global:BTreeMap<String,String>=BTreeMap::new(),characters:BTreeMap<String,String>=BTreeMap::new()});
model!(Detector{id:String=String::new(),name:String=String::new(),command:String=String::new(),args:Vec<String>=vec![],working_directory:String=String::new(),timeout_ms:u64=2000,enabled:bool=false});
model!(Binding{plan_id:String=String::new(),overrides:Vec<String>=vec![],id:String=String::new(),alias:String=String::new(),character_id:String=String::new(),roi_id:String=String::new(),detector_id:String=String::new(),enabled:bool=true,interval_ms:u64=500,debounce_count:u32=3,gate:f64=4.,heartbeat_ms:u64=10000,params:BTreeMap<String,serde_json::Value>=BTreeMap::new()});
model!(Registry{detectors:Vec<Detector>=vec![]});
model!(DetectionPlan{
    id:String=String::new(), name:String=String::new(), detector_id:String=String::new(),
    interval_ms:u64=500,debounce_count:u32=3,gate:f64=4.,heartbeat_ms:u64=10000,
    params:BTreeMap<String,serde_json::Value>=BTreeMap::new()
});
model!(Links{plans:Vec<DetectionPlan>=vec![],bindings:Vec<Binding>=vec![]});
model!(Column {
    id: String = String::new(),
    name: String = String::new(),
    width: u32 = 0,
    compact_width: u32 = 0,
    show_value: bool = true,
    hidden: bool = false
});
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    #[default]
    Standard,
    Compact,
}
model!(Dashboard{auto_fit:bool=true,compact_auto_fit:bool=true,mode:Density=Density::Standard,header:bool=false,opacity:u8=92,compact_size:Vec<i32>=vec![],columns:Vec<Column>=vec![],order:Vec<String>=vec![],locked:bool=false,visible:bool=false,geometry:Vec<i32>=vec![]});
#[cfg(windows)]
impl Dashboard {
    pub fn auto(&self) -> bool {
        match self.mode {
            Density::Standard => self.auto_fit,
            Density::Compact => self.compact_auto_fit,
        }
    }
    pub fn manual_resize(&mut self, width: i32, height: i32) {
        if self.locked || width <= 0 || height <= 0 {
            return;
        }
        match self.mode {
            Density::Standard => {
                self.auto_fit = false;
                self.geometry.resize(4, 0);
                self.geometry[2..].copy_from_slice(&[width, height]);
            }
            Density::Compact => {
                self.compact_auto_fit = false;
                self.compact_size = vec![width, height];
            }
        }
    }
}
model!(Config {
    registry: Registry = Registry::default(),
    links: Links = Links::default(),
    dashboard: Dashboard = Dashboard::default(),
    rotation: Groups = Groups::default(),
    profiles: Profiles = Profiles::default(),
    settings: Settings = Settings::default(),
    roster: Roster = Roster::default(),
    templates: Templates = Templates::default(),
    layouts: Layouts = Layouts::default(),
    hotkeys: Keys = Keys::default()
});
impl Config {
    pub fn resolve_plans(&mut self) {
        for b in &mut self.links.bindings {
            let Some(p) = self
                .links
                .plans
                .iter()
                .find(|p| p.id == b.plan_id && p.detector_id == b.detector_id)
            else {
                continue;
            };
            let inherits = |key: &str| !b.overrides.iter().any(|k| k == key);
            if inherits("interval_ms") {
                b.interval_ms = p.interval_ms;
            }
            if inherits("debounce_count") {
                b.debounce_count = p.debounce_count;
            }
            if inherits("heartbeat_ms") {
                b.heartbeat_ms = p.heartbeat_ms;
            }
            if inherits("gate") {
                b.gate = p.gate;
            }
            for (key, value) in &p.params {
                if inherits(&format!("p:{key}")) {
                    b.params.insert(key.clone(), value.clone());
                }
            }
        }
    }
    pub fn validate(&self) -> Result<(), Error> {
        if self.dashboard.opacity > 100 {
            return Err(Error::Invalid);
        }
        let s = &self.settings;
        let mut ids = HashSet::new();
        let good = |id: &str| {
            !id.is_empty()
                && id.len() <= 128
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        };
        let mut detectors = HashSet::new();
        for d in &self.registry.detectors {
            if !good(&d.id)
                || !detectors.insert(&d.id)
                || d.command.trim().is_empty()
                || !(100..=120000).contains(&d.timeout_ms)
            {
                return Err(Error::Invalid);
            }
        }
        let mut plans = HashSet::new();
        for p in &self.links.plans {
            if !good(&p.id)
                || !plans.insert(&p.id)
                || p.name.trim().is_empty()
                || !detectors.contains(&p.detector_id)
                || !(100..=3600000).contains(&p.interval_ms)
                || !(1..=100).contains(&p.debounce_count)
                || !(100..=3600000).contains(&p.heartbeat_ms)
                || !(0.0..=65025.).contains(&p.gate)
                || p.params
                    .values()
                    .any(|v| !v.is_boolean() && !v.is_number() && !v.is_string())
            {
                return Err(Error::Invalid);
            }
        }
        let mut links = HashSet::new();
        for b in &self.links.bindings {
            if !good(&b.id)
                || !links.insert(&b.id)
                || (!b.plan_id.is_empty()
                    && !self
                        .links
                        .plans
                        .iter()
                        .any(|p| p.id == b.plan_id && p.detector_id == b.detector_id))
                || !detectors.contains(&b.detector_id)
                || !self
                    .roster
                    .characters
                    .iter()
                    .any(|p| p.id == b.character_id && p.rois.iter().any(|r| r.id == b.roi_id))
                || !(100..=3600000).contains(&b.interval_ms)
                || !(1..=100).contains(&b.debounce_count)
                || !(100..=3600000).contains(&b.heartbeat_ms)
                || !(0.0..=65025.).contains(&b.gate)
                || b.params
                    .values()
                    .any(|v| !v.is_boolean() && !v.is_number() && !v.is_string())
            {
                return Err(Error::Invalid);
            }
        }
        let scale = |v: f64| matches!(v, 0.5 | 1. | 1.5 | 2. | 3. | 4.);
        let roi =
            |r: &Roi| good(&r.id) && !r.name.trim().is_empty() && r.rect.valid() && scale(r.scale);
        if !(5..=15).contains(&s.preview.fps)
            || !(1..=60).contains(&s.preview.display_fps)
            || !(80..=4096).contains(&s.preview.width)
            || !(1..=256).contains(&s.layout.grid_size)
            || !(1..=128).contains(&s.layout.edge_distance)
            || s.highlight.width > 16
            || !scale(s.roi.default_scale)
            || s.highlight.color.len() != 7
            || !s.highlight.color.starts_with('#')
            || !s.highlight.color[1..]
                .bytes()
                .all(|c| c.is_ascii_hexdigit())
        {
            return Err(Error::Invalid);
        }
        for c in &self.roster.characters {
            let mut rs = HashSet::new();
            if !good(&c.id)
                || matches!(
                    c.id.as_str(),
                    "dashboard" | "toggle" | "pause" | "lock" | "next_client" | "previous_client"
                )
                || c.id.starts_with("guest-slot-")
                || !ids.insert(&c.id)
                || c.name.trim().is_empty()
                || !c.rois.iter().all(|r| roi(r) && rs.insert(&r.id))
            {
                return Err(Error::Invalid);
            }
        }
        let mut names = HashSet::new();
        let mut account_ids = HashSet::new();
        let mut assigned = HashSet::new();
        for a in &self.hotkeys.accounts {
            if !good(&a.id)
                || !account_ids.insert(&a.id)
                || a.name.trim().is_empty()
                || !names.insert(a.name.trim())
                || a.members
                    .iter()
                    .any(|id| !ids.contains(id) || !assigned.insert(id))
            {
                return Err(Error::Invalid);
            }
        }
        names.clear();
        let mut groups = HashSet::new();
        for g in &self.rotation.groups {
            let mut seen = HashSet::new();
            if !good(&g.id)
                || !groups.insert(&g.id)
                || g.name.trim().is_empty()
                || !names.insert(g.name.trim())
                || g.members
                    .iter()
                    .any(|id| !ids.contains(id) || !seen.insert(id))
            {
                return Err(Error::Invalid);
            }
        }
        names.clear();
        for p in &self.profiles.profiles {
            let mut seen = HashSet::new();
            if p.name.trim().is_empty()
                || !names.insert(p.name.trim())
                || p.entries.iter().any(|e| {
                    !scale(e.scale)
                        || !(80..=4096).contains(&e.layout.width)
                        || !seen.insert((&e.layout.character_id, &e.layout.roi_id))
                })
            {
                return Err(Error::Invalid);
            }
        }
        let mut ts = HashSet::new();
        if !self
            .templates
            .templates
            .iter()
            .all(|r| roi(r) && ts.insert(&r.id))
            || self
                .layouts
                .overlays
                .iter()
                .any(|l| !(80..=4096).contains(&l.width))
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}
#[derive(Serialize, Deserialize)]
struct File<T> {
    schema_version: u32,
    #[serde(flatten)]
    data: T,
}
fn parse<T: DeserializeOwned>(s: &str) -> Result<T, Error> {
    let f: File<T> = toml::from_str(s)?;
    if f.schema_version != 1 {
        return Err(Error::Version(f.schema_version));
    }
    Ok(f.data)
}
fn read<T: DeserializeOwned + Default>(p: &Path) -> Result<T, Error> {
    match std::fs::read_to_string(p) {
        Ok(s) => parse(&s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e.into()),
    }
}
pub struct Store(pub PathBuf);
impl Store {
    #[cfg(any(windows, test))]
    pub fn migrate(&self, old: &Path) -> Result<(), String> {
        if self.0.try_exists().map_err(|e| e.to_string())?
            || !old.try_exists().map_err(|e| e.to_string())?
        {
            return Ok(());
        }
        let parent = self.0.parent().ok_or("无配置父目录")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let tmp = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
        for name in [
            "settings",
            "characters",
            "roi-templates",
            "layouts",
            "hotkeys",
            "rotation",
            "profiles",
        ] {
            let file = format!("{name}.toml");
            let src = old.join(&file);
            if src.try_exists().map_err(|e| e.to_string())? {
                std::fs::copy(src, tmp.path().join(file)).map_err(|e| e.to_string())?;
            }
        }
        std::fs::rename(tmp.path(), &self.0).map_err(|e| e.to_string())
    }

    pub fn load(&self) -> Result<Config, String> {
        let path = |n: &str| self.0.join(format!("{n}.toml"));
        macro_rules! get {
            ($n:literal) => {
                read(&path($n)).map_err(|e| format!("{}.toml · {e}", $n))?
            };
        }
        let mut c = Config {
            registry: get!("detectors"),
            links: get!("bindings"),
            dashboard: get!("dashboard"),
            rotation: get!("rotation"),
            profiles: get!("profiles"),
            settings: get!("settings"),
            roster: get!("characters"),
            templates: get!("roi-templates"),
            layouts: get!("layouts"),
            hotkeys: get!("hotkeys"),
        };
        // Old versions saved the same 140 px default for every metric.
        // Only migrate once so a newly chosen width of 140 remains valid.
        if let Ok(text) = std::fs::read_to_string(path("dashboard"))
            && toml::from_str::<toml::Value>(&text)
                .map_err(|e| e.to_string())?
                .get("auto_fit")
                .is_none()
        {
            for column in &mut c.dashboard.columns {
                if column.width == 140 {
                    column.width = 0;
                }
            }
        }
        if let Ok(text) = std::fs::read_to_string(path("settings")) {
            let value: toml::Value = toml::from_str(&text).map_err(|e| e.to_string())?;
            if let Some(l) = value.get("layout")
                && l.get("grid_size").is_none()
            {
                let mut size = None;
                for v in ["grid_x", "grid_y"].iter().filter_map(|key| l.get(*key)) {
                    let n = v
                        .as_integer()
                        .filter(|x| (1..=256).contains(x))
                        .ok_or("旧网格间距无效")? as u32;
                    size = Some(size.map_or(n, |x: u32| x.min(n)));
                }
                if let Some(n) = size {
                    c.settings.layout.grid_size = n
                }
            }
        }
        let next = c.hotkeys.global.remove("next_client").unwrap_or_default();
        let previous = c
            .hotkeys
            .global
            .remove("previous_client")
            .unwrap_or_default();
        if c.rotation.groups.is_empty() && (!next.is_empty() || !previous.is_empty()) {
            c.rotation.groups.push(Group {
                id: "legacy".into(),
                name: "组 1".into(),
                next,
                previous,
                ..Default::default()
            });
        }
        c.resolve_plans();
        c.validate().map_err(|e| e.to_string())?;
        Ok(c)
    }
    pub fn save(&self, c: &Config) -> Result<(), Error> {
        c.validate()?;
        std::fs::create_dir_all(&self.0)?;
        macro_rules! save {
            ($n:literal,$v:expr) => {{
                let path = self.0.join(concat!($n, ".toml"));
                let text = toml::to_string_pretty(&File {
                    schema_version: 1,
                    data: &$v,
                })?;
                if std::fs::read_to_string(&path).ok().as_deref() != Some(&text) {
                    let mut f = tempfile::NamedTempFile::new_in(&self.0)?;
                    f.write_all(text.as_bytes())?;
                    f.as_file().sync_all()?;
                    f.persist(path).map_err(|e| e.error)?;
                }
            }};
        }
        save!("detectors", c.registry);
        save!("bindings", c.links);
        save!("dashboard", c.dashboard);
        save!("rotation", c.rotation);
        save!("profiles", c.profiles);
        save!("settings", c.settings);
        save!("characters", c.roster);
        save!("roi-templates", c.templates);
        save!("layouts", c.layouts);
        save!("hotkeys", c.hotkeys);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_refresh_limits() {
        let mut config = Config::default();
        config.settings.preview = toml::from_str("fps = 7").unwrap();
        assert_eq!(config.settings.preview.display_fps, 15);
        config.settings.preview.display_fps = 30;
        let restored: Settings =
            toml::from_str(&toml::to_string(&config.settings).unwrap()).unwrap();
        assert_eq!(
            (restored.preview.fps, restored.preview.display_fps),
            (7, 30)
        );
        for invalid in [0, 61] {
            config.settings.preview.display_fps = invalid;
            assert!(config.validate().is_err());
        }
    }
    #[test]
    fn local_lock_precedes_global_across_reload() {
        let mut layout: Layout = toml::from_str("locked = false").unwrap();
        assert!(!layout.effective_locked(false));
        assert!(layout.effective_locked(true));
        let legacy: Layout = toml::from_str("locked = true").unwrap();
        assert!(legacy.effective_locked(false));
        for expected in [false, true] {
            layout.set_locked(expected);
            layout = toml::from_str(&toml::to_string(&layout).unwrap()).unwrap();
            assert_eq!(layout.effective_locked(true), expected);
            assert_eq!(layout.effective_locked(false), expected);
            let mut inherited = layout.clone();
            inherited.inherit_lock();
            let restored: Layout = toml::from_str(&toml::to_string(&inherited).unwrap()).unwrap();
            assert_eq!(restored, Layout::default());
            assert!(restored.effective_locked(true));
            assert!(!restored.effective_locked(false));
        }
    }

    #[test]
    fn shared_plan_keeps_local_calibration_and_overrides() {
        let links = toml::from_str(
            r#"
        [[plans]]
        id="shared"
        detector_id="d"
        name="shared"
        debounce_count=8
        [plans.params]
        threshold=97
        [[bindings]]
        plan_id="shared"
        detector_id="d"
        params={ calibration="left" }
        [[bindings]]
        plan_id="shared"
        detector_id="d"
        overrides=["p:threshold","debounce_count"]
        params={ calibration="right", threshold=42 }
        [[bindings]]
        detector_id="d"
        "#,
        )
        .unwrap();
        let mut c = Config {
            links,
            ..Default::default()
        };
        c.resolve_plans();
        let encoded = toml::to_string(&c.links).unwrap();
        let links: Links = toml::from_str(&encoded).unwrap();
        let b = links.bindings;
        assert_eq!(b[0].params["calibration"], "left");
        assert_eq!(b[1].params["calibration"], "right");
        assert_eq!(b[0].params["threshold"], 97);
        assert_eq!(b[1].params["threshold"], 42);
        assert_eq!(b[0].debounce_count, 8);
        assert_eq!(b[1].debounce_count, 3);
        assert_eq!(
            b[2],
            Binding {
                detector_id: "d".into(),
                ..Default::default()
            }
        );
    }
    #[test]
    fn old_preview_options_are_retired() {
        let settings =
            parse::<Settings>("schema_version=1\n[preview]\nbackend='wgc'\nfps=15\nwidth=420")
                .unwrap();
        assert_eq!(settings.preview.width, 420);
        let saved = toml::to_string(&settings).unwrap();
        assert!(!saved.contains("backend") && settings.preview.fps == 15);
    }
    #[test]
    fn documents_migration() {
        let old = tempfile::tempdir().unwrap();
        let docs = tempfile::tempdir().unwrap();
        let store = Store(docs.path().join("EVE-O Preview RS"));
        let p = old.path().join("settings.toml");
        std::fs::write(&p, "schema_version=1\n[layout]\ngrid_x=16\ngrid_y=8").unwrap();
        store.migrate(old.path()).unwrap();
        assert_eq!(store.load().unwrap().settings.layout.grid_size, 8);
        assert!(p.exists());
        std::fs::write(p, "invalid").unwrap();
        store.migrate(old.path()).unwrap();
        assert!(store.load().is_ok());
    }
    #[test]
    fn migration() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store(dir.path().into());
        for (file, data) in [
            ("settings", "[layout]\ngrid_size=23"),
            ("characters", "cycle_order=['pilot-a']"),
            ("hotkeys", "[global]\nnext_client='Ctrl+Alt+1'"),
        ] {
            std::fs::write(
                dir.path().join(format!("{file}.toml")),
                format!("schema_version=1\n{data}"),
            )
            .unwrap();
        }
        let c = store.load().unwrap();
        assert_eq!(c.settings.layout.grid_size, 23);
        assert!(c.rotation.groups[0].members.is_empty());
        assert_eq!(c.rotation.groups[0].next, "Ctrl+Alt+1");
        assert!(c.hotkeys.global.is_empty());
        store.save(&c).unwrap();
        assert_eq!(store.load().unwrap(), c);
    }
    #[test]
    fn docs_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store(dir.path().into());
        for part in include_str!("../docs/architecture.md")
            .replace("\r\n", "\n")
            .split("### ")
            .skip(1)
        {
            if let Some((name, s)) = part.split_once("\n\n```toml\n") {
                std::fs::write(
                    dir.path().join(name.lines().next().unwrap()),
                    s.split("```").next().unwrap(),
                )
                .unwrap();
            }
        }
        let c = store.load().unwrap();
        assert_eq!(c.profiles.profiles[0].entries.len(), 2);
        assert_eq!(c.rotation.groups[0].members, ["pilot-a"]);
        assert_eq!(c.roster.characters[0].rois[0].id, "cargo-a");
        store.save(&c).unwrap();
        assert_eq!(store.load().unwrap(), c);
    }
    #[test]
    fn bad_config_preserved() {
        let d = tempfile::tempdir().unwrap();
        let s = Store(d.path().into());
        let p = d.path().join("settings.toml");
        for input in [
            "[",
            "schema_version=2",
            "schema_version=1\n[preview]\nwidth=0",
        ] {
            std::fs::write(&p, input).unwrap();
            assert!(s.load().is_err());
            assert_eq!(std::fs::read_to_string(&p).unwrap(), input)
        }
        assert_eq!(
            parse::<Settings>("schema_version=1").unwrap(),
            Settings::default()
        );
    }
}
