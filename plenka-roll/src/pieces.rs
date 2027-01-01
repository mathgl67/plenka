// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A panoramic picture scanned in pieces ([`plenka_filmscan::join`]): each
//! laid over the one before, at its light, in one image.

use crate::imageops::plane;
use crate::perf;
use plenka_drivers::esci::job::Image;
use plenka_filmscan::join::{lay, weights, Lay};
use rayon::prelude::*;

/// Looked at on both sides of a join, and where one piece turns into the
/// other, in inches.
const LOOKED: f64 = 0.1;
const BLEND: f64 = 0.03;
/// The lights of two pieces differ by less.
const LIGHTS: (f32, f32) = (0.8, 1.25);
/// Darker, of full scale, it is the holder: it tells nothing of the light.
const LIT: f32 = 0.002;

/// How the pieces lie, found on the picture, used for its infrared too.
pub struct Joined {
    /// The first line of each piece in the whole.
    tops: Vec<usize>,
    /// Where a pixel of the whole is in each piece, its top taken off.
    lays: Vec<Lay>,
    /// A join where nothing told how the pieces lie.
    pub blind: bool,
}

/// How `images`, whose first lines are at `tops`, lie over one another.
/// In color or in gray, linear, on 16 bits, as wide.
pub fn joined(images: &[Image], tops: &[usize]) -> Joined {
    let w = images[0].width as usize;
    let _stage = perf::stage("join-place", w * images.iter().map(|i| i.height as usize).sum::<usize>());
    let dpi = images[0].resolution as f64;
    let mut out = Joined { tops: tops.to_vec(), lays: vec![Lay::default()], blind: false };
    for i in 1..images.len() {
        let (from, to) = looked(images, tops, i, dpi);
        // Green: the colors are alike there.
        let c = images[0].color.samples_per_pixel() as usize / 2;
        let part = |i: usize| plane(&lines(&images[i], from - tops[i], to - tops[i]), c);
        let next = lay(&part(i - 1), &part(i), w, to - from, dpi);
        out.blind |= next.is_none();
        let last = out.lays[i - 1];
        out.lays.push(last.then(&next.unwrap_or_default()));
    }
    out
}

/// The lines looked at of what the pieces `i - 1` and `i` share.
fn looked(images: &[Image], tops: &[usize], i: usize, dpi: f64) -> (usize, usize) {
    let (from, to) = (tops[i], tops[i - 1] + images[i - 1].height as usize);
    let (seam, half) = ((from + to) / 2, (LOOKED * dpi) as usize);
    (seam.saturating_sub(half).max(from), (seam + half).min(to))
}

fn lines(i: &Image, from: usize, to: usize) -> Image {
    let line = i.width as usize * i.color.bytes_per_pixel() as usize;
    Image { height: (to - from) as u32, data: i.data[from * line..to * line].to_vec(), ..*i }
}

impl Joined {
    /// The lines `from..from + height` of the whole that `images` make.
    pub fn image(&self, images: &[Image], from: usize, height: usize) -> Image {
        let first = &images[0];
        let (w, dpi, n) = (first.width as usize, first.resolution as f64, first.color.samples_per_pixel() as usize);
        let _stage = perf::stage("join", w * height);
        // Each piece at the light of the first one.
        let mut lights = vec![vec![1.0f32; n]];
        for i in 1..images.len() {
            let (a, b) = looked(images, &self.tops, i, dpi);
            let part = |i: usize| lines(&images[i], a - self.tops[i], b - self.tops[i]);
            let (before, after) = (part(i - 1), part(i));
            lights.push((0..n).map(|c| lights[i - 1][c] * ratio(&plane(&before, c), &plane(&after, c))).collect());
        }
        let seams: Vec<f64> = (1..images.len()).map(|i| (self.tops[i] + self.tops[i - 1] + images[i - 1].height as usize) as f64 / 2.0).collect();
        let blend = BLEND * dpi;
        let across: Vec<Vec<Place>> = self.lays.iter().map(|l| (0..w).map(|x| Place::of(l, x, w)).collect()).collect();
        let mut data = vec![0u8; w * height * n * 2];
        data.par_chunks_mut(w * n * 2).enumerate().for_each(|(line, out)| {
            let y = (from + line) as f64;
            // The piece this line is in, how much of the next one, or of none.
            let i = seams.iter().filter(|&&s| y > s + blend / 2.0).count();
            let part = seams.get(i).map_or(0.0, |s| ((y - s) / blend + 0.5).clamp(0.0, 1.0)) as f32;
            for (x, px) in out.chunks_exact_mut(n * 2).enumerate() {
                let mut v = [0.0f32; 3];
                for (k, share) in [(i, 1.0 - part), (i + 1, part)] {
                    if share > 0.0 {
                        let read = across[k][x].read(&images[k], n, (from + line) as isize - self.tops[k] as isize);
                        (0..n).for_each(|c| v[c] += share * read[c] * lights[k][c]);
                    }
                }
                for (o, v) in px.as_chunks_mut::<2>().0.iter_mut().zip(v) {
                    *o = (v.clamp(0.0, 65535.0).round() as u16).to_le_bytes();
                }
            }
        });
        Image { width: w as u32, height: height as u32, color: first.color, resolution: first.resolution, data }
    }
}

/// What `b` is multiplied by to have the light of `a`, of the same place.
fn ratio(a: &[f32], b: &[f32]) -> f32 {
    let mut of: Vec<f32> = a.iter().zip(b).filter(|(a, b)| **a > LIT && **b > LIT && **a < 0.98 && **b < 0.98).map(|(a, b)| a / b).collect();
    if of.len() < a.len() / 10 || of.is_empty() {
        return 1.0;
    }
    let middle = of.len() / 2;
    of.select_nth_unstable_by(middle, f32::total_cmp).1.clamp(LIGHTS.0, LIGHTS.1)
}

/// Where a column of the whole is read in a piece, between its pixels: the same on
/// every line, but for the line itself.
struct Place {
    /// The six columns around, the image's edges going on, and their weights.
    columns: [usize; 6],
    kx: [f32; 6],
    /// The first of the six lines around, from the line asked, and their weights.
    line: isize,
    ky: [f32; 6],
    /// On a pixel: as it was scanned.
    still: bool,
}

impl Place {
    fn of(lay: &Lay, x: usize, w: usize) -> Place {
        let (px, py) = lay.at(x as f64, 0.0);
        let (x0, y0) = (px.floor(), py.floor());
        let (tx, ty) = (px - x0, py - y0);
        let columns = std::array::from_fn(|k| (x0 as isize + k as isize - 2).clamp(0, w as isize - 1) as usize);
        Place { columns, kx: weights(tx), line: y0 as isize - 2, ky: weights(ty), still: tx == 0.0 && ty == 0.0 }
    }

    /// The `n` samples of `i` at the line `y`; its edges go on.
    fn read(&self, i: &Image, n: usize, y: isize) -> [f32; 3] {
        let stride = i.width as usize * n * 2;
        let row = |j: usize| &i.data[(y + self.line + j as isize).clamp(0, i.height as isize - 1) as usize * stride..][..stride];
        let sample = |row: &[u8], k: usize, c: usize| {
            let o = 2 * (self.columns[k] * n + c);
            u16::from_le_bytes([row[o], row[o + 1]]) as f32
        };
        let mut v = [0.0; 3];
        if self.still {
            let row = row(2);
            (0..n).for_each(|c| v[c] = sample(row, 2, c));
            return v;
        }
        for (j, ky) in self.ky.iter().enumerate() {
            let (row, mut across) = (row(j), [0.0f32; 3]);
            for (k, kx) in self.kx.iter().enumerate() {
                (0..n).for_each(|c| across[c] += kx * sample(row, k, c));
            }
            (0..n).for_each(|c| v[c] += ky * across[c]);
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plenka_drivers::esci::job::ColorFormat;

    /// Grain, at whole places.
    fn grain(x: i64, y: i64) -> f64 {
        let mut n = (x as u64) << 32 ^ (y as u32 as u64);
        for _ in 0..3 {
            n = (n ^ n >> 31).wrapping_mul(0x9e3779b97f4a7c15);
        }
        (n >> 40) as f64 / (1u64 << 24) as f64
    }

    /// A piece `h` high whose top is at `top`, moved by whole pixels, at `light`.
    fn piece(top: i64, h: i64, by: (i64, i64), light: f64, color: ColorFormat) -> Image {
        let (w, n) = (500i64, color.samples_per_pixel() as i64);
        let data = (0..w * h * n).flat_map(|i| {
            let (c, x, y) = (i % n, i / n % w, i / n / w);
            let v = (0.2 + 0.1 * grain(x - by.0, y - by.1 + top) + 0.02 * c as f64) * light;
            ((v * 65535.0) as u16).to_le_bytes()
        });
        Image { width: w as u32, height: h as u32, color, resolution: 500, data: data.collect() }
    }

    /// Two pieces scanned, 2525 lines apart at 2000 dpi: `PLENKA_PIECES`, a
    /// folder with `p2000-a.tiff` and `p2000-c.tiff`, gets `joined.tiff`.
    #[test]
    #[ignore = "needs the scans"]
    fn scanned_pieces() {
        let dir = std::path::PathBuf::from(std::env::var("PLENKA_PIECES").unwrap());
        let images = ["p2000-a.tiff", "p2000-c.tiff"].map(|f| crate::tiff::read(&dir.join(f)).unwrap());
        let start = std::time::Instant::now();
        let j = joined(&images, &[0, 2525]);
        println!("{:?} in {:.2} s", j.lays[1], start.elapsed().as_secs_f64());
        let whole = j.image(&images, 0, 2525 + 2944);
        println!("joined in {:.2} s", start.elapsed().as_secs_f64());
        crate::tiff::write(std::fs::File::create(dir.join("joined.tiff")).unwrap(), &whole).unwrap();
    }

    #[test]
    fn pieces_put_together() {
        let tops = [0, 400, 775];
        for color in [ColorFormat::Rgb48, ColorFormat::Gray16] {
            let images = [piece(0, 500, (0, 0), 1.0, color), piece(400, 500, (2, -3), 0.93, color), piece(775, 500, (-1, 2), 1.1, color)];
            let j = joined(&images, &tops);
            assert!(!j.blind);
            let whole = j.image(&images, 100, 1100);
            assert_eq!((whole.width, whole.height, whole.color), (500, 1100, color));
            let want = piece(100, 1100, (0, 0), 1.0, color);
            let (got, want) = (plane(&whole, 0), plane(&want, 0));
            let off: f32 = (0..got.len()).filter(|i| (10..490).contains(&(i % 500))).map(|i| (got[i] - want[i]).abs()).sum::<f32>() / got.len() as f32;
            assert!(off < 0.004, "{off}");
        }
        // Nothing to lay one over the other: put side by side.
        let mut images = [piece(0, 500, (0, 0), 1.0, ColorFormat::Gray16), piece(400, 500, (0, 0), 1.0, ColorFormat::Gray16)];
        images.iter_mut().for_each(|i| i.data.fill(0));
        let j = joined(&images, &tops[..2]);
        assert!(j.blind && j.image(&images, 0, 900).data.iter().all(|&b| b == 0));
    }
}
