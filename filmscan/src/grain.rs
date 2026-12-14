// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Grain and noise reduction (`--grain`, `--color-noise`) on the positive.
//!
//! The picture is split into luminance and two color differences (red and
//! blue minus luminance). Each is smoothed by a guided filter, which
//! averages within flat areas and keeps edges:
//! - color noise (the colored speckle of color film grain): the color
//!   differences are filtered with the luminance as the guide, over a
//!   wide radius, so color edges stay where the picture's edges are;
//! - luminance grain: the luminance guides itself over a small radius,
//!   with an edge threshold set from the grain measured on the picture,
//!   and the result is blended in by the strength: grain is part of film,
//!   so it is softened rather than removed.
//!
//! Radii are given on the film, in µm, so a setting looks the same at any
//! scan resolution.

use rayon::prelude::*;
use crate::filter::{box_mean, guided};

/// Luminance weights of the encoded channels (Rec. 709).
const WEIGHTS: [f32; 3] = [0.2126, 0.7152, 0.0722];
/// Radius of the color filter on the film, in µm.
const COLOR_RADIUS_UM: f64 = 60.0;
/// Radius of the luminance filter on the film, in µm.
const GRAIN_RADIUS_UM: f64 = 20.0;
/// The luminance edge threshold, in grain standard deviations: smoother
/// below, edges above.
const GRAIN_EDGE: f32 = 2.5;
/// Edge threshold of the color filter's guide (luminance), squared.
const COLOR_EPS: f32 = 0.02 * 0.02;

fn radius(um: f64, dpi: f64) -> usize {
    ((um / (25_400.0 / dpi.max(1.0))).round() as usize).max(1)
}

/// The grain's standard deviation on `y`: the median absolute difference
/// from the 3 x 3 mean, scaled to a standard deviation. Edges are few, so
/// the median sees the grain.
pub fn grain_level(y: &[f32], w: usize, h: usize) -> f32 {
    let m = box_mean(y, w, h, 1);
    let step = (y.len() / 200_000).max(1);
    let mut d: Vec<f32> = y.iter().zip(&m).step_by(step).map(|(a, b)| (a - b).abs()).collect();
    if d.is_empty() {
        return 0.0;
    }
    let mid = d.len() / 2;
    let (_, median, _) = d.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
    // |N(0, s)| has median 0.674 s; the 3 x 3 mean keeps 8/9 of the variance.
    *median / 0.674 / (8.0f32 / 9.0).sqrt()
}

/// Reduce grain on encoded positive planes (1 or 3, 0..1, `w` x `h`)
/// scanned at `dpi`: `grain` 0..1 softens the luminance grain, `color`
/// 0..1 removes color noise (color scans only).
pub fn reduce(planes: &mut [Vec<f32>], w: usize, h: usize, dpi: f64, grain: f32, color: f32) {
    let (grain, color) = (grain.clamp(0.0, 1.0), color.clamp(0.0, 1.0));
    if planes.is_empty() || w < 8 || h < 8 || (grain == 0.0 && (color == 0.0 || planes.len() != 3)) {
        return;
    }
    let mut y: Vec<f32> = match &planes[..] {
        [r, g, b] => (r, g, b).into_par_iter().map(|(r, g, b)| WEIGHTS[0] * r + WEIGHTS[1] * g + WEIGHTS[2] * b).collect(),
        _ => planes[0].clone(),
    };
    let y0 = y.clone();
    if grain > 0.0 {
        let sigma = grain_level(&y, w, h);
        let eps = (GRAIN_EDGE * sigma).powi(2).max(1e-8);
        let smooth = guided(&y0, &y0, w, h, radius(GRAIN_RADIUS_UM, dpi), eps);
        y.par_iter_mut().zip(&smooth).for_each(|(v, s)| *v += grain * (s - *v));
    }
    if planes.len() != 3 {
        planes[0] = y.par_iter().map(|v| v.clamp(0.0, 1.0)).collect();
        return;
    }
    // Color differences, filtered or not, rebuilt around the new luminance.
    let difference = |c: usize| -> Vec<f32> { planes[c].par_iter().zip(&y0).map(|(v, y)| v - y).collect() };
    let (mut cr, mut cb) = (difference(0), difference(2));
    if color > 0.0 {
        let r = radius(COLOR_RADIUS_UM, dpi);
        let smooth = |c: &mut Vec<f32>| {
            let s = guided(&y0, c, w, h, r, COLOR_EPS);
            c.par_iter_mut().zip(&s).for_each(|(v, s)| *v += color * (s - *v));
        };
        rayon::join(|| smooth(&mut cr), || smooth(&mut cb));
    }
    let [pr, pg, pb] = planes else { unreachable!("three planes") };
    (pr, pg, pb, &y, &cr, &cb).into_par_iter().for_each(|(pr, pg, pb, y, cr, cb)| {
        let (r, b) = (y + cr, y + cb);
        let g = (y - WEIGHTS[0] * r - WEIGHTS[2] * b) / WEIGHTS[1];
        *pr = r.clamp(0.0, 1.0);
        *pg = g.clamp(0.0, 1.0);
        *pb = b.clamp(0.0, 1.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic noise in -1..1.
    fn noise(i: usize, seed: usize) -> f32 {
        let mut z = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add((seed as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9));
        z ^= z >> 31;
        z = z.wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 29;
        (z % 1_000_003) as f32 / 500_001.5 - 1.0
    }

    fn sd(v: &[f32]) -> f32 {
        let m = v.iter().sum::<f32>() / v.len() as f32;
        (v.iter().map(|x| (x - m) * (x - m)).sum::<f32>() / v.len() as f32).sqrt()
    }

    #[test]
    fn grain_is_measured() {
        let (w, h) = (200, 200);
        // Nearly Gaussian grain (a sum of three uniform draws), sd 0.02.
        let y: Vec<f32> = (0..w * h).map(|i| 0.5 + 0.02 * (noise(i, 1) + noise(i, 5) + noise(i, 7))).collect();
        let s = grain_level(&y, w, h);
        assert!((s - 0.02).abs() < 0.004, "{s}");
    }

    #[test]
    fn grain_softens_and_edges_stay() {
        // Gray: an edge from 0.3 to 0.7 at x = 100, grain 0.02.
        let (w, h) = (200, 120);
        let clean: Vec<f32> = (0..w * h).map(|i| if i % w < 100 { 0.3 } else { 0.7 }).collect();
        let grainy: Vec<f32> = clean.iter().enumerate().map(|(i, v)| v + 0.035 * noise(i, 2)).collect();
        let mut p = vec![grainy.clone()];
        reduce(&mut p, w, h, 2540.0, 1.0, 0.0);
        let flat = |v: &[f32]| -> Vec<f32> { (0..h).flat_map(|y| (20..80).map(move |x| y * w + x)).map(|k| v[k]).collect() };
        assert!(sd(&flat(&p[0])) < 0.6 * sd(&flat(&grainy)), "{} {}", sd(&flat(&p[0])), sd(&flat(&grainy)));
        // The edge keeps its step.
        let col = |v: &[f32], x: usize| (0..h).map(|y| v[y * w + x]).sum::<f32>() / h as f32;
        assert!(col(&p[0], 102) - col(&p[0], 97) > 0.35);
        // Off: untouched.
        let mut q = vec![grainy.clone()];
        reduce(&mut q, w, h, 2540.0, 0.0, 1.0);
        assert_eq!(q[0], grainy);
    }

    #[test]
    fn color_noise_goes_and_luminance_stays() {
        // A flat gray with color speckle only (luminance unchanged).
        let (w, h) = (160, 120);
        let mut p: Vec<Vec<f32>> = vec![vec![0.0; w * h]; 3];
        for k in 0..w * h {
            let (cr, cb) = (0.05 * noise(k, 3), 0.05 * noise(k, 4));
            let y = 0.5;
            let (r, b) = (y + cr, y + cb);
            p[0][k] = r;
            p[2][k] = b;
            p[1][k] = (y - WEIGHTS[0] * r - WEIGHTS[2] * b) / WEIGHTS[1];
        }
        let before_sd = sd(&p[0]);
        reduce(&mut p, w, h, 2540.0, 0.0, 1.0);
        assert!(sd(&p[0]) < 0.3 * before_sd, "{} {}", sd(&p[0]), before_sd);
        let y: Vec<f32> = (0..w * h).map(|k| WEIGHTS[0] * p[0][k] + WEIGHTS[1] * p[1][k] + WEIGHTS[2] * p[2][k]).collect();
        assert!(y.iter().all(|v| (v - 0.5).abs() < 1e-4));
    }
}
