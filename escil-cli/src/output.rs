//! Writing images: linear TIFF scans, positives (TIFF, JPEG, DNG),
//! annotated previews.

use crate::args::*;
use crate::imageops::*;
use crate::{icc, tiff};
use anyhow::{bail, Context, Result};
use escil::esci::job::ColorFormat;
use std::path::Path;

/// A 0..1 value as an 8-bit sample.
fn quantize8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A 0..1 value as a 16-bit sample.
fn quantize16(v: f32) -> u16 {
    (v.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// Write a 0..1 gray plane as an 8- or 16-bit TIFF.
pub(crate) fn write_gray(g: &filmscan::frames::Gray, depth: u8, path: &std::path::Path) -> Result<()> {
    write_plane(g.width, g.height, &g.data, depth, g.dpi as u32, path)
}

pub(crate) fn write_plane(w: usize, h: usize, data: &[f32], depth: u8, dpi: u32, path: &std::path::Path) -> Result<()> {
    let (color, bytes) = if depth == 8 {
        (ColorFormat::Gray8, data.iter().map(|&v| quantize8(v)).collect::<Vec<u8>>())
    } else {
        (ColorFormat::Gray16, data.iter().flat_map(|&v| quantize16(v).to_le_bytes()).collect())
    };
    let out = escil::esci::job::Image { width: w as u32, height: h as u32, color, resolution: dpi, data: bytes };
    write_positive(&out, path)
}

/// Write an sRGB-encoded positive with its ICC profile (sRGB or gray).
pub(crate) fn write_positive(img: &escil::esci::job::Image, path: &std::path::Path) -> Result<()> {
    let icc = if img.color.samples_per_pixel() == 1 { icc::gray_srgb() } else { icc::srgb() };
    let file = std::io::BufWriter::new(std::fs::File::create(path).with_context(|| format!("create {}", path.display()))?);
    tiff::write_with_profile(file, img, Some(&icc))?;
    Ok(())
}

pub(crate) fn write_tiff(img: &escil::esci::job::Image, path: &std::path::Path) -> Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path).with_context(|| format!("create {}", path.display()))?);
    tiff::write(file, img)?;
    Ok(())
}

/// 8-bit gray copy with gamma 2.2, strips outlined in gray, frames in white.
pub(crate) fn write_annotated(img: &escil::esci::job::Image, det: &filmscan::frames::Detection, path: &std::path::Path) -> Result<()> {
    let g = to_gray(img);
    let mut data: Vec<u8> = g.data.iter().map(|v| (v.max(0.0).powf(1.0 / 2.2) * 255.0).round() as u8).collect();
    let mut outline = |r: &filmscan::frames::Rect, value: u8, thick: usize| {
        for t in 0..thick {
            for x in r.x..r.x + r.width {
                for y in [r.y + t, (r.y + r.height).saturating_sub(1 + t)] {
                    if y < g.height && x < g.width {
                        data[y * g.width + x] = if (x / 4) % 2 == 0 { value } else { 0 };
                    }
                }
            }
            for y in r.y..r.y + r.height {
                for x in [r.x + t, (r.x + r.width).saturating_sub(1 + t)] {
                    if y < g.height && x < g.width {
                        data[y * g.width + x] = if (y / 4) % 2 == 0 { value } else { 0 };
                    }
                }
            }
        }
    };
    for s in &det.strips {
        outline(s, 128, 1);
    }
    for f in &det.frames {
        outline(f, 255, 2);
    }
    let out = escil::esci::job::Image {
        width: img.width,
        height: img.height,
        color: ColorFormat::Gray8,
        resolution: img.resolution,
        data,
    };
    write_tiff(&out, path)
}

/// Write rendered (sRGB-encoded, 0..1) planes, 1 or 3, as a TIFF of
/// `depth` bits or a JPEG, with the matching ICC profile.
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_planes(planes: &[Vec<f32>], w: usize, h: usize, dpi: u32, format: OutFormat, depth: u8, quality: u8, path: &Path) -> Result<()> {
    let n = w * h;
    if format == OutFormat::Jpeg {
        if w > 65535 || h > 65535 {
            bail!("{} x {} px is too large for JPEG", w, h);
        }
        let ch = planes.len();
        let mut data = Vec::with_capacity(n * ch);
        for p in 0..n {
            data.extend(planes.iter().map(|o| quantize8(o[p])));
        }
        let mut enc = jpeg_encoder::Encoder::new_file(path, quality).with_context(|| format!("create {}", path.display()))?;
        enc.set_density(jpeg_encoder::PixelDensity::dpi(dpi.min(65535) as u16));
        enc.add_icc_profile(&if ch == 1 { icc::gray_srgb() } else { icc::srgb() }).map_err(|e| anyhow::anyhow!("{e}"))?;
        let color = if ch == 1 { jpeg_encoder::ColorType::Luma } else { jpeg_encoder::ColorType::Rgb };
        enc.encode(&data, w as u16, h as u16, color).map_err(|e| anyhow::anyhow!("JPEG: {e}"))?;
        return Ok(());
    }
    if planes.len() == 1 {
        return write_plane(w, h, &planes[0], depth, dpi, path);
    }
    let (r, g, b) = (&planes[0], &planes[1], &planes[2]);
    let (color, bytes) = if depth == 8 {
        let q = quantize8;
        (ColorFormat::Rgb24, (0..n).flat_map(|i| [q(r[i]), q(g[i]), q(b[i])]).collect::<Vec<u8>>())
    } else {
        let q = |v: f32| quantize16(v).to_le_bytes();
        (ColorFormat::Rgb48, (0..n).flat_map(|i| [q(r[i]), q(g[i]), q(b[i])]).flatten().collect())
    };
    let img = escil::esci::job::Image { width: w as u32, height: h as u32, color, resolution: dpi, data: bytes };
    write_positive(&img, path)
}

/// Write scene-linear planes (1 = white point) as a 16-bit linear DNG with
/// one stop of headroom above white; `exposure` (stops) goes in
/// BaselineExposure.
pub(crate) fn write_linear_dng(planes: &[Vec<f32>], w: usize, h: usize, dpi: u32, exposure: f32, path: &Path) -> Result<()> {
    // One stop of headroom: 2 is full scale.
    let q = |v: f32| quantize16(v / 2.0);
    let mut data = Vec::with_capacity(w * h * planes.len());
    for p in 0..w * h {
        data.extend(planes.iter().map(|l| q(l[p])));
    }
    let file = std::io::BufWriter::new(std::fs::File::create(path).with_context(|| format!("create {}", path.display()))?);
    tiff::write_dng(file, w as u32, h as u32, planes.len() as u32, &data, dpi, exposure + 1.0)?;
    Ok(())
}
