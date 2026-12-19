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
//! 4. **Fill**: the dilated mask is filled in every color channel with the
//!    mean of the clean pixels around it, on the linear scan, before
//!    inversion.
//!
//! Silver B&W film blocks infrared like visible light: use
//! [`crate::dust`] for it instead.

use rayon::prelude::*;
use crate::filter::{box_mean_vec, dilate_mask, fill};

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
    /// Pixels filled, after dilation.
    pub pixels: usize,
    /// Measured infrared noise (standard deviation, relative).
    pub noise: f32,
    /// Lowest infrared level across densities, relative to the highest:
    /// how strong the crosstalk was (1 = none).
    pub crosstalk: f32,
    /// 255 where filled.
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
    let mut film: Vec<f32> = ir.iter().step_by(7).copied().filter(|&v| v >= OPAQUE_IR).collect();
    if film.is_empty() {
        return outside;
    }
    let half = film.len() / 2;
    let level = 0.5 * *film.select_nth_unstable_by(half, |a, b| a.total_cmp(b)).1;
    let mm = |v: f64| (v / 25.4 * dpi).round() as usize;
    let margin = mm(EDGE_MARGIN_MM).max(2);
    // A side: `lines` lines of `len` pixels, `at(line, i)` the index of the
    // i-th pixel from the side.
    let mut side = |lines: usize, len: usize, at: &dyn Fn(usize, usize) -> usize| {
        let cap = mm(EDGE_DEPTH_MM).min(len);
        let runs: Vec<usize> = (0..lines).map(|l| (0..cap).take_while(|&i| ir[at(l, i)] < level).count()).collect();
        for l in 0..lines {
            let mut near = runs[l.saturating_sub(k)..(l + k + 1).min(lines)].to_vec();
            let mid = near.len() / 2;
            let median = *near.select_nth_unstable(mid).1;
            let depth = runs[l].min(median);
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
    assert!(ir.len() == w * h && vis.len() == w * h, "infrared {} and visible {} values for a {w} x {h} frame", ir.len(), vis.len());
    let vis_d: Vec<f32> = vis.par_iter().map(|&t| -(t.max(1e-4)).log10()).collect();
    let (c, crosstalk) = compensate(ir, &vis_d);
    drop(vis_d);
    let r = ((p.max_width_mm / 25.4 * dpi).round() as usize).max(2) * 2;

    // Outside the film: large areas opaque to infrared (the holder). They
    // hold no defects and stay out of the background.
    let opaque: Vec<f32> = ir.par_iter().map(|&v| if v < OPAQUE_IR { 1.0 } else { 0.0 }).collect();
    let edges = holder_at_edges(ir, w, h, dpi, r);
    let outside: Vec<bool> = box_mean_vec(opaque, w, h, r).par_iter().zip(&edges).map(|(&m, &e)| m > 0.3 || e).collect();
    drop(edges);

    // Background, first pass (film only), and noise from the residual.
    let film: Vec<f32> = outside.par_iter().map(|&o| if o { 0.0 } else { 1.0 }).collect();
    let bg = {
        let (num, den) = rayon::join(|| box_mean_vec(c.par_iter().zip(&film).map(|(v, f)| v * f).collect(), w, h, r), || box_mean_vec(film.clone(), w, h, r));
        (&num, &den, &c).into_par_iter().map(|(n, d, v)| if *d > 0.05 { n / d } else { *v }).collect::<Vec<f32>>()
    };
    let mut res: Vec<f32> = c.par_iter().zip(&bg).map(|(v, b)| v - b).collect();
    let noise = {
        let mut a: Vec<f32> = res.iter().zip(&outside).step_by(7).filter(|(_, o)| !**o).map(|(v, _)| v.abs()).collect();
        if a.is_empty() {
            return IceReport { mask: vec![0; w * h], crosstalk, ..Default::default() };
        }
        let k = a.len() / 2;
        *a.select_nth_unstable_by(k, |x, y| x.total_cmp(y)).1 * 1.4826
    };
    let seed_t = p.threshold.max(p.noise_k * noise);
    // Second pass: background without the seeds. Where they fill most of
    // the window this is not a defect but a smooth dip: keep the first pass.
    let keep: Vec<f32> = res.par_iter().zip(&film).map(|(&v, &f)| if v < -seed_t { 0.0 } else { f }).collect();
    let ((num, den), film_den) = rayon::join(
        || rayon::join(|| box_mean_vec(c.par_iter().zip(&keep).map(|(v, k)| v * k).collect(), w, h, r), || box_mean_vec(keep.clone(), w, h, r)),
        || box_mean_vec(film, w, h, r),
    );
    drop(keep);
    (&mut res, (&num, &den, &film_den), (&bg, &outside, &c)).into_par_iter().for_each(|(res, (num, den, film_den), (bg, outside, c))| {
        let b = if *den > 0.5 * film_den && *den > 0.05 { num / den } else { *bg };
        *res = if *outside { 0.0 } else { c - b };
    });
    drop((bg, num, den, film_den, c));

    // Hysteresis: seeds, grown into pixels half as far down.
    let mut state: Vec<u8> = res.par_iter().map(|&v| if v < -seed_t { 2 } else if v < -seed_t / 2.0 { 1 } else { 0 }).collect();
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
            let (x, y) = (i % w, i / w);
            for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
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
    let defect_pixels = mask.iter().filter(|&&m| m != 0).count();
    if p.dilate > 0 && defect_pixels > 0 {
        mask = dilate_mask(&mask, w, h, p.dilate);
    }
    let pixels = mask.iter().filter(|&&m| m != 0).count();
    IceReport { defect_pixels, pixels, noise, crosstalk, mask }
}

/// Fill the defects of `mask` in each plane (w x h) from the clean pixels
/// around them (see [`fill`]).
pub fn repair(planes: &mut [&mut [f32]], w: usize, h: usize, mask: &[u8]) {
    planes.par_iter_mut().for_each(|p| fill(p, w, h, mask));
}

#[cfg(test)]
mod tests {
    use super::*;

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
            ir[70 * w + x] = 0.5;
            ir[71 * w + x] = 0.5;
        }
        let rep = defect_mask(&ir, &vis, w, h, dpi, &IceParams { dilate: 0, ..Default::default() });
        assert_eq!(rep.defect_pixels, 36 + 2 * 260, "{}", rep.defect_pixels);
        assert_eq!(rep.mask[42 * w + 202], 255);
        assert_eq!(rep.mask[70 * w + 100], 255);
        assert_eq!(rep.mask[150 * w + 50], 0);
        assert!(rep.mask[100 * w..].iter().all(|&m| m == 0), "ghost of thin dense lines flagged");

        let mut red: Vec<f32> = ir.iter().map(|&v| if v < 0.6 { 0.0 } else { 0.4 }).collect();
        // (the fill only reads `red` around the defects, far from the ghost)
        repair(&mut [&mut red], w, h, &rep.mask);
        assert!((red[42 * w + 202] - 0.4).abs() < 1e-5);
        assert!((red[70 * w + 100] - 0.4).abs() < 1e-5);
    }

    #[test]
    #[should_panic(expected = "for a 10 x 10 frame")]
    fn planes_must_match_the_size() {
        defect_mask(&[0.9; 100], &[0.5; 90], 10, 10, 2400.0, &IceParams::default());
    }
}

