// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Reading: the tags, then the strips or tiles.

use super::{ScanMeta, LONG, SHORT};
use plenka_drivers::esci::job::{ColorFormat, Image};
use rayon::prelude::*;
use std::io::{self, Read};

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
