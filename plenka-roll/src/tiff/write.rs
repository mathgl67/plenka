// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Writing: strips, compressed or not, and the tags.

use super::{Compression, ScanMeta, LONG8};
use crate::exif::Info;
use plenka_drivers::esci::job::Image;
use rayon::prelude::*;
use std::borrow::Cow;
use std::io::{self, Write};

/// The Deflate level: on 16-bit scans, whose low bits are grain, higher
/// levels take much longer for a file a few percent smaller.
const LEVEL: u32 = 6;

/// Bytes of pixels in a compressed strip, about.
const STRIP_BYTES: usize = 1 << 20;

/// Pixels to store, row by row: `samples` per pixel of `bytes` each.
#[derive(Clone, Copy)]
struct Raster<'a> {
    data: &'a [u8],
    width: u32,
    height: u32,
    samples: u32,
    bytes: u32,
}

impl<'a> Raster<'a> {
    fn of(img: &'a Image) -> Raster<'a> {
        let color = img.color;
        Raster { data: &img.data, width: img.width, height: img.height, samples: color.samples_per_pixel(), bytes: color.bits_per_sample() / 8 }
    }

    fn row_bytes(&self) -> usize {
        self.width as usize * (self.samples * self.bytes) as usize
    }
}

/// Horizontal differencing (TIFF Predictor 2) of one row, in place.
pub(super) fn predict(row: &mut [u8], samples: usize, bytes: usize) {
    if bytes == 2 {
        for i in (samples..row.len() / 2).rev() {
            let (a, b) = (u16::from_le_bytes([row[2 * i], row[2 * i + 1]]), u16::from_le_bytes([row[2 * (i - samples)], row[2 * (i - samples) + 1]]));
            row[2 * i..2 * i + 2].copy_from_slice(&a.wrapping_sub(b).to_le_bytes());
        }
    } else {
        for i in (samples..row.len()).rev() {
            row[i] = row[i].wrapping_sub(row[i - samples]);
        }
    }
}

pub(super) fn deflate(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::with_capacity(data.len() / 2), flate2::Compression::new(LEVEL));
    e.write_all(data).and_then(|()| e.finish()).expect("compressing in memory")
}

/// Write `r` with `tags` (and the strip tags, added here): one strip as it
/// is, or strips of [`STRIP_BYTES`] each predicted and deflated.
fn write_raster(w: impl Write, mut tags: Vec<(u16, Val)>, r: Raster<'_>, c: Compression) -> io::Result<()> {
    let row = r.row_bytes();
    let strips: Vec<Cow<[u8]>> = match c {
        Compression::None => {
            tags.extend([(259, Val::Short(vec![1])), (278, Val::Long(vec![r.height]))]);
            vec![Cow::Borrowed(r.data)]
        }
        Compression::Lossless => {
            let rows = (STRIP_BYTES / row.max(1)).clamp(1, r.height.max(1) as usize);
            tags.extend([(259, Val::Short(vec![8])), (278, Val::Long(vec![rows as u32])), (317, Val::Short(vec![2]))]);
            let (samples, bytes) = (r.samples as usize, r.bytes as usize);
            r.data
                .par_chunks((rows * row).max(1))
                .map(|strip| {
                    let mut strip = strip.to_vec();
                    for line in strip.chunks_mut(row.max(1)) {
                        predict(line, samples, bytes);
                    }
                    Cow::Owned(deflate(&strip))
                })
                .collect()
        }
    };
    let total: u64 = strips.iter().map(|s| s.len() as u64).sum();
    write_ifd(w, tags, &strips, false, Kind::holding(total))
}

/// The tags every image has: size, samples, photometric, resolution.
pub(super) fn image_tags(img: &Image) -> Vec<(u16, Val)> {
    let spp = img.color.samples_per_pixel();
    vec![
        (256, Val::Long(vec![img.width])),
        (257, Val::Long(vec![img.height])),
        (258, Val::Short(vec![img.color.bits_per_sample() as u16; spp as usize])),
        (262, Val::Short(vec![if spp == 1 { 1 } else { 2 }])), // BlackIsZero / RGB
        (277, Val::Short(vec![spp as u16])),
        (282, Val::Rational(vec![(img.resolution, 1)])),
        (283, Val::Rational(vec![(img.resolution, 1)])),
        (284, Val::Short(vec![1])), // chunky
        (296, Val::Short(vec![2])), // inches
    ]
}

/// `img`, compressed (lossless).
pub fn write(w: impl Write, img: &Image) -> io::Result<()> {
    write_with_extras(w, img, None, None, Compression::default())
}

/// `img` with an ICC profile (tag 34675), and what is known about it (XMP,
/// tag 700, and EXIF) when given.
pub fn write_with_extras(w: impl Write, img: &Image, icc: Option<&[u8]>, info: Option<&Info>, c: Compression) -> io::Result<()> {
    let mut tags = image_tags(img);
    if let Some(i) = info {
        tags.push((700, Val::Byte(i.xmp.clone())));
        tags.extend(i.exif.tags(true));
    }
    if let Some(p) = icc {
        tags.push((34675, Val::Undefined(p.to_vec())));
    }
    write_raster(w, tags, Raster::of(img), c)
}

/// A raw scan with its [`ScanMeta`]: as [`write`], plus Make, Model,
/// DateTime, Software, XPosition and YPosition when known.
pub fn write_scan(w: impl Write, img: &Image, meta: &ScanMeta, c: Compression) -> io::Result<()> {
    let mut tags = image_tags(img);
    tags.push((305, Val::Ascii(format!("plenka {}", crate::VERSION))));
    if let Some(m) = &meta.scanner {
        tags.push((271, Val::Ascii(super::maker(m).into())));
        tags.push((272, Val::Ascii(m.clone())));
    }
    if let Some(o) = &meta.original {
        tags.push((269, Val::Ascii(o.clone())));
    }
    if let Some(d) = &meta.date {
        tags.push((306, Val::Ascii(d.clone())));
    }
    if let Some(e) = &meta.exposure {
        tags.push((33434, Val::Rational(vec![e.time])));
        if e.aperture.0 > 0 {
            tags.push((33437, Val::Rational(vec![e.aperture])));
        }
        if e.iso > 0 {
            // SHORT, as EXIF has it, where it holds.
            tags.push((34855, u16::try_from(e.iso).map_or_else(|_| Val::Long(vec![e.iso]), |v| Val::Short(vec![v]))));
        }
    }
    if let Some((x, y)) = meta.position_mm {
        // In inches (ResolutionUnit), to the micrometre.
        let inch = |mm: f64| ((mm.max(0.0) * 1000.0).round() as u32, 25400);
        tags.push((286, Val::Rational(vec![inch(x)])));
        tags.push((287, Val::Rational(vec![inch(y)])));
    }
    write_raster(w, tags, Raster::of(img), c)
}

/// One TIFF tag value for [`write_ifd`].
#[derive(Clone)]
pub(crate) enum Val {
    Short(Vec<u16>),
    Long(Vec<u32>),
    /// Of BigTIFF only.
    Long8(Vec<u64>),
    Byte(Vec<u8>),
    Undefined(Vec<u8>),
    Ascii(String),
    Rational(Vec<(u32, u32)>),
    SRational(Vec<(i32, i32)>),
    /// A directory of its own (EXIF's), which the tag points to.
    Ifd(Vec<(u16, Val)>),
    /// A smaller picture (a DNG's preview): its directory, and its one strip.
    Picture(Vec<(u16, Val)>, Vec<u8>),
}

impl Val {
    fn kind(&self) -> u16 {
        match self {
            Val::Byte(_) => 1,
            Val::Undefined(_) => 7,
            Val::Ascii(_) => 2,
            Val::Short(_) => 3,
            Val::Long(_) | Val::Ifd(_) | Val::Picture(..) => 4,
            Val::Long8(_) => LONG8,
            Val::Rational(_) => 5,
            Val::SRational(_) => 10,
        }
    }

    fn bytes(&self) -> (u32, Vec<u8>) {
        match self {
            Val::Byte(v) | Val::Undefined(v) => (v.len() as u32, v.clone()),
            Val::Ascii(s) => {
                let mut b = s.as_bytes().to_vec();
                b.push(0);
                (b.len() as u32, b)
            }
            Val::Short(v) => (v.len() as u32, v.iter().flat_map(|x| x.to_le_bytes()).collect()),
            Val::Long(v) => (v.len() as u32, v.iter().flat_map(|x| x.to_le_bytes()).collect()),
            Val::Long8(v) => (v.len() as u32, v.iter().flat_map(|x| x.to_le_bytes()).collect()),
            Val::Rational(v) => (v.len() as u32, v.iter().flat_map(|(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat()).collect()),
            Val::SRational(v) => (v.len() as u32, v.iter().flat_map(|(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat()).collect()),
            // Its place, which only the writer knows.
            Val::Ifd(_) | Val::Picture(..) => (1, vec![0; 4]),
        }
    }
}

/// The kind of TIFF: how wide its places in the file are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// 32 bits: up to 4 GiB.
    Classic,
    /// BigTIFF, 64 bits.
    Big,
}

impl Kind {
    /// The kind for `total` bytes of pixels: classic, which every program
    /// reads, as long as they and the tags (16 MiB of them at most) fit.
    pub(super) fn holding(total: u64) -> Kind {
        if total + (16 << 20) <= u64::from(u32::MAX) { Kind::Classic } else { Kind::Big }
    }
}

/// A directory of `tags` alone, without another in it, to be put at `at` in a
/// file of this `kind`: its entries, then the values too long for them.
fn directory(mut tags: Vec<(u16, Val)>, at: usize, kind: Kind) -> Vec<u8> {
    let big = kind == Kind::Big;
    let wide = if big { 8 } else { 4 };
    // Near the file's start: far under 4 GiB.
    let place = |v: usize| (v as u64).to_le_bytes()[..wide].to_vec();
    tags.sort_by_key(|t| t.0);
    let mut out = if big { (tags.len() as u64).to_le_bytes().to_vec() } else { (tags.len() as u16).to_le_bytes().to_vec() };
    let values_at = at + out.len() + (4 + 2 * wide) * tags.len() + wide;
    let mut values: Vec<u8> = Vec::new();
    for (tag, val) in &tags {
        let (count, mut bytes) = val.bytes();
        out.extend(tag.to_le_bytes());
        out.extend(val.kind().to_le_bytes());
        out.extend(place(count as usize));
        if bytes.len() <= wide {
            bytes.resize(wide, 0);
            out.extend(bytes);
        } else {
            out.extend(place(values_at + values.len()));
            values.extend(bytes);
            values.resize(values.len().next_multiple_of(2), 0);
        }
    }
    out.extend(place(0));
    out.extend(values);
    out
}

/// A classic TIFF of `tags` and no image: EXIF as a JPEG holds it.
pub(crate) fn tags_alone(mut tags: Vec<(u16, Val)>) -> Vec<u8> {
    let start = 8;
    // The directory in it goes after, its place then known.
    let within = tags.iter().position(|t| matches!(t.1, Val::Ifd(_)));
    let mut after = Vec::new();
    if let Some(i) = within {
        let Val::Ifd(own) = tags[i].1.clone() else { unreachable!() };
        let at = start + directory(tags.clone(), start, Kind::Classic).len();
        after = directory(own, at, Kind::Classic);
        tags[i].1 = Val::Long(vec![at as u32]);
    }
    [&b"II*\0"[..], &(start as u32).to_le_bytes(), &directory(tags, start, Kind::Classic), &after].concat()
}

/// Write a little-endian TIFF with one IFD: `tags` (sorted here; the
/// offsets and byte counts of `chunks` are added: strips, or tiles when
/// `tiled`) and the chunks, last in the file.
pub(super) fn write_ifd(mut w: impl Write, mut tags: Vec<(u16, Val)>, chunks: &[impl AsRef<[u8]>], tiled: bool, kind: Kind) -> io::Result<()> {
    let too_large = || io::Error::other("image too large for TIFF");
    // A place in the file, or a size, as the kind has them.
    let big = kind == Kind::Big;
    let place = |v: u64| -> io::Result<Vec<u8>> {
        if big { Ok(v.to_le_bytes().to_vec()) } else { u32::try_from(v).map(|v| v.to_le_bytes().to_vec()).map_err(|_| too_large()) }
    };
    let places = |v: &[u64]| -> io::Result<Val> {
        if big { Ok(Val::Long8(v.to_vec())) } else { v.iter().map(|&v| u32::try_from(v).map_err(|_| too_large())).collect::<io::Result<_>>().map(Val::Long) }
    };
    let (header, wide) = if big { (16, 8) } else { (8, 4) };
    let (offsets_tag, counts_tag) = if tiled { (324, 325) } else { (273, 279) };
    let counts: Vec<u64> = chunks.iter().map(|c| c.as_ref().len() as u64).collect();
    tags.push((offsets_tag, places(&vec![0; chunks.len()])?)); // filled below
    tags.push((counts_tag, places(&counts)?));
    tags.sort_by_key(|t| t.0);
    // The tags: their number, an entry each, where the next image is (none).
    let ifd_len = if big { 8 } else { 2 } + (4 + 2 * wide) * tags.len() + wide;
    let mut extra = Vec::new();
    let extra_start = header + ifd_len;
    let mut entries = Vec::new();
    // Where the offsets go: in their entry's field, or in `extra`.
    let mut offsets_at = (0, None);
    for (tag, val) in &tags {
        let (count, mut bytes) = val.bytes();
        if let Val::Ifd(own) | Val::Picture(own, _) = val {
            if extra.len() % 2 == 1 {
                extra.push(0);
            }
            let at = extra_start + extra.len();
            let mut own = own.clone();
            if let Val::Picture(_, strip) = val {
                // The strip right after its directory, whose length its
                // place does not change.
                own.extend([(273, Val::Long(vec![0])), (279, Val::Long(vec![strip.len() as u32]))]);
                let after = at + directory(own.clone(), at, kind).len();
                own.retain(|t| t.0 != 273);
                own.push((273, Val::Long(vec![u32::try_from(after).map_err(|_| too_large())?])));
            }
            extra.extend(directory(own, at, kind));
            if let Val::Picture(_, strip) = val {
                extra.extend_from_slice(strip);
            }
            bytes = u32::try_from(at).map_err(|_| too_large())?.to_le_bytes().to_vec();
        }
        let field = if bytes.len() <= wide {
            let mut f = bytes.clone();
            f.resize(wide, 0);
            f
        } else {
            if extra.len() % 2 == 1 {
                extra.push(0);
            }
            if *tag == offsets_tag {
                offsets_at.1 = Some(extra.len());
            }
            let off = place((extra_start + extra.len()) as u64)?;
            extra.extend_from_slice(&bytes);
            off
        };
        if *tag == offsets_tag {
            offsets_at.0 = entries.len();
        }
        entries.push((*tag, val.kind(), count, field));
    }
    if extra.len() % 2 == 1 {
        extra.push(0);
    }
    let mut at = (extra_start + extra.len()) as u64;
    let mut offsets = Vec::with_capacity(wide * chunks.len());
    for &n in &counts {
        offsets.extend(place(at)?);
        at += n;
    }
    // The end too: a classic TIFF is at most 4 GiB.
    place(at)?;
    match offsets_at {
        (_, Some(i)) => extra[i..i + offsets.len()].copy_from_slice(&offsets),
        (e, None) => entries[e].3[..offsets.len()].copy_from_slice(&offsets),
    }
    if big {
        w.write_all(b"II+\0\x08\0\0\0")?;
        w.write_all(&16u64.to_le_bytes())?;
        w.write_all(&(entries.len() as u64).to_le_bytes())?;
    } else {
        w.write_all(b"II*\0")?;
        w.write_all(&8u32.to_le_bytes())?;
        w.write_all(&(entries.len() as u16).to_le_bytes())?;
    }
    for (tag, kind, count, field) in entries {
        w.write_all(&tag.to_le_bytes())?;
        w.write_all(&kind.to_le_bytes())?;
        w.write_all(&place(u64::from(count))?)?;
        w.write_all(&field)?;
    }
    w.write_all(&place(0)?)?;
    w.write_all(&extra)?;
    for c in chunks {
        w.write_all(c.as_ref())?;
    }
    w.flush()
}
