// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Whether an infrared image lies over its picture: a holder that slipped
//! between the two passes puts the dust of one beside the other's.

use crate::sharpen::blur_until;
use crate::stop::Stop;

/// What is searched, along the film, in inches: up to this far.
const REACH: f64 = 0.15;
/// Left out along the edges, in inches: the holder's.
const EDGE: f64 = 0.075;
/// What is around a speck, in inches (the blur's sigma).
const AROUND: f64 = 1.0 / 300.0;
/// Darker than what is around it by this, a pixel of the infrared is dust.
const DUST: f32 = -0.3;
/// Pixels of dust looked at, and those needed to tell.
const MOST: usize = 6000;
const LEAST: usize = 150;
/// How far over the others, in standard deviations, the best place must be.
const SURE: f32 = 7.0;
/// Under this, in inches, nothing slipped.
const SLIGHT: f64 = 0.002;

/// The logarithm of `v` over what is around.
pub(crate) fn detail(v: &[f32], w: usize, h: usize, dpi: f64) -> Vec<f32> {
    let log: Vec<f32> = v.iter().map(|v| (v.max(0.0) + 1e-3).ln()).collect();
    let around = blur_until(&log, w, h, (dpi * AROUND) as f32, Stop::NEVER).expect("never stopped");
    log.iter().zip(around).map(|(l, a)| l - a).collect()
}

/// How many lines further the dust of `ir` is found in `vis`, a color of a
/// negative or of a slide; both linear, 0..1. `None`: it lies over it, or too
/// little dust tells.
pub fn slipped(ir: &[f32], vis: &[f32], w: usize, h: usize, dpi: f64) -> Option<isize> {
    let (reach, edge) = ((REACH * dpi) as usize, (EDGE * dpi) as usize);
    if ir.len() != w * h || vis.len() != w * h || w <= 2 * edge || h <= 2 * reach {
        return None;
    }
    let (ir, vis) = (detail(ir, w, h, dpi), detail(vis, w, h, dpi));
    let mut dust: Vec<usize> = (reach..h - reach).flat_map(|y| (y * w + edge..(y + 1) * w - edge).filter(|&i| ir[i] < DUST)).collect();
    if dust.len() < LEAST {
        return None;
    }
    let step = dust.len().div_ceil(MOST);
    dust = dust.into_iter().step_by(step).collect();
    // How dark the picture is under the dust, moved by so many lines.
    let dark: Vec<f32> = (0..=2 * reach).map(|d| -dust.iter().map(|&i| vis[i + d * w - reach * w].clamp(-0.5, 0.2)).sum::<f32>() / dust.len() as f32).collect();
    let mean = dark.iter().sum::<f32>() / dark.len() as f32;
    let deviation = (dark.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / dark.len() as f32).sqrt();
    let (at, best) = dark.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    let lines = at as isize - reach as isize;
    (best - mean > SURE * deviation && lines.unsigned_abs() as f64 > SLIGHT * dpi).then_some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 500;
    const H: usize = 700;

    /// A picture with grain and `specks` of dust, and its infrared, whose
    /// dust is `by` lines before.
    fn scan(specks: usize, by: usize) -> (Vec<f32>, Vec<f32>) {
        let mut seed = 7u32;
        let mut next = move |n: usize| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as usize % n
        };
        let mut vis: Vec<f32> = (0..W * H).map(|i| 0.3 + 0.1 * ((i % W) as f32 / 40.0).sin() + next(100) as f32 * 5e-4).collect();
        let mut ir: Vec<f32> = (0..W * H).map(|_| 0.8 + next(100) as f32 * 2e-4).collect();
        for _ in 0..specks {
            let (x, y) = (50 + next(W - 100), 120 + next(H - 240));
            for i in [0, 1, W, W + 1].map(|d| y * W + x + d) {
                ir[i - by * W] *= 0.3;
                vis[i] *= 0.6;
            }
        }
        (ir, vis)
    }

    #[test]
    fn a_holder_that_slipped() {
        for (specks, by, want) in [(200, 0, None), (200, 1, None), (200, 23, Some(23)), (200, 60, Some(60)), (10, 23, None)] {
            let (ir, vis) = scan(specks, by);
            assert_eq!(slipped(&ir, &vis, W, H, 500.0), want, "{specks} specks {by} lines before");
        }
        // Dust of the infrared that the picture does not have.
        let ((ir, _), (_, vis)) = (scan(200, 0), scan(0, 0));
        assert_eq!(slipped(&ir, &vis, W, H, 500.0), None);
        // Nothing to look at.
        assert_eq!(slipped(&ir[..W * 100], &vis[..W * 100], W, 100, 500.0), None);
        assert_eq!(slipped(&ir, &vis[1..], W, H, 500.0), None);
    }
}
