// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Infrared dust and scratch removal (the idea behind Digital ICE).
//!
//! Color film dyes are nearly transparent to infrared, so the infrared
//! pass shows mostly what blocks light physically: dust, hairs, scratches.
//! They are dark in the infrared image.
//!
//! 1. **Crosstalk**: the dyes still absorb a little infrared (on a V850
//!    color negative, about 5% between thin and dense areas), which leaves
//!    a ghost of the image. The infrared is divided by its median at each
//!    visible density, measured on the frame itself.
//! 2. **Background**: a wide local mean of the compensated infrared, taken
//!    twice, the second time without the defects found the first time. The
//!    holder is left out: its large opaque areas, and the thin band along
//!    the sides of a scan framed tightly, with its soft shadow.
//! 3. **Threshold**: a pixel is a defect seed when the infrared is
//!    `threshold` below the background and also well outside the noise; it
//!    grows into neighbours half as far below. Shape does not matter: hairs
//!    and scratches go too.
//! 4. **Repair**, on the linear scan, before inversion. Each defect pixel
//!    keeps how much infrared it lets through (`t`, relative to the
//!    background). A defect with an opaque core (`t` under [`CORE`]) is
//!    filled from the clean pixels around it, with the grain of a clean
//!    pixel mirrored across its edge put back. A faint one (large faint
//!    smudges, mostly) is divided out: each channel by `t^γ`, `γ` fitted
//!    per frame and channel against the clean surroundings, never above
//!    the brightest clean pixel nearby; the picture under it is kept. It
//!    is filled instead when, divided, it would still stand out of the
//!    grain around it: the infrared pass is blurrier than the visible one,
//!    so a small opaque speck can look faint in it.
//!
//! Silver B&W film blocks infrared like visible light: use
//! [`crate::dust`] for it instead.

use crate::stop::{Stop, Stopped};
use rayon::prelude::*;
use crate::filter::{box_mean_vec, dilate_mask, fill};

/// Infrared transmission under which a defect is filled, not divided out.
pub const CORE: f32 = 0.5;

#[derive(Debug, Clone)]
pub struct IceParams {
    /// Scale of the background estimate, and widest defect fully
    /// removed, in mm.
    pub max_width_mm: f64,
    /// Infrared drop below the background, as a fraction, that marks a
    /// defect seed.
    pub threshold: f32,
    /// Seeds must also be this many noise standard deviations down.
    pub noise_k: f32,
    /// Mask dilation before filling, in pixels.
    pub dilate: usize,
}

impl Default for IceParams {
    fn default() -> Self {
        IceParams { max_width_mm: 0.4, threshold: 0.08, noise_k: 5.0, dilate: 2 }
    }
}

#[derive(Debug, Clone, Default)]
pub struct IceReport {
    /// Defect pixels found, before dilation.
    pub defect_pixels: usize,
    /// Pixels repaired, after dilation.
    pub pixels: usize,
    /// Measured infrared noise (standard deviation, relative).
    pub noise: f32,
    /// Lowest infrared level across densities, relative to the highest:
    /// how strong the crosstalk was (1 = none).
    pub crosstalk: f32,
    /// 0 where clean; 255 where filled; 1 to 254 where the infrared
    /// passes partly, `t = m / 254` of the background (see [`repair`]).
    pub mask: Vec<u8>,
}

const DBINS: usize = 64;
const DMAX: f32 = 3.2;

/// Infrared under which a pixel is not film (holder, opaque).
const OPAQUE_IR: f32 = 0.3;

/// Divide `ir` by its median at each visible density `vis_d`. Only film
/// pixels build the table: the holder edge would otherwise teach it that
/// dense means opaque to infrared. The correction is bounded to 0.7..1.
fn compensate(ir: &[f32], vis_d: &[f32]) -> (Vec<f32>, f32) {
    let bin = |d: f32| ((d.clamp(0.0, DMAX - 1e-3) / DMAX) * DBINS as f32) as usize;
    // Counts: the same in any order, so built in parallel.
    let hist = ir
        .par_chunks(1 << 16)
        .zip(vis_d.par_chunks(1 << 16))
        .fold(
            || vec![vec![0u32; 256]; DBINS],
            |mut hist, (ir, vis_d)| {
                for (&v, &d) in ir.iter().zip(vis_d) {
                    if v >= OPAQUE_IR {
                        hist[bin(d)][(v.clamp(0.0, 1.0) * 255.0) as usize] += 1;
                    }
                }
                hist
            },
        )
        .reduce(
            || vec![vec![0u32; 256]; DBINS],
            |mut a, b| {
                a.iter_mut().zip(&b).for_each(|(a, b)| a.iter_mut().zip(b).for_each(|(a, b)| *a += b));
                a
            },
        );
    let mut med: Vec<Option<f32>> = hist
        .iter()
        .map(|h| {
            let n: u32 = h.iter().sum();
            if n < 200 {
                return None;
            }
            let mut acc = 0;
            h.iter().position(|&c| {
                acc += c;
                acc * 2 >= n
            })
            .map(|i| (i as f32 + 0.5) / 255.0)
        })
        .collect();
    // Fill sparse bins from their neighbours.
    let known: Vec<(usize, f32)> = med.iter().enumerate().filter_map(|(i, m)| m.map(|m| (i, m))).collect();
    if known.is_empty() {
        return (ir.to_vec(), 1.0);
    }
    for (i, m) in med.iter_mut().enumerate() {
        if m.is_none() {
            *m = Some(known.iter().min_by_key(|(k, _)| k.abs_diff(i)).unwrap().1);
        }
    }
    let top = known.iter().map(|k| k.1).fold(0.0, f32::max);
    let med: Vec<f32> = med.into_iter().map(|m| m.unwrap().clamp(0.7 * top, top) / top).collect();
    let crosstalk = med.iter().cloned().fold(1.0, f32::min);
    (ir.par_iter().zip(vis_d).map(|(&v, &d)| v / med[bin(d)]).collect(), crosstalk)
}

/// Deepest holder band taken at a side of the scan, in mm: as far as the
/// crop goes.
const EDGE_DEPTH_MM: f64 = 2.5;
/// Added to the band, in mm, for the soft edge of the holder's shadow.
const EDGE_MARGIN_MM: f64 = 0.1;

/// The holder along the sides of a scan framed tightly: a band too thin for
/// the large opaque areas of [`defect_mask`], with the holder's soft shadow
/// on the film beside it. From each side, each line is followed inward while
/// the infrared stays under half the film's level, to at most
/// [`EDGE_DEPTH_MM`], and no deeper than the median of the `k` lines on each
/// side: a hair or a scratch touching the side does not open a way into the
/// picture. The band then gets [`EDGE_MARGIN_MM`] more.
fn holder_at_edges(ir: &[f32], w: usize, h: usize, dpi: f64, k: usize) -> Vec<bool> {
    let mut outside = vec![false; w * h];
    let mut film: Vec<f32> = ir.par_iter().step_by(7).copied().filter(|&v| v >= OPAQUE_IR).collect();
    if film.is_empty() {
        return outside;
    }
    let half = film.len() / 2;
    let level = 0.5 * *film.select_nth_unstable_by(half, |a, b| a.total_cmp(b)).1;
    let mm = |v: f64| (v / 25.4 * dpi).round() as usize;
    let margin = mm(EDGE_MARGIN_MM).max(2);
    // A side: `lines` lines of `len` pixels, `at(line, i)` the index of the
    // i-th pixel from the side.
    // Each line's run and depth in parallel, then the band marked.
    let mut side = |lines: usize, len: usize, at: &(dyn Fn(usize, usize) -> usize + Sync)| {
        let cap = mm(EDGE_DEPTH_MM).min(len);
        let runs: Vec<usize> = (0..lines).into_par_iter().map(|l| (0..cap).take_while(|&i| ir[at(l, i)] < level).count()).collect();
        let depths: Vec<usize> = (0..lines)
            .into_par_iter()
            .map(|l| {
                let mut near = runs[l.saturating_sub(k)..(l + k + 1).min(lines)].to_vec();
                let mid = near.len() / 2;
                runs[l].min(*near.select_nth_unstable(mid).1)
            })
            .collect();
        for (l, &depth) in depths.iter().enumerate() {
            if depth > 0 {
                for i in 0..(depth + margin).min(len) {
                    outside[at(l, i)] = true;
                }
            }
        }
    };
    side(h, w, &|y, i| y * w + i);
    side(h, w, &|y, i| y * w + w - 1 - i);
    side(w, h, &|x, i| i * w + x);
    side(w, h, &|x, i| (h - 1 - i) * w + x);
    outside
}

/// Find defects in `ir` (0..1, w x h) at `dpi`. `vis` is the visible
/// transmission (one channel or the mean), used for the crosstalk.
pub fn defect_mask(ir: &[f32], vis: &[f32], w: usize, h: usize, dpi: f64, p: &IceParams) -> IceReport {
    defect_mask_until(ir, vis, w, h, dpi, p, Stop::NEVER).expect("never stopped")
}

/// [`defect_mask`], given up once `stop` says so (between its steps).
pub fn defect_mask_until(ir: &[f32], vis: &[f32], w: usize, h: usize, dpi: f64, p: &IceParams, stop: Stop) -> Result<IceReport, Stopped> {
    assert!(ir.len() == w * h && vis.len() == w * h, "infrared {} and visible {} values for a {w} x {h} frame", ir.len(), vis.len());
    let vis_d: Vec<f32> = vis.par_iter().map(|&t| -(t.max(1e-4)).log10()).collect();
    let (c, crosstalk) = compensate(ir, &vis_d);
    drop(vis_d);
    stop.check()?;
    let r = ((p.max_width_mm / 25.4 * dpi).round() as usize).max(2) * 2;

    // Outside the film: large areas opaque to infrared (the holder). They
    // hold no defects and stay out of the background.
    let opaque: Vec<f32> = ir.par_iter().map(|&v| if v < OPAQUE_IR { 1.0 } else { 0.0 }).collect();
    let edges = holder_at_edges(ir, w, h, dpi, r);
    let outside: Vec<bool> = box_mean_vec(opaque, w, h, r).par_iter().zip(&edges).map(|(&m, &e)| m > 0.3 || e).collect();
    drop(edges);

    // Background, first pass (film only), and noise from the residual.
    let film: Vec<f32> = outside.par_iter().map(|&o| if o { 0.0 } else { 1.0 }).collect();
    // The film's own box mean serves both passes.
    let on_film: Vec<f32> = c.par_iter().zip(&film).map(|(v, f)| v * f).collect();
    let (num, film_den) = rayon::join(|| box_mean_vec(on_film, w, h, r), || box_mean_vec(film, w, h, r));
    let mut bg: Vec<f32> = (&num, &film_den, &c).into_par_iter().map(|(n, d, v)| if *d > 0.05 { n / d } else { *v }).collect();
    drop(num);
    let mut res: Vec<f32> = c.par_iter().zip(&bg).map(|(v, b)| v - b).collect();
    let noise = {
        let mut a: Vec<f32> = res.par_iter().zip(&outside).step_by(7).filter(|(_, o)| !**o).map(|(v, _)| v.abs()).collect();
        if a.is_empty() {
            return Ok(IceReport { mask: vec![0; w * h], crosstalk, ..Default::default() });
        }
        let k = a.len() / 2;
        *a.select_nth_unstable_by(k, |x, y| x.total_cmp(y)).1 * 1.4826
    };
    let seed_t = p.threshold.max(p.noise_k * noise);
    // Second pass: background without the seeds. Where they fill most of
    // the window this is not a defect but a smooth dip: keep the first pass.
    let keep: Vec<f32> = res.par_iter().zip(&outside).map(|(&v, &o)| if v < -seed_t || o { 0.0 } else { 1.0 }).collect();
    let kept: Vec<f32> = c.par_iter().zip(&keep).map(|(v, k)| v * k).collect();
    let (num, den) = rayon::join(|| box_mean_vec(kept, w, h, r), || box_mean_vec(keep, w, h, r));
    // The transmission takes the first background's place: a frame less in memory.
    (&mut res, &mut bg, (&num, &den, &film_den), (&outside, &c)).into_par_iter().for_each(|(res, bg, (num, den, film_den), (outside, c))| {
        let b = if *den > 0.5 * film_den && *den > 0.05 { num / den } else { *bg };
        *res = if *outside { 0.0 } else { c - b };
        *bg = if *outside || b <= 1e-6 { 1.0 } else { c / b };
    });
    let ratio = bg;
    drop((num, den, film_den, c));
    stop.check()?;

    // Hysteresis: seeds, grown into pixels half as far down.
    let state: Vec<u8> = res.par_iter().map(|&v| if v < -seed_t { 2 } else if v < -seed_t / 2.0 { 1 } else { 0 }).collect();
    let mask = hysteresis(state, w, h);
    let defect_pixels = mask.par_iter().filter(|&&m| m != 0).count();
    // Opaque cores and the band dilated around them are filled; the other
    // defects, and the band around them, keep their transmission.
    let core: Vec<u8> = mask.par_iter().zip(&ratio).map(|(&m, &t)| if m != 0 && t < CORE { 255 } else { 0 }).collect();
    let (core, around) = if p.dilate > 0 && defect_pixels > 0 { rayon::join(|| dilate_mask(&core, w, h, p.dilate), || dilate_mask(&mask, w, h, p.dilate)) } else { (core, mask) };
    let mask: Vec<u8> = (&core, &around, &ratio).into_par_iter().map(|(&c, &a, &t)| if c != 0 { 255 } else if a != 0 { encode(t) } else { 0 }).collect();
    let pixels = mask.par_iter().filter(|&&m| m != 0).count();
    Ok(IceReport { defect_pixels, pixels, noise, crosstalk, mask })
}

/// Rows of a band [`hysteresis`] grows on its own.
const BAND_ROWS: usize = 64;

/// The pixels (255) of the 8-connected regions of `state` 1 or 2 that hold
/// a 2 (a seed). Bands of rows grow from their seeds in parallel, each
/// within itself; a region reaching a band's edge seeds the band beside it
/// for the next round, until none does: the same regions as one flood.
fn hysteresis(mut state: Vec<u8>, w: usize, h: usize) -> Vec<u8> {
    let mut mask = vec![0u8; w * h];
    if w == 0 || h == 0 {
        return mask;
    }
    loop {
        state.par_chunks_mut(BAND_ROWS * w).zip(mask.par_chunks_mut(BAND_ROWS * w)).for_each(|(st, mk)| {
            let rows = st.len() / w;
            let mut stack = Vec::new();
            for s in 0..st.len() {
                if st[s] != 2 {
                    continue;
                }
                stack.push(s);
                st[s] = 3;
                while let Some(i) = stack.pop() {
                    mk[i] = 255;
                    let (x, y) = (i % w, i / w);
                    for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                        let (nx, ny) = (x as isize + dx, y as isize + dy);
                        if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < rows {
                            let j = ny as usize * w + nx as usize;
                            if st[j] == 1 || st[j] == 2 {
                                st[j] = 3;
                                stack.push(j);
                            }
                        }
                    }
                }
            }
        });
        // Across each band's lower edge, both ways: a region grown on one
        // side seeds the pixels it touches on the other.
        let mut seeded = false;
        for y in (BAND_ROWS..h).step_by(BAND_ROWS) {
            for (from, to) in [(y - 1, y), (y, y - 1)] {
                for x in 0..w {
                    if state[from * w + x] != 3 {
                        continue;
                    }
                    for nx in x.saturating_sub(1)..(x + 2).min(w) {
                        if state[to * w + nx] == 1 {
                            state[to * w + nx] = 2;
                            seeded = true;
                        }
                    }
                }
            }
        }
        if !seeded {
            return mask;
        }
    }
}

fn encode(t: f32) -> u8 {
    (t.clamp(0.0, 1.0) * 254.0).round().clamp(1.0, 254.0) as u8
}

/// The transmission of a mask byte under 255.
fn decode(m: u8) -> f32 {
    m as f32 / 254.0
}

/// Radius of the clean surroundings a faint defect is measured against, in
/// pixels.
const AROUND: usize = 12;
/// Radius of the mean a donor's grain is measured against, in pixels.
const GRAIN: usize = 2;

/// Repair the defects of `mask` (see [`IceReport::mask`]) in each linear
/// plane (w x h). A defect (a connected group of defect pixels) that is
/// faint everywhere is divided out when that leaves it no more visible than
/// the grain around it; the others are filled, with grain.
pub fn repair(planes: &mut [&mut [f32]], w: usize, h: usize, mask: &[u8]) {
    assert_eq!(mask.len(), w * h, "a mask of {} for a {w} x {h} frame", mask.len());
    let defects: Vec<usize> = (0..w * h).into_par_iter().filter(|&i| mask[i] != 0).collect();
    if defects.is_empty() {
        return;
    }
    let (near, groups) = nearest_and_groups(mask, w, h, &defects);
    let donors = mirrored(&defects, &near, mask, w, h);
    // Faint groups: no opaque core.
    let faint: Vec<bool> = groups.iter().map(|g| g.iter().all(|&k| mask[defects[k]] != 255)).collect();
    let plans: Vec<Plan> = planes.par_iter().map(|p| plan(p, w, h, mask, &defects, &near, &groups, &faint)).collect();
    let divide: Vec<bool> = (0..groups.len()).map(|g| faint[g] && plans.iter().all(|pl| pl.blends[g])).collect();
    let mut fill_mask = vec![0u8; w * h];
    for (g, members) in groups.iter().enumerate() {
        if !divide[g] {
            members.iter().for_each(|&k| fill_mask[defects[k]] = 255);
        }
    }
    planes.par_iter_mut().zip(&plans).for_each(|(p, pl)| {
        // Divided first: the fill then takes them as known pixels.
        for (g, members) in groups.iter().enumerate() {
            if divide[g] {
                for &k in members {
                    let i = defects[k];
                    p[i] = pl.divided(k, decode(mask[i]), p[i]);
                }
            }
        }
        let grain: Vec<f32> = donors.iter().map(|&d| relative_grain(p, |j| mask[j] == 0, w, h, d)).collect();
        fill(p, w, h, &fill_mask);
        for (k, &i) in defects.iter().enumerate() {
            if fill_mask[i] != 0 {
                p[i] *= 1.0 + grain[k];
            }
        }
    });
}

/// Fill the pixels of `mask` (any non-zero) in `p` (w x h) from the clean
/// pixels around them ([`fill`]), each with the grain of a clean donor
/// mirrored across the defect's edge, as [`repair`] fills an opaque
/// defect: a flat fill would show as a smooth blot on grainy film.
pub fn fill_with_grain(p: &mut [f32], w: usize, h: usize, mask: &[u8]) {
    let (defects, donors) = donors(mask, w, h);
    if defects.is_empty() {
        return;
    }
    let grain: Vec<f32> = donors.par_iter().map(|&d| relative_grain(p, |j| mask[j] == 0, w, h, d)).collect();
    fill(p, w, h, mask);
    for (&i, g) in defects.iter().zip(&grain) {
        p[i] *= 1.0 + g;
    }
}

/// The pixels of `mask`, and the clean one each takes its grain from
/// ([`mirrored`]).
pub(crate) fn donors(mask: &[u8], w: usize, h: usize) -> (Vec<usize>, Vec<usize>) {
    assert_eq!(mask.len(), w * h, "a mask of {} for a {w} x {h} frame", mask.len());
    let defects: Vec<usize> = (0..w * h).into_par_iter().filter(|&i| mask[i] != 0).collect();
    let (near, _) = nearest_and_groups(mask, w, h, &defects);
    let donors = mirrored(&defects, &near, mask, w, h);
    (defects, donors)
}

/// What one plane needs to repair its faint defects.
struct Plan {
    /// How much more a faint defect dims this channel than the infrared.
    gamma: f32,
    /// Per defect pixel, its clean surroundings: mean and brightest.
    around: Vec<Option<(f32, f32)>>,
    /// Per group: divided out, it is no more visible than the grain.
    blends: Vec<bool>,
}

impl Plan {
    fn divided(&self, k: usize, t: f32, v: f32) -> f32 {
        let d = v / t.max(CORE).powf(self.gamma);
        match self.around[k] {
            Some((_, brightest)) => d.min(brightest.max(v)),
            None => d,
        }
    }
}

/// Faint groups with fewer pixels measured than this are filled.
const MIN_MEASURED: usize = 12;
/// Infrared transmission under which a pixel of a faint group is measured.
const DIMMED: f32 = 0.9;

#[allow(clippy::too_many_arguments)]
fn plan(p: &[f32], w: usize, h: usize, mask: &[u8], defects: &[usize], near: &[usize], groups: &[Vec<usize>], faint: &[bool]) -> Plan {
    let mut around: Vec<Option<(f32, f32)>> = vec![None; defects.len()];
    let todo: Vec<usize> = groups.iter().zip(faint).filter(|(_, f)| **f).flat_map(|(g, _)| g.iter().copied()).collect();
    let found: Vec<Option<(f32, f32)>> = todo.par_iter().map(|&k| clean_around(p, |j| mask[j] == 0, w, h, defects[k], AROUND, 2)).collect();
    todo.iter().zip(found).for_each(|(&k, a)| around[k] = a);
    // The frame's gamma: the median of ln(v / mean) / ln(t) over the faint
    // pixels; 1 with too few of them.
    let mut g: Vec<f32> = todo
        .iter()
        .filter_map(|&k| {
            let (t, v, (mean, _)) = (decode(mask[defects[k]]), p[defects[k]], around[k]?);
            (t < 0.95 && v > 0.0 && mean > 0.0).then(|| (v / mean).ln() / t.ln())
        })
        .collect();
    let gamma = if g.len() < 50 {
        1.0
    } else {
        let mid = g.len() / 2;
        g.select_nth_unstable_by(mid, |a, b| a.total_cmp(b)).1.clamp(0.5, 2.5)
    };
    let mut pl = Plan { gamma, around, blends: vec![false; groups.len()] };
    pl.blends = groups
        .par_iter()
        .zip(faint)
        .map(|(members, &f)| {
            if !f {
                return false;
            }
            // How far the divided pixels and the clean ones beside the group
            // stand from their surroundings' mean. Only the pixels clearly
            // dimmed count: the band dilated around a speck would hide it.
            let (mut off, mut n, mut grain, mut m) = (0.0f32, 0usize, 0.0f32, 0usize);
            for &k in members {
                let i = defects[k];
                if let Some((mean, _)) = pl.around[k].filter(|a| a.0 > 0.0 && decode(mask[i]) < DIMMED) {
                    off += (pl.divided(k, decode(mask[i]), p[i]) / mean - 1.0).abs();
                    n += 1;
                }
                // (`clean_around` takes no pixel for `usize::MAX`.)
                if let Some((mean, _)) = clean_around(p, |j| mask[j] == 0, w, h, near[k], AROUND, 2).filter(|a| a.0 > 0.0) {
                    grain += (p[near[k]] / mean - 1.0).abs();
                    m += 1;
                }
            }
            n >= MIN_MEASURED && m > 0 && off / n as f32 <= 1.5 * grain / m as f32 + 0.02
        })
        .collect();
    pl
}

/// The grain of the clean pixel `d`: its value relative to the mean of the
/// `clean` pixels around it.
pub(crate) fn relative_grain(p: &[f32], clean: impl Fn(usize) -> bool, w: usize, h: usize, d: usize) -> f32 {
    if d == usize::MAX {
        return 0.0;
    }
    match clean_around(p, clean, w, h, d, GRAIN, 1) {
        Some((mean, _)) if mean > 0.0 => (p[d] / mean - 1.0).clamp(-0.5, 0.5),
        _ => 0.0,
    }
}

/// The mean and the largest clean pixel within `r` of pixel `i`, every
/// `step`-th; `None` when there are too few.
fn clean_around(p: &[f32], clean: impl Fn(usize) -> bool, w: usize, h: usize, i: usize, r: usize, step: usize) -> Option<(f32, f32)> {
    if i == usize::MAX {
        return None;
    }
    let (x, y) = (i % w, i / w);
    let (mut sum, mut n, mut max) = (0.0f32, 0usize, f32::MIN);
    for yy in (y.saturating_sub(r)..(y + r + 1).min(h)).step_by(step) {
        for xx in (x.saturating_sub(r)..(x + r + 1).min(w)).step_by(step) {
            let j = yy * w + xx;
            if clean(j) {
                sum += p[j];
                n += 1;
                max = max.max(p[j]);
            }
        }
    }
    (n >= 4).then_some((sum / n as f32, max))
}

/// For each defect pixel, the nearest clean pixel, found from the defect's
/// edge inward (`usize::MAX` when none is reached); and the groups of
/// connected defect pixels (indices into `defects`).
fn nearest_and_groups(mask: &[u8], w: usize, h: usize, defects: &[usize]) -> (Vec<usize>, Vec<Vec<usize>>) {
    let pos = |i: usize| defects.binary_search(&i).ok();
    let neighbours = |i: usize| {
        let (x, y) = ((i % w) as isize, (i / w) as isize);
        [(-1isize, 0isize), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)].into_iter().filter_map(move |(dx, dy)| {
            let (nx, ny) = (x + dx, y + dy);
            (nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h).then(|| ny as usize * w + nx as usize)
        })
    };
    let mut near = vec![usize::MAX; defects.len()];
    let mut queue = std::collections::VecDeque::new();
    for (k, &i) in defects.iter().enumerate() {
        if let Some(j) = neighbours(i).find(|&j| mask[j] == 0) {
            near[k] = j;
            queue.push_back(k);
        }
    }
    while let Some(k) = queue.pop_front() {
        for n in neighbours(defects[k]).filter_map(pos) {
            if near[n] == usize::MAX {
                near[n] = near[k];
                queue.push_back(n);
            }
        }
    }
    let mut group = vec![usize::MAX; defects.len()];
    let mut groups = Vec::new();
    for start in 0..defects.len() {
        if group[start] != usize::MAX {
            continue;
        }
        let g = groups.len();
        let mut members = vec![start];
        group[start] = g;
        let mut next = 0;
        while next < members.len() {
            let k = members[next];
            next += 1;
            for n in neighbours(defects[k]).filter_map(pos) {
                if group[n] == usize::MAX {
                    group[n] = g;
                    members.push(n);
                }
            }
        }
        members.sort_unstable();
        groups.push(members);
    }
    (near, groups)
}

/// For each defect pixel `p`, a clean donor of grain: its nearest clean
/// pixel `q` mirrored, `2q - p` (or `q` when that is not clean). Mirroring
/// takes each line across a hair from a different place, so the repair
/// does not streak.
fn mirrored(defects: &[usize], near: &[usize], mask: &[u8], w: usize, h: usize) -> Vec<usize> {
    defects
        .par_iter()
        .zip(near)
        .map(|(&i, &q)| {
            if q == usize::MAX {
                return q;
            }
            let (px, py, qx, qy) = ((i % w) as isize, (i / w) as isize, (q % w) as isize, (q / w) as isize);
            let (dx, dy) = ((2 * qx - px).clamp(0, w as isize - 1), (2 * qy - py).clamp(0, h as isize - 1));
            let d = dy as usize * w + dx as usize;
            if mask[d] == 0 { d } else { q }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bands' hysteresis marks what one flood over the whole frame
    /// marked: regions winding up and down across many bands, a seed at
    /// either end, and regions without one.
    #[test]
    fn hysteresis_by_bands_is_one_flood() {
        let (w, h) = (97, 5 * BAND_ROWS + 13);
        let flood = |mut state: Vec<u8>| {
            let mut mask = vec![0u8; w * h];
            let mut stack = Vec::new();
            for s in 0..w * h {
                if state[s] != 2 {
                    continue;
                }
                stack.push(s);
                state[s] = 3;
                while let Some(i) = stack.pop() {
                    mask[i] = 255;
                    let (x, y) = ((i % w) as isize, (i / w) as isize);
                    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                            let j = ny as usize * w + nx as usize;
                            if state[j] == 1 || state[j] == 2 {
                                state[j] = 3;
                                stack.push(j);
                            }
                        }
                    }
                }
            }
            mask
        };
        // Noise of 0, 1 and some 2, then serpentines of 1: columns joined
        // at the top and the bottom in turn, diagonal steps across the
        // bands' edges, a seed only at the end of some.
        let mut state: Vec<u8> = (0..w * h).map(|i| match (i * 2654435761) % 1000 { 0..=2 => 2, 3..=420 => 1, _ => 0 }).collect();
        for x in (0..w).step_by(6) {
            for y in 0..h {
                state[y * w + x] = 1;
                if x + 1 < w {
                    state[y * w + x + 1] = 0;
                }
            }
        }
        for (k, x) in (0..w - 6).step_by(6).enumerate() {
            let y = if k % 2 == 0 { h - 1 } else { 0 };
            (x..x + 6).for_each(|x| state[y * w + x] = 1);
        }
        let first = (0..w * h).map(|i| state[i] == 2).collect::<Vec<_>>();
        state.iter_mut().zip(&first).for_each(|(s, &f)| if f && *s == 2 { *s = 1 });
        state[(h - 1) * w + (w - 1) / 6 * 6] = 2;
        assert_eq!(hysteresis(state.clone(), w, h), flood(state.clone()));
        let noisy: Vec<u8> = state.iter().zip(&first).map(|(&s, &f)| if f { 2 } else { s }).collect();
        assert_eq!(hysteresis(noisy.clone(), w, h), flood(noisy));
        assert!(hysteresis(vec![1; w * h], w, h).iter().all(|&m| m == 0));
    }

    #[test]
    fn holder_edge_is_not_a_defect() {
        let (w, h) = (300, 200);
        let mut ir = vec![0.9f32; w * h];
        let mut vis = vec![0.5f32; w * h];
        for y in 0..h {
            for x in 0..60 {
                ir[y * w + x] = 0.03;
                vis[y * w + x] = 0.001;
            }
        }
        let rep = defect_mask(&ir, &vis, w, h, 2400.0, &IceParams { dilate: 0, ..Default::default() });
        assert_eq!(rep.defect_pixels, 0);
    }

    /// A frame scanned tightly: a few pixels of holder at two sides, with
    /// its soft shadow on the film, and a hair from a side into the picture.
    #[test]
    fn a_thin_holder_band_is_not_a_defect_but_a_hair_from_it_is() {
        let (w, h) = (300, 400);
        let mut ir = vec![0.8f32; w * h];
        let vis = vec![0.5f32; w * h];
        // The holder's soft shadow, then the film (as on a V700 scan).
        let profile = [0.02, 0.03, 0.05, 0.1, 0.2, 0.3, 0.3, 0.32, 0.4, 0.55, 0.7, 0.76];
        for y in 0..h {
            for (i, &v) in profile.iter().enumerate() {
                ir[y * w + i] = v;
            }
        }
        for x in 0..w {
            for (i, &v) in profile.iter().enumerate() {
                ir[i * w + x] = ir[i * w + x].min(v);
            }
        }
        // A hair from the left side, two lines thick, along 200 pixels.
        for x in 0..200 {
            ir[300 * w + x] = 0.1;
            ir[301 * w + x] = 0.1;
        }
        let rep = defect_mask(&ir, &vis, w, h, 2400.0, &IceParams { dilate: 0, ..Default::default() });
        assert!(rep.mask[150 * w..299 * w].iter().all(|&m| m == 0), "the holder band at the left side");
        assert!(rep.mask[..30 * w].iter().all(|&m| m == 0), "the holder band at the top");
        assert_eq!(rep.mask[300 * w + 100], 255, "the hair");
        assert_eq!(rep.mask[301 * w + 199], 255, "its end");
    }

    #[test]
    fn finds_speck_and_hair_ignores_ghost() {
        let (w, h) = (300, 200);
        let dpi = 2400.0;
        let mut ir = vec![0.9f32; w * h];
        // Ghost: dense areas (thin branches here) absorb a bit of
        // infrared; the visible channel says where they are.
        let mut vis = vec![0.5f32; w * h];
        for y in 100..200 {
            for x in 0..150 {
                ir[y * w + x] = 0.84;
                vis[y * w + x] = 0.05;
            }
        }
        for y in 100..200 {
            for x in (160..290).step_by(6) {
                ir[y * w + x] = 0.84;
                vis[y * w + x] = 0.05;
            }
        }
        // A speck and a long thin hair.
        for y in 40..46 {
            for x in 200..206 {
                ir[y * w + x] = 0.3;
            }
        }
        for x in 20..280 {
            ir[70 * w + x] = 0.4;
            ir[71 * w + x] = 0.4;
        }
        let rep = defect_mask(&ir, &vis, w, h, dpi, &IceParams { dilate: 0, ..Default::default() });
        assert_eq!(rep.defect_pixels, 36 + 2 * 260, "{}", rep.defect_pixels);
        assert_ne!(rep.mask[70 * w + 100], 0);
        assert_eq!(rep.mask[150 * w + 50], 0);
        assert!(rep.mask[100 * w..].iter().all(|&m| m == 0), "ghost of thin dense lines flagged");
        assert_eq!(rep.mask[42 * w + 202], 255, "an opaque speck is filled");

        let mut red: Vec<f32> = ir.iter().map(|&v| if v < 0.6 { 0.0 } else { 0.4 }).collect();
        // (the fill only reads `red` around the defects, far from the ghost)
        repair(&mut [&mut red], w, h, &rep.mask);
        assert!((red[42 * w + 202] - 0.4).abs() < 1e-5);
        assert!((red[70 * w + 100] - 0.4).abs() < 1e-5);
    }

    /// Grain: values around 1 spread by `amount`, the same every run.
    fn grain(n: usize, seed: u64, amount: f32) -> Vec<f32> {
        let mut s = seed;
        (0..n)
            .map(|_| {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                1.0 + amount * ((s >> 40) as f32 / (1u64 << 24) as f32 - 0.5)
            })
            .collect()
    }

    fn spread(v: &[f32]) -> f32 {
        let m = v.iter().sum::<f32>() / v.len() as f32;
        (v.iter().map(|x| (x - m) * (x - m)).sum::<f32>() / v.len() as f32).sqrt()
    }

    /// Faint dust over grainy film: the picture under it comes back, each
    /// channel dimmed more than the infrared (gamma 1.4 here).
    #[test]
    fn faint_dust_is_divided_out() {
        let (w, h) = (400, 300);
        let mut ir: Vec<f32> = grain(w * h, 1, 0.01).iter().map(|g| 0.9 * g).collect();
        let film: Vec<f32> = grain(w * h, 2, 0.2).iter().map(|g| 0.3 * g).collect();
        let mut dusty = film.clone();
        // Twelve faint specks, 70% to 85% of the infrared through.
        let mut specks = Vec::new();
        for k in 0..12 {
            let (cx, cy, t) = (40 + (k % 6) * 60, 80 + (k / 6) * 120, 0.70 + 0.015 * k as f32);
            for y in cy - 4..cy + 4 {
                for x in cx - 4..cx + 4 {
                    let i = y * w + x;
                    ir[i] *= t;
                    dusty[i] *= t.powf(1.4);
                    specks.push(i);
                }
            }
        }
        let vis = vec![0.3f32; w * h];
        let rep = defect_mask(&ir, &vis, w, h, 2400.0, &IceParams::default());
        assert!(specks.iter().all(|&i| (1..255).contains(&rep.mask[i])), "faint, not filled");
        let mut out = dusty.clone();
        repair(&mut [&mut out], w, h, &rep.mask);
        let err = |v: &[f32]| specks.iter().map(|&i| (v[i] / film[i] - 1.0).abs()).sum::<f32>() / specks.len() as f32;
        assert!(err(&out) < 0.04, "restored within {:.3} (dusty: {:.3})", err(&out), err(&dusty));
        // The grain under the dust is the film's own, not a fill.
        let corr = {
            let (a, b): (Vec<f32>, Vec<f32>) = specks.iter().map(|&i| (out[i], film[i])).unzip();
            let (ma, mb) = (a.iter().sum::<f32>() / a.len() as f32, b.iter().sum::<f32>() / b.len() as f32);
            let cov: f32 = a.iter().zip(&b).map(|(x, y)| (x - ma) * (y - mb)).sum();
            cov / (spread(&a) * spread(&b) * a.len() as f32)
        };
        assert!(corr > 0.95, "correlation with the film {corr}");
    }

    /// An opaque speck on grainy film is filled with grain like that around
    /// it, not a smooth patch.
    #[test]
    fn a_filled_speck_has_grain() {
        let (w, h) = (300, 300);
        let mut ir = vec![0.9f32; w * h];
        let mut film: Vec<f32> = grain(w * h, 3, 0.3).iter().map(|g| 0.4 * g).collect();
        let mut speck = Vec::new();
        for y in 140..160 {
            for x in 140..160 {
                ir[y * w + x] = 0.1;
                film[y * w + x] = 0.01;
                speck.push(y * w + x);
            }
        }
        let rep = defect_mask(&ir, &vec![0.4; w * h], w, h, 2400.0, &IceParams::default());
        assert!(speck.iter().all(|&i| rep.mask[i] == 255));
        repair(&mut [&mut film], w, h, &rep.mask);
        let inside: Vec<f32> = speck.iter().map(|&i| film[i]).collect();
        let outside: Vec<f32> = (100..120).flat_map(|y| (100..120).map(move |x| y * w + x)).map(|i| film[i]).collect();
        let mean = inside.iter().sum::<f32>() / inside.len() as f32;
        assert!((mean / 0.4 - 1.0).abs() < 0.05, "level {mean}");
        let ratio = spread(&inside) / spread(&outside);
        assert!(ratio > 0.6, "grain inside {:.4}, around {:.4}", spread(&inside), spread(&outside));
    }

    /// A hair across the edge between dark and light film: each side keeps
    /// its own level.
    #[test]
    fn a_hair_across_an_edge_keeps_both_sides() {
        let (w, h) = (300, 200);
        let mut ir = vec![0.9f32; w * h];
        let mut film: Vec<f32> = (0..w * h).map(|i| if i % w < 150 { 0.1 } else { 0.6 }).collect();
        for x in 20..280 {
            for y in 99..102 {
                ir[y * w + x] = 0.2;
                film[y * w + x] = 0.0;
            }
        }
        let rep = defect_mask(&ir, &vec![0.4; w * h], w, h, 2400.0, &IceParams::default());
        repair(&mut [&mut film], w, h, &rep.mask);
        assert!((film[100 * w + 60] - 0.1).abs() < 1e-4, "{}", film[100 * w + 60]);
        assert!((film[100 * w + 240] - 0.6).abs() < 1e-4, "{}", film[100 * w + 240]);
    }

    #[test]
    fn mask_bytes() {
        assert_eq!(encode(0.0), 1);
        assert_eq!(encode(1.3), 254);
        assert!((decode(encode(0.73)) - 0.73).abs() < 0.003);
    }

    #[test]
    #[should_panic(expected = "for a 10 x 10 frame")]
    fn planes_must_match_the_size() {
        defect_mask(&[0.9; 100], &[0.5; 90], 10, 10, 2400.0, &IceParams::default());
    }

    #[test]
    fn a_stopped_search_gives_up() {
        let halt = std::sync::atomic::AtomicBool::new(true);
        let (w, h) = (64, 64);
        assert!(defect_mask_until(&vec![0.8; w * h], &vec![0.4; w * h], w, h, 2400.0, &IceParams::default(), Stop::by(&halt)).is_err());
    }

    #[test]
    fn nothing_to_measure_marks_nothing() {
        let p = IceParams::default();
        // Opaque everywhere: the holder alone, no film.
        let (w, h) = (80, 60);
        let rep = defect_mask(&vec![0.01; w * h], &vec![0.5; w * h], w, h, 2400.0, &p);
        assert!(rep.pixels == 0 && rep.mask == vec![0; w * h]);
        // Too small for the crosstalk: as it is.
        assert_eq!(compensate(&[0.8; 100], &[0.5; 100]), (vec![0.8; 100], 1.0));
        assert!(defect_mask(&[], &[], 0, 0, 2400.0, &p).mask.is_empty());
    }

    /// No clean pixel to take from: what is there stays, and is a number.
    #[test]
    fn a_frame_all_dust_or_all_clean() {
        let (w, h) = (20, 10);
        let film = grain(w * h, 5, 0.2);
        let mut clean = film.clone();
        fill_with_grain(&mut clean, w, h, &vec![0; w * h]);
        assert!(clean == film);
        for all in [255u8, encode(0.8)] {
            let mut p = film.clone();
            repair(&mut [&mut p], w, h, &vec![all; w * h]);
            assert!(p.iter().all(|v| v.is_finite()), "{all}");
        }
        assert!(donors(&vec![255; w * h], w, h).1.iter().all(|&d| d == usize::MAX));
        assert_eq!(relative_grain(&film, |_| true, w, h, usize::MAX), 0.0);
        // Too few clean ones around it to say what its grain is.
        assert_eq!(relative_grain(&film, |j| j == 0, w, h, 0), 0.0);
    }
}
