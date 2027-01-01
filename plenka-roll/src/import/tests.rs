// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

use super::color::Profile;
use super::picture::{whole, Exif};
use super::*;
use crate::progress::Stderr;
use crate::testutil::{tmp_dir, Lines};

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

/// The picture in `file`, not turned.
fn decoded(file: &[u8]) -> Result<Image> {
    Ok(decode(file, &Head::of(file)?)?.0)
}

/// How the file `b` is read.
fn reading(b: &[u8], asked: Option<ProfileArg>, film: FilmArg) -> Result<Reading> {
    Source { path: PathBuf::new(), crc: 0, head: Head::of(b)? }.reading(asked, film)
}

fn args(inputs: &[PathBuf], output: &Path) -> ImportArgs {
    ImportArgs { inputs: inputs.to_vec(), output: output.to_path_buf(), film: FilmArg::Slide, frame_size: crate::settings::parse_frame_size("135").ok(), resolution: None, profile: None, no_ir: false, no_crop: false, unsaid: None, keep_raw: false, again: false, dry_run: false, watch: false, one_by_one: false, settled: false }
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
    let decoded = decoded(&files[1].1).unwrap();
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
    let how = reading(&tiff_of(&picture(20, 10), Some(&icc)), None, FilmArg::Slide).unwrap();
    assert!(matches!(&how, Reading::Profile(n) if n.contains("Adobe")) && how.to_string().contains("are lost"), "{how:?}");
    let own = Profile::read(&icc, false).unwrap();
    let colors = [[0.5f32, 0.4, 0.3], [0.2, 0.25, 0.22], [0.02, 0.02, 0.02], [1.0, 1.0, 1.0]];
    let m = S::AdobeRgb.from_srgb();
    let data = colors.iter().flat_map(|c| m.map(|r| (S::AdobeRgb.encode((0..3).map(|k| r[k] * c[k]).sum()) * 65535.0).round() as u16)).flat_map(u16::to_le_bytes).collect();
    let img = linear(Image { width: 4, height: 1, color: ColorFormat::Rgb48, resolution: 0, data }, &how, Some(&own)).unwrap();
    for (got, want) in img.data.as_chunks::<2>().0.iter().map(|b| f32::from(u16::from_le_bytes(*b)) / 65535.0).zip(colors.as_flattened()) {
        assert!((S::Srgb.encode(got) - S::Srgb.encode(*want)).abs() < 0.0002, "{got} {want}");
    }
    // Gray ones too; one for something else is refused, unless told how to read.
    let slide = |b: &[u8], asked| reading(b, asked, FilmArg::Slide);
    assert_eq!(slide(&tiff_of(&gray_of(&picture(20, 10)), Some(&crate::icc::gray_srgb())), None).unwrap(), Reading::Srgb);
    let wrong = tiff_of(&gray_of(&picture(20, 10)), Some(&icc));
    assert!(slide(&wrong, None).unwrap_err().to_string().contains("--profile"));
    assert_eq!(slide(&wrong, Some(ProfileArg::Srgb)).unwrap(), Reading::Srgb);
    assert!(slide(&tiff_of(&picture(20, 10), Some(b"not a profile")), None).unwrap_err().to_string().contains("cannot be read"));
}

/// 16 bits without a profile are asked for; linear ones go through as they are.
#[test]
fn sixteen_bits_are_not_guessed() {
    let deep = Image { width: 2, height: 1, color: ColorFormat::Gray16, resolution: 0, data: vec![0x34, 0x12, 0xff, 0xff] };
    let file = tiff_of(&deep, None);
    assert!(reading(&file, None, FilmArg::Slide).unwrap_err().to_string().contains("--profile linear"));
    assert_eq!(linear(deep.clone(), &reading(&file, Some(ProfileArg::Linear), FilmArg::Slide).unwrap(), None).unwrap().data, deep.data);
    assert_ne!(linear(deep.clone(), &Reading::Srgb, None).unwrap().data, deep.data);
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
    assert!(apart(&exported(&d.join("mixed"), 2), &Image { data: decoded(&std::fs::read(&g).unwrap()).unwrap().data.iter().flat_map(|&v| [v; 3]).collect(), ..color.clone() }) <= 1);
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
    let own = decoded(&std::fs::read(d.join("a.jpg")).unwrap()).unwrap();
    assert!(apart(&exported(&roll, 8), &own) <= 1);
    // One of its scans is not imported into it.
    let done = import(&args(&[roll.join("vuescan-0007.tif")], &roll), &Stderr).unwrap();
    assert!(done.scans.is_empty() && done.failed[0].1.contains("a folder of their own"));
}

/// The film is the whole roll's: neither goes into a roll of the other.
#[test]
fn positives_and_negatives_do_not_mix() {
    let d = tmp_dir("import-mix");
    let a = d.join("a.jpg");
    std::fs::write(&a, jpeg_of(&picture(180, 120), None, None)).unwrap();
    let of = |film: FilmArg, dir: &str| ImportArgs { film, ..args(std::slice::from_ref(&a), &d.join(dir)) };
    import(&of(FilmArg::Color, "negatives"), &Stderr).unwrap();
    import(&of(FilmArg::Slide, "slides"), &Stderr).unwrap();
    let e = import(&of(FilmArg::Slide, "negatives"), &Stderr).unwrap_err().to_string();
    assert!(e.contains("a roll of negatives"), "{e}");
    let e = import(&of(FilmArg::Bw, "slides"), &Stderr).unwrap_err().to_string();
    assert!(e.contains("a roll of slides"), "{e}");
}

/// A color negative of plenka's own, as `picture` seen through an orange mask:
/// linear, 16 bits; `contrast`: its range of densities.
fn negative(w: u32, h: u32, contrast: f32) -> Image {
    let base = [0.8f32, 0.42, 0.24];
    let data = picture(w, h).data.iter().enumerate().flat_map(|(i, &v)| ((base[i % 3] * 10f32.powf(-contrast * f32::from(v) / 255.0) * 65535.0) as u16).to_le_bytes()).collect();
    Image { width: w, height: h, color: ColorFormat::Rgb48, resolution: 0, data }
}

/// `img`'s values through `f`, 16 bits.
fn through(img: &Image, f: impl Fn(f32) -> f32) -> Image {
    let data = img.data.as_chunks::<2>().0.iter().flat_map(|b| ((f(f32::from(u16::from_le_bytes(*b)) / 65535.0) * 65535.0).round() as u16).to_le_bytes()).collect();
    Image { data, ..img.clone() }
}

fn furthest(a: &Image, b: &Image) -> u16 {
    a.data.as_chunks::<2>().0.iter().zip(b.data.as_chunks::<2>().0).map(|(a, b)| u16::from_le_bytes(*a).abs_diff(u16::from_le_bytes(*b))).max().unwrap()
}

/// A negative is read by its tones alone, its channels as the scanner made them:
/// linear, or by the curve of a profile; the roll is then plenka's as any other.
#[test]
fn a_negative_keeps_its_channels() {
    use plenka_filmscan::color::Space as S;
    let d = tmp_dir("import-negative");
    let img = negative(360, 240, 1.2);
    let files = [("1.tif", tiff_of(&img, None)), ("2.tif", tiff_of(&through(&img, |v| S::AdobeRgb.encode(v)), Some(&crate::icc::rgb(S::AdobeRgb)))), ("3.tif", tiff_of(&through(&img, |v| S::Srgb.encode(v)), Some(&crate::icc::srgb())))];
    let paths: Vec<PathBuf> = files.iter().map(|(n, b)| {
        std::fs::write(d.join(n), b).unwrap();
        d.join(n)
    }).collect();
    let roll = d.join("roll");
    let a = ImportArgs { film: FilmArg::Color, ..args(&[], &roll) };
    import(&ImportArgs { inputs: vec![paths[0].clone()], profile: Some(ProfileArg::Linear), ..a.clone() }, &Stderr).unwrap();
    import(&ImportArgs { inputs: paths[1..].to_vec(), no_crop: true, ..a.clone() }, &Stderr).unwrap();
    for n in 1..=3 {
        let far = furthest(&tiff::read(&roll.join(format!("{n:02}.tiff"))).unwrap(), &img);
        assert!(far <= if n == 1 { 0 } else { 4 }, "{n}: {far}");
    }
    let file = SettingsFile::load(&roll.join(FILE_NAME)).unwrap();
    assert_eq!((file.roll.len(), file.roll[FRAME_SIZE].as_str()), (1, Some("135")));
    assert!(!file.frames.contains_key(&1) && file.frames[&3].len() == CUT.len());
    // Inverted: bright where the film is dense.
    let text = std::fs::read_to_string(roll.join(FILE_NAME)).unwrap();
    std::fs::write(roll.join(FILE_NAME), format!("rotate = \"0\"\n{text}")).unwrap();
    let out = exported(&roll, 3);
    let row = |y: usize| out.data[y * out.width as usize * 3..][..30].iter().map(|&v| u32::from(v)).sum::<u32>();
    assert!(row(out.height as usize - 5) > row(5));
}

/// The fourth channel of 16 bits is the infrared of a scan, turned as it is; not
/// that of black and white film, nor one said to be transparency.
#[test]
fn the_fourth_channel_is_the_infrared() {
    let d = tmp_dir("import-infrared");
    let img = negative(180, 120, 1.2);
    let ir = |i: usize| (30_000 + i % 20_000) as u16;
    let four: Vec<u8> = img.data.chunks(6).enumerate().flat_map(|(i, p)| [p, &ir(i).to_le_bytes()].concat()).collect();
    let file = |extra: Option<u16>, bits: u16, data: &[u8]| crate::tiff::tests::four_channels(180, 120, bits, extra, 3, data);
    std::fs::write(d.join("raw.tif"), file(None, 16, &four)).unwrap();
    std::fs::write(d.join("alpha.tif"), file(Some(2), 16, &four)).unwrap();
    let a = ImportArgs { film: FilmArg::Color, profile: Some(ProfileArg::Linear), ..args(&[d.join("raw.tif")], &d.join("roll")) };
    let done = import(&a, &Stderr).unwrap();
    let scan = &done.scans[0].1;
    assert_eq!(furthest(&tiff::read(scan).unwrap(), &upright(img, 3)), 0);
    let got = tiff::read(&ir_path(scan)).unwrap();
    assert_eq!((got.color, got.data[..2].to_vec()), (ColorFormat::Gray16, ir(180 * 120 - 1).to_le_bytes().to_vec()));
    let none = |a: ImportArgs| {
        let done = import(&ImportArgs { again: true, ..a }, &Stderr).unwrap();
        assert!(!done.scans.is_empty() && !ir_path(&done.scans[0].1).exists());
    };
    none(ImportArgs { no_ir: true, ..a.clone() });
    none(ImportArgs { inputs: vec![d.join("alpha.tif")], ..a.clone() });
    // Black and white: one channel, whatever the color of the base.
    none(ImportArgs { film: FilmArg::Bw, output: d.join("bw"), ..a });
    assert_eq!(tiff::samples(&d.join("bw/01.tiff")).unwrap(), 1);
    // Such a scan is a negative, whether its mask shows or not.
    std::fs::write(d.join("raw.tif"), file(None, 16, &vec![0x80; four.len()])).unwrap();
    assert_eq!(Source::open(&d.join("raw.tif")).unwrap().preview(50).unwrap().1, FilmArg::Color);
    // 8 bits have no infrared.
    assert_eq!(tiff::picture_head(&file(None, 8, &four)).unwrap().fourth, Some(tiff::Fourth::Transparency));
}

/// The film proposed, by its mask, and the picture shown upright.
#[test]
fn a_negative_is_seen_by_its_mask() {
    let d = tmp_dir("import-seen");
    let seen = |b: Vec<u8>| {
        std::fs::write(d.join("a"), b).unwrap();
        let s = Source::open(&d.join("a")).unwrap();
        (s.unread(), s.preview(90).unwrap())
    };
    let (unread, (img, film)) = seen(tiff_of(&negative(360, 240, 0.4), None));
    assert!(unread && film == FilmArg::Color && (img.width, img.height, img.color) == (90, 60, ColorFormat::Rgb24));
    let (unread, (img, film)) = seen(jpeg_of(&picture(360, 240), Some(exif(false, &[(274, 6)])), None));
    assert!(!unread && film == FilmArg::Slide && (img.width, img.height) == (60, 90));
    assert_eq!(seen(tiff_of(&gray_of(&picture(40, 20)), None)).1.1, FilmArg::Slide);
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
    // What a scan taken away left is not taken for a new one's.
    std::fs::write(roll.join("03-ir.tiff"), "x").unwrap();
    assert_eq!((again.scans.len(), again.known.len()), (0, 3));
    assert_eq!(numbers(&import(&ImportArgs { again: true, ..a.clone() }, &Stderr).unwrap()), [4, 5, 6]);
    assert!(run(&a, &Stderr).unwrap_err().to_string().starts_with("1 picture could"));
    assert!(import(&args(&[d.join("roll")], &d.join("none")), &Stderr).is_ok());
    assert!(import(&args(&[d.join("nowhere.jpg")], &roll), &Stderr).unwrap().failed.len() == 1);
}

/// Stopped, it keeps whole what is written, and says so.
#[test]
fn stopped_on_the_way() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    /// Asks to stop once that many pictures were begun.
    struct After(usize, AtomicUsize);
    impl Report for After {
        fn event(&self, e: Event<'_>) {
            if let Event::Import { index, count } = e {
                assert!(index < count);
                self.1.fetch_add(1, Ordering::Relaxed);
            }
        }
        fn cancelled(&self) -> bool {
            self.1.load(Ordering::Relaxed) >= self.0
        }
    }
    let d = tmp_dir("import-stopped");
    let paths: Vec<PathBuf> = (0..3).map(|k| d.join(format!("{k}.tif"))).collect();
    for (k, p) in paths.iter().enumerate() {
        let mut img = picture(180, 120);
        img.data[0] = k as u8;
        std::fs::write(p, tiff_of(&img, None)).unwrap();
    }
    let a = args(&paths, &d.join("roll"));
    let done = import(&a, &After(0, AtomicUsize::new(0))).unwrap();
    assert!(done.stopped && done.scans.is_empty() && !d.join("roll").exists());
    let done = import(&a, &After(1, AtomicUsize::new(0))).unwrap();
    assert!(done.stopped && numbers(&done) == [1] && roll_scans(&d.join("roll")).len() == 1);
    // Taken up again: the others alone. The command says it was stopped.
    assert!(super::run(&a, &After(1, AtomicUsize::new(0))).unwrap_err().is::<crate::progress::Cancelled>());
    assert_eq!(numbers(&import(&a, &Stderr).unwrap()), [3]);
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
        Source::open(&d.join("a.tif"))?.asked(&d.join("roll"), a).map(|f| f.dpi)
    };
    let a = args(&[], &d);
    assert_eq!(look(300, &a).unwrap(), 508);
    let none = ImportArgs { frame_size: None, ..a.clone() };
    assert_eq!(look(1200, &none).unwrap(), 1200);
    // What the file says, when it is near what the format gives.
    let raw = ImportArgs { frame_size: FrameSize::parse("15x10").ok(), ..a.clone() };
    assert_eq!((look(1200, &raw).unwrap(), look(2400, &raw).unwrap()), (1200, 1219));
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
    let d = tmp_dir("import-damaged");
    assert!(read(&d).unwrap_err().to_string().contains("not a file"));
    // A small file that says it is huge.
    let mut huge = jpeg_of(&picture(48, 32), None, None);
    let at = huge.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
    huge[at + 5..at + 9].fill(0xf0);
    assert!(decoded(&huge).is_err_and(|e| e.to_string().contains("larger than the file")));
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
            if let Ok(h) = Head::of(&d)
                && let Ok((img, _)) = decode(&d, &h)
            {
                let own = h.profile.as_deref().and_then(|p| p.as_ref().ok());
                let how = if own.is_some() { Reading::Profile(String::new()) } else { Reading::Srgb };
                let _ = linear(upright(img, h.orientation), &how, own);
            }
        }
    }
}

/// A profile's matrix applied here gives what `moxcms` does, within its 14 bits (the shadows show them; ours are
/// checked closer in [`a_profile_is_followed`]);
/// a profile that is a table goes through it, and has no curves for a negative.
#[test]
fn a_matrix_as_the_library_applies_it() {
    let img = picture(256, 64);
    for (name, icc) in [("Adobe", moxcms::ColorProfile::new_adobe_rgb()), ("P3", moxcms::ColorProfile::new_display_p3())] {
        let mut icc = icc;
        icc.cicp = None;
        let p = Profile::read(&icc.encode().unwrap(), false).unwrap();
        assert!(p.apart() && !p.srgb, "{name}");
        let ours = linear(img.clone(), &Reading::Profile(String::new()), Some(&p)).unwrap();
        let to = moxcms::ColorProfile::new_srgb();
        let t = icc.create_transform_f32(moxcms::Layout::Rgb, &to, moxcms::Layout::Rgb, Default::default()).unwrap();
        let v: Vec<f32> = img.data.iter().map(|&v| f32::from(v) / 255.0).collect();
        let mut theirs = vec![0.0; v.len()];
        t.transform(&v, &mut theirs).unwrap();
        for (a, b) in ours.data.as_chunks::<2>().0.iter().zip(theirs) {
            let a = Space::Srgb.encode(f32::from(u16::from_le_bytes(*a)) / 65535.0);
            assert!((a - b).abs() < 0.005, "{name}: {a} {b}");
        }
    }
}

/// One channel's curve gone, a profile is of no use to a picture; what is wrong in
/// one never stops the program.
#[test]
fn damaged_profiles_do_not_panic() {
    let mut lame = moxcms::ColorProfile::new_srgb();
    (lame.red_trc, lame.cicp) = (None, None);
    assert!(Profile::read(&lame.encode().unwrap(), false).is_err());
    let img = picture(16, 8);
    let icc = [crate::icc::srgb(), crate::icc::rgb(Space::AdobeRgb), moxcms::ColorProfile::new_display_p3().encode().unwrap()];
    let mut seed = 0x9e37_79b9u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize
    };
    for _ in 0..500 {
        for icc in &icc {
            let mut d = icc.clone();
            for _ in 0..1 + next() % 4 {
                let at = next() % d.len();
                d[at] = [0, 0xff, 0x7f, 0x80, next() as u8][next() % 5];
            }
            d.truncate(if next() % 8 == 0 { next() % d.len() } else { d.len() });
            if let Ok(p) = Profile::read(&d, false) {
                let _ = linear(img.clone(), &Reading::Profile(String::new()), Some(&p));
                let _ = p.apart().then(|| linear(img.clone(), &Reading::Curve(String::new()), Some(&p)));
            }
        }
    }
}

/// What a camera adds after a JPEG's end, or a small copy in it, does not make it
/// one cut short; nor is one that is taken for whole.
#[test]
fn a_jpeg_to_its_end() {
    let copy = jpeg_of(&picture(16, 16), None, None);
    let file = jpeg_of(&picture(64, 48), Some(copy), None);
    assert!(whole(&file).is_ok());
    assert!(whole(&[&file[..], b"a film \xff\xda\x00\x04 and more"].concat()).is_ok());
    for n in 0..file.len() {
        assert!(whole(&file[..n]).is_err(), "{n}");
    }
}

/// Gray made color and back, in both depths, past what a thread takes at once.
#[test]
fn channels_there_and_back() {
    let gray = gray_of(&picture(300, 200));
    let deep = Image { color: ColorFormat::Gray16, data: gray.data.iter().flat_map(|&v| [v, v / 2]).collect(), ..gray.clone() };
    for img in [gray, deep] {
        let color = channels(img.clone(), false, false).unwrap();
        assert_eq!(color.data.len(), 3 * img.data.len());
        assert_eq!(channels(color.clone(), true, false).unwrap().data, img.data);
        // A tint is no gray, unless it is black and white film's.
        let bytes = img.color.bytes_per_pixel() as usize;
        let mut tinted = color;
        let n = tinted.data.len();
        tinted.data[n - 3 * bytes..n - 2 * bytes].fill(0);
        tinted.data[n - bytes..].fill(0xff);
        assert!(channels(tinted.clone(), true, false).is_err());
        assert_eq!(channels(tinted, true, true).unwrap().data, img.data);
    }
}

/// The settings of a scan that could not be written go; those there before stay.
#[test]
fn settings_of_a_scan_not_written() {
    let d = tmp_dir("import-taken-back");
    std::fs::write(d.join(FILE_NAME), "exposure = 0.5\n\n[frames.2]\nexposure = 1.0\n").unwrap();
    let a = args(&[d.join("a.jpg")], &d);
    let mut roll = Roll::open(&d, &a).unwrap();
    let before = roll.settings.frames.clone();
    roll.settle(1, &a).unwrap();
    assert!(std::fs::read_to_string(d.join(FILE_NAME)).unwrap().contains("[frames.1]"));
    roll.take_back(before).unwrap();
    let after = std::fs::read_to_string(d.join(FILE_NAME)).unwrap();
    assert!(!after.contains("[frames.1]") && after.contains("[frames.2]"), "{after}");
}

/// The resolution of a JPEG without EXIF, per inch or per centimetre.
#[test]
fn a_jpeg_s_own_density() {
    let mut file = jpeg_of(&picture(16, 16), None, None);
    assert_eq!(&file[6..11], b"JFIF\0");
    for (unit, said, dpi) in [(1, 1200u16, 1200), (2, 1000, 2540), (0, 1, 0)] {
        file[13] = unit;
        file[14..16].copy_from_slice(&said.to_be_bytes());
        assert_eq!(Head::of(&file).unwrap().dpi, dpi, "unit {unit}");
    }
}

/// Four channels of 8 bits: a transparency, left out. And 8 bits said linear.
#[test]
fn four_channels_of_8_bits() {
    let img = picture(300, 200);
    let four: Vec<u8> = img.data.as_chunks::<3>().0.iter().flat_map(|&[r, g, b]| [r, g, b, 7]).collect();
    let file = crate::tiff::tests::four_channels(300, 200, 8, None, 1, &four);
    let (rgb, fourth) = decode(&file, &Head::of(&file).unwrap()).unwrap();
    assert!(rgb.data == img.data && fourth.is_none());
    let light = linear(rgb, &Reading::Linear, None).unwrap();
    assert!(light.data.as_chunks::<2>().0.iter().zip(&img.data).all(|(a, &b)| u16::from_le_bytes(*a) == u16::from(b) * 257));
}

/// A curve met at each of its values gives those of the encoding undone.
#[test]
fn srgb_undone_at_every_value() {
    let img = Image { width: 65536, height: 1, color: ColorFormat::Gray16, resolution: 0, data: (0..=65535u16).flat_map(u16::to_le_bytes).collect() };
    let light = linear(img, &Reading::Srgb, None).unwrap();
    for (v, a) in light.data.as_chunks::<2>().0.iter().enumerate() {
        let want = (Space::Srgb.decode(v as f32 / 65535.0) * 65535.0).round() as u16;
        assert_eq!(u16::from_le_bytes(*a), want, "{v}");
    }
}

/// Times of the steps: `cargo test --release -p plenka-roll import_speed -- --ignored --nocapture`.
#[test]
#[ignore]
fn import_speed() {
    let (w, h) = (6000, 4000);
    let small = picture(w, h);
    let deep = Image { color: ColorFormat::Rgb48, data: small.data.iter().flat_map(|&v| (u16::from(v) * 257).to_le_bytes()).collect(), ..small.clone() };
    let adobe = crate::icc::rgb(plenka_filmscan::color::Space::AdobeRgb);
    let own = Profile::read(&adobe, false).unwrap();
    let (jpeg, tif) = (jpeg_of(&small, None, None), tiff_of(&deep, None));
    let time = |name: &str, f: &mut dyn FnMut()| {
        f();
        let best = (0..5).map(|_| { let t = std::time::Instant::now(); f(); t.elapsed().as_secs_f64() * 1000.0 }).fold(f64::MAX, f64::min);
        println!("{name:<28} {best:8.1} ms");
    };
    time("crc of 144 MB", &mut || assert_ne!(crc32fast::hash(&deep.data), 0));
    time("whole (JPEG)", &mut || drop(whole(&jpeg)));
    time("head (JPEG)", &mut || drop(Head::of(&jpeg)));
    time("decode JPEG", &mut || drop(decoded(&jpeg)));
    time("decode TIFF", &mut || drop(decoded(&tif)));
    for o in [3, 6] {
        time(&format!("clone and upright {o}, 8 bits"), &mut || drop(upright(small.clone(), o)));
        time(&format!("clone and upright {o}, 16 bits"), &mut || drop(upright(deep.clone(), o)));
    }
    time("clone alone, 16 bits", &mut || drop(std::hint::black_box(deep.clone())));
    time("linear, sRGB 8 bits", &mut || drop(linear(small.clone(), &Reading::Srgb, None)));
    time("linear, sRGB 16 bits", &mut || drop(linear(deep.clone(), &Reading::Srgb, None)));
    time("linear, linear 16 bits", &mut || drop(linear(deep.clone(), &Reading::Linear, None)));
    time("linear, Curve 16 bits", &mut || drop(linear(deep.clone(), &Reading::Curve("".into()), Some(&own))));
    time("linear, Profile 8 bits", &mut || drop(linear(small.clone(), &Reading::Profile("".into()), Some(&own))));
    time("linear, Profile 16 bits", &mut || drop(linear(deep.clone(), &Reading::Profile("".into()), Some(&own))));
    let gray = Image { color: ColorFormat::Gray16, data: deep.data[..deep.data.len() / 3].to_vec(), ..deep.clone() };
    time("gray to color", &mut || drop(channels(gray.clone(), false, false)));
    let as_color = channels(gray.clone(), false, false).unwrap();
    time("color to gray, checked", &mut || drop(channels(as_color.clone(), true, false)));
    time("reduced", &mut || drop(reduced(&deep, 160)));
    time("reading of a profile", &mut || drop(Profile::read(&adobe, false)));
    let four: Vec<u8> = deep.data.chunks(6).flat_map(|p| [p, &[1, 2]].concat()).collect();
    let four = crate::tiff::tests::four_channels(w, h, 16, None, 1, &four);
    time("decode 4 channels, plain", &mut || drop(decoded(&four)));
    let d = tmp_dir("import-speed");
    let img = linear(deep.clone(), &Reading::Srgb, None).unwrap();
    time("write the scan", &mut || crate::output::write_scan(&img, &ScanMeta::default(), Compression::Lossless, &d.join("x.tiff")).unwrap());
}

/// Times of a raw file's steps, on the files `PLENKA_RAWS` lists (`:` between them):
/// `cargo test --release -p plenka-roll raw_speed -- --ignored --nocapture`.
#[test]
#[ignore]
fn raw_speed() {
    let files = std::env::var("PLENKA_RAWS").unwrap_or_default();
    for f in files.split(':').filter(|f| !f.is_empty()) {
        let d = std::fs::read(f).unwrap();
        let head = Head::of(&d).unwrap();
        let time = |name: &str, f: &mut dyn FnMut()| {
            let best = (0..7).map(|_| { let t = std::time::Instant::now(); f(); t.elapsed().as_secs_f64() * 1000.0 }).fold(f64::MAX, f64::min);
            println!("  {name:<10} {best:8.1} ms");
        };
        println!("{} x {}", head.size.0, head.size.1);
        time("head", &mut || drop(Head::of(&d)));
        time("levels", &mut || drop(raw::levels(&d)));
        time("decode", &mut || drop(raw::decode(&d, &head, Some(raw::Negative { gain: 1.0, gray: false }))));
    }
}

/// A camera's DNG of the mosaic `v` (RGGB, black 600, white 15520), a thumbnail first,
/// as cameras write it.
fn dng(w: u32, h: u32, v: &[u16], edit: impl Fn(&mut Vec<(u16, u16, u32, u32)>)) -> Vec<u8> {
    dng_of(w, h, v, None, edit)
}

/// The same, exposed for `time`, a fraction of a second.
pub(crate) fn dng_of(w: u32, h: u32, v: &[u16], time: Option<(u32, u32)>, edit: impl Fn(&mut Vec<(u16, u16, u32, u32)>)) -> Vec<u8> {
    let mut d = b"II\x2a\0\0\0\0\0".to_vec();
    let put = |d: &mut Vec<u8>, b: &[u8]| {
        let at = d.len() as u32;
        d.extend(b);
        d.resize(d.len().next_multiple_of(4), 0);
        at
    };
    let small = put(&mut d, &[90; 16 * 12 * 3]);
    let pixels = put(&mut d, &v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>());
    let eights = put(&mut d, &[8, 0, 8, 0, 8, 0]);
    let (make, model) = (put(&mut d, b"NIKON CORPORATION\0"), put(&mut d, b"NIKON D750\0"));
    let date = put(&mut d, b"2022:11:01 20:01:19\0");
    let matrix: Vec<u8> = [9020i32, -2890, -715, -4535, 12436, 2348, -934, 1919, 7086].iter().flat_map(|v| [v.to_le_bytes(), 10_000i32.to_le_bytes()].concat()).collect();
    let matrix = put(&mut d, &matrix);
    let neutral = put(&mut d, &[1u32, 2, 1, 1, 2, 3].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>());
    let directory = |d: &mut Vec<u8>, mut tags: Vec<(u16, u16, u32, u32)>| {
        tags.sort();
        let at = d.len() as u32;
        d.extend((tags.len() as u16).to_le_bytes());
        for (tag, kind, count, v) in tags {
            d.extend([&tag.to_le_bytes()[..], &kind.to_le_bytes(), &count.to_le_bytes(), &v.to_le_bytes()].concat());
        }
        d.extend([0; 6]);
        at
    };
    let mut tags = vec![(254, 4, 1, 0), (256, 4, 1, w), (257, 4, 1, h), (258, 3, 1, 16), (259, 3, 1, 1), (262, 3, 1, 32803), (273, 4, 1, pixels), (277, 3, 1, 1), (278, 4, 1, h), (279, 4, 1, w * h * 2), (33421, 3, 2, 2 | 2 << 16), (33422, 1, 4, 0x0201_0100), (50714, 3, 1, 600), (50717, 3, 1, 15520)];
    edit(&mut tags);
    let raw = directory(&mut d, tags);
    let time = time.map(|(n, of)| put(&mut d, &[n.to_le_bytes(), of.to_le_bytes()].concat()));
    let mut first = vec![(254, 4, 1, 1), (256, 4, 1, 16), (257, 4, 1, 12), (258, 3, 3, eights), (259, 3, 1, 1), (262, 3, 1, 2), (271, 2, 18, make), (272, 2, 11, model), (273, 4, 1, small), (274, 3, 1, 6), (277, 3, 1, 3), (278, 4, 1, 12), (279, 4, 1, 16 * 12 * 3), (330, 4, 1, raw), (36867, 2, 20, date), (50706, 1, 4, 0x0401), (50721, 10, 9, matrix), (50728, 5, 3, neutral), (50778, 3, 1, 21)];
    first.extend(time.map(|t| (33434, 5, 1, t)));
    let first = directory(&mut d, first);
    d[4..8].copy_from_slice(&first.to_le_bytes());
    d
}

/// The sensor's values of light `f` (0 to 1) at each pixel.
pub(crate) fn sensor(w: u32, h: u32, f: impl Fn(u32, u32) -> [f32; 3]) -> Vec<u16> {
    (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| (600.0 + 14920.0 * f(x, y)[[0, 1, 1, 2][(x % 2 + 2 * (y % 2)) as usize]]).round().min(16383.0) as u16).collect()
}

/// A camera's raw file of light `v` everywhere, exposed for `time`.
pub(super) fn a_raw(path: &Path, v: f32, time: (u32, u32)) {
    std::fs::write(path, dng_of(64, 48, &sensor(64, 48, |_, _| [v; 3]), Some(time), |_| ())).unwrap();
}

pub(super) fn raw_args(input: &Path, output: &Path, film: FilmArg) -> ImportArgs {
    ImportArgs { film, frame_size: None, resolution: Some(2400), ..args(&[input.to_path_buf()], output) }
}

fn pixel(img: &Image, x: u32, y: u32) -> [f32; 3] {
    let at = ((y * img.width + x) * 6) as usize;
    std::array::from_fn(|c| f32::from(u16::from_le_bytes([img.data[at + 2 * c], img.data[at + 2 * c + 1]])) / 65535.0)
}

#[test]
fn a_camera_raw_becomes_a_scan() {
    let d = tmp_dir("import-raw");
    let light = [0.2, 0.4, 0.3];
    let file = d.join("DSC_1.NEF");
    std::fs::write(&file, dng(64, 48, &sensor(64, 48, |_, _| light), |_| ())).unwrap();
    // Its JPEG, written by the camera, is left out.
    std::fs::write(d.join("DSC_1.JPG"), jpeg_of(&picture(64, 48), None, None)).unwrap();
    assert_eq!(pictures(std::slice::from_ref(&d)).unwrap(), std::slice::from_ref(&file));

    let s = Source::open(&file).unwrap();
    assert!(s.camera() && !s.unread());
    // The whole sensor, not the thumbnail, nor turned as the camera was.
    assert_eq!(s.size(), (64, 48));
    let into = d.join("roll");
    let a = ImportArgs { keep_raw: true, ..raw_args(&file, &into, FilmArg::Color) };
    assert_eq!(import(&a, &Stderr).unwrap().scans.len(), 1);
    let scan = into.join("01.tiff");
    let img = tiff::read(&scan).unwrap();
    // A negative's channels are the sensor's.
    for (x, y) in [(0, 0), (31, 20), (63, 47)] {
        assert!(pixel(&img, x, y).iter().zip(light).all(|(a, b)| (a - b).abs() < 2e-4), "{:?}", pixel(&img, x, y));
    }
    let meta = tiff::read_meta(&scan).unwrap();
    assert_eq!((meta.scanner.as_deref(), meta.date.as_deref()), (Some("Nikon D750"), Some("2022:11:01 20:01:19")));

    // What is kept is the frame's, and gives the same scan.
    let kept = into.join("01-raw.dng");
    assert_eq!(crate::files::frame_files(&scan), [scan.clone(), kept.clone()]);
    let again = d.join("again");
    import(&raw_args(&kept, &again, FilmArg::Color), &Stderr).unwrap();
    assert_eq!(tiff::read(&again.join("01.tiff")).unwrap().data, img.data);
}

/// A slide is balanced as the camera says: its gray is gray.
#[test]
fn a_raw_slide_has_the_cameras_colors() {
    let d = tmp_dir("import-raw-slide");
    let file = d.join("a.dng");
    // The neutral of `dng`: a half, 1, two thirds.
    std::fs::write(&file, dng(64, 48, &sensor(64, 48, |_, _| [0.2, 0.4, 0.4 * 2.0 / 3.0]), |_| ())).unwrap();
    import(&raw_args(&file, &d.join("roll"), FilmArg::Slide), &Stderr).unwrap();
    let p = pixel(&tiff::read(&d.join("roll/01.tiff")).unwrap(), 30, 20);
    assert!(p.iter().all(|v| (v - 0.4).abs() < 1e-3), "{p:?}");
}

/// A Fujifilm's filters, wherever the picture begins on the sensor; and the DNG kept gives
/// the same scan.
#[test]
fn a_raw_of_an_x_trans() {
    const P: [[usize; 6]; 6] = [[1, 1, 0, 1, 1, 2], [1, 1, 2, 1, 1, 0], [2, 0, 1, 0, 2, 1], [1, 1, 2, 1, 1, 0], [1, 1, 0, 1, 1, 2], [0, 2, 1, 2, 0, 1]];
    let d = tmp_dir("import-x-trans");
    let (w, h) = (90u32, 66u32);
    // The filters' tag tells them from the active area: 4 rows down, 1 column in.
    let v: Vec<u16> = (0..w * h).map(|k| (k % w, k / w)).map(|(x, y)| 600 + (14920.0 * [0.2, 0.4, 0.3][P[(y as usize + 2) % 6][(x as usize + 5) % 6]]) as u16).collect();
    let tag: Vec<u8> = (0..36).map(|k| P[k / 6][k % 6] as u8).collect();
    let mut file = dng(w, h, &v, |t| {
        t.retain(|t| !matches!(t.0, 33421 | 33422));
        t.extend([(33421, 3, 2, 6 | 6 << 16), (33422, 1, 36, 8), (50829, 4, 4, 44)]);
    });
    // Over the thumbnail, which nothing reads.
    file[8..44].copy_from_slice(&tag);
    file[44..60].copy_from_slice(&[4u32, 1, h, w].map(u32::to_le_bytes).concat());
    let head = Head::of(&file).unwrap();
    let made = raw::decode(&file, &head, None).unwrap().image;
    assert_eq!((made.width, made.height), (w - 1, h - 4));
    for p in made.data.as_chunks::<6>().0 {
        let p: [f32; 3] = std::array::from_fn(|c| f32::from(u16::from_le_bytes([p[2 * c], p[2 * c + 1]])) / 65535.0);
        assert!(p.iter().zip([0.2, 0.4, 0.3]).all(|(a, b)| (a - b).abs() < 1e-3), "{p:?}");
    }
    let kept = d.join("kept.dng");
    raw::keep(&file, "x.dng", &kept).unwrap();
    let kept = std::fs::read(kept).unwrap();
    let again = raw::decode(&kept, &Head::of(&kept).unwrap(), None).unwrap().image;
    assert!(again.data == made.data);
}

/// A DNG's values may be stored by a curve, which rawler gives without applying it.
#[test]
fn a_raw_stored_by_a_curve_is_linear_again() {
    // Every value means 8060, half way from the black to the white.
    let file = dng(90, 66, &sensor(90, 66, |_, _| [0.1, 0.2, 0.3]), |t| t.push((50712, 3, 2, 8060 | 8060 << 16)));
    let made = raw::decode(&file, &Head::of(&file).unwrap(), None).unwrap().image;
    for p in made.data.as_chunks::<2>().0 {
        assert!((f32::from(u16::from_le_bytes(*p)) / 65535.0 - 0.5).abs() < 1e-3);
    }
}

/// The dark holder is cut off, a dense part of the picture is not.
#[test]
fn the_holder_around_the_film_is_cut_off() {
    let d = tmp_dir("import-raw-holder");
    let size = |name: &str, f: &dyn Fn(u32, u32) -> f32| {
        let path = d.join(name);
        std::fs::write(&path, dng(900, 600, &sensor(900, 600, |x, y| [f(x, y) / 2.0, f(x, y), f(x, y) * 0.8]), |_| ())).unwrap();
        Source::open(&path).unwrap().size()
    };
    let (w, h) = size("6x6.dng", &|x, y| if (180..720).contains(&x) && (24..576).contains(&y) { 0.1 + 0.3 * ((x / 40 + y / 40) % 2) as f32 } else { 0.002 });
    assert!(w.abs_diff(540) <= 24 && h.abs_diff(552) <= 24, "{w} x {h}");
    // A sky that gets denser to the edge, no edge in it.
    assert_eq!(size("sky.dng", &|x, _| 0.4 * (0.004f32).powf(1.0 - x as f32 / 900.0)), (900, 600));
}

#[test]
fn film_that_saturates_the_camera_is_told() {
    let burnt = |base: f32| {
        // Bare light, saturated, along the top; film under it.
        let d = dng(400, 200, &sensor(400, 200, |x, y| if y < 40 { [0.7, 1.2, 1.1] } else if x < 200 { [base * 0.5, base, base * 0.9] } else { [0.05, 0.1, 0.09] }), |_| ());
        raw::decode(&d, &Head::of(&d).unwrap(), None).unwrap().burnt
    };
    assert_eq!(burnt(0.8), 0.0);
    assert!((burnt(1.05) - 0.4).abs() < 0.02, "{}", burnt(1.05));
}

#[test]
fn the_exposure_of_a_picture() {
    use crate::camera::Verdict;
    // Film whose base lets `base` through, dense in half of it; perforations of `light`.
    let of = |base: f32, light: f32| raw::levels(&dng_of(400, 200, &sensor(400, 200, |x, y| {
        let v = if y < 40 { light } else if x < 200 { base } else { base / 16.0 };
        [v * 0.5, v, v * 0.9]
    }), Some((1, 4)), |_| ())).unwrap();
    let l = of(0.7, 1.9);
    assert!((l.clear - 0.7f32.log2()).abs() < 0.15 && !l.burnt, "{}", l.clear);
    assert_eq!((l.verdict(0.0), l.exposure.unwrap().time), (Verdict::Right, (1, 4)));
    // Perforations that do not saturate cannot be told from the film.
    assert_eq!((l.light, of(0.3, 0.6).light), (true, false));
    assert!(matches!(of(0.1, 0.12).verdict(0.0), Verdict::Under(by) if (2.0..3.2).contains(&by)));
    assert_eq!(of(1.05, 1.9).verdict(0.0), Verdict::Burnt);
    // White everywhere.
    assert_eq!(of(40.0, 40.0).verdict(0.0), Verdict::Burnt);
}

#[test]
fn damaged_raws_are_refused_not_believed() {
    let v = sensor(64, 48, |x, y| [x as f32 / 64.0, y as f32 / 48.0, 0.5]);
    let good = dng(64, 48, &v, |_| ());
    // Sizes no file of this length holds; and filters that are not Bayer's.
    let huge = dng(64, 48, &v, |t| t.iter_mut().filter(|t| matches!(t.0, 256 | 257)).for_each(|t| t.3 = 400_000));
    assert!(format!("{:#}", Head::of(&huge).err().unwrap()).contains("larger than the file"));
    let other = dng(64, 48, &v, |t| t.iter_mut().filter(|t| t.0 == 33422).for_each(|t| t.3 = 0x0101_0100));
    assert!(Head::of(&other).is_err());
    assert!(Head::of(&good[..good.len() / 2]).is_err());
    // Bytes changed anywhere, by a fixed seed: an error or a picture, never a panic.
    let mut seed = 7u64;
    let mut next = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize
    };
    let tail = 64 * 48 * 2 + 16 * 12 * 3;
    for _ in 0..3000 {
        let mut d = good.clone();
        for _ in 0..1 + next() % 4 {
            let at = tail + next() % (d.len() - tail);
            d[at] = next() as u8;
        }
        if let Ok(h) = Head::of(&d) {
            let _ = (decode(&d, &h), raw::levels(&d));
        }
    }
}

/// The command: what cannot be read is told, and ends it as an error, the others imported.
#[test]
fn the_command_tells_what_it_did() {
    let d = tmp_dir("import-command");
    let from = d.join("card");
    std::fs::create_dir(&from).unwrap();
    a_raw(&from.join("1.NEF"), 0.4, (1, 2));
    let r = Lines::default();
    run(&raw_args(&from, &d.join("roll"), FilmArg::Color), &r).unwrap();
    assert!(r.text().contains("1.NEF -> 01.tiff"), "{}", r.text());
    std::fs::write(from.join("2.NEF"), "no picture").unwrap();
    let r = Lines::default();
    let a = ImportArgs { again: true, ..raw_args(&from, &d.join("roll"), FilmArg::Color) };
    assert!(run(&a, &r).is_err() && r.text().contains("2.NEF"), "{}", r.text());
    assert_eq!(roll_scans(&d.join("roll")).len(), 2);
    // A folder that is not there to watch.
    assert!(run(&ImportArgs { watch: true, ..raw_args(&d.join("none"), &d.join("roll"), FilmArg::Color) }, &r).is_err());
}

/// A scan that cannot be written leaves nothing beside it for the next one.
#[test]
#[cfg(unix)]
fn a_raw_kept_goes_with_its_scan() {
    let d = tmp_dir("import-kept");
    let into = d.join("roll");
    a_raw(&d.join("1.NEF"), 0.4, (1, 2));
    let a = ImportArgs { keep_raw: true, no_crop: true, ..raw_args(&d.join("1.NEF"), &into, FilmArg::Color) };
    import(&a, &Stderr).unwrap();
    a_raw(&d.join("2.NEF"), 0.3, (1, 2));
    // Its place is taken by a folder that a rename cannot replace.
    std::fs::create_dir_all(into.join("02.tiff/x")).unwrap();
    let done = import(&ImportArgs { inputs: vec![d.join("2.NEF")], ..a }, &Stderr);
    let made: Vec<String> = std::fs::read_dir(&into).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with("-raw.dng")).collect();
    let scans = done.map(|d| d.scans.len()).unwrap_or(0);
    assert_eq!(made.len(), 1 + scans, "{made:?}");
}

/// A scan that cannot be written leaves nothing of it: not its settings, which would be the next
/// one's, nor its raw file.
#[test]
fn a_scan_not_written_is_undone() {
    let d = tmp_dir("import-undone");
    let into = d.join("roll");
    a_raw(&d.join("1.NEF"), 0.4, (1, 2));
    import(&raw_args(&d.join("1.NEF"), &into, FilmArg::Color), &Stderr).unwrap();
    assert!(!into.join(FILE_NAME).exists());
    a_raw(&d.join("2.NEF"), 0.3, (1, 2));
    // Kept whole, where the roll is cut: settings of its own.
    let a = ImportArgs { keep_raw: true, no_crop: true, ..raw_args(&d.join("2.NEF"), &into, FilmArg::Color) };
    let mut roll = Roll::open(&into, &a).unwrap();
    let found = Source::open(&d.join("2.NEF")).and_then(|s| s.asked(&into, &a)).unwrap();
    // Free when it is looked for, then taken by a folder that a rename cannot replace.
    let at = into.join("02.tiff");
    let looked = std::cell::Cell::new(false);
    let scan_of = |_| {
        if looked.replace(true) {
            std::fs::create_dir_all(at.join("x")).unwrap();
        }
        at.clone()
    };
    assert!(roll.add(&found, &a, false, &scan_of).is_err());
    // Written before it, then taken back.
    assert!(SettingsFile::load(&into.join(FILE_NAME)).unwrap().frames.is_empty());
    assert!(!raw_path(&at).exists());
}

/// What the camera lost is told of the picture, and of one that does not say its exposure.
#[test]
fn what_a_picture_lost_is_told() {
    let d = tmp_dir("import-lost");
    let (from, into) = (d.join("card"), d.join("roll"));
    std::fs::create_dir(&from).unwrap();
    // Film that saturates, under bare light; then one right, whose exposure is not said.
    let shot = |name: &str, base: f32, time| {
        let v = sensor(400, 200, |x, y| if y < 40 { [0.7, 1.2, 1.1] } else if x < 200 { [base * 0.5, base, base * 0.9] } else { [0.05, 0.1, 0.09] });
        std::fs::write(from.join(name), dng_of(400, 200, &v, time, |_| ())).unwrap();
    };
    shot("1.NEF", 1.05, Some((1, 4)));
    shot("2.NEF", 0.8, None);
    let told = Lines::default();
    let done = import(&raw_args(&from, &into, FilmArg::Color), &told).unwrap();
    let text = told.text();
    assert_eq!(done.saturated, [1], "{text}");
    assert!(text.contains("1.NEF: 40") && text.contains("film that saturates the camera"), "{text}");
    assert!(text.contains("2.NEF: it does not say how it was exposed"), "{text}");
}

/// The film a raw file seems to be: one hue, black and white; an orange base, a color negative.
#[test]
fn a_raw_is_seen_as_its_film() {
    let d = tmp_dir("import-raw-film");
    let film = |f: &dyn Fn(u32, u32) -> [f32; 3]| {
        let path = d.join("a.dng");
        std::fs::write(&path, dng(128, 96, &sensor(128, 96, f), |_| ())).unwrap();
        Source::open(&path).unwrap().preview(64).unwrap().1
    };
    // Balanced by `dng`'s neutral: a half, 1, two thirds.
    let light = |x: u32, y: u32| 0.1 + 0.6 * ((x / 16 + y / 16) % 4) as f32 / 4.0;
    assert_eq!(film(&|x, y| [0.5, 1.0, 0.667].map(|c| c * light(x, y))), FilmArg::Bw);
    assert_eq!(film(&|x, y| if x < 64 { [0.3 * light(x, y), 0.1, 0.2] } else { [0.05, 0.5 * light(x, y), 0.4] }), FilmArg::Slide);
}

/// Decoding the user's own raws, where they are.
#[test]
#[ignore = "needs captures/nef"]
fn the_captured_raws_are_read() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../captures/nef/2022-XXX-003");
    for p in pictures(&[dir]).unwrap() {
        let s = Source::open(&p).unwrap();
        let (_, film) = s.preview(120).unwrap();
        assert_eq!(film, FilmArg::Bw, "{}", p.display());
        assert!(s.size().0.abs_diff(3810) < 40 && s.size().1.abs_diff(3804) < 40, "{:?}", s.size());
    }
}

#[test]
fn frames_exposed_otherwise_are_brought_to_the_shortest() {
    let d = tmp_dir("import-exposures");
    let (from, into) = (d.join("card"), d.join("roll"));
    std::fs::create_dir(&from).unwrap();
    // The same film, at 1/3 of a second, at 1/30 (0.314 and 1/32 s really) and unsaid; bare light on its left.
    let film = [0.02, 0.04, 0.03];
    let shot = |name: &str, light: f32, time| {
        let v = sensor(64, 48, |x, _| if x < 16 { [1.2; 3] } else { film.map(|v| v * light) });
        std::fs::write(from.join(name), dng_of(64, 48, &v, time, |_| ())).unwrap();
    };
    shot("1.NEF", 10.079, Some((10, 30)));
    shot("2.NEF", 1.0, Some((10, 300)));
    let a = raw_args(&from, &into, FilmArg::Color);
    import(&a, &Stderr).unwrap();
    let scan = |n: u32| tiff::read(&into.join(format!("{n:02}.tiff"))).unwrap();
    for n in [1, 2] {
        let p = pixel(&scan(n), 40, 20);
        assert!(p.iter().zip(film).all(|(a, b)| (a / b - 1.0).abs() < 0.02), "{n}: {p:?}");
        // How bright what saturates is, nobody knows: white.
        assert_eq!(pixel(&scan(n), 4, 20), [1.0; 3]);
        assert_eq!(tiff::read_meta(&into.join(format!("{n:02}.tiff"))).unwrap().exposure.unwrap().time, (10, 300));
    }
    // Later ones, to the roll's: what goes past white is told.
    shot("3.NEF", 10.08, Some((10, 30)));
    shot("4.NEF", 20.0, Some((1, 256)));
    let told = Lines::default();
    import(&a, &told).unwrap();
    assert!((pixel(&scan(3), 40, 20)[1] / film[1] - 1.0).abs() < 0.02);
    let told = told.0.lock().unwrap().join("\n");
    assert!(told.contains("4.NEF: exposed less than the roll's others") && !told.contains("3.NEF: exposed less"), "{told}");
    // A slide is shown as it was taken.
    let slides = d.join("slides");
    import(&raw_args(&from.join("1.NEF"), &slides, FilmArg::Slide), &Stderr).unwrap();
    assert_eq!(tiff::read_meta(&slides.join("01.tiff")).unwrap().exposure, None);
}

#[test]
fn black_and_white_film_that_saturates_one_color_is_recovered() {
    // Bare light along the top, clear film that fills the green alone, darker film.
    let film = |x: u32| if x < 100 { 1.3 } else { 0.02 + 0.8 * (x - 100) as f32 / 300.0 };
    let d = dng(400, 200, &sensor(400, 200, |x, y| if y < 40 { [1.2, 2.4, 2.0] } else { [0.5, 1.0, 0.8].map(|v| v * film(x)) }), |_| ());
    let head = Head::of(&d).unwrap();
    let made = |gray| raw::decode(&d, &head, Some(raw::Negative { gain: 0.5, gray })).unwrap().image;
    let (bw, color) = (made(true), made(false));
    assert!((pixel(&bw, 50, 120)[1] - 0.65).abs() < 0.01, "{:?}", pixel(&bw, 50, 120));
    // Color film's channels are not alike: what is lost is.
    assert!((0.49..0.54).contains(&pixel(&color, 50, 120)[1]), "{:?}", pixel(&color, 50, 120));
    for img in [bw, color] {
        assert!((pixel(&img, 250, 120)[1] - 0.21).abs() < 0.01, "{:?}", pixel(&img, 250, 120));
        // The bare light stays white: it is not the film's base.
        assert_eq!(pixel(&img, 50, 10), [1.0; 3]);
    }
}

/// What a camera says of itself is the scan's alone: a positive speaks of the picture's own
/// camera and exposure, those of the roll's information.
#[test]
fn a_positive_says_nothing_of_the_camera_that_scanned() {
    let d = tmp_dir("import-silent");
    let (file, roll) = (d.join("DSC_1.NEF"), d.join("roll"));
    std::fs::write(&file, dng_of(200, 150, &sensor(200, 150, |x, _| [0.05 + x as f32 / 400.0; 3]), Some((1, 60)), |_| ())).unwrap();
    import(&raw_args(&file, &roll, FilmArg::Color), &Stderr).unwrap();
    std::fs::write(roll.join("roll.toml"), "camera = \"Leica M6\"\n").unwrap();
    let has = |p: &Path, s: &str| std::fs::read(p).unwrap().windows(s.len()).any(|w| w.eq_ignore_ascii_case(s.as_bytes()));
    let scan = roll.join("01.tiff");
    assert!(has(&scan, "Nikon") && has(&scan, "DSC_1") && has(&scan, "2022:11:01"));
    for format in ["tiff", "jpeg", "dng"] {
        use clap::Parser;
        let options = ["x", "in", "-o", "out", "--format", format];
        let a = crate::testcli::Convert::parse_from(options).convert;
        let given = crate::settings_file::Layer::given(&<crate::testcli::Convert as clap::CommandFactory>::command().get_matches_from(options));
        let out = roll.join(format!("{format}/"));
        let files = crate::convert::ConvertFiles { inputs: vec![scan.clone()], output: Some(out.clone()), no_ice: false, film: None };
        crate::convert::convert_files(files, &a, &given, &crate::library::Library::default(), &Stderr).unwrap();
        let made: Vec<PathBuf> = std::fs::read_dir(&out).unwrap().map(|e| e.unwrap().path()).collect();
        assert_eq!(made.len(), 1, "{made:?}");
        for word in ["Nikon", "D750", "DSC_1", "2022:11:01", "2022-11-01"] {
            assert!(!has(&made[0], word), "{format}: {word}");
        }
        assert!(has(&made[0], "Leica"), "{format}");
        // Nor its exposure.
        assert_eq!(tiff::read_meta(&made[0]).ok().and_then(|m| m.exposure), None, "{format}");
    }
}

#[test]
fn exposures_are_compared_by_their_real_values() {
    let e = |time, aperture, iso| Exposure { time, aperture, iso };
    let f8 = (80, 10);
    let near = |a: Exposure, b: Exposure, stops: f64| assert!((a.gain(&b).log2() - stops).abs() < 1e-9, "{a} {b}: {}", a.gain(&b).log2());
    near(e((1, 60), f8, 100), e((1, 1), f8, 100), 6.0);
    near(e((1, 1), (11, 1), 100), e((1, 1), f8, 100), 1.0);
    near(e((1, 1), f8, 320), e((1, 1), f8, 100), -5.0 / 3.0);
    // Halves of a stop, and a time counted by hand.
    near(e((1, 45), f8, 100), e((1, 1), f8, 100), 5.5);
    near(e((10, 13), f8, 100), e((10, 20), f8, 100), -2.0 / 3.0);
    // What is not said is as in the others.
    near(e((1, 2), (0, 0), 0), e((1, 1), (0, 0), 0), 1.0);
    assert_eq!(e((1, 60), f8, 100).to_string(), "1/60 s, f/8, ISO 100");
    assert_eq!(e((13, 10), (0, 0), 0).to_string(), "1.3 s");
    assert!(!e((1, 0), f8, 100).is_real() && !e((0, 1), f8, 100).is_real());
}

#[test]
fn the_resolution_is_measured_on_the_pictures_edges() {
    let d = tmp_dir("import-edges");
    let (from, into) = (d.join("card"), d.join("roll"));
    std::fs::create_dir(&from).unwrap();
    // 36 x 24 mm of picture on 1440 x 960 pixels, 1016 dpi, clear film around it.
    let (w, h) = (1600u32, 1068u32);
    for n in 0..3u32 {
        let v = sensor(w, h, |x, y| {
            let inside = (80..1520).contains(&x) && (54..1014).contains(&y);
            let v = if inside { 0.15 + 0.1 * ((x + 97 * n) as f32 / 90.0).sin() * (y as f32 / 70.0).cos() } else { 0.7 };
            [v * 0.6, v, v * 0.8]
        });
        std::fs::write(from.join(format!("{n}.NEF")), dng(w, h, &v, |_| ())).unwrap();
    }
    let a = ImportArgs { frame_size: FrameSize::parse("135").ok(), resolution: None, ..raw_args(&from, &into, FilmArg::Bw) };
    import(&a, &Stderr).unwrap();
    let dpi = |n: u32| tiff::dpi(&into.join(format!("{n:02}.tiff"))).unwrap();
    assert!(dpi(1).abs_diff(1016) < 12 && dpi(2) == dpi(1) && dpi(3) == dpi(1), "{}", dpi(1));
    // One more, alone: the roll's.
    std::fs::write(from.join("9.NEF"), dng(w, h, &sensor(w, h, |_, _| [0.3; 3]), |_| ())).unwrap();
    import(&a, &Stderr).unwrap();
    assert_eq!(dpi(4), dpi(1));
}

/// A camera without filters, or a raw file whose colors are made already: read as they are;
/// any other number of values a pixel is refused.
#[test]
fn raws_without_a_mosaic() {
    let (w, h) = (90u32, 66u32);
    let of = |photometric: u32, a_pixel: u32, v: &[u16]| {
        let mut d = dng(w, h, v, |t| {
            t.retain(|t| !matches!(t.0, 258 | 262 | 277 | 279 | 33421 | 33422 | 50714));
            // Their bits and their blacks over the thumbnail, which nothing reads.
            let bits = if a_pixel == 1 { (258, 3, 1, 16) } else { (258, 3, a_pixel, 8) };
            let blacks = if a_pixel == 3 { (50714, 3, 3, 16) } else { (50714, 3, a_pixel, 600 | 600 << 16) };
            t.extend([bits, blacks, (262, 3, 1, photometric), (277, 3, 1, a_pixel), (279, 4, 1, w * h * 2 * a_pixel)]);
        });
        d[8..16].copy_from_slice(&[16, 0, 16, 0, 16, 0, 16, 0]);
        d[16..22].copy_from_slice(&[600u16; 3].map(u16::to_le_bytes).concat());
        d
    };
    let value = |light: f32| (600.0 + 14920.0 * light).round() as u16;
    let words = |d: &[u8]| d.as_chunks::<2>().0.iter().map(|b| f32::from(u16::from_le_bytes(*b)) / 65535.0).collect::<Vec<_>>();
    let gain = Some(raw::Negative { gain: 0.5, gray: true });
    for photometric in [1, 34892] {
        let d = of(photometric, 1, &vec![value(0.4); (w * h) as usize]);
        let head = Head::of(&d).unwrap();
        let made = raw::decode(&d, &head, None).unwrap().image;
        assert_eq!((made.width, made.height, made.color), (w, h, ColorFormat::Gray16));
        assert!(words(&made.data).iter().all(|v| (v - 0.4).abs() < 1e-3));
        assert!(words(&raw::decode(&d, &head, gain).unwrap().image.data).iter().all(|v| (v - 0.2).abs() < 1e-3));
    }
    let light = [0.2, 0.4, 0.3];
    let d = of(34892, 3, &light.map(value).repeat((w * h) as usize));
    let made = raw::decode(&d, &Head::of(&d).unwrap(), None).unwrap().image;
    assert_eq!(made.color, ColorFormat::Rgb48);
    assert!(words(&made.data).as_chunks::<3>().0.iter().all(|p| p.iter().zip(light).all(|(a, b)| (a - b).abs() < 1e-3)));
    let d = of(34892, 2, &vec![value(0.4); (2 * w * h) as usize]);
    let e = Head::of(&d).and_then(|head| raw::decode(&d, &head, None)).err().expect("refused").to_string();
    assert!(e.contains("a raw file of 2 values a pixel"), "{e}");
}
