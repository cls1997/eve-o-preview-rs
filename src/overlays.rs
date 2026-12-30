use crate::{clients::Client, pipeline, platform::*, storage::*};
use std::collections::HashMap;
use tauri::{AppHandle, Manager, Monitor};
#[cfg(windows)]
use tauri::{PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
#[derive(Clone, serde::Serialize)]
pub struct View {
    pub client: String,
    pub source: String,
    pub name: String,
    pub roi: String,
    pub rect: Option<Rect>,
    pub width: u32,
    pub height: u32,
    pub layout: Layout,
    pub locked: bool,
    pub crop: Option<[i32; 4]>,
    pub active: bool,
    pub visible: bool,
    pub settings: Settings,
}
pub fn desired(
    config: &Config,
    clients: &[Client],
    active: &str,
    visible: bool,
) -> HashMap<String, View> {
    let mut result = HashMap::new();
    let s = &config.settings;
    let column = s.preview.width as i32 + 24;
    let row = clients
        .iter()
        .filter(|c| !c.conflict)
        .map(|c| {
            (s.preview.width as f64 * c.source.height as f64 / c.source.width.max(1) as f64).round()
                as i32
                + 8
        })
        .max()
        .unwrap_or(208)
        .max(208);
    for c in clients.iter().filter(|c| !c.conflict) {
        let character = config.roster.characters.iter().find(|p| p.id == c.id);
        let mut push = |roi: Option<&Roi>| {
            let rid = roi.map_or("", |r| r.id.as_str());
            let label = format!("overlay-{}-{}-{}", c.id.len(), c.id, rid);
            let n = result.len() as i32;
            let layout = config
                .layouts
                .overlays
                .iter()
                .find(|l| l.character_id == c.id && l.roi_id == rid)
                .cloned()
                .unwrap_or_else(|| Layout {
                    character_id: c.id.clone(),
                    roi_id: rid.into(),
                    kind: if roi.is_some() { "roi" } else { "preview" }.into(),
                    x: 16 + (n / 4) * column,
                    y: 16 + (n % 4) * row,
                    width: s.preview.width,
                    ..Default::default()
                });
            let (w, h) = (c.source.width, c.source.height);
            let (width, height) = if let Some(r) = roi {
                let (_, _, a, b) = pipeline::bounds(r.rect, w, h);
                (
                    (a as f64 * r.scale).round().max(1.) as u32,
                    (b as f64 * r.scale).round().max(1.) as u32,
                )
            } else {
                (
                    layout.width,
                    (layout.width as f64 * h as f64 / w as f64).round().max(1.) as u32,
                )
            };
            result.insert(
                label,
                View {
                    client: c.id.clone(),
                    source: c.source.id.clone(),
                    name: roi
                        .map_or_else(|| c.name.clone(), |r| format!("{} · {}", c.name, r.name)),
                    roi: rid.into(),
                    rect: roi.map(|r| r.rect),
                    width,
                    height,
                    locked: layout.effective_locked(s.layout.locked),
                    layout,
                    crop: roi.map(|r| {
                        let (x, y, w, h) = pipeline::bounds(r.rect, w, h);
                        [x as i32, y as i32, (x + w) as i32, (y + h) as i32]
                    }),
                    active: c.id == active,
                    visible: visible && !c.source.minimized,
                    settings: s.clone(),
                },
            );
        };
        if character.is_none_or(|p| p.preview_enabled) {
            push(None)
        }
        if let Some(p) = character {
            for r in p.rois.iter().filter(|r| r.enabled) {
                push(Some(r))
            }
        }
    }
    result
}
pub fn monitor_name(m: &Monitor) -> String {
    #[cfg(target_os = "macos")]
    return interaction::display_key(m);
    #[cfg(windows)]
    m.name().cloned().unwrap_or_default()
}
pub fn extent(v: &View, d: f64) -> [i32; 3] {
    let px = |x: i32| (x as f64 * d).round() as i32;

    let (w, h) = if v.rect.is_some() {
        (v.width as i32, v.height as i32)
    } else {
        (px(v.width as i32), px(v.height as i32))
    };
    [
        w,
        h,
        if v.crop.is_none() {
            px(v.settings.highlight.width as i32).min(w.min(h).saturating_sub(1) / 2)
        } else {
            0
        },
    ]
}
pub fn snap(g: &Grid, d: f64, origin: [i32; 2], rect: [i32; 4], others: &[[i32; 4]]) -> [i32; 2] {
    let limit = (g.edge_distance as f64 * d).round() as i64;
    let axis = |i: usize, step: u32| {
        let start = i64::from(rect[i]);
        let len = i64::from(rect[i + 2]);
        let j = 1 - i;
        let mut best = None;
        if g.edge_enabled {
            for other in others {
                let gap = i64::from(rect[j]).max(other[j].into())
                    - (i64::from(rect[j]) + i64::from(rect[j + 2]))
                        .min(i64::from(other[j]) + i64::from(other[j + 2]));
                if gap > limit {
                    continue;
                }
                let a = i64::from(other[i]);
                let b = a + i64::from(other[i + 2]);
                for point in [a - len, b, a, b - len] {
                    let dist = (point - start).abs();
                    if dist <= limit && best.is_none_or(|old: i64| (old - start).abs() > dist) {
                        best = Some(point)
                    }
                }
            }
        }
        let step = if g.grid_enabled && best.is_none() {
            step as f64
        } else {
            1.
        };
        (((best.unwrap_or(start) - i64::from(origin[i])) as f64 / d / step).round() * step) as i32
    };
    [axis(0, g.grid_size), axis(1, g.grid_size)]
}
#[test]
fn snap_axes() {
    let mut g = Grid {
        edge_enabled: true,
        ..Default::default()
    };
    let pos =
        |g: &Grid, others: &[[i32; 4]]| snap(g, 1.5, [-1920, 0], [-1820, 104, 150, 90], others);
    assert_eq!(pos(&g, &[]), [64, 72]);
    assert_eq!(pos(&g, &[[-1664, 50, 100, 200]]), [71, 72]);
    assert_eq!(pos(&g, &[[-1818, 110, 110, 200]]), [68, 73]);
    assert_eq!(pos(&g, &[[-1600, 104, 110, 200]]), [64, 72]);
    g.edge_enabled = false;
    assert_eq!(pos(&g, &[[-1818, 110, 110, 200]]), [64, 72]);
}
// DWM composites above the WebView. Clip both rectangles at the same scale
// so the exposed CSS border masks the original image instead of squeezing it.
fn masked_source([sw, sh]: [i32; 2], [w, h, i]: [i32; 3]) -> [i32; 4] {
    let trim = |src: i32, dst: i32| {
        ((src as f64 * i as f64 / dst.max(1) as f64).round() as i32).min((src - 1).max(0) / 2)
    };
    let (x, y) = (trim(sw, w), trim(sh, h));
    [x, y, sw - x, sh - y]
}

#[test]
fn border_masks_without_rescaling() {
    for i in [0, 1, 4, 16] {
        assert_eq!(
            masked_source([1280, 960], [320, 240, i]),
            [4 * i, 4 * i, 1280 - 4 * i, 960 - 4 * i]
        );
    }
    assert_eq!(
        masked_source([1920, 1080], [400, 225, 5]),
        [24, 24, 1896, 1056]
    );
}

pub struct Host {
    #[cfg(windows)]
    window: WebviewWindow,
    #[cfg(target_os = "macos")]
    window: NativePanel,
    thumb: Option<Thumbnail>,
    source: String,
    pixels: (u32, u32),
    shown: bool,
    crop: Option<[i32; 4]>,
    geometry: Option<[i32; 5]>,
    #[cfg(windows)]
    top: bool,
    caption: Option<(String, f64, i32, i32, i32)>,
    #[cfg(windows)]
    inset: std::sync::Arc<std::sync::atomic::AtomicI32>,
}
impl Drop for Host {
    fn drop(&mut self) {
        self.thumb.take();
        #[cfg(windows)]
        let _ = self.window.destroy();
    }
}
impl Host {
    #[cfg(target_os = "macos")]
    pub fn failed(&self, streams: &HashMap<String, String>) -> bool {
        streams.get(&self.source).is_some_and(|s| s == "failed")
    }
    pub fn bounds(&self) -> Option<[i32; 4]> {
        let [x, y, w, h, _] = self.geometry?;
        self.shown.then_some([x, y, w, h])
    }
    #[cfg(target_os = "macos")]
    pub fn matches(&self, id: isize, source: isize) -> bool {
        self.shown && host_id(&self.window) == id && self.source.parse::<isize>() == Ok(source)
    }
    #[cfg(target_os = "macos")]
    pub fn invalidate_position(&mut self) {
        self.geometry = None;
    }
    pub fn create(_app: &AppHandle, _label: &str) -> Result<Self, String> {
        #[cfg(target_os = "macos")]
        let window = NativePanel::create()?;
        #[cfg(windows)]
        let window =
            WebviewWindowBuilder::new(_app, _label, WebviewUrl::App("index.html?overlay".into()))
                .title("EVE · Preview")
                .decorations(false)
                .resizable(false)
                .shadow(false)
                .skip_taskbar(cfg!(windows))
                .focused(false)
                .focusable(false)
                .visible(false)
                .always_on_top(true)
                .build()
                .map_err(|e| e.to_string())?;
        #[cfg(windows)]
        let inset = std::sync::Arc::new(std::sync::atomic::AtomicI32::new(0));
        #[cfg(windows)]
        {
            let offset = inset.clone();
            let owner = host_id(&window);
            window.on_window_event(move |event| {
                if matches!(event, tauri::WindowEvent::Moved(_)) {
                    follow_label(owner, offset.load(std::sync::atomic::Ordering::Relaxed));
                }
            });
        }
        Ok(Self {
            caption: None,
            #[cfg(windows)]
            inset,
            window,
            thumb: None,
            source: String::new(),
            pixels: (0, 0),
            shown: false,
            crop: None,
            geometry: None,
            #[cfg(windows)]
            top: true,
        })
    }
    pub fn sync(
        &mut self,
        v: &View,
        s: &Source,
        #[cfg(windows)] monitors: &[Monitor],
        #[cfg(target_os = "macos")] monitors: &[interaction::Display],
        menu: bool,
    ) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        let win = &mut self.window;
        #[cfg(windows)]
        let win = &self.window;
        if !v.visible {
            if self.caption.is_some() {
                set_label(win, None, 1., 0)?;
                self.caption = None;
            }
            if self.shown {
                #[cfg(windows)]
                let _ = win.hide();
                #[cfg(target_os = "macos")]
                win.visible(false);
                self.shown = false;
            }
            self.thumb.take();
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        let m = interaction::resolve(monitors, &v.layout.monitor).ok_or("无显示器")?;
        #[cfg(windows)]
        let m = monitors
            .iter()
            .find(|m| monitor_name(m) == v.layout.monitor)
            .or_else(|| monitors.first())
            .ok_or("无显示器")?;
        let d = m.scale_factor();
        let area = m.work_area();
        let px = |x: i32| (x as f64 * d).round() as i32;
        let [w, h, edge] = extent(v, d);
        let x = area.position.x + px(v.layout.x).clamp(0, (area.size.width as i32 - w).max(0));
        let y = area.position.y + px(v.layout.y).clamp(0, (area.size.height as i32 - h).max(0));
        let crop = v.crop.or_else(|| {
            Some(masked_source(
                [s.width as i32, s.height as i32],
                [w, h, edge],
            ))
        });
        let geometry = [x, y, w, h, edge];
        let changed = self.geometry != Some(geometry);
        if self.geometry.is_none_or(|old| old[..4] != geometry[..4]) {
            #[cfg(windows)]
            win.set_position(PhysicalPosition::new(x, y))
                .map_err(|e| e.to_string())?;
            #[cfg(windows)]
            win.set_size(PhysicalSize::new(w as u32, h as u32))
                .map_err(|e| e.to_string())?;
            #[cfg(target_os = "macos")]
            win.frame(geometry, d);
            #[cfg(target_os = "macos")]
            interaction::record(format_args!(
                "frame source={} x={x} y={y} w={w} h={h} scale={d} locked={}",
                s.handle, v.locked
            ));
        }
        #[cfg(target_os = "macos")]
        win.decorate(s.handle, v);
        #[cfg(windows)]
        if self.top != v.settings.preview.always_on_top {
            self.top = !self.top;
            let _ = win.set_always_on_top(self.top);
        }
        if self.source != s.id || self.pixels != (s.width, s.height) {
            self.pixels = (s.width, s.height);
            self.thumb.take();
            self.source = s.id.clone();
        }
        // DWM draws over the WebView. Native AppKit menus need no detachment.
        if cfg!(windows) && menu {
            self.thumb.take();
        } else if changed || self.thumb.is_none() || self.crop != crop {
            if self.thumb.is_none() {
                self.thumb = Some(Thumbnail::attach(
                    host_id(win),
                    s,
                    #[cfg(target_os = "macos")]
                    v.rect.is_none().then_some([w, h]),
                    #[cfg(target_os = "macos")]
                    v.settings.preview.display_fps,
                )?);
                self.caption = None;
            }
            if !self.thumb.as_ref().unwrap().update(w, h, edge, crop) {
                self.thumb.take();
                return Err("预览绘制失败".into());
            }
        }
        #[cfg(target_os = "macos")]
        if let Some(thumb) = &mut self.thumb {
            thumb.limit(v.settings.preview.display_fps);
        }
        self.geometry = Some(geometry);
        self.crop = crop;
        if !self.shown {
            #[cfg(windows)]
            win.show().map_err(|e| e.to_string())?;
            #[cfg(target_os = "macos")]
            win.visible(true);
            self.shown = true;
            // Windows can register a taskbar button when a hidden host is shown again.
            #[cfg(windows)]
            win.set_skip_taskbar(true).map_err(|e| e.to_string())?;
        }
        let caption = (!menu && v.rect.is_none() && v.settings.preview.show_character_name)
            .then(|| (v.name.clone(), d, w, h, edge));
        if self.caption != caption {
            #[cfg(windows)]
            self.inset.store(edge, std::sync::atomic::Ordering::Relaxed);
            set_label(win, caption.as_ref().map(|c| c.0.clone()), d, edge)?;
            self.caption = caption;
        }
        Ok(())
    }
}
pub fn panel(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}
