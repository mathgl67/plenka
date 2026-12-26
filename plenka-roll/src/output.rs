// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Writing images: linear TIFF scans, positives (TIFF, JPEG, DNG),
//! annotated previews.

use crate::exif::Info;
use crate::atomic::{self, Durable};
use crate::settings::*;
use crate::imageops::*;
use crate::{icc, tiff};
use anyhow::{bail, Result};
use plenka_drivers::esci::job::ColorFormat;
use plenka_filmscan::samples::{fill_u16, fill_u8};
use rayon::prelude::*;
use std::path::Path;

/// Pixels made at once by a thread.
const CHUNK: usize = 1 << 13;

/// Gray or color planes of `n` pixels as samples `T`, pixel by pixel:
/// `fill` rounds a run of a plane, `put` writes a sample in the output's
/// `U` (`per` of them).
fn interleave<T: Copy + Default, U: Copy + Default + Send>(planes: &[Vec<f32>], n: usize, fill: impl Fn(&mut [T], &[f32]) + Sync, per: usize, put: impl Fn(&mut [U], T) + Sync) -> Result<Vec<U>> {
    let spp = planes.len();
    if !matches!(spp, 1 | 3) {
        bail!("{spp} planes");
    }
    let mut out = vec![U::default(); n * spp * per];
    out.par_chunks_mut(CHUNK * spp * per).enumerate().for_each_init(
        || vec![T::default(); CHUNK],
        |run, (k, o)| {
            let run = &mut run[..o.len() / (spp * per)];
            for (c, p) in planes.iter().enumerate() {
                fill(run, &p[k * CHUNK..n]);
                for (px, &v) in o.chunks_exact_mut(spp * per).zip(run.iter()) {
                    put(&mut px[c * per..(c + 1) * per], v);
                }
            }
        },
    );
    Ok(out)
}

/// The planes as 8-bit samples.
fn samples8(planes: &[Vec<f32>], n: usize) -> Result<Vec<u8>> {
    interleave(planes, n, fill_u8, 1, |o, v: u8| o[0] = v)
}

/// The planes as 16-bit samples, little-endian.
fn samples16(planes: &[Vec<f32>], n: usize) -> Result<Vec<u8>> {
    interleave(planes, n, |o, v| fill_u16(o, v, 1.0), 2, |o, v: u16| o.copy_from_slice(&v.to_le_bytes()))
}

/// Write a 0..1 gray plane as an 8- or 16-bit TIFF.
pub fn write_gray(g: &plenka_filmscan::frames::Gray, depth: u8, path: &std::path::Path) -> Result<()> {
    write_plane(g.width, g.height, &g.data, (depth, tiff::Compression::default()), g.dpi as u32, None, path)
}

/// `store`: bits per sample and compression; `info`: what is known about
/// the picture, to embed (see [`crate::exif`]).
pub fn write_plane(w: usize, h: usize, data: &[f32], store: (u8, tiff::Compression), dpi: u32, info: Option<&Info>, path: &std::path::Path) -> Result<()> {
    let (depth, compression) = store;
    let mut bytes = vec![0u8; data.len() * if depth == 8 { 1 } else { 2 }];
    let color = if depth == 8 {
        bytes.par_chunks_mut(CHUNK).zip(data.par_chunks(CHUNK)).for_each(|(o, v)| fill_u8(o, v));
        ColorFormat::Gray8
    } else {
        bytes.par_chunks_mut(2 * CHUNK).zip(data.par_chunks(CHUNK)).for_each_init(
            || vec![0u16; CHUNK],
            |run, (o, v)| {
                fill_u16(&mut run[..v.len()], v, 1.0);
                o.as_chunks_mut::<2>().0.iter_mut().zip(run.iter()).for_each(|(o, v)| *o = v.to_le_bytes());
            },
        );
        ColorFormat::Gray16
    };
    let out = plenka_drivers::esci::job::Image { width: w as u32, height: h as u32, color, resolution: dpi, data: bytes };
    write_positive(&out, plenka_filmscan::color::Space::Srgb, info, compression, path)
}

/// Write a positive encoded in `space` (gray: the sRGB curve) with its ICC
/// profile and what is known about it if anything.
pub fn write_positive(img: &plenka_drivers::esci::job::Image, space: plenka_filmscan::color::Space, info: Option<&Info>, c: tiff::Compression, path: &std::path::Path) -> Result<()> {
    let icc = if img.color.samples_per_pixel() == 1 { icc::gray_srgb() } else { icc::rgb(space) };
    atomic::write_with(path, Durable::Later, |file| Ok(tiff::write_with_extras(file, img, Some(&icc), info, c)?))
}

/// Write a raw scan with its [`tiff::ScanMeta`].
pub fn write_scan(img: &plenka_drivers::esci::job::Image, meta: &tiff::ScanMeta, c: tiff::Compression, path: &std::path::Path) -> Result<()> {
    atomic::write_with(path, Durable::Disk, |file| Ok(tiff::write_scan(file, img, meta, c)?))
}

pub fn write_tiff(img: &plenka_drivers::esci::job::Image, path: &std::path::Path) -> Result<()> {
    atomic::write_with(path, Durable::Later, |file| Ok(tiff::write(file, img)?))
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
pub fn write_planes(p: Planes<'_>, e: Encoding, info: Option<&Info>, path: &Path) -> Result<()> {
    let Planes { data: planes, width: w, height: h, dpi } = p;
    let Encoding { format, depth, quality, space, compression } = e;
    let n = w * h;
    if format == OutFormat::Jpeg {
        if w > 65535 || h > 65535 {
            bail!("{} x {} px is too large for JPEG", w, h);
        }
        let ch = planes.len();
        let data: Vec<u8> = samples8(planes, n)?;
        return atomic::write_with(path, Durable::Later, |file| {
            let mut enc = jpeg_encoder::Encoder::new(file, quality);
            enc.set_density(jpeg_encoder::PixelDensity::dpi(dpi.min(65535) as u16));
            // First: some readers look no further.
            if let Some(e) = info.and_then(|i| i.exif.segment(dpi)) {
                enc.add_app_segment(1, e).map_err(|e| anyhow::anyhow!("EXIF: {e}"))?;
            }
            enc.add_icc_profile(&if ch == 1 { icc::gray_srgb() } else { icc::rgb(space) }).map_err(|e| anyhow::anyhow!("{e}"))?;
            if let Some(Info { xmp: x, .. }) = info {
                // XMP in JPEG: APP1 with Adobe's namespace as header.
                let segment = [&b"http://ns.adobe.com/xap/1.0/\0"[..], &x[..]].concat();
                enc.add_app_segment(1, segment).map_err(|e| anyhow::anyhow!("XMP: {e}"))?;
            }
            let color = if ch == 1 { jpeg_encoder::ColorType::Luma } else { jpeg_encoder::ColorType::Rgb };
            enc.encode(&data, w as u16, h as u16, color).map_err(|e| anyhow::anyhow!("JPEG: {e}"))
        });
    }
    if planes.len() == 1 {
        return write_plane(w, h, &planes[0], (depth, compression), dpi, info, path);
    }
    let (color, bytes) = if depth == 8 { (ColorFormat::Rgb24, samples8(planes, n)?) } else { (ColorFormat::Rgb48, samples16(planes, n)?) };
    let img = plenka_drivers::esci::job::Image { width: w as u32, height: h as u32, color, resolution: dpi, data: bytes };
    write_positive(&img, space, info, compression, path)
}

/// The long edge of a DNG's preview: enough for a screen.
const PREVIEW_EDGE: usize = 2048;

/// The preview of a DNG's planes: as a raw converter first shows them,
/// `exposure` applied, the highlights rolled off.
fn preview(p: Planes<'_>, exposure: f32) -> Result<tiff::Preview> {
    let (w, h) = plenka_filmscan::resize::fit(p.width, p.height, PREVIEW_EDGE);
    let (k, knee) = (2f32.powf(exposure), plenka_filmscan::negative::Tone::default().shoulder);
    let small: Vec<Vec<f32>> = p.data.par_iter().map(|d| {
        let mut out = if (w, h) == (p.width, p.height) { d.clone() } else { plenka_filmscan::resize::resample(d, p.width, p.height, w, h) };
        out.iter_mut().for_each(|v| *v = plenka_filmscan::negative::srgb_encode(plenka_filmscan::negative::shoulder((*v * k).max(0.0), knee)));
        out
    }).collect();
    let mut jpeg = Vec::new();
    let mut enc = jpeg_encoder::Encoder::new(&mut jpeg, 85);
    enc.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
    let color = if small.len() == 1 { jpeg_encoder::ColorType::Luma } else { jpeg_encoder::ColorType::Rgb };
    enc.encode(&samples8(&small, w * h)?, w as u16, h as u16, color).map_err(|e| anyhow::anyhow!("the preview's JPEG: {e}"))?;
    Ok(tiff::Preview { width: w as u32, height: h as u32, channels: small.len() as u32, jpeg })
}

/// Write scene-linear planes (1 = white point) as a 16-bit linear DNG with
/// one stop of headroom above white; `exposure` (stops) goes in
/// BaselineExposure; compressed (lossless JPEG) unless `c` says none; with a
/// preview.
pub fn write_linear_dng(p: Planes<'_>, exposure: f32, info: Option<&Info>, c: tiff::Compression, path: &Path) -> Result<()> {
    let Planes { data: planes, width: w, height: h, dpi } = p;
    // One stop of headroom: 2 is full scale.
    let data: Vec<u16> = interleave(planes, w * h, |o, v| fill_u16(o, v, 0.5), 1, |o, v: u16| o[0] = v)?;
    let dng = tiff::Dng { width: w as u32, height: h as u32, channels: planes.len() as u32, data: &data, dpi };
    let preview = preview(p, exposure)?;
    atomic::write_with(path, Durable::Later, |file| Ok(tiff::write_dng(file, &dng, exposure + 1.0, Some(preview), info, c)?))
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

    /// A DNG's preview: a JPEG of a screen's size at most, found from the
    /// first directory, which stays the raw picture's.
    #[test]
    fn a_dng_has_a_preview() {
        let d = tmp_dir("dng-preview");
        let (w, h) = (2400, 31);
        let plane: Vec<f32> = (0..w * h).map(|i| (i % w) as f32 / w as f32).collect();
        for channels in [1, 3] {
            let path = d.join(format!("{channels}.dng"));
            write_linear_dng(Planes { data: &vec![plane.clone(); channels], width: w, height: h, dpi: 300 }, 0.5, None, tiff::Compression::default(), &path).unwrap();
            let img = tiff::read(&path).unwrap();
            assert_eq!((img.width as usize, img.height as usize), (w, h));
            let b = std::fs::read(&path).unwrap();
            let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as usize;
            let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
            // The value of a tag of the directory at `ifd`.
            let tag = |ifd: usize, tag: usize| (0..u16_at(ifd)).map(|k| ifd + 2 + 12 * k).find(|&e| u16_at(e) == tag).map(|e| if u16_at(e + 2) == 3 { u16_at(e + 8) } else { u32_at(e + 8) });
            let (raw, sub) = (u32_at(4), tag(u32_at(4), 330).unwrap());
            assert_eq!((tag(raw, 254), tag(sub, 254), tag(sub, 259)), (Some(0), Some(1), Some(7)));
            assert_eq!((tag(sub, 256), tag(sub, 257), tag(sub, 277)), (Some(2048), Some(26), Some(channels)));
            let jpeg = &b[tag(sub, 273).unwrap()..][..tag(sub, 279).unwrap()];
            assert!(jpeg.starts_with(&[0xFF, 0xD8]) && jpeg.ends_with(&[0xFF, 0xD9]));
        }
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
