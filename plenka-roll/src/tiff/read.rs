// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Reading: the tags, then the strips or tiles.

use super::{Exposure, ScanMeta, LONG, LONG8, SHORT};
use plenka_drivers::esci::job::{ColorFormat, Image};
use rayon::prelude::*;
use std::io::{self, Read, Seek, SeekFrom};

/// The inverse of [`predict`].
fn unpredict(row: &mut [u8], samples: usize, bytes: usize) {
    if bytes == 2 {
        for i in samples..row.len() / 2 {
            let (a, b) = (u16::from_le_bytes([row[2 * i], row[2 * i + 1]]), u16::from_le_bytes([row[2 * (i - samples)], row[2 * (i - samples) + 1]]));
            row[2 * i..2 * i + 2].copy_from_slice(&a.wrapping_add(b).to_le_bytes());
        }
    } else {
        for i in samples..row.len() {
            row[i] = row[i].wrapping_add(row[i - samples]);
        }
    }
}

fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_string())
}

/// A TIFF's bytes by their place: a file in memory, or read where asked.
trait Source {
    fn at(&mut self, at: u64, n: usize) -> io::Result<Vec<u8>>;
}

impl Source for &[u8] {
    fn at(&mut self, at: u64, n: usize) -> io::Result<Vec<u8>> {
        let at = usize::try_from(at).map_err(|_| bad("truncated"))?;
        self.get(at..at.saturating_add(n)).map(<[u8]>::to_vec).ok_or_else(|| bad("truncated"))
    }
}

impl Source for std::fs::File {
    fn at(&mut self, at: u64, n: usize) -> io::Result<Vec<u8>> {
        self.seek(SeekFrom::Start(at))?;
        let mut b = vec![0; n];
        self.read_exact(&mut b)?;
        Ok(b)
    }
}

/// A little-endian number of up to 8 bytes.
fn number(b: &[u8]) -> u64 {
    b.iter().rev().fold(0, |v, &x| v << 8 | u64::from(x))
}

/// A tag: its type, how many values, and them or where they are.
struct Entry {
    tag: u16,
    kind: u16,
    count: u64,
    /// 4 bytes, 8 in a BigTIFF.
    field: Vec<u8>,
}

impl Entry {
    /// The first `count` values, of `size` bytes each: in the entry when all
    /// of the tag's fit there, else where it says.
    fn bytes(&self, s: &mut impl Source, size: usize, count: u64) -> io::Result<Vec<u8>> {
        if count > self.count {
            return Err(bad("truncated"));
        }
        let len = usize::try_from(count).ok().and_then(|n| n.checked_mul(size)).ok_or_else(|| bad("truncated"))?;
        if self.count.saturating_mul(size as u64) <= self.field.len() as u64 {
            return Ok(self.field[..len].to_vec());
        }
        s.at(number(&self.field), len)
    }

    /// The first `count` values of a SHORT, LONG or LONG8 tag.
    fn numbers(&self, s: &mut impl Source, count: u64) -> io::Result<Vec<u64>> {
        let wrong = || bad("truncated or unexpected tag type");
        let size = match self.kind {
            SHORT => 2,
            LONG => 4,
            LONG8 => 8,
            _ => return Err(wrong()),
        };
        Ok(self.bytes(s, size, count).map_err(|_| wrong())?.chunks_exact(size).map(number).collect())
    }

    fn all(&self, s: &mut impl Source) -> io::Result<Vec<u64>> {
        self.numbers(s, self.count)
    }

    /// The first value (that of a tag that has one).
    fn first(&self, s: &mut impl Source) -> io::Result<u32> {
        if self.count == 0 {
            return Err(bad("truncated or unexpected tag type"));
        }
        u32::try_from(self.numbers(s, 1)?[0]).map_err(|_| bad("a tag's value is too large"))
    }

    fn rational(&self, s: &mut impl Source) -> io::Result<f64> {
        let (n, d) = self.fraction(s)?;
        Ok(f64::from(n) / f64::from(d.max(1)))
    }

    fn fraction(&self, s: &mut impl Source) -> io::Result<(u32, u32)> {
        let b = self.bytes(s, 8, 1)?;
        Ok((number(&b[..4]) as u32, number(&b[4..]) as u32))
    }

    fn text(&self, s: &mut impl Source) -> io::Result<String> {
        let b = self.bytes(s, 1, self.count.min(4096))?;
        Ok(String::from_utf8_lossy(&b).trim_end_matches('\0').trim().to_string())
    }
}

/// The tags of the first image, of a TIFF or a BigTIFF.
fn entries(s: &mut impl Source) -> io::Result<Vec<Entry>> {
    let head = s.at(0, 8).unwrap_or_default();
    // Where the tags are, the bytes of their count, and of the fields.
    let (ifd, counted, wide) = match head.get(..4) {
        Some(b"II*\0") => (number(&head[4..]), 2, 4),
        // The size of the offsets: always 8.
        Some(b"II+\0") if head[4..] == [8, 0, 0, 0] => (number(&s.at(8, 8)?), 8, 8),
        _ => return Err(bad("not a little-endian TIFF")),
    };
    let n = number(&s.at(ifd, counted)?);
    let size = 4 + 2 * wide;
    let n = usize::try_from(n).ok().filter(|&n| n <= usize::from(u16::MAX)).ok_or_else(|| bad("truncated"))?;
    let table = s.at(ifd.saturating_add(counted as u64), n * size)?;
    let entry = |e: &[u8]| Entry { tag: number(&e[..2]) as u16, kind: number(&e[2..4]) as u16, count: number(&e[4..4 + wide]), field: e[4 + wide..].to_vec() };
    Ok(table.chunks_exact(size).map(entry).collect())
}

/// The [`ScanMeta`] of a TIFF, reading only its header and tags.
pub fn read_meta(path: &std::path::Path) -> io::Result<ScanMeta> {
    let f = &mut std::fs::File::open(path)?;
    let (mut meta, mut unit, mut pos) = (ScanMeta::default(), 2, (None, None));
    let mut exposure = Exposure { time: (0, 0), aperture: (0, 0), iso: 0 };
    for e in entries(f)? {
        match (e.tag, e.kind) {
            (272, 2) => meta.scanner = Some(e.text(f)?).filter(|s| !s.is_empty()),
            (269, 2) => meta.original = Some(e.text(f)?).filter(|s| !s.is_empty()),
            (306, 2) => meta.date = Some(e.text(f)?).filter(|s| !s.is_empty()),
            (296, SHORT) => unit = e.first(f)?,
            (286, 5) => pos.0 = Some(e.rational(f)?),
            (287, 5) => pos.1 = Some(e.rational(f)?),
            (33434, 5) => exposure.time = e.fraction(f)?,
            (33437, 5) => exposure.aperture = e.fraction(f)?,
            (34855, SHORT | LONG) => exposure.iso = e.first(f)?,
            _ => {}
        }
    }
    meta.exposure = Some(exposure).filter(Exposure::is_real);
    let mm = if unit == 3 { 10.0 } else { 25.4 };
    if let (Some(x), Some(y)) = pos {
        meta.position_mm = Some((x * mm, y * mm));
    }
    Ok(meta)
}

/// Where a scan lies in the holder, mm: its corner ([`ScanMeta::position_mm`])
/// and its size, by its pixels and resolution. None when it does not say.
pub fn read_place(path: &std::path::Path) -> io::Result<Option<crate::settings::AreaMm>> {
    let Some((x, y)) = read_meta(path)?.position_mm else { return Ok(None) };
    let f = &mut std::fs::File::open(path)?;
    let (mut px, mut per_unit, mut unit) = ((0, 0), (0.0, 0.0), 2);
    for e in entries(f)? {
        match (e.tag, e.kind) {
            (256, _) => px.0 = e.first(f).unwrap_or(0),
            (257, _) => px.1 = e.first(f).unwrap_or(0),
            (282, 5) => per_unit.0 = e.rational(f).unwrap_or(0.0),
            (283, 5) => per_unit.1 = e.rational(f).unwrap_or(0.0),
            (296, SHORT) => unit = e.first(f)?,
            _ => {}
        }
    }
    let mm = if unit == 3 { 10.0 } else { 25.4 };
    // Without a size or a resolution that can be read, the place is still known.
    let size = |px: u32, per: f64| if per > 0.0 { px as f64 / per * mm } else { 0.0 };
    Ok(Some((x, y, size(px.0, per_unit.0), size(px.1, per_unit.1))))
}

/// The bytes the pixels of a TIFF take once read, from its tags alone (as
/// they say: the file is not checked).
pub fn pixel_bytes(path: &std::path::Path) -> io::Result<u64> {
    let f = &mut std::fs::File::open(path)?;
    let (mut width, mut height, mut samples, mut bits) = (0, 0, 1, 8u32);
    for e in entries(f)? {
        match e.tag {
            256 => width = e.first(f)?,
            257 => height = e.first(f)?,
            258 => bits = e.first(f)?,
            277 => samples = e.first(f)?,
            _ => {}
        }
    }
    Ok([height, samples, bits.div_ceil(8)].into_iter().fold(u64::from(width), |n, v| n.saturating_mul(u64::from(v))))
}

/// Read a little-endian TIFF or BigTIFF, 8/16-bit gray or RGB, chunky,
/// uncompressed or Deflate or LZW, with or without the horizontal predictor
/// (what [`write`](super::write()) produces, and most raw scans). Anything
/// else is refused rather than misread.
pub fn read(path: &std::path::Path) -> io::Result<Image> {
    parse(&std::fs::read(path)?)
}

/// The most pixel bytes a byte of the file gives, about (Deflate at most
/// 1032, LZW some 1400): a corrupt header must not ask for more.
const MOST_EXPANDED: usize = 2048;

/// The longest side of a tile, unless the image's is longer.
const MOST_TILE: usize = 4096;

/// The most pixels a side has: what a filter's `i32` counts.
const MOST_SIDE: u32 = i32::MAX as u32;

/// The highest resolution believed, dpi: past it, a corrupt tag, which would
/// make the filters' radii (lengths on the film) thousands of pixels.
const MOST_DPI: f64 = 100_000.0;

/// The memory a compressed image may take where the system does not say what
/// is free: a 4x5 sheet in color at 6400 dpi takes 5 GB.
const ROOM: usize = (16u64 << 30) as usize;

/// What the tags say of the image.
struct Layout {
    width: u32,
    height: u32,
    /// Bits per sample, of each channel or one for all.
    bits: Vec<u64>,
    samples: u32,
    /// Per `unit`: 3, centimetres, else inches.
    resolution: f64,
    unit: u32,
    compression: u32,
    predictor: u32,
    /// The strips or tiles.
    offsets: Vec<u64>,
    counts: Vec<u64>,
    /// Rows in a strip.
    rows: u32,
    /// Width and height; 0 for strips.
    tile: (u32, u32),
    /// How the picture is turned, as EXIF numbers it: 1, as it is.
    orientation: u32,
    /// What a fourth channel is (ExtraSamples); 0, unsaid.
    extra: u32,
}

impl Layout {
    /// From the tags of `d`; what [`parse`] does not read is refused.
    fn read(mut d: &[u8]) -> io::Result<Layout> {
        let s = &mut d;
        let mut l = Layout { width: 0, height: 0, bits: vec![1], samples: 1, resolution: 0.0, unit: 2, compression: 1, predictor: 1, offsets: Vec::new(), counts: Vec::new(), rows: u32::MAX, tile: (0, 0), orientation: 1, extra: 0 };
        for e in entries(s)? {
            match e.tag {
                256 => l.width = e.first(s)?,
                257 => l.height = e.first(s)?,
                258 => l.bits = e.all(s)?,
                259 => l.compression = e.first(s)?,
                262 if !matches!(e.first(s)?, 1 | 2 | 34892) => return Err(bad("only BlackIsZero gray and RGB TIFFs are supported")),
                273 | 324 => l.offsets = e.all(s)?,
                277 => l.samples = e.first(s)?,
                278 => l.rows = e.first(s)?,
                279 | 325 => l.counts = e.all(s)?,
                282 => l.resolution = e.rational(s).unwrap_or(0.0),
                274 => l.orientation = e.first(s)?,
                284 if e.first(s)? != 1 => return Err(bad("planar TIFF not supported")),
                296 => l.unit = e.first(s)?,
                317 => l.predictor = e.first(s)?,
                322 => l.tile.0 = e.first(s)?,
                323 => l.tile.1 = e.first(s)?,
                338 if e.count > 0 => l.extra = e.first(s)?,
                339 if e.all(s)?.iter().any(|&f| f != 1) => return Err(bad("only unsigned integer samples are supported")),
                _ => {}
            }
        }
        Ok(l)
    }

    /// The resolution, dpi; 0 when it does not say one to believe.
    fn dpi(&self) -> u32 {
        let dpi = if self.unit == 3 { self.resolution * 2.54 } else { self.resolution };
        Some(dpi).filter(|&r| r <= MOST_DPI).unwrap_or(0.0).round() as u32
    }

    /// The format of its pixels, one that [`parse`] reads.
    fn color(&self) -> io::Result<ColorFormat> {
        if !matches!(self.samples, 1 | 3) {
            return Err(bad("unsupported sample format"));
        }
        Ok(match (self.samples, self.depth()?) {
            (1, 8) => ColorFormat::Gray8,
            (1, _) => ColorFormat::Gray16,
            (_, 8) => ColorFormat::Rgb24,
            _ => ColorFormat::Rgb48,
        })
    }

    /// The bits of its samples, one or several a pixel, written in a way that is read.
    fn depth(&self) -> io::Result<u64> {
        if !matches!(self.compression, 1 | 5 | 7 | 8 | 32946) {
            return Err(bad(&format!("compressed TIFF not supported (compression {}; only Deflate, LZW and lossless JPEG are)", self.compression)));
        }
        if !matches!(self.predictor, 1 | 2) {
            return Err(bad(&format!("TIFF predictor {} not supported", self.predictor)));
        }
        if self.bits.windows(2).any(|b| b[0] != b[1]) {
            return Err(bad("channels of different bit depths"));
        }
        let Some(&depth) = self.bits.first() else { return Err(bad("bad BitsPerSample tag")) };
        if !matches!((self.samples, depth), (1..=4, 8 | 16)) {
            return Err(bad("unsupported sample format"));
        }
        if self.bits.len() != 1 && self.bits.len() != self.samples as usize {
            return Err(bad("bad BitsPerSample tag"));
        }
        if self.offsets.len() != self.counts.len() || self.offsets.is_empty() {
            return Err(bad("bad strip tags"));
        }
        Ok(depth)
    }

    /// The fourth channel, when there is one: transparency where it is said to be
    /// or in 8 bits, else infrared (VueScan's raw scans say nothing of it).
    fn fourth(&self) -> Option<Fourth> {
        let infrared = self.extra == 0 && self.bits.first() == Some(&16);
        (self.samples == 4).then_some(if infrared { Fourth::Infrared } else { Fourth::Transparency })
    }

    /// Strip or tile `i` of `d`.
    fn chunk<'a>(&self, d: &'a [u8], i: usize) -> io::Result<&'a [u8]> {
        let place = |v: u64| usize::try_from(v).unwrap_or(usize::MAX);
        let (o, c) = (place(self.offsets[i]), place(self.counts[i]));
        d.get(o..o.saturating_add(c)).ok_or_else(|| bad("truncated pixel data"))
    }
}

/// [`read`] from the bytes of a file.
pub fn parse(d: &[u8]) -> io::Result<Image> {
    parse_within(d, free)
}

/// [`parse`], a compressed image refused when it takes more than `room`
/// bytes: a small file can ask for more memory than there is, and the
/// system would end the program rather than refuse it.
pub(super) fn parse_within(d: &[u8], room: impl FnOnce() -> usize) -> io::Result<Image> {
    let l = Layout::read(d)?;
    if l.orientation != 1 {
        return Err(bad("rotated or mirrored TIFFs (Orientation tag) are not supported"));
    }
    pixels(d, &l, room)
}

/// What a fourth channel is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fourth {
    Infrared,
    Transparency,
}

/// [`parse`] a picture another program wrote, for an import: it may be turned (its
/// [`PictureHead`] says so), and have a fourth channel, given apart if it is infrared.
pub fn parse_picture(d: &[u8]) -> io::Result<(Image, Option<Image>)> {
    let l = Layout::read(d)?;
    let Some(fourth) = l.fourth() else { return Ok((pixels(d, &l, free)?, None)) };
    let bytes = l.depth()? as usize / 8;
    let all = samples_of(d, &l, 4 * bytes, bytes, free)?;
    let (rgb, last, color, gray) = if bytes == 2 {
        let (rgb, last) = apart::<8, 6, 2>(&all);
        (rgb, last, ColorFormat::Rgb48, ColorFormat::Gray16)
    } else {
        let (rgb, last) = apart::<4, 3, 1>(&all);
        (rgb, last, ColorFormat::Rgb24, ColorFormat::Gray8)
    };
    let image = |color, data| Image { width: l.width, height: l.height, color, resolution: l.dpi(), data };
    Ok((image(color, rgb), (fourth == Fourth::Infrared).then(|| image(gray, last))))
}

/// Pixels of `P` bytes as their `C` first ones, and their `L` last.
fn apart<const P: usize, const C: usize, const L: usize>(all: &[u8]) -> (Vec<u8>, Vec<u8>) {
    const BLOCK: usize = 1 << 14;
    let n = all.len() / P;
    let (mut first, mut last) = (vec![0; n * C], vec![0; n * L]);
    let out = first.par_chunks_mut(BLOCK * C).zip(last.par_chunks_mut(BLOCK * L));
    out.zip(all.par_chunks(BLOCK * P)).for_each(|((first, last), all)| {
        let out = first.as_chunks_mut::<C>().0.iter_mut().zip(last.as_chunks_mut::<L>().0);
        for ((f, l), p) in out.zip(all.as_chunks::<P>().0) {
            f.copy_from_slice(&p[..C]);
            l.copy_from_slice(&p[C..]);
        }
    });
    (first, last)
}

/// What the tags say of a picture, its pixels left alone.
pub struct PictureHead {
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub bits: u32,
    /// 0: it does not say.
    pub dpi: u32,
    pub orientation: u32,
    pub icc: Option<Vec<u8>>,
    pub fourth: Option<Fourth>,
}

/// The [`PictureHead`] of the TIFF `d`.
pub fn picture_head(d: &[u8]) -> io::Result<PictureHead> {
    let l = Layout::read(d)?;
    Ok(PictureHead { width: l.width, height: l.height, samples: l.samples, bits: l.bits.first().map_or(1, |&b| b.min(64) as u32), dpi: l.dpi(), orientation: l.orientation, icc: icc(d)?, fourth: l.fourth() })
}

/// The color profile of the TIFF `d`.
fn icc(d: &[u8]) -> io::Result<Option<Vec<u8>>> {
    let s = &mut &d[..];
    entries(s)?.iter().find(|e| e.tag == 34675).map(|e| e.bytes(s, 1, e.count)).transpose()
}

/// The resolution of the TIFF at `path`, dpi, from its tags alone; 0: it does not say.
pub fn dpi(path: &std::path::Path) -> io::Result<u32> {
    let f = &mut std::fs::File::open(path)?;
    let (mut per, mut unit) = (0.0, 2);
    for e in entries(f)? {
        match (e.tag, e.kind) {
            (282, 5) => per = e.rational(f)?,
            (296, SHORT) => unit = e.first(f)?,
            _ => {}
        }
    }
    Ok((if unit == 3 { per * 2.54 } else { per }).round() as u32)
}

/// The samples a pixel of the TIFF at `path`, from its tags alone.
pub fn samples(path: &std::path::Path) -> io::Result<u32> {
    let f = &mut std::fs::File::open(path)?;
    entries(f)?.iter().find(|e| e.tag == 277).map_or(Ok(1), |e| e.first(f))
}

/// The memory a compressed image may take, bytes.
fn free() -> usize {
    crate::perf::available_mb().map_or(ROOM, |mb| usize::try_from(mb << 20).unwrap_or(usize::MAX))
}

/// The pixels of `d`, as `l` says they are.
fn pixels(d: &[u8], l: &Layout, room: impl FnOnce() -> usize) -> io::Result<Image> {
    let color = l.color()?;
    let data = samples_of(d, l, color.bytes_per_pixel() as usize, color.bits_per_sample() as usize / 8, room)?;
    Ok(Image { width: l.width, height: l.height, color, resolution: l.dpi(), data })
}

/// The samples of `d`, `bytes` each, `px` bytes a pixel.
fn samples_of(d: &[u8], l: &Layout, px: usize, bytes: usize, room: impl FnOnce() -> usize) -> io::Result<Vec<u8>> {
    let (width, height) = (l.width, l.height);
    if width == 0 || height == 0 {
        return Err(bad("an image with no pixels"));
    }
    let too_large = || bad("image size larger than the file");
    if width > MOST_SIDE || height > MOST_SIDE {
        return Err(too_large());
    }
    // Checked against the file before allocating: a corrupt header must
    // not ask for gigabytes.
    let row = (width as usize).checked_mul(px).ok_or_else(too_large)?;
    let plain = l.compression == 1 && l.tile == (0, 0);
    let limit = if plain { d.len() } else { d.len().saturating_mul(MOST_EXPANDED) };
    let expected = row.checked_mul(height as usize).filter(|&n| n <= limit).ok_or_else(too_large)?;
    let room = if plain { usize::MAX } else { room() };
    if expected > room {
        return Err(bad(&format!("not enough memory for the image ({width} x {height} pixels)")));
    }
    if plain { joined(d, l, bytes, row, expected) } else { decoded(d, l, (px, bytes), row, expected, (limit, room - expected)) }
}

/// The pixels (`expected` bytes, `row` in a row) of uncompressed strips.
fn joined(d: &[u8], l: &Layout, bytes: usize, row: usize, expected: usize) -> io::Result<Vec<u8>> {
    let mut data = Vec::with_capacity(expected);
    for i in 0..l.offsets.len() {
        // No more than the image: many strips may say the same bytes.
        let strip = l.chunk(d, i)?;
        data.extend_from_slice(&strip[..strip.len().min(expected - data.len())]);
    }
    if data.len() < expected {
        return Err(bad("truncated pixel data"));
    }
    data.truncate(expected);
    if l.predictor == 2 {
        let samples = l.samples as usize;
        data.par_chunks_mut(row.max(1)).for_each(|line| unpredict(line, samples, bytes));
    }
    Ok(data)
}

/// The pixels (`expected` bytes, `row` in a row) of compressed strips, or of
/// tiles, bands of them in parallel. A tile is at most `limit` bytes, those
/// read at once (one a thread) at most `room`.
fn decoded(d: &[u8], l: &Layout, (px, bytes): (usize, usize), row: usize, expected: usize, (limit, room): (usize, usize)) -> io::Result<Vec<u8>> {
    let (w, h) = (l.width as usize, l.height as usize);
    let strips = l.tile == (0, 0);
    // Bands of rows: a strip each, or a row of tiles.
    let (cw, ch) = match l.tile {
        (0, 0) => (w, (l.rows as usize).clamp(1, h.max(1))),
        (tw, th) if tw > 0 && th > 0 && tw as usize <= w.max(MOST_TILE) && th as usize <= h.max(MOST_TILE) && (tw as usize * px).checked_mul(th as usize).is_some_and(|n| n <= limit) => (tw as usize, th as usize),
        _ => return Err(bad("bad tile size")),
    };
    let across = w.div_ceil(cw.max(1));
    let at_once = h.div_ceil(ch).min(rayon::current_num_threads());
    if !strips && (cw * px * ch).saturating_mul(at_once) > room {
        return Err(bad("not enough memory for the image's tiles"));
    }
    if h.div_ceil(ch) * across > l.offsets.len() {
        return Err(bad("truncated pixel data"));
    }
    let samples = l.samples as usize;
    // An error, where the allocation itself would end the program.
    Vec::<u8>::new().try_reserve_exact(expected).map_err(|_| bad("not enough memory for the image"))?;
    let mut data = vec![0; expected];
    data.par_chunks_mut(ch.saturating_mul(row).max(1)).enumerate().try_for_each(|(band, out)| -> io::Result<()> {
        let band_rows = out.len() / row.max(1);
        // A strip holds its rows only; a tile always its full size.
        let chunk_rows = if strips { band_rows } else { ch };
        let mut buf = vec![0u8; cw * px * chunk_rows];
        for k in 0..across {
            let input = l.chunk(d, band * across + k)?;
            let got = match l.compression {
                1 => {
                    let n = input.len().min(buf.len());
                    buf[..n].copy_from_slice(&input[..n]);
                    n
                }
                5 => lzw(input, &mut buf)?,
                7 => lossless_jpeg(input, &mut buf, cw * samples, ch, bytes)?,
                _ => inflate(input, &mut buf)?,
            };
            if got < buf.len() {
                return Err(bad("truncated pixel data"));
            }
            if l.predictor == 2 {
                buf.chunks_mut(cw * px).for_each(|line| unpredict(line, samples, bytes));
            }
            let x0 = k * cw * px;
            let width = (cw * px).min(row - x0);
            for y in 0..band_rows {
                out[y * row + x0..][..width].copy_from_slice(&buf[y * cw * px..][..width]);
            }
        }
        Ok(())
    })?;
    Ok(data)
}

/// A zlib stream into `out`, at most its length; the bytes written. Its
/// checksum is checked once `out` is full.
fn inflate(input: &[u8], out: &mut [u8]) -> io::Result<usize> {
    let bad = |e: io::Error| io::Error::new(io::ErrorKind::InvalidData, format!("bad Deflate data: {e}"));
    let mut z = flate2::read::ZlibDecoder::new(input);
    let mut got = 0;
    while got < out.len() {
        match z.read(&mut out[got..]) {
            Ok(0) => return Ok(got),
            Ok(k) => got += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(bad(e)),
        }
    }
    // To the end of the stream, for its checksum; rows past the image (a
    // last strip written whole) are left.
    io::copy(&mut z.take(out.len() as u64), &mut io::sink()).map_err(bad)?;
    Ok(got)
}

/// A lossless JPEG chunk into `out` (16-bit samples, `row` per row, at
/// most `rows` rows); the bytes written.
fn lossless_jpeg(input: &[u8], out: &mut [u8], row: usize, rows: usize, bytes: usize) -> io::Result<usize> {
    if bytes != 2 {
        return Err(bad("lossless JPEG of 8-bit samples not supported"));
    }
    let (w, _, n, samples) = crate::ljpeg::decode_within(input, row.saturating_mul(rows)).map_err(bad)?;
    if w * n != row {
        return Err(bad("lossless JPEG of another width than its tile"));
    }
    let k = samples.len().min(out.len() / 2);
    for (o, v) in out.as_chunks_mut::<2>().0.iter_mut().zip(&samples[..k]) {
        o.copy_from_slice(&v.to_le_bytes());
    }
    Ok(2 * k)
}

/// A TIFF LZW strip into `out`, at most its length; the bytes written.
fn lzw(input: &[u8], out: &mut [u8]) -> io::Result<usize> {
    let mut z = weezl::decode::Decoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8);
    let (mut read, mut got) = (0, 0);
    while got < out.len() {
        let r = z.decode_bytes(&input[read..], &mut out[got..]);
        read += r.consumed_in;
        got += r.consumed_out;
        match r.status {
            Ok(weezl::LzwStatus::Ok) if r.consumed_in + r.consumed_out > 0 => {}
            Ok(_) => break,
            Err(e) => return Err(io::Error::new(io::ErrorKind::InvalidData, format!("bad LZW data: {e}"))),
        }
    }
    Ok(got)
}
