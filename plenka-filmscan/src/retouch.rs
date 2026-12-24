// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Retouching by hand (`--retouch`): what the infrared pass and `--dust`
//! leave, a hair, a scratch, dust on detail, covered with a clean place of
//! the same picture, on the linear scan.
//!
//! - **Clone** copies the source, its edge soft.
//! - **Heal** takes the source's texture and grain, and the tone from around
//!   the defect: the ratio of the two surroundings, measured along the
//!   stroke's edge, is carried inside without a seam ([`Membrane`]).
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
use crate::stop::{Stop, Stopped};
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

    /// The way to its source as [`apply`] takes it: the source whole in the
    /// scan (straightened, `size` mm), moved in if it is not.
    pub fn from_within(&self, lean: Option<Skew>, size: (f64, f64)) -> Option<(f64, f64)> {
        let path = self.path(lean, size);
        let held = |v: f64, of: fn(&(f64, f64)) -> f64, size: f64| {
            let (lo, hi) = path.iter().map(of).fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p), m.1.max(p)));
            let (lo, hi) = ((lo - self.size / 2.0).max(0.0), (hi + self.size / 2.0).min(size));
            mm(v.max(-lo).min((size - hi).max(-lo)))
        };
        self.from.map(|f| (held(f.0, |p| p.0, size.0), held(f.1, |p| p.1, size.1)))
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
    let _ = apply_until(planes, w, h, place, lean, stamps, Stop::NEVER);
}

/// [`apply`], given up midway once `stop` says so.
///
/// What does not depend on the picture (the pixels under each stroke, their
/// weights, their neighbours) is worked out once, the strokes in parallel;
/// then each plane takes the strokes in their order.
pub fn apply_until(planes: &mut [Vec<f32>], w: usize, h: usize, place: &Place, lean: Option<Skew>, stamps: &[Stamp], stop: Stop) -> Result<(), Stopped> {
    if w == 0 || h == 0 {
        return Ok(());
    }
    let size = film(w, h, place);
    for some in stamps.chunks(TOGETHER) {
        let patches: Vec<Patch> = some.par_iter().filter(|_| !stop.stopped()).filter_map(|s| Patch::new(s, s.path(lean, size), w, h, place)).collect();
        stop.check()?;
        planes.par_iter_mut().for_each(|p| patches.iter().take_while(|_| !stop.stopped()).for_each(|patch| patch.lay(p, w, h)));
        stop.check()?;
    }
    Ok(())
}

/// Strokes worked out at once: what a long one takes is a few MB.
const TOGETHER: usize = 32;

/// The pixels of `path` and `r` pixels around, within a frame `w` x `h`.
fn around(path: &[(f64, f64)], r: f64, w: usize, h: usize) -> Option<Rect> {
    let fold = |of: fn(&(f64, f64)) -> f64| path.iter().map(of).fold((f64::MAX, f64::MIN), |m, v| (m.0.min(v), m.1.max(v)));
    let ((x0, x1), (y0, y1)) = (fold(|p| p.0), fold(|p| p.1));
    let span = |a: f64, b: f64, n: usize| ((a - r).floor().clamp(0.0, n as f64) as usize, (b + r).ceil().clamp(0.0, n as f64) as usize);
    let ((x0, x1), (y0, y1)) = (span(x0, x1, w), span(y0, y1, h));
    (x0 < x1 && y0 < y1).then(|| Rect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 })
}

/// No pixel, in [`Tiles`].
const NONE: u32 = u32::MAX;
/// A tile's side, pixels.
const SIDE: usize = 32;

/// Numbers given to some of the pixels of a box, kept in tiles: a scratch
/// across a scan costs what it covers, not the scan.
struct Tiles {
    /// The box's corner, and its tiles in a row.
    x: usize,
    y: usize,
    cols: usize,
    /// Where each tile of the box is in `kept` ([`NONE`]: nowhere).
    index: Vec<u32>,
    kept: Vec<[u32; SIDE * SIDE]>,
}

impl Tiles {
    fn new(b: Rect) -> Tiles {
        let cols = b.width.div_ceil(SIDE);
        Tiles { x: b.x, y: b.y, cols, index: vec![NONE; cols * b.height.div_ceil(SIDE)], kept: Vec::new() }
    }

    /// The tile of pixel (`x`, `y`), and its place in it; None out of the
    /// box, on its left too (`x` then wraps to a huge one).
    fn place(&self, x: usize, y: usize) -> Option<(usize, usize)> {
        let (x, y) = (x.wrapping_sub(self.x), y.wrapping_sub(self.y));
        let t = (y / SIDE).checked_mul(self.cols)?.checked_add(x / SIDE)?;
        (x / SIDE < self.cols && t < self.index.len()).then_some((t, y % SIDE * SIDE + x % SIDE))
    }

    /// The number of a pixel, [`NONE`] without one.
    fn get(&self, x: usize, y: usize) -> u32 {
        match self.place(x, y) {
            Some((t, i)) if self.index[t] != NONE => self.kept[self.index[t] as usize][i],
            _ => NONE,
        }
    }

    /// Number a pixel of the box.
    fn set(&mut self, x: usize, y: usize, n: u32) {
        let Some((t, i)) = self.place(x, y) else { return };
        if self.index[t] == NONE {
            self.index[t] = self.kept.len() as u32;
            self.kept.push([NONE; SIDE * SIDE]);
        }
        self.kept[self.index[t] as usize][i] = n;
    }
}

/// How far the tone beside a stroke is averaged, pixels: over the grain.
const TONE: usize = 5;

/// A stroke on a scan, all that does not depend on the picture worked out.
struct Patch {
    kind: Kind,
    /// From a pixel to its source.
    way: Option<(isize, isize)>,
    /// The pixels under it, row by row, and its weight on each.
    under: Vec<(usize, usize)>,
    weights: Vec<f32>,
    /// Those that touch it, where the tone around it is measured.
    edge: Vec<(usize, usize)>,
    /// The number of a pixel in `under`, then in `edge`.
    numbers: Tiles,
    /// The tone carried inside from the edge.
    film: Membrane,
    /// Without a source: the clean pixel each takes its grain from.
    donors: Vec<usize>,
}

impl Patch {
    /// `s`, its path `path` (mm) on the straightened scan; None when it
    /// covers nothing, or has nothing to cover it with.
    fn new(s: &Stamp, path: Vec<(f64, f64)>, w: usize, h: usize, place: &Place) -> Option<Patch> {
        let px: Vec<(f64, f64)> = path.iter().map(|&p| place.pixel(p)).collect();
        let r = s.size / 2.0 / place.dx.0;
        let inner = around(&px, r + 1.0, w, h)?;
        let whole = |v: f64, step: f64, lo: usize, hi: usize, n: usize| ((v / step).round() as isize).clamp(-(lo as isize), (n - hi) as isize);
        // The source whole in the scan, moved in if it is not.
        let way = s
            .from
            .map(|f| (whole(f.0, place.dx.0, inner.x, inner.x + inner.width, w), whole(f.1, place.dy.1, inner.y, inner.y + inner.height, h)))
            .filter(|&f| f != (0, 0));
        if way.is_none() && s.kind == Kind::Clone {
            return None;
        }
        // The pixels that touch it are numbered too.
        let b = around(&px, r + 2.0, w, h)?;
        let zone = Zone { strokes: vec![Stroke { erase: false, size: s.size, feather: s.feather, opacity: 1.0, points: path }], ..Zone::new(Shape::Brush) };
        let (under, weights) = covered(&zone, place, &px, r + 1.0, b);
        let mut numbers = Tiles::new(b);
        under.iter().enumerate().for_each(|(k, &(x, y))| numbers.set(x, y, k as u32));
        let mut patch = Patch { kind: s.kind, way, under, weights, edge: Vec::new(), numbers, film: Membrane::default(), donors: Vec::new() };
        if s.kind == Kind::Heal {
            patch.find_edge(w, h);
            if patch.edge.is_empty() && way.is_none() {
                return None;
            }
            let all: Vec<(usize, usize)> = patch.under.iter().chain(&patch.edge).copied().collect();
            patch.film = Membrane::new(&all, patch.under.len(), &patch.numbers);
            if way.is_none() {
                patch.donors = patch.find_donors(b, r, w, h);
            }
        }
        Some(patch)
    }

    /// Pixel (`x`, `y`) is under the stroke.
    fn covers(&self, x: usize, y: usize) -> bool {
        // Its edge is numbered from there on, and `NONE` is past them all.
        (self.numbers.get(x, y) as usize) < self.under.len()
    }

    /// The pixels that touch the stroke, those with something to measure.
    fn find_edge(&mut self, w: usize, h: usize) {
        for k in 0..self.under.len() {
            let (x, y) = self.under[k];
            for v in y.saturating_sub(1)..(y + 2).min(h) {
                for u in x.saturating_sub(1)..(x + 2).min(w) {
                    if self.numbers.get(u, v) == NONE && self.beside(u, v, w, h).next().is_some() {
                        self.numbers.set(u, v, (self.under.len() + self.edge.len()) as u32);
                        self.edge.push((u, v));
                    }
                }
            }
        }
    }

    /// The pixels around (`x`, `y`) out of the stroke, and their sources
    /// (without one, themselves), both in the scan (indices).
    fn beside(&self, x: usize, y: usize, w: usize, h: usize) -> impl Iterator<Item = (usize, usize)> {
        let way = self.way.unwrap_or((0, 0));
        (y.saturating_sub(TONE)..(y + TONE + 1).min(h)).filter_map(move |v| Some((v, v.checked_add_signed(way.1).filter(|&t| t < h)?))).flat_map(move |(v, t)| {
            (x.saturating_sub(TONE)..(x + TONE + 1).min(w))
                .filter(move |&u| !self.covers(u, v))
                .filter_map(move |u| Some((v * w + u, t * w + u.checked_add_signed(way.0).filter(|&s| s < w)?)))
        })
    }

    /// The donors of grain of the pixels under the stroke ([`crate::ice::donors`]),
    /// in the box `b`: by parts, each with what surrounds it.
    fn find_donors(&self, b: Rect, r: f64, w: usize, h: usize) -> Vec<usize> {
        let side = (4.0 * r).ceil().max(256.0) as usize;
        let margin = (2.0 * r).ceil() as usize + 8;
        let part = |(x, y): (usize, usize)| ((y - b.y) / side, (x - b.x) / side);
        let mut parts: Vec<(usize, usize)> = self.under.iter().map(|&p| part(p)).collect();
        parts.sort_unstable();
        parts.dedup();
        let mut out = vec![usize::MAX; self.under.len()];
        for at in parts {
            let (x0, y0) = ((b.x + at.1 * side).saturating_sub(margin), (b.y + at.0 * side).saturating_sub(margin));
            let (x1, y1) = ((b.x + (at.1 + 1) * side + margin).min(w), (b.y + (at.0 + 1) * side + margin).min(h));
            let cw = x1 - x0;
            let mask: Vec<u8> = (y0..y1).flat_map(|y| (x0..x1).map(move |x| if self.covers(x, y) { 255 } else { 0 })).collect();
            let (covered, donors) = crate::ice::donors(&mask, cw, y1 - y0);
            for (i, d) in covered.into_iter().zip(donors) {
                let p = (x0 + i % cw, y0 + i / cw);
                if part(p) == at && d != usize::MAX {
                    out[self.numbers.get(p.0, p.1) as usize] = (y0 + d / cw) * w + x0 + d % cw;
                }
            }
        }
        out
    }

    /// The stroke laid on the plane `p`.
    fn lay(&self, p: &mut [f32], w: usize, h: usize) {
        // The pixels it is covered with, from the plane before it.
        let mut new: Vec<f32> = match self.way {
            Some(way) => self.under.iter().map(|&(x, y)| p[y.saturating_add_signed(way.1) * w + x.saturating_add_signed(way.0)]).collect(),
            None => self.donors.iter().map(|&d| 1.0 + crate::ice::relative_grain(p, |j| !self.covers(j % w, j / w), w, h, d)).collect(),
        };
        if self.kind == Kind::Heal {
            // On the edge, the tone there: against the source's, as a ratio,
            // or itself.
            let mut tone = vec![0.0f32; self.under.len()];
            tone.extend(self.edge.iter().map(|&(x, y)| {
                let (mut here, mut there, mut n) = (0.0f32, 0.0f32, 0.0f32);
                for (i, j) in self.beside(x, y, w, h) {
                    (here, there, n) = (here + p[i], there + p[j], n + 1.0);
                }
                if self.way.is_some() { (here.max(1e-6) / there.max(1e-6)).clamp(0.05, 20.0).ln() } else { here / n }
            }));
            self.film.stretch(&mut tone);
            for (v, t) in new.iter_mut().zip(&tone) {
                *v *= if self.way.is_some() { t.exp() } else { *t };
            }
        }
        for ((&(x, y), v), k) in self.under.iter().zip(&new).zip(&self.weights) {
            let to = &mut p[y * w + x];
            *to += (v - *to) * k;
        }
    }
}

/// The pixels of the box `b` where `zone`, a stroke along `path` (pixels),
/// `reach` pixels wide on each side, has a weight; row by row.
fn covered(zone: &Zone, place: &Place, path: &[(f64, f64)], reach: f64, b: Rect) -> (Vec<(usize, usize)>, Vec<f32>) {
    // The tiles it may reach, from places along it.
    let cols = b.width.div_ceil(SIDE);
    let mut reached = vec![false; cols * b.height.div_ceil(SIDE)];
    let half = SIDE as f64 / 2.0;
    let mut mark = |p: (f64, f64)| {
        let Some(r) = around(&[p], reach + half, b.x + b.width, b.y + b.height) else { return };
        let span = |at: usize, len: usize, from: usize| (at.max(from) - from) / SIDE..(at + len).saturating_sub(from).div_ceil(SIDE);
        for row in span(r.y, r.height, b.y) {
            span(r.x, r.width, b.x).for_each(|t| reached[row * cols + t] = true);
        }
    };
    path.first().copied().into_iter().for_each(&mut mark);
    for s in path.windows(2) {
        let way = (s[1].0 - s[0].0, s[1].1 - s[0].1);
        let n = (way.0.hypot(way.1) / half).ceil().max(1.0) as usize;
        (1..=n).map(|k| k as f64 / n as f64).for_each(|t| mark((s[0].0 + way.0 * t, s[0].1 + way.1 * t)));
    }
    let tiles: Vec<Rect> = (0..reached.len())
        .filter(|&t| reached[t])
        .map(|t| (b.x + t % cols * SIDE, b.y + t / cols * SIDE))
        .map(|(x, y)| Rect { x, y, width: SIDE.min(b.x + b.width - x), height: SIDE.min(b.y + b.height - y) })
        .collect();
    let weights = zone.weights_in(place, &tiles);
    let (mut under, mut kept) = (Vec::new(), Vec::new());
    // The tiles of a row together, for the rows of pixels to follow.
    let mut first = 0;
    while first < tiles.len() {
        let row = tiles[first..].iter().take_while(|t| t.y == tiles[first].y).count();
        for y in 0..tiles[first].height {
            for (t, v) in tiles[first..first + row].iter().zip(&weights[first..]) {
                for (x, &k) in v[y * t.width..][..t.width].iter().enumerate().filter(|(_, k)| **k > 0.0) {
                    under.push((t.x + x, t.y + y));
                    kept.push(k);
                }
            }
        }
        first += row;
    }
    (under, kept)
}

/// Rounds of relaxation at each size of a [`Membrane`].
const ROUNDS: usize = 12;

/// The unknown values of some pixels as a soap film held at the known ones:
/// each the mean of its four neighbours, no seam anywhere. Found on a grid
/// half as fine first, then relaxed.
#[derive(Default)]
struct Membrane {
    /// The pixels: those to find, then those known.
    pixels: usize,
    /// For each pixel to find, its neighbours (`pixels`: none there), and
    /// one over their count.
    near: Vec<([u32; 4], f32)>,
    coarse: Option<Box<Coarse>>,
}

/// A [`Membrane`]'s grid half as fine.
struct Coarse {
    film: Membrane,
    /// The coarse pixel of each known one.
    up: Vec<u32>,
    /// For each pixel to find, the four nearest coarse ones (`pixels`: none
    /// there), the nearest first, and one over the sum of their weights.
    down: Vec<([u32; 4], f32)>,
}

/// The weights of the four nearest coarse pixels.
const NEAREST: [f32; 4] = [9.0, 3.0, 3.0, 1.0];

impl Membrane {
    /// Of the pixels `at`, as `numbers` has them, the first `unknown` to find.
    fn new(at: &[(usize, usize)], unknown: usize, numbers: &Tiles) -> Membrane {
        let pixels = at.len();
        // One past the last reads as 0 where there is no pixel.
        let read = |tiles: &Tiles, n: usize, to: [(usize, usize); 4], weights: [f32; 4]| {
            let to = to.map(|(x, y)| tiles.get(x, y).min(n as u32));
            let sum: f32 = to.iter().zip(weights).filter(|(i, _)| **i < n as u32).map(|(_, k)| k).sum();
            (to, if sum > 0.0 { 1.0 / sum } else { 0.0 })
        };
        let near = at[..unknown].iter().map(|&(x, y)| read(numbers, pixels, [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)], [1.0; 4])).collect();
        // Nothing to find, or nothing to find it from.
        if unknown == 0 || unknown == pixels {
            return Membrane { pixels, near, coarse: None };
        }
        // A coarse pixel is known when one of its four is.
        let (x1, y1) = at.iter().fold((0, 0), |m, p| (m.0.max(p.0), m.1.max(p.1)));
        let (x0, y0) = at.iter().fold((x1, y1), |m, p| (m.0.min(p.0), m.1.min(p.1)));
        let mut tiles = Tiles::new(Rect { x: x0 / 2, y: y0 / 2, width: x1 / 2 - x0 / 2 + 1, height: y1 / 2 - y0 / 2 + 1 });
        let mut take = |some: &[(usize, usize)]| {
            let mut new = Vec::new();
            for p in some.iter().map(|p| (p.0 / 2, p.1 / 2)) {
                if tiles.get(p.0, p.1) == NONE {
                    tiles.set(p.0, p.1, 0);
                    new.push(p);
                }
            }
            new
        };
        let known = take(&at[unknown..]);
        let mut all = take(&at[..unknown]);
        let find = all.len();
        all.extend(known);
        all.iter().enumerate().for_each(|(k, &(x, y))| tiles.set(x, y, k as u32));
        let far = |v: usize| if v.is_multiple_of(2) { (v / 2).wrapping_sub(1) } else { v / 2 + 1 };
        let down = at[..unknown].iter().map(|&(x, y)| read(&tiles, all.len(), [(x / 2, y / 2), (far(x), y / 2), (x / 2, far(y)), (far(x), far(y))], NEAREST)).collect();
        let up = at[unknown..].iter().map(|&(x, y)| tiles.get(x / 2, y / 2)).collect();
        Membrane { pixels, near, coarse: Some(Box::new(Coarse { film: Membrane::new(&all, find, &tiles), up, down })) }
    }

    /// Find the first values of `p` from the others, the known ones.
    fn stretch(&self, p: &mut Vec<f32>) {
        debug_assert_eq!(p.len(), self.pixels);
        p.push(0.0);
        if let Some(c) = &self.coarse {
            let mut coarse = vec![0.0f32; c.film.pixels];
            let mut n = vec![0.0f32; c.film.pixels];
            for (&up, v) in c.up.iter().zip(&p[self.near.len()..]) {
                coarse[up as usize] += v;
                n[up as usize] += 1.0;
            }
            coarse.iter_mut().zip(&n).filter(|(_, n)| **n > 0.0).for_each(|(v, n)| *v /= n);
            c.film.stretch(&mut coarse);
            coarse.push(0.0);
            for (v, (from, over)) in p.iter_mut().zip(&c.down) {
                *v = from.iter().zip(NEAREST).map(|(&i, k)| k * coarse[i as usize]).sum::<f32>() * over;
            }
        }
        for _ in 0..ROUNDS {
            for (i, ([a, b, c, d], over)) in self.near.iter().enumerate() {
                p[i] = (p[*a as usize] + p[*b as usize] + p[*c as usize] + p[*d as usize]) * over;
            }
        }
        p.pop();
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

    /// A stroke's edge is as soft as asked, and the later stroke lies over
    /// the earlier.
    #[test]
    fn edges_and_order() {
        let (w, h) = (300, 200);
        let place = Place::of_scan((w, h), DPI, (w, h));
        // Thirds of 0.1, 0.4 and 0.8.
        let flat: Vec<f32> = (0..w * h).map(|i| [0.1, 0.4, 0.8][i % w / 100]).collect();
        let laid = |s: &[&str]| {
            let mut p = vec![flat.clone()];
            apply(&mut p, w, h, &place, None, &s.iter().map(|s| Stamp::parse(s).unwrap()).collect::<Vec<_>>());
            p.remove(0)
        };
        let between = |p: &[f32]| p.iter().filter(|v| (0.41..0.79).contains(*v)).count();
        let (hard, soft) = (laid(&["clone:0.6:1.5,1;from=1,0;feather=0"]), laid(&["clone:0.6:1.5,1;from=1,0;feather=0.8"]));
        assert!(between(&soft) > 1000 && between(&hard) < 300, "{} {}", between(&soft), between(&hard));
        // It falls from the middle outwards.
        let row: Vec<f32> = (150..185).map(|x| soft[100 * w + x]).collect();
        assert!(row[0] > 0.79 && row[34] == 0.4 && row.windows(2).all(|v| v[1] <= v[0] + 1e-6), "{row:?}");
        let (light, dark) = ("clone:0.6:1.5,1;from=1,0", "clone:0.6:1.5,1;from=-1,0");
        let (a, b) = (laid(&[dark, light])[100 * w + 150], laid(&[light, dark])[100 * w + 150]);
        assert!((a - 0.8).abs() < 1e-5 && (b - 0.1).abs() < 1e-5, "{a} {b}");
    }

    /// The pixels found under a stroke are those the whole box gives, in
    /// the rows' order, wherever the tiles fall.
    #[test]
    fn covered_by_tiles_as_by_the_box() {
        let (w, h) = (317, 203);
        let place = Place::of_scan((w, h), DPI, (w, h));
        for s in ["heal:0.05:1,1", "heal:0.31:0.02,1.9", "heal:0.12:0.1,0.1 3,1.9", "heal:0.5:0.2,1.8 1.5,0.1 2.9,1.8;feather=1", "heal:1.5:1.5,1", "heal:0.2:-0.5,1 4,1.2"] {
            let s = Stamp::parse(s).unwrap();
            let px: Vec<(f64, f64)> = s.points.iter().map(|&p| place.pixel(p)).collect();
            let r = s.size / 2.0 / place.dx.0;
            let b = around(&px, r + 2.0, w, h).unwrap();
            let zone = Zone { strokes: vec![Stroke { erase: false, size: s.size, feather: s.feather, opacity: 1.0, points: s.points.clone() }], ..Zone::new(Shape::Brush) };
            let (under, weights) = covered(&zone, &place, &px, r + 1.0, b);
            let all = zone.weights(&place, Rect { x: 0, y: 0, width: w, height: h });
            let want: Vec<usize> = (0..w * h).filter(|&i| all[i] > 0.0).collect();
            assert!(!want.is_empty() && under.iter().map(|p| p.1 * w + p.0).eq(want.iter().copied()), "{}", s.text());
            assert!(want.iter().zip(&weights).all(|(&i, k)| all[i] == *k), "{}", s.text());
        }
    }

    /// Between known values a slope is found again: to the grids' steps
    /// alone, it would not be.
    #[test]
    fn a_membrane_finds_a_slope() {
        let b = Rect { x: 0, y: 0, width: 80, height: 60 };
        let slope = |(x, y): (usize, usize)| 1.0 + 0.02 * x as f32 - 0.01 * y as f32;
        let border = |x: usize, y: usize| x == 10 || x == 70 || y == 5 || y == 55;
        let inside: Vec<(usize, usize)> = (6..55).flat_map(|y| (11..70).map(move |x| (x, y))).collect();
        let edge: Vec<(usize, usize)> = (5..56).flat_map(|y| (10..71).map(move |x| (x, y))).filter(|p| border(p.0, p.1)).collect();
        let all: Vec<(usize, usize)> = inside.iter().chain(&edge).copied().collect();
        let mut numbers = Tiles::new(b);
        all.iter().enumerate().for_each(|(k, p)| numbers.set(p.0, p.1, k as u32));
        let mut v: Vec<f32> = all.iter().enumerate().map(|(k, &p)| if k < inside.len() { 0.0 } else { slope(p) }).collect();
        Membrane::new(&all, inside.len(), &numbers).stretch(&mut v);
        let off = all.iter().zip(&v).map(|(&p, v)| (v - slope(p)).abs()).fold(0.0, f32::max);
        assert!(v.len() == all.len() && off < 0.015, "{off}");
        // Nothing known: left alone.
        let mut v = vec![0.0; inside.len()];
        Membrane::new(&inside, inside.len(), &numbers).stretch(&mut v);
        assert!(v.iter().all(|v| *v == 0.0));
    }

    /// What makes a source better than another, each alone.
    #[test]
    fn the_better_source() {
        let (w, h) = (400, 300);
        let place = Place::of_scan((w, h), DPI, (w, h));
        let find = |p: &[f32], s: &str| {
            let s = Stamp::parse(s).unwrap();
            let f = source(&[p], w, h, &place, None, &s, None).unwrap();
            (s, f)
        };
        // A scratch along bands: the same band further on would match best,
        // but is under the scratch.
        let bands: Vec<f32> = (0..w * h).map(|i| 0.1 + 0.002 * (i / w) as f32).collect();
        let (s, f) = find(&bands, "heal:0.1:1,1.5 3,1.5");
        for t in (0..=20).map(|k| 1.0 + k as f64 * 0.1) {
            let (x, y) = (t + f.0, 1.5 + f.1);
            assert!((x - x.clamp(1.0, 3.0)).hypot(y - 1.5) >= s.size - 0.01, "under the scratch: {f:?}");
        }
        // On the edge between two tones: along it, not beside it.
        let edge: Vec<f32> = (0..w * h).map(|i| if i % w < 200 { 0.1 } else { 0.4 }).collect();
        let (_, f) = find(&edge, "heal:0.2:2,1.5");
        assert!(f.0.abs() < 0.02 && f.1.abs() > 0.2, "{f:?}");
        // Even everywhere, but for a speck in the first place tried.
        let mut even = vec![0.4f32; w * h];
        let (_, first) = find(&even, "heal:0.4:2,1.5");
        let c = ((2.0 + first.0) * 100.0, (1.5 + first.1) * 100.0);
        (0..w * h).filter(|i| ((i % w) as f64 - c.0).hypot((i / w) as f64 - c.1) < 4.0).for_each(|i| even[i] = 0.1);
        let (_, f) = find(&even, "heal:0.4:2,1.5");
        assert!((f.0 - first.0).hypot(f.1 - first.1) > 0.1, "on the speck: {f:?}");
    }

    /// The source told is the one used: whole in the scan.
    #[test]
    fn a_source_out_of_the_scan_is_moved_in() {
        let from = |s: &str, lean| Stamp::parse(s).unwrap().from_within(lean, (3.0, 2.0));
        assert_eq!(from("heal:0.2:1,1;from=0.5,-0.5", None), Some((0.5, -0.5)));
        assert_eq!(from("heal:0.2:1,1;from=9,-9", None), Some((1.9, -0.9)));
        assert_eq!(from("heal:0.2:1,1 2,1.5;from=-9,9", None), Some((-0.9, 0.4)));
        assert_eq!(from("heal:0.2:1,1", None), None);
        // As wide as the scan, or out of it: no panic.
        assert_eq!(from("heal:5:1.5,1;from=1,1", None), Some((0.0, 0.0)));
        assert!(from("heal:0.2:9,-9;from=1,1", None).is_some());
        let lean = Skew { horizontal: 3.0, vertical: 0.0 };
        let (x, y) = lean.straightened((0.2, 0.2), (3.0, 2.0));
        let f = from("heal:0.2:0.2,0.2;from=-9,-9", Some(lean)).unwrap();
        assert!((x + f.0 - 0.1).abs() < 0.011 && (y + f.1 - 0.1).abs() < 0.011, "{f:?}");
        // The render's, to a pixel.
        let (w, h) = (300, 200);
        let place = Place::of_scan((w, h), DPI, (w, h));
        let slope: Vec<f32> = (0..w * h).map(|i| (i % w) as f32 / 1000.0).collect();
        let mut p = vec![slope.clone()];
        apply(&mut p, w, h, &place, None, &[Stamp::parse("clone:0.2:1,1;from=9,0.1").unwrap()]);
        assert!((p[0][100 * w + 100] - slope[100 * w + 290]).abs() < 0.0021);
    }

    #[test]
    fn stopped_midway() {
        let (w, h) = (300, 200);
        let place = Place::of_scan((w, h), DPI, (w, h));
        let halt = std::sync::atomic::AtomicBool::new(true);
        let s = [Stamp::parse("heal:0.2:1,1;from=0.5,0").unwrap()];
        let before = scan(w, h, 1, true);
        let mut p = before.clone();
        assert!(apply_until(&mut p, w, h, &place, None, &s, Stop::by(&halt)).is_err() && p == before);
        halt.store(false, std::sync::atomic::Ordering::Relaxed);
        assert!(apply_until(&mut p, w, h, &place, None, &s, Stop::by(&halt)).is_ok() && p != before);
    }
}
