// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The keys' window (F1), the keys changed there, and what can be done where.

use super::*;
use crate::app::views::Tool;
use crate::keymap::{self, Act, ENTRIES};
use egui::{Key, Modifiers};
use plenka_roll::config::UserFile;
use plenka_roll::keys::Keys;

/// The sheet of a roll, its keys' window open on all that is `looked` for.
fn window(name: &str, looked: &str) -> (impl Drop, Harness<'static, App>) {
    let d = synthetic_roll(name, 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().keys_path = Some(d.join("keys.toml"));
    press(&mut h, Modifiers::NONE, Key::F1);
    h.run_steps(4);
    look(&mut h, looked);
    (d, h)
}

fn look(h: &mut Harness<'_, App>, looked: &str) {
    h.state_mut().keys.filter = looked.into();
    h.run_steps(2);
}

fn press(h: &mut Harness<'_, App>, m: Modifiers, k: Key) {
    h.key_press_modifiers(m, k);
    h.run_steps(2);
}

fn click(h: &mut Harness<'_, App>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(2);
}

fn saved(h: &Harness<'_, App>) -> Keys {
    Keys::read(h.state().keys_path.as_ref().unwrap()).unwrap()
}

/// C for the crop becomes K: saved, told by the column's button, done by K
/// alone; then back, by undo and by the dot.
#[test]
fn a_key_is_changed_in_the_window() {
    let (_d, mut h) = window("keys-changed", "");
    // The field has the keyboard: what is typed acts on nothing behind.
    h.event(egui::Event::Text("outline to drag".into()));
    h.run_steps(3);
    assert_eq!(h.state().keys.filter, "outline to drag");
    let row = h.get_by_label("Change the key of Crop: C").rect();
    click(&mut h, "Change the key of Crop: C");
    assert!(h.query_by_label("Press a key…").is_some());
    press(&mut h, Modifiers::NONE, Key::K);
    // Nothing moved.
    assert_eq!(h.get_by_label("Change the key of Crop: K").rect().center().y, row.center().y);
    assert_eq!(saved(&h).get("crop"), Some(&["K".to_string()][..]));
    assert!(!h.state().view.open && h.state().help);
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().help && h.state().keys.filter.is_empty(), "first, what is looked for");
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(!h.state().help);
    h.state_mut().select(0);
    h.run_steps(2);
    press(&mut h, Modifiers::NONE, Key::C);
    assert!(!h.state().view.open);
    press(&mut h, Modifiers::NONE, Key::K);
    assert!(h.state().view.has(Tool::Crop));
    press(&mut h, Modifiers::NONE, Key::K);
    assert!(!h.state().view.has(Tool::Crop));
    // The dot; then undone, and done again.
    press(&mut h, Modifiers::NONE, Key::F1);
    look(&mut h, "outline to drag");
    click(&mut h, "reset Crop");
    h.get_by_label("Change the key of Crop: C");
    assert_eq!(saved(&h).get("crop"), None);
    h.ctx.memory_mut(|m| m.focused().inspect(|&f| m.surrender_focus(f)));
    press(&mut h, Modifiers::COMMAND, Key::Z);
    h.get_by_label("Change the key of Crop: K");
    assert_eq!(saved(&h).get("crop"), Some(&["K".to_string()][..]));
}

/// A key another action has: told, kept from it, or taken. Escape puts nothing
/// but the change down; what cannot be given says why.
#[test]
fn a_key_that_is_taken_is_asked() {
    let (_d, mut h) = window("keys-taken", "outline to drag");
    let ask = |h: &mut Harness<'_, App>| {
        click(h, "Change the key of Crop: C");
        press(h, Modifiers::NONE, Key::M);
        h.get_by_label_contains("M is already: ");
    };
    ask(&mut h);
    click(&mut h, "Cancel");
    h.get_by_label("Change the key of Crop: C");
    assert!(h.state().user_keys.actions().next().is_none());
    ask(&mut h);
    click(&mut h, "Replace");
    h.get_by_label("Change the key of Crop: M");
    assert_eq!(keymap::keys_of(Act::Masks), "");
    // Given back to the crop, the masks have theirs again.
    click(&mut h, "reset Crop");
    assert_eq!((keymap::keys_of(Act::Crop), keymap::keys_of(Act::Masks)), ("C".into(), "M".into()));
    click(&mut h, "Change the key of Crop: C");
    press(&mut h, Modifiers::NONE, Key::Tab);
    h.get_by_label_contains("Not this one: ");
    // Another can be pressed.
    h.get_by_label("Press a key…");
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().help && h.query_by_label("Press a key…").is_none());
    assert_eq!(h.state().keys.filter, "outline to drag");
}

/// A key more, one taken away, all given back once asked.
#[test]
fn keys_are_added_removed_and_all_reset() {
    let (_d, mut h) = window("keys-all", "outline to drag");
    click(&mut h, "Another key for Crop");
    press(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::K);
    assert_eq!(saved(&h).get("crop"), Some(&["C".to_string(), "Ctrl+Shift+K".to_string()][..]));
    click(&mut h, "Remove the key C of Crop");
    click(&mut h, &format!("Remove the key {} of Crop", keys("Ctrl+Shift+K")));
    assert_eq!(saved(&h).get("crop"), Some(&[][..]));
    h.get_by_label("Give a key to Crop");
    look(&mut h, "");
    click(&mut h, "Changed (1)");
    h.get_by_label("Give a key to Crop");
    click(&mut h, "Reset all the keys…");
    h.run_steps(3);
    click(&mut h, "Reset them");
    assert!(saved(&h).actions().next().is_none());
    h.get_by_label("Changed (0)");
    assert_eq!(keymap::keys_of(Act::Crop), "C");
    // The window's, not the bar's behind.
    h.get_all_by_label("Undo").last().unwrap().click();
    h.run_steps(2);
    assert_eq!(keymap::keys_of(Act::Crop), "");
}

/// A letter given to what acts everywhere is still typed in a text.
#[test]
fn a_letter_is_still_typed() {
    let d = synthetic_roll("keys-typed", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().user_keys.set("sheet", vec!["L".into()]);
    h.state_mut().use_keys();
    go(&mut h, Step::Information);
    h.run_steps(3);
    h.get_by_label("Number").focus();
    h.run_steps(2);
    press(&mut h, Modifiers::NONE, Key::L);
    assert_eq!(h.state().step(), Step::Information);
    h.ctx.memory_mut(|m| m.focused().inspect(|&f| m.surrender_focus(f)));
    press(&mut h, Modifiers::NONE, Key::L);
    assert_eq!(h.state().step(), Step::Sheet);
}

/// Each screen and tool: what is said possible is taken when it is asked.
#[test]
fn what_can_be_done_is_done() {
    let d = synthetic_roll("keys-can", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    type Put = fn(&mut App);
    let frame: Put = |a| {
        a.select(0);
        a.open_view();
    };
    let places: [(&str, Put); 13] = [
        ("sheet", |_| {}),
        ("sheet, a frame", |a| a.select(0)),
        ("frame", frame),
        ("crop", |a| a.view.tool = Tool::Crop),
        ("lines", |a| (a.view.tool, a.view.crop.lines) = (Tool::Crop, true)),
        ("masks", |a| a.view.tool = Tool::Masks),
        ("retouch", |a| a.view.tool = Tool::Retouch),
        ("print", |a| a.view.tool = Tool::Print),
        ("variants", |a| a.view.tool = Tool::Ring),
        ("negative", |a| a.view.look.scan = true),
        ("information", |a| a.task = Task::Information),
        ("export", |a| a.task = Task::Export),
        ("scan", |a| a.screen = Screen::Scan),
    ];
    let mut wrong = Vec::new();
    for (k, (name, put)) in places.into_iter().enumerate() {
        let mut possible = 0;
        let acts: std::collections::BTreeMap<String, Act> = ENTRIES.iter().map(|e| (format!("{:?}", e.act), e.act)).collect();
        for act in acts.into_values() {
            let a = h.state_mut();
            (a.screen, a.task, a.help, a.report) = (Screen::Roll, Task::Settings, false, false);
            a.close_view();
            a.select_none();
            (a.view.tool, a.view.look.scan, a.view.crop.lines) = (Tool::None, false, false);
            if (3..10).contains(&k) {
                frame(a);
            }
            put(a);
            h.key_press(Key::F24);
            h.run_steps(1);
            if h.state().can(act).is_err() {
                continue;
            }
            possible += 1;
            keymap::run(act);
            h.run_steps(1);
            if keymap::left().is_some() {
                wrong.push(format!("{name}: {act:?}"));
            }
            // A question, a window: put down.
            for _ in 0..3 {
                h.key_press(Key::Escape);
                h.run_steps(1);
            }
        }
        assert!(possible > 8, "{name}: {possible}");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
