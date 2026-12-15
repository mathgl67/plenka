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
}

impl LineOffsets {
    /// Measured on the captures at these resolutions only: no guess for
    /// the others.
    pub fn at(x_resolution: u32, y_resolution: u32) -> Result<Self> {
        let y = y_resolution as usize;
        let stagger = match (x_resolution, y_resolution) {
            (400, 400) => 0,
            (3200, 1600 | 3200) => y / 400,
            _ => return Err(Error::Invalid(format!("{x_resolution} x {y_resolution} dpi is not known yet on this scanner"))),
        };
        Ok(LineOffsets { color: y / 40, stagger })
    }

    /// Lines to read more than the image has.
    pub fn extra_lines(self) -> usize {
        2 * self.color + self.stagger
    }
}

/// Put the samples of `raw` (16-bit RGB, `width` pixels a line, as read)
/// back on their lines: [`LineOffsets::extra_lines`] fewer come out.
/// `first_pixel` is the sensor pixel of the first column: its parity says
/// which columns are late.
pub fn realign(raw: &[u8], width: usize, first_pixel: usize, o: LineOffsets) -> Result<Vec<u8>> {
    let row = width * 6;
    if row == 0 || !raw.len().is_multiple_of(row) || raw.len() / row <= o.extra_lines() {
        return Err(Error::Protocol(format!("{} bytes are not an image {width} pixels wide", raw.len())));
    }
    let height = raw.len() / row - o.extra_lines();
    let mut out = vec![0; height * row];
    for (y, line) in out.chunks_exact_mut(row).enumerate() {
        for (c, late) in [2 * o.color, o.color, 0].into_iter().enumerate() {
            for odd in 0..2 {
                // The columns of this parity on the sensor.
                let start = (first_pixel + odd) % 2;
                let from = (y + late + odd * o.stagger) * row;
                let source = &raw[from..from + row];
                for x in (start..width).step_by(2) {
                    let i = x * 6 + c * 2;
                    line[i..i + 2].copy_from_slice(&source[i..i + 2]);
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_give_the_lines_epson_scan_reads() {
        // 2207 lines asked for, 2291 read (3200x1600 dpi).
        assert_eq!(LineOffsets::at(3200, 1600).unwrap().extra_lines(), 84);
        assert_eq!(LineOffsets::at(3200, 3200).unwrap(), LineOffsets { color: 80, stagger: 8 });
        assert_eq!(LineOffsets::at(400, 400).unwrap().extra_lines(), 20);
        assert!(LineOffsets::at(6400, 6400).is_err());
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
        let o = LineOffsets { color: 3, stagger: 2 };
        let scene = |y: usize, x: usize, c: usize| (y * 100 + x * 10 + c) as u16;
        for first in [0, 1] {
            let lines = h + o.extra_lines();
            let mut raw = vec![0; lines * w * 6];
            for y in 0..h {
                for x in 0..w {
                    for c in 0..3 {
                        let late = (2 - c) * o.color + (first + x) % 2 * o.stagger;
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
