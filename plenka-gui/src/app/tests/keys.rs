// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The keys of the roll screen.

use super::*;

/// E, T and Page Up, Page Down: the active setting moved, the roll's then
/// the frame's (V); Left, Right through the frames, Enter and Escape; Up and
/// Down within the light table's rows.
#[test]
fn keys_adjust_the_active_setting() {
    let d = synthetic_roll("keys", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let auto = h.state().work.analysis.as_ref().unwrap().analysis.exposure as f64;
    let roll = |h: &Harness<'_, App>, k: &str| h.state().settings.roll.get(k).and_then(|v| v.as_float());
    // The exposure is active first: two steps up, set by hand.
    h.key_press(egui::Key::PageUp);
    h.key_press(egui::Key::PageUp);
    h.run_steps(2);
    let set = roll(&h, "exposure").expect("set");
    assert!((set - (auto + 0.2)).abs() < 0.002, "{set} {auto}");
    // The contrast, a fine step.
    h.key_press(egui::Key::T);
    h.run_steps(1);
    assert_eq!(h.state().panel.active, "contrast");
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::PageUp);
    h.run_steps(2);
    assert_eq!(roll(&h, "contrast"), Some(0.004));
    // To the second frame, its own contrast a step down.
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(1);
    assert_eq!(h.state().selected, Some(0));
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(1);
    assert_eq!(h.state().selected, Some(1));
    h.key_press(egui::Key::V);
    h.run_steps(1);
    assert_eq!(h.state().panel.target, Target::Frame);
    h.key_press(egui::Key::PageDown);
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&2].get("contrast").and_then(|v| v.as_float()), Some(-0.016));
    assert_eq!(roll(&h, "contrast"), Some(0.004));
    // Up and Down change no setting: both frames are in one row, they stay.
    assert_eq!(h.state().columns, 2);
    h.key_press(egui::Key::ArrowUp);
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(2);
    assert_eq!(h.state().selected, Some(1));
    assert_eq!(roll(&h, "contrast"), Some(0.004));
    // Back to the roll: the frame view then edits the frame, the light
    // table the roll again.
    h.key_press(egui::Key::V);
    h.run_steps(1);
    assert_eq!(h.state().panel.target, Target::Roll);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert!(h.state().view.open);
    assert_eq!(h.state().panel.target, Target::Frame);
    // The bar's tag says so, and switches.
    h.get_by_label("editing this frame").click();
    h.run_steps(2);
    assert_eq!(h.state().panel.target, Target::Roll);
    h.get_by_label("editing the whole roll").click();
    h.run_steps(2);
    assert_eq!(h.state().panel.target, Target::Frame);
    h.key_press(egui::Key::ArrowLeft);
    h.run_steps(2);
    assert_eq!(h.state().selected, Some(0));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().view.open);
    assert_eq!(h.state().panel.target, Target::Roll);
    settle(&mut h);
}

/// R turns the selected frame right from the angle it has, Shift+R left.
#[test]
fn r_turns_the_selected_frame() {
    let d = synthetic_roll("turn", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(1);
    let angle = |h: &Harness<'_, App>| h.state().settings.frames.get(&2).and_then(|t| t.get("rotate")).map(value_text);
    h.key_press(egui::Key::R);
    h.run_steps(2);
    assert_eq!(angle(&h).as_deref(), Some("90"));
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::R);
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::R);
    h.run_steps(2);
    assert_eq!(angle(&h).as_deref(), Some("270"), "one turn a frame");
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::R);
    h.run_steps(2);
    assert_eq!(angle(&h).as_deref(), Some("180"));
    settle(&mut h);
    // Its preview turned: taller than wide.
    let [w, ht] = h.state().frames[1].texture.as_ref().unwrap().resolution();
    assert!(w > ht, "{w} x {ht}");
    h.key_press(egui::Key::R);
    h.run_steps(2);
    settle(&mut h);
    let [w, ht] = h.state().frames[1].texture.as_ref().unwrap().resolution();
    assert!(w < ht, "{w} x {ht}");
}

/// Ctrl+I shows the Information tab, typing in its first field; again,
/// even while typing there, back to the settings.
#[test]
fn ctrl_i_toggles_the_information() {
    let d = synthetic_roll("info-key", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::I);
    h.run_steps(3);
    assert_eq!(h.state().tab, Tab::Information);
    assert!(h.get_by_label("Number").is_focused());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::I);
    h.run_steps(3);
    assert_eq!(h.state().tab, Tab::Settings);
    assert_eq!(h.ctx.memory(|m| m.focused()), None);
}

/// Ctrl+L goes back to the light table: from a field typed in, from the
/// frame view, from the Scan screen.
#[test]
fn ctrl_l_goes_to_the_light_table() {
    let d = synthetic_roll("light-table-key", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let ctrl_l = |h: &mut Harness<'_, App>| {
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
        h.run_steps(3);
        assert_eq!((h.state().screen, h.state().view.open), (Screen::Roll, false));
        assert_eq!(h.ctx.memory(|m| m.focused()), None);
    };
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::I);
    h.run_steps(3);
    assert!(h.get_by_label("Number").is_focused());
    ctrl_l(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    h.run_steps(2);
    ctrl_l(&mut h);
    h.get_by_label("Scan").click();
    h.run_steps(2);
    assert_eq!(h.state().screen, Screen::Scan);
    ctrl_l(&mut h);
}

/// + and - and Ctrl+wheel make the light table's frames larger or smaller.
#[test]
fn the_light_table_zooms() {
    let d = synthetic_roll("thumbs", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let start = h.state().thumb;
    h.key_press(egui::Key::Plus);
    h.run_steps(2);
    let larger = h.state().thumb;
    assert!(larger > start, "+ makes them larger");
    h.key_press(egui::Key::Minus);
    h.key_press(egui::Key::Minus);
    h.run_steps(2);
    assert!(h.state().thumb < start, "- smaller");
    let before = h.state().thumb;
    h.event(egui::Event::PointerMoved(egui::pos2(300.0, 300.0)));
    h.event(wheel(3.0, egui::Modifiers::COMMAND));
    h.run_steps(10);
    assert!(h.state().thumb > before, "Ctrl+wheel larger");
}

/// Keys of the roll screen not tried elsewhere: Home and End, V both
/// ways, F1 then Escape, Ctrl+Z then Ctrl+Y on a setting the measurement
/// depends on, Ctrl+Enter with nothing to scan.
#[test]
fn more_keys_of_the_roll_screen() {
    let d = synthetic_roll("more-keys", 3);
    let mut h = harness(d.clone(), false);
    h.state_mut().saving.autosave_delay = Duration::ZERO;
    settle(&mut h);
    let press = |h: &mut Harness<'_, App>, m: egui::Modifiers, k: egui::Key| {
        h.key_press_modifiers(m, k);
        h.run_steps(2);
    };
    press(&mut h, egui::Modifiers::NONE, egui::Key::End);
    assert_eq!(h.state().selected, Some(2));
    press(&mut h, egui::Modifiers::NONE, egui::Key::Home);
    assert_eq!(h.state().selected, Some(0));
    press(&mut h, egui::Modifiers::NONE, egui::Key::V);
    assert_eq!(h.state().panel.target, Target::Frame);
    press(&mut h, egui::Modifiers::NONE, egui::Key::V);
    assert_eq!(h.state().panel.target, Target::Roll);
    assert_eq!(h.state().toast.as_ref().map(|t| t.0.as_str()), Some("the whole roll's settings"));
    press(&mut h, egui::Modifiers::NONE, egui::Key::F1);
    assert!(h.state().help);
    press(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert!(!h.state().help);

    // [ ]: through the settings; Backspace puts the active one back.
    press(&mut h, egui::Modifiers::NONE, egui::Key::CloseBracket);
    let second = h.state().stepped_keys()[1];
    assert_eq!(h.state().panel.active, second);
    press(&mut h, egui::Modifiers::NONE, egui::Key::OpenBracket);
    press(&mut h, egui::Modifiers::NONE, egui::Key::OpenBracket);
    assert_eq!(Some(&h.state().panel.active), h.state().stepped_keys().last());
    press(&mut h, egui::Modifiers::NONE, egui::Key::T);
    press(&mut h, egui::Modifiers::NONE, egui::Key::PageUp);
    assert!(h.state().settings.roll.contains_key("contrast"));
    press(&mut h, egui::Modifiers::NONE, egui::Key::Backspace);
    assert!(!h.state().settings.roll.contains_key("contrast"));
    // M mirrors the frame, Ctrl+Shift+R gives it the roll's settings back.
    press(&mut h, egui::Modifiers::NONE, egui::Key::M);
    assert_eq!(h.state().settings.frames[&1].get("mirror").and_then(|v| v.as_bool()), Some(true));
    press(&mut h, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::R);
    assert!(h.state().settings.frames.get(&1).is_none_or(|t| t.is_empty()));
    settle(&mut h);
    // H the histogram, P the side panel, B the filmstrip in the frame view.
    let hidden = h.state().hide_histogram;
    press(&mut h, egui::Modifiers::NONE, egui::Key::H);
    assert_eq!(h.state().hide_histogram, !hidden);
    press(&mut h, egui::Modifiers::NONE, egui::Key::H);
    press(&mut h, egui::Modifiers::NONE, egui::Key::P);
    assert!(h.state().hide_panel && h.query_by_label("Settings").is_none());
    press(&mut h, egui::Modifiers::NONE, egui::Key::P);
    assert!(!h.state().hide_panel);
    press(&mut h, egui::Modifiers::NONE, egui::Key::Enter);
    // Tab goes to a control; Escape gives the keys back, and only that.
    press(&mut h, egui::Modifiers::NONE, egui::Key::Tab);
    assert!(h.ctx.egui_wants_keyboard_input() && !h.state().hide_panel);
    press(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert!(!h.ctx.egui_wants_keyboard_input() && h.state().view.open);
    let strip = h.state().hide_filmstrip;
    press(&mut h, egui::Modifiers::NONE, egui::Key::B);
    assert_eq!(h.state().hide_filmstrip, !strip);
    h.get_by_label("Filmstrip").click();
    h.run_steps(2);
    assert_eq!(h.state().hide_filmstrip, strip);
    // Shift+B: the pipette for the black point.
    press(&mut h, egui::Modifiers::SHIFT, egui::Key::B);
    assert_eq!(h.state().view.picking.map(|p| p.end), Some(0));
    assert_eq!(h.state().hide_filmstrip, strip);
    press(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    press(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert!(!h.state().view.open);

    // Deskew changed (it is measured): undone and redone, measured again.
    h.state_mut().set(None, "deskew", Some(toml::Value::String("auto".into())));
    h.state_mut().changed(None);
    settle(&mut h);
    let deskew = |h: &Harness<'_, App>| h.state().settings.roll.get("deskew").and_then(|v| v.as_str().map(str::to_string));
    press(&mut h, egui::Modifiers::COMMAND, egui::Key::Z);
    assert_eq!(deskew(&h), None);
    settle(&mut h);
    press(&mut h, egui::Modifiers::COMMAND, egui::Key::Y);
    assert_eq!(deskew(&h).as_deref(), Some("auto"));
    settle(&mut h);

    // Nothing previewed: Ctrl+Enter shows the Scan screen.
    press(&mut h, egui::Modifiers::COMMAND, egui::Key::Enter);
    assert_eq!(h.state().screen, Screen::Scan);
    settle(&mut h);
}

/// Escape closes the list open, or the window in front, and leaves the
/// frame view; the letters do not reach the roll behind them.
#[test]
fn what_is_in_front_takes_the_keys() {
    let d = synthetic_roll("front", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    settle(&mut h);
    h.get(By::new().role(Role::ComboBox).label("Preset")).click();
    h.run_steps(3);
    assert!(h.ctx.any_popup_open());
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!h.ctx.any_popup_open());
    assert!(h.state().view.open);
    // The signatures opened from the recipes: one Escape each.
    let before = h.state().settings.frames.clone();
    (h.state_mut().recipes_window.open, h.state_mut().signing.open) = (true, true);
    h.run_steps(3);
    for key in [egui::Key::R, egui::Key::M, egui::Key::Delete, egui::Key::K, egui::Key::ArrowRight] {
        h.key_press(key);
        h.run_steps(2);
    }
    let a = h.state();
    assert_eq!((&a.settings.frames, a.delete.len(), a.view.cropping, a.selected), (&before, 0, false, Some(0)));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    let open = |h: &Harness<'_, App>| (h.state().signing.open, h.state().recipes_window.open, h.state().view.open);
    assert_eq!(open(&h), (false, true, true));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(open(&h), (false, false, true));
    // Ctrl and a letter is not the letter.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run_steps(2);
    assert!(!h.state().view.cropping);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().view.open);
    settle(&mut h);
}

/// While a question is asked, no key reaches the roll; Escape is no.
#[test]
fn a_question_takes_the_keys() {
    let d = synthetic_roll("question", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.run_steps(2);
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert_eq!(h.state().delete, [0]);
    let before = h.state().settings.frames.clone();
    for key in [egui::Key::R, egui::Key::Enter, egui::Key::ArrowRight] {
        h.key_press(key);
        h.run_steps(2);
    }
    let a = h.state();
    assert_eq!((&a.settings.frames, a.view.open, a.selected, &a.delete[..]), (&before, false, Some(0), &[0][..]));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().delete.is_empty());
    assert_eq!(h.state().frames.len(), 2);
}
