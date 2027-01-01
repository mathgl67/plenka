// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The roll open: measured and rendered, its files saved, its history, the
//! top bar.

use super::*;

/// Stop: the frames not measured yet are left so (no spinner forever, the
/// export not on their measurements), and Recompute measures them.
#[test]
fn the_measuring_stopped_then_recomputed() {
    let d = synthetic_roll("stopped", 3);
    let mut h = harness(d.clone(), false);
    // Asked again and stopped at once, without a step between: the first
    // measuring may have given frames already, none of this one's is
    // received, so every frame is left.
    let ctx = h.ctx.clone();
    h.state_mut().recompute(&ctx);
    h.state_mut().stop_work();
    h.run_steps(5);
    let a = h.state();
    assert!(a.frames.iter().all(|f| f.stopped && f.measured.is_none()));
    assert_eq!(a.measuring(), 0);
    assert!(!a.working());
    assert!(h.query_by_label("Stop").is_none());
    assert!(a.log.iter().any(|l| l == "Measuring stopped: 3 frames left"), "{:?}", a.log);
    recompute(&mut h, &d);
    settle(&mut h);
    assert!(h.state().frames.iter().all(|f| !f.stopped && f.texture.is_some()));
}

/// Stop while previews are to be rendered: those shown stay, nothing is
/// left to wait for, and the next change renders them all again.
#[test]
fn the_previews_stopped_then_rendered_by_the_next_change() {
    let d = synthetic_roll("previews-stopped", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let shown = |h: &Harness<'_, App>| h.state().frames.iter().map(|f| f.shown).collect::<Vec<_>>();
    let before = shown(&h);
    let contrast = |h: &mut Harness<'_, App>, v: f64| {
        h.state_mut().set(None, "contrast", Some(toml::Value::Float(v)));
        h.state_mut().changed(None);
    };
    contrast(&mut h, 0.3);
    assert!(h.state().busy());
    h.state_mut().stop_work();
    assert!(!h.state().busy() && !h.state().working());
    assert!(h.state().log.iter().any(|l| l == "Previews stopped"), "{:?}", h.state().log);
    h.run_steps(5);
    assert!(!h.state().busy());
    assert_eq!(shown(&h), before);
    contrast(&mut h, 0.5);
    settle(&mut h);
    assert!(shown(&h).iter().zip(&before).all(|(now, before)| now > before), "{before:?} {:?}", shown(&h));
}

#[test]
fn recent_rolls() {
    let mut recent = Vec::new();
    for n in 0..12 {
        remember(&mut recent, Path::new(&format!("/nowhere/{n}")));
    }
    remember(&mut recent, Path::new("/nowhere/5"));
    let names: Vec<_> = recent.iter().map(|d| d.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["5", "11", "10", "9", "8", "7", "6", "4", "3", "2"]);
    // Without Windows' verbatim prefix before a drive; a network path keeps it.
    let drive = if cfg!(windows) { r"C:\rolls\a" } else { r"\\?\C:\rolls\a" };
    assert_eq!(plain(PathBuf::from(r"\\?\C:\rolls\a")), PathBuf::from(drive));
    assert_eq!(plain(PathBuf::from(r"\\?\UNC\host\rolls")), PathBuf::from(r"\\?\UNC\host\rolls"));
    assert_eq!(plain(PathBuf::from("/var/rolls")), PathBuf::from("/var/rolls"));
}

#[test]
fn the_roll_s_information() {
    let d = synthetic_roll("info", 3);
    std::fs::write(d.join("roll.toml"), "# kept\nfilm = \"Portra 400\"   # box speed\n").unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.get_by_label("Info").click();
    h.run_steps(2);
    assert_eq!(h.state().task, Task::Information);
    // The field's last of that name: the frame's under the roll's.
    let type_in = |h: &mut Harness<'_, App>, field: &str, text: &str| {
        h.get_all_by_label(field).last().unwrap().scroll_to_me();
        h.run_steps(4);
        h.get_all_by_label(field).last().unwrap().click();
        h.run_steps(2);
        h.get_all_by_label(field).last().unwrap().type_text(text);
        h.run_steps(2);
    };
    type_in(&mut h, "Camera", "Pentax 645 ");
    // What was typed stays as typed while typing; it is stored trimmed.
    assert_eq!(h.state().info.typing.as_ref().map(|t| t.2.as_str()), Some("Pentax 645 "));
    type_in(&mut h, "Lenses", "75 mm, 45 mm");
    // The development, folded, says what it has.
    assert!(h.query_by_label("Developer").is_none());
    h.state_mut().info.file.set(None, "developer", "Rodinal");
    h.run_steps(2);
    h.get_by_label("Rodinal");
    unfold(&mut h, &["Development"]);
    h.run_steps(10);
    h.get_by_label("Developer");
    h.state_mut().info.file.set(None, "developer", "");
    h.state_mut().select(1);
    h.run_steps(2);
    type_in(&mut h, "Note", "The river");
    h.state_mut().save();
    let text = std::fs::read_to_string(d.join("roll.toml")).unwrap();
    assert!(text.starts_with("# kept\nfilm = \"Portra 400\"   # box speed\ncamera = \"Pentax 645\"\nlenses = [\"75 mm\", \"45 mm\"]\n"), "{text}");
    assert!(text.contains("[frames.2]\nnote = \"The river\""), "{text}");
}

/// What an earlier roll said is offered in the next: taken by the arrows and
/// Enter, or by a click, the keyboard staying in the field; Tab goes on to the
/// next field, not to the list.
#[test]
fn earlier_rolls_are_suggested() {
    let (a, b) = (synthetic_roll("known-a", 1), synthetic_roll("known-b", 1));
    std::fs::write(a.join("roll.toml"), "camera = \"Pentax 645\"\nfilm = \"Portra 400\"\nlenses = [\"75 mm\", \"45 mm\"]\n").unwrap();
    let mut h = harness(a.clone(), false);
    settle(&mut h);
    let ctx = h.ctx.clone();
    h.state_mut().open(&ctx, &b);
    settle(&mut h);
    h.get_by_label("Info").click();
    h.run_steps(2);
    let said = |h: &Harness<'_, App>, key: &str| h.state().info.file.text(None, key);
    // The camera and the film at once, those left empty only.
    h.state_mut().info.file.set(None, "film", "Ektar 100");
    h.run_steps(2);
    h.get_by_label("As the last roll").click();
    h.run_steps(2);
    assert_eq!((said(&h, "camera"), said(&h, "film")), ("Pentax 645".into(), "Ektar 100".into()));
    assert!(h.query_by_label("As the last roll").is_none());
    for key in ["camera", "film"] {
        h.state_mut().info.file.set(None, key, "");
    }
    h.run_steps(2);
    let field = |h: &mut Harness<'_, App>, name: &str| {
        h.get(By::new().role(Role::TextInput).label(name)).focus();
        h.run_steps(3);
    };
    field(&mut h, "Camera");
    h.get_by_label("Pentax 645");
    h.key_press(egui::Key::ArrowDown);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(said(&h, "camera"), "Pentax 645");
    assert!(h.query_by_label("Pentax 645").is_none() && h.ctx.text_edit_focused());
    // A list, by clicks: the second goes after the first.
    field(&mut h, "Lenses");
    h.get_by_label("45 mm").click();
    h.run_steps(3);
    assert_eq!(said(&h, "lenses"), "45 mm");
    h.get(By::new().role(Role::TextInput).label("Lenses")).type_text(", 7");
    h.run_steps(3);
    h.get_by_label("75 mm").click();
    h.run_steps(3);
    assert_eq!(said(&h, "lenses"), "45 mm, 75 mm");
    // Typed over, nothing taken: what is typed.
    field(&mut h, "Film");
    h.get_by_label("Portra 400");
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
    assert!(h.query_by_label("Portra 400").is_none() && h.ctx.text_edit_focused());
    assert_eq!(said(&h, "film"), "");
    // Saved, this roll's are known too.
    h.state_mut().save();
    let c = synthetic_roll("known-c", 1);
    h.state_mut().open(&ctx, &c);
    settle(&mut h);
    assert_eq!(h.state().known.offers(&c, &h.state().info.file, &[None], "lenses", true, ""), ["45 mm", "75 mm"]);
}

/// The report for support, from the "?" menu: written with the interface's
/// lines and the Scan screen's error, or its failure told.
#[test]
fn the_report_for_support() {
    let d = synthetic_roll("support", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.get_by_label("?").click();
    h.run_steps(2);
    h.get_by_label("Report for support…");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    let ask: crate::work::Asker = |said, _| format!("{} lines\n{}", said.len(), said.join("\n"));
    h.state_mut().scan.status = Some(Err("the scanner refuses the FS commands".into()));
    let (file, ctx) = (d.join("report.txt"), h.ctx.clone());
    h.state_mut().write_support(&ctx, file.clone(), ask);
    assert!(h.state().supporting);
    wait(&mut h, "the report", |a| !a.supporting);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("1 frames") && text.contains("Scan screen: the scanner refuses the FS commands"), "{text}");
    assert!(h.state().toast.as_ref().unwrap().0.starts_with("Report written: "));
    h.state_mut().write_support(&ctx, d.join("none/report.txt"), ask);
    wait(&mut h, "the failure", |a| !a.supporting);
    assert!(h.state().errors.last().unwrap().contains("report.txt: "));
}

/// A change is saved without a click; a snapshot restored brings its
/// settings back (the state before kept as a version too); undo and redo
/// go back and forth.
#[test]
fn the_theme_is_toggled_and_kept() {
    let d = synthetic_roll("theme", 1);
    let mut h = harness(d.clone(), false);
    h.run_steps(2);
    let start = h.ctx.theme();
    let (to, label) = match start {
        egui::Theme::Dark => (egui::Theme::Light, "Light"),
        egui::Theme::Light => (egui::Theme::Dark, "Dark"),
    };
    h.get_by_label("Preferences").click();
    h.run_steps(3);
    h.get_by_label(label).click();
    h.run_steps(2);
    assert_eq!(h.ctx.theme(), to);
    assert_eq!(h.state().theme, to.into());
}

#[test]
fn settings_are_saved_kept_and_restored() {
    let d = synthetic_roll("history", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    h.state_mut().saving.autosave_delay = Duration::ZERO;
    settle(&mut h);
    let on_disk = || SettingsFile::load(&d.join(FILE_NAME)).unwrap().roll.get("exposure").and_then(|v| v.as_float());
    let exposure = || By::new().role(Role::Slider).label("Exposure");
    h.get_all(exposure()).next().unwrap().set_value_accesskit(1.5);
    h.run_steps(3);
    assert_eq!(on_disk(), Some(1.5));
    h.get_by_label("saved");
    let dir = d.clone();
    h.state_mut().snapshot(&dir, true, "bright");
    h.get_all(exposure()).next().unwrap().set_value_accesskit(2.0);
    h.run_steps(3);
    assert_eq!(on_disk(), Some(2.0));
    // Restored: the version named, the state before kept automatically.
    let versions = plenka_roll::history::list(&d);
    assert_eq!(versions.iter().map(|v| v.label.as_str()).collect::<Vec<_>>(), ["bright", "opened"]);
    let ctx = h.ctx.clone();
    h.state_mut().restore(&ctx, &versions[0]);
    h.run_steps(2);
    assert_eq!(on_disk(), Some(1.5));
    assert_eq!(plenka_roll::history::list(&d)[0].label, "before restore");
    settle(&mut h);
    // Undo the restore (with the keys), redo it.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert_eq!(on_disk(), Some(2.0));
    assert_eq!(h.state().settings.roll.get("exposure").and_then(|v| v.as_float()), Some(2.0));
    h.state_mut().redo(&ctx);
    h.run_steps(2);
    assert_eq!(on_disk(), Some(1.5));
    // Undone to the start: the file as it was opened.
    while !h.state().saving.undo.is_empty() {
        h.state_mut().undo(&ctx);
    }
    h.run_steps(2);
    assert_eq!(on_disk(), None);
    assert_eq!(std::fs::read_to_string(d.join(FILE_NAME)).unwrap(), "crop = \"none\"\nrotate = \"0\"\n");
    settle(&mut h);
}

/// Without a roll, those opened before are shown with their covers, and
/// opened by a click.
#[test]
fn the_start_screen_opens_a_recent_roll() {
    let d = synthetic_roll("cover", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().save_cover();
    assert!(d.join(".plenka/cover.tiff").exists());
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| App::new(cc, None));
    h.state_mut().recent = vec![d.clone(), d.join("gone")];
    h.run_steps(2);
    assert!(h.query_by_label(&d.join("gone").display().to_string()).is_none());
    h.get_by_label(&d.display().to_string()).click();
    h.run_steps(2);
    assert_eq!((h.state().screen, h.state().dir.as_deref()), (Screen::Roll, Some(&*d as &Path)));
    settle(&mut h);
}

/// A roll whose `.plenka` folder, or cover, is a link out of it: opening it
/// writes nothing there.
#[cfg(unix)]
#[test]
fn a_cover_is_not_written_through_a_link() {
    use std::os::unix::fs::symlink;
    let out = plenka_roll::testutil::tmp_dir("gui-cover-outside");
    let victim = out.join("cover.tiff");
    std::fs::write(&victim, "kept").unwrap();
    let d = synthetic_roll("cover-linked", 1);
    symlink(&*out, d.join(".plenka")).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let image = egui::ColorImage::filled([8, 8], egui::Color32::GRAY);
    h.state_mut().cover_seen(0, 1, &image);
    h.state_mut().save_cover();
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "kept");
    std::fs::write(d.join(FILE_NAME), "adapt = 0.5\n").unwrap();
    assert!(plenka_roll::history::snapshot(&d, false, "export").is_err());
    assert_eq!(std::fs::read_dir(&*out).unwrap().count(), 1);
    // The cover alone a link: replaced.
    std::fs::remove_file(d.join(".plenka")).unwrap();
    std::fs::create_dir(d.join(".plenka")).unwrap();
    symlink(&victim, d.join(".plenka/cover.tiff")).unwrap();
    h.state_mut().cover_seen(0, 1, &image);
    h.state_mut().save_cover();
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "kept");
}

/// The settings that cannot be written: told once, kept, and written with
/// the next change that can be.
#[test]
fn a_save_that_fails_loses_nothing() {
    let d = synthetic_roll("save-fails", 1);
    let mut h = harness(d.clone(), false);
    h.state_mut().saving.autosave_delay = Duration::ZERO;
    settle(&mut h);
    // A folder where the file goes.
    let file = d.join(FILE_NAME);
    let _ = std::fs::remove_file(&file);
    std::fs::create_dir(&file).unwrap();
    std::fs::write(file.join("x"), "").unwrap();
    let contrast = |h: &mut Harness<'_, App>, v: f64| {
        h.state_mut().set(None, "contrast", Some(toml::Value::Float(v)));
        h.state_mut().changed(None);
        h.run_steps(3);
        settle(h);
    };
    contrast(&mut h, 0.3);
    let told = |h: &Harness<'_, App>| h.state().log.iter().filter(|l| l.contains(FILE_NAME) && !l.starts_with("saved")).count();
    let once = told(&h);
    assert!(once >= 1 && h.state().saving.failed.is_some(), "{:?}", h.state().log);
    h.run_steps(5);
    assert_eq!(told(&h), once, "not at every repaint");
    assert!(h.state().settings.roll.contains_key("contrast"));
    std::fs::remove_dir_all(&file).unwrap();
    contrast(&mut h, 0.4);
    assert!(h.state().saving.failed.is_none());
    assert!(std::fs::read_to_string(&file).unwrap().contains("contrast = 0.4"));
}

/// The roll without a frame left has nothing to render: no work under way
/// for ever. The crop's guide chosen stays when the frames change.
#[test]
fn a_roll_emptied_is_at_rest() {
    let d = synthetic_roll("emptied", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let guide = h.state().view.crop.overlay.next();
    h.state_mut().view.crop.overlay = guide;
    h.state_mut().places_changed();
    assert!(h.state().view.crop.overlay == guide);
    h.state_mut().frames.clear();
    h.state_mut().selected = None;
    h.state_mut().changed(None);
    h.run_steps(4);
    assert!(!h.state().busy() && !h.state().working());
}

/// Recompute measures every frame again, and takes a scan that came in
/// the folder.
#[test]
fn recompute_measures_the_roll_again() {
    let d = synthetic_roll("recompute", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let round = h.state().work.measure_round;
    std::fs::copy(d.join("r-01.tiff"), d.join("r-03.tiff")).unwrap();
    recompute(&mut h, &d);
    h.run_steps(2);
    assert!(h.state().work.measure_round > round);
    assert_eq!(h.state().frames.len(), 3);
    settle(&mut h);
    let a = h.state();
    assert!(a.frames.iter().all(|f| f.measured.is_some() && f.texture.is_some()));
    assert_eq!(a.frames.iter().map(|f| f.number).collect::<Vec<_>>(), [1, 2, 3]);
}

/// What was on its way for the frames at their former places, when a
/// scan comes before them, is not shown on others.
#[test]
fn late_previews_do_not_land_on_another_frame() {
    let d = synthetic_roll("late-previews", 3);
    let (first, kept) = (d.join("r-01.tiff"), d.join("first.bin"));
    std::fs::rename(&first, &kept).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    std::fs::rename(&kept, &first).unwrap();
    let (ctx, tx) = (h.ctx.clone(), h.state().work.tx.clone());
    let (generation, round) = (h.state().work.generation.load(Ordering::Relaxed), h.state().work.measure_round);
    let a = h.state_mut();
    a.recompute(&ctx);
    assert_eq!(a.frames.iter().map(|f| f.number).collect::<Vec<_>>(), [1, 2, 3]);
    let late = || egui::ColorImage::filled([1, 1], egui::Color32::RED);
    for (generation, round) in [(generation, None), (0, Some(round))] {
        for index in 0..3 {
            tx.send(Msg::Preview { index, generation, round, image: late(), orient: Default::default(), span: Default::default() }).unwrap();
        }
    }
    a.receive(&ctx);
    assert!(a.frames.iter().all(|f| f.image.as_ref().is_none_or(|i| i.resolution() != [1, 1])));
    settle(&mut h);
}

/// The History menu: a version kept by name (typed in the menu, which
/// stays open), undo and redo, a version restored.
#[test]
fn the_history_menu() {
    let d = synthetic_roll("history-menu", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    h.state_mut().saving.autosave_delay = Duration::ZERO;
    settle(&mut h);
    let exposure = || By::new().role(Role::Slider).label("Exposure");
    let now = |h: &Harness<'_, App>| h.state().settings.roll.get("exposure").and_then(|v| v.as_float());
    let click = |h: &mut Harness<'_, App>, label: &str| {
        h.get_by_label(label).click();
        h.run_steps(3);
    };
    let open = |h: &mut Harness<'_, App>| {
        for _ in 0..2 {
            if h.query_by_label("Keep").is_none() {
                open_roll_menu(h, &d);
                h.get_by_label_contains("History").click();
                h.run_steps(3);
            }
        }
        assert!(h.query_by_label("Keep").is_some(), "the menu opens");
    };
    open(&mut h);
    // Its age is told too (`age`, tested alone: a slow run makes it "1 min ago").
    h.get_by_label("opened");
    // A change from elsewhere closes it.
    h.get_all(exposure()).next().unwrap().set_value_accesskit(1.5);
    h.run_steps(3);
    open(&mut h);
    let name = || By::new().role(Role::TextInput).label("Snapshot");
    h.get(name()).click();
    h.run_steps(2);
    h.get(name()).type_text("bright");
    h.run_steps(2);
    click(&mut h, "Keep");
    assert!(h.state().saving.snapshot_name.is_empty(), "{:?}", h.state().saving.snapshot_name);
    assert_eq!(plenka_roll::history::list(&d)[0].label, "bright");
    click(&mut h, "Undo");
    assert_eq!(now(&h), None);
    click(&mut h, "Redo");
    assert_eq!(now(&h), Some(1.5));
    h.get_all(exposure()).next().unwrap().set_value_accesskit(2.0);
    h.run_steps(3);
    // Restored from the menu: the newest version, the one named.
    open(&mut h);
    h.get_all_by_label("Restore").next().unwrap().click();
    h.run_steps(3);
    assert_eq!(now(&h), Some(1.5));
    assert!(h.query_by_label("Keep").is_none(), "closed");
    settle(&mut h);
}

#[test]
fn versions_named_and_dated() {
    for (label, shown) in [("opened", "opened"), ("mine", "mine"), ("export", "export"), ("before renumbering", "before renumbering"), ("before restore", "before restore"), ("before deleting frame 3", "before deleting frame 3"), ("before deleting frames 3 to 5", "before deleting frames 3 to 5")] {
        assert_eq!(history::automatic(label), shown);
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let ages: Vec<String> = [10, 300, 7200, 3 * 86400].iter().map(|s| history::age(now - s)).collect();
    assert_eq!(ages, ["just now", "5 min ago", "2 h ago", "3 days ago"]);
}

#[derive(Default)]
struct Storage(std::collections::HashMap<String, String>);

impl eframe::Storage for Storage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

/// A roll whose files do not read: told in the report, and the frame that
/// does not read marked; the top bar's Open, Recent and "?" menu; what is
/// remembered at exit.
#[test]
fn the_top_bar_the_report_and_broken_files() {
    let d = synthetic_roll("broken", 2);
    std::fs::write(d.join(FILE_NAME), "crop = [").unwrap();
    std::fs::write(d.join(plenka_roll::roll::FILE_NAME), "title = ").unwrap();
    std::fs::write(d.join("r-03.tiff"), b"not a tiff").unwrap();
    let other = synthetic_roll("other", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let log = h.state().log.join("\n");
    assert!(log.contains("the settings start from the defaults") && log.contains("the information starts empty"), "{log}");
    assert!(log.contains("frame 3: "), "{log}");
    assert!(h.state().frames[2].error.is_some());
    // The report, from the "?" menu: a window.
    h.get_by_label("?").click();
    h.run_steps(2);
    h.get_by_label_contains("Report (").click();
    h.run_steps(2);
    h.run_steps(4);
    assert!(h.state().report);
    h.get_by_label_contains("the settings start from the defaults");
    h.state_mut().report = false;
    h.run_steps(2);

    // The roll's menu, named by its folder: a folder that is not one,
    // then the other roll.
    open_roll_menu(&mut h, &d);
    h.state_mut().path_input = d.join("none/deeper").display().to_string();
    h.run_steps(1);
    h.get(By::new().role(Role::Button).label("Open")).click();
    h.run_steps(2);
    assert!(h.state().log.last().unwrap().ends_with("not a folder"));
    assert!(h.state().errors.last().unwrap().ends_with("not a folder"));
    h.get_by_label_contains("Error: ");
    h.state_mut().path_input = other.display().to_string();
    h.run_steps(1);
    h.get(By::new().role(Role::Button).label("Open")).click();
    h.run_steps(2);
    assert_eq!(h.state().dir.as_deref(), Some(other.as_path()));
    // The next scans go to the roll open.
    assert_eq!(h.state().scan.folder(), Some(other.as_path()));
    settle(&mut h);
    // Back through the rolls opened before, in the same menu.
    open_roll_menu(&mut h, &other);
    h.get_by_label("Recent");
    // Listed as the folder's real path (macOS: /private/var/…).
    let real = plain(d.canonicalize().unwrap());
    h.get_by_label(&real.display().to_string()).click();
    h.run_steps(2);
    assert_eq!(h.state().dir.as_deref(), Some(real.as_path()));
    settle(&mut h);

    // The "?" menu: the keys' help, a theme.
    h.get_by_label("?").click();
    h.run_steps(2);

    h.get_by_label("Keyboard and mouse F1").click();
    // A window takes a few frames to be laid out.
    h.run_steps(6);
    assert!(h.state().help);
    // Below the top bar, out of the way of its menus.
    assert!(h.get_by_label("Keyboard and mouse").rect().min.y > h.get_by_label("Undo").rect().max.y);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().help);
    // The gear: several set at once, it stays open.
    h.get_by_label("Preferences").click();
    h.run_steps(3);
    h.get_by_label("Light").click();
    h.run_steps(2);
    assert_eq!(h.state().theme, egui::ThemePreference::Light);
    h.get_by_label("Keep statistics");
    h.get_by_label("110 %").click();
    h.run_steps(4);
    assert_eq!((h.state().size, h.ctx.zoom_factor()), (110, 1.1));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    // By the keys too, from size to size; 100 % again.
    for (key, size) in [(egui::Key::Minus, 100), (egui::Key::Minus, 90), (egui::Key::Num0, 100)] {
        h.key_press_modifiers(egui::Modifiers::COMMAND, key);
        h.run_steps(3);
        assert_eq!(h.state().size, size);
    }
    (h.state_mut().size, h.state_mut().task) = (125, Task::Export);
    h.state_mut().thumb = 300.0;
    h.run_steps(3);
    // The Performance window, from the menu: the frames measured are
    // timed, by stage; Ctrl+Shift+P closes it (not Ctrl+P's preview).
    h.get_by_label("?").click();
    h.run_steps(2);
    h.get_by_label(&keys("Performance Ctrl+Shift+P")).click();
    h.run_steps(6);
    assert!(h.state().perf.open);
    h.get_by_label("Keep statistics");
    h.get_by_label("By stage");
    assert!(!h.get_all_by_label("measure").collect::<Vec<_>>().is_empty());
    h.get_by_label("Vector instructions:");
    h.get_by_label(plenka_filmscan::simd::level().name());
    // Its buttons: the summary copied, statistics kept (not in the tests:
    // no file), the times shown forgotten.
    h.get_by_label("Copy the summary").click();
    h.run_steps(2);
    h.get_by_label("Keep statistics").click();
    h.run_steps(2);
    assert!(!h.state().perf_stats_off);
    h.get_by_label("Clear").click();
    h.run_steps(4);
    // A job under way, with its Stop: a frame being measured again. The
    // jobs listed are the whole process's (other tests' too), the Stop on
    // the first of each kind: whichever it is, it stops this measuring.
    {
        let _job = plenka_roll::perf::job("measure", Some(99));
        h.state_mut().frames[0].remeasuring = true;
        for _ in 0..20 {
            h.run_steps(2);
            if h.state().measuring() == 0 {
                break;
            }
            if let Some(stop) = h.query_all(By::new().role(Role::Button).label_contains("measure frame")).next() {
                stop.click();
            }
        }
        assert_eq!(h.state().measuring(), 0);
        assert!(h.state().log.iter().any(|l| l == "Measuring stopped: 1 frames left"), "{:?}", h.state().log);
    }
    // The jobs shown by kind, then all (the buttons move as other tests
    // add records: clicked by name, not by place, until they take).
    let choose = |h: &mut Harness<'_, App>, label: &str, want: Option<&str>| {
        for _ in 0..20 {
            h.run_steps(2);
            if h.state().perf.kind.as_deref() == want {
                return;
            }
            if let Some(b) = h.query_all(By::new().role(Role::Button).label(label)).next() {
                b.click_accesskit();
            }
        }
        panic!("the jobs of {want:?} not shown");
    };
    choose(&mut h, "measure", Some("measure"));
    choose(&mut h, "All", None);
    // Each kind of work stopped from there (whether under way or not).
    for kind in ["measure", "preview", "view", "export", "ring"] {
        let _ = h.state().stoppable(kind);
        h.state_mut().stop_kind(kind);
    }
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::P);
    h.run_steps(2);
    assert!(!h.state().perf.open);
    assert_eq!(h.state().screen, Screen::Roll);

    h.state_mut().stops = crate::app::print::Stops::new(true, Some(2));
    let mut storage = Storage::default();
    eframe::App::save(h.state_mut(), &mut storage);
    let kept: Remembered = eframe::get_value(&storage, eframe::APP_KEY).unwrap();
    assert_eq!(kept.recent.first().map(PathBuf::as_path), Some(real.as_path()));
    assert_eq!(kept.theme, egui::ThemePreference::Light);
    assert_eq!((kept.size, kept.thumb), (Some(125), Some(300.0)));
    assert_eq!((kept.stops, kept.stop_step), (true, Some(2)));
}

/// A frame scanned out of focus is marked soft; the others are not.
#[test]
fn a_blurred_frame_is_soft() {
    let d = synthetic_roll("soft", 4);
    // Frame 2 blurred: a 5 x 5 box, three times.
    let path = d.join("r-02.tiff");
    let mut img = plenka_roll::tiff::read(&path).unwrap();
    let (w, h) = (img.width as usize, img.height as usize);
    let at = |data: &[u8], i: usize| u16::from_le_bytes([data[2 * i], data[2 * i + 1]]) as f32;
    for _ in 0..3 {
        let src = img.data.clone();
        for y in 2..h - 2 {
            for x in 2..w - 2 {
                for c in 0..3 {
                    let sum: f32 = (0..25).map(|k| at(&src, ((y + k / 5 - 2) * w + x + k % 5 - 2) * 3 + c)).sum();
                    let v = (sum / 25.0).round() as u16;
                    img.data[2 * ((y * w + x) * 3 + c)..][..2].copy_from_slice(&v.to_le_bytes());
                }
            }
        }
    }
    plenka_roll::tiff::write(std::fs::File::create(&path).unwrap(), &img).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let a = h.state();
    let median = a.focus_median();
    let shares: Vec<f32> = (0..4).map(|i| a.focus_of(i, median).expect("measured").1).collect();
    assert!(shares[1] < SOFT, "{shares:?}");
    assert!(shares.iter().enumerate().all(|(i, s)| i == 1 || *s >= SOFT), "{shares:?}");
    // Said in the frame's settings.
    h.state_mut().select(1);
    go(&mut h, Step::Frame);
    h.run_steps(2);
    assert!(h.query_all(By::new().label_contains("maybe soft: ")).count() == 1);
}

/// Where the slow filters run, in words: the filters the card runs faster,
/// or none.
#[test]
fn the_graphics_card_says_what_it_runs() {
    use crate::accel::State;
    assert_eq!(gpu_state_text(&State::On("Card".into(), vec!["guided", "deblur"])), "In use: Card (grain, deblur)");
    assert_eq!(gpu_state_text(&State::On("Card".into(), Vec::new())), "Card: not faster than the processor here, which works");
    assert_eq!(gpu_state_text(&State::Off), "The processor works");
    assert_eq!(gpu_state_text(&State::On("Card".into(), vec!["blur"])), "In use: Card (sharpening)");
    for (state, why) in [(State::NotBuilt, "Built without"), (State::OffByEnvironment, "Turned off by PLENKA_GPU"), (State::NoneFound, "No usable graphics card")] {
        let text = gpu_state_text(&state);
        assert!(text.starts_with(why) && text.ends_with(": the processor works"), "{text}");
    }
}

/// Errors and dusty frames are told by the frame's number, not its place.
#[test]
fn frames_are_told_by_their_numbers() {
    let d = synthetic_roll("told-numbers", 3);
    for (from, to) in [("r-01.tiff", "r-07.tiff"), ("r-02.tiff", "r-08.tiff"), ("r-03.tiff", "r-09.tiff")] {
        std::fs::rename(d.join(from), d.join(to)).unwrap();
    }
    std::fs::write(d.join("r-08.tiff"), b"not a scan").unwrap();
    let mut h = harness(d.clone(), false);
    wait(&mut h, "the damaged frame", |a| a.measuring() == 0 && !a.errors.is_empty());
    assert!(h.state().errors.iter().all(|e| e.starts_with("frame 8: ")), "{:?}", h.state().errors);
    let a = h.state_mut();
    let scans: Vec<PathBuf> = a.frames.iter().map(|f| f.path.clone()).collect();
    a.export = Some(Export { cancel: Default::default(), scans, pass: Pass::Render, at: 3, count: 3, made: Default::default(), done: None });
    a.exported(&[None, None, Some(Dirt::Infrared(50.0))]);
    assert!(a.log.iter().any(|l| l.starts_with("  frame 9 (r-09.tiff)")), "{:?}", a.log);
}

/// Changes that cannot be saved: opening another roll, or closing, asks.
#[test]
fn unsaved_changes_are_not_lost_unasked() {
    use super::super::quit::{Leaving, Quit};
    let (d, other) = (synthetic_roll("unsaved", 1), synthetic_roll("unsaved-other", 1));
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    // A folder in the file's place: it cannot be written.
    let file = d.join(FILE_NAME);
    let _ = std::fs::remove_file(&file);
    std::fs::create_dir_all(file.join("in the way")).unwrap();
    h.state_mut().set(None, "contrast", Some(toml::Value::Float(0.31)));
    h.state_mut().changed(None);
    let ctx = h.ctx.clone();
    h.state_mut().open(&ctx, &other);
    h.run_steps(2);
    assert_eq!((h.state().dir.as_deref(), &h.state().leaving), (Some(d.as_path()), &Some(Leaving::Open(other.to_path_buf()))));
    h.get_by_label("Save again").click();
    h.run_steps(2);
    assert!(h.state().leaving.is_some(), "still not saved");
    // The keys are not the roll's behind the question.
    h.state_mut().select(0);
    h.key_press(egui::Key::X);
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert!(!h.state().rejected(0) && h.state().delete.is_empty() && h.state().leaving.is_some());
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert!(h.state().leaving.is_none() && h.state().settings.roll.contains_key("contrast"));
    // The window closed.
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
    h.step();
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.clear();
    h.run_steps(2);
    assert_eq!((h.state().quit, &h.state().leaving), (Quit::No, &Some(Leaving::Quit)));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().leaving.is_none());
    // Written again: saved, then the other roll opens.
    h.state_mut().open(&ctx, &other);
    std::fs::remove_dir_all(&file).unwrap();
    h.run_steps(2);
    h.get_by_label("Save again").click();
    h.run_steps(2);
    assert_eq!((h.state().dir.as_deref(), h.state().leaving.is_none()), (Some(other.as_path()), true));
    assert!(std::fs::read_to_string(&file).unwrap().contains("0.31"));
    // Given up.
    std::fs::create_dir_all(other.join(FILE_NAME)).ok();
    h.state_mut().leaving = Some(Leaving::Quit);
    h.run_steps(2);
    h.get_by_label("Discard the changes").click();
    h.run_steps(2);
    assert_eq!(h.state().quit, Quit::Now);
}

/// Undo and redo say what changed and whose it is, or that nothing did.
#[test]
fn undo_says_what_it_does() {
    let d = synthetic_roll("undo-says", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let float = |v| Some(toml::Value::Float(v));
    let said = |h: &mut Harness<'_, App>, button: &str| {
        h.state_mut().toast = None;
        h.get_by_label(button).click();
        h.run_steps(3);
        h.state().toast.as_ref().map(|t| t.0.clone()).unwrap_or_default()
    };
    let step = |h: &mut Harness<'_, App>, set: &[(Option<u32>, &str, f64)]| {
        for &(n, key, v) in set {
            h.state_mut().set(n, key, float(v));
        }
        h.state_mut().changed(None);
        h.state_mut().save();
        h.run_steps(2);
    };
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert_eq!(h.state().toast.as_ref().map(|t| t.0.as_str()), Some("nothing to undo"));
    step(&mut h, &[(None, "contrast", 0.3)]);
    step(&mut h, &[(Some(1), "exposure", 0.5), (Some(2), "exposure", 0.5)]);
    step(&mut h, &[(None, "contrast", 0.1), (None, "clarity", 0.1), (None, "grain", 0.1), (Some(3), "vignette", 0.1)]);
    h.state_mut().info.file.set(Some(2), "note", "two");
    h.state_mut().save();
    h.run_steps(2);
    assert_eq!(said(&mut h, "Undo"), "undone: information");
    assert_eq!(said(&mut h, "Undo"), "undone: 4 settings, whole roll, frame 3");
    assert_eq!(said(&mut h, "Undo"), "undone: exposure, frames 1, 2");
    assert_eq!(said(&mut h, "Undo"), "undone: contrast, whole roll");
    assert_eq!(said(&mut h, "Redo"), "redone: contrast, whole roll");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Y);
    h.run_steps(2);
    assert_eq!(h.state().toast.as_ref().map(|t| t.0.as_str()), Some("redone: exposure, frames 1, 2"));
    settle(&mut h);
    // A frame deleted: its settings come back, not its scan.
    h.state_mut().delete_frames(&[1]);
    settle(&mut h);
    assert_eq!(said(&mut h, "Undo"), "undone: exposure, frame 2 (the scans deleted stay in the trash)");
    assert_eq!(h.state().frames.len(), 2);
    settle(&mut h);
}

/// The user's own files at the start: one not there is no failure, one that does not read is left
/// as it is, never written over, and told.
#[test]
fn the_user_s_files_at_the_start() {
    use plenka_roll::recipes::Recipes;
    let d = plenka_roll::testutil::tmp_dir("gui-user-files");
    let path = d.join("recipes.toml");
    let read = |p: anyhow::Result<PathBuf>| super::super::read_from::<Recipes>(p, "the recipes plenka comes with are used");
    assert_eq!(read(Ok(path.clone())), (Recipes::default(), Some(path.clone()), None));
    let mut mine = Recipes::default();
    mine.list.truncate(1);
    mine.default = vec![mine.list[0].name.clone()];
    mine.save(&path, None).unwrap();
    assert_eq!(read(Ok(path.clone())), (mine, Some(path.clone()), None));
    std::fs::write(&path, "recipe = 3 =").unwrap();
    let (got, place, told) = read(Ok(path.clone()));
    assert_eq!((got, place), (Recipes::default(), None), "nowhere to save");
    let told = told.unwrap();
    assert!(told.contains("recipes.toml") && told.ends_with("; the recipes plenka comes with are used, and the file is left as it is"), "{told}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "recipe = 3 =");
    assert!(read(Err(anyhow::anyhow!("no home"))).2.unwrap().starts_with("no home; "));
}

/// The guide opens in the browser, at the page of what is on the screen.
#[test]
fn the_guide_opens_at_its_page() {
    let d = synthetic_roll("guide", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let opened = |h: &mut Harness<'_, App>, label: &str| {
        // A window's is after the panel's.
        h.get_all_by_label(label).last().unwrap().click();
        for _ in 0..3 {
            h.step();
            let url = h.output().platform_output.commands.iter().find_map(|c| match c {
                egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
                _ => None,
            });
            if let Some(url) = url {
                h.run_steps(2);
                return url;
            }
        }
        panic!("{label}: nothing opened");
    };
    // The active setting's.
    h.state_mut().panel.active = "contrast";
    h.run_steps(2);
    let setting = opened(&mut h, "In the guide");
    h.get_by_label("?").click();
    h.run_steps(3);
    let first = opened(&mut h, "User guide");
    let ctx = h.ctx.clone();
    h.state_mut().ask_import(&ctx, Vec::new());
    h.run_steps(3);
    // No folder is chosen: nothing is added.
    for add in ["Add pictures…", "Add a folder…"] {
        h.get_by_label(add).click();
        h.run_steps(3);
        assert_eq!(h.state().importing.as_ref().unwrap().len(), 0);
    }
    let import = opened(&mut h, "In the guide");
    assert!(import.contains("importing"), "{import}");
    assert!(first.contains("introduction") && first.starts_with("https://"), "{first}");
    assert!(setting != first && setting.starts_with("https://"), "{setting}");
}

/// What a file held over the window would do is told before it is dropped.
#[test]
fn a_file_held_over_the_window() {
    let d = synthetic_roll("held-over", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let shapes = |h: &Harness<'_, App>| h.output().shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().starts_with("Drop a roll's folder"))).count();
    assert_eq!(shapes(&h), 0);
    h.input_mut().hovered_files.push(Default::default());
    h.step();
    assert_eq!(shapes(&h), 1);
    h.input_mut().hovered_files.clear();
    h.run_steps(2);
    assert_eq!((shapes(&h), h.state().dir.as_deref()), (0, Some(d.as_ref())));
}
