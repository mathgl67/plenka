// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
//
// The segments, their meeting points and what makes them trusted adapted
// from LightCraft (crates/pipeline/src/upright.rs), under the MIT license,
// Copyright (c) 2026 ArtCraft Team and the LightCraft contributors.
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software; the software is
// provided "as is", without warranty of any kind. The whole text: zone.rs.

//! The perspective put right by itself (`--perspective auto`): the straight
//! edges of a picture, the points their two families (along the scan's
//! height, along its width) meet at, and the tilt that takes these away.
//!
//! Careful rather than clever: trees, folds and roads have edges that meet
//! too. Unless enough long lines, apart from each other, agree, nothing is
//! corrected, and [`Refused`] says why.
//!
//! Lengths are in half long edges of the scan, from its center, as in
//! [`crate::perspective`].

use crate::frames::{Film, Rect};
use crate::perspective::{cross, meeting, of_meetings, unit, Ends, Warp, FOCAL, MAX_TILT};
use crate::simd::{self, versions};
use crate::stop::Stop;
use rayon::prelude::*;

/// The scan's long edge, pixels, the edges are searched at.
pub const LONG_EDGE: usize = 1024;

/// A long line, and how far apart two of them vouch for a meeting point.
const LONG_LINE: f64 = 0.15;
const LONG_APART: f64 = 0.25;
/// Degrees a correction needs three long lines above, and most of the long
/// lines above.
const BIG_TILT: f64 = 10.0;
const HUGE_TILT: f64 = 20.0;
/// The most corrected by itself: tilts (more cuts much of the picture off),
/// a turn alone.
const MOST_TILT: f64 = 15.0;
const MOST_TURN: f64 = 5.0;

/// The focal lengths believed: small tilts tell little of it, and a wrong
/// one spoils the proportions.
const LENSES: std::ops::RangeInclusive<f64> = 18.0..=80.0;

/// Which lines to put right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// Both families, else the one that is sure, else a small turn.
    Auto,
    /// Those along the scan's height, however strong the correction.
    Height,
    /// Those along its width.
    Width,
}

/// Why nothing is corrected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    TooFew,
    TooShort,
    OneObject,
    Disagree,
    MeetInside,
    TooSteep,
    TooTilted,
}

impl Refused {
    pub const ALL: [Refused; 7] = [Refused::TooFew, Refused::TooShort, Refused::OneObject, Refused::Disagree, Refused::MeetInside, Refused::TooSteep, Refused::TooTilted];

    /// In words.
    pub fn text(self) -> &'static str {
        match self {
            Refused::TooFew => "too few straight lines",
            Refused::TooShort => "the straight lines are too short",
            Refused::OneObject => "the straight lines are all on one object",
            Refused::Disagree => "the straight lines lean different ways",
            Refused::MeetInside => "the lines meet inside the picture (a road, a floor), not because of the camera",
            Refused::TooSteep => "the lines lean too much to be corrected without being asked",
            Refused::TooTilted => "the picture leans too much to be levelled without being asked",
        }
    }
}

/// What was found on a frame.
pub type Found = Result<Warp, Refused>;

/// What puts right the picture in `region` of a scan's `plane` (`w` x `h`,
/// linear, straightened): the green one, or the gray.
pub fn find(plane: &[f32], w: usize, h: usize, region: Rect, film: Film, which: Which) -> Found {
    let (nw, nh) = crate::resize::fit(w, h, LONG_EDGE);
    let small = if (nw, nh) == (w, h) { plane.to_vec() } else { crate::resize::resample(plane, w, h, nw, nh) };
    // A little in: not the film's edge, straight as nothing in the picture.
    let k = nw as f64 / w.max(1) as f64;
    let trim = 0.015 * nw.max(nh) as f64;
    let span = |at: usize, long: usize, n: usize| {
        let a = ((at as f64 * k + trim).ceil() as usize).min(n);
        (a, (((at + long) as f64 * k - trim).floor().max(0.0) as usize).clamp(a, n))
    };
    let ((x0, x1), (y0, y1)) = (span(region.x, region.width, nw), span(region.y, region.height, nh));
    let r = Rect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 };
    // As the eye sees them: a negative's densities follow the scene's light
    // in stops, a slide shows it.
    let mut seen = crate::crop::crop_plane(&small, nw, r);
    seen.par_iter_mut().for_each(|v| {
        *v = match film {
            Film::Negative => -v.max(1e-4).log10(),
            Film::Positive => v.max(0.0).powf(1.0 / 2.4),
        }
    });
    let half = nw.max(nh) as f64 / 2.0;
    let center = (nw as f64 / 2.0 - x0 as f64, nh as f64 / 2.0 - y0 as f64);
    solve(&segments(&seen, r.width, r.height, center, half), which)
}

/// A straight edge.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Segment {
    a: (f64, f64),
    b: (f64, f64),
}

impl Segment {
    fn way(&self) -> (f64, f64) {
        (self.b.0 - self.a.0, self.b.1 - self.a.1)
    }

    fn len(&self) -> f64 {
        let (x, y) = self.way();
        x.hypot(y)
    }

    fn mid(&self) -> (f64, f64) {
        ((self.a.0 + self.b.0) / 2.0, (self.a.1 + self.b.1) / 2.0)
    }

    fn ends(&self) -> Ends {
        ([self.a.0, self.a.1, 1.0], [self.b.0, self.b.1, 1.0])
    }

    /// Whether it points at `v` within the angle of sine `sin`.
    fn points_at(&self, v: [f64; 3], sin: f64) -> bool {
        let (m, s) = (self.mid(), self.way());
        let (x, y) = (v[0] - m.0 * v[2], v[1] - m.1 * v[2]);
        let c = x * s.1 - y * s.0;
        c * c <= sin * sin * (x * x + y * y) * (s.0 * s.0 + s.1 * s.1)
    }
}

versions! {
    /// A row's gradients: how strong (`mag`), and which way, the angle
    /// doubled (an edge has no sense) as `cos` and `sin`: no trigonometry in
    /// what follows. `up`, `at`, `down`: the rows, two pixels longer.
    fn gradients(mag: &mut [f32], cos: &mut [f32], sin: &mut [f32], up: &[f32], at: &[f32], down: &[f32]) {
        let n = mag.len();
        let (cos, sin) = (&mut cos[..n], &mut sin[..n]);
        let (u0, u1, u2) = (&up[..n], &up[1..n + 1], &up[2..n + 2]);
        let (a0, a2) = (&at[..n], &at[2..n + 2]);
        let (d0, d1, d2) = (&down[..n], &down[1..n + 1], &down[2..n + 2]);
        for i in 0..n {
            let gx = (u2[i] + 2.0 * a2[i] + d2[i]) - (u0[i] + 2.0 * a0[i] + d0[i]);
            let gy = (d0[i] + 2.0 * d1[i] + d2[i]) - (u0[i] + 2.0 * u1[i] + u2[i]);
            let m2 = gx * gx + gy * gy;
            let k = 1.0 / (m2 + 1e-20);
            mag[i] = m2.sqrt() * 0.125;
            cos[i] = (gx * gx - gy * gy) * k;
            sin[i] = 2.0 * gx * gy * k;
        }
    }
}

/// The straight edges of `v` (`w` x `h`), longest pieces of 4% of it at
/// least: pixels grown, from the strongest, along edges that go one way.
/// Placed from `center` (pixels), by `half`.
fn segments(v: &[f32], w: usize, h: usize, center: (f64, f64), half: f64) -> Vec<Segment> {
    if w < 16 || h < 16 {
        return Vec::new();
    }
    let v = crate::sharpen::blur_until(v, w, h, 0.8, Stop::NEVER).expect("never stopped");
    let n = w * h;
    let (mut mag, mut cos, mut sin) = (vec![0f32; n], vec![0f32; n], vec![0f32; n]);
    let level = simd::level();
    let rows = mag.par_chunks_mut(w).zip(cos.par_chunks_mut(w)).zip(sin.par_chunks_mut(w)).enumerate();
    rows.filter(|(y, _)| (1..h - 1).contains(y)).for_each(|(y, ((m, c), s))| {
        let row = |y: usize| &v[y * w..(y + 1) * w];
        gradients(level, &mut m[1..w - 1], &mut c[1..w - 1], &mut s[1..w - 1], row(y - 1), row(y), row(y + 1));
    });
    // Strong for this picture: a quarter of its strong edges.
    let mut strong: Vec<f32> = mag.iter().copied().filter(|m| *m > 1e-4).collect();
    if strong.len() < 32 {
        return Vec::new();
    }
    let at = strong.len() * 9 / 10;
    let floor = (*strong.select_nth_unstable_by(at, f32::total_cmp).1 * 0.25).max(0.008);
    let mut order: Vec<u32> = (0..n as u32).filter(|&i| mag[i as usize] > floor).collect();
    order.par_sort_unstable_by(|&a, &b| mag[b as usize].total_cmp(&mag[a as usize]).then(a.cmp(&b)));
    // Taken, or too weak: one test for both. The border is never reached.
    let mut free: Vec<bool> = mag.iter().map(|m| *m > floor).collect();
    let around = [-(w as isize) - 1, -(w as isize), 1 - w as isize, -1, 1, w as isize - 1, w as isize, w as isize + 1];
    let shortest = 0.04 * w.max(h) as f64;
    let mut out = Vec::new();
    let mut region: Vec<u32> = Vec::new();
    for &seed in &order {
        if !std::mem::take(&mut free[seed as usize]) {
            continue;
        }
        region.clear();
        region.push(seed);
        let (mut sc, mut ss) = (cos[seed as usize], sin[seed as usize]);
        let mut next = 0;
        while next < region.len() {
            let i = region[next] as usize;
            next += 1;
            // Within 22.5 degrees of the edge so far: 45 once doubled.
            let least = std::f32::consts::FRAC_1_SQRT_2 * (sc * sc + ss * ss).sqrt();
            for d in around {
                let j = i.wrapping_add_signed(d);
                if free[j] && cos[j] * sc + sin[j] * ss >= least {
                    free[j] = false;
                    region.push(j as u32);
                    sc += cos[j];
                    ss += sin[j];
                }
            }
        }
        if region.len() >= 12
            && let Some((a, b)) = straight(&region, &mag, w, shortest)
        {
            let place = |p: (f64, f64)| ((p.0 + 0.5 - center.0) / half, (p.1 + 0.5 - center.1) / half);
            out.push(Segment { a: place(a), b: place(b) });
        }
    }
    out
}

/// The main axis of weighted points: their center and its direction.
fn axis(points: impl Iterator<Item = (f64, f64, f64)> + Clone) -> ((f64, f64), (f64, f64)) {
    let (mut sw, mut mx, mut my) = (0.0, 0.0, 0.0);
    for (x, y, k) in points.clone() {
        (sw, mx, my) = (sw + k, mx + k * x, my + k * y);
    }
    let (mx, my) = (mx / sw, my / sw);
    let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
    for (x, y, k) in points {
        let (x, y) = (x - mx, y - my);
        (xx, yy, xy) = (xx + k * x * x, yy + k * y * y, xy + k * x * y);
    }
    let t = 0.5 * (2.0 * xy).atan2(xx - yy);
    ((mx, my), (t.cos(), t.sin()))
}

/// The ends of the pixels `region` when they make a line: `shortest` at
/// least, five times longer than wide.
fn straight(region: &[u32], mag: &[f32], w: usize, shortest: f64) -> Option<((f64, f64), (f64, f64))> {
    let points = region.iter().map(|&i| ((i as usize % w) as f64, (i as usize / w) as f64, mag[i as usize] as f64));
    let (m, u) = axis(points.clone());
    let (mut along, mut across) = ((f64::MAX, f64::MIN), (f64::MAX, f64::MIN));
    for (x, y, _) in points {
        let (x, y) = (x - m.0, y - m.1);
        let (t, s) = (x * u.0 + y * u.1, y * u.0 - x * u.1);
        along = (along.0.min(t), along.1.max(t));
        across = (across.0.min(s), across.1.max(s));
    }
    let long = along.1 - along.0;
    let on = |t: f64| (m.0 + u.0 * t, m.1 + u.1 * t);
    (long >= shortest && long >= 5.0 * (across.1 - across.0).max(1.0)).then(|| (on(along.0), on(along.1)))
}

/// Pieces of one edge (a post behind a branch) made one line, longest first.
fn joined(mut segs: Vec<Segment>) -> Vec<Segment> {
    segs.sort_by(|a, b| b.len().total_cmp(&a.len()));
    let mut lines: Vec<(Segment, Vec<Segment>)> = Vec::new();
    for s in segs {
        match lines.iter_mut().find(|(l, _)| goes_on(l, &s)) {
            Some((l, pieces)) => {
                pieces.push(s);
                let ends = pieces.iter().flat_map(|s| [(s.a.0, s.a.1, s.len()), (s.b.0, s.b.1, s.len())]);
                let (m, u) = axis(ends.clone());
                let (lo, hi) = ends.map(|(x, y, _)| (x - m.0) * u.0 + (y - m.1) * u.1).fold((f64::MAX, f64::MIN), |(lo, hi), t| (lo.min(t), hi.max(t)));
                *l = Segment { a: (m.0 + u.0 * lo, m.1 + u.1 * lo), b: (m.0 + u.0 * hi, m.1 + u.1 * hi) };
            }
            None => lines.push((s, vec![s])),
        }
    }
    lines.into_iter().map(|(l, _)| l).collect()
}

/// Whether `s` goes on the line `l`: the same way within 1.5 degrees, 3
/// pixels off at most, no further than a quarter of a half edge.
fn goes_on(l: &Segment, s: &Segment) -> bool {
    let ((dx, dy), n) = (l.way(), l.len());
    let (ux, uy) = (dx / n, dy / n);
    let (sx, sy) = s.way();
    if (ux * sy - uy * sx).abs() > 1.5f64.to_radians().sin() * s.len() {
        return false;
    }
    let on = |p: (f64, f64)| ((p.0 - l.a.0) * ux + (p.1 - l.a.1) * uy, (p.1 - l.a.1) * ux - (p.0 - l.a.0) * uy);
    let ((t0, o0), (t1, o1)) = (on(s.a), on(s.b));
    o0.abs() <= 0.006 && o1.abs() <= 0.006 && (t0.min(t1) - n).max(-t0.max(t1)) <= 0.25
}

/// Lines meeting there are the scene's (a road), not the camera's.
fn inside(v: [f64; 3]) -> bool {
    v[0].hypot(v[1]) < 2.0 * v[2].abs()
}

/// Where most of `segs` (by length) point among the places `ok`.
fn dominant(segs: &[Segment], ok: impl Fn([f64; 3]) -> bool + Sync) -> Option<([f64; 3], f64)> {
    let near = 1.5f64.to_radians().sin();
    let wide = 3f64.to_radians().sin();
    let total = |v: [f64; 3], sin: f64| -> f64 { segs.iter().map(|s| if s.points_at(v, sin) { s.len() } else { 0.0 }).sum() };
    let mut idx: Vec<usize> = (0..segs.len()).collect();
    idx.sort_by(|&a, &b| segs[b].len().total_cmp(&segs[a].len()));
    idx.truncate(60);
    let line = |s: &Segment| {
        let (a, b) = s.ends();
        unit(cross(a, b))
    };
    // The best of each first line, then of all, the first of equals.
    let best: Vec<Option<([f64; 3], f64)>> = (0..idx.len())
        .into_par_iter()
        .map(|k| {
            let mut best: Option<([f64; 3], f64)> = None;
            for &j in &idx[k + 1..] {
                let v = cross(line(&segs[idx[k]]), line(&segs[j]));
                if v[0].hypot(v[1]).hypot(v[2]) < 1e-12 || !ok(unit(v)) {
                    continue;
                }
                let t = total(unit(v), near);
                if best.is_none_or(|b| t > b.1) {
                    best = Some((unit(v), t));
                }
            }
            best
        })
        .collect();
    let (v, _) = best.into_iter().flatten().reduce(|a, b| if b.1 > a.1 { b } else { a })?;
    let agree: Vec<Ends> = segs.iter().filter(|s| s.points_at(v, wide)).map(Segment::ends).collect();
    if agree.len() < 2 {
        return None;
    }
    let v = Some(meeting(&agree)).filter(|r| ok(*r)).unwrap_or(v);
    (segs.iter().filter(|s| s.points_at(v, wide)).count() >= 2).then(|| (v, total(v, wide)))
}

/// A family of lines: along the scan's height (`i` 1), or its width (0).
struct Family {
    i: usize,
    segs: Vec<Segment>,
    /// The point they meet at, if it is to be trusted.
    at: Result<[f64; 3], Refused>,
}

impl Family {
    fn of(segs: &[Segment], i: usize) -> Family {
        // Within 30 degrees of its axis.
        let leans = |s: &&Segment| {
            let (x, y) = s.way();
            let (along, across) = if i == 1 { (y, x) } else { (x, y) };
            across.abs() < along.abs() * 30f64.to_radians().tan()
        };
        let segs = joined(segs.iter().filter(leans).copied().collect());
        // Outside of the picture first: a floor's boards do not take the
        // place of the posts.
        let point = |of: &[Segment]| dominant(of, |v| !inside(v)).or_else(|| dominant(of, |_| true)).map(|v| v.0);
        let at = match point(&segs) {
            None => Err(Refused::TooFew),
            Some(v) => match trusted(&segs, v, i) {
                Ok(()) => Ok(v),
                // Many short pieces may hide a few long posts.
                Err(Refused::TooShort) => {
                    let long: Vec<Segment> = segs.iter().copied().filter(|s| s.len() >= LONG_LINE).collect();
                    point(&long).filter(|v| trusted(&segs, *v, i).is_ok()).ok_or(Refused::TooShort)
                }
                Err(why) => Err(why),
            },
        };
        Family { i, segs, at }
    }

    /// The turn, degrees, that puts most of its lines straight, when most
    /// agree.
    fn turn(&self) -> Option<f64> {
        // Clockwise off its axis.
        if self.segs.len() < 3 || self.total() < 0.5 {
            return None;
        }
        let mut lean: Vec<(f64, f64)> = self
            .segs
            .iter()
            .map(|s| {
                let (x, y) = s.way();
                let t = if self.i == 1 { -(x / y) } else { y / x };
                (t.atan().to_degrees(), s.len())
            })
            .collect();
        lean.sort_by(|a, b| a.0.total_cmp(&b.0));
        let total: f64 = lean.iter().map(|l| l.1).sum();
        let mut sum = 0.0;
        let middle = lean.iter().find(|l| {
            sum += l.1;
            sum >= total / 2.0
        })?;
        let agree: f64 = lean.iter().filter(|l| (l.0 - middle.0).abs() <= 2.0).map(|l| l.1).sum();
        (agree >= 0.5 * total).then_some(-middle.0)
    }

    fn total(&self) -> f64 {
        self.segs.iter().map(Segment::len).sum()
    }

    /// What puts it right alone.
    fn alone(&self) -> Option<Warp> {
        let v = self.at.ok()?;
        Some(if self.i == 1 { of_meetings(Some(v), None, None, None, LENSES) } else { of_meetings(None, Some(v), None, None, LENSES) })
    }
}

/// How far a correction turns the camera, degrees (near enough).
fn turned(w: &Warp) -> f64 {
    let (v, h) = w.tilt.map_or((0.0, 0.0), |t| (t.vertical, t.horizontal));
    v.hypot(h).hypot(w.degrees)
}

/// Whether the point `v` that `segs` meet at says something of the camera:
/// lines enough, long enough, apart, and most of the family agreeing, or at
/// least no other point that gathers those that do not.
fn trusted(segs: &[Segment], v: [f64; 3], i: usize) -> Result<(), Refused> {
    let wide = 3f64.to_radians().sin();
    let sum = |of: &[Segment]| of.iter().map(Segment::len).sum::<f64>();
    let long = |of: &[Segment]| of.iter().copied().filter(|s| s.len() >= LONG_LINE).collect::<Vec<_>>();
    let apart = |of: &[Segment]| {
        let across = |s: &Segment| if i == 1 { s.mid().0 } else { s.mid().1 };
        let (lo, hi) = of.iter().map(across).fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
        hi - lo
    };
    let (agree, mut rest): (Vec<Segment>, Vec<Segment>) = segs.iter().partition(|s| s.points_at(v, wide));
    let agree_long = long(&agree);
    if inside(v) {
        return Err(Refused::MeetInside);
    }
    if agree.len() < 3 {
        return Err(Refused::TooFew);
    }
    let total = sum(&agree);
    if total < 0.5 {
        return Err(Refused::TooShort);
    }
    if apart(&agree) < 0.4 {
        return Err(Refused::OneObject);
    }
    if agree_long.len() < 2 || apart(&agree_long) < LONG_APART {
        return Err(Refused::TooShort);
    }
    // How far it turns the camera.
    let way = unit([v[0] / (FOCAL / 18.0), v[1] / (FOCAL / 18.0), v[2]]);
    let tilt = way[i].abs().min(1.0).acos().to_degrees();
    let (mut family, mut family_long) = (sum(segs), sum(&long(segs)));
    let mut rival = 0.0;
    if tilt > BIG_TILT || total < 0.6 * family {
        // Those that meet in the picture have no say.
        for _ in 0..4 {
            let Some((r, support)) = dominant(&rest, |_| true) else { break };
            if !inside(r) {
                rival = support;
                break;
            }
            let (scene, other): (Vec<Segment>, Vec<Segment>) = rest.iter().partition(|s| s.points_at(r, wide));
            if scene.is_empty() {
                break;
            }
            family -= sum(&scene);
            family_long -= sum(&long(&scene));
            rest = other;
        }
    }
    let total_long = sum(&agree_long);
    let share = if tilt > HUGE_TILT { 0.6 } else { 0.5 };
    if tilt > BIG_TILT && (agree_long.len() < 3 || total_long < share * family_long) {
        return Err(Refused::Disagree);
    }
    let settled = total >= 0.6 * family || (total >= 0.3 * family && total >= 2.0 * rival) || total_long >= 0.6 * family_long;
    if settled { Ok(()) } else { Err(Refused::Disagree) }
}

fn solve(segs: &[Segment], which: Which) -> Found {
    let (mut height, mut width) = rayon::join(|| Family::of(segs, 1), || Family::of(segs, 0));
    let asked = match which {
        Which::Auto => return auto(&mut height, &mut width),
        Which::Height => &height,
        Which::Width => &width,
    };
    asked.at?;
    let w = asked.alone().ok_or(Refused::TooFew)?;
    let t = w.tilt.map_or((0.0, 0.0), |t| (t.vertical, t.horizontal));
    if [w.degrees, t.0, t.1].iter().all(|v| v.abs() <= MAX_TILT) { Ok(w) } else { Err(Refused::TooSteep) }
}

fn auto(height: &mut Family, width: &mut Family) -> Found {
    // A camera that leans leans both: lines that say so alone are the
    // scene's (one side of many trees).
    let (up, across) = (height.turn(), width.turn());
    for (f, other) in [(&mut *height, across), (&mut *width, up)] {
        if let Some(w) = f.alone()
            && w.degrees.abs() > 3.0
            && other.is_none_or(|t| (t - w.degrees).abs() > 3.0)
        {
            f.at = Err(Refused::Disagree);
        }
    }
    if let (Ok(v), Ok(h)) = (height.at, width.at) {
        let w = of_meetings(Some(v), Some(h), None, None, LENSES);
        if turned(&w) < MOST_TILT {
            return Ok(w);
        }
    }
    // One alone: the least, a camera is seldom tilted much.
    let alone = [height.alone(), width.alone()].into_iter().flatten().min_by(|a, b| turned(a).total_cmp(&turned(b)));
    if let Some(w) = alone.filter(|w| turned(w) < MOST_TILT) {
        return Ok(w);
    }
    // A turn, by the family with the most lines.
    let (first, turn) = if width.total() >= height.total() { (&*width, across) } else { (&*height, up) };
    match turn {
        Some(d) if d.abs() <= MOST_TURN => Ok(Warp::from(d)),
        _ if alone.is_some() => Err(Refused::TooSteep),
        Some(_) => Err(Refused::TooTilted),
        None => Err(first.at.err().unwrap_or(Refused::Disagree)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perspective::{Homography, Tilt};

    const W: usize = 900;
    const H: usize = 600;

    /// A front of windows (upright and level edges, `rows` false: posts
    /// alone) as a camera that `warp` puts right sees it, on a negative.
    fn front(warp: &Warp, rows: bool) -> Vec<f32> {
        let f: Homography = warp.onto((W as f64, H as f64));
        let mut state = 7u32;
        (0..W * H)
            .map(|i| {
                let (x, y) = f.apply((i % W) as f64 + 0.5, (i / W) as f64 + 0.5);
                let dark = x.rem_euclid(130.0) < 50.0 && (!rows || y.rem_euclid(110.0) < 60.0);
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                let grain = (state >> 16) as f32 / 65536.0 - 0.5;
                10f32.powf(-(if dark { 0.5 } else { 1.0 }) + 0.05 * grain)
            })
            .collect()
    }

    fn whole() -> Rect {
        Rect { x: 0, y: 0, width: W, height: H }
    }

    fn tilt(vertical: f64, horizontal: f64, degrees: f64) -> Warp {
        Warp { degrees, tilt: Some(Tilt { vertical, horizontal, focal: FOCAL }), stretch: 0.0 }
    }

    fn look(p: &[f32], which: Which) -> Found {
        find(p, W, H, whole(), Film::Negative, which)
    }

    /// Where an upright and a level line of the scene end: straight?
    fn straight(found: &Warp, scene: &Warp) -> (f64, f64) {
        let size = (W as f64, H as f64);
        let (back, onto) = (scene.back(size), found.onto(size));
        let lean = |a: (f64, f64), b: (f64, f64)| {
            let [a, b] = [a, b].map(|p| back.apply(p.0, p.1)).map(|p| onto.apply(p.0, p.1));
            ((b.0 - a.0).abs().min((b.1 - a.1).abs()) / (b.0 - a.0).hypot(b.1 - a.1)).asin().to_degrees()
        };
        let most = |l: [((f64, f64), (f64, f64)); 2]| l.into_iter().map(|(a, b)| lean(a, b)).fold(0.0, f64::max);
        (most([((200.0, 100.0), (200.0, 500.0)), ((700.0, 100.0), (700.0, 500.0))]), most([((200.0, 100.0), (700.0, 100.0)), ((200.0, 500.0), (700.0, 500.0))]))
    }

    #[test]
    fn a_front_is_put_right() {
        for scene in [tilt(10.0, 0.0, 0.0), tilt(-8.0, 6.0, 2.0), tilt(0.0, -11.0, -1.0), tilt(0.0, 0.0, 2.5)] {
            let w = look(&front(&scene, true), Which::Auto).unwrap_or_else(|e| panic!("{scene:?}: {e:?}"));
            let (up, level) = straight(&w, &scene);
            assert!(up < 0.3 && level < 0.3, "{scene:?}: {w:?}, {up} {level}");
        }
    }

    /// Posts alone: upright, whatever is level.
    #[test]
    fn posts_alone_are_put_upright() {
        let scene = tilt(9.0, 0.0, 0.0);
        for which in [Which::Auto, Which::Height] {
            let w = look(&front(&scene, false), which).unwrap();
            assert!(straight(&w, &scene).0 < 0.3, "{w:?}");
        }
        assert!(look(&front(&scene, false), Which::Width).is_err());
    }

    /// Too much to be done unasked, not when asked.
    #[test]
    fn a_strong_tilt_waits_to_be_asked() {
        let scene = tilt(24.0, 0.0, 0.0);
        let p = front(&scene, false);
        assert_eq!(look(&p, Which::Auto), Err(Refused::TooSteep));
        assert!(straight(&look(&p, Which::Height).unwrap(), &scene).0 < 0.5);
    }

    /// Nothing straight, nothing done; nor on an empty picture.
    #[test]
    fn nothing_to_go_by() {
        let mut state = 5u32;
        let mut grain = || {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            0.1 + 0.1 * (state >> 16) as f32 / 65536.0
        };
        let grain: Vec<f32> = (0..W * H).map(|_| grain()).collect();
        assert!(look(&grain, Which::Auto).is_err());
        for (w, h) in [(0, 0), (1, 1), (20, 3), (40, 40)] {
            let r = Rect { x: 0, y: 0, width: w, height: h };
            assert_eq!(find(&vec![0.2; w * h], w, h, r, Film::Positive, Which::Auto), Err(Refused::TooFew));
        }
        // A picture of nothing in a scan.
        let p = front(&Warp::default(), true);
        assert!(find(&p, W, H, Rect { x: W, y: H, width: 0, height: 0 }, Film::Negative, Which::Auto).is_err());
        assert!(Refused::ALL.iter().all(|r| !r.text().is_empty()));
    }

    /// Rays from a point of the picture: a scene's, not a camera's.
    #[test]
    fn rays_are_left_alone() {
        let p: Vec<f32> = (0..W * H)
            .map(|i| {
                let (x, y) = ((i % W) as f64 - 450.0, (i / W) as f64 - 250.0);
                if y.atan2(x).to_degrees().rem_euclid(12.0) < 6.0 { 0.1 } else { 0.4 }
            })
            .collect();
        for which in [Which::Auto, Which::Height, Which::Width] {
            assert!(look(&p, which).is_err(), "{which:?}: {:?}", look(&p, which));
        }
    }

    #[test]
    fn every_level_gives_the_same_gradients() {
        let v = front(&tilt(5.0, 0.0, 0.0), true);
        let run = |level| {
            let mut out = [vec![0f32; W - 2], vec![0f32; W - 2], vec![0f32; W - 2]];
            let [m, c, s] = &mut out;
            gradients(level, m, c, s, &v[..W], &v[W..2 * W], &v[2 * W..3 * W]);
            out
        };
        let plain = run(simd::Level::SCALAR);
        for level in simd::available() {
            assert!(run(level) == plain, "{level:?}");
        }
    }

    /// A segment from a point to another, in the scene's long edge from its middle.
    fn seg(a: (f64, f64), b: (f64, f64)) -> Segment {
        Segment { a, b }
    }

    /// Posts at `xs`, `y` high from the middle, leaning as `meet` high above would have them;
    /// 0: not at all.
    fn posts(xs: &[f64], y: f64, meet: f64) -> Vec<Segment> {
        let at = |x: f64, y: f64| if meet == 0.0 { x } else { x * (1.0 - y / meet) };
        xs.iter().map(|&x| seg((at(x, -y), -y), (at(x, y), y))).collect()
    }

    /// What is too little, too close together or at odds says nothing of the camera.
    #[test]
    fn each_refusal_has_its_lines() {
        let height = |s: &[Segment]| solve(s, Which::Height);
        assert!(height(&posts(&[-0.6, -0.2, 0.2, 0.6], 0.3, 6.0)).is_ok());
        assert_eq!(height(&posts(&[-0.5, 0.5], 0.3, 6.0)), Err(Refused::TooFew));
        assert_eq!(height(&posts(&[-0.6, 0.0, 0.6], 0.04, 6.0)), Err(Refused::TooShort));
        assert_eq!(height(&posts(&[0.3, 0.4, 0.5], 0.3, 6.0)), Err(Refused::OneObject));
        // Some lean one way, as many the other.
        let lean = |xs: [f64; 4], by: f64| xs.map(|x| seg((x - by, -0.3), (x + by, 0.3)));
        let odd = [lean([-0.7, -0.2, 0.3, 0.7], 0.06), lean([-0.5, 0.0, 0.1, 0.5], -0.06)].concat();
        assert_eq!(height(&odd), Err(Refused::Disagree));
        assert_eq!(solve(&[], Which::Auto), Err(Refused::TooFew));
        // Long enough together, none of them long.
        let pieces: Vec<f64> = (0..10).map(|k| -0.7 + 0.15 * f64::from(k)).collect();
        assert_eq!(height(&posts(&pieces, 0.05, 6.0)), Err(Refused::TooShort));
        // A strong tilt on the word of two long ones.
        let few = [posts(&[-0.6, 0.6], 0.3, 3.5), posts(&[-0.2, 0.2], 0.05, 3.5)].concat();
        assert_eq!(height(&few), Err(Refused::Disagree));
    }

    /// Lines that all lean the same: a picture turned, levelled unasked only if a little.
    #[test]
    fn a_picture_that_leans_too_much_waits_to_be_asked() {
        // Two long ones close together and short ones: no meeting point to trust, a turn.
        let leaning = |degrees: f64| -> Vec<Segment> {
            let (s, c) = degrees.to_radians().sin_cos();
            [0.0, 0.1, 0.2].iter().map(|&y| seg((-0.4 * c - y * s, -0.4 * s + y * c), (0.4 * c - y * s, 0.4 * s + y * c))).collect()
        };
        let w = solve(&leaning(3.0), Which::Auto).unwrap();
        assert!((w.degrees.abs() - 3.0).abs() < 0.1 && w.tilt.is_none(), "{w:?}");
        assert_eq!(solve(&leaning(9.0), Which::Auto), Err(Refused::TooTilted));
    }

    /// Lines that meet within the picture, a road or a floor, have no say on the posts.
    #[test]
    fn a_road_does_not_speak_for_the_posts() {
        let road: Vec<Segment> = [-20f64, -12.0, 12.0, 20.0].iter().flat_map(|a| {
            let (s, c) = a.to_radians().sin_cos();
            [1.0, -1.0].map(|way| seg((0.2 * s * way, 0.2 * c * way), (0.9 * s * way, 0.9 * c * way)))
        }).collect();
        let posts = posts(&[-0.6, -0.3, 0.3, 0.6], 0.3, 6.0);
        let alone = solve(&posts, Which::Height).unwrap();
        let with = solve(&[posts, road].concat(), Which::Height).unwrap();
        let tilt = |w: Warp| w.tilt.expect("a tilt").vertical;
        assert!((tilt(alone) - tilt(with)).abs() < 0.5, "{alone:?} {with:?}");
    }
}
