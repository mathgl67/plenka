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

use crate::filter::Strength;
use crate::simd::{self, versions};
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
    let mut out = vec![0f32; v.len()];
    blur_with(v, &mut out, w, h, &k, stop, |_, blurred, out| out.copy_from_slice(blurred))?;
    Ok(out)
}

/// Pixels of a row blurred at once by [`blur_row`].
const LANES: usize = 16;

versions! {
    /// `out` the row `src` blurred by the kernel `k` (odd length), edges
    /// clamped: each value `k[j] * src[x + j - r]` summed over `j` in order
    /// (from -0.0, as `sum` starts).
    fn blur_row(out: &mut [f32], src: &[f32], k: &[f32]) {
        let (w, r) = (src.len(), k.len() / 2);
        let edge = |x: usize| -> f32 { k.iter().enumerate().map(|(j, kj)| kj * src[(x + j).saturating_sub(r).min(w - 1)]).sum() };
        if w < k.len() {
            out.iter_mut().enumerate().for_each(|(x, o)| *o = edge(x));
            return;
        }
        let mut x = r;
        while x + LANES <= w - r {
            let mut acc = [-0.0f32; LANES];
            for (j, kj) in k.iter().enumerate() {
                let s: &[f32; LANES] = src[x - r + j..x - r + j + LANES].try_into().expect("LANES values");
                for l in 0..LANES {
                    acc[l] += kj * s[l];
                }
            }
            out[x..x + LANES].copy_from_slice(&acc);
            x += LANES;
        }
        for x in (0..r).chain(x..w) {
            out[x] = edge(x);
        }
    }
}

versions! {
    /// `out` (row `y`) the rows of a `w` x `h` plane around it blurred by
    /// `k` down the columns, rows clamped: summed over `j` in order (from
    /// -0.0), in `acc`. `src` holds the plane's rows from `first` on.
    fn blur_down(out: &mut [f32], src: &[f32], w: usize, h: usize, y: usize, k: &[f32], acc: &mut Vec<f32>, first: usize) {
        const BLOCK: usize = 1024;
        let r = k.len() / 2;
        acc.clear();
        acc.resize(BLOCK, 0.0);
        for x0 in (0..w).step_by(BLOCK) {
            let bw = BLOCK.min(w - x0);
            let acc = &mut acc[..bw];
            acc.fill(-0.0);
            for (j, kj) in k.iter().enumerate() {
                let yy = (y + j).saturating_sub(r).min(h - 1) - first;
                let s = &src[yy * w + x0..yy * w + x0 + bw];
                acc.iter_mut().zip(s).for_each(|(a, s)| *a += kj * s);
            }
            out[x0..x0 + bw].copy_from_slice(acc);
        }
    }
}

/// `v` (`w` x `h`) blurred by the kernel `k`, edges clamped: each blurred
/// row `y` given to `f(y, row, out_row)` with row `y` of `out` (as large as
/// `v`). Bands of rows are blurred in parallel, each along the rows it
/// reads into a buffer of its own: what is blurred along the rows never
/// goes through the memory. Given up once `stop` says so (at the end).
pub(crate) fn blur_with<F: Fn(usize, &[f32], &mut [f32]) + Sync>(v: &[f32], out: &mut [f32], w: usize, h: usize, k: &[f32], stop: Stop, f: F) -> Result<(), Stopped> {
    if w == 0 || h == 0 {
        return Ok(());
    }
    let level = simd::level();
    let r = k.len() / 2;
    // A band's buffer about 512 KiB.
    let band = ((1 << 17) / w).saturating_sub(2 * r).max(8);
    out.par_chunks_mut(band * w).enumerate().for_each_init(
        || (Vec::new(), Vec::new(), vec![0f32; w]),
        |(rows, acc, row), (b, o)| {
            let y0 = b * band;
            let y1 = y0 + o.len() / w;
            let (first, last) = (y0.saturating_sub(r), (y1 + r).min(h));
            rows.resize((last - first) * w, 0.0);
            for (t, s) in rows.chunks_mut(w).zip(v[first * w..last * w].chunks(w)) {
                blur_row(level, t, s, k);
            }
            for (y, o) in (y0..y1).zip(o.chunks_mut(w)) {
                blur_down(level, row, rows, w, h, y, k, acc, first);
                f(y, row, o);
            }
        },
    );
    stop.check()
}

versions! {
    /// What the sharpening adds to a row of luminance `lum`, blurred `soft`.
    fn detail_row(out: &mut [f32], lum: &[f32], soft: &[f32], amount: Strength, t: f32) {
        let n = out.len();
        let (lum, soft) = (&lum[..n], &soft[..n]);
        // Spare the smallest detail: none under t, all above 2t. An amount
        // below 0 (a mask that takes away more than there is): none.
        let one = |a: f32, d: f32| a.max(0.0) * d * if t > 0.0 { ((d.abs() - t) / t).clamp(0.0, 1.0) } else { 1.0 };
        match amount {
            Strength::Even(a) => (0..n).for_each(|i| out[i] = one(a, lum[i] - soft[i])),
            Strength::Each(a) => {
                let a = &a[..n];
                (0..n).for_each(|i| out[i] = one(a[i], lum[i] - soft[i]));
            }
        }
    }
}

versions! {
    /// `d` added to `p`, held within 0..1.
    fn added(p: &mut [f32], d: &[f32]) {
        p.iter_mut().zip(d).for_each(|(v, d)| *v = (*v + d).clamp(0.0, 1.0));
    }
}

/// Sharpen encoded positive planes (1 or 3, values 0..1, `w` x `h`)
/// scanned at `dpi`: `amount` (0 = off, 1 = the detail doubled), radius
/// `radius_um` on the film, detail under `threshold` spared.
pub fn unsharp(planes: &mut [Vec<f32>], w: usize, h: usize, dpi: f64, amount: f32, radius_um: f32, threshold: f32) {
    unsharp_until(planes, w, h, dpi, Strength::Even(amount), radius_um, threshold, Stop::NEVER).expect("never stopped");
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
pub fn unsharp_until(planes: &mut [Vec<f32>], w: usize, h: usize, dpi: f64, amount: Strength, radius_um: f32, threshold: f32, stop: Stop) -> Result<(), Stopped> {
    if matches!(amount, Strength::Even(a) if a <= 0.0) || planes.is_empty() || w < 3 || h < 3 {
        return Ok(());
    }
    stop.check()?;
    let sigma = sigma_of(dpi, radius_um);
    let lum: Vec<f32> = match planes {
        [r, g, b] => (&*r, &*g, &*b).into_par_iter().map(|(r, g, b)| WEIGHTS[0] * r + WEIGHTS[1] * g + WEIGHTS[2] * b).collect(),
        _ => planes[0].clone(),
    };
    let t = threshold.max(0.0);
    let level = simd::level();
    let detail = |y: usize, soft: &[f32], out: &mut [f32]| {
        let at = y * w..(y + 1) * w;
        detail_row(level, out, &lum[at.clone()], soft, amount.part(at), t);
    };
    let k = kernel(sigma);
    let mut delta = vec![0f32; w * h];
    match stop.accel(w * h).and_then(|g| g.blur(&lum, w, h, &k)) {
        Some(soft) => delta.par_chunks_mut(w).zip(soft.par_chunks(w)).enumerate().for_each(|(y, (out, soft))| detail(y, soft, out)),
        None => blur_with(&lum, &mut delta, w, h, &k, stop, detail)?,
    }
    stop.check()?;
    for p in planes.iter_mut() {
        p.par_chunks_mut(w).zip(delta.par_chunks(w)).for_each(|(p, d)| added(level, p, d));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The blur as it was taken before: each value's taps summed in order,
    /// indices clamped.
    fn blur_before(v: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
        let k = kernel(sigma);
        let r = (k.len() / 2) as isize;
        let mut tmp = vec![0f32; v.len()];
        for y in 0..h {
            for x in 0..w {
                tmp[y * w + x] = k.iter().enumerate().map(|(j, kj)| kj * v[y * w + (x as isize + j as isize - r).clamp(0, w as isize - 1) as usize]).sum();
            }
        }
        let mut out = vec![0f32; v.len()];
        for y in 0..h {
            for x in 0..w {
                out[y * w + x] = k.iter().enumerate().map(|(j, kj)| kj * tmp[(y as isize + j as isize - r).clamp(0, h as isize - 1) as usize * w + x]).sum();
            }
        }
        out
    }

    #[test]
    fn the_blur_is_the_one_taken_before_at_every_level() {
        let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        for (w, h) in [(1, 1), (2, 3), (9, 4), (40, 21), (131, 37)] {
            let v: Vec<f32> = (0..w * h).map(|i| ((i * 2654435761) % 1000) as f32 / 999.0 - 0.2).collect();
            for sigma in [0.4, 0.6, 1.0, 2.5, 7.0] {
                assert_eq!(bits(&blur(&v, w, h, sigma)), bits(&blur_before(&v, w, h, sigma)), "{w} x {h}, sigma {sigma}");
                let k = kernel(sigma);
                let mut want = vec![0.0; w];
                blur_row(simd::Level::SCALAR, &mut want, &v[..w], &k);
                let mut down = vec![0.0; w];
                blur_down(simd::Level::SCALAR, &mut down, &v, w, h, h / 2, &k, &mut Vec::new(), 0);
                for l in simd::available() {
                    let mut got = vec![0.0; w];
                    blur_row(l, &mut got, &v[..w], &k);
                    let mut got_down = vec![0.0; w];
                    blur_down(l, &mut got_down, &v, w, h, h / 2, &k, &mut Vec::new(), 0);
                    assert_eq!((bits(&got), bits(&got_down)), (bits(&want), bits(&down)), "{l}");
                }
            }
        }
    }

    /// Detail under the threshold is left, above twice it is sharpened in
    /// full, in proportion between; the radius is in µm on the film.
    #[test]
    fn the_threshold_comes_in_gradually() {
        let (w, h, at) = (21, 21, 10 * 21 + 10);
        let mut dot = vec![0.4f32; w * h];
        dot[at] = 0.5;
        // 2540 dpi: 10 µm a pixel.
        assert_eq!([sigma_of(2540.0, 20.0), sigma_of(300.0, 10.0)], [2.0, 0.3]);
        let detail = dot[at] - blur(&dot, w, h, 2.0)[at];
        for (times, kept) in [(0.8, 0.0), (1.0, 0.0), (1.5, 0.5), (2.0, 1.0), (4.0, 1.0)] {
            let mut p = [dot.clone()];
            unsharp(&mut p, w, h, 2540.0, 0.8, 20.0, detail / times);
            let added = p[0][at] - dot[at];
            assert!((added - 0.8 * detail * kept).abs() < 1e-5, "{times} times the threshold: {added}");
        }
    }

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
