pub mod capture;
mod process;
mod protocol;
mod scheduler;
pub mod window;
use crate::{
    platform::Source,
    runtime::State,
    storage::{Binding, Detector, Rect},
};
use parking_lot::Mutex;
use serde_json::{Value as V, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
type Live = Arc<Mutex<Health>>;
#[derive(Default, serde::Serialize)]
struct Health {
    description: V,
    pid: Option<u32>,
    error: String,
    log: VecDeque<String>,
    requests: u64,
    failures: u64,
    timeouts: u64,
    restarts: u64,
    total_ms: u64,
    skipped: u64,
    samples: u64,
    #[serde(skip)]
    queue: VecDeque<Task>,
    #[serde(skip)]
    results: HashMap<String, Reading>,
    #[serde(skip)]
    debug: HashMap<String, V>,
}
#[derive(Default)]
struct Reading {
    calibration: Option<String>,
    testing: bool,
    generation: u32,
    metrics: HashMap<String, protocol::Metric>,
    last: Option<Instant>,
    error: String,
    baseline: Vec<u8>,
    sent: Option<Instant>,
}
struct Task {
    binding: Binding,
    generation: u32,
    image: Arc<Image>,
    debug: bool,
}
struct Image {
    packet: Vec<u8>,
    width: u32,
    height: u32,
    gray: Vec<u8>,
    timestamp: u64,
    encoded: std::sync::OnceLock<String>,
}
impl Image {
    fn png(&self) -> &str {
        use base64::{Engine, engine::general_purpose::STANDARD};
        self.encoded.get_or_init(|| {
            let mut buf = Vec::new();
            let mut enc = png::Encoder::new(&mut buf, self.width, self.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_compression(png::Compression::Fast);
            enc.write_header()
                .unwrap()
                .write_image_data(&self.packet[16..])
                .unwrap();
            STANDARD.encode(buf)
        })
    }
}
struct Worker {
    config: Detector,
    live: Live,
    handle: tokio::task::JoinHandle<()>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.handle.abort()
    }
}
#[derive(Default)]
pub struct Monitor {
    workers: HashMap<String, Worker>,
    pending: HashSet<String>,
    paused: bool,
    errors: HashMap<String, String>,
}
impl Monitor {
    pub fn normalize(&self, config: &mut crate::storage::Config) {
        if config.links.plans.is_empty() {
            return;
        }
        for (id, w) in &self.workers {
            if config.registry.detectors.contains(&w.config) {
                protocol::apply_scopes(&mut config.links, id, &w.live.lock().description);
            }
        }
        config.resolve_plans();
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
#[tauri::command]
pub fn monitor(state: tauri::State<State>, op: String, id: String) -> Result<V, String> {
    let mut m = state.monitor.lock();
    match op.as_str() {
        "pause" => {
            m.paused = !m.paused;
            return Ok(json!(m.paused));
        }
        "restart" => {
            m.workers.remove(&id);
            return Ok(V::Null);
        }
        "debug" => {
            for w in m.workers.values() {
                if let Some(v) = w.live.lock().debug.get(&id) {
                    return Ok(v.clone());
                }
            }
            return Ok(V::Null);
        }
        "test" => {
            let data = state.data.lock();
            let b = data
                .config
                .links
                .bindings
                .iter()
                .find(|b| b.id == id)
                .ok_or("找不到关联")?;
            let w = m.workers.get(&b.detector_id).ok_or("请先启用检测器")?;
            if m.paused
                || data.paused
                || w.live.lock().pid.is_none()
                || !data
                    .clients
                    .iter()
                    .any(|c| c.id == b.character_id && !c.conflict && !c.source.minimized)
            {
                return Err("请先恢复监控并确认客户端及检测器在线".into());
            }
            w.live.lock().debug.remove(&id);
            m.pending.insert(id);
            return Ok(V::Null);
        }
        "status" => {}
        _ => return Err("未知操作".into()),
    }
    let data = state.data.lock();
    let mut health = json!({});
    let mut values = json!({});
    for (id, w) in &m.workers {
        let l = w.live.lock();
        health[id] = json!(*l);
        for b in data
            .config
            .links
            .bindings
            .iter()
            .filter(|b| b.detector_id == *id)
        {
            if let Some(r) = l.results.get(&b.id) {
                let age = r.last.map(|t| t.elapsed().as_millis() as u64);
                let stale = age.is_some_and(|a| {
                    a > b.heartbeat_ms.max(b.interval_ms) + b.interval_ms + w.config.timeout_ms
                });
                let mut metrics = json!({});
                if !stale && r.error.is_empty() && l.pid.is_some() && !m.paused && !data.paused {
                    for (k, v) in &r.metrics {
                        metrics[k] = v.current.clone()
                    }
                }
                values[&b.id] =
                    json!({"metrics":metrics,"age":age,"error":if stale{"数据过期"}else{&r.error}});
            }
        }
    }
    Ok(json!({"health":health,"values":values,"paused":m.paused,"errors":m.errors}))
}
async fn run_worker(config: Detector, live: Live) {
    let mut failures = 0;
    loop {
        let result = serve(&config, &live, &mut failures).await;
        {
            let mut l = live.lock();
            l.pid = None;
            l.queue.clear();
            l.results.clear();
            l.error = result.unwrap_err();
            l.failures += 1;
            if l.error == "请求超时" {
                l.timeouts += 1
            }
            failures += 1;
            if failures >= 5 {
                l.error.push_str(" · 已停止，请手动重启");
                return;
            }
        }
        tokio::time::sleep(ms(500 << failures)).await;
        live.lock().restarts += 1;
    }
}
async fn serve(config: &Detector, live: &Live, failures: &mut u32) -> Result<(), String> {
    let mut p = process::Process::start(config, live.clone())?;
    let desc = match p.handshake().await {
        Ok(v) => v,
        Err(first) => {
            drop(p);
            p = process::Process::start(config, live.clone())?;
            p.describe(true)
                .await
                .map_err(|err| format!("{first}；v1 重试失败 {err}"))?
        }
    };
    {
        let mut l = live.lock();
        l.description = desc.clone();
        l.pid = p.child.id();
        l.error.clear();
    }
    loop {
        if p.child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Err("进程已退出".into());
        }
        let task = live.lock().queue.pop_front();
        let Some(t) = task else {
            tokio::time::sleep(ms(20)).await;
            continue;
        };
        let b = &t.binding;
        let image = &t.image;
        let params = match protocol::params(&desc, b) {
            Ok(v) => v,
            Err(e) => {
                let mut l = live.lock();
                if let Some(r) = l
                    .results
                    .get_mut(&b.id)
                    .filter(|r| !t.debug && r.generation == t.generation)
                {
                    r.error = e.clone();
                    r.metrics.clear()
                }
                if t.debug {
                    l.debug.insert(b.id.clone(), json!({"error":e}));
                }
                continue;
            }
        };
        let mut req = json!({"type":"detect","request_id":crate::pipeline::serial().to_string(),"timestamp_ms":image.timestamp,"roi_id":b.roi_id,"params":params,"image":{"format":"png_base64","width":image.width,"height":image.height,"data":image.png()}});
        if desc["protocol_version"] == 2 {
            req["protocol_version"] = json!(2);
            req["instance_id"] = json!(format!("{}-{}", t.generation, t.debug));
        }
        {
            let mut l = live.lock();
            let Some(r) = l
                .results
                .get_mut(&b.id)
                .filter(|r| r.generation == t.generation)
            else {
                continue;
            };
            r.testing = t.debug;
            if let Some(field) = desc["calibration"].as_str()
                && req["params"][field].is_string()
            {
                if t.debug {
                    req["debug"] = json!(true);
                }
                if req["params"][field] == ""
                    && let Some(value) = &r.calibration
                {
                    req["params"][field] = json!(value);
                }
            }
            if !t.debug {
                r.baseline = image.gray.clone();
                r.sent = Some(Instant::now());
            }
            l.requests += 1;
        }
        let start = Instant::now();
        let result = p.call(&req).await;
        let mut l = live.lock();
        l.total_ms += start.elapsed().as_millis() as u64;
        if t.debug
            && let Some(r) = l
                .results
                .get_mut(&b.id)
                .filter(|r| r.generation == t.generation)
        {
            r.testing = false;
            l.debug.insert(b.id.clone(),json!({"request":req,"response":result.as_ref().ok(),"error":result.as_ref().err()}));
        }
        let response = result?;
        *failures = 0;
        let Some(r) = l
            .results
            .get_mut(&b.id)
            .filter(|r| r.generation == t.generation)
        else {
            continue;
        };
        if let Err(e) = protocol::validate(&desc, &response) {
            if !t.debug {
                r.metrics.clear();
                r.error = e.clone();
                r.sent = None;
            } else {
                l.debug.get_mut(&b.id).unwrap()["error"] = json!(e)
            }
            l.failures += 1;
            continue;
        }
        if t.debug {
            continue;
        }
        if let Some(field) = desc["calibration"].as_str()
            && req["params"][field] == ""
            && response["calibration"].is_object()
            && response["metrics"].as_array().unwrap().iter().all(|m| {
                m["severity"] != "unknown" && m["confidence"].as_f64().unwrap_or_default() >= 0.5
            })
        {
            let value = response["calibration"].to_string();
            if value.len() <= 8192 {
                r.calibration = Some(value);
            }
        }
        r.error.clear();
        r.last = Some(Instant::now());
        for metric in response["metrics"].as_array().unwrap() {
            let state = r
                .metrics
                .entry(metric["id"].as_str().unwrap().into())
                .or_default();
            state.update(metric, b.debounce_count);
            if state.current.is_object() {
                state.current["sample_ms"] = json!(image.timestamp);
            }
        }
    }
}
pub fn start(state: State) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let _enter = rt.enter();
        scheduler::run(&state);
        state.monitor.lock().workers.clear();
    })
}

#[cfg(test)]
mod tests;
