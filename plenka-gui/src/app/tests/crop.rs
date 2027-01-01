// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The picture in its scan: cropped, held to a ratio, turned.

use super::*;
use crate::app::views::Tool;

#[test]
fn a_frame_mirrored_and_cropped_on_its_own() {
    let d = synthetic_roll("own", 2);
    // Tall enough for the frame's settings without scrolling.
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    h.state_mut().selected = Some(1);
    h.run_steps(2);
    // The frame's Mirror: its own (the roll's value), then its value on.
    go(&mut h, Step::Frame);
    h.run_steps(2);
    unfold(&mut h, &["Geometry"]);
    let mirror = || By::new().role(Role::CheckBox).label("Mirror").include_labels();
    h.get(By::new().role(Role::Label).label("Mirror").include_labels()).click_secondary();
    h.run_steps(3);
    h.get_by_label("Keep this value for the frame").click();
    h.run_steps(3);
    assert_eq!(h.state().settings.frames[&2].get("mirror").and_then(|v| v.as_bool()), Some(false));
    h.get(mirror()).click();
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&2].get("mirror").and_then(|v| v.as_bool()), Some(true));
    assert!(h.state().resolved.as_ref().unwrap().frames[&2].mirror);
    settle(&mut h);
    // Its crop on (the roll's is off): measured again, that frame alone.
    let round = h.state().work.measure_round;
    h.state_mut().set(Some(2), "crop", Some(toml::Value::String("auto".into())));
    h.state_mut().setting_changed("crop", Some(1));
    h.run_steps(2);
    assert_eq!(h.state().work.measure_round, round + 1);
    settle(&mut h);
    assert!(h.state().frames.iter().all(|f| f.measured.is_some() && f.texture.is_some()));
}

#[test]
fn a_picture_drawn_by_hand() {
    let d = synthetic_roll("picture", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().view.open = true;
    settle(&mut h);
    // The Negative view shows its place, and lets it be.
    h.get_by_label("Negative").click();
    h.run_steps(2);
    let r = h.state().view.crop.on_screen.expect("drawn");
    drag(&mut h, egui::pos2(r.right() - 1.0, r.center().y), r.center());
    assert!(h.state().settings.frames.is_empty() && h.query_by_label("Reset crop").is_none());
    // The tool's key goes back to the positive, to crop there.
    h.key_press(egui::Key::C);
    h.run_steps(2);
    assert!(h.state().cropping() && !h.state().view.look.scan);
    settle(&mut h);
    h.run_steps(2);
    // Uncropped (crop = "none"): the whole scan, its right edge dragged
    // to the middle.
    let r = h.state().view.crop.on_screen.expect("drawn");
    let (from, to) = (egui::pos2(r.right() - 1.0, r.center().y), egui::pos2(r.center().x, r.center().y));
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(1);
    h.event(button(from, true));
    h.run_steps(1);
    for k in 1..=5 {
        h.event(egui::Event::PointerMoved(from + (to - from) * k as f32 / 5.0));
        h.run_steps(1);
    }
    h.event(button(to, false));
    h.run_steps(2);
    let picture = h.state().resolved.as_ref().unwrap().frames.get(&1).and_then(|a| a.picture).expect("set");
    let whole = 300.0 / 2400.0 * 25.4;
    assert!(picture.0 == 0.0 && (picture.2 - whole / 2.0).abs() < 0.05 && (picture.3 - 200.0 / 2400.0 * 25.4).abs() < 0.01, "{picture:?}");
    // The preview follows: half as wide.
    settle(&mut h);
    let [w, ht] = h.state().frames[0].texture.as_ref().unwrap().resolution();
    assert!((w as f32 / ht as f32 - 0.75).abs() < 0.05, "{w} x {ht}");
    // On the crop's panel, and with the geometry, where a button takes the
    // tool up again.
    h.get_by_label("Reset crop");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    unfold(&mut h, &["Geometry"]);
    h.get_by_label("Crop frame 1…").click();
    h.run_steps(2);
    assert!(h.state().cropping());
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    h.get_by_label("Reset crop").scroll_to_me();
    h.run_steps(20);
    h.get_by_label("Reset crop").click();
    h.run_steps(2);
    assert!(h.state().settings.frames.get(&1).is_none_or(|t| !t.contains_key("picture")));
    settle(&mut h);
}

/// The picture frame `n` has, set by hand.
fn picture_of(h: &Harness<'_, App>, n: u32) -> plenka_roll::settings::AreaMm {
    h.state().resolved.as_ref().unwrap().frames.get(&n).and_then(|a| a.picture).expect("set by hand")
}

/// Choose `item` in the crop panel's ratio list.
fn choose_ratio(h: &mut Harness<'_, App>, item: &str) {
    h.get(By::new().role(Role::ComboBox).label("Ratio")).click();
    h.run_steps(2);
    // A long list: scrolled to the item first.
    h.get(By::new().label(item).role(Role::Button)).scroll_to_me();
    h.run_steps(20);
    h.get(By::new().label(item).role(Role::Button)).click();
    h.run_steps(2);
}

#[test]
fn cropped_to_a_ratio() {
    let d = synthetic_roll("ratio", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().view.open = true;
    settle(&mut h);
    // Square: the frame's, then the roll's.
    h.key_press(egui::Key::C);
    h.run_steps(2);
    choose_ratio(&mut h, "1:1");
    assert_eq!(ratio(&h, Some(1)).as_deref(), Some("1:1"));
    assert_eq!(ratio(&h, None), None);
    h.get_by_label("Use this ratio for the roll").click();
    h.run_steps(2);
    assert_eq!((ratio(&h, Some(1)), ratio(&h, None).as_deref()), (None, Some("1:1")));
    settle(&mut h);
    h.run_steps(2);
    // The whole scan cut to a square; its right edge dragged in, the
    // height follows.
    let r = h.state().view.crop.on_screen.expect("drawn");
    assert!((r.width() - r.height()).abs() < 2.0, "{r:?}");
    drag(&mut h, egui::pos2(r.right() - 1.0, r.center().y), egui::pos2(r.right() - r.width() / 4.0, r.center().y));
    let p = picture_of(&h, 1);
    let side = 200.0 / 2400.0 * 25.4;
    assert!((p.2 - p.3).abs() < 0.02 && p.2 < side * 0.9, "{p:?}");
    // The whole frame rendered, the outline over it; a corner dragged out,
    // still square.
    settle(&mut h);
    h.run_steps(2);
    assert!(h.state().view.has(Tool::Crop));
    assert!(h.state().view.detail.as_ref().is_some_and(|d| d.whole), "the whole frame");
    let r = h.state().view.crop.on_screen.expect("drawn on the positive");
    drag(&mut h, r.right_bottom() - egui::vec2(1.0, 1.0), r.right_bottom() + egui::vec2(10.0, 10.0));
    let q = picture_of(&h, 1);
    assert!((q.2 - q.3).abs() < 0.02 && q.2 > p.2, "{q:?} after {p:?}");
    // Any ratio, typed.
    choose_ratio(&mut h, "Custom…");
    // The field opened takes the keyboard.
    h.event(egui::Event::Text("7:5".into()));
    h.run_steps(1);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!((ratio(&h, Some(1)).as_deref(), ratio(&h, None).as_deref()), (Some("7:5"), Some("1:1")));
    // Escape: cropping done, the frame view still open.
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().view.has(Tool::Crop) && h.state().view.open);
    settle(&mut h);
}

/// Frame `n`'s own ratio, or the roll's.
fn ratio(h: &Harness<'_, App>, n: Option<u32>) -> Option<String> {
    let s = &h.state().settings;
    n.map_or(Some(&s.roll), |n| s.frames.get(&n)).and_then(|t| t.get("ratio")).and_then(|v| v.as_str()).map(String::from)
}

/// Frame `n`'s own angle.
fn angle_of(h: &Harness<'_, App>, n: u32) -> Option<f64> {
    h.state().settings.frames.get(&n).and_then(|t| t.get("angle")).and_then(|v| v.as_float())
}

/// The picture turned in the crop tool: by a drag outside its outline,
/// along a level line drawn, by the crop panel's slider; the outline shrinks
/// meanwhile; Reset crop takes it back. O changes the guide, J the
/// background.
#[test]
fn a_picture_turned_by_dragging_and_levelled() {
    let d = synthetic_roll("angle", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().view.open = true;
    settle(&mut h);
    h.key_press(egui::Key::C);
    settle(&mut h);
    h.run_steps(2);
    // Room around the scan to drag in.
    h.key_press(egui::Key::Minus);
    h.key_press(egui::Key::Minus);
    h.run_steps(2);
    let r = h.state().view.crop.on_screen.expect("drawn");
    let c = r.center();
    // From right of the outline, 5 degrees clockwise around it.
    let from = egui::pos2(r.right() + 30.0, c.y);
    let (s, co) = 5f32.to_radians().sin_cos();
    let d0 = from - c;
    let to = c + egui::vec2(co * d0.x - s * d0.y, s * d0.x + co * d0.y);
    drag(&mut h, from, to);
    let a = angle_of(&h, 1).expect("the frame's own angle");
    assert!((a - 5.0).abs() < 0.05, "{a}");
    settle(&mut h);
    h.run_steps(2);
    // The outline shrunk so that no corner is empty, its proportions kept.
    let q = h.state().view.crop.on_screen.expect("drawn");
    assert!(q.width() < r.width() * 0.95 && ((q.width() / q.height()) - (r.width() / r.height())).abs() < 0.02, "{q:?} in {r:?}");
    // Level: a line drawn 3 degrees off level takes 3 degrees off.
    h.get_by_label("Draw a level line").click();
    h.run_steps(1);
    assert!(h.state().view.crop.level);
    let a0 = egui::pos2(q.left() + 20.0, c.y);
    drag(&mut h, a0, a0 + egui::vec2(200.0, 200.0 * 3f32.to_radians().tan()));
    let a = angle_of(&h, 1).unwrap();
    assert!((a - 2.0).abs() < 0.05 && !h.state().view.crop.level, "{a}");
    // The slider of the crop panel, over the settings'.
    h.get_all(By::new().role(Role::Slider).label("Angle")).next().unwrap().set_value_accesskit(-1.5);
    h.run_steps(2);
    assert_eq!(angle_of(&h, 1), Some(-1.5));
    settle(&mut h);
    // The guide (O), the background (F9).
    let guide = h.state().view.crop.overlay;
    h.key_press(egui::Key::O);
    h.run_steps(1);
    assert_eq!(h.state().view.crop.overlay, guide.next());
    let back = h.state().backdrop;
    h.key_press(egui::Key::F9);
    h.run_steps(1);
    assert_eq!(h.state().backdrop, back.next());
    // Reset crop: not turned any more.
    h.get_all_by_label("Reset crop").next().unwrap().click();
    h.run_steps(2);
    assert_eq!(angle_of(&h, 1), None);
    settle(&mut h);
}

/// Auto and Verticals: written as numbers on a front of posts, and why not
/// where nothing is straight; `perspective = "auto"` taken over by a slider
/// keeps the turn it found.
#[test]
fn a_perspective_put_right_by_itself() {
    use plenka_filmscan::perspective::{Tilt, Warp};
    let d = synthetic_roll("upright", 3);
    let scene = Warp { degrees: 2.0, tilt: Some(Tilt { vertical: 8.0, horizontal: 0.0, focal: 27.0 }), stretch: 0.0 };
    let onto = scene.onto((720.0, 480.0));
    let mut img = crate::testroll::negative(720, 480, 0.0);
    for (i, px) in img.data.as_chunks_mut::<6>().0.iter_mut().enumerate() {
        let (x, y) = onto.apply((i % 720) as f64 + 0.5, (i / 720) as f64 + 0.5);
        let dark = x.rem_euclid(110.0) < 40.0 || y.rem_euclid(120.0) < 20.0;
        let v = if dark { 6000u16 } else { 14000 };
        px.as_chunks_mut::<2>().0.iter_mut().for_each(|c| *c = v.to_le_bytes());
    }
    plenka_roll::tiff::write(std::fs::File::create(d.join("r-01.tiff")).unwrap(), &img).unwrap();
    let mut img = crate::testroll::negative(300, 200, 0.0);
    img.data.as_chunks_mut::<2>().0.iter_mut().for_each(|c| *c = 9000u16.to_le_bytes());
    plenka_roll::tiff::write(std::fs::File::create(d.join("r-03.tiff")).unwrap(), &img).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().view.open = true;
    settle(&mut h);
    h.key_press(egui::Key::C);
    h.run_steps(2);
    settle(&mut h);
    let tilt = |h: &Harness<'_, App>| {
        let st = h.state().crop_state(0).unwrap();
        let w = st.warp_at(st.angle);
        (w.tilt.map_or(0.0, |t| t.vertical), w.degrees)
    };
    let near = |(v, d): (f64, f64)| (v - 8.0).abs() < 2.5 && (d - 2.0).abs() < 0.6;
    for button in ["Straighten by itself", "Verticals only"] {
        h.get_by_label(button).click();
        h.run_steps(2);
        assert!(near(tilt(&h)) && h.state().settings.frames[&1].contains_key("angle"), "{button}: {:?}", tilt(&h));
        settle(&mut h);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run_steps(2);
        settle(&mut h);
        assert_eq!(tilt(&h), (0.0, 0.0), "{button}");
    }
    // Reset takes back the angle it gave.
    h.get_by_label("Straighten by itself").click();
    h.run_steps(2);
    settle(&mut h);
    h.get_by_label("Reset perspective").click();
    h.run_steps(2);
    settle(&mut h);
    assert!(tilt(&h) == (0.0, 0.0) && !h.state().settings.frames.contains_key(&1), "{:?}", h.state().settings.frames);
    // The setting, found while measuring; then a slider.
    h.state_mut().set(Some(1), "perspective", Some(toml::Value::String("auto".into())));
    h.state_mut().changed(Some(0));
    h.state_mut().setting_changed("perspective", Some(0));
    settle(&mut h);
    h.run_steps(2);
    let (_, turn) = tilt(&h);
    assert!(near(tilt(&h)) && !h.state().settings.frames[&1].contains_key("angle"));
    h.get_all(By::new().role(Role::Slider).label("Vertical")).next().unwrap().set_value_accesskit(5.0);
    h.run_steps(2);
    let (v, now) = tilt(&h);
    assert!((v - 5.0).abs() < 0.05 && (now - turn).abs() < 0.01, "{v} {now} {turn}");
    settle(&mut h);
    // Double-clicked on its rail: 0.
    h.ctx.options_mut(|o| o.input_options.max_double_click_delay = 2.0);
    h.run_steps(2);
    let r = h.get_all(By::new().role(Role::Slider).label("Vertical")).next().unwrap().rect();
    let at = egui::pos2(r.left() + 30.0, r.center().y);
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(10);
    for pressed in [true, false, true, false] {
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
    }
    h.run_steps(2);
    assert!(tilt(&h).0.abs() < 0.05, "{:?}", tilt(&h));
    settle(&mut h);
    // Straight already, or nothing straight: left as it is, and said.
    for (i, said) in [(1, "Its lines are straight already"), (2, "Nothing put right: too few straight lines")] {
        h.state_mut().select(i);
        settle(&mut h);
        h.run_steps(2);
        h.get_by_label("Straighten by itself").click();
        h.run_steps(3);
        assert!(h.query_by_label_contains(said).is_some(), "{said}");
        assert!(!h.state().settings.frames.contains_key(&(i as u32 + 1)));
        settle(&mut h);
    }
    settle(&mut h);
}

/// The perspective's lines: two drawn along what should be upright make
/// them parallel, kept with the frame; one moved works it out again; Delete
/// takes a line, never the frame; the sliders and the reset.
#[test]
fn a_perspective_put_right_by_lines() {
    let d = synthetic_roll("lines", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().view.open = true;
    settle(&mut h);
    h.key_press(egui::Key::C);
    h.run_steps(2);
    settle(&mut h);
    h.key_press(egui::Key::P);
    h.run_steps(2);
    assert!(h.state().view.crop.lines);
    let of = |h: &Harness<'_, App>, k: &str| h.state().settings.frames.get(&1).and_then(|t| t.get(k)).cloned();
    let r = h.state().view.crop.on_screen.expect("drawn");
    let at = |x: f32, y: f32| r.lerp_inside(egui::vec2(x, y));
    // Meeting above: one alone turns the picture, two tilt it.
    drag(&mut h, at(0.2, 0.8), at(0.23, 0.2));
    settle(&mut h);
    assert!(of(&h, "angle").is_some() && of(&h, "perspective").is_none(), "{:?}", h.state().settings.frames);
    // Undone in one step.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    settle(&mut h);
    assert!(of(&h, "angle").is_none() && h.state().lines_of(0).is_empty());
    drag(&mut h, at(0.2, 0.8), at(0.23, 0.2));
    settle(&mut h);
    let bend = |h: &Harness<'_, App>, p: (f64, f64)| {
        let st = h.state().crop_state(0).unwrap();
        st.warp_at(st.angle).onto(st.scan).apply(p.0, p.1)
    };
    // The second on what is now shown.
    let r = h.state().view.crop.on_screen.expect("drawn");
    drag(&mut h, r.lerp_inside(egui::vec2(0.8, 0.8)), r.lerp_inside(egui::vec2(0.72, 0.25)));
    settle(&mut h);
    let lines = h.state().lines_of(0);
    assert_eq!(lines.len(), 2);
    assert!(of(&h, "perspective").is_some(), "{:?}", h.state().settings.frames);
    let quarter = h.state().as_shown(0).unwrap().orient.quarters % 2 == 1;
    for l in &lines {
        let (a, b) = (bend(&h, l.0), bend(&h, l.1));
        let off = if quarter { a.1 - b.1 } else { a.0 - b.0 };
        assert!(off.abs() < 0.05, "{l:?}: {a:?} {b:?}");
    }
    h.run_steps(2);
    // Delete takes the line drawn last, then nothing: no question asked.
    assert_eq!(h.state().view.crop.chosen, Some((0, 1)));
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert_eq!(h.state().lines_of(0).len(), 1);
    settle(&mut h);
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert!(h.state().delete.is_empty() && h.state().frames.len() == 2 && h.state().lines_of(0).len() == 1);
    // Escape: the lines, then the crop, put down.
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().view.crop.lines && h.state().view.has(Tool::Crop));
    // The slider, then all of it taken back.
    h.get_all(By::new().role(Role::Slider).label("Vertical")).next().unwrap().set_value_accesskit(6.0);
    h.run_steps(2);
    assert!(of(&h, "perspective").is_some());
    settle(&mut h);
    h.get_by_label("Reset perspective").click();
    h.run_steps(2);
    assert!(["perspective", "stretch", "angle", "perspective-lines"].iter().all(|k| of(&h, k).is_none()));
    settle(&mut h);
}

#[test]
fn a_frame_cropped_freely_in_a_roll_of_one_ratio() {
    let d = synthetic_roll("ratio-free", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().set(None, "ratio", Some(toml::Value::String("3:2".into())));
    h.state_mut().changed(None);
    h.state_mut().select(1);
    h.state_mut().view.open = true;
    settle(&mut h);
    h.key_press(egui::Key::C);
    h.run_steps(2);
    // Frame 2's own ratio: free.
    choose_ratio(&mut h, "free");
    assert_eq!(h.state().settings.frames.get(&2).and_then(|t| t.get("ratio")).and_then(|v| v.as_str()), Some("free"));
    assert_eq!(h.state().settings.roll.get("ratio").and_then(|v| v.as_str()), Some("3:2"));
    settle(&mut h);
    h.run_steps(2);
    // The whole scan (3:2 already); its right edge dragged in alone: any
    // proportions, kept.
    let r = h.state().view.crop.on_screen.expect("drawn");
    drag(&mut h, egui::pos2(r.right() - 1.0, r.center().y), egui::pos2(r.right() - r.width() * 0.07, r.center().y));
    let p = picture_of(&h, 2);
    let k = p.2 / p.3;
    assert!((k - 1.4).abs() < 0.03, "{p:?}: {k}");
    let res = h.state().resolved.as_ref().unwrap();
    assert_eq!(res.frames[&2].ratio, plenka_roll::settings::Ratio::Free);
    assert_eq!(res.roll.ratio.value(), Some(1.5));
    // Back to the roll's: the frame's own ratio goes.
    choose_ratio(&mut h, "3:2");
    h.run_steps(2);
    assert!(h.state().settings.frames.get(&2).is_none_or(|t| !t.contains_key("ratio")));
    settle(&mut h);
}

/// Cropping (C) asked as the roll opens, before the frame view ever drew a
/// picture: the whole scan is rendered for it all the same (the view had
/// no zoom to ask it at, and waited for ever).
#[test]
fn cropping_asked_before_anything_is_drawn() {
    let d = synthetic_roll("crop-at-once", 2);
    let mut h = harness(d.clone(), false);
    h.run_steps(1);
    h.state_mut().selected = Some(0);
    h.key_press(egui::Key::Enter);
    h.run_steps(1);
    h.key_press(egui::Key::C);
    h.run_steps(1);
    assert!(h.state().view.open && h.state().view.has(Tool::Crop) && h.state().view.detail.is_none());
    wait(&mut h, "the whole scan for the crop", |a| a.view.detail.as_ref().is_some_and(|d| d.whole && d.index == 0));
    settle(&mut h);
}

/// Turn, in the crop's panel: the picture's portrait for its landscape,
/// written as the frame's own; Shift+O turns the spiral, O changes the guide.
#[test]
fn the_picture_turned_the_other_way() {
    let d = synthetic_roll("turn", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().view.open = true;
    h.state_mut().set(Some(1), "picture", Some(toml::Value::String("0.30,0.40,1.40,0.70".into())));
    h.state_mut().changed(Some(0));
    h.state_mut().setting_changed("picture", Some(0));
    settle(&mut h);
    h.key_press(egui::Key::C);
    settle(&mut h);
    h.run_steps(2);
    h.get_by_label("Turn the outline").click();
    h.run_steps(2);
    let p = picture_of(&h, 1);
    assert!((p.2 - 0.7).abs() < 0.02 && (p.3 - 1.4).abs() < 0.02, "{p:?}");
    let (spiral, guide) = (h.state().view.crop.spiral, h.state().view.crop.overlay);
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::O);
    h.run_steps(2);
    assert_eq!((h.state().view.crop.spiral, h.state().view.crop.overlay), ((spiral + 1) % 4, guide));
    h.key_press(egui::Key::O);
    h.run_steps(2);
    assert_ne!(h.state().view.crop.overlay, guide);
}

fn main_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }
}

/// The crop tool on frame 1 of a roll of two.
fn cropping(name: &str) -> (plenka_roll::testutil::TmpDir, Harness<'static, App>) {
    let d = synthetic_roll(name, 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().view.open = true;
    settle(&mut h);
    h.key_press(egui::Key::C);
    h.run_steps(2);
    settle(&mut h);
    (d, h)
}

/// Another frame, or the tool left, during a turn: neither frame is turned.
#[test]
fn a_turn_given_up_turns_no_frame() {
    for (name, key) in [("turn-next", egui::Key::ArrowRight), ("turn-left", egui::Key::C), ("turn-escape", egui::Key::Escape)] {
        let (_d, mut h) = cropping(name);
        h.key_press(egui::Key::Minus);
        h.key_press(egui::Key::Minus);
        h.run_steps(2);
        let r = h.state().view.crop.on_screen.expect("drawn");
        let from = egui::pos2(r.right() + 30.0, r.center().y);
        h.event(egui::Event::PointerMoved(from));
        h.run_steps(1);
        h.event(main_button(from, true));
        h.run_steps(1);
        for k in 1..=5 {
            h.event(egui::Event::PointerMoved(from + egui::vec2(0.0, 6.0 * k as f32)));
            h.run_steps(1);
        }
        assert!(h.state().view.crop.dragging(), "{key:?}: a turn");
        h.key_press(key);
        h.run_steps(2);
        assert!(!h.state().view.crop.dragging(), "{key:?}: given up");
        h.event(main_button(from + egui::vec2(0.0, 30.0), false));
        h.run_steps(3);
        settle(&mut h);
        if !h.state().view.has(Tool::Crop) {
            h.key_press(egui::Key::ArrowRight);
            h.run_steps(2);
            h.key_press(egui::Key::C);
            h.run_steps(2);
            settle(&mut h);
        }
        assert_eq!((angle_of(&h, 1), angle_of(&h, 2)), (None, None), "{key:?}");
    }
}

/// A line of the perspective gone while its end is dragged: the drag too.
#[test]
fn a_line_gone_during_its_drag() {
    for (name, key, modifiers) in [
        ("line-deleted", egui::Key::Delete, egui::Modifiers::NONE),
        ("line-undone", egui::Key::Z, egui::Modifiers::COMMAND),
        ("line-next", egui::Key::ArrowRight, egui::Modifiers::NONE),
    ] {
        let (_d, mut h) = cropping(name);
        h.key_press(egui::Key::P);
        h.run_steps(2);
        let r = h.state().view.crop.on_screen.expect("drawn");
        let (a, end) = (r.lerp_inside(egui::vec2(0.5, 0.8)), r.lerp_inside(egui::vec2(0.5, 0.3)));
        drag(&mut h, a, end);
        settle(&mut h);
        h.state_mut().save();
        assert_eq!(h.state().lines_of(0).len(), 1);
        h.event(egui::Event::PointerMoved(end));
        h.run_steps(1);
        h.event(main_button(end, true));
        h.run_steps(1);
        for k in 1..=5 {
            h.event(egui::Event::PointerMoved(end + egui::vec2(4.0 * k as f32, 0.0)));
            h.run_steps(1);
        }
        assert!(h.state().view.crop.dragging(), "{key:?}: its end");
        h.key_press_modifiers(modifiers, key);
        h.run_steps(2);
        settle(&mut h);
        h.event(main_button(end + egui::vec2(20.0, 0.0), false));
        h.run_steps(3);
        settle(&mut h);
        let left = if key == egui::Key::ArrowRight { 1 } else { 0 };
        assert_eq!((h.state().lines_of(0).len(), h.state().lines_of(1).len()), (left, 0), "{key:?}");
    }
}

/// Each guide has its own drawing over the picture, the spiral one for each of its turns; none
/// draws nothing. Chosen in the panel's list too.
#[test]
fn the_guides_are_drawn() {
    use crate::app::crop::Overlay;
    let (_d, mut h) = cropping("guides");
    let mut drawn = |guide, turn| {
        (h.state_mut().view.crop.overlay, h.state_mut().view.crop.spiral) = (guide, turn);
        h.run_steps(3);
        let shapes: Vec<String> = h.output().shapes.iter().map(|s| format!("{:?}", s.shape)).filter(|s| s.starts_with("LineSegment") || s.starts_with("Path")).collect();
        shapes
    };
    let without = drawn(Overlay::None, 0);
    let mut seen = vec![without.clone()];
    for (guide, turn) in [(Overlay::Thirds, 0), (Overlay::Golden, 0), (Overlay::Diagonals, 0), (Overlay::Grid, 0), (Overlay::Spiral, 0), (Overlay::Spiral, 1), (Overlay::Spiral, 2), (Overlay::Spiral, 3)] {
        let now = drawn(guide, turn);
        assert!(now.len() > without.len(), "{guide:?} {turn}");
        assert!(!seen.contains(&now), "{guide:?} {turn}: as another");
        seen.push(now);
    }
    h.get_by_label("Turn the spiral").click();
    h.run_steps(2);
    assert_eq!(h.state().view.crop.spiral, 0);
    h.get(By::new().role(Role::ComboBox).label("Guide")).click();
    h.run_steps(3);
    h.get_by_label("Diagonals").click();
    h.run_steps(3);
    assert_eq!(h.state().view.crop.overlay, Overlay::Diagonals);
}

/// A ratio typed wrong is told and not taken; typed right, it is the frame's.
#[test]
fn a_ratio_typed() {
    let (_d, mut h) = cropping("ratio-typed");
    let ratio = |h: &Harness<'_, App>| h.state().settings.frames.get(&1).and_then(|t| t.get("ratio")).and_then(|v| v.as_str()).map(String::from);
    for (typed, kept) in [("7-5", None), ("7:5", Some("7:5"))] {
        choose_ratio(&mut h, "Custom…");
        h.run_steps(3);
        h.get(By::new().role(Role::TextInput).label("Ratio")).type_text(typed);
        h.run_steps(2);
        assert_eq!(h.query_by_label("W:H, such as 7:5").is_some(), kept.is_none(), "{typed}");
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        assert_eq!(ratio(&h).as_deref(), kept);
        assert!(h.state().view.crop.custom.is_none());
    }
    settle(&mut h);
}

/// Four lines at most; those that ask for too much are kept, and change nothing; the stretch has
/// its slider.
#[test]
fn lines_too_many_or_too_strong() {
    let (_d, mut h) = cropping("lines-most");
    let scan = h.state().crop_state(0).unwrap().scan;
    let line = |a: (f64, f64), b: (f64, f64)| ((a.0 * scan.0, a.1 * scan.1), (b.0 * scan.0, b.1 * scan.1));
    let own = |h: &Harness<'_, App>, k: &str| h.state().settings.frames.get(&1).and_then(|t| t.get(k)).cloned();
    // Two edges that nearly meet within the picture.
    h.state_mut().set_lines(0, &[line((0.05, 0.9), (0.48, 0.1)), line((0.95, 0.9), (0.52, 0.1))]);
    h.run_steps(3);
    h.get_by_label_contains("These lines ask for too strong a correction");
    assert!(own(&h, "perspective").is_none() && h.state().lines_of(0).len() == 2);
    let four: Vec<_> = [0.2, 0.4, 0.6, 0.8].map(|x| line((x, 0.9), (x, 0.1))).to_vec();
    h.state_mut().set_lines(0, &four);
    let kept = h.state().lines_of(0);
    assert_eq!(kept.len(), 4);
    h.key_press(egui::Key::P);
    settle(&mut h);
    h.run_steps(3);
    let r = h.state().view.crop.on_screen.expect("drawn");
    let at = |x: f32, y: f32| r.lerp_inside(egui::vec2(x, y));
    drag(&mut h, at(0.5, 0.35), at(0.5, 0.65));
    assert_eq!(h.state().lines_of(0), kept);
    assert_eq!(h.state().toast.as_ref().map(|t| t.0.as_str()), Some("4 lines at most: move one, or delete it"));
    h.get_by_label("Reset perspective").click();
    h.run_steps(3);
    settle(&mut h);
    assert!(h.state().lines_of(0).is_empty());
    h.get(By::new().role(Role::Slider).label("Stretch")).set_value_accesskit(10.0);
    h.run_steps(3);
    let set = own(&h, "stretch").and_then(|v| v.as_float()).expect("set");
    assert!((set.abs() - 10.0).abs() < 1.0, "{set}");
    settle(&mut h);
}

/// A line's end moved takes the line there, its other end where it was; a click chooses a line,
/// or none.
#[test]
fn a_line_s_end_moved() {
    let (_d, mut h) = cropping("line-moved");
    h.key_press(egui::Key::P);
    h.run_steps(2);
    let r = h.state().view.crop.on_screen.expect("drawn");
    let at = |x: f32, y: f32| r.lerp_inside(egui::vec2(x, y));
    drag(&mut h, at(0.5, 0.8), at(0.5, 0.3));
    settle(&mut h);
    let before = h.state().lines_of(0)[0];
    drag(&mut h, at(0.5, 0.3), at(0.53, 0.25));
    settle(&mut h);
    let lines = h.state().lines_of(0);
    assert_eq!(lines.len(), 1);
    assert!(lines[0].0 == before.0 && lines[0].1 != before.1, "{before:?} {lines:?}");
    let click = |h: &mut Harness<'_, App>, p: egui::Pos2| {
        h.event(egui::Event::PointerMoved(p));
        h.event(main_button(p, true));
        h.run_steps(1);
        h.event(main_button(p, false));
        h.run_steps(2);
    };
    click(&mut h, at(0.1, 0.5));
    assert_eq!(h.state().view.crop.chosen, None);
    // The line drawn is upright on the screen again.
    let r = h.state().view.crop.on_screen.expect("drawn");
    let middle = r.lerp_inside(egui::vec2(0.51, 0.55));
    click(&mut h, middle);
    assert_eq!(h.state().view.crop.chosen, Some((0, 0)));
}

/// With Shift, a turn outside the outline goes by half degrees.
#[test]
fn a_turn_by_half_degrees() {
    let (_d, mut h) = cropping("turn-half");
    h.key_press(egui::Key::Minus);
    h.key_press(egui::Key::Minus);
    h.run_steps(2);
    let r = h.state().view.crop.on_screen.expect("drawn");
    let from = egui::pos2(r.right() + 30.0, r.center().y);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::SHIFT));
    drag(&mut h, from, from + egui::vec2(0.0, 23.0));
    h.event(egui::Event::ModifiersChanged(Default::default()));
    settle(&mut h);
    let angle = angle_of(&h, 1).expect("turned");
    assert!(angle != 0.0 && (angle * 2.0).fract().abs() < 1e-6, "{angle}");
}
