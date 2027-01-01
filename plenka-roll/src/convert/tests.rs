// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

use super::*;
use crate::progress::Stderr;
use crate::testutil::tmp_dir;
use crate::imageops::plane;
use crate::recipes::{Recipe, Recipes};
use crate::signatures::{Signature, Signatures};
use crate::settings::{ColorSpaceArg, CropArg};
use plenka_drivers::esci::job::{ColorFormat, Image};

/// Conversion settings as the command line gives them.
/// The positive of frame `n` of the scans in `d` by the default name
/// (no roll number: the folder's name), in `out`.
fn positive(d: &Path, out: &Path, n: u32) -> PathBuf {
    out.join(format!("{}-{n:02}.tiff", d.canonicalize().unwrap().file_name().unwrap().to_string_lossy()))
}

fn args(extra: &[&str]) -> ConvertArgs {
    use clap::Parser;
    // The synthetic frames have no film border and no up; --crop and
    // --rotate have their own tests.
    let mut a = vec!["plenka", "in.tiff", "-o", "out.tiff", "--crop", "none"];
    if !extra.contains(&"--rotate") {
        a.extend_from_slice(&["--rotate", "0"]);
    }
    a.extend_from_slice(extra);
    crate::testcli::Convert::try_parse_from(a).unwrap().convert
}


fn save(img: &Image, path: &Path) {
    tiff::write(std::fs::File::create(path).unwrap(), img).unwrap();
}

pub(crate) fn image16(w: u32, h: u32, spp: usize, f: impl Fn(u32, u32, usize) -> f32) -> Image {
    let mut data = Vec::new();
    for y in 0..h {
        for x in 0..w {
            for c in 0..spp {
                data.extend_from_slice(&((f(x, y, c).clamp(0.0, 1.0) * 65535.0).round() as u16).to_le_bytes());
            }
        }
    }
    let color = if spp == 3 { ColorFormat::Rgb48 } else { ColorFormat::Gray16 };
    Image { width: w, height: h, color, resolution: 2400, data }
}

/// Transmission of a negative of a gray scene whose luminance rises
/// from 0.01 (left) to 1 (right), with a little texture; `base` per
/// channel, the layers' contrasts differ.
fn negative(x: u32, y: u32, c: usize, w: u32, exposure: f32) -> f32 {
    let base = [0.34, 0.23, 0.17][c];
    let gamma = [0.52, 0.6, 0.78][c];
    let tex = ((x * 7 + y * 13) % 11) as f32 / 11.0 * 0.05;
    let log_l = -2.0 + 2.0 * x as f32 / (w - 1) as f32 + tex + exposure;
    base * 10f32.powf(-(0.05 + gamma * (log_l + 2.0)))
}

fn luma(img: &Image, x: u32, y: u32) -> f32 {
    crate::imageops::to_gray(img).at(x as usize, y as usize)
}

#[test]
fn color_roll_with_infrared() {
    let d = tmp_dir("color");
    let (w, h) = (160, 100);
    // Frame 1 has a speck: opaque in every channel and in the infrared.
    let speck = |x: u32, y: u32| (40..44).contains(&x) && (50..54).contains(&y);
    let f1 = image16(w, h, 3, |x, y, c| if speck(x, y) { 0.0 } else { negative(x, y, c, w, 0.0) });
    let ir = image16(w, h, 1, |x, y, _| if speck(x, y) { 0.2 } else { 0.9 });
    let f2 = image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.3));
    save(&f1, &d.join("a.tiff"));
    save(&ir, &d.join("a-ir.tiff"));
    save(&f2, &d.join("b.tiff"));
    let frames = [
        RollFrame { input: d.join("a.tiff"), ir: Some(d.join("a-ir.tiff")), outputs: Output::of_args(&d.join("a-positive.tiff"), &ConvertArgs::default()), mask: None, args: None },
        RollFrame { input: d.join("b.tiff"), ir: None, outputs: Output::of_args(&d.join("b-positive.jpg"), &ConvertArgs::default()), mask: None, args: None },
    ];
    let dirt = convert_roll(&frames, &args(&["--rotate", "0,90"]), &crate::progress::Stderr).unwrap();
    assert!(matches!(dirt[0], Some(Dirt::Infrared(p)) if (p - 100.0 * 16.0 / (w * h) as f64).abs() < 1e-9), "{dirt:?}");
    assert!(dirt[1].is_none());

    let a = tiff::read(&d.join("a-positive.tiff")).unwrap();
    assert_eq!((a.width, a.height, a.color), (w, h, ColorFormat::Rgb48));
    // A positive: brighter scene, brighter output; the speck is gone.
    assert!(luma(&a, 150, 20) > luma(&a, 80, 20) && luma(&a, 80, 20) > luma(&a, 10, 20));
    let around = (luma(&a, 38, 52) + luma(&a, 46, 52)) / 2.0;
    assert!((luma(&a, 42, 52) - around).abs() < 0.05, "{} vs {around}", luma(&a, 42, 52));
    // Near-gray scene, gray positive.
    let p = crate::imageops::plane(&a, 0);
    let g = crate::imageops::plane(&a, 1);
    assert!((p[20 * w as usize + 80] - g[20 * w as usize + 80]).abs() < 0.05);

    let b = std::fs::read(d.join("b-positive.jpg")).unwrap();
    assert_eq!(&b[..2], &[0xFF, 0xD8], "JPEG from the file name");

    // A mask already found (scan-frames) is used as is: the infrared
    // pass is not read again, and nothing is measured.
    let mut known = vec![0u8; (w * h) as usize];
    known[52 * w as usize + 42] = 255;
    let again = [RollFrame { input: d.join("a.tiff"), ir: Some(d.join("missing-ir.tiff")), outputs: Output::of_args(&d.join("c.tiff"), &ConvertArgs::default()), mask: Some(known), args: None }];
    assert!(convert_roll(&again, &args(&[]), &crate::progress::Stderr).unwrap()[0].is_none());

    // A color film base is one transmission per channel.
    let err = convert_roll(&frames, &args(&["--base", "0.3"]), &crate::progress::Stderr).unwrap_err();
    assert!(err.to_string().contains("r,g,b"), "{err}");
    convert_roll(&frames[1..], &args(&["--base", "0.34,0.23,0.17"]), &crate::progress::Stderr).unwrap();
}

/// FNV-1a 64, written out here so the hashes below never depend on
/// Rust's own hashers.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// Golden test: the pixels of a synthetic roll's positives. A refactor
/// must leave these hashes alone. Update them only for an intended
/// rendering change, after checking it on the rolls in `captures/`
/// (see CLAUDE.md). Linux only: the system's maths library (`powf`,
/// `exp`…) differs in the last bit elsewhere, which moves a few
/// encoded values; the conversion still runs everywhere.
#[test]
fn rendering_is_unchanged() {
    let d = tmp_dir("golden");
    let (w, h) = (160, 100);
    let speck = |x: u32, y: u32| (40..44).contains(&x) && (50..54).contains(&y);
    save(&image16(w, h, 3, |x, y, c| if speck(x, y) { 0.0 } else { negative(x, y, c, w, 0.0) }), &d.join("a.tiff"));
    save(&image16(w, h, 1, |x, y, _| if speck(x, y) { 0.2 } else { 0.9 }), &d.join("a-ir.tiff"));
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.3)), &d.join("b.tiff"));
    let bw_speck = |x: u32, y: u32| (60..63).contains(&x) && (40..43).contains(&y);
    save(&image16(w, h, 1, |x, y, _| if bw_speck(x, y) { 0.0005 } else { negative(x, y, 1, w, 0.0) }), &d.join("bw.tiff"));

    let frame = |name: &str, ir: bool, out: &str| RollFrame {
        input: d.join(name),
        ir: ir.then(|| d.join("a-ir.tiff")),
        outputs: Output::of_args(&d.join(out), &ConvertArgs::default()),
        mask: None,
        args: None,
    };
    // Positives under their own names: the negatives stay for the DNGs.
    let color = |ext: &str| [frame("a.tiff", true, &format!("a-pos.{ext}")), frame("b.tiff", false, &format!("b-pos.{ext}"))];
    convert_roll(&color("tiff"), &args(&["--rotate", "0,90", "--black", "0.0002,0.0003,0.0004"]), &crate::progress::Stderr).unwrap();
    convert_roll(&color("dng"), &args(&[]), &crate::progress::Stderr).unwrap();
    convert_roll(&[frame("bw.tiff", false, "bw-pos.tiff")], &args(&["--dust", "--mirror", "--exposure", "0.5"]), &crate::progress::Stderr).unwrap();

    let hashes: Vec<(&str, u64)> = ["a-pos.tiff", "b-pos.tiff", "a-pos.dng", "b-pos.dng", "bw-pos.tiff"]
        .into_iter()
        .map(|n| (n, fnv1a(&tiff::read(&d.join(n)).unwrap().data)))
        .collect();
    if cfg!(target_os = "linux") {
        assert_eq!(hashes, GOLDEN, "the rendering changed");
    }
}

const GOLDEN: [(&str, u64); 5] = [
    ("a-pos.tiff", 0xbadb659c03872f2a),
    ("b-pos.tiff", 0xa9bf34233cfde11d),
    ("a-pos.dng", 0x67bcf374264f9867),
    ("b-pos.dng", 0xfe97d9e59b853e3e),
    ("bw-pos.tiff", 0x9adf6eb534318937),
];

/// The roll exported by its recipes, each into its folder of the roll:
/// sizes, formats and color spaces of their own, the contact sheet at
/// the roll's root; recipes that would write one file refused.
#[test]
fn a_roll_exported_by_its_recipes() {
        let d = tmp_dir("recipes-export");
    let (w, h) = (240, 160);
    for n in ["01", "02"] {
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join(format!("{n}.tiff")));
    }
    std::fs::write(d.join(crate::roll::FILE_NAME), "number = \"2026-06\"\n").unwrap();
    std::fs::write(d.join("plenka.toml"), "crop = \"none\"\nrotate = \"0\"\nexport = [\"web\", \"tirages\", \"raw\"]\ncontact-sheet = true\n").unwrap();
    let recipes = Recipes {
        list: vec![
            Recipe { folder: "jpeg-120".into(), size: Some(120), ..Recipe::new("web", OutFormat::Jpeg) },
            Recipe { color_space: ColorSpaceArg::AdobeRgb, bits: 8, ..Recipe::new("tirages", OutFormat::Tiff) },
            Recipe { file_name: Some("{number}-{frame}-raw".into()), ..Recipe::new("raw", OutFormat::Dng) },
        ],
        default: vec!["web".into()],
    };
    convert_files(ConvertFiles { inputs: vec![d.to_path_buf()], output: None, no_ice: true, film: None }, &args(&[]), &Layer::default(), &Library { recipes: recipes.clone(), ..Library::default() }, &Stderr).unwrap();
    // The JPEG's size, from its frame header (SOF0).
    let jpeg = std::fs::read(d.join("jpeg-120/2026-06-01.jpg")).unwrap();
    let sof = jpeg.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap();
    let be = |i: usize| u16::from_be_bytes([jpeg[sof + i], jpeg[sof + i + 1]]);
    assert_eq!((be(7), be(5)), (120, 80));
    let print = tiff::read(&d.join("tirages/2026-06-02.tiff")).unwrap();
    assert_eq!((print.width, print.color), (w, ColorFormat::Rgb24));
    assert!(d.join("raw/2026-06-01-raw.dng").exists() && d.join("2026-06-contact.pdf").exists());
    // Its own space: the Adobe RGB print differs from an sRGB one.
    let srgb = Recipes { list: vec![Recipe { folder: "srgb".into(), ..recipes.list[1].clone() }], default: vec!["tirages".into()] };
    let mut srgb = srgb;
    srgb.list[0].color_space = ColorSpaceArg::Srgb;
    let given = Layer::given(&<crate::testcli::Convert as clap::CommandFactory>::command().try_get_matches_from(["plenka", "x", "-o", "y", "--export", "tirages"]).unwrap());
    convert_files(ConvertFiles { inputs: vec![d.to_path_buf()], output: None, no_ice: true, film: None }, &args(&[]), &given, &Library { recipes: srgb.clone(), ..Library::default() }, &Stderr).unwrap();
    assert_ne!(tiff::read(&d.join("srgb/2026-06-02.tiff")).unwrap().data, print.data);
    // --export with -o: into -o's folder.
    let out = d.join("out");
    std::fs::create_dir(&out).unwrap();
    convert_files(ConvertFiles { inputs: vec![d.to_path_buf()], output: Some(out.clone()), no_ice: true, film: None }, &args(&[]), &given, &Library { recipes: recipes.clone(), ..Library::default() }, &Stderr).unwrap();
    assert!(out.join("tirages/2026-06-01.tiff").exists());
    // Two recipes into one file; an unknown recipe.
    let twice = Recipes { list: vec![Recipe::new("a", OutFormat::Tiff), Recipe { folder: "a".into(), ..Recipe::new("b", OutFormat::Tiff) }], default: vec!["a".into(), "b".into()] };
    std::fs::write(d.join("plenka.toml"), "crop = \"none\"\nrotate = \"0\"\n").unwrap();
    let err = format!("{:#}", convert_files(ConvertFiles { inputs: vec![d.to_path_buf()], output: None, no_ice: true, film: None }, &args(&[]), &Layer::default(), &Library { recipes: twice.clone(), ..Library::default() }, &Stderr).unwrap_err());
    assert!(err.contains("two recipes write this file"), "{err}");
    let err = format!("{:#}", convert_files(ConvertFiles { inputs: vec![d.to_path_buf()], output: None, no_ice: true, film: None }, &args(&[]), &given, &Library { recipes: twice.clone(), ..Library::default() }, &Stderr).unwrap_err());
    assert!(err.contains("no export recipe named \"tirages\""), "{err}");
}

/// A recipe that signs by itself (0.4.0's), one that does not, a DNG; a frame that is not
/// signed, `--signature` with recipes and with `-o`.
#[test]
fn positives_are_signed_by_the_recipes_that_ask() {
    let d = tmp_dir("signed");
    let (w, h) = (240, 160);
    for n in ["01", "02"] {
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join(format!("{n}.tiff")));
    }
    std::fs::write(d.join(crate::roll::FILE_NAME), "author = \"Jo\"\n").unwrap();
    std::fs::write(d.join("plenka.toml"), "crop = \"none\"\nrotate = \"0\"\nexport = [\"web\", \"tirages\", \"raw\"]\n[frames.2]\nsignature = \"none\"\n").unwrap();
    let recipes = Recipes {
        list: vec![Recipe { signature: Some("small".into()), ..Recipe::new("web", OutFormat::Tiff) }, Recipe::new("tirages", OutFormat::Tiff), Recipe::new("raw", OutFormat::Dng)],
        default: vec!["web".into()],
    };
    let red = Signature { size: 20.0, color: crate::signatures::Ink::Rgb([255, 0, 0]), shadow: false, opacity: 100.0, ..Signature::new("small") };
    let corner = Signature { name: "corner".into(), anchor: (-1, -1), ..red.clone() };
    let signatures = Signatures { list: vec![red, corner], dir: d.to_path_buf() };
    let run = |output: Option<PathBuf>, flags: &[&str]| {
        let line = [&["plenka", "x", "-o", "y"], flags].concat();
        let given = Layer::given(&<crate::testcli::Convert as clap::CommandFactory>::command().try_get_matches_from(line).unwrap());
        convert_files(ConvertFiles { inputs: vec![d.to_path_buf()], output, no_ice: true, film: None }, &args(&[]), &given, &Library { recipes: recipes.clone(), signatures: signatures.clone(), ..Library::default() }, &Stderr)
    };
    let data = |p: &str| tiff::read(&d.join(p)).unwrap().data;
    // The rows that differ from the unsigned print.
    let signed = |p: &str, plain: &str| {
        let (a, b) = (data(p), data(plain));
        let row = a.len() / h as usize;
        (0..h as usize).filter(|y| a[y * row..][..row] != b[y * row..][..row]).collect::<Vec<_>>()
    };
    let name = files::folder_name(&d.join("01.tiff"));
    run(None, &[]).unwrap();
    let rows = signed(&format!("web/{name}-01.tiff"), &format!("tirages/{name}-01.tiff"));
    assert!(!rows.is_empty() && rows[0] > 100, "{rows:?}");
    assert_eq!(signed(&format!("web/{name}-02.tiff"), &format!("tirages/{name}-02.tiff")), [0usize; 0]);
    assert!(d.join(format!("raw/{name}-01.dng")).exists());
    // Another one in its place, on that recipe alone.
    run(None, &["--signature", "corner", "--signature-on", "web"]).unwrap();
    let rows = signed(&format!("web/{name}-01.tiff"), &format!("tirages/{name}-01.tiff"));
    assert!(!rows.is_empty() && rows[rows.len() - 1] < 60, "{rows:?}");
    // Without recipes: signed as told, frame 2 still not.
    let out = d.join("out");
    std::fs::create_dir(&out).unwrap();
    run(Some(out.clone()), &["--signature", "small"]).unwrap();
    assert!(!signed(&format!("out/{name}-01.tiff"), &format!("tirages/{name}-01.tiff")).is_empty());
    assert!(signed(&format!("out/{name}-02.tiff"), &format!("tirages/{name}-02.tiff")).is_empty());
    let err = format!("{:#}", run(None, &["--signature", "x"]).unwrap_err());
    assert!(err.contains("no signature named \"x\""), "{err}");
    // What the recipes decide is not taken silently; with -o it is.
    for flags in [&["--format", "jpeg"][..], &["--resize", "80"], &["--compression", "none"], &["--export", "web", "--jpeg-quality", "50"]] {
        let err = format!("{:#}", run(None, flags).unwrap_err());
        assert!(err.contains("would do nothing here") && err.contains(flags[flags.len() - 2]), "{err}");
    }
    run(Some(out.clone()), &["--compression", "none"]).unwrap();
}

/// The roll's signature and border, a frame's own, on every file or on
/// those of the recipes named; asked on the command line too, or for nothing.
#[test]
fn the_roll_s_signature_and_border_on_its_files() {
    let d = tmp_dir("dressed");
    let (w, h) = (240, 160);
    for n in ["01", "02", "03"] {
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join(format!("{n}.tiff")));
    }
    let settings = |more: &str| std::fs::write(d.join("plenka.toml"), format!("crop = \"none\"\nrotate = \"0\"\nname = \"{{frame}}\"\n{more}")).unwrap();
    let recipe = |name: &str| Recipe::new(name, OutFormat::Tiff);
    let recipes = Recipes {
        list: vec![recipe("both"), recipe("bare"), Recipe::new("raw", OutFormat::Dng), Recipe { ratio: Some((1.0, 1.0)), ..recipe("square") }],
        default: ["both", "bare", "raw", "square"].map(String::from).to_vec(),
    };
    let small = Signature { text: "Proof".into(), size: 20.0, ..Signature::new("small") };
    let library = Library { recipes, signatures: Signatures { list: vec![small], dir: d.to_path_buf() }, ..Library::default() };
    let run = |output: Option<PathBuf>, flags: &[&str]| {
        let lines = crate::progress::tests::Recorder::default();
        let line = [&["plenka", "x", "-o", "y"], flags].concat();
        let given = Layer::given(&<crate::testcli::Convert as clap::CommandFactory>::command().try_get_matches_from(line).unwrap());
        convert_files(ConvertFiles { inputs: vec![d.to_path_buf()], output, no_ice: true, film: None }, &args(flags), &given, &library, &lines).map(|_| lines.lines.borrow().join("\n"))
    };
    let read = |p: &str| tiff::read(&d.join(p)).unwrap();
    let size = |p: &str| (read(p).width, read(p).height);
    // By default, nothing: the same files, but the ratio's.
    settings("");
    run(None, &[]).unwrap();
    let bytes = |p: &str| std::fs::read(d.join(p)).unwrap();
    assert_eq!(bytes("both/01.tiff"), bytes("bare/01.tiff"));
    assert_eq!(size("square/01.tiff"), (240, 240));
    assert_eq!(read("square/01.tiff").data[..6], [255; 6]);
    let (bare, raw) = (bytes("bare/01.tiff"), bytes("raw/01.dng"));
    // The roll's; frame 2 its own border and no signature, frame 3 none.
    settings("signature = \"small\"\nborder = \"Black line on white\"\n");
    run(None, &[]).unwrap();
    assert_eq!(bytes("both/01.tiff"), bytes("bare/01.tiff"));
    assert_eq!((size("bare/01.tiff"), bytes("raw/01.dng")), ((266, 186), raw.clone()));
    settings("signature = \"small\"\nsignature-on = [\"both\"]\nborder = \"Black line on white\"\nborder-on = [\"both\", \"square\"]\n[frames.2]\nsignature = \"none\"\nborder = 10\n[frames.3]\nborder = \"none\"\n");
    run(None, &[]).unwrap();
    assert_eq!((size("both/01.tiff"), size("both/02.tiff"), size("both/03.tiff")), ((266, 186), (272, 192), (240, 160)));
    assert_eq!((size("square/01.tiff"), size("square/02.tiff"), size("square/03.tiff")), ((266, 266), (272, 272), (240, 240)));
    assert_eq!((bytes("bare/01.tiff"), bytes("raw/01.dng")), (bare.clone(), raw));
    assert_ne!(read("both/03.tiff").data, read("bare/03.tiff").data);
    // Over the roll's, not over a frame's.
    run(None, &["--border", "none", "--signature", "none"]).unwrap();
    assert_eq!((bytes("both/01.tiff"), size("both/02.tiff")), (bare, (272, 192)));
    // With -o, no recipe says no; the roll's leaves a DNG alone.
    std::fs::create_dir(d.join("out")).unwrap();
    run(Some(d.join("out")), &[]).unwrap();
    assert_eq!((size("out/01.tiff"), size("out/03.tiff")), ((266, 186), (240, 160)));
    run(Some(d.join("out")), &["--format", "dng"]).unwrap();
    // Told: what goes on no file; refused: a border that is not there.
    let told = run(None, &["--export", "raw", "--border", "5", "--signature", "small"]).unwrap();
    assert!(told.contains("--border does nothing here") && told.contains("--signature signs nothing here"), "{told}");
    let err = format!("{:#}", run(None, &["--border", "gone"]).unwrap_err());
    assert!(err.contains("no border named \"gone\""), "{err}");
    let err = format!("{:#}", run(None, &["--border-on", "gone"]).unwrap_err());
    assert!(err.contains("border-on") && err.contains("no export recipe named"), "{err}");
    // By recipes that have none too: a name mistyped is told.
    for (flag, why) in [("--border", "no border named"), ("--signature", "no signature named")] {
        let err = format!("{:#}", run(None, &["--export", "raw", flag, "gone"]).unwrap_err());
        assert!(err.contains(why), "{err}");
    }
    settings("border = \"gone\"\n");
    let err = format!("{:#}", run(None, &[]).unwrap_err());
    assert!(err.contains("recipe both") && err.contains("no border named \"gone\""), "{err}");
    run(None, &["--export", "raw"]).unwrap();
}

#[test]
fn convert_files_names_and_skips() {
    let d = tmp_dir("files");
    let (w, h) = (120, 80);
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
    save(&image16(w, h, 1, |_, _, _| 0.9), &d.join("a-ir.tiff"));
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.2)), &d.join("b.tiff"));
    save(&image16(w, h, 3, |_, _, _| 0.5), &d.join("b-positive.tiff"));
    let out = d.join("out");
    std::fs::create_dir(&out).unwrap();
    let inputs: Vec<PathBuf> = ["a.tiff", "a-ir.tiff", "b.tiff", "b-positive.tiff"].iter().map(|n| d.join(n)).collect();
    // Several inputs need a directory.
    let err = convert_files(ConvertFiles { inputs: inputs.clone(), output: Some(d.join("one.tiff")), no_ice: false, film: None }, &args(&[]), &Layer::default(), &Library::default(), &crate::progress::Stderr).unwrap_err();
    assert!(err.to_string().contains("directory"), "{err}");
    // The infrared pass and an earlier positive are not inputs; the
    // positives are named after the roll's number.
    std::fs::write(d.join(crate::roll::FILE_NAME), "number = \"2026-06\"\n").unwrap();
    convert_files(ConvertFiles { inputs: inputs.clone(), output: Some(out.clone()), no_ice: false, film: None }, &args(&["--format", "jpeg"]), &Layer::default(), &Library::default(), &crate::progress::Stderr).unwrap();
    let names = || {
        let mut names: Vec<String> = std::fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    };
    assert_eq!(names(), ["2026-06-01.jpg", "2026-06-02.jpg"]);
    // A folder missing is created; a file's name says what it holds.
    let run = |inputs: &[&str], output: PathBuf| convert_files(ConvertFiles { inputs: inputs.iter().map(|n| d.join(n)).collect(), output: Some(output), no_ice: true, film: None }, &args(&[]), &Layer::default(), &Library::default(), &Stderr);
    run(&["a.tiff", "b.tiff"], d.join("new")).unwrap();
    run(&["a.tiff"], d.join("one/")).unwrap();
    assert!(d.join("new/2026-06-02.tiff").exists() && d.join("one").is_dir());
    let err = run(&["a.tiff"], d.join("a.png")).unwrap_err().to_string();
    assert!(err.contains(".tiff, .jpg or .dng") && !d.join("a.png").exists(), "{err}");
    // Named otherwise; the former names told of.
    use crate::testutil::Lines;
    let lines = Lines::default();
    convert_files(ConvertFiles { inputs: inputs.clone(), output: Some(out.clone()), no_ice: true, film: None }, &args(&["--name", "{scan}-positive"]), &Layer::default(), &Library::default(), &lines).unwrap();
    let older = |r: &Lines| r.0.lock().unwrap().iter().any(|l| l.contains("under their former names"));
    assert!(names().contains(&"a-positive.tiff".to_string()) && !older(&lines));
    // Written again: said.
    let lines = Lines::default();
    convert_files(ConvertFiles { inputs: inputs.clone(), output: Some(out.clone()), no_ice: true, film: None }, &args(&["--name", "{scan}-positive"]), &Layer::default(), &Library::default(), &lines).unwrap();
    assert!(lines.0.lock().unwrap().iter().any(|l| l.contains("note: replacing 2 files already in")));
    let lines = Lines::default();
    convert_files(ConvertFiles { inputs: inputs.clone(), output: Some(out.clone()), no_ice: true, film: None }, &args(&[]), &Layer::default(), &Library::default(), &lines).unwrap();
    assert!(older(&lines));
    // Refused: names that the roll would read as its scans, one name for all.
    let err = convert_files(ConvertFiles { inputs: inputs.clone(), output: Some(d.to_path_buf()), no_ice: true, film: None }, &args(&[]), &Layer::default(), &Library::default(), &Stderr).unwrap_err().to_string();
    assert!(err.contains("taken for a scan"), "{err}");
    let one = ConvertArgs { name: Some("{number}".into()), ..args(&[]) };
    let err = convert_files(ConvertFiles { inputs: vec![d.join("a.tiff"), d.join("b.tiff")], output: Some(out.clone()), no_ice: true, film: None }, &one, &Layer::default(), &Library::default(), &Stderr).unwrap_err().to_string();
    assert!(err.contains("two frames would be written"), "{err}");
    // One input: -o is the file.
    convert_files(ConvertFiles { inputs: vec![d.join("b.tiff")], output: Some(d.join("single.tiff")), no_ice: true, film: None }, &args(&[]), &Layer::default(), &Library::default(), &crate::progress::Stderr).unwrap();
    assert_eq!(tiff::read(&d.join("single.tiff")).unwrap().width, w);
}

#[test]
fn events_and_cancelling() {
    use crate::progress::{tests::Recorder, Cancelled, Pass};
    let d = tmp_dir("events");
    let (w, h) = (120, 80);
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.2)), &d.join("b.tiff"));
    let frames = |out: &str| -> Vec<RollFrame> {
        ["a", "b"].iter().map(|n| RollFrame { input: d.join(format!("{n}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}-{out}.tiff")), &ConvertArgs::default()), mask: None, args: None }).collect()
    };
    // Both passes go through the frames in order; each positive is
    // reported as the command line prints it.
    let rec = Recorder::default();
    convert_roll(&frames("all"), &args(&[]), &rec).unwrap();
    assert_eq!(*rec.frames.borrow(), [(Pass::Analysis, 0), (Pass::Analysis, 1), (Pass::Render, 0), (Pass::Render, 1)]);
    assert_eq!(rec.lines.borrow().iter().filter(|l| l.starts_with("  positive 120 x 80 px (Tiff)")).count(), 2);
    // Cancelled after the first frame: nothing is written.
    let rec = Recorder { stop_after: Some(1), ..Default::default() };
    let err = convert_roll(&frames("stopped"), &args(&[]), &rec).unwrap_err();
    assert!(err.downcast_ref::<Cancelled>().is_some(), "{err}");
    assert_eq!(*rec.frames.borrow(), [(Pass::Analysis, 0)]);
    assert!(!d.join("a-stopped.tiff").exists());
}

/// No positive nor contact sheet over a scan or an infrared pass, those
/// given or others of the roll, however the paths are written.
#[test]
fn scans_are_never_written_over() {
    let d = tmp_dir("over-scans");
    for n in ["01.tiff", "02.tiff", "01-ir.tiff", "02-ir.tiff", "IMG_a.tiff", "IMG_b.tiff"] {
        save(&image16(120, 80, 3, |x, y, c| negative(x, y, c, 120, 0.0)), &d.join(n));
    }
    std::fs::create_dir(d.join("sub")).unwrap();
    let read = || ["01.tiff", "02.tiff", "01-ir.tiff", "02-ir.tiff", "IMG_a.tiff", "IMG_b.tiff"].map(|n| std::fs::read(d.join(n)).unwrap());
    let before = read();
    let run = |inputs: &[&str], output: PathBuf, flags: &[&str]| {
        let job = ConvertFiles { inputs: inputs.iter().map(|n| d.join(n)).collect(), output: Some(output), no_ice: true, film: None };
        convert_files(job, &args(flags), &Layer::default(), &Library::default(), &Stderr)
    };
    let around = d.join("sub/..");
    for (inputs, output, flags) in [
        (&["01.tiff"][..], d.join("01.tiff"), &[][..]),
        (&["01.tiff"], around.join("01.tiff"), &[]),
        (&["01.tiff"], d.join("02.tiff"), &[]),
        (&["01.tiff"], d.join("01-ir.tiff"), &[]),
        (&["01.tiff"], d.join("02-ir.tiff"), &[]),
        (&["IMG_a.tiff"], around.join("IMG_a.tiff"), &[]),
        (&["IMG_a.tiff", "IMG_b.tiff"], around.join(""), &["--name", "{scan}"]),
        (&["01.tiff"], d.join("one.tiff"), &["--extra", "tiff:300"]),
        (&["01.tiff"], d.join("one.tiff"), &["--contact", d.join("01.tiff").to_str().unwrap()]),
    ] {
        let done = run(inputs, output.clone(), flags);
        assert!(read() == before, "{inputs:?} -> {}", output.display());
        let e = done.unwrap_err().to_string();
        assert!(e.contains("scan"), "{e}");
    }
    // Elsewhere, and written again there: as asked.
    for _ in 0..2 {
        run(&["01.tiff"], d.join("sub/02.tiff"), &[]).unwrap();
    }
    assert!(d.join("sub/02.tiff").exists() && read() == before);
}

/// A roll received with links in it: nothing outside its folder is written.
#[cfg(unix)]
#[test]
fn links_of_a_roll_are_not_followed_out_of_it() {
    use std::os::unix::fs::symlink;
    let tmp = tmp_dir("links");
    let (d, out) = (tmp.join("roll"), tmp.join("outside"));
    std::fs::create_dir_all(d.join("tiff")).unwrap();
    std::fs::create_dir(&out).unwrap();
    save(&image16(120, 80, 3, |x, y, c| negative(x, y, c, 120, 0.0)), &d.join("01.tiff"));
    let victim = out.join("victim");
    std::fs::write(&victim, "kept").unwrap();
    let run = || {
        let recipes = Recipes { list: vec![Recipe::new("tiff", OutFormat::Tiff)], default: vec!["tiff".into()] };
        convert_files(ConvertFiles { inputs: vec![d.clone()], output: None, no_ice: true, film: None }, &args(&[]), &Layer::default(), &Library { recipes, ..Library::default() }, &Stderr)
    };
    // A link at a positive's name: replaced by the positive.
    let positive = d.join("tiff/roll-01.tiff");
    symlink("../../outside/victim", &positive).unwrap();
    run().unwrap();
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "kept");
    assert!(!positive.is_symlink() && tiff::read(&positive).is_ok());
    // The export's folder a link out of the roll: refused.
    std::fs::remove_dir_all(d.join("tiff")).unwrap();
    symlink(&out, d.join("tiff")).unwrap();
    let e = format!("{:#}", run().unwrap_err());
    assert!(e.contains("outside") && std::fs::read_dir(&out).unwrap().count() == 1, "{e}");
    // Inside the roll, a link is a folder as another.
    std::fs::remove_file(d.join("tiff")).unwrap();
    std::fs::create_dir(d.join("prints")).unwrap();
    symlink("prints", d.join("tiff")).unwrap();
    run().unwrap();
    assert!(d.join("prints/roll-01.tiff").exists());
}

/// A preset on the command line writes what its values in the roll's file do,
/// with a settings file there or without.
#[test]
fn a_preset_converts_as_its_values_in_the_file() {
    let d = tmp_dir("preset");
    for (n, k) in [("r-01.tiff", 0.5), ("r-02.tiff", 0.4)] {
        save(&image16(120, 80, 3, |x, _, c| 0.01 + k * x as f32 / 120.0 / (1 + c) as f32), &d.join(n));
    }
    let preset: toml::Table = "contrast = 0.5\nsaturation = 0.4\nfilm-gamma = 0.7\n".parse().unwrap();
    let run = |to: &str, given: &Layer| {
        let out = d.join(to);
        std::fs::create_dir(&out).unwrap();
        convert_files(ConvertFiles { inputs: vec![d.join("r-01.tiff"), d.join("r-02.tiff")], output: Some(out.clone()), no_ice: true, film: None }, &args(&[]), given, &Library::default(), &Stderr).unwrap();
        [1, 2].map(|n| std::fs::read(positive(&d, &out, n)).unwrap())
    };
    let with = Layer::default().over_preset(preset.clone());
    let plain = run("plain", &Layer::default());
    let alone = run("alone", &with);
    std::fs::write(d.join("plenka.toml"), preset.to_string()).unwrap();
    let in_file = run("in-file", &Layer::default());
    assert!(alone == in_file && alone != plain);
    // Over the file's.
    std::fs::write(d.join("plenka.toml"), "contrast = -0.5\n").unwrap();
    assert!(run("over", &with) == in_file);
    assert_eq!(std::fs::read_to_string(d.join("plenka.toml")).unwrap(), "contrast = -0.5\n");
    let err = check_unconverted(&with).unwrap_err().to_string();
    assert!(err.starts_with("--preset would do nothing"), "{err}");
}

/// Slides, by the option or the roll's file: bright stays bright, and
/// the steps the interface takes give what is written.
#[test]
fn slides_are_not_inverted() {
    let d = tmp_dir("slides");
    let (w, h) = (120, 80);
    for (n, k) in [("r-01.tiff", 0.5), ("r-02.tiff", 0.4)] {
        save(&image16(w, h, 3, |x, _, c| 0.01 + k * x as f32 / w as f32 / (1 + c) as f32), &d.join(n));
    }
    let scans = || vec![d.join("r-01.tiff"), d.join("r-02.tiff")];
    let rises = |p: &Path| {
        let img = tiff::read(p).unwrap();
        let (r, w) = (plane(&img, 0), img.width as usize);
        r[w / 5] < r[w / 2] && r[w / 2] < r[w * 4 / 5]
    };
    let out = d.join("out");
    std::fs::create_dir(&out).unwrap();
    // The roll's file, read over the defaults: frames without an up.
    std::fs::write(d.join("plenka.toml"), "rotate = \"0\"\n").unwrap();
    let a = args(&[]);
    let given = Layer::default();
    convert_files(ConvertFiles { inputs: scans(), output: Some(out.clone()), no_ice: true, film: None }, &a, &given, &Library::default(), &Stderr).unwrap();
    assert!(!rises(&positive(&d, &out, 1)), "a negative");
    convert_files(ConvertFiles { inputs: scans(), output: Some(out.clone()), no_ice: true, film: Some(RollFilm::Slide) }, &a, &given, &Library::default(), &Stderr).unwrap();
    assert!(rises(&positive(&d, &out, 1)));
    let by_option = tiff::read(&positive(&d, &out, 2)).unwrap().data;
    std::fs::write(d.join("plenka.toml"), "film = \"slide\"\nrotate = \"0\"\n").unwrap();
    // The roll's folder for its scans.
    std::fs::remove_file(positive(&d, &out, 2)).unwrap();
    convert_files(ConvertFiles { inputs: vec![d.to_path_buf()], output: Some(out.clone()), no_ice: true, film: None }, &a, &given, &Library::default(), &Stderr).unwrap();
    assert_eq!(tiff::read(&positive(&d, &out, 2)).unwrap().data, by_option);
    // The option over the file.
    convert_files(ConvertFiles { inputs: scans(), output: Some(out.clone()), no_ice: true, film: Some(RollFilm::Negative) }, &a, &given, &Library::default(), &Stderr).unwrap();
    assert!(!rises(&positive(&d, &out, 1)));
}

/// A slide of a scanner whose colors are known: livelier with
/// `--slide-color`, grays kept, alike in the preview, from the cache and in
/// a DNG's linear values; nothing on a negative nor from another scanner.
#[test]
fn a_slide_has_its_scanner_colors_corrected() {
    use super::render::{render_cached, StageCache};
    use crate::progress::tests::Recorder;
    let d = tmp_dir("slide-color");
    let (w, h) = (120, 80);
    // Left: a gray; right: a blue.
    let img = image16(w, h, 3, |x, _, c| if x < w / 2 { 0.2 } else { [0.1, 0.15, 0.3][c] });
    let scan = |name: &str, scanner: Option<&str>| {
        let path = d.join(name);
        let meta = tiff::ScanMeta { scanner: scanner.map(str::to_string), ..Default::default() };
        tiff::write_scan(std::fs::File::create(&path).unwrap(), &img, &meta, Default::default()).unwrap();
        RollFrame { input: path, ir: None, outputs: Vec::new(), mask: None, args: None }
    };
    let known = scan("v700.tiff", Some("Epson Perfection V700 Photo / V750 Pro"));
    let other = scan("v600.tiff", Some("Epson Perfection V600"));
    let of = |film: RollFilm, flags: &[&str]| ConvertArgs { film, ..args(&[&["--deskew", "none", "--rotate", "0", "--exposure", "0", "--shoulder", "1", "--local", "0", "--sharpen", "0", "--color-noise", "0"], flags].concat()) };
    let mut cache = StageCache::new(1 << 30);
    let mut done = |f: &RollFrame, a: &ConvertArgs| {
        let rec = Recorder::default();
        let m = measure_frame(f, a, &rec).unwrap();
        let roll = analyse_roll(std::slice::from_ref(f), std::slice::from_ref(&m), a, &Stderr).unwrap();
        let how = |need| Rendering { an: roll.of_frame(0), rotation: 0, need, a, number: 1 };
        let both = render(load_frame(f, a, None, None, None, &Stderr).unwrap(), &how(Need { display: true, linear: true }), &Stderr).unwrap();
        let (planes, linear) = (both.planes.unwrap(), both.linear.unwrap());
        let source = f.input.to_string_lossy().len() as u64 * 2 + (a.film == RollFilm::Slide) as u64;
        let proxy = load_proxy(f, a, None, None, None, &Stderr).unwrap();
        let cached = render_cached(proxy.frame(None), (&mut cache, source), &how(Need::DISPLAY), &Stderr).unwrap().planes.unwrap();
        assert!(cached == planes, "the preview's");
        let raw = super::render::render_raw(proxy.frame(None), &how(Need { display: false, linear: true }), &Stderr).unwrap().linear.unwrap();
        assert!(raw == linear, "the DNG's alone");
        let at = |p: &[Vec<f32>], x: usize| [p[0][x], p[1][x], p[2][x]];
        let noted = rec.lines.take().iter().any(|l| l.contains("--slide-color does nothing"));
        ([at(&planes, 10), at(&planes, 110)], [at(&linear, 10), at(&linear, 110)], noted)
    };
    let near = |a: [f32; 3], b: [f32; 3], by: f32| (0..3).all(|c| (a[c] - b[c]).abs() < by);
    let (slide, negative) = (RollFilm::Slide, RollFilm::Negative);
    let off = done(&known, &of(slide, &[]));
    let on = done(&known, &of(slide, &["--slide-color", "1"]));
    let half = done(&known, &of(slide, &["--slide-color", "0.5"]));
    assert!(!off.2 && !on.2);
    assert!(near(on.0[0], off.0[0], 1e-3), "gray: {on:?}, {off:?}");
    assert!(on.0[1][0] < off.0[1][0] - 0.01 && on.0[1][2] > off.0[1][2] + 0.03, "blue: {on:?}, {off:?}");
    // 1.33 x 0.1 - 0.40 x 0.15 + 0.07 x 0.3…
    assert!(near(on.1[1], [0.094, 0.139, 0.357], 2e-3), "{on:?}");
    assert!(near(half.1[1], std::array::from_fn(|c| (on.1[1][c] + off.1[1][c]) / 2.0), 1e-3));
    // The balance after the correction, not mixed by it.
    let warm = done(&known, &of(slide, &["--slide-color", "1", "--balance", "0.5,0,-0.5"]));
    let gains = [0.5f32.exp2(), 1.0, (-0.5f32).exp2()];
    assert!(near(warm.1[1], std::array::from_fn(|c| on.1[1][c] * gains[c]), 1e-3), "{warm:?}");
    // The balance picked on the blue makes it gray, as bright, through the
    // correction or not.
    for (flags, was) in [(&["--slide-color", "1"][..], &on), (&["--slide-color", "0.5"], &half), (&[], &off)] {
        let a = of(slide, flags);
        let m = measure_frame(&known, &a, &Stderr).unwrap();
        let roll = analyse_roll(std::slice::from_ref(&known), std::slice::from_ref(&m), &a, &Stderr).unwrap();
        let proxy = load_proxy(&known, &a, None, None, None, &Stderr).unwrap();
        let scene = proxy.scene_of(&proxy.sample(None, 0.0, (0.9, 0.5), 0.1), roll.of_frame(0), &a).unwrap();
        let b = plenka_filmscan::negative::gray_balance(scene, [0.0; 3]).unwrap();
        let made = done(&known, &of(slide, &[flags, &["--balance", &format!("{},{},{}", b[0], b[1], b[2])]].concat())).1[1];
        let y = 0.2126 * was.1[1][0] + 0.7152 * was.1[1][1] + 0.0722 * was.1[1][2];
        assert!(near(made, [y; 3], 2e-3), "{flags:?}: {made:?}, {y}");
    }
    // Not known: as it was, and said.
    let v600 = done(&other, &of(slide, &["--slide-color", "1"]));
    assert!(v600.0 == off.0 && v600.2);
    // The automatic exposure is that of the corrected colors, for the roll,
    // each frame (`--frame-exposure`), one alone and restored ones; it follows the
    // strength in a cache.
    let red = image16(w, h, 3, |_, _, c| [0.8, 0.35, 0.2][c]);
    let frame = |name: &str, scanner: &str| {
        let path = d.join(name);
        let meta = tiff::ScanMeta { scanner: Some(scanner.into()), ..Default::default() };
        tiff::write_scan(std::fs::File::create(&path).unwrap(), &red, &meta, Default::default()).unwrap();
        RollFrame { input: path, ir: None, outputs: Vec::new(), mask: None, args: None }
    };
    let roll = [frame("r1.tiff", "Epson Perfection V700 Photo / V750 Pro"), frame("r2.tiff", "Epson Perfection V700 Photo / V750 Pro")];
    let auto = |flags: &[&str]| ConvertArgs { film: slide, ..args(&[&["--deskew", "none", "--rotate", "0"], flags].concat()) };
    let measured: Vec<Measured> = roll.iter().map(|f| measure_frame(f, &auto(&[]), &Stderr).unwrap()).collect();
    let cache = AnalysisCache::default();
    let stops = |flags: &[&str]| {
        let r = analyse_roll_cached(&roll, &measured, &auto(flags), &cache, &Stderr).unwrap();
        (r.analysis.exposure, r.of_frame(1).exposure)
    };
    // As measured, and corrected: 1.33 x 0.8 - 0.40 x 0.35 + 0.07 x 0.2…
    let (plain, corrected) = (0.2126 * 0.8 + 0.7152 * 0.35 + 0.0722 * 0.2, 0.2126 * 0.938 + 0.7152 * 0.389 + 0.0722 * 0.155);
    let by = -(corrected / plain as f32).log2();
    for flags in [&[][..], &["--frame-exposure", "1"], &["--per-frame"]] {
        let (was, now) = (stops(&[flags, &["--slide-color", "0"]].concat()), stops(&[flags, &["--slide-color", "1"]].concat()));
        assert!((now.0 - was.0 - by).abs() < 0.01 && (now.1 - was.1 - by).abs() < 0.01, "{flags:?}: {was:?}, {now:?}, {by}");
    }
    let (was, now) = (stops(&["--restore", "1", "--slide-color", "0"]), stops(&["--restore", "1", "--slide-color", "1"]));
    assert!(was != now, "restored: {was:?}");
    assert!(done(&known, &of(negative, &["--slide-color", "1"])).0 == done(&known, &of(negative, &[])).0);
}

/// Faded slides (red's dye faded, not in proportion) come back gray with
/// `--restore`, and the report says so; a faded negative too.
#[test]
fn faded_colors_are_restored() {
    use crate::progress::tests::Recorder;
    let d = tmp_dir("faded");
    let (w, h) = (120, 80);
    let slide = |x: u32, y: u32, c: usize| {
        let tex = ((x * 7 + y * 13) % 11) as f32 / 11.0 * 0.05;
        let d = 2.5 * (1.0 - x as f32 / (w - 1) as f32) + tex;
        10f32.powf(-[0.5 * d.powf(1.1), d, 0.85 * d][c])
    };
    save(&image16(w, h, 3, slide), &d.join("s-01.tiff"));
    // The negative's red bent: its dense end faded most.
    let bent = |x: u32, y: u32, c: usize| {
        let t = negative(x, y, c, w, 0.0);
        if c == 0 { 0.34 * 10f32.powf(-0.9 * (0.34 / t).log10().powf(1.6)) } else { t }
    };
    save(&image16(w, h, 3, bent), &d.join("n-01.tiff"));
    let frame = |n: &str, out: &str| RollFrame { input: d.join(format!("{n}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{out}.tiff")), &ConvertArgs::default()), mask: None, args: None };
    // Worst red over green (log) across the middle of the first row.
    let cast = |out: &str| {
        let img = tiff::read(&d.join(format!("{out}.tiff"))).unwrap();
        let (r, g) = (plane(&img, 0), plane(&img, 1));
        (30..90).map(|x| (r[x].max(1e-3) / g[x].max(1e-3)).log10().abs()).fold(0.0, f32::max)
    };
    for (film, scan) in [(RollFilm::Slide, "s-01"), (RollFilm::Negative, "n-01")] {
        let rec = Recorder::default();
        for (restore, out) in [("0", "plain"), ("1", "restored")] {
            let a = ConvertArgs { film, ..args(&["--restore", restore]) };
            convert_roll(&[frame(scan, &format!("{scan}-{out}"))], &a, &rec).unwrap();
        }
        let (plain, restored) = (cast(&format!("{scan}-plain")), cast(&format!("{scan}-restored")));
        assert!(restored < 0.05 && plain > 2.0 * restored, "{film:?}: {plain} then {restored}");
        assert_eq!(rec.lines.borrow().iter().filter(|l| l.contains("faded colors restored (1)")).count(), 1, "{film:?}");
    }
}

#[test]
fn a_picture_set_by_hand() {
    let d = tmp_dir("picture");
    let (w, h) = (120, 80);
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("r-01.tiff"));
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.4)), &d.join("r-02.tiff"));
    // Frame 2's picture in plenka.toml, in mm (2400 dpi: 94.5 px a mm),
    // even where the roll is not cropped.
    std::fs::write(d.join("plenka.toml"), "crop = \"none\"\nrotate = \"0\"\n[frames.2]\npicture = \"0.1,0.1,0.5,0.4\"\n").unwrap();
    let out = d.join("out");
    std::fs::create_dir(&out).unwrap();
    convert_files(ConvertFiles { inputs: vec![d.join("r-01.tiff"), d.join("r-02.tiff")], output: Some(out.clone()), no_ice: true, film: None }, &args(&[]), &Layer::default(), &Library::default(), &Stderr).unwrap();
    let size = |n: u32| tiff::read(&positive(&d, &out, n)).map(|i| (i.width, i.height)).unwrap();
    assert_eq!((size(1), size(2)), ((120, 80), (47, 38)));
    // Within the scan.
    let rect = |x, y, width, height| Some(plenka_filmscan::frames::Rect { x, y, width, height });
    assert_eq!(manual_picture(&args(&["--picture", "0.1,0.1,0.5,0.4"]), (120, 80), 2400.0), rect(9, 9, 47, 38));
    assert_eq!(manual_picture(&args(&["--picture", "1,0.5,5,5"]), (120, 80), 2400.0), rect(94, 47, 26, 33));
    assert_eq!(manual_picture(&args(&[]), (120, 80), 2400.0), None);
}

/// The analysis kept between settings gives what a fresh one does.
#[test]
fn a_kept_analysis_is_a_fresh_one() {
    let d = tmp_dir("cache");
    let (w, h) = (120, 80);
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.4)), &d.join("b.tiff"));
    let frames: Vec<RollFrame> =
        ["a", "b"].iter().map(|n| RollFrame { input: d.join(format!("{n}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}-pos.tiff")), &ConvertArgs::default()), mask: None, args: None }).collect();
    let measured: Vec<Measured> = frames.iter().map(|f| measure_frame(f, &args(&[]), &Stderr).unwrap()).collect();
    let cache = AnalysisCache::default();
    let shown = |r: &RollAnalysis| format!("{:?} {:?} {:?}", r.analysis, r.adapted, r.rotations);
    for flags in [&[][..], &["--exposure", "1.5"], &["--white-clip", "0.5"], &["--exposure", "-1", "--white-clip", "0.5", "--adapt", "0.5"], &["--frame-exposure", "0.5"], &["--frame-exposure", "1", "--adapt", "0.5", "--exposure", "1"], &["--neutral-mids", "0"], &["--restore", "1"], &["--white-point", "1.0", "--black-point", "0.2,0.25,0.3"], &["--white-point", "1.1", "--adapt", "1"], &[]] {
        let a = args(flags);
        let kept = analyse_roll_cached(&frames, &measured, &a, &cache, &Stderr).unwrap();
        let fresh = analyse_roll(&frames, &measured, &a, &Stderr).unwrap();
        assert_eq!(shown(&kept), shown(&fresh), "{flags:?}");
    }
}

/// A roll of `n` frames in `d`, gray or color, each darker than the one
/// before, the first with the settings `own`; written to `<n>-<out>.tiff`.
fn growing(d: &Path, channels: usize, n: usize, out: &str, own: Option<ConvertArgs>) -> Vec<RollFrame> {
    let (w, h) = (120, 80);
    (0..n)
        .map(|i| {
            let input = d.join(format!("{:02}.tiff", i + 1));
            save(&image16(w, h, channels, |x, y, c| negative(x, y, c, w, -0.5 * i as f32)), &input);
            RollFrame { input, ir: None, outputs: Output::of_args(&d.join(format!("{:02}-{out}.tiff", i + 1)), &ConvertArgs::default()), mask: None, args: own.clone().filter(|_| i == 0) }
        })
        .collect()
}

/// `--frame-exposure`: each frame's exposure between the roll's and its own;
/// one given for the roll moves them all, a white point stops it.
#[test]
fn each_frame_has_part_of_its_own_exposure() {
    let d = tmp_dir("frame-exposure");
    for channels in [1, 3] {
        let mut frames = growing(&d, channels, 3, "pos", None);
        let measured: Vec<Measured> = frames.iter().map(|f| measure_frame(f, &args(&[]), &Stderr).unwrap()).collect();
        let stops = |frames: &[RollFrame], flags: &[&str]| -> Vec<f32> {
            let r = analyse_roll(frames, &measured, &args(flags), &Stderr).unwrap();
            (0..3).map(|i| r.of_frame(i).exposure).collect()
        };
        let near = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4);
        let (roll, half, own) = (stops(&frames, &["--frame-exposure", "0"]), stops(&frames, &["--frame-exposure", "0.5"]), stops(&frames, &["--frame-exposure", "1"]));
        assert!(roll[0] == roll[2] && own[0] < own[1] && own[1] < own[2], "{own:?}");
        assert!(near(&half, &[0, 1, 2].map(|i| (roll[i] + own[i]) / 2.0)), "{half:?}");
        // A stop more for the roll: a stop more for each.
        let more = (roll[0] + 1.0).to_string();
        assert!(near(&stops(&frames, &["--frame-exposure", "0.5", "--exposure", &more]), &[0, 1, 2].map(|i| half[i] + 1.0)));
        // A frame with settings of its own has the roll's exposure no less.
        let given = args(&["--frame-exposure", "0.5", "--exposure", &more]);
        frames[2].args = Some(ConvertArgs { contrast: 0.2, exposure_of_roll: true, ..given.clone() });
        let r = analyse_roll(&frames, &measured, &given, &Stderr).unwrap();
        assert!((frame_analysis(r.of_frame(2), &frames[2]).exposure - half[2] - 1.0).abs() < 1e-4);
        frames[2].args = Some(ConvertArgs { exposure_of_roll: false, ..given });
        assert_eq!(frame_analysis(r.of_frame(2), &frames[2]).exposure, roll[0] + 1.0);
        frames[2].args = None;
        let white = if channels == 1 { "1" } else { "1,1,1" };
        assert_eq!(stops(&frames, &["--frame-exposure", "1", "--white-point", white]), [0.0; 3]);
        // Left out of the roll's analysis, a frame is still metered on it.
        frames[2].args = Some(ConvertArgs { uncounted: true, ..args(&["--frame-exposure", "1"]) });
        let left = stops(&frames, &["--frame-exposure", "1"]);
        assert!(left[2] > left[1], "{left:?}");
    }
}

/// A frame that keeps the analysis it was set on is written the same,
/// whatever frames come after it, even alone; the others follow the roll. Set
/// otherwise, the roll takes it back.
#[test]
fn a_frame_kept_as_it_was_set_does_not_move() {
    for (channels, flags) in [(1, &[][..]), (3, &[][..]), (3, &["--adapt", "0.5"]), (3, &["--restore", "1"]), (3, &["--exposure", "0.7"]), (3, &["--film", "slide"])] {
        let d = tmp_dir("held");
        let slide = flags.contains(&"slide");
        let given = |f: &[&str]| ConvertArgs { film: if slide { RollFilm::Slide } else { RollFilm::Negative }, ..args(if slide { &[] } else { f }) };
        let a = given(flags);
        let fa = ConvertArgs { contrast: 0.2, exposure_of_roll: a.exposure.0.is_some(), ..a.clone() };
        let read = |out: &str| std::fs::read(d.join(format!("01-{out}.tiff"))).unwrap();
        // Set when the roll had two frames.
        let two = growing(&d, channels, 2, "two", Some(fa.clone()));
        convert_roll(&two, &a, &Stderr).unwrap();
        let measured: Vec<Measured> = two.iter().map(|f| measure_frame(f, &a, &Stderr).unwrap()).collect();
        let roll = analyse_roll(&two, &measured, &a, &Stderr).unwrap();
        // Through its text, as the settings file keeps it.
        let kept = Reference::parse(&roll.reference(0, &a, &fa).unwrap().text()).unwrap();
        let held = ConvertArgs { reference: Some(std::sync::Arc::new(kept)), ..fa.clone() };
        convert_roll(&growing(&d, channels, 4, "moved", Some(fa.clone())), &a, &Stderr).unwrap();
        convert_roll(&growing(&d, channels, 4, "held", Some(held.clone())), &a, &Stderr).unwrap();
        convert_roll(&growing(&d, channels, 1, "alone", Some(held.clone())), &a, &Stderr).unwrap();
        assert!(read("two") != read("moved"), "{channels} {flags:?}: the roll moved");
        assert!(read("two") == read("held"), "{channels} {flags:?}");
        assert!(read("two") == read("alone"), "{channels} {flags:?}: alone");
        // The others are the roll's.
        assert!(std::fs::read(d.join("03-held.tiff")).unwrap() == std::fs::read(d.join("03-moved.tiff")).unwrap());
        // The analysis asked otherwise: the frame follows the roll.
        if !slide {
            let other = given(&[flags, &["--white-clip", "2"]].concat());
            let own = |reference| Some(ConvertArgs { contrast: 0.2, reference, exposure_of_roll: other.exposure.0.is_some(), ..other.clone() });
            convert_roll(&growing(&d, channels, 4, "asked", own(None)), &other, &Stderr).unwrap();
            convert_roll(&growing(&d, channels, 4, "stale", own(held.reference.clone())), &other, &Stderr).unwrap();
            assert!(read("asked") == read("stale"), "{channels} {flags:?}");
        }
    }
}

/// A frame left out of the roll's analysis does not move it, and is rendered
/// on it; when every one is, they all count.
#[test]
fn a_frame_left_out_of_the_analysis() {
    let d = tmp_dir("uncounted");
    for flags in [&[][..], &["--adapt", "0.5"]] {
        let a = args(flags);
        let mut frames = growing(&d, 3, 3, "x", None);
        let measured: Vec<Measured> = frames.iter().map(|f| measure_frame(f, &a, &Stderr).unwrap()).collect();
        let cache = AnalysisCache::default();
        let all = analyse_roll_cached(&frames, &measured, &a, &cache, &Stderr).unwrap();
        frames[0].args = Some(ConvertArgs { uncounted: true, ..a.clone() });
        // The same cache: what counts is part of what it keeps.
        let without = analyse_roll_cached(&frames, &measured, &a, &cache, &Stderr).unwrap();
        let two = analyse_roll(&frames[1..], &measured[1..], &a, &Stderr).unwrap();
        assert_ne!(all.analysis, without.analysis);
        assert_eq!(without.analysis, two.analysis);
        // But for its own exposure.
        assert_eq!(plenka_filmscan::negative::Analysis { exposure: two.analysis.exposure, ..without.of_frame(0).clone() }, two.analysis);
        assert_eq!(without.of_frame(2), two.of_frame(1));
        frames.iter_mut().for_each(|f| f.args = Some(ConvertArgs { uncounted: true, ..a.clone() }));
        assert_eq!(analyse_roll_cached(&frames, &measured, &a, &cache, &Stderr).unwrap().analysis, all.analysis);
    }
}

/// The frames of a batch not scanned yet, seen on the holder's preview, bring
/// the first one's analysis near the whole roll's; they are not in what is
/// given back.
#[test]
fn frames_foreseen_on_the_preview() {
    let d = tmp_dir("foreseen");
    let a = args(&[]);
    let frames = growing(&d, 1, 4, "x", None);
    let measured: Vec<Measured> = frames.iter().map(|f| measure_frame(f, &a, &Stderr).unwrap()).collect();
    // The same frames one above the other, a quarter as large: 25.4 mm is
    // 100 pixels.
    let small = image16(30, 80, 1, |x, y, _| negative(x * 4, y % 20 * 4, 0, 120, -0.5 * (y / 20) as f32));
    let small = Image { resolution: 100, ..small };
    let mm = |px: f64| px / 100.0 * 25.4;
    let mut areas: Vec<crate::settings::AreaMm> = (0..4).map(|i| (0.0, mm(20.0 * i as f64), mm(30.0), mm(20.0))).collect();
    // One out of the preview is left out.
    areas.push((mm(500.0), 0.0, mm(30.0), mm(20.0)));
    let seen = measure_preview(&small, &areas, &a, &Stderr);
    assert_eq!(seen.iter().map(Option::is_some).collect::<Vec<_>>(), [true, true, true, true, false]);
    let foreseen: Vec<std::sync::Arc<Measured>> = seen.into_iter().skip(1).flatten().map(std::sync::Arc::new).collect();
    let of = |n: usize, cache: &AnalysisCache| analyse_roll_cached(&frames[..n], &measured[..n], &a, cache, &Stderr).unwrap();
    let whole = of(4, &AnalysisCache::default()).analysis;
    let first = of(1, &AnalysisCache::default()).analysis;
    let with = of(1, &AnalysisCache::with(foreseen));
    assert_eq!((with.rotations.len(), with.keys.len()), (1, 1));
    let (before, after) = (apart(&first, &whole).most(), apart(&with.analysis, &whole).most());
    assert!(before > 0.3 && after < 0.1, "{before} {after}");
}

/// The frames foreseen have a vote on which side is up and on the pictures'
/// size, and no rotation of their own in the result.
#[test]
fn frames_foreseen_turn_the_first_ones() {
    use plenka_filmscan::orient::Sides;
    let d = tmp_dir("foreseen-turn");
    // The orientation and the crop automatic, as in the interface.
    let a = ConvertArgs::default();
    assert_eq!((a.crop, a.rotation(0, 1)), (crate::settings::CropArg::Auto, crate::settings::Rotate::Auto));
    let frames = growing(&d, 1, 2, "x", None);
    // Denser towards one side (left, right, top, bottom).
    let towards = |side: usize, by: f64| {
        let mut density = [0.5; 4];
        density[side] += by;
        Sides { density, smooth: [0.0; 4], blue: None }
    };
    let mut first = measure_frame(&frames[0], &a, &Stderr).unwrap();
    let mut other = first.clone();
    (first.sides, other.sides) = (towards(1, 0.02), towards(0, 0.3));
    let edges = |trim: usize| Some(plenka_filmscan::crop::Borders { sides: [Some(trim); 4], at_edge: [true; 4], ..first.borders.unwrap() });
    other.borders = edges(4);
    let first = Measured { borders: edges(1), ..first };
    let one = |cache: &AnalysisCache| analyse_roll_cached(&frames[..1], std::slice::from_ref(&first), &a, cache, &Stderr).unwrap();
    let alone = one(&AnalysisCache::default());
    let with = one(&AnalysisCache::with((0..5).map(|_| std::sync::Arc::new(other.clone())).collect()));
    let up = |s: plenka_filmscan::orient::Side| vec![s.rotation()];
    assert_eq!(alone.rotations, up(plenka_filmscan::orient::Side::Right));
    assert_eq!(with.rotations, up(plenka_filmscan::orient::Side::Left));
    assert!(alone.size.0.is_none() && with.size.0.is_some() && with.size.1.is_some(), "{:?} {:?}", alone.size, with.size);
    // Turned by hand, it is not theirs to turn.
    let turned = [RollFrame { args: Some(args(&["--rotate", "180"])), ..frames[0].clone() }];
    let cache = AnalysisCache::with(vec![std::sync::Arc::new(first.clone())]);
    assert_eq!(analyse_roll_cached(&turned, std::slice::from_ref(&first), &a, &cache, &Stderr).unwrap().rotations, [180]);
}

/// A roll converted on the measurements the interface keeps writes what a
/// conversion that measures them does, with the roll's analysis or each
/// frame's.
#[test]
fn a_measured_roll_converts_as_one_measured_again() {
    let d = tmp_dir("measured");
    let (w, h) = (120, 80);
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.4)), &d.join("b.tiff"));
    for flags in [&["--adapt", "0.5", "--grain", "0.3"][..], &["--per-frame"]] {
        let a = args(flags);
        let frames = |out: &str| -> Vec<RollFrame> {
            ["a", "b"].iter().map(|n| RollFrame { input: d.join(format!("{n}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}-{out}.tiff")), &ConvertArgs::default()), mask: None, args: None }).collect()
        };
        convert_roll(&frames("fresh"), &a, &Stderr).unwrap();
        let measured: Vec<Measured> = frames("kept").iter().map(|f| measure_frame(f, &a, &Stderr).unwrap()).collect();
        convert_roll_measured(&frames("kept"), Some(&measured), &a, &Stderr).unwrap();
        for n in ["a", "b"] {
            let read = |out: &str| std::fs::read(d.join(format!("{n}-{out}.tiff"))).unwrap();
            assert!(read("fresh") == read("kept"), "{flags:?}: {n}");
        }
        assert!(convert_roll_measured(&frames("x"), Some(&measured[..1]), &a, &Stderr).is_err());
    }
}

#[test]
fn the_steps_render_in_memory_what_the_roll_writes() {
    let d = tmp_dir("steps");
    let (w, h) = (120, 80);
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.4)), &d.join("b.tiff"));
    // The roll's analysis around it, then each frame's alone (frame 2
    // with its own contrast).
    // Then frame 2 with its own white point and a curve.
    for (flags, own) in [
        (&["--adapt", "0.5", "--rotate", "90"][..], None),
        (&["--per-frame", "--rotate", "auto"][..], Some(&["--film-gamma", "0.7"][..])),
        (&["--rotate", "0"][..], Some(&["--white-point", "0.9,1.0,1.1", "--curve", "0.5:0.7"][..])),
    ] {
        let a = args(flags);
        let mut frames: Vec<RollFrame> =
            ["a", "b"].iter().map(|n| RollFrame { input: d.join(format!("{n}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}-pos.tiff")), &ConvertArgs::default()), mask: None, args: None }).collect();
        frames[1].args = own.map(|o| args(&[flags, o].concat()));
        convert_roll(&frames, &a, &Stderr).unwrap();
        // The interface's way: measure each frame (kept), analyse the
        // roll, render a frame in memory.
        let measured: Vec<Measured> = frames.iter().map(|f| measure_frame(f, &a, &Stderr).unwrap()).collect();
        let roll = analyse_roll(&frames, &measured, &a, &Stderr).unwrap();
        // Alone, frame 2 is analysed otherwise than the roll.
        if own.is_some() && a.per_frame {
            assert_ne!(format!("{:?}", roll.of_frame(1)), format!("{:?}", roll.analysis));
        }
        let fa = frames[1].args.as_ref().unwrap_or(&a);
        let frame = load_frame(&frames[1], fa, measured[1].mask.as_deref(), Some(&measured[1].known()), roll.picture(&measured[1]), &Stderr).unwrap();
        let shown = render(frame, &Rendering { an: &frame_analysis(roll.of_frame(1), &frames[1]), rotation: roll.rotations[1], need: Need::DISPLAY, a: fa, number: 2 }, &Stderr).unwrap();
        let planes = shown.planes.unwrap();
        // The same pixels as the positive written.
        let written = tiff::read(&d.join("b-pos.tiff")).unwrap();
        assert_eq!((shown.width, shown.height), (written.width as usize, written.height as usize), "{flags:?}");
        if own.is_none() {
            assert_eq!((shown.width, shown.height), (h as usize, w as usize), "turned");
        }
        for (c, mem) in planes.iter().enumerate() {
            let file = plane(&written, c);
            assert!(mem.iter().zip(&file).all(|(m, f)| (m.clamp(0.0, 1.0) - f).abs() <= 1.0 / 65535.0), "{flags:?}");
        }
    }
}

#[test]
fn a_render_stops_when_cancelled() {
    // The interface's renders stop between their steps once a newer one
    // is asked.
    struct Stop;
    impl Report for Stop {
        fn event(&self, _: Event<'_>) {}
        fn cancelled(&self) -> bool {
            true
        }
    }
    let d = tmp_dir("render-cancelled");
    let (w, h) = (120, 80);
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
    let a = args(&[]);
    let f = RollFrame { input: d.join("a.tiff"), ir: None, outputs: Output::of_args(&d.join("a-pos.tiff"), &ConvertArgs::default()), mask: None, args: None };
    let m = measure_frame(&f, &a, &Stderr).unwrap();
    let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
    let cancelled = |e: anyhow::Error| e.downcast_ref::<Cancelled>().is_some();
    assert!(load_proxy(&f, &a, None, None, None, &Stop).err().is_some_and(cancelled));
    let frame = load_frame(&f, &a, None, None, roll.picture(&m), &Stderr).unwrap();
    assert!(render(frame, &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, &Stop).err().is_some_and(cancelled));
    // Not cancelled: rendered.
    let frame = load_frame(&f, &a, None, None, roll.picture(&m), &Stderr).unwrap();
    assert!(render(frame, &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).is_ok());
}

/// A render from the stage cache gives the bytes a render from the start
/// gives, through a change of each step's settings, and starts from the
/// step before the change.
#[test]
fn the_stage_cache_renders_what_a_render_does() {
    use super::render::{render_cached, StageCache, DEBLURRED, ENCODED, GRAINED, LOCAL};
    let d = tmp_dir("stage-cache");
    let (w, h) = (300, 200);
    for (name, channels) in [("color", 3), ("gray", 1)] {
        let path = d.join(format!("{name}.tiff"));
        save(&image16(w, h, channels, |x, y, c| negative(x, y, c, w, ((x * 7 + y * 13) % 17) as f32 * 0.002)), &path);
        let f = RollFrame { input: path, ir: None, outputs: Vec::new(), mask: None, args: None };
        let base = &["--deblur", "8", "--local", "0.5", "--grain", "0.4", "--sharpen", "0.5"];
        let a = args(base);
        let m = measure_frame(&f, &a, &Stderr).unwrap();
        let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
        let mut cache = StageCache::new(1 << 30);
        // Each change, and the step the render starts from after it.
        let mask = "circle:1.5,1,0.8,0.8;exposure=-1;clarity=0.5;contrast=0.3";
        let moved = "circle:1,1,0.8,0.8;exposure=-1;clarity=0.5;contrast=0.3";
        let steps: [(&[&str], Option<usize>); 20] = [
            (&[], None),
            (&[], Some(GRAINED)),
            (&["--sharpen", "1"], Some(GRAINED)),
            (&["--sharpen", "1", "--grain", "0.8"], Some(ENCODED)),
            (&["--sharpen", "1", "--grain", "0.8", "--contrast", "0.3"], Some(LOCAL)),
            (&["--sharpen", "1", "--grain", "0.8", "--contrast", "0.3", "--exposure", "0.5"], Some(DEBLURRED)),
            (&["--sharpen", "1", "--grain", "0.8", "--contrast", "0.3", "--exposure", "0.5", "--dust-size", "0.5", "--dust"], Some(LOCAL)),
            (&["--deblur", "4"], None),
            (&["--deblur", "4", "--vignette", "-1"], Some(LOCAL)),
            (&["--deblur", "4", "--vignette", "-1", "--vignette-size", "0.6"], Some(LOCAL)),
            (&["--deblur", "4", "--vignette", "-1", "--vignette-size", "0.6", "--sharpen", "1"], Some(GRAINED)),
            (&["--deblur", "4", "--zone", mask], Some(LOCAL)),
            (&["--deblur", "4", "--zone", moved], Some(LOCAL)),
            (&["--deblur", "4", "--zone", moved, "--exposure", "0.5"], Some(DEBLURRED)),
            // What a mask does after the tone leaves the tone's step.
            (&["--deblur", "4"], Some(DEBLURRED)),
            (&["--deblur", "4", "--zone", "circle:1.5,1,0.8,0.8;grain=0.5"], Some(ENCODED)),
            (&["--deblur", "4", "--zone", "circle:1.5,1,0.8,0.8;grain=0.5;sharpen=1"], Some(GRAINED)),
            (&["--deblur", "4", "--zone", "circle:1.5,1,0.8,0.8;follow;grain=0.5;sharpen=1"], Some(ENCODED)),
            (&["--deblur", "4", "--zone", "circle:1.5,1,0.8,0.8;follow;grain=0.5;sharpen=-1"], Some(GRAINED)),
            (&["--deblur", "4", "--zone", "circle:1.5,1,0.8,0.8;follow;exposure=1;grain=0.5"], Some(LOCAL)),
        ];
        for (more, from) in steps {
            // A flag given again replaces the base's.
            let mut flags: Vec<&str> = Vec::new();
            for t in base.chunks(2).chain(more.chunks(2)) {
                if let Some(i) = flags.iter().position(|f| *f == t[0]) {
                    flags.drain(i..i + t.len());
                }
                flags.extend(t);
            }
            let a = args(&flags);
            let load = || load_frame(&f, &a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap();
            let direct = render(load(), &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).unwrap();
            let cached = render_cached(load(), (&mut cache, 7), &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).unwrap();
            assert_eq!(direct.planes, cached.planes, "{name} {more:?}");
            assert_eq!(cache.resumed, from, "{name} {more:?}");
        }
        // Another source: nothing taken.
        let load = load_frame(&f, &a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap();
        render_cached(load, (&mut cache, 8), &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).unwrap();
        assert_eq!(cache.resumed, None);
        // Within its budget.
        let one = w as usize * h as usize * 4 * channels;
        let mut small = StageCache::new(one);
        let load = load_frame(&f, &a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap();
        render_cached(load, (&mut small, 7), &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).unwrap();
        assert!(small.bytes() <= one);
    }
}

/// Every setting of the render does something, in color and in B&W where it
/// acts there, and a cache that holds the render without it gives, with it,
/// what a render alone gives.
#[test]
fn every_setting_acts_and_the_cache_knows_it() {
    use super::render::{render_cached, StageCache};
    let d = tmp_dir("every-setting");
    let (w, h) = (300, 200);
    // What a setting needs to act, it, and whether it does in B&W (toning
    // there alone).
    let settings: [(&[&str], &[&str], bool); 39] = [
        (&[], &["--film-gamma", "0.8"], true),
        (&[], &["--black-clip", "5"], true),
        (&[], &["--white-clip", "5"], true),
        (&[], &["--black-point", "0.3,0.3,0.3"], true),
        (&[], &["--white-point", "0.9,0.9,0.9"], true),
        (&[], &["--exposure", "0.7"], true),
        (&["--exposure", "1"], &["--shoulder", "0.3"], true),
        (&["--exposure", "1", "--balance", "1,0,-1"], &["--preserve-hue", "1"], false),
        (&[], &["--balance", "0.5,0,-0.5"], false),
        (&[], &["--neutral-mids", "0"], false),
        (&[], &["--restore", "1"], false),
        (&[], &["--black", "0.01,0.01,0.01"], false),
        (&[], &["--deblur", "8"], true),
        (&[], &["--local", "1"], true),
        (&[], &["--highlights", "-1"], true),
        (&[], &["--shadows", "1"], true),
        (&[], &["--clarity", "1"], true),
        (&[], &["--contrast", "0.4"], true),
        (&[], &["--curve", "0.5:0.7"], true),
        (&["--balance", "0.5,0,-0.5"], &["--saturation", "0.5"], false),
        (&["--balance", "0.5,0,-0.5"], &["--vibrance", "0.5"], false),
        (&["--balance", "0.5,0,-0.5"], &["--color-space", "adobe-rgb"], false),
        (&["--balance", "0.5,0,-0.5"], &["--color-space", "prophoto"], false),
        (&[], &["--vignette", "-1"], true),
        (&["--vignette", "-1"], &["--vignette-size", "0.9"], true),
        (&[], &["--zone", "circle:1.5,1,0.8,0.8;exposure=-1"], true),
        (&[], &["--zone", "circle:1.5,1,0.8,0.8;grain=1"], true),
        (&[], &["--grain", "1"], true),
        (&[], &["--color-noise", "0"], false),
        (&[], &["--sharpen", "1.5"], true),
        (&["--sharpen", "1.5"], &["--sharpen-radius", "25"], true),
        (&["--sharpen", "1.5"], &["--sharpen-threshold", "0.05"], true),
        (&[], &["--dust"], true),
        (&["--dust"], &["--dust-size", "0.03"], true),
        (&["--dust"], &["--dust-strength", "500"], true),
        (&["--dust"], &["--dust-uniformity", "100000"], true),
        (&[], &["--mirror"], true),
        (&[], &["--toning", "sepia"], true),
        (&[], &["--local", "0"], true),
    ];
    for (name, channels) in [("color", 3), ("gray", 1)] {
        let path = d.join(format!("{name}.tiff"));
        // Texture, noise of each channel's own, and specks of dust.
        let speck = |x: u32, y: u32| [(60, 50), (150, 100), (230, 150)].iter().any(|&(a, b)| (a..a + 5).contains(&x) && (b..b + 5).contains(&y));
        let scan = |x: u32, y: u32, c: usize| {
            let noise = ((x * (7 + 4 * c as u32) + y * (13 + 2 * c as u32)) % 17) as f32 * 0.003;
            if speck(x, y) { 0.0005 } else { negative(x, y, c, w, noise) }
        };
        save(&image16(w, h, channels, scan), &path);
        let f = RollFrame { input: path, ir: None, outputs: Vec::new(), mask: None, args: None };
        let (mut idle, mut unkeyed) = (Vec::new(), Vec::new());
        for (needs, more, _) in settings.iter().filter(|s| if channels == 3 { !s.1.contains(&"--toning") } else { s.2 }) {
            let mut cache = StageCache::new(1 << 30);
            let mut done = |flags: &[&str]| {
                // A point has one density in B&W.
                let flags: Vec<&str> = flags.iter().map(|v| if channels == 1 { v.strip_suffix(",0.3,0.3").or(v.strip_suffix(",0.9,0.9")).unwrap_or(v) } else { v }).collect();
                let a = args(&flags);
                let m = measure_frame(&f, &a, &Stderr).unwrap();
                let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
                let load = || load_frame(&f, &a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap();
                let how = Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 };
                let direct = render(load(), &how, &Stderr).unwrap().planes;
                let cached = render_cached(load(), (&mut cache, 7), &how, &Stderr).unwrap().planes;
                assert!(direct == cached, "{name} {flags:?}: the cache's");
                (direct, plenka_filmscan::negative::Analysis { exposure: 0.0, ..roll.of_frame(0).clone() }, key_of(&a))
            };
            let (without, was, key) = done(needs);
            let (with, now, other) = done(&[*needs, *more].concat());
            // An analysis made otherwise is told by its key (`Reference`).
            if was != now && key == other {
                unkeyed.push(more);
            }
            if without == with {
                idle.push(more);
            }
        }
        assert!(unkeyed.is_empty(), "{name}: {unkeyed:?} change the analysis, not its key");
        assert!(idle.is_empty(), "{name}: {idle:?} do nothing");
    }
}

/// An export stopped between two frames: the first is there, whole, and
/// nothing of the second.
#[test]
fn an_export_cancelled_between_two_frames() {
    struct StopOnceThere(std::path::PathBuf);
    impl Report for StopOnceThere {
        fn event(&self, _: Event<'_>) {}
        fn cancelled(&self) -> bool {
            self.0.exists()
        }
    }
    let d = tmp_dir("cancelled-between");
    let out = d.join("tiff");
    std::fs::create_dir(&out).unwrap();
    let frames: Vec<RollFrame> = (1..=2)
        .map(|n| {
            let input = d.join(format!("0{n}.tiff"));
            save(&image16(120, 80, 3, |x, y, c| negative(x, y, c, 120, 0.0)), &input);
            RollFrame { input, ir: None, outputs: Output::of_args(&out.join(format!("r-0{n}.tiff")), &args(&[])), mask: None, args: None }
        })
        .collect();
    let e = convert_roll(&frames, &args(&[]), &StopOnceThere(out.join("r-01.tiff"))).unwrap_err();
    assert!(e.downcast_ref::<crate::progress::Cancelled>().is_some(), "{e}");
    let left: Vec<_> = std::fs::read_dir(&out).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert_eq!(left, ["r-01.tiff"]);
    assert_eq!(tiff::read(&out.join("r-01.tiff")).unwrap().width, 120);
}

/// `--vignette` darkens the positive's corners and leaves its center, in
/// color and B&W, whatever else is set; a DNG has none.
#[test]
fn a_vignette_darkens_the_corners_only() {
    let d = tmp_dir("vignette");
    let (w, h) = (300usize, 200usize);
    for channels in [3, 1] {
        let path = d.join(format!("{channels}.tiff"));
        save(&image16(w as u32, h as u32, channels, |x, y, c| negative(x, y, c, w as u32, 0.0)), &path);
        let f = RollFrame { input: path, ir: None, outputs: Vec::new(), mask: None, args: None };
        // Nothing else that acts on the scene, nor mixes neighbours.
        let base = ["--local", "0", "--sharpen", "0", "--color-noise", "0"];
        let plain = args(&base);
        let m = measure_frame(&f, &plain, &Stderr).unwrap();
        let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &plain, &Stderr).unwrap();
        let rendered = |more: &[&str]| {
            let a = args(&[&base[..], more].concat());
            let frame = load_frame(&f, &a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap();
            render(frame, &Rendering { an: roll.of_frame(0), rotation: 0, need: Need { display: true, linear: true }, a: &a, number: 1 }, &Stderr).unwrap()
        };
        let (off, dark, light) = (rendered(&[]), rendered(&["--vignette", "-1"]), rendered(&["--vignette", "1"]));
        assert_eq!(off.linear, dark.linear, "{channels} channels: a DNG has no vignette");
        let (off, dark, light) = (off.planes.unwrap(), dark.planes.unwrap(), light.planes.unwrap());
        for c in 0..channels {
            let center = h / 2 * w + w / 2;
            assert!((off[c][center] - dark[c][center]).abs() < 1e-5, "{} {}", off[c][center], dark[c][center]);
            for corner in [w - 1, h * w - 1] {
                assert!(dark[c][corner] < off[c][corner] - 0.02 && light[c][corner] > off[c][corner], "{channels} channels, {c}: {} {} {}", dark[c][corner], off[c][corner], light[c][corner]);
            }
        }
    }
}

/// A mask (`--zone`) stays on what it was drawn on: cut, turned, mirrored,
/// on its side or reduced, the same part of the film is darker, and only
/// it; in color, B&W and on a slide; a DNG has none.
#[test]
fn a_mask_stays_on_its_subject() {
    let d = tmp_dir("mask");
    let (w, h) = (400usize, 260usize);
    for (name, channels, film) in [("color", 3, RollFilm::Negative), ("gray", 1, RollFilm::Negative), ("slide", 3, RollFilm::Slide)] {
        // A slope, but for a mark where the mask is: 20 pixels around 140, 90
        // (1.482 and 0.953 mm at 2400 dpi).
        let path = d.join(format!("{name}.tiff"));
        let marked = |x: u32, y: u32| (130..150).contains(&x) && (80..100).contains(&y);
        save(&image16(w as u32, h as u32, channels, |x, y, _| if marked(x, y) { 0.12 } else { 0.05 + 0.1 * (x + y) as f32 / 660.0 }), &path);
        let f = RollFrame { input: path, ir: None, outputs: Vec::new(), mask: None, args: None };
        let base = ["--local", "0", "--sharpen", "0", "--color-noise", "0", "--shoulder", "1", "--exposure", "-1"];
        let mask = ["--zone", "circle:1.482,0.953,0.24,0.24;feather=0.1;exposure=-1.5"];
        // One analysis, the whole scan's: a picture cut would have its own
        // black and white, and clip what is compared.
        let whole = ConvertArgs { film, ..args(&base) };
        let m = measure_frame(&f, &whole, &Stderr).unwrap();
        let an = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &whole, &Stderr).unwrap().of_frame(0).clone();
        for (flags, rotation) in [(&[][..], 0u16), (&["--picture", "0.6,0.3,2.4,1.6"], 90), (&["--angle", "9"], 0), (&["--mirror", "--angle", "-6", "--picture", "0.6,0.3,2.4,1.6"], 270), (&["--mirror"], 180)] {
            let set = |more: &[&str]| ConvertArgs { film, ..args(&[&base[..], flags, more].concat()) };
            let (off, on) = (set(&[]), set(&mask));
            let (m, proxy) = measure_with_proxy(&f, &off, 200, None, &Stderr).unwrap();
            let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &off, &Stderr).unwrap();
            let how = |a: &ConvertArgs, loaded: Loaded| render(loaded, &Rendering { an: &an, rotation, need: Need { display: true, linear: true }, a, number: 1 }, &Stderr).unwrap();
            let full = |a: &ConvertArgs| how(a, load_frame(&f, a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap());
            for (size, was, now) in [("full", full(&off), full(&on)), ("reduced", how(&off, proxy.cut(&off, &roll, &m)), how(&on, proxy.cut(&on, &roll, &m)))] {
                let case = format!("{name} {flags:?} {size}");
                assert_eq!(was.linear, now.linear, "{case}");
                let (ow, was, now) = (was.width, was.planes.unwrap(), now.planes.unwrap());
                // The middle of what the mask changed.
                let middle = |which: &dyn Fn(usize) -> bool| {
                    let at: Vec<usize> = (0..was[0].len()).filter(|&i| which(i)).collect();
                    let n = at.len().max(1) as f64;
                    (at.len(), at.iter().map(|i| (i % ow) as f64).sum::<f64>() / n, at.iter().map(|i| (i / ow) as f64).sum::<f64>() / n)
                };
                let masked = middle(&|i| now[0][i] < was[0][i] - 1e-4);
                let marks = mark_of(&was[0], ow, name == "slide");
                let around = if size == "full" { 1.5 } else { 1.0 };
                assert!((masked.1 - marks.0).abs() < around && (masked.2 - marks.1).abs() < around, "{case}: mask {masked:?}, mark {marks:?}");
                // A disc of 0.48 mm: 45 pixels across, 1600 in all.
                let want = if size == "full" { 1620.0 } else { 1620.0 * (200.0 / w as f64).powi(2) };
                assert!((masked.0 as f64 / want - 1.0).abs() < 0.15, "{case}: {} px for {want}", masked.0);
            }
        }
    }
}

/// The middle of the square mark of [`a_mask_stays_on_its_subject`] in a
/// positive `w` pixels wide: the pixels whose neighbours a few pixels away
/// differ from them the most.
fn mark_of(p: &[f32], w: usize, bright: bool) -> (f64, f64) {
    let h = p.len() / w;
    let r = (w.max(h) / 20).max(4);
    let mut steps = Vec::new();
    for y in r..h - r {
        for x in r..w - r {
            let v = p[y * w + x];
            let around = [p[(y - r) * w + x], p[(y + r) * w + x], p[y * w + x - r], p[y * w + x + r]].iter().sum::<f32>() / 4.0;
            steps.push((if bright { v - around } else { around - v }, x as f64, y as f64));
        }
    }
    let most = steps.iter().map(|s| s.0).fold(0.0, f32::max);
    let mark: Vec<_> = steps.iter().filter(|s| s.0 > 0.6 * most).collect();
    let n = mark.len().max(1) as f64;
    (mark.iter().map(|s| s.1).sum::<f64>() / n, mark.iter().map(|s| s.2).sum::<f64>() / n)
}

/// A part of a frame rendered alone (`render_parts`) has the pixels of
/// the whole frame's render there: at the corners, the edges and the
/// middle, turned and mirrored, with grain, color noise and sharpening.
#[test]
fn a_part_renders_as_the_whole_frame_does() {
    use super::render::{render_parts, StageCache};
    use plenka_filmscan::frames::Rect;
    let d = tmp_dir("parts");
    let (w, h) = (260u32, 170u32);
    // The frame's settings, then the masks' alone.
    let by_frame = ["--grain", "0.6", "--color-noise", "0.5", "--sharpen", "0.8", "--clarity", "0.3", "--vignette", "-1.5", "--zone", "circle:1.4,0.9,0.6,0.4,20;exposure=1;clarity=-0.6"];
    let by_masks = ["--color-noise", "0", "--sharpen", "0", "--zone", "circle:1.4,0.9,0.6,0.4,20;follow;exposure=1;grain=0.7;sharpen=1", "--zone", "gradient:0.5,0,2,1;grain=0.4;sharpen=-0.3", "--toning", "sepia"];
    for (channels, flags) in [(3, &by_frame[..]), (1, &by_frame), (3, &by_masks), (1, &by_masks)] {
        let path = d.join(format!("{channels}.tiff"));
        // Grain: a pseudo-random pattern over the negative.
        let mut img = image16(w, h, channels, |x, y, c| negative(x, y, c, w, ((x * 7919 + y * 104_729 + c as u32 * 31) % 97) as f32 * 0.0015));
        img.resolution = 2400;
        save(&img, &path);
        let f = RollFrame { input: path, ir: None, outputs: Vec::new(), mask: None, args: None };
        let base = args(flags);
        let m = measure_frame(&f, &base, &Stderr).unwrap();
        let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &base, &Stderr).unwrap();
        let mut cache = StageCache::new(1 << 30);
        for (rotation, mirror) in [(0u16, false), (90, false), (180, true), (270, false), (90, true)] {
            let a = ConvertArgs { mirror, ..base.clone() };
            let load = || load_frame(&f, &a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap();
            let whole = render(load(), &Rendering { an: roll.of_frame(0), rotation, need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).unwrap();
            let (ow, oh) = (whole.width, whole.height);
            let planes = whole.planes.unwrap();
            let parts = [
                Rect { x: 0, y: 0, width: 40, height: 30 },
                Rect { x: ow - 33, y: oh - 21, width: 33, height: 21 },
                Rect { x: ow / 2 - 20, y: oh / 2 - 10, width: 41, height: 23 },
                Rect { x: 0, y: oh / 3, width: ow, height: 17 },
                Rect { x: ow - 1, y: 0, width: 1, height: oh },
            ];
            let got = render_parts(load(), (&mut cache, 3), &Rendering { an: roll.of_frame(0), rotation, need: Need::DISPLAY, a: &a, number: 1 }, &parts, &Stderr).unwrap();
            for (p, g) in parts.iter().zip(&got) {
                let want: Vec<Vec<f32>> = planes.iter().map(|q| plenka_filmscan::crop::crop_plane(q, ow, *p)).collect();
                assert!(want == *g, "{channels} channels, {rotation} deg, mirror {mirror}: {p:?}");
            }
        }
    }
}

/// The slow steps stop within themselves, not only between the steps: a
/// report asked from their threads (`Report::halt`) stops the deskew's
/// search, the deblur, local tone, the grain and the sharpening.
#[test]
fn a_slow_step_stops_within_itself() {
    use crate::progress::{Cancelled, Halt};
    /// Never cancelled between the steps; halted within them.
    struct Within;
    impl Halt for Within {
        fn halted(&self) -> bool {
            true
        }
    }
    impl Report for Within {
        fn event(&self, _: Event<'_>) {}
        fn halt(&self) -> Option<&dyn Halt> {
            Some(self)
        }
    }
    let d = tmp_dir("stop-within");
    let (w, h) = (600, 400);
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
    let f = RollFrame { input: d.join("a.tiff"), ir: None, outputs: Vec::new(), mask: None, args: None };
    let cancelled = |e: anyhow::Error| e.downcast_ref::<Cancelled>().is_some();
    // The deskew's search.
    let auto = ConvertArgs { deskew: CropArg::Auto, ..args(&[]) };
    assert!(measure_frame(&f, &auto, &Within).err().is_some_and(cancelled));
    // Each slow step of the render, alone.
    let a = args(&[]);
    let m = measure_frame(&f, &a, &Stderr).unwrap();
    let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
    for flags in [&["--deblur", "10"][..], &["--local", "0.5"], &["--clarity", "0.5"], &["--grain", "0.5"], &["--sharpen", "1"]] {
        let a = ConvertArgs { local: 0.0, ..args(flags) };
        let frame = load_frame(&f, &a, None, None, roll.picture(&m), &Stderr).unwrap();
        assert!(render(frame, &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, &Within).err().is_some_and(cancelled), "{flags:?}");
    }
}

/// What a frame's measuring found, given back, gives what measuring again
/// would: for a crop changed (lean and borders kept), and for the
/// export's second read. A straight frame's borders take the sides the
/// deskew searched: the same as searched again.
#[test]
fn known_measurements_are_not_searched_again() {
    let d = tmp_dir("known");
    let (w, h) = (1500u32, 1000u32);
    for (k, deg) in [0.8f64, 0.0].into_iter().enumerate() {
        let (sin, cos) = deg.to_radians().sin_cos();
        let mut img = image16(w, h, 1, |x, y, _| {
            let (cx, cy) = (x as f64 - 749.5, y as f64 - 499.5);
            let (u, v) = (cos * cx + sin * cy + 749.5, -sin * cx + cos * cy + 499.5);
            let edge = u.min(v).min(1499.0 - u).min(999.0 - v);
            if edge < 20.0 {
                0.001
            } else if edge < 60.0 {
                0.8
            } else {
                (0.3 + 0.1 * (u * 0.07).sin() * (v * 0.05).cos()) as f32
            }
        });
        img.resolution = 1000;
        let path = d.join(format!("{k}.tiff"));
        save(&img, &path);
        let f = RollFrame { input: path, ir: None, outputs: Vec::new(), mask: None, args: None };
        let set = |crop: CropArg, deskew: CropArg, flags: &[&str]| ConvertArgs { crop, deskew, ..args(flags) };
        let auto = set(CropArg::Auto, CropArg::Auto, &[]);
        let first = measure_frame(&f, &auto, &Stderr).unwrap();
        assert_eq!(first.skew.is_some(), deg != 0.0, "{deg}: {:?}", first.skew);
        assert!(first.borders.is_some());
        if deg == 0.0 {
            let alone = measure_frame(&f, &set(CropArg::Auto, CropArg::None, &[]), &Stderr).unwrap();
            assert_eq!(first.borders, alone.borders);
        }
        // A ratio chosen, then the crop turned on from none: measured
        // again with what was found.
        let ratio = set(CropArg::Auto, CropArg::Auto, &["--ratio", "1:1"]);
        let none = set(CropArg::None, CropArg::Auto, &[]);
        let without = measure_frame(&f, &none, &Stderr).unwrap();
        for (a, known) in [(&ratio, first.known()), (&auto, without.known())] {
            let (again, _) = measure_with_proxy(&f, a, 60, Some(&known), &Stderr).unwrap();
            let (fresh, _) = measure_with_proxy(&f, a, 60, None, &Stderr).unwrap();
            assert_eq!(format!("{again:?}"), format!("{fresh:?}"), "{deg}");
        }
    }
}

#[test]
fn an_angle_turns_the_picture_and_shrinks_it() {
    let d = tmp_dir("angle");
    let (w, h) = (240, 160);
    // A bright vertical bar in the middle of the picture.
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, if (118..122).contains(&x) { 0.8 } else { 0.0 })), &d.join("a.tiff"));
    let f = RollFrame { input: d.join("a.tiff"), ir: None, outputs: Output::of_args(&d.join("a-pos.tiff"), &ConvertArgs::default()), mask: None, args: None };
    // Where the bar is (its brightest column) on a row of the positive.
    let bar = |r: &Rendered, y: usize| {
        let p = &r.planes.as_ref().unwrap()[1];
        (0..r.width).max_by(|&a, &b| p[y * r.width + a].total_cmp(&p[y * r.width + b])).unwrap() as f64
    };
    for (flags, lean) in [(&["--angle", "4"][..], -1.0), (&["--angle", "-4"], 1.0), (&["--angle", "4", "--mirror"], -1.0)] {
        let a = args(flags);
        let (m, proxy) = measure_with_proxy(&f, &a, 120, None, &Stderr).unwrap();
        let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
        let frame = load_frame(&f, &a, None, None, roll.picture(&m), &Stderr).unwrap();
        let (fw, fh) = (frame.img.width as usize, frame.img.height as usize);
        // Shrunk, the scan's proportions kept: no corner from outside it.
        assert!(fw < 230 && fh < 155 && ((fw as f64 - 1.0) / (fh as f64 - 1.0) - 239.0 / 159.0).abs() < 0.03, "{flags:?}: {fw} x {fh}");
        let out = render(frame, &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).unwrap();
        // Turned clockwise, a vertical bar leans: lower down, further left
        // (mirrored after the turn: the positive still turned clockwise).
        let slope = (bar(&out, out.height - 10) - bar(&out, 10)) / (out.height - 20) as f64;
        assert!((slope - lean * 4f64.to_radians().tan()).abs() < 0.03, "{flags:?}: {slope}");
        // The preview cuts the same picture.
        let at = proxy.picture(&a, &roll, &m).unwrap();
        assert_eq!((at.width, at.height), (fw, fh), "{flags:?}");
        let p = proxy.cut(&a, &roll, &m);
        let k = p.img.width as f64 / p.img.height as f64;
        assert!((k - fw as f64 / fh as f64).abs() < 0.05, "{flags:?}: {k}");
    }
    use clap::Parser;
    assert!(crate::testcli::Convert::try_parse_from(["plenka", "in.tiff", "-o", "o.tiff", "--angle", "60"]).is_err());
    assert!(crate::testcli::Convert::try_parse_from(["plenka", "in.tiff", "-o", "o.tiff", "--angle", "-12.5"]).is_ok());
}

/// `--perspective auto`: posts put upright alike in the preview, a load that
/// is given what was found and one that is not; the analysis is the same as
/// without it; a picture without lines stays as it is.
#[test]
fn a_perspective_is_found() {
    use plenka_filmscan::perspective::{Tilt, Warp};
    let d = tmp_dir("perspective-auto");
    let (w, h) = (720, 480);
    let onto = Warp { tilt: Some(Tilt { vertical: 9.0, horizontal: 0.0, focal: 27.0 }), ..Warp::default() }.onto((720.0, 480.0));
    let on = |x: u32, y: u32| onto.apply(x as f64 + 0.5, y as f64 + 0.5).0.rem_euclid(110.0) < 40.0;
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, if on(x, y) { 0.6 } else { 0.0 })), &d.join("a.tiff"));
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("b.tiff"));
    let frame = |n: &str| RollFrame { input: d.join(format!("{n}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}-pos.tiff")), &ConvertArgs::default()), mask: None, args: None };
    let f = frame("a");
    let (a, none) = (args(&["--perspective", "auto", "--angle", "1"]), args(&["--angle", "1"]));
    let (m, proxy) = measure_with_proxy(&f, &a, 720, None, &Stderr).unwrap();
    let t = m.upright.unwrap().unwrap().tilt.unwrap();
    assert!((t.vertical - 9.0).abs() < 0.5 && t.horizontal.abs() < 0.5, "{t:?}");
    let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
    let loaded = load_frame(&f, &a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap();
    assert!(loaded.planes == load_frame(&f, &a, None, None, roll.picture(&m), &Stderr).unwrap().planes);
    assert!(loaded.planes == proxy.cut(&a, &roll, &m).planes);
    // The angle asked for, on top.
    assert_eq!(warp_of(&a, m.upright).degrees, 1.0 + m.upright.unwrap().unwrap().degrees);
    // The buttons of the interface find it whatever the setting.
    assert!(proxy.upright(&none, plenka_filmscan::upright::Which::Auto).is_ok());
    let plain = measure_frame(&f, &none, &Stderr).unwrap();
    assert_eq!(plain.upright, None);
    let before = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&plain), &none, &Stderr).unwrap();
    assert_eq!(format!("{:?}", before.analysis), format!("{:?}", roll.analysis));
    // A picture set by hand shows no more of the film's edge.
    let edge = plenka_filmscan::frames::Rect { x: 40, y: 30, width: 600, height: 400 };
    let hand = args(&["--perspective", "auto", "--picture", "1,1,3,3"]);
    let r = cut_region(&hand, (720, 480), 254.0, Some(edge));
    assert_eq!((r.x, r.y, r.width, r.height), (10, 10, 630, 420));
    assert!(measure_frame(&frame("b"), &a, &Stderr).unwrap().upright.unwrap().is_err());
    // Written, alone and in a roll, as the steps make it.
    convert_roll(&[frame("a"), frame("b")], &a, &Stderr).unwrap();
    assert!(d.join("a-pos.tiff").exists() && d.join("b-pos.tiff").exists());
}

/// Two posts that lean towards each other, put upright: in the export, the
/// preview, and the DNG's planes; the pipette reads what is shown.
#[test]
fn a_perspective_is_put_right() {
    use plenka_filmscan::perspective::{Tilt, Warp};
    let d = tmp_dir("perspective");
    let (w, h) = (360, 240);
    // As a camera pointed 12 degrees up sees two upright posts.
    let back = Warp { tilt: Some(Tilt { vertical: 12.0, horizontal: 0.0, focal: 27.0 }), ..Warp::default() }.back((360.0, 240.0));
    let ends = |x: f64| (back.apply(x, 30.0), back.apply(x, 210.0));
    let posts = [ends(110.0), ends(250.0)];
    let on = |x: u32, y: u32| posts.iter().any(|(a, b)| (a.0 + (y as f64 - a.1) * (b.0 - a.0) / (b.1 - a.1) - x as f64).abs() < 2.5);
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, if on(x, y) { 0.8 } else { 0.0 })), &d.join("a.tiff"));
    let f = RollFrame { input: d.join("a.tiff"), ir: None, outputs: Output::of_args(&d.join("a-pos.tiff"), &ConvertArgs::default()), mask: None, args: None };
    // The brightest column of the left half of a row.
    let post = |p: &[f32], w: usize, y: usize| (0..w / 2).max_by(|&a, &b| p[y * w + a].total_cmp(&p[y * w + b])).unwrap() as f64;
    let lean = |p: &[f32], w: usize, h: usize| (post(p, w, h - 8) - post(p, w, 8)).abs() / h as f64;
    for (flags, straight) in [(&[][..], false), (&["--perspective", "12,0"], true), (&["--perspective", "12,0,27", "--stretch", "20", "--mirror"], true)] {
        let a = args(flags);
        let (m, proxy) = measure_with_proxy(&f, &a, 360, None, &Stderr).unwrap();
        let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
        let frame = load_frame(&f, &a, None, None, roll.picture(&m), &Stderr).unwrap();
        let at = proxy.picture(&a, &roll, &m);
        assert_eq!(at.map_or((w as usize, h as usize), |r| (r.width, r.height)), (frame.img.width as usize, frame.img.height as usize), "{flags:?}");
        // At the scan's size, the preview is the frame loaded.
        assert!(proxy.cut(&a, &roll, &m).planes == frame.planes, "{flags:?}");
        let (fw, place, planes) = (frame.img.width as usize, frame.place, frame.planes.clone());
        let out = render(frame, &Rendering { an: roll.of_frame(0), rotation: 0, need: Need { display: true, linear: true }, a: &a, number: 1 }, &Stderr).unwrap();
        let k = lean(&out.planes.as_ref().unwrap()[1], out.width, out.height);
        assert_eq!(k < 0.012, straight, "{flags:?}: {k}");
        // The pipette reads the pixel seen there; so does a mask's place.
        let (px, py) = (fw / 3, planes[0].len() / fw / 4);
        let t = proxy.sample(at, warp_of(&a, None), ((px as f32 + 0.5) / fw as f32, (py as f32 + 0.5) / (planes[0].len() / fw) as f32), 0.001);
        assert!((t[1] - planes[1][py * fw + px]).abs() < 0.05, "{flags:?}: {} {}", t[1], planes[1][py * fw + px]);
        let (x, y) = place.at(px as f64 + 0.5, py as f64 + 0.5);
        let mm = 25.4 / proxy.whole().resolution as f64;
        let (sx, sy) = warp_of(&a, None).back((w as f64, h as f64)).apply((at.map_or(0, |r| r.x) + px) as f64 + 0.5, (at.map_or(0, |r| r.y) + py) as f64 + 0.5);
        assert!((x - sx * mm).abs() < 1e-6 && (y - sy * mm).abs() < 1e-6, "{flags:?}");
    }
    use clap::Parser;
    assert_eq!(args(&["--perspective", "Auto"]).perspective, crate::settings::Perspective::Auto);
    let read = |s: &str| crate::testcli::Convert::try_parse_from(["plenka", "in.tiff", "-o", "o.tiff", "--perspective", s]).map(|c| c.convert.perspective);
    use crate::settings::Perspective;
    assert_eq!(read("-4.5, 2").unwrap(), Perspective::Tilt { vertical: -4.5, horizontal: 2.0, focal: None });
    assert_eq!(read("none").unwrap(), Perspective::None);
    for wrong in ["4", "50,0", "1,2,5", "1,2,3,4", "a,b", "nan,1", ""] {
        assert!(read(wrong).is_err(), "{wrong}");
    }
    for wrong in ["-60", "101", "inf"] {
        assert!(crate::testcli::Convert::try_parse_from(["plenka", "in.tiff", "-o", "o.tiff", "--stretch", wrong]).is_err());
    }
}

#[test]
fn a_ratio_cuts_the_picture_about_its_center() {
    let d = tmp_dir("ratio");
    let (w, h) = (120, 80);
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
    let f = RollFrame { input: d.join("a.tiff"), ir: None, outputs: Output::of_args(&d.join("a-pos.tiff"), &ConvertArgs::default()), mask: None, args: None };
    for (flags, want) in [(&["--ratio", "1:1"][..], (80, 80)), (&["--ratio", "6x7"], (99, 80)), (&["--picture", "0,0,0.5,0.6", "--ratio", "2:3"], (38, 57))] {
        let a = args(flags);
        let (m, proxy) = measure_with_proxy(&f, &a, 60, None, &Stderr).unwrap();
        let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
        let frame = load_frame(&f, &a, None, None, roll.picture(&m), &Stderr).unwrap();
        assert_eq!((frame.img.width as usize, frame.img.height as usize), want, "{flags:?}");
        // The previews have the same proportions.
        let at = proxy.picture(&a, &roll, &m).unwrap();
        assert_eq!((at.width, at.height), want, "{flags:?}");
        let preview = proxy.frame(Some(at));
        let k = preview.img.width as f64 / preview.img.height as f64;
        assert!((k - want.0 as f64 / want.1 as f64).abs() < 0.05, "{flags:?}: {k}");
    }
    // Free: the whole scan, as without the option.
    let a = args(&[]);
    let (m, proxy) = measure_with_proxy(&f, &a, 60, None, &Stderr).unwrap();
    let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
    assert_eq!(proxy.picture(&a, &roll, &m), None);
}

#[test]
fn the_settings_file_sets_the_roll_and_a_frame() {
    let d = tmp_dir("settings-file");
    let (w, h) = (120, 80);
    for n in ["01", "02"] {
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join(format!("r-{n}.tiff")));
    }
    let out = d.join("out");
    std::fs::create_dir(&out).unwrap();
    let inputs = || vec![d.join("r-01.tiff"), d.join("r-02.tiff")];
    let mean = |n: u32| {
        let img = tiff::read(&positive(&d, &out, n)).unwrap();
        let g = crate::imageops::to_gray(&img);
        (img.width, img.height, g.data.iter().sum::<f32>() / g.data.len() as f32)
    };
    convert_files(ConvertFiles { inputs: inputs(), output: Some(out.clone()), no_ice: true, film: None }, &args(&[]), &Layer::default(), &Library::default(), &Stderr).unwrap();
    let (_, _, plain) = mean(2);
    // The roll turned, frame 2 kept upright and brighter.
    std::fs::write(d.join("plenka.toml"), "crop = \"none\"\nrotate = 90\n[frames.2]\nrotate = 0\nexposure = 1.5\n").unwrap();
    convert_files(ConvertFiles { inputs: inputs(), output: Some(out.clone()), no_ice: true, film: None }, &args(&[]), &Layer::default(), &Library::default(), &Stderr).unwrap();
    assert_eq!(mean(1).0, h);
    let (bw, _, bright) = mean(2);
    assert!(bw == w && bright > plain + 0.05, "{bw} {bright} {plain}");
    // The command line's options set the roll over the file's.
    let given = Layer::given(&<crate::testcli::Convert as clap::CommandFactory>::command().try_get_matches_from(["plenka", "x", "-o", "y", "--rotate", "180"]).unwrap());
    convert_files(ConvertFiles { inputs: inputs(), output: Some(out.clone()), no_ice: true, film: None }, &args(&[]), &given, &Library::default(), &Stderr).unwrap();
    assert_eq!(mean(1).0, w);
}

/// Two scans of one number (two rolls' in one folder) both take the
/// settings of that frame.
#[test]
fn two_scans_of_one_number_take_its_settings() {
    let d = tmp_dir("one-number");
    let (w, h) = (120, 80);
    let inputs: Vec<_> = ["a-01.tiff", "b-01.tiff"].iter().map(|n| d.join(n)).collect();
    for p in &inputs {
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), p);
    }
    std::fs::write(d.join("plenka.toml"), "crop = \"none\"\nrotate = 0\nname = \"{scan}-positive\"\n[frames.1]\nrotate = 90\n").unwrap();
    let out = d.join("out");
    std::fs::create_dir(&out).unwrap();
    convert_files(ConvertFiles { inputs, output: Some(out.clone()), no_ice: true, film: None }, &args(&[]), &Layer::default(), &Library::default(), &Stderr).unwrap();
    for n in ["a", "b"] {
        assert_eq!(tiff::read(&out.join(format!("{n}-01-positive.tiff"))).unwrap().width, h, "{n}");
    }
}

#[test]
fn points_and_curve_of_the_roll_and_a_frame() {
    let d = tmp_dir("points-curve");
    let (w, h) = (120, 80);
    for n in ["01", "02"] {
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join(format!("r-{n}.tiff")));
    }
    let out = d.join("out");
    std::fs::create_dir(&out).unwrap();
    let mean = |n: u32| {
        let g = crate::imageops::to_gray(&tiff::read(&positive(&d, &out, n)).unwrap());
        g.data.iter().sum::<f32>() / g.data.len() as f32
    };
    let run = |toml: &str| {
        std::fs::write(d.join("plenka.toml"), toml).unwrap();
        convert_files(ConvertFiles { inputs: vec![d.join("r-01.tiff"), d.join("r-02.tiff")], output: Some(out.clone()), no_ice: true, film: None }, &args(&[]), &Layer::default(), &Library::default(), &Stderr)
    };
    run("crop = \"none\"\nrotate = 0\n").unwrap();
    let plain = mean(2);
    // Frame 2 with a curve lifting the midtones; frame 1 as it was.
    run("crop = \"none\"\nrotate = 0\n[frames.2]\ncurve = \"0.5:0.7\"\n").unwrap();
    assert!(mean(2) > plain + 0.05 && (mean(1) - plain).abs() < 1e-6, "{} {} {plain}", mean(2), mean(1));
    // A classic curve by its name, as its points.
    let points = |n: u32| tiff::read(&positive(&d, &out, n)).unwrap().data;
    run("crop = \"none\"\nrotate = 0\n[frames.2]\ncurve = \"0.25:0.15,0.75:0.86\"\n").unwrap();
    let by_points = points(2);
    run("crop = \"none\"\nrotate = 0\n[frames.2]\ncurve = \"strong-contrast\"\n").unwrap();
    assert!(points(2) == by_points);
    // Frame 2's white point low (a thin density): brighter, the
    // exposure made 0.
    run("crop = \"none\"\nrotate = 0\n[frames.2]\nwhite-point = \"0.5,0.5,0.5\"\n").unwrap();
    assert!(mean(2) > plain + 0.05, "{} {plain}", mean(2));
    // The roll's exposure and points set, frame 2's automatic again.
    run("crop = \"none\"\nrotate = 0\nexposure = 3.0\n[frames.2]\nexposure = \"auto\"\n").unwrap();
    assert!((mean(2) - plain).abs() < 1e-6 && mean(1) > plain + 0.05, "{} {} {plain}", mean(2), mean(1));
    let roll = "crop = \"none\"\nrotate = 0\nblack-point = \"0.6,0.6,0.6\"\nwhite-point = \"2,2,2\"\n[frames.2]\n";
    run(&format!("{roll}black-point = \"auto\"\nwhite-point = \"auto\"\n")).unwrap();
    assert!((mean(2) - plain).abs() < 1e-6 && mean(1) < plain - 0.02, "{} {} {plain}", mean(2), mean(1));
    // A black point high: darker.
    run("crop = \"none\"\nrotate = 0\nblack-point = \"0.6,0.6,0.6\"\n").unwrap();
    assert!(mean(1) < plain - 0.02, "{} {plain}", mean(1));
    // A color scan takes r,g,b.
    let err = run("crop = \"none\"\nrotate = 0\nblack-point = 0.6\n").unwrap_err();
    assert!(err.to_string().contains("r,g,b"), "{err}");
    // A gray scan takes one value.
    let gray = d.join("g");
    std::fs::create_dir(&gray).unwrap();
    save(&image16(w, h, 1, |x, y, _| negative(x, y, 1, w, 0.0)), &gray.join("g-01.tiff"));
    let frames = [RollFrame { input: gray.join("g-01.tiff"), ir: None, outputs: Output::of_args(&gray.join("p.tiff"), &ConvertArgs::default()), mask: None, args: None }];
    let err = convert_roll(&frames, &args(&["--white-point", "1,1,1"]), &Stderr).unwrap_err();
    assert!(err.to_string().contains("one value"), "{err}");
    // A frame's own angle; out of range, refused.
    run("crop = \"none\"\nrotate = 0\n[frames.2]\nangle = -1.5\n").unwrap();
    assert!(run("crop = \"none\"\nrotate = 0\n[frames.2]\nangle = 60\n").is_err());
}

#[test]
fn a_pipette_reads_the_mean_around_a_place() {
    let d = tmp_dir("pipette");
    let (w, h) = (120, 80);
    // Left half 0.2, right half 0.6 in every channel.
    save(&image16(w, h, 3, |x, _, _| if x < 60 { 0.2 } else { 0.6 }), &d.join("a.tiff"));
    let f = RollFrame { input: d.join("a.tiff"), ir: None, outputs: Vec::new(), mask: None, args: None };
    let proxy = load_proxy(&f, &args(&[]), None, None, Some(60), &Stderr).unwrap();
    let near = |v: Vec<f32>, want: f32| v.iter().all(|t| (t - want).abs() < 0.01);
    assert!(near(proxy.sample(None, 0.0, (0.1, 0.5), 0.1), 0.2));
    assert!(near(proxy.sample(None, 0.0, (0.9, 0.5), 0.1), 0.6));
    // In the picture's fractions: its right edge is the scan's middle.
    let picture = Some(plenka_filmscan::frames::Rect { x: 0, y: 0, width: 60, height: 80 });
    assert!(near(proxy.sample(picture, 0.0, (0.25, 0.5), 0.1), 0.2));
    // A square over the edge reads between the two.
    let mid = proxy.sample(None, 0.0, (0.5, 0.5), 1.0)[0];
    assert!(mid > 0.25 && mid < 0.55, "{mid}");
    // In the scan turned by 30°: the middle of the top edge is, turned
    // back, left of the middle; the bottom's right of it.
    assert!(near(proxy.sample(None, 30.0, (0.5, 0.05), 0.1), 0.2));
    assert!(near(proxy.sample(None, 30.0, (0.5, 0.95), 0.1), 0.6));
}

/// The infrared's defects drawn small lie where they are on the frame,
/// straightened with it, and the smallest is not lost.
#[test]
fn defects_lie_on_their_frame() {
    let d = tmp_dir("defects");
    let (w, h) = (400usize, 240usize);
    save(&image16(w as u32, h as u32, 3, |x, y, _| if x == 300 && y == 60 { 0.9 } else { 0.1 }), &d.join("a.tiff"));
    let f = RollFrame { input: d.join("a.tiff"), ir: None, outputs: Vec::new(), mask: None, args: None };
    let a = args(&[]);
    let mut m = measure_frame(&f, &a, &Stderr).unwrap();
    for skew in [None, Some(plenka_filmscan::deskew::Skew { horizontal: 2.0, vertical: -1.0 })] {
        m.skew = skew;
        let proxy = load_proxy(&f, &ConvertArgs { deskew: CropArg::Auto, ..a.clone() }, None, Some(&m.known()), None, &Stderr).unwrap();
        m.mask = None;
        assert!(proxy.defects(&m, 400).is_none());
        let mut mask = vec![0u8; w * h];
        mask[60 * w + 300] = 255;
        m.mask = Some(mask);
        let brightest = |p: &[f32]| (0..p.len()).max_by(|&a, &b| p[a].total_cmp(&p[b])).unwrap();
        let seen = proxy.frame(None);
        let at = brightest(&seen.planes[0]);
        for edge in [400, 100] {
            let found = proxy.defects(&m, edge).unwrap().frame(None);
            let (fw, k) = (found.img.width as usize, w / found.img.width as usize);
            let it = brightest(&found.planes[0]);
            assert!(found.planes[0][it] >= 0.25, "{}", found.planes[0][it]);
            let off = |a: usize, b: usize| a.abs_diff(b);
            assert!(off(it % fw, at % w / k) <= 1 && off(it / fw, at / w / k) <= 1, "{skew:?} {edge}: {:?}, {:?}", (it % fw, it / fw), (at % w, at / w));
        }
    }
}

#[test]
fn a_preview_matches_the_full_render_reduced() {
    let d = tmp_dir("proxy");
    let (w, h) = (600, 400);
    // A scene with detail at several scales, so that grain, sharpening
    // and local tone all act.
    let scene = |x: u32, y: u32, c: usize| {
        let fine = ((x * 7 + y * 13) % 11) as f32 / 11.0 * 0.08;
        let shape = if (x / 60 + y / 50).is_multiple_of(2) { 0.4 } else { 0.0 };
        negative(x, y, c, w, shape + fine - 0.2)
    };
    save(&image16(w, h, 3, scene), &d.join("a.tiff"));
    let f = RollFrame { input: d.join("a.tiff"), ir: None, outputs: Output::of_args(&d.join("a-pos.tiff"), &ConvertArgs::default()), mask: None, args: None };
    let a = args(&["--grain", "0.5", "--rotate", "90"]);
    let (m, proxy) = measure_with_proxy(&f, &a, 150, None, &Stderr).unwrap();
    let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
    let full = render(load_frame(&f, &a, None, None, roll.picture(&m), &Stderr).unwrap(), &Rendering { an: roll.of_frame(0), rotation: roll.rotations[0], need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).unwrap();
    let space = plenka_filmscan::color::Space::Srgb;
    let (reduced, rw, rh) = plenka_filmscan::resize::reduce(full.planes.as_ref().unwrap(), full.width, full.height, 150, space);
    let preview = render(proxy.frame(roll.picture(&m)), &Rendering { an: roll.of_frame(0), rotation: roll.rotations[0], need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).unwrap();
    assert_eq!((preview.width, preview.height), (rw, rh));
    assert_eq!((rw, rh), (100, 150));
    let planes = preview.planes.unwrap();
    let n = (rw * rh * 3) as f32;
    let diff: f32 = planes.iter().zip(&reduced).flat_map(|(p, q)| p.iter().zip(q).map(|(a, b)| (a - b).abs())).sum::<f32>() / n;
    assert!(diff < 0.01, "mean difference {diff}");
}

/// The frame kept at full size renders what the frame loaded does.
#[test]
fn a_kept_frame_renders_as_the_loaded_one() {
    let d = tmp_dir("kept");
    let (w, h) = (300, 200);
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, if (x / 40 + y / 30) % 2 == 0 { 0.3 } else { -0.2 })), &d.join("a.tiff"));
    let f = RollFrame { input: d.join("a.tiff"), ir: None, outputs: Output::of_args(&d.join("a-pos.tiff"), &ConvertArgs::default()), mask: None, args: None };
    for flags in [&["--grain", "0.5", "--rotate", "90"][..], &["--picture", "1,1,20,15"], &[], &["--angle", "3"], &["--angle", "-2", "--picture", "1,1,20,15", "--mirror"], &["--angle", "-2", "--picture", "0.5,0.3,2,1.5", "--zone", "circle:1.5,1,0.5,0.4;exposure=-1;clarity=0.4"]] {
        let mut a = args(flags);
        if flags.is_empty() {
            a.crop = CropArg::Auto;
        }
        let m = measure_frame(&f, &a, &Stderr).unwrap();
        let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
        let loaded = render(load_frame(&f, &a, None, None, roll.picture(&m), &Stderr).unwrap(), &Rendering { an: roll.of_frame(0), rotation: roll.rotations[0], need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).unwrap();
        let kept = load_proxy(&f, &a, None, Some(&m.known()), None, &Stderr).unwrap();
        let again = render(kept.cut(&a, &roll, &m), &Rendering { an: roll.of_frame(0), rotation: roll.rotations[0], need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).unwrap();
        assert_eq!((again.width, again.height), (loaded.width, loaded.height), "{flags:?}");
        assert!(again.planes == loaded.planes, "{flags:?}");
        let half = kept.reduced(150);
        assert_eq!((half.long_edge(), half.whole().scan), (150, (300, 200)));
    }
}

#[test]
fn reduced_outputs_instead_and_besides() {
    let d = tmp_dir("reduced");
    let (w, h) = (240, 160);
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
    let out = d.join("out");
    std::fs::create_dir(&out).unwrap();
    // Instead: the positive itself at 120 px; besides: a JPEG at 60 px.
    convert_files(ConvertFiles { inputs: vec![d.join("a.tiff")], output: Some(out.clone()), no_ice: true, film: None }, &args(&["--resize", "120", "--extra", "jpeg:60", "--name", "{scan}-positive"]), &Layer::default(), &Library::default(), &crate::progress::Stderr).unwrap();
    let pos = tiff::read(&out.join("a-positive.tiff")).unwrap();
    assert_eq!((pos.width, pos.height, pos.resolution), (120, 80, 1200));
    assert!(out.join("a-positive-60.jpg").exists());
    // Never enlarged; the reduced copies are not inputs on a second run.
    convert_files(ConvertFiles { inputs: vec![d.join("a.tiff"), out.join("a-positive-60.jpg")], output: Some(out.clone()), no_ice: true, film: None }, &args(&["--extra", "tiff:1000", "--format", "tiff", "--name", "{scan}-positive"]), &Layer::default(), &Library::default(), &crate::progress::Stderr)
    .unwrap();
    let copy = tiff::read(&out.join("a-positive-1000.tiff")).unwrap();
    assert_eq!((copy.width, copy.height), (w, h));
    // A copy named as another frame's positive: refused, nothing written.
    std::fs::copy(d.join("a.tiff"), d.join("a-60.tiff")).unwrap();
    let both = vec![d.join("a.tiff"), d.join("a-60.tiff")];
    let err = convert_files(ConvertFiles { inputs: both, output: Some(d.join("both/")), no_ice: true, film: None }, &args(&["--extra", "tiff:60", "--name", "{scan}"]), &Layer::default(), &Library::default(), &crate::progress::Stderr).unwrap_err();
    assert!(err.to_string().contains("a-60.tiff") && !d.join("both/a.tiff").exists(), "{err}");
    // The recipes' options, where none is used; those without --convert.
    let given = |flags: &[&str]| Layer::given(&<crate::testcli::Convert as clap::CommandFactory>::command().try_get_matches_from([&["plenka", "x", "-o", "y"], flags].concat()).unwrap());
    let on = given(&["--border-on", "web"]);
    let err = convert_files(ConvertFiles { inputs: vec![d.join("a.tiff")], output: Some(d.join("on/")), no_ice: true, film: None }, &args(&["--border-on", "web"]), &on, &Library::default(), &crate::progress::Stderr).unwrap_err();
    assert!(err.to_string().contains("--border-on would do nothing"), "{err}");
    assert!(check_unconverted(&given(&["--compression", "none", "--ice-width", "0.5", "--dust-warn", "2"])).is_ok());
    let err = check_unconverted(&given(&["--contact-sheet", "--ice-width", "0.5"])).unwrap_err().to_string();
    assert!(err.starts_with("--contact-sheet would do nothing"), "{err}");
    // DNG stays full size.
    let err = convert_files(ConvertFiles { inputs: vec![d.join("a.tiff")], output: Some(out.join("a.dng")), no_ice: true, film: None }, &args(&["--resize", "100"]), &Layer::default(), &Library::default(), &crate::progress::Stderr).unwrap_err();
    assert!(err.to_string().contains("DNG"), "{err}");
}

/// A border around what `-o` writes and around a recipe's: the size is the
/// file's, the print's resolution the picture's, which is left as it was.
#[test]
fn positives_with_a_border() {
    let d = tmp_dir("bordered");
    let (w, h) = (240, 160);
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
    let run = |folder: &str, flags: &[&str]| {
        let flags = [&["--name", "{scan}-positive"], flags].concat();
        let given = Layer::given(&<crate::testcli::Convert as clap::CommandFactory>::command().try_get_matches_from([&["plenka", "x", "-o", "y"], &flags[..]].concat()).unwrap());
        convert_files(ConvertFiles { inputs: vec![d.join("a.tiff")], output: Some(d.join(folder)), no_ice: true, film: None }, &args(&flags), &given, &Library::default(), &Stderr).map(|_| tiff::read(&d.join(folder).join("a-positive.tiff")).unwrap())
    };
    let plain = run("plain/", &[]).unwrap();
    let framed = run("framed/", &["--border", "10,color=white,bottom=5,line=1.25,line-color=black"]).unwrap();
    assert_eq!((framed.width, framed.height, framed.resolution), (w + 32, h + 40, plain.resolution));
    let row = |i: &Image, x: u32, y: u32, n: u32| i.data[((y * i.width + x) * 6) as usize..][..(n * 6) as usize].to_vec();
    assert_eq!(row(&framed, 0, 0, framed.width), vec![255; framed.width as usize * 6]);
    assert_eq!(row(&framed, 14, 90, 2), vec![0; 12]);
    for y in 0..h {
        assert_eq!(row(&framed, 16, 16 + y, w), row(&plain, 0, y, w), "{y}");
    }
    // Reduced with its border, and the copy beside it too.
    let small = run("small/", &["--resize", "110", "--border", "5", "--extra", "tiff:55"]).unwrap();
    assert_eq!((small.width, small.resolution), (110, (plain.resolution as f64 * 104.0 / 240.0).round() as u32));
    assert_eq!(tiff::read(&d.join("small/a-positive-55.tiff")).unwrap().width, 55);
    // None: the same file.
    run("none/", &["--border", "none"]).unwrap();
    let bytes = |f: &str| std::fs::read(d.join(f).join("a-positive.tiff")).unwrap();
    assert_eq!(bytes("none"), bytes("plain"));
    // By a recipe, a square.
    let recipes = Recipes { list: vec![Recipe { size: Some(100), ratio: Some((1.0, 1.0)), ..Recipe::new("web", OutFormat::Tiff) }], default: vec!["web".into()] };
    convert_files(ConvertFiles { inputs: vec![d.join("a.tiff")], output: None, no_ice: true, film: None }, &args(&["--name", "x{frame}", "--border", "5"]), &Layer::default(), &Library { recipes: recipes.clone(), ..Library::default() }, &Stderr).unwrap();
    let square = std::fs::read_dir(d.join("web")).unwrap().next().unwrap().unwrap().path();
    let square = tiff::read(&square).unwrap();
    assert_eq!((square.width, square.height), (100, 100));
    // A caption in the border: the picture is the unsigned one; on the
    // picture where the border is too thin.
    let caption = Signatures { list: vec![Signature { text: "Ilford".into(), in_border: true, anchor: (0, 1), size: 6.0, ..Signature::new("caption") }], dir: d.to_path_buf() };
    let signed = |border: &str| {
        let recipe = |name: &str, signature: Option<String>| Recipe { signature, ..Recipe::new(name, OutFormat::Tiff) };
        let recipes = Recipes { list: vec![recipe("signed", Some("caption".into())), recipe("bare", None)], default: vec!["signed".into(), "bare".into()] };
        convert_files(ConvertFiles { inputs: vec![d.join("a.tiff")], output: None, no_ice: true, film: None }, &args(&["--name", "x{frame}", "--border", border]), &Layer::default(), &Library { recipes: recipes.clone(), signatures: caption.clone(), ..Library::default() }, &Stderr).unwrap();
        let read = |f: &str| tiff::read(&std::fs::read_dir(d.join(f)).unwrap().next().unwrap().unwrap().path()).unwrap();
        let (a, b) = (read("signed"), read("bare"));
        (0..a.height).filter(|&y| row(&a, 0, y, a.width) != row(&b, 0, y, a.width)).collect::<Vec<_>>()
    };
    let rows = signed("5,bottom=15");
    assert!(!rows.is_empty() && rows.iter().all(|&y| y >= 8 + h), "{rows:?}");
    let rows = signed("1");
    assert!(!rows.is_empty() && rows.iter().all(|&y| (2..2 + h).contains(&y)), "{rows:?}");
    // Not on a DNG.
    let err = run("dng/", &["--border", "5", "--format", "dng"]).unwrap_err().to_string();
    assert!(err.contains("DNG"), "{err}");
}

/// Some frames of a roll exported (the others without outputs): the same
/// files as the whole roll's export writes, on the whole roll's analysis,
/// measured before or not, each frame alone or not.
#[test]
fn some_frames_exported_as_with_the_whole_roll() {
    use crate::progress::Stderr;
    let d = tmp_dir("part");
    let (w, h) = (200, 120);
    for n in 1..=3 {
        // Each its own density: a frame analysed alone would differ.
        save(&image16(w, h, 1, |x, y, _| negative(x, y, 1, w, 0.0) * (1.0 - 0.2 * n as f32)), &d.join(format!("{n}.tiff")));
    }
    for extra in [&[][..], &["--per-frame"][..]] {
        let a = args(extra);
        let frames = |folder: &str, part: &[u32]| -> Vec<RollFrame> {
            std::fs::create_dir_all(d.join(folder)).unwrap();
            let outputs = |n: u32| if part.contains(&n) { Output::of_args(&d.join(folder).join(format!("{n}.tiff")), &a) } else { Vec::new() };
            (1..=3).map(|n| RollFrame { input: d.join(format!("{n}.tiff")), ir: None, outputs: outputs(n), mask: None, args: None }).collect()
        };
        convert_roll(&frames("whole", &[1, 2, 3]), &a, &Stderr).unwrap();
        let part = frames("part", &[2]);
        assert_eq!(convert_roll(&part, &a, &Stderr).unwrap().len(), 3);
        let kept = frames("kept", &[2]);
        let measured: Vec<Measured> = kept.iter().map(|f| measure_frame(f, &a, &Stderr).unwrap()).collect();
        convert_roll_measured(&kept, Some(&measured), &a, &Stderr).unwrap();
        for folder in ["part", "kept"] {
            assert_eq!(std::fs::read(d.join(folder).join("2.tiff")).unwrap(), std::fs::read(d.join("whole/2.tiff")).unwrap(), "{folder} {extra:?}");
            assert!(!d.join(folder).join("1.tiff").exists() && !d.join(folder).join("3.tiff").exists());
            std::fs::remove_dir_all(d.join(folder)).unwrap();
        }
    }
}

#[test]
fn contact_sheet_of_a_roll() {
    let d = tmp_dir("contact");
    let (w, h) = (200, 120);
    // Frames 1-2 on one strip, 3 on the next, as scan-frames records them.
    for (n, pos) in [(1, (2.0, 16.5)), (2, (2.0, 54.1)), (3, (62.0, 16.3))] {
        let img = image16(w, h, 1, |x, y, _| negative(x, y, 1, w, 0.0));
        let meta = tiff::ScanMeta { scanner: Some("Epson Perfection V850 Pro".into()), date: Some("2026:12:13 15:15:00".into()), position_mm: Some(pos), ..Default::default() };
        tiff::write_scan(std::fs::File::create(d.join(format!("roll-{n:02}.tiff"))).unwrap(), &img, &meta, tiff::Compression::default()).unwrap();
    }
    std::fs::write(d.join("roll.toml"), "lang = \"fr\"\nnumber = \"2026-014\"\n[frames.2]\nnote = \"La vache\"\n").unwrap();
    let frames: Vec<RollFrame> = (1..=3)
        .map(|n| RollFrame { input: d.join(format!("roll-{n:02}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}-pos.tiff")), &ConvertArgs::default()), mask: None, args: None })
        .collect();
    let sheet = d.join("sheet.pdf");
    convert_roll(&frames, &args(&["--contact", sheet.to_str().unwrap()]), &crate::progress::Stderr).unwrap();
    let pdf = std::fs::read(&sheet).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    // roll.toml was found next to the scans; the frames and the scan are
    // described (each word is drawn on its own).
    let text = String::from_utf8_lossy(&pdf);
    for s in ["(2026-014)", "(vache)", "(Epson)", "(Perfection)", "(Num\\351ris\\351)", "(2026-12-13)"] {
        assert!(text.contains(s), "{s}");
    }
    assert_eq!(text.matches(" Do Q").count(), 3);
    assert_eq!(text.matches("(Epson)").count(), 1);
    // Asked in plenka.toml: <the scans' folder>-contact.pdf next to the
    // positives.
    std::fs::write(d.join("plenka.toml"), "contact-sheet = true\n").unwrap();
    let out = d.join("out");
    std::fs::create_dir(&out).unwrap();
    let inputs = frames.iter().map(|f| f.input.clone()).collect();
    convert_files(ConvertFiles { inputs, output: Some(out.clone()), no_ice: true, film: None }, &args(&[]), &Layer::default(), &Library::default(), &crate::progress::Stderr).unwrap();
    let name = d.file_name().unwrap().to_string_lossy();
    assert!(out.join(format!("{name}-contact.pdf")).exists());
    std::fs::remove_file(d.join("plenka.toml")).unwrap();
    // A broken roll file stops the conversion before it starts.
    std::fs::write(d.join("roll.toml"), "number = ").unwrap();
    std::fs::remove_file(d.join("1-pos.tiff")).unwrap();
    assert!(convert_roll(&frames, &args(&["--contact", sheet.to_str().unwrap()]), &crate::progress::Stderr).is_err());
    assert!(!d.join("1-pos.tiff").exists());
}

#[test]
fn positives_carry_the_roll_information() {
    let d = tmp_dir("xmp");
    let (w, h) = (60, 40);
    for n in 1..=2 {
        save(&image16(w, h, 1, |x, y, _| negative(x, y, 1, w, 0.0)), &d.join(format!("roll-{n:02}.tiff")));
    }
    let has = |path: &Path, s: &str| std::fs::read(path).unwrap().windows(s.len()).any(|x| x == s.as_bytes());
    let frames = |ext: &str| -> Vec<RollFrame> {
        (1..=2)
            .map(|n| RollFrame { input: d.join(format!("roll-{n:02}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}.{ext}")), &ConvertArgs::default()), mask: None, args: None })
            .collect()
    };
    // No roll file: no XMP.
    convert_roll(&frames("tiff"), &args(&[]), &crate::progress::Stderr).unwrap();
    assert!(!has(&d.join("1.tiff"), "xmpmeta"));
    std::fs::write(d.join("roll.toml"), "camera = \"Pen F\"\n[frames.2]\nnote = \"La vache\"\n").unwrap();
    for ext in ["tiff", "jpg", "dng"] {
        convert_roll(&frames(ext), &args(&[]), &crate::progress::Stderr).unwrap();
        let (one, two) = (d.join(format!("1.{ext}")), d.join(format!("2.{ext}")));
        assert!(has(&one, "<tiff:Model>Pen F</tiff:Model>") && has(&one, "<plenka:Frame>1</plenka:Frame>"), "{ext}");
        assert!(has(&two, "La vache") && !has(&one, "La vache"), "{ext}");
    }
    assert!(has(&d.join("1.jpg"), "http://ns.adobe.com/xap/1.0/\0"));
    // EXIF too, but in a DNG the camera, which would say how to develop it.
    assert!(has(&d.join("1.jpg"), "Exif\0\0II*\0") && has(&d.join("1.jpg"), "Pen F\0") && has(&d.join("1.tiff"), "Pen F\0") && !has(&d.join("1.dng"), "Pen F\0"));
    // The TIFF positive still reads.
    assert_eq!(tiff::read(&d.join("2.tiff")).unwrap().width, w);
}

#[test]
fn bw_roll_with_dust() {
    let d = tmp_dir("bw-roll");
    let (w, h) = (200, 120);
    // White specks on the positive are dark on the negative.
    let speck = |x: u32, y: u32| (60..63).contains(&x) && (40..43).contains(&y);
    for (name, exposure) in [("1", 0.0), ("2", -0.4)] {
        let img = image16(w, h, 1, |x, y, _| if speck(x, y) { 0.0005 } else { negative(x, y, 1, w, exposure) });
        save(&img, &d.join(format!("{name}.tiff")));
    }
    let a = args(&["--dust", "--output-depth", "8"]);
    let frames: Vec<RollFrame> = ["1", "2"]
        .iter()
        .map(|n| RollFrame { input: d.join(format!("{n}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}-pos.tiff")), &a), mask: None, args: None })
        .collect();
    let dirt = convert_roll(&frames, &a, &crate::progress::Stderr).unwrap();
    assert!(dirt.iter().all(|d| matches!(d, Some(Dirt::Specks(n)) if *n > 0.0)), "{dirt:?}");
    let pos = tiff::read(&d.join("1-pos.tiff")).unwrap();
    assert_eq!((pos.width, pos.height, pos.color), (w, h, ColorFormat::Gray8));
}

/// `--dust` on color scans without an infrared pass: a negative's white
/// speck and a slide's dark one, in the positive, not in the DNG; a frame
/// loaded from its proxy keeps what cleaned it.
#[test]
fn color_frames_with_dust() {
    let d = tmp_dir("color-dust");
    let (w, h) = (400u32, 240u32);
    let speck = |x: u32, y: u32| (200..204).contains(&x) && (120..124).contains(&y);
    let grain = |x: u32, y: u32, c: usize| 1.0 + (((x * 31 + y * 17 + c as u32 * 7).wrapping_mul(2654435761) >> 16) % 100) as f32 * 2e-4;
    save(&image16(w, h, 3, |x, y, c| if speck(x, y) { 0.0005 } else { negative(x / 11 * 11, 0, c, w, 0.0) * grain(x, y, c) }), &d.join("n.tiff"));
    let base = ["--per-frame", "--deskew", "none", "--local", "0", "--rotate", "0"];
    for film in [RollFilm::Negative, RollFilm::Slide] {
        let plain = ConvertArgs { film, ..args(&base) };
        let dust = ConvertArgs { dust: true, ..plain.clone() };
        let f = RollFrame { input: d.join("n.tiff"), ir: None, outputs: Vec::new(), mask: None, args: None };
        let m = measure_frame(&f, &plain, &Stderr).unwrap();
        let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &plain, &Stderr).unwrap();
        let of = |a: &ConvertArgs, cleaned: bool| {
            let mut l = load_proxy(&f, a, None, Some(&m.known()), None, &Stderr).unwrap().frame(None);
            assert!(!l.cleaned);
            l.cleaned = cleaned;
            render(l, &Rendering { an: roll.of_frame(0), rotation: 0, need: Need { display: true, linear: true }, a, number: 1 }, &Stderr).unwrap()
        };
        let (off, on, ir) = (of(&plain, false), of(&dust, false), of(&dust, true));
        assert!(off.dirt.is_none() && ir.dirt.is_none() && matches!(on.dirt, Some(Dirt::Specks(n)) if n > 0.0), "{:?}", on.dirt);
        assert_eq!((&off.planes, &off.linear), (&ir.planes, &ir.linear));
        let at = 121 * w as usize + 201;
        assert!(off.linear.is_some() && off.linear == on.linear, "a raw keeps its dust");
        let (off, on) = (off.planes.unwrap(), on.planes.unwrap());
        for c in 0..3 {
            let beside = on[c][at + 12];
            assert!((on[c][at] - beside).abs() < 0.3 * (off[c][at] - beside).abs(), "{c}: {} {} {beside}", off[c][at], on[c][at]);
            assert_eq!(off[c][30 * w as usize + 50], on[c][30 * w as usize + 50]);
        }
    }
}

#[test]
fn bw_frame_with_dust_to_dng() {
    let d = tmp_dir("bw");
    let (w, h) = (200, 120);
    let img = image16(w, h, 1, |x, y, _| negative(x, y, 1, w, 0.0));
    save(&img, &d.join("bw.tiff"));
    let frames = [RollFrame { input: d.join("bw.tiff"), ir: None, outputs: Output::of_args(&d.join("bw.dng"), &ConvertArgs::default()), mask: None, args: None }];
    let dirt = convert_roll(&frames, &args(&["--dust", "--rotate", "270"]), &crate::progress::Stderr).unwrap();
    assert!(matches!(dirt[0], Some(Dirt::Specks(_))));
    let dng = std::fs::read(d.join("bw.dng")).unwrap();
    let back = tiff::parse(&dng).unwrap();
    assert_eq!((back.width, back.height, back.color), (h, w, ColorFormat::Gray16));
}

#[test]
fn dust_warning_thresholds() {
    let default = args(&[]);
    assert!(Dirt::Infrared(2.4).too_much(&default) && !Dirt::Infrared(0.9).too_much(&default));
    assert!(Dirt::Specks(20.0).too_much(&default) && !Dirt::Specks(11.0).too_much(&default));
    let off = args(&["--dust-warn", "0", "--dust-warn-specks", "0"]);
    assert!(!Dirt::Infrared(50.0).too_much(&off) && !Dirt::Specks(500.0).too_much(&off));
    assert_eq!(Dirt::Infrared(1.234).describe(), "1.23% of the frame defective in infrared");
}

#[test]
fn dusty_frames_are_told_with_the_command_to_scan_them_again() {
    use crate::progress::tests::Recorder;
    let a = args(&[]);
    let dirt = [(1, "a".to_string(), Dirt::Infrared(5.0)), (2, "b".to_string(), Dirt::Infrared(0.1)), (3, "c".to_string(), Dirt::Specks(40.0))];
    let rec = Recorder::default();
    report_dirt(&dirt, &a, &|n| (n == 1).then(|| "plenka scan-frames --first 1".to_string()), &rec);
    let lines = rec.lines.take();
    assert_eq!(lines[1..], ["  frame 1 (a): 5.00% of the frame defective in infrared", "    plenka scan-frames --first 1", "  frame 3 (c): 40.0 dust specks per cm²"]);
    let clean = Recorder::default();
    report_dirt(&dirt[1..2], &a, &|_| None, &clean);
    assert!(clean.lines.take().is_empty());
}

/// A dusty frame is told by its number, not its place among the scans given.
#[test]
fn a_dusty_frame_is_told_by_its_number() {
    use crate::progress::tests::Recorder;
    let d = tmp_dir("dusty-number");
    let (w, h) = (200, 120);
    for n in ["07", "08"] {
        save(&image16(w, h, 1, |x, y, _| if (60..63).contains(&x) && (40..43).contains(&y) { 0.0005 } else { negative(x, y, 1, w, 0.0) }), &d.join(format!("{n}.tiff")));
    }
    std::fs::create_dir(d.join("out")).unwrap();
    let a = args(&["--dust", "--dust-warn-specks", "0.001"]);
    let rec = Recorder::default();
    let job = ConvertFiles { inputs: vec![d.join("07.tiff"), d.join("08.tiff")], output: Some(d.join("out/")), no_ice: true, film: None };
    convert_files(job, &a, &Layer::default(), &Library::default(), &rec).unwrap();
    let lines = rec.lines.take();
    let told: Vec<&String> = lines.iter().filter(|l| l.contains("dust specks per cm²")).collect();
    assert!(told.len() == 2 && told[0].starts_with("  frame 7 (") && told[1].starts_with("  frame 8 ("), "{lines:?}");
}

/// What does not apply is told and left out; what cannot be is refused.
#[test]
fn options_that_do_not_apply_and_rolls_that_cannot_be() {
    use crate::progress::tests::Recorder;
    let d = tmp_dir("notes");
    let (w, h) = (120, 80);
    save(&image16(w, h, 1, |x, y, _| negative(x, y, 1, w, 0.0)), &d.join("gray.tiff"));
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("color.tiff"));
    save(&image16(w / 2, h, 1, |_, _, _| 0.9), &d.join("small-ir.tiff"));
    let frame = |name: &str, ir: Option<&str>| RollFrame { input: d.join(name), ir: ir.map(|i| d.join(i)), outputs: Output::of_args(&d.join(format!("{name}-pos.tiff")), &ConvertArgs::default()), mask: None, args: None };
    let rec = Recorder::default();
    convert_roll(&[frame("gray.tiff", Some("small-ir.tiff"))], &args(&["--black", "0.001,0.001,0.001"]), &rec).unwrap();
    let said = rec.lines.take().join("\n");
    assert!(said.contains("infrared cleaning does not work on silver B&W film") && said.contains("--black is for color scans"), "{said}");
    let rec = Recorder::default();
    save(&image16(w, h, 1, |_, _, _| 0.9), &d.join("whole-ir.tiff"));
    let dirt = convert_roll(&[frame("color.tiff", Some("whole-ir.tiff"))], &args(&["--dust"]), &rec).unwrap();
    let said = rec.lines.take().join("\n");
    assert!(said.contains("ignoring --dust") && !said.contains("specks removed") && !matches!(dirt[0], Some(Dirt::Specks(_))), "{said}");

    let e = convert_roll(&[frame("color.tiff", Some("small-ir.tiff"))], &args(&[]), &Recorder::default()).unwrap_err();
    assert!(format!("{e:#}").contains("infrared is 60x80, image 120x80"), "{e:#}");
    let e = convert_roll(&[frame("color.tiff", None), frame("gray.tiff", None)], &args(&[]), &Recorder::default()).unwrap_err();
    assert!(e.to_string().contains("a roll is all gray or all color"), "{e}");
    // Frames measured at once: the first that fails, in the roll's order,
    // is the error, reported after the frames before it.
    std::fs::write(d.join("broken.tiff"), b"not a tiff").unwrap();
    let rec = Recorder::default();
    let e = convert_roll(&[frame("color.tiff", None), frame("broken.tiff", None), frame("gray.tiff", None)], &args(&[]), &rec).unwrap_err();
    assert!(format!("{e:#}").contains("broken.tiff"), "{e:#}");
    assert_eq!(*rec.frames.borrow(), [(crate::progress::Pass::Analysis, 0), (crate::progress::Pass::Analysis, 1)]);
    assert!(convert_roll(&[], &args(&[]), &Recorder::default()).unwrap_err().to_string().contains("nothing to convert"));
    let none: [Measured; 0] = [];
    assert!(analyse_roll(&[], &none, &args(&[]), &Recorder::default()).is_err());
}

#[test]
fn where_the_contact_sheet_goes() {
    let d = tmp_dir("contact-path");
    let roll = d.join("2026-014");
    std::fs::create_dir_all(&roll).unwrap();
    std::fs::write(roll.join("r-01.tiff"), b"").unwrap();
    let frames = [RollFrame { input: roll.join("r-01.tiff"), ir: None, outputs: Output::of_args(&d.join("out/r-01-positive.tiff"), &ConvertArgs::default()), mask: None, args: None }];
    assert_eq!(contact_path(&frames, &args(&[])), None);
    assert_eq!(contact_path(&frames, &args(&["--contact", "s.pdf"])), Some(PathBuf::from("s.pdf")));
    // Named after the scans' folder, next to the positives.
    assert_eq!(contact_path(&frames, &args(&["--contact-sheet"])), Some(d.join("out/2026-014-contact.pdf")));
    assert_eq!(contact_path(&[], &args(&["--contact-sheet"])), None);
}

#[test]
fn a_preview_cut_to_the_picture() {
    // A 400 x 200 scan at 2400 dpi, kept at 100 x 50.
    let (w, h) = (400usize, 200usize);
    let loaded = Loaded {
        img: Image { width: w as u32, height: h as u32, color: ColorFormat::Gray16, resolution: 2400, data: Vec::new() },
        planes: vec![(0..w * h).map(|i| (i % w) as f32 / w as f32).collect()],
        mask: None,
        cleaned: false,
        dirt: None,
        borders: None,
        skew: None,
        upright: None, focus: None,
        place: plenka_filmscan::zone::Place::of_scan((w, h), 2400.0, (w, h)),
        film: w.max(h) as f64 * 25.4 / 2400.0,
        colors: None,
    };
    let proxy = Proxy::new(&loaded, 100);
    let whole = proxy.whole();
    assert_eq!((whole.width, whole.height, whole.scan, whole.resolution), (100, 50, (400, 200), 2400));
    let all = proxy.frame(None);
    assert_eq!((all.img.width, all.img.height, all.img.resolution), (100, 50, 600));
    // The picture in the scan's pixels, a quarter of them here.
    let cut = proxy.frame(Some(plenka_filmscan::frames::Rect { x: 40, y: 20, width: 200, height: 100 }));
    assert_eq!((cut.img.width, cut.img.height), (50, 25));
    assert!((cut.planes[0][0] - 0.1).abs() < 0.02, "{}", cut.planes[0][0]);
    // A picture smaller than a reduced pixel, or past the edge: never empty.
    let tiny = proxy.frame(Some(plenka_filmscan::frames::Rect { x: 399, y: 199, width: 1, height: 1 }));
    assert!(tiny.img.width >= 1 && tiny.img.height >= 1 && tiny.planes[0].len() == (tiny.img.width * tiny.img.height) as usize);
}

/// The sample rolls with the rotation each frame needs (as their
/// READMEs and plenka.toml give it): folder, file prefix, mirrored,
/// angles.
const ORIENTED: [(&str, &str, bool, &[u16]); 7] = [
    ("2026-12-12_bw-120-6x7", "roll1", false, &[180, 90]),
    ("2026-12-12_bw-120-6x7", "roll2", false, &[180, 90]),
    ("2026-12-12_ektar-100-645", "ektar", false, &[180, 180, 180, 180]),
    ("2026-12-13_bw-135-half-frame", "roll1", true, &[90; 12]),
    ("2026-12-13_portra-160nc-135", "portra160", false, &[270, 270, 180, 270, 270, 270, 180, 180, 180, 270, 270, 270, 270, 270, 270, 270, 270, 180]),
    ("2026-12-13_portra-400-645", "portra", true, &[0, 0, 270, 270]),
    ("2026-12-14_bw_6x7_hp5", "2026-12-14_bw_6x7_hp5", true, &[180, 270, 180, 90, 180, 270, 90, 180, 90, 0]),
];

/// A sample frame as `--rotate auto` measures it: cleaned of nothing
/// (dust does not turn a picture), straightened, cropped, reduced to a
/// long edge of 600 px. Kept in target/orient-cache: reading the scans
/// takes minutes.
fn oriented_frame(scan: &std::path::Path, name: &str) -> Option<(Vec<Vec<f32>>, usize, usize)> {
    let cache = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/orient-cache");
    let file = cache.join(format!("{name}.bin"));
    let word = |b: &[u8], i: usize| u32::from_le_bytes(b[4 * i..4 * i + 4].try_into().unwrap()) as usize;
    if let Ok(b) = std::fs::read(&file) {
        let (w, h, n) = (word(&b, 0), word(&b, 1), word(&b, 2));
        let floats: Vec<f32> = b[12..].as_chunks::<4>().0.iter().map(|&c| f32::from_le_bytes(c)).collect();
        return Some((floats.chunks_exact(w * h).take(n).map(|p| p.to_vec()).collect(), w, h));
    }
    if !scan.exists() {
        return None;
    }
    let f = RollFrame { input: scan.to_path_buf(), ir: None, outputs: Output::of_args(&PathBuf::from("out.tiff"), &ConvertArgs::default()), mask: None, args: None };
    use clap::Parser;
    let a = crate::testcli::Convert::try_parse_from(["plenka", "in.tiff", "-o", "out.tiff"]).unwrap().convert;
    let frame = load_frame(&f, &a, None, None, None, &crate::progress::tests::Recorder::default()).unwrap();
    let p = Proxy::new(&frame, 600);
    let p = p.whole();
    let mut b: Vec<u8> = [p.width, p.height, p.planes.len()].iter().flat_map(|&v| (v as u32).to_le_bytes()).collect();
    b.extend(p.planes.iter().flatten().flat_map(|v| v.to_le_bytes()));
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(&file, b).unwrap();
    Some((p.planes.to_vec(), p.width, p.height))
}

/// `--rotate auto` on the sample rolls, against the rotations they
/// need. Slow the first time (the scans are read), then cached:
/// `cargo test --release -p plenka-roll orientation_on -- --ignored --nocapture`.
#[test]
#[ignore]
fn orientation_on_the_sample_rolls() {
    let captures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../captures/film");
    let (mut right, mut total) = (0, 0);
    for (dir, prefix, mirror, truth) in ORIENTED {
        let frames: Option<Vec<_>> = (1..=truth.len())
            .map(|n| oriented_frame(&captures.join(dir).join(format!("{prefix}-{n:02}.tiff")), &format!("{dir}-{prefix}-{n:02}")))
            .collect();
        let Some(frames) = frames else {
            eprintln!("skipped (no sample): {dir}");
            continue;
        };
        let sides: Vec<_> = frames.iter().map(|(p, w, h)| plenka_filmscan::orient::side_cues(&p.iter().map(|p| &p[..]).collect::<Vec<_>>(), *w, *h)).collect();
        let o = plenka_filmscan::orient::orient(&sides, mirror);
        let got: Vec<u16> = o.frames.iter().map(|s| s.rotation()).collect();
        let ok = got.iter().zip(truth).filter(|(g, t)| g == t).count();
        let wrong: Vec<String> = got.iter().zip(truth).enumerate().filter(|(_, (g, t))| g != t).map(|(i, (g, t))| format!("{}: {g} not {t}", i + 1)).collect();
        eprintln!("{dir} {prefix}: {ok}/{}  {}", truth.len(), wrong.join(", "));
        (right, total) = (right + ok, total + truth.len());
    }
    eprintln!("all: {right}/{total}");
}

/// Files removed, the user's trash left alone.
fn remove(files: &[PathBuf]) -> std::result::Result<(), String> {
    files.iter().try_for_each(std::fs::remove_file).map_err(|e| e.to_string())
}

#[test]
fn the_other_files_of_an_export_s_folders() {
    let d = tmp_dir("other-files");
    let roll = d.join("roll");
    let write = |p: PathBuf| {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    };
    for f in ["01.tiff", "jpeg/r-01.jpg", "jpeg/old-01.jpg", "jpeg/mine.txt", "jpeg/.hidden", "jpeg/small/old.jpg", "scans/02.tiff", "scans/02-ir.tiff", "other/plenka.toml", "other/r.jpg", "web/r.jpg"] {
        write(roll.join(f));
    }
    let others = |outputs: &[PathBuf]| other_files(&roll, outputs.iter().map(PathBuf::as_path), &[roll.join("01.tiff"), roll.join("scans/02.tiff")]);
    // The export's own, there or not, are not told; nor a folder absent, nor
    // what is in a folder no file goes to.
    assert_eq!(others(&[roll.join("jpeg/r-01.jpg"), roll.join("jpeg/r-02.jpg"), roll.join("tiff/r-01.tiff")]), [roll.join("jpeg/mine.txt"), roll.join("jpeg/old-01.jpg")]);
    // Nothing beside scans, nor in another roll; nothing of the roll's own
    // folder, nor out of it.
    assert!(others(&[roll.join("scans/a.jpg"), roll.join("other/a.jpg")]).is_empty());
    write(d.join("elsewhere/a.jpg"));
    assert!(others(&[roll.join("a.jpg"), d.join("elsewhere/b.jpg"), roll.join("jpeg/../b.jpg")]).is_empty());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(d.join("elsewhere"), roll.join("link")).unwrap();
        std::os::unix::fs::symlink(d.join("elsewhere/a.jpg"), roll.join("web/link.jpg")).unwrap();
        assert!(others(&[roll.join("link/b.jpg")]).is_empty());
        assert_eq!(others(&[roll.join("web/a.jpg")]), [roll.join("web/r.jpg")]);
    }
}

/// An export replaces the one before only once it can be made: a mistake
/// in the roll's information, a signature's picture missing, a scan gone
/// leave the old positives. The files it does not write stay.
#[test]
fn an_export_that_cannot_start_leaves_the_one_before() {
    let d = tmp_dir("export-roll");
    let (scan, old, other) = (d.join("01.tiff"), d.join("tiff/r-01.tiff"), d.join("tiff/other.tiff"));
    save(&image16(60, 40, 1, |x, y, _| 0.1 + 0.6 * ((x * 7 + y * 13) % 17) as f32 / 17.0), &scan);
    let small = d.join("tiff/small");
    std::fs::create_dir_all(&small).unwrap();
    std::fs::write(&old, b"x").unwrap();
    std::fs::write(&other, b"x").unwrap();
    std::fs::write(small.join("r-01.jpg"), b"x").unwrap();
    let old_there = || std::fs::read(&old).is_ok_and(|b| b == b"x");
    let a = ConvertArgs::default();
    let output = |p: PathBuf| Output::of_args(&p, &a).remove(0);
    let frame = |input: &Path, signature: Option<Signature>| RollFrame {
        input: input.to_path_buf(),
        ir: None,
        outputs: vec![output(d.join("tiff/r-01.tiff")).dressed(signature, None), output(small.join("r-01.jpg"))],
        mask: None,
        args: None,
    };
    let export = |f: RollFrame| export_roll::<Measured>(&[f], None, &remove, &a, &Stderr);
    let gone = Signature { image: Some(d.join("gone.png")), ..Signature::new("gone") };
    let e = format!("{:#}", export(frame(&scan, Some(gone))).unwrap_err());
    assert!(e.contains("gone.png") && old_there(), "{e}");
    let e = format!("{:#}", export(frame(&d.join("02.tiff"), None)).unwrap_err());
    assert!(e.contains("02.tiff") && old_there(), "{e}");
    std::fs::write(d.join(crate::roll::FILE_NAME), "number = ").unwrap();
    assert!(export(frame(&scan, None)).is_err() && old_there());
    std::fs::remove_file(d.join(crate::roll::FILE_NAME)).unwrap();
    // Stopped once rendered, before anything is written; a border that makes
    // too large a file is found there too.
    struct StopAtRender(std::cell::Cell<bool>);
    impl Report for StopAtRender {
        fn event(&self, e: Event<'_>) {
            if matches!(e, Event::Frame { pass: crate::progress::Pass::Render, .. }) {
                self.0.set(true);
            }
        }
        fn cancelled(&self) -> bool {
            self.0.get()
        }
    }
    let stop = StopAtRender(Default::default());
    let e = export_roll::<Measured>(&[frame(&scan, None)], None, &remove, &a, &stop).unwrap_err();
    assert!(e.downcast_ref::<crate::progress::Cancelled>().is_some() && old_there(), "{e}");
    let long = plenka_filmscan::border::Border::parse("width=0,ratio=10:1").unwrap();
    let e = check_layouts(&[output(d.join("tiff/r-01.tiff")).dressed(None, Some(long))], (9000, 7000)).unwrap_err().to_string();
    assert!(e.contains("too large"), "{e}");
    // No trash there: told, nothing lost.
    let e = format!("{:#}", export_roll::<Measured>(&[frame(&scan, None)], None, &|_| Err("no trash".into()), &a, &Stderr).unwrap_err());
    assert!(e.contains("no trash") && old_there(), "{e}");
    let taken = std::cell::RefCell::new(Vec::new());
    let discard = |f: &[PathBuf]| {
        taken.borrow_mut().extend_from_slice(f);
        remove(f)
    };
    export_roll::<Measured>(&[frame(&scan, None)], None, &discard, &a, &Stderr).unwrap();
    assert_eq!(taken.into_inner(), [old.clone(), small.join("r-01.jpg")]);
    assert!(old.exists() && !old_there() && other.exists() && std::fs::metadata(small.join("r-01.jpg")).unwrap().len() > 1);
}

/// How long a stop takes to act on a real scan (`PLENKA_STOP_SCAN`, a
/// 4x5 sheet say): the measuring and a render (`PLENKA_STOP_FLAGS`)
/// stopped at several moments, the time from the stop to the return
/// printed.
#[test]
#[ignore]
fn stop_latency() {
    use crate::progress::{Cancelled, Halt};
    use std::time::{Duration, Instant};
    struct At(Instant);
    impl Halt for At {
        fn halted(&self) -> bool {
            Instant::now() >= self.0
        }
    }
    impl Report for At {
        fn event(&self, _: Event<'_>) {}
        fn cancelled(&self) -> bool {
            self.halted()
        }
        fn halt(&self) -> Option<&dyn Halt> {
            Some(self)
        }
    }
    let Ok(path) = std::env::var("PLENKA_STOP_SCAN") else { return };
    let f = RollFrame { input: path.into(), ir: None, outputs: Vec::new(), mask: None, args: None };
    // The render's settings: `PLENKA_STOP_FLAGS`, else every slow step.
    let flags = std::env::var("PLENKA_STOP_FLAGS").unwrap_or("--deblur 6 --grain 0.5 --color-noise 0.5 --sharpen 0.5 --clarity 0.3".to_string());
    let a = ConvertArgs { deskew: CropArg::Auto, ..args(&flags.split_whitespace().collect::<Vec<_>>()) };
    let report = |what: &str, start: Instant, at: Duration, r: anyhow::Result<()>| {
        let late = start.elapsed().saturating_sub(at);
        let stopped = r.err().is_some_and(|e| e.downcast_ref::<Cancelled>().is_some());
        eprintln!("{what} stopped at {:.1} s: {} ms later{}", at.as_secs_f64(), late.as_millis(), if stopped { "" } else { " (finished)" });
    };
    for at in [0.3, 1.0, 3.0, 6.0, 9.0] {
        let at = Duration::from_secs_f64(at);
        let start = Instant::now();
        report("measure", start, at, measure_frame(&f, &a, &At(start + at)).map(|_| ()));
    }
    let m = measure_frame(&f, &a, &Stderr).unwrap();
    let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
    for at in [0.3, 1.0, 2.0, 4.0, 8.0, 12.0] {
        let frame = load_frame(&f, &a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap();
        let at = Duration::from_secs_f64(at);
        let start = Instant::now();
        report("render", start, at, render(frame, &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, &At(start + at)).map(|_| ()));
    }
}

/// What the stage cache saves on a real scan (`PLENKA_STOP_SCAN`): a render
/// from the start, then after a change of each step's settings, printed.
#[test]
#[ignore]
fn stage_cache_timing() {
    use super::render::{render_cached, StageCache};
    use std::time::Instant;
    let Ok(path) = std::env::var("PLENKA_STOP_SCAN") else { return };
    let f = RollFrame { input: path.into(), ir: None, outputs: Vec::new(), mask: None, args: None };
    let base = std::env::var("PLENKA_STOP_FLAGS").unwrap_or("--deblur 6 --grain 0.5 --clarity 0.3 --sharpen 0.5".to_string());
    let a = args(&base.split_whitespace().collect::<Vec<_>>());
    let m = measure_frame(&f, &a, &Stderr).unwrap();
    let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
    let mut cache = StageCache::new(8 << 30);
    // On the graphics card with PLENKA_GPU=1, as the interface renders.
    struct OnCard(Option<plenka_filmscan::gpu::Gpu>);
    impl Report for OnCard {
        fn event(&self, e: Event<'_>) {
            Stderr.event(e)
        }
        fn accel(&self) -> Option<&dyn crate::progress::Accel> {
            self.0.as_ref().map(|g| g as _)
        }
    }
    let card = OnCard(std::env::var("PLENKA_GPU").is_ok_and(|v| v == "1").then(plenka_filmscan::gpu::Gpu::open).flatten());
    eprintln!("on {}", card.0.as_ref().map_or("the processor", |g| g.name()));
    let rep: &dyn Report = &card;
    for (what, more) in [("from the start", ""), ("sharpen", "--sharpen 0.8"), ("grain", "--sharpen 0.8 --grain 0.7"), ("contrast", "--sharpen 0.8 --grain 0.7 --contrast 0.2"), ("exposure", "--sharpen 0.8 --grain 0.7 --contrast 0.2 --exposure 0.3")] {
        let mut flags: Vec<&str> = Vec::new();
        let more: Vec<&str> = more.split_whitespace().collect();
        let base: Vec<&str> = base.split_whitespace().collect();
        for t in base.chunks(2).chain(more.chunks(2)) {
            if let Some(i) = flags.iter().position(|f| *f == t[0]) {
                flags.drain(i..i + 2);
            }
            flags.extend(t);
        }
        let a = args(&flags);
        let load = load_frame(&f, &a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap();
        let start = Instant::now();
        let direct = render(load, &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, rep).unwrap();
        let t_direct = start.elapsed();
        drop(direct);
        let load = load_frame(&f, &a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap();
        let start = Instant::now();
        render_cached(load, (&mut cache, 1), &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, rep).unwrap();
        eprintln!("{what}: {} ms from the start, {} ms cached (from step {:?}), cache {} MB", t_direct.as_millis(), start.elapsed().as_millis(), cache.resumed, cache.bytes() >> 20);
    }
    // The frame view at full size: the four tiles of 2048 px it sees, after
    // a change of the grain, then of the sharpening.
    use super::render::render_parts;
    use plenka_filmscan::frames::Rect;
    let parts: Vec<Rect> = (0..4).map(|k| Rect { x: 2048 * (k % 2), y: 2048 * (k / 2), width: 2048, height: 2048 }).collect();
    for (what, more) in [("the tiles seen, first", ""), ("grain, the tiles seen", "--grain 0.3"), ("sharpen, the tiles seen", "--grain 0.3 --sharpen 0.2")] {
        let mut flags: Vec<&str> = base.split_whitespace().collect();
        for t in more.split_whitespace().collect::<Vec<_>>().chunks(2) {
            if let Some(i) = flags.iter().position(|f| *f == t[0]) {
                flags.drain(i..i + 2);
            }
            flags.extend(t);
        }
        let a = args(&flags);
        let load = load_frame(&f, &a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap();
        let start = Instant::now();
        render_parts(load, (&mut cache, 1), &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, &parts, rep).unwrap();
        eprintln!("{what}: {} ms (from step {:?})", start.elapsed().as_millis(), cache.resumed);
    }
}

/// What a preview of the interface (a `Proxy` of 800 px) costs, stage by
/// stage: rendered alone, then eight at once as the interface renders a
/// roll's. On `PLENKA_PREVIEW_SCAN`, else the Portra roll's first frame in
/// `captures/`; flags in `PLENKA_PREVIEW_FLAGS`.
#[test]
#[ignore]
fn preview_speed() {
    use rayon::prelude::*;
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../captures/film/2026-12-15-portra-160-135/2026-12-15-portra-160-135-01.tiff");
    let path = std::env::var("PLENKA_PREVIEW_SCAN").map(PathBuf::from).unwrap_or(sample);
    if !path.exists() {
        return;
    }
    let f = RollFrame { input: path, ir: None, outputs: Vec::new(), mask: None, args: None };
    let flags = std::env::var("PLENKA_PREVIEW_FLAGS").unwrap_or("--clarity 0.2 --grain 0.3 --sharpen 0.3".to_string());
    let a = args(&flags.split_whitespace().collect::<Vec<_>>());
    let (m, proxy) = measure_with_proxy(&f, &a, 800, None, &Stderr).unwrap();
    let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
    struct Quiet;
    impl Report for Quiet {
        fn event(&self, _: Event<'_>) {}
    }
    let one = || {
        let _job = crate::perf::job("test-preview", None);
        render(proxy.frame(proxy.picture(&a, &roll, &m)), &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, &Quiet).unwrap();
    };
    one();
    for (what, at_once) in [("alone", 1usize), ("eight at once", 8)] {
        crate::perf::clear();
        let start = std::time::Instant::now();
        for _ in 0..4 {
            (0..at_once).into_par_iter().for_each(|_| one());
        }
        let per = start.elapsed().as_secs_f64() * 1e3 / (4 * at_once) as f64;
        let rows = crate::perf::summary(&crate::perf::recent().into_iter().filter(|r| r.kind == "test-preview").collect::<Vec<_>>());
        eprintln!("{what} (long edge {} px): {per:.1} ms a preview, wall\n{}", proxy.long_edge(), crate::perf::summary_text(&rows));
    }
    // A roll of 24 previews on `k` threads taking the next one, as the
    // interface renders them, the first alone before them or not: when the
    // first (the frame selected), the eighth (a light table's first row or
    // two) and the last are shown.
    for (alone, k) in [(false, 1usize), (false, 2), (false, 3), (false, 4), (false, 6), (false, 8), (true, 4), (true, 6), (true, 8)] {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done = std::sync::Mutex::new(Vec::new());
        let start = std::time::Instant::now();
        if alone {
            next.store(1, std::sync::atomic::Ordering::Relaxed);
            one();
            done.lock().unwrap().push(start.elapsed().as_secs_f64() * 1e3);
        }
        std::thread::scope(|s| {
            for _ in 0..k {
                s.spawn(|| {
                    while next.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 24 {
                        one();
                        done.lock().unwrap().push(start.elapsed().as_secs_f64() * 1e3);
                    }
                });
            }
        });
        let mut t = done.into_inner().unwrap();
        t.sort_by(f64::total_cmp);
        let how = if alone { "the first alone, then " } else { "" };
        eprintln!("24 previews, {how}{k} at once: first {:.0} ms, eighth {:.0} ms, last {:.0} ms", t[0], t[7], t[23]);
    }
}

/// Frames of a B&W roll on the papers' grades, their light tone held
/// (`plenka_filmscan::print`), without local tone and with it: how the light
/// tone holds on real pictures, and the prints, in `target/print-check`, as
/// PGM. The scans in `PLENKA_PRINT_SCANS`, separated by colons (analysed as a
/// roll); flags in `PLENKA_PRINT_FLAGS`:
/// `cargo test --release -p plenka-roll grades_of_a_roll -- --ignored --nocapture`.
#[test]
#[ignore]
fn grades_of_a_roll() {
    use plenka_filmscan::print::{Print, Settings, GRADES, LIGHT};
    use rayon::prelude::*;
    let Ok(scans) = std::env::var("PLENKA_PRINT_SCANS") else { return };
    let frames: Vec<RollFrame> = scans.split(':').map(|s| RollFrame { input: s.into(), ir: None, outputs: Vec::new(), mask: None, args: None }).collect();
    let flags = std::env::var("PLENKA_PRINT_FLAGS").unwrap_or_default();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/print-check");
    std::fs::create_dir_all(&dir).unwrap();
    let a = args(&flags.split_whitespace().collect::<Vec<_>>());
    let (measured, proxies): (Vec<_>, Vec<_>) = frames.iter().map(|f| measure_with_proxy(f, &a, 800, None, &Stderr).unwrap()).unzip();
    let roll = analyse_roll(&frames, &measured, &a, &Stderr).unwrap();
    let density = |v: f32| -(if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }).max(1e-4).log10();
    for local in [0.0f32, 0.5] {
        for (i, f) in frames.iter().enumerate() {
            let an = roll.of_frame(i);
            let base = Settings { exposure: an.exposure, contrast: 0.0 };
            let print = Print::new(an, &bw_params(&a).tone, local, base).expect("a negative");
            let make = |s: Settings| {
                let a = ConvertArgs { local, contrast: s.contrast, exposure: crate::settings::ExposureArg(Some(s.exposure)), ..a.clone() };
                let f = RollFrame { args: Some(a.clone()), ..f.clone() };
                let an = frame_analysis(an, &f);
                let out = render(proxies[i].frame(proxies[i].picture(&a, &roll, &measured[i])), &Rendering { an: &an, rotation: roll.rotations[i], need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).unwrap();
                (out.width, out.height, out.planes.unwrap().swap_remove(0))
            };
            let (_, _, was) = make(base);
            let light: Vec<usize> = (0..was.len()).filter(|&k| (density(was[k]) - LIGHT).abs() < 0.02).collect();
            let name = f.input.file_stem().unwrap().to_string_lossy().into_owned();
            let rows: Vec<String> = GRADES
                .par_iter()
                .enumerate()
                .map(|(k, (grade, r))| {
                    let s = print.settings(0.0, print.contrast(*r));
                    let (w, h, plane) = make(s);
                    let bytes: Vec<u8> = plane.iter().map(|v| (v * 255.0).round() as u8).collect();
                    std::fs::write(dir.join(format!("{name}-local{local}-{k:02}.pgm")), [format!("P5 {w} {h} 255\n").into_bytes(), bytes].concat()).unwrap();
                    let mut d: Vec<f32> = light.iter().map(|&k| density(plane[k])).collect();
                    d.sort_by(f32::total_cmp);
                    let held = d.get(d.len() / 2).copied().unwrap_or(f32::NAN);
                    format!("  {grade:>2}: exposure {:+.2}, contrast {:+.2}, light tone {held:.3}", s.exposure, s.contrast)
                })
                .collect();
            eprintln!("{name}, local {local}: automatic R{:.0}, {} pixels of the light tone\n{}", print.range(0.0), light.len(), rows.join("\n"));
        }
    }
}

/// `--dust` on color frames scanned with their infrared pass, which tells
/// the real dust: the share of the specks removed that it confirms, and of
/// the visible defects (up to the largest speck's size) found. Pictures of
/// what it does not confirm, before and after, in target/dust-check:
/// `cargo test --release -p plenka-roll color_dust_against -- --ignored --nocapture`.
#[test]
#[ignore]
fn color_dust_against_the_infrared() {
    use plenka_filmscan::{crop::crop_plane, dust, filter::dilate_mask, frames::Rect};
    let captures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../captures/film");
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/dust-check");
    std::fs::create_dir_all(&out).unwrap();
    let negative = args(&["--deskew", "none"]);
    let slide = ConvertArgs { film: RollFilm::Slide, ..negative.clone() };
    // PLENKA_DUST_TRY: settings to compare, "strength/uniformity/neutral/stands/size,…"
    // (by default, what `--dust` uses).
    let tries: Vec<dust::DustParams> = std::env::var("PLENKA_DUST_TRY")
        .unwrap_or_else(|_| "3/12/0.25/0.1/0.15".into())
        .split(',')
        .map(|t| {
            let v: Vec<f32> = t.split('/').map(|v| v.parse().unwrap()).collect();
            dust::DustParams { strength: v[0], grow: v[0] / 2.0, uniformity: v[1], neutral: v[2], stands: v[3], max_size_mm: v[4] as f64, ..Default::default() }
        })
        .collect();
    let rolls = [
        ("2026-12-12_ektar-100-645", "ektar-", 4),
        ("2026-12-13_portra-160nc-135", "portra160-", 18),
        ("2026-12-13_portra-400-645", "portra-", 4),
        ("2026-12-15-portra-160-135", "2026-12-15-portra-160-135-", 6),
        ("2026-12-21-ultra-max-400-test-focus", "", 7),
        ("jmk/jmk-v700-diapo/2026-12-17_v600_neg_couleur-35mm", "2026-12-17_v600_neg_couleur-35mm-", 12),
        ("jmk/2026-12-17 plenka_Xpan_couleur", "plenka_Xpan_couleur-", 9),
        ("jmk/2026-12-16_Diapos", "2026-12-16_Diapos-", 8),
        ("jmk/2026-12-16-01 diapos", "2026-12-16-01 diapos-", 8),
    ];
    // PLENKA_DUST_ROLLS: only the rolls with this in their name.
    let only = std::env::var("PLENKA_DUST_ROLLS").unwrap_or_default();
    let (captures, out, a, tries) = (&captures, &out, &negative, &tries);
    let one = &|(dir, prefix, count): (&str, &str, u32)| {
        let quiet = crate::progress::tests::Recorder::default();
        let dark = dir.to_lowercase().ends_with("diapos");
        let a = if dark { &slide } else { a };
        let mut roll = vec![[0usize; 4]; tries.len()];
        for n in 1..=count {
            let input = captures.join(dir).join(format!("{prefix}{n:02}.tiff"));
            if !input.exists() {
                continue;
            }
            let ir = tiff::read(&crate::files::ir_path(&input)).unwrap();
            let f = RollFrame { input, ir: None, outputs: vec![], mask: None, args: None };
            let m = measure_frame(&f, a, &quiet).unwrap();
            let an = analyse_roll(std::slice::from_ref(&f), &[m], a, &quiet).unwrap();
            let mut l = load_frame(&f, a, None, None, None, &quiet).unwrap();
            let (fw, fh) = (l.img.width as usize, l.img.height as usize);
            let mask = infrared_defects(&l.img, &l.planes, &ir, a, &quiet).unwrap().mask;
            // Without the frame's edges and the holder.
            let r = Rect { x: fw / 10, y: fh / 10, width: fw * 8 / 10, height: fh * 8 / 10 };
            l.planes = l.planes.iter().map(|p| crop_plane(p, fw, r)).collect();
            let mask: Vec<f32> = crop_plane(&mask.iter().map(|&m| (m > 0) as u8 as f32).collect::<Vec<_>>(), fw, r);
            let (w, h) = (r.width, r.height);
            (l.img.width, l.img.height) = (w as u32, h as u32);
            let mut dpi = l.img.resolution as f64;
            let (mut w, mut h, mut mask) = (w, h, mask);
            // PLENKA_DUST_EDGE: on frames reduced as a preview's.
            if let Some(edge) = std::env::var("PLENKA_DUST_EDGE").ok().and_then(|e| e.parse().ok()) {
                let (nw, nh) = plenka_filmscan::resize::fit(w, h, edge);
                let small = |p: &Vec<f32>| plenka_filmscan::resize::resample(p, w, h, nw, nh);
                l.planes = l.planes.iter().map(small).collect();
                mask = small(&mask).iter().map(|&m| (m > 0.2) as u8 as f32).collect();
                dpi *= nw as f64 / w as f64;
                (l.img.width, l.img.height, l.img.resolution) = (nw as u32, nh as u32, dpi.round() as u32);
                (w, h) = (nw, nh);
            }
            let done = render(l, &Rendering { an: &an.analysis, rotation: 0, need: Need::DISPLAY, a, number: 1 }, &quiet).unwrap().planes.unwrap();
            for (k, p) in tries.iter().enumerate() {
                let start = std::time::Instant::now();
                let rep = dust::color_specks([&done[0], &done[1], &done[2]], w, h, dpi, p, dark);
                let took = start.elapsed().as_secs_f64();
                let truth: Vec<u8> = mask.iter().map(|&m| if m > 0.0 { 255 } else { 0 }).collect();
                let near = dilate_mask(&truth, w, h, 3);
                let max = (0.5 / 25.4 * dpi) as usize;
                let light = |i: usize| (done[0][i] + done[1][i] + done[2][i]) / if dark { -3.0 } else { 3.0 };
                let found = groups(&rep.mask, w, h);
                let confirmed = |g: &[usize]| g.iter().any(|&i| near[i] != 0);
                let right = found.iter().filter(|(g, _)| confirmed(g)).count();
                let (mut seen, mut hit, mut missed) = (0, 0, Vec::new());
                for (g, (x0, x1, y0, y1)) in groups(&truth, w, h) {
                    if x1 - x0 >= max || y1 - y0 >= max || g.len() < 6 {
                        continue;
                    }
                    // Visible: lighter than its surroundings, by 0.08 and 4 of
                    // their standard deviations (not lost in the picture).
                    let (mut n, mut sum, mut sum2) = (0, 0.0, 0.0);
                    for y in y0.saturating_sub(8)..(y1 + 9).min(h) {
                        for x in x0.saturating_sub(8)..(x1 + 9).min(w) {
                            if near[y * w + x] == 0 {
                                let v = light(y * w + x);
                                (n, sum, sum2) = (n + 1, sum + v, sum2 + v * v);
                            }
                        }
                    }
                    let mut v: Vec<f32> = g.iter().map(|&i| light(i)).collect();
                    v.sort_by(f32::total_cmp);
                    let mean = sum / n.max(1) as f32;
                    let sd = (sum2 / n.max(1) as f32 - mean * mean).max(0.0).sqrt();
                    if n > 0 && v[v.len() * 9 / 10] - mean > (4.0 * sd).max(0.08) {
                        let h = g.iter().any(|&i| rep.mask[i] != 0);
                        (seen, hit) = (seen + 1, hit + h as usize);
                        if !h {
                            missed.push((x0, x1, y0, y1));
                        }
                    }
                }
                eprintln!("{dir} {n:02}: {} removed, {right} confirmed; {hit} of {seen} visible defects; {took:.1} s", found.len());
                for (t, v) in roll[k].iter_mut().zip([found.len(), right, hit, seen]) {
                    *t += v;
                }
                // What the infrared does not confirm: before, after; the visible
                // defects missed, and the infrared mask on them.
                if k == 0 {
                    let mut after = done.clone();
                    after.iter_mut().for_each(|p| plenka_filmscan::ice::fill_with_grain(p, w, h, &rep.mask));
                    let marked: Vec<Vec<f32>> = (0..3).map(|c| (0..w * h).map(|i| if truth[i] != 0 { (c == 0) as u8 as f32 } else { done[c][i] }).collect()).collect();
                    let wrong: Vec<_> = found.iter().filter(|(g, _)| !confirmed(g)).map(|(_, b)| *b).collect();
                    for (what, boxes, second) in [("wrong", wrong, &after), ("missed", missed, &marked)] {
                        let boxes = &boxes[..boxes.len().min(10)];
                        if boxes.is_empty() {
                            continue;
                        }
                        const T: usize = 100;
                        let mut ppm = format!("P6 {} {} 255\n", T * boxes.len(), 2 * T).into_bytes();
                        for planes in [&done, second] {
                            for y in 0..T {
                                for (x0, x1, y0, y1) in boxes {
                                    let (cx, cy) = (((x0 + x1) / 2).clamp(T / 2, w - T / 2), ((y0 + y1) / 2).clamp(T / 2, h - T / 2));
                                    for x in 0..T {
                                        let i = (cy - T / 2 + y) * w + cx - T / 2 + x;
                                        ppm.extend(planes.iter().map(|p| (p[i].clamp(0.0, 1.0) * 255.0) as u8));
                                    }
                                }
                            }
                        }
                        std::fs::write(out.join(format!("{what}-{}-{n:02}.ppm", dir.replace('/', "-"))), ppm).unwrap();
                    }
                }
            }
        }
        roll
    };
    let mut all = vec![[0usize; 4]; tries.len()];
    std::thread::scope(|s| {
        let work: Vec<_> = rolls.into_iter().filter(|r| r.0.contains(&only)).map(|r| (r.0, s.spawn(move || one(r)))).collect();
        for (dir, w) in work {
            for (k, t) in w.join().unwrap().iter().enumerate() {
                eprintln!("== {dir} #{k}: {} removed, {} confirmed; {} of {} visible defects", t[0], t[1], t[2], t[3]);
                all[k].iter_mut().zip(t).for_each(|(a, v)| *a += v);
            }
        }
    });
    for (p, t) in tries.iter().zip(&all) {
        eprintln!("all, {}/{}/{}/{}/{}: {} removed, {} confirmed; {} of {} visible defects", p.strength, p.uniformity, p.neutral, p.stands, p.max_size_mm, t[0], t[1], t[2], t[3]);
    }
}

/// The connected groups of `mask`, each with its box (x0, x1, y0, y1).
type Group = (Vec<usize>, (usize, usize, usize, usize));
fn groups(mask: &[u8], w: usize, h: usize) -> Vec<Group> {
    let mut left = mask.to_vec();
    let mut all = Vec::new();
    for start in 0..w * h {
        if left[start] == 0 {
            continue;
        }
        left[start] = 0;
        let (mut stack, mut g, mut b) = (vec![start], Vec::new(), (usize::MAX, 0, usize::MAX, 0));
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            b = (b.0.min(x), b.1.max(x), b.2.min(y), b.3.max(y));
            g.push(i);
            for ny in y.saturating_sub(1)..(y + 2).min(h) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    if left[ny * w + nx] != 0 {
                        left[ny * w + nx] = 0;
                        stack.push(ny * w + nx);
                    }
                }
            }
        }
        all.push((g, b));
    }
    all
}

/// A mask that follows the edges on a real scan: its weights at full size
/// and in previews, and the time it takes. `PLENKA_FOLLOW_SCAN` and
/// `PLENKA_FOLLOW_ZONE` choose others:
/// `cargo test --release -p plenka-roll following_the_edges_on -- --ignored --nocapture`.
#[test]
#[ignore]
fn following_the_edges_on_a_real_scan() {
    use plenka_filmscan::frames::Rect;
    use plenka_filmscan::stop::Stop;
    use plenka_filmscan::zone::{Fit, Laid, Zone};
    let Some(path) = std::env::var_os("PLENKA_FOLLOW_SCAN") else { return };
    let z = Zone::parse(&std::env::var("PLENKA_FOLLOW_ZONE").unwrap()).unwrap();
    let f = RollFrame { input: path.into(), ir: None, outputs: Vec::new(), mask: None, args: None };
    let a = args(&["--deskew", "none"]);
    let (m, _) = measure_with_proxy(&f, &a, 800, None, &Stderr).unwrap();
    let full = load_proxy(&f, &a, None, Some(&m.known()), None, &Stderr).unwrap();
    let whole = full.frame(None);
    let (w, h) = (whole.img.width as usize, whole.img.height as usize);
    let of = |l: &Loaded| {
        let (w, h) = (l.img.width as usize, l.img.height as usize);
        let t = std::time::Instant::now();
        let fit = Fit::until(&z, &l.planes, w, h, &l.place, l.film, &|t| t[0], Stop::NEVER).unwrap();
        println!("{w} x {h}: {} ms", t.elapsed().as_millis());
        fit
    };
    let fit = of(&whole);
    let all = Laid { zone: &z, fit: Some(&fit) }.weights(&whole.place, Rect { x: 0, y: 0, width: w, height: h });
    for edge in [2000, 1400, 800] {
        let small = full.reduced(edge).frame(None);
        let (sw, sh) = (small.img.width as usize, small.img.height as usize);
        // At the places of the full size's pixels.
        let near = of(&small).seen(&whole.place, w, h);
        let mut off: Vec<f32> = all.iter().zip(&near).map(|(a, b)| (a - b).abs()).filter(|d| *d > 0.0).collect();
        off.sort_by(f32::total_cmp);
        let at = |q: f64| off[((off.len() - 1) as f64 * q) as usize];
        println!("{sw} x {sh}: off by {:.4} in the middle, {:.3} at 99 %, {:.3} at 99.9 %", at(0.5), at(0.99), at(0.999));
    }
}

/// A mask over the whole picture kept to its light tones: they are changed,
/// the dark ones not, on a render, by its parts and whatever the exposure.
#[test]
fn a_mask_held_to_the_highlights() {
    let d = tmp_dir("mask-tones");
    let (w, h) = (200u32, 120u32);
    let path = d.join("1.tiff");
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &path);
    let f = RollFrame { input: path, ir: None, outputs: Vec::new(), mask: None, args: None };
    let green = |flags: &[&str]| {
        let a = args(flags);
        let (m, _) = measure_with_proxy(&f, &a, 800, None, &Stderr).unwrap();
        let roll = analyse_roll(std::slice::from_ref(&f), &[m], &a, &Stderr).unwrap();
        let l = load_frame(&f, &a, None, None, None, &Stderr).unwrap();
        render(l, &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).unwrap().planes.unwrap().swap_remove(1)
    };
    for exposure in ["0", "-1"] {
        let plain = green(&["--exposure", exposure]);
        let held = green(&["--exposure", exposure, "--zone", "brush;invert;exposure=-1;tones=0.7,1,0.1"]);
        let mut sorted = plain.clone();
        sorted.sort_by(f32::total_cmp);
        let (dark, light) = (sorted[sorted.len() / 10], sorted[sorted.len() * 19 / 20]);
        let of = |keep: &dyn Fn(f32) -> bool| plain.iter().zip(&held).filter(|(p, _)| keep(**p)).map(|(p, h)| p - h).collect::<Vec<_>>();
        let (darks, lights) = (of(&|p| p <= dark), of(&|p| p >= light));
        assert!(darks.iter().all(|d| d.abs() < 1e-3), "{exposure}");
        assert!(lights.iter().all(|d| *d > 0.05), "{exposure}");
    }
}

/// What a mask over the whole picture does to the grain and the sharpness is
/// what the frame's own setting would: added to it, taken from it, never
/// under none.
#[test]
fn a_masks_grain_and_sharpness_are_the_frames() {
    let d = tmp_dir("mask-detail");
    let (w, h) = (160u32, 110u32);
    for channels in [3, 1] {
        let path = d.join(format!("{channels}.tiff"));
        let mut img = image16(w, h, channels, |x, y, c| negative(x, y, c, w, ((x * 7919 + y * 104_729 + c as u32 * 31) % 97) as f32 * 0.0015));
        img.resolution = 2400;
        save(&img, &path);
        let f = RollFrame { input: path, ir: None, outputs: Vec::new(), mask: None, args: None };
        let base = args(&[]);
        let m = measure_frame(&f, &base, &Stderr).unwrap();
        let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &base, &Stderr).unwrap();
        let of = |flags: &[&str]| {
            let a = args(flags);
            let loaded = load_frame(&f, &a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap();
            render(loaded, &Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a: &a, number: 1 }, &Stderr).unwrap().planes.unwrap()
        };
        let all = |set: &str| format!("brush;invert;{set}");
        for (frame, mask, same) in [
            (["--sharpen", "0.5", "--grain", "0"], "sharpen=-1", ["--sharpen", "0", "--grain", "0"]),
            (["--sharpen", "0", "--grain", "0"], "sharpen=0.5", ["--sharpen", "0.5", "--grain", "0"]),
            (["--sharpen", "1", "--grain", "0"], "sharpen=-1;amount=0.5", ["--sharpen", "0.5", "--grain", "0"]),
            (["--sharpen", "0", "--grain", "0.25"], "grain=0.5", ["--sharpen", "0", "--grain", "0.75"]),
            (["--sharpen", "0", "--grain", "0.5"], "grain=-1", ["--sharpen", "0", "--grain", "0"]),
        ] {
            let (got, want) = (of(&[&frame[..], &["--zone", &all(mask)]].concat()), of(&same));
            let off = got.iter().flatten().zip(want.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(off < 1e-5, "{channels} channels, {frame:?} {mask}: {off}");
            assert!(of(&frame) != want, "{mask} changes something");
        }
    }
}

/// A stroke of the stamp (`--retouch`) covers its speck whatever the crop,
/// the angle, the mirror, the size, and the lean taken out or not.
#[test]
fn a_stroke_stays_on_its_speck() {
    let d = tmp_dir("retouch");
    let (w, h) = (400u32, 260u32);
    // 2400 dpi: the speck, at 300, 60, is at 3.18, 0.64 mm.
    let speck = |x: u32, y: u32| (x as f32 - 300.0).hypot(y as f32 - 60.0) < 5.0;
    for channels in [3, 1] {
        let path = d.join(format!("{channels}.tiff"));
        save(&image16(w, h, channels, |x, y, _| if speck(x, y) { 0.004 } else { 0.1 + 0.1 * x as f32 / 400.0 }), &path);
        let f = RollFrame { input: path, ir: None, outputs: Vec::new(), mask: None, args: None };
        let base = ["--local", "0", "--sharpen", "0", "--color-noise", "0", "--exposure", "-1"];
        for from in ["", ";from=0,0.3", ";from=-0.3,0.1"] {
            let stroke = format!("heal:0.16:3.18,0.64{from}");
            for flags in [&[][..], &["--angle", "9"], &["--mirror", "--angle", "-6", "--picture", "2.2,0.2,1.5,1.2"]] {
                for lean in [None, Some(plenka_filmscan::deskew::Skew { horizontal: 1.5, vertical: -2.0 })] {
                    let a = args(&[&base[..], flags, &["--retouch", &stroke]].concat());
                    let m = Measured { skew: lean, ..measure_frame(&f, &a, &Stderr).unwrap() };
                    let a = ConvertArgs { deskew: if lean.is_some() { CropArg::Auto } else { CropArg::None }, ..a };
                    let off = ConvertArgs { retouch: Vec::new(), ..a.clone() };
                    let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
                    let full = load_proxy(&f, &a, None, Some(&m.known()), None, &Stderr).unwrap();
                    let direct = load_frame(&f, &a, None, Some(&m.known()), roll.picture(&m), &Stderr).unwrap();
                    assert_eq!(direct.planes, full.cut(&a, &roll, &m).planes);
                    for proxy in [&full, &full.reduced(200)] {
                        let darkest = |a: &ConvertArgs| proxy.cut(a, &roll, &m).planes[0].iter().copied().fold(1.0, f32::min);
                        let case = format!("{channels} {from} {flags:?} {lean:?} {}", proxy.long_edge());
                        assert!(darkest(&off) < 0.05, "{case}: no speck");
                        assert!(darkest(&a) > 0.09, "{case}: {}", darkest(&a));
                    }
                }
            }
        }
    }
}

/// Strokes change neither the DNG (a raw is edited again) nor the roll's
/// tones: only what they cover, in the other positives.
#[test]
fn a_dng_is_not_retouched() {
    let d = tmp_dir("retouch-dng");
    let (w, h) = (200u32, 120u32);
    let speck = |x: u32, y: u32| (60..64).contains(&x) && (40..44).contains(&y);
    for name in ["a", "b"] {
        save(&image16(w, h, 3, |x, y, c| if speck(x, y) { 0.0005 } else { negative(x, y, c, w, 0.0) }), &d.join(format!("{name}.tiff")));
    }
    let base = ["--local", "0", "--sharpen", "0", "--color-noise", "0", "--dust"];
    // 62, 42 at 2400 dpi.
    let stroke = ["--retouch", "heal:0.08:0.66,0.45;from=0,0.2"];
    for how in [&[][..], &["--per-frame"]] {
        for formats in [&["tiff", "dng"][..], &["dng"], &["tiff"]] {
            let of = |name: &str, more: &[&str]| {
                let a = args(&[&base[..], how, more].concat());
                let dir = d.join(name);
                std::fs::create_dir_all(&dir).unwrap();
                let frames: Vec<RollFrame> = ["a", "b"]
                    .iter()
                    .map(|n| RollFrame { input: d.join(format!("{n}.tiff")), ir: None, outputs: formats.iter().flat_map(|f| Output::of_args(&dir.join(format!("{n}-pos.{f}")), &a)).collect(), mask: None, args: None })
                    .collect();
                convert_roll(&frames, &a, &Stderr).unwrap();
                dir
            };
            let (off, on) = (of("off", &[]), of("on", &stroke));
            for f in formats {
                let read = |d: &Path| std::fs::read(d.join(format!("b-pos.{f}"))).unwrap();
                assert_eq!(read(&off) == read(&on), *f == "dng", "{how:?} {formats:?} {f}");
            }
            if formats.contains(&"tiff") {
                let read = |d: &Path| plane(&tiff::read(&d.join("b-pos.tiff")).unwrap(), 1);
                let (off, on) = (read(&off), read(&on));
                let touched: Vec<usize> = (0..off.len()).filter(|&i| off[i] != on[i]).collect();
                assert!(!touched.is_empty() && touched.iter().all(|i| (55..70).contains(&(i % w as usize)) && (35..50).contains(&(i / w as usize))), "{how:?}: {} px", touched.len());
            }
        }
    }
}

/// A retouched frame's DNG, made apart, does not search the dust again, and
/// is what it is alone, mirrored and turned; stopped, nothing is written.
#[test]
fn a_retouched_frames_dng_is_made_once() {
    let d = tmp_dir("retouch-once");
    let (w, h) = (200u32, 120u32);
    let input = d.join("a.tiff");
    save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &input);
    let a = args(&["--dust", "--mirror", "--rotate", "90", "--deblur", "8", "--retouch", "heal:0.08:0.66,0.45;from=0,0.2"]);
    let of = |name: &str, formats: &[&str], report: &dyn Report| {
        let outputs = formats.iter().flat_map(|f| Output::of_args(&d.join(format!("{name}.{f}")), &a)).collect();
        convert_roll(&[RollFrame { input: input.clone(), ir: None, outputs, mask: None, args: None }], &a, report)
    };
    let both = crate::progress::tests::Recorder::default();
    of("both", &["tiff", "dng"], &both).unwrap();
    let count = |what: &str| both.lines.borrow().iter().filter(|l| l.contains(what)).count();
    assert_eq!((count("specks removed"), count("keeps its dust specks")), (1, 1), "{:?}", both.lines.borrow());
    of("alone", &["dng"], &Stderr).unwrap();
    assert_eq!(std::fs::read(d.join("both.dng")).unwrap(), std::fs::read(d.join("alone.dng")).unwrap());
    struct Halted(std::sync::atomic::AtomicBool);
    impl Report for Halted {
        fn event(&self, _: Event<'_>) {}
        fn halt(&self) -> Option<&dyn plenka_filmscan::stop::Halt> {
            Some(&self.0)
        }
    }
    let proxy = load_proxy(&RollFrame { input: input.clone(), ir: None, outputs: Vec::new(), mask: None, args: None }, &a, None, None, None, &Stderr).unwrap();
    let laid = |stopped: bool| proxy.frame_retouched(None, 0.0, &a.retouch, &Halted(stopped.into()));
    assert!(laid(false).is_ok() && laid(true).err().unwrap().is::<crate::progress::Cancelled>());
}

/// The stamp on a real scan (`PLENKA_RETOUCH_SCAN`, its infrared pass in
/// `PLENKA_RETOUCH_IR`, else its specks as `--dust` finds them): its largest
/// defects healed from the sources found, before and after in
/// target/retouch-check; and what a stroke more costs the frame view:
/// `cargo test --release -p plenka-roll a_real_scan_retouched -- --ignored --nocapture`.
#[test]
#[ignore]
fn a_real_scan_retouched() {
    use super::render::{render_cached, render_parts, StageCache};
    use plenka_filmscan::frames::Rect;
    use plenka_filmscan::retouch::{source, Kind, Stamp, FEATHER};
    use std::time::Instant;
    struct Silent;
    impl Report for Silent {
        fn event(&self, _: Event<'_>) {}
    }
    let Some(path) = std::env::var_os("PLENKA_RETOUCH_SCAN").map(PathBuf::from) else { return };
    let ir = std::env::var_os("PLENKA_RETOUCH_IR").map(PathBuf::from);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/retouch-check");
    std::fs::create_dir_all(&out).unwrap();
    let f = RollFrame { input: path.clone(), ir: None, outputs: Vec::new(), mask: None, args: None };
    let a = args(&["--grain", "0.3", "--sharpen", "0.5"]);
    let m = measure_frame(&f, &a, &Stderr).unwrap();
    let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
    let full = load_proxy(&f, &a, None, Some(&m.known()), None, &Stderr).unwrap();
    let (w, h) = full.whole().scan;
    let dpi = full.whole().resolution as f64;
    fn how<'a>(roll: &'a RollAnalysis, a: &'a ConvertArgs) -> Rendering<'a> {
        Rendering { an: roll.of_frame(0), rotation: 0, need: Need::DISPLAY, a, number: 1 }
    }
    let ir_given = ir.is_some();
    let mask = match ir {
        Some(ir) => measure_frame(&RollFrame { ir: Some(ir), ..f.clone() }, &a, &Stderr).unwrap().mask.unwrap(),
        None => {
            let p = render(full.frame(None), &how(&roll, &a), &Silent).unwrap().planes.unwrap();
            let mut gray = plenka_filmscan::frames::Gray { width: w, height: h, dpi, data: p[0].clone() };
            plenka_filmscan::dust::remove_dust(&mut gray, &Default::default()).mask
        }
    };
    // The largest a stroke 0.6 mm wide covers, away from the edges.
    let far = |v: usize, n: usize| (n / 10..n * 9 / 10).contains(&v);
    let mut found: Vec<(Rect, usize)> = groups(&mask, w, h).into_iter().map(|(g, (x0, x1, y0, y1))| (Rect { x: x0, y: y0, width: x1 - x0 + 1, height: y1 - y0 + 1 }, g.len())).collect();
    found.retain(|(r, _)| far(r.x, w) && far(r.y, h) && (r.width.max(r.height) as f64) < 0.6 / 25.4 * dpi);
    found.sort_by_key(|g| std::cmp::Reverse(g.1));
    let mm = |px: f64| px * 25.4 / dpi;
    let size = (mm(w as f64), mm(h as f64));
    let whole = full.whole();
    let planes: Vec<&[f32]> = whole.planes.iter().map(|p| &p[..]).collect();
    let place = plenka_filmscan::zone::Place::of_scan((w, h), dpi, (w, h));
    // The infrared's defects are marked wider than they are seen.
    let reach = if ir_given { 0.6 } else { 1.4 };
    let mut stamps = Vec::new();
    for (r, _) in found.iter().take(12) {
        let at = (mm(r.x as f64 + r.width as f64 / 2.0), mm(r.y as f64 + r.height as f64 / 2.0));
        let mut s = Stamp { kind: Kind::Heal, size: mm(r.width.max(r.height) as f64) * reach, feather: FEATHER, points: vec![at], from: None };
        // The mask is the scan's as read.
        let t = Instant::now();
        s.from = source(&planes, w, h, &place, m.skew, &s, None);
        eprintln!("{} (source in {} µs)", s.text(), t.elapsed().as_micros());
        stamps.push(s);
    }
    let on = ConvertArgs { retouch: stamps.clone(), ..a.clone() };
    let draw = |a: &ConvertArgs| render(full.frame_retouched(None, 0.0, &a.retouch, &Silent).unwrap(), &how(&roll, a), &Silent).unwrap().planes.unwrap();
    let (before, after) = (draw(&a), draw(&on));
    // 160 px around each, before over after, side by side.
    let side = 160usize;
    let channels = before.len();
    let mut data = vec![0u8; stamps.len() * side * 2 * side * channels];
    for (k, s) in stamps.iter().enumerate() {
        let c = s.path(m.skew, size)[0];
        let (x0, y0) = (((c.0 / 25.4 * dpi) as usize).saturating_sub(side / 2).min(w - side), ((c.1 / 25.4 * dpi) as usize).saturating_sub(side / 2).min(h - side));
        for (row, planes) in [(0, &before), (side, &after)] {
            for y in 0..side {
                for x in 0..side {
                    for (c, p) in planes.iter().enumerate() {
                        data[((row + y) * stamps.len() * side + k * side + x) * channels + c] = (p[(y0 + y) * w + x0 + x].clamp(0.0, 1.0) * 255.0) as u8;
                    }
                }
            }
        }
    }
    let color = if channels == 3 { ColorFormat::Rgb24 } else { ColorFormat::Gray8 };
    let name = out.join(format!("{}.tiff", path.file_stem().unwrap().to_string_lossy()));
    save(&Image { width: (stamps.len() * side) as u32, height: 2 * side as u32, color, resolution: 100, data }, &name);
    eprintln!("{}", name.display());
    // One stroke more, on the screen's size and at full size.
    let small = full.reduced(1800);
    let tiles: Vec<Rect> = (0..4).map(|k| Rect { x: 1024 * (k % 2), y: 1024 * (k / 2), width: 1024, height: 1024 }).collect();
    let (mut c1, mut c2) = (StageCache::new(4 << 30), StageCache::new(4 << 30));
    for n in [0, 1, 2, stamps.len()] {
        let a = ConvertArgs { retouch: stamps[..n].to_vec(), ..a.clone() };
        let t = Instant::now();
        render_cached(small.frame_retouched(None, 0.0, &a.retouch, &Silent).unwrap(), (&mut c1, n as u64), &how(&roll, &a), &Silent).unwrap();
        let screen = t.elapsed().as_millis();
        let t = Instant::now();
        let frame = full.frame_retouched(None, 0.0, &a.retouch, &Silent).unwrap();
        let laid = t.elapsed().as_millis();
        render_parts(frame, (&mut c2, n as u64), &how(&roll, &a), &tiles, &Silent).unwrap();
        eprintln!("{n} strokes on {w} x {h}: screen {screen} ms; full size {} ms, {laid} of them to copy the scan and lay them", t.elapsed().as_millis());
    }
}

/// A contact sheet is given to others: no home folder, no user's name.
#[test]
#[cfg(unix)]
fn the_command_shown_has_no_name() {
    let shown = |args: &[&str]| command_shown(args.iter().map(|s| s.to_string()), Some("/home/ada"));
    let typed = ["convert", "/home/ada/films/my roll/", "--exposure", "-0.5", "--output=/run/media/ada/out", "../ada/x", "tiff/01.tiff"];
    assert_eq!(shown(&typed), "plenka convert 'my roll' --exposure -0.5 --output=out '../(user)/x' tiff/01.tiff");
}

/// A rejected frame is not written, the others as if it were; all rejected,
/// nothing is, and it is said.
#[test]
fn rejected_frames_are_left_out() {
    use crate::progress::tests::Recorder;
    let d = tmp_dir("rejected");
    let (w, h) = (120, 80);
    for (n, e) in [("r-01.tiff", 0.0), ("r-02.tiff", 0.4)] {
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, e)), &d.join(n));
    }
    let convert = |out: &str| {
        let rec = Recorder::default();
        let job = ConvertFiles { inputs: vec![d.clone()], output: Some(d.join(out)), no_ice: true, film: None };
        convert_files(job, &args(&[]), &Layer::default(), &Library::default(), &rec).map(|_| rec.lines.take().join("\n"))
    };
    std::fs::write(d.join("plenka.toml"), "[frames.2]\nreject = false\n").unwrap();
    convert("all/").unwrap();
    std::fs::write(d.join("plenka.toml"), "[frames.2]\nreject = true\n").unwrap();
    assert!(convert("kept/").unwrap().contains("r-02.tiff: rejected, left out"));
    let files = |out: &str| {
        let mut f: Vec<_> = std::fs::read_dir(d.join(out)).unwrap().map(|e| e.unwrap().path()).collect();
        f.sort();
        f
    };
    let (all, kept) = (files("all"), files("kept"));
    assert_eq!((all.len(), kept.len()), (2, 1));
    assert!(std::fs::read(&all[0]).unwrap() == std::fs::read(&kept[0]).unwrap(), "the roll's analysis has both");
    std::fs::write(d.join("plenka.toml"), "[frames.1]\nreject = true\n[frames.2]\nreject = true\n").unwrap();
    assert!(convert("none/").unwrap_err().to_string().contains("every frame is rejected"));
}

/// `--frame-size` gives the picture the way the scans lie.
#[test]
fn the_format_follows_strips_across_the_holder() {
    let mut a = args(&[]);
    a.frame_size = Some(plenka_filmscan::frames::FrameSize::parse("6x9").unwrap());
    let scan = |width, height| plenka_filmscan::crop::Borders {
        width,
        height,
        dpi: 25.4,
        sides: [None; 4],
        at_edge: [false; 4],
        holder: [None; 4],
        film: plenka_filmscan::frames::Film::Negative,
    };
    assert_eq!(super::format_size(&[scan(58, 86)], &a), (Some(56.0), Some(84.0)));
    assert_eq!(super::format_size(&[scan(86, 58)], &a), (Some(84.0), Some(56.0)));
    assert_eq!(super::format_size(&[], &a), (Some(56.0), Some(84.0)));
}
