//! Black & white negative to positive conversion.
//!
//! Works in density, the film's natural space:
//!
//! 1. density above the film base: `d = log10(T_base / T)`;
//! 2. relative scene luminance from the film's contrast:
//!    `log10(L) = (d - d_white) / gamma_film`, so the white point is L = 1;
//! 3. the black point (scene shadows) is mapped to 0;
//! 4. sRGB encoding for display and storage.
//!
//! `d_black` and `d_white` are percentiles of the density in the middle of
//! the frame, so the film border left by the scan margin does not count.

use crate::frames::Gray;

#[derive(Debug, Clone)]
pub struct BwParams {
    /// Film base transmission. `None`: estimated from the image.
    pub base: Option<f32>,
    /// Share of pixels clipped to black.
    pub black_clip: f64,
    /// Share of pixels clipped to white.
    pub white_clip: f64,
    /// Film contrast (slope of density vs log exposure). Normal B&W
    /// development is about 0.55 to 0.7. Lower gives more contrast.
    pub film_gamma: f32,
    /// Fraction of each side ignored when measuring black/white points.
    pub inset: f64,
}

impl Default for BwParams {
    fn default() -> Self {
        BwParams { base: None, black_clip: 0.001, white_clip: 0.001, film_gamma: 0.6, inset: 0.04 }
    }
}

#[derive(Debug, Clone)]
pub struct BwResult {
    /// sRGB-encoded values, 0.0 to 1.0, same layout as the input.
    pub data: Vec<f32>,
    pub base: f32,
    /// Density above base mapped to black / white.
    pub d_black: f32,
    pub d_white: f32,
}

/// Density histogram resolution: 0..MAX_D in BINS steps.
const MAX_D: f32 = 4.0;
const BINS: usize = 8192;

/// Values `pct` of the way through a histogram (`pct` in 0..=1).
fn hist_percentile(hist: &[u64], pct: f64, lo: f32, hi: f32) -> f32 {
    let total: u64 = hist.iter().sum();
    let target = (total as f64 * pct).round() as u64;
    let mut acc = 0;
    for (i, &n) in hist.iter().enumerate() {
        acc += n;
        if acc >= target.max(1) {
            return lo + (hi - lo) * (i as f32 + 0.5) / hist.len() as f32;
        }
    }
    hi
}

fn inner(img: &Gray, inset: f64) -> impl Iterator<Item = f32> + '_ {
    let (dx, dy) = ((img.width as f64 * inset) as usize, (img.height as f64 * inset) as usize);
    (dy..img.height - dy).flat_map(move |y| (dx..img.width - dx).map(move |x| img.at(x, y)))
}

/// Film base estimate: the brightest transmission that is not open or
/// clipped (99.9th percentile below 0.995). On a frame scanned with a
/// margin this is the border; otherwise the thinnest shadow.
pub fn estimate_base(img: &Gray) -> f32 {
    let mut hist = vec![0u64; 65536];
    for &v in &img.data {
        if v < 0.995 {
            hist[(v.clamp(0.0, 1.0) * 65535.0) as usize] += 1;
        }
    }
    hist_percentile(&hist, 0.999, 0.0, 1.0)
}

fn density(t: f32, base: f32) -> f32 {
    (base / t.max(1e-6)).log10().clamp(0.0, MAX_D)
}

pub fn srgb_encode(l: f32) -> f32 {
    let l = l.clamp(0.0, 1.0);
    if l <= 0.003_130_8 { 12.92 * l } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }
}

pub fn invert_bw(img: &Gray, p: &BwParams) -> BwResult {
    let base = p.base.unwrap_or_else(|| estimate_base(img));

    let mut hist = vec![0u64; BINS];
    for t in inner(img, p.inset) {
        let d = density(t, base);
        hist[((d / MAX_D) * (BINS - 1) as f32) as usize] += 1;
    }
    let d_black = hist_percentile(&hist, p.black_clip, 0.0, MAX_D);
    let d_white = hist_percentile(&hist, 1.0 - p.white_clip, 0.0, MAX_D).max(d_black + 0.01);

    // Scene luminance relative to the white point, and the black point's.
    let g = p.film_gamma.max(0.05);
    let l_black = 10f32.powf((d_black - d_white) / g);
    let scale = 1.0 / (1.0 - l_black).max(1e-6);
    let data = img
        .data
        .iter()
        .map(|&t| {
            let l = 10f32.powf((density(t, base) - d_white) / g);
            srgb_encode((l - l_black) * scale)
        })
        .collect();
    BwResult { data, base, d_black, d_white }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A negative of a scene with luminances 0.01..1 (log ramp), exposed so
    /// that the shadows sit 0.1 above base, gamma 0.6, base 0.85.
    fn negative() -> (Gray, Vec<f32>) {
        let (w, h) = (200, 100);
        let mut data = Vec::with_capacity(w * h);
        let mut scene = Vec::with_capacity(w * h);
        for _y in 0..h {
            for x in 0..w {
                let l = 10f32.powf(-2.0 + 2.0 * x as f32 / (w - 1) as f32);
                let d = 0.1 + 0.6 * (l.log10() + 2.0);
                data.push(0.85 * 10f32.powf(-d));
                scene.push(l);
            }
        }
        (Gray { width: w, height: h, dpi: 100.0, data }, scene)
    }

    #[test]
    fn recovers_scene_tones() {
        let (img, scene) = negative();
        let r = invert_bw(
            &img,
            &BwParams { base: Some(0.85), black_clip: 0.0, white_clip: 0.0, inset: 0.0, ..Default::default() },
        );
        assert!((r.d_black - 0.1).abs() < 0.01, "{}", r.d_black);
        assert!((r.d_white - 1.3).abs() < 0.01, "{}", r.d_white);
        // Monotonic: brighter scene -> brighter output.
        let row: Vec<f32> = r.data[..img.width].to_vec();
        assert!(row.windows(2).all(|w| w[1] >= w[0]));
        assert!(row[0] < 0.01 && row[img.width - 1] > 0.99);
        // Mid scene luminance 0.1 (x = 100) comes out near sRGB(0.1 - 0.01).
        let expected = srgb_encode((scene[100] - 0.01) / 0.99);
        assert!((row[100] - expected).abs() < 0.02, "{} vs {}", row[100], expected);
    }

    #[test]
    fn base_estimate_ignores_open_areas() {
        let (mut img, _) = negative();
        for v in img.data.iter_mut().take(500) {
            *v = 1.0;
        }
        let b = estimate_base(&img);
        assert!((b - 0.85 * 10f32.powf(-0.1)).abs() < 0.01, "{b}");
    }
}
