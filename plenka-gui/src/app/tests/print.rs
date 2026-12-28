// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Print tool, and the stops of the variants and of the masks.

use super::*;
use crate::app::print::{stops_text, Vary};
use crate::app::views::Tool;
use plenka_filmscan::print::{Settings, GRADES};
use plenka_filmscan::zone::Zone;

/// The roll `d`, its second frame in the frame view, the tool taken up.
fn printing(d: &Path) -> Harness<'static, App> {
    let mut h = harness(d.to_path_buf(), false);
    // Only a gesture saves here, not the time that passes.
    h.state_mut().saving.autosave_delay = Duration::from_secs(3600);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().open_view();
    settle(&mut h);
    h.key_press(egui::Key::T);
    h.run_steps(2);
    assert!(h.state().printing());
    h
}

/// The exposure and the contrast frame 2 has of its own.
fn own(h: &Harness<'_, App>) -> [Option<f64>; 2] {
    let t = h.state().settings.frames.get(&2).cloned().unwrap_or_default();
    ["exposure", "contrast"].map(|k| t.get(k).and_then(|v| v.as_float()))
}

/// The stops and the grade of frame 2, as shown.
fn now(h: &Harness<'_, App>) -> (String, String) {
    let e = h.state().easel(1).unwrap();
    (stops_text(e.now.stops), crate::app::print::grade_text(e.print.range(e.now.contrast)))
}

fn key(h: &mut Harness<'_, App>, k: egui::Key) {
    h.key_press(k);
    h.run_steps(2);
}

fn strip_made(h: &mut Harness<'_, App>) {
    h.run_steps(2);
    wait(h, "the strip", |a| a.view.print.ready());
    h.run_steps(2);
}

#[test]
fn an_exposure_and_a_grade_by_steps() {
    let d = bw_roll("print-steps", 3);
    let mut h = printing(&d);
    let grade = |h: &Harness<'_, App>| h.state().easel(1).unwrap().print.range(h.state().easel(1).unwrap().now.contrast);
    assert_eq!((own(&h), now(&h).0.as_str()), ([None, None], "0"));
    let auto = h.state().number(Some(1), "exposure").unwrap().0;
    // More darkens: less exposure for the scene, a stop of the film.
    key(&mut h, egui::Key::ArrowUp);
    assert_eq!(now(&h).0, "+1/3");
    let stop = h.state().easel(1).unwrap().print.stop();
    assert!((own(&h)[0].unwrap() as f32 - (auto - stop / 3.0)).abs() < 2e-3, "{:?} from {auto}", own(&h));
    // The panel's button, a finer step.
    h.get_by_label("1/6").click();
    h.run_steps(2);
    h.get_by_label("Lighter").click();
    h.run_steps(2);
    assert_eq!(now(&h).0, "+1/6");
    // Half a grade harder, then the next: exactly grades, the stops kept.
    let was = grade(&h);
    key(&mut h, egui::Key::PageUp);
    let (first, r) = (now(&h), grade(&h));
    assert!(first.0 == "+1/6" && !first.1.contains('≈') && r < was, "{first:?}");
    key(&mut h, egui::Key::PageUp);
    let k = GRADES.iter().position(|g| g.0 == first.1).unwrap();
    assert_eq!(now(&h), ("+1/6".into(), GRADES[k + 1].0.into()));
    // The exposure moved with the grade.
    let e = h.state().easel(1).unwrap();
    assert!((own(&h)[0].unwrap() as f32 - e.print.settings(1.0 / 6.0, e.now.contrast).exposure).abs() < 2e-3);
    assert!(e.print.held(e.now.contrast).abs() > 0.05);
    // Nothing of the roll nor of another frame; saved, a step for undo each.
    assert!(!h.state().settings.roll.contains_key("exposure") && h.state().settings.frames.len() == 1);
    assert!(std::fs::read_to_string(d.join("plenka.toml")).unwrap().contains("contrast"));
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert_eq!(now(&h), first);
    // As the roll: nothing of its own.
    h.get_by_label("As the roll").click();
    h.run_steps(2);
    assert_eq!((own(&h), now(&h).0.as_str()), ([None, None], "0"));
    settle(&mut h);
}

/// A contrast changed as the others are, around middle gray, is told as it
/// is: between two steps. The end of the ranges stops.
#[test]
fn between_two_steps_and_at_the_ends() {
    let d = bw_roll("print-between", 2);
    let mut h = printing(&d);
    h.state_mut().set(Some(2), "contrast", Some(toml::Value::Float(0.37)));
    h.state_mut().changed(Some(1));
    h.run_steps(2);
    assert!(now(&h).0.contains('≈') && now(&h).1.contains('≈'), "{:?}", now(&h));
    // The next step from there is a whole one.
    key(&mut h, egui::Key::ArrowUp);
    assert!(!now(&h).0.contains('≈'));
    for _ in 0..13 {
        key(&mut h, egui::Key::PageUp);
    }
    assert_eq!(now(&h).1, "5");
    for _ in 0..13 {
        key(&mut h, egui::Key::PageDown);
    }
    assert_eq!(now(&h).1, "00");
    for _ in 0..40 {
        key(&mut h, egui::Key::ArrowDown);
    }
    let e = own(&h)[0].unwrap();
    assert!(e <= 8.0 && !now(&h).0.contains('≈'), "{e}");
    assert!(h.state().toast.as_ref().unwrap().0.contains("no further"));
}

#[test]
fn a_strip_of_exposures_then_of_grades() {
    let d = bw_roll("print-strip", 3);
    let mut h = printing(&d);
    // The same place, to compare them.
    h.state_mut().view.print.one_place = true;
    h.state_mut().show_strip(Some(Vary::Exposure));
    strip_made(&mut h);
    // Seven, from lighter to darker, around what the frame has.
    let tiles = |h: &Harness<'_, App>| h.state().view.print.shades();
    let shades = tiles(&h);
    assert!(shades.len() == 7 && shades.windows(2).all(|w| w[0] >= w[1]) && shades[0] > shades[6] + 8.0, "{shades:?}");
    // One taken: the frame's, the strip as it was, not made again.
    let made = h.state().view.print.made();
    assert!(h.state().view.print.sharp(), "from the scan, not its preview");
    h.get(By::new().role(Role::Button).label_contains("exposure +1/3")).click();
    h.run_steps(2);
    assert_eq!(now(&h).0, "+1/3");
    settle(&mut h);
    assert_eq!(h.state().view.print.made(), made);
    assert_eq!(tiles(&h), shades);
    // By a key: around the new one.
    key(&mut h, egui::Key::ArrowUp);
    strip_made(&mut h);
    settle(&mut h);
    assert!(h.state().view.print.made() > made);
    h.get(By::new().role(Role::Button).label_contains("exposure +1 2/3"));
    // The grades: all seven whole ones, from 00 to 5.
    h.state_mut().show_strip(Some(Vary::Grade));
    h.state_mut().view.print.whole_grades = true;
    h.state_mut().view.print.one_place = false;
    strip_made(&mut h);
    for g in ["00", "0", "1", "2", "3", "4", "5"] {
        h.get(By::new().role(Role::Button).label(&format!("exposure +2/3, grade {g}")));
    }
    h.get(By::new().role(Role::Button).label("exposure +2/3, grade 4")).click();
    h.run_steps(2);
    assert_eq!(now(&h), ("+2/3".into(), "4".into()));
    // By halves around it, held within the grades there are.
    h.state_mut().view.print.whole_grades = false;
    h.state_mut().show_strip(Some(Vary::Grade));
    strip_made(&mut h);
    for g in ["2½", "5"] {
        h.get(By::new().role(Role::Button).label(&format!("exposure +2/3, grade {g}")));
    }
    // Escape: the picture, then the tool left, then the light table.
    key(&mut h, egui::Key::Escape);
    assert!(h.state().printing() && !h.state().strip_shown());
    key(&mut h, egui::Key::Escape);
    assert!(!h.state().printing() && h.state().view.open);
    settle(&mut h);
}

#[test]
fn a_place_again_and_again() {
    let d = bw_roll("print-place", 3);
    let mut h = printing(&d);
    h.state_mut().view.print.one_place = true;
    h.state_mut().show_strip(Some(Vary::Exposure));
    strip_made(&mut h);
    let middle = h.state().view.print.shades();
    // Moved to the light end of the ramp, made again there.
    let at = h.get_by_label("Place of the strip").rect();
    let made = h.state().view.print.made();
    drag(&mut h, at.center(), at.right_center() - egui::vec2(2.0, 0.0));
    strip_made(&mut h);
    let light = h.state().view.print.shades();
    assert!(h.state().view.print.made() > made && light[3] > middle[3] + 10.0, "{middle:?} {light:?}");
    // The grades have a place of their own.
    h.state_mut().show_strip(Some(Vary::Grade));
    strip_made(&mut h);
    let grades = h.state().view.print.shades();
    assert!((grades[3] - light[3]).abs() > 5.0, "{grades:?}");
    // Back to the exposures: where it was left. Another frame: no strip.
    h.state_mut().show_strip(Some(Vary::Exposure));
    strip_made(&mut h);
    assert_eq!(h.state().view.print.shades(), light);
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    assert!(h.state().selected == Some(2) && h.state().printing() && !h.state().strip_shown());
    settle(&mut h);
}

/// On color, the exposure alone, whatever contrast the frame has; on slides,
/// nothing.
#[test]
fn color_negatives_and_slides() {
    let d = synthetic_roll("print-color", 2);
    let mut h = printing(&d);
    h.state_mut().set(Some(2), "contrast", Some(toml::Value::Float(0.4)));
    h.state_mut().changed(Some(1));
    h.run_steps(2);
    assert_eq!(now(&h).0, "0");
    key(&mut h, egui::Key::ArrowUp);
    key(&mut h, egui::Key::PageUp);
    assert_eq!((now(&h).0.as_str(), own(&h)[1]), ("+1/3", Some(0.4)));
    h.state_mut().show_strip(Some(Vary::Exposure));
    strip_made(&mut h);
    settle(&mut h);
    h.get_by_label("As the roll").click();
    h.run_steps(2);
    assert_eq!(own(&h), [None, Some(0.4)]);
    key(&mut h, egui::Key::Escape);
    key(&mut h, egui::Key::T);
    assert!(!h.state().printing());
    h.state_mut().set(None, "film", Some(toml::Value::String("slide".into())));
    h.state_mut().setting_changed("film", None);
    settle(&mut h);
    key(&mut h, egui::Key::T);
    assert!(!h.state().printing() && h.state().easel(1).is_none());
}

/// One tool in hand at a time; left for the Negative view, from which it goes
/// back to the positive.
#[test]
fn the_tool_among_the_others() {
    let d = bw_roll("print-tools", 2);
    let mut h = printing(&d);
    for (k, tool) in [(egui::Key::M, Tool::Masks), (egui::Key::S, Tool::Retouch), (egui::Key::C, Tool::Crop), (egui::Key::G, Tool::Ring)] {
        h.state_mut().show_strip(Some(Vary::Exposure));
        h.run_steps(2);
        key(&mut h, k);
        assert!(h.state().view.has(tool) && !h.state().printing(), "{tool:?}");
        key(&mut h, egui::Key::T);
        assert!(h.state().printing() && !h.state().strip_shown(), "{tool:?}");
    }
    key(&mut h, egui::Key::N);
    assert!(!h.state().printing());
    key(&mut h, egui::Key::T);
    assert!(h.state().printing() && !h.state().view.look.scan);
    settle(&mut h);
}

/// The variants by stops and half grades: the frame's, or the whole roll's
/// from its own settings.
#[test]
fn the_variants_in_stops() {
    let d = bw_roll("print-ring", 3);
    let mut h = harness(d.to_path_buf(), false);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().open_view();
    settle(&mut h);
    key(&mut h, egui::Key::G);
    ring_rendered(&mut h);
    h.get_by_label("Stops").click();
    h.run_steps(2);
    ring_rendered(&mut h);
    h.get_by_label("Darker, more contrast").click();
    h.run_steps(2);
    let (stops, grade) = now(&h);
    assert!(stops == "+1/3" && !grade.contains('≈') && own(&h)[1].unwrap() > 0.0, "{stops} {grade}");
    settle(&mut h);
    ring_rendered(&mut h);
    h.get_by_label("Lighter").click();
    h.run_steps(2);
    assert_eq!(now(&h), ("0".into(), grade.clone()));
    // The whole roll: the highlights held from the roll's own exposure.
    h.state_mut().reset_frames(&[1]);
    h.state_mut().choose_target(Target::Roll);
    settle(&mut h);
    ring_rendered(&mut h);
    let before = h.state().roll_print().unwrap();
    let was = h.state().number(None, "exposure").unwrap().0;
    h.get_by_label("More contrast").click();
    h.run_steps(2);
    let roll = &h.state().settings.roll;
    let (e, c) = (roll["exposure"].as_float().unwrap() as f32, roll["contrast"].as_float().unwrap() as f32);
    assert!(h.state().settings.frames.is_empty() && c > 0.0);
    assert!((e - was - before.held(c)).abs() < 3e-3 && before.stops(Settings { exposure: e, contrast: c }).abs() < 0.01, "{was} {e} {c}");
    settle(&mut h);
}

/// A mask's exposure in stops: burnt in darkens, kept in EV in the file.
#[test]
fn a_mask_burnt_in() {
    let d = bw_roll("print-mask", 2);
    let mut h = harness(d.to_path_buf(), false);
    settle(&mut h);
    h.state_mut().set(Some(2), "zone", Some(toml::Value::Array(vec![toml::Value::String("circle:1.5,1,0.5,0.5;exposure=-0.7".into())])));
    h.state_mut().changed(Some(1));
    h.state_mut().select(1);
    h.state_mut().open_view();
    settle(&mut h);
    key(&mut h, egui::Key::M);
    h.state_mut().view.zones.chosen = Some(0);
    h.run_steps(2);
    let zone = |h: &Harness<'_, App>| Zone::parse(h.state().settings.frames[&2]["zone"].as_array().unwrap()[0].as_str().unwrap()).unwrap().exposure;
    h.get_by_role_and_label(Role::Slider, "Exposure");
    h.get_by_label("Stops").click();
    h.run_steps(3);
    // Shown otherwise, not changed.
    assert_eq!(zone(&h), -0.7);
    let slider = h.get_by_role_and_label(Role::Slider, "Local exposure").rect();
    let e = h.state().easel(1).unwrap();
    let stop = e.print.local_stop(e.now.contrast);
    drag(&mut h, slider.center(), slider.right_center());
    let burnt = zone(&h);
    let steps = -burnt / stop * 3.0;
    assert!((-3.0..-1.0).contains(&burnt) && (steps - steps.round()).abs() < 0.01, "{burnt}, {stop} EV a stop");
    h.get_by_label("EV").click();
    h.run_steps(2);
    assert_eq!(zone(&h), burnt);
    settle(&mut h);
}

/// Tiles asked for a roll that come once another is open are not its own.
#[test]
fn tiles_late_from_another_roll() {
    let (d, other) = (bw_roll("print-late", 2), bw_roll("print-late-other", 2));
    let mut h = printing(&d);
    h.state_mut().show_strip(Some(Vary::Exposure));
    strip_made(&mut h);
    let late = h.state().view.print.made();
    let ctx = h.ctx.clone();
    h.state_mut().open(&ctx, &other);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().open_view();
    settle(&mut h);
    h.state_mut().open_print(true);
    h.state_mut().show_strip(Some(Vary::Exposure));
    strip_made(&mut h);
    let shades = h.state().view.print.shades();
    let black = egui::ColorImage::new([1, 1], vec![egui::Color32::BLACK]);
    for key in 0..=late {
        h.state_mut().strip_tile(&ctx, key, 3, Ok(black.clone()));
        h.state_mut().ring_tile(&ctx, key, 3, Ok(black.clone()));
    }
    assert_eq!(h.state().view.print.shades(), shades);
    // What cannot be rendered is said, by the work under way alone.
    let now = h.state().view.print.made();
    h.state_mut().strip_tile(&ctx, late, 3, Err("late".into()));
    h.state_mut().strip_tile(&ctx, now, 3, Err("no memory".into()));
    h.run_steps(2);
    assert_eq!(h.state().view.print.failed(), Some("no memory"));
}
