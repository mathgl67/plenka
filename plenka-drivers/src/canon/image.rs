// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! From what the sensor read to an image: each line begins with pixels
//! that see no light (the black), then R, G, B by pixel on 14 bits.

use super::holder::COLOR_LINES;
use rayon::prelude::*;

/// What the scanner sent.
pub struct Raw<'a> {
    pub data: &'a [u8],
    /// Pixels of a line, the dark ones first.
    pub dark: usize,
    pub width: usize,
    /// Units (1/4000 inch) from a pixel to the next.
    pub step: u32,
}

impl Raw<'_> {
    fn stride(&self) -> usize {
        (self.dark + self.width) * 3
    }

    fn at(&self, i: usize) -> u16 {
        u16::from_le_bytes([self.data[2 * i], self.data[2 * i + 1]])
    }

    /// The level of each color without light.
    pub fn black(&self) -> [f64; 3] {
        let lines = self.data.len() / 2 / self.stride();
        let n = (lines * self.dark).max(1) as f64;
        std::array::from_fn(|c| (0..lines).flat_map(|y| (0..self.dark).map(move |x| (y, x))).map(|(y, x)| self.at(y * self.stride() + 3 * x + c) as f64).sum::<f64>() / n)
    }

    /// The mean of the light read, in the sensor's levels, all colors together.
    pub fn light(&self) -> f64 {
        let pixels = self.data.len() / 6 / (self.dark + self.width) * self.width;
        let sum: f64 = (0..self.data.len() / 2).filter(|i| i % self.stride() >= 3 * self.dark).map(|i| self.at(i) as f64).sum();
        (sum / pixels.max(1) as f64 - self.black().iter().sum::<f64>()) / 3.0
    }

    /// The lines that the three colors see.
    pub fn lines(&self) -> usize {
        (self.data.len() / 2 / self.stride()).saturating_sub(2 * (COLOR_LINES / self.step) as usize)
    }

    /// The image turned by half a turn, its colors one over the other, on
    /// 16 bits, `gain` over the sensor's 14; `colors`: those kept.
    pub fn turned(&self, gain: f64, colors: &[usize]) -> Vec<u8> {
        let black = self.black();
        let late = (COLOR_LINES / self.step) as usize;
        let (lines, pixel) = (self.lines(), 2 * colors.len());
        let mut out = vec![0; lines * self.width * pixel];
        out.par_chunks_mut((self.width * pixel).max(1)).enumerate().for_each(|(i, line)| {
            let y = lines - 1 - i;
            for (px, x) in line.chunks_exact_mut(pixel).zip((0..self.width).rev()) {
                for (o, &c) in px.as_chunks_mut::<2>().0.iter_mut().zip(colors) {
                    let v = self.at((y + c * late) * self.stride() + 3 * (self.dark + x) + c) as f64;
                    *o = (((v - black[c]) * 4.0 * gain).round().clamp(0.0, 65535.0) as u16).to_le_bytes();
                }
            }
        });
        out
    }
}

/// The most the lamp's light differs from a window to the next: it doubles
/// in the first preview after a cold start.
const LIGHTS: (f64, f64) = (0.25, 4.0);

/// `data`, in color on 16 bits, multiplied to have the light of `like` where
/// they show the same, at `place` of it.
pub fn at_the_light(data: &mut [u8], place: std::ops::RangeFrom<usize>, like: &[u8]) {
    let sum = |d: &[u8]| {
        let mut sum = [0u64; 3];
        for (i, v) in d.as_chunks::<2>().0.iter().enumerate() {
            sum[i % 3] += u16::from_le_bytes(*v) as u64;
        }
        sum
    };
    let (own, like) = (sum(&data[place]), sum(like));
    let gains: [f64; 3] = std::array::from_fn(|c| if own[c] == 0 || like[c] == 0 { 1.0 } else { (like[c] as f64 / own[c] as f64).clamp(LIGHTS.0, LIGHTS.1) });
    for (i, v) in data.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        *v = ((u16::from_le_bytes(*v) as f64 * gains[i % 3]).round().min(65535.0) as u16).to_le_bytes();
    }
}

/// Half the width, in inches, over which the lamp's light is averaged: a
/// scratch along the film is much thinner, and stays.
const LAMP_REACH: f64 = 0.03;
/// Under this part of the best lit column, a column is behind the holder.
const HOLDER: f32 = 0.3;

/// The infrared image `data` (16 bits, `width` pixels a line) as if its lamp
/// lit every column alike: it gives 40 % less in the middle, which the search
/// of the dust would take for the film's.
pub fn even_out(data: &mut [u8], width: usize, dpi: u32) {
    let lines = data.len() / 2 / width.max(1);
    if lines == 0 {
        return;
    }
    let medians: Vec<f32> = (0..width)
        .into_par_iter()
        .map_init(|| Vec::with_capacity(lines), |column, x| {
            column.clear();
            column.extend((0..lines).map(|y| u16::from_le_bytes([data[2 * (y * width + x)], data[2 * (y * width + x) + 1]])));
            *column.select_nth_unstable(lines / 2).1 as f32
        })
        .collect();
    let best = medians.iter().copied().fold(0.0, f32::max);
    let reach = (LAMP_REACH * dpi as f64) as usize;
    let gains: Vec<f32> = (0..width)
        .map(|x| {
            // The median too: the holder's edge or a scratch does not count.
            let mut near: Vec<f32> = medians[x.saturating_sub(reach)..(x + reach + 1).min(width)].iter().copied().filter(|&m| m > HOLDER * best).collect();
            if medians[x] <= HOLDER * best || near.is_empty() {
                return 1.0;
            }
            let k = near.len() / 2;
            best / *near.select_nth_unstable_by(k, f32::total_cmp).1
        })
        .collect();
    data.par_chunks_exact_mut(2 * width).for_each(|line| {
        for (v, gain) in line.as_chunks_mut::<2>().0.iter_mut().zip(&gains) {
            *v = ((u16::from_le_bytes(*v) as f32 * gain).round().min(65535.0) as u16).to_le_bytes();
        }
    });
}

/// How much smaller across the infrared image is, the lens' doing, about this
/// place from the left of the holder, and how many units before the visible
/// one it is along: the same on eleven scans (docs/fs4000.md).
const SMALLER: f64 = 0.00966;
const ABOUT: f64 = 2041.0;
const BEFORE: f64 = 1.6;

/// The infrared image `data` (16 bits, `width` pixels a line, `step` units
/// apart, the first at `left`) laid over the visible one.
pub fn laid_over(data: &[u8], width: usize, step: u32, left: u32) -> Vec<u8> {
    let lines = data.len() / 2 / width.max(1);
    if lines == 0 {
        return Vec::new();
    }
    // Where to read between two pixels: the first, and the second's part.
    let between = |at: f64, n: usize| {
        let at = at.clamp(0.0, (n - 1) as f64);
        let first = (at as usize).min(n.saturating_sub(2));
        (first, (first + 1).min(n - 1), (at - first as f64) as f32)
    };
    let about = (ABOUT - left as f64) / step as f64;
    let across: Vec<_> = (0..width).map(|x| between((x as f64 + SMALLER * about) / (1.0 + SMALLER), width)).collect();
    let mut out = vec![0; data.len()];
    out.par_chunks_mut(2 * width).enumerate().for_each(|(y, line)| {
        let (y0, y1, down) = between(y as f64 - BEFORE / step as f64, lines);
        for (o, &(x0, x1, right)) in line.as_chunks_mut::<2>().0.iter_mut().zip(&across) {
            let at = |x: usize, y: usize| u16::from_le_bytes([data[2 * (y * width + x)], data[2 * (y * width + x) + 1]]) as f32;
            let row = |y: usize| at(x0, y) * (1.0 - right) + at(x1, y) * right;
            *o = ((row(y0) * (1.0 - down) + row(y1) * down).round() as u16).to_le_bytes();
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lamp_evened_out() {
        let (width, lines, dpi) = (400, 50, 500);
        let lamp = |x: usize| 40000.0 - 16000.0 * (-((x as f32 - 200.0) / 80.0).powi(2)).exp();
        let mut data = Vec::new();
        for y in 0..lines {
            for x in 0..width {
                // The holder, a scratch along the film, a speck.
                let t = if x < 20 { 0.01 } else if x == 200 { 0.6 } else if (x, y) == (100, 10) { 0.1 } else { 1.0 };
                data.extend_from_slice(&((lamp(x) * t) as u16).to_le_bytes());
            }
        }
        even_out(&mut data, width, dpi);
        let at = |x: usize, y: usize| u16::from_le_bytes([data[2 * (y * width + x)], data[2 * (y * width + x) + 1]]) as f32 / 40000.0;
        for (x, want) in [(30, 1.0), (150, 1.0), (198, 1.0), (390, 1.0), (200, 0.6), (5, 0.01)] {
            assert!((at(x, 30) - want).abs() < 0.03, "{x}: {}", at(x, 30));
        }
        assert!((at(100, 10) - 0.1).abs() < 0.01);
        even_out(&mut [], 0, dpi);
    }

    #[test]
    fn an_infrared_image_laid_over() {
        // Specks at 2000 dpi where the scans had them: 7 pixels off at the
        // left, 6 at the right, none in the middle.
        let (width, lines) = (2000, 20);
        let mut data = vec![0u8; width * lines * 2];
        for x in [300, 1020, 1700] {
            data[2 * (10 * width + x) + 1] = 0x80;
        }
        let place = |out: &[u8], from: usize, to: usize| {
            let v = |x: usize, y: usize| u16::from_le_bytes([out[2 * (y * width + x)], out[2 * (y * width + x) + 1]]) as f64;
            let all: Vec<_> = (0..lines).flat_map(|y| (from..to).map(move |x| (x, y))).collect();
            let sum: f64 = all.iter().map(|&(x, y)| v(x, y)).sum();
            (all.iter().map(|&(x, y)| v(x, y) * x as f64).sum::<f64>() / sum, all.iter().map(|&(x, y)| v(x, y) * y as f64).sum::<f64>() / sum)
        };
        let out = laid_over(&data, width, 2, 0);
        assert_eq!(out.len(), data.len());
        for (from, to, want) in [(200, 400, 293.0), (900, 1100, 1020.0), (1600, 1800, 1706.6)] {
            let (x, y) = place(&out, from, to);
            assert!((x - want).abs() < 0.6 && (y - 10.8).abs() < 0.1, "{x} {y} for {want}");
        }
        // The same place in a window that begins further.
        let (x, _) = place(&laid_over(&data, width, 2, 2041), 200, 400);
        assert!((x - 302.9).abs() < 0.6, "{x}");
        assert!(laid_over(&[], 0, 2, 0).is_empty());
        assert_eq!(laid_over(&[1, 2], 1, 8, 0), [1, 2]);
    }

    #[test]
    fn colors_put_together_and_turned() {
        // At 4000 / 4 dpi, 2 lines from a color to the next: 6 lines read, 2 seen.
        let (dark, width) = (2, 3);
        let level = |line: i32, x: usize, c: usize| (1000 + 100 * (line - 2 * c as i32) + 10 * x as i32) as u16;
        let mut data = Vec::new();
        for y in 0..6 {
            for x in 0..dark + width {
                for c in 0..3 {
                    let v = if x < dark { 200 + 100 * c as u16 } else { level(y, x - dark, c) };
                    data.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        let raw = Raw { data: &data, dark, width, step: 4 };
        assert_eq!((raw.black(), raw.lines()), ([200.0, 300.0, 400.0], 2));
        let words = |d: Vec<u8>| d.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect::<Vec<_>>();
        let all = words(raw.turned(1.0, &[0, 1, 2]));
        assert_eq!(all.len(), 2 * 3 * 3);
        // The last line's last pixel first, the same light in every color.
        assert_eq!(all[..3], [4 * (1120 - 200), 4 * (1120 - 300), 4 * (1120 - 400)]);
        assert_eq!(all[15..], [4 * 800, 4 * 700, 4 * 600]);
        let red = words(raw.turned(100.0, &[0]));
        assert_eq!((red.len(), red[0]), (6, 65535));
    }
}
