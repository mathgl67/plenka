// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The presets: laid on the roll or on frames, saved, managed.

use super::*;
use crate::app::selection::Click;
use plenka_roll::presets::Preset;

fn preset(name: &str, settings: &str) -> Preset {
    Preset { name: name.into(), settings: table(settings) }
}

fn table(text: &str) -> toml::Table {
    text.parse().unwrap()
}

/// The roll's settings, but those its test roll comes with.
fn of_roll(h: &Harness<'_, App>) -> toml::Table {
    let mut t = h.state().settings.roll.clone();
    t.retain(|k, _| !["crop", "rotate"].contains(&k));
    t
}

fn button(name: &str) -> By<'_> {
    By::new().role(Role::Button).label(name)
}

/// Click `name` in the Presets menu.
fn choose(h: &mut Harness<'_, App>, name: &str) {
    h.get(button("Presets")).click();
    h.run_steps(3);
    h.get_by_label(name).click();
    h.run_steps(3);
}

fn toast(h: &Harness<'_, App>) -> String {
    h.state().toast.as_ref().map(|t| t.0.clone()).unwrap_or_default()
}

fn undo(h: &mut Harness<'_, App>) {
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(3);
}

fn type_name(h: &mut Harness<'_, App>, text: &str) {
    let name = || By::new().role(Role::TextInput).label("Name");
    h.get(name()).focus();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.key_press(egui::Key::Backspace);
    h.run_steps(2);
    h.get(name()).type_text(text);
    h.run_steps(2);
}

/// On the whole roll: its settings alone change, in one step for undo; what
/// was changed just before stays; the frames' own values too, and are told.
#[test]
fn a_preset_on_the_whole_roll() {
    let d = synthetic_roll("preset-roll", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let a = h.state_mut();
    a.presets.list = vec![preset("Mine", "contrast = 0.3\nfilm-gamma = 0.7")];
    a.saving.autosave_delay = Duration::from_secs(3600);
    a.set(Some(2), "contrast", Some(toml::Value::Float(-0.1)));
    a.set(None, "grain", Some(toml::Value::Float(0.2)));
    a.changed(None);
    choose(&mut h, "Mine");
    assert_eq!(of_roll(&h), table("grain = 0.2\ncontrast = 0.3\nfilm-gamma = 0.7"));
    assert_eq!(h.state().settings.frames[&2], table("contrast = -0.1"));
    assert_eq!(toast(&h), "“Mine” on the whole roll; own values kept: frames 2");
    assert!(!std::fs::read_to_string(d.join("plenka.toml")).unwrap().contains("Mine"));
    // In force: ticked in the menu.
    h.get(button("Presets")).click();
    h.run_steps(3);
    assert_eq!(h.get_by_label("Mine").accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    undo(&mut h);
    assert_eq!(of_roll(&h), table("grain = 0.2"));
    settle(&mut h);
}

/// On the frames selected: what they have of their own stays (the picture,
/// the masks…), the roll's settings are left aside and told; one undo.
#[test]
fn a_preset_on_the_frames_selected() {
    let d = synthetic_roll("preset-frames", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let own = "picture = \"0,0,3,3\"\nreject = true\nzone = \"gradient:0,0,1,1;exposure=1\"";
    let a = h.state_mut();
    a.presets.list = vec![preset("Mine", "contrast = 0.3\nfilm-gamma = 0.7"), preset("Film", "film-gamma = 0.7")];
    a.settings.frames.insert(1, table(own));
    a.changed(None);
    a.save();
    a.select(0);
    a.click(2, Click::Toggle);
    h.run_steps(3);
    assert_eq!(h.state().panel.target, Target::Frame);
    choose(&mut h, "Mine");
    let with = |own: &str| table(&format!("{own}\ncontrast = 0.3"));
    // But for the analysis kept with a tone.
    let frames = |h: &Harness<'_, App>| {
        let mut f = h.state().settings.frames.clone();
        f.values_mut().for_each(|t| drop(t.remove(plenka_roll::settings_file::REFERENCE)));
        f
    };
    assert_eq!(frames(&h), [(1, with(own)), (3, with(""))].into());
    assert!(of_roll(&h).is_empty());
    assert_eq!(toast(&h), "“Mine” on 2 frames; not used here: film gamma");
    undo(&mut h);
    assert_eq!(frames(&h), [(1, table(own))].into());
    // Nothing of it is a frame's: told, nothing changes.
    let steps = h.state().saving.undo.len();
    choose(&mut h, "Film");
    assert_eq!((toast(&h), h.state().saving.undo.len()), ("“Film” sets nothing here: film gamma".into(), steps));
    // One frame alone.
    h.state_mut().select(1);
    go(&mut h, Step::Frame);
    h.run_steps(2);
    choose(&mut h, "Mine");
    assert_eq!((toast(&h), &frames(&h)[&2]), ("“Mine” on frame 2; not used here: film gamma".into(), &table("contrast = 0.3")));
    settle(&mut h);
}

/// What the film has no use for is not set.
#[test]
fn color_is_left_aside_on_black_and_white() {
    let d = bw_roll("preset-bw", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().presets.list = vec![preset("Mine", "contrast = 0.3\nsaturation = 0.2")];
    choose(&mut h, "Mine");
    assert_eq!(of_roll(&h), table("contrast = 0.3"));
    assert_eq!(toast(&h), "“Mine” on the whole roll; not used here: saturation");
    settle(&mut h);
}

/// The settings shown saved as a preset: those of one film unticked, a name
/// taken replaces only by its button, Escape saves nothing.
#[test]
fn settings_are_saved_as_a_preset() {
    let d = synthetic_roll("preset-save", 2);
    let conf = plenka_roll::testutil::tmp_dir("preset-conf");
    let path = conf.join("presets.toml");
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().presetting.window.path = Some(path.clone());
    // Nothing changed yet.
    choose(&mut h, "Save these settings…");
    h.get_by_label_contains("No setting a preset can keep");
    h.get(button("Close")).click();
    h.run_steps(2);
    assert!(h.state().presetting.draft.is_none());
    let a = h.state_mut();
    a.settings.roll = table("contrast = 0.3\nexposure = 1.0\nmirror = true");
    a.settings.frames.insert(1, table("contrast = 0.4\nclarity = 0.2\nangle = 2.0"));
    a.changed(None);
    a.select(0);
    a.open_view();
    h.run_steps(2);
    choose(&mut h, "Save these settings…");
    assert!(h.get(button("Save")).accesskit_node().is_disabled());
    // The name has the keyboard: the letters are no shortcuts.
    type_name(&mut h, "Mine");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let saved = |h: &Harness<'_, App>| h.state().presets.get("Mine").map(|p| p.settings.clone());
    assert_eq!(saved(&h), Some(table("contrast = 0.4\nclarity = 0.2")));
    assert!(h.state().presetting.draft.is_none());
    assert_eq!(plenka_roll::presets::Presets::load(&path).unwrap(), h.state().presets);
    // Again, another choice: Enter does not replace, the button does.
    choose(&mut h, "Save these settings…");
    h.get(By::new().role(Role::CheckBox).label("clarity 0.2")).click();
    h.get(By::new().role(Role::CheckBox).label("exposure +1")).click();
    type_name(&mut h, "Mine");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.state().presetting.draft.is_some());
    h.get(button("Replace")).click();
    h.run_steps(3);
    assert_eq!(saved(&h), Some(table("contrast = 0.4\nexposure = 1.0")));
    // The file cannot be written: told, nothing kept, the window stays.
    h.state_mut().presetting.window.path = Some(d.join("plenka.toml/presets.toml"));
    h.state_mut().save();
    let before = h.state().presets.clone();
    choose(&mut h, "Save these settings…");
    type_name(&mut h, "Other");
    h.get(button("Save")).click();
    h.run_steps(3);
    assert!(h.state().presetting.draft.is_some());
    assert_eq!(h.state().presets, before);
    h.get(button("Cancel")).click();
    h.run_steps(3);
    assert!(h.state().presetting.draft.is_none());
    // Escape: once out of the field, once out of the window.
    choose(&mut h, "Save these settings…");
    for _ in 0..2 {
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
    }
    assert!(h.state().presetting.draft.is_none());
    settle(&mut h);
}

/// The window: renamed, copied, a setting taken out, removed and put back,
/// each saved; Add makes one of the settings shown.
#[test]
fn presets_are_managed() {
    let d = synthetic_roll("preset-manage", 1);
    let conf = plenka_roll::testutil::tmp_dir("preset-manage-conf");
    let path = conf.join("presets.toml");
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let a = h.state_mut();
    a.presetting.window.path = Some(path.clone());
    a.presets.list = vec![preset("One", "contrast = 0.3\ngrain = 0.2"), preset("Two", "clarity = 0.1")];
    choose(&mut h, "Manage presets…");
    let names = |h: &Harness<'_, App>| h.state().presets.list.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    type_name(&mut h, "Two");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(names(&h), ["One", "Two"]);
    h.get_by_label_contains("a preset is already named Two");
    type_name(&mut h, "First");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(names(&h), ["First", "Two"]);
    h.get(button("Remove grain")).click();
    h.run_steps(3);
    assert_eq!(h.state().presets.list[0].settings, table("contrast = 0.3"));
    // Its last one stays.
    assert!(h.get(button("Remove contrast")).accesskit_node().is_disabled());
    h.get(button("Duplicate First")).click();
    h.run_steps(3);
    assert_eq!(names(&h), ["First", "First 2", "Two"]);
    h.get(button("Remove First 2")).click();
    h.run_steps(3);
    assert_eq!(names(&h), ["First", "Two"]);
    h.get(button("Put back")).click();
    h.run_steps(3);
    assert_eq!(names(&h), ["First", "First 2", "Two"]);
    assert_eq!(plenka_roll::presets::Presets::load(&path).unwrap(), h.state().presets);
    h.get(button("Add")).click();
    h.run_steps(3);
    assert!(h.state().presetting.draft.is_some() && !h.state().presetting.window.open);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    // None left: said.
    h.state_mut().presets.list.clear();
    h.state_mut().presetting.window.open = true;
    h.run_steps(3);
    h.get_by_label_contains("No presets yet");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!h.state().presetting.window.open);
}

/// One that changes what the frames are measured by measures them again; a
/// file that did not read is told before a preset is saved, and after.
#[test]
fn measured_again_and_not_saved() {
    let d = synthetic_roll("preset-measure", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().infrared = true;
    h.state_mut().lay_preset(&preset("Tone", "contrast = 0.1"));
    assert!(h.state().work.remeasure.is_none());
    h.state_mut().lay_preset(&preset("Clean", "contrast = 0.2\nice-threshold = 0.05"));
    assert!(h.state().work.remeasure.is_some());
    settle(&mut h);
    choose(&mut h, "Save these settings…");
    h.get_by_label_contains("the presets' file did not read");
    type_name(&mut h, "Mine");
    h.get(button("Save")).click();
    h.run_steps(3);
    assert_eq!(toast(&h), "preset “Mine” kept until plenka is closed");
    assert!(h.state().presets.get("Mine").is_some());
}
