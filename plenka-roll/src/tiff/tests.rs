// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

use super::write::{deflate, image_tags, predict, write_ifd, Kind, Val};
use super::*;
use plenka_drivers::esci::job::{ColorFormat, Image};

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

/// The Make tag is the scanner's own maker.
#[test]
fn the_maker_of_the_scanner() {
    for (scanner, make) in [("Epson Perfection V850 Pro", "Epson"), ("Plustek OpticFilm 8200i", "Plustek"), ("Perfection V850", "Epson"), ("Nikon D750", "Nikon"), ("Canon CanoScan FS4000US", "Canon")] {
        let mut buf = Vec::new();
        write_scan(&mut buf, &image(ColorFormat::Gray8, 5, 3), &ScanMeta { scanner: Some(scanner.into()), ..Default::default() }, Compression::None).unwrap();
        let text = String::from_utf8_lossy(&buf);
        assert!(text.contains(&format!("{make}\0")), "{scanner}");
        assert!(text.contains(&format!("{scanner}\0")), "{scanner}");
    }
}

#[test]
fn scan_meta_round_trip() {
    let img = image(ColorFormat::Gray16, 5, 3);
    let meta = ScanMeta { scanner: Some("Perfection V850".into()), date: Some("2026:12:13 15:15:00".into()), position_mm: Some((2.0, 56.6)), original: Some("IMG_1.jpg (crc32 0000002a)".into()), exposure: Some(Exposure { time: (10, 13), aperture: (80, 10), iso: 100 }) };
    let mut buf = Vec::new();
    write_scan(&mut buf, &img, &meta, Compression::Lossless).unwrap();
    assert_eq!(parse(&buf).unwrap().data, img.data);
    let d = crate::testutil::tmp_dir("meta");
    let path = d.join("scan.tiff");
    std::fs::write(&path, &buf).unwrap();
    let back = read_meta(&path).unwrap();
    assert_eq!(back.scanner, meta.scanner);
    assert_eq!(back.date, meta.date);
    assert_eq!(back.exposure, meta.exposure);
    assert_eq!(back.exposure.unwrap().to_string(), "0.8 s, f/8, ISO 100");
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
                    write_with_extras(&mut out, &img, icc, Some(&known()), c).unwrap();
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
    write_ifd(&mut out, tags, &strips, false, Kind::Classic).unwrap();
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
    write_ifd(&mut out, tags.clone(), std::slice::from_ref(&short), false, Kind::Classic).unwrap();
    assert!(parse(&out).unwrap_err().to_string().contains("truncated"));
    // More strips needed than given.
    tags.push((278, Val::Short(vec![1])));
    let mut out = Vec::new();
    write_ifd(&mut out, tags.clone(), &[deflate(&[0; 4])], false, Kind::Classic).unwrap();
    assert!(parse(&out).unwrap_err().to_string().contains("truncated"));
    // A huge size in a small compressed file.
    tags.retain(|t| t.0 != 256);
    tags.push((256, Val::Long(vec![u32::MAX])));
    let mut out = Vec::new();
    write_ifd(&mut out, tags, &[short], false, Kind::Classic).unwrap();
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
        write_ifd(&mut out, tags, &[[1u8, 2, 3]], false, Kind::Classic).unwrap();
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

/// Tiles larger than any program writes, and images without pixels, are
/// refused: not allocated for, no panic.
#[test]
fn rejects_wild_tiles_and_empty_images() {
    let file = |w: u32, h: u32, tile: Option<(u32, u32)>, pad: usize| {
        let mut tags = image_tags(&image(ColorFormat::Gray8, 1, 1));
        tags.retain(|t| !matches!(t.0, 256 | 257 | 278));
        tags.extend([(256, Val::Long(vec![w])), (257, Val::Long(vec![h])), (259, Val::Short(vec![8]))]);
        if let Some((tw, th)) = tile {
            tags.extend([(322, Val::Long(vec![tw])), (323, Val::Long(vec![th]))]);
        }
        let mut out = Vec::new();
        write_ifd(&mut out, tags, &[deflate(&[0; 64])], false, Kind::Classic).unwrap();
        out.resize(out.len() + pad, 0);
        parse(&out).unwrap_err().to_string()
    };
    // Within what the file's size allows, but not of this image.
    assert!(file(16, 1, Some((1, 1 << 31)), 4 << 20).contains("tile size"));
    assert!(file(16, 1, Some((1 << 31, 1)), 4 << 20).contains("tile size"));
    for (w, h) in [(0, 4), (4, 0), (0, 0)] {
        assert!(file(w, h, None, 0).contains("no pixels"), "{w} x {h}");
    }
}

/// A compressed image larger than the memory free is refused; its size is
/// known from the tags.
#[test]
fn an_image_larger_than_the_memory_is_refused() {
    let img = image(ColorFormat::Rgb48, 100, 50);
    for c in [Compression::Lossless, Compression::None] {
        let mut out = Vec::new();
        write_with_extras(&mut out, &img, None, None, c).unwrap();
        assert!(read::parse_within(&out, || 30_000).is_ok());
        let small = read::parse_within(&out, || 29_999);
        // An uncompressed one is no larger than its file, already read.
        assert_eq!(small.is_err_and(|e| e.to_string().contains("not enough memory")), c == Compression::Lossless);
        let d = crate::testutil::tmp_dir("tiff-size");
        std::fs::write(d.join("01.tiff"), &out).unwrap();
        assert_eq!(pixel_bytes(&d.join("01.tiff")).unwrap(), 30_000);
    }
}

/// A tag that says it has no value: refused, or left out, no panic.
#[test]
fn a_tag_without_a_value_is_refused() {
    let mut tags = image_tags(&image(ColorFormat::Gray8, 1, 1));
    tags.retain(|t| t.0 != 282);
    tags.extend([(282, Val::Rational(vec![])), (286, Val::Rational(vec![])), (287, Val::Rational(vec![]))]);
    let mut out = Vec::new();
    write_ifd(&mut out, tags, &[[7u8]], false, Kind::Classic).unwrap();
    assert_eq!(parse(&out).unwrap().resolution, 0);
    let d = crate::testutil::tmp_dir("tiff-no-value");
    std::fs::write(d.join("01.tiff"), &out).unwrap();
    assert!(read_meta(&d.join("01.tiff")).is_err());
}

/// How many frames are measured at once follows the pixels, not the size of
/// a compressed file.
#[test]
fn frames_at_once_count_the_pixels() {
    let d = crate::testutil::tmp_dir("tiff-at-once");
    let at_once = |side: u32| {
        let mut tags = image_tags(&image(ColorFormat::Gray8, 1, 1));
        tags.retain(|t| !matches!(t.0, 256 | 257));
        tags.extend([(256, Val::Long(vec![side])), (257, Val::Long(vec![side])), (259, Val::Short(vec![8]))]);
        let mut out = Vec::new();
        write_ifd(&mut out, tags, &[deflate(&[0; 64])], false, Kind::Classic).unwrap();
        let path = d.join(format!("{side}.tiff"));
        std::fs::write(&path, &out).unwrap();
        crate::convert::frames_at_once([path.as_path()], 2)
    };
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    // 64 pixels, and a terabyte of them.
    assert_eq!((at_once(8), at_once(1 << 20)), (cores.min(2), 1));
}

/// Files with bytes changed and cut, by a fixed seed: read or refused, never
/// a panic.
#[test]
fn damaged_files_do_not_panic() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut files = Vec::new();
    for color in [ColorFormat::Gray8, ColorFormat::Rgb48] {
        for c in [Compression::None, Compression::Lossless] {
            let mut out = Vec::new();
            write_with_extras(&mut out, &image(color, 40, 30), None, Some(&known()), c).unwrap();
            files.push(out);
        }
    }
    // Lossless JPEG tiles.
    let data: Vec<u16> = (0..300 * 40 * 3).map(|i| (i * 31 % 4096) as u16).collect();
    let mut out = std::io::Cursor::new(Vec::new());
    write_dng(&mut out, &Dng { width: 300, height: 40, channels: 3, data: &data, dpi: 2400 }, 0.0, None, None, Compression::Lossless).unwrap();
    files.push(out.into_inner());
    let d = crate::testutil::tmp_dir("tiff-damaged");
    let path = d.join("01.tiff");
    for (k, file) in files.iter().enumerate() {
        assert!(parse(file).is_ok(), "file {k}");
        for round in 0..1500 {
            let mut wild = file.clone();
            // The tags are at one end or the other: aimed at there half the time.
            for _ in 0..1 + next(4) {
                let span = if next(2) == 0 { wild.len() } else { wild.len().min(400) };
                let at = if next(2) == 0 { next(span) } else { wild.len() - 1 - next(span) };
                wild[at] = [0, 1, 0x7F, 0x80, 0xFF, next(256) as u8][next(6)];
            }
            if next(8) == 0 {
                wild.truncate(next(wild.len()));
            }
            if let Ok(img) = parse(&wild) {
                assert_eq!(img.data.len(), img.width as usize * img.height as usize * img.color.bytes_per_pixel() as usize);
            }
            if round % 50 == 0 {
                std::fs::write(&path, &wild).unwrap();
                let known = read_meta(&path).ok().and_then(|m| m.position_mm);
                let place = read_place(&path).ok().flatten();
                assert_eq!(place.map(|p| (p.0, p.1)), known);
                assert!(place.is_none_or(|p| p.2.is_finite() && p.3.is_finite()));
            }
        }
    }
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
    write_ifd(&mut out, tags, &[&pixels], false, Kind::Classic).unwrap();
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

/// A BigTIFF, as a scan over 4 GiB is written, of a few pixels: the pixels
/// and what the scan records read back; a classic file where it fits.
#[test]
fn big_tiff() {
    assert_eq!((Kind::holding(1 << 31), Kind::holding((1 << 32) - 1000), Kind::holding(5 << 30)), (Kind::Classic, Kind::Big, Kind::Big));
    let img = image(ColorFormat::Rgb48, 7, 6);
    let d = crate::testutil::tmp_dir("big-tiff");
    // One strip, whose place is in its entry; three, elsewhere.
    for rows in [6, 2] {
        let mut tags = image_tags(&img);
        let inch = |v: u32| Val::Rational(vec![(v, 100)]);
        tags.extend([(259, Val::Short(vec![8])), (278, Val::Long(vec![rows])), (272, Val::Ascii("Perfection V850".into())), (306, Val::Ascii("2026".into())), (286, inch(100)), (287, inch(200))]);
        let strips: Vec<Vec<u8>> = img.data.chunks(42 * rows as usize).map(deflate).collect();
        let mut out = Vec::new();
        write_ifd(&mut out, tags, &strips, false, Kind::Big).unwrap();
        assert_eq!(&out[..8], b"II+\0\x08\0\0\0");
        let back = parse(&out).unwrap();
        assert_eq!((back.width, back.height, back.resolution, &back.data), (7, 6, 2400, &img.data));
        let path = d.join("01.tiff");
        std::fs::write(&path, &out).unwrap();
        let meta = read_meta(&path).unwrap();
        assert_eq!((meta.scanner.as_deref(), meta.date.as_deref(), meta.position_mm), (Some("Perfection V850"), Some("2026"), Some((25.4, 50.8))));
        // Cut anywhere, or with a wild header: refused, no panic.
        for n in 0..out.len() - 1 {
            assert!(parse(&out[..n]).is_err(), "{n} bytes");
        }
        for at in 0..out.len().min(500) {
            let mut wild = out.clone();
            wild[at] ^= 0xFF;
            let _ = parse(&wild);
        }
    }
}

/// A scan of more than 4 GiB (4x5 inches in color at 6400 dpi) written and
/// read back, in 10 GB of memory and 10 of disk (`TMPDIR`):
/// `cargo test --release -p plenka-roll over_4_gib -- --ignored`.
#[test]
#[ignore]
fn over_4_gib() {
    use rayon::prelude::*;
    let (w, h) = (25_600u32, 32_000u32);
    let sample = |i: usize| ((i as u32).wrapping_mul(2_654_435_761) >> 20) as u16;
    let mut data = vec![0u8; w as usize * h as usize * 6];
    data.par_chunks_mut(2).enumerate().for_each(|(i, v)| v.copy_from_slice(&sample(i).to_le_bytes()));
    let img = Image { width: w, height: h, color: ColorFormat::Rgb48, resolution: 6400, data };
    let d = crate::testutil::tmp_dir("over-4-gib");
    let files = [Compression::Lossless, Compression::None].map(|c| (c, d.join(format!("{c:?}.tiff"))));
    for (c, path) in &files {
        crate::output::write_scan(&img, &ScanMeta::default(), *c, path).unwrap();
    }
    drop(img);
    for (c, path) in &files {
        eprintln!("{c:?}: {} bytes", std::fs::metadata(path).unwrap().len());
        let back = read(path).unwrap();
        assert_eq!((back.width, back.height), (w, h));
        assert!(back.data.par_chunks(2).enumerate().all(|(i, v)| v == sample(i).to_le_bytes()), "{c:?}");
    }
}

/// Small files that ask for far more than they hold.
#[test]
fn a_file_s_claims_are_bounded() {
    // The entry of `tag` in a file of ours, its value replaced.
    let set = |f: &mut [u8], tag: u16, count: Option<u32>, value: u32| {
        let ifd = u32::from_le_bytes(f[4..8].try_into().unwrap()) as usize;
        let n = u16::from_le_bytes([f[ifd], f[ifd + 1]]) as usize;
        let e = (0..n).map(|k| ifd + 2 + 12 * k).find(|&e| u16::from_le_bytes([f[e], f[e + 1]]) == tag).unwrap();
        if let Some(c) = count {
            f[e + 4..e + 8].copy_from_slice(&c.to_le_bytes());
        }
        f[e + 8..e + 12].copy_from_slice(&value.to_le_bytes());
    };
    let file = |c| {
        let mut out = Vec::new();
        write_with_extras(&mut out, &image(ColorFormat::Gray8, 40, 30), None, None, c).unwrap();
        out
    };
    // A thousand strips, each the whole image: read once.
    let mut f = file(Compression::None);
    let l = read::parse_within(&f, || 0).unwrap();
    let (offsets, at) = (f.len() as u32, 8u32);
    f.extend((0..1000).flat_map(|_| at.to_le_bytes()));
    f.extend((0..1000).flat_map(|_| 1200u32.to_le_bytes()));
    set(&mut f, 273, Some(1000), offsets);
    set(&mut f, 279, Some(1000), offsets + 4000);
    let kinds = |f: &mut [u8], tag: u16| {
        let ifd = u32::from_le_bytes(f[4..8].try_into().unwrap()) as usize;
        let e = (0..40).map(|k| ifd + 2 + 12 * k).find(|&e| u16::from_le_bytes([f[e], f[e + 1]]) == tag).unwrap();
        f[e + 2..e + 4].copy_from_slice(&4u16.to_le_bytes());
    };
    kinds(&mut f, 273);
    kinds(&mut f, 279);
    let many = parse(&f).unwrap();
    assert_eq!((many.data.len(), many.data.capacity() < 4096), (l.data.len(), true));
    // A side no filter counts to.
    let mut f = file(Compression::Lossless);
    set(&mut f, 257, None, 1 << 31);
    assert!(parse(&f).is_err_and(|e| e.to_string().contains("larger than the file")));
    // Tiles: those read at once are counted too.
    let data = vec![7u16; 300 * 40 * 3];
    let mut out = std::io::Cursor::new(Vec::new());
    write_dng(&mut out, &Dng { width: 300, height: 40, channels: 3, data: &data, dpi: 2400 }, 0.0, None, None, Compression::Lossless).unwrap();
    let tiles = out.into_inner();
    let image = 300 * 40 * 6;
    assert!(read::parse_within(&tiles, || image + 256 * 256 * 6).is_ok());
    assert!(read::parse_within(&tiles, || image + 256 * 256 * 6 - 1).is_err_and(|e| e.to_string().contains("tiles")));
}

/// A resolution no scanner has is none.
#[test]
fn an_absurd_resolution_is_unknown() {
    let read = |dpi: u32| {
        let mut out = Vec::new();
        write_with_extras(&mut out, &Image { resolution: dpi, ..image(ColorFormat::Gray8, 4, 3) }, None, None, Compression::None).unwrap();
        parse(&out).unwrap().resolution
    };
    assert_eq!((read(12_800), read(4_000_000_000)), (12_800, 0));
}

/// Something known about a picture, EXIF included.
fn known() -> crate::exif::Info {
    let exif = crate::exif::Exif { camera: Some("Pen F".into()), lens: Some("38 mm".into()), exposure: Some((1, 30)), iso: Some(400), ..Default::default() };
    crate::exif::Info { xmp: b"<x/>".to_vec(), exif }
}

/// The EXIF directory where its tag says, in classic and in BigTIFF, and in
/// what a JPEG holds; the strips where theirs say.
#[test]
fn exif_is_where_its_tag_says() {
    // The entries of the directory at `at`: tag, kind, count, field.
    let entries = |b: &[u8], at: usize, big: bool| -> Vec<(u16, u16, usize, usize)> {
        let wide = if big { 8 } else { 4 };
        let num = |at: usize, n: usize| b[at..at + n].iter().rev().fold(0usize, |v, &x| v << 8 | x as usize);
        let head = if big { 8 } else { 2 };
        (0..num(at, head)).map(|i| at + head + i * (4 + 2 * wide)).map(|e| (num(e, 2) as u16, num(e + 2, 2) as u16, num(e + 4, wide), num(e + 4 + wide, wide))).collect()
    };
    let find = |e: &[(u16, u16, usize, usize)], tag: u16| *e.iter().find(|x| x.0 == tag).unwrap();
    let tags = known().exif.tags(true);
    for kind in [Kind::Classic, Kind::Big] {
        let mut out = Vec::new();
        write_ifd(&mut out, tags.clone(), &[b"pixels"], false, kind).unwrap();
        let big = kind == Kind::Big;
        let first = entries(&out, if big { 16 } else { 8 }, big);
        assert!(out[find(&first, 273).3..].starts_with(b"pixels"), "{kind:?}");
        let exif = entries(&out, find(&first, 34665).3, big);
        assert!(exif.is_sorted() && exif.iter().map(|e| e.0).eq([33434, 34855, 36864, 42036]), "{exif:?}");
        let lens = find(&exif, 42036);
        assert_eq!((lens.2, find(&exif, 34855).3), (6, 400));
        let held = lens.3.to_le_bytes();
        let text = if big { &held[..6] } else { &out[lens.3..lens.3 + 6] };
        assert_eq!(text, b"38 mm\0", "{kind:?}");
        assert!(out.ends_with(b"pixels"));
    }
    let segment = known().exif.segment(300).unwrap();
    let blob = segment.strip_prefix(b"Exif\0\0").unwrap();
    let first = entries(blob, 8, false);
    let (model, exif) = (find(&first, 272), entries(blob, find(&first, 34665).3, false));
    assert_eq!(&blob[model.3..model.3 + model.2], b"Pen F\0");
    let time = find(&exif, 33434).3;
    assert_eq!(&blob[time..time + 8], [1, 0, 0, 0, 30, 0, 0, 0]);
}

/// A TIFF of four channels, as VueScan's raw scans; `extra`: what the fourth is
/// said to be.
pub(crate) fn four_channels(w: u32, h: u32, bits: u16, extra: Option<u16>, orientation: u16, data: &[u8]) -> Vec<u8> {
    let mut tags = vec![(256, Val::Long(vec![w])), (257, Val::Long(vec![h])), (258, Val::Short(vec![bits; 4])), (259, Val::Short(vec![1])), (262, Val::Short(vec![2])), (274, Val::Short(vec![orientation])), (277, Val::Short(vec![4]))];
    tags.extend(extra.map(|e| (338, Val::Short(vec![e]))));
    let mut out = Vec::new();
    write_ifd(&mut out, tags, &[data], false, Kind::Classic).unwrap();
    out
}
