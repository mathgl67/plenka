// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
//
// The camera model (a rotation K R K^-1, kept at the same scale) and the
// correction by lines drawn adapted from LightCraft
// (crates/pipeline/src/transform.rs, upright.rs), under the MIT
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

    /// Whether (`x`, `y`) is well in front of the camera, compared with
    /// `of`: elsewhere it goes nowhere to be drawn.
    pub fn ahead(&self, x: f64, y: f64, of: (f64, f64)) -> bool {
        let d = |x: f64, y: f64| self.0[6] * x + self.0[7] * y + self.0[8];
        d(x, y) > 0.05 * d(of.0, of.1)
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
    pub fn inverse(&self) -> Homography {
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

    /// From a scan of `size` (any unit) to the straightened picture, both
    /// from the scan's corner: what is seen of it stays in the middle, a
    /// tilt alone would push it past an edge.
    pub fn onto(&self, size: (f64, f64)) -> Homography {
        let half = size.0.max(size.1) / 2.0;
        let mut f = self.forward();
        if !self.is_turn() {
            // The largest picture of the scan's proportions, in the middle.
            let all = [-size.0 / 2.0 / half, -size.1 / 2.0 / half, size.0 / 2.0 / half, size.1 / 2.0 / half];
            let (_, at) = largest(&f.inverse().0, all, all, None);
            f = Homography::moved(-at.0, -at.1).after(&f);
        }
        let out = Homography::moved(size.0 / 2.0, size.1 / 2.0).after(&Homography::scale(half, half));
        let into = Homography::scale(1.0 / half, 1.0 / half).after(&Homography::moved(-size.0 / 2.0, -size.1 / 2.0));
        out.after(&f).after(&into)
    }

    /// The way back from [`Warp::onto`].
    pub fn back(&self, size: (f64, f64)) -> Homography {
        self.onto(size).inverse()
    }

    /// `rect` (left, top, right, bottom) of the straightened scan of `size`,
    /// smaller, its proportions kept, until it shows nothing outside of
    /// `region` (the same, on the scan as it was). About its center; or,
    /// `free` and the perspective changed, moved too, as little as gives the
    /// largest one, within the scan's size. Nothing is left of it (a point)
    /// when what it is about is already outside.
    ///
    /// Straight lines stay straight: its four corners within are enough.
    pub fn fitted(&self, rect: [f64; 4], region: [f64; 4], size: (f64, f64), free: bool) -> [f64; 4] {
        let center = ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0);
        let half = ((rect[2] - rect[0]) / 2.0, (rect[3] - rect[1]) / 2.0);
        let (k, at) = if self.is_turn() {
            (crate::crop::turned_fit_scale(rect, region, (size.0 / 2.0, size.1 / 2.0), self.degrees), center)
        } else {
            let m = self.back(size).0;
            match free {
                true => largest(&m, rect, region, Some(size)),
                false => (about(&m, center, half, region), center),
            }
        };
        [at.0 - k * half.0, at.1 - k * half.1, at.0 + k * half.0, at.1 + k * half.1]
    }
}

/// What holds the corners of a rectangle centered on (x, y), of half size k
/// times `half`, within `region` once taken back by `m`: each
/// `[a, b, c, d]`, a x + b y + c k + d at 0 or more. The divisor's sign is
/// known (two sides of a region hold it above 0), so these are flat: no
/// search in what follows.
fn sides(m: &[f64; 9], half: (f64, f64), region: [f64; 4]) -> [[f64; 4]; 16] {
    let corners = [(-half.0, -half.1), (half.0, -half.1), half, (-half.0, half.1)];
    std::array::from_fn(|n| {
        let (ux, uy) = corners[n / 4];
        let side = n % 4;
        let (row, sign) = (side % 2 * 3, if side < 2 { 1.0 } else { -1.0 });
        let [a, b, d] = std::array::from_fn(|j| sign * (m[row + j] - region[side] * m[6 + j]));
        [a, b, a * ux + b * uy, d]
    })
}

/// How large a rectangle centered on `at` may be (1 at most).
fn about(m: &[f64; 9], at: (f64, f64), half: (f64, f64), region: [f64; 4]) -> f64 {
    let mut k: f64 = 1.0;
    for [a, b, c, d] in sides(m, half, region) {
        let room = a * at.0 + b * at.1 + d;
        if room < 0.0 {
            return 0.0;
        }
        if c < 0.0 {
            k = k.min(room / -c);
        }
    }
    k.clamp(0.0, 1.0)
}

/// The largest rectangle of `rect`'s proportions, no larger, within `region`
/// (and within `size`, if given), and its center: the nearest to `rect`'s, on
/// the way to the middle of all those that are as large.
fn largest(m: &[f64; 9], rect: [f64; 4], region: [f64; 4], size: Option<(f64, f64)>) -> (f64, (f64, f64)) {
    let center = ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0);
    let half = ((rect[2] - rect[0]) / 2.0, (rect[3] - rect[1]) / 2.0);
    let mut all = sides(m, half, region).to_vec();
    if let Some((w, h)) = size {
        all.extend([[1.0, 0.0, -half.0, 0.0], [0.0, 1.0, -half.1, 0.0], [-1.0, 0.0, -half.0, w], [0.0, -1.0, -half.1, h]]);
    }
    // As long as each other, for one tolerance; counted from the center.
    for c in &mut all {
        c[3] += c[0] * center.0 + c[1] * center.1;
        let long = c[0].hypot(c[1]).max(1e-300);
        *c = c.map(|v| v / long);
    }
    all.push([0.0, 0.0, -1.0, 1.0]);
    let slack = 1e-9 * (half.0 + half.1).max(1e-9);
    let ok = |x: f64, y: f64, k: f64| all.iter().all(|c| c[0] * x + c[1] * y + c[2] * k + c[3] >= -slack);
    // The largest is at a corner of what they enclose, where three meet.
    let (mut best, mut x, mut y) = (0.0, (0.0, 0.0), (0.0, 0.0));
    for (i, a) in all.iter().enumerate() {
        for (j, b) in all[..i].iter().enumerate() {
            let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            for c in &all[..j] {
                let det = n[0] * c[0] + n[1] * c[1] + n[2] * c[2];
                if det.abs() < 1e-12 {
                    continue;
                }
                let (p, q) = ([b[1] * c[2] - b[2] * c[1], b[2] * c[0] - b[0] * c[2], b[0] * c[1] - b[1] * c[0]], [c[1] * a[2] - c[2] * a[1], c[2] * a[0] - c[0] * a[2], c[0] * a[1] - c[1] * a[0]]);
                let v: [f64; 3] = std::array::from_fn(|t| -(a[3] * p[t] + b[3] * q[t] + c[3] * n[t]) / det);
                if v[2] < best - 1e-9 || !ok(v[0], v[1], v[2]) {
                    continue;
                }
                if v[2] > best + 1e-9 {
                    (best, x, y) = (v[2], (v[0], v[0]), (v[1], v[1]));
                } else {
                    (x, y) = ((x.0.min(v[0]), x.1.max(v[0])), (y.0.min(v[1]), y.1.max(v[1])));
                }
            }
        }
    }
    let to = ((x.0 + x.1) / 2.0, (y.0 + y.1) / 2.0);
    // From the center there: how far along until all hold.
    let mut t: f64 = 0.0;
    for c in &all {
        let (from, by) = (c[2] * best + c[3], c[0] * to.0 + c[1] * to.1);
        if from < -slack && by > 0.0 {
            t = t.max(-from / by);
        }
    }
    let t = t.min(1.0);
    (best.clamp(0.0, 1.0), (center.0 + t * to.0, center.1 + t * to.1))
}

/// `r`, a rectangle of the scan (`w` x `h`) straightened by `warp`, made
/// smaller until it shows nothing outside of `region` (on the scan as it
/// was): about its center, or `free` to move ([`Warp::fitted`]).
pub fn fit(r: Rect, region: Rect, w: usize, h: usize, warp: &Warp, free: bool) -> Rect {
    if warp.is_turn() {
        return crate::crop::fit_turned(r, region, w, h, warp.degrees);
    }
    if r.width == 0 || r.height == 0 {
        return r;
    }
    // By the pixels' centers.
    let edges = |q: Rect| [q.x as f64 + 0.5, q.y as f64 + 0.5, (q.x + q.width) as f64 - 0.5, (q.y + q.height) as f64 - 0.5];
    let [x0, y0, x1, y1] = warp.fitted(edges(r), edges(region), (w as f64, h as f64), free);
    let long = |a: f64, b: f64, n: usize| ((b - a + 1e-6).floor() as usize + 1).min(n);
    let (width, height) = (long(x0, x1, r.width), long(y0, y1, r.height));
    let place = |a: f64, b: f64, n: usize, size: usize| (((a + b) / 2.0 - n as f64 / 2.0).round().max(0.0) as usize).min(size - n);
    Rect { x: place(x0, x1, width, w), y: place(y0, y1, height, h), width, height }
}

/// From the pixels, by their numbers, of a scan of `w` x `h` straightened by
/// `warp` back to the scan's.
fn pixels_back(w: usize, h: usize, warp: &Warp) -> [f64; 9] {
    Homography::moved(-0.5, -0.5).after(&warp.back((w as f64, h as f64))).after(&Homography::moved(0.5, 0.5)).0
}

/// The rectangle `r` of the scan's `planes` (`w` x `h`) straightened by
/// `warp`. A turn alone is [`crate::crop::cut_turned`]; else each pixel is
/// read by a bicubic (Catmull-Rom: the stretched parts stay crisp), held
/// between the four pixels around it (no halo, nothing below 0). Outside the
/// scan, its nearest edge pixel.
pub fn cut(planes: &[Vec<f32>], w: usize, h: usize, r: Rect, warp: &Warp) -> Vec<Vec<f32>> {
    if warp.is_turn() {
        let planes: Vec<&[f32]> = planes.iter().map(|p| &p[..]).collect();
        return crate::crop::cut_turned_all(&planes, w, h, r, warp.degrees);
    }
    cut_at(simd::level(), planes, w, h, r, warp)
}

fn cut_at(level: simd::Level, planes: &[Vec<f32>], w: usize, h: usize, r: Rect, warp: &Warp) -> Vec<Vec<f32>> {
    let mut out: Vec<Vec<f32>> = planes.iter().map(|_| vec![0f32; r.width * r.height]).collect();
    if r.width == 0 || r.height == 0 || w == 0 || h == 0 {
        return out;
    }
    let m = pixels_back(w, h, warp);
    // The planes together, as they are read at the same places; by squares, as
    // a row of a picture turned crosses many rows of the scan.
    let mut bands: Vec<Vec<&mut [f32]>> = (0..r.height.div_ceil(BLOCK)).map(|_| Vec::with_capacity(planes.len())).collect();
    for p in &mut out {
        bands.iter_mut().zip(p.chunks_mut(r.width * BLOCK)).for_each(|(band, c)| band.push(c));
    }
    bands.par_iter_mut().enumerate().for_each_init(Block::new, |b, (k, band)| {
        let y0 = k * BLOCK;
        let lines: Vec<(Row, (usize, usize))> = (y0..(y0 + BLOCK).min(r.height))
            .map(|j| {
                let y = (r.y + j) as f64;
                let line = Row { at: [m[1] * y + m[2], m[4] * y + m[5], m[7] * y + m[8]], step: [m[0], m[3], m[6]] };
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

/// Most lines drawn on a picture.
pub const MAX_LINES: usize = 4;

/// A line drawn along what should be upright or level: its ends, mm on the
/// scan (straightened by `--deskew`, not by a [`Warp`]).
pub type Line = ((f64, f64), (f64, f64));

/// Lines as [`lines_text`] writes them: `x,y,x,y;…`.
pub fn parse_lines(s: &str) -> Result<Vec<Line>, String> {
    let lines: Vec<Line> = s
        .split(';')
        .filter(|l| !l.trim().is_empty())
        .take(MAX_LINES + 1)
        .map(|l| match crate::zone::places(l)?[..] {
            [a, b, c, d] => Ok(((a, b), (c, d))),
            _ => Err("a line is x,y,x,y in mm".to_string()),
        })
        .collect::<Result<_, String>>()?;
    if lines.len() > MAX_LINES { Err(format!("at most {MAX_LINES} lines")) } else { Ok(lines) }
}

pub fn lines_text(lines: &[Line]) -> String {
    let mm = crate::zone::mm;
    lines.iter().map(|(a, b)| format!("{},{},{},{}", mm(a.0), mm(a.1), mm(b.0), mm(b.1))).collect::<Vec<_>>().join(";")
}

/// The tilt and the turn that make `lines`, on a scan of `size` (mm),
/// upright or level, each as it is nearer to: two of a kind are made
/// parallel, one alone is only turned; with two of each, the focal length
/// they tell. `Err`: more than is corrected ([`MAX_TILT`]), or no line.
pub fn of_lines(lines: &[Line], size: (f64, f64)) -> Result<Warp, TooStrong> {
    let half = size.0.max(size.1) / 2.0;
    let on = |p: (f64, f64)| [(p.0 - size.0 / 2.0) / half, (p.1 - size.1 / 2.0) / half, 1.0];
    // Each as the plane through the camera, its length as its weight.
    let (mut upright, mut level) = (Vec::new(), Vec::new());
    for (a, b) in lines.iter().take(MAX_LINES) {
        let (a, b) = (on(*a), on(*b));
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        if dx.hypot(dy) < 1e-6 {
            continue;
        }
        if dx.abs() <= dy.abs() { upright.push((a, b)) } else { level.push((a, b)) }
    }
    let point = |of: &[Ends]| (of.len() >= 2).then(|| meeting(of));
    let (v, h) = (point(&upright), point(&level));
    if v.is_none() && h.is_none() {
        // Turned alone, by the level lines first.
        let (a, b) = *level.first().or(upright.first()).ok_or(TooStrong)?;
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let lean = if level.is_empty() { -dx.atan2(dy) } else { dy.atan2(dx) }.to_degrees();
        let degrees = -(lean - 180.0 * (lean / 180.0).round());
        return within(Warp::from(degrees));
    }
    within(of_meetings(v, h, upright.first(), level.first(), FOCALS))
}

/// What sends the meeting point `v` of the upright lines straight down, and
/// `h`, the level ones', straight across, the focal length told by both;
/// (if one of `lenses`); one alone, with a line of the other kind, or as
/// little turned as can be.
pub(crate) fn of_meetings(v: Option<[f64; 3]>, h: Option<[f64; 3]>, upright: Option<&Ends>, level: Option<&Ends>, lenses: std::ops::RangeInclusive<f64>) -> Warp {
    let focal = v.zip(h).and_then(|(v, h)| focal_of(v, h)).filter(|f| lenses.contains(f));
    let f = focal.unwrap_or(FOCAL) / 18.0;
    // A direction of the scene, of a meeting point; a line's plane.
    let way = |p: [f64; 3]| unit([p[0] / f, p[1] / f, p[2]]);
    let plane = |(a, b): Ends| unit(cross(way(a), way(b)));
    // The rows of the rotation: where the scene's axes are, across and down.
    let rows = match (v, h) {
        (None, None) => return Warp::default(),
        (Some(v), h) => {
            let down = towards(way(v), 1);
            let across = match (h, level) {
                (Some(h), _) => way(h),
                // One level line: along its plane and at right angles.
                (None, Some(l)) => cross(plane(*l), down),
                // As little turned as can be.
                (None, None) => least_turned(down, 1),
            };
            [towards(square(across, down), 0), down]
        }
        (None, Some(h)) => {
            let across = towards(way(h), 0);
            let down = upright.map_or_else(|| least_turned(across, 0), |l| cross(plane(*l), across));
            [across, towards(square(down, across), 1)]
        }
    };
    let [x, y] = rows;
    let z = cross(x, y);
    // As the turn after the tilts, across then upright: `Warp::forward`.
    let horizontal = (-z[0]).clamp(-1.0, 1.0).asin().to_degrees();
    let vertical = z[1].atan2(z[2]).to_degrees();
    let degrees = y[0].atan2(x[0]).to_degrees();
    Warp { degrees, tilt: Some(Tilt { vertical, horizontal, focal: focal.unwrap_or(FOCAL) }), stretch: 0.0 }
}

/// A line's ends, from the scan's center in half long edges, by 1.
pub(crate) type Ends = ([f64; 3], [f64; 3]);

/// The lines ask for more than is corrected.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooStrong;

fn within(w: Warp) -> Result<Warp, TooStrong> {
    let ok = [w.degrees, w.tilt.map_or(0.0, |t| t.vertical), w.tilt.map_or(0.0, |t| t.horizontal)].iter().all(|v| v.abs() <= MAX_TILT);
    if ok { Ok(w) } else { Err(TooStrong) }
}

pub(crate) fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn unit(a: [f64; 3]) -> [f64; 3] {
    let n = dot(a, a).sqrt().max(1e-300);
    a.map(|v| v / n)
}

/// `a` or its opposite: the one that goes along axis `i`.
fn towards(a: [f64; 3], i: usize) -> [f64; 3] {
    if a[i] < 0.0 { a.map(|v| -v) } else { a }
}

/// `a` made at right angles to `b`.
fn square(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    let k = dot(a, b);
    unit(std::array::from_fn(|i| a[i] - k * b[i]))
}

/// The other axis of the picture once the shortest rotation has brought
/// `to` onto axis `i` (0 or 1).
fn least_turned(to: [f64; 3], i: usize) -> [f64; 3] {
    let o = 1 - i;
    // Its row of the rotation between two directions.
    let k = to[o] / (1.0 + to[i]);
    let mut r = [0.0; 3];
    r[o] = 1.0 - k * to[o];
    r[i] = -to[o];
    r[2] = -k * to[2];
    r
}

/// Where `lines` meet, at best, those longer counting more: the direction
/// nearest to all their planes, the least eigenvector (by Jacobi's
/// rotations) of the sum of their squares.
pub(crate) fn meeting(lines: &[Ends]) -> [f64; 3] {
    let mut a = [[0f64; 3]; 3];
    for (p, q) in lines {
        let l = cross(*p, *q);
        // Its length on the picture, twice: once in it, once left out.
        let long = l[0].hypot(l[1]).max(1e-300);
        for (i, row) in a.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v += l[i] * l[j] / long;
            }
        }
    }
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for turn in 0..60 {
        let (p, q) = [(0, 1), (0, 2), (1, 2)][turn % 3];
        if a[p][q].abs() < 1e-18 {
            continue;
        }
        let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
        let t = if theta < 0.0 { -1.0 } else { 1.0 } / (theta.abs() + (theta * theta + 1.0).sqrt());
        let c = 1.0 / (t * t + 1.0).sqrt();
        let s = t * c;
        for row in a.iter_mut() {
            (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
        }
        for k in 0..3 {
            (a[p][k], a[q][k]) = (c * a[p][k] - s * a[q][k], s * a[p][k] + c * a[q][k]);
        }
        for row in v.iter_mut() {
            (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
        }
    }
    let i = (0..3).min_by(|&i, &j| a[i][i].total_cmp(&a[j][j])).unwrap_or(0);
    [v[0][i], v[1][i], v[2][i]]
}

/// The focal length, mm for 36, for which two meeting points are at right
/// angles; none from lines nearly parallel, or if it is no lens's.
fn focal_of(v: [f64; 3], h: [f64; 3]) -> Option<f64> {
    let f2 = -(v[0] * h[0] + v[1] * h[1]) / (v[2] * h[2]);
    Some(f2.sqrt() * 18.0).filter(|f| FOCALS.contains(f))
}

/// Pixels worked out together, and the side of the squares.
const BLOCK: usize = 64;

/// A row of the straightened picture on the scan: at column x, (`at` + x
/// `step`), the third dividing the others.
struct Row {
    at: [f64; 3],
    step: [f64; 3],
}

impl Row {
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
        let b = Warp::from(10.0).back((100.0, 60.0));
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
                let sizes = [false, true].map(|free| {
                    let r = fit(region, region, w, h, &warp, free);
                    assert!(r.width > 3 && r.height > 3 && r.x + r.width <= w && r.y + r.height <= h, "{warp:?}: {r:?}");
                    let b = Homography(pixels_back(w, h, &warp));
                    for (x, y) in [(r.x, r.y), (r.x + r.width - 1, r.y), (r.x, r.y + r.height - 1), (r.x + r.width - 1, r.y + r.height - 1)] {
                        assert!(b.0[6] * x as f64 + b.0[7] * y as f64 + b.0[8] > 0.0);
                        let (sx, sy) = b.apply(x as f64, y as f64);
                        // To the pixel of the picture, larger where it is made smaller.
                        let (nx, ny) = b.apply(x as f64 + 1.0, y as f64 + 1.0);
                        let off = 1.0 + (nx - sx).abs().max((ny - sy).abs());
                        assert!(sx >= region.x as f64 - off && sx <= (region.x + region.width) as f64 - 1.0 + off, "{warp:?}: {sx}");
                        assert!(sy >= region.y as f64 - off && sy <= (region.y + region.height) as f64 - 1.0 + off, "{warp:?}: {sy}");
                    }
                    r.width
                });
                assert!(sizes[1] + 1 >= sizes[0], "{warp:?}: {sizes:?}");
            }
        }
        // Its center outside: nothing of it is left.
        let r = tilt(5.0, 0.0).fitted([0.0, 0.0, 10.0, 10.0], [50.0, 50.0, 90.0, 90.0], (100.0, 100.0), false);
        assert_eq!((r[0], r[1]), (r[2], r[3]));
    }

    /// A tilt keeps most of the picture: in the middle, and moved only when
    /// that makes it larger.
    #[test]
    fn the_largest_picture_is_kept() {
        let size = (200.0, 200.0);
        let all = [0.0, 0.0, 200.0, 200.0];
        let [x0, y0, x1, y1] = tilt(14.0, 0.0).fitted(all, all, size, true);
        assert!(x1 - x0 > 165.0 && ((x0 + x1) / 2.0 - 100.0).abs() < 1e-6 && ((y0 + y1) / 2.0 - 100.0).abs() < 1e-6, "{x0} {y0} {x1} {y1}");
        // A picture that fits as it is does not move.
        let small = [60.0, 70.0, 130.0, 120.0];
        assert_eq!(tilt(5.0, 3.0).fitted(small, all, size, true), small);
        // Near an edge, it goes towards what is seen rather than shrink.
        let near = [0.0, 150.0, 60.0, 200.0];
        let [a, b, c, d] = tilt(14.0, 0.0).fitted(near, all, size, true);
        let kept = tilt(14.0, 0.0).fitted(near, all, size, false);
        assert!((c - a - 60.0).abs() < 1e-6 && (d - b - 50.0).abs() < 1e-6 && kept[2] - kept[0] < 59.0, "{a} {b} {c} {d}, {kept:?}");
    }

    /// Lines of a scene seen by a camera pointed anywhere, drawn along: the
    /// scene seen level again, and its focal length with two of each.
    #[test]
    fn lines_drawn_are_put_right() {
        let size = (36.0, 24.0);
        for (want, focal) in [(Warp { degrees: 3.0, tilt: Some(Tilt { vertical: 14.0, horizontal: -9.0, focal: 35.0 }), stretch: 0.0 }, 35.0), (Warp { degrees: -6.0, tilt: Some(Tilt { vertical: -11.0, horizontal: 20.0, focal: 27.0 }), stretch: 0.0 }, 27.0)] {
            let back = want.back(size);
            let line = |a: (f64, f64), b: (f64, f64)| (back.apply(a.0, a.1), back.apply(b.0, b.1));
            let upright = [line((9.0, 6.0), (9.0, 17.0)), line((27.0, 18.0), (27.0, 7.0))];
            let level = [line((9.0, 6.0), (26.0, 6.0)), line((27.0, 18.0), (10.0, 18.0))];
            let straight = |w: &Warp, l: &Line, up: bool| {
                let f = w.onto(size);
                let (a, b) = (f.apply(l.0.0, l.0.1), f.apply(l.1.0, l.1.1));
                let off = if up { a.0 - b.0 } else { a.1 - b.1 };
                off.abs() < 1e-6
            };
            // All four: the camera itself.
            let got = of_lines(&[upright[0], level[0], upright[1], level[1]], size).unwrap();
            let t = got.tilt.unwrap();
            let w = want.tilt.unwrap();
            assert!((got.degrees - want.degrees).abs() < 1e-6 && (t.vertical - w.vertical).abs() < 1e-6 && (t.horizontal - w.horizontal).abs() < 1e-6 && (t.focal - focal).abs() < 1e-6, "{got:?}");
            // Two of a kind, with one of the other or without.
            for (lines, ups) in [(vec![upright[0], upright[1]], 2), (vec![upright[0], upright[1], level[1]], 2), (vec![level[0], level[1]], 0), (vec![upright[1], level[0], level[1]], 1)] {
                let got = of_lines(&lines, size).unwrap();
                for (k, l) in lines.iter().enumerate() {
                    assert!(straight(&got, l, k < ups), "{lines:?}: {got:?}");
                }
            }
            // One: turned alone.
            for (l, up) in [(upright[0], true), (level[1], false)] {
                let got = of_lines(&[l], size).unwrap();
                assert!(got.is_turn() && straight(&got, &l, up), "{got:?}");
            }
        }
        // Lines already right: nothing to do.
        let w = of_lines(&[((5.0, 2.0), (5.0, 20.0)), ((30.0, 2.0), (30.0, 20.0))], size).unwrap();
        assert!(w.degrees.abs() < 1e-9 && w.tilt.unwrap().vertical.abs() < 1e-9 && w.tilt.unwrap().horizontal.abs() < 1e-9);
        assert_eq!(of_lines(&[], size), Err(TooStrong));
        assert_eq!(of_lines(&[((3.0, 3.0), (3.0, 3.0))], size), Err(TooStrong));
        // Meeting in the picture: no camera saw them upright.
        assert_eq!(of_lines(&[((12.0, 20.0), (17.5, 8.0)), ((24.0, 20.0), (18.5, 8.0))], size), Err(TooStrong));
    }

    #[test]
    fn lines_read_and_written_back() {
        let s = "1.25,2,3,-4.5;5,6,7,8";
        let l = parse_lines(s).unwrap();
        assert_eq!(l, [((1.25, 2.0), (3.0, -4.5)), ((5.0, 6.0), (7.0, 8.0))]);
        assert_eq!(lines_text(&l), s);
        assert_eq!(parse_lines(""), Ok(Vec::new()));
        for wrong in ["1,2,3", "1,2,3,x", "1,2,3,nan", "1,2,3,1e30", "1,1,1,1;1,1,1,1;1,1,1,1;1,1,1,1;1,1,1,1"] {
            assert!(parse_lines(wrong).is_err(), "{wrong}");
        }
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
        let b = Homography(pixels_back(w, h, &warp));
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
        for warp in [tilt(20.0, 10.0), Warp { degrees: 40.0, ..tilt(-5.0, 3.0) }, Warp { stretch: 50.0, ..Warp::default() }] {
            let m = pixels_back(w, h, &warp);
            for y in 0..h {
                let line = Row { at: [m[1] * y as f64 + m[2], m[4] * y as f64 + m[5], m[7] * y as f64 + m[8]], step: [m[0], m[3], m[6]] };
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
        assert_eq!(fit(whole(0, 0), whole(0, 0), 0, 0, &tilt(5.0, 0.0), true), whole(0, 0));
        // A scan smaller than the bicubic: its edges, repeated.
        let out = cut(&[vec![0.25; 4]], 2, 2, whole(2, 2), &tilt(5.0, 0.0));
        assert_eq!(out, vec![vec![0.25; 4]]);
    }
}
