#[cfg(windows)]
use crate::{clients::role, storage::Rect};
use crate::{pipeline::Slot, platform::*};
use std::time::{Duration, Instant};
#[test]
fn consumers_only_observe_latest_frame() {
    use crate::pipeline::Frame;
    use std::sync::Arc;
    let slot = Slot::default();
    for seq in 1..=20 {
        *slot.write() = Some(Frame {
            seq,
            width: 1,
            height: 1,
            stride: 4,
            rgba: Arc::from([seq as u8, 2, 3, 255]),
            at: Instant::now(),
        });
    }
    let f = slot.read().clone().unwrap();
    assert_eq!(f.seq, 20);
    assert_eq!(&f.packet(None, 0)[16..], &[20, 2, 3, 255]);
}
#[test]
fn independent_layouts_and_one_source() {
    use crate::{clients::refresh, overlays::desired, storage::*};
    let mut c = Config::default();
    let src = Source {
        id: "source".into(),
        title: "EVE - Test".into(),
        width: 2560,
        height: 1440,
        handle: 1,
        minimized: false,
    };
    let clients = refresh(&mut c, vec![src], &mut Default::default());
    for i in 1..=2 {
        c.roster.characters[0].rois.push(Roi {
            id: i.to_string(),
            name: "test".into(),
            scale: i as f64,
            rect: Rect {
                x: 0.25,
                y: 0.5,
                w: 0.125,
                h: 0.125,
            },
            ..Default::default()
        })
    }
    let views = desired(&c, &clients, "pilot-1", true);
    assert_eq!(views.len(), 3);
    assert_eq!(
        views
            .values()
            .filter(|v| v.crop == Some([640, 720, 960, 900]))
            .count(),
        2
    );
    assert_eq!(views.values().filter(|v| v.crop.is_none()).count(), 1);
    for view in views.values() {
        for dpi in [1., 1.25, 1.5, 2.] {
            let mut v = view.clone();
            let size = crate::overlays::extent(&v, dpi);
            v.settings.highlight.width = 16;
            let updated = crate::overlays::extent(&v, dpi);
            assert_eq!(updated[..2], size[..2]);
            if v.crop.is_none() {
                assert_eq!(updated[2], (16. * dpi).round() as i32);
            } else {
                assert_eq!(updated[2], 0);
            }
            if v.roi == "1" {
                assert_eq!(size, [320, 180, 0]);
            }
        }
    }
    assert!(
        views
            .values()
            .all(|v| v.active && v.visible && v.source == "source")
    );
    assert!(
        views
            .values()
            .any(|v| v.roi == "1" && v.width == 320 && v.height == 180)
    );
    assert!(
        views
            .values()
            .any(|v| v.roi == "2" && v.width == 640 && v.height == 360)
    );
    assert!(
        desired(&c, &clients, "", false)
            .values()
            .all(|v| !v.visible && !v.active)
    );
}
#[test]
#[ignore = "explicitly authorized live switching only"]
fn switch_live() {
    use crate::{
        clients::{activate, refresh, target},
        storage::Config,
    };
    assert_eq!(std::env::var("EVE_SWITCH_LIVE").as_deref(), Ok("100"));
    let original = Desktop::foreground().0;
    let mut c = Config::default();
    let clients = refresh(&mut c, Desktop::list(), &mut Default::default());
    assert!(
        clients.len() >= 2
            && clients
                .iter()
                .all(|c| !c.conflict && !c.temporary && !c.source.minimized)
    );
    let mut ok = 0;
    let mut wrong = 0;
    let mut rejected = 0;
    let mut durations = Vec::new();
    println!("live windows={}", clients.len());
    for i in 0..100 {
        let before = Desktop::foreground().0;
        let pos = clients.iter().position(|c| c.source.handle == before);
        let active = pos.map_or("", |p| clients[p].id.as_str());
        let n = clients.len();
        let expected = match i % 3 {
            0 => pos.map_or(0, |p| (p + 1) % n),
            1 => pos.map_or(n - 1, |p| (p + n - 1) % n),
            _ => pos.map_or(0, |p| (p + if n > 2 { 2 } else { 1 }) % n),
        };
        let cmd = match i % 3 {
            0 => "next_client",
            1 => "previous_client",
            _ => clients[expected].id.as_str(),
        };
        assert_eq!(
            target(&clients, cmd, active).unwrap().source.handle,
            clients[expected].source.handle
        );
        let start = Instant::now();
        let activated = activate(&clients, cmd, active);
        let after = Desktop::foreground().0;
        if activated.is_ok()
            && after == clients[expected].source.handle
            && start.elapsed() <= Duration::from_secs(1)
        {
            ok += 1;
            durations.push(start.elapsed().as_millis())
        } else if after != before
            && clients.iter().any(|x| x.source.handle == after)
            && after != clients[expected].source.handle
        {
            wrong += 1
        } else {
            rejected += 1
        }
        if i % 10 == 9 || wrong > 0 {
            println!(
                "attempts={} ok={ok} wrong={wrong} rejected={rejected}",
                i + 1
            );
        }
        if wrong > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    durations.sort();
    if !durations.is_empty() {
        println!("p95_ms={}", durations[durations.len() * 95 / 100]);
    }
    if let Some(s) = clients.iter().find(|c| c.source.handle == original) {
        let _ = Desktop::activate(&s.source);
    }
    assert!(ok >= 99 && wrong == 0);
}
#[test]
#[cfg(windows)]
#[ignore = "requires live EVE clients, no activation or disk capture"]
fn capture_only() {
    let sources = Desktop::list();
    println!(
        "windows={}, parsed={}",
        sources.len(),
        sources.iter().filter(|c| role(&c.title).is_some()).count()
    );
    let mut sessions = vec![];
    for s in &sources {
        println!("{}x{} minimized={}", s.width, s.height, s.minimized);
        if !s.minimized {
            let slot = Slot::default();
            let d = Desktop::start(s, slot.clone(), 10).unwrap();
            sessions.push((d, slot, 0, 0));
        }
    }
    assert!(!sessions.is_empty());
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(12) {
        for (_, slot, prev, count) in &mut sessions {
            if let Some(f) = slot.read().clone()
                && f.seq != *prev
            {
                *prev = f.seq;
                *count += 1;
                let r = Rect {
                    x: 0.25,
                    y: 0.5,
                    w: 0.125,
                    h: 0.125,
                };
                assert!(f.packet(Some(r), 0).len() > 16);
                assert!(f.packet(None, 320).len() > 16);
            }
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    for (d, _, _, n) in &sessions {
        println!("frames={n} finished={}", d.finished());
    }
    assert!(sessions.iter().all(|(_, _, _, n)| *n > 0));
}
