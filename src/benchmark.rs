#[cfg(feature = "simulator")]
pub fn start(app: tauri::AppHandle, state: crate::runtime::State) {
    use crate::storage::*;
    use std::{thread, time::Duration};
    let Ok(spec) = std::env::var("EVE_BENCH") else {
        return;
    };
    let secs = spec.parse::<u64>().unwrap_or(20).clamp(10, 7200);
    let mut data = state.data.lock();
    data.readonly = true;
    data.config = Config::default();
    data.config.settings.preview.hide_when_inactive = false;
    data.config.settings.preview.always_on_top = false;
    drop(data);
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(3));
        {
            let mut m = state.data.lock();
            for c in &mut m.config.roster.characters {
                for i in 0..2 {
                    c.rois.push(Roi {
                        id: format!("roi-{i}"),
                        name: "test".into(),
                        rect: Rect {
                            x: 0.25,
                            y: if i == 0 { 0.5 } else { 0.1 },
                            w: 0.125,
                            h: 0.125,
                        },
                        ..Default::default()
                    });
                }
            }
        }
        use crate::{
            commands::snapshot,
            platform::{OPEN, STARTS},
        };
        use std::sync::atomic::Ordering::SeqCst;
        thread::sleep(Duration::from_secs(secs));
        let (mut report, target) = {
            let m = state.data.lock();
            (
                format!(
                    "dwm clients={} views={} shown={} sessions={} starts={} error={}\n",
                    m.clients.len(),
                    m.views.len(),
                    m.bounds.len(),
                    OPEN.load(SeqCst),
                    STARTS.load(SeqCst),
                    m.error
                ),
                m.clients.first().cloned(),
            )
        };
        if let Some(c) = target {
            report.push_str(&format!("source={}x{}\n", c.source.width, c.source.height));
            for (label, timeout) in [("snapshot", 4), ("refresh", 4), ("timeout", 0)] {
                let result = snapshot(&state, &c.source.id, &c.id, Duration::from_secs(timeout))
                    .map(|data| data.len());
                report.push_str(&format!(
                    "{label} result={result:?} sessions={} starts={} pending={}\n",
                    OPEN.load(SeqCst),
                    STARTS.load(SeqCst),
                    state.data.lock().captures.len()
                ));
            }
        }
        state.data.lock().hidden = true;
        thread::sleep(Duration::from_secs(2));
        report.push_str(&format!("hidden sessions={}\n", OPEN.load(SeqCst)));
        let _ = std::fs::write(".bench/results.txt", report);
        app.exit(0);
    });
}
