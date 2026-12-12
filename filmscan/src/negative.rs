//! Negative to positive conversion, B&W and color.
//!
//! Works in density, the film's natural space:
//!
//! 1. density above the film base: `d = log10(T_base / T)`;
//! 2. relative scene luminance from the film's contrast:
//!    `log10(L) = (d - d_white) / gamma_film`, so the white point is L = 1;
//! 3. the black point (scene shadows) is mapped to 0;
//! 4. exposure: by default the scene's log-average luminance is placed at
//!    18% grey (instead of letting the brightest highlight set it), and a
//!    soft shoulder rolls the highlights off toward white (see [`Tone`]);
//! 5. sRGB encoding for display and storage.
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
    pub tone: Tone,
}

impl Default for BwParams {
    fn default() -> Self {
        BwParams { base: None, black_clip: 0.001, white_clip: 0.001, film_gamma: 0.6, inset: 0.04, tone: Tone::default() }
    }
}

/// Exposure and highlight roll-off, applied to scene-linear values where
/// the white point (the brightest highlight) is 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    /// Exposure in stops. `None`: automatic, putting the log-average
    /// luminance of the frame (extreme 1% ignored) at `key`.
    pub exposure: Option<f32>,
    /// Target for the automatic exposure (scene-linear grey).
    pub key: f32,
    /// Shoulder knee: output values above it are rolled off smoothly
    /// toward 1 instead of clipping. 1 or more disables the shoulder.
    pub shoulder: f32,
}

impl Default for Tone {
    fn default() -> Self {
        Tone { exposure: None, key: 0.18, shoulder: 0.6 }
    }
}

impl Tone {
    /// White point = brightest highlight, no shoulder: the plain mapping.
    pub const NONE: Tone = Tone { exposure: Some(0.0), key: 0.18, shoulder: 1.0 };
}

/// Automatic exposure range, in stops.
const AUTO_STOPS: (f32, f32) = (-1.0, 4.0);

/// Smooth shoulder: identity up to `knee`, then an exponential approach to
/// 1 with matching slope, so nothing clips.
pub fn shoulder(x: f32, knee: f32) -> f32 {
    if knee >= 1.0 || x <= knee {
        return x.clamp(0.0, 1.0);
    }
    let r = 1.0 - knee;
    knee + r * (1.0 - (-(x - knee) / r).exp())
}

/// Log-average of `lum` over the inner area, ignoring the darkest and
/// brightest 1%.
fn log_average(lum: &[f32], w: usize, h: usize, inset: f64) -> f32 {
    let (dx, dy) = ((w as f64 * inset) as usize, (h as f64 * inset) as usize);
    let mut logs: Vec<f32> = (dy..h - dy)
        .step_by(3)
        .flat_map(|y| (dx..w - dx).step_by(3).map(move |x| y * w + x))
        .map(|i| lum[i].max(1e-4).ln())
        .collect();
    if logs.is_empty() {
        return 0.18;
    }
    logs.sort_by(|a, b| a.total_cmp(b));
    let cut = logs.len() / 100;
    let kept = &logs[cut..logs.len() - cut];
    (kept.iter().map(|&v| v as f64).sum::<f64>() / kept.len().max(1) as f64).exp() as f32
}

/// Exposure in stops for `tone`, metering `lum` when automatic.
fn exposure_stops(tone: &Tone, lum: &[f32], w: usize, h: usize, inset: f64) -> f32 {
    match tone.exposure {
        Some(s) => s,
        None => (tone.key / log_average(lum, w, h, inset)).log2().clamp(AUTO_STOPS.0, AUTO_STOPS.1),
    }
}

fn render(lin: &[f32], stops: f32, tone: &Tone) -> Vec<f32> {
    let k = 2f32.powf(stops);
    lin.iter().map(|&l| srgb_encode(shoulder(l * k, tone.shoulder))).collect()
}

#[derive(Debug, Clone)]
pub struct BwResult {
    /// sRGB-encoded values, 0.0 to 1.0, same layout as the input.
    pub data: Vec<f32>,
    pub base: f32,
    /// Density above base mapped to black / white.
    pub d_black: f32,
    pub d_white: f32,
    /// Exposure applied, in stops (chosen automatically or given).
    pub exposure: f32,
}

/// Lowest transmission (after black subtraction) trusted when measuring
/// color end points.
const MIN_T: f32 = 0.002;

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
    invert_plane(&img.data, img.width, img.height, 0.0, p)
}

/// One channel: subtract `black` (scanner offset), then as [`invert_bw`].
fn invert_plane(data: &[f32], w: usize, h: usize, black: f32, p: &BwParams) -> BwResult {
    let t: Vec<f32> = data.iter().map(|&v| ((v - black) / (1.0 - black)).max(0.0)).collect();
    let img = Gray { width: w, height: h, dpi: 0.0, data: t };
    let base = p.base.unwrap_or_else(|| estimate_base(&img));

    let mut hist = vec![0u64; BINS];
    for t in inner(&img, p.inset) {
        let d = density(t, base);
        hist[((d / MAX_D) * (BINS - 1) as f32) as usize] += 1;
    }
    let d_black = hist_percentile(&hist, p.black_clip, 0.0, MAX_D);
    let d_white = hist_percentile(&hist, 1.0 - p.white_clip, 0.0, MAX_D).max(d_black + 0.01);

    // Scene luminance relative to the white point, and the black point's.
    let g = p.film_gamma.max(0.05);
    let l_black = 10f32.powf((d_black - d_white) / g);
    let scale = 1.0 / (1.0 - l_black).max(1e-6);
    let lin: Vec<f32> = img.data.iter().map(|&t| (10f32.powf((density(t, base) - d_white) / g) - l_black) * scale).collect();
    let exposure = exposure_stops(&p.tone, &lin, w, h, p.inset);
    BwResult { data: render(&lin, exposure, &p.tone), base, d_black, d_white, exposure }
}

#[derive(Debug, Clone)]
pub struct ColorParams {
    /// Black, white clipping, film contrast and measuring inset, shared by
    /// the three channels. `base` is ignored: see `bases`.
    pub common: BwParams,
    /// Film base transmission per channel. `None`: estimated per channel.
    pub bases: Option<[f32; 3]>,
    /// Scanner black level per channel (what the opaque holder reads),
    /// subtracted first.
    pub black: [f32; 3],
}

impl Default for ColorParams {
    fn default() -> Self {
        ColorParams { common: BwParams::default(), bases: None, black: [0.0; 3] }
    }
}

/// Color negative to positive.
///
/// 1. Each channel: scanner black subtracted, then density above that
///    channel's film base, which removes the orange mask.
/// 2. White and black points: the same pixels for the three channels, the
///    `white_clip` share with the highest mean density (scene highlights)
///    and the `black_clip` share with the lowest (scene shadows), at least
///    0.2% each. Their mean density per channel becomes that channel's end
///    point, so the brightest highlight and the deepest shadow come out
///    neutral. Only pixels measurable in all channels (above 0.002 after
///    black) count: denser ones are at the scanner's noise floor in blue. Per-channel percentiles would mix different pixels and chase
///    the noise of the densest channel (blue).
/// 3. Each channel then maps like [`invert_bw`], with its own contrast:
///    `film_gamma` scaled by its density range over green's. Color
///    negative layers do not share one contrast (on Ektar 100 seen by the
///    V850, blue spans 1.6 times red's density range), and with a single
///    gamma the midtones turn yellow.
///
/// `planes` are the linear R, G, B transmissions; results are sRGB-encoded.
pub fn invert_color(planes: [&[f32]; 3], w: usize, h: usize, p: &ColorParams) -> [BwResult; 3] {
    let n = w * h;
    let mut bases = [0f32; 3];
    // Pixels where every channel is measurable: dense highlights can push a
    // channel (blue first) down to the scanner's floor, where its density is
    // noise. End points are taken from measurable pixels only.
    let mut reliable = vec![true; n];
    let dens: Vec<Vec<f32>> = (0..3)
        .map(|c| {
            let black = p.black[c];
            let t: Vec<f32> = planes[c].iter().map(|&v| ((v - black) / (1.0 - black)).max(0.0)).collect();
            for (r, &v) in reliable.iter_mut().zip(&t) {
                *r &= v >= MIN_T;
            }
            let base = match p.bases {
                Some(b) => b[c],
                None => estimate_base(&Gray { width: w, height: h, dpi: 0.0, data: t.clone() }),
            };
            bases[c] = base;
            t.iter().map(|&t| density(t, base)).collect()
        })
        .collect();

    // Rank pixels of the inner area by mean density.
    let (dx, dy) = ((w as f64 * p.common.inset) as usize, (h as f64 * p.common.inset) as usize);
    let mut hist = vec![0u64; BINS];
    let mean_d = |i: usize| (dens[0][i] + dens[1][i] + dens[2][i]) / 3.0;
    let bin = |d: f32| ((d / MAX_D) * (BINS - 1) as f32) as usize;
    let inner = |i: usize| {
        let (x, y) = (i % w, i / w);
        reliable[i] && x >= dx && x < w - dx && y >= dy && y < h - dy
    };
    for i in (0..n).filter(|&i| inner(i)) {
        hist[bin(mean_d(i))] += 1;
    }
    let lo = hist_percentile(&hist, p.common.black_clip.max(0.002), 0.0, MAX_D);
    let hi = hist_percentile(&hist, 1.0 - p.common.white_clip.max(0.002), 0.0, MAX_D);
    let (mut sb, mut sw, mut nb, mut nw) = ([0f64; 3], [0f64; 3], 0usize, 0usize);
    for i in (0..n).filter(|&i| inner(i)) {
        let m = mean_d(i);
        if m <= lo {
            nb += 1;
            (0..3).for_each(|c| sb[c] += dens[c][i] as f64);
        } else if m >= hi {
            nw += 1;
            (0..3).for_each(|c| sw[c] += dens[c][i] as f64);
        }
    }
    let ends: [(f32, f32); 3] = std::array::from_fn(|c| {
        let d_black = (sb[c] / nb.max(1) as f64) as f32;
        (d_black, ((sw[c] / nw.max(1) as f64) as f32).max(d_black + 0.01))
    });
    // Per-channel contrast: the film's layers differ (blue the most), so
    // each channel gets the contrast that gives it green's exposure span.
    let green_range = ends[1].1 - ends[1].0;
    let lin: Vec<Vec<f32>> = (0..3)
        .map(|c| {
            let (d_black, d_white) = ends[c];
            let g = p.common.film_gamma.max(0.05) * (d_white - d_black) / green_range;
            let l_black = 10f32.powf((d_black - d_white) / g);
            let scale = 1.0 / (1.0 - l_black).max(1e-6);
            dens[c].iter().map(|&d| (10f32.powf((d - d_white) / g) - l_black) * scale).collect()
        })
        .collect();
    drop(dens);
    // One exposure for the three channels, metered on luminance.
    let lum: Vec<f32> = (0..n).map(|i| 0.2126 * lin[0][i] + 0.7152 * lin[1][i] + 0.0722 * lin[2][i]).collect();
    let tone = p.common.tone;
    let exposure = exposure_stops(&tone, &lum, w, h, p.common.inset);
    drop(lum);
    std::array::from_fn(|c| {
        let (d_black, d_white) = ends[c];
        BwResult { data: render(&lin[c], exposure, &tone), base: bases[c], d_black, d_white, exposure }
    })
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
            &BwParams { base: Some(0.85), black_clip: 0.0, white_clip: 0.0, inset: 0.0, tone: Tone::NONE, ..Default::default() },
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
    fn color_mask_is_removed() {
        // The same scene in three channels with an orange-mask-like base
        // and different exposures: the outputs must match.
        let (img, _) = negative();
        let scale = [1.0f32, 0.55, 0.3];
        let planes: Vec<Vec<f32>> = scale.iter().map(|k| img.data.iter().map(|v| v * k).collect()).collect();
        let r = invert_color(
            [&planes[0], &planes[1], &planes[2]],
            img.width,
            img.height,
            &ColorParams { common: BwParams { black_clip: 0.0, white_clip: 0.0, inset: 0.0, ..Default::default() }, ..Default::default() },
        );
        for i in (0..img.width).step_by(17) {
            assert!((r[0].data[i] - r[1].data[i]).abs() < 0.01 && (r[0].data[i] - r[2].data[i]).abs() < 0.01);
        }
    }

    #[test]
    fn auto_exposure_puts_the_log_average_at_the_key() {
        let (img, _) = negative();
        let no_shoulder = Tone { shoulder: 1.0, ..Tone::default() };
        let r = invert_bw(
            &img,
            &BwParams { base: Some(0.85), black_clip: 0.0, white_clip: 0.0, inset: 0.0, tone: no_shoulder, ..Default::default() },
        );
        // Metered on the scene after the black point (0.01) is removed.
        let (_, scene) = negative();
        let lin: Vec<f32> = scene.iter().map(|l| (l - 0.01) / 0.99).collect();
        let expected = (0.18 / log_average(&lin, img.width, img.height, 0.0)).log2();
        assert!((r.exposure - expected).abs() < 0.05, "{} vs {expected}", r.exposure);
        assert!(r.exposure > 0.5, "a dark-keyed ramp is brightened");
        // Auto exposure is bounded.
        let flat = Gray { width: 10, height: 10, dpi: 100.0, data: vec![0.5; 100] };
        let r = invert_bw(&flat, &BwParams { base: Some(0.85), ..Default::default() });
        assert!(r.exposure <= AUTO_STOPS.1 && r.exposure >= AUTO_STOPS.0);
    }

    #[test]
    fn shoulder_is_smooth_and_never_clips() {
        assert_eq!(shoulder(0.3, 0.6), 0.3);
        let below = shoulder(0.6 - 1e-4, 0.6);
        let above = shoulder(0.6 + 1e-4, 0.6);
        assert!((above - below - 2e-4).abs() < 1e-5, "slope 1 at the knee");
        // The old white point lands at 0.85: highlights keep room to roll off.
        assert!((shoulder(1.0, 0.6) - (0.6 + 0.4 * (1.0 - (-1f32).exp()))).abs() < 1e-6);
        assert!(shoulder(8.0, 0.6) <= 1.0 && shoulder(8.0, 0.6) > 0.999);
        let v: Vec<f32> = (0..100).map(|i| shoulder(i as f32 * 0.05, 0.6)).collect();
        assert!(v.windows(2).all(|w| w[1] >= w[0]));
        assert_eq!(shoulder(0.9, 1.0), 0.9);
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
