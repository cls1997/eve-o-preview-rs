use super::*;
use crate::pipeline::{Frame, bounds, serial};
struct Stream {
    lease: capture::Lease,
    source: Source,
    fps: u32,
    since: Instant,
}
struct Track {
    binding: Binding,
    source: Source,
    rect: Rect,
    next: Instant,
    seq: u32,
    generation: u32,
}
fn crop(f: &Frame, rect: Rect) -> Option<Arc<Image>> {
    let (_, _, width, height) = bounds(rect, f.width, f.height);
    let packet = f.packet(Some(rect), 0);
    if packet.is_empty() {
        return None;
    }
    let mut gray = Vec::with_capacity(256);
    for y in 0..16 {
        for x in 0..16 {
            let i = 16 + 4 * ((y * height / 16) * width + x * width / 16) as usize;
            gray.push(
                ((packet[i] as u32 * 77 + packet[i + 1] as u32 * 150 + packet[i + 2] as u32 * 29)
                    >> 8) as u8,
            );
        }
    }
    Some(Arc::new(Image {
        packet,
        width,
        height,
        gray,
        timestamp: now().saturating_sub(f.at.elapsed().as_millis() as u64),
        encoded: Default::default(),
    }))
}
pub(super) fn skip(r: &Reading, b: &Binding, img: &Image) -> bool {
    b.gate > 0.
        && r.sent.is_some_and(|t| t.elapsed() < ms(b.heartbeat_ms))
        && !r.metrics.is_empty()
        && r.metrics
            .values()
            .all(|v| v.hits == 0 && !v.current.is_null())
        && r.baseline
            .iter()
            .zip(&img.gray)
            .map(|(a, b)| (*a as f64 - *b as f64).powi(2))
            .sum::<f64>()
            < b.gate * img.gray.len() as f64
}
pub(super) fn enqueue(l: &mut Health, t: Task) {
    if let Some(old) = l.queue.iter_mut().find(|x| x.binding.id == t.binding.id) {
        if !old.debug {
            *old = t
        }
    } else {
        l.queue.push_back(t)
    }
}
pub(super) fn run(state: &State) {
    let mut streams = HashMap::<String, Stream>::new();
    let mut tracks = HashMap::<String, Track>::new();
    let mut retry = HashMap::<String, Instant>::new();
    while !state.stop.load(std::sync::atomic::Ordering::Relaxed) {
        std::thread::sleep(ms(40));
        let (mut config, clients, paused) = {
            let d = state.data.lock();
            if d.config.registry.detectors.is_empty() && streams.is_empty() && tracks.is_empty() {
                drop(d);
                state.monitor.lock().workers.clear();
                continue;
            }
            (d.config.clone(), d.clients.clone(), d.paused)
        };
        let (live, tests) = {
            let mut m = state.monitor.lock();
            m.workers
                .retain(|_, w| config.registry.detectors.contains(&w.config) && w.config.enabled);
            for d in config.registry.detectors.iter().filter(|x| x.enabled) {
                m.workers.entry(d.id.clone()).or_insert_with(|| {
                    let live = Live::default();
                    Worker {
                        config: d.clone(),
                        handle: tokio::spawn(run_worker(d.clone(), live.clone())),
                        live,
                    }
                });
            }
            m.normalize(&mut config);
            let live = m
                .workers
                .iter()
                .filter(|(_, w)| !paused && !m.paused && w.live.lock().pid.is_some())
                .map(|(id, w)| (id.clone(), w.live.clone()))
                .collect::<HashMap<_, _>>();
            (live, m.pending.clone())
        };
        let fps = config.settings.preview.fps;
        let mut needed = HashSet::new();
        let mut active = HashSet::new();
        let mut errors = HashMap::new();
        let mut images = HashMap::new();
        let mut done = HashSet::new();
        for b in &config.links.bindings {
            let debug = tests.contains(&b.id);
            let Some(worker) = live.get(&b.detector_id) else {
                continue;
            };
            if !b.enabled
                && !debug
                && !worker
                    .lock()
                    .queue
                    .iter()
                    .any(|t| t.binding.id == b.id && t.debug)
            {
                continue;
            }
            let Some(c) = clients
                .iter()
                .find(|c| c.id == b.character_id && !c.conflict && !c.source.minimized)
            else {
                continue;
            };
            let s = &c.source;
            let Some(roi) = config
                .roster
                .characters
                .iter()
                .find(|p| p.id == c.id)
                .and_then(|p| p.rois.iter().find(|r| r.id == b.roi_id))
            else {
                continue;
            };
            needed.insert(s.id.clone());
            if streams.get(&s.id).is_some_and(|x| {
                x.source != *s
                    || x.fps != fps
                    || x.lease.finished()
                    || x.lease
                        .slot
                        .read()
                        .as_ref()
                        .map_or(x.since, |f| f.at)
                        .elapsed()
                        > ms(4000)
            }) {
                streams.remove(&s.id);
            }
            if !streams.contains_key(&s.id) {
                if retry.get(&s.id).is_some_and(|t| t.elapsed() < ms(2000)) {
                    errors.insert(b.id.clone(), "等待重试 WGC".to_string());
                    continue;
                }
                match capture::Lease::acquire(state, s, fps) {
                    Ok(lease) => {
                        streams.insert(
                            s.id.clone(),
                            Stream {
                                source: s.clone(),
                                lease,
                                since: Instant::now(),
                                fps,
                            },
                        );
                    }
                    Err(e) => {
                        retry.insert(s.id.clone(), Instant::now());
                        errors.insert(b.id.clone(), e);
                        continue;
                    }
                }
            }
            let Some(f) = streams[&s.id].lease.slot.read().clone() else {
                errors.insert(b.id.clone(), "等待画面".into());
                continue;
            };
            if (f.width, f.height) != (s.width, s.height) || f.at.elapsed() > ms(2000) {
                errors.insert(b.id.clone(), "画面过期或尺寸不符".into());
                continue;
            }
            active.insert(b.id.clone());
            if tracks
                .get(&b.id)
                .is_none_or(|t| t.binding != *b || t.source != *s || t.rect != roi.rect)
            {
                tracks.insert(
                    b.id.clone(),
                    Track {
                        binding: b.clone(),
                        source: s.clone(),
                        rect: roi.rect,
                        next: Instant::now(),
                        seq: 0,
                        generation: serial(),
                    },
                );
            }
            let track = tracks.get_mut(&b.id).unwrap();
            let mut l = worker.lock();
            if l.results
                .get(&b.id)
                .is_none_or(|r| r.generation != track.generation)
            {
                l.queue.retain(|t| t.binding.id != b.id);
                l.results.insert(
                    b.id.clone(),
                    Reading {
                        generation: track.generation,
                        ..Default::default()
                    },
                );
                track.next = Instant::now();
            }
            if !debug && (!b.enabled || track.next > Instant::now() || track.seq == f.seq) {
                continue;
            }
            drop(l);
            let Some(image) = images
                .entry((s.id.clone(), roi.id.clone(), f.seq))
                .or_insert_with(|| crop(&f, roi.rect))
                .clone()
            else {
                continue;
            };
            track.next = Instant::now() + ms(b.interval_ms);
            track.seq = f.seq;
            let mut l = worker.lock();
            l.samples += 1;
            let Some(r) = l.results.get(&b.id) else {
                continue;
            };
            if !debug && skip(r, b, &image) {
                l.skipped += 1;
                l.queue.retain(|t| t.binding.id != b.id || t.debug);
                continue;
            }
            enqueue(
                &mut l,
                Task {
                    binding: b.clone(),
                    generation: track.generation,
                    image,
                    debug,
                },
            );
            if debug {
                done.insert(b.id.clone());
            }
        }
        tracks.retain(|k, _| active.contains(k));
        streams.retain(|k, _| needed.contains(k));
        let mut m = state.monitor.lock();
        m.errors = errors;
        m.pending.retain(|id| {
            !done.contains(id)
                && (!tests.contains(id)
                    || config
                        .links
                        .bindings
                        .iter()
                        .any(|b| b.id == *id && live.contains_key(&b.detector_id)))
        });
        for (id, w) in &m.workers {
            let mut l = w.live.lock();
            let valid = |k: &String| tracks.get(k).is_some_and(|t| t.binding.detector_id == *id);
            l.results.retain(|k, r| valid(k) || r.testing);
            l.queue.retain(|t| valid(&t.binding.id));
            l.debug.retain(|k, _| {
                config
                    .links
                    .bindings
                    .iter()
                    .any(|b| b.id == *k && b.detector_id == *id)
            });
        }
    }
}
