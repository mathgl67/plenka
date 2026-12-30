// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Negative to positive conversion, B&W and color.
//!
//! Slides ([`BwParams::positive`]) are not inverted: their transmission is
//! the picture, only exposed (see [`Collector::analyze`]).
//!
//! Works in density, the film's natural space:
//!
//! 1. density above the film base: `d = log10(T_base / T)`;
//! 2. relative scene luminance from the film's contrast:
//!    `log10(L) = (d - d_white) / gamma_film`, so the white point is L = 1;
//! 3. the black point (scene shadows) is mapped to 0;
//! 4. exposure: by default the scene's log-average luminance is placed at
//!    18% grey (instead of letting the brightest highlight set it), unless
//!    that pushes the brightest 5% of the pixels too far into the
//!    highlights; a soft shoulder rolls the highlights off toward white
//!    (see [`Tone`]);
//! 5. sRGB encoding for display and storage.
//!
//! `d_black` and `d_white` are percentiles of the density in the middle of
//! the frame, so the film border left by the scan margin does not count.

use rayon::prelude::*;
use crate::color::Matrix;
use crate::filter::percentile;
use crate::quick::{exp2, log2};
use crate::simd::{self, versions};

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
    /// Color only, 0..1: how much each channel's contrast is chosen to make
    /// the midtones neutral on average (1) rather than from its density
    /// range between the neutral black and white points (0).
    pub neutral_mids: f32,
    /// Slides: the film is the positive already. Nothing is inverted, no
    /// end point, contrast nor balance is measured; only the exposure is.
    pub positive: bool,
    /// Color only, 0..1: how much the colors of faded film are restored
    /// (see [`fade_curves`]); 0 leaves the rendering as it was.
    pub restore: f32,
    /// Black point set by hand: density above the base (after the
    /// restoration's curves) mapped to black, one per channel (or one for
    /// all); `None`: measured (`black_clip`). Negatives only.
    pub black_point: Option<Vec<f32>>,
    /// White point set by hand, as `black_point`; `None`: measured
    /// (`white_clip`). With the automatic exposure, it makes the exposure 0:
    /// the point chosen is white.
    pub white_point: Option<Vec<f32>>,
    /// Slides, 0..1: how much the scanner's colors are corrected when they
    /// are rendered ([`Collector::set_colors`]): the automatic exposure is
    /// that of the corrected ones.
    pub slide_color: f32,
}

impl Default for BwParams {
    fn default() -> Self {
        BwParams { base: None, black_clip: 0.001, white_clip: 0.001, film_gamma: 0.6, inset: 0.04, tone: Tone::default(), neutral_mids: 1.0, positive: false, restore: 0.0, black_point: None, white_point: None, slide_color: 0.0 }
    }
}

/// Exposure and highlight roll-off, applied to scene-linear values where
/// the white point (the brightest highlight) is 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    /// Exposure in stops. `None`: automatic, putting the log-average
    /// luminance of the frame (extreme 1% ignored) at `key`, or lower if
    /// the highlights need it (see `HIGHLIGHT_LEVEL`).
    pub exposure: Option<f32>,
    /// Target for the automatic exposure (scene-linear grey).
    pub key: f32,
    /// Shoulder knee: output values above it are rolled off smoothly
    /// toward 1 instead of clipping. 1 or more disables the shoulder.
    pub shoulder: f32,
    /// Color correction in stops per channel (R, G, B), on top of the
    /// automatic balance: +0.1 on red warms the picture. Ignored for B&W.
    pub balance: [f32; 3],
    /// The same (at most [`MOST_TINT`]) on the shadows and on the highlights
    /// alone, middle gray left as it is: a cast that is not the same in both.
    pub shadows: [f32; 3],
    pub highlights: [f32; 3],
}

impl Default for Tone {
    fn default() -> Self {
        Tone { exposure: None, key: 0.18, shoulder: 0.6, balance: [0.0; 3], shadows: [0.0; 3], highlights: [0.0; 3] }
    }
}

impl Tone {
    /// White point = brightest highlight, no shoulder: the plain mapping.
    pub const NONE: Tone = Tone { exposure: Some(0.0), key: 0.18, shoulder: 1.0, balance: [0.0; 3], shadows: [0.0; 3], highlights: [0.0; 3] };
}

/// Automatic exposure range, in stops.
const AUTO_STOPS: (f32, f32) = (-1.0, 4.0);

/// Highlight limit of the automatic exposure: the brightest
/// `1 - HIGHLIGHT_PERCENTILE` of the pixels must start at most at
/// `HIGHLIGHT_LEVEL` times the white point, which the default shoulder
/// renders at 94%. Bright scenes (white interiors, backlit sunlight) would
/// otherwise be pushed by the 18% key until their highlights flatten.
const HIGHLIGHT_PERCENTILE: f64 = 0.95;
const HIGHLIGHT_LEVEL: f32 = 1.35;

/// Smooth shoulder: identity up to `knee`, then an exponential approach to
/// 1 with matching slope, so nothing clips.
pub fn shoulder(x: f32, knee: f32) -> f32 {
    if knee >= 1.0 || x <= knee {
        return x.clamp(0.0, 1.0);
    }
    let r = 1.0 - knee;
    knee + r * (1.0 - (-(x - knee) / r).exp())
}

/// [`shoulder`] of one color pixel (scene-linear R, G, B), its hue kept by
/// `strength` 0..1.
///
/// Each channel rolled off alone takes bright colors towards white, as a
/// print does, but also turns their hue: the middle channel catches up
/// with the top one (an orange sunset goes yellow, a blue sky cyan). Here
/// the top and bottom channels are the per-channel roll-off's, and the
/// middle one is put back `strength` of the way to its place between them
/// in the scene (`(mid - min) / (max - min)`), as darktable's sigmoid and
/// filmic preserve the hue (the idea, not their code). Pixels below the
/// knee, and grays, are left as [`shoulder`] gives them.
pub fn shoulder_rgb(rgb: [f32; 3], knee: f32, strength: f32) -> [f32; 3] {
    let out = rgb.map(|v| shoulder(v, knee));
    let (mut hi, mut lo) = (0, 0);
    for c in 1..3 {
        if rgb[c] > rgb[hi] {
            hi = c;
        }
        if rgb[c] < rgb[lo] {
            lo = c;
        }
    }
    let span = rgb[hi] - rgb[lo];
    if strength <= 0.0 || knee >= 1.0 || rgb[hi] <= knee || hi == lo || span <= 1e-6 * rgb[hi].abs().max(1e-6) {
        return out;
    }
    let mid = 3 - hi - lo;
    let place = ((rgb[mid] - rgb[lo]) / span).clamp(0.0, 1.0);
    let kept = out[lo] + place * (out[hi] - out[lo]);
    let mut res = out;
    res[mid] = out[mid] + strength.min(1.0) * (kept - out[mid]);
    res
}

/// Log-average of luminance samples, ignoring the darkest and brightest 1%.
fn log_average(samples: &[f32]) -> f32 {
    let mut logs: Vec<f32> = samples.par_iter().map(|&v| v.max(1e-4).ln()).collect();
    if logs.is_empty() {
        return 0.18;
    }
    // Values equal in the total order are the same bits: any sort gives
    // the same sequence, so the same sum.
    logs.par_sort_unstable_by(|a, b| a.total_cmp(b));
    let cut = logs.len() / 100;
    let kept = &logs[cut..logs.len() - cut];
    (kept.iter().map(|&v| v as f64).sum::<f64>() / kept.len().max(1) as f64).exp() as f32
}

/// Exposure in stops for `tone`, metering luminance samples when automatic.
fn exposure_stops(tone: &Tone, lum: &[f32]) -> f32 {
    match tone.exposure {
        Some(s) => s,
        None => {
            let key = (tone.key / log_average(lum)).log2();
            let highlights = (HIGHLIGHT_LEVEL / percentile(lum, HIGHLIGHT_PERCENTILE).max(1e-4)).log2();
            key.min(highlights).clamp(AUTO_STOPS.0, AUTO_STOPS.1)
        }
    }
}

/// A slide's automatic exposure puts this percentile of the roll's
/// luminance at 1, which the shoulder renders just under white, within
/// these stops: a slide is never darkened, and a dark roll stays dark.
const SLIDE_WHITE: f64 = 0.995;
const SLIDE_STOPS: (f32, f32) = (0.0, 2.0);

/// Exposure in stops of slides whose linear luminances are `lum`.
fn slide_stops(tone: &Tone, lum: &[f32]) -> f32 {
    match tone.exposure {
        Some(s) => s,
        None if lum.is_empty() => 0.0,
        None => (1.0 / percentile(lum, SLIDE_WHITE).max(1e-4)).log2().clamp(SLIDE_STOPS.0, SLIDE_STOPS.1),
    }
}

/// Linear luminance of one pixel (1 or 3 channels).
fn luminance(lin: impl Fn(usize) -> f32, channels: usize) -> f32 {
    if channels == 3 { 0.2126 * lin(0) + 0.7152 * lin(1) + 0.0722 * lin(2) } else { lin(0) }
}

/// Lowest transmission (after black subtraction) trusted when measuring
/// color end points.
const MIN_T: f32 = 0.002;

/// The brightest scene value rendered: points or a film gamma that make no
/// sense give white, not an infinity the filters would spread as holes.
const MOST_LIGHT: f32 = 1e12;

/// The highest density counted. Density histogram resolution: 0..MAX_D in BINS steps.
pub const MAX_D: f32 = 4.0;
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

/// Counts of `bins` bins over `0..len`: `bin(i)` is the bin of item `i`, or
/// None to leave it out (counts, the same in any order: in parallel).
fn histogram(len: usize, bins: usize, bin: impl Fn(usize) -> Option<usize> + Sync) -> Vec<u64> {
    (0..len)
        .into_par_iter()
        .fold(
            || vec![0u64; bins],
            |mut h, i| {
                if let Some(b) = bin(i) {
                    h[b] += 1;
                }
                h
            },
        )
        .reduce(
            || vec![0u64; bins],
            |mut a, b| {
                a.iter_mut().zip(&b).for_each(|(a, b)| *a += b);
                a
            },
        )
}

/// The film base of `values`, transmissions through `t`: the brightest that
/// is not open or clipped, a high percentile below 0.995 of their histogram
/// (counts, the same in any order: built in parallel). On a frame scanned
/// with a margin this is the border; otherwise the thinnest shadow.
fn base_of(values: &[f32], t: impl Fn(f32) -> f32 + Sync) -> f32 {
    let hist = values
        .par_chunks(1 << 16)
        .fold(
            || vec![0u64; 65536],
            |mut hist, chunk| {
                for &v in chunk {
                    let v = t(v);
                    if v < 0.995 {
                        hist[(v.clamp(0.0, 1.0) * 65535.0) as usize] += 1;
                    }
                }
                hist
            },
        )
        .reduce(
            || vec![0u64; 65536],
            |mut a, b| {
                a.iter_mut().zip(&b).for_each(|(a, b)| *a += b);
                a
            },
        );
    hist_percentile(&hist, 0.999, 0.0, 1.0)
}

fn density(t: f32, base: f32) -> f32 {
    (base / t.max(1e-6)).log10().clamp(0.0, MAX_D)
}

pub fn srgb_encode(l: f32) -> f32 {
    let l = l.clamp(0.0, 1.0);
    if l <= 0.003_130_8 { 12.92 * l } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 }
}

/// Transmission after removing the scanner's black level.
pub(crate) fn unblack(v: f32, black: f32) -> f32 {
    ((v - black) / (1.0 - black)).max(0.0)
}

/// Samples kept per frame for the analysis.
const SAMPLES_PER_FRAME: usize = 1 << 20;

/// Gathers what the analysis needs from one or more frames of the same
/// film (a roll), one frame at a time: each frame's film base and a
/// subsample of its inner area. Full frames are not kept.
#[derive(Debug, Clone)]
pub struct Collector {
    channels: usize,
    black: Vec<f32>,
    inset: f64,
    /// Per frame, per channel.
    bases: Vec<Vec<f32>>,
    /// Per channel: transmissions (black removed) of the sampled pixels.
    samples: Vec<Vec<f32>>,
    /// Per frame: its samples' indices.
    ranges: Vec<std::ops::Range<usize>>,
    /// Per frame: the matrix of its scanner's colors, for slides.
    colors: Vec<Option<Matrix>>,
}

impl Collector {
    /// `black`: scanner black level per channel (1 for B&W, 3 for color).
    /// `inset`: share of each side left out of the samples, at most 0.45.
    pub fn new(black: &[f32], inset: f64) -> Self {
        let channels = black.len();
        assert!(channels > 0, "a collector needs at least one channel");
        let inset = inset.clamp(0.0, 0.45);
        Collector { channels, black: black.to_vec(), inset, bases: Vec::new(), samples: vec![Vec::new(); channels], ranges: Vec::new(), colors: Vec::new() }
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    pub fn frames(&self) -> usize {
        self.bases.len()
    }

    /// How many pixels are sampled.
    pub fn len(&self) -> usize {
        self.samples[0].len()
    }

    /// Whether none is.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// One frame with its samples repeated evenly up to `n`: a frame seen
    /// small weighs in the roll as one scanned large.
    pub fn repeated(&self, n: usize) -> Collector {
        assert_eq!(self.frames(), 1, "one frame is repeated");
        let len = self.len();
        if len == 0 || n <= len {
            return self.clone();
        }
        // Each as a run: where the next one begins.
        let end = |i: usize| ((i as u64 + 1) * n as u64).div_ceil(len as u64) as usize;
        let run = |s: &Vec<f32>| {
            let mut out = Vec::with_capacity(n);
            s.iter().enumerate().for_each(|(i, &v)| out.resize(end(i), v));
            out
        };
        let samples = self.samples.par_iter().map(run).collect();
        let range = 0..n;
        Collector { samples, ranges: vec![range], ..self.clone() }
    }

    /// Add a frame: linear transmissions per channel, `w` x `h`.
    pub fn add(&mut self, planes: &[&[f32]], w: usize, h: usize) {
        assert_eq!(planes.len(), self.channels);
        for p in planes {
            assert_eq!(p.len(), w * h, "plane of {} values for a {w} x {h} frame", p.len());
        }
        let first = self.samples[0].len();
        let bases: Vec<f32> = planes.iter().enumerate().map(|(c, plane)| base_of(plane, |v| unblack(v, self.black[c]))).collect();
        self.bases.push(bases);
        self.colors.push(None);
        let (dx, dy) = ((w as f64 * self.inset) as usize, (h as f64 * self.inset) as usize);
        let inner = (w - 2 * dx) * (h - 2 * dy);
        let step = ((inner as f64 / SAMPLES_PER_FRAME as f64).sqrt().ceil() as usize).max(1);
        for y in (dy..h - dy).step_by(step) {
            for x in (dx..w - dx).step_by(step) {
                let i = y * w + x;
                for (c, plane) in planes.iter().enumerate() {
                    self.samples[c].push(unblack(plane[i], self.black[c]));
                }
            }
        }
        self.ranges.push(first..self.samples[0].len());
    }

    /// Add the frames of `other`, in their order, as if they had been added
    /// here: frames measured one at a time (and kept) make a roll.
    pub fn merge(&mut self, other: &Collector) {
        assert_eq!(other.channels, self.channels, "a roll is all gray or all color");
        let shift = self.samples[0].len();
        self.bases.extend(other.bases.iter().cloned());
        for (mine, theirs) in self.samples.iter_mut().zip(&other.samples) {
            mine.extend_from_slice(theirs);
        }
        self.ranges.extend(other.ranges.iter().map(|r| r.start + shift..r.end + shift));
        self.colors.extend_from_slice(&other.colors);
    }

    /// The matrix the last frame added is rendered through, if it is a slide
    /// ([`crate::color::slide_matrix`]).
    pub fn set_colors(&mut self, colors: Option<Matrix>) {
        if let Some(last) = self.colors.last_mut() {
            *last = colors;
        }
    }

    /// The linear luminances slides are rendered with, before the exposure,
    /// over `frames`: `scene` gives a channel's light from its transmission,
    /// then the scanner's colors are corrected as `p` asks.
    fn slide_luminances(&self, p: &BwParams, frames: std::ops::Range<usize>, scene: impl Fn(usize, f32) -> f32 + Sync) -> Vec<f32> {
        let ch = self.channels;
        let mut out = Vec::new();
        for f in frames {
            let light = |c: usize, i: usize| scene(c, self.samples[c][i]);
            // The luminance of the corrected color: the matrix's rows weighed.
            let weights = self.colors[f].filter(|_| ch == 3 && p.slide_color > 0.0).map(|m| {
                let m = crate::color::partial(&m, p.slide_color, [1.0; 3]);
                [0, 1, 2].map(|j| luminance(|i| m[i][j], 3))
            });
            out.par_extend(self.ranges[f].clone().into_par_iter().map(|i| match weights {
                Some(w) => (w[0] * light(0, i) + w[1] * light(1, i) + w[2] * light(2, i)).max(0.0),
                None => luminance(|c| light(c, i), ch),
            }));
        }
        out
    }

    /// The analysis of everything added. `bases`: film base per channel to
    /// use instead of the frames' median (not for slides).
    pub fn analyze(&self, p: &BwParams, bases: Option<&[f32]>) -> Analysis {
        let ch = self.channels;
        let restore = if ch == 3 { p.restore.clamp(0.0, 1.0) } else { 0.0 };
        if p.positive {
            let mut a = Analysis {
                bases: vec![1.0; ch],
                ends: vec![(0.0, 0.0); ch],
                gammas: vec![1.0; ch],
                mid_gammas: None,
                neutral_share: 0.0,
                exposure: 0.0,
                positive: true,
                curves: None,
                saturation: 0.0,
            };
            let all = 0..self.samples[0].len();
            if restore > 0.0 {
                let reference = widest(&self.percentiles(all.clone(), 1, |t, _| light_density(t)));
                let pct = self.percentiles(all.clone(), reference, |t, _| light_density(t));
                (a.curves, a.saturation) = (Some(fade_curves(&pct, reference, restore)), restore * RESTORE_SATURATION * fading(&pct));
                a.exposure = slide_stops(&p.tone, &self.slide_luminances(p, 0..self.frames(), |c, t| a.slide_scene(c, t)));
            } else {
                a.exposure = slide_stops(&p.tone, &self.slide_luminances(p, 0..self.frames(), |_, t| t));
            }
            return a;
        }
        let bases: Vec<f32> = match bases {
            Some(b) => b.to_vec(),
            None => (0..ch)
                .map(|c| {
                    let mut v: Vec<f32> = self.bases.iter().map(|f| f[c]).collect();
                    v.sort_by(|a, b| a.total_cmp(b));
                    v.get(v.len() / 2).copied().unwrap_or(1.0)
                })
                .collect(),
        };
        let dens: Vec<Vec<f32>> = (0..ch).map(|c| self.samples[c].par_iter().map(|&t| density(t, bases[c])).collect()).collect();
        // Faded film: each layer's densities matched to green's first.
        let curves = (restore > 0.0).then(|| fade_curves(&self.percentiles(0..dens[0].len(), 1, |t, c| density(t, bases[c])), 1, restore));
        let curved: Vec<Vec<f32>> = match &curves {
            Some(k) => (0..ch).map(|c| dens[c].par_iter().map(|&d| curve(&k[c], d)).collect()).collect(),
            None => Vec::new(),
        };
        let measured = if curves.is_some() { &curved } else { &dens };
        let mut ends = ends_of(measured, &self.samples, p);
        set_ends(&mut ends, p);
        // Per-channel contrast: the film's layers differ (blue the most), so
        // each channel gets the contrast that gives it green's exposure span.
        let g = p.film_gamma.max(0.05);
        let reference = ends[if ch == 3 { 1 } else { 0 }];
        let mut gammas: Vec<f32> = ends.iter().map(|&(b, w)| g * (w - b) / (reference.1 - reference.0)).collect();
        let mut mid_gammas = None;
        let mut neutral_share = 0.0;
        if ch == 3 {
            let (m, share) = midtone_gammas(measured, &self.samples, &ends, &gammas);
            neutral_share = share;
            if p.neutral_mids > 0.0 {
                let s = p.neutral_mids.clamp(0.0, 1.0);
                for c in 0..3 {
                    gammas[c] = gammas[c].powf(1.0 - s) * m[c].powf(s);
                }
            }
            mid_gammas = Some(m);
        }
        // Faded film also lost contrast: green's scene range is brought up
        // towards RESTORE_SPAN, and the colors made livelier as much.
        let mut saturation = 0.0;
        if curves.is_some() {
            let span = (ends[1].1 - ends[1].0) / gammas[1];
            let short = (span / RESTORE_SPAN).clamp(0.05, 1.0);
            gammas.iter_mut().for_each(|g| *g *= short.powf(restore));
            saturation = restore * RESTORE_SATURATION * (1.0 - short);
        }
        let mut a = Analysis { bases, ends, gammas, mid_gammas, neutral_share, exposure: 0.0, positive: false, curves, saturation };
        a.exposure = if hand_white(p) { 0.0 } else { exposure_stops(&p.tone, &a.luminance(&dens)) };
        a
    }

    /// Per channel, the [`RESTORE_KNOTS`] percentiles of the densities
    /// `q(t, c)` that match the layers, over the samples in `range`
    /// measurable in every channel: first all of them, then (a few times)
    /// those the curves so far bring within [`RESTORE_NEAR`] of the
    /// `reference` layer, so that strongly colored subjects do not vote.
    fn percentiles(&self, range: std::ops::Range<usize>, reference: usize, q: impl Fn(f32, usize) -> f32 + Sync) -> Vec<Vec<f32>> {
        let ch = self.channels;
        let reliable: Vec<usize> = range.into_par_iter().filter(|&i| (0..ch).all(|c| self.samples[c][i] >= MIN_T)).collect();
        let qs = |i: usize| -> Vec<f32> { (0..ch).map(|c| q(self.samples[c][i], c)).collect() };
        let measure = |near: &(dyn Fn(&[f32]) -> bool + Sync)| -> (Vec<Vec<f32>>, usize) {
            let bin = density_bin;
            // Counts, the same in any order: in parallel.
            let (hists, n) = reliable
                .par_iter()
                .fold(
                    || (vec![vec![0u64; BINS]; ch], 0usize),
                    |(mut hists, n), &i| {
                        let v = qs(i);
                        if !near(&v) {
                            return (hists, n);
                        }
                        v.iter().zip(&mut hists).for_each(|(&d, h)| h[bin(d)] += 1);
                        (hists, n + 1)
                    },
                )
                .reduce(
                    || (vec![vec![0u64; BINS]; ch], 0),
                    |(mut a, na), (b, nb)| {
                        a.iter_mut().zip(&b).for_each(|(a, b)| a.iter_mut().zip(b).for_each(|(a, b)| *a += b));
                        (a, na + nb)
                    },
                );
            (hists.iter().map(|h| RESTORE_KNOTS.iter().map(|&k| hist_percentile(h, k, 0.0, MAX_D)).collect()).collect(), n)
        };
        let (mut pct, _) = measure(&|_| true);
        for _ in 0..3 {
            let k = fade_curves(&pct, reference, 1.0);
            let near = |v: &[f32]| (0..ch).all(|c| (curve(&k[c], v[c]) - v[reference]).abs() <= RESTORE_NEAR);
            match measure(&near) {
                (p, n) if n >= 1000.max(reliable.len() / 20) => pct = p,
                _ => break,
            }
        }
        pct
    }

    /// The roll's analysis `roll` adapted to each frame (in the order
    /// added), by `strength` 0..1. The film's base and contrasts stay the
    /// roll's. Each frame is measured on its own (black and white points,
    /// after the roll's curves), and its difference from the roll's typical frame
    /// (the median of the frames) moves the roll's settings, within limits:
    /// - the tonal part of the end points (their mean over the channels) by
    ///   `strength`, at most [`ADAPT_TONE`] density;
    /// - the color cast (each channel apart from that mean) by half as
    ///   much, at most [`ADAPT_CAST`]: a sunset stays orange.
    ///
    /// Measured against the typical frame, not the whole roll: a frame's
    /// white point is always below the roll's, the brightest of all frames.
    ///
    /// The exposure stays the roll's: see [`Self::exposure_on`]. Slides have
    /// no end points: only the curves of restored ones are their own.
    pub fn adapt(&self, roll: &Analysis, p: &BwParams, strength: f32) -> Vec<Analysis> {
        let s = strength.clamp(0.0, 1.0);
        let ch = self.channels;
        let own_curves = roll.positive && roll.curves.is_some();
        if (s == 0.0 && !own_curves) || self.ranges.len() < 2 {
            return vec![roll.clone(); self.ranges.len()];
        }
        let median = |mut v: Vec<f32>| {
            v.sort_by(|a, b| a.total_cmp(b));
            v[v.len() / 2]
        };
        if roll.positive {
            // Restored slides: each faded in its own way (light, storage),
            // so each gets curves half its own, half the roll's.
            return match &roll.curves {
                Some(k) => {
                    let reference = k.iter().position(|c| c.is_empty()).unwrap_or(1);
                    let whole = self.percentiles(0..self.samples[0].len(), reference, |t, _| light_density(t));
                    let r = p.restore.clamp(0.0, 1.0);
                    self.ranges
                        .iter()
                        .map(|range| {
                            let own = self.percentiles(range.clone(), reference, |t, _| light_density(t));
                            let mixed: Vec<Vec<f32>> = own.iter().zip(&whole).map(|(o, w)| o.iter().zip(w).map(|(o, w)| RESTORE_OWN * o + (1.0 - RESTORE_OWN) * w).collect()).collect();
                            Analysis { curves: Some(fade_curves(&mixed, reference, r)), saturation: r * RESTORE_SATURATION * fading(&mixed), ..roll.clone() }
                        })
                        .collect()
                }
                None => vec![roll.clone(); self.ranges.len()],
            };
        }
        // Each frame alone.
        let own: Vec<Vec<(f32, f32)>> = self
            .ranges
            .iter()
            .map(|r| {
                let samples: Vec<Vec<f32>> = (0..ch).map(|c| self.samples[c][r.clone()].to_vec()).collect();
                let dens: Vec<Vec<f32>> = (0..ch).map(|c| samples[c].iter().map(|&t| density(t, roll.bases[c])).collect()).collect();
                let curved: Vec<Vec<f32>> = (0..ch).map(|c| dens[c].iter().map(|&d| roll.curved(c, d)).collect()).collect();
                ends_of(&curved, &samples, p)
            })
            .collect();
        let mean = |e: &[(f32, f32)], f: fn(&(f32, f32)) -> f32| e.iter().map(f).sum::<f32>() / ch as f32;
        // Per end (black, white): the typical frame's tone, and its cast per
        // channel.
        let typical = |f: fn(&(f32, f32)) -> f32| -> (f32, Vec<f32>) {
            let tone = median(own.iter().map(|e| mean(e, f)).collect());
            let cast = (0..ch).map(|c| median(own.iter().map(|e| f(&e[c]) - mean(e, f)).collect())).collect();
            (tone, cast)
        };
        let (tb, cb) = typical(|e| e.0);
        let (tw, cw) = typical(|e| e.1);
        own.iter()
            .map(|e| {
                let end = |c: usize, f: fn(&(f32, f32)) -> f32, t: f32, cast: &[f32]| {
                    let tone = (s * (mean(e, f) - t)).clamp(-ADAPT_TONE, ADAPT_TONE);
                    let cast = (0.5 * s * (f(&e[c]) - mean(e, f) - cast[c])).clamp(-ADAPT_CAST, ADAPT_CAST);
                    f(&roll.ends[c]) + tone + cast
                };
                // An end set by hand stays where it was set.
                let ends = (0..ch)
                    .map(|c| {
                        let b = if p.black_point.is_some() { roll.ends[c].0 } else { end(c, |e| e.0, tb, &cb) };
                        let w = if p.white_point.is_some() { roll.ends[c].1 } else { end(c, |e| e.1, tw, &cw) };
                        (b, w.max(b + 0.01))
                    })
                    .collect();
                Analysis { ends, ..roll.clone() }
            })
            .collect()
    }

    /// The automatic exposure of everything added, rendered with `a` (its
    /// base, ends, contrasts, curves): one frame's, on its roll's analysis.
    pub fn exposure_on(&self, a: &Analysis, p: &BwParams) -> f32 {
        let tone = Tone { exposure: None, ..p.tone };
        if a.positive {
            let restored = a.curves.is_some();
            return slide_stops(&tone, &self.slide_luminances(p, 0..self.frames(), |c, t| if restored { a.slide_scene(c, t) } else { t }));
        }
        let dens: Vec<Vec<f32>> = (0..self.channels).map(|c| self.samples[c].par_iter().map(|&t| density(t, a.bases[c])).collect()).collect();
        exposure_stops(&tone, &a.luminance(&dens))
    }
}

/// Limits of [`Collector::adapt`]: end points' tonal shift (density),
/// color cast (density per channel).
pub const ADAPT_TONE: f32 = 0.15;
pub const ADAPT_CAST: f32 = 0.05;

/// Percentiles where a faded layer's densities are matched to the
/// reference layer's (see [`fade_curves`]).
pub const RESTORE_KNOTS: [f64; 15] = [0.001, 0.01, 0.03, 0.07, 0.15, 0.25, 0.35, 0.5, 0.65, 0.75, 0.85, 0.93, 0.97, 0.99, 0.999];
/// Scene range (decades) of green below which a restored negative gets
/// more contrast: about 8 stops.
pub const RESTORE_SPAN: f32 = 2.4;
/// Density within which a pixel counts as gray, its layers matched, for
/// the percentiles of the restoration.
pub const RESTORE_NEAR: f32 = 0.15;
/// Saturation added at full restoration of fully faded film.
pub const RESTORE_SATURATION: f32 = 0.3;
/// Share of a slide's own curves in its restoration (the rest: the roll's).
pub const RESTORE_OWN: f32 = 0.5;

/// The most the shadows or the highlights are balanced apart, stops: a tone
/// lighter than another stays so.
pub const MOST_TINT: f32 = 1.0;
/// Stops from middle gray to where their balance is whole: under it, and
/// over it (the white point of a scene exposed at 0).
const SHADOW_STOPS: f32 = 3.0;
const HIGHLIGHT_STOPS: f32 = 2.5;

/// The gain on a value `x` times middle gray, for the balances (stops) of the
/// shadows and of the highlights: 1 at middle gray, growing smoothly away. No
/// branch, for [`tint_row`].
#[inline(always)]
fn tint(x: f32, shadows: f32, highlights: f32) -> f32 {
    let d = log2(x.max(1e-30));
    let (stops, over) = if d < 0.0 { (shadows, -d / SHADOW_STOPS) } else { (highlights, d / HIGHLIGHT_STOPS) };
    let t = over.min(1.0);
    let gain = exp2(stops * t * t * (3.0 - 2.0 * t));
    if x > 0.0 { gain } else { 1.0 }
}

versions! {
    /// `row` tinted, `by` one over middle gray.
    fn tint_row(row: &mut [f32], by: f32, shadows: f32, highlights: f32) {
        for v in row.iter_mut() {
            *v *= tint(*v * by, shadows, highlights);
        }
    }
}

/// Values tinted at once: they stay in the first cache.
const TINT_RUN: usize = 4096;

/// The furthest [`gray_balance`] goes, stops: what needs more was not gray.
const MOST_GRAY: f32 = 2.0;

/// The balance (stops) that makes the color `scene` (scene-linear, without
/// balance) gray, as bright as the balance `now` shows it. `None`: too dark
/// to tell its color, or too far from gray.
pub fn gray_balance(scene: [f32; 3], now: [f32; 3]) -> Option<[f32; 3]> {
    if scene.iter().any(|&v| v.is_nan() || v < 1e-3) {
        return None;
    }
    let y = luminance(|c| scene[c] * 2f32.powf(now[c]), 3);
    let b = scene.map(|v| (y / v).log2());
    b.iter().all(|b| b.abs() <= MOST_GRAY).then_some(b)
}

/// A slide's density of light: 0 at transmission 1e-4, `MAX_D` at 1,
/// growing with the scene's light as a negative's density does.
fn light_density(t: f32) -> f32 {
    (MAX_D + t.max(1e-6).log10()).clamp(0.0, MAX_D)
}

/// # Faded colors
///
/// Dyes fade each at its own pace, and not in proportion (the dense parts
/// lose more), while a stain rises: a layer's densities no longer match
/// the others'. Restoration matches them back: each layer's densities at
/// the percentiles [`RESTORE_KNOTS`] (over the roll, the pixels measurable
/// in every layer) are mapped onto the reference layer's, piecewise
/// linearly; `strength` 0..1 goes that share of the way. The reference
/// layer's curve is empty (unchanged).
///
/// Measured over the roll, not a frame: a frame alone of one color (a warm
/// room) would lose it. The idea of matching the layers at percentiles
/// comes from optiscan135's balance curves.
///
/// `pct[c]` are the percentiles of layer `c`; knots `(own, target)`.
pub fn fade_curves(pct: &[Vec<f32>], reference: usize, strength: f32) -> Vec<Vec<(f32, f32)>> {
    let target = &pct[reference];
    (0..pct.len())
        .map(|c| {
            if c == reference {
                return Vec::new();
            }
            let mut knots: Vec<(f32, f32)> = Vec::new();
            for (&x, &y) in pct[c].iter().zip(target) {
                // Strictly rising, both ways (a flat histogram repeats values).
                if knots.last().is_none_or(|&(px, py)| x > px + 1e-3 && y > py) {
                    knots.push((x, x + strength * (y - x)));
                }
            }
            if knots.len() < 2 { Vec::new() } else { knots }
        })
        .collect()
}

/// `d` through the curve `knots` (empty: unchanged), the end slopes going
/// on past the end knots.
fn curve(knots: &[(f32, f32)], d: f32) -> f32 {
    let n = knots.len();
    if n < 2 {
        return d;
    }
    let i = knots[1..n - 1].iter().take_while(|k| k.0 < d).count();
    let ((x0, y0), (x1, y1)) = (knots[i], knots[i + 1]);
    y0 + (d - x0) * (y1 - y0) / (x1 - x0)
}

/// The layer with the widest density range (the least faded, for slides
/// whose layers share one range when new).
fn widest(pct: &[Vec<f32>]) -> usize {
    let range = |p: &Vec<f32>| p[p.len() - 1] - p[0];
    (0..pct.len()).max_by(|&a, &b| range(&pct[a]).total_cmp(&range(&pct[b]))).unwrap_or(0)
}

/// How faded the layers look, 0..1: one minus the narrowest density
/// range over the widest.
fn fading(pct: &[Vec<f32>]) -> f32 {
    let ranges: Vec<f32> = pct.iter().map(|p| p[p.len() - 1] - p[0]).collect();
    let max = ranges.iter().cloned().fold(0.0, f32::max);
    if max <= 0.0 { 0.0 } else { 1.0 - ranges.iter().cloned().fold(f32::MAX, f32::min) / max }
}

/// Whether the white point is set by hand and the exposure automatic: the
/// exposure is then 0, the point chosen at white.
fn hand_white(p: &BwParams) -> bool {
    p.white_point.is_some() && p.tone.exposure.is_none()
}

/// The value of channel `c` of an end set by hand: its own, or the one
/// value given for all.
fn point_of(v: &[f32], c: usize) -> f32 {
    v.get(c).or(v.first()).copied().unwrap_or(0.0)
}

/// The ends set by hand (`BwParams::black_point`, `white_point`) in place
/// of the measured ones; the white kept above the black.
pub fn set_ends(ends: &mut [(f32, f32)], p: &BwParams) {
    for (c, e) in ends.iter_mut().enumerate() {
        if let Some(b) = &p.black_point {
            e.0 = point_of(b, c);
        }
        if let Some(w) = &p.white_point {
            e.1 = point_of(w, c);
        }
        e.1 = e.1.max(e.0 + 0.01);
    }
}

/// The bin of density `d` in a histogram of [`BINS`] up to [`MAX_D`]: a
/// restored layer's curve goes past it.
fn density_bin(d: f32) -> usize {
    ((d.clamp(0.0, MAX_D) / MAX_D) * (BINS - 1) as f32) as usize
}

/// Black and white points: from the density histogram (gray), or from the
/// same pixels in all channels (color, [`neutral_ends`]).
fn ends_of(dens: &[Vec<f32>], samples: &[Vec<f32>], p: &BwParams) -> Vec<(f32, f32)> {
    if dens.len() != 1 {
        return neutral_ends(dens, samples, p);
    }
    let bin = density_bin;
    let hist = histogram(dens[0].len(), BINS, |i| Some(bin(dens[0][i])));
    let d_black = hist_percentile(&hist, p.black_clip, 0.0, MAX_D);
    vec![(d_black, hist_percentile(&hist, 1.0 - p.white_clip, 0.0, MAX_D).max(d_black + 0.01))]
}

/// Color end points from the same pixels in all channels: the `white_clip`
/// share of measurable samples with the highest mean density (scene
/// highlights) and the `black_clip` share with the lowest (shadows), at
/// least 0.2% each; their mean density per channel.
fn neutral_ends(dens: &[Vec<f32>], t: &[Vec<f32>], p: &BwParams) -> Vec<(f32, f32)> {
    let ch = dens.len();
    let n = dens[0].len();
    let reliable = |i: usize| (0..ch).all(|c| t[c][i] >= MIN_T);
    // Each measurable sample's mean density, in parallel.
    let means: Vec<Option<f32>> = (0..n).into_par_iter().map(|i| reliable(i).then(|| dens.iter().map(|d| d[i]).sum::<f32>() / ch as f32)).collect();
    let bin = density_bin;
    let hist = histogram(n, BINS, |i| means[i].map(bin));
    let lo = hist_percentile(&hist, p.black_clip.max(0.002), 0.0, MAX_D);
    let hi = hist_percentile(&hist, 1.0 - p.white_clip.max(0.002), 0.0, MAX_D);
    // The sums in the samples' order.
    let (mut sb, mut sw, mut nb, mut nw) = (vec![0f64; ch], vec![0f64; ch], 0usize, 0usize);
    for (i, m) in means.iter().enumerate() {
        let Some(m) = *m else { continue };
        if m <= lo {
            nb += 1;
            (0..ch).for_each(|c| sb[c] += dens[c][i] as f64);
        } else if m >= hi {
            nw += 1;
            (0..ch).for_each(|c| sw[c] += dens[c][i] as f64);
        }
    }
    (0..ch)
        .map(|c| {
            let d_black = (sb[c] / nb.max(1) as f64) as f32;
            (d_black, ((sw[c] / nw.max(1) as f64) as f32).max(d_black + 0.01))
        })
        .collect()
}

/// Contrasts that make the near-neutral midtones neutral. With the white
/// point fixed, the scene-linear value of a channel is 10^((d - d_white) /
/// gamma). Pixels are kept when green is a midtone (3% to 60% of white),
/// every channel is measurable, and they are already nearly gray with the
/// current contrasts (each channel within 0.1 in log10, about 25%, of
/// green): strongly colored subjects (foliage, sky, water) do not vote.
/// Their mean log value per channel is matched to green's by choosing
/// gamma; repeated a few times as the gray set moves. Green keeps its
/// contrast.
fn midtone_gammas(dens: &[Vec<f32>], t: &[Vec<f32>], ends: &[(f32, f32)], gammas: &[f32]) -> (Vec<f32>, f64) {
    let (lo, hi) = (0.03f32.log10(), 0.6f32.log10());
    let mut g = gammas.to_vec();
    let total = dens[1].len().max(1);
    let mut share = 0.0;
    for _ in 0..4 {
        let lv = |c: usize, i: usize, g: &[f32]| (dens[c][i] - ends[c].1) / g[c];
        // Which samples vote, in parallel; their sums in their order.
        let votes: Vec<bool> = (0..dens[1].len())
            .into_par_iter()
            .map(|i| {
                let l = lv(1, i, &g);
                !(l < lo || l > hi || !(0..3).all(|c| t[c][i] >= MIN_T)) && !((lv(0, i, &g) - l).abs() > 0.1 || (lv(2, i, &g) - l).abs() > 0.1)
            })
            .collect();
        let mut sum = [0f64; 3];
        let mut n = 0usize;
        for i in (0..dens[1].len()).filter(|&i| votes[i]) {
            n += 1;
            for c in 0..3 {
                sum[c] += (dens[c][i] - ends[c].1) as f64;
            }
        }
        share = n as f64 / total as f64;
        if n < 1000 {
            return (gammas.to_vec(), share);
        }
        let target = sum[1] / g[1] as f64;
        g = (0..3).map(|c| if c == 1 { g[1] } else { (sum[c] / target) as f32 }).collect();
    }
    (g, share)
}

/// How to turn densities into the positive, per channel, and the exposure.
#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    /// Film base transmission.
    pub bases: Vec<f32>,
    /// Density above base mapped to black and white.
    pub ends: Vec<(f32, f32)>,
    /// Contrast used for each channel.
    pub gammas: Vec<f32>,
    /// Color: the contrasts that would make the midtones neutral (see
    /// `BwParams::neutral_mids`), for reporting.
    pub mid_gammas: Option<Vec<f32>>,
    /// Share of the sampled pixels found near-neutral for `mid_gammas`.
    pub neutral_share: f64,
    /// Exposure in stops.
    pub exposure: f32,
    /// Slides: transmission is the scene, the fields above but the exposure
    /// unused.
    pub positive: bool,
    /// Faded film restored (`BwParams::restore`): per channel, the curve its
    /// densities (a slide's: [`light_density`]) go through first, see
    /// [`fade_curves`].
    pub curves: Option<Vec<Vec<(f32, f32)>>>,
    /// Saturation the restoration adds (to `--saturation`, -1..1).
    pub saturation: f32,
}

impl Analysis {
    /// Scene-linear luminance of samples given as densities per channel.
    fn luminance(&self, dens: &[Vec<f32>]) -> Vec<f32> {
        let ch = dens.len();
        (0..dens[0].len()).into_par_iter().map(|i| luminance(|c| self.linear(c, self.curved(c, dens[c][i])), ch)).collect()
    }

    /// Density `d` of channel `c` through its restoration curve.
    fn curved(&self, c: usize, d: f32) -> f32 {
        match &self.curves {
            Some(k) => curve(&k[c], d),
            None => d,
        }
    }

    /// The density of a scanned transmission `v` of channel `c` (the
    /// scanner's `black` removed), in the space of [`Self::ends`]: above the
    /// base, through the restoration's curve. For a black or white point
    /// picked on a frame.
    pub fn density_of(&self, c: usize, v: f32, black: f32) -> f32 {
        let t = unblack(v, black);
        if self.positive { self.curved(c, light_density(t)) } else { self.curved(c, density(t, self.bases[c])) }
    }

    /// Restored slide: the scene's light of transmission `t` of channel `c`.
    fn slide_scene(&self, c: usize, t: f32) -> f32 {
        if t <= 0.0 { 0.0 } else { 10f32.powf(self.curved(c, light_density(t)) - MAX_D) }
    }

    /// Scene-linear value of channel `c` at density `d` above base: 0 at
    /// the black point, 1 at the white point.
    fn linear(&self, c: usize, d: f32) -> f32 {
        self.linear_fn(c)(d)
    }

    /// [`Self::linear`] for channel `c`, with its constants computed once.
    fn linear_fn(&self, c: usize) -> impl Fn(f32) -> f32 {
        let (d_black, d_white) = self.ends[c];
        let g = self.gammas[c];
        let l_black = 10f32.powf((d_black - d_white) / g);
        let span = (1.0 - l_black).max(1e-6);
        move |d| ((10f32.powf((d - d_white) / g) - l_black) / span).min(MOST_LIGHT)
    }

    /// Scene-linear value of a scanned transmission of channel `c`.
    fn scene_fn(&self, c: usize, black: f32) -> impl Fn(f32) -> f32 + '_ {
        let (positive, base, linear) = (self.positive, self.bases[c], self.linear_fn(c));
        let knots = self.curves.as_ref().map(|k| &k[c][..]);
        move |v| {
            let t = unblack(v, black);
            match (positive, knots) {
                (true, None) => t,
                (false, None) => linear(density(t, base)),
                (true, Some(_)) => self.slide_scene(c, t),
                (false, Some(k)) => linear(curve(k, density(t, base))),
            }
        }
    }

    /// The balances of the shadows and of the highlights of channel `c`, each
    /// channel by its own value, as the layers of a film cross: one over
    /// middle gray (the tones are those of the picture exposed), then both,
    /// as [`tint_row`] takes them. `None`: nothing to do.
    fn tints(&self, c: usize, tone: &Tone) -> Option<(f32, f32, f32)> {
        let (s, h) = if self.bases.len() == 3 { (tone.shadows[c], tone.highlights[c]) } else { (0.0, 0.0) };
        (s != 0.0 || h != 0.0).then(|| (2f32.powf(self.exposure) / tone.key.max(1e-4), s, h))
    }

    /// `then` of each value of the `plane` of channel `c`, made scene-linear
    /// ([`Self::scene_fn`]) and tinted ([`Self::tints`]).
    fn toned(&self, c: usize, plane: &[f32], black: f32, tone: &Tone, then: impl Fn(f32) -> f32 + Sync) -> Vec<f32> {
        let scene = self.scene_fn(c, black);
        let Some((by, s, h)) = self.tints(c, tone) else {
            return plane.par_iter().map(|&v| then(scene(v))).collect();
        };
        let (level, mut out) = (simd::level(), vec![0.0; plane.len()]);
        out.par_chunks_mut(TINT_RUN).zip(plane.par_chunks(TINT_RUN)).for_each(|(out, plane)| {
            out.iter_mut().zip(plane).for_each(|(o, &v)| *o = scene(v));
            tint_row(level, out, by, s, h);
            out.iter_mut().for_each(|v| *v = then(*v));
        });
        out
    }

    /// Scene-linear value of a scanned transmission `v` of channel `c`, as
    /// [`Self::render_scene`] gives it but without exposure nor `balance`.
    pub fn scene_of(&self, c: usize, v: f32, black: f32, tone: &Tone) -> f32 {
        let v = self.scene_fn(c, black)(v);
        self.tints(c, tone).map_or(v, |(by, s, h)| v * tint(v * by, s, h))
    }

    /// The tone of a pixel, 0 (the black point) to 1 (the white point) as the
    /// eye sees it, from its scanned transmissions: neither the exposure nor
    /// the balance moves it. For the masks kept to some tones.
    pub fn tone_fn(&self, black: [f32; 3]) -> impl Fn(&[f32]) -> f32 + Sync + '_ {
        let scenes: Vec<_> = (0..self.bases.len()).map(|c| self.scene_fn(c, if self.bases.len() == 3 { black[c] } else { 0.0 })).collect();
        move |t| srgb_encode(luminance(|c| scenes[c](t[c]), scenes.len()).clamp(0.0, 1.0))
    }

    /// Render one channel of a frame to sRGB-encoded values.
    pub fn render(&self, c: usize, plane: &[f32], black: f32, tone: &Tone) -> Vec<f32> {
        let balance = if self.bases.len() == 3 { tone.balance[c] } else { 0.0 };
        let k = 2f32.powf(self.exposure + balance);
        self.toned(c, plane, black, tone, |v| srgb_encode(shoulder(v * k, tone.shoulder)))
    }

    /// Scene-linear values of channel `c` with the exposure and balance
    /// applied, before the shoulder and the encoding, which [`Self::render`]
    /// adds. For work across the channels (local tone).
    pub fn render_scene(&self, c: usize, plane: &[f32], black: f32, tone: &Tone) -> Vec<f32> {
        let balance = if self.bases.len() == 3 { tone.balance[c] } else { 0.0 };
        let k = 2f32.powf(self.exposure + balance);
        self.toned(c, plane, black, tone, |v| v * k)
    }

    /// Render one channel scene-linear, before the tone curve: 1 at the
    /// white point, with `tone.balance` but without exposure or shoulder
    /// (for raw-like outputs that carry the exposure separately). Values
    /// above 1 (highlights past the white point) are kept.
    pub fn render_linear(&self, c: usize, plane: &[f32], black: f32, tone: &Tone) -> Vec<f32> {
        let balance = if self.bases.len() == 3 { tone.balance[c] } else { 0.0 };
        let k = 2f32.powf(balance);
        self.toned(c, plane, black, tone, |v| (v * k).max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frames::Gray;

    /// The shadows and the highlights balanced apart: middle gray stays, each
    /// end gets its own, whole at 3 stops under and 2.5 over, and no tone
    /// passes another.
    #[test]
    fn samples_repeated_evenly() {
        let plane: Vec<f32> = (0..70).map(|i| 0.1 + i as f32 * 0.01).collect();
        let mut c = Collector::new(&[0.0], 0.0);
        c.add(&[&plane], 10, 7);
        for n in [0, 69, 70, 71, 100, 139, 140, 1000, 12_345] {
            let r = c.repeated(n);
            let to = n.max(70);
            let evenly: Vec<f32> = (0..to).map(|i| plane[i * 70 / to]).collect();
            assert!(r.samples[0] == evenly && r.ranges.len() == 1 && r.ranges[0] == (0..to) && r.bases == c.bases, "{n}");
        }
    }

    #[test]
    fn shadows_and_highlights_have_their_own_balance() {
        assert_eq!((tint(1.0, 1.0, 1.0), tint(0.0, 1.0, 1.0), tint(-0.1, 1.0, 1.0)), (1.0, 1.0, 1.0));
        assert!((tint(0.125, 0.4, -0.2).log2() - 0.4).abs() < 1e-5 && (tint(8.0, 0.4, -0.2).log2() + 0.2).abs() < 1e-5);
        for (s, h) in [(MOST_TINT, -MOST_TINT), (-MOST_TINT, MOST_TINT), (MOST_TINT, MOST_TINT)] {
            let v: Vec<f32> = (0..=800).map(|i| 2f32.powf(i as f32 / 100.0 - 5.0)).map(|x| x * tint(x, s, h)).collect();
            assert!(v.windows(2).all(|p| p[1] > p[0]), "{s} {h}");
        }
        // The same bits at each level, and one value at a time.
        let row: Vec<f32> = (0..1003).map(|i| if i == 7 { 0.0 } else { 2f32.powf(i as f32 / 50.0 - 12.0) }).collect();
        for level in simd::available() {
            let mut got = row.clone();
            tint_row(level, &mut got, 5.5, -0.7, 0.4);
            assert!(got.iter().zip(&row).all(|(g, v)| *g == v * tint(v * 5.5, -0.7, 0.4)), "{level}");
        }
        // A slide: transmission is the scene. Exposed 1 stop up, a gray at
        // 0.09 is the middle one; a DNG has the same tint, without exposure.
        let an = Analysis { bases: vec![1.0; 3], ends: vec![(0.0, 1.0); 3], gammas: vec![1.0; 3], mid_gammas: None, neutral_share: 0.0, exposure: 1.0, positive: true, curves: None, saturation: 0.0 };
        let tone = Tone { shadows: [0.0, -0.5, 0.0], highlights: [0.0, 0.0, 0.3], ..Tone::default() };
        let plane = [0.01, 0.09, 0.6];
        let stops = |render: &dyn Fn(usize, &Tone) -> Vec<f32>, c: usize| -> Vec<f32> { render(c, &tone).iter().zip(render(c, &Tone::default())).map(|(a, b)| (a / b).log2()).collect() };
        for render in [&|c: usize, t: &Tone| an.render_scene(c, &plane, 0.0, t) as Vec<f32>, &|c: usize, t: &Tone| an.render_linear(c, &plane, 0.0, t)] as [&dyn Fn(usize, &Tone) -> Vec<f32>; 2] {
            assert_eq!(stops(render, 0), [0.0; 3]);
            let (g, b) = (stops(render, 1), stops(render, 2));
            assert!((g[0] + 0.5).abs() < 1e-4 && g[1].abs() < 1e-4 && g[2] == 0.0, "{g:?}");
            assert!(b[0] == 0.0 && b[1].abs() < 1e-4 && (b[2] - 0.3).abs() < 1e-4, "{b:?}");
        }
        // A value alone, as a plane longer than a run has it.
        let long: Vec<f32> = (0..TINT_RUN + 5).map(|i| i as f32 / 5000.0).collect();
        let render = an.render_scene(1, &long, 0.0, &tone);
        assert!(long.iter().zip(&render).all(|(&v, r)| an.scene_of(1, v, 0.0, &tone) * 2.0 == *r));
        // Black and white has no balance.
        let bw = Analysis { bases: vec![1.0], ..an };
        assert_eq!(bw.render(0, &plane, 0.0, &tone), bw.render(0, &plane, 0.0, &Tone::default()));
    }

    #[derive(Debug, Clone)]
    struct BwResult {
        /// sRGB-encoded values, 0.0 to 1.0, same layout as the input.
        data: Vec<f32>,
        /// Density above base mapped to black / white.
        d_black: f32,
        d_white: f32,
        /// Exposure applied, in stops (chosen automatically or given).
        exposure: f32,
    }

    fn result(a: &Analysis, c: usize, data: Vec<f32>) -> BwResult {
        BwResult { data, d_black: a.ends[c].0, d_white: a.ends[c].1, exposure: a.exposure }
    }

    /// B&W negative to positive, one frame (see [`Collector`] for a roll).
    fn invert_bw(img: &Gray, p: &BwParams) -> BwResult {
        let mut col = Collector::new(&[0.0], p.inset);
        col.add(&[&img.data], img.width, img.height);
        let a = col.analyze(p, p.base.as_ref().map(std::slice::from_ref));
        result(&a, 0, a.render(0, &img.data, 0.0, &p.tone))
    }

    #[derive(Debug, Clone)]
    struct ColorParams {
        /// Black, white clipping, film contrast and measuring inset, shared by
        /// the three channels. `base` is ignored: see `bases`.
        common: BwParams,
        /// Film base transmission per channel. `None`: estimated per channel.
        bases: Option<[f32; 3]>,
        /// Scanner black level per channel (what the opaque holder reads),
        /// subtracted first.
        black: [f32; 3],
    }

    impl Default for ColorParams {
        fn default() -> Self {
            ColorParams { common: BwParams::default(), bases: None, black: [0.0; 3] }
        }
    }

    /// Color negative to positive, one frame (see [`Collector`] for a roll).
    ///
    /// 1. Each channel: scanner black subtracted, then density above that
    ///    channel's film base, which removes the orange mask.
    /// 2. White and black points from the same pixels in all channels (see
    ///    [`neutral_ends`]), so the brightest highlight and the deepest shadow
    ///    come out neutral. Only pixels measurable in all channels (above 0.002
    ///    after black) count: denser ones are at the scanner's noise floor in
    ///    blue, and per-channel percentiles would chase that noise.
    /// 3. Each channel maps with its own contrast: `film_gamma` scaled by its
    ///    density range over green's. Color negative layers do not share one
    ///    contrast (on Ektar 100 seen by the V850, blue spans 1.6 times red's
    ///    density range), and with a single gamma the midtones turn yellow.
    ///
    /// `planes` are the linear R, G, B transmissions; results are sRGB-encoded.
    fn invert_color(planes: [&[f32]; 3], w: usize, h: usize, p: &ColorParams) -> [BwResult; 3] {
        let mut col = Collector::new(&p.black, p.common.inset);
        col.add(&planes, w, h);
        let a = col.analyze(&p.common, p.bases.as_ref().map(|b| &b[..]));
        std::array::from_fn(|c| result(&a, c, a.render(c, planes[c], p.black[c], &p.common.tone)))
    }

    #[test]
    fn what_should_be_gray_is_made_so() {
        let scene = [0.3, 0.2, 0.1];
        let b = gray_balance(scene, [0.0; 3]).unwrap();
        let made: Vec<f32> = scene.iter().zip(b).map(|(v, b)| v * 2f32.powf(b)).collect();
        let y = 0.2126 * 0.3 + 0.7152 * 0.2 + 0.0722 * 0.1;
        assert!(made.iter().all(|v| (v - y).abs() < 1e-5), "{made:?}");
        // Picked again, it stays.
        let again = gray_balance(scene, b).unwrap();
        assert!(again.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5));
        assert_eq!(gray_balance([0.3, 0.2, 0.0], [0.0; 3]), None);
        assert_eq!(gray_balance([0.9, 0.2, 0.01], [0.0; 3]), None);
    }

    /// Points and a film gamma that make no sense: still a picture, each
    /// value finite before the filters.
    #[test]
    fn no_infinite_light() {
        let img: Vec<f32> = (1..=4000).map(|i| i as f32 / 4000.0).collect();
        let p = BwParams { film_gamma: 1e-6, black_point: Some(vec![0.1]), white_point: Some(vec![0.2]), inset: 0.0, ..BwParams::default() };
        let mut col = Collector::new(&[0.0], p.inset);
        col.add(&[&img], 80, 50);
        let a = col.analyze(&p, None);
        let light = a.render_scene(0, &img, 0.0, &p.tone);
        assert!(light.iter().all(|v| v.is_finite()) && light.iter().any(|&v| v > 1.0));
    }

    /// Slides: brighter stays brighter and colors keep their ratios; the
    /// roll's brightest parts come near white.
    #[test]
    fn slides_are_exposed_not_inverted() {
        let (w, h) = (100, 100);
        let red: Vec<f32> = (0..w * h).map(|i| 0.001 + 0.4 * (i % w) as f32 / w as f32).collect();
        let blue: Vec<f32> = red.iter().map(|v| v / 2.0).collect();
        let p = BwParams { positive: true, inset: 0.0, ..Default::default() };
        let mut col = Collector::new(&[0.0; 3], 0.0);
        col.add(&[&red, &red, &blue], w, h);
        let a = col.analyze(&p, None);
        assert!((1.2..1.6).contains(&a.exposure), "{}", a.exposure);
        let (r, b) = (a.render_scene(0, &red, 0.0, &p.tone), a.render_scene(2, &blue, 0.0, &p.tone));
        assert!(r[..w].windows(2).all(|v| v[1] > v[0]));
        assert!(r.iter().zip(&b).all(|(r, b)| (r / b - 2.0).abs() < 1e-3));
        // The scanner's black level is black.
        assert_eq!(a.render(0, &[0.001], 0.001, &p.tone), [0.0]);
        // Never darkened; a given exposure is kept.
        assert_eq!(slide_stops(&p.tone, &[1.0; 10]), 0.0);
        assert_eq!(slide_stops(&Tone { exposure: Some(-1.0), ..p.tone }, &red), -1.0);
        // A darker frame: its own exposure is brighter than the roll's.
        let dark: Vec<f32> = red.iter().map(|v| v / 1.5).collect();
        col.add(&[&red, &red, &blue], w, h);
        col.add(&[&dark, &dark, &dark], w, h);
        let roll = col.analyze(&p, None);
        assert_eq!(col.adapt(&roll, &p, 1.0), vec![roll.clone(); 3]);
        let mut alone = Collector::new(&[0.0; 3], 0.0);
        alone.add(&[&dark, &dark, &dark], w, h);
        assert!(alone.exposure_on(&roll, &p) > roll.exposure + 0.4);
    }

    /// Densities that a restored layer's curve carries past [`MAX_D`] count
    /// as the densest, in color and in gray.
    #[test]
    fn ends_of_densities_past_the_histogram() {
        let n = 10_000;
        let dens: Vec<f32> = (0..n).map(|i| 5.0 * i as f32 / n as f32).collect();
        let t = vec![0.5; n];
        for ch in [1, 3] {
            let ends = ends_of(&vec![dens.clone(); ch], &vec![t.clone(); ch], &BwParams::default());
            assert!(ends.len() == ch && ends.iter().all(|e| e.0 < 0.1 && e.1 > 3.9), "{ends:?}");
        }
    }

    /// A faded slide, 300 x 100: a gray ramp of the scene from 1/300 to 1
    /// (log), with 10% of colored patches. A layer of density `dens(c, d)`
    /// where the new slide had `d` (its transmission the scene). The scene's
    /// R, G, B per pixel come back too.
    fn faded_slide(dens: impl Fn(usize, f32) -> f32) -> (Vec<Vec<f32>>, Vec<[f32; 3]>) {
        let (w, h) = (300, 100);
        let mut planes: Vec<Vec<f32>> = (0..3).map(|_| Vec::with_capacity(w * h)).collect();
        let mut scene = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let l = 10f32.powf(-2.5 * (1.0 - x as f32 / (w - 1) as f32));
                let rgb = if y < 90 { [l; 3] } else { [l, l * 0.3, l * 0.6] };
                for c in 0..3 {
                    planes[c].push(10f32.powf(-dens(c, -rgb[c].log10())));
                }
                scene.push(rgb);
            }
        }
        (planes, scene)
    }

    /// Worst |log10| of red and blue over green on the gray ramp's middle.
    fn gray_error(a: &Analysis, planes: &[Vec<f32>], tone: &Tone) -> f32 {
        let out: Vec<Vec<f32>> = (0..3).map(|c| a.render_scene(c, &planes[c], 0.0, tone)).collect();
        (0..90 * 300)
            .filter(|i| (60..240).contains(&(i % 300)))
            .map(|i| [0, 2].iter().map(|&c| (out[c][i] / out[1][i]).log10().abs()).fold(0.0, f32::max))
            .fold(0.0, f32::max)
    }

    #[test]
    fn faded_slides_are_restored() {
        // Red (cyan dye) faded most, not in proportion; blue faded and stained.
        let k = [(0.55, 1.15, 0.0), (1.0, 1.0, 0.0), (0.8, 0.9, 0.12)];
        let (planes, _) = faded_slide(|c, d| k[c].0 * d.powf(k[c].1) + k[c].2);
        let mut col = Collector::new(&[0.0; 3], 0.0);
        col.add(&[&planes[0], &planes[1], &planes[2]], 300, 100);
        let tone = Tone { exposure: Some(0.0), ..Tone::default() };
        let p = BwParams { positive: true, tone, ..Default::default() };
        let plain = col.analyze(&p, None);
        assert_eq!((plain.curves.clone(), plain.saturation), (None, 0.0));
        let restored = col.analyze(&BwParams { restore: 1.0, ..p.clone() }, None);
        let (before, after) = (gray_error(&plain, &planes, &tone), gray_error(&restored, &planes, &tone));
        // The colored patches do not vote (they are far from gray).
        assert!(before > 0.4 && after < 0.01, "gray off by {before} before, {after} after");
        // Green, the least faded, is the reference; the colors get livelier.
        let curves = restored.curves.as_ref().unwrap();
        assert!(curves[1].is_empty() && !curves[0].is_empty() && !curves[2].is_empty());
        assert!(restored.saturation > 0.1 && restored.saturation <= RESTORE_SATURATION);
        // Half the strength, about half the way (in log).
        let half = col.analyze(&BwParams { restore: 0.5, ..p.clone() }, None);
        let mid = gray_error(&half, &planes, &tone);
        assert!(mid > after && mid < before, "{mid}");
        // A slide whose layers did not fade is left as it was.
        let (new, _) = faded_slide(|_, d| d);
        let mut col = Collector::new(&[0.0; 3], 0.0);
        col.add(&[&new[0], &new[1], &new[2]], 300, 100);
        let a = col.analyze(&BwParams { restore: 1.0, ..p.clone() }, None);
        assert!(a.saturation < 0.01 && gray_error(&a, &new, &tone) < 0.005, "{} {}", a.saturation, gray_error(&a, &new, &tone));
        // Gray film has nothing to restore.
        let mut gray = Collector::new(&[0.0], 0.0);
        gray.add(&[&planes[1]], 300, 100);
        assert_eq!(gray.analyze(&BwParams { restore: 1.0, ..p.clone() }, None), gray.analyze(&p, None));
    }

    #[test]
    fn restored_slides_each_get_their_own_curves() {
        let fade = |red: f32| faded_slide(move |c, d| if c == 0 { red * d } else { d }).0;
        let (a, b) = (fade(0.5), fade(0.9));
        let mut col = Collector::new(&[0.0; 3], 0.0);
        for f in [&a, &b] {
            col.add(&[&f[0], &f[1], &f[2]], 300, 100);
        }
        let p = BwParams { positive: true, restore: 1.0, ..Default::default() };
        let roll = col.analyze(&p, None);
        let own = col.adapt(&roll, &p, 0.0);
        // The more faded slide's red is taken further down: its red at light
        // density 3 was green's 2 (0.9 faded: 2.9).
        let at = |a: &Analysis| curve(&a.curves.as_ref().unwrap()[0], 3.0);
        assert!(at(&own[0]) < at(&roll) && at(&roll) < at(&own[1]), "{} {} {}", at(&own[0]), at(&roll), at(&own[1]));
        // Without --adapt, the exposure stays the roll's.
        assert!(own.iter().all(|f| f.exposure == roll.exposure));
        // Not restored, nothing changes per frame.
        let plain = BwParams { restore: 0.0, ..p };
        assert_eq!(col.adapt(&col.analyze(&plain, None), &plain, 0.0), vec![col.analyze(&plain, None); 2]);
    }

    #[test]
    fn faded_negatives_are_restored() {
        // A gray scene 0.01..1 on a negative whose layers faded: short and
        // unlike ranges, red bent (its dense end faded most).
        let (img, _) = negative();
        let lift = |c: usize, d: f32| match c {
            0 => 0.08 + 0.45 * (d / 1.3).powf(1.4),
            1 => 0.1 + 0.6 * d / 1.3,
            _ => 0.15 + 0.5 * d / 1.3,
        };
        let planes: Vec<Vec<f32>> = (0..3).map(|c| img.data.iter().map(|&t| 0.8 * 10f32.powf(-lift(c, (0.85 / t).log10()))).collect()).collect();
        let mut col = Collector::new(&[0.0; 3], 0.0);
        col.add(&[&planes[0], &planes[1], &planes[2]], img.width, img.height);
        // Clips of whole columns: the ramp has 200 values.
        let p = BwParams { black_clip: 0.01, white_clip: 0.01, inset: 0.0, ..Default::default() };
        let plain = col.analyze(&p, Some(&[0.8; 3]));
        let restored = col.analyze(&BwParams { restore: 1.0, ..p.clone() }, Some(&[0.8; 3]));
        let tone = Tone { exposure: Some(0.0), ..Tone::default() };
        let error = |a: &Analysis| {
            let out: Vec<Vec<f32>> = (0..3).map(|c| a.render_scene(c, &planes[c], 0.0, &tone)).collect();
            (40..160).map(|i| (out[0][i] / out[1][i]).log10().abs()).fold(0.0, f32::max)
        };
        assert!(error(&restored) < 0.01 && error(&plain) > 0.1, "{} {}", error(&plain), error(&restored));
        // A short range: more contrast, livelier colors.
        assert!(restored.gammas[1] < plain.gammas[1] && restored.saturation > 0.05, "{:?} {}", restored.gammas, restored.saturation);
        assert_eq!((plain.curves.clone(), plain.saturation), (None, 0.0));
        // Frames adapted keep the roll's curves, their end points measured
        // through them.
        col.add(&[&planes[0], &planes[1], &planes[2]], img.width, img.height);
        let roll = col.analyze(&BwParams { restore: 1.0, ..p.clone() }, Some(&[0.8; 3]));
        let a = col.adapt(&roll, &BwParams { restore: 1.0, ..p.clone() }, 1.0);
        assert!(a.iter().all(|f| f.curves == roll.curves && f.ends.iter().zip(&roll.ends).all(|(x, y)| (x.0 - y.0).abs() < 1e-3 && (x.1 - y.1).abs() < 1e-3)));
    }

    #[test]
    fn curves_follow_their_knots_and_go_on_past_them() {
        let k = [(0.0, 0.0), (1.0, 2.0), (2.0, 3.0)];
        assert_eq!([curve(&k, -1.0), curve(&k, 0.5), curve(&k, 1.5), curve(&k, 3.0)], [-2.0, 1.0, 2.5, 4.0]);
        assert_eq!(curve(&[], 1.7), 1.7);
        // Repeated percentiles make no knot; the reference is unchanged.
        let c = fade_curves(&[vec![1.0, 1.0, 2.0], vec![0.5, 1.0, 3.0]], 1, 1.0);
        assert_eq!(c, vec![vec![(1.0, 0.5), (2.0, 3.0)], vec![]]);
        // Nor does a percentile the reference repeats: the curve rises.
        let c = fade_curves(&[vec![1.0, 2.0, 3.0], vec![0.5, 0.5, 2.0]], 1, 1.0);
        assert_eq!(c[0], vec![(1.0, 0.5), (3.0, 2.0)]);
        assert_eq!(fade_curves(&[vec![1.0, 2.0], vec![0.0, 4.0]], 1, 0.5)[0], vec![(1.0, 0.5), (2.0, 3.0)]);
    }

    /// A negative of a scene with luminances 0.01..1 (log ramp), exposed so
    /// that the shadows sit 0.1 above base, gamma 0.6, base 0.85.
    fn negative() -> (Gray, Vec<f32>) {
        negative_of(|t| t)
    }

    /// The negative of a scene from 0.01 to 1 (100:1): `shape` maps the
    /// position across the image (0..1) to the scene's log position (0..1).
    fn negative_of(shape: impl Fn(f32) -> f32) -> (Gray, Vec<f32>) {
        let (w, h) = (200, 100);
        let mut data = Vec::with_capacity(w * h);
        let mut scene = Vec::with_capacity(w * h);
        for _y in 0..h {
            for x in 0..w {
                let l = 10f32.powf(-2.0 + 2.0 * shape(x as f32 / (w - 1) as f32));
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
    fn frames_collected_apart_then_merged_make_the_same_roll() {
        let frames: Vec<Gray> = [0.0, -0.3, 0.2].iter().map(|&shift| negative_of(move |t| (t + shift).clamp(0.0, 1.0) * 0.9).0).collect();
        let mut whole = Collector::new(&[0.0], 0.1);
        let mut merged = Collector::new(&[0.0], 0.1);
        for f in &frames {
            whole.add(&[&f.data], f.width, f.height);
            let mut one = Collector::new(&[0.0], 0.1);
            one.add(&[&f.data], f.width, f.height);
            merged.merge(&one);
        }
        let p = BwParams::default();
        assert_eq!((merged.frames(), &merged.samples, &merged.ranges), (3, &whole.samples, &whole.ranges));
        assert_eq!(merged.analyze(&p, None), whole.analyze(&p, None));
        assert_eq!(merged.adapt(&whole.analyze(&p, None), &p, 1.0), whole.adapt(&whole.analyze(&p, None), &p, 1.0));
    }

    #[test]
    fn ends_set_by_hand_replace_the_measured_ones() {
        let (img, _) = negative();
        let scale = [1.0f32, 0.55, 0.3];
        let planes: Vec<Vec<f32>> = scale.iter().map(|k| img.data.iter().map(|v| v * k).collect()).collect();
        let mut col = Collector::new(&[0.0; 3], 0.0);
        col.add(&[&planes[0], &planes[1], &planes[2]], img.width, img.height);
        let p = BwParams { black_clip: 0.0, white_clip: 0.0, inset: 0.0, ..Default::default() };
        let auto = col.analyze(&p, None);
        // The black alone, one value for all channels: the white stays
        // measured, and so does the exposure.
        let black = col.analyze(&BwParams { black_point: Some(vec![0.3]), ..p.clone() }, None);
        assert!(black.ends.iter().zip(&auto.ends).all(|(b, a)| b.0 == 0.3 && b.1 == a.1), "{:?}", black.ends);
        assert_ne!(black.exposure, 0.0);
        // The white per channel: the contrasts follow it (each channel's
        // range set to green's), and the automatic exposure becomes 0.
        let white = col.analyze(&BwParams { white_point: Some(vec![1.0, 1.1, 1.2]), ..p.clone() }, None);
        assert_eq!(white.ends.iter().map(|e| e.1).collect::<Vec<_>>(), vec![1.0, 1.1, 1.2]);
        assert_eq!(white.exposure, 0.0);
        assert_ne!(white.gammas, auto.gammas);
        // A given exposure stays.
        let given = BwParams { white_point: Some(vec![1.0]), tone: Tone { exposure: Some(0.5), ..Tone::default() }, ..p.clone() };
        assert_eq!(col.analyze(&given, None).exposure, 0.5);
        // A white below the black is held above it.
        let crossed = col.analyze(&BwParams { black_point: Some(vec![0.8]), white_point: Some(vec![0.5]), ..p.clone() }, None);
        assert!(crossed.ends.iter().all(|e| (e.1 - 0.81).abs() < 1e-6));
        // The density of a pixel at the measured white is the white point.
        let t = planes[1][img.width - 1];
        assert!((auto.density_of(1, t, 0.0) - auto.ends[1].1).abs() < 0.01);
    }

    #[test]
    fn adapt_leaves_the_ends_set_by_hand() {
        let mut col = Collector::new(&[0.0], 0.0);
        let frames: Vec<Gray> = [0.0, 0.0, 0.0, -0.75].iter().map(|&shift| negative_of(move |t| (t + shift).max(0.0) * 0.9).0).collect();
        for f in &frames {
            col.add(&[&f.data], f.width, f.height);
        }
        let p = BwParams { white_point: Some(vec![1.2]), ..Default::default() };
        let roll = col.analyze(&p, None);
        let a = col.adapt(&roll, &p, 1.0);
        // The dark frame's black moves (none here, the scene's shadows are
        // the same), its white and exposure do not.
        assert!(a.iter().all(|f| f.ends[0].1 == 1.2 && f.exposure == 0.0), "{:?}", a.iter().map(|f| (f.ends.clone(), f.exposure)).collect::<Vec<_>>());
    }

    /// Auto exposure of `img` with no clipping and no shoulder, and the
    /// scene-linear values it meters (after the black point 0.01).
    #[test]
    fn adapt_moves_frames_around_the_typical_one_within_limits() {
        // Three like frames and a dark one (the scene a stop and a half down).
        let mut col = Collector::new(&[0.0], 0.0);
        let frames: Vec<Gray> = [0.0, 0.0, 0.0, -0.75].iter().map(|&shift| negative_of(move |t| (t + shift).max(0.0) * 0.9).0).collect();
        for f in &frames {
            col.add(&[&f.data], f.width, f.height);
        }
        let p = BwParams::default();
        let roll = col.analyze(&p, None);
        assert_eq!(col.adapt(&roll, &p, 0.0), vec![roll.clone(); 4]);
        let a = col.adapt(&roll, &p, 1.0);
        // The typical frames keep the roll's settings.
        for f in &a[..3] {
            assert!((f.exposure - roll.exposure).abs() < 1e-6 && f.ends == roll.ends);
        }
        // The dark frame is brightened: its white point comes down to its
        // brightest highlight (within the limit); the exposure, the film's
        // base and contrast stay.
        let dark = &a[3];
        let lower = roll.ends[0].1 - dark.ends[0].1;
        assert!(lower > 0.05 && lower <= ADAPT_TONE + 1e-6, "{lower}");
        assert_eq!(dark.exposure, roll.exposure);
        assert_eq!((dark.bases.clone(), dark.gammas.clone()), (roll.bases.clone(), roll.gammas.clone()));
        let mid = |a: &Analysis| a.linear(0, 0.5) * 2f32.powf(a.exposure);
        assert!(mid(dark) > mid(&roll) * 1.2, "{} {}", mid(dark), mid(&roll));
        // Less strength, less of the way (from a sixth, the limit is reached).
        let less = &col.adapt(&roll, &p, 0.1)[3];
        assert!(mid(less) > mid(&roll) && mid(less) < mid(dark));
    }

    #[test]
    fn a_frame_is_metered_on_the_rolls_analysis() {
        let of = |shifts: &[f32]| {
            let mut col = Collector::new(&[0.0], 0.0);
            for &shift in shifts {
                let f = negative_of(move |t| (t + shift).max(0.0) * 0.9).0;
                col.add(&[&f.data], f.width, f.height);
            }
            col
        };
        let p = BwParams::default();
        let roll = of(&[0.0, 0.0, -0.75]).analyze(&p, None);
        // Everything the roll holds: its own exposure, one given or not.
        assert_eq!(of(&[0.0, 0.0, -0.75]).exposure_on(&roll, &p), roll.exposure);
        let given = BwParams { tone: Tone { exposure: Some(3.0), ..p.tone }, ..p.clone() };
        assert_eq!(of(&[0.0, 0.0, -0.75]).exposure_on(&roll, &given), roll.exposure);
        // The dark frame asks for more light than the others.
        assert!(of(&[-0.75]).exposure_on(&roll, &p) > roll.exposure + 0.3 && of(&[0.0]).exposure_on(&roll, &p) <= roll.exposure);
    }

    fn auto_exposure(img: &Gray, scene: &[f32]) -> (f32, Vec<f32>) {
        let no_shoulder = Tone { shoulder: 1.0, ..Tone::default() };
        let r = invert_bw(
            img,
            &BwParams { base: Some(0.85), black_clip: 0.0, white_clip: 0.0, inset: 0.0, tone: no_shoulder, ..Default::default() },
        );
        (r.exposure, scene.iter().map(|l| (l - 0.01) / 0.99).collect())
    }

    #[test]
    fn auto_exposure_puts_the_log_average_at_the_key() {
        // Tones up to 10% of white, and a small white highlight (4%): the
        // key decides.
        let (img, scene) = negative_of(|t| if t < 0.96 { 0.5 * t / 0.96 } else { 1.0 });
        let (exposure, lin) = auto_exposure(&img, &scene);
        let expected = (0.18 / log_average(&lin)).log2();
        assert!((exposure - expected).abs() < 0.05, "{exposure} vs {expected}");
        assert!(exposure > 1.0, "a dark-keyed scene is brightened");
        // Auto exposure is bounded.
        let flat = Gray { width: 10, height: 10, dpi: 100.0, data: vec![0.5; 100] };
        let r = invert_bw(&flat, &BwParams { base: Some(0.85), ..Default::default() });
        assert!(r.exposure <= AUTO_STOPS.1 && r.exposure >= AUTO_STOPS.0);
    }

    #[test]
    fn auto_exposure_keeps_bright_highlights_off_the_shoulder_top() {
        // Even tones from 1% to white: the key alone would push the
        // brightest 5% (90% and up) to 1.6 times the white point.
        let (img, scene) = negative();
        let (exposure, lin) = auto_exposure(&img, &scene);
        let key = (0.18 / log_average(&lin)).log2();
        let p95 = percentile(&lin, HIGHLIGHT_PERCENTILE);
        assert!(key > exposure + 0.2, "the highlights limit it: key {key}, got {exposure}");
        assert!((p95 * 2f32.powf(exposure) - HIGHLIGHT_LEVEL).abs() < 0.02, "p95 {p95} at {exposure} stops");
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

    /// Hue of an RGB triple, in degrees.
    fn hue(c: [f32; 3]) -> f32 {
        let [r, g, b] = c;
        let h = (3f32.sqrt() * (g - b)).atan2(2.0 * r - g - b).to_degrees();
        if h < 0.0 { h + 360.0 } else { h }
    }

    #[test]
    fn the_shoulder_keeps_the_hue_of_bright_colors() {
        // An orange getting brighter: per channel, green catches up with red
        // and the hue drifts to yellow; kept, it stays orange.
        let orange = [1.0, 0.5, 0.1];
        let h0 = hue(orange);
        let mut worst = (0.0f32, 0.0f32);
        for k in 1..40 {
            let v = orange.map(|c| c * k as f32 * 0.1);
            let plain = v.map(|c| shoulder(c, 0.6));
            let kept = shoulder_rgb(v, 0.6, 1.0);
            worst = (worst.0.max((hue(plain) - h0).abs()), worst.1.max((hue(kept) - h0).abs()));
            // Still rolled off: never above 1, top and bottom channels as
            // per channel.
            assert!(kept.iter().all(|&c| (0.0..=1.0).contains(&c)));
            assert_eq!((kept[0], kept[2]), (plain[0], plain[2]));
        }
        assert!(worst.0 > 8.0 && worst.1 < 0.5, "hue drift per channel {}, kept {}", worst.0, worst.1);
        // Half the strength, the middle channel halfway.
        let v = orange.map(|c| c * 2.0);
        let (plain, kept, half) = (v.map(|c| shoulder(c, 0.6)), shoulder_rgb(v, 0.6, 1.0), shoulder_rgb(v, 0.6, 0.5));
        assert!((half[1] - 0.5 * (plain[1] + kept[1])).abs() < 1e-6);
        // Below the knee, grays, no shoulder and strength 0: unchanged.
        for (v, knee, s) in [([0.5, 0.3, 0.1], 0.6, 1.0), ([2.0, 2.0, 2.0], 0.6, 1.0), ([2.0, 1.0, 0.5], 1.0, 1.0), ([2.0, 1.0, 0.5], 0.6, 0.0)] {
            assert_eq!(shoulder_rgb(v, knee, s), v.map(|c| shoulder(c, knee)));
        }
    }

    #[test]
    fn midtone_gammas_find_the_layer_contrasts() {
        // Gray scene, luminance 0.01..1; layers with contrasts 0.5/0.6/0.75
        // and white points at density 1.0/1.2/1.5 above base.
        let truth = [0.5f32, 0.6, 0.75];
        let ends = [(0.0, 1.0), (0.0, 1.2), (0.0, 1.5)];
        let n = 20_000;
        let dens: Vec<Vec<f32>> = (0..3)
            .map(|c| (0..n).map(|i| ends[c].1 + truth[c] * (-2.0 * i as f32 / n as f32)).collect())
            .collect();
        let t = vec![vec![1.0f32; n]; 3];
        // Start 10% off on red and blue.
        let (g, share) = midtone_gammas(&dens, &t, &ends, &[0.55, 0.6, 0.68]);
        for c in 0..3 {
            assert!((g[c] - truth[c]).abs() < 0.01, "{c}: {} vs {}", g[c], truth[c]);
        }
        assert!(share > 0.5);
        // A strongly colored scene (no pixel near gray) changes nothing.
        let colored: Vec<Vec<f32>> = (0..3).map(|c| dens[c].iter().map(|d| d + 0.5 * c as f32).collect()).collect();
        let (g, _) = midtone_gammas(&colored, &t, &ends, &[0.55, 0.6, 0.68]);
        assert_eq!(g, vec![0.55, 0.6, 0.68]);
    }

    #[test]
    fn a_roll_shares_one_rendering() {
        // Two frames of the same film: a dark and a bright one. Analysed as
        // a roll, the same density gives the same output in both.
        let (img, _) = negative();
        let dark: Vec<f32> = img.data.iter().map(|&t| t.max(0.85 * 10f32.powf(-0.7))).collect();
        let p = BwParams { inset: 0.0, ..Default::default() };
        let mut col = Collector::new(&[0.0], p.inset);
        col.add(&[&img.data], img.width, img.height);
        col.add(&[&dark], img.width, img.height);
        assert_eq!(col.frames(), 2);
        let a = col.analyze(&p, None);
        let r1 = a.render(0, &img.data, 0.0, &p.tone);
        let r2 = a.render(0, &dark, 0.0, &p.tone);
        for i in 0..img.width {
            if (img.data[i] - dark[i]).abs() < 1e-7 {
                assert_eq!(r1[i], r2[i]);
            }
        }
        // Each frame on its own would be rendered differently.
        let alone = invert_bw(&Gray { data: dark.clone(), ..img.clone() }, &p);
        assert!(alone.data.iter().zip(&r2).any(|(a, b)| (a - b).abs() > 0.05));
    }

    #[test]
    fn inset_is_bounded() {
        let (img, _) = negative();
        for inset in [0.5, 0.9, -1.0] {
            let mut col = Collector::new(&[0.0], inset);
            col.add(&[&img.data], img.width, img.height);
            assert!(!col.samples[0].is_empty(), "{inset}");
        }
    }

    #[test]
    #[should_panic(expected = "for a 10 x 10 frame")]
    fn planes_must_match_the_size() {
        Collector::new(&[0.0], 0.0).add(&[&[0.5; 99]], 10, 10);
    }

    #[test]
    fn base_estimate_ignores_open_areas() {
        let (mut img, _) = negative();
        for v in img.data.iter_mut().take(500) {
            *v = 1.0;
        }
        let b = base_of(&img.data, |v| v);
        assert!((b - 0.85 * 10f32.powf(-0.1)).abs() < 0.01, "{b}");
    }
}
