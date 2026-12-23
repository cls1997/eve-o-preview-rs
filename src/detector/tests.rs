use super::*;
use crate::storage::*;
fn fixture() -> Config {
    let mut c = Config::default();
    for name in ["one", "two"] {
        c.registry.detectors.push(Detector {
            id: name.into(),
            name: name.into(),
            command: "uv".into(),
            args: vec!["run".into(), "--offline".into(), "main.py".into()],
            working_directory: format!("{}/detectors/mock", env!("CARGO_MANIFEST_DIR")),
            enabled: true,
            ..Default::default()
        });
    }
    c
}
fn bind(c: &mut Config) {
    for ch in &mut c.roster.characters {
        ch.preview_enabled = false;
        ch.rois.push(Roi {
            id: "sample".into(),
            name: "region".into(),
            enabled: false,
            rect: Rect {
                x: 0.25,
                y: 0.5,
                w: 0.125,
                h: 0.125,
            },
            ..Default::default()
        });
        for d in &c.registry.detectors {
            c.links.bindings.push(Binding {
                id: format!("{}-{}", ch.id, d.id),
                character_id: ch.id.clone(),
                roi_id: "sample".into(),
                detector_id: d.id.clone(),
                interval_ms: 150,
                params: [
                    ("mode".into(), json!("fixed")),
                    ("ratio".into(), json!(80.5)),
                ]
                .into(),
                ..Default::default()
            })
        }
    }
}
#[test]
fn legacy_widths_and_interactive_sizes() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(dir.path().into());
    std::fs::write(
        dir.path().join("dashboard.toml"),
        r#"
schema_version = 1
geometry = [30, 50, 736, 98]
columns = [{id="a",width=140},{id="b",width=155}]
"#,
    )
    .unwrap();
    let mut c = store.load().unwrap();
    let d = &mut c.dashboard;
    assert!(d.auto());
    assert_eq!(d.columns[0].width, 0);
    assert_eq!(d.columns[1].width, 155);
    d.columns[0].width = 140;
    d.manual_resize(420, 110);
    assert!(!d.auto());
    assert_eq!(d.geometry, [30, 50, 420, 110]);
    d.mode = Density::Compact;
    assert!(d.auto());
    d.locked = true;
    d.manual_resize(236, 90);
    assert!(d.auto());
    d.locked = false;
    d.manual_resize(236, 90);
    assert!(!d.auto());
    assert_eq!(d.compact_size, [236, 90]);
    store.save(&c).unwrap();
    assert_eq!(store.load().unwrap().dashboard, c.dashboard);
}
#[test]
fn config_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(dir.path().into());
    assert_eq!(store.load().unwrap().registry.detectors.len(), 0);
    let mut c = fixture();
    for id in ["alice", "bob"] {
        c.roster.characters.push(Character {
            id: id.into(),
            name: id.into(),
            ..Default::default()
        });
    }
    bind(&mut c);
    c.dashboard.geometry = vec![-100, 0, 600, 240];
    let old: Dashboard = toml::from_str(
        r#"[[columns]]
id="ratio"
name="仓库"
width=155"#,
    )
    .unwrap();
    assert_eq!(old.mode, Density::Standard);
    assert_eq!(old.opacity, 92);
    assert_eq!(old.columns[0].width, 155);
    assert_eq!(old.columns[0].compact_width, 0);
    c.dashboard.columns = old.columns;
    c.dashboard.mode = Density::Compact;
    c.dashboard.compact_size = vec![274, 180];
    c.dashboard.visible = true;
    store.save(&c).unwrap();
    assert_eq!(store.load().unwrap(), c);
    c.registry.detectors.clear();
    assert!(c.validate().is_err());
}
fn image() -> Arc<Image> {
    Arc::new(Image {
        packet: vec![0; 20],
        width: 1,
        height: 1,
        gray: vec![0; 256],
        timestamp: now(),
        encoded: Default::default(),
    })
}
#[test]
fn queue_and_gate() {
    let mut h = Health::default();
    for n in 0..10 {
        scheduler::enqueue(
            &mut h,
            Task {
                binding: Binding::default(),
                generation: n,
                image: image(),
                debug: false,
            },
        );
    }
    assert_eq!(h.queue.len(), 1);
    assert_eq!(h.queue[0].generation, 9);
    let mut r = Reading {
        sent: Some(Instant::now()),
        baseline: vec![0; 256],
        ..Default::default()
    };
    let b = Binding::default();
    for n in 1..=3 {
        r.metrics
            .entry("k".into())
            .or_default()
            .update(&json!({"value":"x","confidence":1,"severity":"normal"}), 3);
        assert_eq!(scheduler::skip(&r, &b, &image()), n == 3);
    }
    r.sent = Some(Instant::now() - ms(11000));
    assert!(!scheduler::skip(&r, &b, &image()));
}
#[test]
#[ignore = "requires local uv EVE detector"]
fn calibration_stdio() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let mut config = fixture().registry.detectors.remove(0);
        config.args = vec!["run".into(), "--frozen".into(), "mining.py".into()];
        config.working_directory = format!("{}/detectors/eve", env!("CARGO_MANIFEST_DIR"));
        let live = Live::default();
        let worker = tokio::spawn(run_worker(config, live.clone()));
        for debug in [false, true] {
            let mut packet = vec![0; 16];
            for y in 0i32..60 {
                for x in 0i32..108 {
                    let dx = x % 54 - 27;
                    let color = if !debug && (-3..3).contains(&dx) && (8..11).contains(&y) {
                        [120, 200, 225, 255]
                    } else if dx * dx + (y - 30) * (y - 30) < 144 {
                        [240, 240, 240, 255]
                    } else {
                        [50, 50, 50, 255]
                    };
                    packet.extend(color);
                }
            }
            {
                let mut l = live.lock();
                l.results.entry(String::new()).or_default();
                l.queue.push_back(Task {
                    binding: Binding::default(),
                    generation: 0,
                    debug,
                    image: Arc::new(Image {
                        packet,
                        width: 108,
                        height: 60,
                        gray: vec![],
                        timestamp: 0,
                        encoded: Default::default(),
                    }),
                });
            }
            for _ in 0..200 {
                let ready = if debug {
                    live.lock().debug.contains_key("")
                } else {
                    live.lock().results[""].calibration.is_some()
                };
                if ready {
                    break;
                }
                tokio::time::sleep(ms(25)).await;
            }
            let l = live.lock();
            assert!(l.results[""].calibration.is_some(), "{}", l.error);
            if debug {
                let record = &l.debug[""];
                assert_eq!(record["response"]["metrics"].as_array().unwrap().len(), 1);
                assert_eq!(record["response"]["metrics"][0]["id"], "modules");
                assert_eq!(record["response"]["metrics"][0]["severity"], "critical");
                assert_eq!(record["response"]["calibration"]["circles"][0][2], 21.0);
                assert!(record["response"]["suggestion"]["circles"].is_null());
            }
        }
        worker.abort();
    });
}
#[test]
#[ignore = "requires local uv mock"]
fn mock_stdio() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(mock_session());
}
async fn mock_session() {
    let d = fixture().registry.detectors.remove(0);
    let mut legacy = process::Process::start(&d, Live::default()).unwrap();
    let v1 = legacy.describe(true).await.unwrap();
    assert_eq!(v1["protocol_version"], 1);
    let mut p = process::Process::start(&d, Live::default()).unwrap();
    let desc = p.handshake().await.unwrap();
    assert_eq!(desc["protocol_version"], 2);
    let mut req = json!({"type":"detect","protocol_version":2,"request_id":"1","image":{"format":"png_base64","width":1,"height":1,"data":image().png()},"params":{"mode":"fixed"}});
    let mut old_req = req.clone();
    old_req.as_object_mut().unwrap().remove("protocol_version");
    let old_result = legacy.call(&old_req).await.unwrap();
    protocol::validate(&v1, &old_result).unwrap();
    let mut v = p.call(&req).await.unwrap();
    protocol::validate(&desc, &v).unwrap();
    v["metrics"][1]["value"] = json!(110);
    assert!(protocol::validate(&desc, &v).is_err());
    for mode in ["invalid_json", "wrong_id", "crash"] {
        req["params"]["mode"] = json!(mode);
        assert!(p.call(&req).await.is_err());
    }
    let live = Live::default();
    let worker = tokio::spawn(run_worker(d, live.clone()));
    for _ in 0..100 {
        if live.lock().pid.is_some() {
            break;
        }
        tokio::time::sleep(ms(30)).await;
    }
    let pid = live.lock().pid.unwrap();
    for mode in ["crash", "slow"] {
        let binding = Binding {
            params: [("mode".into(), json!(mode))].into(),
            ..Default::default()
        };
        {
            let mut l = live.lock();
            l.results.insert(String::new(), Reading::default());
            l.queue.push_back(Task {
                binding,
                generation: 0,
                image: image(),
                debug: false,
            });
        }
        let count = if mode == "crash" { 1 } else { 2 };
        for _ in 0..180 {
            let ready = {
                let l = live.lock();
                l.restarts >= count && l.pid.is_some()
            };
            if ready {
                break;
            }
            tokio::time::sleep(ms(40)).await;
        }
        assert_eq!(live.lock().restarts, count);
        assert_ne!(live.lock().pid.unwrap(), pid);
    }
    assert_eq!(live.lock().timeouts, 1);
    worker.abort();
}

#[cfg(feature = "simulator")]
#[test]
#[ignore = "requires PID-filtered simulator windows"]
fn shared_wgc() {
    use crate::{
        platform::{Desktop, OPEN, STARTS, WindowEnumerator},
        runtime::Shared,
    };
    use std::sync::atomic::Ordering::SeqCst;
    assert!(std::env::var("EVE_SIM_PID").is_ok());
    let sources = Desktop::list();
    let count = sources.len();
    assert_eq!(count, 2);
    let dir = tempfile::tempdir().unwrap();
    let state = Shared::new(Store(dir.path().into()));
    let mut config = fixture();
    let clients = crate::clients::refresh(&mut config, sources, &mut HashMap::new());
    bind(&mut config);
    let target = clients[0].clone();
    {
        let mut m = state.data.lock();
        m.clients = clients;
        m.config = config;
        m.hidden = true;
    }
    let handle = start(state.clone());
    let wait = |cond: &dyn Fn() -> bool| {
        for _ in 0..100 {
            if cond() {
                return;
            }
            std::thread::sleep(ms(50))
        }
        panic!(
            "timeout open={} starts={} errors={:?}",
            OPEN.load(SeqCst),
            STARTS.load(SeqCst),
            state.monitor.lock().errors
        )
    };
    wait(&|| {
        let m = state.monitor.lock();
        m.workers.len() == 2
            && m.workers.values().all(|w| {
                let l = w.live.lock();
                l.results.len() == 2
                    && l.results.values().all(|r| {
                        r.metrics
                            .get("indicator")
                            .is_some_and(|v| !v.current.is_null())
                    })
            })
    });
    assert_eq!(OPEN.load(SeqCst), count);
    let data = crate::commands::snapshot(&state, &target.source.id, &target.id, ms(4000)).unwrap();
    assert!(data.len() > 16);
    assert_eq!(STARTS.load(SeqCst), count);
    state.monitor.lock().paused = true;
    wait(&|| OPEN.load(SeqCst) == 0);
    state.monitor.lock().paused = false;
    wait(&|| OPEN.load(SeqCst) == count);
    let clients = std::mem::take(&mut state.data.lock().clients);
    wait(&|| OPEN.load(SeqCst) == 0);
    let key = {
        let mut m = state.data.lock();
        m.clients = clients;
        for b in &mut m.config.links.bindings {
            b.enabled = false
        }
        m.config.links.bindings[0].id.clone()
    };
    state.monitor.lock().pending.insert(key.clone());
    wait(&|| {
        state.monitor.lock().workers["one"]
            .live
            .lock()
            .debug
            .contains_key(&key)
    });
    wait(&|| OPEN.load(SeqCst) == 0);
    let debug = state.monitor.lock().workers["one"].live.lock().debug[&key].clone();
    assert_eq!(debug["response"]["status"], "ok");
    assert_eq!(debug["request"]["image"]["width"], 320);
    state.stop.store(true, SeqCst);
    handle.join().unwrap();
}

#[test]
fn declared_scopes_preserve_local_and_equal_overrides() {
    let mut desc = json!({"type":"description","protocol_version":1,"name":"d","version":"1","parameters":[
 {"id":"a","label":"A","type":"integer","default":2,"scope":"shared"},
 {"id":"b","label":"B","type":"integer","default":2,"scope":"local"},
 {"id":"c","label":"C","type":"integer","default":2}],
 "metrics":[{"id":"m","label":"M","type":"status"}]});
    protocol::describe(&desc).unwrap();
    let mut c = fixture();
    let params = |n| {
        [
            ("a".into(), json!(n)),
            ("b".into(), json!(n)),
            ("c".into(), json!(4)),
        ]
        .into_iter()
        .collect()
    };
    c.links.plans.push(DetectionPlan {
        id: "p".into(),
        detector_id: "one".into(),
        params: params(8),
        ..Default::default()
    });
    c.links.bindings.push(Binding {
        plan_id: "p".into(),
        detector_id: "one".into(),
        params: params(3),
        overrides: vec!["p:a".into(), "p:b".into(), "p:c".into()],
        ..Default::default()
    });
    protocol::apply_scopes(&mut c.links, "one", &desc);
    c.resolve_plans();
    assert!(!c.links.plans[0].params.contains_key("b"));
    assert_eq!(c.links.bindings[0].overrides, ["p:c"]);
    c.links.plans[0].params.insert("c".into(), json!(9));
    c.resolve_plans();
    assert_eq!(
        protocol::params(&desc, &c.links.bindings[0]).unwrap(),
        json!({"a":8,"b":3,"c":4})
    );
    desc["parameters"][0]["scope"] = json!("other");
    assert!(protocol::describe(&desc).is_err());
}
