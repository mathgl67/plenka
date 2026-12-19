// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! How sharp a scan is: the standard deviation of the Laplacian over the
//! mean level. It depends on the picture as much as on the focus (a frame
//! of sky scores low), so it compares frames of one roll, or two scans of
//! one frame.

use rayon::prelude::*;

/// The score of `plane` (`w` x `h`), and its mean level, over its middle:
/// `1/part` of each side left out (20: the central 90%). Higher is
/// sharper. None when nothing is left inside.
pub fn score(plane: &[f32], w: usize, h: usize, part: usize) -> Option<(f64, f64)> {
    let (dx, dy) = (w / part + 1, h / part + 1);
    if w < 3 || h < 3 || 2 * dx >= w || 2 * dy >= h {
        return None;
    }
    let (x0, x1, y0, y1) = (dx, w - dx, dy, h - dy);
    let at = |x: usize, y: usize| plane[y * w + x] as f64;
    // Each row's sums, added in row order: the same at any thread count.
    let rows: Vec<[f64; 3]> = (y0..y1)
        .into_par_iter()
        .map(|y| {
            let mut s = [0.0; 3];
            for x in x0..x1 {
                let c = at(x, y);
                let lap = at(x - 1, y) + at(x + 1, y) + at(x, y - 1) + at(x, y + 1) - 4.0 * c;
                s[0] += lap;
                s[1] += lap * lap;
                s[2] += c;
            }
            s
        })
        .collect();
    let [sum, sum2, level] = rows.iter().fold([0.0; 3], |a, r| [a[0] + r[0], a[1] + r[1], a[2] + r[2]]);
    let n = ((x1 - x0) * (y1 - y0)) as f64;
    let mean_lap = sum / n;
    let sd = (sum2 / n - mean_lap * mean_lap).max(0.0).sqrt();
    let mean = level / n;
    Some((sd / mean.max(1e-9), mean))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grainy plane: hashed noise around 0.4.
    fn grainy(w: usize, h: usize) -> Vec<f32> {
        (0..w * h).map(|i| 0.4 + 0.1 * (((i as u32).wrapping_mul(2654435761) >> 16) as f32 / 65535.0 - 0.5)).collect()
    }

    /// `p` blurred by a 3 x 3 box.
    fn blurred(p: &[f32], w: usize, h: usize) -> Vec<f32> {
        let mut out = p.to_vec();
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                out[y * w + x] = (0..9).map(|k| p[(y + k / 3 - 1) * w + x + k % 3 - 1]).sum::<f32>() / 9.0;
            }
        }
        out
    }

    #[test]
    fn blur_lowers_the_score() {
        let (w, h) = (64, 48);
        let sharp = grainy(w, h);
        let (s, mean) = score(&sharp, w, h, 20).unwrap();
        let (b, _) = score(&blurred(&sharp, w, h), w, h, 20).unwrap();
        assert!(b < 0.5 * s, "{b} {s}");
        assert!((mean - 0.4).abs() < 0.01);
        // The same at any level.
        let brighter: Vec<f32> = sharp.iter().map(|v| v * 2.0).collect();
        assert!((score(&brighter, w, h, 20).unwrap().0 - s).abs() < 1e-9);
    }

    #[test]
    fn flat_and_small_planes() {
        assert_eq!(score(&[0.3; 400], 20, 20, 20), Some((0.0, 0.30000001192092896)));
        assert_eq!(score(&[0.3; 18], 2, 9, 20), None);
        // Nothing left inside the inset.
        assert_eq!(score(&[0.3; 16], 4, 4, 4), None);
    }
}
