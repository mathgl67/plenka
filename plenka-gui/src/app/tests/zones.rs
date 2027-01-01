// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Masks tool: shapes drawn on the picture, their settings, copied.

use super::*;
use crate::app::views::Tool;
use plenka_filmscan::zone::{Shape, Zone};

/// The roll `name` of 3 frames, its second one in the frame view, the tool
/// taken up.
fn masking(name: &str) -> (plenka_roll::testutil::TmpDir, Harness<'static, App>) {
    let d = synthetic_roll(name, 3);
    let mut h = harness(d.clone(), false);
    // Only a gesture saves here, not the time that passes.
    h.state_mut().saving.autosave_delay = Duration::from_secs(3600);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().open_view();
    settle(&mut h);
    h.key_press(egui::Key::M);
    h.run_steps(2);
    assert!(h.state().masking());
    (d, h)
}

/// The masks frame `n` has of its own, as plenka.toml has them.
fn own(h: &Harness<'_, App>, n: u32) -> Vec<Zone> {
    let list = h.state().settings.frames.get(&n).and_then(|t| t.get("zone")).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    list.iter().map(|v| Zone::parse(v.as_str().unwrap()).unwrap()).collect()
}

/// An undo that brings a mask back leaves the one chosen chosen, not the one
/// now at its place; one that takes it away lets go.
#[test]
fn the_mask_chosen_after_an_undo() {
    let (_d, mut h) = masking("mask-chosen");
    let c = middle(&h);
    let (left, right) = (c - egui::vec2(150.0, 0.0), c + egui::vec2(150.0, 0.0));
    for at in [left, right] {
        h.get_by_label("Circle").click();
        h.run_steps(2);
        drag(&mut h, at, at + egui::vec2(50.0, 40.0));
    }
    let two = own(&h, 2);
    assert_eq!((two.len(), h.state().view.zones.chosen), (2, Some(1)));
    h.state_mut().view.zones.chosen = Some(0);
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    h.state_mut().view.zones.chosen = Some(0);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert_eq!((own(&h, 2), h.state().view.zones.chosen), (two, Some(1)));
    // The mask itself undone.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert_eq!((own(&h, 2).len(), h.state().view.zones.chosen), (1, None));
    settle(&mut h);
}

/// The middle of the picture on the screen: the canvas', the whole image
/// fitting it.
fn middle(h: &Harness<'_, App>) -> egui::Pos2 {
    let strip = h.get_by_label("Take a shape, then drag on the picture: a part of it made lighter or darker, as when dodging and burning under the enlarger.").rect();
    egui::pos2(strip.left() / 2.0, 400.0)
}

fn circle(z: &Zone) -> ((f64, f64), (f64, f64)) {
    match z.shape {
        Shape::Circle { center, radii, .. } => (center, radii),
        _ => panic!("{z:?}"),
    }
}

#[test]
fn a_circle_drawn_set_moved_and_undone() {
    let (d, mut h) = masking("mask-circle");
    let c = middle(&h);
    // Without a tile, a drag moves the image: no mask.
    drag(&mut h, c, c + egui::vec2(60.0, 40.0));
    assert!(own(&h, 2).is_empty());
    h.get_by_label("Circle").click();
    h.run_steps(2);
    drag(&mut h, c, c + egui::vec2(90.0, 60.0));
    let zones = own(&h, 2);
    let (at, radii) = circle(&zones[0]);
    assert!(zones.len() == 1 && (radii.0 / radii.1 - 1.5).abs() < 0.02, "{zones:?}");
    // Saved at once, the frame's alone; the tile put back.
    assert!(std::fs::read_to_string(d.join("plenka.toml")).unwrap().contains("circle:"));
    assert!(own(&h, 1).is_empty() && own(&h, 3).is_empty() && h.state().view.zones.creating.is_none());
    // Its sliders: darker, the preview follows.
    settle(&mut h);
    let before = h.state().frames[1].histogram.clone();
    let r = h.get(By::new().role(Role::Slider).label("Exposure")).rect();
    drag(&mut h, r.center(), r.left_center() + egui::vec2(r.width() * 0.2, 0.0));
    let dark = own(&h, 2)[0].exposure;
    assert!((-3.0..-1.0).contains(&dark), "{dark}");
    settle(&mut h);
    assert!(before.is_some() && h.state().frames[1].histogram != before);
    // Moved by its pin, sized by a handle.
    drag(&mut h, c, c + egui::vec2(-30.0, 20.0));
    let (moved, same) = circle(&own(&h, 2)[0]);
    assert!(moved.0 < at.0 - 0.05 && moved.1 > at.1 + 0.03 && same == radii);
    let c2 = c + egui::vec2(-30.0, 20.0);
    drag(&mut h, c2 + egui::vec2(90.0, 0.0), c2 + egui::vec2(135.0, 0.0));
    let (still, wide) = circle(&own(&h, 2)[0]);
    assert!(still == moved && (wide.0 / radii.0 - 1.5).abs() < 0.03 && wide.1 == radii.1, "{wide:?} {radii:?}");
    // Each gesture a step, however fast: size, place, exposure, drawing.
    for want in [Some((moved, radii, dark)), Some((at, radii, dark)), Some((at, radii, 0.0)), None] {
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run_steps(2);
        let now = own(&h, 2);
        assert_eq!(now.first().map(|z| (circle(z).0, circle(z).1, z.exposure)), want);
    }
    settle(&mut h);
}

#[test]
fn the_list_of_masks() {
    let (_d, mut h) = masking("mask-list");
    let c = middle(&h);
    // A click sets one of a usual size; Escape puts a tile back, first.
    h.get_by_label("Gradient").click();
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().masking() && h.state().view.zones.creating.is_none());
    h.get_by_label("Gradient").click();
    h.run_steps(2);
    h.event(egui::Event::PointerMoved(c));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: c, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.run_steps(2);
    assert!(matches!(own(&h, 2)[..], [Zone { shape: Shape::Gradient { .. }, .. }]));
    // Another, hidden, turned inside out.
    h.get_by_label("Duplicate Gradient 1").click();
    h.run_steps(2);
    assert_eq!((own(&h, 2).len(), h.state().view.zones.chosen), (2, Some(1)));
    h.get_by_label("Hide Gradient 2").click();
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("Invert")).click();
    h.run_steps(2);
    let zones = own(&h, 2);
    assert!(!zones[0].off && !zones[0].invert && zones[1].off && zones[1].invert);
    // Delete: the mask, not the frame.
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert!(own(&h, 2).len() == 1 && h.state().delete.is_empty());
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert!(own(&h, 2).len() == 1 && h.state().delete.is_empty(), "none chosen");
    // Reset, the frame keeps its masks.
    h.state_mut().reset_frames(&[1]);
    assert_eq!(own(&h, 2).len(), 1);
    // The tool gives way to the others, and to the light table.
    for key in [egui::Key::C, egui::Key::G, egui::Key::A, egui::Key::N] {
        h.key_press(key);
        h.run_steps(2);
        assert!(!h.state().masking(), "{key:?}");
        h.key_press(key);
        h.run_steps(2);
        h.key_press(egui::Key::M);
        h.run_steps(2);
        assert!(h.state().masking() && !h.state().view.has(Tool::Crop) && !h.state().view.has(Tool::Ring) && !h.state().view.has(Tool::Compare), "{key:?}");
    }
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().view.open && !h.state().masking());
    settle(&mut h);
}

/// Copied, a mask goes to the same place of the other frames' pictures;
/// the settings copied leave the masks out.
#[test]
fn masks_copied_to_other_frames() {
    let (_d, mut h) = masking("mask-copy");
    let c = middle(&h);
    h.get_by_label("Circle").click();
    h.run_steps(2);
    drag(&mut h, c, c + egui::vec2(50.0, 50.0));
    let from = own(&h, 2);
    // Frame 3's picture is 1 mm to the right of the scan's.
    h.state_mut().set(Some(3), "picture", Some(toml::Value::String("1,0,2.17,2.11".into())));
    h.state_mut().setting_changed("picture", Some(2));
    settle(&mut h);
    h.event(egui::Event::Copy);
    h.run_steps(1);
    let text = h.output().platform_output.commands.iter().find_map(|c| match c {
        egui::OutputCommand::CopyText(t) => Some(t.clone()),
        _ => None,
    });
    let text = text.expect("copied");
    assert!(text.starts_with("masks"), "{text}");
    h.state_mut().click(2, crate::app::selection::Click::Toggle);
    h.run_steps(1);
    h.event(egui::Event::Paste(text));
    h.run_steps(2);
    assert_eq!((own(&h, 1).len(), own(&h, 2).len(), own(&h, 3).len()), (0, 2, 1));
    let (a, b) = (circle(&from[0]), circle(&own(&h, 3)[0]));
    // Its middle: 1 + 2.17 / 2 for 3.175 / 2.
    assert!((b.0 .0 - a.0 .0 - (2.085 - 1.5875)).abs() < 0.03 && (b.0 .1 - a.0 .1).abs() < 0.03 && a.1 == b.1, "{a:?} {b:?}");
    assert!(!h.state().frame_settings_text(1).contains("zone"));
    // An empty list too: nothing changes.
    let had = own(&h, 2).len();
    assert!(h.state_mut().paste_zones("masks = []") && own(&h, 2).len() == had);
    // Nonsense is refused.
    let n = own(&h, 2).len();
    assert!(h.state_mut().paste_zones("masks = [\"circle:1\"]") && !h.state_mut().paste_zones("contrast = 0.1"));
    assert_eq!(own(&h, 2).len(), n);
    settle(&mut h);
}

/// Pasted on frames turned another way, a mask is where it was seen.
#[test]
fn a_mask_pasted_on_a_turned_frame() {
    let (_d, mut h) = masking("mask-turned");
    let c = middle(&h);
    for (key, value) in [("rotate", toml::Value::from("90")), ("mirror", true.into())] {
        h.state_mut().set(Some(3), key, Some(value));
        h.state_mut().setting_changed(key, Some(2));
    }
    settle(&mut h);
    // Towards the top left of the picture shown.
    h.get_by_label("Circle").click();
    h.run_steps(2);
    drag(&mut h, c + egui::vec2(-80.0, -120.0), c + egui::vec2(-40.0, -100.0));
    let text = {
        h.event(egui::Event::Copy);
        h.run_steps(1);
        h.output().platform_output.commands.iter().find_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None }).unwrap()
    };
    h.state_mut().click(2, crate::app::selection::Click::Toggle);
    h.event(egui::Event::Paste(text));
    h.run_steps(2);
    // Its render, once in view: turned, unlike the other's.
    h.state_mut().select(2);
    settle(&mut h);
    let turned = h.state().view.detail.as_ref().unwrap().orient;
    assert_eq!(turned, crate::work::Orient::new(true, 90));
    // From the middle of each, as it is seen, in mm.
    let seen = |i: usize, z: &Zone| {
        let a = h.state();
        let s = a.shown_of(i, if i == 2 { turned } else { Default::default() }).unwrap();
        let img = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(1.0));
        let place = s.screen(circle(z).0, img);
        // As fractions of the picture, by its size in mm.
        let far = |q: egui::Pos2| { let (p, o) = (s.mm(q, img), s.mm(img.min, img)); (p.0 - o.0).hypot(p.1 - o.1) };
        let side = (far(egui::pos2(1.0, 0.0)), far(egui::pos2(0.0, 1.0)));
        ((place.x as f64 - 0.5) * side.0, (place.y as f64 - 0.5) * side.1)
    };
    let (a, b) = (seen(1, &own(&h, 2)[0]), seen(2, &own(&h, 3)[0]));
    assert!(a.0 < -0.1 && a.1 < -0.1 && (a.0 - b.0).abs() < 0.03 && (a.1 - b.1).abs() < 0.03, "{a:?} {b:?}");
    settle(&mut h);
}

/// The masks a frame has from the roll become its own once changed; all
/// deleted, it has none.
#[test]
fn the_rolls_masks_on_a_frame() {
    let (_d, mut h) = masking("mask-roll");
    h.state_mut().set(None, "zone", Some(toml::Value::Array(vec!["circle:1,1,0.5,0.5;exposure=1".into(), "brush".into()])));
    h.state_mut().changed(None);
    h.run_steps(2);
    h.get_by_label("Hide Circle 1").click();
    h.run_steps(2);
    assert!(own(&h, 2)[0].off && own(&h, 1).is_empty());
    h.get_by_label("Clear all").click();
    h.run_steps(2);
    assert!(h.state().zones_of(1).is_empty() && h.state().zones_of(0).len() == 2);
    settle(&mut h);
}

/// Where the tool draws is where the render has its pixels.
#[test]
fn the_tool_and_the_render_agree() {
    let (_d, mut h) = masking("mask-place");
    for (key, value) in [("angle", toml::Value::Float(6.0)), ("mirror", true.into()), ("rotate", "90".into()), ("picture", "0.6,0.3,2,1.5".into())] {
        h.state_mut().set(Some(2), key, Some(value));
        h.state_mut().setting_changed(key, Some(1));
        settle(&mut h);
        let a = h.state();
        let shown = a.shown_of(1, Default::default()).unwrap();
        let res = a.resolved.as_ref().unwrap();
        let (proxy, m) = (a.frames[1].proxy.as_ref().unwrap(), a.frames[1].measured.as_ref().unwrap());
        let cut = proxy.cut(&res.frames[&2], a.work.analysis.as_ref().unwrap(), m);
        let (w, ht) = (cut.img.width as f64, cut.img.height as f64);
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.5, 0.5), (0.2, 1.0)] {
            let (p, q) = (shown.place.at(u * shown.size.0, v * shown.size.1), cut.place.at(u * w, v * ht));
            let pixel = cut.place.dx.0.hypot(cut.place.dx.1);
            assert!((p.0 - q.0).hypot(p.1 - q.1) < 1.5 * pixel, "{key}: {p:?} {q:?}");
        }
        // A smaller render, drawn where it says it is, covers the same film.
        let small = proxy.reduced(97);
        let picture = proxy.picture(&res.frames[&2], a.work.analysis.as_ref().unwrap(), m);
        let cut = small.cut(&res.frames[&2], a.work.analysis.as_ref().unwrap(), m);
        let [l, t, r, b] = small.covered(picture);
        for (at, q) in [((l, t), (0.0, 0.0)), ((r, b), (cut.img.width as f64, cut.img.height as f64))] {
            let (p, q) = (shown.place.at(at.0, at.1), cut.place.at(q.0, q.1));
            assert!((p.0 - q.0).hypot(p.1 - q.1) < 0.1 * cut.place.dx.0.hypot(cut.place.dx.1), "{key}: {p:?} {q:?}");
        }
    }
}

/// A click at `p`, the keys `modifiers` held.
fn click(h: &mut Harness<'_, App>, p: egui::Pos2, modifiers: egui::Modifiers) {
    h.event(egui::Event::PointerMoved(p));
    for pressed in [true, false] {
        h.event_modifiers(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers }, modifiers);
        h.run_steps(1);
    }
    h.run_steps(1);
}

#[test]
fn a_mask_painted_and_erased() {
    let (_d, mut h) = masking("mask-brush");
    let c = middle(&h);
    h.get_by_role_and_label(Role::Button, "Brush").click();
    h.run_steps(2);
    // A stroke starts a mask, the next ones go on it.
    drag(&mut h, c, c + egui::vec2(100.0, 0.0));
    let first = own(&h, 2);
    assert!(matches!(&first[..], [Zone { shape: Shape::Brush, strokes, .. }] if strokes.len() == 1 && strokes[0].points.len() == 2 && !strokes[0].erase), "{first:?}");
    // Dots, as quick as a double click: painted, not zoomed.
    let zoom = h.state().view.look.zoom.scale;
    click(&mut h, c + egui::vec2(0.0, 60.0), Default::default());
    click(&mut h, c + egui::vec2(0.0, 60.0), Default::default());
    assert_eq!((own(&h, 2).len(), own(&h, 2)[0].strokes.len(), h.state().view.look.zoom.scale), (1, 3, zoom));
    // Larger; Ctrl erases.
    h.key_press(egui::Key::CloseBracket);
    h.run_steps(2);
    click(&mut h, c, egui::Modifiers::COMMAND);
    let strokes = own(&h, 2)[0].strokes.clone();
    assert!(strokes[3].erase && (strokes[3].size / strokes[0].size - 1.2).abs() < 0.05, "{strokes:?}");
    // One stroke undone; Space moves the image, painting nothing.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert_eq!(own(&h, 2)[0].strokes.len(), 3);
    h.key_down(egui::Key::Space);
    drag(&mut h, c, c + egui::vec2(40.0, 0.0));
    h.key_up(egui::Key::Space);
    h.run_steps(2);
    assert_eq!(own(&h, 2)[0].strokes.len(), 3);
    // Escape: the brush, then the tool.
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().masking() && h.state().view.zones.painting.is_none());
    // On a circle: its Erase takes away, it stays a circle.
    h.get_by_label("Circle").click();
    h.run_steps(2);
    drag(&mut h, c + egui::vec2(-200.0, 0.0), c + egui::vec2(-100.0, 80.0));
    h.get_by_label("Erase").click();
    h.run_steps(2);
    drag(&mut h, c + egui::vec2(-220.0, 0.0), c + egui::vec2(-180.0, 30.0));
    let zones = own(&h, 2);
    assert!(matches!(zones[1].shape, Shape::Circle { .. }) && zones[1].strokes.len() == 1 && zones[1].strokes[0].erase && zones[0].strokes.len() == 3, "{zones:?}");
    settle(&mut h);
}

/// A mask holds only so many points: refused before the settings no longer
/// read.
#[test]
fn a_mask_full_of_strokes() {
    let (_d, mut h) = masking("mask-full");
    let c = middle(&h);
    let points: Vec<String> = (0..plenka_filmscan::zone::MAX_POINTS).map(|i| format!("{},{}", i % 300, i / 300)).collect();
    let full = format!("brush;exposure=0.1;paint=1,0.5,1:{}", points.join(" "));
    h.state_mut().set(Some(2), "zone", Some(toml::Value::Array(vec![full.into()])));
    h.state_mut().changed(Some(1));
    h.state_mut().view.zones.chosen = Some(0);
    h.run_steps(2);
    h.get_by_label("Paint").click();
    h.run_steps(2);
    click(&mut h, c, Default::default());
    let a = h.state();
    assert!(a.resolved.is_ok() && own(&h, 2)[0].strokes.len() == 1 && a.view.zones.painting.is_none());
    settle(&mut h);
}

/// Painting, the image stays where it is and as large: nothing that comes
/// and goes with the renders moves it.
#[test]
fn the_image_stays_still_while_painting() {
    let (_d, mut h) = masking("mask-still");
    still_while_painting(&mut h);
}

fn still_while_painting(h: &mut Harness<'_, App>) {
    let c = middle(h);
    let was = h.state().view.on_screen_at.unwrap();
    h.get_by_role_and_label(Role::Button, "Brush").click();
    h.run_steps(3);
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.event(egui::Event::PointerMoved(c));
    h.event(button(c, true));
    let mut seen = Vec::new();
    for k in 0..40 {
        h.event(egui::Event::PointerMoved(c + egui::vec2(k as f32 * 4.0, (k % 7) as f32 * 5.0)));
        h.step();
        std::thread::sleep(Duration::from_millis(15));
        seen.push(h.state().view.on_screen_at.unwrap());
    }
    h.event(button(c + egui::vec2(160.0, 0.0), false));
    for _ in 0..40 {
        h.step();
        std::thread::sleep(Duration::from_millis(15));
        seen.push(h.state().view.on_screen_at.unwrap());
    }
    let off = seen.iter().map(|r| (r.min - was.min).length().max((r.max - was.max).length())).fold(0.0, f32::max);
    assert!(off < 0.01, "{off} points: {was:?} {:?}", seen.iter().max_by(|a, b| (a.min - was.min).length().total_cmp(&(b.min - was.min).length())));
}

/// The same on a real roll, whose previews are reduced:
/// `PLENKA_GUI_ROLL=copy cargo test --release -p plenka-gui on_a_real_roll -- --ignored`
#[test]
#[ignore]
fn still_on_a_real_roll() {
    let Some(d) = std::env::var_os("PLENKA_GUI_ROLL") else { return };
    let mut h = harness(d.into(), false);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().open_view();
    settle(&mut h);
    h.key_press(egui::Key::M);
    h.run_steps(2);
    still_while_painting(&mut h);
}

/// In a window where the bar just fits: what it shows during a render does
/// not send it to a second row, which would shrink the image.
#[test]
fn the_bar_keeps_its_height_during_a_render() {
    for width in [1280, 1320, 1360] {
        let d = synthetic_roll("mask-bar", 2);
        let mut h = harness_sized(d.clone(), false, egui::vec2(width as f32, 900.0));
        settle(&mut h);
        h.state_mut().select(1);
        h.state_mut().open_view();
        settle(&mut h);
        h.key_press(egui::Key::M);
        h.run_steps(2);
        still_while_painting(&mut h);
    }
}

/// The area painted is in red under the brush, on a mask that changes the
/// picture too; O takes it away, as the panel's box does.
#[test]
fn the_area_shows_under_the_brush() {
    let (_d, mut h) = masking("mask-red");
    let c = middle(&h);
    h.state_mut().set(Some(2), "zone", Some(toml::Value::Array(vec!["brush;exposure=-1;paint=0.4,0.5,1:1,1 1.5,1".into()])));
    h.state_mut().changed(Some(1));
    h.state_mut().view.zones.chosen = Some(0);
    h.run_steps(3);
    assert!(!h.state().view.zones.tinted, "it has settings, the brush is not in hand");
    h.get_by_label("Paint").click();
    h.run_steps(2);
    assert!(h.state().view.zones.tinted);
    drag(&mut h, c, c + egui::vec2(50.0, 20.0));
    assert!(h.state().view.zones.tinted && own(&h, 2)[0].strokes.len() == 2);
    h.key_press(egui::Key::O);
    h.run_steps(2);
    assert!(!h.state().view.zones.tinted);
    h.get(By::new().role(Role::CheckBox).label("Always show the mask in red (O)")).click();
    h.run_steps(2);
    assert!(h.state().view.zones.tinted);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().view.zones.tinted);
    settle(&mut h);
}

/// Grain, sharpness and the edges followed: from the panel to the frame's
/// mask, the red then made from the picture.
#[test]
fn a_mask_follows_the_edges_from_the_panel() {
    let (_d, mut h) = masking("mask-follow");
    h.state_mut().set(Some(2), "zone", Some(toml::Value::Array(vec!["circle:1.5,1,0.5,0.4;grain=0.5;sharpen=-0.5".into()])));
    h.state_mut().changed(Some(1));
    h.state_mut().view.zones.chosen = Some(0);
    h.state_mut().view.zones.tint = true;
    settle(&mut h);
    // Its settings open the group.
    assert!(h.query_all_by_label("Sharpen").next().is_some());
    h.get_by_label("Follow the edges").click();
    settle(&mut h);
    assert!(own(&h, 2)[0].follow && h.state().view.zones.tinted && h.state().resolved.is_ok());
    assert!(h.state().view.detail.is_some() && h.state().view.failed.is_none());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert!(!own(&h, 2)[0].follow && own(&h, 2)[0].grain == 0.5);
    settle(&mut h);
}

/// The tones a mask keeps to: from the panel to the frame's mask, the red
/// showing what is left while the slider moves, the render following.
#[test]
fn a_mask_keeps_to_its_tones_from_the_panel() {
    let (_d, mut h) = masking("mask-tones");
    h.state_mut().set(Some(2), "zone", Some(toml::Value::Array(vec!["circle:1.5,1,0.5,0.4;exposure=1;tones=0.1,1".into()])));
    h.state_mut().changed(Some(1));
    h.state_mut().view.zones.chosen = Some(0);
    settle(&mut h);
    // It changes something: no red until its tones are held.
    assert!(!h.state().view.zones.tinted);
    let slider = |name: &'static str| By::new().role(Role::Slider).label(name);
    h.get(slider("Darkest")).scroll_to_me();
    h.run_steps(3);
    let r = h.get(slider("Darkest")).rect();
    let at = |x: f32| egui::pos2(r.left() + r.width() * x, r.center().y);
    h.event(egui::Event::PointerMoved(at(0.3)));
    h.event(main_button(at(0.3), true));
    h.run_steps(1);
    h.event(egui::Event::PointerMoved(at(0.6)));
    h.run_steps(3);
    assert!(h.state().view.zones.tinted);
    h.event(main_button(at(0.6), false));
    settle(&mut h);
    let t = own(&h, 2)[0].tones;
    assert!(t.from > 0.4 && t.to == 1.0 && !h.state().view.zones.tinted, "{t:?}");
    // One pushes the other.
    h.get(slider("Lightest")).set_value_accesskit(0.2);
    settle(&mut h);
    let t = own(&h, 2)[0].tones;
    assert!(t.from == t.to && (t.to - 0.2).abs() < 1e-3, "{t:?}");
    assert!(h.state().view.detail.is_some() && h.state().view.failed.is_none());
}

fn main_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }
}

/// Pressed at `a`, moved to `b`, Escape before the button is released.
fn escaped(h: &mut Harness<'_, App>, a: egui::Pos2, b: egui::Pos2) {
    h.event(egui::Event::PointerMoved(a));
    h.event(main_button(a, true));
    h.run_steps(1);
    h.event(egui::Event::PointerMoved(b));
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    h.event(egui::Event::PointerMoved(b + egui::vec2(10.0, 10.0)));
    h.run_steps(1);
    h.event(main_button(b + egui::vec2(10.0, 10.0), false));
    h.run_steps(3);
}

/// Escape during a stroke puts the brush down, the stroke kept as far as it
/// went; taken up again, the brush does not bring back the masks of then.
#[test]
fn escape_during_a_stroke() {
    let (_d, mut h) = masking("mask-escape-stroke");
    let c = middle(&h);
    h.get_by_role_and_label(Role::Button, "Brush").click();
    h.run_steps(2);
    escaped(&mut h, c, c + egui::vec2(60.0, 0.0));
    let kept = own(&h, 2);
    assert!(h.state().masking() && h.state().view.zones.painting.is_none() && kept.len() == 1 && kept[0].strokes.len() == 1);
    // Something else changed meanwhile.
    h.state_mut().set(Some(2), "zone", Some(toml::Value::Array(vec!["circle:1,1,0.3,0.3;exposure=1".into()])));
    h.state_mut().changed(Some(1));
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Brush").click();
    h.run_steps(3);
    let now = own(&h, 2);
    assert!(now.len() == 1 && now[0].exposure == 1.0, "{now:?}");
    settle(&mut h);
}

/// Escape while a shape is drawn: it is not kept, those there are.
#[test]
fn escape_while_drawing() {
    let (_d, mut h) = masking("mask-escape-shape");
    let c = middle(&h);
    h.state_mut().set(Some(2), "zone", Some(toml::Value::Array(vec!["circle:0.3,0.3,0.2,0.2;exposure=1".into()])));
    h.state_mut().changed(Some(1));
    h.run_steps(2);
    for kind in ["Circle", "Gradient"] {
        h.get_by_label(kind).click();
        h.run_steps(2);
        escaped(&mut h, c, c + egui::vec2(60.0, 40.0));
        let z = &h.state().view.zones;
        assert!(h.state().masking() && z.creating.is_none() && z.chosen.is_none(), "{kind}");
        assert_eq!(own(&h, 2).len(), 1, "{kind}");
    }
    settle(&mut h);
}

/// 32 masks at most, whichever way one more would come.
#[test]
fn no_mask_past_the_most() {
    use plenka_filmscan::zone::MAX_ZONES;
    let (_d, mut h) = masking("mask-most");
    let c = middle(&h) + egui::vec2(100.0, 100.0);
    let full: Vec<toml::Value> = (0..MAX_ZONES).map(|_| "circle:0.3,0.3,0.1,0.1".into()).collect();
    for (kind, dragged) in [("Circle", true), ("Gradient", false), ("Brush", true)] {
        h.state_mut().set(Some(2), "zone", None);
        h.state_mut().changed(Some(1));
        h.run_steps(2);
        h.get_by_role_and_label(Role::Button, kind).click();
        h.run_steps(2);
        // Filled with the tile in hand.
        h.state_mut().set(Some(2), "zone", Some(toml::Value::Array(full.clone())));
        h.state_mut().changed(Some(1));
        h.run_steps(2);
        if dragged {
            drag(&mut h, c, c + egui::vec2(50.0, 40.0));
        } else {
            click(&mut h, c, Default::default());
        }
        assert!(h.state().resolved.is_ok() && own(&h, 2).len() == MAX_ZONES && !h.state().view.zones.busy(), "{kind}");
    }
    assert!(h.state_mut().paste_zones("masks = [\"brush\"]") && own(&h, 2).len() == MAX_ZONES);
    settle(&mut h);
}

/// What the brush and the panel hold is given back when they go: the double
/// click to the crop tool, the picture without the red of a mask pointed at.
#[test]
fn nothing_stays_held() {
    let (_d, mut h) = masking("mask-held");
    let c = middle(&h);
    h.get_by_role_and_label(Role::Button, "Brush").click();
    h.run_steps(3);
    assert!(h.state().view.look.zoom.keep_clicks);
    h.key_press(egui::Key::C);
    settle(&mut h);
    assert!(h.state().view.has(Tool::Crop) && !h.state().view.look.zoom.keep_clicks);
    h.key_press(egui::Key::M);
    h.state_mut().set(Some(2), "zone", Some(toml::Value::Array(vec!["circle:0.5,0.5,0.2,0.2;exposure=1".into()])));
    h.state_mut().changed(Some(1));
    h.run_steps(3);
    let row = h.get_by_label("Circle 1 ").rect().center();
    h.event(egui::Event::PointerMoved(row));
    h.run_steps(3);
    assert!(h.state().view.zones.tinted);
    h.key_press(egui::Key::F7);
    h.run_steps(3);
    assert!(h.state().hide_panel && !h.state().view.zones.tinted);
    h.key_press(egui::Key::F7);
    h.event(egui::Event::PointerMoved(c));
    h.run_steps(3);
    // Settings that do not read are said, not hidden by an empty list.
    h.state_mut().set(Some(2), "zone", Some("circle:1".into()));
    h.state_mut().changed(Some(1));
    h.run_steps(3);
    assert!(h.state().resolved.is_err() && h.query_by_label("Gradient").is_none());
    h.state_mut().set(Some(2), "zone", None);
    h.state_mut().changed(Some(1));
    settle(&mut h);
}

/// Shift and the wheel size the brush; its strokes are written tidily.
#[test]
fn the_brush_sized_by_the_wheel() {
    let (_d, mut h) = masking("mask-wheel");
    let c = middle(&h);
    h.get_by_role_and_label(Role::Button, "Brush").click();
    h.run_steps(2);
    click(&mut h, c, Default::default());
    let turn = |h: &mut Harness<'_, App>, y: f32| {
        let modifiers = egui::Modifiers::SHIFT;
        h.event_modifiers(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, y), phase: egui::TouchPhase::Move, modifiers, source: egui::MouseWheelSource::Wheel }, modifiers);
        h.run_steps(2);
    };
    let zoom = h.state().view.look.zoom.scale;
    turn(&mut h, 2.0);
    h.state_mut().view.zones.brush.feather = 0.3;
    click(&mut h, c + egui::vec2(50.0, 0.0), Default::default());
    let s = own(&h, 2)[0].strokes.clone();
    assert!((s[1].size / s[0].size - 1.44).abs() < 0.06 && h.state().view.look.zoom.scale == zoom, "{s:?}");
    assert!(own(&h, 2)[0].text().contains(",0.3,1:"), "{}", own(&h, 2)[0].text());
    settle(&mut h);
}

/// From the panel: a mask let go and taken again by its name, its colors and its edge, deleted by
/// its cross; the brush's size. The keys say what they do, and that there is nothing to copy.
#[test]
fn a_mask_s_row_and_its_settings() {
    let (_d, mut h) = masking("mask-row");
    let toast = |h: &Harness<'_, App>| h.state().toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    h.event(egui::Event::Copy);
    h.run_steps(2);
    assert_eq!(toast(&h), "no mask to copy");
    for (on, said) in [(true, "the chosen mask always in red"), (false, "the chosen mask in red until it changes something")] {
        h.key_press(egui::Key::O);
        h.run_steps(2);
        assert_eq!((h.state().view.zones.tint, toast(&h).as_str()), (on, said));
    }
    h.state_mut().set(Some(2), "zone", Some(toml::Value::Array(vec!["circle:1.5,1,0.5,0.4;balance=0.1,0,0".into()])));
    h.state_mut().changed(Some(1));
    settle(&mut h);
    let name = By::new().role(Role::Button).label("Circle 1 ");
    h.get(name.clone()).click();
    h.run_steps(2);
    assert_eq!(h.state().view.zones.chosen, Some(0));
    for (label, v) in [("Blue", 0.4), ("Feather", 0.25)] {
        let slider = || By::new().role(Role::Slider).label(label);
        h.get(slider()).scroll_to_me();
        h.run_steps(20);
        h.get(slider()).set_value_accesskit(v);
        h.run_steps(3);
    }
    let z = own(&h, 2)[0].clone();
    assert_eq!(z.balance, [0.1, 0.0, 0.4]);
    assert!(matches!(z.shape, Shape::Circle { feather, .. } if (feather - 0.25).abs() < 1e-6), "{z:?}");
    h.get(name).click();
    h.run_steps(2);
    assert_eq!(h.state().view.zones.chosen, None);
    h.get_by_label("Delete Circle 1").click();
    h.run_steps(2);
    assert!(own(&h, 2).is_empty() && h.state().delete.is_empty());
    h.get_by_label("Brush").click();
    h.run_steps(3);
    h.get(By::new().role(Role::Slider).label("Brush mm")).set_value_accesskit(2.0);
    h.run_steps(3);
    assert_eq!(h.state().view.zones.brush.size.map(|v| (v * 10.0).round()), Some(20.0));
    settle(&mut h);
}
