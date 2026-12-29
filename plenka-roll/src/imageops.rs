// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Plane operations: channel extraction, reduction, rotation, mirror.

use plenka_drivers::esci::job::Image;
use rayon::prelude::*;

/// Sample `i` (counting every channel) of `img`, 0..1.
pub fn sample(img: &Image, i: usize) -> f32 {
    if img.color.bits_per_sample() == 16 {
        u16::from_le_bytes([img.data[2 * i], img.data[2 * i + 1]]) as f32 / 65535.0
    } else {
        img.data[i] as f32 / 255.0
    }
}

/// Linear samples of one channel, 0..1.
pub fn plane(img: &Image, channel: usize) -> Vec<f32> {
    planes(img, channel..channel + 1).remove(0)
}

/// Linear samples of these channels, 0..1, read together.
pub fn planes(img: &Image, channels: std::ops::Range<usize>) -> Vec<Vec<f32>> {
    let spp = img.color.samples_per_pixel() as usize;
    let n = img.width as usize * img.height as usize;
    if img.color.bits_per_sample() == 16 {
        return plenka_filmscan::samples::planes_u16(&img.data[..2 * n * spp], spp, channels);
    }
    channels.map(|c| (0..n).into_par_iter().map(|p| sample(img, p * spp + c)).collect()).collect()
}

pub fn to_gray(img: &Image) -> plenka_filmscan::frames::Gray {
    let spp = img.color.samples_per_pixel() as usize;
    let n = img.width as usize * img.height as usize;
    if spp == 1 {
        return plenka_filmscan::frames::Gray { width: img.width as usize, height: img.height as usize, dpi: img.resolution as f64, data: plane(img, 0) };
    }
    let data = (0..n).into_par_iter().map(|p| (0..spp).map(|c| sample(img, p * spp + c)).sum::<f32>() / spp as f32).collect();
    plenka_filmscan::frames::Gray { width: img.width as usize, height: img.height as usize, dpi: img.resolution as f64, data }
}

/// The image at 1/`k` of its resolution: each `k` x `k` block averaged
/// (a partial block at the right or bottom edge is dropped).
pub fn reduce(img: &Image, k: u32) -> Image {
    let spp = img.color.samples_per_pixel() as usize;
    let (w, h, k) = ((img.width / k) as usize, (img.height / k) as usize, k as usize);
    let sixteen = img.color.bits_per_sample() == 16;
    let raw = |i: usize| if sixteen { u16::from_le_bytes([img.data[2 * i], img.data[2 * i + 1]]) as u64 } else { img.data[i] as u64 };
    let n = (k * k) as u64;
    let mut data = Vec::with_capacity(w * h * spp * if sixteen { 2 } else { 1 });
    for y in 0..h {
        for x in 0..w {
            for c in 0..spp {
                let sum: u64 = (0..k * k).map(|j| raw(((y * k + j / k) * img.width as usize + x * k + j % k) * spp + c)).sum();
                let v = (sum + n / 2) / n;
                if sixteen {
                    data.extend_from_slice(&(v as u16).to_le_bytes());
                } else {
                    data.push(v as u8);
                }
            }
        }
    }
    Image { width: w as u32, height: h as u32, color: img.color, resolution: img.resolution / k as u32, data }
}

/// Mirror a plane left-right when `on`.
pub fn mirror_plane(w: usize, mut data: Vec<f32>, on: bool) -> Vec<f32> {
    if on {
        data.par_chunks_mut(w).for_each(|row| row.reverse());
    }
    data
}

/// `img` turned and mirrored as `orientation` (EXIF's, 1 to 8) asks.
pub fn upright(img: Image, orientation: u32) -> Image {
    if !(2..=8).contains(&orientation) {
        return img;
    }
    match img.color.bytes_per_pixel() {
        1 => upright_pixels::<1>(img, orientation),
        2 => upright_pixels::<2>(img, orientation),
        3 => upright_pixels::<3>(img, orientation),
        _ => upright_pixels::<6>(img, orientation),
    }
}

/// [`upright`], for pixels of `N` bytes.
fn upright_pixels<const N: usize>(mut img: Image, orientation: u32) -> Image
where
    [u8; N]: Default,
{
    let (w, h) = (img.width as usize, img.height as usize);
    if w == 0 || h == 0 {
        return img;
    }
    if orientation >= 5 {
        let px = img.data.as_chunks::<N>().0;
        let data = turned(w, h, px, |x, y| (if orientation >= 7 { w - 1 - x } else { x }, if matches!(orientation, 6 | 7) { h - 1 - y } else { y }));
        return Image { width: img.height, height: img.width, data: data.into_flattened(), ..img };
    }
    let px = img.data.as_chunks_mut::<N>().0;
    if orientation != 4 {
        px.par_chunks_mut(w).for_each(|row| row.reverse());
    }
    if orientation != 2 {
        // Its rows, the last one first.
        let (top, rest) = px.split_at_mut(h / 2 * w);
        let bottom = rest.len() - top.len();
        top.par_chunks_mut(w).zip(rest[bottom..].par_chunks_mut(w).rev()).for_each(|(a, b)| a.swap_with_slice(b));
    }
    img
}

/// Rotate a single-channel plane clockwise.
/// `data` (`w` x `h`) turned a quarter: input pixel (x, y) goes to row
/// `to(x, y).0`, column `to(x, y).1` of the output (`h` x `w`). Squares of
/// pixels at a time, the output's rows in parallel bands, so that the
/// columns read stay in the cache.
fn turned<T: Copy + Default + Send + Sync>(w: usize, h: usize, data: &[T], to: impl Fn(usize, usize) -> (usize, usize) + Sync) -> Vec<T> {
    const B: usize = 64;
    let mut out = vec![T::default(); w * h];
    if w == 0 || h == 0 {
        return out;
    }
    out.par_chunks_mut(B * h).enumerate().for_each(|(band, rows)| {
        // The input columns whose output rows are in this band.
        let cols: Vec<usize> = (0..w).filter(|&x| to(x, 0).0 / B == band).collect();
        for y0 in (0..h).step_by(B) {
            for &x in &cols {
                let (r, _) = to(x, 0);
                let row = &mut rows[(r - band * B) * h..(r - band * B + 1) * h];
                for y in y0..(y0 + B).min(h) {
                    row[to(x, y).1] = data[y * w + x];
                }
            }
        }
    });
    out
}

pub fn rotate_plane(w: usize, h: usize, data: Vec<f32>, degrees: u16) -> (usize, usize, Vec<f32>) {
    match degrees {
        90 => {
            // Output row x is input column x, bottom to top.
            (h, w, turned(w, h, &data, |x, y| (x, h - 1 - y)))
        }
        180 => {
            let mut out = data;
            out.reverse();
            (w, h, out)
        }
        270 => {
            // Output row r is input column w - 1 - r, top to bottom.
            (h, w, turned(w, h, &data, |x, y| (w - 1 - x, y)))
        }
        _ => (w, h, data),
    }
}

#[cfg(test)]
mod tests {
    use super::rotate_plane;

    #[test]
    fn mirror() {
        assert_eq!(super::mirror_plane(3, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0], true), vec![3.0, 2.0, 1.0, 6.0, 5.0, 4.0]);
        assert_eq!(super::mirror_plane(3, vec![1.0, 2.0, 3.0], false), vec![1.0, 2.0, 3.0]);
    }

    #[test]
    fn rotations() {
        // 3 x 2:  a b c / d e f
        let p = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        assert_eq!(rotate_plane(3, 2, p.clone(), 90), (2, 3, vec![4.0, 1.0, 5.0, 2.0, 6.0, 3.0]));
        assert_eq!(rotate_plane(3, 2, p.clone(), 180), (3, 2, vec![6.0, 5.0, 4.0, 3.0, 2.0, 1.0]));
        assert_eq!(rotate_plane(3, 2, p, 270), (2, 3, vec![3.0, 6.0, 2.0, 5.0, 1.0, 4.0]));
    }
}
