//! Dust and speck removal without an infrared channel (silver B&W film).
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
//!    around it (normalized box filter).

use crate::frames::Gray;
use std::thread;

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
}

impl Default for DustParams {
    fn default() -> Self {
        DustParams { max_size_mm: 0.5, strength: 6.0, grow: 3.0, min_contrast: 0.04, dilate: 2, uniformity: 12.0 }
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

fn threads() -> usize {
    thread::available_parallelism().map(|n| n.get()).unwrap_or(4)
}

/// Apply `f(scratch, row)` to every row of `data`, in parallel; each
/// thread makes its scratch space once with `init`.
fn par_rows<S, I: Fn() -> S + Sync, F: Fn(&mut S, &mut [f32]) + Sync>(data: &mut [f32], width: usize, init: I, f: F) {
    if width == 0 {
        return;
    }
    let rows = data.len() / width;
    let per = rows.div_ceil(threads()).max(1);
    thread::scope(|s| {
        for chunk in data.chunks_mut(per * width) {
            let (f, init) = (&f, &init);
            s.spawn(move || {
                let mut scratch = init();
                for row in chunk.chunks_mut(width) {
                    f(&mut scratch, row);
                }
            });
        }
    });
}

fn transpose(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    const B: usize = 64;
    let mut dst = vec![0.0f32; w * h];
    for by in (0..h).step_by(B) {
        for bx in (0..w).step_by(B) {
            for y in by..(by + B).min(h) {
                for x in bx..(bx + B).min(w) {
                    dst[x * h + y] = src[y * w + x];
                }
            }
        }
    }
    dst
}

/// Running min or max of radius `r` along a line (van Herk / Gil-Werman),
/// edges padded with the neutral value.
fn minmax_line(line: &mut [f32], r: usize, max: bool, ext: &mut Vec<f32>, g: &mut Vec<f32>, hh: &mut Vec<f32>) {
    let n = line.len();
    let k = 2 * r + 1;
    let pad = if max { f32::NEG_INFINITY } else { f32::INFINITY };
    let op = |a: f32, b: f32| if max { a.max(b) } else { a.min(b) };
    let len = (n + 2 * r).div_ceil(k) * k;
    ext.clear();
    ext.resize(len, pad);
    ext[r..r + n].copy_from_slice(line);
    g.resize(len, 0.0);
    hh.resize(len, 0.0);
    for b in (0..len).step_by(k) {
        g[b] = ext[b];
        for i in b + 1..b + k {
            g[i] = op(g[i - 1], ext[i]);
        }
        hh[b + k - 1] = ext[b + k - 1];
        for i in (b..b + k - 1).rev() {
            hh[i] = op(hh[i + 1], ext[i]);
        }
    }
    for (i, v) in line.iter_mut().enumerate() {
        *v = op(hh[i], g[i + k - 1]);
    }
}

fn minmax_rows(data: &mut [f32], w: usize, r: usize, max: bool) {
    par_rows(data, w, || (Vec::new(), Vec::new(), Vec::new()), |(e, g, h), row| minmax_line(row, r, max, e, g, h));
}

/// Square min (erosion) or max (dilation) filter of radius `r`.
pub(crate) fn minmax2d(data: Vec<f32>, w: usize, h: usize, r: usize, max: bool) -> Vec<f32> {
    let mut d = data;
    minmax_rows(&mut d, w, r, max);
    let mut t = transpose(&d, w, h);
    minmax_rows(&mut t, h, r, max);
    transpose(&t, h, w)
}

fn box_rows(data: &mut [f32], w: usize, r: usize) {
    par_rows(data, w, || vec![0f64; w + 1], |prefix, row| {
        for i in 0..w {
            prefix[i + 1] = prefix[i] + row[i] as f64;
        }
        for (i, v) in row.iter_mut().enumerate() {
            let (a, b) = (i.saturating_sub(r), (i + r + 1).min(w));
            *v = ((prefix[b] - prefix[a]) / (b - a) as f64) as f32;
        }
    });
}

/// Square box mean of radius `r`, edges averaged over what is inside.
pub(crate) fn box2d(data: Vec<f32>, w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut d = data;
    box_rows(&mut d, w, r);
    let mut t = transpose(&d, w, h);
    box_rows(&mut t, h, r);
    transpose(&t, h, w)
}

/// Ring of 6 px around the speck's bounding box, ignoring other candidates:
/// is the speck's peak at least `k` ring standard deviations above it?
fn smooth_surroundings(img: &Gray, state: &[u8], comp: &[usize], (x0, x1, y0, y1): (usize, usize, usize, usize), k: f32) -> bool {
    const RING: usize = 6;
    let (w, h) = (img.width, img.height);
    let (mut n, mut sum, mut sum2) = (0usize, 0f64, 0f64);
    for y in y0.saturating_sub(RING)..(y1 + RING + 1).min(h) {
        for x in x0.saturating_sub(RING)..(x1 + RING + 1).min(w) {
            let i = y * w + x;
            if state[i] == 0 {
                let v = img.data[i] as f64;
                (n, sum, sum2) = (n + 1, sum + v, sum2 + v * v);
            }
        }
    }
    if n < 8 {
        return false;
    }
    let mean = sum / n as f64;
    let sd = (sum2 / n as f64 - mean * mean).max(0.0).sqrt();
    let peak = comp.iter().map(|&i| img.data[i]).fold(f32::MIN, f32::max) as f64;
    peak - mean >= k as f64 * sd
}

pub fn remove_dust(img: &mut Gray, p: &DustParams) -> DustReport {
    let (w, h) = (img.width, img.height);
    let max_px = ((p.max_size_mm / 25.4 * img.dpi).round() as usize).max(2);
    let r = max_px / 2 + 1;

    // Top-hat.
    let opened = minmax2d(minmax2d(img.data.clone(), w, h, r, false), w, h, r, true);
    let tophat: Vec<f32> = img.data.iter().zip(&opened).map(|(a, b)| (a - b).max(0.0)).collect();
    drop(opened);
    let local = box2d(tophat.clone(), w, h, 4 * r);

    // States: 0 none, 1 grow candidate, 2 seed, 3 visited.
    let mut state: Vec<u8> = tophat
        .iter()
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
    let mut comp = Vec::new();
    for start in 0..w * h {
        if state[start] != 2 {
            continue;
        }
        state[start] = 3;
        stack.push(start);
        comp.clear();
        let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0, usize::MAX, 0);
        while let Some(i) = stack.pop() {
            comp.push(i);
            let (x, y) = (i % w, i / w);
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
            if comp.len() > max_px * max_px * 4 {
                continue; // far too big: stop growing, it will be skipped
            }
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
        } else if p.uniformity > 0.0 && !smooth_surroundings(img, &state, &comp, (x0, x1, y0, y1), p.uniformity) {
            report.skipped_textured += 1;
        } else {
            report.removed += 1;
            for &i in &comp {
                report.mask[i] = 255;
            }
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
    report.pixels = report.mask.iter().filter(|&&v| v != 0).count();

    fill(&mut img.data, w, h, &report.mask);
    report
}

/// Inpaint masked pixels (mask != 0) from the outside in ("onion
/// peel"): each round, every masked pixel touching known pixels takes the
/// mean of its known 8-neighbours (diagonals weighted 1/sqrt 2) and becomes
/// known for the next round. The fill stays local, so a defect over an
/// edge takes each side's value instead of a blur of both.
pub fn fill(data: &mut [f32], w: usize, h: usize, mask: &[u8]) {
    assert!(data.len() == w * h && mask.len() == w * h, "{} values and a mask of {} for a {w} x {h} frame", data.len(), mask.len());
    let mut todo: Vec<usize> = (0..w * h).filter(|&i| mask[i] != 0).collect();
    let mut known: Vec<bool> = mask.iter().map(|&m| m == 0).collect();
    const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let mut updates: Vec<(usize, f32)> = Vec::new();
    while !todo.is_empty() {
        updates.clear();
        todo.retain(|&i| {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            let (mut sum, mut wsum) = (0f32, 0f32);
            for (dx, dy, wt) in [(-1, 0, 1.0), (1, 0, 1.0), (0, -1, 1.0), (0, 1, 1.0), (-1, -1, D), (1, -1, D), (-1, 1, D), (1, 1, D)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                    let j = ny as usize * w + nx as usize;
                    if known[j] {
                        sum += wt * data[j];
                        wsum += wt;
                    }
                }
            }
            if wsum > 0.0 {
                updates.push((i, sum / wsum));
                false
            } else {
                true
            }
        });
        if updates.is_empty() {
            break; // nothing known anywhere: leave the rest
        }
        for &(i, v) in &updates {
            data[i] = v;
            known[i] = true;
        }
    }
}

/// Dilate a 0/255 mask by a square of radius `r`.
pub fn dilate_mask(mask: &[u8], w: usize, h: usize, r: usize) -> Vec<u8> {
    let m: Vec<f32> = mask.iter().map(|&v| v as f32).collect();
    minmax2d(m, w, h, r, true).iter().map(|&v| if v > 0.0 { 255 } else { 0 }).collect()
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

    #[test]
    fn minmax_matches_naive() {
        let line: Vec<f32> = (0..37).map(|i| noise(i * 7)).collect();
        for r in [1, 2, 5] {
            let mut got = line.clone();
            minmax_line(&mut got, r, false, &mut Vec::new(), &mut Vec::new(), &mut Vec::new());
            for i in 0..line.len() {
                let want = line[i.saturating_sub(r)..(i + r + 1).min(line.len())].iter().cloned().fold(f32::INFINITY, f32::min);
                assert_eq!(got[i], want);
            }
        }
    }
}
