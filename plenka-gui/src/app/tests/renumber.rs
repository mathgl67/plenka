// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The frames renumbered, from the window.

use super::*;
use crate::app::renumber::Way;
use std::collections::BTreeMap;

/// What each scan of the roll holds, by its number.
fn scans(d: &Path) -> BTreeMap<u32, Vec<u8>> {
    plenka_roll::files::roll_scans(d).into_iter().map(|(n, p)| (n, std::fs::read(p).unwrap())).collect()
}

fn numbers(h: &Harness<'_, App>) -> Vec<u32> {
    h.state().frames.iter().map(|f| f.number).collect()
}

fn click(h: &mut Harness<'_, App>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

/// Renumber…, in the menu of the roll.
fn ask(h: &mut Harness<'_, App>) {
    let name = h.state().dir.as_ref().unwrap().file_name().unwrap().to_string_lossy().into_owned();
    h.get(By::new().role(Role::Button).label(&name)).click();
    h.run_steps(2);
    click(h, "Renumber…");
}

/// The roll the other way round: the files, the settings, the information
/// and the pictures shown follow; Undo and Redo do it back and again.
#[test]
fn a_roll_renumbered_backwards() {
    let d = synthetic_roll("renumber", 4);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().set(Some(1), "contrast", Some(toml::Value::Float(0.3)));
    h.state_mut().info.file.set(Some(1), "note", "one");
    h.state_mut().changed(None);
    h.state_mut().select(0);
    settle(&mut h);
    let before = scans(&d);
    let measured: Vec<_> = h.state().frames.iter().map(|f| f.measured.clone().unwrap()).collect();
    ask(&mut h);
    assert!(h.state().front || h.state().renumbering.is_some());
    // One frame selected: the roll is meant.
    assert!(!h.state().renumbering.as_ref().unwrap().part);
    click(&mut h, "Renumber 4 frames");
    assert!(h.state().renumbering.is_none() && h.state().errors.is_empty(), "{:?}", h.state().errors);
    let backwards = |h: &Harness<'_, App>| {
        let a = h.state();
        let now = scans(&d);
        assert_eq!(numbers(h), [1, 2, 3, 4]);
        assert!((1..=4).all(|n| now[&n] == before[&(5 - n)]));
        assert!((0..4).all(|i| Arc::ptr_eq(a.frames[i].measured.as_ref().unwrap(), &measured[3 - i])), "not measured again");
        assert!(a.settings.frames[&4].contains_key("contrast") && !a.settings.frames.contains_key(&1));
        assert_eq!((a.info.file.text(Some(4), "note"), a.selected), ("one".into(), Some(3)));
    };
    backwards(&h);
    settle(&mut h);
    let kept = plenka_roll::history::list(&d);
    assert!(kept.iter().any(|v| v.label == "before renumbering"));
    // Undone, then what was before it too; redone.
    let ctx = h.ctx.clone();
    h.state_mut().undo(&ctx);
    assert_eq!(h.state().toast.as_ref().unwrap().0, "undone: the frames' numbers");
    assert_eq!((scans(&d) == before, h.state().selected), (true, Some(0)));
    h.state_mut().undo(&ctx);
    assert!(!h.state().settings.frames.contains_key(&1));
    h.state_mut().redo(&ctx);
    h.state_mut().redo(&ctx);
    backwards(&h);
    settle(&mut h);
    // A version from before it, for the frames as they are now.
    let old = kept.iter().find(|v| v.label == "before renumbering").unwrap();
    h.state_mut().set(Some(4), "contrast", None);
    h.state_mut().restore(&ctx, old);
    backwards(&h);
}

/// Some frames, by hand: what will not do is told and cannot be done; the
/// frame view and its frame stay.
#[test]
fn some_frames_renumbered_by_hand() {
    let d = synthetic_roll("renumber-hand", 4);
    std::fs::create_dir(d.join("tiff")).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let done = h.state().export_outputs().unwrap()[0][0].path.clone();
    std::fs::create_dir_all(done.parent().unwrap()).unwrap();
    std::fs::write(&done, "an earlier export").unwrap();
    h.state_mut().select(1);
    h.state_mut().extend_to(2);
    h.state_mut().view.open = true;
    settle(&mut h);
    h.state_mut().ask_renumber();
    h.run_steps(3);
    assert!(h.state().renumbering.as_ref().unwrap().part);
    click(&mut h, "Renumber 2 frames");
    assert!(h.state().view.open);
    settle(&mut h);
    // By strip: these scans do not know. From a number that is taken.
    h.state_mut().ask_renumber();
    h.run_steps(2);
    assert!(h.get_by_label("Strip by strip").accesskit_node().is_disabled());
    // On from the first one selected: nothing to change yet.
    click(&mut h, "From a number");
    h.get_by_label("Every frame has this number already");
    h.state_mut().renumbering.as_mut().unwrap().first = 1;
    h.run_steps(2);
    // The cells of a row are level.
    let tops = [2, 3].map(|n| h.get(By::new().role(Role::Label).label(&format!("{n} ›"))).rect().center().y);
    assert!((tops[0] - tops[1]).abs() < 0.5, "{tops:?}");
    click(&mut h, "By hand");
    h.get_by_label_contains("Two frames would have the number 1");
    // Typed: frame 3 as 9, then nothing.
    let field = |h: &mut Harness<'_, App>, n: u32, text: &str| {
        h.get(By::new().role(Role::TextInput).label(&format!("{n} ›"))).focus();
        h.run_steps(1);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run_steps(1);
        h.event(if text.is_empty() { egui::Event::Key { key: egui::Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() } } else { egui::Event::Text(text.into()) });
        h.run_steps(2);
    };
    field(&mut h, 2, "");
    h.get_by_label("Frame 2 needs a number, 1 or more");
    assert!(h.get(By::new().role(Role::Button).label("Renumber the frames")).accesskit_node().is_disabled());
    field(&mut h, 2, "2");
    field(&mut h, 3, "9");
    click(&mut h, "Then show the Export tab");
    click(&mut h, "Renumber 1 frame");
    assert_eq!(numbers(&h), [1, 2, 4, 9]);
    assert!(h.state().tab == Tab::Export && d.join("r-09.tiff").exists());
    assert_eq!(std::fs::read_to_string(&done).unwrap(), "an earlier export");
    settle(&mut h);
    // Escape and Cancel change nothing.
    for close in [true, false] {
        h.state_mut().ask_renumber();
        h.run_steps(2);
        if close { h.key_press(egui::Key::Escape) } else { h.get_by_label("Cancel").click() }
        h.run_steps(3);
        assert!(h.state().renumbering.is_none());
        assert_eq!(numbers(&h), [1, 2, 4, 9]);
    }
    // A frame deleted since: Undo still takes the number back.
    h.state_mut().delete_frames(&[0]);
    settle(&mut h);
    let ctx = h.ctx.clone();
    h.state_mut().undo(&ctx);
    if h.state().toast.as_ref().unwrap().0 != "undone: the frames' numbers" {
        // The deletion's own step came first.
        h.state_mut().undo(&ctx);
    }
    assert_eq!(numbers(&h), [2, 3, 4]);
}

/// Strip by strip where the strips are known, given up for frames whose strips
/// are not; a number typed over another way leaves the others as shown.
#[test]
fn strips_then_typed_over() {
    let d = synthetic_roll("renumber-strips", 4);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let before = scans(&d);
    h.state_mut().select(0);
    h.state_mut().extend_to(1);
    h.state_mut().ask_renumber();
    // As the scans of two strips of two frames would say; the selection's not.
    let asking = h.state_mut().renumbering.as_mut().unwrap();
    (asking.part, asking.strips[0]) = (false, Ok(BTreeMap::from([(1, 2), (2, 1), (3, 4), (4, 3)])));
    h.run_steps(2);
    click(&mut h, "Strip by strip");
    h.get_by_label("Renumber 4 frames");
    h.state_mut().renumbering.as_mut().unwrap().part = true;
    h.run_steps(2);
    assert_eq!(h.state().renumbering.as_ref().unwrap().way, Way::Reversed);
    h.state_mut().renumbering.as_mut().unwrap().part = false;
    h.run_steps(2);
    click(&mut h, "Strip by strip");
    h.get(By::new().role(Role::TextInput).label("4 ›")).focus();
    h.run_steps(1);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.event(egui::Event::Text("8".into()));
    h.run_steps(2);
    assert_eq!(h.state().renumbering.as_ref().unwrap().way, Way::Typed);
    click(&mut h, "Renumber 4 frames");
    let now = scans(&d);
    assert_eq!(now.keys().copied().collect::<Vec<_>>(), [1, 2, 4, 8]);
    assert!([(1, 2), (2, 1), (3, 4), (4, 8)].iter().all(|(a, b)| before[a] == now[b]));
}

/// Refused: nothing changes, the step stays; one cut short is ended when the
/// roll is opened.
#[test]
fn a_renumbering_refused_or_cut_short() {
    let d = synthetic_roll("renumber-refused", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let how = plenka_roll::renumber::Renumbering::new(&[1, 2, 3], &BTreeMap::from([(1, 7)])).unwrap();
    std::fs::write(d.join("r-07-ir.tiff"), "x").unwrap();
    let before = scans(&d);
    let ctx = h.ctx.clone();
    assert!(!h.state_mut().renumber(&ctx, &how));
    assert!(h.state().errors.last().unwrap().contains("r-07-ir.tiff"), "{:?}", h.state().errors);
    assert_eq!((scans(&d), numbers(&h)), (before, vec![1, 2, 3]));
    // Not while a frame is measured, by its button nor otherwise.
    let measured = h.state_mut().frames[1].measured.take();
    assert!(!h.state_mut().renumber(&ctx, &how));
    h.state_mut().ask_renumber();
    assert!(h.state().renumbering.is_none());
    h.state_mut().frames[1].measured = measured;
    // Cut short with every scan out of its name.
    std::fs::remove_file(d.join("r-07-ir.tiff")).unwrap();
    std::fs::write(d.join(".plenka/renumbering.toml"), "moves = \"1=3,3=1\"\nframes = \"1,2,3\"\nstep = \"out\"\nbefore = 0\nfiles = [[\"r-01.tiff\", \"r-03.tiff\"], [\"r-03.tiff\", \"r-01.tiff\"]]\n").unwrap();
    std::fs::rename(d.join("r-01.tiff"), d.join(".r-03.tiff.renumbering")).unwrap();
    h.state_mut().open_folder(&ctx, &d);
    assert_eq!(numbers(&h), [1, 2, 3]);
    assert!(h.state().log.iter().any(|l| l.contains("cut short was ended")) && !d.join(".plenka/renumbering.toml").exists());
    // One that cannot be read is told.
    std::fs::write(d.join(".plenka/renumbering.toml"), "x").unwrap();
    h.state_mut().open_folder(&ctx, &d);
    assert!(h.state().errors.last().unwrap().contains("cut short"));
    // Half done and not to be ended: the files' settings are those edited, not
    // the ones from before.
    settle(&mut h);
    std::fs::write(d.join("plenka.toml"), "exposure = 0.75\n").unwrap();
    assert!(!h.state_mut().renumber(&ctx, &how));
    assert_eq!(h.state().settings.roll.get("exposure").and_then(|v| v.as_float()), Some(0.75));
}

/// Pictures of the window (ignored), as `shots` makes them.
#[test]
#[ignore]
fn renumber_shots() {
    use crate::i18n::{set, Lang};
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/plenka-gui-shots");
    let d = synthetic_roll("renumber-shots", 14);
    for (size, name) in [((1400.0, 900.0), "renumber"), ((900.0, 600.0), "renumber-small")] {
        let mut h = harness_sized(d.clone(), true, egui::Vec2::from(size));
        settle(&mut h);
        h.state_mut().select(1);
        h.state_mut().extend_to(6);
        h.state_mut().ask_renumber();
        h.state_mut().renumbering.as_mut().unwrap().part = false;
        for step in ["", "-part", "-wrong"] {
            let a = h.state_mut().renumbering.as_mut().unwrap();
            a.part = !step.is_empty();
            if step == "-wrong" {
                a.way = Way::From;
            }
            for (lang, folder) in [(Lang::En, "en"), (Lang::Fr, "fr")] {
                std::fs::create_dir_all(out.join(folder)).unwrap();
                set(lang);
                h.run_steps(3);
                h.render().expect("rendered").save(out.join(folder).join(format!("{name}{step}.png"))).unwrap();
            }
            set(Lang::En);
        }
    }
}
