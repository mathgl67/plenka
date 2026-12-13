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

/// Linear DNG (LinearRaw, 16 bits): gray (1 channel) or RGB in linear sRGB
/// primaries, D65. `baseline_exposure`: stops the raw converter adds by
/// default (DNG BaselineExposure).
pub fn write_dng(w: impl Write, width: u32, height: u32, channels: u32, data: &[u16], dpi: u32, baseline_exposure: f32) -> io::Result<()> {
    let pixels: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
    let srat = |v: f32| ((v * 10000.0).round() as i32, 10000);
    let mut tags = vec![
        (254, Val::Long(vec![0])),
        (256, Val::Long(vec![width])),
        (257, Val::Long(vec![height])),
        (258, Val::Short(vec![16; channels as usize])),
        (259, Val::Short(vec![1])),
        (262, Val::Short(vec![34892])), // LinearRaw
        (271, Val::Ascii("escil".into())),
        (272, Val::Ascii("film scan".into())),
        (274, Val::Short(vec![1])),
        (277, Val::Short(vec![channels as u16])),
        (278, Val::Long(vec![height])),
        (282, Val::Rational(vec![(dpi, 1)])),
        (283, Val::Rational(vec![(dpi, 1)])),
        (284, Val::Short(vec![1])),
        (296, Val::Short(vec![2])),
        (305, Val::Ascii(format!("escil {}", env!("CARGO_PKG_VERSION")))),
        (50706, Val::Byte(vec![1, 4, 0, 0])), // DNGVersion
        (50707, Val::Byte(vec![1, 1, 0, 0])), // DNGBackwardVersion
        (50708, Val::Ascii("escil film scan".into())), // UniqueCameraModel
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
        super::write_dng(&mut out, 2, 1, 3, &[1, 2, 3, 4, 5, 6], 2400, 1.5).unwrap();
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
