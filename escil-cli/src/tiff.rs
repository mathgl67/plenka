//! Minimal baseline TIFF writer: uncompressed, little-endian, one strip.
//! Enough for 8/16-bit gray and RGB. Files over 4 GiB would need BigTIFF.

use std::io::{self, Write};

use escil::esci::job::{ColorFormat, Image};

fn entry(out: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: u32) {
    out.extend_from_slice(&tag.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&value.to_le_bytes());
}

const SHORT: u16 = 3;
const LONG: u16 = 4;
const RATIONAL: u16 = 5;

pub fn write(w: impl Write, img: &Image) -> io::Result<()> {
    write_with_profile(w, img, None)
}

/// As [`write`], embedding an ICC profile (tag 34675) when given.
pub fn write_with_profile(mut w: impl Write, img: &Image, icc: Option<&[u8]>) -> io::Result<()> {
    let spp = img.color.samples_per_pixel();
    let bps = img.color.bits_per_sample();
    let data_len = u32::try_from(img.data.len()).map_err(|_| io::Error::other("image too large for TIFF"))?;

    // Layout: header (8) | extra values | IFD | pixel data.
    let mut extra = Vec::new();
    let bps_offset = 8 + extra.len() as u32;
    for _ in 0..spp {
        extra.extend_from_slice(&(bps as u16).to_le_bytes());
    }
    let res_offset = 8 + extra.len() as u32;
    extra.extend_from_slice(&img.resolution.to_le_bytes());
    extra.extend_from_slice(&1u32.to_le_bytes());

    let icc_offset = 8 + extra.len() as u32;
    if let Some(p) = icc {
        extra.extend_from_slice(p);
        if extra.len() % 2 == 1 {
            extra.push(0); // IFDs start on a word boundary
        }
    }

    let entries: u16 = if icc.is_some() { 14 } else { 13 };
    let ifd_offset = 8 + extra.len() as u32;
    let ifd_len = 2 + entries as u32 * 12 + 4;
    let data_offset = ifd_offset + ifd_len;

    let mut ifd = Vec::new();
    ifd.extend_from_slice(&entries.to_le_bytes());
    entry(&mut ifd, 256, LONG, 1, img.width);
    entry(&mut ifd, 257, LONG, 1, img.height);
    if spp == 1 {
        entry(&mut ifd, 258, SHORT, 1, bps);
    } else {
        entry(&mut ifd, 258, SHORT, spp, bps_offset);
    }
    entry(&mut ifd, 259, SHORT, 1, 1); // no compression
    entry(&mut ifd, 262, SHORT, 1, if spp == 1 { 1 } else { 2 }); // BlackIsZero / RGB
    entry(&mut ifd, 273, LONG, 1, data_offset);
    entry(&mut ifd, 277, SHORT, 1, spp);
    entry(&mut ifd, 278, LONG, 1, img.height);
    entry(&mut ifd, 279, LONG, 1, data_len);
    entry(&mut ifd, 282, RATIONAL, 1, res_offset);
    entry(&mut ifd, 283, RATIONAL, 1, res_offset);
    entry(&mut ifd, 284, SHORT, 1, 1); // chunky
    entry(&mut ifd, 296, SHORT, 1, 2); // inches
    if let Some(p) = icc {
        entry(&mut ifd, 34675, 7, p.len() as u32, icc_offset); // ICC profile, UNDEFINED
    }
    ifd.extend_from_slice(&0u32.to_le_bytes());

    w.write_all(b"II*\0")?;
    w.write_all(&ifd_offset.to_le_bytes())?;
    w.write_all(&extra)?;
    w.write_all(&ifd)?;
    w.write_all(&img.data)?;
    w.flush()
}

/// Read back a TIFF written by [`write`] (uncompressed, little-endian,
/// one strip, 8/16-bit gray or RGB).
pub fn read(path: &std::path::Path) -> io::Result<Image> {
    let d = std::fs::read(path)?;
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    if d.get(..4) != Some(b"II*\0") {
        return Err(bad("not a little-endian TIFF"));
    }
    let u16_at = |o: usize| d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let ifd = u32_at(4).ok_or_else(|| bad("truncated"))? as usize;
    let n = u16_at(ifd).ok_or_else(|| bad("truncated"))? as usize;
    let (mut w, mut h, mut bps, mut spp, mut off, mut len, mut res) = (0, 0, 8, 1, 0, 0, 0);
    for i in 0..n {
        let e = ifd + 2 + 12 * i;
        let (tag, kind, count) = (u16_at(e), u16_at(e + 2), u32_at(e + 4));
        let (Some(tag), Some(kind), Some(count)) = (tag, kind, count) else { return Err(bad("truncated")) };
        let value = if kind == SHORT && count == 1 { u16_at(e + 8).map(u32::from) } else { u32_at(e + 8) };
        let value = value.ok_or_else(|| bad("truncated"))?;
        match tag {
            256 => w = value,
            257 => h = value,
            258 => bps = if count == 1 { value } else { u16_at(value as usize).map_or(8, u32::from) },
            259 if value != 1 => return Err(bad("compressed TIFF not supported")),
            273 => off = value as usize,
            277 => spp = value,
            279 => len = value as usize,
            282 => res = u32_at(value as usize).unwrap_or(0),
            _ => {}
        }
    }
    let color = match (spp, bps) {
        (1, 8) => ColorFormat::Gray8,
        (1, 16) => ColorFormat::Gray16,
        (3, 8) => ColorFormat::Rgb24,
        (3, 16) => ColorFormat::Rgb48,
        _ => return Err(bad("unsupported sample format")),
    };
    let data = d.get(off..off + len).ok_or_else(|| bad("truncated pixel data"))?.to_vec();
    Ok(Image { width: w, height: h, color, resolution: res, data })
}
