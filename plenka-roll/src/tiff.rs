// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Minimal TIFF reader and writer, little-endian, 8/16-bit gray and RGB:
//! uncompressed in one strip, or Deflate with the horizontal predictor in
//! strips of about 1 MiB compressed in parallel. Files over 4 GiB would need
//! BigTIFF.

use std::borrow::Cow;
use std::io::{self, Read, Write};

use plenka_drivers::esci::job::{ColorFormat, Image};
use rayon::prelude::*;

pub use crate::settings::Compression;

const SHORT: u16 = 3;
const LONG: u16 = 4;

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
fn predict(row: &mut [u8], samples: usize, bytes: usize) {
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

fn deflate(data: &[u8]) -> Vec<u8> {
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
    write_ifd(w, tags, &strips, false)
}

/// The tags every image has: size, samples, photometric, resolution.
fn image_tags(img: &Image) -> Vec<(u16, Val)> {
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

/// `img` with an ICC profile (tag 34675) and an XMP packet (tag 700) when
/// given.
pub fn write_with_extras(w: impl Write, img: &Image, icc: Option<&[u8]>, xmp: Option<&[u8]>, c: Compression) -> io::Result<()> {
    let mut tags = image_tags(img);
    if let Some(x) = xmp {
        tags.push((700, Val::Byte(x.to_vec())));
    }
    if let Some(p) = icc {
        tags.push((34675, Val::Undefined(p.to_vec())));
    }
    write_raster(w, tags, Raster::of(img), c)
}

/// What a raw scan records besides its pixels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScanMeta {
    /// Scanner (Model tag).
    pub scanner: Option<String>,
    /// When it was scanned, `YYYY:MM:DD HH:MM:SS` (DateTime tag, UTC).
    pub date: Option<String>,
    /// Top-left corner of the scanned area in the scanner's area, in mm
    /// (XPosition, YPosition tags).
    pub position_mm: Option<(f64, f64)>,
}

/// A raw scan with its [`ScanMeta`]: as [`write`], plus Make, Model,
/// DateTime, Software, XPosition and YPosition when known.
pub fn write_scan(w: impl Write, img: &Image, meta: &ScanMeta, c: Compression) -> io::Result<()> {
    let mut tags = image_tags(img);
    tags.push((305, Val::Ascii(format!("plenka {}", crate::VERSION))));
    if let Some(m) = &meta.scanner {
        tags.push((271, Val::Ascii("Epson".into())));
        tags.push((272, Val::Ascii(m.clone())));
    }
    if let Some(d) = &meta.date {
        tags.push((306, Val::Ascii(d.clone())));
    }
    if let Some((x, y)) = meta.position_mm {
        // In inches (ResolutionUnit), to the micrometre.
        let inch = |mm: f64| ((mm.max(0.0) * 1000.0).round() as u32, 25400);
        tags.push((286, Val::Rational(vec![inch(x)])));
        tags.push((287, Val::Rational(vec![inch(y)])));
    }
    write_raster(w, tags, Raster::of(img), c)
}

/// `t` as a TIFF/EXIF date, `YYYY:MM:DD HH:MM:SS`, in UTC.
pub fn exif_date(t: std::time::SystemTime) -> String {
    let secs = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}:{m:02}:{d:02} {:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// The [`ScanMeta`] of a TIFF, reading only its header and tags.
pub fn read_meta(path: &std::path::Path) -> io::Result<ScanMeta> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path)?;
    let mut at = |o: u64, n: usize| -> io::Result<Vec<u8>> {
        f.seek(SeekFrom::Start(o))?;
        let mut b = vec![0; n];
        f.read_exact(&mut b)?;
        Ok(b)
    };
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    let head = at(0, 8)?;
    if &head[..4] != b"II*\0" {
        return Err(bad("not a little-endian TIFF"));
    }
    let u16_of = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
    let u32_of = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let ifd = u32_of(&head[4..]) as u64;
    let n = u16_of(&at(ifd, 2)?) as usize;
    let entries = at(ifd + 2, 12 * n)?;
    let (mut meta, mut unit, mut pos) = (ScanMeta::default(), 2, (None, None));
    for e in entries.chunks(12) {
        let (tag, kind, count, field) = (u16_of(e), u16_of(&e[2..]), u32_of(&e[4..]) as usize, &e[8..12]);
        let ascii = |at: &mut dyn FnMut(u64, usize) -> io::Result<Vec<u8>>| -> io::Result<String> {
            let b = if count <= 4 { field[..count].to_vec() } else { at(u32_of(field) as u64, count.min(4096))? };
            Ok(String::from_utf8_lossy(&b).trim_end_matches('\0').trim().to_string())
        };
        match (tag, kind) {
            (272, 2) => meta.scanner = Some(ascii(&mut at)?).filter(|s| !s.is_empty()),
            (306, 2) => meta.date = Some(ascii(&mut at)?).filter(|s| !s.is_empty()),
            (296, 3) => unit = u16_of(field),
            (286 | 287, 5) => {
                let r = at(u32_of(field) as u64, 8)?;
                let v = u32_of(&r) as f64 / u32_of(&r[4..]).max(1) as f64;
                if tag == 286 { pos.0 = Some(v) } else { pos.1 = Some(v) }
            }
            _ => {}
        }
    }
    let mm = if unit == 3 { 10.0 } else { 25.4 };
    if let (Some(x), Some(y)) = pos {
        meta.position_mm = Some((x * mm, y * mm));
    }
    Ok(meta)
}

/// Read a little-endian TIFF, 8/16-bit gray or RGB, chunky, uncompressed
/// or Deflate or LZW, with or without the horizontal predictor (what
/// [`write`] produces, and most raw scans). Anything else is refused rather
/// than misread.
pub fn read(path: &std::path::Path) -> io::Result<Image> {
    parse(&std::fs::read(path)?)
}

/// The largest image [`parse`] decompresses (a corrupt header must not ask
/// for more): 4 GiB, the most a TIFF holds.
const MAX_PIXEL_BYTES: usize = 1 << 32;

/// [`read`] from the bytes of a file.
pub fn parse(d: &[u8]) -> io::Result<Image> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    if d.get(..4) != Some(b"II*\0") {
        return Err(bad("not a little-endian TIFF"));
    }
    let u16_at = |o: usize| d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    // The values of a SHORT or LONG entry: inline when they fit in 4 bytes.
    let values = |e: usize, kind: u16, count: u32| -> Option<Vec<u32>> {
        let size = match kind {
            SHORT => 2,
            LONG => 4,
            _ => return None,
        };
        let count = count as usize;
        let at = if size * count <= 4 { e + 8 } else { u32_at(e + 8)? as usize };
        (0..count)
            .map(|i| if size == 2 { u16_at(at + 2 * i).map(u32::from) } else { u32_at(at + 4 * i) })
            .collect()
    };
    let ifd = u32_at(4).ok_or_else(|| bad("truncated"))? as usize;
    let n = u16_at(ifd).ok_or_else(|| bad("truncated"))? as usize;
    let (mut w, mut h, mut bps, mut spp, mut res, mut unit) = (0, 0, vec![1], 1, 0.0, 2);
    let (mut offsets, mut counts, mut compression, mut predictor, mut rows) = (Vec::new(), Vec::new(), 1, 1, u32::MAX);
    let mut tile = (0, 0);
    for i in 0..n {
        let e = ifd + 2 + 12 * i;
        let (tag, kind, count) = (u16_at(e), u16_at(e + 2), u32_at(e + 4));
        let (Some(tag), Some(kind), Some(count)) = (tag, kind, count) else { return Err(bad("truncated")) };
        let first = || values(e, kind, 1).map(|v| v[0]).ok_or_else(|| bad("truncated or unexpected tag type"));
        let all = || values(e, kind, count).ok_or_else(|| bad("truncated or unexpected tag type"));
        match tag {
            256 => w = first()?,
            257 => h = first()?,
            258 => bps = all()?,
            259 => compression = first()?,
            262 if !matches!(first()?, 1 | 2 | 34892) => return Err(bad("only BlackIsZero gray and RGB TIFFs are supported")),
            273 | 324 => offsets = all()?,
            277 => spp = first()?,
            278 => rows = first()?,
            279 | 325 => counts = all()?,
            282 => {
                let at = u32_at(e + 8).ok_or_else(|| bad("truncated"))? as usize;
                let (num, den) = (u32_at(at).unwrap_or(0), u32_at(at + 4).unwrap_or(1));
                res = num as f64 / den.max(1) as f64;
            }
            274 if first()? != 1 => return Err(bad("rotated or mirrored TIFFs (Orientation tag) are not supported")),
            284 if first()? != 1 => return Err(bad("planar TIFF not supported")),
            296 => unit = first()?,
            317 => predictor = first()?,
            322 => tile.0 = first()?,
            323 => tile.1 = first()?,
            339 if all()?.iter().any(|&f| f != 1) => return Err(bad("only unsigned integer samples are supported")),
            _ => {}
        }
    }
    if !matches!(compression, 1 | 5 | 7 | 8 | 32946) {
        return Err(bad(&format!("compressed TIFF not supported (compression {compression}; only Deflate, LZW and lossless JPEG are)")));
    }
    if !matches!(predictor, 1 | 2) {
        return Err(bad(&format!("TIFF predictor {predictor} not supported")));
    }
    if bps.windows(2).any(|b| b[0] != b[1]) {
        return Err(bad("channels of different bit depths"));
    }
    let Some(&depth) = bps.first() else { return Err(bad("bad BitsPerSample tag")) };
    let color = match (spp, depth) {
        (1, 8) => ColorFormat::Gray8,
        (1, 16) => ColorFormat::Gray16,
        (3, 8) => ColorFormat::Rgb24,
        (3, 16) => ColorFormat::Rgb48,
        _ => return Err(bad("unsupported sample format")),
    };
    if bps.len() != 1 && bps.len() != spp as usize {
        return Err(bad("bad BitsPerSample tag"));
    }
    if offsets.len() != counts.len() || offsets.is_empty() {
        return Err(bad("bad strip tags"));
    }
    // Checked against the file before allocating: a corrupt header must
    // not ask for gigabytes.
    let px = color.bytes_per_pixel() as usize;
    let row = (w as usize).checked_mul(px).ok_or_else(|| bad("image size larger than the file"))?;
    let limit = if compression == 1 && tile == (0, 0) { d.len() } else { MAX_PIXEL_BYTES };
    let expected = row.checked_mul(h as usize).filter(|&n| n <= limit).ok_or_else(|| bad("image size larger than the file"))?;
    let chunk = |i: usize| -> io::Result<&[u8]> {
        let (o, c) = (offsets[i] as usize, counts[i] as usize);
        d.get(o..o.saturating_add(c)).ok_or_else(|| bad("truncated pixel data"))
    };
    if compression == 1 && tile == (0, 0) {
        let mut data = Vec::with_capacity(expected);
        for i in 0..offsets.len() {
            data.extend_from_slice(chunk(i)?);
        }
        if data.len() < expected {
            return Err(bad("truncated pixel data"));
        }
        data.truncate(expected);
        if predictor == 2 {
            let (samples, bytes) = (spp as usize, color.bits_per_sample() as usize / 8);
            data.par_chunks_mut(row.max(1)).for_each(|line| unpredict(line, samples, bytes));
        }
        let dpi = if unit == 3 { res * 2.54 } else { res };
        return Ok(Image { width: w, height: h, color, resolution: dpi.round() as u32, data });
    }
    // Bands of rows: a strip each, or a row of tiles.
    let (cw, ch) = match tile {
        (0, 0) => (w as usize, rows.clamp(1, h.max(1)) as usize),
        (tw, th) if tw > 0 && th > 0 && tw <= 1 << 16 && th <= 1 << 16 => (tw as usize, th as usize),
        _ => return Err(bad("bad tile size")),
    };
    let across = (w as usize).div_ceil(cw);
    if (h as usize).div_ceil(ch) * across > offsets.len() {
        return Err(bad("truncated pixel data"));
    }
    let (samples, bytes) = (spp as usize, color.bits_per_sample() as usize / 8);
    let mut data = vec![0; expected];
    data.par_chunks_mut((ch * row).max(1)).enumerate().try_for_each(|(band, out)| -> io::Result<()> {
        let band_rows = out.len() / row.max(1);
        // A strip holds its rows only; a tile always its full size.
        let chunk_rows = if tile == (0, 0) { band_rows } else { ch };
        let mut buf = vec![0u8; cw * px * chunk_rows];
        for k in 0..across {
            let input = chunk(band * across + k)?;
            let got = match compression {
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
            if predictor == 2 {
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
    let dpi = if unit == 3 { res * 2.54 } else { res };
    Ok(Image { width: w, height: h, color, resolution: dpi.round() as u32, data })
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
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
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

/// One TIFF tag value for [`write_ifd`].
#[derive(Clone)]
enum Val {
    Short(Vec<u16>),
    Long(Vec<u32>),
    Byte(Vec<u8>),
    Undefined(Vec<u8>),
    Ascii(String),
    Rational(Vec<(u32, u32)>),
    SRational(Vec<(i32, i32)>),
}

impl Val {
    fn kind(&self) -> u16 {
        match self {
            Val::Byte(_) => 1,
            Val::Undefined(_) => 7,
            Val::Ascii(_) => 2,
            Val::Short(_) => 3,
            Val::Long(_) => 4,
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
            Val::Rational(v) => (v.len() as u32, v.iter().flat_map(|(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat()).collect()),
            Val::SRational(v) => (v.len() as u32, v.iter().flat_map(|(n, d)| [n.to_le_bytes(), d.to_le_bytes()].concat()).collect()),
        }
    }
}

/// Write a little-endian TIFF with one IFD: `tags` (sorted here; the
/// offsets and byte counts of `chunks` are added: strips, or tiles when
/// `tiled`) and the chunks, last in the file.
fn write_ifd(mut w: impl Write, mut tags: Vec<(u16, Val)>, chunks: &[impl AsRef<[u8]>], tiled: bool) -> io::Result<()> {
    let too_large = || io::Error::other("image too large for TIFF");
    let (offsets_tag, counts_tag) = if tiled { (324, 325) } else { (273, 279) };
    let counts = chunks.iter().map(|c| u32::try_from(c.as_ref().len()).map_err(|_| too_large())).collect::<io::Result<Vec<u32>>>()?;
    tags.push((offsets_tag, Val::Long(vec![0; chunks.len()]))); // filled below
    tags.push((counts_tag, Val::Long(counts.clone())));
    tags.sort_by_key(|t| t.0);
    let ifd_len = 2 + 12 * tags.len() + 4;
    let mut extra = Vec::new();
    let extra_start = 8 + ifd_len;
    let mut entries = Vec::new();
    // Where the offsets go: in their entry's field, or in `extra`.
    let mut offsets_at = (0, None);
    for (tag, val) in &tags {
        let (count, bytes) = val.bytes();
        let field = if bytes.len() <= 4 {
            let mut f = bytes.clone();
            f.resize(4, 0);
            f
        } else {
            if extra.len() % 2 == 1 {
                extra.push(0);
            }
            if *tag == offsets_tag {
                offsets_at.1 = Some(extra.len());
            }
            let off = (extra_start + extra.len()) as u32;
            extra.extend_from_slice(&bytes);
            off.to_le_bytes().to_vec()
        };
        if *tag == offsets_tag {
            offsets_at.0 = entries.len();
        }
        entries.push((*tag, val.kind(), count, field));
    }
    if extra.len() % 2 == 1 {
        extra.push(0);
    }
    let mut at = u32::try_from(extra_start + extra.len()).map_err(|_| too_large())?;
    let mut offsets = Vec::with_capacity(4 * chunks.len());
    for &n in &counts {
        offsets.extend_from_slice(&at.to_le_bytes());
        at = at.checked_add(n).ok_or_else(too_large)?;
    }
    match offsets_at {
        (_, Some(i)) => extra[i..i + offsets.len()].copy_from_slice(&offsets),
        (e, None) => entries[e].3[..offsets.len()].copy_from_slice(&offsets),
    }
    w.write_all(b"II*\0")?;
    w.write_all(&8u32.to_le_bytes())?;
    w.write_all(&(entries.len() as u16).to_le_bytes())?;
    for (tag, kind, count, field) in entries {
        w.write_all(&tag.to_le_bytes())?;
        w.write_all(&kind.to_le_bytes())?;
        w.write_all(&count.to_le_bytes())?;
        w.write_all(&field)?;
    }
    w.write_all(&0u32.to_le_bytes())?;
    w.write_all(&extra)?;
    for c in chunks {
        w.write_all(c.as_ref())?;
    }
    w.flush()
}

/// The side of a DNG's tiles.
const TILE: usize = 256;

/// A linear image for [`write_dng`]: `channels` (1 or 3) 16-bit samples
/// per pixel, interleaved.
pub struct Dng<'a> {
    pub width: u32,
    pub height: u32,
    pub channels: u32,
    pub data: &'a [u16],
    pub dpi: u32,
}

/// Linear DNG (LinearRaw, 16 bits): gray (1 channel) or RGB in linear sRGB
/// primaries, D65. `baseline_exposure`: stops the raw converter adds by
/// default (DNG BaselineExposure). Compressed: lossless JPEG in tiles of
/// [`TILE`] pixels, edge tiles padded with their last row and column.
pub fn write_dng(w: impl Write, img: &Dng<'_>, baseline_exposure: f32, xmp: Option<&[u8]>, c: Compression) -> io::Result<()> {
    let &Dng { width, height, channels, data, dpi } = img;
    let srat = |v: f32| ((v * 10000.0).round() as i32, 10000);
    let mut tags = vec![
        (254, Val::Long(vec![0])),
        (256, Val::Long(vec![width])),
        (257, Val::Long(vec![height])),
        (258, Val::Short(vec![16; channels as usize])),
        (262, Val::Short(vec![34892])), // LinearRaw
        (271, Val::Ascii("plenka".into())),
        (272, Val::Ascii("film scan".into())),
        (274, Val::Short(vec![1])),
        (277, Val::Short(vec![channels as u16])),
        (282, Val::Rational(vec![(dpi, 1)])),
        (283, Val::Rational(vec![(dpi, 1)])),
        (284, Val::Short(vec![1])),
        (296, Val::Short(vec![2])),
        (305, Val::Ascii(format!("plenka {}", crate::VERSION))),
        (50706, Val::Byte(vec![1, 4, 0, 0])), // DNGVersion
        (50707, Val::Byte(vec![1, 1, 0, 0])), // DNGBackwardVersion
        (50708, Val::Ascii("plenka film scan".into())), // UniqueCameraModel
        (50714, Val::Long(vec![0; channels as usize])), // BlackLevel
        (50717, Val::Long(vec![65535; channels as usize])), // WhiteLevel
        (50730, Val::SRational(vec![srat(baseline_exposure)])), // BaselineExposure
    ];
    if channels == 3 {
        // XYZ (D65) to linear sRGB: the "camera" is linear sRGB.
        let m = [3.2406f32, -1.5372, -0.4986, -0.9689, 1.8758, 0.0415, 0.0557, -0.2040, 1.0570];
        tags.push((50721, Val::SRational(m.iter().map(|&v| srat(v)).collect()))); // ColorMatrix1
        tags.push((50778, Val::Short(vec![21]))); // CalibrationIlluminant1: D65
        tags.push((50728, Val::Rational(vec![(1, 1); 3]))); // AsShotNeutral
    }
    if let Some(x) = xmp {
        tags.push((700, Val::Byte(x.to_vec())));
    }
    match c {
        Compression::None => {
            tags.extend([(259, Val::Short(vec![1])), (278, Val::Long(vec![height]))]);
            let pixels: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
            write_ifd(w, tags, &[pixels], false)
        }
        Compression::Lossless => {
            tags.extend([(259, Val::Short(vec![7])), (322, Val::Long(vec![TILE as u32])), (323, Val::Long(vec![TILE as u32]))]);
            let (w_px, h_px, n) = (width as usize, height as usize, channels as usize);
            let across = w_px.div_ceil(TILE);
            let tiles: Vec<Vec<u8>> = (0..across * h_px.div_ceil(TILE))
                .into_par_iter()
                .map(|t| {
                    let (x0, y0) = (t % across * TILE, t / across * TILE);
                    let mut tile = Vec::with_capacity(TILE * TILE * n);
                    for y in 0..TILE {
                        let row = (y0 + y).min(h_px - 1) * w_px;
                        for x in 0..TILE {
                            let p = (row + (x0 + x).min(w_px - 1)) * n;
                            tile.extend_from_slice(&data[p..p + n]);
                        }
                    }
                    crate::ljpeg::encode(&tile, TILE, TILE, n)
                })
                .collect();
            write_ifd(w, tags, &tiles, true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(color: ColorFormat, width: u32, height: u32) -> Image {
        let n = (width * height * color.bytes_per_pixel()) as usize;
        Image { width, height, color, resolution: 2400, data: (0..n).map(|i| (i * 7 % 251) as u8).collect() }
    }

    #[test]
    fn exif_dates() {
        let at = |secs: u64| exif_date(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs));
        assert_eq!(at(0), "1970:01:01 00:00:00");
        assert_eq!(at(951_782_400), "2000:02:29 00:00:00");
        assert_eq!(at(1_797_174_896), "2026:12:13 15:14:56");
    }

    #[test]
    fn scan_meta_round_trip() {
        let img = image(ColorFormat::Gray16, 5, 3);
        let meta = ScanMeta { scanner: Some("Perfection V850".into()), date: Some("2026:12:13 15:15:00".into()), position_mm: Some((2.0, 56.6)) };
        let mut buf = Vec::new();
        write_scan(&mut buf, &img, &meta, Compression::Lossless).unwrap();
        assert_eq!(parse(&buf).unwrap().data, img.data);
        let d = crate::testutil::tmp_dir("meta");
        let path = d.join("scan.tiff");
        std::fs::write(&path, &buf).unwrap();
        let back = read_meta(&path).unwrap();
        assert_eq!(back.scanner, meta.scanner);
        assert_eq!(back.date, meta.date);
        let (x, y) = back.position_mm.unwrap();
        assert!((x - 2.0).abs() < 1e-3 && (y - 56.6).abs() < 1e-3);
        // A plain TIFF has none of it.
        let mut plain = Vec::new();
        write(&mut plain, &img).unwrap();
        std::fs::write(&path, &plain).unwrap();
        assert_eq!(read_meta(&path).unwrap(), ScanMeta::default());
    }

    #[test]
    fn round_trip() {
        for color in [ColorFormat::Gray8, ColorFormat::Gray16, ColorFormat::Rgb24, ColorFormat::Rgb48] {
            // One strip; several, the last one shorter.
            for (w, h) in [(5, 3), (1000, 300)] {
                for icc in [None, Some(&[1u8, 2, 3][..])] {
                    for c in [Compression::None, Compression::Lossless] {
                        let img = image(color, w, h);
                        let mut out = Vec::new();
                        write_with_extras(&mut out, &img, icc, Some(b"<x/>"), c).unwrap();
                        let back = parse(&out).unwrap();
                        assert_eq!((back.width, back.height, back.color, back.resolution), (w, h, color, 2400));
                        assert_eq!(back.data, img.data, "{color:?} {w} x {h} {c:?}");
                    }
                }
            }
        }
    }

    /// Smooth 16-bit pixels take much less room compressed.
    #[test]
    fn compresses() {
        let mut img = image(ColorFormat::Rgb48, 600, 400);
        for (i, px) in img.data.chunks_mut(2).enumerate() {
            px.copy_from_slice(&(20000 + (i % 1800) as u16 * 7 + (i / 1800) as u16 * 3).to_le_bytes());
        }
        let size = |c| {
            let mut out = Vec::new();
            write_with_extras(&mut out, &img, None, None, c).unwrap();
            assert_eq!(parse(&out).unwrap().data, img.data);
            out.len()
        };
        let (plain, packed) = (size(Compression::None), size(Compression::Lossless));
        assert!(plain > img.data.len() && packed < plain / 10, "{plain} -> {packed}");
    }

    /// LZW with the predictor, in two strips: what other programs write.
    #[test]
    fn reads_lzw() {
        let img = image(ColorFormat::Rgb48, 7, 4);
        let row = 7 * 6;
        let strips: Vec<Vec<u8>> = img
            .data
            .chunks(3 * row)
            .map(|s| {
                let mut s = s.to_vec();
                s.chunks_mut(row).for_each(|l| predict(l, 3, 2));
                weezl::encode::Encoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8).encode(&s).unwrap()
            })
            .collect();
        let mut tags = image_tags(&img);
        tags.extend([(259, Val::Short(vec![5])), (278, Val::Short(vec![3])), (317, Val::Short(vec![2]))]);
        let mut out = Vec::new();
        write_ifd(&mut out, tags, &strips, false).unwrap();
        assert_eq!(parse(&out).unwrap().data, img.data);
    }

    /// Damaged compressed files are refused, never read short or allocated
    /// for beyond reason.
    #[test]
    fn rejects_bad_compressed_files() {
        let img = image(ColorFormat::Gray16, 600, 900);
        let mut out = Vec::new();
        write_with_extras(&mut out, &img, None, None, Compression::Lossless).unwrap();
        let mut cut = out.clone();
        cut.truncate(out.len() - 100);
        assert!(parse(&cut).unwrap_err().to_string().contains("truncated"));
        let mut garbled = out.clone();
        let n = garbled.len();
        garbled[n - 2000..n - 1000].fill(0x55);
        assert!(parse(&garbled).is_err(), "{n} bytes");
        // A strip that holds less than its rows.
        let short = deflate(&[0; 10]);
        let mut tags = image_tags(&image(ColorFormat::Gray8, 4, 4));
        tags.push((259, Val::Short(vec![8])));
        let mut out = Vec::new();
        write_ifd(&mut out, tags.clone(), std::slice::from_ref(&short), false).unwrap();
        assert!(parse(&out).unwrap_err().to_string().contains("truncated"));
        // More strips needed than given.
        tags.push((278, Val::Short(vec![1])));
        let mut out = Vec::new();
        write_ifd(&mut out, tags.clone(), &[deflate(&[0; 4])], false).unwrap();
        assert!(parse(&out).unwrap_err().to_string().contains("truncated"));
        // A huge size in a small compressed file.
        tags.retain(|t| t.0 != 256);
        tags.push((256, Val::Long(vec![u32::MAX])));
        let mut out = Vec::new();
        write_ifd(&mut out, tags, &[short], false).unwrap();
        assert!(parse(&out).unwrap_err().to_string().contains("larger than the file"));
    }

    #[test]
    fn rejects_bad_files() {
        assert!(parse(b"MM\0*\0\0\0\x08").is_err());
        assert!(parse(b"II*\0").is_err());
        let mut out = Vec::new();
        write_with_extras(&mut out, &image(ColorFormat::Rgb24, 4, 4), None, None, Compression::None).unwrap();
        out.truncate(out.len() - 1);
        assert!(parse(&out).is_err(), "truncated pixel data");
        // A 1 x 1 RGB file with one tag replaced or added: the error.
        let error = |tag: (u16, Val)| {
            let mut tags = vec![
                (256, Val::Long(vec![1])),
                (257, Val::Long(vec![1])),
                (258, Val::Short(vec![8; 3])),
                (262, Val::Short(vec![2])),
                (277, Val::Short(vec![3])),
            ];
            tags.retain(|t| t.0 != tag.0);
            tags.push(tag);
            let mut out = Vec::new();
            write_ifd(&mut out, tags, &[[1u8, 2, 3]], false).unwrap();
            parse(&out).unwrap_err().to_string()
        };
        assert!(error((284, Val::Short(vec![2]))).contains("planar"));
        assert!(error((274, Val::Short(vec![3]))).contains("Orientation"));
        assert!(error((339, Val::Short(vec![3; 3]))).contains("unsigned"));
        assert!(error((258, Val::Short(vec![8, 16, 8]))).contains("bit depths"));
        assert!(error((258, Val::Short(vec![]))).contains("BitsPerSample"));
        assert!(error((258, Val::Short(vec![8, 8]))).contains("BitsPerSample"));
        assert!(error((259, Val::Short(vec![6]))).contains("compression 6"));
        assert!(error((317, Val::Short(vec![3]))).contains("predictor 3"));
        assert!(error((322, Val::Long(vec![256]))).contains("tile size"));
        assert!(error((277, Val::Short(vec![4]))).contains("sample format"));
        // A header claiming a huge image is refused before anything is
        // allocated for it.
        assert!(error((256, Val::Long(vec![200_000]))).contains("larger than the file"));
        assert!(error((257, Val::Long(vec![u32::MAX]))).contains("larger than the file"));
        // The metadata reader refuses the same.
        let d = crate::testutil::tmp_dir("tiff-bad");
        std::fs::write(d.join("mm.tiff"), b"MM\0*\0\0\0\x08").unwrap();
        assert!(read_meta(&d.join("mm.tiff")).unwrap_err().to_string().contains("little-endian"));
    }

    /// Several strips, SHORT offsets, resolution in centimetres: what other
    /// programs write.
    #[test]
    fn multi_strip() {
        let pixels: Vec<u8> = (0..12).collect();
        let mut out = Vec::new();
        let tags = vec![
            (256, Val::Short(vec![3])),
            (257, Val::Short(vec![4])),
            (258, Val::Short(vec![8])),
            (262, Val::Short(vec![1])),
            (277, Val::Short(vec![1])),
            (282, Val::Rational(vec![(1000, 10)])),
            (296, Val::Short(vec![3])),
        ];
        write_ifd(&mut out, tags, &[&pixels], false).unwrap();
        // Split the single strip into two of two rows each.
        let img = parse(&out).unwrap();
        assert_eq!((img.width, img.height, img.resolution), (3, 4, 254));
        let off = out.len() - 12;
        let mut two = out.clone();
        let ifd = 8;
        let n = u16::from_le_bytes([two[ifd], two[ifd + 1]]) as usize;
        let at = two.len();
        two.extend_from_slice(&(off as u32).to_le_bytes());
        two.extend_from_slice(&(off as u32 + 6).to_le_bytes());
        two.extend_from_slice(&6u32.to_le_bytes());
        two.extend_from_slice(&6u32.to_le_bytes());
        for i in 0..n {
            let e = ifd + 2 + 12 * i;
            let tag = u16::from_le_bytes([two[e], two[e + 1]]);
            if tag == 273 || tag == 279 {
                let ptr = if tag == 273 { at } else { at + 8 };
                two[e + 2..e + 4].copy_from_slice(&LONG.to_le_bytes());
                two[e + 4..e + 8].copy_from_slice(&2u32.to_le_bytes());
                two[e + 8..e + 12].copy_from_slice(&(ptr as u32).to_le_bytes());
            }
        }
        assert_eq!(parse(&two).unwrap().data, pixels);
    }
}

#[cfg(test)]
mod dng_tests {
    use super::*;

    /// The tags of a TIFF in `out`, and where the first IFD is.
    fn tags(out: &[u8]) -> (usize, Vec<u16>) {
        assert_eq!(&out[..4], b"II*\0");
        let ifd = u32::from_le_bytes(out[4..8].try_into().unwrap()) as usize;
        let n = u16::from_le_bytes(out[ifd..ifd + 2].try_into().unwrap()) as usize;
        (ifd, (0..n).map(|i| u16::from_le_bytes(out[ifd + 2 + 12 * i..ifd + 4 + 12 * i].try_into().unwrap())).collect())
    }

    /// The values of LONG tag `tag`.
    fn longs(out: &[u8], tag: u16) -> Vec<u32> {
        let (ifd, t) = tags(out);
        let e = ifd + 2 + 12 * t.iter().position(|&x| x == tag).unwrap();
        let count = u32::from_le_bytes(out[e + 4..e + 8].try_into().unwrap()) as usize;
        let at = if count == 1 { e + 8 } else { u32::from_le_bytes(out[e + 8..e + 12].try_into().unwrap()) as usize };
        (0..count).map(|i| u32::from_le_bytes(out[at + 4 * i..at + 4 * i + 4].try_into().unwrap())).collect()
    }

    #[test]
    fn dng_is_a_valid_tiff() {
        let mut out = Vec::new();
        write_dng(&mut out, &Dng { width: 2, height: 1, channels: 3, data: &[1, 2, 3, 4, 5, 6], dpi: 2400 }, 1.5, None, Compression::None).unwrap();
        let (_, tags) = tags(&out);
        assert!(tags.windows(2).all(|w| w[0] < w[1]), "tags sorted");
        for t in [262, 50706, 50708, 50721, 50730] {
            assert!(tags.contains(&t), "tag {t}");
        }
        // The strip holds the samples, last in the file.
        let off = longs(&out, 273)[0] as usize;
        assert_eq!(off + 12, out.len());
        assert_eq!(&out[off..off + 4], &[1, 0, 2, 0]);
    }

    /// Compressed, in lossless JPEG tiles that give the samples back, edge
    /// tiles padded.
    #[test]
    fn dng_tiles() {
        for (w, h, n) in [(300usize, 260usize, 3usize), (256, 10, 1)] {
            let data: Vec<u16> = (0..w * h * n).map(|i| (i as u16).wrapping_mul(31) ^ (i / 7) as u16).collect();
            let mut out = Vec::new();
            write_dng(&mut out, &Dng { width: w as u32, height: h as u32, channels: n as u32, data: &data, dpi: 2400 }, 0.0, None, Compression::Lossless).unwrap();
            let (_, t) = tags(&out);
            assert!(t.windows(2).all(|w| w[0] < w[1]) && !t.contains(&273) && !t.contains(&278));
            assert_eq!(longs(&out, 322), [TILE as u32]);
            // Read back whole by the reader.
            let back = parse(&out).unwrap();
            assert_eq!((back.width as usize, back.height as usize), (w, h));
            assert_eq!(back.data, data.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
            let (offsets, counts) = (longs(&out, 324), longs(&out, 325));
            let across = w.div_ceil(TILE);
            assert_eq!(offsets.len(), across * h.div_ceil(TILE));
            assert_eq!(*offsets.last().unwrap() as usize + *counts.last().unwrap() as usize, out.len());
            for (k, (&o, &c)) in offsets.iter().zip(&counts).enumerate() {
                let (tw, th, tn, tile) = crate::ljpeg::decode_within(&out[o as usize..(o + c) as usize], usize::MAX).unwrap();
                assert_eq!((tw, th, tn), (TILE, TILE, n));
                let (x0, y0) = (k % across * TILE, k / across * TILE);
                for y in 0..TILE {
                    for x in 0..TILE {
                        let (sx, sy) = ((x0 + x).min(w - 1), (y0 + y).min(h - 1));
                        let want = &data[(sy * w + sx) * n..][..n];
                        assert_eq!(&tile[(y * TILE + x) * n..][..n], want, "tile {k} at {x}, {y}");
                    }
                }
            }
        }
    }
}
