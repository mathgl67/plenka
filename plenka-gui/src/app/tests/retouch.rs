// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Retouch tool: strokes painted on the picture, moved, their source.

use super::*;
use plenka_filmscan::retouch::{Kind, Stamp};

/// The roll `name` of 3 frames, its second one in the frame view, the tool
/// taken up; and the middle of the picture on the screen.
fn retouching(name: &str) -> (plenka_roll::testutil::TmpDir, Harness<'static, App>, egui::Pos2) {
    let d = synthetic_roll(name, 3);
    let mut h = harness(d.clone(), false);
    // Only a gesture saves here, not the time that passes.
    h.state_mut().saving.autosave_delay = Duration::from_secs(3600);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().open_view();
    settle(&mut h);
    h.key_press(egui::Key::Q);
    h.run_steps(2);
    assert!(h.state().retouching());
    settle(&mut h);
    let c = h.state().view.on_screen_at.unwrap().center();
    (d, h, c)
}

/// The strokes frame `n` has of its own, as plenka.toml has them.
fn own(h: &Harness<'_, App>, n: u32) -> Vec<Stamp> {
    let list = h.state().settings.frames.get(&n).and_then(|t| t.get("retouch")).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    list.iter().map(|v| Stamp::parse(v.as_str().unwrap()).unwrap()).collect()
}

fn click(h: &mut Harness<'_, App>, p: egui::Pos2) {
    drag_through(h, &[p]);
}

/// The main button pressed at the first place, released at the last.
fn drag_through(h: &mut Harness<'_, App>, path: &[egui::Pos2]) {
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.event(egui::Event::PointerMoved(path[0]));
    h.run_steps(1);
    h.event(button(path[0], true));
    h.run_steps(1);
    for &p in &path[1..] {
        h.event(egui::Event::PointerMoved(p));
        h.run_steps(1);
    }
    h.event(button(path[path.len() - 1], false));
    h.run_steps(2);
}

#[test]
fn a_speck_covered_moved_and_undone() {
    let (d, mut h, c) = retouching("retouch-speck");
    // The scan the view shows is where a source is looked for.
    let path = h.state().frames[1].path.clone();
    let full = h.state().work.viewer.loaded(&path).expect("loaded");
    assert_eq!(full.long_edge(), full.whole().scan.0.max(full.whole().scan.1));
    let zoom = h.state().view.look.zoom.scale;
    click(&mut h, c);
    let first = own(&h, 2);
    assert!(matches!(&first[..], [Stamp { kind: Kind::Heal, points, from: Some(_), .. }] if points.len() == 1), "{first:?}");
    // The frame's alone, saved at once, chosen, the picture not moved.
    assert!(own(&h, 1).is_empty() && h.state().view.retouch.chosen == Some(0) && h.state().view.look.zoom.scale == zoom);
    assert!(std::fs::read_to_string(d.join("plenka.toml")).unwrap().contains("heal:"));
    settle(&mut h);
    // Dragged: moved with its source. Its source alone, by its outline.
    drag(&mut h, c, c + egui::vec2(80.0, 30.0));
    let second = own(&h, 2);
    assert!(second.len() == 1 && second[0].from == first[0].from && second[0].points[0].0 > first[0].points[0].0 + 0.05, "{second:?}");
    let at = {
        let on = h.state().strokes_shown(1, h.state().on_screen(1).unwrap().orient).unwrap();
        on.source_at(0, h.state().view.on_screen_at.unwrap())
    };
    drag(&mut h, at, at + egui::vec2(0.0, 60.0));
    let third = own(&h, 2);
    let (was, now) = (second[0].from.unwrap(), third[0].from.unwrap());
    assert!(third[0].points == second[0].points && (now.0 - was.0).abs() < 0.03 && now.1 > was.1 + 0.05, "{was:?} {now:?}");
    // Another source, wider, then every step undone.
    h.key_press(egui::Key::Slash);
    h.run_steps(2);
    let fourth = own(&h, 2);
    assert!(fourth[0].from != third[0].from && fourth[0].points == third[0].points);
    h.key_press(egui::Key::CloseBracket);
    h.run_steps(2);
    assert!(own(&h, 2)[0].size > fourth[0].size);
    h.state_mut().save();
    for want in [&fourth[..], &third, &second, &first, &[]] {
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run_steps(2);
        assert_eq!(own(&h, 2), want);
    }
    settle(&mut h);
}

#[test]
fn a_hair_a_clone_and_the_keys() {
    let (_d, mut h, c) = retouching("retouch-hair");
    drag_through(&mut h, &[c, c + egui::vec2(60.0, 0.0), c + egui::vec2(120.0, 0.0), c + egui::vec2(120.0, 60.0)]);
    let hair = own(&h, 2);
    assert!(hair.len() == 1 && hair[0].points.len() >= 3, "{hair:?}");
    // On it: chosen, not painted over. Beside: another, a clone.
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().view.retouch.chosen.is_none() && h.state().retouching());
    click(&mut h, c + egui::vec2(90.0, 0.0));
    assert!(own(&h, 2) == hair && h.state().view.retouch.chosen == Some(0));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    h.get_by_label("Clone").click();
    h.run_steps(2);
    click(&mut h, c - egui::vec2(100.0, 40.0));
    let two = own(&h, 2);
    assert!(two.len() == 2 && two[1].kind == Kind::Clone && two[1].from.is_some(), "{two:?}");
    // Back to Heal: the stroke chosen.
    h.get_by_label("Heal").click();
    h.run_steps(2);
    assert!(own(&h, 2)[1].kind == Kind::Heal);
    h.key_press(egui::Key::O);
    h.run_steps(2);
    assert!(h.state().view.retouch.hidden);
    // Space moves the image; Delete, the stroke and never the frame.
    h.key_down(egui::Key::Space);
    drag(&mut h, c, c + egui::vec2(40.0, 0.0));
    h.key_up(egui::Key::Space);
    h.run_steps(2);
    assert_eq!(own(&h, 2).len(), 2);
    for _ in 0..2 {
        h.key_press(egui::Key::Delete);
        h.run_steps(2);
        assert!(own(&h, 2) == hair && h.state().delete.is_empty());
    }
    // Not copied with the frame's settings, kept by a reset.
    assert!(!h.state().frame_settings_text(1).contains("retouch"));
    h.state_mut().reset_frames(&[1]);
    assert_eq!(own(&h, 2), hair);
    // One tool at a time.
    for key in [egui::Key::D, egui::Key::K, egui::Key::G, egui::Key::C, egui::Key::N] {
        h.key_press(key);
        h.run_steps(2);
        assert!(!h.state().retouching(), "{key:?}");
        h.key_press(key);
        h.run_steps(2);
        h.key_press(egui::Key::Q);
        h.run_steps(2);
        assert!(h.state().retouching() && !h.state().masking() && !h.state().view.cropping && !h.state().view.compare, "{key:?}");
    }
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().view.open && !h.state().retouching());
    settle(&mut h);
}

/// The roll's strokes, changed on a frame, become that frame's.
#[test]
fn strokes_of_the_roll() {
    let (_d, mut h, c) = retouching("retouch-roll");
    h.state_mut().set(None, "retouch", Some(toml::Value::Array(vec!["heal:0.1:0.3,0.3".into(), "heal:0.1:0.6,0.3".into()])));
    h.state_mut().changed(None);
    settle(&mut h);
    h.get_by_label("The roll's strokes: changed here, they become frame 2's own");
    click(&mut h, c);
    assert!(own(&h, 2).len() == 3 && own(&h, 1).is_empty());
    h.get_by_label("Clear all").click();
    h.run_steps(2);
    // None, over the roll's.
    assert!(own(&h, 2).is_empty() && h.state().settings.frames[&2].contains_key("retouch") && h.state().stamps_of(0).len() == 2);
    settle(&mut h);
}
