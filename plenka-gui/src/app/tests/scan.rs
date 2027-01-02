// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Scan screen, on a scripted scanner.

use super::*;

#[test]
fn without_a_roll_a_new_one_is_scanned() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| App::new(cc, None));
    assert_eq!((h.state().screen, h.state().dir.is_none()), (Screen::Scan, true));
    // Nowhere to scan to until a roll is open: the steps after it are
    // folded, Preview's key says why.
    h.run_steps(2);
    assert!(h.query_by_role_and_label(Role::Button, "Preview").is_none() && h.query_by_label("Resolution").is_none());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::P);
    h.run_steps(2);
    assert!(!h.state().scan.busy());
    // The panel stays as wide as with a roll.
    h.run_steps(20);
    assert!(h.get_all(By::new().role(Role::Label).label("Scan")).next().unwrap().rect().left() < 1400.0 - 300.0);
    h.get_by_label("Create or open a roll first: its folder receives the scans.");
    // Both screens offer a new one or to open one, without an error.
    h.get_by_label("Open a folder of scans…");
    go(&mut h, Step::Sheet);
    h.get_by_label("Open a folder of scans…");
    h.get_by_label("New roll…");
    assert!(h.query_by_label("no roll").is_none());
    // A new folder's name typed: a new roll, to scan.
    let tmp = plenka_roll::testutil::tmp_dir("gui-new-roll");
    h.state_mut().path_input = tmp.join("2026-020").display().to_string();
    h.run_steps(2);
    h.get_by_label("2026-020").click();
    h.run_steps(2);
    h.get_by_label("New roll").click();
    h.run_steps(2);
    assert!(h.state().screen == Screen::Scan && h.state().dir == Some(tmp.join("2026-020")) && h.state().errors.is_empty());
    assert!(!h.get(By::new().role(Role::Button).label("Preview")).accesskit_node().is_disabled());
    // B&W: no infrared, not ticked; the choice comes back with color.
    h.state_mut().scan.ice = true;
    h.state_mut().scan.film = crate::scan::Film::Bw;
    h.run_steps(2);
    assert!(!h.state().scan.args("x").unwrap().ice && h.state().scan.ice);
}

/// In the smallest window, the Scan button is in sight whatever is over it, and why a scan
/// failed with it.
#[test]
fn the_scan_button_stays_in_sight() {
    let tmp = plenka_roll::testutil::tmp_dir("gui-scan-foot");
    let mut h = Harness::builder().with_size(egui::vec2(960.0, 600.0)).build_eframe(|cc| App::new(cc, None));
    // No roll yet: nothing to scan into.
    h.run_steps(2);
    assert!(h.query_by_role_and_label(Role::Button, "Scan the frames").is_none());
    h.state_mut().scan.set_folder(Some(&tmp));
    h.state_mut().dir = Some(tmp.to_path_buf());
    h.state_mut().scan.status = Some(Err("the lamp is off".into()));
    h.run_steps(4);
    let seen = |h: &Harness<'_, App>, r: egui::Rect| h.ctx.content_rect().contains_rect(r);
    let scan = h.get(By::new().role(Role::Button).label("Scan the frames")).rect();
    let why = h.get_by_label_contains("the lamp is off").rect();
    assert!(seen(&h, scan) && seen(&h, why) && why.top() >= scan.bottom(), "{scan} {why}");
}

/// The start screen's **New roll…**: a name, the folder it goes in, kept for
/// the next one; Escape gives up.
#[test]
fn a_new_roll_by_its_name() {
    let tmp = plenka_roll::testutil::tmp_dir("gui-new-name");
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| App::new(cc, None));
    h.state_mut().rolls_in = Some(tmp.to_path_buf());
    h.run_steps(2);
    h.get_by_label("New roll…").click();
    h.run_steps(3);
    // The name has the keyboard; nothing to create without one.
    assert!(h.ctx.text_edit_focused());
    assert!(h.get_by_label("Create").accesskit_node().is_disabled());
    let name = |h: &mut Harness<'_, App>, t: &str| {
        h.get(By::new().role(Role::TextInput).label("Name")).type_text(t);
        h.run_steps(2);
    };
    name(&mut h, "a/");
    h.get_by_label_contains("A folder's name cannot");
    assert!(h.get_by_label("Create").accesskit_node().is_disabled());
    h.state_mut().new_roll.as_mut().unwrap().name.clear();
    name(&mut h, "2026-021");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let s = h.state();
    assert_eq!((s.dir.clone(), s.screen, s.rolls_in.clone()), (Some(tmp.join("2026-021")), Screen::Scan, Some(tmp.to_path_buf())));
    assert!(s.new_roll.is_none() && s.errors.is_empty());
    // From the roll's menu, given up by the keyboard.
    h.get(By::new().role(Role::Button).label("2026-021")).click();
    h.run_steps(2);
    h.get_by_label("New roll…").click();
    h.run_steps(3);
    assert!(h.state().new_roll.is_some());
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.state().new_roll.is_none());
    assert_eq!(h.state().dir, Some(tmp.join("2026-021")));
}

/// A file or folder dropped on the window.
#[derive(Debug)]
struct Dropped(PathBuf);
impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("not read".into())
    }
}

/// A folder dropped on the window is opened, as one of its scans is; not
/// another file.
#[test]
fn a_folder_dropped_is_opened() {
    let d = synthetic_roll("dropped", 2);
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| App::new(cc, None));
    let drop = |h: &mut Harness<'_, App>, p: PathBuf| {
        h.input_mut().dropped_files.push(Arc::new(Dropped(p)));
        h.run_steps(2);
    };
    h.run_steps(2);
    drop(&mut h, d.join("plenka.toml"));
    assert!(h.state().dir.is_none() && h.state().errors.last().unwrap().ends_with("not a folder"));
    drop(&mut h, d.to_path_buf());
    assert_eq!((h.state().dir.as_deref(), h.state().screen), (Some(&*d as &Path), Screen::Roll));
    let other = synthetic_roll("dropped-other", 1);
    drop(&mut h, plenka_roll::files::roll_scans(&other)[0].1.clone());
    assert_eq!(h.state().dir.as_deref(), Some(&*other as &Path));
    settle(&mut h);
}

/// Pictures that are no roll's, dropped, are to be imported; more dropped on that
/// window join them.
#[test]
fn pictures_dropped_are_imported() {
    let d = plenka_roll::testutil::tmp_dir("gui-drop-pictures");
    for name in ["a.jpg", "b.JPG", "c.tif"] {
        std::fs::write(d.join(name), name).unwrap();
    }
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| App::new(cc, None));
    h.run_steps(2);
    for (name, rows) in [("a.jpg", 1), ("a.jpg", 1), ("b.JPG", 2)] {
        h.input_mut().dropped_files.push(Arc::new(Dropped(d.join(name))));
        h.run_steps(2);
        assert_eq!(h.state().importing.as_ref().unwrap().len(), rows);
    }
    // The folder of all, on the window closed; the new roll's name had the keyboard.
    for _ in 0..2 {
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
    }
    assert!(h.state().importing.is_none());
    h.input_mut().dropped_files.push(Arc::new(Dropped(d.to_path_buf())));
    h.run_steps(2);
    assert!(h.state().importing.as_ref().unwrap().len() == 3 && h.state().dir.is_none());
}

#[test]
fn a_roll_scanned_from_the_interface() {
    use plenka_roll::files::roll_prefix;
    let tmp = plenka_roll::testutil::tmp_dir("gui-scan");
    // A new roll: its folder opened before it exists, created by the scan.
    let d = tmp.join("roll");
    let mut h = harness(d.clone(), false);
    go(&mut h, Step::Scan);
    h.run_steps(2);
    assert_eq!(h.state().screen, Screen::Scan);
    h.get_by_label_contains("The folder is created.");
    {
        let s = &mut h.state_mut().scan;
        (s.resolution, s.ice) = (100, false);
        s.preview_resolution = 200;
    }
    h.run_steps(2);
    // The second frame's top moved down 1 mm by hand.
    let prefix = roll_prefix(&format!("{}/", d.display())).unwrap();
    let areas = scripted_holder(&mut h, &prefix, 1.0);

    h.get(By::new().role(Role::Button).label("Preview")).click();
    wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
    assert_eq!(h.state().scan.areas.len(), 2, "{:?}", h.state().scan.status);
    h.state_mut().scan.areas[1].1 += 1.0;
    h.run_steps(2);
    h.get_by_label("Scan 2 frames").click();
    h.run_steps(1);
    // What it foresees goes by the names of the files it writes.
    let batch = h.state().scan.batch_seen().expect("a batch under way");
    assert_eq!(batch.frames.iter().map(|f| f.0.clone()).collect::<Vec<_>>(), [d.join("01.tiff"), d.join("02.tiff")]);
    assert_eq!(batch.preview, d.join("preview.tiff"));
    // The roll opens on the sheet at the first frame; the second
    // joins it as it is scanned.
    wait(&mut h, "the scan", |a| a.screen == Screen::Roll && a.frames.len() == 2 && !a.scan.busy());
    // The generic names in a new roll.
    assert!(d.join("01.tiff").exists() && d.join("preview-frames.tiff").exists());
    let meta = plenka_roll::tiff::read_meta(&d.join("02.tiff")).unwrap();
    assert!((meta.position_mm.unwrap().1 - areas[1].1).abs() < 1e-6);
    let settings = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
    assert!(settings.roll.get("black").and_then(|v| v.as_str()).is_some_and(|b| b.starts_with("0.0010")), "{:?}", settings.roll);
    settle(&mut h);
    assert!(h.state().frames.iter().all(|f| f.measured.is_some() && f.texture.is_some()));
    // What the preview told counts no longer.
    assert!(h.state().work.foreseen.is_none());
    // It was told, whatever came first: the same batch, taken slowly. Its
    // frames are measured on the preview it wrote, for this roll's settings,
    // by the names the sheet has.
    h.state_mut().scan.pretend_busy(true);
    let ctx = h.ctx.clone();
    h.state_mut().foresee(&ctx, batch);
    // `receive` drops it once the scanner is at rest: it is not.
    wait(&mut h, "the frames foreseen", |a| a.work.foreseen.is_some());
    let a = h.state();
    let seen = a.work.foreseen.as_ref().unwrap();
    assert_eq!(seen.frames.iter().map(|f| &f.0).collect::<Vec<_>>(), a.frames.iter().map(|f| &f.path).collect::<Vec<_>>());
    let roll = &a.resolved.as_ref().unwrap().roll;
    assert_eq!(seen.of, (roll.black, roll.film));
    assert!(seen.of.0.is_some(), "the holder's black level");
    h.state_mut().scan.pretend_busy(false);
    settle(&mut h);
    assert!(h.state().work.foreseen.is_none());
}

/// The frames of the batch not scanned yet count in the analysis, as its
/// preview shows them, until they are scanned or the batch is over.
#[test]
fn the_batch_is_foreseen_on_its_preview() {
    let d = bw_roll("foreseen", 4);
    let aside: Vec<_> = (2..=4).map(|k| (d.join(format!("r-{k:02}.tiff")), d.join(format!("{k}.bin")))).collect();
    let (whole, args) = {
        let mut h = harness(d.clone(), false);
        settle(&mut h);
        let a = h.state();
        (a.work.analysis.clone().unwrap().analysis.clone(), a.resolved.as_ref().unwrap().roll.clone())
    };
    let measured: Vec<_> = aside.iter().map(|(scan, _)| {
        let f = plenka_roll::convert::RollFrame { input: scan.clone(), ir: None, outputs: vec![], mask: None, args: None };
        (scan.clone(), Arc::new(plenka_roll::convert::measure_frame(&f, &args, &plenka_roll::progress::Stderr).unwrap()))
    }).collect();
    for (from, to) in &aside {
        std::fs::rename(from, to).unwrap();
    }
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let alone = h.state().work.analysis.clone().unwrap().analysis.clone();
    let off = |h: &Harness<'_, App>| plenka_roll::convert::apart(&h.state().work.analysis.as_ref().unwrap().analysis, &whole).most();
    let before = off(&h);
    assert!(alone != whole && before > 0.1, "{before}");
    let of = h.state().resolved.as_ref().map(|r| (r.roll.black, r.roll.film)).unwrap();
    // No batch under way: too late.
    h.state_mut().foreseen(d.clone(), of, measured.clone());
    assert!(h.state().work.foreseen.is_none());
    h.state_mut().scan.pretend_busy(true);
    // Of another roll.
    h.state_mut().foreseen(d.join("other"), of, measured.clone());
    assert!(h.state().work.foreseen.is_none());
    h.state_mut().foreseen(d.clone(), of, measured);
    settle(&mut h);
    assert!(off(&h) < 0.05, "{} then {}", before, off(&h));
    // One is scanned: its scan, not both.
    std::fs::rename(&aside[0].1, &aside[0].0).unwrap();
    let ctx = h.ctx.clone();
    h.state_mut().scanned(&ctx, Scanned { path: aside[0].0.clone(), first: false, dir: d.clone(), black: None, frame_size: None, slide: false, batch: None, imported: None, warning: None });
    settle(&mut h);
    assert!(off(&h) < 0.05, "{}", off(&h));
    // Stopped there: the two frames scanned alone.
    h.state_mut().scan.pretend_busy(false);
    h.state_mut().batch_over();
    settle(&mut h);
    let two = h.state().work.analysis.clone().unwrap().analysis.clone();
    let mut again = harness(d.clone(), false);
    settle(&mut again);
    assert_eq!(two, again.state().work.analysis.as_ref().unwrap().analysis);
}

/// A scripted scanner for the scan's settings: the holder's preview with
/// two frames, then those frames, the second one's top moved down `nudge`
/// mm (as by hand, before the scan). Gives the areas scanned.
fn scripted_holder(h: &mut Harness<'_, App>, prefix: &str, nudge: f64) -> Vec<plenka_roll::settings::AreaMm> {
    use plenka_drivers::transport::mock::{scan_image_script, v850_identity, MockTransport};
    use plenka_roll::scanning::{frame_request, frames_in, preview_request};
    use std::sync::Mutex;
    let a = h.state().scan.args(prefix).unwrap();
    let req = preview_request(&a);
    let p = req.to_parameters(&v850_identity()).unwrap();
    let mut areas: Vec<_> = {
        let det = frames_in(&crate::testroll::holder_image(0, 0, p.width / 2, p.height / 2), &a.detect);
        det.frames.iter().map(|f| f.to_mm(100.0)).collect()
    };
    assert_eq!(areas.len(), 2);
    areas[1].1 += nudge;
    let mut frames = Vec::new();
    for &area in &areas {
        let req = frame_request(&a, area);
        let fp = req.to_parameters(&v850_identity()).unwrap();
        frames.extend(scan_image_script(&req, &crate::testroll::holder_image(fp.x_offset, fp.y_offset, fp.width, fp.height).data, 1 << 16));
    }
    let scripts = Mutex::new(vec![frames, scan_image_script(&req, &crate::testroll::holder_preview(2, p.width, p.height).data, 1 << 16)]);
    h.state_mut().scan.opener = Arc::new(move |_, _| {
        let script = scripts.lock().unwrap().pop().expect("opened twice only");
        Ok(plenka_roll::scanning::Session { scanner: Box::new(plenka_drivers::esci::Esci::new(MockTransport::new(script))), model: Some("Perfection V850"), id: "04b8:0151@1".into() })
    });
    areas
}

/// The next batch from the roll's screen: Ctrl+P previews the holder into
/// the roll open and shows the Scan screen, Ctrl+Enter scans the frames,
/// which join the roll.
#[test]
fn the_next_batch_from_the_keys() {
    let d = synthetic_roll("next-batch", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let before = h.state().frames.len();
    {
        let s = &mut h.state_mut().scan;
        (s.resolution, s.ice, s.preview_resolution) = (100, false, 200);
    }
    let prefix = plenka_roll::files::roll_prefix(&format!("{}/", d.display())).unwrap();
    scripted_holder(&mut h, &prefix, 0.0);
    // The Scan screen first; there, the same key previews.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::P);
    h.run_steps(2);
    assert_eq!((h.state().screen, h.state().scan.busy()), (Screen::Scan, false));
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::P);
    h.run_steps(2);
    assert_eq!((h.state().screen, h.state().scan.folder()), (Screen::Scan, Some(d.as_path())));
    wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
    assert!(h.state().scan.ready(), "{:?}", h.state().scan.status);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Enter);
    wait(&mut h, "the scan", |a| a.screen == Screen::Roll && a.frames.len() == before + 2 && !a.scan.busy());
}

/// Frames scanned into the roll open join it one by one; a new batch's
/// black level goes into its settings without reopening it.
#[test]
fn frames_join_the_roll_as_they_are_scanned() {
    let d = synthetic_roll("join", 3);
    // Frame 3 is "scanned" later.
    let later = d.join("r-03.tiff");
    let kept = d.join("later.bin");
    std::fs::rename(&later, &kept).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    assert_eq!(h.state().frames.len(), 2);
    let before = h.state().work.measure_round;
    std::fs::rename(&kept, &later).unwrap();
    let ctx = h.ctx.clone();
    let scanned = |first, black| Scanned { path: later.clone(), first, dir: d.clone(), black, frame_size: None, slide: first, batch: None, imported: None, warning: None };
    h.state_mut().scanned(&ctx, scanned(false, None));
    assert_eq!(h.state().frames.len(), 3);
    settle(&mut h);
    // Measured alone: the others were not measured again.
    assert_eq!(h.state().work.measure_round, before);
    assert!(h.state().frames.iter().all(|f| f.measured.is_some() && f.texture.is_some()));
    // The same frame again (a batch's first, with the holder's black): the
    // black level set, the roll not reopened, every frame measured again.
    let shown = h.state().frames[0].shown;
    h.state_mut().scanned(&ctx, scanned(true, Some([0.001; 3])));
    assert_eq!((h.state().frames.len(), h.state().frames[0].shown), (3, shown));
    assert_eq!(h.state().settings.roll.get("black").and_then(|v| v.as_str()), Some("0.00100,0.00100,0.00100"));
    let file = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
    assert!(file.roll.contains_key("black"));
    // Slides are not inverted.
    assert_eq!(file.roll.get("film").and_then(|v| v.as_str()), Some("slide"));
    assert_eq!(h.state().resolved.as_ref().unwrap().roll.film, plenka_roll::settings::RollFilm::Slide);
    settle(&mut h);
    assert!(h.state().work.measure_round > before);
    // A batch's first frame into another roll: what the scan adds goes to
    // its file, then it opens.
    let other = synthetic_roll("join-other", 1);
    let first = Scanned { path: other.join("r-01.tiff"), first: true, dir: other.clone(), black: Some([0.002; 3]), frame_size: Some("135".into()), slide: false, batch: None, imported: None, warning: None };
    h.state_mut().scanned(&ctx, first);
    let file = SettingsFile::load(&other.join(FILE_NAME)).unwrap();
    assert_eq!(file.roll.get("black").and_then(|v| v.as_str()), Some("0.00200,0.00200,0.00200"));
    assert_eq!(file.roll.get(plenka_roll::settings_file::FRAME_SIZE).and_then(|v| v.as_str()), Some("135"));
    assert_eq!(h.state().dir.as_deref(), Some(other.as_path()));
    assert!(h.state().log.iter().any(|l| l.ends_with("the holder's black level, the frame format")), "{:?}", h.state().log);
    settle(&mut h);
}

/// A frame scanned after Stop is measured and shown: the stop is for what
/// was under way.
#[test]
fn a_frame_scanned_after_stop_is_measured() {
    let d = synthetic_roll("join-stopped", 3);
    let (later, kept) = (d.join("r-03.tiff"), d.join("later.bin"));
    std::fs::rename(&later, &kept).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().stop_work();
    std::fs::rename(&kept, &later).unwrap();
    let ctx = h.ctx.clone();
    h.state_mut().scanned(&ctx, Scanned { path: later, first: false, dir: d.clone(), black: None, frame_size: None, slide: false, batch: None, imported: None, warning: None });
    settle(&mut h);
    let f = &h.state().frames[2];
    assert!(f.measured.is_some() && f.texture.is_some() && !f.stopped);
}

/// A frame just scanned, selected before the roll is analysed with it (each
/// frame adapted): it has no analysis yet, and the others keep theirs, also
/// while they are measured again.
#[test]
fn a_frame_not_analysed_yet_can_be_selected() {
    let d = synthetic_roll("join-adapted", 3);
    std::fs::write(d.join(FILE_NAME), "adapt = 0.5\n").unwrap();
    let (later, kept) = (d.join("r-03.tiff"), d.join("later.bin"));
    std::fs::rename(&later, &kept).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let roll = h.state().work.analysis.clone().unwrap();
    assert_eq!(roll.adapted.as_ref().map(Vec::len), Some(2));
    std::fs::rename(&kept, &later).unwrap();
    let ctx = h.ctx.clone();
    h.state_mut().scanned(&ctx, Scanned { path: later, first: false, dir: d.clone(), black: None, frame_size: None, slide: false, batch: None, imported: None, warning: None });
    let a = h.state();
    assert_eq!((a.item_of(1), a.item_of(2)), (Some(1), None));
    assert_eq!(a.frame_exposure(2, 0.25), 0.25);
    assert_eq!(a.point_now(0, None, Some(3)), a.point_now(0, None, None));
    // The first measured again: the second's analysis is still the second.
    h.state_mut().frames[0].measured = None;
    let a = h.state();
    assert_eq!(a.item_of(1), Some(1));
    assert_eq!(a.frame_exposure(1, 9.0), roll.adapted.as_ref().unwrap()[1].exposure);
    let ctx = h.ctx.clone();
    h.state_mut().measure(&ctx, crate::work::Which::All);
    h.state_mut().selected = Some(2);
    h.state_mut().open_view();
    settle(&mut h);
    assert_eq!(h.state().item_of(2), Some(2));
}

/// The Scan screen's choices, and the frames of a preview edited: one
/// removed with its button, one moved with the arrows, one deleted with
/// the key; a choice changed after the preview asks for another.
#[test]
fn the_scan_screen_s_choices_and_frames() {
    let tmp = plenka_roll::testutil::tmp_dir("gui-scan-choices");
    let d = tmp.join("roll");
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1200.0));
    go(&mut h, Step::Scan);
    h.run_steps(2);
    let pick = |h: &mut Harness<'_, App>, combo: &str, item: &str| {
        h.get(By::new().role(Role::ComboBox).label(combo)).click();
        h.run_steps(2);
        h.get_by_label(item).click();
        h.run_steps(2);
    };
    pick(&mut h, "Multisampling", "2x");
    pick(&mut h, "Preview at", "200 dpi");
    pick(&mut h, "Resolution", "1200 dpi");
    pick(&mut h, "Format", "6x7");
    pick(&mut h, "Film on", "Glass");
    pick(&mut h, "Film", "B&W negative");
    h.get_by_label("Detection").click();
    h.run_steps(2);
    h.get(By::new().role(Role::SpinButton).label("Margin")).set_value_accesskit(1.5);
    h.get(By::new().role(Role::SpinButton).label("Shortest frame")).set_value_accesskit(30.0);
    h.run_steps(2);
    let c = h.state().scan.choices();
    assert_eq!((c.samples, c.preview_resolution, c.resolution, c.frame_size.as_str(), c.glass, c.film), (2, 200, 1200, "6x7", true, crate::scan::Film::Bw));
    assert_eq!((c.margin, c.min_frame), (1.5, 30.0));
    // Back to what the scripted holder has.
    pick(&mut h, "Film", "Color negative");
    pick(&mut h, "Film on", "Holder");
    pick(&mut h, "Format", "auto");
    {
        let s = &mut h.state_mut().scan;
        (s.resolution, s.ice, s.margin, s.min_frame) = (100, false, 0.5, 15.0);
    }
    h.run_steps(2);
    let prefix = plenka_roll::files::roll_prefix(&format!("{}/", d.display())).unwrap();
    scripted_holder(&mut h, &prefix, 0.0);
    h.get(By::new().role(Role::Button).label("Preview")).click();
    wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
    assert_eq!(h.state().scan.areas.len(), 2, "{:?}", h.state().scan.status);
    // Its keys, read from the table.
    h.get_by_label("Editing the frames").click();
    h.run_steps(20);
    h.get_by_label("Remove the selected frame: Delete");
    h.get_by_label("Zoom: +, -");
    h.get_by_label("Editing the frames").click();
    h.run_steps(20);
    let first = h.state().scan.areas[0];
    // Moved: right 0.1 mm, down 1 mm.
    h.state_mut().scan.selected = Some(0);
    h.run_steps(2);
    h.get_by_label("Frame 1: 0.0 x 0.0 mm".replace("0.0 x 0.0", &format!("{:.1} x {:.1}", first.2, first.3)).as_str());
    h.key_press(egui::Key::ArrowRight);
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowDown);
    h.run_steps(2);
    let moved = h.state().scan.areas[0];
    assert!((moved.0 - first.0 - 0.1).abs() < 1e-9 && (moved.1 - first.1 - 1.0).abs() < 1e-9, "{first:?} {moved:?}");
    h.get_by_label("Remove").click();
    h.run_steps(2);
    assert_eq!(h.state().scan.areas.len(), 1);
    h.state_mut().scan.selected = Some(0);
    h.run_steps(1);
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert!(h.state().scan.areas.is_empty());
    h.get_by_label("No frames: draw them on the preview");
    pick(&mut h, "Film", "Slide");
    h.get_by_label("The film, its place or the format changed: preview again");
    assert!(!h.state().scan.ready());
}

/// A batch that fails once its first frame led to the sheet is told
/// there; one stopped by the user is not an error.
#[test]
fn a_failed_scan_is_told_on_the_light_table() {
    let d = synthetic_roll("scan-failed", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let ctx = h.ctx.clone();
    h.state().work.tx.send(Msg::ScanDone(Err(plenka_roll::progress::Cancelled.to_string()))).unwrap();
    h.state_mut().receive(&ctx);
    assert!(h.state().errors.is_empty());
    h.state().work.tx.send(Msg::ScanDone(Err("the scanner is gone".into()))).unwrap();
    h.state_mut().receive(&ctx);
    assert_eq!(h.state().errors, ["scan: the scanner is gone"]);
    h.run_steps(2);
    h.get_by_label_contains("the scanner is gone");
    // On the Scan screen, its own line tells it.
    h.state_mut().errors.clear();
    h.state_mut().screen = Screen::Scan;
    h.state().work.tx.send(Msg::HolderPreview(Err("no scanner".into()))).unwrap();
    h.state_mut().receive(&ctx);
    assert!(h.state().errors.is_empty() && h.state().log.iter().any(|l| l == "scan: no scanner"));
}

/// Long work over while another window is in front is told, if asked for:
/// not short work, nor what the user stopped.
#[test]
fn the_end_of_long_work_is_told_to_who_is_elsewhere() {
    use std::time::{Duration, Instant};
    let d = synthetic_roll("scan-told", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    // A scan that began `ago` seconds before, ended by `m`.
    let end = |h: &mut Harness<'_, App>, ago: u64, m: Msg| {
        h.state_mut().scan.pretend_busy(true);
        h.state_mut().away.scanning = Some(Instant::now() - Duration::from_secs(ago));
        h.state().work.tx.send(m).unwrap();
        h.run_steps(1);
        h.state_mut().scan.pretend_busy(false);
        h.run_steps(1);
        std::mem::take(&mut h.state_mut().away.told)
    };
    let gone = || Msg::ScanDone(Err("the scanner is gone".into()));
    h.input_mut().focused = false;
    h.run_steps(1);
    assert!(end(&mut h, 60, gone()).is_empty(), "off by default");
    h.state_mut().away.on = true;
    assert!(end(&mut h, 5, gone()).is_empty(), "soon over");
    assert!(end(&mut h, 60, Msg::ScanDone(Err(plenka_roll::progress::Cancelled.to_string()))).is_empty(), "stopped");
    let told = end(&mut h, 60, gone());
    assert!(told.len() == 1 && told[0].0 == "The scan stopped" && told[0].1.contains("the scanner is gone"), "{told:?}");
    let told = end(&mut h, 60, Msg::ScanDone(Ok(())));
    assert!(told.len() == 1 && told[0].0 == "The scan is finished" && told[0].1.contains("scanned"), "{told:?}");
    let told = end(&mut h, 60, Msg::HolderPreview(Err("the lid is open".into())));
    assert!(told.len() == 1 && told[0].0 == "The preview failed" && told[0].1.contains("the lid is open"), "{told:?}");
    // An export, by what it wrote.
    for (files, result, said) in [(1, Ok(Vec::new()), ("The export is finished", "1 file")), (4, Ok(Vec::new()), ("The export is finished", "4 files")), (4, Err("the disk is full".to_string()), ("The export failed", "the disk is full"))] {
        let made = Made { files, began: Some(Instant::now() - Duration::from_secs(60)), ..Default::default() };
        h.state_mut().export = Some(Export { cancel: Default::default(), scans: Vec::new(), pass: Pass::Render, at: 0, count: 1, made, done: None });
        h.state().work.tx.send(Msg::ExportDone(result)).unwrap();
        h.run_steps(1);
        let told = std::mem::take(&mut h.state_mut().away.told);
        assert_eq!(told, [(said.0.to_string(), said.1.to_string())]);
    }
    h.input_mut().focused = true;
    h.run_steps(1);
    assert!(end(&mut h, 60, gone()).is_empty(), "seen on the screen");
}

/// The preview turned on the screen: the frames stay in the scanner's axes;
/// dragged and moved by the arrows as they are seen; the turn is kept.
#[test]
fn the_preview_turned_on_the_screen_only() {
    let d = synthetic_roll("turned-preview", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let s = &mut h.state_mut().scan;
    (s.resolution, s.ice, s.preview_resolution) = (100, false, 200);
    let prefix = plenka_roll::files::roll_prefix(&format!("{}/", d.display())).unwrap();
    scripted_holder(&mut h, &prefix, 0.0);
    h.state_mut().screen = Screen::Scan;
    h.run_steps(2);
    // Nothing to turn yet.
    h.key_press(egui::Key::R);
    h.run_steps(2);
    assert_eq!(h.state().scan.choices().turned, 0);
    h.get(By::new().role(Role::Button).label("Preview")).click();
    wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
    h.run_steps(2);
    let areas = h.state().scan.areas.clone();
    let flat = h.state().scan.on_screen.unwrap();
    h.get_by_label("Turn right").click();
    h.run_steps(2);
    let s = &h.state().scan;
    let (img, size) = (s.on_screen.unwrap(), s.size_mm().unwrap());
    assert!((img.aspect_ratio() * flat.aspect_ratio() - 1.0).abs() < 1e-3, "{flat:?} {img:?}");
    assert_eq!((s.choices().turned, &s.areas), (1, &areas));
    // Seen turned clockwise: the scanner's y goes to the left, its x down.
    let r = areas[1];
    let scale = img.height() / size.0 as f32;
    let p = img.right_top() + egui::vec2(-(r.1 + r.3 / 2.0) as f32, (r.0 + r.2 / 2.0) as f32) * scale;
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.event(egui::Event::PointerMoved(p));
    h.run_steps(1);
    h.event(button(p, true));
    h.run_steps(1);
    for k in 1..=4 {
        h.event(egui::Event::PointerMoved(p + egui::vec2(5.0 * k as f32, 0.0)));
        h.run_steps(1);
    }
    // Not turned under the drag.
    h.key_press(egui::Key::R);
    h.run_steps(1);
    h.event(button(p + egui::vec2(20.0, 0.0), false));
    h.run_steps(2);
    let s = &h.state().scan;
    let now = s.areas[1];
    assert_eq!((s.selected, s.choices().turned, s.areas[0]), (Some(1), 1, areas[0]));
    assert!(now.1 < r.1 - 1.0 && (now.0 - r.0).abs() < 1e-9 && (now.2 - r.2).abs() < 1e-9 && (now.3 - r.3).abs() < 1e-9, "{r:?} {now:?}");
    // The arrows too: down on the screen is the scanner's right.
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowDown);
    h.run_steps(2);
    let down = h.state().scan.areas[1];
    assert!((down.0 - now.0 - 1.0).abs() < 1e-9 && (down.1 - now.1).abs() < 1e-9, "{now:?} {down:?}");
    // Its size told as it is seen.
    h.get_by_label(&format!("Frame 3: {:.1} x {:.1} mm", down.3, down.2));
    // Left twice, from the keys: a quarter to the left.
    for _ in 0..2 {
        h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::R);
        h.run_steps(2);
    }
    assert_eq!((h.state().scan.choices().turned, h.state().scan.areas[1]), (3, down));
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert_eq!(h.state().scan.areas, areas[..1]);
}

/// Whichever way the preview is turned, a frame drawn on it and an edge
/// dragged are what the scanner scans there; a slip of the hand is nothing.
#[test]
fn frames_drawn_and_resized_on_a_turned_preview() {
    let d = synthetic_roll("turned-drawn", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let s = &mut h.state_mut().scan;
    (s.resolution, s.ice, s.preview_resolution) = (100, false, 200);
    let prefix = plenka_roll::files::roll_prefix(&format!("{}/", d.display())).unwrap();
    scripted_holder(&mut h, &prefix, 0.0);
    h.state_mut().screen = Screen::Scan;
    h.run_steps(2);
    h.get(By::new().role(Role::Button).label("Preview")).click();
    wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
    h.run_steps(2);
    let size = h.state().scan.size_mm().unwrap();
    // A point of the holder, mm, on the screen.
    let at = |h: &Harness<'_, App>, x: f64, y: f64| {
        let s = &h.state().scan;
        let img = s.on_screen.unwrap();
        let (u, v) = ((x / size.0) as f32, (y / size.1) as f32);
        img.lerp_inside(match s.choices().turned {
            0 => egui::vec2(u, v),
            1 => egui::vec2(1.0 - v, u),
            2 => egui::vec2(1.0 - u, 1.0 - v),
            _ => egui::vec2(v, 1.0 - u),
        })
    };
    let near = |a: plenka_roll::settings::AreaMm, b: plenka_roll::settings::AreaMm| [a.0 - b.0, a.1 - b.1, a.2 - b.2, a.3 - b.3].iter().all(|d| d.abs() < 0.5);
    for turned in 0..4 {
        assert_eq!(h.state().scan.choices().turned, turned);
        h.state_mut().scan.areas.clear();
        h.run_steps(30);
        let (from, to) = (at(&h, 10.0, 20.0), at(&h, 40.0, 70.0));
        drag(&mut h, from, to);
        assert_eq!(h.state().scan.areas.len(), 1, "{turned}");
        let drawn = h.state().scan.areas[0];
        assert!(near(drawn, (10.0, 20.0, 30.0, 50.0)), "{turned}: {drawn:?}");
        // Its far edge, in the scanner's y: that side alone moves.
        let (from, to) = (at(&h, 25.0, 70.0), at(&h, 25.0, 90.0));
        drag(&mut h, from, to);
        let longer = h.state().scan.areas[0];
        assert!(near((longer.0, longer.1, longer.2, 0.0), (drawn.0, drawn.1, drawn.2, 0.0)) && longer.3 > drawn.3 + 10.0, "{turned}: {longer:?}");
        // Too small to be a frame.
        let (from, to) = (at(&h, 10.0, 150.0), at(&h, 11.0, 151.0));
        drag(&mut h, from, to);
        assert_eq!(h.state().scan.areas, [longer], "{turned}");
        h.key_press(egui::Key::R);
        h.run_steps(2);
    }
}

/// Delete while a frame of the holder is dragged: the drag ends with it.
#[test]
fn a_frame_of_the_holder_removed_during_its_drag() {
    let d = synthetic_roll("remove-dragged", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let s = &mut h.state_mut().scan;
    (s.resolution, s.ice, s.preview_resolution) = (100, false, 200);
    let prefix = plenka_roll::files::roll_prefix(&format!("{}/", d.display())).unwrap();
    scripted_holder(&mut h, &prefix, 0.0);
    h.state_mut().screen = Screen::Scan;
    h.run_steps(2);
    h.get(By::new().role(Role::Button).label("Preview")).click();
    wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
    h.run_steps(2);
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    // The middle of the last frame, on the screen.
    let s = &h.state().scan;
    let (img, size, r) = (s.on_screen.expect("drawn"), s.size_mm().expect("previewed"), s.areas[1]);
    let p = img.lerp_inside(egui::vec2(((r.0 + r.2 / 2.0) / size.0) as f32, ((r.1 + r.3 / 2.0) / size.1) as f32));
    h.event(egui::Event::PointerMoved(p));
    h.run_steps(1);
    h.event(button(p, true));
    h.run_steps(1);
    for k in 1..=3 {
        h.event(egui::Event::PointerMoved(p + egui::vec2(0.0, 5.0 * k as f32)));
        h.run_steps(1);
    }
    assert_eq!(h.state().scan.selected, Some(1), "dragged");
    h.key_press(egui::Key::Delete);
    h.run_steps(1);
    let left = h.state().scan.areas.clone();
    assert_eq!(left.len(), 1);
    h.event(egui::Event::PointerMoved(p + egui::vec2(0.0, 40.0)));
    h.run_steps(1);
    h.event(button(p + egui::vec2(0.0, 40.0), false));
    h.run_steps(2);
    assert_eq!(h.state().scan.areas, left);
}
