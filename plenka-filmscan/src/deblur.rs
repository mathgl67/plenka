// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Capture sharpening (`--deblur`): the scanner's blur undone by
//! Richardson-Lucy deconvolution, on the scan's linear transmissions.
//!
//! A scanner's lens and sensor spread each point of the film over a small
//! spot (its point spread function, here a Gaussian of standard deviation
//! `sigma_um` on the film). The blur acts on light, so it is undone on the
//! linear scan, before the inversion, each channel alike. Richardson-Lucy
//! finds the sharper picture `u` whose blur gives the scan `d`:
//! `u <- u * blur(d / blur(u))`, a few times. It keeps values positive and
//! does not ring as an unsharp mask does; the unsharp mask (`--sharpen`)
//! only steepens edges on the positive.
//!
//! Each correction is held within [`MAX_RATIO`] of 1, the iterations are
//! few ([`ITERATIONS`]): the deconvolution sharpens grain and noise with
//! the picture, and the dense, noisy parts of a negative would grow
//! speckle. Deconvolution also rings beside an edge (on a step from 0.1 to
//! 0.8 blurred by 2 px, the dark side dips to 0.077: a halo of 0.11 in
//! density); each value is held within the scan's own range around it
//! ([`RANGE_SIGMAS`]), which keeps the steeper edge and drops the halo. darktable's diffuse-or-sharpen deblurs by inverting a
//! diffusion; this is the classical alternative (the idea only).

use rayon::prelude::*;
use crate::filter::minmax2d;
use crate::sharpen::blur_with;
use crate::simd::{self, versions};
use crate::stop::{Stop, Stopped};

/// Richardson-Lucy iterations.
pub const ITERATIONS: usize = 10;
/// Largest correction of one iteration, as a factor (and its inverse).
const MAX_RATIO: f32 = 1.5;
/// Radius, in blur sigmas, of the range a value is held within.
const RANGE_SIGMAS: f32 = 2.0;
/// Below this blur, in pixels, nothing is done (a preview, a coarse scan).
const MIN_SIGMA_PX: f32 = 0.4;

/// Deblur linear planes (any number, `w` x `h`) scanned at `dpi`: a
/// Gaussian blur of `sigma_um` on the film is undone. 0: off.
pub fn deblur(planes: &mut [Vec<f32>], w: usize, h: usize, dpi: f64, sigma_um: f32) {
    deblur_until(planes, w, h, dpi, sigma_um, Stop::NEVER).expect("never stopped");
}

/// [`deblur`], given up once `stop` says so (between iterations), the
/// planes then half done.
pub fn deblur_until(planes: &mut [Vec<f32>], w: usize, h: usize, dpi: f64, sigma_um: f32, stop: Stop) -> Result<(), Stopped> {
    let sigma = (sigma_um as f64 / (25_400.0 / dpi.max(1.0))) as f32;
    if sigma < MIN_SIGMA_PX || w < 3 || h < 3 {
        return Ok(());
    }
    for d in planes.iter_mut() {
        *d = richardson_lucy(d, w, h, sigma, ITERATIONS, stop)?;
    }
    Ok(())
}

versions! {
    /// `r` the scan `d` over its estimate `e`, held within [`MAX_RATIO`].
    fn ratios(r: &mut [f32], d: &[f32], e: &[f32], floor: f32) {
        for ((r, d), e) in r.iter_mut().zip(d).zip(e) {
            *r = (d.max(floor) / e.max(floor)).clamp(1.0 / MAX_RATIO, MAX_RATIO);
        }
    }
}

versions! {
    /// `u` times its correction `c` (held within [`MAX_RATIO`]), held
    /// within the scan's range around it (`lo`, `hi`).
    fn corrected(u: &mut [f32], c: &[f32], lo: &[f32], hi: &[f32], floor: f32) {
        for (((u, c), lo), hi) in u.iter_mut().zip(c).zip(lo).zip(hi) {
            // `max` then `min`: `clamp` asserts its bounds' order at each
            // pixel, which keeps the loop from being vectorized (lo <= hi,
            // and no value is NaN: the same values).
            *u = (*u * c.clamp(1.0 / MAX_RATIO, MAX_RATIO)).max(lo.max(floor)).min(hi.max(floor));
        }
    }
}

/// `iterations` of Richardson-Lucy on `d` for a Gaussian of `sigma` px.
pub(crate) fn richardson_lucy(d: &[f32], w: usize, h: usize, sigma: f32, iterations: usize, stop: Stop) -> Result<Vec<f32>, Stopped> {
    let floor = 1e-6;
    // No value leaves the range the scan has around it: an edge gets
    // steeper, without the halo deconvolution leaves beside it.
    let r = (RANGE_SIGMAS * sigma).ceil() as usize;
    let (lo, hi) = rayon::join(|| minmax2d(d.to_vec(), w, h, r, false), || minmax2d(d.to_vec(), w, h, r, true));
    stop.check()?;
    let k = crate::sharpen::kernel(sigma);
    // On the graphics card, all the iterations at once.
    if let Some(u) = stop.accel(w * h).and_then(|g| g.richardson_lucy(d, &lo, &hi, w, h, &k, iterations, MAX_RATIO, floor)) {
        stop.check()?;
        return Ok(u);
    }
    let level = simd::level();
    let mut u: Vec<f32> = d.par_iter().map(|&v| v.max(floor)).collect();
    // The ratios' buffer, made once; the blurs give each row as made, the
    // ratio and the correction taken on it.
    let mut ratio = vec![0f32; d.len()];
    let row = w.max(1);
    for _ in 0..iterations {
        stop.check()?;
        blur_with(&u, &mut ratio, w, h, &k, stop, |y, est, r| ratios(level, r, &d[y * row..(y + 1) * row], est, floor))?;
        blur_with(&ratio, &mut u, w, h, &k, stop, |y, c, u| {
            let at = y * row..(y + 1) * row;
            corrected(level, u, c, &lo[at.clone()], &hi[at], floor)
        })?;
    }
    Ok(u)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sharpen::blur;

    /// A step from 0.1 to 0.8 at x = 30 across a 60 x 20 frame.
    fn step() -> Vec<f32> {
        (0..60 * 20).map(|i| if i % 60 >= 30 { 0.8 } else { 0.1 }).collect()
    }

    fn row(v: &[f32]) -> Vec<f32> {
        v[10 * 60..11 * 60].to_vec()
    }

    #[test]
    fn a_blurred_edge_comes_back_steeper() {
        let blurred = blur(&step(), 60, 20, 2.0);
        let mut p = vec![blurred.clone()];
        // 2 px at 2540 dpi: 20 µm.
        deblur(&mut p, 60, 20, 2540.0, 20.0);
        let slope = |v: &[f32]| row(v).windows(2).map(|w| w[1] - w[0]).fold(0.0, f32::max);
        assert!(slope(&p[0]) > 1.6 * slope(&blurred), "{} {}", slope(&p[0]), slope(&blurred));
        // Little ringing: within 10% of the levels on either side.
        let r = row(&p[0]);
        assert!(r.iter().all(|&v| v > 0.09 && v < 0.88), "{r:?}");
        // Flat areas stay; the light is kept.
        assert!((r[3] - 0.1).abs() < 0.005 && (r[56] - 0.8).abs() < 0.01);
        let sum = |v: &[f32]| v.iter().sum::<f32>();
        assert!((sum(&p[0]) / sum(&blurred) - 1.0).abs() < 0.01);
    }

    #[test]
    fn it_stops_between_iterations() {
        let after = crate::stop::tests::After(std::sync::atomic::AtomicIsize::new(3));
        let mut p = vec![step()];
        assert_eq!(deblur_until(&mut p, 60, 20, 2540.0, 20.0, Stop::by(&after)), Err(Stopped));
    }

    #[test]
    fn off_or_too_small_changes_nothing() {
        let b = step();
        for (dpi, um) in [(2540.0, 0.0), (300.0, 10.0)] {
            let mut p = vec![b.clone()];
            deblur(&mut p, 60, 20, dpi, um);
            assert_eq!(p[0], b);
        }
    }
}
