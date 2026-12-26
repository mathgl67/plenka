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
//! Grain is not as strong at every level: on a positive it may peak in the
//! midtones, or in the shadows. Its standard deviation is measured per
//! level of the frame's luminance ([`grain_profile`]), and the luminance
//! is filtered through a transform that makes it the same everywhere
//! ([`Stabiliser`]: the generalized Anscombe transform's idea, as
//! darktable's profiled denoise and LightCraft's denoiser use it, with the
//! profile measured on the frame), so that one edge threshold fits every
//! level: fine detail in quiet shadows stays, grain in busy midtones goes.
//!
//! Radii are given on the film, in µm, so a setting looks the same at any
//! scan resolution.

use crate::stop::{Stop, Stopped};
use rayon::prelude::*;
use crate::filter::{box_mean, guided_until, Strength};
use crate::simd::{self, versions};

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
/// Luminance levels of the grain profile, over 0..1.
const LEVELS: usize = 16;
/// Fewest samples a level needs to be measured; others take their
/// neighbours'.
const LEVEL_SAMPLES: usize = 500;
/// A level's grain is taken as at least this share of the frame's: clipped
/// whites (or blacks) have none, and would be stretched without end.
const LEVEL_FLOOR: f32 = 0.25;
/// The least grain a level is taken to have (of the 0..1 range).
const MIN_SIGMA: f32 = 1e-5;
/// Steps of the stabilising transform's table over 0..1.
const TABLE: usize = 1024;

fn radius(um: f64, dpi: f64) -> usize {
    ((um / (25_400.0 / dpi.max(1.0))).round() as usize).max(1)
}

/// The grain's standard deviation on `y`: the median absolute difference
/// from the 3 x 3 mean, scaled to a standard deviation. Edges are few, so
/// the median sees the grain.
pub fn grain_level(y: &[f32], w: usize, h: usize) -> f32 {
    level_of(y, &box_mean(y, w, h, 1))
}

/// [`grain_level`] of `y`, whose 3 x 3 means are `m`.
fn level_of(y: &[f32], m: &[f32]) -> f32 {
    let step = (y.len() / 200_000).max(1);
    let mut d: Vec<f32> = y.iter().zip(m).step_by(step).map(|(a, b)| (a - b).abs()).collect();
    if d.is_empty() {
        return 0.0;
    }
    let mid = d.len() / 2;
    let (_, median, _) = d.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
    // |N(0, s)| has median 0.674 s; the 3 x 3 mean keeps 8/9 of the variance.
    *median / 0.674 / (8.0f32 / 9.0).sqrt()
}

/// The grain's standard deviation at each of [`LEVELS`] levels of `y`
/// (level `i` centred on `(i + 0.5) / LEVELS`), measured as
/// [`grain_level`] is, the pixels sorted by their 3 x 3 mean; smoothed
/// across the levels, at least [`LEVEL_FLOOR`] of the whole frame's.
pub fn grain_profile(y: &[f32], w: usize, h: usize) -> [f32; LEVELS] {
    // The 3 x 3 means once, for the whole frame's level and the levels'.
    let m = box_mean(y, w, h, 1);
    let whole = level_of(y, &m);
    let step = (y.len() / 1_000_000).max(1);
    let mut by_level: Vec<Vec<f32>> = vec![Vec::new(); LEVELS];
    for (a, b) in y.iter().zip(&m).step_by(step) {
        by_level[((b.clamp(0.0, 1.0) * LEVELS as f32) as usize).min(LEVELS - 1)].push((a - b).abs());
    }
    let measured: Vec<Option<f32>> = by_level
        .iter_mut()
        .map(|d| {
            (d.len() >= LEVEL_SAMPLES).then(|| {
                let mid = d.len() / 2;
                let (_, median, _) = d.select_nth_unstable_by(mid, |a, b| a.total_cmp(b));
                *median / 0.674 / (8.0f32 / 9.0).sqrt()
            })
        })
        .collect();
    // Unmeasured levels take the nearest measured one's (the lower first).
    let filled: Vec<f32> = (0..LEVELS)
        .map(|i| (0..LEVELS).flat_map(|k| [i.checked_sub(k), Some(i + k)]).flatten().filter(|&j| j < LEVELS).find_map(|j| measured[j]).unwrap_or(whole))
        .collect();
    let floor = LEVEL_FLOOR * whole;
    std::array::from_fn(|i| {
        let (a, b) = (filled[i.saturating_sub(1)], filled[(i + 1).min(LEVELS - 1)]);
        (0.25 * a + 0.5 * filled[i] + 0.25 * b).max(floor).max(MIN_SIGMA)
    })
}

/// The transform `f(y) = ∫ dy / σ(y)` of a grain profile `σ`: the grain is
/// about 1 standard deviation everywhere in `f`. Tabulated over 0..1 (σ
/// interpolated between the levels' centres), linear past the ends.
pub struct Stabiliser {
    /// `f` at `k / TABLE`, rising.
    f: Vec<f32>,
}

impl Stabiliser {
    pub fn new(profile: &[f32; LEVELS]) -> Self {
        let sigma = |y: f32| {
            let x = (y * LEVELS as f32 - 0.5).clamp(0.0, (LEVELS - 1) as f32);
            let i = (x as usize).min(LEVELS - 2);
            profile[i] + (x - i as f32) * (profile[i + 1] - profile[i])
        };
        let dy = 1.0 / TABLE as f32;
        let mut f = Vec::with_capacity(TABLE + 1);
        let mut acc = 0.0f64;
        f.push(0.0);
        for k in 0..TABLE {
            acc += (dy / sigma((k as f32 + 0.5) * dy)) as f64;
            f.push(acc as f32);
        }
        Stabiliser { f }
    }

    pub fn forward(&self, y: f32) -> f32 {
        let x = y * TABLE as f32;
        let i = (x.floor().max(0.0) as usize).min(TABLE - 1);
        self.f[i] + (x - i as f32) * (self.f[i + 1] - self.f[i])
    }

    pub fn inverse(&self, v: f32) -> f32 {
        let i = self.f[1..TABLE].partition_point(|&f| f <= v);
        let (a, b) = (self.f[i], self.f[i + 1]);
        (i as f32 + (v - a) / (b - a)) / TABLE as f32
    }
}

/// Reduce grain on encoded positive planes (1 or 3, 0..1, `w` x `h`)
/// scanned at `dpi`: `grain` 0..1 softens the luminance grain, `color`
/// 0..1 removes color noise (color scans only).
pub fn reduce(planes: &mut [Vec<f32>], w: usize, h: usize, dpi: f64, grain: f32, color: f32) {
    reduce_until(planes, w, h, dpi, grain, color, Stop::NEVER).expect("never stopped");
}

/// [`reduce`], given up once `stop` says so (between its filters), the
/// planes then half done.
pub fn reduce_until(planes: &mut [Vec<f32>], w: usize, h: usize, dpi: f64, grain: f32, color: f32, stop: Stop) -> Result<(), Stopped> {
    if !acts(planes.len(), w, h, grain, color) {
        return Ok(());
    }
    let profile = profile_of(planes, w, h, grain);
    stop.check()?;
    reduce_with(planes, w, h, dpi, Strength::Even(grain), color, &profile, stop)
}

/// The grain of a whole frame, measured for its reduction ([`reduce_with`]).
pub type Profile = [f32; LEVELS];

/// Whether [`reduce`] changes a frame of `channels` planes, `w` x `h`.
pub fn acts(channels: usize, w: usize, h: usize, grain: f32, color: f32) -> bool {
    let (grain, color) = (grain.clamp(0.0, 1.0), color.clamp(0.0, 1.0));
    channels > 0 && w >= 8 && h >= 8 && (grain > 0.0 || (color > 0.0 && channels == 3))
}

/// The luminance of encoded planes (gray: the plane itself, not copied).
fn luminance(planes: &[Vec<f32>]) -> std::borrow::Cow<'_, [f32]> {
    match planes {
        [r, g, b] => (r, g, b).into_par_iter().map(|(r, g, b)| WEIGHTS[0] * r + WEIGHTS[1] * g + WEIGHTS[2] * b).collect::<Vec<f32>>().into(),
        _ => planes[0].as_slice().into(),
    }
}

/// The grain profile of a whole frame's encoded planes, for `grain`.
pub fn profile_of(planes: &[Vec<f32>], w: usize, h: usize, grain: f32) -> Profile {
    if grain.clamp(0.0, 1.0) > 0.0 { grain_profile(&luminance(planes), w, h) } else { [0.0; LEVELS] }
}

/// How far, in pixels, a value of [`reduce_with`] reads around it: a part
/// of a frame with as many more pixels around is reduced as the frame is.
pub fn reach(channels: usize, dpi: f64, grain: f32, color: f32) -> usize {
    let g = if grain.clamp(0.0, 1.0) > 0.0 { radius(GRAIN_RADIUS_UM, dpi) } else { 0 };
    let c = if color.clamp(0.0, 1.0) > 0.0 && channels == 3 { radius(COLOR_RADIUS_UM, dpi) } else { 0 };
    // The guided filter's two box means.
    2 * g.max(c)
}

versions! {
    /// `v` brought towards `s` by `k`.
    fn towards(v: &mut [f32], s: &[f32], k: f32) {
        v.iter_mut().zip(s).for_each(|(v, s)| *v += k * (s - *v));
    }
}

versions! {
    /// A row of R, G, B from its luminance `y` and the color differences.
    fn rebuilt(r: &mut [f32], g: &mut [f32], b: &mut [f32], y: &[f32], cr: &[f32], cb: &[f32]) {
        let n = r.len();
        let (g, b, y, cr, cb) = (&mut g[..n], &mut b[..n], &y[..n], &cr[..n], &cb[..n]);
        for i in 0..n {
            let (red, blue) = (y[i] + cr[i], y[i] + cb[i]);
            let green = (y[i] - WEIGHTS[0] * red - WEIGHTS[2] * blue) / WEIGHTS[1];
            r[i] = red.clamp(0.0, 1.0);
            g[i] = green.clamp(0.0, 1.0);
            b[i] = blue.clamp(0.0, 1.0);
        }
    }
}

/// [`reduce_until`] of a frame, or of a part of it, with the whole frame's
/// grain `profile` ([`profile_of`], for the strongest `grain` of its pixels);
/// [`acts`] said yes for the whole frame.
#[allow(clippy::too_many_arguments)]
pub fn reduce_with(planes: &mut [Vec<f32>], w: usize, h: usize, dpi: f64, grain: Strength, color: f32, profile: &Profile, stop: Stop) -> Result<(), Stopped> {
    let color = color.clamp(0.0, 1.0);
    let level = simd::level();
    // The luminance `y`'s grain softened, in place. A frame without grain
    // (flat, synthetic) has nothing to soften.
    let soften = |y: &mut [f32]| -> Result<(), Stopped> {
        if profile.iter().any(|&s| s > 2.0 * MIN_SIGMA) {
            let st = Stabiliser::new(profile);
            let f: Vec<f32> = y.par_iter().map(|&v| st.forward(v)).collect();
            let smooth = guided_until(&f, &f, w, h, radius(GRAIN_RADIUS_UM, dpi), GRAIN_EDGE * GRAIN_EDGE, stop)?;
            y.par_iter_mut().zip(&smooth).enumerate().for_each(|(i, (v, s))| *v += grain.at(i).clamp(0.0, 1.0) * (st.inverse(*s) - *v));
        }
        Ok(())
    };
    if planes.len() != 3 {
        // Gray: the plane is the luminance, softened in place.
        soften(&mut planes[0])?;
        planes[0].par_iter_mut().for_each(|v| *v = v.clamp(0.0, 1.0));
        return Ok(());
    }
    let y0 = luminance(planes).into_owned();
    let mut y = y0.par_iter().copied().collect::<Vec<f32>>();
    soften(&mut y)?;
    stop.check()?;
    // Color differences, filtered or not, rebuilt around the new luminance.
    let difference = |c: usize| -> Vec<f32> { planes[c].par_iter().zip(&y0).map(|(v, y)| v - y).collect() };
    let (mut cr, mut cb) = (difference(0), difference(2));
    if color > 0.0 {
        let r = radius(COLOR_RADIUS_UM, dpi);
        let smooth = |c: &mut Vec<f32>| -> Result<(), Stopped> {
            let s = guided_until(&y0, c, w, h, r, COLOR_EPS, stop)?;
            c.par_chunks_mut(w).zip(s.par_chunks(w)).for_each(|(v, s)| towards(level, v, s, color));
            Ok(())
        };
        let (a, b) = rayon::join(|| smooth(&mut cr), || smooth(&mut cb));
        a?;
        b?;
    }
    let [pr, pg, pb] = planes else { unreachable!("three planes") };
    let out = (pr.par_chunks_mut(w), pg.par_chunks_mut(w), pb.par_chunks_mut(w));
    (out, (y.par_chunks(w), cr.par_chunks(w), cb.par_chunks(w))).into_par_iter().for_each(|((r, g, b), (y, cr, cb))| rebuilt(level, r, g, b, y, cr, cb));
    Ok(())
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

    /// Near-Gaussian noise of sd 1: a sum of three uniform draws.
    fn gauss(i: usize, seed: usize) -> f32 {
        noise(i, seed) + noise(i, seed + 11) + noise(i, seed + 23)
    }

    #[test]
    fn grain_is_measured_per_level() {
        // A ramp 0.05..0.95 whose grain grows with the level: sd 0.005 +
        // 0.03 y.
        let (w, h) = (400, 300);
        let y: Vec<f32> = (0..w * h)
            .map(|i| {
                let v = 0.05 + 0.9 * (i % w) as f32 / (w - 1) as f32;
                v + (0.005 + 0.03 * v) * gauss(i, 1)
            })
            .collect();
        let p = grain_profile(&y, w, h);
        for (i, s) in p.iter().enumerate().take(LEVELS - 1).skip(1) {
            let v = (i as f32 + 0.5) / LEVELS as f32;
            let want = 0.005 + 0.03 * v;
            assert!((s / want - 1.0).abs() < 0.2, "level {i}: {s} vs {want}");
        }
        // The transform makes it one: back and forth gives the level back.
        let st = Stabiliser::new(&p);
        for v in [-0.1f32, 0.0, 0.03, 0.4, 0.77, 1.0, 1.2] {
            assert!((st.inverse(st.forward(v)) - v).abs() < 1e-4, "{v}");
        }
    }

    #[test]
    fn quiet_detail_stays_where_grain_is_loud() {
        // Dark half: faint stripes (0.03) under fine grain (0.004); bright
        // half: flat under coarse grain (0.03). One threshold for the frame
        // would either smear the stripes or leave the bright grain.
        let (w, h) = (240, 160);
        let clean = |i: usize| if i % w < w / 2 { 0.2 + if ((i % w) / 6).is_multiple_of(2) { 0.03 } else { 0.0 } } else { 0.7 };
        let grainy: Vec<f32> = (0..w * h).map(|i| clean(i) + if i % w < w / 2 { 0.004 } else { 0.03 } * gauss(i, 3)).collect();
        let mut p = vec![grainy.clone()];
        reduce(&mut p, w, h, 2540.0, 1.0, 0.0);
        let rows = 10..h - 10;
        // The stripes keep their contrast: mean of the bright stripes minus
        // the dark ones, away from their edges.
        let stripes = |v: &[f32]| {
            let (mut hi, mut lo, mut n) = (0.0, 0.0, 0.0);
            for y in rows.clone() {
                for x in (12..w / 2 - 12).filter(|x| x % 6 == 2 || x % 6 == 3) {
                    if (x / 6).is_multiple_of(2) { hi += v[y * w + x] } else { lo += v[y * w + x] }
                    n += 0.5;
                }
            }
            (hi - lo) / n
        };
        assert!(stripes(&p[0]) > 0.8 * stripes(&grainy), "{} {}", stripes(&p[0]), stripes(&grainy));
        // The bright grain is softened.
        let bright = |v: &[f32]| -> Vec<f32> { rows.clone().flat_map(|y| (w / 2 + 10..w - 10).map(move |x| y * w + x)).map(|k| v[k]).collect() };
        assert!(sd(&bright(&p[0])) < 0.6 * sd(&bright(&grainy)), "{} {}", sd(&bright(&p[0])), sd(&bright(&grainy)));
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
