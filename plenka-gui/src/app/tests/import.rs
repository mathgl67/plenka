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
    // 300 dpi is a print's: the format is asked for.
    assert_eq!(h.get_all_by_label_contains("choose the film's format").count(), 2);
    h.state_mut().importing.as_mut().unwrap().choose("135", "");
    h.run_steps(3);
    assert_eq!(h.get_all_by_label("540 x 360 px, 381 dpi, sRGB").count(), 2);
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
