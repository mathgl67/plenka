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

/// Typed without its accents nor its capitals, done by Enter, as its key
/// would; Escape does nothing else than close.
#[test]
fn the_palette_does_what_is_typed() {
    let d = synthetic_roll("palette", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let ask = |h: &mut Harness<'_, App>, typed: &str| {
        press(h, Modifiers::COMMAND | Modifiers::SHIFT, Key::P);
        h.run_steps(2);
        assert!(h.state().palette.open);
        h.event(egui::Event::Text(typed.into()));
        h.run_steps(2);
        assert_eq!(h.state().palette.typed, typed);
    };
    h.state_mut().select(0);
    h.run_steps(2);
    ask(&mut h, "Cro");
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(!h.state().palette.open && h.state().selected == Some(0) && !h.state().view.open);
    ask(&mut h, "cro");
    press(&mut h, Modifiers::NONE, Key::Enter);
    h.run_steps(2);
    assert!(!h.state().palette.open && h.state().view.has(Tool::Crop));
    settle(&mut h);
    // One without a key, of the tool in hand; then again by Enter alone.
    ask(&mut h, "turn the out");
    press(&mut h, Modifiers::NONE, Key::Enter);
    h.run_steps(2);
    let picture = |h: &Harness<'_, App>| h.state().settings.frames.get(&1).and_then(|t| t.get("picture")).map(value_text);
    let turned = picture(&h).expect("turned");
    settle(&mut h);
    ask(&mut h, "");
    press(&mut h, Modifiers::NONE, Key::Enter);
    h.run_steps(2);
    assert_ne!(picture(&h), Some(turned), "the last one, again");
    settle(&mut h);
    press(&mut h, Modifiers::NONE, Key::C);
    settle(&mut h);
    // Compare is not taken for a key held.
    ask(&mut h, "compare");
    press(&mut h, Modifiers::NONE, Key::Enter);
    h.run_steps(3);
    assert!(h.state().view.has(Tool::Compare));
    h.run_steps(3);
    assert!(h.state().view.has(Tool::Compare));
    // What cannot be done is said, and stays undone.
    ask(&mut h, "eject the hol");
    h.get_by_label("Eject the holder");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(h.state().palette.open);
    // The last ones first, under their title; typed, before those that
    // answer no better.
    press(&mut h, Modifiers::NONE, Key::Escape);
    ask(&mut h, "turn left");
    press(&mut h, Modifiers::NONE, Key::Enter);
    h.run_steps(2);
    settle(&mut h);
    ask(&mut h, "");
    let y = |h: &Harness<'_, App>, label: &str| h.get_all_by_label(label).last().unwrap().rect().min.y;
    assert!(y(&h, "Used recently") < y(&h, "Turn left") && y(&h, "Turn left") < y(&h, "Compare before and after"));
    assert!(y(&h, "Compare before and after") < y(&h, "Here: Frame"));
    press(&mut h, Modifiers::NONE, Key::Escape);
    ask(&mut h, "turn");
    assert!(h.query_by_label("Used recently").is_none());
    assert!(y(&h, "Turn left") < y(&h, "Turn right"));
    // Its own key closes it; the arrows choose; a click does it.
    press(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::P);
    assert!(!h.state().palette.open);
    ask(&mut h, "interface");
    press(&mut h, Modifiers::NONE, Key::ArrowDown);
    press(&mut h, Modifiers::NONE, Key::Enter);
    h.run_steps(2);
    // The name that begins so first, then in the table's order.
    assert_eq!(h.state().size, 110);
    ask(&mut h, "interface at");
    click(&mut h, "Interface at 100 %");
    h.run_steps(2);
    assert_eq!(h.state().size, 100);
    // Not over a window.
    press(&mut h, Modifiers::NONE, Key::F1);
    press(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::P);
    assert!(h.state().help && !h.state().palette.open);
}

/// The actions without a key, given one: each does what its button does, or
/// says why not.
#[test]
fn actions_without_a_key_take_one() {
    let d = synthetic_roll("more-actions", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let run = |h: &mut Harness<'_, App>, id: &str| {
        // Each in turn on the same key.
        let a = h.state_mut();
        a.user_keys = Keys::default();
        a.user_keys.set(id, vec!["Ctrl+J".into()]);
        a.use_keys();
        a.toast = None;
        press(h, Modifiers::COMMAND, Key::J);
    };
    let said = |h: &Harness<'_, App>| h.state().toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    h.state_mut().select(0);
    run(&mut h, "invert-selection");
    assert_eq!(h.state().selection(), [1, 2]);
    run(&mut h, "show-kept");
    assert!(said(&h).contains("no frame is rejected"), "{}", said(&h));
    press(&mut h, Modifiers::NONE, Key::X);
    for (id, n) in [("show-kept", 1), ("show-rejected", 2), ("show-all", 3)] {
        run(&mut h, id);
        assert_eq!(h.state().frames_shown().len(), n, "{id}");
    }
    for (id, n) in [("select-rejected", 2), ("select-own", 2), ("select-dusty", 2), ("select-soft", 2), ("select-apart", 2)] {
        run(&mut h, id);
        assert_eq!(h.state().selection().len(), n, "{id}");
    }
    run(&mut h, "count-frames");
    assert!(h.state().uncounted(1));
    run(&mut h, "count-frames");
    assert!(!h.state().uncounted(1));
    settle(&mut h);
    for id in ["keep-look", "keep-settings"] {
        run(&mut h, id);
        assert!(said(&h).contains("the frames are on the roll"), "{id}: {}", said(&h));
    }
    // The windows.
    type Open = fn(&mut App) -> &mut bool;
    let windows: [(&str, Open); 6] = [
        ("recipes", |a| &mut a.reciping.window.open),
        ("signatures", |a| &mut a.signing.window.open),
        ("borders", |a| &mut a.bordering.open),
        ("presets", |a| &mut a.presetting.window.open),
        ("protect", |a| &mut a.protection.open),
        ("report", |a| &mut a.report),
    ];
    for (id, open) in windows {
        run(&mut h, id);
        assert!(std::mem::take(open(h.state_mut())), "{id}");
        h.run_steps(2);
    }
    run(&mut h, "save-preset");
    assert!(h.state_mut().presetting.draft.take().is_some());
    run(&mut h, "renumber");
    assert!(h.state_mut().renumbering.take().is_some());
    run(&mut h, "new-roll");
    assert!(h.state_mut().new_roll.take().is_some());
    run(&mut h, "import");
    assert!(h.state_mut().importing.take().is_some());
    h.run_steps(2);
    run(&mut h, "user-guide");
    // A version: named, kept by Enter.
    run(&mut h, "keep-version");
    h.run_steps(3);
    assert_eq!(h.state().versioning.as_ref().map(|v| v.0.as_str()), Some("version 1"));
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(h.state().versioning.is_none());
    assert!(plenka_roll::history::list(&d).iter().any(|v| v.named && v.label == "version 1"));
    run(&mut h, "keep-version");
    press(&mut h, Modifiers::NONE, Key::Escape);
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().versioning.is_none());
    run(&mut h, "recompute");
    settle(&mut h);
    // In the tools.
    h.state_mut().select(0);
    h.state_mut().open_view();
    h.state_mut().view.tool = Tool::Crop;
    settle(&mut h);
    run(&mut h, "level-line");
    assert!(h.state().view.crop.level);
    run(&mut h, "turn-outline");
    settle(&mut h);
    assert!(h.state().settings.frames[&1].contains_key("picture"));
    run(&mut h, "reset-crop");
    assert!(!h.state().settings.frames.get(&1).is_some_and(|t| t.contains_key("picture")));
    settle(&mut h);
    for id in ["straighten", "verticals"] {
        run(&mut h, id);
        settle(&mut h);
    }
    h.state_mut().view.tool = Tool::Masks;
    h.run_steps(2);
    for id in ["new-circle", "new-gradient", "new-brush"] {
        run(&mut h, id);
        assert!(h.state().view.zones.busy(), "{id}");
    }
    h.state_mut().view.zones.take(None);
    h.state_mut().view.tool = Tool::Print;
    settle(&mut h);
    run(&mut h, "strip-time");
    assert!(h.state().view.print.testing().is_some());
    run(&mut h, "strip-time");
    assert!(h.state().view.print.testing().is_none());
    run(&mut h, "strip-grade");
    assert!(said(&h).contains("for black and white"), "{}", said(&h));
    go(&mut h, Step::Scan);
    run(&mut h, "eject");
    assert!(said(&h).contains("with a scanner"), "{}", said(&h));
}

/// Each list of the window; a key given back that another action has is asked;
/// a click elsewhere, or a key the system copies with, gives nothing.
#[test]
fn the_window_s_lists_and_a_key_taken_back() {
    let (_d, mut h) = window("keys-lists", "");
    // In the list, not the title on its right.
    h.get_all_by_label("Tools").min_by_key(|n| n.rect().min.x as i32).unwrap().click();
    h.run_steps(2);
    h.get_by_label("Change the key of Draw masks: M");
    assert!(h.query_by_label("Give a key to Invert the selection").is_none());
    let without = ENTRIES.iter().enumerate().filter(|(i, _)| keymap::own(*i).is_empty()).count();
    click(&mut h, &format!("Without a key ({without})"));
    h.get_by_label("Give a key to Invert the selection");
    look(&mut h, "xyzzy");
    h.get_by_label("No action is so named, no key does that");
    look(&mut h, "");
    h.state_mut().user_keys.set("masks", vec!["K".into()]);
    h.state_mut().user_keys.set("crop", vec!["M".into()]);
    h.state_mut().use_keys();
    h.run_steps(2);
    click(&mut h, "Changed (2)");
    click(&mut h, "reset Draw masks");
    h.get_by_label_contains("M is already: Crop");
    click(&mut h, "Cancel");
    assert_eq!(keymap::keys_of(Act::Masks), "K");
    click(&mut h, "reset Draw masks");
    click(&mut h, "Replace");
    assert_eq!((keymap::keys_of(Act::Masks), keymap::keys_of(Act::Crop)), ("M".into(), String::new()));
    // Waited for, then not.
    click(&mut h, "Give a key to Crop");
    h.event(egui::Event::Copy);
    h.run_steps(2);
    h.get_by_label_contains("Not this one: the system copies");
    h.get_by_label("Keyboard and mouse").click();
    h.run_steps(3);
    assert!(h.query_by_label("Press a key…").is_none() && h.state().help);
    assert_eq!(keymap::keys_of(Act::Crop), "");
}

/// The file changed by hand is used at once, what could be undone is not any
/// more; one that cannot be written says so in the window.
#[test]
fn the_keys_file_changed_by_hand() {
    let (d, mut h) = window("keys-by-hand", "outline to drag");
    click(&mut h, "Change the key of Crop: C");
    press(&mut h, Modifiers::NONE, Key::K);
    h.get_by_label("Crop: K");
    let path = h.state().keys_path.clone().unwrap();
    std::fs::write(&path, "[keys]\ncrop = [\"J\", \"Hyper+J\"]\n").unwrap();
    assert!(h.state_mut().catch_up(crate::app::by_hand::File::Keys));
    h.run_steps(2);
    h.get_by_label("Change the key of Crop: J");
    assert!(h.query_by_label("Crop: K").is_none());
    assert!(h.state().log.iter().any(|l| l.contains("keys.toml: crop: \"Hyper+J\" is no key")));
    // A file where its folder should be.
    std::fs::write(path.with_file_name("no-folder"), "").unwrap();
    h.state_mut().keys_path = Some(path.with_file_name("no-folder").join("keys.toml"));
    click(&mut h, "Change the key of Crop: J");
    press(&mut h, Modifiers::NONE, Key::K);
    assert!(h.state().keys.error.is_some());
    h.get_by_label(&h.state().keys.error.clone().unwrap());
    drop(d);
}

/// Opened from the "?" menu too. Nothing so named is said; a click outside
/// closes it, as a question does, which takes the keys.
#[test]
fn the_palette_gives_way() {
    let d = synthetic_roll("palette-away", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    click(&mut h, "?");
    h.get_by_label_contains("Find an action…").click();
    h.run_steps(4);
    assert!(h.state().palette.open);
    h.event(egui::Event::Text("xyzzy".into()));
    h.run_steps(2);
    h.get_by_label("No action is so named");
    press(&mut h, Modifiers::NONE, Key::Enter);
    assert!(h.state().palette.open);
    let corner = egui::pos2(5.0, 795.0);
    for pressed in [true, false] {
        h.event(egui::Event::PointerMoved(corner));
        h.event(egui::Event::PointerButton { pos: corner, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        h.run_steps(2);
    }
    assert!(!h.state().palette.open);
    press(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::P);
    assert!(h.state().palette.open);
    h.state_mut().delete = vec![0];
    h.run_steps(3);
    assert!(!h.state().palette.open);
    // Escape is the question's.
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.state().delete.is_empty() && h.state().frames.len() == 2);
}
