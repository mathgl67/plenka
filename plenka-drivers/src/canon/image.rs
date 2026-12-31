// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! From what the sensor read to an image: each line begins with pixels
//! that see no light (the black), then R, G, B by pixel on 14 bits.

use super::holder::COLOR_LINES;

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

    /// The lines that the three colors see.
    pub fn lines(&self) -> usize {
        (self.data.len() / 2 / self.stride()).saturating_sub(2 * (COLOR_LINES / self.step) as usize)
    }

    /// The image turned by half a turn, its colors one over the other, on
    /// 16 bits, `gain` over the sensor's 14; `colors`: those kept.
    pub fn turned(&self, gain: f64, colors: &[usize]) -> Vec<u8> {
        let black = self.black();
        let late = (COLOR_LINES / self.step) as usize;
        let mut out = Vec::with_capacity(self.lines() * self.width * colors.len() * 2);
        for y in (0..self.lines()).rev() {
            for x in (0..self.width).rev() {
                for &c in colors {
                    let v = self.at((y + c * late) * self.stride() + 3 * (self.dark + x) + c) as f64;
                    let v = ((v - black[c]) * 4.0 * gain).round().clamp(0.0, 65535.0) as u16;
                    out.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        out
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
    let mut column = Vec::with_capacity(lines);
    let medians: Vec<f32> = (0..width)
        .map(|x| {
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
    for line in data.chunks_exact_mut(2 * width) {
        for (v, gain) in line.as_chunks_mut::<2>().0.iter_mut().zip(&gains) {
            *v = ((u16::from_le_bytes(*v) as f32 * gain).round().min(65535.0) as u16).to_le_bytes();
        }
    }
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
