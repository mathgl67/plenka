//! Plane operations: channel extraction, rotation, mirror, dust.

use crate::args::*;
use std::time::Instant;

pub(crate) fn run_dust(gray: &mut filmscan::frames::Gray, a: &DustArgs) -> filmscan::dust::DustReport {
    let start = Instant::now();
    let rep = filmscan::dust::remove_dust(
        gray,
        &filmscan::dust::DustParams {
            max_size_mm: a.dust_size,
            strength: a.dust_strength,
            grow: a.dust_strength / 2.0,
            uniformity: a.dust_uniformity,
            ..Default::default()
        },
    );
    eprintln!(
        "  dust: {} specks removed ({} px); left alone: {} larger marks, {} on texture; {:.1} s",
        rep.removed,
        rep.pixels,
        rep.skipped_large,
        rep.skipped_textured,
        start.elapsed().as_secs_f64()
    );
    rep
}

/// Linear samples of one channel, 0..1.
pub(crate) fn plane(img: &escil::esci::job::Image, channel: usize) -> Vec<f32> {
    let spp = img.color.samples_per_pixel() as usize;
    let n = (img.width * img.height) as usize;
    if img.color.bits_per_sample() == 16 {
        (0..n)
            .map(|p| {
                let i = 2 * (p * spp + channel);
                u16::from_le_bytes([img.data[i], img.data[i + 1]]) as f32 / 65535.0
            })
            .collect()
    } else {
        (0..n).map(|p| img.data[p * spp + channel] as f32 / 255.0).collect()
    }
}

pub(crate) fn to_gray(img: &escil::esci::job::Image) -> filmscan::frames::Gray {
    let spp = img.color.samples_per_pixel() as usize;
    let sixteen = img.color.bits_per_sample() == 16;
    let n = (img.width * img.height) as usize;
    let sample = |i: usize| -> f32 {
        if sixteen {
            u16::from_le_bytes([img.data[2 * i], img.data[2 * i + 1]]) as f32 / 65535.0
        } else {
            img.data[i] as f32 / 255.0
        }
    };
    let data = (0..n).map(|p| (0..spp).map(|c| sample(p * spp + c)).sum::<f32>() / spp as f32).collect();
    filmscan::frames::Gray { width: img.width as usize, height: img.height as usize, dpi: img.resolution as f64, data }
}

/// Mirror a plane left-right when `on`.
pub(crate) fn mirror_plane(w: usize, mut data: Vec<f32>, on: bool) -> Vec<f32> {
    if on {
        data.chunks_mut(w).for_each(|row| row.reverse());
    }
    data
}

/// Rotate a single-channel plane clockwise.
pub(crate) fn rotate_plane(w: usize, h: usize, data: Vec<f32>, degrees: u16) -> (usize, usize, Vec<f32>) {
    match degrees {
        90 => {
            let mut out = vec![0.0; w * h];
            for y in 0..h {
                for x in 0..w {
                    out[x * h + (h - 1 - y)] = data[y * w + x];
                }
            }
            (h, w, out)
        }
        180 => {
            let mut out = data;
            out.reverse();
            (w, h, out)
        }
        270 => {
            let mut out = vec![0.0; w * h];
            for y in 0..h {
                for x in 0..w {
                    out[(w - 1 - x) * h + y] = data[y * w + x];
                }
            }
            (h, w, out)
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
