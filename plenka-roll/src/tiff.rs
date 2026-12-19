// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Minimal baseline TIFF writer: uncompressed, little-endian, one strip.
//! Enough for 8/16-bit gray and RGB. Files over 4 GiB would need BigTIFF.

use std::io::{self, Write};

use plenka_epson::esci::job::{ColorFormat, Image};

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
pub fn write_with_profile(w: impl Write, img: &Image, icc: Option<&[u8]>) -> io::Result<()> {
    write_with_extras(w, img, icc, None)
}

/// As [`write_with_profile`], with an XMP packet (tag 700) when given.
pub fn write_with_extras(mut w: impl Write, img: &Image, icc: Option<&[u8]>, xmp: Option<&[u8]>) -> io::Result<()> {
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

    let xmp_offset = 8 + extra.len() as u32;
    if let Some(x) = xmp {
        extra.extend_from_slice(x);
        if extra.len() % 2 == 1 {
            extra.push(0);
        }
    }

    let entries: u16 = 13 + u16::from(icc.is_some()) + u16::from(xmp.is_some());
    let ifd_offset = 8 + extra.len() as u32;
    let ifd_len = 2 + entries as u32 * 12 + 4;
    let data_offset = ifd_offset + ifd_len;
    data_offset.checked_add(data_len).ok_or_else(|| io::Error::other("image too large for TIFF"))?;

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
    if let Some(x) = xmp {
        entry(&mut ifd, 700, 1, x.len() as u32, xmp_offset); // XMP, BYTE
    }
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
pub fn write_scan(w: impl Write, img: &Image, meta: &ScanMeta) -> io::Result<()> {
    let spp = img.color.samples_per_pixel();
    let mut tags = vec![
        (256, Val::Long(vec![img.width])),
        (257, Val::Long(vec![img.height])),
        (258, Val::Short(vec![img.color.bits_per_sample() as u16; spp as usize])),
        (259, Val::Short(vec![1])),
        (262, Val::Short(vec![if spp == 1 { 1 } else { 2 }])),
        (277, Val::Short(vec![spp as u16])),
        (278, Val::Long(vec![img.height])),
        (282, Val::Rational(vec![(img.resolution, 1)])),
        (283, Val::Rational(vec![(img.resolution, 1)])),
        (284, Val::Short(vec![1])),
        (296, Val::Short(vec![2])),
        (305, Val::Ascii(format!("plenka {}", crate::VERSION))),
    ];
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
    write_ifd(w, tags, &img.data)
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

/// Read an uncompressed little-endian TIFF, 8/16-bit gray or RGB, chunky
/// (what [`write`] produces, and most raw scans). Anything else is refused
/// rather than misread.
pub fn read(path: &std::path::Path) -> io::Result<Image> {
    parse(&std::fs::read(path)?)
}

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
    let (mut offsets, mut counts) = (Vec::new(), Vec::new());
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
            259 if first()? != 1 => return Err(bad("compressed TIFF not supported")),
            262 if !matches!(first()?, 1 | 2 | 34892) => return Err(bad("only BlackIsZero gray and RGB TIFFs are supported")),
            273 => offsets = all()?,
            277 => spp = first()?,
            279 => counts = all()?,
            282 => {
                let at = u32_at(e + 8).ok_or_else(|| bad("truncated"))? as usize;
                let (num, den) = (u32_at(at).unwrap_or(0), u32_at(at + 4).unwrap_or(1));
                res = num as f64 / den.max(1) as f64;
            }
            274 if first()? != 1 => return Err(bad("rotated or mirrored TIFFs (Orientation tag) are not supported")),
            284 if first()? != 1 => return Err(bad("planar TIFF not supported")),
            296 => unit = first()?,
            339 if all()?.iter().any(|&f| f != 1) => return Err(bad("only unsigned integer samples are supported")),
            _ => {}
        }
    }
    if bps.windows(2).any(|b| b[0] != b[1]) {
        return Err(bad("channels of different bit depths"));
    }
    let color = match (spp, bps[0]) {
        (1, 8) => ColorFormat::Gray8,
        (1, 16) => ColorFormat::Gray16,
        (3, 8) => ColorFormat::Rgb24,
        (3, 16) => ColorFormat::Rgb48,
        _ => return Err(bad("unsupported sample format")),
    };
    if offsets.len() != counts.len() || offsets.is_empty() {
        return Err(bad("bad strip tags"));
    }
    // Checked against the file before allocating: a corrupt header must
    // not ask for gigabytes.
    let expected = (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(color.bytes_per_pixel() as usize))
        .filter(|&n| n <= d.len())
        .ok_or_else(|| bad("image size larger than the file"))?;
    let mut data = Vec::with_capacity(expected);
    for (&o, &c) in offsets.iter().zip(&counts) {
        let strip = d.get(o as usize..o as usize + c as usize).ok_or_else(|| bad("truncated pixel data"))?;
        data.extend_from_slice(strip);
    }
    if data.len() < expected {
        return Err(bad("truncated pixel data"));
    }
    data.truncate(expected);
    let dpi = if unit == 3 { res * 2.54 } else { res };
    Ok(Image { width: w, height: h, color, resolution: dpi.round() as u32, data })
}

/// One TIFF tag value for [`write_ifd`].
enum Val {
    Short(Vec<u16>),
    Long(Vec<u32>),
    Byte(Vec<u8>),
    Ascii(String),
    Rational(Vec<(u32, u32)>),
    SRational(Vec<(i32, i32)>),
}

impl Val {
    fn kind(&self) -> u16 {
        match self {
            Val::Byte(_) => 1,
            Val::Ascii(_) => 2,
            Val::Short(_) => 3,
            Val::Long(_) => 4,
            Val::Rational(_) => 5,
            Val::SRational(_) => 10,
        }
    }

    fn bytes(&self) -> (u32, Vec<u8>) {
        match self {
            Val::Byte(v) => (v.len() as u32, v.clone()),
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

/// Write a little-endian TIFF with one IFD and one strip: `tags` (sorted
/// here; StripOffsets and StripByteCounts are added) and `pixels`.
fn write_ifd(mut w: impl Write, mut tags: Vec<(u16, Val)>, pixels: &[u8]) -> io::Result<()> {
    tags.push((273, Val::Long(vec![0]))); // patched below
    let too_large = || io::Error::other("image too large for TIFF");
    tags.push((279, Val::Long(vec![u32::try_from(pixels.len()).map_err(|_| too_large())?])));
    tags.sort_by_key(|t| t.0);
    let ifd_len = 2 + 12 * tags.len() + 4;
    let mut extra = Vec::new();
    let extra_start = 8 + ifd_len;
    let mut entries = Vec::new();
    let mut strip_entry = 0;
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
            let off = (extra_start + extra.len()) as u32;
            extra.extend_from_slice(&bytes);
            off.to_le_bytes().to_vec()
        };
        if *tag == 273 {
            strip_entry = entries.len();
        }
        entries.push((*tag, val.kind(), count, field));
    }
    if extra.len() % 2 == 1 {
        extra.push(0);
    }
    let data_offset = u32::try_from(extra_start + extra.len()).map_err(|_| too_large())?;
    data_offset.checked_add(pixels.len() as u32).ok_or_else(too_large)?;
    entries[strip_entry].3 = data_offset.to_le_bytes().to_vec();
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
    w.write_all(pixels)?;
    w.flush()
}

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
/// default (DNG BaselineExposure).
pub fn write_dng(w: impl Write, img: &Dng<'_>, baseline_exposure: f32, xmp: Option<&[u8]>) -> io::Result<()> {
    let &Dng { width, height, channels, data, dpi } = img;
    let pixels: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
    let srat = |v: f32| ((v * 10000.0).round() as i32, 10000);
    let mut tags = vec![
        (254, Val::Long(vec![0])),
        (256, Val::Long(vec![width])),
        (257, Val::Long(vec![height])),
        (258, Val::Short(vec![16; channels as usize])),
        (259, Val::Short(vec![1])),
        (262, Val::Short(vec![34892])), // LinearRaw
        (271, Val::Ascii("plenka".into())),
        (272, Val::Ascii("film scan".into())),
        (274, Val::Short(vec![1])),
        (277, Val::Short(vec![channels as u16])),
        (278, Val::Long(vec![height])),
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
    write_ifd(w, tags, &pixels)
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
        write_scan(&mut buf, &img, &meta).unwrap();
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
            for icc in [None, Some(&[1u8, 2, 3][..])] {
                let img = image(color, 5, 3);
                let mut out = Vec::new();
                write_with_profile(&mut out, &img, icc).unwrap();
                let back = parse(&out).unwrap();
                assert_eq!((back.width, back.height, back.color, back.resolution), (5, 3, color, 2400));
                assert_eq!(back.data, img.data, "{color:?}");
            }
        }
    }

    #[test]
    fn rejects_bad_files() {
        assert!(parse(b"MM\0*\0\0\0\x08").is_err());
        assert!(parse(b"II*\0").is_err());
        let mut out = Vec::new();
        write(&mut out, &image(ColorFormat::Rgb24, 4, 4)).unwrap();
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
            write_ifd(&mut out, tags, &[1, 2, 3]).unwrap();
            parse(&out).unwrap_err().to_string()
        };
        assert!(error((284, Val::Short(vec![2]))).contains("planar"));
        assert!(error((274, Val::Short(vec![3]))).contains("Orientation"));
        assert!(error((339, Val::Short(vec![3; 3]))).contains("unsigned"));
        assert!(error((258, Val::Short(vec![8, 16, 8]))).contains("bit depths"));
        assert!(error((259, Val::Short(vec![5]))).contains("compressed"));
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
        write_ifd(&mut out, tags, &pixels).unwrap();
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
    #[test]
    fn dng_is_a_valid_tiff() {
        let mut out = Vec::new();
        super::write_dng(&mut out, &super::Dng { width: 2, height: 1, channels: 3, data: &[1, 2, 3, 4, 5, 6], dpi: 2400 }, 1.5, None).unwrap();
        assert_eq!(&out[..4], b"II*\0");
        let ifd = u32::from_le_bytes(out[4..8].try_into().unwrap()) as usize;
        let n = u16::from_le_bytes(out[ifd..ifd + 2].try_into().unwrap()) as usize;
        let tags: Vec<u16> = (0..n).map(|i| u16::from_le_bytes(out[ifd + 2 + 12 * i..ifd + 4 + 12 * i].try_into().unwrap())).collect();
        assert!(tags.windows(2).all(|w| w[0] < w[1]), "tags sorted");
        for t in [262, 50706, 50708, 50721, 50730] {
            assert!(tags.contains(&t), "tag {t}");
        }
        // The strip holds the samples, last in the file.
        let e = ifd + 2 + 12 * tags.iter().position(|&t| t == 273).unwrap();
        let off = u32::from_le_bytes(out[e + 8..e + 12].try_into().unwrap()) as usize;
        assert_eq!(off + 12, out.len());
        assert_eq!(&out[off..off + 4], &[1, 0, 2, 0]);
    }
}
