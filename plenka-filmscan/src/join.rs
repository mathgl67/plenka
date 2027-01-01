// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A picture scanned in pieces that overlap, put together: how a piece lies
//! over the one before is measured on the grain and the details that both
//! have. The carriage is not where it was asked to a few pixels, and the film
//! between two pieces turned or bent a little, which changes the width.

use crate::align::detail;
use rayon::prelude::*;

/// The patches compared, their pitch and how far each is searched, in inches.
const PATCH: f64 = 0.032;
const PITCH: f64 = 0.04;
const REACH: f64 = 0.015;
/// Alike enough to count, of 1.
const ALIKE: f32 = 0.35;
/// Patches needed.
const LEAST: usize = 8;
/// A patch is wrong when it is this many median deviations off the others'
/// fit; at least the first of these, in pixels, at most the second.
const OFF: (f64, f64, f64) = (4.0, 0.3, 2.0);

/// Where a pixel of an image is in the one it lies over: `x` and `y` further
/// by these, which change along the width only.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lay {
    /// Across: at the left edge, and more by pixel to the right.
    pub dx: (f64, f64),
    /// Along the film.
    pub dy: (f64, f64),
}

impl Lay {
    /// What lies at (x, y).
    pub fn at(&self, x: f64, y: f64) -> (f64, f64) {
        (x + self.dx.0 + self.dx.1 * x, y + self.dy.0 + self.dy.1 * x)
    }

    /// This one, then `next`, which lies over what this one gives.
    pub fn then(&self, next: &Lay) -> Lay {
        // x' = x + d0 + d1 x, put in next's.
        let ((a, b), (c, d)) = (self.dx, self.dy);
        let ((e, f), (g, h)) = (next.dx, next.dy);
        Lay { dx: (a + e + f * a, b + f + f * b), dy: (c + g + h * a, d + h + h * b) }
    }
}

/// How `b` lies over `a`, both `w` x `h` and of the same place but for a few
/// pixels; linear, 0..1. `None`: too little in common to tell.
pub fn lay(a: &[f32], b: &[f32], w: usize, h: usize, dpi: f64) -> Option<Lay> {
    let px = |inches: f64| ((inches * dpi).round() as usize).max(4);
    let (size, pitch, reach) = (px(PATCH), px(PITCH), px(REACH));
    if a.len() != w * h || b.len() != w * h || w < size + 2 * reach || h < size + 2 * reach {
        return None;
    }
    let (a, b) = (detail(a, w, h, dpi), detail(b, w, h, dpi));
    let places: Vec<(usize, usize)> = (reach..h - size - reach + 1).step_by(pitch).flat_map(|y| (reach..w - size - reach + 1).step_by(pitch).map(move |x| (x, y))).collect();
    let found: Vec<Match> = places.par_iter().filter_map(|&(x, y)| matched(&a, &b, w, (x, y), size, reach)).collect();
    // At the middle of the height: what changes along it is not carried further.
    let middle = h as f64 / 2.0;
    let dx = fitted(&found, middle, |m| m.dx)?;
    let dy = fitted(&found, middle, |m| m.dy)?;
    Some(Lay { dx, dy })
}

struct Match {
    x: f64,
    y: f64,
    dx: f64,
    dy: f64,
}

/// The sum of `f` over two patches, in eight parts that the compiler computes together.
fn summed(a: &[f32], f: impl Fn(f32, f32) -> f32, b: &[f32]) -> f32 {
    let ((a, a_rest), (b, b_rest)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let mut sums = [0.0f32; 8];
    for (a, b) in a.iter().zip(b) {
        (0..8).for_each(|i| sums[i] += f(a[i], b[i]));
    }
    sums.iter().sum::<f32>() + a_rest.iter().zip(b_rest).map(|(&a, &b)| f(a, b)).sum::<f32>()
}

/// Where the patch of `a` at `(x, y)` is found in `b`.
fn matched(a: &[f32], b: &[f32], w: usize, (x, y): (usize, usize), size: usize, reach: usize) -> Option<Match> {
    // On all of its pixels up to 40 a side.
    let step = size.div_ceil(40);
    let patch = |v: &[f32], x: usize, y: usize, p: &mut Vec<f32>| {
        p.clear();
        (y..y + size).step_by(step).for_each(|y| p.extend(v[y * w + x..][..size].iter().step_by(step)));
        let mean = summed(p, |v, _| v, p) / p.len() as f32;
        p.iter_mut().for_each(|v| *v -= mean);
    };
    let strength = |p: &[f32]| summed(p, |v, _| v * v, p).sqrt();
    let (mut of, mut p) = (Vec::new(), Vec::new());
    patch(a, x, y, &mut of);
    let norm = strength(&of);
    if norm < 1e-3 {
        return None;
    }
    let n = 2 * reach + 1;
    let alike: Vec<f32> = (0..n * n)
        .map(|i| {
            patch(b, x + i % n - reach, y + i / n - reach, &mut p);
            summed(&p, |p, q| p * q, &of) / (norm * strength(&p)).max(1e-12)
        })
        .collect();
    let (best, &most) = alike.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    let (i, j) = (best % n, best / n);
    if most < ALIKE || i == 0 || j == 0 || i == n - 1 || j == n - 1 {
        return None;
    }
    // The top of the parabola through the best and its neighbours.
    let top = |before: f32, after: f32| {
        let bend = before + after - 2.0 * most;
        if bend < 0.0 { ((before - after) / (2.0 * bend)) as f64 } else { 0.0 }
    };
    let half = size as f64 / 2.0;
    Some(Match {
        x: x as f64 + half,
        y: y as f64 + half,
        dx: i as f64 - reach as f64 + top(alike[best - 1], alike[best + 1]),
        dy: j as f64 - reach as f64 + top(alike[best - n], alike[best + n]),
    })
}

/// `of` the matches as a value at the left edge and its change across, at the
/// height `middle`; the wrong ones left out.
fn fitted(found: &[Match], middle: f64, of: impl Fn(&Match) -> f64) -> Option<(f64, f64)> {
    let mut kept: Vec<&Match> = found.iter().collect();
    let mut fit = [0.0; 3];
    for _ in 0..6 {
        if kept.len() < LEAST {
            return None;
        }
        fit = plane_of(&kept, middle, &of)?;
        let off = |m: &Match| (of(m) - fit[0] - fit[1] * m.x - fit[2] * (m.y - middle)).abs();
        let mut all: Vec<f64> = kept.iter().map(|m| off(m)).collect();
        all.sort_by(f64::total_cmp);
        let limit = (OFF.0 * all[all.len() / 2]).clamp(OFF.1, OFF.2);
        let before = kept.len();
        kept = found.iter().filter(|m| off(m) <= limit).collect();
        if kept.len() == before {
            break;
        }
    }
    // Most of them must agree.
    (kept.len() >= LEAST && 2 * kept.len() >= found.len()).then_some((fit[0], fit[1]))
}

/// The least squares of `of` = p0 + p1 x + p2 (y - middle).
fn plane_of(m: &[&Match], middle: f64, of: impl Fn(&Match) -> f64) -> Option<[f64; 3]> {
    let mut s = [[0.0f64; 4]; 3];
    for m in m {
        let row = [1.0, m.x / 1000.0, (m.y - middle) / 1000.0];
        for i in 0..3 {
            for j in 0..3 {
                s[i][j] += row[i] * row[j];
            }
            s[i][3] += row[i] * of(m);
        }
    }
    // Patches in a single row do not tell what changes along: nothing then.
    for (i, row) in s.iter_mut().enumerate() {
        row[i] += 1e-9;
    }
    for i in 0..3 {
        if s[i][i].abs() < 1e-12 {
            return None;
        }
        for j in 0..3 {
            if j != i {
                let k = s[j][i] / s[i][i];
                for c in i..4 {
                    s[j][c] -= k * s[i][c];
                }
            }
        }
    }
    Some([s[0][3] / s[0][0], s[1][3] / s[1][1] / 1000.0, s[2][3] / s[2][2] / 1000.0])
}

/// The weights of the six pixels around, `t` after the third (0 to 1):
/// Lanczos', which keeps the grain sharper than a cubic.
pub fn weights(t: f64) -> [f32; 6] {
    use std::f64::consts::PI;
    let k: [f64; 6] = std::array::from_fn(|i| {
        let x = PI * (t + 2.0 - i as f64);
        if x.abs() < 1e-9 { 1.0 } else { 3.0 * x.sin() * (x / 3.0).sin() / (x * x) }
    });
    let sum: f64 = k.iter().sum();
    k.map(|v| (v / sum) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Grain and shapes, at any place.
    fn film(x: f64, y: f64) -> f32 {
        let grain = |i: i64, j: i64| {
            let mut n = (i as u64) << 32 ^ (j as u32 as u64);
            for _ in 0..3 {
                n = (n ^ n >> 31).wrapping_mul(0x9e3779b97f4a7c15);
            }
            (n >> 40) as f64 / (1u64 << 24) as f64
        };
        let (i, j, u, v) = (x.floor() as i64, y.floor() as i64, x - x.floor(), y - y.floor());
        let g = (grain(i, j) * (1.0 - u) + grain(i + 1, j) * u) * (1.0 - v) + (grain(i, j + 1) * (1.0 - u) + grain(i + 1, j + 1) * u) * v;
        (0.2 + 0.05 * (x / 40.0).sin() * (y / 25.0).cos() + 0.06 * g) as f32
    }

    const W: usize = 600;
    const H: usize = 130;

    fn image(at: impl Fn(f64, f64) -> (f64, f64)) -> Vec<f32> {
        (0..W * H).map(|i| at((i % W) as f64, (i / W) as f64)).map(|(x, y)| film(x, y)).collect()
    }

    #[test]
    fn a_piece_over_another() {
        let a = image(|x, y| (x, y));
        for want in [Lay::default(), Lay { dx: (1.3, 0.002), dy: (-2.4, -0.001) }, Lay { dx: (-2.0, -0.003), dy: (3.6, 0.0) }] {
            // What `a` has at p, `b` has at want.at(p).
            let b = image(|x, y| {
                let x0 = (x - want.dx.0) / (1.0 + want.dx.1);
                (x0, y - want.dy.0 - want.dy.1 * x0)
            });
            let got = lay(&a, &b, W, H, 500.0).unwrap();
            for x in [0.0, 300.0, 600.0] {
                let ((gx, gy), (wx, wy)) = (got.at(x, 0.0), want.at(x, 0.0));
                assert!((gx - wx).abs() < 0.2 && (gy - wy).abs() < 0.2, "{got:?} for {want:?}");
            }
        }
    }

    #[test]
    fn nothing_in_common() {
        let a = image(|x, y| (x, y));
        assert!(lay(&a, &image(|x, y| (x + 5000.0, y)), W, H, 500.0).is_none());
        assert!(lay(&a, &vec![0.5; W * H], W, H, 500.0).is_none() && lay(&vec![0.5; W * H], &a, W, H, 500.0).is_none());
        assert!(lay(&a, &a[1..], W, H, 500.0).is_none() && lay(&a[..W * 10], &a[..W * 10], W, 10, 500.0).is_none());
    }

    #[test]
    fn one_lay_then_another() {
        let (p, q) = (Lay { dx: (1.5, 0.01), dy: (-2.0, 0.02) }, Lay { dx: (-0.5, -0.03), dy: (4.0, 0.005) });
        let (x, y) = p.at(120.0, 40.0);
        let ((gx, gy), (wx, wy)) = (p.then(&q).at(120.0, 40.0), q.at(x, y));
        assert!((gx - wx).abs() < 1e-9 && (gy - wy).abs() < 1e-9);
        for t in [0.0, 0.3, 0.9] {
            assert!((weights(t).iter().sum::<f32>() - 1.0).abs() < 1e-6);
        }
        assert!(weights(0.0).iter().zip([0.0, 0.0, 1.0, 0.0, 0.0, 0.0]).all(|(a, b)| (a - b).abs() < 1e-6));
        // The middle of two alike, halfway.
        let k = weights(0.5);
        assert!((k[2] - k[3]).abs() < 1e-6 && k[2] > 0.6);
    }
}
