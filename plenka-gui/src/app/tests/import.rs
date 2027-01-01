// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Pictures of other programs imported, from the window.

use super::*;
use plenka_drivers::esci::job::{ColorFormat, Image};
use plenka_roll::settings::{FilmArg, RollFilm};

fn click(h: &mut Harness<'_, App>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

/// A picture of a lab's, 540 x 360, 8 bits, unlike that of another `k`.
fn write(path: &Path, k: u32, deep: bool) {
    let v = |x: u32, y: u32| [(x * 255 / 540) as u8, (y * 255 / 360) as u8, (k * 40) as u8];
    let data: Vec<u8> = (0..360).flat_map(|y| (0..540).flat_map(move |x| v(x, y))).collect();
    let data = if deep { data.iter().flat_map(|&v| [v, v]).collect() } else { data };
    let color = if deep { ColorFormat::Rgb48 } else { ColorFormat::Rgb24 };
    plenka_roll::output::write_tiff(&Image { width: 540, height: 360, color, resolution: 300, data }, path).unwrap();
}

fn looked(h: &mut Harness<'_, App>) {
    wait(h, "the pictures", |a| a.importing.as_ref().is_some_and(|i| !i.looking()));
    h.run_steps(3);
}

fn over(h: &mut Harness<'_, App>) {
    wait(h, "the import", |a| !a.import_busy());
    h.run_steps(3);
}

/// From the start screen: a folder of pictures, listed with what will come of
/// each, into a roll named there, then open; the bad one stays in the window.
#[test]
fn a_lab_s_pictures_become_a_roll() {
    let d = plenka_roll::testutil::tmp_dir("gui-import");
    let from = d.join("lab");
    std::fs::create_dir(&from).unwrap();
    (1..=2).for_each(|k| write(&from.join(format!("IMG_{k}.tif")), k, false));
    std::fs::write(from.join("IMG_3.jpg"), "no picture").unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| App::new(cc, None));
    h.state_mut().rolls_in = Some(d.to_path_buf());
    h.run_steps(2);
    click(&mut h, "Import pictures…");
    assert!(h.get_by_label("Import").accesskit_node().is_disabled());
    let ctx = h.ctx.clone();
    h.state_mut().add_pictures(&ctx, std::slice::from_ref(&from));
    looked(&mut h);
    assert!(h.query_by_label("3 left out").is_some());
    // 300 dpi is a print's: the format is asked for.
    assert_eq!(h.get_all_by_label_contains("choose the film's format").count(), 2);
    h.get(By::new().role(Role::ComboBox).label("Film format")).click();
    h.run_steps(3);
    click(&mut h, "135");
    assert_eq!(h.get_all_by_label("540 x 360 px, 381 dpi, sRGB").count(), 2);
    assert!(h.query_by_label("1 left out").is_some());
    assert!(h.get_by_label("Import 2 pictures").accesskit_node().is_disabled(), "no name yet");
    h.state_mut().importing.as_mut().unwrap().choose("135", "2026-030");
    h.run_steps(3);
    click(&mut h, "Import 2 pictures");
    over(&mut h);
    let a = h.state();
    assert_eq!((a.dir.clone(), a.frames.len(), a.screen), (Some(d.join("2026-030")), 2, Screen::Roll));
    assert!(a.importing.is_none() && a.errors.is_empty() && a.resolved.as_ref().unwrap().roll.film == RollFilm::Slide);
    assert!(from.join("IMG_1.tif").exists());
    settle(&mut h);
}

/// Into the roll open: what was being changed is kept, the new frames follow the
/// last; the same ones again are not. Positives do not go with negatives.
#[test]
fn into_the_roll_open() {
    let d = plenka_roll::testutil::tmp_dir("gui-import-here");
    let (one, two) = (d.join("a.tif"), d.join("b.tif"));
    write(&one, 1, false);
    write(&two, 2, true);
    let roll = d.join("roll");
    let mut h = harness(roll.clone(), false);
    let ctx = h.ctx.clone();
    let ask = |h: &mut Harness<'_, App>, p: &Path| {
        h.state_mut().ask_import(&ctx, vec![p.to_path_buf()]);
        looked(h);
        h.state_mut().importing.as_mut().unwrap().choose("135", "");
        h.run_steps(3);
    };
    ask(&mut h, &one);
    click(&mut h, "Import 1 picture");
    over(&mut h);
    settle(&mut h);
    h.state_mut().settings.roll.insert("contrast".into(), toml::Value::Float(0.2));
    ask(&mut h, &two);
    // 16 bits without a profile: asked.
    h.get_by_label_contains("Nothing says how");
    click(&mut h, "Finished pictures");
    h.get_by_label("540 x 360 px, 381 dpi, sRGB");
    click(&mut h, "Color negatives");
    h.get_by_label_contains("This roll is one of positives");
    assert!(h.get_by_label("Import 1 picture").accesskit_node().is_disabled());
    click(&mut h, "Positives");
    click(&mut h, "Import 1 picture");
    over(&mut h);
    settle(&mut h);
    let a = h.state();
    assert_eq!(a.frames.iter().map(|f| f.number).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(a.settings.roll["contrast"].as_float(), Some(0.2));
    ask(&mut h, &one);
    click(&mut h, "Import 1 picture");
    over(&mut h);
    assert!(h.state().frames.len() == 2 && h.state().toast.as_ref().unwrap().0.contains("in the roll already: 1 picture"));
    // Taken off the list; Escape closes the window.
    ask(&mut h, &one);
    click(&mut h, "Take a.tif off the list");
    assert!(h.get_by_label("Import").accesskit_node().is_disabled());
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.state().importing.is_none());
}

/// Into a roll of negatives: raw values said so, a profile named, positives refused.
#[test]
fn into_a_roll_of_negatives() {
    let d = synthetic_roll("gui-import-negatives", 1);
    let (raw, own) = (d.join("raw.tif"), d.join("own.tif"));
    write(&raw, 1, true);
    let img = Image { width: 540, height: 360, color: ColorFormat::Rgb24, resolution: 300, data: [200, 120, 60].repeat(540 * 360) };
    let icc = plenka_roll::icc::rgb(plenka_filmscan::color::Space::AdobeRgb);
    plenka_roll::tiff::write_with_extras(std::fs::File::create(&own).unwrap(), &img, Some(&icc), None, plenka_roll::tiff::Compression::Lossless).unwrap();
    let mut h = harness(d.to_path_buf(), false);
    settle(&mut h);
    let ctx = h.ctx.clone();
    h.state_mut().ask_import(&ctx, vec![raw, own]);
    looked(&mut h);
    h.state_mut().importing.as_mut().unwrap().choose("135", "");
    h.run_steps(3);
    click(&mut h, "Raw scans");
    click(&mut h, "Color negatives");
    h.get_by_label("540 x 360 px, 381 dpi, linear");
    assert_eq!(h.get_all_by_label_contains("Adobe").count(), 1);
    assert_eq!(h.query_all_by_label_contains("are lost").count(), 0);
    click(&mut h, "Positives");
    h.get_by_label_contains("are lost");
    // A new roll is proposed for them; this one, asked for, is refused.
    assert_eq!(h.query_all_by_label_contains("This roll is one of negatives").count(), 0);
    h.state_mut().importing.as_mut().unwrap().choose_here();
    h.run_steps(3);
    h.get_by_label_contains("This roll is one of negatives");
    assert!(h.get_by_label("Import 2 pictures").accesskit_node().is_disabled());
}

/// A mostly orange lot is proposed as negatives, unless told otherwise; what is
/// sent for a window closed is dropped, and an import under way holds the window
/// and the quit question.
#[test]
fn proposed_stopped_and_dropped() {
    let d = plenka_roll::testutil::tmp_dir("gui-import-orange");
    let p = d.join("neg.tif");
    let data = (0..540 * 360u32).flat_map(|i| { let k = 255 - (i % 540 / 4) as u8; [k, k / 10 * 7, k / 10 * 5] }).collect();
    plenka_roll::output::write_tiff(&Image { width: 540, height: 360, color: ColorFormat::Rgb24, resolution: 300, data }, &p).unwrap();
    let mut h = harness(d.join("roll"), false);
    let ctx = h.ctx.clone();
    h.state_mut().ask_import(&ctx, vec![p.clone()]);
    looked(&mut h);
    assert_eq!(h.state().importing.as_ref().unwrap().film(), FilmArg::Color);
    click(&mut h, "Positives");
    let round = h.state().imports;
    h.state_mut().import_told(&ctx, Msg::Picture { round, path: p, result: Err("x: truncated".into()) });
    assert_eq!(h.state().importing.as_ref().unwrap().film(), FilmArg::Slide);
    h.state_mut().import_told(&ctx, Msg::ImportAt { round, index: 0, count: 2 });
    h.run_steps(3);
    h.get_by_label("importing: 1 of 2");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().import_busy() && h.state().files_busy());
    click(&mut h, "Stop");
    h.get_by_label("stopping…");
    h.state_mut().import_told(&ctx, Msg::Imported { round: round - 1, result: Err("old".into()) });
    assert!(h.state().import_busy());
    h.state_mut().import_told(&ctx, Msg::Imported { round, result: Err("a disk: No space left on device (os error 28)".into()) });
    h.run_steps(3);
    h.get_by_label_contains("the disk is full");
    // Some could not be: they stay, and why.
    let failed = vec![(d.join("neg.tif"), "the file changed meanwhile".to_string())];
    h.state_mut().import_told(&ctx, Msg::Imported { round, result: Ok(Box::new(plenka_roll::import::Imported { failed, stopped: true, ..Default::default() })) });
    h.run_steps(3);
    h.get_by_label("Not imported: 1 picture");
    h.get_by_label("the file changed meanwhile");
    click(&mut h, "Cancel");
    assert!(h.state().importing.is_none());
}

/// A camera in the scanner's place: its folder watched, each picture that arrives joins
/// the roll with the settings it needs; one that is no picture is told, and stops nothing.
#[test]
fn a_camera_s_pictures_join_the_roll_as_they_arrive() {
    let d = plenka_roll::testutil::tmp_dir("gui-watch");
    let (card, roll) = (d.join("card"), d.join("2026-040"));
    std::fs::create_dir(&card).unwrap();
    write(&card.join("0.tif"), 9, false);
    let mut h = harness(roll.clone(), false);
    h.state_mut().screen = Screen::Scan;
    h.run_steps(3);
    click(&mut h, "Camera");
    click(&mut h, "By its folder");
    // Asked in their order: the format, then the folder.
    let off = |h: &Harness<'_, App>| h.get_by_label("Watch the folder").accesskit_node().is_disabled();
    assert!(off(&h));
    h.get_by_label_contains("Choose the film's format");
    let scan = &mut h.state_mut().scan;
    (scan.frame_size, scan.film) = ("135".into(), crate::scan::Film::Slide);
    h.run_steps(3);
    h.get_by_label_contains("Choose the folder the camera's");
    std::fs::create_dir(&roll).unwrap();
    h.state_mut().scan.camera.folder = Some(roll.clone());
    h.run_steps(3);
    h.get_by_label_contains("This is the roll's own folder");
    h.state_mut().scan.camera.folder = Some(card.clone());
    h.run_steps(3);
    h.get_by_label("Also the picture there already");
    assert!(!off(&h));
    click(&mut h, "Watch the folder");
    assert!(h.state().scan.watching() && h.state().files_busy());
    // What is there when it begins is left: the next picture comes after.
    wait(&mut h, "the watching", |a| a.log.iter().any(|l| l.starts_with("watching ")));
    // The one there already is left; the next opens the sheet.
    write(&card.join("1.tif"), 1, false);
    wait(&mut h, "the first picture", |a| a.frames.len() == 1);
    h.run_steps(3);
    let a = h.state();
    assert!(a.screen == Screen::Roll && a.scan.badge().as_deref() == Some("1") && a.errors.is_empty());
    assert!(a.resolved.as_ref().unwrap().roll.film == RollFilm::Slide);
    // What is set meanwhile is kept, and the next frame shown as it is.
    h.state_mut().settings.roll.insert("exposure".into(), toml::Value::Float(0.5));
    std::fs::write(card.join("2.tif"), "no picture").unwrap();
    write(&card.join("3.tif"), 3, false);
    wait(&mut h, "the next one", |a| a.frames.len() == 2);
    let a = h.state();
    assert_eq!(a.settings.roll["exposure"].as_float(), Some(0.5));
    assert_eq!(a.settings.frames[&2]["exposure"].as_integer(), Some(0));
    wait(&mut h, "the bad one", |a| matches!(&a.scan.status, Some(Err(e)) if e.starts_with("2.tif")));
    // Nothing holds the window between two pictures; another roll ends it.
    assert!(!h.state().scan.taking());
    let (ctx, other) = (h.ctx.clone(), d.join("other"));
    h.state_mut().open_folder(&ctx, &other);
    wait(&mut h, "the end", |a| !a.scan.watching());
    assert_eq!(h.state().scan.status.clone().unwrap().unwrap(), "2 pictures added to the roll");
}

/// A camera for the tests: `file` for each picture, a color negative in its live view.
pub(super) fn film_camera(file: &Path) -> crate::work::Connect {
    use plenka_drivers::ptp::simulator::Camera;
    // A window with a sun in it, on its orange base, as the camera shows it.
    let (w, h) = (640u16, 424u16);
    let v = |x: i32, y: i32| {
        let sun = (x - 420).pow(2) + (y - 130).pow(2) < 2500;
        let edge = !(20..620).contains(&x) || !(20..404).contains(&y);
        let t = if edge { 1.0 } else if sun { 0.12 } else { 0.25 + 0.5 * f64::from(y) / 424.0 };
        [230.0, 150.0, 95.0].map(|b: f64| (b * t) as u8)
    };
    let rgb: Vec<u8> = (0..i32::from(h)).flat_map(|y| (0..i32::from(w)).flat_map(move |x| v(x, y))).collect();
    let mut view = Vec::new();
    jpeg_encoder::Encoder::new(&mut view, 95).encode(&rgb, w, h, jpeg_encoder::ColorType::Rgb).unwrap();
    let file = std::fs::read(file).unwrap();
    std::sync::Arc::new(move || Ok(Box::new(Camera::with(|c| (c.view, c.files) = (view.clone(), vec![("TIF", file.clone())])))))
}

/// Wait for `text` to be on the screen.
fn until(h: &mut Harness<'_, App>, text: &str) {
    for _ in 0..400 {
        if h.query_by_label_contains(text).is_some() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        h.step();
    }
    panic!("no {text}");
}

/// The Scan screen of a new roll in `d`, driving [`film_camera`].
fn driving(d: &Path) -> Harness<'static, App> {
    write(&d.join("p.tif"), 1, false);
    let mut h = harness(d.join("roll"), false);
    h.state_mut().screen = Screen::Scan;
    let scan = &mut h.state_mut().scan;
    scan.camera.connect = film_camera(&d.join("p.tif"));
    (scan.camera.chosen, scan.frame_size) = (true, "135".into());
    h.run_steps(3);
    click(&mut h, "Connect the camera");
    until(&mut h, "Not measured yet");
    h
}

/// A dial's value chosen in its list; the roll left meanwhile gets the picture under way, with
/// the settings it needs.
#[test]
fn a_dial_chosen_and_another_roll_opened() {
    let d = plenka_roll::testutil::tmp_dir("gui-dials");
    let mut h = driving(&d);
    let first = h.state().dir.clone().unwrap();
    h.get_by_label("Aperture").click();
    h.run_steps(3);
    h.get_by_label("f/8").click();
    h.run_steps(3);
    wait(&mut h, "f/8", |a| a.scan.dial(plenka_drivers::ptp::Dial::Aperture) == Some(800));
    click(&mut h, "Take frame 1");
    // Taken, on its way to the roll or there: one not taken yet would be given up.
    wait(&mut h, "the picture", |a| !a.scan.shooting());
    let other = d.join("other");
    std::fs::create_dir_all(&other).unwrap();
    let ctx = h.ctx.clone();
    h.state_mut().open_folder(&ctx, &other);
    wait(&mut h, "the end", |a| !a.scan.watching());
    assert_eq!(plenka_roll::files::roll_scans(&first).len(), 1);
    assert!(h.state().frames.is_empty() && h.state().errors.is_empty());
    let text = std::fs::read_to_string(first.join("plenka.toml")).unwrap();
    assert!(text.contains("frame-size"), "{text}");
}

/// A dial's buttons: by thirds, by stops, more light being a smaller f-number; pressed quickly,
/// each press counts; at the end of the list, no more.
#[test]
fn a_dial_goes_by_steps() {
    use plenka_drivers::ptp::Dial;
    let d = plenka_roll::testutil::tmp_dir("gui-steps");
    let mut h = driving(&d);
    let is_off = |h: &Harness<'_, App>, name: &str| h.get_by_label(name).accesskit_node().is_disabled();
    assert!(is_off(&h, "Aperture, more light"), "the lens is wide open");
    // Two presses, the camera not having told the first.
    for _ in 0..2 {
        h.get_by_label("Aperture, less light").click();
        h.step();
    }
    wait(&mut h, "f/5.6", |a| a.scan.dial(Dial::Aperture) == Some(560));
    click(&mut h, "1 stop");
    h.get_by_label("ISO, more light").click();
    wait(&mut h, "ISO 200", |a| a.scan.dial(Dial::Iso) == Some(200));
    h.get_by_label("Shutter, more light").click();
    wait(&mut h, "0.4 s", |a| a.scan.dial(Dial::Shutter) == Some(10 << 16 | 25));
    // Gone from the camera's own: told.
    assert!(!is_off(&h, "Aperture, more light"));
    click(&mut h, "Disconnect");
    wait(&mut h, "the end", |a| !a.scan.watching());
}

/// The window closed while a camera is driven: it gets its settings back, nothing asked.
#[test]
fn closed_the_camera_is_let_go() {
    let d = plenka_roll::testutil::tmp_dir("gui-close");
    let mut h = driving(&d);
    h.input_mut().viewports.get_mut(&egui::ViewportId::ROOT).unwrap().events.push(egui::ViewportEvent::Close);
    h.step();
    wait(&mut h, "the end", |a| !a.scan.watching());
    assert!(h.query_by_label_contains("Quit during").is_none());
}

/// A camera driven: connected, seen, set, released; its picture joins the roll while the
/// live view stays in front, then it is let go.
#[test]
fn a_camera_driven_takes_the_roll_s_pictures() {
    let d = plenka_roll::testutil::tmp_dir("gui-tether");
    let roll = d.join("2026-041");
    write(&d.join("p.tif"), 1, false);
    let mut h = harness(roll.clone(), false);
    h.state_mut().screen = Screen::Scan;
    h.state_mut().scan.camera.connect = film_camera(&d.join("p.tif"));
    h.run_steps(3);
    click(&mut h, "Camera");
    assert!(h.get_by_label("Connect the camera").accesskit_node().is_disabled(), "no format");
    let scan = &mut h.state_mut().scan;
    (scan.frame_size, scan.film) = ("135".into(), crate::scan::Film::Slide);
    h.run_steps(3);
    click(&mut h, "Connect the camera");
    assert!(h.state().scan.driving() && h.state().files_busy());
    until(&mut h, "D750, battery 80%");
    until(&mut h, "Mode M, set by plenka (the camera is on A)");
    click(&mut h, "By hand");
    until(&mut h, "sharpness");
    click(&mut h, ">>>");
    click(&mut h, ">>>");
    until(&mut h, "end of its travel");
    // The foot has made room for it.
    h.run_steps(3);
    click(&mut h, "Take frame 1");
    wait(&mut h, "the picture", |a| a.frames.len() == 1);
    until(&mut h, "Frame 1 taken");
    until(&mut h, "Take frame 2");
    // Its positive is under the panel.
    wait(&mut h, "its positive", |a| a.frames[0].texture.is_some() && a.scan.last_taken().is_none());
    let a = h.state();
    assert!(a.screen == Screen::Scan && a.errors.is_empty() && a.scan.driving());
    assert!(a.resolved.as_ref().unwrap().roll.film == RollFilm::Slide);
    // The camera's file is a scan now.
    wait(&mut h, "its file gone", |a| plenka_roll::camera::left_there(&plenka_roll::camera::waiting_room(a.dir.as_ref().unwrap()).unwrap()).is_empty());
    click(&mut h, "1:1");
    until(&mut h, "sharpness");
    click(&mut h, "Disconnect");
    wait(&mut h, "the end", |a| !a.scan.watching());
    assert_eq!(h.state().scan.status.clone().unwrap().unwrap(), "1 picture added to the roll");
    settle(&mut h);
}

/// Levels of a picture taken at 1/40 s, f/3.2, ISO 100, the simulator's settings.
pub(super) fn levels(clear: f32, burnt: bool) -> plenka_roll::camera::Levels {
    let hill = |top: f32| (0..64).map(|k| (1.0 - ((k as f32 / 8.0 - 8.0 - top + 1.5) / 1.5).powi(2)).max(0.0)).collect();
    let exposure = Some(plenka_roll::tiff::Exposure { time: (1, 40), aperture: (32, 10), iso: 100 });
    plenka_roll::camera::Levels { exposure, spread: [hill(clear), hill(clear - 0.6), hill(clear - 1.3)], clear, burnt, light: true }
}

/// The exposure and the focus, in words: what the last picture and the search told.
#[test]
fn a_camera_driven_says_if_it_is_well_exposed_and_sharp() {
    use plenka_roll::camera::{Found, Told};
    let d = plenka_roll::testutil::tmp_dir("gui-verdicts");
    let mut h = driving(&d);
    until(&mut h, "Focus: Not checked");
    // What it says, for each of what the camera tells.
    for (told, says) in [
        (Told::Levels { levels: levels(-0.6, false), test: true }, "Well exposed"),
        (Told::Levels { levels: levels(-2.6, false), test: true }, "Underexposed by 2.0 EV"),
        (Told::Levels { levels: levels(-0.1, false), test: true }, "Overexposed by 0.5 EV"),
        (Told::Levels { levels: levels(0.0, true), test: true }, "the film's clearest parts are lost"),
        (Told::Searching, "do not touch the stand"),
        (Told::Searched(Found::Nothing), "Nothing to focus on"),
        (Told::Searched(Found::Lost), "the search failed"),
        (Told::Searched(Found::Sharp), "Focus: Sharp"),
    ] {
        h.state_mut().scan.camera_told(told);
        until(&mut h, says);
    }
    // The lens moved: not known any more. A slower speed proposed is set.
    assert!(h.query_by_label("Focus").is_none(), "folded, once sharp");
    h.get_by_label_contains("Focus: ").click();
    h.run_steps(3);
    click(&mut h, "By hand");
    until(&mut h, "sharpness");
    click(&mut h, ">");
    until(&mut h, "Focus: Not checked");
    h.state_mut().scan.camera_told(Told::Levels { levels: levels(-4.6, false), test: true });
    until(&mut h, "Underexposed by 4.0 EV");
    h.get_by_label_contains("Set the shutter to").click();
    until(&mut h, "Well exposed");
    // By a dial, never folded: its buttons stay under the pointer.
    assert!(h.query_by_label("Shutter, more light").is_some());
    // A test that cannot be measured is told, and joins nothing.
    click(&mut h, "Test without changing anything");
    until(&mut h, "cannot be measured");
    assert!(h.state().frames.is_empty());
    click(&mut h, "Disconnect");
    wait(&mut h, "the end", |a| !a.scan.watching());
}

/// What would spoil a roll in silence is told: the camera's own mode, its automatic ISO.
#[test]
fn a_camera_that_exposes_by_itself_is_told() {
    use plenka_drivers::ptp::{Abilities, Steps};
    use plenka_roll::camera::{Found, State, Told};
    let d = plenka_roll::testutil::tmp_dir("gui-own-exposure");
    let mut h = driving(&d);
    until(&mut h, "Mode M, set by plenka (the camera is on A)");
    // Its next state comes after two seconds.
    let can = Abilities { live_view: true, magnifier: true, focus: Some(Steps::SMALL) };
    let state = |mode: &str, was: &str, auto_iso| Told::State(State { model: "D750".into(), mode: mode.into(), was: was.into(), auto_iso, can, ..State::default() });
    h.state_mut().scan.camera_told(state("A", "A", true));
    h.step();
    h.get_by_label_contains("The camera is on A, no longer on M");
    h.get_by_label_contains("Its automatic ISO is on");
    h.state_mut().scan.camera_told(state("M", "M", false));
    h.step();
    h.get_by_label("Mode M");
    assert!(h.query_by_label_contains("automatic ISO").is_none());
    // The focus searched from its button, then given up.
    h.get_by_label("Focus").click();
    h.step();
    until(&mut h, "focusing: do not touch the stand");
    click(&mut h, "Stop");
    until(&mut h, "Focus: Not checked");
    // Burnt, then a faster speed: only another picture can tell.
    h.state_mut().scan.camera_told(Told::Searched(Found::Sharp));
    h.state_mut().scan.camera_told(Told::Levels { levels: levels(0.0, true), test: false });
    until(&mut h, "the film's clearest parts are lost");
    until(&mut h, "Shutter, less light");
    h.get_by_label("Shutter, less light").click();
    until(&mut h, "It was overexposed: test the new settings");
    click(&mut h, "Disconnect");
    wait(&mut h, "the end", |a| !a.scan.watching());
}

/// What a camera does not have is not offered.
#[test]
fn a_camera_offers_what_it_has() {
    use plenka_drivers::ptp::Abilities;
    use plenka_roll::camera::{State, Told};
    let d = plenka_roll::testutil::tmp_dir("gui-abilities");
    let mut h = driving(&d);
    h.get_by_label("Check the parallelism");
    h.get_by_label("1:1");
    let mut told = |can| {
        h.state_mut().scan.camera_told(Told::State(State { model: "X".into(), can, ..State::default() }));
        h.step();
        ["Check the parallelism", "1:1", "As a positive", "Test without changing anything", "Focus: By the lens' ring"].map(|l| h.query_by_label(l).is_some())
    };
    assert_eq!(told(Abilities { live_view: true, ..Abilities::default() }), [false, false, true, true, true]);
    assert_eq!(told(Abilities::default()), [false, false, false, true, false]);
    h.get_by_label_contains("This camera shows no live view here");
    click(&mut h, "Disconnect");
    wait(&mut h, "the end", |a| !a.scan.watching());
}

/// The film's sides compared, once it is sharp: which is further is told, and read again until
/// the focus is searched.
#[test]
fn the_parallelism_is_checked() {
    use plenka_roll::camera::{Compared, Found, Tilt, Told};
    let d = plenka_roll::testutil::tmp_dir("gui-parallel");
    let mut h = driving(&d);
    assert!(h.get_by_label("Check the parallelism").accesskit_node().is_disabled(), "not focused");
    let sides = |across, down| Told::Compared(Compared::Sides(Tilt { across, down }));
    for (told, says) in [
        (sides(Some(3.21), Some(0.2)), ["The right is further from the camera than the left: 3.2 times", "Top and bottom: parallel"]),
        (sides(Some(-1.5), None), ["The left is further from the camera than the right: 1.5 times", "Top and bottom: too little detail"]),
        (sides(None, Some(2.0)), ["Left and right: too little detail", "The bottom is further from the camera than the top"]),
        (sides(Some(0.0), Some(-2.0)), ["Left and right: parallel", "The top is further from the camera than the bottom"]),
    ] {
        h.state_mut().scan.camera_told(told);
        h.state_mut().scan.camera_told(Told::Searched(Found::Sharp));
        until(&mut h, "Focus: Film not parallel");
        for s in says {
            until(&mut h, s);
        }
    }
    h.state_mut().scan.camera_told(sides(Some(0.3), Some(-0.9)));
    until(&mut h, "Focus: Sharp");
    h.state_mut().scan.camera_told(Told::Compared(Compared::Nothing));
    until(&mut h, "Too little detail on the sides");
    // Asked of the simulator, then given up.
    click(&mut h, "Check the parallelism");
    until(&mut h, "comparing the sides");
    click(&mut h, "Stop");
    until(&mut h, "Focus: Not checked");
    assert!(h.query_by_label_contains("Too little detail").is_none());
    click(&mut h, "Disconnect");
    wait(&mut h, "the end", |a| !a.scan.watching());
}

/// The exposure set by itself: the dials wait meanwhile; how it ended is told, and folds the part
/// when all is well.
#[test]
fn the_exposure_is_set_by_a_button() {
    use plenka_roll::camera::{Exposed, Told};
    let d = plenka_roll::testutil::tmp_dir("gui-expose");
    let mut h = driving(&d);
    // Its pictures are none: given up, the panel is free again.
    h.get_by_label("Set the exposure").click();
    h.step();
    until(&mut h, "setting the exposure: picture 1");
    assert!(h.get_by_label("Shutter, less light").accesskit_node().is_disabled());
    assert!(h.query_by_label("Test without changing anything").is_none());
    until(&mut h, "cannot be measured");
    until(&mut h, "Test without changing anything");
    assert!(h.state().frames.is_empty());
    h.state_mut().scan.camera_told(Told::Exposed(Exposed::Dark(2.0)));
    until(&mut h, "Too dark by 2.0 EV");
    h.get_by_label("ISO, more light").click();
    h.run_steps(3);
    assert!(h.query_by_label_contains("Too dark").is_none(), "what it asked for is being done");
    h.state_mut().scan.camera_told(Told::Exposed(Exposed::Bright));
    until(&mut h, "Still too bright");
    h.state_mut().scan.camera_told(Told::Levels { levels: levels(0.5, true), test: false });
    h.run_steps(3);
    assert!(h.query_by_label_contains("Still too bright").is_none(), "a picture since says how it is");
    h.state_mut().scan.camera_told(Told::Levels { levels: levels(-0.6, false), test: true });
    h.state_mut().scan.camera_told(Told::Exposed(Exposed::Right));
    h.run_steps(3);
    assert!(h.query_by_label("Set the exposure").is_none(), "folded");
    click(&mut h, "Disconnect");
    wait(&mut h, "the end", |a| !a.scan.watching());
}

/// No camera, or one another program has: told, and nothing is left under way.
#[test]
fn a_camera_not_there_is_told() {
    let d = plenka_roll::testutil::tmp_dir("gui-no-camera");
    let mut h = harness(d.join("roll"), false);
    h.state_mut().screen = Screen::Scan;
    let scan = &mut h.state_mut().scan;
    (scan.camera.chosen, scan.frame_size) = (true, "135".into());
    h.run_steps(3);
    click(&mut h, "Connect the camera");
    wait(&mut h, "the end", |a| !a.scan.watching());
    assert!(!h.state().scan.driving());
    assert!(matches!(&h.state().scan.status, Some(Err(e)) if e.contains("no camera in the tests")));
}

/// A camera's picture for a roll left meanwhile: its settings go in that roll's file, the one open
/// is not touched; a file that does not read is told, and left as it is.
#[test]
fn a_picture_for_the_roll_left() {
    let d = plenka_roll::testutil::tmp_dir("gui-left");
    let (left, open) = (d.join("left"), crate::testroll::synthetic_roll("gui-left-open", 1));
    std::fs::create_dir(&left).unwrap();
    write(&left.join("01.tiff"), 1, false);
    let mut h = harness(open.clone(), false);
    settle(&mut h);
    // What was asked while that roll was open.
    let scan = &mut h.state_mut().scan;
    scan.set_folder(Some(&left));
    (scan.camera.folder, scan.film, scan.frame_size) = (Some(d.to_path_buf()), crate::scan::Film::Slide, "135".into());
    let a = scan.import_args().unwrap();
    scan.set_folder(Some(&open));
    let taken = || Scanned { path: left.join("01.tiff"), first: true, dir: left.clone(), black: None, frame_size: None, slide: false, batch: None, imported: Some(Box::new(a.clone())), warning: None };
    let (ctx, before) = (h.ctx.clone(), h.state().settings.to_toml());
    h.state_mut().scanned(&ctx, taken());
    let file = left.join(FILE_NAME);
    assert_eq!(SettingsFile::load(&file).unwrap().roll.get("film").and_then(|v| v.as_str()), Some("slide"));
    assert!(h.state().settings.to_toml() == before && h.state().frames.len() == 1 && h.state().errors.is_empty());
    std::fs::write(&file, "film = = 3").unwrap();
    h.state_mut().scanned(&ctx, taken());
    assert!(h.state().errors.iter().any(|e| e.contains(FILE_NAME)), "{:?}", h.state().errors);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "film = = 3");
}

/// Positives and negatives do not share a roll: the watching is refused before it begins.
#[test]
fn another_kind_of_film_is_not_watched() {
    let d = crate::testroll::synthetic_roll("gui-kinds", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let ctx = h.ctx.clone();
    h.state_mut().scan.film = crate::scan::Film::Slide;
    h.state_mut().start_watch(&ctx);
    assert!(matches!(&h.state().scan.status, Some(Err(e)) if e.contains("one of negatives")));
    h.state_mut().set(None, "film", Some(toml::Value::String("slide".into())));
    h.state_mut().resolve();
    h.state_mut().scan.film = crate::scan::Film::Color;
    h.state_mut().start_watch(&ctx);
    assert!(matches!(&h.state().scan.status, Some(Err(e)) if e.contains("one of positives")));
    assert!(!h.state().scan.watching());
}
