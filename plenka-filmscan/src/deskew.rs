// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Straightening a frame scanned askew (`--deskew`).
//!
//! The picture's edges, where the camera's gate stopped the light, are
//! straight, and square to each other. In a scan they can lean: the film
//! sits a little turned in its holder, and the scan can be slightly sheared
//! (the V850's frames show their top and bottom edges leaning by 0.2 to
//! 0.7° while their sides stay upright). So each axis is measured and
//! corrected on its own: the top and bottom edges give the horizontal
//! lean, the left and right ones the vertical lean.
//!
//! On each side, every strong edge is located in bands of 1 mm along it;
//! the straight edges are the lines most bands have an edge on, and the
//! picture's is the innermost with clear film outside it (the holder's
//! edge has the opaque holder outside, and is not square to the picture).
//! The planes are then resampled (bilinear), before the borders are
//! measured and cropped ([`crate::crop`]).
//!
//! Slides have dark film outside the picture instead of clear film.

use crate::stop::{Stop, Stopped};
use crate::crop::{max_trim_mm, FURTHER_MM};
use crate::frames::Film;
use crate::negative::unblack;
use crate::simd::{self, versions};
use rayon::prelude::*;

/// Largest angle corrected, in degrees: beyond, it is not a skew.
pub const MAX_DEGREES: f64 = 3.0;
/// Smallest angle corrected, in degrees: below, the frame is left as it is
/// (0.05° moves the end of a 36 mm edge by 0.03 mm).
pub const MIN_DEGREES: f64 = 0.05;
/// Band length along a side, in mm.
const BAND_MM: f64 = 1.0;
/// How far past the crop's largest trim an edge is searched, in mm.
pub(crate) const MARGIN_MM: f64 = 0.3;
/// The short side of a scan wider than any roll film: a sheet's.
const SHEET_MM: f64 = 80.0;
/// The span an edge's gradient is measured over, in mm.
const GRADIENT_MM: f64 = 0.03;
/// An edge is strong from this share of the band's strongest gradient.
const PEAK: f32 = 0.15;
/// Clear film, relative to the film base: outside the picture's edge,
/// and brighter than inside it by [`CLEARER`] (the holder reads about 0).
const CLEAR_FILM: f32 = 0.3;
const CLEARER: f32 = 1.3;
/// Largest spread (quartiles) of the clear film along an edge, relative
/// to its level.
const EVEN: f32 = 0.1;
/// Brighter than the film base by this: the bare glass, not film.
const GLASS: f32 = 1.3;
/// The holder's edge: outside it, darker than the picture inside by this
/// factor at least, along most of the edge (upper quartile): the holder's
/// lip, or its shadow, which need not be even.
const HOLDER: f32 = 0.4;
/// Slides: the film outside the picture passes at most this much light.
const DARK_FILM: f32 = 0.03;
/// No film at all, from this transmission.
const OPEN_GLASS: f32 = 0.95;
/// Largest distance of a band's edge from the fitted line, in mm.
const INLIER_MM: f64 = 0.05;
/// Share of the bands that must lie on the line.
const INLIERS: f64 = 0.6;
/// Fewest bands for a side.
const MIN_BANDS: usize = 8;
/// Largest disagreement between the two sides of an axis, in degrees.
const AGREE_DEGREES: f64 = 0.3;

/// Line fit of `pts` (t, s): s = a + b t. Theil-Sen, then least squares on
/// the points within `tol`. Returns (a, b, inlier share).
fn fit(pts: &[(f64, f64)], tol: f64) -> Option<(f64, f64, f64)> {
    if pts.len() < 2 {
        return None;
    }
    let mut slopes = Vec::with_capacity(pts.len() * pts.len() / 2);
    for (i, p) in pts.iter().enumerate() {
        for q in &pts[i + 1..] {
            if (q.0 - p.0).abs() > 1e-9 {
                slopes.push((q.1 - p.1) / (q.0 - p.0));
            }
        }
    }
    if slopes.is_empty() {
        return None;
    }
    slopes.sort_by(|a, b| a.total_cmp(b));
    let b = slopes[slopes.len() / 2];
    let mut icpt: Vec<f64> = pts.iter().map(|p| p.1 - b * p.0).collect();
    icpt.sort_by(|a, b| a.total_cmp(b));
    let a = icpt[icpt.len() / 2];
    let near: Vec<&(f64, f64)> = pts.iter().filter(|p| (p.1 - a - b * p.0).abs() <= tol).collect();
    let share = near.len() as f64 / pts.len() as f64;
    if near.len() < 2 {
        return Some((a, b, share));
    }
    let n = near.len() as f64;
    let (mt, ms) = (near.iter().map(|p| p.0).sum::<f64>() / n, near.iter().map(|p| p.1).sum::<f64>() / n);
    let (mut stt, mut sts) = (0.0, 0.0);
    for p in &near {
        stt += (p.0 - mt) * (p.0 - mt);
        sts += (p.0 - mt) * (p.1 - ms);
    }
    if stt <= 0.0 {
        return Some((a, b, share));
    }
    let b = sts / stt;
    Some((ms - b * mt, b, share))
}

/// How the picture leans in a scan, in degrees, positive clockwise on
/// screen: its horizontal edges (`horizontal`, the right end lower) and its
/// vertical ones (`vertical`, the bottom end further left). An axis whose
/// edges were not found is 0.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Skew {
    pub horizontal: f64,
    pub vertical: f64,
}

impl Skew {
    /// Whether there is anything to correct.
    pub fn is_straight(&self) -> bool {
        self.horizontal.abs() < MIN_DEGREES && self.vertical.abs() < MIN_DEGREES
    }

    /// Where [`straighten`] puts the place `p` of a scan of `size`, in any
    /// unit (the scan's corner at 0, 0).
    pub fn straightened(&self, p: (f64, f64), size: (f64, f64)) -> (f64, f64) {
        let (th, tv) = (self.horizontal.to_radians().tan(), self.vertical.to_radians().tan());
        let (cx, cy) = (size.0 / 2.0, size.1 / 2.0);
        let (sx, sy) = (p.0 - cx, p.1 - cy);
        let x = (sx + tv * sy) / (1.0 + tv * th);
        (cx + x, cy + sy - th * x)
    }

    /// The place [`Skew::straightened`] puts at `p`.
    pub fn read(&self, p: (f64, f64), size: (f64, f64)) -> (f64, f64) {
        let (th, tv) = (self.horizontal.to_radians().tan(), self.vertical.to_radians().tan());
        let (x, y) = (p.0 - size.0 / 2.0, p.1 - size.1 / 2.0);
        (p.0 - tv * y, p.1 + th * x)
    }
}

/// The picture's edge on one side of a frame scan, as a line across the
/// side: `s` pixels in from the scan's edge at `t` pixels along it is
/// `start + slope * t` (`t` runs down the left and right sides, rightwards
/// along the top and bottom ones).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    pub start: f64,
    pub slope: f64,
    /// The side's length, in pixels.
    pub len: f64,
}

impl Edge {
    /// How far in the edge reaches, at its innermost end.
    pub fn inner(&self) -> f64 {
        self.start.max(self.start + self.slope * self.len)
    }
}

/// What bounds the picture on one side of a frame scan.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Side {
    /// The picture's edge against clear film, dark on a slide: the innermost
    /// straight edge with an even outside.
    pub clear: Option<Edge>,
    /// Where there is none: the holder's edge over the picture, the
    /// innermost straight edge with an even outside much darker than the
    /// picture inside (the holder's lip or its shadow, where the holder
    /// covers the picture's edge). Not the picture's lean: the holder's.
    pub holder: Option<Edge>,
}

/// Each side's edges, left, right, top and bottom (see [`Side`]).
pub fn sides(planes: &[&[f32]], w: usize, h: usize, dpi: f64, black: &[f32], film: Film) -> [Side; 4] {
    sides_until(planes, w, h, dpi, black, film, Stop::NEVER).expect("never stopped")
}

/// [`sides`], given up once `stop` says so (between bands, and between the
/// line search's bands): on grainy large film the search takes seconds.
pub fn sides_until(planes: &[&[f32]], w: usize, h: usize, dpi: f64, black: &[f32], film: Film, stop: Stop) -> Result<[Side; 4], Stopped> {
    if planes.is_empty() || w < 40 || h < 40 {
        return Ok([Side::default(); 4]);
    }
    let px = dpi / 25.4;
    // Transmission relative to the film base (clear film about 1, the
    // holder about 0), channels averaged.
    let step = ((dpi / 150.0).floor() as usize).max(1);
    let bases = if film == Film::Positive { vec![1.0; planes.len()] } else { crate::crop::bases(planes, black, step * step) };
    let at = |x: usize, y: usize| -> f32 { planes.iter().enumerate().map(|(c, p)| unblack(p[y * w + x], black[c]) / bases[c]).sum::<f32>() / planes.len() as f32 };
    let band = ((BAND_MM * px).round() as usize).max(2);
    let span = ((GRADIENT_MM * px).round() as usize).max(1);
    let margin = |more: f64| ((max_trim_mm(film) + more + MARGIN_MM) * px).round() as usize;
    let tol = INLIER_MM * px;
    let off = ((0.05 * px).round() as usize).max(2);
    let deep = ((0.15 * px).round() as usize).max(off + 2);
    // Side 0..4: left, right, top, bottom. Along a side, `t` runs over its
    // length and `s` inwards from its edge.
    let edge = |side: usize, margin: usize| -> Side {
        let (len, depth) = if side < 2 { (h, w) } else { (w, h) };
        let pixel = |t: usize, s: usize| -> f32 {
            match side {
                0 => at(s, t),
                1 => at(w - 1 - s, t),
                2 => at(t, s),
                _ => at(t, h - 1 - s),
            }
        };
        // The search window across the edge: the scan's margin, as far as
        // the crop trims.
        let window = margin.min(depth / 4);
        if window <= 4 {
            return Side::default();
        }
        // The bare light through perforations is much brighter than film: as it is, it would
        // hide the picture's edge in the bands that cross them.
        let dimmed = |t: usize, s: usize| if film == Film::Positive { pixel(t, s) } else { pixel(t, s).min(GLASS) };
        let bands = band_edges(dimmed, len, window, band, span, stop);
        if bands.len() < MIN_BANDS || stop.stopped() {
            return Side::default();
        }
        // The straight edges: lines through an edge of two bands far apart
        // that most bands have an edge on. The picture's is the innermost
        // (the holder's and the film's lie outside it, and need not be
        // parallel to it).
        let mut lines = straight_lines(&bands, tol, len as f64 / 2.0, stop);
        // From the innermost, the first with clear film outside it: the
        // holder's edge has opaque holder outside, and is not the picture's.
        lines.sort_by(|a, b| b.0.total_cmp(&a.0));
        let first = |is: fn(&Levels) -> bool| -> Option<Edge> {
            let (_, on) = lines.iter().find(|(_, on)| Levels::around(on, pixel, depth, off..deep).is_some_and(|l| is(&l)))?;
            fit(on, tol).map(|(start, slope, _)| Edge { start, slope, len: len as f64 })
        };
        if film == Film::Positive {
            return Side { clear: first(Levels::dark_outside), holder: None };
        }
        let clear = first(Levels::clear_outside);
        Side { clear, holder: if clear.is_some() { None } else { first(Levels::holder_outside) } }
    };
    // Sheets have no perforations, and take seconds.
    let sheet = w.min(h) as f64 > SHEET_MM * px;
    let found: Vec<Side> = (0..4).into_par_iter().map(|side| {
        let near = edge(side, margin(0.0));
        if near.clear.is_some() || film == Film::Positive || sheet {
            return near;
        }
        // Film photographed over its whole width. Only where none is near: further in, the picture's own
        // lines may look like its edge.
        let far = edge(side, margin(FURTHER_MM));
        if far.clear.is_some() { far } else { near }
    }).collect();
    stop.check()?;
    Ok(std::array::from_fn(|side| found[side]))
}

/// Every strong edge of each band of a side, `band` pixels of its length
/// `len` (the ends left out) by `window` across: (t along the side, their s
/// across). `span`: see [`peaks`]. Cut short once `stop` says so.
fn band_edges(pixel: impl Fn(usize, usize) -> f32, len: usize, window: usize, band: usize, span: usize, stop: Stop) -> Vec<(f64, Vec<f64>)> {
    let mut bands = Vec::new();
    let mut t0 = len / 10;
    while t0 + band <= len - len / 10 && !stop.stopped() {
        // The band's profile across the edge, averaged along it.
        let profile: Vec<f32> = (0..window).map(|s| (t0..t0 + band).map(|t| pixel(t, s)).sum::<f32>() / band as f32).collect();
        bands.push((t0 as f64 + band as f64 / 2.0, peaks(&profile, span)));
        t0 += band;
    }
    bands
}

/// The edges of a `profile`, sub-pixel: its gradient's peaks, measured over
/// one pixel (sharp edges close together stay apart) and over `span`, a
/// length on the film (a soft edge, the gate far from the film, stands out
/// too).
fn peaks(profile: &[f32], span: usize) -> Vec<f64> {
    let mut edges: Vec<f64> = Vec::new();
    for k in [1, span] {
        let grad: Vec<f32> = (1..profile.len() - 1).map(|i| (profile[(i + k).min(profile.len() - 1)] - profile[i.saturating_sub(k)]).abs()).collect();
        let top = grad.iter().copied().fold(0.0f32, f32::max);
        for i in 1..grad.len().saturating_sub(1) {
            if top > 0.0 && grad[i] >= PEAK * top && grad[i] >= grad[i - 1] && grad[i] > grad[i + 1] {
                // A parabola through the peak and its neighbours.
                let (a, b, c) = (grad[i - 1] as f64, grad[i] as f64, grad[i + 1] as f64);
                let d = a - 2.0 * b + c;
                let off = if d.abs() > 1e-12 { (0.5 * (a - c) / d).clamp(-0.5, 0.5) } else { 0.0 };
                let e = (1 + i) as f64 + off;
                if edges.iter().all(|x| (x - e).abs() > 1.0) {
                    edges.push(e);
                }
            }
        }
        if span <= 1 {
            break;
        }
    }
    edges
}

/// What is on both sides of a line, relative to the film base: medians over
/// its bands, and the quartiles outside.
struct Levels {
    outside: f32,
    inside: f32,
    quartiles: [f32; 2],
}

impl Levels {
    /// Around the line through `on`, from `off.start` to `off.end` pixels
    /// from it; none where it is that near an end of the side's `depth`.
    fn around(on: &[(f64, f64)], pixel: impl Fn(usize, usize) -> f32, depth: usize, off: std::ops::Range<usize>) -> Option<Levels> {
        let (mut out, mut inn) = (Vec::new(), Vec::new());
        for &(t, s) in on {
            let (t, s) = (t as usize, s.round() as usize);
            if s < off.end || s + off.end >= depth {
                continue;
            }
            let mean = |r: std::ops::Range<usize>| r.clone().map(|k| pixel(t, k)).sum::<f32>() / r.len() as f32;
            out.push(mean(s - off.end..s - off.start));
            inn.push(mean(s + off.start..s + off.end));
        }
        if out.is_empty() {
            return None;
        }
        out.sort_by(f32::total_cmp);
        inn.sort_by(f32::total_cmp);
        Some(Levels { outside: out[out.len() / 2], inside: inn[inn.len() / 2], quartiles: [out[out.len() / 4], out[out.len() * 3 / 4]] })
    }

    /// Clear film is even along the edge; a picture is not.
    fn clear_outside(&self) -> bool {
        let [q1, q3] = self.quartiles;
        (CLEAR_FILM..=GLASS).contains(&self.outside) && self.outside > CLEARER * self.inside && q3 - q1 <= EVEN * self.outside
    }

    /// A slide's unexposed film: dark all along (the holder too, but not
    /// around the open glass past the film's end).
    fn dark_outside(&self) -> bool {
        self.quartiles[1] <= DARK_FILM && self.holder_outside() && self.inside < OPEN_GLASS
    }

    /// The holder is much darker than the picture all along.
    fn holder_outside(&self) -> bool {
        self.quartiles[1] < HOLDER * self.inside
    }
}

/// One merged line: where it crosses the middle of the side, and its
/// bands' edges on it (t along the side, s across).
type Line = (f64, Vec<(f64, f64)>);

/// The straight edges of a side whose `bands` hold their edges (t along
/// the side, the edges' s across): lines through an edge of two bands
/// far apart that most bands (`INLIERS`) have an edge on, within `tol`.
/// Lines that cross the side's middle (`mid` along it) within `tol` of
/// each other are one, the one with the most bands kept.
///
/// Every candidate line is tried, as a plain search would; it is dropped
/// as soon as too many bands miss it, the band's nearest edge is looked
/// for in the few cells of the side around it (no bisection, whose
/// branches the processor cannot foresee), only counted until the line is
/// kept, and the first bands are searched in parallel, their lines merged
/// in the plain search's order, so the result is the same.
///
/// Once `stop` says so, it gives up with what it has (to be dropped).
fn straight_lines(bands: &[(f64, Vec<f64>)], tol: f64, mid: f64, stop: Stop) -> Vec<Line> {
    let n = bands.len();
    // Fewest bands on a line: `on.len() as f64 >= INLIERS * n`.
    let Some(need) = (0..=n).find(|&k| k as f64 >= INLIERS * n as f64) else { return Vec::new() };
    let max_slope = MAX_DEGREES.to_radians().tan();
    // Each band's edges in order across the side, with their place in the
    // band: of two as near, the first in the band is taken.
    let sorted: Vec<Vec<(f64, usize)>> = bands
        .iter()
        .map(|(_, es)| {
            let mut v: Vec<(f64, usize)> = es.iter().copied().zip(0..).collect();
            v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            v
        })
        .collect();
    // Cells across the side, `width` wide (at least `tol`): the edges
    // within `tol` of `want` all lie in the two cells either side of its
    // own. `starts[k][c]`: the first of band `k`'s sorted edges in cell
    // `first + c` or after it.
    let width = tol.max(0.25);
    let cell = |s: f64| (s / width).floor() as i64;
    let (lo, hi) = sorted.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), e| (lo.min(e.0), hi.max(e.0)));
    let (first, cells) = if lo <= hi { (cell(lo), (cell(hi) - cell(lo) + 2) as usize) } else { (0, 1) };
    let starts: Vec<Vec<u32>> = sorted
        .iter()
        .map(|v| {
            let mut at = 0;
            (0..cells)
                .map(|c| {
                    while at < v.len() && cell(v[at].0) - first < c as i64 {
                        at += 1;
                    }
                    at as u32
                })
                .collect()
        })
        .collect();
    // The edge of band `k` nearest `want`, within `tol`: of two as near,
    // the first in the band. `s - want` is `-(want - s)` exactly, so this
    // is the edge a search either side of `want` finds.
    let nearest = |k: usize, want: f64| -> Option<f64> {
        let c = cell(want) - first;
        let at = |c: i64| starts[k][c.clamp(0, cells as i64 - 1) as usize] as usize;
        let mut best: Option<(f64, usize, f64)> = None;
        for &(s, i) in &sorted[k][at(c - 2)..at(c + 3)] {
            let d = (s - want).abs();
            if d <= tol && best.is_none_or(|(bd, bi, _)| d < bd || (d == bd && i < bi)) {
                best = Some((d, i, s));
            }
        }
        best.map(|b| b.2)
    };
    // The bands' edges on the line through edge `si` of band `i` at slope
    // `b` (all of them).
    let on_line = |i: usize, si: f64, b: f64| -> Vec<(f64, f64)> { bands.iter().enumerate().filter_map(|(k, (t, _))| nearest(k, si + b * (t - bands[i].0)).map(|s| (*t, s))).collect() };
    // Whether band `k` has an edge within `tol` of `want`, from a table
    // of fine steps across the side (`step`, from `base`): 0 none for any
    // `want` in the step, 1 one for every `want` in it, 2 see `nearest`
    // (a step over an end of an edge's reach). The ends are given room
    // (`slack`) for the rounding of `want` and of the step's index.
    // By steps, then by bands: a line leans little, so what it asks of the
    // bands one after another lies together.
    let step = tol.max(0.25) / 32.0;
    let base = lo - tol - 4.0 * step;
    let steps = if lo <= hi { ((hi + tol - base) / step) as usize + 6 } else { 0 };
    let slack = step / 4.0;
    let reach: Vec<u8> = (0..n * steps)
        .into_par_iter()
        .map(|at| {
            let (k, c) = (at % n, at / n);
            let (a, b) = (base + c as f64 * step - slack, base + (c + 1) as f64 * step + slack);
            let eps = |e: f64| 1e-9 * (1.0 + e.abs() + tol);
            // The edges that could reach the step, in order across.
            let v = &sorted[k];
            let from = v.partition_point(|e| e.0 < a - 2.0 * tol);
            let mut state = 0;
            for &(e, _) in v[from..].iter().take_while(|e| e.0 <= b + 2.0 * tol) {
                if e - tol + eps(e) <= a && b <= e + tol - eps(e) {
                    return 1;
                }
                if e + tol + eps(e) >= a && e - tol - eps(e) <= b {
                    state = 2;
                }
            }
            state
        })
        .collect();
    let level = simd::level();
    let near = |k: usize, want: f64| nearest(k, want).is_some();
    // A line found from band `i`: where it crosses the middle, its number
    // of bands, and what makes it again (its edges are only kept for the
    // lines merged).
    struct Found {
        middle: f64,
        count: usize,
        i: usize,
        si: f64,
        b: f64,
    }
    let from_band = |i: usize| -> Vec<Found> {
        let mut found = Vec::new();
        // Band `k` from band `i`, along the side.
        let dt: Vec<f64> = bands.iter().map(|(t, _)| t - bands[i].0).collect();
        for j in i + n / 3..n {
            if stop.stopped() {
                break;
            }
            for &si in &bands[i].1 {
                for &sj in &bands[j].1 {
                    let b = (sj - si) / (bands[j].0 - bands[i].0);
                    if b.abs() > max_slope {
                        continue;
                    }
                    if let Some(count) = count_on(level, &reach, &dt, (si, b), (base, 1.0 / step), n - need, &near) {
                        found.push(Found { middle: si + b * (mid - bands[i].0), count, i, si, b });
                    }
                }
            }
        }
        found
    };
    // Merged in the plain search's order, a few bands' lines at a time
    // (on grainy film a band can give many).
    let mut merged: Vec<Found> = Vec::new();
    let batch = rayon::current_num_threads().max(1) * 2;
    for start in (0..n).step_by(batch) {
        if stop.stopped() {
            break;
        }
        let found: Vec<Vec<Found>> = (start..(start + batch).min(n)).into_par_iter().map(from_band).collect();
        for f in found.into_iter().flatten() {
            match merged.iter_mut().find(|m| (m.middle - f.middle).abs() <= tol) {
                Some(m) if m.count < f.count => *m = f,
                Some(_) => {}
                None => merged.push(f),
            }
        }
    }
    merged.into_iter().map(|f| (f.middle, on_line(f.i, f.si, f.b))).collect()
}

/// Bands looked at at once by [`count_on`].
const BANDS: usize = 16;

versions! {
    /// How many bands have an edge on the line through `si` at slope `b`,
    /// the bands `dt` away from it; None once more than `misses` have none.
    /// `reach`: [`straight_lines`]'s table, its first step from `base` and
    /// the steps' inverse; `near(k, want)` where it does not say. The
    /// first and last steps of the table hold no edge: what is outside
    /// takes them.
    fn count_on(reach: &[u8], dt: &[f64], line: (f64, f64), steps: (f64, f64), misses: usize, near: &dyn Fn(usize, f64) -> bool) -> Option<usize> {
        let n = dt.len();
        let ((si, b), (base, inverse)) = (line, steps);
        let last = (reach.len() / n).saturating_sub(1) as f64;
        let mut missed = 0;
        for (block, dt) in dt.chunks(BANDS).enumerate() {
            let mut at = [0i32; BANDS];
            for (at, dt) in at.iter_mut().zip(dt) {
                let v = (si + b * dt - base) * inverse;
                let v = if v > 0.0 { v } else { 0.0 };
                // SAFETY: from 0 to the table's last step (a NaN is made 0),
                // far under what an `i32` holds.
                *at = unsafe { (if v < last { v } else { last }).to_int_unchecked::<i32>() };
            }
            for (j, (at, dt)) in at.iter().zip(dt).enumerate() {
                let k = block * BANDS + j;
                missed += match reach[*at as usize * n + k] {
                    0 => 1,
                    1 => 0,
                    _ => !near(k, si + b * dt) as usize,
                };
            }
            if missed > misses {
                return None;
            }
        }
        Some(n - missed)
    }
}

/// The lean of the picture in a frame scan, from its [`edges`].
pub fn measure(planes: &[&[f32]], w: usize, h: usize, dpi: f64, black: &[f32], film: Film) -> Skew {
    skew_of(&sides(planes, w, h, dpi, black, film))
}

/// The lean of the picture whose [`sides`] are `found`: what [`measure`]
/// gives, for a caller that keeps the sides (`crate::crop::borders_with`
/// takes them too).
pub fn skew_of(found: &[Side; 4]) -> Skew {
    let lean = |(side, e): (usize, Option<Edge>)| -> Option<f64> {
        let slope = e?.slope;
        // `s` grows inwards. Turned clockwise by θ on screen, the top edge
        // goes down to the right (s rises with t: +θ), the bottom one too
        // (s falls: -θ), the left edge goes left downwards (-θ), the right
        // one too (+θ).
        let deg = slope.atan().to_degrees();
        Some(match side {
            0 => -deg,
            1 => deg,
            2 => deg,
            _ => -deg,
        })
    };
    let sides: [Option<f64>; 4] = std::array::from_fn(|side| lean((side, found[side].clear)));
    // An axis: the mean of its two sides when they agree, or its one side.
    let axis = |a: Option<f64>, b: Option<f64>| -> f64 {
        let v = match (a, b) {
            (Some(a), Some(b)) if (a - b).abs() <= AGREE_DEGREES => (a + b) / 2.0,
            (Some(_), Some(_)) => return 0.0,
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => return 0.0,
        };
        if v.abs() <= MAX_DEGREES { v } else { 0.0 }
    };
    Skew { vertical: axis(sides[0], sides[1]), horizontal: axis(sides[2], sides[3]) }
}

/// `plane` (`w` x `h`) with the lean `skew` taken out, bilinear, about its
/// centre; outside, the nearest edge pixel.
pub fn straighten(plane: &[f32], w: usize, h: usize, skew: Skew) -> Vec<f32> {
    straighten_all(&[plane], w, h, skew).remove(0)
}

/// [`straighten`] of a frame's planes, read together.
pub fn straighten_all(planes: &[&[f32]], w: usize, h: usize, skew: Skew) -> Vec<Vec<f32>> {
    let way = crate::bilinear::Way::Lean { th: skew.horizontal.to_radians().tan(), tv: skew.vertical.to_radians().tan() };
    crate::bilinear::resampled(planes, w, h, crate::frames::Rect { x: 0, y: 0, width: w, height: h }, way)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `plane` (`w` x `h`) turned by `degrees` about its centre.
    fn rotate(plane: &[f32], w: usize, h: usize, degrees: f64) -> Vec<f32> {
        crate::crop::cut_turned(plane, w, h, crate::frames::Rect { x: 0, y: 0, width: w, height: h }, degrees)
    }

    #[test]
    fn a_stopped_search_gives_up() {
        let halt = std::sync::atomic::AtomicBool::new(true);
        let plane = vec![0.5f32; 200 * 200];
        assert_eq!(sides_until(&[&plane], 200, 200, 1000.0, &[0.0], Film::Negative, Stop::by(&halt)), Err(Stopped));
        assert!(sides_until(&[&plane], 200, 200, 1000.0, &[0.0], Film::Negative, Stop::NEVER).is_ok());
    }

    /// A frame scan at 1000 dpi: the holder (opaque) outside, 1 mm of clear
    /// film, then the picture (a textured mid tone), turned by `deg`.
    fn frame(deg: f64) -> (Vec<f32>, usize, usize) {
        let (w, h) = (1500, 1000);
        let (holder, film) = (20, 60);
        let straight: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let d = x.min(y).min(w - 1 - x).min(h - 1 - y);
                if d < holder {
                    0.001
                } else if d < film {
                    0.8
                } else {
                    0.3 + 0.1 * ((x as f32 * 0.07).sin() * (y as f32 * 0.05).cos())
                }
            })
            .collect();
        (rotate(&straight, w, h, deg), w, h)
    }

    fn skew_of(p: &[f32], w: usize, h: usize) -> Skew {
        measure(&[p], w, h, 1000.0, &[0.0], Film::Negative)
    }

    #[test]
    fn measures_the_lean_both_ways() {
        for deg in [0.8, -1.5, 0.0] {
            let (p, w, h) = frame(deg);
            let s = skew_of(&p, w, h);
            assert!((s.horizontal - deg).abs() < 0.05 && (s.vertical - deg).abs() < 0.05, "{deg}: {s:?}");
            // Taken out, it measures straight.
            let q = straighten(&p, w, h, s);
            assert!(skew_of(&q, w, h).is_straight(), "{deg}: {:?}", skew_of(&q, w, h));
        }
    }

    #[test]
    fn a_shear_is_measured_per_axis() {
        // Top and bottom leaning by 0.5°, the sides upright.
        let (p, w, h) = frame(0.0);
        let sheared = straighten(&p, w, h, Skew { horizontal: -0.5, vertical: 0.0 });
        let s = skew_of(&sheared, w, h);
        assert!((s.horizontal - 0.5).abs() < 0.05 && s.vertical.abs() < 0.05, "{s:?}");
    }

    /// The plain search [`straight_lines`] replaces: every candidate line
    /// checked against every band.
    fn straight_lines_plain(bands: &[(f64, Vec<f64>)], tol: f64, mid: f64) -> Vec<Line> {
        let n = bands.len();
        let mut lines: Vec<Line> = Vec::new();
        for i in 0..n {
            for j in i + n / 3..n {
                for &si in &bands[i].1 {
                    for &sj in &bands[j].1 {
                        let b = (sj - si) / (bands[j].0 - bands[i].0);
                        if b.abs() > MAX_DEGREES.to_radians().tan() {
                            continue;
                        }
                        let on: Vec<(f64, f64)> = bands
                            .iter()
                            .filter_map(|(t, es)| {
                                let want = si + b * (t - bands[i].0);
                                es.iter().copied().filter(|s| (s - want).abs() <= tol).min_by(|x, y| (x - want).abs().total_cmp(&(y - want).abs())).map(|s| (*t, s))
                            })
                            .collect();
                        if (on.len() as f64) < INLIERS * n as f64 {
                            continue;
                        }
                        let middle = si + b * (mid - bands[i].0);
                        match lines.iter_mut().find(|(m, _)| (m - middle).abs() <= tol) {
                            Some(l) if l.1.len() < on.len() => *l = (middle, on),
                            Some(_) => {}
                            None => lines.push((middle, on)),
                        }
                    }
                }
            }
        }
        lines
    }

    #[test]
    fn the_line_search_finds_what_the_plain_one_does() {
        // Bands of 40 px with two leaning edges each (one with a gap),
        // grain peaks around them, and ties: an edge twice in a band, and
        // edges exactly as far either side of a line.
        let mut z = 0x2545_f491_4f6c_dd1du64;
        let mut rnd = || {
            z ^= z << 13;
            z ^= z >> 7;
            z ^= z << 17;
            (z >> 11) as f64 / (1u64 << 53) as f64
        };
        let tol = 3.0;
        for (n, peaks) in [(12, 2), (40, 6), (90, 12)] {
            let bands: Vec<(f64, Vec<f64>)> = (0..n)
                .map(|k| {
                    let t = 40.0 * k as f64 + 20.0;
                    let mut es: Vec<f64> = (0..peaks).map(|_| (300.0 * rnd() * 4.0).round() / 4.0).collect();
                    es.push(120.0 + 0.01 * t + rnd() - 0.5);
                    if k % 5 != 0 {
                        es.push(60.0 - 0.008 * t + 0.5 * rnd());
                    }
                    if k % 7 == 0 {
                        es.push(es[0]);
                        es.push(es[1.min(es.len() - 1)] + 2.0);
                        es.push(es[1.min(es.len() - 1)] - 2.0);
                    }
                    (t, es)
                })
                .collect();
            let mid = 20.0 * n as f64;
            let fast = straight_lines(&bands, tol, mid, Stop::NEVER);
            assert!(!fast.is_empty(), "{n} bands: no line");
            assert_eq!(fast, straight_lines_plain(&bands, tol, mid), "{n} bands");
        }
    }

    #[test]
    fn the_holder_s_edge_is_not_the_picture_s() {
        // Only the holder around the picture, no clear film: nothing to
        // measure, even turned.
        let (w, h) = (1500, 1000);
        let p: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                if x.min(y).min(w - 1 - x).min(h - 1 - y) < 40 { 0.001 } else { 0.3 + 0.1 * ((x as f32 * 0.07).sin() * (y as f32 * 0.05).cos()) }
            })
            .collect();
        let p = rotate(&p, w, h, 1.0);
        assert_eq!(skew_of(&p, w, h), Skew::default());
    }

    #[test]
    fn a_line_needs_points_apart() {
        assert_eq!(fit(&[(1.0, 2.0)], 0.1), None);
        assert_eq!(fit(&[(1.0, 2.0), (1.0, 3.0)], 0.1), None, "one above the other");
        let (a, b, share) = fit(&[(0.0, 1.0), (1.0, 1.5), (2.0, 2.0), (3.0, 2.5), (4.0, 9.0)], 0.1).unwrap();
        assert!((a - 1.0).abs() < 1e-9 && (b - 0.5).abs() < 1e-9 && share == 0.8, "{a} {b} {share}");
    }

    /// The two sides of an axis at odds say nothing: a slide cut askew, not a scan that leans.
    #[test]
    fn sides_at_odds_straighten_nothing() {
        let (p, w, h) = frame(0.8);
        let (q, ..) = frame(-0.8);
        // The top of one, the bottom of the other.
        let both = [&p[..w * h / 2], &q[w * h / 2..]].concat();
        assert_eq!(skew_of(&both, w, h).horizontal, 0.0);
        assert!(skew_of(&p, w, h).horizontal > 0.7);
    }
}
