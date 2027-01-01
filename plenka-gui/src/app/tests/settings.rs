// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The settings of the roll and of a frame, the points and the curve.

use super::*;
use crate::app::views::Tool;

/// The value of a setting kept as it is, by its name's menu.
fn keep(h: &mut Harness<'_, App>, name: &str) {
    h.get(By::new().role(Role::Label).label(name).include_labels()).click_secondary();
    h.run_steps(3);
    h.get_by_label("Keep this value for the frame").click();
    h.run_steps(3);
}

#[test]
fn a_frame_gets_its_own_exposure() {
    let d = synthetic_roll("app", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    assert!(h.state().frames.iter().all(|f| f.texture.is_some()));
    // Showing the settings sets none.
    assert!(!h.state().settings.roll.contains_key("exposure"), "{:?}", h.state().settings.roll);
    assert!(h.state().work.analysis.is_some());
    // Frame 2 selected: its exposure kept as it is.
    h.state_mut().selected = Some(1);
    h.run_steps(2);
    go(&mut h, Step::Frame);
    h.run_steps(2);
    keep(&mut h, "Exposure");
    let roll = h.state().work.analysis.as_ref().unwrap().of_roll(1).exposure;
    let own = h.state().settings.frames[&2]["exposure"].as_float().unwrap();
    assert!((own - roll as f64).abs() < 0.01, "{own} {roll}");
    settle(&mut h);
    // Saved as plenka convert reads it.
    h.state_mut().save();
    let file = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
    assert_eq!(file.roll.get("crop").and_then(|v| v.as_str()), Some("none"));
    assert!(file.frames[&2].contains_key("exposure"));
}

/// A value moved: the frame's own (or the roll's, for its automatic
/// exposure); its mark clicked, it is the roll's again.
#[test]
fn moving_a_value_makes_it_the_frame_s() {
    let d = synthetic_roll("tick", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    h.state_mut().selected = Some(1);
    h.run_steps(2);
    let exposure = || By::new().role(Role::Slider).label("Exposure");
    // The frame's: one exposure shown.
    go(&mut h, Step::Frame);
    h.run_steps(2);
    assert_eq!(h.get_all(exposure()).count(), 1);
    h.get(exposure()).set_value_accesskit(1.5);
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&2].get("exposure").and_then(|v| v.as_float()), Some(1.5));
    assert!(!h.state().settings.roll.contains_key("exposure"));
    h.get_by_label("reset Exposure").click();
    h.run_steps(2);
    assert!(!h.state().settings.frames.contains_key(&2));
    // The roll's automatic exposure: moved, set by hand.
    to_the_roll(&mut h);
    h.get(exposure()).set_value_accesskit(2.0);
    h.run_steps(2);
    assert_eq!(h.state().settings.roll.get("exposure").and_then(|v| v.as_float()), Some(2.0));
    settle(&mut h);
}

/// The white point kept by hand has the analysis' values; Pick opens
/// the frame view, Escape puts the pipette down; a pick sets a frame's
/// black point; a drag on the curve's editor sets the roll's curve.
#[test]
fn points_by_hand_picked_and_a_curve_drawn() {
    let d = synthetic_roll("points", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1500.0));
    settle(&mut h);
    let roll = |h: &Harness<'_, App>, k: &str| h.state().settings.roll.get(k).cloned();
    let values = |v: toml::Value| -> Vec<f32> { v.as_str().unwrap().split(',').map(|x| x.parse().unwrap()).collect() };
    h.get_by_label("auto White point").click();
    h.run_steps(2);
    let ends = h.state().work.analysis.as_ref().unwrap().analysis.ends.clone();
    let white = values(roll(&h, "white-point").expect("set"));
    assert!(white.len() == 3 && white.iter().zip(&ends).all(|(v, e)| (v - e.1).abs() < 0.001), "{white:?} {ends:?}");
    settle(&mut h);
    // Pick (the black point's): the frame view, waiting for a click.
    h.get_all_by_label("Pick").next().unwrap().click();
    h.run_steps(2);
    assert!(h.state().view.open && h.state().view.picking() == Some(crate::app::views::Pick { aim: crate::app::views::Aim::Black, frame: None }));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    // Picked for the roll: back to the sheet, the roll still edited.
    assert!(!h.state().view.open && h.state().view.picking().is_none());
    assert_eq!((h.state().step(), h.state().panel.target), (Step::Sheet, Target::Roll));
    assert_eq!(h.state().selected, None);
    h.state_mut().select(0);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!((h.state().view.open, h.state().panel.target), (true, Target::Frame));
    to_the_roll(&mut h);
    settle(&mut h);
    // Picked on frame 2, for it: the densities where it was clicked, the
    // scene brighter (thinner) to the left.
    let n = h.state().frames[1].number;
    let pick = crate::app::views::Pick { aim: crate::app::views::Aim::Black, frame: Some(n) };
    h.state_mut().pick_at(1, work::Orient::default(), (0.1, 0.5), pick);
    let left = values(h.state().settings.frames[&n]["black-point"].clone());
    h.state_mut().pick_at(1, work::Orient::default(), (0.9, 0.5), pick);
    let right = values(h.state().settings.frames[&n]["black-point"].clone());
    assert!(left.len() == 3 && left.iter().zip(&right).all(|(l, r)| l != r), "{left:?} {right:?}");
    assert!(roll(&h, "black-point").is_none());
    // Turned a half turn, the same place on the film is on the other side.
    h.state_mut().pick_at(1, work::Orient::new(false, 180), (0.1, 0.5), pick);
    assert_eq!(values(h.state().settings.frames[&n]["black-point"].clone()), right);
    settle(&mut h);
    // The curve's graph, folded at first; a point added in its middle,
    // dragged up.
    h.get_by_label("Graph").click();
    h.run_steps(2);
    h.run_steps(20);
    let r = h.get(By::new().label("Curve")).rect();
    // Unfolded, it is seen whole, over the foot of the panel (its margin) and
    // the edge that fades.
    let fade = h.ctx.global_style().spacing.scroll.fade.size;
    assert!(r.bottom() + fade <= h.get_by_label("In the guide").rect().top() - 6.0, "{r:?}");
    drag(&mut h, r.center(), egui::pos2(r.center().x, r.top() + 0.25 * r.height()));
    let curve = plenka_filmscan::curve::Curve::parse(roll(&h, "curve").expect("drawn").as_str().unwrap()).unwrap();
    assert!(curve.points().len() == 3 && (curve.points()[1].0 - 0.5).abs() < 0.02 && (curve.points()[1].1 - 0.75).abs() < 0.02, "{curve:?}");
    // A click away from the points adds one; a right click on it removes it.
    let points = |h: &Harness<'_, App>| plenka_filmscan::curve::Curve::parse(roll(h, "curve").unwrap().as_str().unwrap()).unwrap().points().len();
    let at = egui::pos2(r.left() + 0.8 * r.width(), r.top() + 0.1 * r.height());
    let click = |h: &mut Harness<'_, App>, button: egui::PointerButton| {
        let event = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() };
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(1);
        h.event(event(true));
        h.event(event(false));
        h.run_steps(2);
    };
    click(&mut h, egui::PointerButton::Primary);
    assert_eq!(points(&h), 4);
    click(&mut h, egui::PointerButton::Secondary);
    assert_eq!(points(&h), 3);
    settle(&mut h);
}

/// A classic curve chosen by its name; the roll's curve kept as one of
/// the user's, chosen for a frame (its points), removed; the white
/// point's slider and the wheel move every channel alike.
#[test]
fn curve_presets_and_the_points_slider() {
    let d = synthetic_roll("presets", 2);
    let conf = plenka_roll::testutil::tmp_dir("gui-curves");
    let file = conf.join("curves.toml");
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1500.0));
    h.state_mut().curves_path = Some(file.clone());
    settle(&mut h);
    let roll = |h: &Harness<'_, App>, k: &str| h.state().settings.roll.get(k).cloned();
    let preset = || By::new().role(Role::ComboBox).label("Preset");
    h.get(preset()).click();
    h.run_steps(2);
    h.get_by_label("Strong contrast").click();
    h.run_steps(2);
    assert_eq!(roll(&h, "curve").and_then(|v| v.as_str().map(str::to_string)).as_deref(), Some("strong-contrast"));
    // A curve of the roll's own, kept as "mine".
    h.state_mut().set(None, "curve", Some(toml::Value::String("0.3:0.4".into())));
    h.state_mut().changed(None);
    settle(&mut h);
    h.get_by_label("Save…").click();
    h.run_steps(2);
    let name = h.get_all(By::new().role(Role::TextInput).label("Name")).next().unwrap();
    name.focus();
    name.type_text("mine");
    h.run_steps(2);
    h.get_by_label("Save").click();
    h.run_steps(2);
    let saved = plenka_roll::curves::CurvePresets::load(&file).unwrap();
    assert_eq!(saved.get("mine").map(|c| c.text()).as_deref(), Some("0:0,0.3:0.4,1:1"));
    // Chosen for frame 2: its points written, not its name.
    h.state_mut().set(None, "curve", None);
    h.state_mut().changed(None);
    h.state_mut().selected = Some(1);
    go(&mut h, Step::Frame);
    settle(&mut h);
    h.get(preset()).click();
    h.run_steps(2);
    h.get_by_label("mine").click();
    h.run_steps(2);
    let n = h.state().frames[1].number;
    assert_eq!(h.state().settings.frames[&n].get("curve").and_then(|v| v.as_str().map(str::to_string)).as_deref(), Some("0:0,0.3:0.4,1:1"));
    settle(&mut h);
    // Shown as "mine": removed from the user's curves.
    h.get_by_label("Remove").click();
    h.run_steps(2);
    assert!(plenka_roll::curves::CurvePresets::load(&file).unwrap().list.is_empty());
    // The roll's white point by its slider: set by hand, the channels
    // moved alike.
    to_the_roll(&mut h);
    let ends = h.state().work.analysis.as_ref().unwrap().analysis.ends.clone();
    h.get(By::new().role(Role::Slider).label("White point")).set_value_accesskit(2.0);
    h.run_steps(2);
    let values = |h: &Harness<'_, App>| -> Vec<f32> { roll(h, "white-point").expect("set").as_str().unwrap().split(',').map(|x| x.parse().unwrap()).collect() };
    let v = values(&h);
    let mean = v.iter().sum::<f32>() / 3.0;
    assert!((mean - 2.0).abs() < 0.01, "{v:?}");
    assert!((v[2] - v[0] - (ends[2].1 - ends[0].1)).abs() < 0.002, "{v:?} {ends:?}");
    // A step of the wheel (or Page Up): 0.01 more on each.
    h.state_mut().step_setting(None, "white-point", 1.0);
    let w = values(&h);
    assert!(w.iter().zip(&v).all(|(w, v)| (w - v - 0.01).abs() < 0.0015), "{w:?} {v:?}");
    settle(&mut h);
}

/// A frame's settings copied (as text) and pasted on another, its picture
/// drawn by hand kept.
#[test]
fn settings_copied_to_another_frame() {
    let d = synthetic_roll("copy", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    {
        let a = h.state_mut();
        a.set(Some(1), "contrast", Some(toml::Value::Float(0.3)));
        a.set(Some(1), "picture", Some(toml::Value::String("0,0,2,2".into())));
        a.set(Some(3), "picture", Some(toml::Value::String("0,0,3,3".into())));
        a.changed(None);
        a.select(0);
    }
    h.event(egui::Event::Copy);
    h.run_steps(2);
    let text = h.state().frame_settings_text(0);
    assert_eq!(text, "contrast = 0.3\n");
    h.state_mut().select(2);
    h.event(egui::Event::Paste(text));
    h.run_steps(2);
    let f3 = &h.state().settings.frames[&3];
    assert_eq!((f3.get("contrast").and_then(|v| v.as_float()), f3.get("picture").and_then(|v| v.as_str())), (Some(0.3), Some("0,0,3,3")));
    // Not settings: nothing changes.
    h.event(egui::Event::Paste("output = \"x\"".into()));
    h.run_steps(2);
    // The contrast, the crop, and the analysis kept with the contrast.
    assert_eq!(h.state().settings.frames[&3].len(), 3);
    settle(&mut h);
}

/// The wheel scrolls the panel, even over the active setting; with Ctrl, a
/// notch over a setting moves it a step, the panel not scrolled.
#[test]
fn the_wheel_over_a_slider() {
    let d = synthetic_roll("wheel", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let slider = h.get_by_role_and_label(Role::Slider, "Contrast").rect();
    let at = slider.center();
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(1);
    let before = h.state().settings.roll.clone();
    h.event(wheel(1.0, egui::Modifiers::NONE));
    h.run_steps(3);
    assert_eq!(h.state().settings.roll, before);
    h.event(wheel(1.0, egui::Modifiers::COMMAND));
    h.run_steps(3);
    assert_eq!(h.state().settings.roll.get("contrast").and_then(|v| v.as_float()), Some(0.02));
    // Back, then as the active setting.
    h.key_press(egui::Key::Num2);
    h.run_steps(3);
    assert_eq!((h.state().panel.active, h.state().panel.offset), ("contrast", 0.0));
    // With Shift too: a fine step down.
    h.event(wheel(-1.0, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT));
    h.run_steps(3);
    assert_eq!(h.state().settings.roll.get("contrast").and_then(|v| v.as_float()), Some(0.016));
    // Without Ctrl, scrolled.
    h.event(wheel(-3.0, egui::Modifiers::NONE));
    h.run_steps(10);
    assert_eq!(h.state().settings.roll.get("contrast").and_then(|v| v.as_float()), Some(0.016));
    assert!(h.state().panel.offset > 0.0);
    settle(&mut h);
}

/// A number clicked is typed, with a point or a comma; Enter ends it there,
/// the frame still large. In the settings, the crop and the masks.
#[test]
fn a_number_is_typed() {
    let d = synthetic_roll("typed", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    go(&mut h, Step::Frame);
    settle(&mut h);
    let typed = |h: &mut Harness<'_, App>, name: &str, text: &str| {
        h.get_by_role_and_label(Role::SpinButton, name).click();
        h.run_steps(3);
        assert!(h.ctx.text_edit_focused(), "{name}");
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.event(egui::Event::Text(text.into()));
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
        assert!(!h.ctx.text_edit_focused() && h.state().view.open, "{name}");
    };
    let n = h.state().frames[0].number;
    let own = |h: &Harness<'_, App>, k: &str| h.state().settings.frames.get(&n).and_then(|t| t.get(k)).cloned();
    for (text, v) in [("0.5", 0.5), ("0,25", 0.25), ("-0,1", -0.1)] {
        typed(&mut h, "Contrast", text);
        assert_eq!(own(&h, "contrast").and_then(|v| v.as_float()), Some(v), "{text}");
    }
    go(&mut h, Step::Tool(Tool::Crop));
    settle(&mut h);
    typed(&mut h, "Angle", "1,5");
    assert_eq!(h.state().step(), Step::Tool(Tool::Crop));
    assert!(own(&h, "angle").is_some());
    h.state_mut().set(Some(n), "zone", Some(toml::Value::Array(vec![toml::Value::String("circle:1,1,0.5,0.5;exposure=-0.8".into())])));
    h.state_mut().changed(Some(0));
    go(&mut h, Step::Tool(Tool::Masks));
    h.state_mut().view.zones.chosen = Some(0);
    settle(&mut h);
    typed(&mut h, "Exposure", "0,7");
    assert!(own(&h, "zone").unwrap().to_string().contains("exposure=0.7"), "{:?}", own(&h, "zone"));
    settle(&mut h);
}

/// Each kind of control (text, three sliders, choice), the roll's and the
/// frame's, for a negative and a slide; the export panel's every choice.
#[test]
fn every_kind_of_control_and_the_export_choices() {
    let d = synthetic_roll("controls", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 2600.0));
    settle(&mut h);
    let roll = |h: &Harness<'_, App>, k: &str| h.state().settings.roll.get(k).map(|v| v.to_string());
    unfold(&mut h, &["Film", "more Film", "Sharpness", "more Sharpness"]);
    // A text: kept as typed until it reads, then set.
    let black = || By::new().role(Role::TextInput).label("Black level");
    h.get(black()).focus();
    h.get(black()).type_text("0.1,x");
    h.run_steps(2);
    assert_eq!(roll(&h, "black"), None);
    h.key_press(egui::Key::Backspace);
    h.run_steps(1);
    h.get(black()).type_text("0.1,0.1");
    h.run_steps(2);
    assert_eq!(roll(&h, "black"), Some("\"0.1,0.1,0.1\"".into()));
    // The balance's three sliders.
    h.get(By::new().role(Role::Slider).label("Balance R")).set_value_accesskit(0.5);
    h.run_steps(2);
    assert_eq!(roll(&h, "balance"), Some("\"0.5,0,0\"".into()));
    // Those of the shadows, on their own.
    h.get(By::new().role(Role::Slider).label("Shadow balance G")).set_value_accesskit(-0.2);
    h.run_steps(2);
    assert_eq!((roll(&h, "balance-shadows"), roll(&h, "balance-highlights")), (Some("\"0,-0.2,0\"".into()), None));
    settle(&mut h);

    // The export panel.
    let pick = |h: &mut Harness<'_, App>, combo: &str, item: &str| {
        h.get_by_role_and_label(Role::ComboBox, combo).click();
        h.run_steps(2);
        h.get_by_label(item).click();
        h.run_steps(2);
    };
    // The recipes: the default one ticked.
    go(&mut h, Step::Export);
    h.run_steps(2);
    let recipe = |name: &'static str| By::new().role(Role::CheckBox).label(name).include_labels();
    h.get(recipe("jpeg")).click();
    h.run_steps(2);
    assert_eq!(roll(&h, "export"), Some("[\"tiff\", \"jpeg\"]".into()));
    h.get(recipe("tiff")).click();
    h.run_steps(2);
    assert_eq!(roll(&h, "export"), Some("[\"jpeg\"]".into()));
    assert_eq!(h.state().resolved.as_ref().unwrap().roll.export, ["jpeg"]);
    h.get_by_label("Contact sheet (PDF)").click();
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("Frames per strip").include_labels()).click();
    h.run_steps(2);
    pick(&mut h, "Strips", "upside down");
    let r = h.state().resolved.as_ref().unwrap().roll.clone();
    assert_eq!((r.contact_sheet, r.contact_row), (true, Some(6)));
    assert_eq!(roll(&h, "contact-turn"), Some("\"180\"".into()));
    pick(&mut h, "Page", "landscape");
    assert_eq!(roll(&h, "contact-orientation"), Some("\"landscape\"".into()));
    assert_eq!(h.state().resolved.as_ref().unwrap().roll.contact_orientation, plenka_roll::settings::ContactPage::Landscape);
    // Where they go: each recipe's first file, the sheet at the roll's root.
    let name = h.state().dir.as_ref().unwrap().file_name().unwrap().to_string_lossy().into_owned();
    h.get_by_label_contains(&sep(&format!("jpeg/{name}-01.jpg…\n{name}-contact.pdf")));
    // A recipe the roll names, gone from the user's.
    h.state_mut().set(None, "export", Some(toml::Value::Array(vec![toml::Value::String("web".into())])));
    h.state_mut().resolve();
    h.run_steps(2);
    h.get_by_label("web: no such recipe");
    h.get_by_label_contains("no export recipe named \"web\"");
    h.state_mut().set(None, "export", Some(toml::Value::Array(vec![toml::Value::String("jpeg".into())])));
    h.state_mut().resolve();
    h.run_steps(2);
    assert!(!h.state().busy(), "no preview drawn again");
    go(&mut h, Step::Sheet);
    h.run_steps(2);

    // The frame's own: its balance, moved from the roll's, and the rows under More.
    h.state_mut().selected = Some(1);
    h.run_steps(2);
    go(&mut h, Step::Frame);
    h.run_steps(2);
    // The groups stay open, as the roll's were.
    h.get(By::new().role(Role::Slider).label("Balance G")).set_value_accesskit(-0.25);
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&2].get("balance").map(|v| v.to_string()), Some("\"0.5,-0.25,0\"".into()));
    assert!(h.query_all_by_label("Sharpen µm").next().is_some());

    // A slide: its own controls.
    to_the_roll(&mut h);
    pick(&mut h, "Film", "slide");
    assert_eq!(roll(&h, "film"), Some("\"slide\"".into()));
    assert!(h.query_by_label("Film base").is_none());
    settle(&mut h);
}

/// The roll's exposure: its value kept, automatic again, moved by hand; a
/// setting's mark; a frame's exposure
/// moved; a light dust note.
#[test]
fn exposure_by_hand_and_settings_reset() {
    let d = synthetic_roll("reset", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    let roll = |h: &Harness<'_, App>, k: &str| h.state().settings.roll.get(k).cloned();
    h.get_by_label("auto Exposure").click();
    h.run_steps(2);
    assert!(roll(&h, "exposure").is_some());
    h.get_by_label("reset Exposure").click();
    h.run_steps(2);
    assert!(roll(&h, "exposure").is_none());
    let exposure = || By::new().role(Role::Slider).label("Exposure");
    h.get_all(exposure()).next().unwrap().set_value_accesskit(1.25);
    h.run_steps(2);
    assert_eq!(roll(&h, "exposure").and_then(|v| v.as_float()), Some(1.25));
    h.get_by_label("reset Exposure").click();
    h.run_steps(2);
    assert!(roll(&h, "exposure").is_none());
    // Contrast set, then reset.
    let contrast = || By::new().role(Role::Slider).label("Contrast");
    h.get_all(contrast()).next().unwrap().set_value_accesskit(0.3);
    h.run_steps(2);
    assert!(roll(&h, "contrast").is_some());
    // Its mark (crop has one too).
    h.get_by_label("reset Contrast").click();
    h.run_steps(2);
    assert!(roll(&h, "contrast").is_none());
    assert!(roll(&h, "crop").is_some());
    settle(&mut h);

    // Frame 1: a little dust, its own exposure moved.
    h.state_mut().frames[0].dirt = Some(plenka_roll::convert::Dirt::Infrared(0.01));
    h.state_mut().selected = Some(0);
    h.run_steps(2);
    go(&mut h, Step::Frame);
    h.run_steps(2);
    assert!(h.query_by_label_contains("dusty: ").is_none());
    h.get_by_label_contains("dust: ");
    h.get_all(exposure()).last().unwrap().set_value_accesskit(-0.5);
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&1].get("exposure").and_then(|v| v.as_float()), Some(-0.5));
    settle(&mut h);
}

/// A pick begun on a frame, another frame then shown: the point is that of
/// the frame clicked, not of the first one with the other's densities.
#[test]
fn a_pick_goes_to_the_frame_clicked() {
    let d = synthetic_roll("pick-moved", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    settle(&mut h);
    h.state_mut().start_pick(crate::app::views::Aim::Black, Some(1));
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    assert_eq!(h.state().selected, Some(1));
    let pick = h.state().view.picking().expect("still picking");
    h.state_mut().pick_at(1, work::Orient::default(), (0.5, 0.5), pick);
    let frames = &h.state().settings.frames;
    assert!(frames.get(&2).is_some_and(|t| t.contains_key("black-point")) && !frames.contains_key(&1), "{frames:?}");
}

/// A fine step smaller than a thousandth is not rounded away.
#[test]
fn the_finest_step_moves_its_setting() {
    let d = synthetic_roll("fine-step", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let v = h.state().number(None, "sharpen-threshold").unwrap().0;
    let new = h.state_mut().step_setting(None, "sharpen-threshold", super::settings_panel::FINE).unwrap();
    assert!((new - v - 0.0004).abs() < 1e-6, "{v} {new}");
}

/// What fails while the previews are made is in the banner, once; not that
/// of a roll closed since.
#[test]
fn a_preview_that_fails_is_told_once() {
    let d = synthetic_roll("unrendered", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let now = h.state().work.placed;
    let fail = |h: &mut Harness<'_, App>, generation: u64, error: &str| {
        h.state().work.tx.send(Msg::Unrendered { generation, error: error.into() }).unwrap();
        h.run_steps(2);
    };
    fail(&mut h, now + 5, "analysis: one");
    fail(&mut h, now + 5, "02.tiff: two");
    fail(&mut h, now + 6, "analysis: one");
    assert_eq!(h.state().errors, ["analysis: one"]);
    assert_eq!(h.state().log.iter().filter(|l| l.contains("one") || l.contains("two")).count(), 3);
    h.state_mut().others = Some(Vec::new());
    h.state_mut().places_changed();
    assert!(h.state().others.is_none());
    fail(&mut h, now, "late");
    assert_eq!(h.state().errors.len(), 1);
}

/// A slider double-clicked on its rail goes back to its default: the
/// roll's, or for a frame the roll's value.
#[test]
fn a_slider_double_clicked_is_reset() {
    let d = synthetic_roll("double-click", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    // A step is a quarter of a second: a slow double click.
    h.ctx.options_mut(|o| o.input_options.max_double_click_delay = 2.0);
    settle(&mut h);
    let double = |h: &mut Harness<'_, App>, label: &str| {
        let r = h.get(By::new().role(Role::Slider).label(label)).rect();
        let at = egui::pos2(r.left() + 30.0, r.center().y);
        h.event(egui::Event::PointerMoved(at));
        // Not the third of the clicks before.
        h.run_steps(10);
        for pressed in [true, false, true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        }
        h.run_steps(2);
    };
    for (key, label) in [("exposure", "Exposure"), ("contrast", "Contrast"), ("white-point", "White point")] {
        let v = if key == "white-point" { toml::Value::String("1.1,1.2,1.3".into()) } else { toml::Value::Float(0.5) };
        h.state_mut().set(None, key, Some(v));
        h.state_mut().changed(None);
        settle(&mut h);
        double(&mut h, label);
        assert!(!h.state().settings.roll.contains_key(key), "{:?}", h.state().settings.roll);
    }
    h.state_mut().set(None, "balance", Some(toml::Value::String("0.3,0.1,0.2".into())));
    h.state_mut().changed(None);
    settle(&mut h);
    double(&mut h, "Balance R");
    assert_eq!(h.state().settings.roll.get("balance").and_then(|v| v.as_str()), Some("0,0.1,0.2"));
    // A frame's own.
    h.state_mut().select(1);
    h.run_steps(2);
    go(&mut h, Step::Frame);
    for (key, label) in [("exposure", "Exposure"), ("contrast", "Contrast")] {
        h.state_mut().set(Some(2), key, Some(toml::Value::Float(0.5)));
        h.state_mut().changed(Some(1));
        settle(&mut h);
        double(&mut h, label);
        assert!(h.state().settings.frames.get(&2).is_none_or(|t| !t.contains_key(key)), "{:?}", h.state().settings.frames);
    }
}

/// A frame's own curve is drawn over that frame's histogram, and what the
/// roll line says of frames analysed alone.
#[test]
fn the_graph_of_a_frame() {
    let d = synthetic_roll("frame-graph", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    h.state_mut().set(None, "per-frame", Some(toml::Value::Boolean(true)));
    h.state_mut().changed(None);
    settle(&mut h);
    assert!(h.query_by_label_contains("each frame analysed alone").is_some());
    h.state_mut().select(1);
    h.run_steps(2);
    go(&mut h, Step::Frame);
    h.run_steps(2);
    h.state_mut().set(Some(2), "curve", Some(toml::Value::String("0.2:0.1,0.8:0.9".into())));
    h.state_mut().changed(Some(1));
    settle(&mut h);
    h.get_by_label("Graph").click();
    h.run_steps(2);
    assert!(h.query_by_label("Save…").is_some(), "the graph is open");
}

/// The active setting is the roll's alone, a frame open: the keys leave the
/// frame without it, its file would not be read back.
#[test]
fn a_roll_s_setting_is_not_moved_on_a_frame() {
    let d = synthetic_roll("roll-only", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().panel.active = "film-gamma";
    h.state_mut().select(0);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!((h.state().view.open, h.state().panel.target), (true, Target::Frame));
    h.key_press(egui::Key::PageUp);
    h.run_steps(3);
    assert!(h.state().settings.frames.is_empty() && h.state().resolved.is_ok());
    // One of the frame's moves.
    h.state_mut().panel.active = "contrast";
    h.key_press(egui::Key::PageUp);
    h.run_steps(3);
    assert!(h.state().settings.frames[&1].contains_key("contrast") && h.state().resolved.is_ok());
}

/// The measuring stopped while a change waits for the pointer's release:
/// the frames are known to be out of date, not exported as they were.
#[test]
fn stopped_while_a_change_waits() {
    let d = synthetic_roll("stop-waiting", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let a = h.state_mut();
    a.set(Some(2), "angle", Some(toml::Value::Float(3.0)));
    a.setting_changed("angle", Some(1));
    a.stop_measuring();
    assert!(a.work.remeasure.is_none());
    assert_eq!(a.frames.iter().map(|f| f.stopped).collect::<Vec<_>>(), [false, true]);
}

/// The gray pipette: what is clicked comes out gray, as bright as it was;
/// for the frame when it has a balance of its own; nothing in the deepest
/// black; slides have this one alone.
#[test]
fn a_gray_picked_sets_the_balance() {
    use crate::app::views::{Aim, Pick};
    let d = synthetic_roll("gray-pick", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().set(None, "balance", Some(toml::Value::String("0.4,0,-0.4".into())));
    h.state_mut().changed(None);
    h.state_mut().select(0);
    h.state_mut().open_view();
    settle(&mut h);
    let color = |h: &Harness<'_, App>| {
        let i = h.state().frames[0].image.as_ref().unwrap();
        let [w, n] = i.resolution();
        let p = i.pixels()[n / 2 * w + w / 2];
        [p.r() as i32, p.g() as i32, p.b() as i32]
    };
    let before = color(&h);
    assert!(before[0] - before[2] > 20, "{before:?}");
    let pick = Pick { aim: Aim::Gray, frame: None };
    h.state_mut().pick_at(0, work::Orient::default(), (0.5, 0.5), pick);
    assert!(h.state().toast.as_ref().unwrap().0.starts_with("balance: R "));
    settle(&mut h);
    wait(&mut h, "the preview", |a| !a.busy());
    let after = color(&h);
    assert!((after[0] - after[1]).abs() < 6 && (after[2] - after[1]).abs() < 6 && (after[1] - before[1]).abs() < 12, "{before:?} {after:?}");
    let roll = h.state().settings.roll["balance"].clone();
    // Its own balance: that is the one set.
    h.state_mut().set(Some(1), "balance", Some(toml::Value::String("0,0.5,0".into())));
    h.state_mut().changed(None);
    settle(&mut h);
    h.state_mut().pick_at(0, work::Orient::default(), (0.5, 0.5), pick);
    let own = h.state().settings.frames[&1]["balance"].clone();
    assert!(own.as_str() != Some("0,0.5,0") && h.state().settings.roll["balance"] == roll);
    settle(&mut h);
    assert_eq!(h.state().aims(), Aim::ALL);
    h.state_mut().set(None, "film", Some(toml::Value::String("slide".into())));
    h.state_mut().resolve();
    assert_eq!(h.state().aims(), [Aim::Gray]);
}

/// Shift held, a rail moves its value by a fifth of the pointer's way, from
/// where it was; without it, the handle goes under the pointer. The box takes
/// what the rail does not show.
#[test]
fn a_fine_drag_and_a_value_out_of_the_rail() {
    let d = synthetic_roll("fine-drag", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let contrast = |h: &Harness<'_, App>| h.state().settings.roll.get("contrast").and_then(|v| v.as_float()).unwrap_or(0.0);
    let rail = h.get_by_role_and_label(Role::Slider, "Contrast").rect();
    let drag = |h: &mut Harness<'_, App>, from: f32, by: f32, modifiers: egui::Modifiers| {
        let at = |x: f32| egui::pos2(x, rail.center().y);
        let button = |x, pressed| egui::Event::PointerButton { pos: at(x), button: egui::PointerButton::Primary, pressed, modifiers };
        h.event(egui::Event::ModifiersChanged(modifiers));
        h.event(egui::Event::PointerMoved(at(from)));
        h.run_steps(1);
        h.event(button(from, true));
        h.run_steps(1);
        for k in 1..=5 {
            h.event(egui::Event::PointerMoved(at(from + by * k as f32 / 5.0)));
            h.run_steps(1);
        }
        h.event(button(from + by, false));
        h.run_steps(1);
        h.event(egui::Event::ModifiersChanged(Default::default()));
        h.run_steps(20);
    };
    let from = rail.left() + 60.0;
    drag(&mut h, from, 30.0, egui::Modifiers::NONE);
    let coarse = contrast(&h);
    assert!(coarse.abs() > 0.05, "{coarse}");
    // Taken elsewhere on the rail: no jump there.
    drag(&mut h, from, 30.0, egui::Modifiers::SHIFT);
    let fine = contrast(&h) - coarse;
    assert!(fine > 0.02 && fine < 0.2, "{coarse} then {fine} more");
    drag(&mut h, from, 30.0, egui::Modifiers::NONE);
    assert!((contrast(&h) - coarse).abs() < 0.03, "{} {coarse}", contrast(&h));
    // The exposure: 7 stops, past its rail's end, are kept; the contrast of
    // the hardest papers too.
    h.state_mut().set(None, "contrast", Some(toml::Value::Float(3.0)));
    h.state_mut().set(None, "exposure", Some(toml::Value::Float(7.0)));
    h.state_mut().changed(None);
    h.run_steps(4);
    assert_eq!(h.state().settings.roll["exposure"].as_float(), Some(7.0));
    assert_eq!(contrast(&h), 3.0);
    h.state_mut().step_setting(None, "exposure", 5.0);
    assert_eq!(h.state().settings.roll["exposure"].as_float(), Some(7.5));
    settle(&mut h);
}

/// Changed only: the settings set, from every group and unfolded, those of
/// the frame when it is edited; a setting the keys move to is seen again. The
/// rows do not move from the roll to a frame.
#[test]
fn only_the_settings_changed() {
    let d = synthetic_roll("changed-only", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    h.state_mut().set(None, "white-clip", Some(toml::Value::Float(0.5)));
    h.state_mut().set(Some(2), "grain", Some(toml::Value::Float(0.3)));
    h.state_mut().changed(None);
    h.state_mut().select(1);
    settle(&mut h);
    let slider = |h: &Harness<'_, App>, name: &str| h.query_all(By::new().role(Role::Slider).label(name)).map(|n| n.rect()).next();
    let of_roll = slider(&h, "Contrast").unwrap();
    assert!(slider(&h, "White clip %").is_none(), "under More");
    go(&mut h, Step::Frame);
    h.run_steps(3);
    assert_eq!(slider(&h, "Contrast"), Some(of_roll));
    assert!(slider(&h, "Grain").is_none(), "folded");
    let filter = || By::new().role(Role::CheckBox).label("Changed only").include_labels();
    h.get(filter()).click();
    h.run_steps(3);
    assert!(slider(&h, "Grain").is_some() && slider(&h, "Contrast").is_none() && slider(&h, "Exposure").is_none());
    h.get_by_label("reset Grain").click();
    h.run_steps(3);
    h.get_by_label_contains("Nothing of its own");
    to_the_roll(&mut h);
    h.run_steps(1);
    assert!(slider(&h, "White clip %").is_some() && slider(&h, "Contrast").is_none());
    // The keys move to one not shown.
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::ArrowRight);
    h.run_steps(4);
    assert!(!h.state().panel.changed_only && slider(&h, "Contrast").is_some());
    // As far as a group folded, which unfolds.
    while h.state().panel.active != "grain" {
        h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::ArrowRight);
        h.run_steps(2);
    }
    h.run_steps(4);
    assert!(slider(&h, "Grain").is_some());
    settle(&mut h);
}

/// The foot of the panel tells what the active setting does, or the one the
/// pointer rests on; passed over, it is not told.
#[test]
fn the_foot_of_the_panel_explains() {
    let d = synthetic_roll("foot", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let explained = |h: &Harness<'_, App>, start: &str| h.query_all(By::new().role(Role::Label).label_contains(start)).count() > 0;
    assert!(explained(&h, "How light the positive is"));
    let at = |h: &Harness<'_, App>, name: &str| h.get(By::new().role(Role::Slider).label(name)).rect().center();
    let clarity = at(&h, "Clarity");
    h.hover_at(clarity);
    h.run_steps(1);
    assert!(explained(&h, "How light the positive is") && !explained(&h, "Local contrast:"));
    h.run_steps(30);
    assert!(explained(&h, "Local contrast:") && !explained(&h, "How light the positive is"));
    // On the way to the foot, over another: still that one.
    let foot = h.get_by_label("In the guide").rect().center();
    h.hover_at(at(&h, "Local tone"));
    h.run_steps(1);
    h.hover_at(foot);
    h.run_steps(30);
    assert!(explained(&h, "Local contrast:"));
    h.hover_at(egui::pos2(200.0, 400.0));
    h.run_steps(3);
    assert!(explained(&h, "How light the positive is"));
    // Another one active: that one.
    h.key_press(egui::Key::Num2);
    h.run_steps(3);
    assert!(!explained(&h, "How light the positive is"));
}

/// The side panel dragged narrower and wider, within its bounds, and as
/// narrow at each step.
#[test]
fn the_panel_is_as_wide_as_one_wants() {
    let d = synthetic_roll("panel", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let left = |h: &Harness<'_, App>| h.get_by_label("The whole roll").rect().left() - 8.0;
    let drag = |h: &mut Harness<'_, App>, to: f32| {
        let (from, to) = (egui::pos2(left(h), 600.0), egui::pos2(to, 600.0));
        h.hover_at(from);
        h.run_steps(2);
        h.drag_at(from);
        h.run_steps(2);
        h.hover_at(to);
        h.run_steps(2);
        h.drop_at(to);
        h.run_steps(4);
    };
    drag(&mut h, 1300.0);
    for tab in [Task::Settings, Task::Information, Task::Export] {
        h.state_mut().task = tab;
        h.run_steps(4);
        assert!((1095.0..=1105.0).contains(&left(&h)), "{tab:?}: {}", left(&h));
    }
    drag(&mut h, 500.0);
    assert!((975.0..=985.0).contains(&left(&h)), "{}", left(&h));
}

/// The sliders are at the same height for the roll, a frame or several, in
/// the panel at its widest as at its narrowest.
#[test]
fn the_sliders_stay_where_they_are() {
    for lang in [crate::i18n::Lang::En, crate::i18n::Lang::Fr] {
        for width in [960.0, 1400.0] {
            let d = synthetic_roll("header", 3);
            let mut h = harness_sized(d.clone(), false, egui::vec2(width, 800.0));
            settle(&mut h);
            crate::i18n::set(lang);
            h.run_steps(3);
            let name = tr!("Contrast");
            let at = |h: &Harness<'_, App>| h.get_by_role_and_label(Role::Slider, name).rect().top();
            let roll = at(&h);
            h.state_mut().select(1);
            go(&mut h, Step::Frame);
            h.run_steps(3);
            assert_eq!(at(&h), roll, "{lang:?}, {width}: a frame");
            h.state_mut().select_all();
            h.run_steps(3);
            assert_eq!(h.state().panel.target, Target::Frame);
            assert_eq!(at(&h), roll, "{lang:?}, {width}: several");
            crate::i18n::set(crate::i18n::Lang::En);
        }
    }
}

/// A black and white roll toned: its previews take the color, the tints
/// moved by hand make it one's own, none leaves no setting.
#[test]
fn a_black_and_white_roll_is_toned() {
    let d = bw_roll("toned", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    wait(&mut h, "the previews", |a| !a.busy());
    // How far its most colored pixel is from gray.
    let chroma = |h: &Harness<'_, App>| h.state().frames[0].image.as_ref().unwrap().pixels().iter().map(|p| p.r() as i32 - p.b() as i32).max().unwrap();
    let written = |h: &Harness<'_, App>| h.state().settings.roll.get("toning").map(|v| v.as_str().unwrap().to_string());
    assert_eq!(chroma(&h), 0);
    h.state_mut().set(None, "toning", Some(toml::Value::String("sepia".into())));
    h.state_mut().changed(None);
    settle(&mut h);
    wait(&mut h, "the toned previews", |a| !a.busy());
    assert!(chroma(&h) > 20, "{}", chroma(&h));
    h.get(By::new().role(Role::Slider).label("Strength in the shadows")).set_value_accesskit(40.0);
    h.run_steps(2);
    assert_eq!(written(&h).as_deref(), Some("55:40,75:45"));
    settle(&mut h);
    let pick = |h: &mut Harness<'_, App>, item: &str| {
        h.get(By::new().role(Role::ComboBox).label("Toning")).click();
        h.run_steps(2);
        h.get_by_label(item).click();
        h.run_steps(2);
    };
    pick(&mut h, "gold");
    assert_eq!(written(&h).as_deref(), Some("gold"));
    pick(&mut h, "selenium and gold");
    assert_eq!(written(&h).as_deref(), Some("selenium-gold"));
    pick(&mut h, "none");
    assert_eq!(written(&h), None);
    settle(&mut h);
}

/// A touchpad turns by points, some mice by pages: both move the setting under the pointer.
#[test]
fn a_wheel_in_points_and_in_pages() {
    let d = synthetic_roll("wheel-units", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let at = h.get_by_role_and_label(Role::Slider, "Contrast").rect().center();
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(1);
    let contrast = |h: &Harness<'_, App>| h.state().settings.roll.get("contrast").and_then(|v| v.as_float());
    let turn = |h: &mut Harness<'_, App>, unit, by: f32| {
        let modifiers = egui::Modifiers::COMMAND;
        h.event(egui::Event::MouseWheel { unit, delta: egui::vec2(0.0, by), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers });
        h.run_steps(3);
    };
    // 40 points are a notch.
    turn(&mut h, egui::MouseWheelUnit::Point, 40.0);
    assert_eq!(contrast(&h), Some(0.02));
    turn(&mut h, egui::MouseWheelUnit::Page, 1.0);
    assert_eq!(contrast(&h), Some(0.12));
    settle(&mut h);
}

/// What a frame gets from the roll is kept as its own by its name's menu, whatever its kind: what
/// is then set for the roll leaves it. Back to the roll's by the same menu.
#[test]
fn a_value_kept_for_the_frame() {
    let d = synthetic_roll("keep-value", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 3000.0));
    settle(&mut h);
    unfold(&mut h, &["Geometry"]);
    h.state_mut().set(None, "balance", Some(toml::Value::String("0.2,0,-0.1".into())));
    h.state_mut().set(None, "saturation", Some(toml::Value::Float(0.3)));
    h.state_mut().set(None, "ratio", Some(toml::Value::String("3:2".into())));
    h.state_mut().changed(None);
    h.state_mut().select(0);
    go(&mut h, Step::Frame);
    settle(&mut h);
    let choose = |h: &mut Harness<'_, App>, name: &str, item: &str| {
        h.get_all(By::new().role(Role::Label).label(name)).next().unwrap().click_secondary();
        h.run_steps(3);
        h.get_by_label(item).click();
        h.run_steps(3);
    };
    let own = |h: &Harness<'_, App>, k: &str| h.state().settings.frames.get(&1).and_then(|t| t.get(k)).map(|v| v.to_string());
    for (name, key, kept) in [("Saturation", "saturation", "0.3"), ("Balance", "balance", "\"0.2,0,-0.1\""), ("Mirror", "mirror", "false"), ("Crop", "crop", "\"none\""), ("Ratio", "ratio", "\"3:2\"")] {
        choose(&mut h, name, "Keep this value for the frame");
        assert_eq!(own(&h, key).as_deref(), Some(kept), "{name}");
        choose(&mut h, name, "Back to the roll's");
        assert_eq!(own(&h, key), None, "{name}");
        settle(&mut h);
    }
    // Measured on the roll: the numbers it has now.
    choose(&mut h, "Black point", "Keep this value for the frame");
    assert!(own(&h, "black-point").is_some_and(|v| v.matches(',').count() == 2), "{:?}", own(&h, "black-point"));
    settle(&mut h);
}

/// A whole group of the roll's settings back to their defaults, the others left.
#[test]
fn a_group_of_the_roll_reset() {
    let d = synthetic_roll("group-reset", 1);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 2600.0));
    settle(&mut h);
    for (k, v) in [("contrast", 0.2), ("clarity", 0.4), ("local", 0.1)] {
        h.state_mut().set(None, k, Some(toml::Value::Float(v)));
    }
    h.state_mut().changed(None);
    settle(&mut h);
    h.get_by_label("reset Tone").click();
    h.run_steps(3);
    let roll = &h.state().settings.roll;
    assert!(roll.contains_key("contrast") && !roll.contains_key("clarity") && !roll.contains_key("local"), "{roll:?}");
    // The active setting alone, by its key.
    h.state_mut().panel.active = "contrast";
    h.key_press(egui::Key::Backspace);
    h.run_steps(3);
    assert!(!h.state().settings.roll.contains_key("contrast"));
    assert_eq!(h.state().toast.as_ref().map(|t| t.0.as_str()), Some("Contrast: the default (whole roll)"));
    settle(&mut h);
}
