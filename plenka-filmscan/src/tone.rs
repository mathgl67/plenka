// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Local tone (`--local`): large bright and dark areas brought towards
//! middle grey, as a printer dodges and burns. A white interior keeps its
//! texture, a room seen against a window opens up, and the window keeps
//! some of its view.
//!
//! The picture's log luminance is split into a base (its large areas, from
//! an edge-preserving guided filter, so that a window frame does not halo)
//! and detail (everything finer). The base's distance from middle grey is
//! reduced; the detail is kept. The gain is the same on every channel, so
//! colors keep their hue.
//!
//! The filter runs on a reduced picture (about 1000 px on its long side);
//! its coefficients are interpolated back to full size, which keeps the
//! base's edges where the picture's are (the "fast guided filter").

use rayon::prelude::*;
use crate::filter::box_mean;
/// How much of the base's distance from grey is removed at strength 1.
const COMPRESSION: f32 = 0.5;
/// Largest change, in stops, at strength 1.
const MAX_STOPS: f32 = 2.0;
/// Long side of the reduced picture the filter runs on, in pixels.
const WORK_SIZE: usize = 1000;
/// Filter radius: the size of an "area", as a share of the long side.
const RADIUS: f32 = 1.0 / 40.0;
/// Edge threshold of the guided filter, in stops squared: edges of more
/// than about a stop are kept in the base.
const EPS: f32 = 0.25;

/// Clarity: the detail's log contrast added at strength 1 (1: doubled).
const CLARITY_AMOUNT: f32 = 1.0;
/// Clarity: largest change, in stops, at strength 1.
const CLARITY_MAX_STOPS: f32 = 1.0;
/// Clarity: filter radius, as a share of the long side (texture finer
/// than this is brought out).
const CLARITY_RADIUS: f32 = 1.0 / 100.0;
/// Clarity: edge threshold in stops squared: edges of more than about a
/// third of a stop stay in the base (no halo).
const CLARITY_EPS: f32 = 0.1;
/// Clarity: stops under middle grey where the boost is full, and none.
const SHADOW_FADE: (f32, f32) = (4.0, 6.0);
/// Clarity: stops over middle grey where the boost is full, and none.
const HIGHLIGHT_FADE: (f32, f32) = (2.5, 3.5);

fn reduce(v: &[f32], w: usize, h: usize, f: usize) -> (Vec<f32>, usize, usize) {
    let (rw, rh) = (w.div_ceil(f), h.div_ceil(f));
    // Each reduced row on its own, its sums in the same order.
    let mut out = vec![0f32; rw * rh];
    out.par_chunks_mut(rw).enumerate().for_each(|(ry, row)| {
        let mut n = vec![0u32; rw];
        let mut sum = vec![0f32; rw];
        for y in ry * f..((ry + 1) * f).min(h) {
            for x in 0..w {
                sum[x / f] += v[y * w + x];
                n[x / f] += 1;
            }
        }
        row.iter_mut().zip(sum.iter().zip(&n)).for_each(|(o, (s, &n))| *o = s / n.max(1) as f32);
    });
    (out, rw, rh)
}

/// Bilinear sample of the reduced `v` (`rw` x `rh`, factor `f`) at full
/// resolution pixel (x, y).
fn sample(v: &[f32], rw: usize, rh: usize, f: usize, x: usize, y: usize) -> f32 {
    let fx = ((x as f32 + 0.5) / f as f32 - 0.5).clamp(0.0, (rw - 1) as f32);
    let fy = ((y as f32 + 0.5) / f as f32 - 0.5).clamp(0.0, (rh - 1) as f32);
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = ((x0 + 1).min(rw - 1), (y0 + 1).min(rh - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let top = v[y0 * rw + x0] * (1.0 - tx) + v[y0 * rw + x1] * tx;
    let bottom = v[y1 * rw + x0] * (1.0 - tx) + v[y1 * rw + x1] * tx;
    top * (1.0 - ty) + bottom * ty
}

/// Guided filter of `small` (`rw` x `rh`) by itself: per window of radius
/// `r`, a linear fit a * I + b that follows edges stronger than `eps`; the
/// coefficients, averaged over the windows.
fn self_fit(small: &[f32], rw: usize, rh: usize, r: usize, eps: f32) -> (Vec<f32>, Vec<f32>) {
    let mean = box_mean(small, rw, rh, r);
    let sq: Vec<f32> = small.iter().map(|v| v * v).collect();
    let mean_sq = box_mean(&sq, rw, rh, r);
    let a: Vec<f32> = mean.iter().zip(&mean_sq).map(|(m, m2)| (m2 - m * m).max(0.0)).map(|var| var / (var + eps)).collect();
    let b: Vec<f32> = mean.iter().zip(&a).map(|(m, a)| m - a * m).collect();
    (box_mean(&a, rw, rh, r), box_mean(&b, rw, rh, r))
}

/// The gain for each pixel of a picture whose scene-linear luminance
/// (exposure applied, white about 1) is `lum`, `w` x `h`: large areas move
/// towards `key` by `strength` 0..1.
pub fn local_gain(lum: &[f32], w: usize, h: usize, key: f32, strength: f32) -> Vec<f32> {
    let s = strength.clamp(0.0, 1.0);
    if s == 0.0 || w < 4 || h < 4 {
        return vec![1.0; lum.len()];
    }
    let log: Vec<f32> = lum.par_iter().map(|&l| l.max(1e-4).log2()).collect();
    let f = w.max(h).div_ceil(WORK_SIZE).max(1);
    let (small, rw, rh) = reduce(&log, w, h, f);
    let r = ((rw.max(rh) as f32 * RADIUS).round() as usize).max(1);
    let (a, b) = self_fit(&small, rw, rh, r, EPS);
    let key = key.max(1e-4).log2();
    let limit = MAX_STOPS * s;
    let mut gain = vec![0f32; w * h];
    gain.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, g) in row.iter_mut().enumerate() {
            let base = sample(&a, rw, rh, f, x, y) * log[y * w + x] + sample(&b, rw, rh, f, x, y);
            *g = 2f32.powf((-COMPRESSION * s * (base - key)).clamp(-limit, limit));
        }
    });
    gain
}

/// The clarity gain (`--clarity`, local contrast) for each pixel of a
/// picture whose scene-linear luminance (exposure applied, white about 1) is
/// `lum`, `w` x `h`: texture of a few hundredths of the picture (a face's
/// modelling, bark, clouds) stands out, by `strength` 0..1 (1: its
/// contrast doubled, at most 1 stop).
///
/// The detail is the log luminance minus its guided-filter base on the
/// reduced picture, smoothed over a few of its pixels: grain is left to
/// `--sharpen` and `--grain`; edges of more than about a third of a stop
/// stay in the base, so they get no halo. The boost fades out in deep
/// shadows and near white, where it would make blotches and clip.
pub fn clarity_gain(lum: &[f32], w: usize, h: usize, key: f32, strength: f32) -> Vec<f32> {
    let s = strength.clamp(0.0, 1.0);
    if s == 0.0 || w < 4 || h < 4 {
        return vec![1.0; lum.len()];
    }
    let log: Vec<f32> = lum.par_iter().map(|&l| l.max(1e-4).log2()).collect();
    let f = w.max(h).div_ceil(WORK_SIZE).max(1);
    let (small, rw, rh) = reduce(&log, w, h, f);
    drop(log);
    let r = ((rw.max(rh) as f32 * CLARITY_RADIUS).round() as usize).max(1);
    let (a, b) = self_fit(&small, rw, rh, r, CLARITY_EPS);
    // The detail starts at a few reduced pixels (a 3x3 box twice): grain is
    // left out even where the picture was not reduced.
    let fine = crate::filter::box_mean_vec(box_mean(&small, rw, rh, 1), rw, rh, 1);
    let key = key.max(1e-4).log2();
    let limit = CLARITY_MAX_STOPS * s;
    // The change in stops, on the reduced picture.
    let stops: Vec<f32> = fine
        .iter()
        .zip(a.iter().zip(&b))
        .map(|(&v, (a, b))| {
            let base = a * v + b;
            let t = base - key;
            let weight = ((t + SHADOW_FADE.1) / (SHADOW_FADE.1 - SHADOW_FADE.0)).clamp(0.0, 1.0) * ((HIGHLIGHT_FADE.1 - t) / (HIGHLIGHT_FADE.1 - HIGHLIGHT_FADE.0)).clamp(0.0, 1.0);
            (CLARITY_AMOUNT * s * (v - base) * weight).clamp(-limit, limit)
        })
        .collect();
    let mut gain = vec![0f32; w * h];
    gain.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, g) in row.iter_mut().enumerate() {
            *g = 2f32.powf(sample(&stops, rw, rh, f, x, y));
        }
    });
    gain
}

/// Global contrast and saturation (`--contrast`, `--saturation`) on
/// scene-linear planes (1 or 3, exposure applied, white about 1):
/// - contrast -1..1 scales the slope of the tones in log around `key`
///   (middle grey stays): 1 + contrast / 2, so 0.5 to 1.5. It acts on the
///   luminance, the same gain on every channel, so hues stay;
/// - saturation -1..1 moves the colors away from the luminance (1:
///   twice as far) or towards it (-1: gray), the luminance kept.
pub fn contrast_saturation(planes: &mut [Vec<f32>], key: f32, contrast: f32, saturation: f32) {
    let (contrast, saturation) = (contrast.clamp(-1.0, 1.0), saturation.clamp(-1.0, 1.0));
    if planes.is_empty() || (contrast == 0.0 && (saturation == 0.0 || planes.len() != 3)) {
        return;
    }
    let slope = 1.0 + 0.5 * contrast;
    let key = key.max(1e-4);
    let gain = |y: f32| if contrast != 0.0 && y > 1e-6 { (y / key).powf(slope - 1.0) } else { 1.0 };
    match planes {
        [r, g, b] => (r, g, b).into_par_iter().for_each(|(r, g, b)| {
            let y = 0.2126 * *r + 0.7152 * *g + 0.0722 * *b;
            let k = gain(y);
            let y = y * k;
            for p in [r, g, b] {
                let v = *p * k;
                *p = y + (1.0 + saturation) * (v - y);
            }
        }),
        [p] => p.par_iter_mut().for_each(|v| *v *= gain(*v)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dark room (0.03) with a bright window (2.0) in its top half; fine
    /// texture everywhere.
    fn room(w: usize, h: usize) -> Vec<f32> {
        (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let texture = 1.0 + 0.2 * (((x * 7 + y * 13) % 5) as f32 / 4.0 - 0.5);
                let window = x > w / 4 && x < w * 3 / 4 && y < h / 2;
                (if window { 2.0 } else { 0.03 }) * texture
            })
            .collect()
    }

    #[test]
    fn large_areas_move_towards_grey_and_edges_stay() {
        let (w, h) = (300, 200);
        let lum = room(w, h);
        assert!(local_gain(&lum, w, h, 0.18, 0.0).iter().all(|&g| g == 1.0));
        let g = local_gain(&lum, w, h, 0.18, 1.0);
        let at = |x: usize, y: usize| g[y * w + x];
        // The room opens up, the window comes down, within the limit.
        assert!(at(20, 150) > 2.0 && at(20, 150) <= 4.0 + 1e-4, "{}", at(20, 150));
        assert!(at(150, 50) < 0.6 && at(150, 50) >= 0.25 - 1e-4, "{}", at(150, 50));
        // No halo: right next to the window's edge, the room gets the room's
        // gain and the window the window's.
        assert!((at(72, 50) / at(20, 150) - 1.0).abs() < 0.15, "{} {}", at(72, 50), at(20, 150));
        assert!((at(78, 50) / at(150, 50) - 1.0).abs() < 0.15, "{} {}", at(78, 50), at(150, 50));
        // Fine texture is kept: neighbours in the room share their gain.
        assert!((at(20, 150) / at(21, 150) - 1.0).abs() < 0.05);
    }

    #[test]
    fn contrast_turns_around_grey_and_saturation_keeps_luminance() {
        let lum = |p: &[Vec<f32>], k: usize| 0.2126 * p[0][k] + 0.7152 * p[1][k] + 0.0722 * p[2][k];
        // Grey 0.18, a light 0.72 and a dark 0.045 neutral, and a color.
        let mut p = vec![vec![0.18, 0.72, 0.045, 0.4], vec![0.18, 0.72, 0.045, 0.2], vec![0.18, 0.72, 0.045, 0.1]];
        let before = p.clone();
        contrast_saturation(&mut p, 0.18, 1.0, 0.0);
        // Middle grey stays; two stops above become three, two below too.
        assert!((p[1][0] - 0.18).abs() < 1e-6);
        assert!((p[1][1] / 0.18).log2() > 2.9 && (p[1][2] / 0.18).log2() < -2.9);
        // The color keeps its channel ratios (hue).
        assert!((p[0][3] / p[2][3] - 4.0).abs() < 1e-4);
        // Saturation: farther from luminance, same luminance; -1 is gray.
        let mut q = before.clone();
        contrast_saturation(&mut q, 0.18, 0.0, 0.5);
        assert!((lum(&q, 3) - lum(&before, 3)).abs() < 1e-6);
        assert!(q[0][3] - q[2][3] > before[0][3] - before[2][3]);
        let mut g = before.clone();
        contrast_saturation(&mut g, 0.18, 0.0, -1.0);
        assert!((g[0][3] - g[2][3]).abs() < 1e-6);
        // Off: untouched; gray pictures ignore saturation.
        let mut o = before.clone();
        contrast_saturation(&mut o, 0.18, 0.0, 0.0);
        assert_eq!(o, before);
        let mut gray = vec![vec![0.3f32, 0.6]];
        contrast_saturation(&mut gray, 0.18, 0.0, 1.0);
        assert_eq!(gray, vec![vec![0.3f32, 0.6]]);
    }

    #[test]
    fn clarity_brings_out_texture_and_spares_grain_and_edges() {
        let (w, h) = (500, 400);
        assert!(clarity_gain(&room(w, h), w, h, 0.18, 0.0).iter().all(|&g| g == 1.0));
        assert!(clarity_gain(&vec![0.18f32; w * h], w, h, 0.18, 1.0).iter().all(|&g| (g - 1.0).abs() < 1e-3));
        // Texture of 10 px (2 % of the side), ±0.3 stop around grey: its
        // contrast grows, within the limit.
        let texture: Vec<f32> = (0..w * h).map(|i| 0.18 * 2f32.powf(0.3 * ((i % w) as f32 * std::f32::consts::TAU / 10.0).sin())).collect();
        let g = clarity_gain(&texture, w, h, 0.18, 1.0);
        let out = |k: usize| (texture[k] * g[k]).log2();
        let (lo, hi) = (200 * w + 247, 200 * w + 252);
        assert!(texture[hi] > texture[lo]);
        assert!(out(hi) - out(lo) > 1.3 * (texture[hi] / texture[lo]).log2(), "{} {}", g[hi], g[lo]);
        assert!(g.iter().all(|&g| (0.5 - 1e-4..=2.0 + 1e-4).contains(&g)));
        // One-pixel grain: neighbours get the same gain.
        let grain: Vec<f32> = (0..w * h).map(|i| if (i % w + i / w) % 2 == 0 { 0.2 } else { 0.16 }).collect();
        let g = clarity_gain(&grain, w, h, 0.18, 1.0);
        assert!((g[200 * w + 200] / g[200 * w + 201] - 1.0).abs() < 0.01);
        // A strong edge (the window) gets no halo: each side near it keeps
        // its area's gain.
        let lum = room(w, h);
        let g = clarity_gain(&lum, w, h, 0.18, 1.0);
        let at = |x: usize, y: usize| g[y * w + x];
        assert!((at(120, 100) / at(60, 300) - 1.0).abs() < 0.1, "{} {}", at(120, 100), at(60, 300));
        assert!((at(130, 100) / at(250, 100) - 1.0).abs() < 0.1, "{} {}", at(130, 100), at(250, 100));
    }

    #[test]
    fn a_picture_at_grey_is_left_alone() {
        let lum = vec![0.18f32; 64 * 48];
        assert!(local_gain(&lum, 64, 48, 0.18, 1.0).iter().all(|&g| (g - 1.0).abs() < 1e-3));
    }
}
