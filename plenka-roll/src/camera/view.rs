// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What the camera's live view shows, made a picture of the film to frame and focus by.

use super::tilt::{Parts, BANDS};
use plenka_drivers::ptp::View;

/// A picture of the live view, to show.
pub struct Seen {
    pub width: usize,
    pub height: usize,
    /// 8 bits.
    pub rgb: Vec<u8>,
    /// The width of what is shown and of the whole picture, in the camera's pixels.
    pub shown: u32,
    pub whole: u32,
    /// How sharp it is, against others of the same subject only.
    pub sharpness: f32,
    /// Each part of it.
    pub(super) parts: Parts,
}

/// The live view made a picture to show, positive or as it is.
pub(super) struct Print {
    pub positive: bool,
    /// What each channel's values become, by the last whole view: a part magnified has not
    /// the film's base nor its densest parts.
    tones: Option<[[u8; 256]; 3]>,
}

impl Print {
    pub fn new(positive: bool) -> Print {
        Print { positive, tones: None }
    }

    /// None: a view that does not read, the next one will.
    pub fn of(&mut self, v: &View) -> Option<Seen> {
        let (width, height, rgb) = crate::import::small_jpeg(&v.jpeg)?;
        let (height, mut rgb) = without_bars(width, height, rgb, v.shown);
        // Its middle: the corners of a lens are softer.
        let sharp = |x, y| sharpness(&rgb, width, height, x, y);
        let (sharpness, parts) = (sharp([0.2, 0.8], [0.2, 0.8]), std::array::from_fn(|p| sharp(BANDS[p % 3], BANDS[p / 3])));
        if v.shown == v.whole || self.tones.is_none() {
            self.tones = Some(tones(&rgb));
        }
        if let Some(t) = self.tones.as_ref().filter(|_| self.positive) {
            rgb.as_chunks_mut::<3>().0.iter_mut().for_each(|p| (0..3).for_each(|c| p[c] = t[c][usize::from(p[c])]));
        }
        Some(Seen { width, height, rgb, shown: v.shown.0, whole: v.whole.0, sharpness, parts })
    }
}

/// The rows of a view that show the picture, `shown` its size: a Fujifilm's is between two
/// black bars, which are not the film's densest parts.
fn without_bars(width: usize, height: usize, mut rgb: Vec<u8>, shown: (u32, u32)) -> (usize, Vec<u8>) {
    let of = (width as f64 * f64::from(shown.1) / f64::from(shown.0.max(1))).round() as usize;
    if of == 0 || of * 100 > height * 97 {
        return (height, rgb);
    }
    // Two rows less at each end: the JPEG blurs the bars into them.
    let (from, rows) = ((height - of) / 2 + 2, of.saturating_sub(4).max(1));
    rgb.drain(..from * width * 3);
    rgb.truncate(rows * width * 3);
    (rows, rgb)
}

/// The curves that turn a negative seen by the camera (encoded for a screen) into a
/// positive: densities above the film's base, each channel's from its clearest to its
/// densest values. To frame and focus, not to judge the colors.
fn tones(rgb: &[u8]) -> [[u8; 256]; 3] {
    let count = (rgb.len() / 3).max(1);
    std::array::from_fn(|c| {
        let mut n = [0usize; 256];
        rgb.iter().skip(c).step_by(3).for_each(|&v| n[usize::from(v)] += 1);
        let at = |share: f64| {
            let mut sum = 0;
            n.iter().position(|&k| {
                sum += k;
                sum as f64 >= share * count as f64
            }).unwrap_or(255)
        };
        // Densities are straight enough in the logarithm of the encoded values.
        let log = |v: usize| (v.max(1) as f32).ln();
        let (dense, clear) = (log(at(0.005)), log(at(0.995)));
        let range = (clear - dense).max(0.1);
        std::array::from_fn(|v| (((clear - log(v)) / range).clamp(0.0, 1.0) * 255.0).round() as u8)
    })
}

/// The energy of the differences between neighbours, whatever the light, in the part between
/// these shares of the width and of the height.
fn sharpness(rgb: &[u8], w: usize, h: usize, across: [f32; 2], down: [f32; 2]) -> f32 {
    let part = |of: usize, [from, to]: [f32; 2]| (of as f32 * from) as usize..((of as f32 * to) as usize).min(of.saturating_sub(2));
    // The green channel.
    let at = |x: usize, y: usize| f64::from(rgb[(y * w + x) * 3 + 1]);
    let (mut sum, mut squares, mut n) = (0.0, 0.0, 0.0f64);
    for y in part(h, down) {
        for x in part(w, across) {
            // Two pixels apart: less of the noise.
            let (v, dx, dy) = (at(x, y), at(x + 2, y) - at(x, y), at(x, y + 2) - at(x, y));
            sum += v;
            squares += dx * dx + dy * dy;
            n += 1.0;
        }
    }
    let mean = sum / n.max(1.0);
    if mean < 1.0 { 0.0 } else { ((squares / n).sqrt() / mean) as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A film's picture as a camera sees it, sharp or not.
    fn seen_through(blur: usize) -> Vec<u8> {
        let v = |x: usize| if (x / 8).is_multiple_of(2) { 40.0 } else { 200.0 };
        (0..60 * 80).flat_map(|i| {
            let x = i % 80;
            let v = (0..=blur).map(|d| v(x + d)).sum::<f64>() / (blur + 1) as f64;
            [v as u8, (v * 0.7) as u8, (v * 0.4) as u8]
        }).collect()
    }

    #[test]
    fn the_live_view_as_a_positive() {
        let rgb = seen_through(0);
        let t = tones(&rgb);
        // The base black, the densest white, in each channel: the orange mask is gone.
        for (c, share) in [1.0, 0.7, 0.4].into_iter().enumerate() {
            assert_eq!((t[c][(200.0 * share) as usize], t[c][(40.0 * share) as usize]), (0, 255));
            assert!(t[c].windows(2).all(|w| w[0] >= w[1]));
        }
        // All of one value: no division by nothing.
        assert_eq!(tones(&[7; 300])[0][7], 0);
    }

    #[test]
    fn sharper_is_more() {
        const MIDDLE: [f32; 2] = [0.2, 0.8];
        let sharpness = |rgb: &[u8], w, h| sharpness(rgb, w, h, MIDDLE, MIDDLE);
        let of = |blur| sharpness(&seen_through(blur), 80, 60);
        assert!(of(0) > of(2) && of(2) > of(5) && of(5) > 0.0);
        // Not a matter of light.
        let dim: Vec<u8> = seen_through(0).iter().map(|v| v / 2).collect();
        assert!((sharpness(&dim, 80, 60) / of(0) - 1.0).abs() < 0.03);
        assert_eq!(sharpness(&[0; 12], 2, 2), 0.0);
    }

    #[test]
    fn black_bars_are_left_out() {
        let rgb: Vec<u8> = (0..480).flat_map(|y| [if (27..453).contains(&y) { 90 } else { 0 }; 640 * 3]).collect();
        let (rows, kept) = without_bars(640, 480, rgb.clone(), (6240, 4160));
        assert_eq!((rows, kept.len()), (423, 423 * 640 * 3));
        assert!(kept.iter().all(|&v| v == 90));
        // A Nikon's, magnified or not.
        assert_eq!(without_bars(640, 480, rgb.clone(), (640, 480)).0, 480);
        assert_eq!(without_bars(640, 424, rgb[..640 * 424 * 3].to_vec(), (6016, 4016)).0, 424);
        assert_eq!(without_bars(2, 2, vec![0; 12], (0, 0)).0, 2);
    }
}
