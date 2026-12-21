// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Sharpening (`--sharpen`): an unsharp mask on the positive's luminance.
//!
//! The detail is the luminance minus a Gaussian blur of it; `amount` times
//! that detail is added to every channel alike, so edges get crisper
//! without color fringes. The radius is given on the film, in µm, so a
//! setting looks the same at any scan resolution. Detail smaller than the
//! threshold (fine grain, scanner noise) is spared: it fades in over twice
//! the threshold rather than being cut off.

use crate::stop::{Stop, Stopped};
use rayon::prelude::*;
/// Luminance weights of the encoded channels (Rec. 709).
const WEIGHTS: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// A normalized 1-D Gaussian kernel of standard deviation `sigma` pixels,
/// over ±3 sigma.
pub(crate) fn kernel(sigma: f32) -> Vec<f32> {
    let r = (3.0 * sigma).ceil().max(1.0) as isize;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let sum: f32 = k.iter().sum();
    k.into_iter().map(|v| v / sum).collect()
}

/// Separable Gaussian blur of `v` (`w` x `h`), edges clamped.
#[cfg(test)]
pub(crate) fn blur(v: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    blur_until(v, w, h, sigma, Stop::NEVER).expect("never stopped")
}

/// [`blur`], given up once `stop` says so (between its two passes).
pub(crate) fn blur_until(v: &[f32], w: usize, h: usize, sigma: f32, stop: Stop) -> Result<Vec<f32>, Stopped> {
    let k = kernel(sigma);
    if let Some(out) = stop.accel(w * h).and_then(|g| g.blur(v, w, h, &k)) {
        stop.check()?;
        return Ok(out);
    }
    let r = (k.len() / 2) as isize;
    let mut tmp = vec![0f32; v.len()];
    tmp.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, t) in row.iter_mut().enumerate() {
            *t = k.iter().enumerate().map(|(j, kj)| kj * v[y * w + (x as isize + j as isize - r).clamp(0, w as isize - 1) as usize]).sum();
        }
    });
    stop.check()?;
    let mut out = vec![0f32; v.len()];
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            *o = k.iter().enumerate().map(|(j, kj)| kj * tmp[(y as isize + j as isize - r).clamp(0, h as isize - 1) as usize * w + x]).sum();
        }
    });
    Ok(out)
}

/// Sharpen encoded positive planes (1 or 3, values 0..1, `w` x `h`)
/// scanned at `dpi`: `amount` (0 = off, 1 = the detail doubled), radius
/// `radius_um` on the film, detail under `threshold` spared.
pub fn unsharp(planes: &mut [Vec<f32>], w: usize, h: usize, dpi: f64, amount: f32, radius_um: f32, threshold: f32) {
    unsharp_until(planes, w, h, dpi, amount, radius_um, threshold, Stop::NEVER).expect("never stopped");
}

/// How far, in pixels, a value of [`unsharp`] reads around it: a part of a
/// frame with as many more pixels around is sharpened as the frame is.
pub fn reach(dpi: f64, amount: f32, radius_um: f32) -> usize {
    if amount <= 0.0 {
        return 0;
    }
    kernel(sigma_of(dpi, radius_um)).len() / 2
}

/// The blur's sigma, pixels, of a radius on the film.
fn sigma_of(dpi: f64, radius_um: f32) -> f32 {
    (radius_um as f64 / (25_400.0 / dpi.max(1.0))).max(0.3) as f32
}

/// [`unsharp`], given up once `stop` says so (before and after its blur).
#[allow(clippy::too_many_arguments)]
pub fn unsharp_until(planes: &mut [Vec<f32>], w: usize, h: usize, dpi: f64, amount: f32, radius_um: f32, threshold: f32, stop: Stop) -> Result<(), Stopped> {
    if amount <= 0.0 || planes.is_empty() || w < 3 || h < 3 {
        return Ok(());
    }
    stop.check()?;
    let sigma = sigma_of(dpi, radius_um);
    let lum: Vec<f32> = match planes {
        [r, g, b] => (&*r, &*g, &*b).into_par_iter().map(|(r, g, b)| WEIGHTS[0] * r + WEIGHTS[1] * g + WEIGHTS[2] * b).collect(),
        _ => planes[0].clone(),
    };
    let soft = blur_until(&lum, w, h, sigma, stop)?;
    let t = threshold.max(0.0);
    let delta: Vec<f32> = lum
        .par_iter()
        .zip(&soft)
        .map(|(l, s)| {
            let d = l - s;
            // Spare the smallest detail: none under t, all above 2t.
            let keep = if t > 0.0 { ((d.abs() - t) / t).clamp(0.0, 1.0) } else { 1.0 };
            amount * d * keep
        })
        .collect();
    for p in planes.iter_mut() {
        p.par_iter_mut().zip(&delta).for_each(|(v, d)| *v = (*v + d).clamp(0.0, 1.0));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A soft vertical edge from 0.3 to 0.7 around x = 20, 40 x 10.
    fn edge() -> Vec<f32> {
        (0..400).map(|i| 0.3 + 0.4 / (1.0 + (-((i % 40) as f32 - 19.5)).exp())).collect()
    }

    #[test]
    fn edges_get_steeper_and_flat_areas_stay() {
        let mut p = vec![edge()];
        let before = p[0].clone();
        unsharp(&mut p, 40, 10, 2540.0, 1.0, 10.0, 0.0);
        let row = |v: &[f32], x: usize| v[5 * 40 + x];
        // Steeper across the edge, overshoot on both sides.
        assert!(row(&p[0], 20) - row(&p[0], 19) > row(&before, 20) - row(&before, 19));
        assert!(row(&p[0], 22) > row(&before, 22) && row(&p[0], 17) < row(&before, 17));
        // Far from the edge nothing moves.
        assert!((row(&p[0], 2) - row(&before, 2)).abs() < 1e-4);
        // Off: untouched.
        let mut q = vec![edge()];
        unsharp(&mut q, 40, 10, 2540.0, 0.0, 10.0, 0.0);
        assert_eq!(q[0], before);
    }

    #[test]
    fn color_moves_together_and_grain_is_spared() {
        // The same edge in three channels at different levels: each gets
        // the same change, so the hue holds.
        let e = edge();
        let mut p = vec![e.iter().map(|v| v * 0.8).collect(), e.clone(), e.iter().map(|v| v * 0.6).collect::<Vec<f32>>()];
        let before = p.clone();
        unsharp(&mut p, 40, 10, 2540.0, 1.0, 10.0, 0.0);
        let i = 5 * 40 + 22;
        let d: Vec<f32> = (0..3).map(|c| p[c][i] - before[c][i]).collect();
        assert!(d[0] > 0.0 && (d[0] - d[1]).abs() < 1e-6 && (d[1] - d[2]).abs() < 1e-6);
        // Faint noise under the threshold is left alone.
        let noise: Vec<f32> = (0..400).map(|i| 0.5 + 0.004 * (((i * 7919) % 13) as f32 / 6.0 - 1.0)).collect();
        let mut n = vec![noise.clone()];
        unsharp(&mut n, 40, 10, 2540.0, 1.0, 10.0, 0.01);
        assert_eq!(n[0], noise);
    }
}
