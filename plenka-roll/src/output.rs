// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Writing images: linear TIFF scans, positives (TIFF, JPEG, DNG),
//! annotated previews.

use crate::settings::*;
use crate::imageops::*;
use crate::{icc, tiff};
use anyhow::{bail, Context, Result};
use plenka_drivers::esci::job::ColorFormat;
use rayon::prelude::*;
use std::path::Path;

/// A 0..1 value as an 8-bit sample.
fn quantize8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// A 0..1 value as a 16-bit sample.
fn quantize16(v: f32) -> u16 {
    (v.clamp(0.0, 1.0) * 65535.0).round() as u16
}

/// `n` pixels of `K` values each, pixel `i` being `px(i)`: filled in
/// parallel, a piece of the buffer at a time (its size known first).
fn interleaved<T: Copy + Default + Send, const K: usize>(n: usize, px: impl Fn(usize) -> [T; K] + Sync) -> Vec<T> {
    const CHUNK: usize = 1 << 14;
    let mut out = vec![T::default(); n * K];
    out.par_chunks_mut(CHUNK * K).enumerate().for_each(|(c, o)| {
        for (j, dst) in o.as_chunks_mut::<K>().0.iter_mut().enumerate() {
            *dst = px(c * CHUNK + j);
        }
    });
    out
}

/// Gray or color planes of `n` pixels, pixel by pixel through `q`.
fn interleave<T: Copy + Default + Send>(planes: &[Vec<f32>], n: usize, q: impl Fn(f32) -> T + Sync) -> Result<Vec<T>> {
    Ok(match planes {
        [g] => g.par_iter().map(|&v| q(v)).collect(),
        [r, g, b] => interleaved(n, |i| [q(r[i]), q(g[i]), q(b[i])]),
        _ => bail!("{} planes", planes.len()),
    })
}

/// Write a 0..1 gray plane as an 8- or 16-bit TIFF.
pub fn write_gray(g: &plenka_filmscan::frames::Gray, depth: u8, path: &std::path::Path) -> Result<()> {
    write_plane(g.width, g.height, &g.data, (depth, tiff::Compression::default()), g.dpi as u32, None, path)
}

/// `store`: bits per sample and compression; `xmp`: an XMP packet to embed
/// (see [`crate::xmp`]).
pub fn write_plane(w: usize, h: usize, data: &[f32], store: (u8, tiff::Compression), dpi: u32, xmp: Option<&[u8]>, path: &std::path::Path) -> Result<()> {
    let (depth, compression) = store;
    let (color, bytes) = if depth == 8 {
        (ColorFormat::Gray8, data.par_iter().map(|&v| quantize8(v)).collect::<Vec<u8>>())
    } else {
        (ColorFormat::Gray16, interleaved(data.len(), |i| quantize16(data[i]).to_le_bytes()))
    };
    let out = plenka_drivers::esci::job::Image { width: w as u32, height: h as u32, color, resolution: dpi, data: bytes };
    write_positive(&out, plenka_filmscan::color::Space::Srgb, xmp, compression, path)
}

/// Write a positive encoded in `space` (gray: the sRGB curve) with its ICC
/// profile and its XMP packet if any.
pub fn write_positive(img: &plenka_drivers::esci::job::Image, space: plenka_filmscan::color::Space, xmp: Option<&[u8]>, c: tiff::Compression, path: &std::path::Path) -> Result<()> {
    let icc = if img.color.samples_per_pixel() == 1 { icc::gray_srgb() } else { icc::rgb(space) };
    let file = std::io::BufWriter::new(std::fs::File::create(path).with_context(|| format!("create {}", path.display()))?);
    tiff::write_with_extras(file, img, Some(&icc), xmp, c)?;
    Ok(())
}

/// Write a raw scan with its [`tiff::ScanMeta`].
pub fn write_scan(img: &plenka_drivers::esci::job::Image, meta: &tiff::ScanMeta, c: tiff::Compression, path: &std::path::Path) -> Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path).with_context(|| format!("create {}", path.display()))?);
    tiff::write_scan(file, img, meta, c)?;
    Ok(())
}

pub fn write_tiff(img: &plenka_drivers::esci::job::Image, path: &std::path::Path) -> Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path).with_context(|| format!("create {}", path.display()))?);
    tiff::write(file, img)?;
    Ok(())
}

/// 8-bit gray copy with gamma 2.2, strips outlined in gray, frames in white.
pub fn write_annotated(img: &plenka_drivers::esci::job::Image, det: &plenka_filmscan::frames::Detection, path: &std::path::Path) -> Result<()> {
    let g = to_gray(img);
    let mut data: Vec<u8> = g.data.iter().map(|v| (v.max(0.0).powf(1.0 / 2.2) * 255.0).round() as u8).collect();
    let mut outline = |r: &plenka_filmscan::frames::Rect, value: u8, thick: usize| {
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
    let out = plenka_drivers::esci::job::Image {
        width: img.width,
        height: img.height,
        color: ColorFormat::Gray8,
        resolution: img.resolution,
        data,
    };
    write_tiff(&out, path)
}

/// Planes to write, 1 or 3, `width` x `height`, at `dpi`.
#[derive(Clone, Copy)]
pub struct Planes<'a> {
    pub data: &'a [Vec<f32>],
    pub width: usize,
    pub height: usize,
    pub dpi: u32,
}

/// How rendered planes are written: `format`, bits per sample of a TIFF
/// (`depth`), JPEG `quality`, the color space they are encoded in, and the
/// TIFF's compression.
#[derive(Clone, Copy)]
pub struct Encoding {
    pub format: OutFormat,
    pub depth: u8,
    pub quality: u8,
    pub space: plenka_filmscan::color::Space,
    pub compression: tiff::Compression,
}

/// Write rendered (encoded in `e.space`, 0..1; gray: the sRGB curve)
/// planes as a TIFF of `e.depth` bits or a JPEG, with the matching ICC
/// profile.
pub fn write_planes(p: Planes<'_>, e: Encoding, xmp: Option<&[u8]>, path: &Path) -> Result<()> {
    let Planes { data: planes, width: w, height: h, dpi } = p;
    let Encoding { format, depth, quality, space, compression } = e;
    let n = w * h;
    if format == OutFormat::Jpeg {
        if w > 65535 || h > 65535 {
            bail!("{} x {} px is too large for JPEG", w, h);
        }
        let ch = planes.len();
        let data: Vec<u8> = interleave(planes, n, quantize8)?;
        let mut enc = jpeg_encoder::Encoder::new_file(path, quality).with_context(|| format!("create {}", path.display()))?;
        enc.set_density(jpeg_encoder::PixelDensity::dpi(dpi.min(65535) as u16));
        enc.add_icc_profile(&if ch == 1 { icc::gray_srgb() } else { icc::rgb(space) }).map_err(|e| anyhow::anyhow!("{e}"))?;
        if let Some(x) = xmp {
            // XMP in JPEG: APP1 with Adobe's namespace as header.
            let segment = [&b"http://ns.adobe.com/xap/1.0/\0"[..], x].concat();
            enc.add_app_segment(1, segment).map_err(|e| anyhow::anyhow!("XMP: {e}"))?;
        }
        let color = if ch == 1 { jpeg_encoder::ColorType::Luma } else { jpeg_encoder::ColorType::Rgb };
        enc.encode(&data, w as u16, h as u16, color).map_err(|e| anyhow::anyhow!("JPEG: {e}"))?;
        return Ok(());
    }
    if planes.len() == 1 {
        return write_plane(w, h, &planes[0], (depth, compression), dpi, xmp, path);
    }
    let (r, g, b) = (&planes[0], &planes[1], &planes[2]);
    let (color, bytes) = if depth == 8 {
        let q = quantize8;
        (ColorFormat::Rgb24, interleaved(n, |i| [q(r[i]), q(g[i]), q(b[i])]))
    } else {
        let q = |v: f32| quantize16(v).to_le_bytes();
        (ColorFormat::Rgb48, interleaved(n, |i| {
            let (r, g, b) = (q(r[i]), q(g[i]), q(b[i]));
            [r[0], r[1], g[0], g[1], b[0], b[1]]
        }))
    };
    let img = plenka_drivers::esci::job::Image { width: w as u32, height: h as u32, color, resolution: dpi, data: bytes };
    write_positive(&img, space, xmp, compression, path)
}

/// Write scene-linear planes (1 = white point) as a 16-bit linear DNG with
/// one stop of headroom above white; `exposure` (stops) goes in
/// BaselineExposure; compressed (lossless JPEG) unless `c` says none.
pub fn write_linear_dng(p: Planes<'_>, exposure: f32, xmp: Option<&[u8]>, c: tiff::Compression, path: &Path) -> Result<()> {
    let Planes { data: planes, width: w, height: h, dpi } = p;
    // One stop of headroom: 2 is full scale.
    let q = |v: f32| quantize16(v / 2.0);
    let data: Vec<u16> = interleave(planes, w * h, q)?;
    let file = std::io::BufWriter::new(std::fs::File::create(path).with_context(|| format!("create {}", path.display()))?);
    tiff::write_dng(file, &tiff::Dng { width: w as u32, height: h as u32, channels: planes.len() as u32, data: &data, dpi }, exposure + 1.0, xmp, c)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::tmp_dir;
    use plenka_filmscan::frames::{Detection, Rect};

    #[test]
    fn positives_in_each_format() {
        let d = tmp_dir("output");
        let (w, h) = (4, 3);
        let ramp: Vec<f32> = (0..w * h).map(|i| i as f32 / 11.0).collect();
        let rgb = vec![ramp.clone(), vec![0.5; w * h], vec![2.0; w * h]];
        let gray = vec![ramp.clone()];
        let read = |name: &str| tiff::read(&d.join(name)).unwrap();

        write_planes(Planes { data: &rgb, width: w, height: h, dpi: 300 }, Encoding { format: OutFormat::Tiff, depth: 8, quality: 90, space: plenka_filmscan::color::Space::Srgb, compression: tiff::Compression::default() }, None, &d.join("rgb8.tiff")).unwrap();
        let img = read("rgb8.tiff");
        assert_eq!((img.width, img.height, img.color, img.resolution), (4, 3, ColorFormat::Rgb24, 300));
        assert_eq!(&img.data[3..6], &[23, 128, 255], "quantized, clipped at 1");

        write_planes(Planes { data: &gray, width: w, height: h, dpi: 300 }, Encoding { format: OutFormat::Tiff, depth: 16, quality: 90, space: plenka_filmscan::color::Space::Srgb, compression: tiff::Compression::default() }, None, &d.join("gray16.tiff")).unwrap();
        let img = read("gray16.tiff");
        assert_eq!(img.color, ColorFormat::Gray16);
        // A gray plane as it is (a preview's), 8-bit.
        write_gray(&plenka_filmscan::frames::Gray { width: w, height: h, dpi: 100.0, data: ramp.clone() }, 8, &d.join("plain8.tiff")).unwrap();
        let plain = read("plain8.tiff");
        assert_eq!((plain.width, plain.height, plain.resolution, plain.data[11]), (4, 3, 100, 255));
        assert_eq!(u16::from_le_bytes([img.data[22], img.data[23]]), 65535);

        for (planes, name) in [(&gray, "gray.jpg"), (&rgb, "rgb.jpg")] {
            write_planes(Planes { data: planes, width: w, height: h, dpi: 300 }, Encoding { format: OutFormat::Jpeg, depth: 16, quality: 90, space: plenka_filmscan::color::Space::Srgb, compression: tiff::Compression::default() }, None, &d.join(name)).unwrap();
            let b = std::fs::read(d.join(name)).unwrap();
            assert_eq!((&b[..2], &b[b.len() - 2..]), (&[0xFF, 0xD8][..], &[0xFF, 0xD9][..]), "{name}");
            assert!(b.windows(11).any(|x| x == b"ICC_PROFILE"), "{name}: ICC profile");
        }

        write_linear_dng(Planes { data: &gray, width: w, height: h, dpi: 300 }, 0.5, None, tiff::Compression::default(), &d.join("lin.dng")).unwrap();
        let img = read("lin.dng");
        assert_eq!(u16::from_le_bytes([img.data[22], img.data[23]]), 32768, "1 is half scale: one stop of headroom");
    }

    #[test]
    fn annotated_preview() {
        let d = tmp_dir("annotate");
        let img = plenka_drivers::esci::job::Image { width: 20, height: 10, color: ColorFormat::Gray16, resolution: 100, data: vec![0; 400] };
        let det = Detection {
            strips: vec![Rect { x: 0, y: 0, width: 20, height: 10 }],
            frames: vec![Rect { x: 2, y: 2, width: 12, height: 6 }],
            fits: vec![plenka_filmscan::frames::Fit::Found],
            base_levels: vec![0.9],
        };
        write_annotated(&img, &det, &d.join("a.tiff")).unwrap();
        let a = tiff::read(&d.join("a.tiff")).unwrap();
        assert_eq!((a.width, a.height, a.color), (20, 10, ColorFormat::Gray8));
        let at = |x: usize, y: usize| a.data[y * 20 + x];
        assert_eq!((at(0, 0), at(2, 2), at(3, 3), at(5, 5)), (128, 255, 255, 0), "strip gray, frame white and 2 px thick");
        assert_eq!(at(4, 2), 0, "dashed every 4 px");
    }
}
