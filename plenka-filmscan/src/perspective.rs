// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
//
// The camera model (a rotation K R K^-1, kept centered at the same scale)
// adapted from LightCraft (crates/pipeline/src/transform.rs), under the MIT
// license, Copyright (c) 2026 ArtCraft Team and the LightCraft contributors.
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software; the software is
// provided "as is", without warranty of any kind. The whole text: zone.rs.

//! Converging lines put right (`--perspective`): the scan as a camera
//! turned by a few degrees would have seen it, with the turn of `--angle`
//! and the stretch of `--stretch`, all in one resampling ([`Warp`]).
//!
//! Lengths are in half long edges of the scan, from its center: a
//! correction does not depend on the size of the render.

use crate::frames::Rect;
use crate::simd::{self, versions};
use rayon::prelude::*;

/// The focal length assumed, mm for a long edge of 36 mm.
pub const FOCAL: f64 = 27.0;
/// The focal lengths taken.
pub const FOCALS: std::ops::RangeInclusive<f64> = 12.0..=400.0;
/// The largest tilt either way, degrees.
pub const MAX_TILT: f64 = 45.0;
/// The stretch, percent: half as high to twice as high.
pub const STRETCH: std::ops::RangeInclusive<f64> = -50.0..=100.0;

/// A map of the plane, projective: row-major, applied to (x, y, 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Homography(pub [f64; 9]);

impl Homography {
    pub const IDENTITY: Homography = Homography([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);

    /// Where (`x`, `y`) goes.
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let m = &self.0;
        let d = m[6] * x + m[7] * y + m[8];
        ((m[0] * x + m[1] * y + m[2]) / d, (m[3] * x + m[4] * y + m[5]) / d)
    }

    /// `o` first, then this one.
    pub fn after(&self, o: &Homography) -> Homography {
        let (a, b) = (&self.0, &o.0);
        Homography(std::array::from_fn(|i| (0..3).map(|k| a[i / 3 * 3 + k] * b[k * 3 + i % 3]).sum()))
    }

    fn scale(x: f64, y: f64) -> Homography {
        Homography([x, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 1.0])
    }

    fn moved(x: f64, y: f64) -> Homography {
        Homography([1.0, 0.0, x, 0.0, 1.0, y, 0.0, 0.0, 1.0])
    }

    /// The way back; those made here always have one.
    fn inverse(&self) -> Homography {
        let m = &self.0;
        let minor = |a: usize, b: usize, c: usize, d: usize| m[a] * m[b] - m[c] * m[d];
        let c = [
            minor(4, 8, 5, 7),
            minor(2, 7, 1, 8),
            minor(1, 5, 2, 4),
            minor(5, 6, 3, 8),
            minor(0, 8, 2, 6),
            minor(2, 3, 0, 5),
            minor(3, 7, 4, 6),
            minor(1, 6, 0, 7),
            minor(0, 4, 1, 3),
        ];
        let det = m[0] * c[0] + m[1] * c[3] + m[2] * c[6];
        Homography(c.map(|v| v / det))
    }
}

/// The camera's tilt taken out, in the scan's axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tilt {
    /// Degrees the camera pointed up (towards the scan's top): lines that
    /// meet above are made parallel.
    pub vertical: f64,
    /// Degrees it pointed right.
    pub horizontal: f64,
    /// Its focal length, mm for a long edge of 36 mm.
    pub focal: f64,
}

/// What straightens a picture, in this order: the tilt, the turn about the
/// scan's center, the stretch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Warp {
    /// Degrees, clockwise on the scan.
    pub degrees: f64,
    pub tilt: Option<Tilt>,
    /// Percent added to the height over the width, the area kept.
    pub stretch: f64,
}

impl From<f64> for Warp {
    fn from(degrees: f64) -> Warp {
        Warp { degrees, ..Warp::default() }
    }
}

impl Warp {
    /// Nothing but a turn (or nothing at all): cut by
    /// [`crate::crop::cut_turned`].
    pub fn is_turn(&self) -> bool {
        self.stretch == 0.0 && self.tilt.is_none_or(|t| t.vertical == 0.0 && t.horizontal == 0.0)
    }

    pub fn is_none(&self) -> bool {
        self.is_turn() && self.degrees == 0.0
    }

    /// From the scan to the straightened picture, in half long edges from
    /// the center.
    fn forward(&self) -> Homography {
        let tilt = self.tilt.map_or(Homography::IDENTITY, |t| {
            let ((sv, cv), (sh, ch)) = (t.vertical.to_radians().sin_cos(), t.horizontal.to_radians().sin_cos());
            let f = t.focal / 18.0;
            // About the axis across, then about the upright one.
            let turned = Homography([ch, 0.0, sh, 0.0, 1.0, 0.0, -sh, 0.0, ch]).after(&Homography([1.0, 0.0, 0.0, 0.0, cv, -sv, 0.0, sv, cv]));
            let h = Homography::scale(f, f).after(&turned).after(&Homography::scale(1.0 / f, 1.0 / f));
            // The center where it was, at the scale it had.
            let m = &h.0;
            let (ox, oy) = h.apply(0.0, 0.0);
            let by = |a: f64, g: f64, o: f64| (a - o * g) / m[8];
            let area = by(m[0], m[6], ox) * by(m[4], m[7], oy) - by(m[1], m[7], ox) * by(m[3], m[6], oy);
            let k = 1.0 / area.abs().sqrt();
            Homography::scale(k, k).after(&Homography::moved(-ox, -oy)).after(&h)
        });
        let (s, c) = self.degrees.to_radians().sin_cos();
        let k = (1.0 + self.stretch / 100.0).sqrt();
        Homography::scale(1.0 / k, k).after(&Homography([c, -s, 0.0, s, c, 0.0, 0.0, 0.0, 1.0])).after(&tilt)
    }

    /// From the straightened picture back to the scan, in the units and from
    /// the corner in which the scan's center is at `center` and half its long
    /// edge is `half`.
    pub fn back(&self, center: (f64, f64), half: f64) -> Homography {
        let out = Homography::moved(center.0, center.1).after(&Homography::scale(half, half));
        let into = Homography::scale(1.0 / half, 1.0 / half).after(&Homography::moved(-center.0, -center.1));
        out.after(&self.forward().inverse()).after(&into)
    }

    /// How much a rectangle of the straightened picture, `rect` (left, top,
    /// right, bottom), must be scaled about its center (1 at most) so that it
    /// shows nothing outside of `region` (the same, on the scan), whose
    /// center and half long edge are `center` and `half`. 0 when its center
    /// already does.
    ///
    /// Straight lines stay straight: its four corners within are enough. A
    /// corner within is so for each side a line in the scale, whatever the
    /// perspective: no search.
    pub fn fit_scale(&self, rect: [f64; 4], region: [f64; 4], center: (f64, f64), half: f64) -> f64 {
        if self.is_turn() {
            return crate::crop::turned_fit_scale(rect, region, center, self.degrees);
        }
        let m = self.back(center, half).0;
        let (mx, my) = ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0);
        let (hx, hy) = ((rect[2] - rect[0]) / 2.0, (rect[3] - rect[1]) / 2.0);
        let mut k: f64 = 1.0;
        for (ux, uy) in [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)] {
            // Each at 0 or more, `at` + k `by`, with the divisor's sign known:
            // the two sides of a region hold it above 0.
            for (i, lo, hi) in [(0, region[0], region[2]), (3, region[1], region[3])] {
                let side = |of: f64, sign: f64| {
                    let c = |j: usize| sign * (m[i + j] - of * m[6 + j]);
                    (c(0) * mx + c(1) * my + c(2), c(0) * ux + c(1) * uy)
                };
                for (at, by) in [side(lo, 1.0), side(hi, -1.0)] {
                    if at < 0.0 {
                        return 0.0;
                    }
                    if by < 0.0 {
                        k = k.min(at / -by);
                    }
                }
            }
        }
        k.clamp(0.0, 1.0)
    }
}

/// `r`, a rectangle of the scan (`w` x `h`) straightened by `warp`, shrunk
/// about its center, its proportions kept, until it shows nothing outside of
/// `region` (on the scan as it was).
pub fn fit(r: Rect, region: Rect, w: usize, h: usize, warp: &Warp) -> Rect {
    if warp.is_turn() {
        return crate::crop::fit_turned(r, region, w, h, warp.degrees);
    }
    if r.width == 0 || r.height == 0 {
        return r;
    }
    let edges = |q: Rect| [q.x as f64, q.y as f64, (q.x + q.width) as f64 - 1.0, (q.y + q.height) as f64 - 1.0];
    let (center, half) = pixels(w, h);
    let k = warp.fit_scale(edges(r), edges(region), center, half);
    let width = ((r.width as f64 - 1.0) * k).floor() as usize + 1;
    let height = ((r.height as f64 - 1.0) * k).floor() as usize + 1;
    Rect { x: r.x + (r.width - width) / 2, y: r.y + (r.height - height) / 2, width, height }
}

/// The center of a scan of `w` x `h` pixels, by their numbers, and half its
/// long edge.
fn pixels(w: usize, h: usize) -> ((f64, f64), f64) {
    (((w as f64 - 1.0) / 2.0, (h as f64 - 1.0) / 2.0), w.max(h) as f64 / 2.0)
}

/// The rectangle `r` of the scan's `planes` (`w` x `h`) straightened by
/// `warp`. A turn alone is [`crate::crop::cut_turned`]; else each pixel is
/// read by a bicubic (Catmull-Rom: the stretched parts stay crisp), held
/// between the four pixels around it (no halo, nothing below 0). Outside the
/// scan, its nearest edge pixel.
pub fn cut(planes: &[Vec<f32>], w: usize, h: usize, r: Rect, warp: &Warp) -> Vec<Vec<f32>> {
    if warp.is_turn() {
        return planes.par_iter().map(|p| crate::crop::cut_turned(p, w, h, r, warp.degrees)).collect();
    }
    cut_at(simd::level(), planes, w, h, r, warp)
}

fn cut_at(level: simd::Level, planes: &[Vec<f32>], w: usize, h: usize, r: Rect, warp: &Warp) -> Vec<Vec<f32>> {
    let mut out: Vec<Vec<f32>> = planes.iter().map(|_| vec![0f32; r.width * r.height]).collect();
    if r.width == 0 || r.height == 0 || w == 0 || h == 0 {
        return out;
    }
    let (center, half) = pixels(w, h);
    let m = warp.back(center, half).0;
    // The planes together, as they are read at the same places; by squares, as
    // a row of a picture turned crosses many rows of the scan.
    let mut bands: Vec<Vec<&mut [f32]>> = (0..r.height.div_ceil(BLOCK)).map(|_| Vec::with_capacity(planes.len())).collect();
    for p in &mut out {
        bands.iter_mut().zip(p.chunks_mut(r.width * BLOCK)).for_each(|(band, c)| band.push(c));
    }
    bands.par_iter_mut().enumerate().for_each_init(Block::new, |b, (k, band)| {
        let y0 = k * BLOCK;
        let lines: Vec<(Line, (usize, usize))> = (y0..(y0 + BLOCK).min(r.height))
            .map(|j| {
                let y = (r.y + j) as f64;
                let line = Line { at: [m[1] * y + m[2], m[4] * y + m[5], m[7] * y + m[8]], step: [m[0], m[3], m[6]] };
                let inside = line.inside(r.x, r.width, w, h);
                (line, inside)
            })
            .collect();
        for x0 in (0..r.width).step_by(BLOCK) {
            let x1 = (x0 + BLOCK).min(r.width);
            for (j, (line, (from, to))) in lines.iter().enumerate() {
                // No run across an end of the inside: each is of one kind.
                let (from, to) = ((*from).clamp(x0, x1), (*to).clamp(x0, x1));
                for (x, end, within) in [(x0, from, false), (from, to, true), (to, x1, false)] {
                    if x >= end {
                        continue;
                    }
                    places(level, b, end - x, r.x + x, line.at, line.step, (w - 1) as f64, (h - 1) as f64);
                    for (o, p) in band.iter_mut().zip(planes) {
                        let o = &mut o[j * r.width..][x..end];
                        if within {
                            inner(level, o, p, w, b);
                        } else {
                            b.edge(o, p, w, h);
                        }
                    }
                }
            }
        }
    });
    out
}

/// Pixels worked out together, and the side of the squares.
const BLOCK: usize = 64;

/// A row of the straightened picture on the scan: at column x, (`at` + x
/// `step`), the third dividing the others.
struct Line {
    at: [f64; 3],
    step: [f64; 3],
}

impl Line {
    /// The columns, from `x0` on and of `n`, whose 16 pixels are all in the
    /// scan: one run, as a straight line enters and leaves a rectangle once.
    fn inside(&self, x0: usize, n: usize, w: usize, h: usize) -> (usize, usize) {
        let (mut lo, mut hi) = (x0 as f64, (x0 + n) as f64);
        for (i, size) in [(0, w), (1, h)] {
            // A little within, for the rounding.
            for (of, sign) in [(1.001, 1.0), (size as f64 - 2.001, -1.0)] {
                let (a, b) = (sign * (self.at[i] - of * self.at[2]), sign * (self.step[i] - of * self.step[2]));
                // a + b x >= 0
                if b > 0.0 {
                    lo = lo.max(-a / b);
                } else if b < 0.0 {
                    hi = hi.min(-a / b);
                } else if a < 0.0 {
                    return (0, 0);
                }
            }
        }
        let (lo, hi) = (lo.ceil() as usize - x0, (hi.floor().max(0.0) as usize).saturating_sub(x0).min(n));
        if lo < hi { (lo, hi) } else { (0, 0) }
    }
}

/// Where the pixels of a block are read: the pixel before each, and the four
/// weights across and down.
struct Block {
    x: [i32; BLOCK],
    y: [i32; BLOCK],
    fx: [f32; BLOCK],
    fy: [f32; BLOCK],
    wx: [[f32; 4]; BLOCK],
    wy: [[f32; 4]; BLOCK],
}

impl Block {
    fn new() -> Block {
        Block { x: [0; BLOCK], y: [0; BLOCK], fx: [0.0; BLOCK], fy: [0.0; BLOCK], wx: [[0.0; 4]; BLOCK], wy: [[0.0; 4]; BLOCK] }
    }

    /// [`inner`] near the scan's edges: the pixels outside are the edge's.
    #[cold]
    fn edge(&self, out: &mut [f32], plane: &[f32], w: usize, h: usize) {
        for (i, o) in out.iter_mut().enumerate() {
            let x: [usize; 4] = std::array::from_fn(|k| (self.x[i] + k as i32 - 1).clamp(0, w as i32 - 1) as usize);
            let rows: [[f32; 4]; 4] = std::array::from_fn(|k| {
                let y = (self.y[i] + k as i32 - 1).clamp(0, h as i32 - 1) as usize;
                x.map(|x| plane[y * w + x])
            });
            *o = bicubic(&rows, &self.wx[i], &self.wy[i]);
        }
    }
}

/// Catmull-Rom's weights: of the pixel before, the two around, the one after.
const CUBIC: [[f32; 4]; 4] = [[0.0, 1.0, 0.0, 0.0], [-0.5, 0.0, 0.5, 0.0], [1.0, -2.5, 2.0, -0.5], [-0.5, 1.5, -1.5, 0.5]];

#[inline(always)]
fn cubic(t: f32) -> [f32; 4] {
    let mut w = [0f32; 4];
    for (k, w) in w.iter_mut().enumerate() {
        *w = ((CUBIC[3][k] * t + CUBIC[2][k]) * t + CUBIC[1][k]) * t + CUBIC[0][k];
    }
    w
}

#[inline(always)]
fn bicubic(rows: &[[f32; 4]; 4], wx: &[f32; 4], wy: &[f32; 4]) -> f32 {
    let mut c = [0f32; 4];
    for k in 0..4 {
        c[k] = (rows[0][k] * wy[0] + rows[1][k] * wy[1] + rows[2][k] * wy[2] + rows[3][k] * wy[3]) * wx[k];
    }
    let v = (c[0] + c[2]) + (c[1] + c[3]);
    let least = |a: f32, b: f32| if a < b { a } else { b };
    let most = |a: f32, b: f32| if a > b { a } else { b };
    let ([_, a, b, _], [_, c, d, _]) = (rows[1], rows[2]);
    most(least(v, most(most(a, b), most(c, d))), least(least(a, b), least(c, d)))
}

versions! {
    /// The places of `n` pixels from column `x0` on, held within the scan
    /// (its last pixels `mx`, `my`).
    fn places(b: &mut Block, n: usize, x0: usize, at: [f64; 3], step: [f64; 3], mx: f64, my: f64) {
        let least = |a: f64, b: f64| if a < b { a } else { b };
        let most = |a: f64, b: f64| if a > b { a } else { b };
        let (x, y, fx, fy) = (&mut b.x[..n], &mut b.y[..n], &mut b.fx[..n], &mut b.fy[..n]);
        for i in 0..n {
            let c = x0 as f64 + i as i32 as f64;
            let d = 1.0 / (at[2] + c * step[2]);
            let sx = most(least((at[0] + c * step[0]) * d, mx), 0.0);
            let sy = most(least((at[1] + c * step[1]) * d, my), 0.0);
            // SAFETY: from 0 to the scan's size (a NaN is made its
            // last pixel by `least`), which an `i32` holds: the images are
            // bounded.
            let (ix, iy) = unsafe { (sx.to_int_unchecked::<i32>(), sy.to_int_unchecked::<i32>()) };
            (x[i], y[i]) = (ix, iy);
            (fx[i], fy[i]) = ((sx - ix as f64) as f32, (sy - iy as f64) as f32);
        }
        for (w, t) in b.wx[..n].iter_mut().zip(&b.fx[..n]) {
            *w = cubic(*t);
        }
        for (w, t) in b.wy[..n].iter_mut().zip(&b.fy[..n]) {
            *w = cubic(*t);
        }
    }
}

versions! {
    /// The pixels of a block whose 16 neighbors are all in the scan: four
    /// runs of four, read whole.
    fn inner(out: &mut [f32], plane: &[f32], w: usize, b: &Block) {
        for (i, o) in out.iter_mut().enumerate() {
            let at = (b.y[i] as usize - 1) * w + b.x[i] as usize - 1;
            let four = &plane[at..at + 3 * w + 4];
            let row = |k: usize| -> [f32; 4] { four[k * w..k * w + 4].try_into().expect("four") };
            *o = bicubic(&[row(0), row(1), row(2), row(3)], &b.wx[i], &b.wy[i]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tilt(vertical: f64, horizontal: f64) -> Warp {
        Warp { tilt: Some(Tilt { vertical, horizontal, focal: FOCAL }), ..Warp::default() }
    }

    fn whole(w: usize, h: usize) -> Rect {
        Rect { x: 0, y: 0, width: w, height: h }
    }

    #[test]
    fn there_and_back() {
        let warp = Warp { degrees: 7.0, tilt: Some(Tilt { vertical: 12.0, horizontal: -9.0, focal: 35.0 }), stretch: 20.0 };
        let f = warp.forward();
        let b = f.inverse();
        for (x, y) in [(0.0, 0.0), (0.9, 0.5), (-0.7, 0.6)] {
            let (u, v) = f.apply(x, y);
            let (p, q) = b.apply(u, v);
            assert!((p - x).abs() < 1e-12 && (q - y).abs() < 1e-12);
        }
        // The center stays, at its scale.
        let e = 1e-5;
        let (o, a, d) = (f.apply(0.0, 0.0), f.apply(e, 0.0), f.apply(0.0, e));
        assert!(o.0.abs() < 1e-12 && o.1.abs() < 1e-12);
        assert!((((a.0 * d.1 - a.1 * d.0) / (e * e)).abs() - 1.0).abs() < 1e-3);
    }

    /// A turn alone is what `cut_turned` does of it.
    #[test]
    fn a_turn_goes_the_same_way() {
        let b = Warp::from(10.0).back((50.0, 30.0), 50.0);
        let (s, c) = 10f64.to_radians().sin_cos();
        let (x, y) = b.apply(70.0, 35.0);
        assert!((x - (50.0 + c * 20.0 + s * 5.0)).abs() < 1e-9 && (y - (30.0 - s * 20.0 + c * 5.0)).abs() < 1e-9);
        assert!(Warp::default().is_none() && Warp::from(1.0).is_turn() && !tilt(1.0, 0.0).is_turn());
    }

    /// The posts of a building seen by a camera pointed up meet above: put
    /// upright; and a camera pointed right, the same across.
    #[test]
    fn converging_lines_are_made_parallel() {
        for (v, h) in [(15.0, 0.0), (0.0, 15.0)] {
            let f = tilt(v, h).forward();
            // The lines' meeting point goes to infinity.
            let far = 1.5 / 15f64.to_radians().tan();
            let (px, py) = if v > 0.0 { (0.0, -far) } else { (far, 0.0) };
            for off in [-0.6, 0.5] {
                let on = |t: f64| if v > 0.0 { (off * (1.0 - t), py * t) } else { (px * t, off * (1.0 - t)) };
                let (a, b) = (on(-0.1), on(0.12));
                let (a, b) = (f.apply(a.0, a.1), f.apply(b.0, b.1));
                let across = if v > 0.0 { a.0 - b.0 } else { a.1 - b.1 };
                assert!(across.abs() < 1e-12, "{v} {h}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_fitted_picture_shows_nothing_outside() {
        let (w, h) = (301, 201);
        for warp in [tilt(20.0, 0.0), tilt(-14.0, 25.0), tilt(45.0, 45.0), Warp { degrees: 30.0, stretch: 100.0, ..tilt(10.0, -5.0) }, Warp { stretch: -50.0, ..Warp::default() }, Warp { tilt: Some(Tilt { vertical: 45.0, horizontal: -45.0, focal: 12.0 }), ..Warp::default() }] {
            for region in [whole(w, h), Rect { x: 20, y: 15, width: 250, height: 170 }] {
                let r = fit(region, region, w, h, &warp);
                assert!(r.width > 3 && r.height > 3, "{warp:?}: {r:?}");
                let (center, half) = pixels(w, h);
                let b = warp.back(center, half);
                for (x, y) in [(r.x, r.y), (r.x + r.width - 1, r.y), (r.x, r.y + r.height - 1), (r.x + r.width - 1, r.y + r.height - 1)] {
                    assert!(b.0[6] * x as f64 + b.0[7] * y as f64 + b.0[8] > 0.0);
                    let (sx, sy) = b.apply(x as f64, y as f64);
                    assert!(sx >= region.x as f64 - 0.51 && sx <= (region.x + region.width) as f64 - 0.49, "{warp:?}: {sx}");
                    assert!(sy >= region.y as f64 - 0.51 && sy <= (region.y + region.height) as f64 - 0.49, "{warp:?}: {sy}");
                }
            }
        }
        // Its center outside: nothing of it is left.
        assert_eq!(tilt(5.0, 0.0).fit_scale([0.0, 0.0, 10.0, 10.0], [50.0, 50.0, 90.0, 90.0], (50.0, 50.0), 50.0), 0.0);
    }

    /// Each pixel is what the scan has at its place: a smooth picture is read
    /// back to its rounding, edges included.
    #[test]
    fn a_smooth_picture_is_read_at_its_places() {
        let (w, h) = (240, 160);
        let of = |x: f64, y: f64| (0.5 + 0.3 * (x / 40.0).sin() * (y / 30.0).cos()) as f32;
        let p: Vec<f32> = (0..w * h).map(|i| of((i % w) as f64, (i / w) as f64)).collect();
        let warp = Warp { degrees: 3.0, stretch: 10.0, ..tilt(12.0, -8.0) };
        let r = Rect { x: 11, y: 7, width: 200, height: 140 };
        let out = cut(&[p.clone(), p.iter().map(|v| v * 2.0).collect()], w, h, r, &warp);
        let (center, half) = pixels(w, h);
        let b = warp.back(center, half);
        for y in 0..r.height {
            for x in 0..r.width {
                let (sx, sy) = b.apply((r.x + x) as f64, (r.y + y) as f64);
                let v = out[0][y * r.width + x];
                if sx > 2.0 && sy > 2.0 && sx < w as f64 - 3.0 && sy < h as f64 - 3.0 {
                    assert!((v - of(sx, sy)).abs() < 1.5e-3, "{x} {y}: {v} {}", of(sx, sy));
                }
                assert!((out[1][y * r.width + x] - 2.0 * v).abs() < 1e-5);
            }
        }
    }

    /// A speck does not make a ring darker than the film around it.
    #[test]
    fn a_speck_has_no_halo() {
        let (w, h) = (60, 60);
        let mut p = vec![0.01f32; w * h];
        p[30 * w + 30] = 1.0;
        let out = cut(&[p], w, h, whole(w, h), &tilt(8.0, 5.0));
        assert!(out[0].iter().all(|v| (0.01..=1.0).contains(v)));
        assert!(out[0].iter().any(|v| *v > 0.3));
    }

    #[test]
    fn every_level_and_every_part_is_the_same() {
        let (w, h) = (203, 157);
        let p: Vec<f32> = (0..w * h).map(|i| (i * 7919 % 1009) as f32 / 1009.0).collect();
        // Past the scan's edges too.
        let warp = Warp { degrees: -20.0, ..tilt(25.0, 10.0) };
        let all = whole(w, h);
        let want = cut_at(simd::Level::SCALAR, std::slice::from_ref(&p), w, h, all, &warp);
        for level in simd::available() {
            assert!(cut_at(level, std::slice::from_ref(&p), w, h, all, &warp) == want, "{level}");
        }
        let r = Rect { x: 31, y: 40, width: 90, height: 50 };
        let part = cut(&[p], w, h, r, &warp);
        assert!(part[0] == crate::crop::crop_plane(&want[0], w, r));
    }

    /// The run read without a test: all of it in the scan, and next to all of
    /// what is.
    #[test]
    fn the_inside_is_one_run() {
        let (w, h) = (120, 90);
        let (center, half) = pixels(w, h);
        for warp in [tilt(20.0, 10.0), Warp { degrees: 40.0, ..tilt(-5.0, 3.0) }, Warp { stretch: 50.0, ..Warp::default() }] {
            let m = warp.back(center, half).0;
            for y in 0..h {
                let line = Line { at: [m[1] * y as f64 + m[2], m[4] * y as f64 + m[5], m[7] * y as f64 + m[8]], step: [m[0], m[3], m[6]] };
                let (from, to) = line.inside(0, w, w, h);
                let ok = |x: usize| {
                    let (sx, sy) = Homography(m).apply(x as f64, y as f64);
                    sx >= 1.0 && sy >= 1.0 && sx < w as f64 - 2.0 && sy < h as f64 - 2.0
                };
                assert!((from..to).all(ok), "{warp:?} {y}");
                assert!((0..w).filter(|x| ok(*x)).count() <= to - from + 2, "{warp:?} {y}");
            }
        }
    }

    #[test]
    fn nothing_from_nothing() {
        assert_eq!(cut(&[Vec::new()], 0, 0, whole(0, 0), &tilt(5.0, 0.0)), vec![Vec::<f32>::new()]);
        assert_eq!(fit(whole(0, 0), whole(0, 0), 0, 0, &tilt(5.0, 0.0)), whole(0, 0));
        // A scan smaller than the bicubic: its edges, repeated.
        let out = cut(&[vec![0.25; 4]], 2, 2, whole(2, 2), &tilt(5.0, 0.0));
        assert_eq!(out, vec![vec![0.25; 4]]);
    }
}
