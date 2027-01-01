// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

use super::*;
use plenka_drivers::esci::Esci;
use crate::progress::Stderr;
use crate::testutil::tmp_dir;
use clap::Parser;
use plenka_drivers::transport::mock::{scan_ice_script, scan_image_script, v850_identity, MockTransport};

/// What `scan-frames` and `scan` refuse before looking for a scanner;
/// frames told as split or blank.
#[test]
fn refused_before_the_scanner_is_looked_for() {
    let r = &crate::progress::Stderr;
    let e = scan_frames(scan_frames_args(&["--convert", "--gamma", "1.8"]), &Layer::default(), &Library::default(), r).unwrap_err();
    assert!(e.to_string().contains("--convert needs linear scans"), "{e}");
    let e = scan_frames(scan_frames_args(&["--ice", "--film", "bw"]), &Layer::default(), &Library::default(), r).unwrap_err();
    assert!(e.to_string().contains("silver B&W"), "{e}");
    let scan = crate::testcli::Scan::try_parse_from(["plenka", "--ice", "--mode", "gray", "-o", "x.tiff"]).unwrap().args;
    assert!(scan_command(&scan, &Experiments::default(), r).unwrap_err().to_string().contains("--mode color"));

    let rect = |x| plenka_filmscan::frames::Rect { x, y: 0, width: 100, height: 70 };
    let det = plenka_filmscan::frames::Detection { strips: vec![rect(0)], frames: vec![rect(0), rect(100)], fits: vec![Fit::Split, Fit::Blank], base_levels: vec![0.5] };
    let lines = frame_lines(&det, 100.0);
    assert!(lines[1].ends_with("split from a longer run)") && lines[2].ends_with("blank: no picture there)"), "{lines:?}");
    // Slides: dark film around the pictures; none on an empty preview.
    let img = Image { width: 50, height: 50, color: ColorFormat::Gray16, resolution: 100, data: vec![255; 50 * 50 * 2] };
    let detect = scan_frames_args(&["--film", "slide"]).detect;
    assert!(frames_in(&img, &detect).frames.is_empty());
}

fn scan_frames_args(extra: &[&str]) -> ScanFramesArgs {
    let a = crate::testcli::ScanFrames::try_parse_from([&["plenka"][..], extra].concat()).unwrap().args;
    let b = super::scan_frames_args(extra).unwrap();
    assert_eq!((a.output.as_str(), a.resolution, a.ice, a.detect.film == b.detect.film), (b.output.as_str(), b.resolution, b.ice, true));
    a
}

/// Film base per channel of the color negative.
const BASE: [f32; 3] = [0.38, 0.26, 0.19];
/// What the opaque holder reads.
const HOLDER: f32 = 0.001;

/// Transmission at (x, y) in 100 dpi pixels of the holder area: one
/// strip of color negative at x 100..330, y 60..920, with two textured
/// frames (rows 80..360 and 390..670, columns 110..320).
fn holder(x: u32, y: u32, c: usize) -> f32 {
    if !(100..330).contains(&x) || !(60..920).contains(&y) {
        return HOLDER;
    }
    let in_frame = (110..320).contains(&x) && ((80..360).contains(&y) || (390..670).contains(&y));
    if !in_frame {
        return BASE[c];
    }
    let t = ((x * 7 + y * 13) % 17) as f32 / 17.0;
    BASE[c] * 10f32.powf(-(0.2 + 0.8 * t))
}

/// An RGB 16-bit image of `holder` at the pixels `x0.., y0..`.
fn rgb48(x0: u32, y0: u32, w: u32, h: u32) -> Image {
    let mut data = Vec::new();
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            for c in 0..3 {
                data.extend_from_slice(&((holder(x, y, c) * 65535.0).round() as u16).to_le_bytes());
            }
        }
    }
    Image { width: w, height: h, color: ColorFormat::Rgb48, resolution: 100, data }
}

#[test]
fn scan_frames_with_infrared_then_convert() {
    let dirt = infrared_roll("scan-frames", "");
    // The infrared dirt was measured on each frame, the speck found.
    assert!(matches!(dirt[..], [(1, _, Dirt::Infrared(p1)), (2, _, Dirt::Infrared(p2))] if p1 > 0.0 && p2 == 0.0), "{dirt:?}");
    // By frame 1's own threshold, which finds nothing; frame 2's the roll's.
    let mut dirt = infrared_roll("scan-frames-own", "crop = \"none\"\nrotate = 0\n[frames.1]\nice-threshold = 1.0\n");
    dirt.sort_by_key(|d| d.0);
    assert!(matches!(dirt[..], [(1, _, Dirt::Infrared(0.0)), (2, _, Dirt::Infrared(0.0))]), "{dirt:?}");
}

/// Two frames scanned with their infrared passes, a speck on the first, then
/// converted by the settings `file`: the dust told.
fn infrared_roll(name: &str, file: &str) -> Vec<(usize, String, Dirt)> {
    let d = tmp_dir(name);
    if !file.is_empty() {
        std::fs::write(d.join(FILE_NAME), file).unwrap();
    }
    let prefix = d.join("roll").display().to_string();
    std::fs::write(d.join(crate::roll::FILE_NAME), "number = \"2026-06\"\n").unwrap();
    let a = scan_frames_args(&["--film", "color", "--ice", "--convert", "--crop", "none", "--rotate", "0", "-r", "100", "-o", &prefix]);

    // The scanner sends the preview, then each frame found in it.
    let preview_req = preview_request(&a);
    let p = preview_req.to_parameters(&v850_identity()).unwrap();
    let preview = rgb48(0, 0, p.width, p.height);
    let mut script = scan_image_script(&preview_req, &preview.data, 1 << 16);
    let det = frames_in(&preview, &a.detect);
    assert_eq!(det.frames.len(), 2);
    let mut sizes = Vec::new();
    for (i, f) in det.frames.iter().enumerate() {
        let req = frame_request(&a, f.to_mm(100.0));
        let p = req.to_parameters(&v850_identity()).unwrap();
        let rgb = rgb48(p.x_offset, p.y_offset, p.width, p.height);
        // Infrared: clear film, and a 3 x 3 px speck on frame 1.
        let speck = |x: u32, y: u32| i == 0 && (40..43).contains(&x) && (50..53).contains(&y);
        let ir: Vec<u8> = (0..p.height).flat_map(|y| (0..p.width).map(move |x| if speck(x, y) { 20 } else { 230 })).collect();
        script.extend(scan_ice_script(&req, ColorFormat::Gray8, &rgb.data, &ir, 1 << 16));
        sizes.push((p.width, p.height));
    }

    let mut s = Esci::new(MockTransport::new(script));
    let dirt = scan_frames_with(&mut s, &a, &Layer::default(), Some("Perfection V850"), &Library::default(), &crate::progress::Stderr).unwrap();
    assert!(s.into_inner().finished());

    for name in ["preview", "preview-frames", "01", "01-ir", "02", "02-ir"] {
        assert!(d.join(format!("roll-{name}.tiff")).exists(), "{name}");
    }
    // Each raw frame records the scanner, the date and where it lies.
    for (i, f) in det.frames.iter().enumerate() {
        let meta = tiff::read_meta(&d.join(format!("roll-{:02}.tiff", i + 1))).unwrap();
        assert_eq!(meta.scanner.as_deref(), Some("Perfection V850"));
        assert!(meta.date.is_some());
        let ((x, y), (l, t, _, _)) = (meta.position_mm.unwrap(), f.to_mm(100.0));
        assert!((x - l).abs() < 1e-3 && (y - t).abs() < 1e-3, "{x},{y} vs {l},{t}");
    }
    for (i, &(w, h)) in sizes.iter().enumerate() {
        let pos = tiff::read(&d.join(format!("tiff/2026-06-{:02}.tiff", i + 1))).unwrap();
        assert_eq!((pos.width, pos.height, pos.color), (w, h, ColorFormat::Rgb48));
    }
    dirt
}

/// What the mock scanner sends for `a`: the preview, then each frame
/// found in it (no infrared).
fn batch_script(a: &ScanFramesArgs) -> Vec<plenka_drivers::transport::mock::Step> {
    let preview_req = preview_request(a);
    let p = preview_req.to_parameters(&v850_identity()).unwrap();
    let preview = rgb48(0, 0, p.width, p.height);
    let mut script = scan_image_script(&preview_req, &preview.data, 1 << 16);
    for f in frames_in(&preview, &a.detect).frames {
        let req = frame_request(a, f.to_mm(100.0));
        let p = req.to_parameters(&v850_identity()).unwrap();
        script.extend(scan_image_script(&req, &rgb48(p.x_offset, p.y_offset, p.width, p.height).data, 1 << 16));
    }
    script
}

#[test]
fn a_roll_in_two_batches() {
    // A roll's folder: the generic names.
    let d = tmp_dir("batches");
    let prefix = format!("{}/", d.display());
    std::fs::write(d.join(crate::roll::FILE_NAME), "number = \"r7\"\n").unwrap();
    let run = |extra: &[&str]| {
        let a = scan_frames_args(&[&["--film", "color", "-r", "100", "-o", &prefix][..], extra].concat());
        scan_frames_with(&mut Esci::new(MockTransport::new(batch_script(&a))), &a, &Layer::default(), None, &Library::default(), &crate::progress::Stderr)
    };
    run(&[]).unwrap();
    assert_eq!(scanned_frames(&prefix).iter().map(|f| f.0).collect::<Vec<_>>(), [1, 2]);
    // A number that would overwrite the first batch: refused.
    let err = run(&["--first", "1"]).unwrap_err().to_string();
    assert!(err.contains("01.tiff already exists"), "{err}");
    // The same command again is the next batch: it goes on from 3,
    // keeps its own preview, and --convert takes the whole roll.
    run(&["--convert"]).unwrap();
    assert_eq!(scanned_frames(&prefix).iter().map(|f| f.0).collect::<Vec<_>>(), [1, 2, 3, 4]);
    for name in ["preview", "preview-03", "preview-03-frames", "tiff/r7-01", "tiff/r7-02", "tiff/r7-03", "tiff/r7-04"] {
        assert!(d.join(format!("{name}.tiff")).exists(), "{name}");
    }
    // A number works too, and is checked.
    assert!(run(&["--first", "4"]).unwrap_err().to_string().contains("04.tiff"));
    run(&["--first", "11", "--dry-run"]).unwrap();
    assert!(d.join("preview-11.tiff").exists());
    assert_eq!(crate::files::roll_scans(&d).len(), 4);
    assert!(crate::testcli::ScanFrames::try_parse_from(["plenka", "--first", "0"]).is_err());
}

/// `--convert` leaves the rejected frames out, of the batches before and of
/// this one; all rejected, the scans are kept and it is not an error.
#[test]
fn a_batch_leaves_the_rejected_frames_out() {
    let run = |name: &str, rejected: &[u32]| {
        let d = tmp_dir(name);
        let prefix = format!("{}/", d.display());
        std::fs::write(d.join(crate::roll::FILE_NAME), "number = \"r7\"\n").unwrap();
        std::fs::write(d.join(FILE_NAME), rejected.iter().map(|n| format!("[frames.{n}]\nreject = true\n")).collect::<String>()).unwrap();
        let lines = crate::progress::tests::Recorder::default();
        for extra in [&[][..], &["--convert"]] {
            let a = scan_frames_args(&[&["--film", "color", "-r", "100", "-o", &prefix][..], extra].concat());
            scan_frames_with(&mut Esci::new(MockTransport::new(batch_script(&a))), &a, &Layer::default(), None, &Library::default(), &lines).unwrap();
        }
        assert_eq!(scanned_frames(&prefix).len(), 4);
        let written: Vec<u32> = (1..=4).filter(|n| d.join(format!("tiff/r7-0{n}.tiff")).exists()).collect();
        (written, lines.lines.borrow().join("\n"))
    };
    let (written, told) = run("batch-rejected", &[1, 4]);
    assert_eq!(written, [2, 3]);
    assert!(told.contains("01.tiff: rejected, left out"), "{told}");
    let (written, told) = run("batch-all-rejected", &[1, 2, 3, 4]);
    assert!(written.is_empty() && told.contains("Nothing converted: every frame is rejected"), "{told}");
}

/// The batches before, exported from the interface: `--convert` renders them
/// by the roll's settings and their own, under the command line's, and says
/// what it replaces.
#[test]
fn a_batch_is_converted_by_the_roll_s_settings() {
    let run = |name: &str, settings: &str, extra: &[&str], given: &Layer| {
        let d = tmp_dir(name);
        let prefix = format!("{}/", d.display());
        std::fs::write(d.join(crate::roll::FILE_NAME), "number = \"r7\"\n").unwrap();
        std::fs::write(d.join(FILE_NAME), settings).unwrap();
        std::fs::create_dir(d.join("tiff")).unwrap();
        std::fs::write(d.join("tiff/r7-01.tiff"), b"old").unwrap();
        let a = scan_frames_args(&[&["--film", "color", "-r", "100", "--convert", "-o", &prefix][..], extra].concat());
        let lines = crate::progress::tests::Recorder::default();
        scan_frames_with(&mut Esci::new(MockTransport::new(batch_script(&a))), &a, given, None, &Library::default(), &lines).unwrap();
        let read = |n: u32| tiff::read(&d.join(format!("tiff/r7-0{n}.tiff"))).unwrap();
        ([read(1), read(2)], lines.lines.borrow().join("\n"))
    };
    let base = "crop = \"none\"\nrotate = \"0\"\n";
    let (plain, _) = run("batch-plain", base, &[], &Layer::default());
    let (own, told) = run("batch-own", &format!("{base}exposure = -1.0\n[frames.2]\nmirror = true\nexposure = 1.0\n"), &[], &Layer::default());
    assert!(told.contains("note: replacing 1 file already in") && told.contains("Settings: "), "{told}");
    let mean = |i: &Image| i.data.iter().skip(1).step_by(2).map(|&v| v as f64).sum::<f64>();
    assert!(mean(&own[0]) < mean(&plain[0]) && mean(&own[1]) > mean(&plain[1]));
    // The command line's over the file's.
    let command = <crate::testcli::ScanFrames as clap::CommandFactory>::command();
    let given = Layer::given(&command.try_get_matches_from(["plenka", "--exposure", "0.5"]).unwrap());
    let (over, _) = run("batch-over", &format!("{base}exposure = -1.0\n"), &["--exposure", "0.5"], &given);
    assert!(mean(&over[0]) > mean(&own[0]));
}

/// `--convert` signs by the recipes that ask, `--signature none` does
/// not; a signature whose picture is missing stops before the frames
/// are scanned.
#[test]
fn a_batch_converted_is_signed() {
    use crate::recipes::Recipes;
    use crate::signatures::{Signature, Signatures};
    let signed = Signature { text: "Proof".into(), size: 20.0, ..Signature::new("proof") };
    let gone = Signature { image: Some("gone.png".into()), ..Signature::new("gone") };
    let run = |name: &str, signature: &str, extra: &[&str]| {
        let d = tmp_dir(name);
        std::fs::write(d.join(crate::roll::FILE_NAME), "number = \"r7\"\n").unwrap();
        let prefix = format!("{}/", d.display());
        let a = scan_frames_args(&[&["--film", "color", "-r", "100", "--convert", "-o", &prefix][..], extra].concat());
        let mut recipes = Recipes::default();
        recipes.list[0].signature = Some(signature.into());
        let signatures = Signatures { list: vec![signed.clone(), gone.clone()], dir: d.to_path_buf() };
        let lines = crate::progress::tests::Recorder::default();
        let command = <crate::testcli::ScanFrames as clap::CommandFactory>::command();
        let given = Layer::given(&command.try_get_matches_from([&["plenka"][..], extra].concat()).unwrap());
        let done = scan_frames_with(&mut Esci::new(MockTransport::new(batch_script(&a))), &a, &given, None, &Library { recipes: recipes.clone(), signatures: signatures.clone(), ..Library::default() }, &lines);
        (d, done.map(|_| lines.lines.borrow().join("\n")))
    };
    let (with, done) = run("signed-batch", "proof", &[]);
    done.unwrap();
    let (without, done) = run("unsigned-batch", "proof", &["--signature", "none", "--border", "5", "--border-on", "jpeg"]);
    // Said: the border goes on no file.
    let told = done.unwrap();
    assert!(told.contains("--border does nothing here") && !told.contains("--signature signs nothing"), "{told}");
    for n in ["01", "02"] {
        let read = |d: &Path, f: String| tiff::read(&d.join(f)).unwrap().data;
        assert_eq!(read(&with, format!("{n}.tiff")), read(&without, format!("{n}.tiff")), "the scans are the same");
        assert_ne!(read(&with, format!("tiff/r7-{n}.tiff")), read(&without, format!("tiff/r7-{n}.tiff")));
    }
    let (d, done) = run("signature-gone", "gone", &[]);
    let err = format!("{:#}", done.unwrap_err());
    assert!(err.contains("gone.png"), "{err}");
    assert!(d.join("preview.tiff").exists() && !d.join("01.tiff").exists());
}

/// Slides in a roll's own folder are recorded in its settings, the
/// rest of the file as it was; a lone prefix writes no settings.
#[test]
fn slides_are_recorded_in_the_roll() {
    let d = tmp_dir("slide-film");
    let dir = d.join("roll");
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join(FILE_NAME);
    let keep = |output: String| {
        let a = scan_frames_args(&["--film", "slide", "-o", &output]);
        keep_film(&a, &roll_prefix(&a.output).unwrap(), &Stderr).unwrap();
    };
    keep(dir.join("lone").display().to_string());
    assert!(!file.exists());
    std::fs::write(&file, "# mine\nlocal = 0.2\n\n[frames.2]\nlocal = 0.1\n").unwrap();
    keep(format!("{}/", dir.display()));
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text, "film = \"slide\"\n# mine\nlocal = 0.2\n\n[frames.2]\nlocal = 0.1\n");
    keep(format!("{}/", dir.display()));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    // Begun with the mark of some Windows editors: still read afterwards.
    std::fs::write(&file, "\u{feff}local = 0.2\n").unwrap();
    keep(format!("{}/", dir.display()));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "film = \"slide\"\nlocal = 0.2\n");
}

#[test]
fn a_finer_preview_finds_the_same_frames() {
    let d = tmp_dir("scan-preview-200");
    let prefix = d.join("roll").display().to_string();
    let a = scan_frames_args(&["--film", "color", "--preview-resolution", "200", "-o", &prefix]);
    assert!(crate::testcli::ScanFrames::try_parse_from(["plenka", "--preview-resolution", "150"]).is_err());
    let req = preview_request(&a);
    assert_eq!(req.resolution, 200);
    let p = req.to_parameters(&v850_identity()).unwrap();
    // The 100 dpi holder, each pixel as 2 x 2.
    let coarse = rgb48(0, 0, p.width / 2, p.height / 2);
    let mut data = Vec::new();
    for y in 0..p.height {
        for x in 0..p.width {
            let i = (((y / 2).min(coarse.height - 1) * coarse.width + (x / 2).min(coarse.width - 1)) * 6) as usize;
            data.extend_from_slice(&coarse.data[i..i + 6]);
        }
    }
    let mut s = Esci::new(MockTransport::new(scan_image_script(&req, &data, 1 << 16)));
    let preview = preview(&mut s, &a, &prefix, "", &Stderr).unwrap();
    assert!(s.into_inner().finished());
    assert_eq!(preview.image.resolution, 200);
    let want: Vec<_> = frames_in(&coarse, &a.detect).frames.iter().map(|f| f.to_mm(100.0)).collect();
    assert_eq!((preview.areas_mm(), want.len()), (want, 2));
    assert!(preview.black.is_some());
}

/// `plenka scan` on a V850: its --focus told and ignored, the scan
/// written; a request it cannot do refused before it is opened.
#[test]
fn a_scan_on_a_v850_without_its_focus() {
    use crate::progress::tests::Recorder;
    let d = tmp_dir("scan-one");
    let out = d.join("one.tiff").display().to_string();
    let parse = |extra: &[&str]| crate::testcli::Scan::try_parse_from([&["plenka", "-r", "100", "--depth", "16", "--source", "holder", "--area", "10,10,5,4", "-o", &out][..], extra].concat()).unwrap().args;
    let v850 = plenka_drivers::MODELS.iter().find(|m| m.pid == 0x0151);
    let a = parse(&["--focus", "2.5"]);
    let req = scan_request(&a, None, &Experiments::default());
    let p = req.to_parameters(&v850_identity()).unwrap();
    let script = scan_image_script(&req, &rgb48(0, 0, p.width, p.height).data, 1 << 16);
    let rec = Recorder::default();
    let open = || Ok(Box::new(Esci::new(MockTransport::new(script))) as Box<dyn Scanner>);
    scan_on(v850, open, &a, &Experiments::default(), &rec).unwrap();
    assert!(rec.lines.take().join("\n").contains("V850 Pro has no focus command; --focus is ignored"));
    assert_eq!(tiff::read(std::path::Path::new(&out)).unwrap().width, p.width);
    let never = || -> Result<Box<dyn Scanner>> { panic!("not opened") };
    let e = scan_on(None, never, &a, &Experiments::default(), &Recorder::default()).unwrap_err();
    assert!(e.to_string().contains("only implemented for ESC/I scanners, the V600"), "{e}");
    // On a V600: the flatbed refused, then a frame too close to the top.
    let v600 = plenka_drivers::MODELS.iter().find(|m| m.pid == 0x013a);
    let flatbed = crate::testcli::Scan::try_parse_from(["plenka", "-o", &out]).unwrap().args;
    assert!(scan_on(v600, never, &flatbed, &Experiments::default(), &Recorder::default()).unwrap_err().to_string().contains("--source holder"));
    let top = crate::testcli::Scan::try_parse_from(["plenka", "-r", "3200", "--source", "holder", "--area", "40,1,24,36", "-o", &out]).unwrap().args;
    assert!(scan_on(v600, never, &top, &Experiments::default(), &Recorder::default()).is_err());
}

#[test]
fn the_interface_s_way_preview_then_a_corrected_frame() {
    let d = tmp_dir("scan-steps");
    let prefix = d.join("roll").display().to_string();
    let a = scan_frames_args(&["--film", "color", "-o", &prefix]);
    let preview_req = preview_request(&a);
    let p = preview_req.to_parameters(&v850_identity()).unwrap();
    let mut script = scan_image_script(&preview_req, &rgb48(0, 0, p.width, p.height).data, 1 << 16);
    // The second frame found, its top moved down 1 mm by the user.
    let det = frames_in(&rgb48(0, 0, p.width, p.height), &a.detect);
    let (l, t, w, h) = det.frames[1].to_mm(100.0);
    let moved = (l, t + 1.0, w, h);
    let req = frame_request(&a, moved);
    let fp = req.to_parameters(&v850_identity()).unwrap();
    script.extend(scan_image_script(&req, &rgb48(fp.x_offset, fp.y_offset, fp.width, fp.height).data, 1 << 16));
    let mut s = Esci::new(MockTransport::new(script));

    let preview = preview(&mut s, &a, &prefix, "", &Stderr).unwrap();
    assert_eq!(preview.areas_mm().len(), 2);
    assert!(preview.black.is_some() && preview.annotated.exists());
    let out = d.join("roll-02.tiff");
    let mut written = Vec::new();
    scan_batch(&mut s, &a, &[(moved, out.clone())], Some("Perfection V850"), &a.convert_args, &Stderr, &mut |step| {
        if let BatchStep::Written(i, f) = step {
            written.push((i, f));
        }
    })
    .unwrap();
    let [(0, frame)] = &written[..] else { panic!("one frame written") };
    assert!(s.into_inner().finished());
    assert_eq!((frame.number, frame.ir.is_none(), frame.dirt.is_none()), (2, true, true));
    let meta = tiff::read_meta(&out).unwrap();
    let (x, y) = meta.position_mm.unwrap();
    assert!((x - l).abs() < 1e-6 && (y - (t + 1.0)).abs() < 1e-6, "{x} {y}");
}

/// Film on the glass: area 2 (the glass' focus), no holder's black,
/// no infrared pass.
#[test]
fn film_on_the_glass() {
    let d = tmp_dir("scan-glass");
    let prefix = d.join("roll").display().to_string();
    let a = scan_frames_args(&["--film", "color", "--source", "glass", "-o", &prefix]);
    let req = preview_request(&a);
    assert_eq!(req.source, Source::TransparencyArea2);
    let p = req.to_parameters(&v850_identity()).unwrap();
    let mut script = scan_image_script(&req, &rgb48(0, 0, p.width, p.height).data, 1 << 16);
    let area = (10.0, 10.0, 30.0, 20.0);
    let fr = frame_request(&a, area);
    assert_eq!(fr.source, Source::TransparencyArea2);
    let fp = fr.to_parameters(&v850_identity()).unwrap();
    script.extend(scan_image_script(&fr, &rgb48(fp.x_offset, fp.y_offset, fp.width, fp.height).data, 1 << 16));
    let mut s = Esci::new(MockTransport::new(script));
    let preview = preview(&mut s, &a, &prefix, "", &Stderr).unwrap();
    assert!(preview.black.is_none());
    scan_batch(&mut s, &a, &[(area, d.join("roll-01.tiff"))], None, &a.convert_args, &Stderr, &mut |_| {}).unwrap();
    assert!(s.into_inner().finished());
    assert!(check_scan_options(a.source.source(), Some(FilmArg::Color), ModeArg::Color, true).unwrap_err().to_string().contains("--source holder"));
}

/// The command that scans a dusty frame again reads the film where it was.
#[test]
fn a_frame_is_scanned_again_from_its_source() {
    for source in ["holder", "glass"] {
        let a = scan_frames_args(&["--film", "color", "--source", source, "-o", "roll"]);
        let line = rescan_command(&a, (10.0, 10.0, 30.0, 20.0), Path::new("roll-01.tiff"));
        assert!(line.contains(&format!("--source {source} ")), "{line}");
    }
}

#[test]
fn dry_run_only_previews() {
    let d = tmp_dir("dry-run");
    let prefix = d.join("roll").display().to_string();
    let a = scan_frames_args(&["--film", "color", "--dry-run", "-o", &prefix]);
    let req = preview_request(&a);
    let p = req.to_parameters(&v850_identity()).unwrap();
    let preview = rgb48(0, 0, p.width, p.height);
    let mut s = Esci::new(MockTransport::new(scan_image_script(&req, &preview.data, 1 << 16)));
    assert!(scan_frames_with(&mut s, &a, &Layer::default(), None, &Library::default(), &crate::progress::Stderr).unwrap().is_empty());
    assert!(s.into_inner().finished());
    assert!(d.join("roll-preview-frames.tiff").exists() && !d.join("roll-01.tiff").exists());

    // The holder's black level, measured outside the strip.
    let det = frames_in(&preview, &a.detect);
    let black = holder_black(&preview, &det).unwrap();
    assert!(black.iter().all(|&b| (b - HOLDER).abs() < 2e-5), "{black:?}");
    let gray = Image { color: ColorFormat::Gray16, data: crate::imageops::plane(&preview, 1).iter().flat_map(|v| ((v * 65535.0) as u16).to_le_bytes()).collect(), ..preview };
    assert!(holder_black(&gray, &det).is_none(), "color previews only");
    // Too little of the holder to measure: no level.
    let no_strips = plenka_filmscan::frames::Detection { strips: Vec::new(), frames: Vec::new(), fits: Vec::new(), base_levels: Vec::new() };
    assert!(holder_black(&rgb48(0, 0, 9, 9), &no_strips).is_none(), "81 pixels of holder");
}

#[test]
fn scan_writes_the_tiff() {
    let d = tmp_dir("scan");
    let out = d.join("film.tiff");
    let cli = crate::testcli::Scan::try_parse_from(["plenka", "--source", "holder", "--mode", "gray", "--depth", "16", "-r", "100", "--area", "0,0,5,2.54", "--samples", "2", "-o", out.to_str().unwrap()]);
    let a = cli.unwrap().args;
    let req = scan_request(&a, None, &Experiments::default());
    assert_eq!((req.source, req.gamma, req.samples), (Source::Transparency, plenka_drivers::esci::job::gamma::LINEAR, 2));
    // 19 x 10 px, two readings per line: 20 rows sent.
    let rows: Vec<u8> = (0..19 * 20u16).flat_map(|v| (v * 100).to_le_bytes()).collect();
    let t = MockTransport::new(scan_image_script(&req, &rows, 100));
    scan(&mut Esci::new(t), Some("Perfection V850"), &req, &out, Compression::default(), &crate::progress::Stderr).unwrap();
    let img = tiff::read(&out).unwrap();
    assert_eq!((img.width, img.height, img.color), (19, 10, ColorFormat::Gray16));
    // A frame scanned again has its place on the contact sheet.
    let meta = tiff::read_meta(&out).unwrap();
    assert_eq!((meta.scanner.as_deref(), meta.date.is_some()), (Some("Perfection V850"), true));
    assert!(meta.position_mm.is_some_and(|(l, t)| l.abs() < 0.01 && t.abs() < 0.01), "{:?}", meta.position_mm);
    // Row 0 is the mean of rows 0 and 1 as sent.
    assert_eq!(u16::from_le_bytes([img.data[0], img.data[1]]), (19 * 100) / 2);

    // Each source and its default transfer curve.
    let req_for = |src: &str| {
        let a = crate::testcli::Scan::try_parse_from(["plenka", "--source", src]).unwrap().args;
        let r = scan_request(&a, None, &Experiments::default());
        (r.source, r.gamma)
    };
    assert_eq!(req_for("flatbed"), (Source::Flatbed, plenka_drivers::esci::job::gamma::G18));
    assert_eq!(req_for("glass"), (Source::TransparencyArea2, plenka_drivers::esci::job::gamma::LINEAR));
}

/// The previews of the sample rolls in `captures/` and what detection
/// finds on them, checked by eye: strips, then frames, in mm as
/// `plenka frames` prints them. Each roll's README gives the same areas.
const ROLLS: [(&str, &[&str], &[&str]); 7] = [
    ("film/2026-12-12_bw-120-6x7/roll1-preview.tiff", &["45.5,32.8,58.4,201.2"], &["45.5,35.8,58.4,72.9", "45.5,112.5,58.4,73.2"]),
    ("film/2026-12-12_bw-120-6x7/roll2-preview.tiff", &["45.5,32.8,58.4,201.2"], &["45.5,36.1,58.4,72.6", "45.5,112.5,58.4,73.2"]),
    (
        "film/2026-12-12_ektar-100-645/ektar-preview.tiff",
        &["2.3,16.5,59.2,223.3"],
        &["2.3,35.3,59.2,44.5", "2.3,84.3,59.2,44.5", "2.3,131.6,59.2,44.7", "2.3,181.6,59.2,44.5"],
    ),
    (
        "film/2026-12-13_portra-400-645/portra-preview.tiff",
        &["2.0,16.5,59.2,223.3"],
        &["2.0,23.9,59.2,44.7", "2.0,74.2,59.2,44.7", "2.0,123.4,59.2,44.7", "2.0,173.2,59.2,44.5"],
    ),
    (
        "film/2026-12-13_portra-160nc-135/portra160-preview.tiff",
        &["1.8,16.5,25.4,227.3", "62.0,16.3,25.4,227.1", "121.9,16.0,25.4,227.1"],
        &[
            "1.8,16.5,25.4,38.1", "1.8,54.1,25.4,38.4", "1.8,91.9,25.4,38.6", "1.8,130.0,25.4,38.4", "1.8,167.9,25.4,38.6", "1.8,206.0,25.4,37.8",
            "62.0,16.3,25.4,38.6", "62.0,54.1,25.4,38.6", "62.0,91.9,25.4,38.4", "62.0,130.0,25.4,38.4", "62.0,168.1,25.4,38.4", "62.0,206.0,25.4,37.3",
            "121.9,16.0,25.4,38.1", "121.9,53.3,25.4,38.6", "121.9,91.2,25.4,38.6", "121.9,129.3,25.4,38.6", "121.9,167.1,25.4,38.6", "121.9,205.2,25.4,37.8",
        ],
    ),
    (
        // Half frames; frames 3, 8 and 12 have edges as light as the base.
        "film/2026-12-13_bw-135-half-frame/roll1-preview.tiff",
        &["2.0,19.1,27.2,226.3"],
        &[
            "2.0,19.1,27.2,19.3", "2.0,37.8,27.2,19.6", "2.0,56.6,27.2,19.8", "2.0,75.9,27.2,19.3", "2.0,95.0,27.2,19.3", "2.0,113.5,27.2,19.6",
            "2.0,132.6,27.2,19.6", "2.0,151.9,27.2,19.3", "2.0,170.7,27.2,19.6", "2.0,189.7,27.2,19.6", "2.0,209.0,27.2,19.6", "2.0,227.6,27.2,17.8",
        ],
    ),
    (
        // Three frames: the holder's window is open glass past both
        // ends, read 0.99 (not clipped) under identity gamma tables.
        "film/2026-12-14-bw_6x6/2026-12-14-bw_6x6-preview.tiff",
        &["2.3,16.8,59.2,222.8"],
        &["2.3,37.1,59.2,59.7", "2.3,99.1,59.2,59.7", "2.3,160.0,59.2,59.7"],
    ),
];

/// Frame detection on the real previews. The captures are not in git:
/// a missing preview is skipped (and said), so the test passes anywhere
/// but only checks something where the samples are.
#[test]
fn detection_on_the_sample_rolls_is_unchanged() {
    let captures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../captures");
    let detect = DetectArgs { film: FilmArg::Bw, margin: 1.0, min_frame: 15.0, frame_size: None };
    let mut checked = 0;
    for (preview, strips, frames) in ROLLS {
        let path = captures.join(preview);
        if !path.exists() {
            eprintln!("skipped (no sample): {preview}");
            continue;
        }
        let img = crate::tiff::read(&path).unwrap();
        let det = frames_in(&img, &detect);
        let mm = |rects: &[plenka_filmscan::frames::Rect]| -> Vec<String> {
            rects
                .iter()
                .map(|r| {
                    let (l, t, w, h) = r.to_mm(img.resolution as f64);
                    format!("{l:.1},{t:.1},{w:.1},{h:.1}")
                })
                .collect()
        };
        assert_eq!(mm(&det.strips), strips, "strips of {preview}");
        assert_eq!(mm(&det.frames), frames, "frames of {preview}");
        checked += 1;
    }
    eprintln!("{checked} of {} sample previews checked", ROLLS.len());
}

/// The same previews turned as a holder that lays its strips across
/// (Expression 1680): the same frames, across too.
#[test]
fn strips_across_on_the_sample_rolls() {
    let captures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../captures");
    let detect = DetectArgs { film: FilmArg::Bw, margin: 1.0, min_frame: 15.0, frame_size: None };
    for (preview, _, frames) in ROLLS {
        let path = captures.join(preview);
        if !path.exists() {
            eprintln!("skipped (no sample): {preview}");
            continue;
        }
        let img = crate::tiff::read(&path).unwrap();
        let (w, h) = (img.width as usize, img.height as usize);
        let px = img.data.len() / (w * h);
        let data = (0..w).flat_map(|x| (0..h).map(move |y| (y * w + x) * px)).flat_map(|i| img.data[i..i + px].to_vec()).collect();
        let turned = Image { width: img.height, height: img.width, data, ..img };
        let found: Vec<String> = frames_in(&turned, &detect)
            .frames
            .iter()
            .map(|r| {
                let (l, t, w, h) = r.to_mm(turned.resolution as f64);
                format!("{t:.1},{l:.1},{h:.1},{w:.1}")
            })
            .collect();
        assert_eq!(found, frames, "{preview}");
    }
}

/// The end of a roll on a real preview: the film cut after its first frames,
/// the rest of the window open glass (skipped without the samples).
#[test]
fn a_short_strip_of_a_sample_is_found() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../captures/film/2026-12-13_bw-135-half-frame/roll1-preview.tiff");
    if !path.exists() {
        return eprintln!("skipped (no sample)");
    }
    let detect = scan_frames_args(&["--film", "bw"]).detect;
    let whole = crate::tiff::read(&path).unwrap();
    let mm = |v: f64| (v / 25.4 * whole.resolution as f64) as usize;
    let mut cut = whole.clone();
    let row = cut.data.len() / cut.height as usize;
    let px = row / cut.width as usize;
    for y in mm(19.1 + 76.0)..mm(19.1 + 226.3) {
        let line = &mut cut.data[y * row + mm(2.0) * px..y * row + mm(29.2) * px];
        line.as_chunks_mut::<2>().0.iter_mut().for_each(|v| v.copy_from_slice(&64500u16.to_le_bytes()));
    }
    let (all, some) = (frames_in(&whole, &detect).frames, frames_in(&cut, &detect).frames);
    assert_eq!(some.len(), 4, "{some:?}");
    for (a, b) in some.iter().zip(&all).take(3) {
        assert!(a.y.abs_diff(b.y) <= 2 && a.height.abs_diff(b.height) <= 2, "{a:?}, {b:?}");
    }
}

#[test]
fn scans_refused_before_the_scanner_is_opened() {
    let err = |r: Result<()>| r.unwrap_err().to_string();
    let (holder, color) = (SourceArg::Holder, ModeArg::Color);
    assert!(check_scan_options(holder, Some(FilmArg::Color), color, true).is_ok());
    assert!(check_scan_options(SourceArg::Flatbed, Some(FilmArg::Bw), ModeArg::Gray, false).is_ok());
    assert!(err(check_scan_options(holder, Some(FilmArg::Bw), color, true)).contains("--dust"));
    assert!(err(check_scan_options(holder, None, ModeArg::Gray, true)).contains("--mode color"));
    assert!(err(check_scan_options(SourceArg::Glass, None, color, true)).contains("--source holder"));

    let v850 = plenka_drivers::model::lookup(plenka_drivers::EPSON_VID, 0x0151);
    assert!(check_scanner(v850, holder, true).is_ok());
    let no_film = plenka_drivers::Model { has_tpu: false, has_ice: false, ..*v850.unwrap() };
    assert!(err(check_scanner(Some(&no_film), holder, false)).contains("transparency unit"));
    assert!(check_scanner(Some(&no_film), SourceArg::Flatbed, false).is_ok());
    let no_ice = plenka_drivers::Model { has_ice: false, ..*v850.unwrap() };
    assert!(err(check_scanner(Some(&no_ice), holder, true)).contains("no infrared light"));
    let esci2 = plenka_drivers::Model { command_set: plenka_drivers::CommandSet::Esci2, ..*v850.unwrap() };
    assert!(err(check_scanner(Some(&esci2), holder, false)).contains("ESC/I scanners"));
    assert!(check_scanner(None, holder, false).is_err());
    let v600 = plenka_drivers::model::lookup(plenka_drivers::EPSON_VID, 0x013a);
    assert!(check_scanner(v600, holder, true).is_ok());
    assert!(err(check_scanner(v600, SourceArg::Flatbed, false)).contains("only film in the holder"));
    let asked = |o: &[&str]| check_frames_request(v600, &scan_frames_args(&[&["--film", "color", "-o", "x"][..], o].concat()));
    assert!(asked(&["-r", "2400", "--ice"]).is_ok());
    let other = |o: &[&str]| check_frames_request(v600, &scan_frames_args(&[&["-o", "x", "-r", "3200"][..], o].concat()));
    assert!(other(&["--film", "bw"]).is_ok() && other(&["--film", "slide", "--ice"]).is_ok());
    assert!(asked(&["-r", "4800"]).is_ok());
    assert!(err(asked(&["-r", "9600"])).contains("6400 dpi at most"));
    assert!(err(asked(&["-r", "3200", "--samples", "2"])).contains("read once"));
}

/// Each driver's own limits, before its scanner is opened: for a scan, and for a roll's frames.
#[test]
fn each_driver_says_what_it_cannot_scan() {
    let optic = plenka_drivers::model::lookup(plenka_drivers::plustek::VID, 0x1825).or_else(|| plenka_drivers::model::MODELS.iter().find(|m| crate::plustek::of(m).is_some()));
    let canon = plenka_drivers::model::MODELS.iter().find(|m| m.command_set == CommandSet::Canon);
    for model in [optic, canon] {
        let name = model.unwrap().name;
        let asked = |o: &[&str]| check_frames_request(model, &scan_frames_args(&[&["--film", "color", "-o", "x"][..], o].concat()));
        asked(&["-r", "1800"]).unwrap_or_else(|e| panic!("{name}: {e:#}"));
        assert!(asked(&["-r", "20000"]).is_err(), "{name}");
        // Never opened when it cannot.
        let a = crate::testcli::Scan::try_parse_from(["plenka", "-r", "20000", "-o", "x.tiff"]).unwrap().args;
        scan_on(model, || panic!("{name}: opened"), &a, &Experiments::default(), &crate::progress::Stderr).unwrap_err();
    }
}

/// An empty holder: nothing is scanned, and the preview to look at is named.
#[test]
fn no_frame_on_the_preview() {
    let d = tmp_dir("no-frames");
    let prefix = d.join("roll").display().to_string();
    let a = scan_frames_args(&["--film", "color", "-o", &prefix]);
    let req = preview_request(&a);
    let p = req.to_parameters(&v850_identity()).unwrap();
    let dark = vec![0; (p.width * p.height * 6) as usize];
    let mut s = Esci::new(MockTransport::new(scan_image_script(&req, &dark, 1 << 16)));
    let e = scan_frames_with(&mut s, &a, &Layer::default(), None, &Library::default(), &crate::progress::Stderr).unwrap_err().to_string();
    assert!(e.starts_with("no frames found; check ") && e.ends_with("roll-preview-frames.tiff"), "{e}");
    assert!(d.join("roll-preview-frames.tiff").exists() && !d.join("roll-01.tiff").exists());
}

/// Stops the work once frame `n`'s scan has begun.
struct StopAtFrame(u32, std::cell::Cell<bool>);

impl Report for StopAtFrame {
    fn event(&self, e: Event<'_>) {
        if let Event::Line(l) = &e
            && l.starts_with(&format!("Frame {} ", self.0))
        {
            self.1.set(true);
        }
    }

    fn cancelled(&self) -> bool {
        self.1.get()
    }
}

#[test]
fn a_cancelled_batch_keeps_its_scans() {
    use plenka_drivers::transport::mock::Step;
    let d = tmp_dir("cancelled");
    let prefix = d.join("roll").display().to_string();
    let a = scan_frames_args(&["--film", "color", "-r", "100", "-o", &prefix, "--convert"]);
    // Frame 2 is cancelled after its first block: the scanner is sent
    // CAN, which it acknowledges.
    let mut script = batch_script(&a);
    let started = script.iter().rposition(|s| matches!(s, Step::Write(w) if w == b"\x1cG")).unwrap();
    script.truncate(started + 3);
    script.extend([Step::Write(vec![0x18]), Step::Read(vec![0x06])]);
    let mut s = Esci::new(MockTransport::new(script));
    let r = StopAtFrame(2, Default::default());
    let err = scan_frames_with(&mut s, &a, &Layer::default(), None, &Library::default(), &r).unwrap_err();
    assert!(err.downcast_ref::<Cancelled>().is_some(), "{err}");
    assert!(s.into_inner().finished(), "the script is played to its end");
    // Frame 1 is kept, frame 2 not written, nothing converted.
    assert_eq!(scanned_frames(&prefix).iter().map(|f| f.0).collect::<Vec<_>>(), [1]);
    let mut left: Vec<_> = std::fs::read_dir(&*d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    left.sort();
    assert_eq!(left, ["roll-01.tiff", "roll-preview-frames.tiff", "roll-preview.tiff"]);
}

/// Two frames of a batch, in `d`.
fn two_frames(d: &Path) -> Vec<(AreaMm, PathBuf)> {
    [20.0, 100.0].iter().zip(1..).map(|(&t, n)| ((28.0, t, 20.0, 15.0), d.join(format!("{n:02}.tiff")))).collect()
}

/// Scan [`two_frames`] on `s`: what was told, the report, the end.
fn batch_steps(s: &mut dyn Scanner, d: &Path, a: &ScanFramesArgs) -> (Vec<String>, Vec<String>, Result<()>) {
    let (rec, mut steps) = (crate::progress::tests::Recorder::default(), Vec::new());
    let end = scan_batch(s, a, &two_frames(d), None, &a.convert_args, &rec, &mut |step| {
        steps.push(match step {
            BatchStep::Begins(i) => format!("begins {i}"),
            BatchStep::Written(i, f) => {
                assert!(f.path.exists() && f.ir.as_ref().is_none_or(|p| p.exists()), "told once written");
                format!("written {i}")
            }
        })
    });
    (steps, rec.lines.take(), end)
}

/// A scanner that gives its first frame at once; the second fails, or
/// goes on until it is stopped.
struct Second {
    fails: bool,
    scans: usize,
}

impl Scanner for Second {
    fn scan_image(&mut self, _: &ScanRequest, progress: plenka_drivers::esci::job::Progress<'_>) -> plenka_drivers::Result<Option<Image>> {
        self.scans += 1;
        if self.scans == 1 {
            return Ok(Some(rgb48(0, 0, 20, 10)));
        }
        if self.fails {
            return Err(plenka_drivers::Error::Invalid("the scanner failed".into()));
        }
        let start = Instant::now();
        while progress(1, 2) {
            assert!(start.elapsed() < Duration::from_secs(60), "never stopped");
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(None)
    }

    fn scan_ice(&mut self, _: &ScanRequest, _: ColorFormat, _: bool, _: plenka_drivers::esci::job::Progress<'_>) -> plenka_drivers::Result<Option<(Image, Image)>> {
        unreachable!()
    }
}

/// A scan without infrared written over one that had it: the old pass goes,
/// not taken for the new scan's; one left alone holds a frame's place.
#[test]
fn an_old_infrared_pass_is_not_the_new_scan_s() {
    let d = tmp_dir("old-ir");
    let out = d.join("01.tiff");
    std::fs::write(ir_path(&out), "old").unwrap();
    assert_eq!(earlier_file(&out), Some(ir_path(&out)));
    let a = scan_frames_args(&["--film", "color", "-r", "100"]);
    let req = frame_request(&a, (10.0, 10.0, 20.0, 20.0));
    let rec = crate::progress::tests::Recorder::default();
    scan(&mut Second { fails: false, scans: 0 }, None, &req, &out, Default::default(), &rec).unwrap();
    assert!(out.exists() && !ir_path(&out).exists());
    assert!(rec.lines.take().iter().any(|l| l.starts_with("Removed ")));
    assert_eq!((earlier_file(&out), earlier_file(&d.join("02.tiff"))), (Some(out), None));
}

/// Each frame told once, in order, its dust under its own name.
#[test]
fn frames_are_written_behind_the_scan() {
    let d = tmp_dir("batch-behind");
    let a = scan_frames_args(&["--film", "color", "--ice", "-r", "100"]);
    let mut script = Vec::new();
    for (area, _) in two_frames(&d) {
        let req = frame_request(&a, area);
        let p = req.to_parameters(&v850_identity()).unwrap();
        let rgb = rgb48(p.x_offset, p.y_offset, p.width, p.height).data;
        script.extend(scan_ice_script(&req, ColorFormat::Gray8, &rgb, &vec![230; (p.width * p.height) as usize], 4096));
    }
    let mut s = Esci::new(MockTransport::new(script));
    let (steps, lines, end) = batch_steps(&mut s, &d, &a);
    end.unwrap();
    assert!(s.into_inner().finished());
    let of = |what: &str| steps.iter().filter(|s| s.starts_with(what)).cloned().collect::<Vec<_>>();
    assert_eq!((of("begins"), of("written")), (vec!["begins 0".into(), "begins 1".into()], vec!["written 0".into(), "written 1".into()]));
    assert_eq!(steps[..2], ["begins 0", "begins 1"], "the second frame does not wait for the first's files");
    let dust: Vec<&String> = lines.iter().filter(|l| l.contains("dust: ")).collect();
    assert!(dust.len() == 2 && dust[0].contains("01.tiff: ") && dust[1].contains("02.tiff: "), "{lines:?}");
    // Timed, with the passes of the driver.
    let records = perf::recent();
    for (kind, stage) in [("scan", "transfer"), ("scan", "ir-host"), ("scan-write", "write-scan"), ("scan-write", "ice-detect")] {
        assert!(records.iter().any(|r| r.kind == kind && r.stage == stage), "{kind} {stage}");
    }
}

/// A frame that cannot be written stops the next one's scan, and is
/// the error told.
#[test]
fn a_frame_not_written_stops_the_batch() {
    let d = tmp_dir("batch-unwritten");
    std::fs::create_dir(d.join("01.tiff")).unwrap();
    let (steps, _, end) = batch_steps(&mut Second { fails: false, scans: 0 }, &d, &scan_frames_args(&["--film", "color"]));
    let e = end.unwrap_err();
    assert!(format!("{e:#}").contains("01.tiff") && e.downcast_ref::<Cancelled>().is_none(), "{e:#}");
    assert_eq!(steps, ["begins 0", "begins 1"]);
    assert!(!d.join("02.tiff").exists());
    // The scanner failing at the same time: both told.
    let (_, lines, end) = batch_steps(&mut Second { fails: true, scans: 0 }, &d, &scan_frames_args(&["--film", "color"]));
    assert!(format!("{:#}", end.unwrap_err()).contains("01.tiff"));
    assert!(lines.iter().any(|l| l.contains("the scanner failed")), "{lines:?}");
}

/// The scanner failing on a frame: the one before is written and told.
#[test]
fn a_scanner_failing_leaves_the_frame_before() {
    let d = tmp_dir("batch-failed");
    let (steps, _, end) = batch_steps(&mut Second { fails: true, scans: 0 }, &d, &scan_frames_args(&["--film", "color"]));
    assert!(end.unwrap_err().to_string().contains("the scanner failed"));
    assert_eq!(steps, ["begins 0", "begins 1", "written 0"]);
    assert_eq!(tiff::read(&d.join("01.tiff")).unwrap().data, rgb48(0, 0, 20, 10).data);
}

#[test]
fn transfers_are_shown_in_mib() {
    let e = Event::Transfer { got: 3 << 20, total: 12 << 20 };
    assert_eq!(e.to_string(), " 25.0%  3.0 / 12.0 MiB");
    assert_eq!(crate::progress::percent(5, 0), 500.0, "an empty total does not divide by zero");
}
