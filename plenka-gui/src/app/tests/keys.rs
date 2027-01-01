// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The keys of the roll screen.

use super::*;
use crate::app::views::Tool;

/// 2 and Page Up, Page Down: the active setting moved, the roll's then
/// the frame's, large; Left, Right through the frames, Enter and Escape; Up and
/// Down within the sheet's rows.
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
    h.key_press(egui::Key::Num2);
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
    assert_eq!(h.state().panel.target, Target::Frame);
    // Up and Down change no setting: both frames are in one row, they stay.
    assert_eq!(h.state().columns, 2);
    h.key_press(egui::Key::ArrowUp);
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(2);
    assert_eq!(h.state().selected, Some(1));
    assert_eq!(roll(&h, "contrast"), Some(0.004));
    // One frame large: its own settings; on the sheet, still, until none is
    // selected.
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert!(h.state().view.open);
    assert_eq!(h.state().panel.target, Target::Frame);
    h.get_by_label("Frame 2 alone");
    h.key_press(egui::Key::PageDown);
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&2].get("contrast").and_then(|v| v.as_float()), Some(-0.016));
    assert_eq!(roll(&h, "contrast"), Some(0.004));
    h.key_press(egui::Key::ArrowLeft);
    h.run_steps(2);
    assert_eq!(h.state().selected, Some(0));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().view.open);
    assert_eq!(h.state().panel.target, Target::Frame);
    settle(&mut h);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!((h.state().selected, h.state().panel.target), (None, Target::Roll));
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

/// Ctrl+1 to 5: the steps, from any screen and even while typing; the
/// information with its first field typed in, the panel shown if hidden.
#[test]
fn ctrl_and_a_digit_goes_to_a_step() {
    let d = synthetic_roll("info-key", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let press = |h: &mut Harness<'_, App>, k: egui::Key| {
        h.key_press_modifiers(egui::Modifiers::COMMAND, k);
        h.run_steps(3);
    };
    h.state_mut().hide_panel = true;
    press(&mut h, egui::Key::Num4);
    assert_eq!((h.state().task, h.state().hide_panel), (Task::Information, false));
    assert!(h.get_by_label("Number").is_focused());
    press(&mut h, egui::Key::Num2);
    assert_eq!(h.state().step(), Step::Sheet);
    assert_eq!(h.ctx.memory(|m| m.focused()), None);
    // The setting of that digit is not chosen by it.
    assert_eq!(h.state().panel.active, "exposure");
    press(&mut h, egui::Key::Num4);
    h.state_mut().screen = Screen::Scan;
    press(&mut h, egui::Key::Num5);
    assert_eq!((h.state().screen, h.state().task), (Screen::Roll, Task::Export));
    press(&mut h, egui::Key::Num3);
    assert_eq!((h.state().step(), h.state().view.open), (Step::Frame, true));
    press(&mut h, egui::Key::Num1);
    assert_eq!(h.state().step(), Step::Scan);
}

/// Ctrl+E goes to Export, and exports only when pressed there.
#[test]
fn ctrl_e_shows_the_export_then_exports() {
    let d = synthetic_roll("export-key", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let press = |h: &mut Harness<'_, App>| {
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
        h.run_steps(2);
    };
    press(&mut h);
    assert!(h.state().task == Task::Export && h.state().export.is_none());
    press(&mut h);
    assert!(h.state().export.is_some());
    wait(&mut h, "the export", |a| !a.exporting());
}

/// Ctrl+L goes back to the sheet: from a field typed in, from the
/// frame view, from the Scan screen.
#[test]
fn ctrl_l_goes_to_the_sheet() {
    let d = synthetic_roll("light-table-key", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let ctrl_l = |h: &mut Harness<'_, App>| {
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
        h.run_steps(3);
        assert_eq!((h.state().screen, h.state().view.open), (Screen::Roll, false));
        assert_eq!(h.ctx.memory(|m| m.focused()), None);
    };
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num4);
    h.run_steps(3);
    assert!(h.get_by_label("Number").is_focused());
    ctrl_l(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    h.run_steps(2);
    ctrl_l(&mut h);
    go(&mut h, Step::Scan);
    h.run_steps(2);
    assert_eq!(h.state().screen, Screen::Scan);
    ctrl_l(&mut h);
}

/// + and - and Ctrl+wheel make the sheet's frames larger or smaller.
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

/// Keys of the roll screen not tried elsewhere: Home and End, F1 then Escape, the panels, the pipette, Enter, Ctrl+S, Ctrl+Z then Ctrl+Y on a setting the measurement
/// depends on, Ctrl+Enter away from the Scan screen.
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
    press(&mut h, egui::Modifiers::NONE, egui::Key::F1);
    assert!(h.state().help);
    h.run_steps(6);
    // The sheet's keys; the others under their titles, folded.
    h.get_by_label("the frame large");
    let mirror = "mirror the selected frames, or back";
    assert!(h.query_by_label(mirror).is_none());
    h.get_by_label("Frames").click();
    h.run_steps(3);
    h.get_by_label(mirror);
    // The help's part, not the column's button under it.
    h.get_all_by_label("Sheet").last().unwrap().click();
    h.run_steps(3);
    assert!(h.query_by_label("the frame large").is_none());
    // What is typed finds them all, folded or not.
    h.state_mut().keys.filter = "pipette".into();
    h.run_steps(3);
    assert!(h.query_by_label(mirror).is_none());
    h.get_by_label_contains("the pipette in the frame view");
    h.state_mut().keys.filter = "xyzzy".into();
    h.run_steps(3);
    h.get_by_label("No key does that");
    press(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert!(!h.state().help);

    // Alt+Left, Alt+Right: through the settings; Backspace puts the active
    // one back. The frame stays.
    press(&mut h, egui::Modifiers::ALT, egui::Key::ArrowRight);
    let second = h.state().stepped_keys()[1];
    assert_eq!((h.state().panel.active, h.state().selected), (second, Some(0)));
    press(&mut h, egui::Modifiers::ALT, egui::Key::ArrowLeft);
    press(&mut h, egui::Modifiers::ALT, egui::Key::ArrowLeft);
    assert_eq!(Some(&h.state().panel.active), h.state().stepped_keys().last());
    for (key, name) in [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5].into_iter().zip(crate::keymap::CHOSEN) {
        press(&mut h, egui::Modifiers::NONE, key);
        assert_eq!(h.state().panel.active, name);
    }
    press(&mut h, egui::Modifiers::NONE, egui::Key::Num2);
    let n = h.state().frames[0].number;
    let has = |h: &Harness<'_, App>| h.state().settings.frames.get(&n).is_some_and(|t| t.contains_key("contrast"));
    press(&mut h, egui::Modifiers::NONE, egui::Key::PageUp);
    assert!(has(&h));
    press(&mut h, egui::Modifiers::NONE, egui::Key::Backspace);
    assert!(!has(&h));
    // Alt+Up moves it too; Up alone is the sheet's.
    press(&mut h, egui::Modifiers::ALT, egui::Key::ArrowUp);
    assert!(has(&h) && !h.state().settings.roll.contains_key("contrast"));
    press(&mut h, egui::Modifiers::NONE, egui::Key::Backspace);
    // H mirrors the frame, Ctrl+Shift+R gives it the roll's settings back.
    press(&mut h, egui::Modifiers::NONE, egui::Key::H);
    assert_eq!(h.state().settings.frames[&1].get("mirror").and_then(|v| v.as_bool()), Some(true));
    press(&mut h, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::R);
    assert!(h.state().settings.frames.get(&1).is_none_or(|t| t.is_empty()));
    settle(&mut h);
    // F8 the histogram, F7 the side panel, F6 the filmstrip in the frame view.
    let hidden = h.state().hide_histogram;
    press(&mut h, egui::Modifiers::NONE, egui::Key::F8);
    assert_eq!(h.state().hide_histogram, !hidden);
    press(&mut h, egui::Modifiers::NONE, egui::Key::F8);
    press(&mut h, egui::Modifiers::NONE, egui::Key::F7);
    assert!(h.state().hide_panel && h.query_by_label("Histogram").is_none());
    press(&mut h, egui::Modifiers::NONE, egui::Key::F7);
    assert!(!h.state().hide_panel);
    press(&mut h, egui::Modifiers::NONE, egui::Key::Enter);
    // The controls that come with the picture are there.
    settle(&mut h);
    // Tab goes to a control, which takes Enter and the arrows; the letters
    // still do what they do. Escape gives the keys back, and only that.
    press(&mut h, egui::Modifiers::NONE, egui::Key::Tab);
    assert!(h.ctx.egui_wants_keyboard_input() && !h.state().hide_panel);
    let frame = h.state().selected;
    press(&mut h, egui::Modifiers::NONE, egui::Key::ArrowRight);
    assert_eq!((h.state().selected, h.ctx.egui_wants_keyboard_input()), (frame, true));
    press(&mut h, egui::Modifiers::NONE, egui::Key::C);
    assert!(h.state().view.has(Tool::Crop) && h.ctx.egui_wants_keyboard_input());
    press(&mut h, egui::Modifiers::NONE, egui::Key::C);
    assert!(!h.state().view.has(Tool::Crop));
    press(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert!(!h.ctx.egui_wants_keyboard_input() && h.state().view.open);
    let strip = h.state().hide_filmstrip;
    press(&mut h, egui::Modifiers::NONE, egui::Key::F6);
    assert_eq!(h.state().hide_filmstrip, !strip);
    h.get_by_label("Show").click();
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("Filmstrip (F6)")).click();
    h.run_steps(4);
    // Still open, though the panels changed.
    h.get(By::new().role(Role::CheckBox).label("Filmstrip (F6)"));
    press(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    assert_eq!(h.state().hide_filmstrip, strip);
    // Up and Down move the active setting here.
    press(&mut h, egui::Modifiers::NONE, egui::Key::Num2);
    press(&mut h, egui::Modifiers::NONE, egui::Key::ArrowUp);
    press(&mut h, egui::Modifiers::SHIFT, egui::Key::ArrowUp);
    assert_eq!(h.state().settings.frames[&1].get("contrast").and_then(|v| v.as_float()), Some(0.024));
    press(&mut h, egui::Modifiers::NONE, egui::Key::Backspace);
    settle(&mut h);
    // I: the pipette for the black point, the white one, a gray, put down.
    use crate::app::views::Aim;
    for aim in [Some(Aim::Black), Some(Aim::White), Some(Aim::Gray), None, Some(Aim::Black)] {
        press(&mut h, egui::Modifiers::NONE, egui::Key::I);
        assert_eq!(h.state().view.picking().map(|p| p.aim), aim);
    }
    press(&mut h, egui::Modifiers::NONE, egui::Key::Escape);
    // Enter ends the crop, then goes back.
    press(&mut h, egui::Modifiers::NONE, egui::Key::C);
    assert!(h.state().view.has(Tool::Crop));
    press(&mut h, egui::Modifiers::NONE, egui::Key::Enter);
    assert!(h.state().view.open && !h.state().view.has(Tool::Crop));
    press(&mut h, egui::Modifiers::NONE, egui::Key::Enter);
    assert!(!h.state().view.open);
    // Ctrl+S saves at once.
    h.state_mut().saving.autosave_delay = Duration::from_secs(3600);
    h.state_mut().set(None, "contrast", Some(toml::Value::Float(0.1)));
    press(&mut h, egui::Modifiers::COMMAND, egui::Key::S);
    assert!(!h.state().unsaved());
    h.state_mut().saving.autosave_delay = Duration::ZERO;
    settle(&mut h);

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

    // Ctrl+Enter is the Scan screen's, which Ctrl+P shows.
    press(&mut h, egui::Modifiers::COMMAND, egui::Key::Enter);
    assert_eq!(h.state().screen, Screen::Roll);
    press(&mut h, egui::Modifiers::COMMAND, egui::Key::P);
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
    // A window of its own, then another: Escape closes each.
    let before = h.state().settings.frames.clone();
    (h.state_mut().reciping.window.open, h.state_mut().signing.window.open) = (true, true);
    h.run_steps(3);
    for key in [egui::Key::R, egui::Key::H, egui::Key::Delete, egui::Key::C, egui::Key::ArrowRight] {
        h.key_press(key);
        h.run_steps(2);
    }
    let a = h.state();
    assert_eq!((&a.settings.frames, a.delete.len(), a.view.has(Tool::Crop), a.selected), (&before, 0, false, Some(0)));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    let open = |h: &Harness<'_, App>| (h.state().signing.window.open, h.state().reciping.window.open, h.state().view.open);
    assert_eq!(open(&h), (false, true, true));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(open(&h), (false, false, true));
    // Ctrl and a letter is not the letter.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::G);
    h.run_steps(2);
    assert!(!h.state().view.has(Tool::Ring));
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
    for key in [egui::Key::R, egui::Key::X, egui::Key::ArrowRight] {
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

/// A key held: what moves by steps goes on, what switches does it once.
/// F11 asks for the whole screen.
#[test]
fn a_key_held() {
    let d = synthetic_roll("held", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.run_steps(2);
    let held = |h: &mut Harness<'_, App>, key| {
        for repeat in [false, true] {
            h.event(egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat, modifiers: Default::default() });
            h.step();
        }
        h.event(egui::Event::Key { key, physical_key: Some(key), pressed: false, repeat: false, modifiers: Default::default() });
        h.run_steps(2);
    };
    held(&mut h, egui::Key::ArrowRight);
    assert_eq!(h.state().selected, Some(2));
    held(&mut h, egui::Key::F7);
    assert!(h.state().hide_panel, "switched once");
    // Pressed alone: the output is the last step's.
    h.event(egui::Event::Key { key: egui::Key::F11, physical_key: Some(egui::Key::F11), pressed: true, repeat: false, modifiers: Default::default() });
    h.step();
    assert!(h.output().viewport_output.values().any(|v| v.commands.contains(&egui::ViewportCommand::Fullscreen(true))));
}

/// A tool taken from the sheet opens the frame and says whose it is; Done
/// puts it down.
#[test]
fn a_tool_is_the_frames_and_has_its_way_out() {
    let tmp = synthetic_roll("gui-done", 2);
    let mut h = harness(tmp.to_path_buf(), false);
    settle(&mut h);
    h.state_mut().select(1);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    settle(&mut h);
    for (key, tool) in [(egui::Key::C, Tool::Crop), (egui::Key::M, Tool::Masks), (egui::Key::S, Tool::Retouch), (egui::Key::T, Tool::Print)] {
        go(&mut h, Step::Sheet);
        h.key_press(key);
        h.run_steps(2);
        assert!(h.state().on_frame_alone(), "{tool:?}");
        h.get_by_label("Frame 2 alone");
        assert_eq!((h.state().step(), h.state().panel.target), (Step::Tool(tool), Target::Frame));
        h.get_by_label("Done (Enter)").click();
        h.run_steps(2);
        assert!(!h.state().on_frame_alone() && h.state().step() == Step::Frame, "{tool:?}");
    }
    settle(&mut h);
}

/// Enter clicks the control that has the keyboard, and opens no frame.
#[test]
fn enter_is_the_controls_that_has_the_keyboard() {
    let tmp = synthetic_roll("gui-focus", 2);
    let mut h = harness(tmp.to_path_buf(), false);
    settle(&mut h);
    h.get_by_label("Info").focus();
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert!(h.state().task == Task::Information && !h.state().view.open);
    settle(&mut h);
}

/// The errors often met are said in the interface's words, the others as
/// they are; those of a damaged scan are the reader's real ones.
#[test]
fn an_error_in_words() {
    let said = crate::app::in_words;
    assert_eq!(said("export: a/b: No space left on device (os error 28)"), "export: a/b: the disk is full");
    assert_eq!(said("frame x: y"), "frame x: y");
    let room = "scan: not enough room on the disk: about 2.3 GB needed, 1.0 GB free in a roll";
    assert_eq!(said(room), room);
    let tmp = plenka_roll::testutil::tmp_dir("gui-in-words");
    for (name, bytes, why) in [("a.tiff", &b"JFIF, no scan at all"[..], "not a TIFF file plenka reads"), ("b.tiff", &b"II*\0\x40\0\0\0"[..], "the file is cut short")] {
        let p = tmp.join(name);
        std::fs::write(&p, bytes).unwrap();
        let e = plenka_roll::tiff::read(&p).err().unwrap();
        let line = said(&format!("frame 3: {e:#}"));
        assert!(line.starts_with("frame 3: ") && line.ends_with(why), "{e:#} -> {line}");
    }
}

/// A question that has the keyboard on the answer that loses nothing: Enter
/// gives it, wherever the keyboard was, and no key reaches the roll.
#[test]
fn a_question_s_safe_answer_has_the_keyboard() {
    use super::super::quit::{Leaving, Quit};
    let d = synthetic_roll("safe-answer", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.run_steps(2);
    let focused = |h: &Harness<'_, App>, label: &str| h.get_by_label(label).accesskit_node().is_focused();
    h.key_press(egui::Key::Delete);
    h.run_steps(3);
    assert!(focused(&h, "Cancel"));
    // A click on the question's text leaves the keyboard to it.
    h.get_by_label_contains("These files go to the trash").click();
    h.run_steps(3);
    assert!(focused(&h, "Cancel"));
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    h.run_steps(2);
    assert!(h.state().task == Task::Settings, "Ctrl+E behind the question");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!((h.state().delete.len(), h.state().frames.len()), (0, 2));
    // Tab chooses the other.
    h.key_press(egui::Key::Delete);
    h.run_steps(3);
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
    assert!(focused(&h, "Move frame 1 to the trash"));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!((h.state().delete.len(), h.state().frames.len()), (0, 2));
    // Changes not saved: the same, a field typed in before.
    h.state_mut().task = Task::Information;
    h.run_steps(3);
    h.get_all(By::new().role(Role::TextInput)).next().unwrap().click();
    h.run_steps(3);
    assert!(h.ctx.text_edit_focused());
    h.state_mut().leaving = Some(Leaving::Open(d.join("none")));
    h.run_steps(3);
    assert!(focused(&h, "Save again"));
    h.key_press(egui::Key::X);
    h.key_press(egui::Key::R);
    h.run_steps(3);
    assert!(!h.state().rejected(0) && h.state().settings.frames.is_empty() && h.state().leaving.is_some());
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!((&h.state().leaving, h.state().quit), (&None, Quit::No));
}

/// Pasting what is not settings is told, with nothing to dismiss.
#[test]
fn a_text_pasted_that_is_no_settings() {
    let d = synthetic_roll("paste-text", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.run_steps(1);
    for (text, said) in [("https://example.org/ a note", "the clipboard holds no settings"), ("colour = 1", "not pasted: colour: not a frame's setting")] {
        h.event(egui::Event::Paste(text.into()));
        h.run_steps(2);
        assert_eq!(h.state().toast.as_ref().map(|t| t.0.as_str()), Some(said));
        assert!(h.state().errors.is_empty() && h.state().settings.frames.is_empty());
    }
}

/// A long message stays long enough to be read, none for ever.
#[test]
fn a_message_stays_as_long_as_it_takes_to_read() {
    use super::super::keys::toast_time;
    assert!(toast_time("saved") < Duration::from_millis(1500));
    assert!(toast_time("frame 12 rejected: left out of the export") > Duration::from_millis(2500));
    assert_eq!(toast_time(&"x".repeat(1000)), Duration::from_secs(6));
}

/// Cropping, the settings' keys leave alone what is not shown.
#[test]
fn the_crop_leaves_the_settings_alone() {
    let d = synthetic_roll("crop-keys", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    go(&mut h, Step::Tool(Tool::Crop));
    settle(&mut h);
    let before = (h.state().settings.roll.clone(), h.state().settings.frames.clone());
    for key in [egui::Key::ArrowUp, egui::Key::PageUp, egui::Key::Backspace, egui::Key::I, egui::Key::Delete, egui::Key::Num2] {
        h.key_press(key);
        h.run_steps(3);
        assert_eq!(h.state().step(), Step::Tool(Tool::Crop), "{key:?}");
        assert!(h.state().delete.is_empty() && (&h.state().settings.roll, &h.state().settings.frames) == (&before.0, &before.1), "{key:?}");
    }
    settle(&mut h);
}

/// Escape and Enter put the variants and the comparison down, the frame still
/// large, then go back to the sheet; the variants have their Done.
#[test]
fn the_variants_and_the_comparison_are_put_down_first() {
    let d = synthetic_roll("put-down", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    for key in [egui::Key::Escape, egui::Key::Enter] {
        for tool in [Tool::Ring, Tool::Compare] {
            go(&mut h, Step::Frame);
            h.state_mut().toggle(tool);
            settle(&mut h);
            h.key_press(key);
            h.run_steps(3);
            assert!(h.state().view.open && h.state().view.tool == Tool::None, "{key:?} {tool:?}");
            h.key_press(key);
            h.run_steps(3);
            assert!(!h.state().view.open, "{key:?} {tool:?}");
        }
    }
    go(&mut h, Step::Tool(Tool::Ring));
    settle(&mut h);
    h.get_by_label("Done (Enter)").click();
    h.run_steps(3);
    assert_eq!(h.state().step(), Step::Frame);
    settle(&mut h);
}
