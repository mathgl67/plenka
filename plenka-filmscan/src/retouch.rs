// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Retouching by hand (`--retouch`): what the infrared pass and `--dust`
//! leave, a hair, a scratch, dust on detail, covered with a clean place of
//! the same picture, on the linear scan.
//!
//! - **Clone** copies the source, its edge soft.
//! - **Heal** takes the source's texture and grain, and the tone from around
//!   the defect: the ratio of the two surroundings, measured along the
//!   stroke's edge, is carried inside without a seam ([`membrane`]).
//!   Without a source, the tone alone is carried inside, with the grain
//!   mirrored from around it, as for an infrared defect.
//!
//! Places are in mm of the scan as it was read, before its lean is taken
//! out: a stroke stays on its speck with the deskew on or off. (Masks, whose
//! edges are soft, are placed on the straightened scan.) The way to the
//! source is a whole number of pixels: an interpolation would soften the
//! grain.
//!
//! How a source is chosen ([`source`]), candidates on rings around the
//! stroke scored by how their surroundings match, is adapted from LightCraft
//! (`crates/pipeline/src/spots.rs`, Copyright (c) 2026 ArtCraft Team and the
//! LightCraft contributors, MIT license: its text is in `zone.rs`).

use crate::deskew::Skew;
use crate::frames::Rect;
use crate::zone::{mm, place_of, places, Place, Shape, Stroke, Zone, SMALL_MM};
use rayon::prelude::*;

/// Most strokes on a frame.
pub const MAX_STAMPS: usize = 1000;
/// Most points in a stroke.
pub const MAX_POINTS: usize = 2000;
/// The widest stroke, mm.
pub const MAX_SIZE: f64 = 5.0;
/// The edge's softness of a stroke that does not say it.
pub const FEATHER: f64 = 0.3;

/// What a stroke does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Heal,
    Clone,
}

/// A stroke of the stamp.
#[derive(Clone, Debug, PartialEq)]
pub struct Stamp {
    pub kind: Kind,
    /// Its diameter, mm.
    pub size: f64,
    /// 0..1: the share of its radius over which its edge falls off.
    pub feather: f64,
    /// mm of the scan as read; one point is a dot.
    pub points: Vec<(f64, f64)>,
    /// From a place to its source, mm; none: filled from around it.
    pub from: Option<(f64, f64)>,
}

impl Stamp {
    /// `heal:SIZE:x,y x,y …` or `clone:SIZE:x,y …`, mm, then `;from=dx,dy`
    /// (the way to the source; a clone needs it) and `;feather=0..1`.
    pub fn parse(s: &str) -> Result<Stamp, String> {
        const WRONG: &str = "expected heal:SIZE:x,y x,y … or clone:SIZE:x,y … (mm), then ;from=dx,dy ;feather=0..1";
        let mut parts = s.split(';').map(str::trim);
        let mut head = parts.next().unwrap_or_default().splitn(3, ':');
        let kind = match head.next().map(str::trim) {
            Some("heal") => Kind::Heal,
            Some("clone") => Kind::Clone,
            _ => return Err(WRONG.into()),
        };
        let size = place_of(head.next().ok_or(WRONG)?)?;
        if !(SMALL_MM..=MAX_SIZE).contains(&size) {
            return Err(format!("a stroke's size is from {SMALL_MM} to {MAX_SIZE} mm"));
        }
        let mut points = Vec::new();
        for p in head.next().ok_or(WRONG)?.split_whitespace() {
            if points.len() >= MAX_POINTS {
                return Err(format!("more than {MAX_POINTS} points in a stroke"));
            }
            let (x, y) = p.split_once(',').ok_or(WRONG)?;
            points.push((place_of(x)?, place_of(y)?));
        }
        if points.is_empty() {
            return Err(WRONG.into());
        }
        let mut t = Stamp { kind, size, feather: FEATHER, points, from: None };
        let mut seen = Vec::new();
        for part in parts.filter(|p| !p.is_empty()) {
            let (name, v) = part.split_once('=').ok_or(WRONG)?;
            let name = name.trim();
            if seen.contains(&name) {
                return Err(format!("{name}: given twice"));
            }
            match name {
                "from" => {
                    let [x, y] = places(v)?[..] else { return Err("from: expected dx,dy in mm".into()) };
                    t.from = Some((x, y));
                }
                "feather" => t.feather = v.trim().parse().ok().filter(|v| (0.0..=1.0).contains(v)).ok_or("feather: expected a number from 0 to 1")?,
                _ => return Err(WRONG.into()),
            }
            seen.push(name);
        }
        if kind == Kind::Clone && t.from.is_none_or(|f| f == (0.0, 0.0)) {
            return Err("a clone needs its source: ;from=dx,dy".into());
        }
        Ok(t)
    }

    /// As [`Stamp::parse`] reads it, places to 0.01 mm.
    pub fn text(&self) -> String {
        let points: Vec<String> = self.points.iter().map(|p| format!("{},{}", mm(p.0), mm(p.1))).collect();
        let mut s = format!("{}:{}:{}", if self.kind == Kind::Heal { "heal" } else { "clone" }, mm(self.size), points.join(" "));
        if let Some(f) = self.from {
            s += &format!(";from={},{}", mm(f.0), mm(f.1));
        }
        if self.feather != FEATHER {
            s += &format!(";feather={}", self.feather);
        }
        s
    }

    /// Its path on the straightened scan of `size` mm.
    pub fn path(&self, lean: Option<Skew>, size: (f64, f64)) -> Vec<(f64, f64)> {
        self.points.iter().map(|&p| lean.map_or(p, |l| l.straightened(p, size))).collect()
    }
}

/// The size, mm, of a whole scan at `place`.
fn film(w: usize, h: usize, place: &Place) -> (f64, f64) {
    (w as f64 * place.dx.0, h as f64 * place.dy.1)
}

/// Lay `stamps`, in their order, on the linear planes (`w` x `h`) of a whole
/// scan at `place`, neither turned nor cropped, whose lean `lean` was taken
/// out.
pub fn apply(planes: &mut [Vec<f32>], w: usize, h: usize, place: &Place, lean: Option<Skew>, stamps: &[Stamp]) {
    if w == 0 || h == 0 {
        return;
    }
    let size = film(w, h, place);
    for s in stamps {
        lay(planes, w, h, place, s, s.path(lean, size));
    }
}

/// The pixels of `path` and `r` pixels around, within a frame `w` x `h`.
fn around(path: &[(f64, f64)], r: f64, w: usize, h: usize) -> Option<Rect> {
    let fold = |of: fn(&(f64, f64)) -> f64| path.iter().map(of).fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
    let ((x0, x1), (y0, y1)) = (fold(|p| p.0), fold(|p| p.1));
    let span = |a: f64, b: f64, n: usize| ((a - r).floor().clamp(0.0, n as f64) as usize, (b + r).ceil().clamp(0.0, n as f64) as usize);
    let ((x0, x1), (y0, y1)) = (span(x0, x1, w), span(y0, y1, h));
    (x0 < x1 && y0 < y1).then(|| Rect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 })
}

/// `s`, its path `path` (mm) on the straightened scan.
fn lay(planes: &mut [Vec<f32>], w: usize, h: usize, place: &Place, s: &Stamp, path: Vec<(f64, f64)>) {
    let px: Vec<(f64, f64)> = path.iter().map(|&p| place.pixel(p)).collect();
    let r = s.size / 2.0 / place.dx.0;
    let Some(inner) = around(&px, r + 1.0, w, h) else { return };
    let whole = |v: f64, step: f64, lo: usize, hi: usize, n: usize| ((v / step).round() as isize).clamp(-(lo as isize), (n - hi) as isize);
    // The source whole in the scan, moved in if it is not.
    let from = s
        .from
        .map(|f| (whole(f.0, place.dx.0, inner.x, inner.x + inner.width, w), whole(f.1, place.dy.1, inner.y, inner.y + inner.height, h)))
        .filter(|&f| f != (0, 0));
    if from.is_none() && s.kind == Kind::Clone {
        return;
    }
    // Around it, what the tone is measured on, or the grain taken from.
    let margin = if from.is_none() { r + 8.0 } else { TONE as f64 + 3.0 };
    let Some(b) = around(&px, r + 1.0 + margin, w, h) else { return };
    let weights = Zone { strokes: vec![Stroke { erase: false, size: s.size, feather: s.feather, opacity: 1.0, points: path }], ..Zone::new(Shape::Brush) }.weights(place, b);
    let mask: Vec<u8> = weights.iter().map(|&v| if v > 0.0 { 255 } else { 0 }).collect();
    planes.par_iter_mut().for_each(|p| {
        let old = crate::crop::crop_plane(p, w, b);
        let new = match from {
            None => {
                let mut q = old.clone();
                crate::ice::fill_by(&mut q, b.width, b.height, &mask, smoothly);
                q
            }
            Some(way) => {
                let source = Source { plane: p, w, h, at: b, way };
                let copy: Vec<f32> = (0..old.len()).map(|i| if mask[i] != 0 { source.get(i % b.width, i / b.width).unwrap_or(old[i]) } else { old[i] }).collect();
                if s.kind == Kind::Clone { copy } else { toned(copy, &old, &source, &mask) }
            }
        };
        for (y, row) in p.chunks_mut(w).skip(b.y).take(b.height).enumerate() {
            for (x, v) in row[b.x..b.x + b.width].iter_mut().enumerate() {
                let i = y * b.width + x;
                if mask[i] != 0 {
                    *v += (new[i] - *v) * weights[i];
                }
            }
        }
    });
}

/// How far the tone beside a stroke is averaged, pixels: over the grain.
const TONE: usize = 5;

/// The source of a box `at` of a plane, `way` pixels from it.
struct Source<'a> {
    plane: &'a [f32],
    w: usize,
    h: usize,
    at: Rect,
    way: (isize, isize),
}

impl Source<'_> {
    /// Of pixel (`x`, `y`) of the box, within the scan.
    fn get(&self, x: usize, y: usize) -> Option<f32> {
        let x = (self.at.x + x).checked_add_signed(self.way.0).filter(|&x| x < self.w)?;
        let y = (self.at.y + y).checked_add_signed(self.way.1).filter(|&y| y < self.h)?;
        Some(self.plane[y * self.w + x])
    }
}

/// `copy`, the source under `mask`, brought to the tone around the mask in
/// `old`.
fn toned(mut copy: Vec<f32>, old: &[f32], source: &Source, mask: &[u8]) -> Vec<f32> {
    let (w, h) = (source.at.width, source.at.height);
    let window = |i: usize, r: usize| {
        let (x, y) = (i % w, i / w);
        (y.saturating_sub(r)..(y + r + 1).min(h)).flat_map(move |v| (x.saturating_sub(r)..(x + r + 1).min(w)).map(move |u| (u, v)))
    };
    // Beside the mask, how much lighter the defect's surroundings are than
    // the source's; carried inside from there.
    let mut ratio = vec![0.0f32; w * h];
    let mut kind = kinds(mask, w, h);
    for i in (0..w * h).filter(|&i| mask[i] == 0) {
        if kind[i] != Px::Known {
            continue;
        }
        let (mut a, mut b) = (0.0f32, 0.0f32);
        for (u, v) in window(i, TONE).filter(|&(u, v)| mask[v * w + u] == 0) {
            if let Some(s) = source.get(u, v) {
                a += old[v * w + u];
                b += s;
            }
        }
        if a > 0.0 && b > 0.0 {
            ratio[i] = (a / b).clamp(0.05, 20.0).ln();
        } else {
            kind[i] = Px::Outside;
        }
    }
    membrane(&mut ratio, &kind, w, h);
    copy.par_iter_mut().zip(&ratio).zip(mask).filter(|(_, m)| **m != 0).for_each(|((c, r), _)| *c *= r.exp());
    copy
}

/// The tone around `mask` carried smoothly into it: what a defect without a
/// source is filled with, before its grain.
fn smoothly(p: &mut [f32], w: usize, h: usize, mask: &[u8]) {
    let kind = kinds(mask, w, h);
    let mut tone = vec![0.0f32; w * h];
    for i in (0..w * h).filter(|&i| kind[i] == Px::Known) {
        let (x, y) = (i % w, i / w);
        let (mut sum, mut n) = (0.0f32, 0.0f32);
        for v in y.saturating_sub(TONE)..(y + TONE + 1).min(h) {
            for u in x.saturating_sub(TONE)..(x + TONE + 1).min(w) {
                if mask[v * w + u] == 0 {
                    sum += p[v * w + u];
                    n += 1.0;
                }
            }
        }
        tone[i] = sum / n;
    }
    membrane(&mut tone, &kind, w, h);
    p.iter_mut().zip(&tone).zip(mask).filter(|(_, m)| **m != 0).for_each(|((p, t), _)| *p = *t);
}

/// A pixel of a [`membrane`].
#[derive(Clone, Copy, PartialEq)]
enum Px {
    /// Neither read nor written.
    Outside,
    /// On its edge: kept.
    Known,
    /// To be found.
    Unknown,
}

/// The pixels of `mask`, and those that touch it.
fn kinds(mask: &[u8], w: usize, h: usize) -> Vec<Px> {
    let mut kind = vec![Px::Outside; w * h];
    for i in (0..w * h).filter(|&i| mask[i] != 0) {
        let (x, y) = (i % w, i / w);
        for v in y.saturating_sub(1)..(y + 2).min(h) {
            for u in x.saturating_sub(1)..(x + 2).min(w) {
                if mask[v * w + u] == 0 {
                    kind[v * w + u] = Px::Known;
                }
            }
        }
        kind[i] = Px::Unknown;
    }
    kind
}

/// Rounds of relaxation at each size of a [`membrane`].
const ROUNDS: usize = 12;

/// The unknown values of `p` as a soap film held at the known ones: each the
/// mean of its four neighbours, no seam anywhere. Found on a grid half as
/// fine first, then relaxed.
fn membrane(p: &mut [f32], kind: &[Px], w: usize, h: usize) {
    if !kind.contains(&Px::Unknown) {
        return;
    }
    if w > 2 || h > 2 {
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let (mut coarse, mut ck) = (vec![0.0f32; cw * ch], vec![Px::Outside; cw * ch]);
        for y in 0..ch {
            for x in 0..cw {
                let (mut sum, mut n, mut unknown) = (0.0, 0.0, false);
                for v in 2 * y..(2 * y + 2).min(h) {
                    for u in 2 * x..(2 * x + 2).min(w) {
                        match kind[v * w + u] {
                            Px::Known => (sum, n) = (sum + p[v * w + u], n + 1.0),
                            Px::Unknown => unknown = true,
                            Px::Outside => {}
                        }
                    }
                }
                if n > 0.0 {
                    (coarse[y * cw + x], ck[y * cw + x]) = (sum / n, Px::Known);
                } else if unknown {
                    ck[y * cw + x] = Px::Unknown;
                }
            }
        }
        membrane(&mut coarse, &ck, cw, ch);
        for i in (0..w * h).filter(|&i| kind[i] == Px::Unknown) {
            // Between the four nearest coarse pixels.
            let (x, y) = (i % w, i / w);
            let (near, far) = (|v: usize| v / 2, |v: usize, n: usize| if v.is_multiple_of(2) { (v / 2).saturating_sub(1) } else { (v / 2 + 1).min(n - 1) });
            let (mut sum, mut n) = (0.0, 0.0);
            for (u, v, k) in [(near(x), near(y), 9.0), (far(x, cw), near(y), 3.0), (near(x), far(y, ch), 3.0), (far(x, cw), far(y, ch), 1.0)] {
                if ck[v * cw + u] != Px::Outside {
                    sum += k * coarse[v * cw + u];
                    n += k;
                }
            }
            p[i] = sum / n;
        }
    }
    let unknown: Vec<usize> = (0..w * h).filter(|&i| kind[i] == Px::Unknown).collect();
    for _ in 0..ROUNDS {
        for &i in &unknown {
            let (x, y) = (i % w, i / w);
            let (mut sum, mut n) = (0.0f32, 0.0f32);
            for j in [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)].into_iter().flatten() {
                if kind[j] != Px::Outside {
                    sum += p[j];
                    n += 1.0;
                }
            }
            if n > 0.0 {
                p[i] = sum / n;
            }
        }
    }
}

/// The rings a source is looked for on, in radii of the stroke.
const RINGS: [f64; 5] = [2.4, 3.2, 4.2, 6.0, 9.0];
/// The directions tried on each.
const WAYS: usize = 16;
/// Most places a path is compared at.
const PLACES: usize = 48;

/// The way (mm, as [`Stamp::from`]) to the clean place that suits `stamp`
/// best on a scan as [`apply`] takes it: the texture around it as around the
/// stroke, nothing standing out in it, clear of the stroke and whole in the
/// scan. Not within a radius of `avoid`: another one is asked. None: there
/// is none.
pub fn source(planes: &[&[f32]], w: usize, h: usize, place: &Place, lean: Option<Skew>, stamp: &Stamp, avoid: Option<(f64, f64)>) -> Option<(f64, f64)> {
    if w == 0 || h == 0 {
        return None;
    }
    let path: Vec<(f64, f64)> = stamp.path(lean, film(w, h, place)).iter().map(|&p| place.pixel(p)).collect();
    let r = (stamp.size / 2.0 / place.dx.0).max(1.0);
    let path = spaced(&path, r);
    // The density at a place, its grain averaged.
    let density = |p: &[f32], (x, y): (f64, f64)| {
        let (x, y) = ((x.max(0.0) as usize).min(w - 1), (y.max(0.0) as usize).min(h - 1));
        let (mut sum, mut n) = (0.0, 0.0f64);
        for v in y.saturating_sub(1)..(y + 2).min(h) {
            for u in x.saturating_sub(1)..(x + 2).min(w) {
                sum += p[v * w + u] as f64;
                n += 1.0;
            }
        }
        -(sum / n).max(1e-5).log10()
    };
    let far = |p: (f64, f64), by: f64| path.iter().all(|q| (p.0 - q.0).hypot(p.1 - q.1) >= by);
    let turn = |k: usize, n: usize| (k as f64 / n as f64 * std::f64::consts::TAU).sin_cos();
    // Beside the stroke, and in it.
    let within = |(x, y): (f64, f64)| x >= 0.0 && y >= 0.0 && x < w as f64 && y < h as f64;
    let beside: Vec<(f64, f64)> = path
        .iter()
        .flat_map(|p| (0..8).map(move |k| (p, k)))
        .map(|(p, k)| (p.0 + 1.5 * r * turn(k, 8).1, p.1 + 1.5 * r * turn(k, 8).0))
        .filter(|&q| far(q, 1.3 * r) && within(q))
        .collect();
    let inside: Vec<(f64, f64)> = path.iter().flat_map(|p| std::iter::once(*p).chain((0..4).map(|k| (p.0 + 0.6 * r * turn(k, 4).1, p.1 + 0.6 * r * turn(k, 4).0)))).collect();
    if beside.is_empty() {
        return None;
    }
    let here: Vec<Vec<f64>> = planes.iter().map(|p| beside.iter().map(|&q| density(p, q)).collect()).collect();
    let score = |way: (f64, f64)| -> f64 {
        let at = |q: &(f64, f64)| (q.0 + way.0, q.1 + way.1);
        planes
            .iter()
            .zip(&here)
            .map(|(p, here)| {
                let there: Vec<f64> = beside.iter().map(|q| density(p, at(q))).collect();
                let n = there.len() as f64;
                let off = here.iter().zip(&there).map(|(a, b)| a - b).sum::<f64>() / n;
                // The tone is healed: its evenness counts more than it does.
                let spread = (here.iter().zip(&there).map(|(a, b)| (a - b - off).powi(2)).sum::<f64>() / n).sqrt();
                let mean = there.iter().sum::<f64>() / n;
                let stands = inside.iter().map(|q| (density(p, at(q)) - mean).abs()).fold(0.0, f64::max);
                spread + 0.25 * off.abs() + 0.5 * stands
            })
            .sum()
    };
    let fits = |way: (f64, f64)| path.iter().all(|p| {
        let q = (p.0 + way.0, p.1 + way.1);
        q.0 - r >= 0.0 && q.1 - r >= 0.0 && q.0 + r <= w as f64 && q.1 + r <= h as f64 && far(q, 2.1 * r)
    });
    let avoid = avoid.map(|a| (a.0 / place.dx.0, a.1 / place.dy.1));
    let best = RINGS
        .iter()
        .flat_map(|ring| (0..WAYS).map(move |k| (ring, k)))
        .map(|(ring, k)| (turn(k, WAYS).1 * ring * r, turn(k, WAYS).0 * ring * r))
        .filter(|&d| avoid.is_none_or(|a| (a.0 - d.0).hypot(a.1 - d.1) > r) && fits(d))
        .map(|d| (score(d), d))
        // The first of those equal: the nearest.
        .min_by(|a, b| a.0.total_cmp(&b.0))?
        .1;
    Some((mm(best.0 * place.dx.0), mm(best.1 * place.dy.1))).filter(|&f| f != (0.0, 0.0))
}

/// Places along `path`, at most `step` apart, [`PLACES`] at most.
fn spaced(path: &[(f64, f64)], step: f64) -> Vec<(f64, f64)> {
    let mut all: Vec<(f64, f64)> = path.first().copied().into_iter().collect();
    for p in path.windows(2) {
        let n = ((p[1].0 - p[0].0).hypot(p[1].1 - p[0].1) / step).ceil().clamp(1.0, 1e4) as usize;
        all.extend((1..=n).map(|k| k as f64 / n as f64).map(|t| (p[0].0 + (p[1].0 - p[0].0) * t, p[0].1 + (p[1].1 - p[0].1) * t)));
    }
    let every = all.len().div_ceil(PLACES).max(1);
    all.into_iter().step_by(every).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DPI: f64 = 2540.0; // 0.01 mm a pixel

    fn noise(i: usize) -> f32 {
        ((i.wrapping_mul(2_654_435_761) >> 7) % 1000) as f32 / 1000.0 - 0.5
    }

    /// A slope of tone with grain, and a dark hair and speck on it.
    fn scan(w: usize, h: usize, channels: usize, dirty: bool) -> Vec<Vec<f32>> {
        (0..channels)
            .map(|c| {
                (0..w * h)
                    .map(|i| {
                        let (x, y) = (i % w, i / w);
                        let v = (0.1 + 0.3 * x as f32 / w as f32 + 0.05 * c as f32) * (1.0 + 0.2 * noise(i + c * 77_777));
                        let speck = (x as f32 - 200.0).hypot(y as f32 - 100.0) < 7.0;
                        let hair = (60..160).contains(&x) && (y as i32 - 40 - x as i32 / 4).abs() < 3;
                        if dirty && (speck || hair) { v * 0.2 } else { v }
                    })
                    .collect()
            })
            .collect()
    }

    fn stats(p: &[f32], w: usize, r: Rect) -> (f32, f32) {
        let v: Vec<f32> = (r.y..r.y + r.height).flat_map(|y| p[y * w + r.x..y * w + r.x + r.width].iter().copied()).collect();
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        (mean, (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt())
    }

    #[test]
    fn text_reads_back() {
        for s in ["heal:0.4:12.3,8.1", "heal:0.4:12.3,8.1 13,9.25;from=1.2,-0.5", "clone:1:0,0;from=0,2;feather=0.5"] {
            assert_eq!(Stamp::parse(s).unwrap().text(), s);
        }
        let long = format!("heal:1:{}", "1,1 ".repeat(MAX_POINTS + 1));
        for bad in ["", "heal", "heal:1", "heal:1:", "heal:0:1,1", "heal:9:1,1", "heal:nan:1,1", "heal:1:1", "heal:1:1,inf", "clone:1:1,1", "clone:1:1,1;from=0,0", "heal:1:1,1;from=1", "heal:1:1,1;feather=2", "heal:1:1,1;from=1,1;from=1,1", "spot:1:1,1", &long] {
            assert!(Stamp::parse(bad).is_err(), "{bad}");
        }
    }

    /// The defects gone, the tone and the grain as without them; nothing
    /// else touched.
    #[test]
    fn healed_as_if_clean() {
        let (w, h) = (300, 200);
        let place = Place::of_scan((w, h), DPI, (w, h));
        let hair = "heal:0.12:0.55,0.54 1.65,0.81";
        for channels in [1, 3] {
            for from in ["", ";from=0,0.4", ";from=-0.5,0.3"] {
                let mut p = scan(w, h, channels, true);
                let before = p.clone();
                let stamps: Vec<Stamp> = [format!("heal:0.22:2.005,1.005{from}"), format!("{hair}{from}")].iter().map(|s| Stamp::parse(s).unwrap()).collect();
                apply(&mut p, w, h, &place, None, &stamps);
                for (p, clean) in p.iter().zip(&scan(w, h, channels, false)) {
                    for r in [Rect { x: 194, y: 94, width: 13, height: 13 }, Rect { x: 96, y: 62, width: 24, height: 7 }] {
                        let ((m, sd), (want, grain)) = (stats(p, w, r), stats(clean, w, r));
                        assert!((m / want - 1.0).abs() < 0.05, "{from}: tone {m} for {want}");
                        assert!((0.6..1.5).contains(&(sd / grain)), "{from}: grain {sd} for {grain}");
                    }
                }
                let far = |i: usize| (i % w) as f64 > 220.0 || i / w > 120;
                assert!((0..w * h).filter(|&i| far(i)).all(|i| p[0][i] == before[0][i]));
            }
        }
    }

    /// No seam in a healed spot, wide or not, on a tone that changes in every
    /// direction, whatever its source's tone.
    #[test]
    fn no_seam() {
        let (w, h) = (300, 200);
        let place = Place::of_scan((w, h), DPI, (w, h));
        let tone = |i: usize| {
            let (x, y) = ((i % w) as f32 / 300.0, (i / w) as f32 / 200.0);
            0.2 + 0.2 * x * y + 0.1 * (x * 5.0).sin() * (y * 4.0).cos()
        };
        let clean: Vec<f32> = (0..w * h).map(tone).collect();
        let step = |p: &[f32]| (0..(h - 1) * w).filter(|i| i % w < w - 1).map(|i| (p[i] - p[i + 1]).abs().max((p[i] - p[i + w]).abs())).fold(0.0, f32::max);
        for s in ["heal:0.8:1.5,1", "heal:0.8:1.5,1;from=0.9,0.2", "heal:0.3:1.2,1.1;from=-0.5,-0.4", "heal:0.2:0.6,0.5 1.4,1.2;from=0.6,0"] {
            let mut p = vec![clean.clone()];
            apply(&mut p, w, h, &place, None, &[Stamp::parse(s).unwrap()]);
            assert!(step(&p[0]) < 3.0 * step(&clean), "{s}: {} for {}", step(&p[0]), step(&clean));
        }
    }

    #[test]
    fn a_clone_is_the_source() {
        let (w, h) = (300, 200);
        let place = Place::of_scan((w, h), DPI, (w, h));
        let before = scan(w, h, 1, true);
        let mut p = before.clone();
        apply(&mut p, w, h, &place, None, &[Stamp::parse("clone:0.3:2.005,1.005;from=0.4,0.2;feather=0").unwrap()]);
        for (x, y) in [(200, 100), (195, 104), (210, 100)] {
            assert_eq!(p[0][y * w + x], before[0][(y + 20) * w + x + 40]);
        }
        // A source past the scan's edge is moved in; strokes outside do nothing.
        for s in ["clone:0.3:2.9,1.9;from=5,5", "heal:0.3:0.01,0.01;from=-2,-2", "heal:0.3:900,900;from=1,1", "heal:5:1,1;from=0.1,0", "heal:5:1,1", "heal:0.01:1,1"] {
            let mut p = before.clone();
            apply(&mut p, w, h, &place, None, &[Stamp::parse(s).unwrap()]);
            assert!(p[0].iter().all(|v| v.is_finite() && *v >= 0.0), "{s}");
        }
        apply(&mut [Vec::new()], 0, 0, &place, None, &[Stamp::parse("heal:1:1,1").unwrap()]);
    }

    /// The source chosen: clean, clear of the stroke, in the scan; another
    /// when asked.
    #[test]
    fn a_source_is_found() {
        let (w, h) = (300, 200);
        let place = Place::of_scan((w, h), DPI, (w, h));
        let p = scan(w, h, 3, true);
        let planes: Vec<&[f32]> = p.iter().map(|p| &p[..]).collect();
        for (s, r) in [("heal:0.22:2,1", 0.11), ("heal:0.12:0.55,0.54 1.65,0.81", 0.06), ("heal:0.22:0.12,0.12", 0.11)] {
            let s = Stamp::parse(s).unwrap();
            let f = source(&planes, w, h, &place, None, &s, None).unwrap();
            for q in s.points.iter().map(|p| (p.0 + f.0, p.1 + f.1)) {
                assert!(q.0 >= r - 0.02 && q.1 >= r - 0.02 && q.0 <= 3.0 && q.1 <= 2.0, "{q:?}");
                assert!((q.0 - 2.0).hypot(q.1 - 1.0) > 0.07 + r / 2.0, "on the speck: {q:?}");
            }
            let g = source(&planes, w, h, &place, None, &s, Some(f)).unwrap();
            assert!((f.0 - g.0).hypot(f.1 - g.1) > r - 0.02, "{f:?} {g:?}");
        }
        // As wide as the scan: no room.
        assert_eq!(source(&planes, w, h, &place, None, &Stamp::parse("heal:2:1.5,1").unwrap(), None), None);
    }

    /// Placed on the scan as read, a stroke falls on its speck once the lean
    /// is taken out.
    #[test]
    fn a_stroke_follows_the_lean() {
        let (w, h) = (400, 300);
        let place = Place::of_scan((w, h), DPI, (w, h));
        let read: Vec<f32> = (0..w * h).map(|i| if ((i % w) as f32 - 380.0).hypot((i / w) as f32 - 20.0) < 4.0 { 0.01 } else { 0.4 }).collect();
        let s = Stamp::parse("heal:0.13:3.805,0.205").unwrap();
        for lean in [Skew { horizontal: 2.0, vertical: 0.0 }, Skew { horizontal: -1.5, vertical: 2.5 }] {
            let mut p = vec![crate::deskew::straighten(&read, w, h, lean)];
            assert!(p[0].iter().any(|&v| v < 0.1));
            let q = s.points[0];
            let back = lean.read(lean.straightened(q, (4.0, 3.0)), (4.0, 3.0));
            assert!((back.0 - q.0).abs() < 1e-9 && (back.1 - q.1).abs() < 1e-9);
            apply(&mut p, w, h, &place, Some(lean), std::slice::from_ref(&s));
            assert!(p[0].iter().all(|&v| v > 0.38), "{lean:?}");
        }
    }
}
