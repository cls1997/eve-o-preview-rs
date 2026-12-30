//! Only the separate acceptance build enables this user-triggered test.
use crate::{
    commands,
    platform::{Desktop, WindowEnumerator, permissions},
    runtime::State,
    storage::{Rect, Roi},
};
use parking_lot::Mutex;
use std::{
    fs::File,
    io::Write,
    path::Path,
    sync::{OnceLock, atomic::Ordering},
    thread::sleep,
    time::{Duration, Instant},
};
static LOG: OnceLock<Mutex<File>> = OnceLock::new();
static ACTIVE: Mutex<()> = Mutex::new(());
pub fn init(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    let file = File::create(path.join("acceptance.log"))?;
    let _ = LOG.set(Mutex::new(file));
    record(format!("permissions={}", permissions()));
    Ok(())
}
fn record(line: String) {
    if let Some(log) = LOG.get() {
        let _ = writeln!(log.lock(), "{line}");
    }
}
fn wait(state: &State, ms: u64) -> Result<(), String> {
    for _ in 0..ms.div_ceil(50) {
        if state.stop.load(Ordering::Relaxed) || state.data.lock().paused {
            return Err("已中止".into());
        }
        sleep(Duration::from_millis(50));
    }
    Ok(())
}
fn check(state: &State) -> Result<(), String> {
    let clients = state.data.lock().clients.clone();
    record(format!(
        "permissions={} clients={}",
        permissions(),
        clients.len()
    ));
    if permissions() != 3
        || clients.len() != 2
        || clients
            .iter()
            .any(|c| c.conflict || c.temporary || c.source.minimized)
    {
        return Err("请确认两项权限及两个已登录且未最小化的角色".into());
    }
    for (i, c) in clients.iter().enumerate() {
        record(format!("window={i} {}x{}", c.source.width, c.source.height));
    }
    let mut verified = true;
    for depth in [3, 5] {
        state.data.lock().hidden = true;
        wait(state, 1700)?;
        if clients.iter().any(|c| Desktop::probe(&c.source) != [0; 5]) {
            return Err("切换队列前仍有捕获会话".into());
        }
        Desktop::test_depth(depth);
        record(format!("depth={depth}"));
        state.data.lock().hidden = false;
        wait(state, 2000)?;
        verified &= check_capture(state, &clients, depth)?;
    }
    check_focus(state, &clients)?;
    if !verified {
        return Err("快照、采集尺寸或资源生命周期检查未通过".into());
    }
    Ok(())
}
fn check_capture(
    state: &State,
    clients: &[crate::clients::Client],
    depth: u32,
) -> Result<bool, String> {
    let mut verified = true;
    let initial: Vec<_> = clients.iter().map(|c| Desktop::probe(&c.source)).collect();
    record(format!("initial={initial:?}"));
    {
        let mut m = state.data.lock();
        let pilot = m
            .config
            .roster
            .characters
            .iter_mut()
            .find(|p| p.id == clients[0].id)
            .ok_or("角色不存在")?;
        for i in 0..2 {
            pilot.rois.push(Roi {
                id: format!("probe-{i}"),
                name: format!("ROI {}", i + 1),
                rect: Rect {
                    x: 0.25,
                    y: 0.25 + 0.25 * i as f64,
                    w: 0.1,
                    h: 0.1,
                },
                scale: 0.5,
                ..Default::default()
            });
        }
    }
    wait(state, 3200)?;
    for (i, c) in clients.iter().enumerate() {
        let s = &c.source;
        let token = Desktop::preview_token(s);
        let started = Instant::now();
        let ok = commands::snapshot(state, &s.id, &c.id, Duration::from_secs(4)).is_ok_and(|v| {
            v.len() == 16 + s.width as usize * s.height as usize * 4
                && v[4..8] == s.width.to_le_bytes()
                && v[8..12] == s.height.to_le_bytes()
        });
        verified &= ok;
        record(format!(
            "snapshot={i} ok={ok} ms={}",
            started.elapsed().as_millis()
        ));
        let retained = token != 0 && Desktop::preview_token(s) == token;
        record(format!(
            "native_panel={i} depth={depth} menu_and_subscription={retained}"
        ));
        verified &= retained;
        wait(state, 100)?;
    }
    let mut restore = Instant::now();
    for phase in ["shared", "roi_only", "hidden", "restored"] {
        if phase == "restored" {
            for ms in [1000_u64, 2100] {
                wait(
                    state,
                    ms.saturating_sub(restore.elapsed().as_millis() as u64),
                )?;
                for (index, c) in clients.iter().enumerate() {
                    let (age, draws) = Desktop::draw_progress(&c.source);
                    let elapsed = restore.elapsed().as_millis();
                    let first = if age < 0.0 {
                        -1
                    } else {
                        elapsed as i64 - (age * 1000.0).round() as i64
                    };
                    record(format!(
                        "restore_ms={elapsed} source={index} first_ms={first} draws={draws}"
                    ));
                    if ms == 2100 {
                        verified &= draws > 0;
                    }
                }
            }
        } else {
            wait(state, 2100)?;
        }
        for (index, c) in clients.iter().enumerate() {
            let [w, h, q, changes, roi_drawn] = Desktop::probe(&c.source);
            let [pw, ph, _, _, _] = initial[index];
            let ok = match phase {
                "hidden" => [w, h, q] == [0; 3],
                "shared" | "roi_only" if index == 0 => {
                    q == depth && roi_drawn == 2 && (w, h) == (c.source.width, c.source.height)
                }
                _ => q == depth && w > 0 && h > 0 && (w, h) == (pw, ph) && roi_drawn == 0,
            };
            verified &= ok;
            record(format!(
                "probe={phase} source={index} pixels={w}x{h} depth={q} changes={changes} roi_drawn={roi_drawn} ok={ok}"
            ));
        }
        let mut m = state.data.lock();
        record(format!(
            "phase={phase} streams={} overlays={} stats={:?}",
            m.captures.len(),
            m.bounds.len(),
            clients
                .iter()
                .map(|c| m.captures.get(&c.source.id))
                .collect::<Vec<_>>()
        ));
        let expected = match phase {
            "shared" => 4,
            "roi_only" => 3,
            "hidden" => 0,
            _ => 2,
        };
        verified &= m.bounds.len() == expected && m.captures.len() == expected.min(2);
        let pilot = m
            .config
            .roster
            .characters
            .iter_mut()
            .find(|p| p.id == clients[0].id)
            .ok_or("角色已离线")?;
        match phase {
            "shared" => pilot.preview_enabled = false,
            "roi_only" => m.hidden = true,
            "hidden" => {
                pilot.preview_enabled = true;
                pilot.rois.clear();
                restore = Instant::now();
                m.hidden = false;
            }
            _ => {}
        }
    }
    Ok(verified)
}
fn check_focus(state: &State, clients: &[crate::clients::Client]) -> Result<(), String> {
    for i in 0..20 {
        wait(state, 350)?;
        let c = &clients[i % 2];
        if !state
            .data
            .lock()
            .clients
            .iter()
            .any(|p| p.id == c.id && p.source == c.source && !p.conflict)
        {
            return Err("身份变化，已停止切换".into());
        }
        let start = Instant::now();
        let mut timing = [0; 4];
        let result = Desktop::activate_timed(&c.source, &mut timing);
        let elapsed = start.elapsed().as_millis();
        let [validated, sent, front, fallback] = timing;
        record(format!(
            "timing={i} validated_ms={validated} sent_ms={sent} front_ms={front} ax_return_ms={fallback}"
        ));
        // Re-check after a complete enumeration. A transient activation
        // must not pass if the target disappears on the next polling tick.
        let before = state.data.lock().scans;
        for _ in 0..64 {
            wait(state, 50)?;
            if state.data.lock().scans > before {
                break;
            }
        }
        // Collect a complete interval after each of the first two activations.
        // Preserve the same anonymous source order even when the foreground changes.
        if i < 2 {
            wait(state, 2300)?;
            let m = state.data.lock();
            for (index, client) in clients.iter().enumerate() {
                if let Some(stats) = m.captures.get(&client.source.id) {
                    record(format!("rate_after={i} source={index} {stats}"));
                }
            }
        } else {
            wait(state, 200)?;
        }
        let focus = Desktop::foreground().0 == c.source.handle;
        let (highlight, present, streams) = {
            let m = state.data.lock();
            (
                m.active == c.id,
                m.scans > before
                    && m.clients
                        .iter()
                        .any(|p| p.id == c.id && p.source.handle == c.source.handle),
                m.captures.len(),
            )
        };
        record(format!(
            "switch={i} request={} focus={focus} highlight={highlight} present={present} streams={streams} elapsed_ms={elapsed}",
            result.is_ok()
        ));
        if let Err(error) = result {
            record(format!("switch_error={error}"));
            return Err(error);
        }
        if !focus || !highlight || !present || streams != 2 {
            return Err("扫描后窗口、捕获流、焦点或高亮不一致，已停止".into());
        }
    }
    Ok(())
}
pub fn run(state: State) -> Result<(), String> {
    let _guard = ACTIVE.try_lock().ok_or("验收已在运行")?;
    let (config, hidden) = {
        let mut m = state.data.lock();
        m.error = "正在验收，点击暂停可中止".into();
        let old = (m.config.clone(), m.hidden);
        m.hidden = false;
        old
    };
    let result = check(&state);
    Desktop::test_depth(5);
    record(format!("completed={}", result.is_ok()));
    let mut m = state.data.lock();
    m.config = config;
    m.hidden = hidden;
    m.error = result
        .err()
        .unwrap_or_else(|| "快照、浮窗数量和 20 次焦点检查通过".into());
    Ok(())
}
