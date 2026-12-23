// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The V600's calibration, which the computer does before each pass: how
//! long to light, the analog gains and offsets, and the shading table.
//! Found on the USB captures (`docs/v600.md`): the computations only, the
//! exchanges are in `job`.

use super::sensor::{gain, gain_code};
use crate::{Error, Result};

/// The level wanted for the brightest pixels of the lamp alone, on 8 bits.
const BRIGHT: f64 = 226.0;

/// The brightest level of each color in a read of a few 8-bit lines: the
/// mean of the lines' highest samples, without its decimals.
pub fn bright_levels(rgb: &[u8], width: usize) -> [f64; 3] {
    let lines = rgb.len() / (width * 3);
    std::array::from_fn(|c| {
        let highest = |line: &[u8]| line.iter().skip(c).step_by(3).copied().max().unwrap_or(0) as usize;
        (rgb.chunks_exact(width * 3).map(highest).sum::<usize>() / lines.max(1)) as f64
    })
}

/// The lamp's time after a read of one color's brightest level: the same
/// when it is right, else in proportion. A saturated level takes steps.
pub fn next_light(time: u32, level: f64) -> u32 {
    if (level - BRIGHT).abs() <= 8.0 {
        return time;
    }
    (time as f64 * BRIGHT / level.max(1.0)) as u32
}

/// Lamp times a V600 in order needs, with room around those seen from
/// `first`, the search's first one (2783 to 4264 from 4000, 1361 to 2092
/// from 1500): others mean something is in the light or the lamp is
/// failing.
pub fn check_light(time: u32, first: u32) -> Result<()> {
    if (first * 45 / 100..=first * 3 / 2).contains(&time) {
        return Ok(());
    }
    Err(Error::Protocol(format!("the lamp would have to light {time} ticks: is the film area clear? Nothing may cover its calibration area")))
}

/// The search of the analog offsets on the sensor's covered pixels.
#[derive(Debug, Clone)]
pub struct Offsets {
    pub codes: [u16; 3],
    done: [bool; 3],
    step: u16,
}

impl Default for Offsets {
    fn default() -> Self {
        Offsets { codes: [0x8000; 3], done: [false; 3], step: 0x4000 }
    }
}

impl Offsets {
    /// Dark levels to reach, above the zero where samples are cut.
    const WANTED: std::ops::RangeInclusive<f64> = 1000.0..=1500.0;

    /// Take the `dark` levels read with [`Offsets::codes`]: true when all
    /// are right, else the codes changed and have to be read again.
    pub fn read(&mut self, dark: [f64; 3]) -> Result<bool> {
        for c in 0..3 {
            if self.done[c] || Self::WANTED.contains(&dark[c]) {
                self.done[c] = true;
            } else if dark[c] < *Self::WANTED.start() {
                self.codes[c] = self.codes[c].saturating_add(self.step);
            } else {
                self.codes[c] -= self.step;
            }
        }
        if self.done == [true; 3] {
            return Ok(true);
        }
        self.step /= 2;
        if self.step < 0x40 {
            return Err(Error::Protocol(format!("the sensor's dark levels cannot be set ({dark:.0?})")));
        }
        Ok(false)
    }
}

/// The infrared pass has no lamp time to set, its gains follow the light
/// instead: the codes after a read of the brightest `levels` with `codes`.
pub fn infrared_gains(codes: [u8; 3], levels: [f64; 3]) -> [u8; 3] {
    std::array::from_fn(|c| {
        if (221.0..=235.0).contains(&levels[c]) {
            return codes[c];
        }
        gain_code(gain(codes[c]) * 227.5 / levels[c].max(1.0))
    })
}

/// The gains of the white read: the three colors alike, each with its own
/// exposure.
pub const WHITE_GAINS: [u8; 3] = [0x10, 0x11, 0x11];

/// The gains the light of slides and B&W film is searched with.
pub const NEUTRAL_GAINS: [u8; 3] = [0x1C, 0x17, 0x13];

/// The lamp's time for slides and B&W film, from the one that gives red its
/// level with [`NEUTRAL_GAINS`]: 2432 for 3324, 2440 for 3338 in the
/// captures, 1280 for 1637 in the previews.
pub fn dimmed(red: u32, preview: bool) -> u32 {
    let t = red as f64 * if preview { 0.782 } else { 0.7312 };
    (t / 8.0).round() as u32 * 8
}

/// How much more than red's the image's green and blue are amplified, for
/// the mask of color negatives: measured on the captures of two programs,
/// all done with this film type.
const NEGATIVE: [f64; 3] = [1.0, 1.958, 2.822];

/// The image's gains, all colors being lit for red's time, and for each
/// color what its white level is worth against that of [`NEGATIVE`]
/// (codes are whole: up to 2 % under).
pub fn image_gains(lights: [u32; 3]) -> ([u8; 3], [f64; 3]) {
    let mut codes = WHITE_GAINS;
    let mut balance = [1.0; 3];
    for c in 1..3 {
        let light = lights[0] as f64 / lights[c] as f64;
        codes[c] = gain_code(NEGATIVE[c] * gain(WHITE_GAINS[c]) / light);
        balance[c] = light * gain(codes[c]) / gain(WHITE_GAINS[c]) / NEGATIVE[c];
    }
    (codes, balance)
}

/// The mean of each sample over the lines of a 16-bit RGB read.
pub fn columns(data: &[u8], width: usize) -> Vec<[f64; 3]> {
    let row = width * 6;
    let lines = (data.len() / row).max(1) as f64;
    let mut sums = vec![[0u64; 3]; width];
    for line in data.chunks_exact(row) {
        for (s, p) in sums.iter_mut().zip(line.as_chunks::<6>().0) {
            for c in 0..3 {
                s[c] += u16::from_le_bytes([p[2 * c], p[2 * c + 1]]) as u64;
            }
        }
    }
    sums.into_iter().map(|s| s.map(|v| v as f64 / lines)).collect()
}

/// The mean of each color over all the samples.
pub fn mean(columns: &[[f64; 3]]) -> [f64; 3] {
    std::array::from_fn(|c| columns.iter().map(|p| p[c]).sum::<f64>() / columns.len().max(1) as f64)
}

/// `1E 42`: the levels the samples are measured from: white for each
/// color, dark for each color and parity of the column.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Levels {
    pub white: [u16; 3],
    pub dark: [[u16; 2]; 3],
}

impl Levels {
    /// Dark levels alone, for the white read: from a read whose first
    /// sensor pixel is even, for one that starts at `start`.
    pub fn dark(covered: &[[f64; 3]], start: u16) -> Self {
        let dark = std::array::from_fn(|c| {
            std::array::from_fn(|column| {
                let odd = (column + start as usize) % 2;
                let (n, sum) = covered.iter().skip(odd).step_by(2).fold((0, 0.0), |(n, s), p| (n + 1, s + p[c]));
                (sum / n.max(1) as f64) as u16
            })
        });
        Levels { white: [0; 3], dark }
    }

    /// [`Levels::dark`] for the preview.
    pub fn dark_coarse(covered: &[[f64; 3]]) -> Self {
        let m = mean(covered);
        Levels { white: [0; 3], dark: m.map(|v| [v as u16; 2]) }
    }

    pub fn to_bytes(self) -> [u8; 24] {
        let mut b = [0; 24];
        let all = self.white.into_iter().chain(self.dark.into_iter().flatten());
        for (d, v) in b.as_chunks_mut::<2>().0.iter_mut().zip(all) {
            d.copy_from_slice(&v.to_le_bytes());
        }
        b
    }
}

/// The white level of each sample: the read moves over the calibration
/// area, and the highest mean of 8 lines leaves out the dust seen by the
/// others.
pub fn white_columns(data: &[u8], width: usize) -> Vec<[f64; 3]> {
    let mut best = vec![[0.0; 3]; width];
    for lines in data.chunks_exact(width * 6 * 8) {
        for (b, m) in best.iter_mut().zip(columns(lines, width)) {
            for c in 0..3 {
                b[c] = f64::max(b[c], m[c]);
            }
        }
    }
    best
}

/// The shading table (type 6) and the levels it counts from: for each
/// sample a word, its white level above [`Levels::white`] in steps of
/// the number given back, and its dark level above [`Levels::dark`] in the low
/// `dark_bits` (5, or 8 at 6400 dpi). The step is the finest the whole line fits in, as in the
/// captures. `used`: columns asked for, the others are padding and get 0.
/// `coarse`: the preview's, odd and even columns alike.
pub fn shading(white: &[[f64; 3]], dark: &[[f64; 3]], balance: [f64; 3], used: usize, coarse: bool, dark_bits: u32) -> Result<(Levels, u8, Vec<u8>)> {
    let (most_white, most_dark) = ((0xFFFFu32 >> dark_bits) as f64, ((1u32 << dark_bits) - 1) as f64);
    let n = white.len();
    let used = used.min(n);
    if dark.len() != n || used < 32 {
        return Err(Error::Protocol(format!("calibration reads of {n} and {} pixels", dark.len())));
    }
    let mut levels = Levels::default();
    let mut words = vec![0u16; n * 3];
    let above = (0..3).map(|c| {
        let w = || white[..used].iter().map(|p| p[c] * balance[c]);
        w().fold(0.0, f64::max) - w().fold(f64::MAX, f64::min).floor()
    });
    let above = above.fold(0.0, f64::max);
    let white_step = [2u8, 4, 8, 16, 32, 64, 128].into_iter().find(|&s| (above / s as f64).round() <= most_white).unwrap_or(128);
    for c in 0..3 {
        let w: Vec<f64> = white[..used].iter().map(|p| p[c] * balance[c]).collect();
        let lowest = w.iter().copied().fold(f64::MAX, f64::min);
        let d = smooth_dark(dark, c, if dark_bits > 5 { 4 } else { 2 });
        // A dead or covered pixel would put the others out of reach.
        let mean_white = w.iter().sum::<f64>() / used as f64;
        if lowest < 20000.0 || mean_white > 64000.0 {
            return Err(Error::Protocol(format!("the white read is wrong (from {lowest:.0}, {mean_white:.0} on average): is the calibration area clear?")));
        }
        levels.white[c] = lowest as u16;
        for (parity, level) in levels.dark[c].iter_mut().enumerate() {
            let least = d.iter().skip(parity).step_by(2).copied().fold(f64::MAX, f64::min);
            if least > 6000.0 {
                return Err(Error::Protocol(format!("the dark read is wrong ({least:.0}): is light getting in?")));
            }
            *level = least as u16;
        }
        if coarse {
            levels.dark[c] = [levels.dark[c][0].min(levels.dark[c][1]); 2];
        }
        for x in 0..used {
            let hi = ((w[x] - levels.white[c] as f64) / white_step as f64).round().clamp(0.0, most_white) as u16;
            let lo = (d[x] - levels.dark[c][x % 2] as f64).round().clamp(0.0, most_dark) as u16;
            words[3 * x + c] = hi << dark_bits | lo;
        }
    }
    Ok((levels, white_step, words.iter().flat_map(|v| v.to_le_bytes()).collect()))
}

/// The dark level along the line, for each kind of pixel apart (`kinds`:
/// odd and even ones, or four at 6400 dpi): what differs from one
/// pixel to the next is noise (two halves of a read do not agree on it).
fn smooth_dark(dark: &[[f64; 3]], c: usize, kinds: isize) -> Vec<f64> {
    let n = dark.len() as isize;
    (0..n)
        .map(|x| {
            let near = (-10..=10).map(|i| x + kinds * i).filter(|i| (0..n).contains(i));
            let (k, sum) = near.fold((0, 0.0), |(k, s), i| (k + 1, s + dark[i as usize][c]));
            sum / k as f64
        })
        .collect()
}

/// Where the mark is looked for: 68 to 70 in the captures, 72 once on the
/// scanner. A line is 1/200 inch.
pub const MARK_LINES: std::ops::RangeInclusive<usize> = 67..=72;

/// The line of the reference mark's read (150 lines, 8 bits) where green
/// gets dark again: where the sensor's carriage really is.
pub fn find_mark(rgb: &[u8], width: usize) -> Result<usize> {
    let green: Vec<f64> = rgb
        .chunks_exact(width * 3)
        .map(|l| l.iter().skip(1).step_by(3).map(|&v| v as f64).sum::<f64>() / width as f64)
        .collect();
    let edge = green.iter().skip(40).position(|&v| v < 128.0).map(|i| i + 40);
    match edge {
        Some(line) if MARK_LINES.contains(&line) && green[40] > 200.0 => Ok(line),
        _ => Err(Error::Protocol(format!("the scanner's reference mark is not where expected (line {edge:?})"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The searches of the captures, with the levels they read.
    #[test]
    fn lamp_times_as_captured() {
        assert_eq!(next_light(4000, 255.0), 3545);
        assert_eq!(next_light(3545, 255.0), 3141);
        // Green, then blue in the eight passes.
        assert_eq!(next_light(3141, 255.0), 2783);
        for (level, time) in [(254.0, 2794), (252.0, 2816), (251.0, 2828), (250.0, 2839)] {
            assert_eq!(next_light(3141, level), time);
        }
        assert_eq!(next_light(2783, 232.0), 2783, "right");
        for (level, time) in [(214.0, 4224), (213.0, 4244), (212.0, 4264)] {
            assert_eq!(next_light(4000, level), time, "red");
        }
        assert!(check_light(4264, 4000).is_ok() && check_light(2783, 4000).is_ok());
        assert!(check_light(900, 4000).is_err() && check_light(9000, 4000).is_err());
    }

    #[test]
    fn bright_levels_are_the_lines_highest() {
        // Lines up to 214, 214, 214 and 215 in red: 214, as captured.
        let mut rgb = vec![200u8; 4 * 2000 * 3];
        for (line, v) in [214, 214, 214, 215].into_iter().enumerate() {
            rgb[(line * 2000 + 500 * line) * 3] = v;
        }
        assert_eq!(bright_levels(&rgb, 2000), [214.0, 200.0, 200.0]);
        assert_eq!(bright_levels(&[255; 4 * 100 * 3], 100), [255.0; 3]);
    }

    #[test]
    fn offsets_as_captured() {
        // VueScan's second pass, then its infrared pass.
        let rgb: &[([f64; 3], [u16; 3])] = &[
            ([1.2, 0.0, 336.2], [0xC000; 3]),
            ([5425.6, 5268.4, 5793.3], [0xA000; 3]),
            ([2833.1, 2651.2, 3151.2], [0x9000; 3]),
            ([1544.1, 1329.5, 1835.1], [0x8800, 0x9000, 0x8800]),
            ([897.9, 1327.8, 1160.0], [0x8C00, 0x9000, 0x8800]),
            ([1219.8, 1331.8, 1162.7], [0x8C00, 0x9000, 0x8800]),
        ];
        let infrared: &[([f64; 3], [u16; 3])] = &[
            ([43.2, 0.0, 413.6], [0xC000; 3]),
            ([4418.2, 4752.9, 4869.2], [0xA000; 3]),
            ([2342.3, 2415.9, 2691.8], [0x9000; 3]),
            ([1310.0, 1243.9, 1608.6], [0x9000, 0x9000, 0x8800]),
            ([1303.2, 1240.4, 1059.5], [0x9000, 0x9000, 0x8800]),
        ];
        for pass in [rgb, infrared] {
            let mut o = Offsets::default();
            for (i, (dark, codes)) in pass.iter().enumerate() {
                assert_eq!(o.read(*dark).unwrap(), i + 1 == pass.len(), "read {i}");
                assert_eq!(o.codes, *codes, "read {i}");
            }
        }
        let mut stuck = Offsets::default();
        assert!((0..12).any(|_| stuck.read([0.0; 3]).is_err()), "a search without an end stops");
    }

    /// Lamp times and gains of the 8 RGB passes.
    #[test]
    fn image_gains_as_captured() {
        for (lights, codes, balance) in [
            ([4224, 2783, 2783], [0x10, 0x1E, 0x2C], [1.0, 0.9960, 0.9971]),
            ([4244, 2783, 2794], [0x10, 0x1D, 0x2C], [1.0, 0.9775, 0.9972]),
            ([4244, 2783, 2816], [0x10, 0x1D, 0x2C], [1.0, 0.9775, 0.9902]),
            ([4264, 2783, 2828], [0x10, 0x1D, 0x2C], [1.0, 0.9823, 0.9902]),
            ([4264, 2783, 2839], [0x10, 0x1D, 0x2C], [1.0, 0.9823, 0.9872]),
        ] {
            let (c, b) = image_gains(lights);
            assert_eq!(c, codes, "{lights:?}");
            for i in 1..3 {
                assert!((b[i] - balance[i]).abs() < 0.002, "{lights:?}: {b:?}");
            }
        }
    }

    #[test]
    fn infrared_gains_as_captured() {
        for (levels, codes) in [
            ([220.0, 195.0, 212.0], [2, 10, 5]),
            ([218.0, 193.0, 210.0], [3, 11, 5]),
            ([217.0, 192.0, 209.0], [3, 11, 6]),
        ] {
            assert_eq!(infrared_gains([0; 3], levels), codes);
        }
        assert_eq!(infrared_gains([15, 22, 17], [227.0, 227.5, 226.0]), [15, 22, 17], "already right");
    }

    #[test]
    fn shading_gives_the_levels_back() {
        let n = 64;
        let white: Vec<[f64; 3]> = (0..n).map(|x| [50000.0 + 40.0 * x as f64, 52000.0, 51000.0]).collect();
        let dark: Vec<[f64; 3]> = (0..n).map(|x| [1200.0 + 50.0 * (x % 2) as f64, 1600.0, 1900.0]).collect();
        let (l, step, table) = shading(&white, &dark, [1.0; 3], 60, false, 5).unwrap();
        assert_eq!(table.len(), n * 6);
        assert_eq!(l.dark, [[1200, 1250], [1600; 2], [1900; 2]]);
        let word = |x: usize, c: usize| u16::from_le_bytes([table[6 * x + 2 * c], table[6 * x + 2 * c + 1]]);
        for (x, p) in white.iter().enumerate().take(60) {
            let w = l.white[0] as f64 + step as f64 * (word(x, 0) >> 5) as f64;
            assert!((w - p[0]).abs() <= 5.0);
        }
        assert_eq!(word(61, 0), 0, "padding");
        assert!(shading(&vec![[3000.0; 3]; n], &dark, [1.0; 3], 60, false, 5).is_err(), "no light");
        assert!(shading(&white, &white, [1.0; 3], 60, false, 5).is_err(), "light in the dark read");
    }

    #[test]
    fn dust_on_some_lines_does_not_lower_the_white() {
        let line = |v: u16| v.to_le_bytes().repeat(3);
        // Two pixels, the second covered but for the last 8 lines.
        let data: Vec<u8> = (0..32).flat_map(|y| [line(50000), line(if y < 24 { 30000 } else { 49000 })].concat()).collect();
        assert_eq!(white_columns(&data, 2), [[50000.0; 3], [49000.0; 3]]);
    }

    #[test]
    fn dark_levels_follow_the_columns_parity() {
        let covered: Vec<[f64; 3]> = (0..96).map(|x| [if x % 2 == 0 { 995.2 } else { 938.5 }; 3]).collect();
        assert_eq!(Levels::dark(&covered, 7301).dark[0], [938, 995]);
        assert_eq!(Levels::dark(&covered, 7224).dark[0], [995, 938]);
        assert_eq!(Levels::dark(&covered, 7301).to_bytes()[6..10], [0xAA, 3, 0xE3, 3]);
    }

    #[test]
    fn the_mark_is_found_or_the_scan_stops() {
        let read = |edge: usize| -> Vec<u8> { (0..150).flat_map(|y| vec![if (10..edge).contains(&y) { 255 } else { 60 }; 30]).collect() };
        assert_eq!(find_mark(&read(69), 10).unwrap(), 69);
        assert!(find_mark(&read(90), 10).is_err());
        assert!(find_mark(&vec![60; 4500], 10).is_err());
        assert!(find_mark(&vec![255; 4500], 10).is_err());
    }
}
