// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The user's files changed outside plenka while it is open.

use super::*;
use crate::app::by_hand::File;
use plenka_roll::config::UserFile;
use plenka_roll::recipes::Recipes;
use plenka_roll::testutil::{tmp_dir, TmpDir};

/// A roll open, its user's recipes, signatures, borders, presets and curves in
/// a folder of their own.
fn open(name: &str) -> (Harness<'static, App>, TmpDir, TmpDir) {
    let (roll, conf) = (synthetic_roll(name, 1), tmp_dir(&format!("gui-conf-{name}")));
    let mut h = harness(roll.to_path_buf(), false);
    settle(&mut h);
    let a = h.state_mut();
    a.reciping.window.path = Some(conf.join("recipes.toml"));
    a.signing.window.path = Some(conf.join("signatures.toml"));
    a.bordering.path = Some(conf.join("borders.toml"));
    a.presetting.window.path = Some(conf.join("presets.toml"));
    a.curves_path = Some(conf.join("curves.toml"));
    (h, roll, conf)
}

fn read(conf: &TmpDir, name: &str) -> String {
    std::fs::read_to_string(conf.join(name)).unwrap_or_default()
}

/// `text` added at the end of a file, by hand.
fn add(conf: &TmpDir, name: &str, text: &str) {
    std::fs::write(conf.join(name), read(conf, name) + text).unwrap();
}

/// The first recipe's quality changed in the interface.
fn quality(h: &mut Harness<'_, App>, quality: u8) {
    let mut r = h.state().library.recipes.clone();
    r.list[1].quality = quality;
    h.state_mut().recipes_changed(r);
    h.run_steps(3);
}

/// The window left, `change` made, the window come back to.
fn away(h: &mut Harness<'_, App>, change: impl FnOnce()) {
    h.input_mut().focused = false;
    h.run_steps(2);
    change();
    h.input_mut().focused = true;
    h.run_steps(2);
}

const TITLE: &str = "recipes.toml was changed outside plenka";
const MINE: &str = "\n[mine]\nfolder = \"mine\"\n";

/// A recipe added by hand, then one changed here: asked, nothing written.
/// Cancelled (Escape), asked again at the next change; replaced, the file is
/// what is here; read again, what is in the file.
#[test]
fn a_change_by_hand_is_asked_about() {
    let (mut h, _roll, conf) = open("by-hand");
    quality(&mut h, 80);
    quality(&mut h, 81);
    assert!(h.query_by_label(TITLE).is_none() && read(&conf, "recipes.toml").contains("81"));
    add(&conf, "recipes.toml", MINE);
    let there = read(&conf, "recipes.toml");
    quality(&mut h, 82);
    h.get_by_label(TITLE);
    assert_eq!(read(&conf, "recipes.toml"), there);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_label(TITLE).is_none());
    assert_eq!((h.state().library.recipes.list[1].quality, read(&conf, "recipes.toml")), (82, there.clone()));
    assert!(h.state().reciping.window.error.as_ref().unwrap().contains("changed since"));
    // What waits is not lost by leaving and coming back.
    away(&mut h, || {});
    assert_eq!(h.state().library.recipes.list[1].quality, 82);
    // Enter loses nothing: it cancels too.
    quality(&mut h, 83);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.query_by_label(TITLE).is_none());
    assert_eq!((h.state().library.recipes.list[1].quality, read(&conf, "recipes.toml")), (83, there.clone()));
    // Read again.
    quality(&mut h, 84);
    h.get_by_label("Read the file again").click();
    h.run_steps(3);
    assert_eq!(read(&conf, "recipes.toml"), there);
    let r = h.state().library.recipes.clone();
    assert!(r.get("mine").is_some() && r.list[1].quality == 81 && h.state().reciping.window.error.is_none());
    // Saved without a question from there.
    quality(&mut h, 84);
    assert!(h.query_by_label(TITLE).is_none() && read(&conf, "recipes.toml").contains("84"));
    // Replaced.
    std::fs::write(conf.join("recipes.toml"), &there).unwrap();
    quality(&mut h, 85);
    h.get_by_label("Replace the file").click();
    h.run_steps(3);
    assert!(Recipes::load(&conf.join("recipes.toml")).unwrap().same(&h.state().library.recipes));
    assert_eq!(h.state().library.recipes.list[1].quality, 85);
    assert!(h.state().errors.is_empty() && h.state().reciping.window.error.is_none());
}

/// The file gone, or broken, while it is asked about: made of what is here;
/// left as it is, and said.
#[test]
fn a_file_gone_or_broken_while_asked_about() {
    let (mut h, _roll, conf) = open("by-hand-gone");
    let path = conf.join("recipes.toml");
    for (k, answer) in ["Read the file again", "Replace the file"].into_iter().enumerate() {
        quality(&mut h, 70);
        add(&conf, "recipes.toml", MINE);
        quality(&mut h, 71);
        std::fs::write(&path, "[a\n").unwrap();
        h.get_by_label(answer).click();
        h.run_steps(3);
        assert_eq!(read(&conf, "recipes.toml"), "[a\n", "{answer}");
        assert_eq!((h.state().library.recipes.list[1].quality, h.state().errors.len()), (71, k + 1), "{answer}");
        std::fs::remove_file(&path).unwrap();
    }
    quality(&mut h, 72);
    add(&conf, "recipes.toml", MINE);
    quality(&mut h, 73);
    std::fs::remove_file(&path).unwrap();
    h.get_by_label("Read the file again").click();
    h.run_steps(3);
    assert!(read(&conf, "recipes.toml").contains("73"));
}

/// A signature renamed, that a recipe names, both files changed: two
/// questions, one after the other.
#[test]
fn two_files_are_asked_about_in_turn() {
    let (mut h, _roll, conf) = open("by-hand-two");
    let mut s = h.state().library.signatures.clone();
    s.list = vec![plenka_roll::signatures::Signature::new("proof")];
    h.state_mut().signatures_changed(s.clone());
    let mut r = h.state().library.recipes.clone();
    r.list[0].signature = Some("proof".into());
    h.state_mut().recipes_changed(r);
    add(&conf, "recipes.toml", MINE);
    add(&conf, "signatures.toml", "\n[mine]\ntext = \"x\"\n");
    s.list[0].name = "final".into();
    h.state_mut().signatures_changed(s);
    h.state_mut().signature_renamed("proof", Some("final"));
    h.run_steps(3);
    assert!(h.query_by_label(TITLE).is_none());
    h.get_by_label("signatures.toml was changed outside plenka");
    h.get_by_label("Replace the file").click();
    h.run_steps(3);
    h.get_by_label(TITLE);
    h.get_by_label("Replace the file").click();
    h.run_steps(3);
    assert!(h.state().by_hand.asked.is_empty());
    assert!(read(&conf, "signatures.toml").contains("[final]") && read(&conf, "recipes.toml").contains("\"final\""));
}

/// A preset and a curve kept under a name, their files changed by hand: both
/// changes stay, nothing asked.
#[test]
fn one_more_is_added_to_what_was_changed_by_hand() {
    let (mut h, _roll, conf) = open("by-hand-added");
    h.state_mut().set(None, "contrast", Some(toml::Value::Float(0.1)));
    h.state_mut().set(None, "curve", Some(toml::Value::String("0.3:0.2".into())));
    h.state_mut().resolve();
    std::fs::write(conf.join("presets.toml"), "# mine\n[Zinc]\ncontrast = 0.3\n").unwrap();
    std::fs::write(conf.join("curves.toml"), "# mine\n[curves]\nzinc = \"0.4:0.3\"\n").unwrap();
    h.state_mut().draft_preset();
    h.state_mut().presetting.draft.as_mut().unwrap().name = "Tin".into();
    h.run_steps(3);
    h.get(By::new().role(Role::Button).label("Save")).click();
    h.run_steps(3);
    let presets = read(&conf, "presets.toml");
    assert!(["# mine", "[Zinc]", "[Tin]"].iter().all(|t| presets.contains(t)), "{presets}");
    h.state_mut().panel.curve_name = Some("tin".into());
    h.run_steps(3);
    h.get(By::new().role(Role::Button).label("Save")).click();
    h.run_steps(3);
    let curves = read(&conf, "curves.toml");
    assert!(["# mine", "zinc = ", "tin = "].iter().all(|t| curves.contains(t)), "{curves}");
    assert!(h.state().by_hand.asked.is_empty());
    // Not the preset's own change alone: one that waits is asked about.
    h.state_mut().presets.list.clear();
    h.state_mut().store(File::Presets, Some("does not do".into()));
    add(&conf, "presets.toml", "\n[Lead]\ncontrast = 0.4\n");
    h.state_mut().draft_preset();
    h.state_mut().presetting.draft.as_mut().unwrap().name = "Iron".into();
    h.run_steps(3);
    h.get(By::new().role(Role::Button).label("Save")).click();
    h.run_steps(3);
    h.get_by_label("presets.toml was changed outside plenka");
    h.get_by_label("Read the file again").click();
    h.run_steps(3);
    // The one being saved is still there, to save again.
    h.get(By::new().role(Role::Button).label("Save")).click();
    h.run_steps(3);
    let presets = read(&conf, "presets.toml");
    assert!(["[Zinc]", "[Tin]", "[Lead]", "[Iron]"].iter().all(|t| presets.contains(t)), "{presets}");
}

/// The window come back to: what was changed is read again, and said; not
/// over a name being typed; one that does not read is told once in the report,
/// what was read before staying in use.
#[test]
fn files_are_read_again_when_plenka_is_come_back_to() {
    let (mut h, _roll, conf) = open("by-hand-back");
    quality(&mut h, 80);
    away(&mut h, || {
        add(&conf, "recipes.toml", MINE);
        std::fs::write(conf.join("borders.toml"), "[thin]\nwidth = 2\n").unwrap();
    });
    assert!(h.state().library.recipes.get("mine").is_some());
    assert_eq!(h.state().library.borders.list.len(), 1);
    assert_eq!(h.state().toast.as_ref().unwrap().0, "changed outside plenka, read again: recipes.toml, borders.toml");
    h.state_mut().toast = None;
    away(&mut h, || add(&conf, "recipes.toml", "# a comment\n"));
    assert!(h.state().toast.is_none());
    h.state_mut().reciping.window.typing = Some(("mine".into(), "min".into()));
    away(&mut h, || add(&conf, "recipes.toml", "\n[more]\nfolder = \"more\"\n"));
    assert!(h.state().library.recipes.get("more").is_none());
    h.state_mut().reciping.window.typing = None;
    let lines = |h: &Harness<'_, App>| h.state().log.iter().filter(|l| l.contains("stays in use")).count();
    let mut first = true;
    h.state_mut().toast = None;
    for _ in 0..2 {
        away(&mut h, || add(&conf, "recipes.toml", "[a\n"));
        assert_eq!((lines(&h), h.state().library.recipes.list.len()), (1, 4));
        // Said when it is found, once.
        assert_eq!(h.state_mut().toast.take().is_some_and(|t| t.0.ends_with("(see the report): recipes.toml")), first);
        first = false;
    }
    assert!(!h.state_mut().catch_up(File::Curves));
    // A picture given by its path, which the file writes otherwise: saved, it
    // does not wait. The last one shown, gone from the file: the one before.
    let mut s = h.state().library.signatures.clone();
    s.list = vec![plenka_roll::signatures::Signature::new("one"), plenka_roll::signatures::Signature { image: Some(conf.join("logo.png")), ..plenka_roll::signatures::Signature::new("two") }];
    h.state_mut().signatures_changed(s);
    h.state_mut().signing.window.shown = 1;
    away(&mut h, || std::fs::write(conf.join("signatures.toml"), "[mine]\ntext = \"x\"\n").unwrap());
    assert_eq!((h.state().library.signatures.names(), h.state().signing.window.shown), (vec!["mine".to_string()], 0));
}

/// Asked about while a text is typed: the letters that follow go in the text,
/// not to the question's buttons; it comes once the field is left.
#[test]
fn the_question_waits_for_the_end_of_what_is_typed() {
    let (mut h, _roll, conf) = open("by-hand-typing");
    h.set_size(egui::vec2(1500.0, 1500.0));
    let mut s = h.state().library.signatures.clone();
    s.list = vec![plenka_roll::signatures::Signature::new("proof")];
    h.state_mut().signatures_changed(s);
    add(&conf, "signatures.toml", "\n[mine]\ntext = \"x\"\n");
    let there = read(&conf, "signatures.toml");
    h.state_mut().signing.window.open = true;
    h.run_steps(4);
    let field = || By::new().role(Role::MultilineTextInput).label("Text");
    h.get(field()).focus();
    h.get(field()).type_text("a");
    h.run_steps(3);
    // As typed: to whatever has the keyboard, Space being a key too.
    h.key_down(egui::Key::Space);
    h.event(egui::Event::Text(" ".into()));
    h.run_steps(1);
    h.key_up(egui::Key::Space);
    h.run_steps(2);
    h.event(egui::Event::Text("b".into()));
    h.run_steps(2);
    let text = h.state().library.signatures.list[0].text.clone();
    assert!(text.contains("a b"), "{text:?}");
    assert!(h.query_by_label("signatures.toml was changed outside plenka").is_none());
    h.get_by_label_contains("changed since plenka read it");
    // The field left.
    h.get(By::new().role(Role::TextInput).label("Name")).focus();
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    h.get_by_label("signatures.toml was changed outside plenka");
    assert_eq!(read(&conf, "signatures.toml"), there);
}

/// What waited is saved with a preset added: nothing waits any more, the file
/// is read again when plenka is come back to.
#[test]
fn a_preset_added_saves_what_waited() {
    let (mut h, _roll, conf) = open("by-hand-waited");
    h.state_mut().set(None, "contrast", Some(toml::Value::Float(0.1)));
    h.state_mut().resolve();
    h.state_mut().store(File::Presets, Some("does not do".into()));
    h.state_mut().draft_preset();
    h.state_mut().presetting.draft.as_mut().unwrap().name = "Tin".into();
    h.run_steps(3);
    h.get(By::new().role(Role::Button).label("Save")).click();
    h.run_steps(3);
    assert!(h.state().presetting.window.error.is_none());
    away(&mut h, || add(&conf, "presets.toml", "\n[Lead]\ncontrast = 0.4\n"));
    assert!(h.state().presets.get("Lead").is_some());
}
