// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

use super::*;
use crate::progress::Stderr;
use crate::testutil::tmp_dir;

/// Colors of every kind, smooth enough for a JPEG.
fn picture(w: u32, h: u32) -> Image {
    let data = (0..h).flat_map(|y| (0..w).flat_map(move |x| [(x * 255 / (w - 1)) as u8, (y * 255 / (h - 1)) as u8, ((x + y) * 255 / (w + h - 2)) as u8])).collect();
    Image { width: w, height: h, color: ColorFormat::Rgb24, resolution: 300, data }
}

fn gray_of(img: &Image) -> Image {
    Image { color: ColorFormat::Gray8, data: img.data.chunks(3).map(|p| p[1]).collect(), ..img.clone() }
}

/// `img` as a JPEG, with the EXIF block `exif`.
fn jpeg_of(img: &Image, exif: Option<Vec<u8>>, icc: Option<Vec<u8>>) -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = jpeg_encoder::Encoder::new(&mut out, 95);
    if let Some(x) = exif {
        e.add_app_segment(1, [&b"Exif\0\0"[..], &x].concat()).unwrap();
    }
    if let Some(p) = icc {
        e.add_icc_profile(&p).unwrap();
    }
    let color = if img.color.samples_per_pixel() == 1 { jpeg_encoder::ColorType::Luma } else { jpeg_encoder::ColorType::Rgb };
    e.encode(&img.data, img.width as u16, img.height as u16, color).unwrap();
    out
}

fn tiff_of(img: &Image, icc: Option<&[u8]>) -> Vec<u8> {
    let mut out = Vec::new();
    tiff::write_with_extras(&mut out, img, icc, None, Compression::Lossless).unwrap();
    out
}

/// An EXIF block of one directory: SHORTs, in either order of bytes.
fn exif(big: bool, tags: &[(u16, u16)]) -> Vec<u8> {
    let s = |v: u16| if big { v.to_be_bytes() } else { v.to_le_bytes() };
    let l = |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() };
    let mut d = [if big { &b"MM"[..] } else { b"II" }, &s(42), &l(8), &s(tags.len() as u16)].concat();
    for &(tag, v) in tags {
        d.extend([&s(tag)[..], &s(3), &l(1), &s(v), &[0, 0]].concat());
    }
    d.extend(l(0));
    d
}

fn args(inputs: &[PathBuf], output: &Path) -> ImportArgs {
    ImportArgs { inputs: inputs.to_vec(), output: output.to_path_buf(), film: FilmArg::Slide, frame_size: crate::settings::parse_frame_size("135").ok(), resolution: None, profile: None, again: false, dry_run: false }
}

fn numbers(d: &Imported) -> Vec<u32> {
    d.scans.iter().map(|s| s.0).collect()
}

/// The settings of frame `n` of the roll in `dir`.
fn settings_of(dir: &Path, n: u32) -> crate::settings::ConvertArgs {
    let r = SettingsFile::load(&dir.join(FILE_NAME)).unwrap().resolve(&Default::default(), "t").unwrap();
    r.frames.get(&n).unwrap_or(&r.roll).clone()
}

/// What a roll exports, 8 bits, with its own settings.
fn exported(dir: &Path, n: u32) -> Image {
    use clap::Parser;
    let out = dir.join(format!("out-{n}.tiff"));
    let options = ["x", "in", "-o", "out", "--output-depth", "8"];
    let a = crate::testcli::Convert::parse_from(options).convert;
    let matches = <crate::testcli::Convert as clap::CommandFactory>::command().get_matches_from(options);
    let given = crate::settings_file::Layer::given(&matches);
    let scan = roll_scans(dir).into_iter().find(|s| s.0 == n).unwrap().1;
    crate::convert::convert_files(crate::convert::ConvertFiles { inputs: vec![scan], output: Some(out.clone()), no_ice: false, film: None }, &a, &given, &crate::library::Library::default(), &Stderr).unwrap();
    tiff::read(&out).unwrap()
}

/// The largest difference between the values of two pictures.
fn apart(a: &Image, b: &Image) -> u8 {
    assert_eq!((a.width, a.height, a.color), (b.width, b.height, b.color));
    a.data.iter().zip(&b.data).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
}

/// A lab's pictures imported, then exported untouched, are the same: a TIFF,
/// a JPEG as it decodes, one with sRGB's profile, one in 16 bits.
#[test]
fn a_positive_comes_out_as_it_went_in() {
    let d = tmp_dir("import-same");
    let img = picture(360, 240);
    let deep = Image { color: ColorFormat::Rgb48, data: img.data.iter().flat_map(|&v| (u16::from(v) * 257).to_le_bytes()).collect(), ..img.clone() };
    let files = [("a.tif", tiff_of(&img, None)), ("b.jpg", jpeg_of(&img, None, None)), ("c.jpg", jpeg_of(&img, None, Some(crate::icc::srgb()))), ("d.tif", tiff_of(&deep, Some(&crate::icc::srgb())))];
    let paths: Vec<PathBuf> = files.iter().map(|(n, b)| {
        std::fs::write(d.join(n), b).unwrap();
        d.join(n)
    }).collect();
    let roll = d.join("roll");
    let done = import(&args(&paths, &roll), &Stderr).unwrap();
    assert_eq!((numbers(&done), done.failed.len()), (vec![1, 2, 3, 4], 0));
    let decoded = decode(&files[1].1).unwrap().image;
    for (n, like) in [(1, &img), (2, &decoded), (3, &decoded), (4, &img)] {
        assert!(apart(&exported(&roll, n), like) <= 1, "{n}: {}", apart(&exported(&roll, n), like));
    }
    // 360 px for 36 mm; the originals as they were, their names kept.
    let scan = tiff::read(&roll.join("02.tiff")).unwrap();
    assert_eq!((scan.resolution, scan.color), (254, ColorFormat::Rgb48));
    assert_eq!(std::fs::read(&paths[1]).unwrap(), files[1].1);
    assert!(tiff::read_meta(&roll.join("02.tiff")).unwrap().original.unwrap().starts_with("b.jpg (crc32 "));
    // The roll's settings, none of a frame's.
    let file = SettingsFile::load(&roll.join(FILE_NAME)).unwrap();
    assert!(file.frames.is_empty() && file.roll.len() == NEUTRAL.len() + 1, "{:?}", file.roll);
}

/// Another space's colors become sRGB's: plain ones match, by the reference
/// of plenka's own matrices; the report says it.
#[test]
fn a_profile_is_followed() {
    use plenka_filmscan::color::Space as S;
    let icc = crate::icc::rgb(S::AdobeRgb);
    let head = Head::of(&tiff_of(&picture(20, 10), Some(&icc))).unwrap();
    let reading = head.reading(None).unwrap();
    assert!(matches!(&reading, Reading::Profile(n) if n.contains("Adobe")) && reading.to_string().contains("are lost"), "{reading:?}");
    let colors = [[0.5f32, 0.4, 0.3], [0.2, 0.25, 0.22], [0.02, 0.02, 0.02], [1.0, 1.0, 1.0]];
    let m = S::AdobeRgb.from_srgb();
    let data = colors.iter().flat_map(|c| m.map(|r| (S::AdobeRgb.encode((0..3).map(|k| r[k] * c[k]).sum()) * 65535.0).round() as u16)).flat_map(u16::to_le_bytes).collect();
    let img = linear(&Image { width: 4, height: 1, color: ColorFormat::Rgb48, resolution: 0, data }, &reading, Some(&icc)).unwrap();
    for (got, want) in img.data.as_chunks::<2>().0.iter().map(|b| f32::from(u16::from_le_bytes(*b)) / 65535.0).zip(colors.as_flattened()) {
        assert!((S::Srgb.encode(got) - S::Srgb.encode(*want)).abs() < 0.004, "{got} {want}");
    }
    // Gray ones too; one for something else is refused, unless told how to read.
    let gray = tiff_of(&gray_of(&picture(20, 10)), Some(&crate::icc::gray_srgb()));
    assert_eq!(Head::of(&gray).unwrap().reading(None).unwrap(), Reading::Srgb);
    let wrong = Head::of(&tiff_of(&gray_of(&picture(20, 10)), Some(&icc))).unwrap();
    assert!(wrong.reading(None).unwrap_err().to_string().contains("--profile"));
    assert_eq!(wrong.reading(Some(ProfileArg::Srgb)).unwrap(), Reading::Srgb);
    let broken = Head::of(&tiff_of(&picture(20, 10), Some(b"not a profile"))).unwrap();
    assert!(broken.reading(None).unwrap_err().to_string().contains("cannot be read"));
}

/// 16 bits without a profile are asked for; linear ones go through as they are.
#[test]
fn sixteen_bits_are_not_guessed() {
    let deep = Image { width: 2, height: 1, color: ColorFormat::Gray16, resolution: 0, data: vec![0x34, 0x12, 0xff, 0xff] };
    let head = Head::of(&tiff_of(&deep, None)).unwrap();
    assert!(head.reading(None).unwrap_err().to_string().contains("--profile linear"));
    assert_eq!(linear(&deep, &head.reading(Some(ProfileArg::Linear)).unwrap(), None).unwrap().data, deep.data);
    assert_ne!(linear(&deep, &Reading::Srgb, None).unwrap().data, deep.data);
}

/// The eight ways a picture is turned, each back to the same one.
#[test]
fn turned_upright() {
    // 3 x 2: a b c / d e f, as shown.
    let shown = |s: &str, w: u32| Image { width: w, height: 6 / w, color: ColorFormat::Gray8, resolution: 0, data: s.bytes().collect() };
    for (o, stored, w) in [(1, "abcdef", 3), (2, "cbafed", 3), (3, "fedcba", 3), (4, "defabc", 3), (5, "adbecf", 2), (6, "cfbead", 2), (7, "fcebda", 2), (8, "daebfc", 2)] {
        let up = upright(shown(stored, w), o);
        assert_eq!((up.width, up.height, String::from_utf8(up.data).unwrap().as_str()), (3, 2, "abcdef"), "{o}");
    }
    // As the EXIF of a JPEG says, in either order of bytes, and a TIFF's tag.
    let d = tmp_dir("import-turned");
    for (k, big) in [false, true].into_iter().enumerate() {
        std::fs::write(d.join(format!("{k}.jpg")), jpeg_of(&picture(160, 80), Some(exif(big, &[(274, 6)])), None)).unwrap();
    }
    let done = import(&args(&[d.join("0.jpg"), d.join("1.jpg")], &d.join("roll")), &Stderr).unwrap();
    for (_, p) in &done.scans {
        let img = tiff::read(p).unwrap();
        assert_eq!((img.width, img.height), (80, 160));
    }
    assert_eq!(done.scans.len(), 2);
}

#[test]
fn an_exif_block_is_not_trusted() {
    assert_eq!(Exif::read(&exif(true, &[(274, 8), (296, 3)])), Exif { orientation: Some(8), dpi: None });
    assert_eq!(Exif::read(&exif(false, &[(274, 9)])).orientation, None);
    let whole = exif(true, &[(274, 8), (282, 40000), (296, 2)]);
    for n in 0..whole.len() {
        Exif::read(&whole[..n]);
    }
    // Places past the end, and past what a number holds.
    for at in [4, 18, 22, 30] {
        let mut d = whole.clone();
        d[at..at + 4].fill(0xff);
        Exif::read(&d);
    }
}

/// Gray and color do not mix in a roll: gray pictures become color with the
/// others; into a gray roll go the gray ones, though saved in color.
#[test]
fn a_roll_is_all_gray_or_all_color() {
    let d = tmp_dir("import-gray");
    let color = picture(180, 120);
    let gray = gray_of(&color);
    let as_color = Image { data: gray.data.iter().flat_map(|&v| [v; 3]).collect(), ..color.clone() };
    let put = |name: &str, b: Vec<u8>| {
        std::fs::write(d.join(name), b).unwrap();
        d.join(name)
    };
    let (c, g, s) = (put("c.tif", tiff_of(&color, None)), put("g.jpg", jpeg_of(&gray, None, None)), put("s.jpg", jpeg_of(&as_color, None, None)));
    let kinds = |dir: &Path| roll_scans(dir).iter().map(|(_, p)| tiff::samples(p).unwrap()).collect::<Vec<_>>();
    import(&args(&[c.clone(), g.clone()], &d.join("mixed")), &Stderr).unwrap();
    assert_eq!(kinds(&d.join("mixed")), [3, 3]);
    assert!(apart(&exported(&d.join("mixed"), 2), &Image { data: decode(&std::fs::read(&g).unwrap()).unwrap().image.data.iter().flat_map(|&v| [v; 3]).collect(), ..color.clone() }) <= 1);
    let roll = d.join("gray");
    import(&args(&[g], &roll), &Stderr).unwrap();
    let done = import(&args(&[c, s], &roll), &Stderr).unwrap();
    assert_eq!((kinds(&roll), done.failed.len()), (vec![1, 1], 1));
    assert!(done.failed[0].1.contains("roll's scans are gray"), "{:?}", done.failed);
}

/// Into a roll of slides, the pictures have their own settings, and the slides
/// keep theirs; numbers go on after every scan, whatever its name.
#[test]
fn a_roll_there_keeps_its_settings() {
    let d = tmp_dir("import-there");
    std::fs::write(d.join("a.jpg"), jpeg_of(&picture(180, 120), None, None)).unwrap();
    let roll = d.join("roll");
    std::fs::create_dir(&roll).unwrap();
    let slide = Image { color: ColorFormat::Rgb48, data: picture(180, 120).data.iter().flat_map(|&v| (u16::from(v) * 90).to_le_bytes()).collect(), ..picture(180, 120) };
    std::fs::write(roll.join("vuescan-0007.tif"), tiff_of(&slide, None)).unwrap();
    std::fs::write(roll.join(FILE_NAME), "# mine\nfilm = \"slide\"\nsharpen = 0.0\n").unwrap();
    let before = settings_of(&roll, 7);
    let done = import(&args(&[d.join("a.jpg")], &roll), &Stderr).unwrap();
    assert_eq!((numbers(&done), done.scans[0].1.file_name().unwrap().to_str()), (vec![8], Some("vuescan-08.tiff")));
    assert_eq!((settings_of(&roll, 7).exposure.0, settings_of(&roll, 7).shoulder), (before.exposure.0, before.shoulder));
    assert_eq!((settings_of(&roll, 8).exposure.0, settings_of(&roll, 8).shoulder), (Some(0.0), 1.0));
    let file = SettingsFile::load(&roll.join(FILE_NAME)).unwrap();
    assert!(!file.frames[&8].contains_key("sharpen") && std::fs::read_to_string(roll.join(FILE_NAME)).unwrap().starts_with("# mine"));
    assert_eq!(crate::history::list(&roll).len(), 1);
    let own = decode(&std::fs::read(d.join("a.jpg")).unwrap()).unwrap().image;
    assert!(apart(&exported(&roll, 8), &own) <= 1);
    // One of its scans is not imported into it.
    let done = import(&args(&[roll.join("vuescan-0007.tif")], &roll), &Stderr).unwrap();
    assert!(done.scans.is_empty() && done.failed[0].1.contains("a folder of their own"));
}

/// Not into a roll of negatives; nor negatives, for now.
#[test]
fn positives_and_negatives_do_not_mix() {
    let d = tmp_dir("import-negative");
    std::fs::write(d.join("a.jpg"), jpeg_of(&picture(180, 120), None, None)).unwrap();
    let roll = d.join("roll");
    std::fs::create_dir(&roll).unwrap();
    std::fs::write(roll.join("01.tiff"), tiff_of(&picture(180, 120), None)).unwrap();
    let e = import(&args(&[d.join("a.jpg")], &roll), &Stderr).unwrap_err().to_string();
    assert!(e.contains("a roll of negatives"), "{e}");
    let bw = ImportArgs { film: FilmArg::Bw, ..args(&[d.join("a.jpg")], &d.join("new")) };
    assert!(import(&bw, &Stderr).is_err() && !d.join("new").exists());
}

/// The same picture is imported once, unless asked; one that fails leaves the
/// others their numbers; a dry run writes nothing.
#[test]
fn once_each_and_the_bad_ones_told() {
    let d = tmp_dir("import-once");
    let from = d.join("from");
    std::fs::create_dir(&from).unwrap();
    let good = |k: u8| {
        let mut img = picture(180, 120);
        img.data[..300].fill(k * 20);
        jpeg_of(&img, None, None)
    };
    std::fs::write(from.join("IMG_10.jpg"), good(2)).unwrap();
    std::fs::write(from.join("IMG_2.JPG"), good(1)).unwrap();
    std::fs::write(from.join("IMG_3.jpg"), &good(3)[..700]).unwrap();
    std::fs::write(from.join("copy.jpg"), good(1)).unwrap();
    std::fs::write(from.join("notes.txt"), "x").unwrap();
    let roll = d.join("roll");
    let a = args(std::slice::from_ref(&from), &roll);
    let dry = import(&ImportArgs { dry_run: true, ..a.clone() }, &Stderr).unwrap();
    assert!(numbers(&dry) == [1, 2] && !roll.exists());
    let done = import(&a, &Stderr).unwrap();
    let names: Vec<String> = done.scans.iter().map(|(_, p)| tiff::read_meta(p).unwrap().original.unwrap().split(' ').next().unwrap().to_string()).collect();
    // By their names, the numbers counted; the copy known by what it holds.
    assert_eq!(names, ["copy.jpg", "IMG_10.jpg"]);
    assert_eq!((done.known.len(), done.failed.len()), (1, 1));
    assert!(done.failed[0].0.ends_with("IMG_3.jpg"), "{:?}", done.failed);
    let again = import(&a, &Stderr).unwrap();
    assert_eq!((again.scans.len(), again.known.len()), (0, 3));
    assert_eq!(numbers(&import(&ImportArgs { again: true, ..a.clone() }, &Stderr).unwrap()), [3, 4, 5]);
    assert!(run(&a, &Stderr).unwrap_err().to_string().starts_with("1 picture could"));
    assert!(import(&args(&[d.join("roll")], &d.join("none")), &Stderr).is_ok());
    assert!(import(&args(&[d.join("nowhere.jpg")], &roll), &Stderr).unwrap().failed.len() == 1);
}

#[test]
fn names_in_their_order() {
    let mut v = ["b1", "a10", "A2", "a02x", "a", "12", "3"];
    v.sort_by_key(|n| natural(n));
    assert_eq!(v, ["3", "12", "a", "A2", "a02x", "a10", "b1"]);
}

/// The resolution: by the format, as given, or the file's when it can be the
/// film's.
#[test]
fn a_resolution_on_the_film() {
    let d = tmp_dir("import-dpi");
    let look = |dpi: u32, a: &ImportArgs| {
        std::fs::write(d.join("a.tif"), tiff_of(&Image { resolution: dpi, ..picture(720, 480) }, None)).unwrap();
        Found::look(&d.join("a.tif"), &d.join("roll"), a).map(|f| f.dpi)
    };
    let a = args(&[], &d);
    assert_eq!(look(300, &a).unwrap(), 508);
    let none = ImportArgs { frame_size: None, ..a.clone() };
    assert_eq!(look(1200, &none).unwrap(), 1200);
    for (dpi, says) in [(300, "300 dpi"), (0, "does not say"), (9000, "9000 dpi")] {
        assert!(look(dpi, &none).unwrap_err().to_string().contains(says), "{dpi}");
    }
    assert_eq!(look(300, &ImportArgs { resolution: Some(700), ..none }).unwrap(), 700);
    let wide = ImportArgs { frame_size: crate::settings::parse_frame_size("245x195").ok(), ..a };
    assert!(look(300, &wide).unwrap_err().to_string().contains("is the format right"));
}

/// Files that are something else, or damaged, are refused without a panic.
#[test]
fn damaged_pictures_do_not_panic() {
    let bad = |d: &[u8], says: &str| {
        let e = Head::of(d).map(|_| ()).unwrap_err().to_string();
        assert!(e.contains(says), "{e}");
    };
    bad(b"", "neither");
    bad(b"\x89PNG\r\n", "neither");
    bad(b"MM\0*\0\0\0\x08", "big-endian");
    let img = picture(48, 32);
    let four = Image { width: 36, color: ColorFormat::Rgb24, ..img.clone() };
    let mut cmyk = Vec::new();
    jpeg_encoder::Encoder::new(&mut cmyk, 90).encode(&four.data, 36, 32, jpeg_encoder::ColorType::Cmyk).unwrap();
    bad(&cmyk, "CMYK");
    let files = [jpeg_of(&img, Some(exif(true, &[(274, 6)])), Some(crate::icc::srgb())), tiff_of(&img, Some(&crate::icc::srgb()))];
    for file in files {
        bad(&file[..file.len() / 2], "");
        let mut seed = 0x2545_f491u32;
        for _ in 0..400 {
            let mut d = file.clone();
            for _ in 0..3 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = (seed >> 8) as usize % d.len();
                d[at] = seed as u8;
            }
            if let (Ok(h), Ok(p)) = (Head::of(&d), decode(&d)) {
                let up = upright(p.image, p.orientation);
                if let Ok(r) = h.reading(None) {
                    let _ = linear(&up, &r, h.icc.as_deref());
                }
            }
        }
    }
}
