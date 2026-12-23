// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The V600's raw image: blocks with a trailer, and samples of one output
//! line spread over many lines read. Measured on USB captures
//! (`docs/v600.md`).

use crate::{Error, Result};

/// Bytes after each block: `02`, the block's size (u32), `00 80 00`.
pub const TRAILER: usize = 8;

/// The image without its blocks' trailers. `block` is the size of a full
/// block, without its trailer; the last one may be shorter.
pub fn strip_trailers(data: &[u8], block: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len());
    for b in data.chunks(block + TRAILER) {
        let Some(n) = b.len().checked_sub(TRAILER) else {
            return Err(Error::Protocol(format!("image block of {} bytes", b.len())));
        };
        let (pixels, t) = b.split_at(n);
        if t[0] != 0x02 || u32::from_le_bytes([t[1], t[2], t[3], t[4]]) as usize != n {
            return Err(Error::Protocol(format!("image block of {n} bytes ends with {}", t.escape_ascii())));
        }
        out.extend_from_slice(pixels);
    }
    Ok(out)
}

/// How far apart, in lines read, the sensor's rows see the film.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineOffsets {
    /// From blue to green, and from green to red.
    pub color: usize,
    /// From the sensor's even pixels to its odd ones.
    pub stagger: usize,
    /// At 6400 dpi, from the pixels 2 and 3 of each four to 0 and 1.
    pub fine: usize,
}

impl LineOffsets {
    /// Measured on the captures at these resolutions only: no guess for
    /// the others.
    pub fn at(x_resolution: u32, y_resolution: u32) -> Result<Self> {
        let y = y_resolution as usize;
        let stagger = match (x_resolution, y_resolution) {
            (400, 400) => 0,
            (3200, 1600 | 3200) => y / 400,
            (6400, 6400) => return Ok(LineOffsets { color: 160, stagger: 80, fine: 16 }),
            _ => return Err(Error::Invalid(format!("{x_resolution} x {y_resolution} dpi is not known yet on this scanner"))),
        };
        Ok(LineOffsets { color: y / 40, stagger, fine: 0 })
    }

    /// Lines to read more than the image has.
    pub fn extra_lines(self) -> usize {
        2 * self.color + self.stagger + self.fine
    }
}

/// Put the samples of `raw` (16-bit RGB, `width` pixels a line, as read)
/// back on their lines: [`LineOffsets::extra_lines`] fewer come out.
/// `first_pixel` is the sensor pixel of the first column: it says which
/// columns are late.
pub fn realign(raw: &[u8], width: usize, first_pixel: usize, o: LineOffsets) -> Result<Vec<u8>> {
    let row = width * 6;
    if row == 0 || !raw.len().is_multiple_of(row) || raw.len() / row <= o.extra_lines() {
        return Err(Error::Protocol(format!("{} bytes are not an image {width} pixels wide", raw.len())));
    }
    let height = raw.len() / row - o.extra_lines();
    let mut out = vec![0; height * row];
    for (y, line) in out.chunks_exact_mut(row).enumerate() {
        for (c, late) in [2 * o.color, o.color, 0].into_iter().enumerate() {
            for pixel in 0..4 {
                // The columns of this pixel of each four on the sensor.
                let start = (pixel + 4 - first_pixel % 4) % 4;
                let from = (y + late + pixel % 2 * o.stagger + usize::from(pixel < 2) * o.fine) * row;
                let source = &raw[from..from + row];
                for x in (start..width).step_by(4) {
                    let i = x * 6 + c * 2;
                    line[i..i + 2].copy_from_slice(&source[i..i + 2]);
                }
            }
        }
    }
    Ok(out)
}

/// The lens makes the infrared image wider than the visible one: what a
/// sensor pixel (`Place::pixel`) sees in visible light is on this one in
/// infrared. Measured on captured pairs of passes, within a pixel.
pub fn infrared_pixel(visible: f64) -> f64 {
    visible + 0.00767 * (visible - 14471.0)
}

/// The sensor pixels (`Place::pixel`) a visible and an infrared image
/// start at.
#[derive(Debug, Clone, Copy)]
pub struct Starts {
    pub visible: usize,
    pub infrared: usize,
}

/// One channel (16-bit) of the infrared image, `from` pixels wide, put on
/// the columns of a visible one `width` wide; each line is interpolated.
pub fn infrared_columns(rgb: &[u8], from: usize, width: usize, at: Starts, channel: usize) -> Vec<u16> {
    let columns: Vec<(usize, f32)> = (0..width)
        .map(|x| {
            let p = (infrared_pixel((at.visible + x) as f64) - at.infrared as f64).clamp(0.0, (from - 2) as f64);
            (p as usize, p.fract() as f32)
        })
        .collect();
    let mut out = Vec::with_capacity(rgb.len() / (from * 6) * width);
    for line in rgb.chunks_exact(from * 6) {
        let v = |x: usize| u16::from_le_bytes([line[6 * x + 2 * channel], line[6 * x + 2 * channel + 1]]) as f32;
        out.extend(columns.iter().map(|&(x, t)| (v(x) * (1.0 - t) + v(x + 1) * t).round() as u16));
    }
    out
}

/// Lines from the visible image down to the infrared one, looked for this
/// far both ways.
const FARTHEST_SHIFT: isize = 12;
/// When the film has nothing to compare: the middle of those seen, -2 to -7.
const USUAL_SHIFT: isize = -4;

/// How many lines lower the infrared pass saw what the visible one did:
/// each stops its carriage where it can. Found on the edges both have
/// (dust, scratches, the frame's border).
pub fn line_shift(visible: &[u16], infrared: &[u16], width: usize) -> isize {
    let height = visible.len() / width;
    let margin = FARTHEST_SHIFT as usize + 1;
    if width < 8 || height < 4 * margin || infrared.len() != visible.len() {
        return USUAL_SHIFT;
    }
    // Vertical differences of the square roots: edges count alike in the
    // dark and in the light; a lone speck must not decide for all.
    let edges = |p: &[u16], y: usize, x: usize| -> f32 {
        let v = |y: usize| (p[y * width + x] as f32).sqrt();
        (v(y + 1) - v(y - 1)).abs().min(40.0)
    };
    // About half a million places, enough for a shift of the whole image.
    let step = (((height * width) as f64 / 5e5).sqrt() as usize).max(1);
    let places: Vec<(usize, usize)> =
        (margin..height - margin).step_by(step).flat_map(|y| (y % 3..width).step_by(step).map(move |x| (y, x))).collect();
    let n = places.len() as f32;
    let a: Vec<f32> = places.iter().map(|&(y, x)| edges(visible, y, x)).collect();
    let mean = a.iter().sum::<f32>() / n;
    let spread = a.iter().map(|v| (v - mean).powi(2)).sum::<f32>();
    let score = |s: isize| {
        let b: Vec<f32> = places.iter().map(|&(y, x)| edges(infrared, y.wrapping_add_signed(s), x)).collect();
        let m = b.iter().sum::<f32>() / n;
        let (both, own) = a.iter().zip(&b).fold((0.0, 0.0), |(c, o), (a, b)| (c + (a - mean) * (b - m), o + (b - m).powi(2)));
        both / (spread * own).sqrt().max(1e-6)
    };
    let scores: Vec<(isize, f32)> = (-FARTHEST_SHIFT..=FARTHEST_SHIFT).map(|s| (s, score(s))).collect();
    let best = scores.iter().copied().fold((0, f32::MIN), |b, s| if s.1 > b.1 { s } else { b });
    let others = scores.iter().filter(|s| (s.0 - best.0).abs() > 3).map(|s| s.1).fold(f32::MIN, f32::max);
    // A peak, above what the other shifts give.
    if best.1 > 0.03 && best.1 > 1.5 * others.max(0.0) { best.0 } else { USUAL_SHIFT }
}

/// The image moved up by `shift` lines, its last line repeated (or its
/// first, for a negative shift).
pub fn shift_lines(p: &[u16], width: usize, shift: isize) -> Vec<u16> {
    let height = p.len() / width;
    (0..height)
        .flat_map(|y| {
            let y = (y as isize + shift).clamp(0, height as isize - 1) as usize;
            p[y * width..(y + 1) * width].iter().copied()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Specks both images see, the infrared one wider and lower.
    #[test]
    fn the_infrared_image_is_put_over_the_visible_one() {
        let (w, h) = (900, 400);
        let at = Starts { visible: 16224, infrared: 16230 };
        let dust = |x: f64, y: f64| (0..60).any(|i| {
            let (cx, cy) = ((i * 137 % 880 + 10) as f64, (i * 89 % 380 + 10) as f64);
            (x - cx).powi(2) + (y - cy).powi(2) < 9.0
        });
        for shift in [-6i32, 0, 5] {
            let visible: Vec<u16> = (0..h * w).map(|i| if dust((i % w) as f64, (i / w) as f64) { 3000 } else { 30000 }).collect();
            let from = w + 32;
            let mut raw = Vec::new();
            for y in 0..h {
                for x in 0..from {
                    // The film's column this sensor pixel sees.
                    let p = (at.infrared + x) as f64;
                    let film = (p + 0.00767 * 14471.0) / 1.00767 - at.visible as f64;
                    let v: u16 = if dust(film, y as f64 - shift as f64) { 5000 } else { 50000 };
                    raw.extend(v.to_le_bytes().repeat(3));
                }
            }
            let ir = infrared_columns(&raw, from, w, at, 1);
            let found = line_shift(&visible, &ir, w);
            assert_eq!(found, shift as isize);
            let ir = shift_lines(&ir, w, found);
            let wrong = visible.iter().zip(&ir).filter(|(v, i)| (**v < 15000) != (**i < 27000)).count();
            assert!(wrong < h * w / 500, "shift {shift}: {wrong} pixels");
        }
        assert_eq!(line_shift(&vec![9; w * h], &vec![9; w * h], w), USUAL_SHIFT, "nothing to compare");
        assert_eq!(shift_lines(&[1, 2, 3], 1, 1), [2, 3, 3]);
        assert_eq!(shift_lines(&[1, 2, 3], 1, -1), [1, 1, 2]);
    }

    #[test]
    fn offsets_give_the_lines_epson_scan_reads() {
        // 2207 lines asked for, 2291 read (3200x1600 dpi).
        assert_eq!(LineOffsets::at(3200, 1600).unwrap().extra_lines(), 84);
        assert_eq!(LineOffsets::at(3200, 3200).unwrap(), LineOffsets { color: 80, stagger: 8, fine: 0 });
        assert_eq!(LineOffsets::at(400, 400).unwrap().extra_lines(), 20);
        assert_eq!(LineOffsets::at(6400, 6400).unwrap().extra_lines(), 416);
        assert!(LineOffsets::at(6400, 4800).is_err());
    }

    #[test]
    fn trailers_are_checked_and_removed() {
        let mut data = vec![1; 12];
        data.extend([2, 12, 0, 0, 0, 0, 0x80, 0]);
        data.extend([3; 6]);
        data.extend([2, 6, 0, 0, 0, 0, 0x80, 0]);
        assert_eq!(strip_trailers(&data, 12).unwrap(), [vec![1; 12], vec![3; 6]].concat());
        assert!(strip_trailers(&data, 11).is_err());
        assert!(strip_trailers(&data[..25], 12).is_err());
    }

    #[test]
    fn samples_go_back_to_their_lines() {
        let (w, h) = (5, 7);
        let o = LineOffsets { color: 3, stagger: 2, fine: 1 };
        let scene = |y: usize, x: usize, c: usize| (y * 100 + x * 10 + c) as u16;
        for first in [0, 1] {
            let lines = h + o.extra_lines();
            let mut raw = vec![0; lines * w * 6];
            for y in 0..h {
                for x in 0..w {
                    for c in 0..3 {
                        let late = (2 - c) * o.color + (first + x) % 2 * o.stagger + usize::from((first + x) % 4 < 2) * o.fine;
                        let i = ((y + late) * w + x) * 6 + c * 2;
                        raw[i..i + 2].copy_from_slice(&scene(y, x, c).to_le_bytes());
                    }
                }
            }
            let want: Vec<u8> = (0..h * w * 3).flat_map(|i| scene(i / 3 / w, i / 3 % w, i % 3).to_le_bytes()).collect();
            assert_eq!(realign(&raw, w, first, o).unwrap(), want, "first pixel {first}");
            assert!(realign(&raw[1..], w, first, o).is_err());
        }
    }

    /// Pictures of the captured scans, to look at: the raw reads that
    /// `captures/usbseq.py --raw target/v600-raw` writes become PPMs there.
    #[test]
    #[ignore]
    fn captured_scans() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/v600-raw");
        let mut n = 0;
        for f in std::fs::read_dir(&dir).expect("run usbseq.py --raw first") {
            let path = f.unwrap().path();
            if path.extension().is_none_or(|e| e != "raw") {
                continue;
            }
            // <time>-<x dpi>-<y dpi>-<first pixel>-<width>-<block lines>.raw
            let name = path.file_stem().unwrap().to_str().unwrap();
            let v: Vec<usize> = name.split('-').map(|s| s.parse().unwrap()).collect();
            let [_, xres, yres, first, width, block] = v[..] else { panic!("{name}") };
            let raw = strip_trailers(&std::fs::read(&path).unwrap(), block * width * 6).unwrap();
            let o = LineOffsets::at(xres as u32, yres as u32).unwrap();
            let img = realign(&raw, width, first, o).unwrap();
            let height = img.len() / (width * 6);
            let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
            ppm.extend(img.iter().skip(1).step_by(2));
            std::fs::write(path.with_extension("ppm"), ppm).unwrap();
            println!("{name}: {width} x {height}");
            n += 1;
        }
        assert!(n > 0, "no raw read in {}", dir.display());
    }
}
