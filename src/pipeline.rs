use crate::storage::Rect;
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};
use std::time::Instant;
#[cfg(any(windows, test))]
pub type Slot = Arc<parking_lot::RwLock<Option<Frame>>>;
pub fn serial() -> u32 {
    static N: AtomicU32 = AtomicU32::new(1);
    N.fetch_add(1, Ordering::Relaxed)
}
#[derive(Clone)]
pub struct Frame {
    pub seq: u32,
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    pub at: Instant,
    pub rgba: Arc<[u8]>,
}
pub fn bounds(r: Rect, w: u32, h: u32) -> (u32, u32, u32, u32) {
    fn axis(x: f64, l: f64, n: u32) -> (u32, u32) {
        let a = ((x * n as f64 + 1e-8).floor() as u32).min(n.saturating_sub(1));
        let b = (((x + l) * n as f64 - 1e-8).ceil() as u32).min(n);
        (a, b.saturating_sub(a).max(1))
    }
    let (x, width) = axis(r.x, r.w, w);
    let (y, height) = axis(r.y, r.h, h);
    (x, y, width, height)
}
impl Frame {
    pub fn packet(&self, rect: Option<Rect>, limit: u32) -> Vec<u8> {
        let (x, y, w, h) = rect.map_or((0, 0, self.width, self.height), |r| {
            bounds(r, self.width, self.height)
        });
        if w == 0
            || h == 0
            || self.stride < self.width as usize * 4
            || self.rgba.len() < self.stride * self.height as usize
        {
            return vec![];
        }
        let width = if limit == 0 { w } else { w.min(limit) };
        let height = (h as u64 * width as u64 / w as u64).max(1) as u32;
        let mut out = Vec::with_capacity(16 + (width * height * 4) as usize);
        for v in [
            self.seq,
            width,
            height,
            self.at.elapsed().as_micros() as u32,
        ] {
            out.extend(v.to_le_bytes())
        }
        for j in 0..height {
            let start = (y + j * h / height) as usize * self.stride + x as usize * 4;
            let row = &self.rgba[start..start + w as usize * 4];
            if width == w {
                out.extend_from_slice(row)
            } else {
                for i in 0..width {
                    let p = (i * w / width * 4) as usize;
                    out.extend_from_slice(&row[p..p + 4])
                }
            }
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact() {
        assert_eq!(
            bounds(
                Rect {
                    x: 0.25,
                    y: 0.5,
                    w: 0.125,
                    h: 0.125
                },
                2560,
                1440
            ),
            (640, 720, 320, 180)
        );
        assert_eq!(
            bounds(
                Rect {
                    x: 0.9,
                    y: 0.9,
                    w: 0.1,
                    h: 0.1
                },
                10,
                10
            ),
            (9, 9, 1, 1)
        );
    }
    #[test]
    fn stride() {
        let f = Frame {
            seq: 1,
            width: 1,
            height: 2,
            stride: 8,
            at: Instant::now(),
            rgba: Arc::from([1, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8, 0, 0, 0, 0]),
        };
        assert_eq!(&f.packet(None, 0)[16..], &[1, 2, 3, 4, 5, 6, 7, 8]);
    }
}
