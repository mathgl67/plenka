// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Dust and speck removal without an infrared pass: silver B&W film, and
//! color scans that have none ([`color_specks`]).
//!
//! Works on a positive where dust is brighter than its surroundings (dust
//! on a negative blocks light):
//!
//! 1. **Top-hat**: `t = img - opening(img)` with a square of side larger
//!    than the biggest speck keeps only small bright features; large bright
//!    areas and edges are left at zero.
//! 2. **Adaptive threshold**: a pixel is a seed when `t` exceeds `strength`
//!    times the local mean of `t` (plus `min_contrast`), and grows the speck
//!    while above `grow` times it. In smooth areas (sky) the local mean is
//!    just grain; in texture (grass) it is high, so detection backs off.
//! 3. **Shape**: connected specks whose bounding box fits in `max_size_mm`
//!    are kept as candidates; longer ones (hairs, scratches, and some image
//!    detail) are counted and left alone.
//! 4. **Surroundings**: dust lands anywhere, so it usually sits on a smooth
//!    background; image highlights (glints, a hand, a collar) sit on edges.
//!    A candidate is removed only if its contrast over the ring around it is
//!    at least `uniformity` times the ring's standard deviation.
//! 5. **Fill**: the dilated mask is filled with the mean of the clean pixels
//!    around it (normalized box filter), and the grain of a clean pixel
//!    mirrored across its edge put back ([`crate::ice::fill_with_grain`]).

use crate::filter::{box_mean_vec, dilate_mask, minmax2d};
use crate::frames::Gray;
use rayon::prelude::*;

#[derive(Debug, Clone)]
pub struct DustParams {
    /// Largest speck removed (bounding box side), in mm.
    pub max_size_mm: f64,
    /// Seed threshold, in multiples of the local mean top-hat.
    pub strength: f32,
    /// Growth threshold, in multiples of the local mean top-hat.
    pub grow: f32,
    /// Minimum seed contrast, in output units (0..1).
    pub min_contrast: f32,
    /// Mask dilation before filling, in pixels.
    pub dilate: usize,
    /// Required contrast over the surrounding ring, in ring standard
    /// deviations. 0 disables the test.
    pub uniformity: f32,
    /// Color: how far apart the channels of a speck's core may be (0..1).
    pub neutral: f32,
    /// Color: the share of the way from its surroundings to white (black
    /// on a slide) a speck's core goes in each channel.
    pub stands: f32,
}

impl Default for DustParams {
    fn default() -> Self {
        DustParams { max_size_mm: 0.5, strength: 6.0, grow: 3.0, min_contrast: 0.04, dilate: 2, uniformity: 12.0, neutral: 0.25, stands: 0.1 }
    }
}

/// The largest speck removed in color, mm: larger ones are too often the
/// picture's own highlights (measured against infrared passes).
pub const COLOR_MAX_MM: f64 = 0.15;

impl DustParams {
    /// These settings for [`color_specks`]: three channels that agree allow
    /// half the threshold; small specks only.
    pub fn for_color(self) -> Self {
        DustParams { strength: self.strength / 2.0, grow: self.grow / 2.0, max_size_mm: self.max_size_mm.min(COLOR_MAX_MM), ..self }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DustReport {
    /// Specks removed.
    pub removed: usize,
    /// Pixels filled (after dilation).
    pub pixels: usize,
    /// Candidates left alone because they are larger than `max_size_mm`.
    pub skipped_large: usize,
    /// Candidates left alone because their surroundings are not smooth.
    pub skipped_textured: usize,
    /// 255 where filled, same layout as the image.
    pub mask: Vec<u8>,
}

/// Mean and standard deviation of the ring of 6 px around a speck's
/// bounding box, ignoring other candidates; None with too few pixels.
fn ring(img: &Gray, state: &[u8], around: (usize, usize, usize, usize)) -> Option<(f64, f64)> {
    ring_of(|i| img.data[i], (img.width, img.height), state, around)
}

fn ring_of(at: impl Fn(usize) -> f32, (w, h): (usize, usize), state: &[u8], (x0, x1, y0, y1): (usize, usize, usize, usize)) -> Option<(f64, f64)> {
    const RING: usize = 6;
    let (mut n, mut sum, mut sum2) = (0usize, 0f64, 0f64);
    for y in y0.saturating_sub(RING)..(y1 + RING + 1).min(h) {
        for x in x0.saturating_sub(RING)..(x1 + RING + 1).min(w) {
            let i = y * w + x;
            if state[i] == 0 {
                let v = at(i) as f64;
                (n, sum, sum2) = (n + 1, sum + v, sum2 + v * v);
            }
        }
    }
    if n < 8 {
        return None;
    }
    let mean = sum / n as f64;
    let sd = (sum2 / n as f64 - mean * mean).max(0.0).sqrt();
    Some((mean, sd))
}

/// Is the speck's peak at least `k` standard deviations of its ring above
/// it?
fn smooth_surroundings(img: &Gray, state: &[u8], comp: &[usize], around: (usize, usize, usize, usize), k: f32) -> bool {
    let Some((mean, sd)) = ring(img, state, around) else { return false };
    let peak = comp.iter().map(|&i| img.data[i]).fold(f32::MIN, f32::max) as f64;
    peak - mean >= k as f64 * sd
}

pub fn remove_dust(img: &mut Gray, p: &DustParams) -> DustReport {
    let hat = tophat(&img.data, img.width, img.height, reach(p, img.dpi));
    let report = specks(img, hat, p, &|_, _, _| true);
    if report.removed > 0 {
        crate::ice::fill_with_grain(&mut img.data, img.width, img.height, &report.mask);
    }
    report
}

/// The specks of a color positive (encoded R, G, B, `w` x `h`) that has no
/// infrared pass. Dust blocks the light of the three layers alike, while
/// their grains differ and a highlight is seldom white: a speck must stand
/// out in the three channels at the same place (the least of their
/// top-hats), nearly as white in each. `dark`: a slide's, dark specks
/// instead of light ones. Nothing is filled:
/// [`crate::ice::fill_with_grain`] with the mask, on each plane.
pub fn color_specks(planes: [&[f32]; 3], w: usize, h: usize, dpi: f64, p: &DustParams, dark: bool) -> DustReport {
    let light = |v: f32| if dark { 1.0 - v } else { v };
    let mut least: Vec<f32> = Vec::new();
    for c in planes {
        let t = tophat(&c.par_iter().map(|&v| light(v)).collect::<Vec<_>>(), w, h, reach(p, dpi));
        if least.is_empty() {
            least = t;
        } else {
            least.par_iter_mut().zip(&t).for_each(|(l, t)| *l = l.min(*t));
        }
    }
    let [r, g, b] = planes;
    let data: Vec<f32> = (r, g, b).into_par_iter().map(|(&r, &g, &b)| (light(r) + light(g) + light(b)) / 3.0).collect();
    let mean = Gray { width: w, height: h, dpi, data };
    let peaks = least.clone();
    specks(&mean, least, p, &|comp, around, state| {
        // The speck's core in each channel, and what is around it.
        let peak = comp.iter().map(|&i| peaks[i]).fold(0.0, f32::max);
        let core: Vec<usize> = comp.iter().copied().filter(|&i| peaks[i] >= peak / 2.0).collect();
        let (mut top, mut low, mut stands) = (f32::MIN, f32::MAX, f32::MAX);
        for c in planes {
            let v = core.iter().map(|&i| light(c[i])).sum::<f32>() / core.len().max(1) as f32;
            let m = ring_of(|i| light(c[i]), (w, h), state, around).map_or(1.0, |(m, _)| m as f32);
            (top, low, stands) = (top.max(v), low.min(v), stands.min((v - m) / (1.0 - m).max(0.02)));
        }
        top - low <= p.neutral && stands >= p.stands && !goes_on(&mean, comp, state, around, largest(p, dpi) * 3 / 2)
    })
}

/// Is the speck a piece of a thin bright line (a wire, a spoke), or one of
/// a pattern (lit windows, gravel)? Then some pixels within `beside` of its
/// box are half as light as it is, over what is around.
fn goes_on(img: &Gray, comp: &[usize], state: &[u8], around: (usize, usize, usize, usize), beside: usize) -> bool {
    let (x0, x1, y0, y1) = around;
    let Some((base, _)) = ring(img, state, around) else { return true };
    let peak = comp.iter().map(|&i| img.data[i]).fold(f32::MIN, f32::max);
    let half = (peak + base as f32) / 2.0;
    let mut n = 0;
    for y in y0.saturating_sub(beside)..(y1 + beside + 1).min(img.height) {
        for x in x0.saturating_sub(beside)..(x1 + beside + 1).min(img.width) {
            let out = x + 1 < x0 || x > x1 + 1 || y + 1 < y0 || y > y1 + 1;
            n += (out && img.data[y * img.width + x] >= half) as usize;
        }
    }
    n >= 3
}

/// A candidate, the box it holds, the candidates' states: kept or not.
type Keep<'a> = &'a (dyn Fn(&[usize], (usize, usize, usize, usize), &[u8]) -> bool + Sync);

/// The largest speck, pixels.
fn largest(p: &DustParams, dpi: f64) -> usize {
    ((p.max_size_mm / 25.4 * dpi).round() as usize).max(2)
}

/// The radius of the openings: a little over the largest speck's.
fn reach(p: &DustParams, dpi: f64) -> usize {
    largest(p, dpi) / 2 + 1
}

/// What of `data` is lighter than its opening of radius `r`: the small
/// light features.
fn tophat(data: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let opened = minmax2d(minmax2d(data.to_vec(), w, h, r, false), w, h, r, true);
    data.par_iter().zip(&opened).map(|(a, b)| (a - b).max(0.0)).collect()
}

/// The first pixel of state 2 from `from` on.
fn next_seed(state: &[u8], from: usize) -> Option<usize> {
    // `contains` looks at many bytes at once.
    let at = state[from..].chunks(512).position(|c| c.contains(&2))? * 512 + from;
    state[at..].iter().position(|&s| s == 2).map(|k| at + k)
}

/// The specks found on `img` by its top-hat, those `keep` refuses left out
/// (counted with those on texture), and the mask to fill.
fn specks(img: &Gray, tophat: Vec<f32>, p: &DustParams, keep: Keep) -> DustReport {
    let (w, h) = (img.width, img.height);
    let (max_px, r) = (largest(p, img.dpi), reach(p, img.dpi));
    let local = box_mean_vec(tophat.clone(), w, h, 4 * r);

    // States: 0 none, 1 grow candidate, 2 seed, 3 visited.
    let mut state: Vec<u8> = tophat
        .par_iter()
        .zip(&local)
        .map(|(&t, &m)| {
            if t > p.strength * m + p.min_contrast {
                2
            } else if t > p.grow * m + p.min_contrast * 0.5 {
                1
            } else {
                0
            }
        })
        .collect();
    drop(local);
    drop(tophat);

    let mut report = DustReport { mask: vec![0u8; w * h], ..Default::default() };
    let mut stack = Vec::new();
    // The candidates of a speck's size, one after another in `pixels`: the
    // end of each, and the box it holds.
    let mut pixels = Vec::new();
    let mut found = Vec::new();
    let mut from = 0;
    // The next seed: few pixels are.
    while let Some(start) = next_seed(&state, from) {
        from = start + 1;
        state[start] = 3;
        stack.push(start);
        let first = pixels.len();
        let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0, usize::MAX, 0);
        while let Some(i) = stack.pop() {
            // Far too big, it will be skipped: followed to its end all the
            // same, so that no piece of it starts another speck.
            if pixels.len() - first <= max_px * max_px * 4 {
                pixels.push(i);
            }
            let (x, y) = (i % w, i / w);
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
            for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
                if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                    continue;
                }
                let j = ny as usize * w + nx as usize;
                if state[j] == 1 || state[j] == 2 {
                    state[j] = 3;
                    stack.push(j);
                }
            }
        }
        if x1 - x0 >= max_px || y1 - y0 >= max_px {
            report.skipped_large += 1;
            pixels.truncate(first);
        } else {
            found.push((first..pixels.len(), (x0, x1, y0, y1)));
        }
    }
    // Each judged by the pixels that are no candidate (state 0) around it:
    // in any order, so in parallel.
    let kept: Vec<bool> = found
        .par_iter()
        .map(|(range, around)| {
            let comp = &pixels[range.clone()];
            (p.uniformity <= 0.0 || smooth_surroundings(img, &state, comp, *around, p.uniformity)) && keep(comp, *around, &state)
        })
        .collect();
    for ((range, _), kept) in found.into_iter().zip(kept) {
        if kept {
            report.removed += 1;
            pixels[range].iter().for_each(|&i| report.mask[i] = 255);
        } else {
            report.skipped_textured += 1;
        }
    }
    drop(state);

    if report.removed == 0 {
        return report;
    }
    // Dilate the mask.
    if p.dilate > 0 {
        report.mask = dilate_mask(&report.mask, w, h, p.dilate);
    }
    report.pixels = report.mask.par_iter().filter(|&&v| v != 0).count();
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(i: usize) -> f32 {
        // Deterministic pseudo-grain in [-0.02, 0.02].
        let x = (i as u64).wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((x >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.04
    }

    /// 2400 dpi, 400 x 300: grainy sky 0.5, a large bright square (an image
    /// highlight), a dark/bright edge, and three white specks.
    fn scene() -> Gray {
        let (w, h) = (400, 300);
        let mut data = vec![0.0; w * h];
        for y in 0..h {
            for x in 0..w {
                let base = if x >= 300 { 0.8 } else { 0.5 };
                let hi = if (50..150).contains(&x) && (150..250).contains(&y) { 0.9 } else { base };
                data[y * w + x] = hi + noise(y * w + x);
            }
        }
        for &(cx, cy, rad) in &[(100usize, 50usize, 3usize), (200, 80, 8), (250, 200, 1)] {
            for y in cy - rad..=cy + rad {
                for x in cx - rad..=cx + rad {
                    if (x as isize - cx as isize).pow(2) + (y as isize - cy as isize).pow(2) <= (rad * rad) as isize {
                        data[y * w + x] = 1.0;
                    }
                }
            }
        }
        Gray { width: w, height: h, dpi: 2400.0, data }
    }

    #[test]
    fn removes_specks_keeps_structure() {
        let mut img = scene();
        let orig = img.clone();
        let rep = remove_dust(&mut img, &DustParams::default());
        assert_eq!(rep.removed, 3, "{rep:?}");
        for &(x, y) in &[(100, 50), (200, 80), (250, 200)] {
            assert!((img.at(x, y) - 0.5).abs() < 0.05, "speck at {x},{y}: {}", img.at(x, y));
        }
        // The large highlight and the edge are untouched.
        for &(x, y) in &[(100, 200), (60, 160), (300, 100), (299, 100)] {
            assert_eq!(img.at(x, y), orig.at(x, y), "{x},{y}");
        }
        // Nothing but the specks changed much.
        let changed = img.data.iter().zip(&orig.data).filter(|(a, b)| (*a - *b).abs() > 0.1).count();
        assert!(changed < 300, "{changed}");
    }

    #[test]
    fn a_removed_speck_has_grain() {
        // The largest speck (radius 8, dilated): its fill is as grainy as
        // the sky around it, not a smooth blot.
        let mut img = scene();
        let rep = remove_dust(&mut img, &DustParams::default());
        let sd = |v: Vec<f32>| {
            let m = v.iter().sum::<f32>() / v.len() as f32;
            (v.iter().map(|x| (x - m) * (x - m)).sum::<f32>() / v.len() as f32).sqrt()
        };
        let w = img.width;
        let filled: Vec<f32> = (0..w * img.height).filter(|&i| rep.mask[i] != 0 && (i % w).abs_diff(200) < 12 && (i / w).abs_diff(80) < 12).map(|i| img.data[i]).collect();
        let sky: Vec<f32> = (60..100).flat_map(|y| (20..60).map(move |x| y * w + x)).map(|i| img.data[i]).collect();
        assert!(filled.len() > 200);
        let (f, s) = (sd(filled), sd(sky));
        assert!(f > 0.6 * s && f < 1.5 * s, "filled {f}, sky {s}");
    }

    #[test]
    fn highlight_on_an_edge_is_left_alone() {
        let mut img = scene();
        // A small glint right on the 0.5 / 0.8 boundary at x = 300.
        for y in 120..126 {
            for x in 296..302 {
                img.data[y * img.width + x] = 1.0;
            }
        }
        let rep = remove_dust(&mut img, &DustParams::default());
        assert_eq!(rep.removed, 3, "{rep:?}");
        assert_eq!(rep.skipped_textured, 1);
        assert_eq!(img.at(298, 122), 1.0);
    }

    #[test]
    fn long_hair_is_left_alone() {
        let mut img = scene();
        for x in 20..120 {
            img.data[20 * img.width + x] = 1.0;
        }
        let rep = remove_dust(&mut img, &DustParams::default());
        assert_eq!(rep.removed, 3);
        assert_eq!(rep.skipped_large, 1);
        assert_eq!(img.at(70, 20), 1.0);
    }

    /// A line far larger than the largest speck is one component, whatever
    /// its length: no piece of it is taken for a speck.
    #[test]
    fn a_long_sloping_line_is_left_whole() {
        let (w, h) = (2600, 400);
        let mut img = Gray { width: w, height: h, data: (0..w * h).map(|i| 0.4 + noise(i)).collect(), ..scene() };
        for x in 50..2550 {
            let y = 60 + x / 10;
            (y..y + 10).for_each(|y| img.data[y * w + x] = 1.0);
        }
        let before = img.data.clone();
        let rep = remove_dust(&mut img, &DustParams::default());
        assert_eq!((rep.removed, rep.skipped_large), (0, 1));
        assert!(img.data == before);
    }

    /// A color positive like [`scene`], its grain different in each channel.
    fn color_scene() -> [Vec<f32>; 3] {
        let (w, h) = (400, 300);
        std::array::from_fn(|c| (0..w * h).map(|i| if i % w >= 300 { 0.8 } else { 0.4 + 0.1 * c as f32 } + noise(i * 3 + c)).collect())
    }

    fn blot(planes: &mut [Vec<f32>; 3], (cx, cy): (usize, usize), rad: usize, color: [f32; 3]) {
        for (p, v) in planes.iter_mut().zip(color) {
            for y in cy - rad..=cy + rad {
                for x in cx - rad..=cx + rad {
                    p[y * 400 + x] = v;
                }
            }
        }
    }

    fn found(planes: &[Vec<f32>; 3], dark: bool) -> DustReport {
        color_specks([&planes[0], &planes[1], &planes[2]], 400, 300, 2400.0, &DustParams::default().for_color(), dark)
    }

    #[test]
    fn color_specks_are_white_small_and_alone() {
        let mut p = color_scene();
        assert_eq!(found(&p, false).removed, 0);
        blot(&mut p, (100, 50), 2, [0.95; 3]);
        // A colored highlight, a speck in one channel, a large one.
        blot(&mut p, (200, 60), 2, [0.95, 0.9, 0.55]);
        blot(&mut p, (60, 150), 2, [0.95, 0.5, 0.6]);
        blot(&mut p, (150, 150), 10, [0.95; 3]);
        // A pattern of lights, a wire.
        for k in 0..5 {
            blot(&mut p, (200 + 9 * k, 220), 2, [0.95; 3]);
        }
        for x in 20..120 {
            blot(&mut p, (x, 270), 0, [0.95; 3]);
        }
        let rep = found(&p, false);
        assert_eq!(rep.removed, 1, "{rep:?}", rep = (rep.removed, rep.skipped_large, rep.skipped_textured));
        assert!(rep.mask[50 * 400 + 100] != 0 && rep.mask[220 * 400 + 200] == 0 && rep.mask[150 * 400 + 150] == 0);
    }

    #[test]
    fn color_specks_are_dark_on_a_slide() {
        let mut p = color_scene();
        blot(&mut p, (100, 50), 2, [0.03; 3]);
        blot(&mut p, (200, 100), 2, [0.95; 3]);
        let rep = found(&p, true);
        assert_eq!(rep.removed, 1);
        assert!(rep.mask[50 * 400 + 100] != 0 && rep.mask[100 * 400 + 200] == 0);
    }
}
