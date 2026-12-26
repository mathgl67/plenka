// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Planes read between their pixels, bilinear: the deskew's straightening
//! and the turn of `--angle`.
//!
//! The planes of a frame are read at the same places: worked out once for
//! all, many at a time. Under a small angle, neighbors in a row are read
//! from neighbors in a row of the scan: such a run needs no gather, and is
//! read by whole vectors.

use crate::frames::Rect;
use crate::simd::{self, versions, Level};
use rayon::prelude::*;

/// Where a pixel is read.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Way {
    /// The lean taken out: the tangents across and down.
    Lean { th: f64, tv: f64 },
    /// Turned: the sine and the cosine.
    Turn { s: f64, c: f64 },
}

/// The squares a picture is read by, pixels: a row of a turned picture
/// crosses many rows of the scan.
const BLOCK: usize = 128;

/// A run shorter than this is read pixel by pixel.
const RUN: usize = 8;

/// The places of the pixels of a row, in a block: the pixel before each,
/// and how far past it.
struct Places {
    sx: [f64; BLOCK],
    sy: [f64; BLOCK],
    x: [i32; BLOCK],
    y: [i32; BLOCK],
    fx: [f32; BLOCK],
    fy: [f32; BLOCK],
    /// Pixels `from..to`; whether they are read from as many neighbors in a
    /// row, not its last pixel.
    runs: Vec<(usize, usize, bool)>,
}

/// `v` held from 0 to `most`, as `f64::clamp` does (whose check of its
/// bounds keeps a loop from being vectorized).
#[inline(always)]
fn held(v: f64, most: f64) -> f64 {
    let v = if v < 0.0 { 0.0 } else { v };
    if v > most { most } else { v }
}

versions! {
    /// The `n` pixels from column `x0` on of row `y`, the lean taken out of
    /// a scan whose last pixel is (`mx`, `my`).
    fn lean(p: &mut Places, n: usize, x0: usize, y: usize, th: f64, tv: f64, mx: f64, my: f64) {
        let (cx, dy) = (mx / 2.0, y as f64 - my / 2.0);
        let (sx, sy) = (&mut p.sx[..n], &mut p.sy[..n]);
        for i in 0..n {
            // Where an output pixel was: further left lower down by the
            // vertical lean, lower further right by the horizontal one.
            let x = x0 as f64 + i as i32 as f64;
            sx[i] = held(x - tv * dy, mx);
            sy[i] = held(y as f64 + th * (x - cx), my);
        }
    }
}

versions! {
    /// The same for a turn: turned back about the scan's centre.
    fn turn(p: &mut Places, n: usize, x0: usize, y: usize, s: f64, c: f64, mx: f64, my: f64) {
        let (cx, cy) = (mx / 2.0, my / 2.0);
        let dy = y as f64 - cy;
        let (sx, sy) = (&mut p.sx[..n], &mut p.sy[..n]);
        for i in 0..n {
            let dx = x0 as f64 + i as i32 as f64 - cx;
            sx[i] = held(cx + c * dx + s * dy, mx);
            sy[i] = held(cy - s * dx + c * dy, my);
        }
    }
}

versions! {
    /// The places cut into the pixel before and what is past it.
    fn split(p: &mut Places, n: usize) {
        let (sx, sy) = (&p.sx[..n], &p.sy[..n]);
        let (x, y, fx, fy) = (&mut p.x[..n], &mut p.y[..n], &mut p.fx[..n], &mut p.fy[..n]);
        for i in 0..n {
            // SAFETY: `held` within the scan, whose sides an `i32` holds
            // (`resampled` checks it); its angles are finite.
            let (ix, iy) = unsafe { (sx[i].to_int_unchecked::<i32>(), sy[i].to_int_unchecked::<i32>()) };
            (x[i], y[i]) = (ix, iy);
            (fx[i], fy[i]) = ((sx[i] - ix as f64) as f32, (sy[i] - iy as f64) as f32);
        }
    }
}

versions! {
    /// A run: `top` and `bottom` the two rows read, a pixel more than `out`.
    fn along(out: &mut [f32], top: &[f32], bottom: &[f32], fx: &[f32], fy: &[f32]) {
        let n = out.len();
        let (t0, t1, b0, b1) = (&top[..n], &top[1..n + 1], &bottom[..n], &bottom[1..n + 1]);
        let (fx, fy) = (&fx[..n], &fy[..n]);
        for i in 0..n {
            let t = t0[i] * (1.0 - fx[i]) + t1[i] * fx[i];
            let b = b0[i] * (1.0 - fx[i]) + b1[i] * fx[i];
            out[i] = t * (1.0 - fy[i]) + b * fy[i];
        }
    }
}

impl Places {
    fn new() -> Places {
        Places { sx: [0.0; BLOCK], sy: [0.0; BLOCK], x: [0; BLOCK], y: [0; BLOCK], fx: [0.0; BLOCK], fy: [0.0; BLOCK], runs: Vec::new() }
    }

    /// The `n` pixels from column `x0` on of row `y`, of a scan `w` x `h`.
    #[allow(clippy::too_many_arguments)]
    fn find(&mut self, level: Level, way: Way, n: usize, x0: usize, y: usize, w: usize, h: usize) {
        let (mx, my) = (w as f64 - 1.0, h as f64 - 1.0);
        match way {
            Way::Lean { th, tv } => lean(level, self, n, x0, y, th, tv, mx, my),
            Way::Turn { s, c } => turn(level, self, n, x0, y, s, c, mx, my),
        }
        split(level, self, n);
        self.runs.clear();
        let mut from = 0;
        while from < n {
            let (x, y) = (self.x[from], self.y[from]);
            let mut to = from + 1;
            while to < n && self.y[to] == y && self.x[to] == x + (to - from) as i32 {
                to += 1;
            }
            // The scan's last column has no neighbor after it.
            let whole = to - from >= RUN && x as usize + (to - from) < w;
            match self.runs.last_mut() {
                Some(last) if !whole && !last.2 => last.1 = to,
                _ => self.runs.push((from, to, whole)),
            }
            from = to;
        }
    }

    fn read(&self, level: Level, out: &mut [f32], plane: &[f32], w: usize, h: usize) {
        for &(from, to, whole) in &self.runs {
            if whole {
                let (x, y) = (self.x[from] as usize, self.y[from] as usize);
                let row = |y: usize| &plane[y * w + x..y * w + x + to - from + 1];
                along(level, &mut out[from..to], row(y), row((y + 1).min(h - 1)), &self.fx[from..to], &self.fy[from..to]);
            } else {
                for i in from..to {
                    let (x0, y0) = (self.x[i] as usize, self.y[i] as usize);
                    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1) * w);
                    let (y0, fx, fy) = (y0 * w, self.fx[i], self.fy[i]);
                    let top = plane[y0 + x0] * (1.0 - fx) + plane[y0 + x1] * fx;
                    let bottom = plane[y1 + x0] * (1.0 - fx) + plane[y1 + x1] * fx;
                    out[i] = top * (1.0 - fy) + bottom * fy;
                }
            }
        }
    }
}

/// The rectangle `r` of the scan's `planes` (`w` x `h`) read by `way`;
/// outside the scan, its nearest edge pixel.
pub(crate) fn resampled(planes: &[&[f32]], w: usize, h: usize, r: Rect, way: Way) -> Vec<Vec<f32>> {
    resampled_at(simd::level(), planes, w, h, r, way)
}

fn resampled_at(level: Level, planes: &[&[f32]], w: usize, h: usize, r: Rect, way: Way) -> Vec<Vec<f32>> {
    let mut out: Vec<Vec<f32>> = planes.iter().map(|_| vec![0f32; r.width * r.height]).collect();
    if r.width == 0 || r.height == 0 || w == 0 || h == 0 {
        return out;
    }
    assert!(w.max(h) < i32::MAX as usize, "a scan of {w} x {h}");
    let mut bands: Vec<Vec<&mut [f32]>> = (0..r.height.div_ceil(BLOCK)).map(|_| Vec::with_capacity(planes.len())).collect();
    for p in &mut out {
        bands.iter_mut().zip(p.chunks_mut(r.width * BLOCK)).for_each(|(band, c)| band.push(c));
    }
    bands.par_iter_mut().enumerate().for_each_init(Places::new, |p, (k, band)| {
        let y0 = k * BLOCK;
        for x0 in (0..r.width).step_by(BLOCK) {
            let n = BLOCK.min(r.width - x0);
            for j in 0..BLOCK.min(r.height - y0) {
                p.find(level, way, n, r.x + x0, r.y + y0 + j, w, h);
                for (o, plane) in band.iter_mut().zip(planes) {
                    p.read(level, &mut o[j * r.width + x0..][..n], plane, w, h);
                }
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As it was read before: each pixel alone.
    fn plain(plane: &[f32], w: usize, h: usize, r: Rect, way: Way) -> Vec<f32> {
        let (cx, cy) = ((w as f64 - 1.0) / 2.0, (h as f64 - 1.0) / 2.0);
        (0..r.width * r.height)
            .map(|i| {
                let (x, y) = (r.x + i % r.width, r.y + i / r.width);
                let (dx, dy) = (x as f64 - cx, y as f64 - cy);
                let (sx, sy) = match way {
                    Way::Lean { th, tv } => (x as f64 - tv * dy, y as f64 + th * dx),
                    Way::Turn { s, c } => (cx + c * dx + s * dy, cy - s * dx + c * dy),
                };
                let (sx, sy) = (sx.clamp(0.0, w as f64 - 1.0), sy.clamp(0.0, h as f64 - 1.0));
                let (x0, y0) = (sx as usize, sy as usize);
                let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
                let (fx, fy) = ((sx - x0 as f64) as f32, (sy - y0 as f64) as f32);
                let top = plane[y0 * w + x0] * (1.0 - fx) + plane[y0 * w + x1] * fx;
                let bottom = plane[y1 * w + x0] * (1.0 - fx) + plane[y1 * w + x1] * fx;
                top * (1.0 - fy) + bottom * fy
            })
            .collect()
    }

    #[test]
    fn every_level_reads_as_pixel_by_pixel() {
        for (w, h) in [(1, 1), (5, 300), (300, 7), (331, 270)] {
            let a: Vec<f32> = (0..w * h).map(|i| (i as f32 * 0.37).sin()).collect();
            let b: Vec<f32> = a.iter().map(|v| 1.0 - v).collect();
            let whole = Rect { x: 0, y: 0, width: w, height: h };
            let part = Rect { x: w / 5, y: h / 3, width: w - w / 5, height: h - h / 3 };
            let turn = |d: f64| Way::Turn { s: d.to_radians().sin(), c: d.to_radians().cos() };
            for way in [Way::Lean { th: 0.0, tv: 0.0 }, Way::Lean { th: 0.01, tv: -0.004 }, Way::Lean { th: -0.05, tv: 0.05 }, turn(0.3), turn(-1.5), turn(12.0), turn(-45.0)] {
                for r in [whole, part] {
                    let want = [plain(&a, w, h, r, way), plain(&b, w, h, r, way)];
                    for l in simd::available() {
                        assert_eq!(resampled_at(l, &[&a, &b], w, h, r, way), want, "{w} x {h}, {way:?}, {l}");
                    }
                }
            }
        }
    }
}
