// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Reduced outputs (`--resize`, `--extra`): Lanczos-3 resampling on
//! linear values.
//!
//! The positives are encoded (sRGB or another space's curve). Averaging
//! encoded values darkens fine light detail (a white line on black comes
//! out too dark), so the planes are decoded, resampled, then encoded again.

use crate::color::Space;
use crate::simd::{self, versions};
use rayon::prelude::*;

/// Lanczos window, in source pixels at scale 1.
const LOBES: f64 = 3.0;

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 {
        1.0
    } else {
        let p = std::f64::consts::PI * x;
        p.sin() / p
    }
}

fn lanczos(x: f64) -> f64 {
    if x.abs() >= LOBES { 0.0 } else { sinc(x) * sinc(x / LOBES) }
}

/// For each output index, the first source index and the normalized
/// weights, reducing `n` samples to `m`.
fn weights(n: usize, m: usize) -> Vec<(usize, Vec<f32>)> {
    let scale = n as f64 / m as f64;
    // Reducing, the kernel is widened by the scale (a low-pass at the new
    // sampling); enlarging, it stays at the source's.
    let support = scale.max(1.0);
    (0..m)
        .map(|j| {
            let centre = (j as f64 + 0.5) * scale - 0.5;
            let lo = ((centre - LOBES * support).floor().max(0.0)) as usize;
            let hi = ((centre + LOBES * support).ceil() as usize).min(n - 1);
            let mut w: Vec<f64> = (lo..=hi).map(|i| lanczos((i as f64 - centre) / support)).collect();
            let sum: f64 = w.iter().sum();
            w.iter_mut().for_each(|v| *v /= sum);
            (lo, w.into_iter().map(|v| v as f32).collect())
        })
        .collect()
}

/// `plane` (`w` x `h`, linear) resampled to `nw` x `nh`.
pub fn resample(plane: &[f32], w: usize, h: usize, nw: usize, nh: usize) -> Vec<f32> {
    if nw == 0 || nh == 0 {
        return Vec::new();
    }
    let (wx, wy) = (weights(w, nw), weights(h, nh));
    let level = simd::level();
    // Rows first, then columns, rows in parallel.
    let mut rows = vec![0.0f32; nw * h];
    rows.par_chunks_mut(nw).zip(plane.par_chunks(w)).for_each(|(out, src)| {
        for (o, (lo, k)) in out.iter_mut().zip(&wx) {
            *o = k.iter().zip(&src[*lo..]).map(|(k, s)| k * s).sum();
        }
    });
    let mut out = vec![0.0f32; nw * nh];
    out.par_chunks_mut(nw).zip(&wy).for_each(|(o, (lo, k))| column(level, o, &rows, nw, *lo, k));
    out
}

versions! {
    /// `out` (a row) the rows of `rows` (`nw` wide) from `lo` on, weighted
    /// by `k` in order, from 0.
    fn column(out: &mut [f32], rows: &[f32], nw: usize, lo: usize, k: &[f32]) {
        for (i, k) in k.iter().enumerate() {
            let src = &rows[(lo + i) * nw..(lo + i + 1) * nw];
            for (o, s) in out.iter_mut().zip(src) {
                *o += k * s;
            }
        }
    }
}

/// The size with the long edge at most `long_edge` (never enlarged).
pub fn fit(w: usize, h: usize, long_edge: usize) -> (usize, usize) {
    let long = w.max(h);
    if long_edge == 0 || long <= long_edge {
        return (w, h);
    }
    let s = long_edge as f64 / long as f64;
    (((w as f64 * s).round() as usize).max(1), ((h as f64 * s).round() as usize).max(1))
}

/// Encoded planes (1 or 3, 0..1; gray: the sRGB curve) reduced to a long
/// edge of `long_edge` pixels: decoded with `space`'s curve, resampled,
/// encoded again. Returns the planes and their size.
pub fn reduce(planes: &[Vec<f32>], w: usize, h: usize, long_edge: usize, space: Space) -> (Vec<Vec<f32>>, usize, usize) {
    let (nw, nh) = fit(w, h, long_edge);
    if (nw, nh) == (w, h) {
        return (planes.to_vec(), w, h);
    }
    let space = if planes.len() == 3 { space } else { Space::Srgb };
    let out = planes
        .par_iter()
        .map(|p| {
            let lin: Vec<f32> = p.par_iter().map(|&v| space.decode(v)).collect();
            resample(&lin, w, h, nw, nh).into_par_iter().map(|v| space.encode(v)).collect()
        })
        .collect();
    (out, nw, nh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_keep_the_aspect_and_never_grow() {
        assert_eq!(fit(6000, 4000, 2048), (2048, 1365));
        assert_eq!(fit(4000, 6000, 1024), (683, 1024));
        assert_eq!(fit(800, 600, 2048), (800, 600));
    }

    #[test]
    fn flat_stays_flat_and_light_detail_keeps_its_brightness() {
        let (w, h) = (300, 200);
        let flat = vec![0.42f32; w * h];
        let r = resample(&flat, w, h, 97, 64);
        assert!(r.iter().all(|v| (v - 0.42).abs() < 1e-4));
        // Fine white lines on black, one in four columns: the reduced
        // picture is a quarter as bright in linear light, so its encoded
        // value is sRGB's for 0.25 (about 0.54), not 0.25.
        let lines: Vec<f32> = (0..w * h).map(|i| if i % 4 == 0 { 1.0 } else { 0.0 }).collect();
        let (out, nw, nh) = reduce(&[lines], w, h, 50, Space::Srgb);
        let centre = out[0][(nh / 2) * nw + nw / 2];
        assert!((centre - Space::Srgb.encode(0.25)).abs() < 0.02, "{centre}");
    }
}
