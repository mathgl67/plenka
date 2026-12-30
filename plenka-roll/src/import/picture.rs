// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The files imported: what they say of themselves, their pixels, and the
//! small operations on these.

use super::color::Profile;
use super::raw::{self, Raw};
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
    /// A camera's raw file.
    pub raw: Option<Arc<Raw>>,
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
        // Before the rest: its thumbnail would be taken for it.
        if raw::is_raw(d) {
            return raw::head(d);
        }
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
            return Ok(Head { size: (info.width.into(), info.height.into()), gray, jpeg: true, bits: 8, dpi, orientation: exif.orientation.unwrap_or(1), profile: profile(j.icc_profile(), gray), fourth: None, raw: None });
        }
        if d.starts_with(b"MM\0") {
            bail!("a big-endian TIFF: save it again as an ordinary (Intel) one");
        }
        if !d.starts_with(b"II") {
            bail!("neither a JPEG, a TIFF nor a camera's raw file that is known");
        }
        let h = tiff::picture_head(d)?;
        let gray = match h.samples {
            1 => true,
            3 | 4 => false,
            n => bail!("a TIFF of {n} channels"),
        };
        ensure!(matches!(h.bits, 8 | 16), "a TIFF of {} bits: 8 or 16 are read", h.bits);
        Ok(Head { size: (h.width, h.height), gray, jpeg: false, bits: h.bits, dpi: h.dpi, orientation: if (1..=8).contains(&h.orientation) { h.orientation } else { 1 }, profile: profile(h.icc, gray), fourth: h.fourth, raw: None })
    }
}

/// The tags of a TIFF, in either order of bytes: those of a raw file, or of an EXIF block.
pub struct Tags<'a> {
    d: &'a [u8],
    big: bool,
    /// Where its first directory is.
    start: usize,
}

struct Entry {
    tag: u32,
    kind: u32,
    count: u32,
    /// Where its value is, or the place of it.
    at: usize,
}

impl<'a> Tags<'a> {
    pub fn of(d: &'a [u8]) -> Option<Tags<'a>> {
        let big = d.starts_with(b"MM");
        let mut t = Tags { d, big, start: 0 };
        t.start = Some(()).filter(|()| (big || d.starts_with(b"II")) && t.num(2, 2) == Some(42)).and_then(|()| t.num(4, 4))? as usize;
        Some(t)
    }

    /// The number of `n` bytes at `at`.
    fn num(&self, at: usize, n: usize) -> Option<u32> {
        let b = self.d.get(at..at.checked_add(n)?)?;
        let add = |v: u32, &x: &u8| v << 8 | u32::from(x);
        Some(if self.big { b.iter().fold(0, add) } else { b.iter().rev().fold(0, add) })
    }

    fn entries(&self, at: usize) -> impl Iterator<Item = Entry> + '_ {
        let n = self.num(at, 2).unwrap_or(0) as usize;
        (0..n).map_while(move |i| {
            let at = at.checked_add(2 + 12 * i)?;
            Some(Entry { tag: self.num(at, 2)?, kind: self.num(at + 2, 2)?, count: self.num(at + 4, 4)?, at: at + 8 })
        })
    }

    /// The first value of `e`, a SHORT or a LONG.
    fn value(&self, e: &Entry) -> Option<u32> {
        self.num(e.at, if e.kind == 3 { 2 } else { 4 })
    }

    /// The value of the tag `tag` of the first picture.
    pub fn first(&self, tag: u32) -> Option<u32> {
        self.entries(self.start).find(|e| e.tag == tag).and_then(|e| self.value(&e))
    }

    /// The values of the largest picture any of its directories tells; none when a tag
    /// has more of them than the file holds, or there are more directories than a camera
    /// writes: one not looked at might ask for anything.
    pub fn largest(&self) -> Option<u64> {
        const DIRECTORIES: usize = 64;
        // The directories, one after the other or under another (SubIFDs), each once: a file
        // that loops ends.
        let (mut todo, mut done, mut most) = (vec![self.start], std::collections::HashSet::new(), 0);
        while let Some(at) = todo.pop() {
            if !done.insert(at) {
                continue;
            }
            if done.len() > DIRECTORIES {
                return None;
            }
            let (mut w, mut h, mut tile, mut samples, mut n) = (0, 0, (0, 0), 1, 0);
            for e in self.entries(at) {
                n += 1;
                let each = match e.kind {
                    1 | 2 | 6 | 7 => 1,
                    3 | 8 => 2,
                    5 | 10 | 12 => 8,
                    _ => 4,
                };
                if u64::from(e.count) * each > self.d.len() as u64 {
                    return None;
                }
                // Of another kind, what is read there would be another number.
                if matches!(e.tag, 256 | 257 | 277 | 322 | 323) && (e.count != 1 || !matches!(e.kind, 3 | 4)) {
                    return None;
                }
                let of = |most: u32| most.max(self.value(&e).unwrap_or(0));
                match e.tag {
                    256 => w = of(w),
                    257 => h = of(h),
                    277 => samples = of(samples),
                    322 => tile.0 = of(tile.0),
                    323 => tile.1 = of(tile.1),
                    // EXIF's too.
                    34665 => todo.extend(self.num(e.at, 4).map(|v| v as usize)),
                    330 if e.count == 1 => todo.extend(self.num(e.at, 4).map(|v| v as usize)),
                    330 => {
                        let list = self.num(e.at, 4).unwrap_or(0) as usize;
                        todo.extend((0..e.count.min(16) as usize).filter_map(|i| self.num(list.checked_add(4 * i)?, 4)).map(|v| v as usize));
                    }
                    _ => {}
                }
            }
            // Whole tiles are read, past the picture's sides.
            let side = |a: u32, tile: u32| u64::from(if tile == 0 { a } else { a.max(tile) });
            most = most.max(side(w, tile.0).saturating_mul(side(h, tile.1)).saturating_mul(samples.into()));
            todo.extend(at.checked_add(2 + 12 * n).and_then(|p| self.num(p, 4)).filter(|&p| p != 0).map(|p| p as usize));
        }
        Some(most)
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
        let mut exif = Exif::default();
        let Some(t) = Tags::of(d.strip_prefix(b"Exif\0\0").unwrap_or(d)) else { return exif };
        let (mut density, mut unit) = (None, 2);
        for e in t.entries(t.start) {
            match e.tag {
                274 => exif.orientation = t.num(e.at, 2).filter(|o| (1..=8).contains(o)),
                282 => {
                    density = t.num(e.at, 4).map(|v| v as usize).and_then(|p| Some((t.num(p, 4)?, t.num(p.checked_add(4)?, 4)?))).filter(|d| d.1 > 0).map(|(a, b)| f64::from(a) / f64::from(b));
                }
                296 => unit = t.num(e.at, 2).unwrap_or(2),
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

/// A small JPEG (a camera's live view) as RGB: its width, height and values. None: one that
/// does not read, or is not small.
pub fn small_jpeg(d: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut j = jpeg(d);
    j.decode_headers().ok()?;
    let (w, h) = j.dimensions()?;
    if w * h == 0 || w > 4096 || h > 4096 {
        return None;
    }
    let data = j.decode().ok()?;
    match data.len() / (w * h) {
        3 => Some((w, h, data)),
        1 => Some((w, h, data.iter().flat_map(|&v| [v; 3]).collect())),
        _ => None,
    }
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
    if head.raw.is_some() {
        return Ok((raw::decode(d, head, None)?.image, None));
    }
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

/// Whether linear RGB values are of one hue, that of a light through silver: each
/// channel the same part of the whole nearly everywhere.
pub fn one_hue(v: &[f32]) -> bool {
    let of = |p: &[f32; 3]| {
        let sum: f32 = p.iter().sum();
        [p[0] / sum, p[2] / sum]
    };
    // The holder's black says nothing.
    let parts: Vec<[f32; 2]> = v.as_chunks::<3>().0.iter().filter(|p| p.iter().sum::<f32>() > 0.03 && p.iter().all(|&v| v < 1.0)).map(of).collect();
    if parts.is_empty() {
        return false;
    }
    let middle = |c: usize| {
        let mut all: Vec<f32> = parts.iter().map(|p| p[c]).collect();
        let k = all.len() / 2;
        *all.select_nth_unstable_by(k, f32::total_cmp).1
    };
    let m = [middle(0), middle(1)];
    let near = parts.iter().filter(|p| (p[0] - m[0]).abs() < 0.03 && (p[1] - m[1]).abs() < 0.03).count();
    near * 100 >= parts.len() * 95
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

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` directories one after the other, the last of a picture `side` wide and high.
    fn chain(n: usize, side: u32) -> Vec<u8> {
        let mut d = b"II*\0\x08\0\0\0".to_vec();
        for k in 1..=n {
            let side = if k == n { side } else { 1 };
            d.extend(2u16.to_le_bytes());
            for tag in [256u16, 257] {
                d.extend([&tag.to_le_bytes()[..], &4u16.to_le_bytes(), &1u32.to_le_bytes(), &side.to_le_bytes()].concat());
            }
            let next = if k == n { 0 } else { d.len() as u32 + 4 };
            d.extend(next.to_le_bytes());
        }
        d
    }

    #[test]
    fn no_directory_hides_a_large_picture() {
        let largest = |d: &[u8]| Tags::of(d).unwrap().largest();
        assert_eq!(largest(&chain(1, 50_000)), Some(2_500_000_000));
        assert_eq!(largest(&chain(64, 50_000)), Some(2_500_000_000));
        // More than are looked at: not believed.
        assert_eq!(largest(&chain(65, 50_000)), None);
        // The last leads back to the first: each looked at once.
        let mut d = chain(3, 7);
        let end = d.len() - 4;
        d[end..].copy_from_slice(&8u32.to_le_bytes());
        assert_eq!(largest(&d), Some(49));
    }
}
