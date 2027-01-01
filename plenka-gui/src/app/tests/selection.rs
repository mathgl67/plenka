// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The frames of the sheet: their menu, several selected, deleted.

use super::*;

/// A frame's menu on the sheet (the right button): turned, copied
/// onto another, reset; a dusty frame told on its tile and in its panel.
#[test]
fn the_light_table_s_frame_menu_and_a_dusty_frame() {
    let d = synthetic_roll("frame-menu", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    let action = |h: &mut Harness<'_, App>, tile: &str, item: &str| {
        h.get_by_label(tile).click_secondary();
        h.run_steps(2);
        // The menu's, not the bar's over the table.
        h.get_all_by_label_contains(item).last().unwrap().click();
        h.run_steps(2);
    };
    action(&mut h, "r-01.tiff", "Turn right");
    assert_eq!(h.state().selected, Some(0));
    assert_eq!(h.state().settings.frames[&1].get("rotate").map(|v| v.to_string()), Some("\"90\"".into()));
    action(&mut h, "r-01.tiff", "Turn left");
    action(&mut h, "r-01.tiff", "Turn left");
    assert_eq!(h.state().settings.frames[&1].get("rotate").map(|v| v.to_string()), Some("\"270\"".into()));
    action(&mut h, "r-01.tiff", "Copy settings");
    assert_eq!(h.state().toast.as_ref().map(|t| t.0.as_str()), Some("frame 1's settings copied"));
    let copied = h.state().frame_settings_text(0);
    h.state_mut().select(1);
    h.event(egui::Event::Paste(copied));
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&2].get("rotate").map(|v| v.to_string()), Some("\"270\"".into()));
    action(&mut h, "r-02.tiff", "Reset frame settings");
    assert!(!h.state().settings.frames.contains_key(&2));
    action(&mut h, "r-02.tiff", "Paste settings");
    settle(&mut h);

    // Dusty: on its tile, and in its own panel.
    h.state_mut().frames[1].dirt = Some(plenka_roll::convert::Dirt::Infrared(5.0));
    h.state_mut().set(Some(2), "contrast", Some(toml::Value::Float(0.3)));
    h.state_mut().changed(Some(1));
    h.run_steps(2);
    go(&mut h, Step::Frame);
    h.run_steps(2);
    h.get_by_label_contains("dusty: ");
    h.get_by_label("Reset frame").click();
    h.run_steps(2);
    assert!(!h.state().settings.frames.contains_key(&2));
    settle(&mut h);
}

/// A frame deleted from the filmstrip: its scan and infrared pass gone,
/// its own settings and information removed, the next frame shown; the
/// Delete key asks too, and Cancel keeps the frame.
#[test]
fn a_frame_deleted() {
    let d = synthetic_roll("delete", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().set(Some(2), "contrast", Some(toml::Value::Float(0.3)));
    h.state_mut().set(Some(3), "contrast", Some(toml::Value::Float(0.2)));
    h.state_mut().info.file.set(Some(2), "note", "two");
    h.state_mut().info.file.set(Some(3), "note", "three");
    h.state_mut().changed(None);
    h.state_mut().select(1);
    h.state_mut().view.open = true;
    settle(&mut h);
    // An infrared pass (written now: it is not read).
    std::fs::write(d.join("r-02-ir.tiff"), b"").unwrap();
    h.get_by_label("r-02.tiff").click_secondary();
    h.run_steps(2);
    h.get_by_label_contains("Delete frame").click();
    h.run_steps(4);
    h.get_by_label_contains("Delete frame 2?");
    h.get_by_label("Move frame 2 to the trash").click();
    h.run_steps(2);
    let a = h.state();
    assert_eq!(a.frames.iter().map(|f| f.number).collect::<Vec<_>>(), [1, 3]);
    assert_eq!((a.selected, a.view.open), (Some(1), true));
    assert!(!d.join("r-02.tiff").exists() && !d.join("r-02-ir.tiff").exists() && d.join("r-03.tiff").exists());
    assert!(!a.settings.frames.contains_key(&2) && a.settings.frames.contains_key(&3));
    let settings = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
    assert!(!settings.frames.contains_key(&2) && settings.frames.contains_key(&3));
    let info = std::fs::read_to_string(d.join(plenka_roll::roll::FILE_NAME)).unwrap();
    assert!(!info.contains("two") && info.contains("three"), "{info}");
    // What it had is in the roll's history.
    let kept = plenka_roll::history::list(&d).into_iter().find(|v| v.label == "before deleting frame 2").expect("a version");
    let text = |name: &str| std::fs::read_to_string(kept.path.join(name)).unwrap();
    assert!(text(FILE_NAME).contains("[frames.2]") && text(plenka_roll::roll::FILE_NAME).contains("two"));
    assert!(a.log.iter().any(|l| l.ends_with("r-02-ir.tiff: moved to the trash")), "{:?}", a.log);
    settle(&mut h);
    assert!(h.state().frames.iter().all(|f| f.texture.is_some()));
    // The Delete key asks; Cancel keeps the frame.
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert_eq!(h.state().delete, [1]);
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert_eq!((h.state().delete.len(), h.state().frames.len()), (0, 2));
    assert!(d.join("r-03.tiff").exists());
    // Not while a frame is measured.
    let measured = h.state_mut().frames[1].measured.take();
    h.state_mut().delete_frames(&[1]);
    assert_eq!(h.state().frames.len(), 2);
    assert!(h.state().toast.as_ref().unwrap().0.starts_with("not while"));
    h.state_mut().frames[1].measured = measured;
    // A scan that cannot be removed: told, the frame kept.
    std::fs::remove_file(d.join("r-03.tiff")).unwrap();
    h.state_mut().delete_frames(&[1]);
    assert_eq!(h.state().frames.len(), 2);
    assert!(h.state().errors.last().unwrap().contains("r-03.tiff"), "{:?}", h.state().errors);
}

/// Frames selected with the mouse and the keys, on the sheet and the
/// filmstrip; Ctrl+A in a field left to its text.
#[test]
fn several_frames_selected() {
    use egui::{Key, Modifiers};
    let d = synthetic_roll("select", 5);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let click = |h: &mut Harness<'_, App>, n: usize, m: Modifiers| {
        h.get_by_label(&format!("r-0{n}.tiff")).click_modifiers(m);
        h.run_steps(2);
    };
    let press = |h: &mut Harness<'_, App>, m: Modifiers, k: Key| {
        h.key_press_modifiers(m, k);
        h.run_steps(2);
    };
    let now = |h: &Harness<'_, App>| (h.state().selected, h.state().selection());
    click(&mut h, 2, Modifiers::NONE);
    assert_eq!(now(&h), (Some(1), vec![1]));
    click(&mut h, 4, Modifiers::COMMAND);
    assert_eq!(now(&h), (Some(1), vec![1, 3]));
    h.get_by_label("2 of 5 selected");
    // The active one taken out: another takes its place.
    click(&mut h, 2, Modifiers::COMMAND);
    assert_eq!(now(&h), (Some(3), vec![3]));
    click(&mut h, 2, Modifiers::SHIFT);
    assert_eq!(now(&h), (Some(3), vec![1, 2, 3]));
    // The arrows go on from there.
    press(&mut h, Modifiers::SHIFT, Key::ArrowLeft);
    assert_eq!(now(&h), (Some(3), vec![0, 1, 2, 3]));
    press(&mut h, Modifiers::SHIFT, Key::End);
    assert_eq!(now(&h), (Some(3), vec![3, 4]));
    press(&mut h, Modifiers::NONE, Key::ArrowLeft);
    assert_eq!(now(&h), (Some(2), vec![2]));
    press(&mut h, Modifiers::COMMAND, Key::A);
    assert_eq!(now(&h), (Some(2), vec![0, 1, 2, 3, 4]));
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(now(&h), (Some(2), vec![2]));
    in_menu(&mut h, "Select", "Select all");
    assert_eq!(h.state().selection().len(), 5);
    // The last one taken out: none.
    click(&mut h, 1, Modifiers::NONE);
    click(&mut h, 1, Modifiers::COMMAND);
    assert_eq!(now(&h), (None, vec![]));
    // The Select menu: by a mark, inverted; none so: left as it is.
    h.state_mut().set(Some(3), "contrast", Some(toml::Value::Float(0.3)));
    h.state_mut().changed(None);
    let select = |h: &mut Harness<'_, App>, item: &str| {
        in_menu(h, "Select", item);
    };
    select(&mut h, "Frames with their own settings");
    assert_eq!(now(&h), (Some(2), vec![2]));
    // What sets it apart, in words; a rotation alone does not.
    h.state_mut().set(Some(3), "rotate", Some(toml::Value::String("90".into())));
    h.state_mut().set(Some(1), "rotate", Some(toml::Value::String("90".into())));
    h.state_mut().changed(None);
    h.run_steps(2);
    assert_eq!((h.state().apart_text(2).as_deref(), h.state().apart_text(0)), (Some("contrast +0.3, rotate 90°"), None));
    h.state_mut().set(Some(1), "rotate", None);
    h.state_mut().set(Some(3), "rotate", None);
    h.state_mut().changed(None);
    select(&mut h, "Dusty frames");
    assert_eq!(now(&h), (Some(2), vec![2]));
    select(&mut h, "Invert the selection");
    assert_eq!(now(&h).1, [0, 1, 3, 4]);
    // The right button keeps the selection it is in, else takes its frame.
    h.get_by_label("r-05.tiff").click_secondary();
    h.run_steps(2);
    h.get_by_label("4 frames selected");
    // The menu's keys: Escape closes it alone, the others do nothing.
    press(&mut h, Modifiers::NONE, Key::H);
    assert!(!h.state().settings.frames.contains_key(&1));
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.query_by_label("4 frames selected").is_none());
    assert_eq!(now(&h).1, [0, 1, 3, 4]);
    h.get_by_label("r-03.tiff").click_secondary();
    h.run_steps(2);
    assert_eq!(now(&h), (Some(2), vec![2]));
    press(&mut h, Modifiers::NONE, Key::Escape);
    // The filmstrip: the frame shown stays, and is never taken out alone.
    press(&mut h, Modifiers::NONE, Key::Enter);
    click(&mut h, 3, Modifiers::COMMAND);
    assert_eq!(now(&h), (Some(2), vec![2]));
    click(&mut h, 4, Modifiers::COMMAND);
    assert_eq!((now(&h), h.state().view.open), ((Some(2), vec![2, 3]), true));
    h.state_mut().close_view();
    h.run_steps(2);
    // In a field, Ctrl+A is its text's; what is typed is for both frames.
    h.state_mut().info.file.set(Some(4), "note", "four");
    h.get_by_label("Info").click();
    h.run_steps(2);
    let note = || By::new().role(Role::MultilineTextInput).label("Note");
    let notes = h.get_all(note()).count();
    assert!(notes >= 1);
    h.get_all(note()).last().unwrap().focus();
    h.run_steps(2);
    press(&mut h, Modifiers::COMMAND, Key::A);
    assert_eq!(now(&h).1, [2, 3]);
    h.get_all(note()).last().unwrap().type_text("both");
    h.run_steps(2);
    let info = &h.state().info.file;
    assert_eq!((info.text(Some(3), "note"), info.text(Some(4), "note"), info.text(Some(5), "note")), ("both".into(), "both".into(), String::new()));
}

/// What is done to the selected frames: a setting changed (only their
/// previews rendered again, one step to undo), pasted, reset, turned,
/// mirrored, deleted, one that can not be staying.
#[test]
fn several_frames_edited_and_deleted() {
    use egui::{Key, Modifiers};
    let d = synthetic_roll("group", 5);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    let own = |h: &Harness<'_, App>, n: u32, k: &str| h.state().settings.frames.get(&n).and_then(|t| t.get(k)).cloned();
    h.state_mut().set(Some(2), "picture", Some(toml::Value::String("1,1,20,10".into())));
    h.state_mut().setting_changed("picture", Some(1));
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().click(3, crate::app::selection::Click::Toggle);
    h.run_steps(1);
    h.state_mut().panel.active = "contrast";
    h.state_mut().save();
    let shown = |h: &Harness<'_, App>| h.state().frames.iter().map(|f| f.shown).collect::<Vec<_>>();
    let before = shown(&h);
    h.run_steps(2);
    h.get_by_label("each takes the change; frame 2's values");
    h.key_press(Key::PageUp);
    h.run_steps(2);
    settle(&mut h);
    let contrast = own(&h, 2, "contrast");
    assert!(contrast.is_some() && own(&h, 4, "contrast") == contrast);
    // The crop stays the one frame's.
    assert!(own(&h, 2, "picture").is_some() && own(&h, 4, "picture").is_none());
    let after = shown(&h);
    let again: Vec<usize> = (0..5).filter(|&i| after[i] != before[i]).collect();
    assert_eq!(again, [1, 3]);
    h.state_mut().save();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!((own(&h, 2, "contrast"), own(&h, 4, "contrast")), (None, None));
    // A value moved in the panel; the active setting back, though the active frame
    // has none.
    h.get_by_role_and_label(Role::Slider, "Exposure").set_value_accesskit(1.5);
    h.run_steps(2);
    assert!(own(&h, 2, "exposure").is_some() && own(&h, 4, "exposure") == own(&h, 2, "exposure"));
    h.state_mut().set(Some(2), "exposure", None);
    h.state_mut().panel.active = "exposure";
    h.key_press(Key::Backspace);
    h.run_steps(2);
    assert_eq!(own(&h, 4, "exposure"), None);
    // Pasted, mirrored, turned (each from its own), reset.
    h.event(egui::Event::Paste("rotate = \"90\"\n".into()));
    h.run_steps(2);
    let text = |s: &str| Some(toml::Value::String(s.into()));
    assert_eq!((own(&h, 2, "rotate"), own(&h, 4, "rotate")), (text("90"), text("90")));
    h.state_mut().set(Some(4), "rotate", text("180"));
    h.key_press(Key::R);
    h.key_press(Key::H);
    h.run_steps(2);
    assert_eq!((own(&h, 2, "rotate"), own(&h, 4, "rotate")), (text("180"), text("270")));
    assert_eq!((own(&h, 2, "mirror"), own(&h, 4, "mirror")), (Some(toml::Value::Boolean(true)), Some(toml::Value::Boolean(true))));
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::R);
    h.run_steps(2);
    assert!(own(&h, 2, "picture").is_some() && !h.state().settings.frames.contains_key(&4));
    assert_eq!(h.state().settings.frames[&2].len(), 1);
    settle(&mut h);
    // Deleted: 1, 2 and 4, but 2's scan can not be removed.
    h.state_mut().set(Some(5), "contrast", Some(toml::Value::Float(0.2)));
    h.state_mut().changed(None);
    h.state_mut().click(0, crate::app::selection::Click::Toggle);
    settle(&mut h);
    std::fs::remove_file(d.join("r-02.tiff")).unwrap();
    h.key_press(Key::Delete);
    h.run_steps(4);
    h.get_by_label("Delete 3 frames (1, 2, 4)?");
    h.get_by_label("Move 3 frames to the trash").click();
    h.run_steps(2);
    let a = h.state();
    assert_eq!(a.frames.iter().map(|f| f.number).collect::<Vec<_>>(), [2, 3, 5]);
    assert_eq!((a.selected, a.selection()), (Some(0), vec![0]));
    assert!(!d.join("r-01.tiff").exists() && !d.join("r-04.tiff").exists() && d.join("r-05.tiff").exists());
    assert!(a.settings.frames.contains_key(&2) && a.settings.frames.contains_key(&5));
    assert!(a.errors.last().unwrap().contains("r-02.tiff"), "{:?}", a.errors);
}

/// The bar over the sheet and the menu, on several frames.
#[test]
fn the_selection_s_bar_and_menu() {
    use egui::{Key, Modifiers};
    let d = synthetic_roll("bar", 4);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    let own = |h: &Harness<'_, App>, n: u32, k: &str| h.state().settings.frames.get(&n).and_then(|t| t.get(k)).map(|v| v.to_string());
    let button = |h: &mut Harness<'_, App>, label: &str| {
        h.get(By::new().role(Role::Button).label(label)).click();
        h.run_steps(2);
    };
    let toast = |h: &Harness<'_, App>| h.state().toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    // Nothing selected: nothing to act on.
    assert!(h.get(By::new().role(Role::Button).label("Turn left")).accesskit_node().is_disabled());
    h.get_by_label("4 frames");
    h.state_mut().select(1);
    h.key_press_modifiers(Modifiers::SHIFT, Key::Home);
    h.run_steps(2);
    assert_eq!(h.state().selection(), [0, 1]);
    button(&mut h, "Turn right");
    assert_eq!((own(&h, 1, "rotate"), own(&h, 2, "rotate"), own(&h, 3, "rotate")), (Some("\"90\"".into()), Some("\"90\"".into()), None));
    button(&mut h, "Turn left");
    assert_eq!((own(&h, 1, "rotate"), own(&h, 2, "rotate")), (Some("\"0\"".into()), Some("\"0\"".into())));
    // Mirrored alike, though one was already; then back.
    h.state_mut().set(Some(1), "mirror", Some(toml::Value::Boolean(true)));
    h.state_mut().resolve();
    button(&mut h, "Mirror");
    assert_eq!((own(&h, 1, "mirror"), own(&h, 2, "mirror")), (Some("true".into()), Some("true".into())));
    button(&mut h, "Mirror");
    assert_eq!((own(&h, 1, "mirror"), toast(&h).as_str()), (Some("false".into()), "2 frames not mirrored"));
    button(&mut h, "Reset settings");
    assert!(h.state().settings.frames.is_empty());
    button(&mut h, "Delete…");
    h.run_steps(2);
    h.get_by_label("Delete 2 frames (1, 2)?");
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert!(h.state().delete.is_empty() && h.state().frames.len() == 4);
    settle(&mut h);
    // A row down: the last frame, two frames a row.
    h.state_mut().thumb = 440.0;
    h.state_mut().select(1);
    h.run_steps(3);
    assert_eq!(h.state().columns, 2);
    // The rows are full: the last frame of one ends where the panel begins.
    let (end, panel) = (h.get_by_label("r-02.tiff").rect().right(), h.get_by_label("Histogram").rect().left());
    assert!(panel - end < 25.0 && end < panel, "{end} {panel}");
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    h.run_steps(2);
    assert_eq!(h.state().selection(), [1, 2, 3]);
    // The menu, on them all.
    h.state_mut().thumb = 220.0;
    h.state_mut().select(1);
    h.state_mut().extend_to(2);
    h.run_steps(3);
    let menu = |h: &mut Harness<'_, App>, tile: &str, item: &str| {
        h.get_by_label(tile).click_secondary();
        h.run_steps(2);
        h.get_all_by_label_contains(item).last().unwrap().click();
        h.run_steps(2);
    };
    menu(&mut h, "r-03.tiff", "Export 2 frames");
    wait(&mut h, "the export", |a| a.export.as_ref().is_some_and(|e| e.done.is_some()));
    assert_eq!(h.state().export.as_ref().unwrap().done, Some(Ok(())));
    let mut written: Vec<String> = std::fs::read_dir(d.join("tiff")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    written.sort();
    assert_eq!(written.len(), 2);
    assert!(written[0].ends_with("-02.tiff") && written[1].ends_with("-03.tiff"), "{written:?}");
    h.run_steps(2);
    menu(&mut h, "r-03.tiff", "Delete 2 frames…");
    assert_eq!(h.state().delete, [1, 2]);
    h.state_mut().delete.clear();
    h.run_steps(2);
    menu(&mut h, "r-01.tiff", "Select all");
    assert_eq!(h.state().selection().len(), 4);
    // Another roll: nothing selected, nothing left of the selection.
    h.key_press_modifiers(Modifiers::SHIFT, Key::End);
    h.run_steps(2);
    assert!(h.state().reach.is_some());
    let ctx = h.ctx.clone();
    h.state_mut().open(&ctx, &d);
    assert!(h.state().selection().is_empty() && h.state().reach.is_none());
    settle(&mut h);
}

/// What changes the active frame's own settings changes the others'
/// selected: a section reset, the ring, the pipette, the signature; never
/// where their pictures are.
#[test]
fn every_way_to_set_the_selected_frames() {
    let d = synthetic_roll("group-ways", 3);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 2600.0));
    settle(&mut h);
    let own = |h: &Harness<'_, App>, n: u32, k: &str| h.state().settings.frames.get(&n).and_then(|t| t.get(k)).cloned();
    let float = |v: f64| Some(toml::Value::Float(v));
    for (n, angle) in [(1, 1.0), (2, 2.0)] {
        h.state_mut().set(Some(n), "angle", float(angle));
        h.state_mut().set(Some(n), "mirror", Some(toml::Value::Boolean(true)));
    }
    h.state_mut().changed(None);
    h.state_mut().select(0);
    h.state_mut().extend_to(1);
    go(&mut h, Step::Frame);
    settle(&mut h);
    // The active frame's angle goes with its section, frame 2's stays.
    h.get_by_label("reset Geometry").click();
    h.run_steps(2);
    assert_eq!((own(&h, 1, "angle"), own(&h, 1, "mirror")), (None, None));
    assert_eq!((own(&h, 2, "angle"), own(&h, 2, "mirror")), (float(2.0), None));
    // Neither does the active setting's reset take it.
    h.state_mut().set(Some(1), "angle", float(1.0));
    h.state_mut().panel.active = "angle";
    h.state_mut().reset_active();
    assert_eq!((own(&h, 1, "angle"), own(&h, 2, "angle")), (None, float(2.0)));
    settle(&mut h);
    // Set back on the active frame, which had none: on the other too.
    h.state_mut().set(Some(2), "contrast", float(0.3));
    let before = h.state().settings.frames.get(&1).cloned().unwrap_or_default();
    let changed = h.state_mut().spread(0, &before, Some("contrast"));
    assert_eq!((changed, own(&h, 2, "contrast")), (work::Which::Frames([0, 1].into()), None));
    // The ring and the pipette, in the frame view.
    h.state_mut().open_view();
    settle(&mut h);
    h.get(By::new().role(Role::Button).label("Variants")).click();
    ring_rendered(&mut h);
    h.state_mut().view.ring.mode = ring::Mode::Tone;
    ring_rendered(&mut h);
    h.get_by_label_contains("Darker, more contrast").click();
    h.run_steps(3);
    assert!(own(&h, 1, "exposure").is_some() && own(&h, 1, "contrast").is_some());
    assert_eq!((own(&h, 2, "exposure"), own(&h, 2, "contrast")), (own(&h, 1, "exposure"), own(&h, 1, "contrast")));
    assert!(h.state().toast.as_ref().unwrap().0.starts_with("frames 1, 2: "));
    ring_rendered(&mut h);
    h.get(By::new().role(Role::Button).label("Variants")).click();
    settle(&mut h);
    let pick = views::Pick { aim: crate::app::views::Aim::Black, frame: Some(1) };
    h.state_mut().pick_at(0, work::Orient::default(), (0.5, 0.5), pick);
    assert!(own(&h, 1, "black-point").is_some() && own(&h, 2, "black-point") == own(&h, 1, "black-point"));
    settle(&mut h);
    // The signature, at the Export step.
    h.state_mut().close_view();
    go(&mut h, Step::Export);
    h.run_steps(3);
    h.get(By::new().role(Role::ComboBox).label("Signature")).click();
    h.run_steps(3);
    h.get(By::new().role(Role::Button).label("no signature")).click();
    h.run_steps(3);
    let none = Some(toml::Value::String("none".into()));
    assert_eq!((own(&h, 1, "signature"), own(&h, 2, "signature"), own(&h, 3, "signature")), (none.clone(), none, None));
    // Frame 3, not selected, was left alone all along.
    assert!(!h.state().settings.frames.contains_key(&3));
}

/// Only the frames changed are measured again; a render stopped by a newer
/// one has its frames rendered by it.
#[test]
fn only_what_changed_is_done_again() {
    let d = synthetic_roll("which", 4);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let measured = |h: &Harness<'_, App>| h.state().frames.iter().map(|f| f.measured.clone().unwrap()).collect::<Vec<_>>();
    let before = measured(&h);
    for n in [1, 3] {
        h.state_mut().set(Some(n), "deskew", Some(toml::Value::String("none".into())));
    }
    h.state_mut().setting_changed_in("deskew", work::Which::Frames([0, 2].into()));
    settle(&mut h);
    let same: Vec<bool> = before.iter().zip(measured(&h)).map(|(a, b)| std::sync::Arc::ptr_eq(a, &b)).collect();
    assert_eq!(same, [false, true, false, true]);
    // Frame 1's render under way when frame 2 changes.
    let before: Vec<u64> = h.state().frames.iter().map(|f| f.shown).collect();
    assert_eq!(h.state().work.launched, None);
    h.state_mut().work.launched = Some(work::Which::from(Some(0)));
    h.state_mut().changed(Some(1));
    settle(&mut h);
    let again: Vec<bool> = h.state().frames.iter().zip(&before).map(|(f, b)| f.shown > *b).collect();
    assert_eq!((again, h.state().work.launched.clone()), (vec![true, true, false, false], None));
    // All of them with any: all.
    let mut which = Some(work::Which::from(Some(1)));
    work::Which::All.added_to(&mut which);
    assert_eq!(which, Some(work::Which::All));
}

/// Escape leaves one frame selected, then none; so does a click beside the
/// frames, unless a key is held.
#[test]
fn the_selection_emptied() {
    let d = synthetic_roll("no-selection", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().extend_to(2);
    h.run_steps(2);
    for left in [vec![0], vec![], vec![]] {
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        assert_eq!(h.state().selection(), left);
    }
    h.state_mut().select(1);
    h.run_steps(2);
    let beside = egui::pos2(500.0, 880.0);
    let click = |h: &mut Harness<'_, App>, modifiers| {
        h.event(egui::Event::PointerMoved(beside));
        h.run_steps(1);
        for pressed in [true, false] {
            h.event_modifiers(egui::Event::PointerButton { pos: beside, button: egui::PointerButton::Primary, pressed, modifiers }, modifiers);
        }
        h.run_steps(2);
    };
    click(&mut h, egui::Modifiers::SHIFT);
    assert_eq!(h.state().selection(), [1]);
    click(&mut h, egui::Modifiers::NONE);
    assert_eq!(h.state().selection(), [0usize; 0]);
    // A frame clicked is selected still.
    h.get_by_label("r-02.tiff").click();
    h.run_steps(2);
    assert_eq!(h.state().selection(), [1]);
}

/// Several frames selected take the settings; one alone leaves them to the
/// roll. V is kept for what it was pressed on, each place apart.
#[test]
fn the_settings_go_to_the_frames_selected() {
    use egui::{Key, Modifiers};
    let d = synthetic_roll("target", 4);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let press = |h: &mut Harness<'_, App>, m, key| {
        // On the sheet, Escape stops the work under way first.
        if key == Key::Escape {
            settle(h);
        }
        h.key_press_modifiers(m, key);
        h.run_steps(3);
    };
    let target = |h: &Harness<'_, App>| h.state().panel.target;
    let said = |h: &Harness<'_, App>| h.state().toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    h.state_mut().panel.active = "contrast";
    h.get_by_label("r-01.tiff").click();
    h.run_steps(3);
    // One frame selected: its own; none, the roll's.
    assert_eq!(target(&h), Target::Frame);
    h.get_by_label("Frame 1 alone");
    let before = h.state().settings.roll.clone();
    press(&mut h, Modifiers::NONE, Key::PageUp);
    assert!(said(&h).ends_with("(frame 1)") && h.state().settings.roll == before, "{}", said(&h));
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!((target(&h), h.state().selected), (Target::Roll, None));
    press(&mut h, Modifiers::NONE, Key::PageUp);
    assert!(said(&h).ends_with("(whole roll)"), "{}", said(&h));
    let roll = h.state().settings.roll.clone();
    h.get_by_label("r-01.tiff").click();
    h.run_steps(3);
    // Three frames: theirs, the roll left alone.
    h.get_by_label("r-03.tiff").click_modifiers(Modifiers::SHIFT);
    h.run_steps(3);
    assert_eq!(target(&h), Target::Frame);
    press(&mut h, Modifiers::NONE, Key::PageUp);
    assert!(said(&h).ends_with("(3 frames)"), "{}", said(&h));
    assert_eq!((&h.state().settings.roll, h.state().settings.frames.keys().copied().collect::<Vec<_>>()), (&roll, vec![1, 2, 3]));
    // Said over them; in the frame view too.
    press(&mut h, Modifiers::SHIFT, Key::ArrowRight);
    h.get_by_label("Frames 1-4");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!((target(&h), h.state().view.open, h.state().selection().len()), (Target::Frame, true, 4));
    press(&mut h, Modifiers::NONE, Key::Escape);
    // One, then several again.
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!((target(&h), h.state().selection().len()), (Target::Frame, 1));
    press(&mut h, Modifiers::COMMAND, Key::A);
    assert_eq!(target(&h), Target::Frame);
    press(&mut h, Modifiers::NONE, Key::Escape);
    // The frame view: the frame's, with a tool and after it; on the sheet
    // still, while it is selected.
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert_eq!(target(&h), Target::Frame);
    for masking in [true, false] {
        press(&mut h, Modifiers::NONE, Key::M);
        assert_eq!((target(&h), h.state().masking()), (Target::Frame, masking));
    }
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!((target(&h), h.state().view.open), (Target::Frame, false));
    // Several, then "Whole roll": none selected, the roll's.
    press(&mut h, Modifiers::COMMAND, Key::A);
    assert_eq!(target(&h), Target::Frame);
    h.get_by_label("Whole roll").click();
    h.run_steps(3);
    assert_eq!((target(&h), h.state().selected), (Target::Roll, None));
    settle(&mut h);
}

/// The frames stay where they are when one is selected, in the smallest window
/// as in a wide one: a double-click falls twice on the same.
#[test]
fn selecting_a_frame_moves_nothing() {
    for lang in [crate::i18n::Lang::En, crate::i18n::Lang::Fr] {
        for width in [960.0, 1150.0, 1400.0] {
            for tab in [Task::Settings, Task::Export] {
                let d = synthetic_roll("still", 3);
                let mut h = harness_sized(d.clone(), false, egui::vec2(width, 800.0));
                settle(&mut h);
                crate::i18n::set(lang);
                h.state_mut().task = tab;
                h.run_steps(3);
                let at = |h: &Harness<'_, App>| h.get_by_label("r-02.tiff").rect();
                let before = at(&h);
                // Two rows of the bar at most.
                assert!(before.top() < 110.0, "{lang:?}, {width}, {tab:?}: {before}");
                h.state_mut().select(1);
                h.run_steps(3);
                assert_eq!(at(&h), before, "{lang:?}, {width}, {tab:?}");
                h.state_mut().select_all();
                h.run_steps(3);
                assert_eq!(at(&h), before, "{lang:?}, {width}, {tab:?}, all");
                crate::i18n::set(crate::i18n::Lang::En);
            }
        }
    }
}

/// The frame's menu opens it large, the others selected staying so, and
/// mirrors it.
#[test]
fn a_frame_opened_and_mirrored_from_its_menu() {
    let d = synthetic_roll("menu-open", 3);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1000.0));
    settle(&mut h);
    let choose = |h: &mut Harness<'_, App>, frame: &str, item: &str| {
        h.get_by_label(frame).click_secondary();
        h.run_steps(3);
        // The menu's, its key with it, not the bar's.
        h.get_all_by_label_contains(item).last().unwrap().click();
        h.run_steps(3);
    };
    choose(&mut h, "r-02.tiff", "Mirror");
    assert_eq!(h.state().settings.frames[&2]["mirror"], toml::Value::Boolean(true));
    h.state_mut().select_all();
    h.run_steps(2);
    choose(&mut h, "r-03.tiff", "Frame");
    assert_eq!((h.state().view.open, h.state().selected, h.state().selection()), (true, Some(2), vec![0, 1, 2]));
}

/// Rejected and left out of the analysis from a frame's menu; told in its line.
#[test]
fn a_frame_rejected_and_left_out_from_its_menu() {
    let d = synthetic_roll("menu-reject", 3);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    let action = |h: &mut Harness<'_, App>, item: &str| {
        h.get_by_label("r-02.tiff").click_secondary();
        h.run_steps(3);
        h.get_all_by_label_contains(item).last().unwrap().click();
        h.run_steps(3);
        settle(h);
    };
    action(&mut h, "Leave out of the roll's analysis");
    assert!(h.state().uncounted(1) && !h.state().uncounted(0));
    go(&mut h, Step::Frame);
    h.get_by_label("not counted");
    go(&mut h, Step::Sheet);
    action(&mut h, "Count in the roll again");
    assert!(!h.state().uncounted(1));
    action(&mut h, "Reject");
    assert!(h.state().rejected(1));
    h.state_mut().select_none();
    h.state_mut().select_marked(crate::app::selection::Marked::Rejected);
    assert_eq!(h.state().selection(), [1]);
    action(&mut h, "No longer rejected");
    assert!(!h.state().rejected(1));
}
