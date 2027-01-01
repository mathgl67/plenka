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

use crate::stop::{Stop, Stopped};
use rayon::prelude::*;
use crate::filter::box_mean;
use crate::quick::exp2;
use crate::simd::{self, versions, Level};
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

/// Highlights and shadows: how far a wholly light, a wholly dark area moves
/// at strength 1, in stops. Under the distance over which an area comes to
/// count, by enough that the lighter of two areas stays the lighter.
const LIGHTS_STOPS: f32 = 1.25;
const DARKS_STOPS: f32 = 2.0;
/// Stops over middle grey from which an area is wholly light (white is at
/// 2.5), and under it, wholly dark; at middle grey it is neither.
const LIGHTS_AT: f32 = 2.2;
const DARKS_AT: f32 = 4.0;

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

/// Vignette: the narrowest fall-off, as a share of the way from the center
/// to the corner.
const VIGNETTE_MIN_WIDTH: f32 = 0.05;
/// Vignette: the largest change in the corners, in stops ([`exp2`]'s range).
pub const VIGNETTE_MAX_STOPS: f32 = 3.0;

pub(crate) fn reduce(v: &[f32], w: usize, h: usize, f: usize) -> (Vec<f32>, usize, usize) {
    let (rw, rh) = (w.div_ceil(f), h.div_ceil(f));
    // Each reduced row on its own, its sums in the same order.
    let mut out = vec![0f32; rw * rh];
    out.par_chunks_mut(rw).enumerate().for_each(|(ry, row)| {
        let mut n = vec![0u32; rw];
        let mut sum = vec![0f32; rw];
        for y in ry * f..((ry + 1) * f).min(h) {
            for ((s, n), cell) in sum.iter_mut().zip(n.iter_mut()).zip(v[y * w..(y + 1) * w].chunks(f)) {
                for v in cell {
                    *s += v;
                }
                *n += cell.len() as u32;
            }
        }
        row.iter_mut().zip(sum.iter().zip(&n)).for_each(|(o, (s, &n))| *o = s / n.max(1) as f32);
    });
    (out, rw, rh)
}

/// Where a full-resolution coordinate falls in a reduced one (`n` long,
/// factor `f`): the two samples around it and the weight of the second.
pub(crate) fn place(i: usize, n: usize, f: usize) -> (usize, usize, f32) {
    let fi = ((i as f32 + 0.5) / f as f32 - 0.5).clamp(0.0, (n - 1) as f32);
    let i0 = fi as usize;
    (i0, (i0 + 1).min(n - 1), fi - i0 as f32)
}

/// Bilinear samples of reduced planes (`rw` x `rh`, factor `f`) at full
/// resolution: each column's place found once, each row's once.
struct Sampler {
    rw: usize,
    rh: usize,
    f: usize,
    xs: Vec<(usize, usize, f32)>,
}

impl Sampler {
    fn new(w: usize, rw: usize, rh: usize, f: usize) -> Self {
        Sampler { rw, rh, f, xs: (0..w).map(|x| place(x, rw, f)).collect() }
    }

    /// Row `y`'s place.
    fn row(&self, y: usize) -> (usize, usize, f32) {
        place(y, self.rh, self.f)
    }

    /// `v` at pixel `x` of the row placed at `(y0, y1, ty)`.
    #[inline]
    fn at(&self, v: &[f32], x: usize, (y0, y1, ty): (usize, usize, f32)) -> f32 {
        let (x0, x1, tx) = self.xs[x];
        let rw = self.rw;
        let top = v[y0 * rw + x0] * (1.0 - tx) + v[y0 * rw + x1] * tx;
        let bottom = v[y1 * rw + x0] * (1.0 - tx) + v[y1 * rw + x1] * tx;
        top * (1.0 - ty) + bottom * ty
    }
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

/// The level before local tone of a large area that comes out of it at `y`,
/// both in stops over middle gray, at `strength` 0..1.
pub fn before_local(y: f32, strength: f32) -> f32 {
    let s = strength.clamp(0.0, 1.0);
    let before = y / (1.0 - COMPRESSION * s);
    // Past its limit, the area is moved by it alone.
    if COMPRESSION * before.abs() <= MAX_STOPS { before } else { y + (MAX_STOPS * s).copysign(y) }
}

/// The gain for each pixel of a picture whose scene-linear luminance
/// (exposure applied, white about 1) is `lum`, `w` x `h`: large areas move
/// towards `key` by `strength` 0..1.
pub fn local_gain(lum: &[f32], w: usize, h: usize, key: f32, strength: f32) -> Vec<f32> {
    local_gain_until(lum, w, h, key, strength, Stop::NEVER).expect("never stopped")
}

/// [`local_gain`], given up once `stop` says so (between its steps).
pub fn local_gain_until(lum: &[f32], w: usize, h: usize, key: f32, strength: f32, stop: Stop) -> Result<Vec<f32>, Stopped> {
    let s = strength.clamp(0.0, 1.0);
    if s == 0.0 || w < 4 || h < 4 {
        return Ok(vec![1.0; lum.len()]);
    }
    let limit = MAX_STOPS * s;
    by_area(lum, w, h, key, |t| (-COMPRESSION * s * t).clamp(-limit, limit), stop)
}

/// The gain that prints the light areas of a picture (`lum` as for
/// [`local_gain`]) darker or lighter by `highlights`, and its dark ones by
/// `shadows` (-1..1 each; below 0, darker), as a sky is burned in and a dark
/// corner dodged: the other areas stay, and what lies side by side in an
/// area keeps its differences. Given up once `stop` says so. After an idea
/// of OptiScan's (`lights.py`, MIT).
pub fn lights_gain_until(lum: &[f32], w: usize, h: usize, key: f32, highlights: f32, shadows: f32, stop: Stop) -> Result<Vec<f32>, Stopped> {
    let (lights, darks) = (LIGHTS_STOPS * highlights.clamp(-1.0, 1.0), DARKS_STOPS * shadows.clamp(-1.0, 1.0));
    if (lights == 0.0 && darks == 0.0) || w < 4 || h < 4 {
        return Ok(vec![1.0; lum.len()]);
    }
    let share = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    by_area(lum, w, h, key, |t| lights * share(t / LIGHTS_AT) + darks * share(-t / DARKS_AT), stop)
}

/// The gain that changes each large area of a picture (`lum` as for
/// [`local_gain`]) by `stops` of its level, in stops over `key`.
fn by_area(lum: &[f32], w: usize, h: usize, key: f32, stops: impl Fn(f32) -> f32 + Sync, stop: Stop) -> Result<Vec<f32>, Stopped> {
    let log: Vec<f32> = lum.par_iter().map(|&l| l.max(1e-4).log2()).collect();
    let f = w.max(h).div_ceil(WORK_SIZE).max(1);
    let (small, rw, rh) = reduce(&log, w, h, f);
    let r = ((rw.max(rh) as f32 * RADIUS).round() as usize).max(1);
    let (a, b) = self_fit(&small, rw, rh, r, EPS);
    stop.check()?;
    let key = key.max(1e-4).log2();
    let at = Sampler::new(w, rw, rh, f);
    let mut gain = vec![0f32; w * h];
    gain.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let ry = at.row(y);
        for (x, g) in row.iter_mut().enumerate() {
            let base = at.at(&a, x, ry) * log[y * w + x] + at.at(&b, x, ry);
            *g = 2f32.powf(stops(base - key));
        }
    });
    Ok(gain)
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
    clarity_gain_until(lum, w, h, key, strength, Stop::NEVER).expect("never stopped")
}

/// [`clarity_gain`], given up once `stop` says so (between its steps).
pub fn clarity_gain_until(lum: &[f32], w: usize, h: usize, key: f32, strength: f32, stop: Stop) -> Result<Vec<f32>, Stopped> {
    let s = strength.clamp(0.0, 1.0);
    if s == 0.0 || w < 4 || h < 4 {
        return Ok(vec![1.0; lum.len()]);
    }
    let map = clarity_stops(lum, w, h, key, s, stop)?;
    let mut gain = vec![0f32; w * h];
    gain.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let ry = map.at.row(y);
        for (x, g) in row.iter_mut().enumerate() {
            *g = 2f32.powf(map.at.at(&map.stops, x, ry));
        }
    });
    Ok(gain)
}

/// What clarity does to a picture at strength 1, in stops, kept reduced:
/// a mask ([`crate::zone`]) takes a share of it at each pixel, or takes it
/// away (a share below 0: that texture smoothed).
pub struct ClarityMap {
    stops: Vec<f32>,
    at: Sampler,
}

impl ClarityMap {
    /// The change in stops of row `y`, `row` the picture's width.
    pub(crate) fn row(&self, y: usize, row: &mut [f32]) {
        let ry = self.at.row(y);
        for (x, s) in row.iter_mut().enumerate() {
            *s = self.at.at(&self.stops, x, ry);
        }
    }
}

/// The [`ClarityMap`] of a picture (`lum` as for [`clarity_gain`]); None
/// for one too small to have a texture. Given up once `stop` says so.
pub fn clarity_map_until(lum: &[f32], w: usize, h: usize, key: f32, stop: Stop) -> Result<Option<ClarityMap>, Stopped> {
    if w < 4 || h < 4 {
        return Ok(None);
    }
    clarity_stops(lum, w, h, key, 1.0, stop).map(Some)
}

/// The change in stops that clarity makes at strength `s`, on the reduced
/// picture.
fn clarity_stops(lum: &[f32], w: usize, h: usize, key: f32, s: f32, stop: Stop) -> Result<ClarityMap, Stopped> {
    let log: Vec<f32> = lum.par_iter().map(|&l| l.max(1e-4).log2()).collect();
    let f = w.max(h).div_ceil(WORK_SIZE).max(1);
    let (small, rw, rh) = reduce(&log, w, h, f);
    drop(log);
    let r = ((rw.max(rh) as f32 * CLARITY_RADIUS).round() as usize).max(1);
    let (a, b) = self_fit(&small, rw, rh, r, CLARITY_EPS);
    stop.check()?;
    // The detail starts at a few reduced pixels (a 3x3 box twice): grain is
    // left out even where the picture was not reduced.
    let fine = crate::filter::box_mean_vec(box_mean(&small, rw, rh, 1), rw, rh, 1);
    let key = key.max(1e-4).log2();
    let limit = CLARITY_MAX_STOPS * s;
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
    Ok(ClarityMap { stops, at: Sampler::new(w, rw, rh, f) })
}

/// What `--contrast` takes: from the softest paper to the hardest, on the
/// films whose densities span the least and the most ([`crate::print`]).
pub const CONTRAST: std::ops::RangeInclusive<f32> = -1.5..=4.0;

/// The slope of the tones, in log, that `contrast` gives.
pub fn slope(contrast: f32) -> f32 {
    1.0 + 0.5 * contrast.clamp(*CONTRAST.start(), *CONTRAST.end())
}

/// Global contrast and saturation (`--contrast`, `--saturation`,
/// `--vibrance`) on scene-linear planes (1 or 3, exposure applied, white
/// about 1):
/// - contrast ([`CONTRAST`]) scales the slope of the tones in log around `key`
///   (middle grey stays): 1 + contrast / 2, so 0.25 to 3. It acts on the
///   luminance, the same gain on every channel, so hues stay;
/// - saturation -1..1 scales the colors' chroma (1: twice, -1: gray);
/// - vibrance -1..1 does the same for muted colors only, fading out as a
///   color's chroma nears [`VIBRANCE_CHROMA`]: skin and foliage gain, an
///   already vivid color is left as it is.
///
/// The chroma is scaled in Oklab (Björn Ottosson's perceptual space), at
/// constant lightness and hue: in linear RGB a blue moved away from gray
/// turns purple. The luminance is then put back exactly.
pub fn contrast_saturation(planes: &mut [Vec<f32>], key: f32, contrast: f32, saturation: f32, vibrance: f32) {
    let (saturation, vibrance) = (saturation.clamp(-1.0, 1.0), vibrance.clamp(-1.0, 1.0));
    let color = planes.len() == 3 && (saturation != 0.0 || vibrance != 0.0);
    if planes.is_empty() || (contrast == 0.0 && !color) {
        return;
    }
    let slope = slope(contrast);
    let key = key.max(1e-4);
    let gain = |y: f32| if contrast != 0.0 && y > 1e-6 { (y / key).powf(slope - 1.0) } else { 1.0 };
    match planes {
        [r, g, b] => (r, g, b).into_par_iter().for_each(|(r, g, b)| {
            let k = gain(luminance([*r, *g, *b]));
            let mut v = [*r * k, *g * k, *b * k];
            if color {
                v = saturate(v, saturation, vibrance);
            }
            (*r, *g, *b) = (v[0], v[1], v[2]);
        }),
        [p] => p.par_iter_mut().for_each(|v| *v *= gain(*v)),
        _ => {}
    }
}

/// Oklab chroma at which vibrance no longer acts (a vivid color).
pub const VIBRANCE_CHROMA: f32 = 0.2;

#[inline(always)]
pub(crate) fn luminance(v: [f32; 3]) -> f32 {
    0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]
}

/// One linear sRGB pixel's chroma scaled in Oklab by `1 + saturation`, and
/// by `1 + vibrance` where it is muted; its luminance kept.
pub(crate) fn saturate(v: [f32; 3], saturation: f32, vibrance: f32) -> [f32; 3] {
    let y = luminance(v);
    if y <= 0.0 {
        return v;
    }
    let [l, a, b] = oklab(v);
    let c = (a * a + b * b).sqrt();
    let k = (1.0 + saturation) * (1.0 + vibrance * (1.0 - c / VIBRANCE_CHROMA).clamp(0.0, 1.0));
    let out = linear_srgb([l, a * k, b * k]);
    let y1 = luminance(out);
    if y1 <= 1e-9 { [y; 3] } else { out.map(|c| c * y / y1) }
}

/// Linear sRGB to Oklab (Björn Ottosson, 2020; public domain).
pub fn oklab(v: [f32; 3]) -> [f32; 3] {
    oklab_with(v, f32::cbrt)
}

/// [`oklab`] by this cube root (a loop's own, that is vectorized).
#[inline(always)]
pub(crate) fn oklab_with([r, g, b]: [f32; 3], cbrt: impl Fn(f32) -> f32) -> [f32; 3] {
    let l = cbrt(0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b);
    let m = cbrt(0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b);
    let s = cbrt(0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b);
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// Oklab to linear sRGB.
#[inline(always)]
pub fn linear_srgb([l, a, b]: [f32; 3]) -> [f32; 3] {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ]
}

versions! {
    /// The vignette's gain on a row: `x2` and `y2` the squared distances
    /// from the center (their sum 1 at the corner), the fall-off from
    /// `start` on, `k` one over its width. No branch: a pixel within
    /// `start` has a weight held at 0.
    fn vignette_gains(out: &mut [f32], x2: &[f32], y2: f32, start: f32, k: f32, stops: f32) {
        for (o, x2) in out.iter_mut().zip(x2) {
            let t = (((x2 + y2).sqrt() - start) * k).clamp(0.0, 1.0);
            *o = exp2(stops * (t * t * (3.0 - 2.0 * t)));
        }
    }
}

versions! {
    fn scale_row(row: &mut [f32], gains: &[f32]) {
        for (v, g) in row.iter_mut().zip(gains) {
            *v *= g;
        }
    }
}

/// Vignette (`--vignette`) on scene-linear planes (1 or 3, `w` x `h`): the
/// corners burnt in as under the enlarger, or held back. `stops` (negative:
/// darker, at most [`VIGNETTE_MAX_STOPS`]) is the exposure added in the
/// corners; from the center to `size` (0..1 of the way to the corner)
/// nothing changes, then it comes in smoothly, on ellipses of the picture's
/// proportions. The same gain on every channel, so hues stay; before the
/// shoulder, so a corner's bright sky gets its tones back, not a gray veil.
pub fn vignette(planes: &mut [Vec<f32>], w: usize, h: usize, stops: f32, size: f32) {
    vignette_at(simd::level(), planes, w, h, stops, size);
}

fn vignette_at(level: Level, planes: &mut [Vec<f32>], w: usize, h: usize, stops: f32, size: f32) {
    if stops == 0.0 || w == 0 || h == 0 {
        return;
    }
    let stops = stops.clamp(-VIGNETTE_MAX_STOPS, VIGNETTE_MAX_STOPS);
    let start = size.clamp(0.0, 1.0 - VIGNETTE_MIN_WIDTH);
    let k = 1.0 / (1.0 - start);
    // Half the squared distance of pixel `i`'s center from the middle of
    // `n`, in half sides.
    let half_square = |i: usize, n: usize| {
        let d = (2 * i as i64 + 1 - n as i64) as f32 / n as f32;
        0.5 * d * d
    };
    let x2: Vec<f32> = (0..w).map(|x| half_square(x, w)).collect();
    // The gains of a row, one buffer per thread.
    let row = || vec![0f32; w];
    match planes {
        [r, g, b] => (r.par_chunks_mut(w), g.par_chunks_mut(w), b.par_chunks_mut(w)).into_par_iter().enumerate().for_each_init(row, |gains, (y, (r, g, b))| {
            vignette_gains(level, gains, &x2, half_square(y, h), start, k, stops);
            scale_row(level, r, gains);
            scale_row(level, g, gains);
            scale_row(level, b, gains);
        }),
        [p] => p.par_chunks_mut(w).enumerate().for_each_init(row, |gains, (y, p)| {
            vignette_gains(level, gains, &x2, half_square(y, h), start, k, stops);
            scale_row(level, p, gains);
        }),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The vignette's gains on a `w` x `h` picture.
    fn vignette_of(w: usize, h: usize, stops: f32, size: f32) -> Vec<f32> {
        let mut p = [vec![1f32; w * h]];
        vignette(&mut p, w, h, stops, size);
        let [p] = p;
        p
    }

    #[test]
    fn a_vignette_spares_the_center_and_gives_the_corners_its_stops() {
        let (w, h) = (1203, 802);
        for stops in [-3.0f32, -1.0, 0.5, 3.0] {
            let g = vignette_of(w, h, stops, 0.4);
            let at = |x: usize, y: usize| g[y * w + x];
            // The center untouched, to the last bit, up to `size` of the
            // way to the corner.
            for f in [0.0, 0.2, 0.39] {
                assert_eq!(at(w / 2 + (w as f64 / 2.0 * f) as usize, h / 2 + (h as f64 / 2.0 * f) as usize), 1.0, "{f}");
            }
            assert!((at(0, 0).log2() - stops).abs() < 1e-4, "{} for {stops}", at(0, 0).log2());
            // From the center to the corner, always further.
            let way: Vec<f32> = (0..=h / 2).rev().map(|y| at(y * w / h, y).log2() * stops.signum()).collect();
            assert!(way.windows(2).all(|p| p[1] >= p[0] - 1e-6), "{stops}");
            // The same on each side.
            for (x, y) in [(0, 0), (17, 300), (400, 5), (601, 0)] {
                assert_eq!(at(x, y), at(w - 1 - x, y));
                assert_eq!(at(x, y), at(x, h - 1 - y));
            }
        }
        // A larger size leaves more alone.
        let (near, far) = (vignette_of(w, h, -1.0, 0.1), vignette_of(w, h, -1.0, 0.7));
        assert!(near.iter().zip(&far).all(|(n, f)| *n <= f + 1e-6));
        assert!(near.iter().sum::<f32>() < far.iter().sum::<f32>());
    }

    #[test]
    fn a_vignette_keeps_hues_and_is_off_at_0() {
        let (w, h) = (37, 23);
        let color: Vec<Vec<f32>> = [0.8f32, 0.4, 0.1].iter().map(|v| (0..w * h).map(|i| v * (1.0 + (i % 7) as f32)).collect()).collect();
        let mut off = color.clone();
        vignette(&mut off, w, h, 0.0, 0.4);
        assert_eq!(off, color);
        let mut on = color.clone();
        vignette(&mut on, w, h, -2.0, 0.2);
        // Every channel gets the gain a gray picture does.
        let gain = vignette_of(w, h, -2.0, 0.2);
        for (c, (on, was)) in on.iter().zip(&color).enumerate() {
            assert!(on.iter().zip(was).zip(&gain).all(|((on, was), g)| *on == was * g), "channel {c}");
        }
        assert!(on[0][0] < 0.3 * color[0][0]);
        // Neither one plane nor three: left alone.
        let mut two = color[..2].to_vec();
        vignette(&mut two, w, h, -2.0, 0.2);
        assert_eq!(two, color[..2]);
    }

    #[test]
    fn a_vignette_on_any_size_of_picture() {
        for (w, h) in [(0, 0), (1, 1), (1, 9), (9, 1), (2, 2), (15, 4), (17, 4), (33, 31)] {
            for size in [0.0, 0.5, 1.0] {
                for stops in [-3.0f32, 3.0, 100.0] {
                    let g = vignette_of(w, h, stops, size);
                    assert!(g.iter().all(|g| g.is_finite() && (0.1249..=8.001).contains(g)), "{w} x {h}, {stops}, {size}");
                }
            }
        }
        assert_eq!(vignette_of(1, 1, -3.0, 0.0), [1.0]);
        // A preview has the full size's gains: pixel `i` of the small one
        // is the middle of three of the large one.
        let (small, large) = (vignette_of(300, 200, -2.0, 0.3), vignette_of(900, 600, -2.0, 0.3));
        for (x, y) in [(0, 0), (20, 150), (150, 3), (299, 199)] {
            let (s, l) = (small[y * 300 + x], large[(3 * y + 1) * 900 + 3 * x + 1]);
            assert!((s / l - 1.0).abs() < 1e-5, "{x}, {y}: {s} {l}");
        }
    }

    #[test]
    fn a_vignette_is_the_same_at_every_level() {
        for w in [1, 7, 16, 67, 301] {
            let h = 41;
            let planes: Vec<Vec<f32>> = (0..3).map(|c| (0..w * h).map(|i| ((i * 37 + c * 11) % 101) as f32 * 0.013).collect()).collect();
            for n in [1, 3] {
                let run = |l: Level| {
                    let mut p = planes[..n].to_vec();
                    vignette_at(l, &mut p, w, h, -1.7, 0.35);
                    p
                };
                let want = run(Level::SCALAR);
                for l in simd::available() {
                    assert_eq!(run(l), want, "{l}, {w} wide, {n} planes");
                }
            }
        }
    }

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
        contrast_saturation(&mut p, 0.18, 1.0, 0.0, 0.0);
        // Middle grey stays; two stops above become three, two below too.
        assert!((p[1][0] - 0.18).abs() < 1e-6);
        assert!((p[1][1] / 0.18).log2() > 2.9 && (p[1][2] / 0.18).log2() < -2.9);
        // The color keeps its channel ratios (hue).
        assert!((p[0][3] / p[2][3] - 4.0).abs() < 1e-4);
        // Saturation: farther from luminance, same luminance; -1 is gray.
        let mut q = before.clone();
        contrast_saturation(&mut q, 0.18, 0.0, 0.5, 0.0);
        assert!((lum(&q, 3) - lum(&before, 3)).abs() < 1e-6);
        assert!(q[0][3] - q[2][3] > before[0][3] - before[2][3]);
        let mut g = before.clone();
        contrast_saturation(&mut g, 0.18, 0.0, -1.0, 0.0);
        assert!((g[0][3] - g[2][3]).abs() < 1e-6);
        // Off: untouched; gray pictures ignore saturation.
        let mut o = before.clone();
        contrast_saturation(&mut o, 0.18, 0.0, 0.0, 0.0);
        assert_eq!(o, before);
        let mut gray = vec![vec![0.3f32, 0.6]];
        contrast_saturation(&mut gray, 0.18, 0.0, 1.0, 1.0);
        assert_eq!(gray, vec![vec![0.3f32, 0.6]]);
    }

    /// Hue angle in Oklab, degrees.
    fn hue(v: [f32; 3]) -> f32 {
        let [_, a, b] = oklab(v);
        b.atan2(a).to_degrees()
    }

    #[test]
    fn saturation_keeps_the_hue_and_vibrance_spares_vivid_colors() {
        // Oklab round trip.
        let blue = [0.05f32, 0.08, 0.4];
        let back = linear_srgb(oklab(blue));
        assert!(back.iter().zip(blue).all(|(a, b)| (a - b).abs() < 1e-4), "{back:?}");
        // A blue saturated keeps its hue in Oklab (in linear RGB away from
        // gray it turns purple), and its luminance.
        let more = saturate(blue, 0.8, 0.0);
        assert!((hue(more) - hue(blue)).abs() < 1.0, "{} {}", hue(more), hue(blue));
        assert!((luminance(more) - luminance(blue)).abs() < 1e-5);
        let c = |v: [f32; 3]| {
            let [_, a, b] = oklab(v);
            (a * a + b * b).sqrt()
        };
        assert!(c(more) > 1.3 * c(blue));
        // Vibrance: a muted color gains, a vivid one hardly moves.
        let (muted, vivid) = ([0.2f32, 0.18, 0.15], [0.5f32, 0.01, 0.0]);
        let gain = |v: [f32; 3]| c(saturate(v, 0.0, 1.0)) / c(v);
        assert!(gain(muted) > 1.8 && gain(vivid) < 1.05, "{} {}", gain(muted), gain(vivid));
        // Gray stays gray.
        let g = saturate([0.3; 3], 1.0, 1.0);
        assert!(g.iter().all(|v| (v - 0.3).abs() < 1e-5), "{g:?}");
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

    /// A light area moves by the highlights alone, a dark one by the shadows
    /// alone; middle grey and the order of the tones stay.
    #[test]
    fn highlights_and_shadows_move_their_own_areas() {
        let (w, h) = (600, 200);
        let (dark, grey, light) = (0.01f32, 0.18f32, 0.9f32);
        // Three wide areas, each with a fine texture.
        let lum: Vec<f32> = (0..w * h).map(|i| [dark, grey, light][(i % w) / 200] * if (i % w + i / w) % 2 == 0 { 1.05 } else { 0.95 }).collect();
        let at = |highlights: f32, shadows: f32| {
            let g = lights_gain_until(&lum, w, h, 0.18, highlights, shadows, Stop::NEVER).unwrap();
            let row = 100 * w;
            // The texture of the light area is kept.
            assert!((g[row + 500] / g[row + 501] - 1.0).abs() < 0.01);
            [100, 300, 500].map(|x| g[row + x].log2())
        };
        let close = |a: f32, b: f32| (a - b).abs() < 0.05;
        let [d, m, l] = at(-1.0, 0.0);
        assert!(close(d, 0.0) && close(m, 0.0) && l < -1.1, "{d} {m} {l}");
        let [d, m, l] = at(0.0, 1.0);
        assert!(d > 1.8 && close(m, 0.0) && close(l, 0.0), "{d} {m} {l}");
        let [d, _, l] = at(0.5, -0.5);
        assert!(d < -0.9 && l > 0.5, "{d} {l}");
        assert!(at(0.0, 0.0) == [0.0; 3]);
        // From black to white, lighter stays lighter.
        let steps: Vec<f32> = (0..40).map(|k| 2f32.powf(k as f32 / 5.0 - 7.5)).collect();
        for (highlights, shadows) in [(-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (1.0, 1.0)] {
            let out: Vec<f32> = steps.iter().map(|&l| l * lights_gain_until(&vec![l; 64], 8, 8, 0.18, highlights, shadows, Stop::NEVER).unwrap()[0]).collect();
            assert!(out.windows(2).all(|p| p[1] > p[0]), "{highlights} {shadows}: {out:?}");
        }
    }

    #[test]
    fn a_picture_at_grey_is_left_alone() {
        let lum = vec![0.18f32; 64 * 48];
        assert!(local_gain(&lum, 64, 48, 0.18, 1.0).iter().all(|&g| (g - 1.0).abs() < 1e-3));
    }
}
