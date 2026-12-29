// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The files imported: what they say of themselves, their pixels, and the
//! small operations on these.

use super::color::Profile;
use super::MAX_DPI;
use crate::tiff;
use anyhow::{bail, ensure, Context, Result};
use plenka_drivers::esci::job::{ColorFormat, Image};
use plenka_filmscan::color::Space;
use rayon::prelude::*;
use std::path::Path;
use std::sync::Arc;

/// What a file says before it is decoded.
#[derive(Clone)]
pub struct Head {
    pub size: (u32, u32),
    pub gray: bool,
    pub jpeg: bool,
    pub bits: u32,
    /// 0: it does not say.
    pub dpi: u32,
    pub orientation: u32,
    /// Its color profile, read.
    pub profile: Option<Arc<Result<Profile, String>>>,
    pub fourth: Option<tiff::Fourth>,
}

/// The bytes of a file: one of a disk, that the memory holds.
pub fn read(path: &Path) -> Result<Vec<u8>> {
    let m = std::fs::metadata(path)?;
    ensure!(m.is_file(), "not a file");
    ensure!(crate::perf::available_mb().is_none_or(|mb| m.len() < mb << 20), "not enough memory for a file of this size");
    Ok(std::fs::read(path)?)
}

fn is_jpeg(d: &[u8]) -> bool {
    d.starts_with(&[0xff, 0xd8, 0xff])
}

/// The color profile `icc`, read once: it is asked about at every change of a choice.
fn profile(icc: Option<Vec<u8>>, gray: bool) -> Option<Arc<Result<Profile, String>>> {
    icc.map(|icc| Arc::new(Profile::read(&icc, gray).map_err(|e| format!("{e:#}"))))
}

impl Head {
    pub fn of(d: &[u8]) -> Result<Head> {
        if is_jpeg(d) {
            let mut j = jpeg(d);
            j.decode_headers().map_err(|e| anyhow::anyhow!("not a JPEG that can be read: {e:?}"))?;
            let info = j.info().context("a JPEG without a picture")?;
            let gray = match info.components {
                1 => true,
                3 => false,
                4 => bail!("a CMYK JPEG, for a press: save it as RGB first"),
                n => bail!("a JPEG of {n} channels"),
            };
            whole(d)?;
            let exif = j.exif().map(|e| Exif::read(e)).unwrap_or_default();
            let dpi = exif.dpi.or_else(|| jfif_dpi(d)).unwrap_or(0);
            return Ok(Head { size: (info.width.into(), info.height.into()), gray, jpeg: true, bits: 8, dpi, orientation: exif.orientation.unwrap_or(1), profile: profile(j.icc_profile(), gray), fourth: None });
        }
        if d.starts_with(b"MM\0") {
            bail!("a big-endian TIFF: save it again as an ordinary (Intel) one");
        }
        if !d.starts_with(b"II") {
            bail!("neither a JPEG nor a TIFF");
        }
        let h = tiff::picture_head(d)?;
        let gray = match h.samples {
            1 => true,
            3 | 4 => false,
            n => bail!("a TIFF of {n} channels"),
        };
        ensure!(matches!(h.bits, 8 | 16), "a TIFF of {} bits: 8 or 16 are read", h.bits);
        Ok(Head { size: (h.width, h.height), gray, jpeg: false, bits: h.bits, dpi: h.dpi, orientation: if (1..=8).contains(&h.orientation) { h.orientation } else { 1 }, profile: profile(h.icc, gray), fourth: h.fourth })
    }
}

/// What an EXIF block says that matters here: a small TIFF, in either order of
/// bytes.
#[derive(Debug, Default, PartialEq)]
pub struct Exif {
    pub orientation: Option<u32>,
    pub dpi: Option<u32>,
}

impl Exif {
    pub fn read(d: &[u8]) -> Exif {
        let d = d.strip_prefix(b"Exif\0\0").unwrap_or(d);
        let big = d.starts_with(b"MM");
        let num = |at: usize, n: usize| -> Option<u32> {
            let b = d.get(at..at.checked_add(n)?)?;
            let add = |v: u32, &x: &u8| v << 8 | u32::from(x);
            Some(if big { b.iter().fold(0, add) } else { b.iter().rev().fold(0, add) })
        };
        let mut exif = Exif::default();
        if num(2, 2) != Some(42) {
            return exif;
        }
        let Some(ifd) = num(4, 4).map(|v| v as usize) else { return exif };
        let (mut density, mut unit) = (None, 2);
        for i in 0..num(ifd, 2).unwrap_or(0) as usize {
            let at = ifd + 2 + 12 * i;
            let short = || num(at + 8, 2);
            match num(at, 2) {
                Some(274) => exif.orientation = short().filter(|o| (1..=8).contains(o)),
                Some(282) => {
                    density = num(at + 8, 4).map(|v| v as usize).and_then(|p| Some((num(p, 4)?, num(p.checked_add(4)?, 4)?))).filter(|d| d.1 > 0).map(|(a, b)| f64::from(a) / f64::from(b));
                }
                Some(296) => unit = short().unwrap_or(2),
                None => break,
                _ => {}
            }
        }
        exif.dpi = density.map(|v| if unit == 3 { v * 2.54 } else { v }).map(|v| v.round()).filter(|&v| v >= 1.0 && v <= MAX_DPI.into()).map(|v| v as u32);
        exif
    }
}

/// A JPEG's decoder: color given as RGB, gray as gray.
fn jpeg(d: &[u8]) -> zune_jpeg::JpegDecoder<zune_jpeg::zune_core::bytestream::ZCursor<&[u8]>> {
    use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
    let options = DecoderOptions::default().set_max_width(u16::MAX.into()).set_max_height(u16::MAX.into());
    let mut j = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(d), options);
    if j.decode_headers().is_ok() && j.info().is_some_and(|i| i.components == 1) {
        return zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(d), options.jpeg_set_out_colorspace(ColorSpace::Luma));
    }
    zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(d), options)
}

/// The resolution a JPEG's first segment (JFIF) gives; the decoder does not tell it.
fn jfif_dpi(d: &[u8]) -> Option<u32> {
    let s = d.get(2..18).filter(|s| s.starts_with(&[0xff, 0xe0]) && &s[4..9] == b"JFIF\0")?;
    let x = u16::from_be_bytes([s[12], s[13]]);
    match s[11] {
        1 => Some(x.into()),
        // Per centimetre.
        2 => Some((f64::from(x) * 2.54).round() as u32),
        _ => None,
    }
}

/// Refuse a JPEG cut short, which the decoder ends in gray: its segments are
/// followed to its end mark. What comes after (a phone's film, another picture) is
/// not its own.
pub fn whole(d: &[u8]) -> Result<()> {
    let end = || -> Option<()> {
        let mut at = 2;
        loop {
            // To the next mark: in a scan, not a stuffed 0xff, nor a restart.
            at += d.get(at..)?.windows(2).position(|w| w[0] == 0xff && !matches!(w[1], 0 | 0xff | 0xd0..=0xd7))?;
            if d[at + 1] == 0xd9 {
                return Some(());
            }
            at += 2 + usize::from(u16::from_be_bytes([*d.get(at + 2)?, *d.get(at + 3)?])).max(2);
        }
    };
    end().context("a JPEG cut short")
}

/// How many bytes of pixels one of a JPEG may give, even a blank one.
const MOST_EXPANDED: usize = 4096;

/// The pixels of a file, not turned yet; and its infrared.
pub fn decode(d: &[u8], head: &Head) -> Result<(Image, Option<Image>)> {
    if !head.jpeg {
        return Ok(tiff::parse_picture(d)?);
    }
    let (color, n) = if head.gray { (ColorFormat::Gray8, 1) } else { (ColorFormat::Rgb24, 3) };
    let size = head.size.0 as usize * head.size.1 as usize * n;
    // Checked against the file before allocating: a header alone asks for nothing.
    ensure!(size / MOST_EXPANDED <= d.len(), "damaged JPEG: larger than the file can hold");
    // It, and the 16 bits made of it.
    if crate::perf::available_mb().is_some_and(|mb| (size as u64).saturating_mul(4) > mb << 20) {
        bail!("not enough memory for the picture ({} x {} pixels)", head.size.0, head.size.1);
    }
    let data = jpeg(d).decode().map_err(|e| anyhow::anyhow!("damaged JPEG: {e:?}"))?;
    ensure!(data.len() == size, "damaged JPEG: {} bytes of pixels for {size}", data.len());
    Ok((Image { width: head.size.0, height: head.size.1, color, resolution: 0, data }, None))
}

/// Whether linear RGB values are a color negative's: its mask leaves the clear
/// parts orange, and red over green over blue nearly everywhere.
pub fn orange(v: &[f32]) -> bool {
    let px = v.as_chunks::<3>().0;
    if px.is_empty() {
        return false;
    }
    let clear = |c: usize| {
        let mut all: Vec<f32> = px.iter().map(|p| p[c]).collect();
        let k = all.len() * 95 / 100;
        *all.select_nth_unstable_by(k, f32::total_cmp).1
    };
    let ordered = px.iter().filter(|p| p[0] >= p[1] && p[1] >= p[2]).count();
    ordered * 100 >= px.len() * 85 && clear(0) > 1.3 * clear(1) && clear(0) > 2.0 * clear(2)
}

/// `img` with a long side of `edge` pixels at most, one of its pixels for each.
pub fn reduced(img: &Image, edge: u32) -> Image {
    let (w, h, px) = (img.width as usize, img.height as usize, img.color.bytes_per_pixel() as usize);
    let step = w.max(h).div_ceil(edge.max(1) as usize).max(1);
    let (nw, nh) = (w / step, h / step);
    if step == 1 || nw == 0 || nh == 0 {
        return img.clone();
    }
    let at = |k: usize| k * step + step / 2;
    let data = (0..nh).flat_map(|y| (0..nw).flat_map(move |x| (at(y) * w + at(x)) * px..(at(y) * w + at(x)) * px + px)).map(|i| img.data[i]).collect();
    Image { width: nw as u32, height: nh as u32, color: img.color, resolution: img.resolution, data }
}

/// Pixels a thread takes at once.
const BLOCK: usize = 1 << 14;

/// `img` in one channel (`gray`) or three. A color picture is only made gray
/// when it is, within what a JPEG adds: gray saved as RGB; or when `tinted`,
/// black and white film whose base has a color. Green, the sharpest, is kept.
pub fn channels(img: Image, gray: bool, tinted: bool) -> Result<Image> {
    if (img.color.samples_per_pixel() == 1) == gray {
        return Ok(img);
    }
    let deep = img.color.bits_per_sample() == 16;
    if gray && !tinted {
        ensure!(if deep { neutral::<2>(&img.data) } else { neutral::<1>(&img.data) }, "a color picture, and the roll's scans are gray: import it into another folder");
    }
    let (color, data) = match (gray, deep) {
        (true, true) => (ColorFormat::Gray16, green::<6, 2>(&img.data)),
        (true, false) => (ColorFormat::Gray8, green::<3, 1>(&img.data)),
        (false, true) => (ColorFormat::Rgb48, thrice::<2, 6>(&img.data)),
        (false, false) => (ColorFormat::Rgb24, thrice::<1, 3>(&img.data)),
    };
    Ok(Image { color, data, ..img })
}

/// The middle sample, of `S` bytes, of each pixel, of `P`.
fn green<const P: usize, const S: usize>(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0; data.len() / P * S];
    out.par_chunks_mut(BLOCK * S).zip(data.par_chunks(BLOCK * P)).for_each(|(out, data)| {
        for (o, p) in out.as_chunks_mut::<S>().0.iter_mut().zip(data.as_chunks::<P>().0) {
            o.copy_from_slice(&p[S..2 * S]);
        }
    });
    out
}

/// Each sample, of `S` bytes, three times: a pixel of `P`.
fn thrice<const S: usize, const P: usize>(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0; data.len() / S * P];
    out.par_chunks_mut(BLOCK * P).zip(data.par_chunks(BLOCK * S)).for_each(|(out, data)| {
        for (o, v) in out.as_chunks_mut::<P>().0.iter_mut().zip(data.as_chunks::<S>().0) {
            for k in 0..3 {
                o[k * S..][..S].copy_from_slice(v);
            }
        }
    });
    out
}

/// How far apart the channels of a gray picture are at most, of a JPEG's 255.
const NEAR_GRAY: u8 = 4;

/// Whether RGB pixels of linear samples of `S` bytes are gray, as they are seen.
fn neutral<const S: usize>(data: &[u8]) -> bool {
    // By a table: the curve is slow.
    let top = if S == 2 { 65535usize } else { 255 };
    let seen: Vec<u8> = (0..=top).map(|v| (Space::Srgb.encode(v as f32 / top as f32) * 255.0) as u8).collect();
    let at = |b: &[u8; S]| seen[b.iter().rev().fold(0, |v, &x| v << 8 | usize::from(x))];
    data.par_chunks(BLOCK * 3 * S).all(|part| {
        part.as_chunks::<S>().0.as_chunks::<3>().0.iter().all(|[r, g, b]| {
            let g = at(g);
            at(r).abs_diff(g) <= NEAR_GRAY && at(b).abs_diff(g) <= NEAR_GRAY
        })
    })
}
