// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The window driven without a screen (kittest).

use super::*;
use crate::scan::Scanned;
use crate::testroll::synthetic_roll;
use crate::work::Msg;
use egui::accesskit::Role;
use egui_kittest::kittest::{By, NodeT, Queryable};
use egui_kittest::Harness;
use std::time::Duration;

fn harness(dir: PathBuf, render: bool) -> Harness<'static, App> {
    harness_sized(dir, render, egui::vec2(1400.0, 900.0))
}

fn harness_sized(dir: PathBuf, render: bool, size: egui::Vec2) -> Harness<'static, App> {
    let b = Harness::builder().with_size(size);
    let b = if render { b.wgpu() } else { b };
    b.build_eframe(move |cc| App::new(cc, Some(dir)))
}

/// `path` with the system's separator, as the interface shows paths.
fn sep(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// Step until `done`, the work running meanwhile; false after 6000 steps,
/// 2 minutes at least: a real roll (`PLENKA_GUI_ROLL`) takes a while.
/// Steps and not a time limit: on a loaded machine or in an instrumented
/// build the steps slow down with the work.
fn stepped_until(h: &mut Harness<'_, App>, done: impl Fn(&Harness<'_, App>) -> bool) -> bool {
    for _ in 0..6000 {
        h.step();
        if done(h) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// Step until every frame shows the newest render of the roll, and the
/// frame view its frame at full size.
fn settle(h: &mut Harness<'_, App>) {
    let settled = stepped_until(h, |h| {
        let a = h.state();
        let detail = a.view.asked.is_none() && a.view.uploading.is_none() && a.detail_wanted(&h.ctx).is_none();
        !a.frames.is_empty() && a.measuring() == 0 && !a.busy() && a.work.analysis.is_some() && detail
    });
    if settled {
        h.step();
        return;
    }
    let a = h.state();
    let shown: Vec<u64> = a.frames.iter().map(|f| f.shown).collect();
    panic!(
        "the roll's previews did not come: generation {}, stale {:?}, measuring {}, shown {shown:?}, log {:?}",
        a.work.generation.load(Ordering::Relaxed),
        a.work.stale,
        a.measuring(),
        a.log
    );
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
    // Frame 2 selected: its exposure ticked, then moved.
    h.state_mut().selected = Some(1);
    h.run_steps(2);
    h.get_by_label("Frame 2").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::CheckBox, "Exposure").click();
    h.run_steps(2);
    let roll = h.state().work.analysis.as_ref().unwrap().analysis.exposure;
    let own = h.state().settings.frames[&2]["exposure"].as_float().unwrap();
    assert!((own - roll as f64).abs() < 0.01, "{own} {roll}");
    settle(&mut h);
    // Saved as plenka convert reads it.
    h.state_mut().save();
    let file = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
    assert_eq!(file.roll.get("crop").and_then(|v| v.as_str()), Some("none"));
    assert!(file.frames[&2].contains_key("exposure"));
}

/// Stop: the frames not measured yet are left so (no spinner forever, the
/// export not on their measurements), and Recompute measures them.
#[test]
fn the_measuring_stopped_then_recomputed() {
    let d = synthetic_roll("stopped", 3);
    let mut h = harness(d.clone(), false);
    // Asked again and stopped at once, without a step between: the first
    // measuring may have given frames already, none of this one's is
    // received, so every frame is left.
    let ctx = h.ctx.clone();
    h.state_mut().recompute(&ctx);
    h.state_mut().stop_work();
    h.run_steps(5);
    let a = h.state();
    assert!(a.frames.iter().all(|f| f.stopped && f.measured.is_none()));
    assert_eq!(a.measuring(), 0);
    assert!(!a.working());
    assert!(h.query_by_label("Stop").is_none());
    assert!(a.log.iter().any(|l| l == "Measuring stopped: 3 frames left"), "{:?}", a.log);
    h.get_by_label("Recompute").click();
    settle(&mut h);
    assert!(h.state().frames.iter().all(|f| !f.stopped && f.texture.is_some()));
}

/// Stop while previews are to be rendered: those shown stay, nothing is
/// left to wait for, and the next change renders them all again.
#[test]
fn the_previews_stopped_then_rendered_by_the_next_change() {
    let d = synthetic_roll("previews-stopped", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let shown = |h: &Harness<'_, App>| h.state().frames.iter().map(|f| f.shown).collect::<Vec<_>>();
    let before = shown(&h);
    let contrast = |h: &mut Harness<'_, App>, v: f64| {
        h.state_mut().set(None, "contrast", Some(toml::Value::Float(v)));
        h.state_mut().changed(None);
    };
    contrast(&mut h, 0.3);
    assert!(h.state().busy());
    h.state_mut().stop_work();
    assert!(!h.state().busy() && !h.state().working());
    assert!(h.state().log.iter().any(|l| l == "Previews stopped"), "{:?}", h.state().log);
    h.run_steps(5);
    assert!(!h.state().busy());
    assert_eq!(shown(&h), before);
    contrast(&mut h, 0.5);
    settle(&mut h);
    assert!(shown(&h).iter().zip(&before).all(|(now, before)| now > before), "{before:?} {:?}", shown(&h));
}

/// A value moved without its tick first: the move makes it the frame's
/// (or the roll's, for its automatic exposure); unticked, it is the
/// roll's again.
#[test]
fn moving_a_value_ticks_it() {
    let d = synthetic_roll("tick", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    h.state_mut().selected = Some(1);
    h.run_steps(2);
    let exposure = || By::new().role(Role::Slider).label("Exposure");
    // The frame's: one exposure shown.
    h.get_by_label("Frame 2").click();
    h.run_steps(2);
    assert_eq!(h.get_all(exposure()).count(), 1);
    h.get(exposure()).set_value_accesskit(1.5);
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&2].get("exposure").and_then(|v| v.as_float()), Some(1.5));
    assert!(!h.state().settings.roll.contains_key("exposure"));
    assert!(h.get_by_role_and_label(Role::CheckBox, "Exposure").accesskit_node().toggled() == Some(egui::accesskit::Toggled::True));
    h.get_by_role_and_label(Role::CheckBox, "Exposure").click();
    h.run_steps(2);
    assert!(!h.state().settings.frames.contains_key(&2));
    // The roll's automatic exposure: moved, set by hand.
    h.get_by_label("Whole roll").click();
    h.run_steps(2);
    h.get(exposure()).set_value_accesskit(2.0);
    h.run_steps(2);
    assert_eq!(h.state().settings.roll.get("exposure").and_then(|v| v.as_float()), Some(2.0));
    settle(&mut h);
}

#[test]
fn a_frame_mirrored_and_cropped_on_its_own() {
    let d = synthetic_roll("own", 2);
    // Tall enough for the frame's settings without scrolling.
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    h.state_mut().selected = Some(1);
    h.run_steps(2);
    // The frame's Mirror: its own (the roll's value), then its value on.
    // The frame's own labels its value: found with the labels.
    h.get_by_label("Frame 2").click();
    h.run_steps(2);
    let mirror = || By::new().role(Role::CheckBox).label("Mirror").include_labels();
    assert_eq!(h.get_all(mirror()).count(), 2);
    h.get_all(mirror()).next().unwrap().click();
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&2].get("mirror").and_then(|v| v.as_bool()), Some(false));
    h.get_all(mirror()).nth(1).unwrap().click();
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
fn the_frame_view() {
    let d = synthetic_roll("view", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().view.open = true;
    settle(&mut h);
    let detail = h.state().view.detail.as_ref().expect("rendered at full size");
    assert_eq!((detail.index, detail.width, detail.height, detail.levels.len()), (1, 300, 200, 1));
    h.get_by_label("100%").click();
    h.run_steps(2);
    assert_eq!(h.state().view.look.zoom.scale, Some(1.0));
    // The next frame, whole, then its scan.
    h.get_by_label("›").click();
    h.run_steps(2);
    assert_eq!((h.state().selected, h.state().view.look.zoom.scale), (Some(2), None));
    settle(&mut h);
    assert_eq!(h.state().view.detail.as_ref().map(|d| d.index), Some(2));
    // A setting changed there: the frame shown is rendered first, then
    // the other frames' previews (the filmstrip's) on the same analysis,
    // the frame view's render kept.
    let shown: Vec<u64> = h.state().frames.iter().map(|f| f.shown).collect();
    h.state_mut().set(None, "contrast", Some(toml::Value::Float(0.3)));
    h.state_mut().changed(None);
    settle(&mut h);
    let now: Vec<u64> = h.state().frames.iter().map(|f| f.shown).collect();
    assert!(now[2] > shown[2], "{shown:?} {now:?}");
    wait(&mut h, "the filmstrip's previews", |a| a.frames.iter().all(|f| f.shown == now[2]) && !a.busy());
    assert_eq!(h.state().view.detail.as_ref().map(|d| (d.index, d.generation)), Some((2, now[2])));
    assert!(h.state().view.asked.is_none());
    // The change's latency timed: the frame view's render, at full size,
    // then the filmstrip's previews.
    let w = h.state().work.waiting.expect("the change timed");
    assert_eq!((w.generation, w.view, w.full, w.previews), (Some(now[2]), true, true, true));
    h.get_by_label("Negative").click();
    h.run_steps(2);
    assert!(h.state().view.look.scan);
    assert_eq!(h.state().view.scan_texture.as_ref().map(|t| t.0), Some(2));
    // Another frame from the filmstrip: the view stays, as it looks.
    h.get_by_label("r-01.tiff").click();
    h.run_steps(2);
    assert_eq!((h.state().selected, h.state().view.open, h.state().view.look.scan), (Some(0), true, true));
    h.get_by_label("Light table").click();
    h.run_steps(2);
    assert!(!h.state().view.open);
    settle(&mut h);
    assert!(h.state().frames.iter().all(|f| f.shown >= now[2]), "the others rendered");
}

/// Before and after: the frame as it was before the first change since
/// it was shown, kept through the next changes; Set as before takes the
/// frame as it is; another frame starts again.
#[test]
fn before_and_after() {
    let d = synthetic_roll("before", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().view.open = true;
    settle(&mut h);
    assert!(h.state().view.before.is_none());
    h.get_by_label("Compare").click();
    h.run_steps(2);
    assert!(h.state().view.compare);
    let first = h.state().view.detail.as_ref().map(|d| d.generation).expect("rendered");
    let change = |h: &mut Harness<'_, App>, v: f64| {
        h.state_mut().set(None, "contrast", Some(toml::Value::Float(v)));
        h.state_mut().changed(Some(1));
        settle(h);
    };
    change(&mut h, 0.3);
    let gens = |h: &Harness<'_, App>| (h.state().view.before.as_ref().map(|b| (b.index, b.generation)), h.state().view.detail.as_ref().map(|d| d.generation));
    let (before, now) = gens(&h);
    assert_eq!(before, Some((1, first)));
    assert!(now > Some(first));
    change(&mut h, 0.5);
    assert_eq!(gens(&h).0, Some((1, first)), "kept through the next change");
    // Mirrored and turned after the before was kept: the before is drawn
    // turned as the frame is now, not as it was rendered.
    h.state_mut().set(Some(2), "mirror", Some(toml::Value::Boolean(true)));
    h.state_mut().set(Some(2), "rotate", Some(toml::Value::String("90".into())));
    h.state_mut().changed(Some(1));
    settle(&mut h);
    let (b, now) = (h.state().view.before.clone().unwrap(), h.state().view.detail.clone().unwrap());
    assert_eq!(b.generation, first, "still the one kept");
    assert_eq!(now.orient, crate::work::Orient::new(true, 90));
    assert!(!b.orient.mirror);
    // A quarter turn between them: the before's sides swap, as the frame's did.
    let t = b.orient.towards(now.orient);
    assert_eq!(t[0][0], 0);
    assert_eq!((now.width as f32 / now.per_full).round(), (b.height as f32 / b.per_full).round());
    h.get_by_label("Set as before").click();
    h.run_steps(2);
    let (before, now) = gens(&h);
    assert_eq!(before.map(|b| b.1), now);
    h.get_by_label("›").click();
    h.run_steps(2);
    assert!(h.state().view.before.is_none() && h.state().view.compare);
    h.get_by_label("Light table").click();
    h.run_steps(2);
}

/// The frame view renders what the zoom shows: reduced while the whole
/// frame fits, at full size close up.
#[test]
fn the_render_follows_the_zoom() {
    use views::screen_edge;
    assert_eq!(screen_edge(0.2, 5000), Some(1024));
    assert_eq!(screen_edge(0.5, 5000), Some(2560));
    assert_eq!(screen_edge(0.7, 5000), Some(3584));
    assert_eq!(screen_edge(0.8, 5000), None);
    assert_eq!(screen_edge(0.01, 5000), Some(1024));
    assert_eq!(screen_edge(0.1, 300), None);
}

#[test]
fn a_picture_drawn_by_hand() {
    let d = synthetic_roll("picture", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().view.open = true;
    settle(&mut h);
    h.get_by_label("Negative").click();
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
    // The frame's settings (the frame view shows "Frame 1" too).
    h.state_mut().panel.target = Target::Frame;
    h.run_steps(2);
    // On the panel, and on the crop bar of the Negative view.
    assert_eq!(h.get_all_by_label("Reset crop").count(), 2);
    h.get_all_by_label("Reset crop").next().unwrap().click();
    h.run_steps(2);
    assert!(h.state().settings.frames.get(&1).is_none_or(|t| !t.contains_key("picture")));
    settle(&mut h);
}

/// The white point's auto unticked keeps the analysis' values; Pick opens
/// the frame view, Escape puts the pipette down; a pick sets a frame's
/// black point; a drag on the curve's editor sets the roll's curve.
#[test]
fn points_by_hand_picked_and_a_curve_drawn() {
    let d = synthetic_roll("points", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1500.0));
    settle(&mut h);
    let roll = |h: &Harness<'_, App>, k: &str| h.state().settings.roll.get(k).cloned();
    let values = |v: toml::Value| -> Vec<f32> { v.as_str().unwrap().split(',').map(|x| x.parse().unwrap()).collect() };
    // Exposure, black point, white point: the white's auto is the third.
    let auto = || By::new().role(Role::CheckBox).label("auto").include_labels();
    h.get_all(auto()).nth(2).unwrap().click();
    h.run_steps(2);
    let ends = h.state().work.analysis.as_ref().unwrap().analysis.ends.clone();
    let white = values(roll(&h, "white-point").expect("set"));
    assert!(white.len() == 3 && white.iter().zip(&ends).all(|(v, e)| (v - e.1).abs() < 0.001), "{white:?} {ends:?}");
    settle(&mut h);
    // Pick (the black point's): the frame view, waiting for a click.
    h.get_all_by_label("Pick").next().unwrap().click();
    h.run_steps(2);
    assert!(h.state().view.open && h.state().view.picking == Some(super::views::Pick { end: 0, frame: None }));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().view.open && h.state().view.picking.is_none());
    settle(&mut h);
    // Picked on frame 2, for it: the densities where it was clicked, the
    // scene brighter (thinner) to the left.
    let n = h.state().frames[1].number;
    let pick = super::views::Pick { end: 0, frame: Some(n) };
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
    // A point added in the curve's middle, dragged up.
    let r = h.get(By::new().label("Curve")).rect();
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
    h.state_mut().panel.target = Target::Frame;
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
    // The roll's white point by its slider: auto unticked, the channels
    // moved alike.
    h.state_mut().panel.target = Target::Roll;
    h.run_steps(2);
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

/// A drag of the main button from `from` to `to`, in steps.
fn drag(h: &mut Harness<'_, App>, from: egui::Pos2, to: egui::Pos2) {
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
}

/// The picture frame `n` has, set by hand.
fn picture_of(h: &Harness<'_, App>, n: u32) -> plenka_roll::settings::AreaMm {
    h.state().resolved.as_ref().unwrap().frames.get(&n).and_then(|a| a.picture).expect("set by hand")
}

/// Choose `item` in the crop bar's ratio list.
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
fn cropped_to_a_ratio_on_the_negative_and_the_positive() {
    let d = synthetic_roll("ratio", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().view.open = true;
    settle(&mut h);
    // The Negative view: square, the roll's.
    h.get_by_label("Negative").click();
    h.run_steps(2);
    choose_ratio(&mut h, "1:1");
    assert_eq!(h.state().settings.roll.get("ratio").and_then(|v| v.as_str()), Some("1:1"));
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
    // The positive, cropped (K): the whole frame rendered, the outline
    // over it; a corner dragged out, still square.
    h.get_by_label("Positive").click();
    h.run_steps(2);
    h.key_press(egui::Key::K);
    settle(&mut h);
    h.run_steps(2);
    assert!(h.state().view.cropping);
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
    assert_eq!(h.state().settings.roll.get("ratio").and_then(|v| v.as_str()), Some("7:5"));
    // Escape: cropping done, the frame view still open.
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().view.cropping && h.state().view.open);
    settle(&mut h);
}

/// Frame `n`'s own angle.
fn angle_of(h: &Harness<'_, App>, n: u32) -> Option<f64> {
    h.state().settings.frames.get(&n).and_then(|t| t.get("angle")).and_then(|v| v.as_float())
}

/// The picture turned in the crop tool: by a drag outside its outline,
/// along a level line drawn, by the crop bar's slider; the outline shrinks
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
    h.get_by_label("Negative").click();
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
    h.get_by_label("Level").click();
    h.run_steps(1);
    assert!(h.state().view.crop.level);
    let a0 = egui::pos2(q.left() + 20.0, c.y);
    drag(&mut h, a0, a0 + egui::vec2(200.0, 200.0 * 3f32.to_radians().tan()));
    let a = angle_of(&h, 1).unwrap();
    assert!((a - 2.0).abs() < 0.05 && !h.state().view.crop.level, "{a}");
    // The slider of the crop bar.
    // The crop bar's, under the panel's.
    let n = h.get_all(By::new().role(Role::Slider).label("Angle")).count();
    h.get_all(By::new().role(Role::Slider).label("Angle")).nth(n - 1).unwrap().set_value_accesskit(-1.5);
    h.run_steps(2);
    assert_eq!(angle_of(&h, 1), Some(-1.5));
    settle(&mut h);
    // The guide (O), the background (J).
    let guide = h.state().view.crop.overlay;
    h.key_press(egui::Key::O);
    h.run_steps(1);
    assert_eq!(h.state().view.crop.overlay, guide.next());
    let back = h.state().backdrop;
    h.key_press(egui::Key::J);
    h.run_steps(1);
    assert_eq!(h.state().backdrop, back.next());
    // Reset crop: not turned any more.
    h.state_mut().panel.target = Target::Frame;
    h.run_steps(2);
    h.get_all_by_label("Reset crop").next().unwrap().click();
    h.run_steps(2);
    assert_eq!(angle_of(&h, 1), None);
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
    h.get_by_label("Negative").click();
    h.run_steps(2);
    // Frame 2's own ratio: free.
    h.get_by_label("For this frame").click();
    h.run_steps(2);
    assert_eq!(h.state().settings.frames.get(&2).and_then(|t| t.get("ratio")).and_then(|v| v.as_str()), Some("3:2"));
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
    h.get_by_label("For the roll").click();
    h.run_steps(2);
    assert!(h.state().settings.frames.get(&2).is_none_or(|t| !t.contains_key("ratio")));
    settle(&mut h);
}

#[test]
fn without_a_roll_a_new_one_is_scanned() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| App::new(cc, None));
    assert_eq!((h.state().screen, h.state().dir.is_none()), (Screen::Scan, true));
    // Nowhere to scan to until a roll's folder is opened: Preview waits,
    // its key says why.
    h.run_steps(2);
    assert!(h.get_by_label("Preview").accesskit_node().is_disabled());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::P);
    h.run_steps(2);
    assert!(!h.state().scan.busy());
    assert_eq!(h.get_all_by_label("No roll open: choose or create its folder in the top bar's Open a roll… menu").count(), 2);
}

#[test]
fn recent_rolls() {
    let mut recent = Vec::new();
    for n in 0..12 {
        remember(&mut recent, Path::new(&format!("/nowhere/{n}")));
    }
    remember(&mut recent, Path::new("/nowhere/5"));
    let names: Vec<_> = recent.iter().map(|d| d.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["5", "11", "10", "9", "8", "7", "6", "4", "3", "2"]);
    // Without Windows' verbatim prefix before a drive; a network path keeps it.
    let drive = if cfg!(windows) { r"C:\rolls\a" } else { r"\\?\C:\rolls\a" };
    assert_eq!(plain(PathBuf::from(r"\\?\C:\rolls\a")), PathBuf::from(drive));
    assert_eq!(plain(PathBuf::from(r"\\?\UNC\host\rolls")), PathBuf::from(r"\\?\UNC\host\rolls"));
    assert_eq!(plain(PathBuf::from("/var/rolls")), PathBuf::from("/var/rolls"));
}

#[test]
fn the_roll_s_information() {
    let d = synthetic_roll("info", 3);
    std::fs::write(d.join("roll.toml"), "# kept\nfilm = \"Portra 400\"   # box speed\n").unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.get_by_label("Information").click();
    h.run_steps(2);
    assert_eq!(h.state().tab, Tab::Information);
    // The field's last of that name: the frame's under the roll's.
    let type_in = |h: &mut Harness<'_, App>, field: &str, text: &str| {
        h.get_all_by_label(field).last().unwrap().scroll_to_me();
        h.run_steps(4);
        h.get_all_by_label(field).last().unwrap().click();
        h.run_steps(2);
        h.get_all_by_label(field).last().unwrap().type_text(text);
        h.run_steps(2);
    };
    type_in(&mut h, "Camera", "Pentax 645 ");
    // What was typed stays as typed while typing; it is stored trimmed.
    assert_eq!(h.state().info.typing.as_ref().map(|t| t.2.as_str()), Some("Pentax 645 "));
    type_in(&mut h, "Lenses", "75 mm, 45 mm");
    h.state_mut().select(1);
    h.run_steps(2);
    type_in(&mut h, "Note", "The river");
    h.state_mut().save();
    let text = std::fs::read_to_string(d.join("roll.toml")).unwrap();
    assert!(text.starts_with("# kept\nfilm = \"Portra 400\"   # box speed\ncamera = \"Pentax 645\"\nlenses = [\"75 mm\", \"45 mm\"]\n"), "{text}");
    assert!(text.contains("[frames.2]\nnote = \"The river\""), "{text}");
}

/// Step until `done`, or fail saying `what` did not come.
fn wait(h: &mut Harness<'_, App>, what: &str, done: impl Fn(&App) -> bool) {
    if stepped_until(h, |h| done(h.state())) {
        return;
    }
    panic!("{what}: {:?} {:?}", h.state().scan.status, h.state().log);
}

#[test]
fn a_roll_scanned_from_the_interface() {
    use plenka_roll::files::roll_prefix;
    let tmp = plenka_roll::testutil::tmp_dir("gui-scan");
    // A new roll: its folder opened before it exists, created by the scan.
    let d = tmp.join("roll");
    let mut h = harness(d.clone(), false);
    h.get_by_label("Scan").click();
    h.run_steps(2);
    assert_eq!(h.state().screen, Screen::Scan);
    h.get_by_label_contains("The folder is created.");
    {
        let s = &mut h.state_mut().scan;
        (s.resolution, s.ice) = (100, false);
        s.preview_resolution = 200;
    }
    h.run_steps(2);
    // The second frame's top moved down 1 mm by hand.
    let prefix = roll_prefix(&format!("{}/", d.display())).unwrap();
    let areas = scripted_holder(&mut h, &prefix, 1.0);

    h.get_by_label("Preview").click();
    wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
    assert_eq!(h.state().scan.areas.len(), 2, "{:?}", h.state().scan.status);
    h.state_mut().scan.areas[1].1 += 1.0;
    h.run_steps(2);
    h.get_by_label("Scan 2 frames").click();
    // The roll opens on the light table at the first frame; the second
    // joins it as it is scanned.
    wait(&mut h, "the scan", |a| a.screen == Screen::Roll && a.frames.len() == 2 && !a.scan.busy());
    // The generic names in a new roll.
    assert!(d.join("01.tiff").exists() && d.join("preview-frames.tiff").exists());
    let meta = plenka_roll::tiff::read_meta(&d.join("02.tiff")).unwrap();
    assert!((meta.position_mm.unwrap().1 - areas[1].1).abs() < 1e-6);
    let settings = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
    assert!(settings.roll.get("black").and_then(|v| v.as_str()).is_some_and(|b| b.starts_with("0.0010")), "{:?}", settings.roll);
    settle(&mut h);
    assert!(h.state().frames.iter().all(|f| f.measured.is_some() && f.texture.is_some()));
}

/// A scripted scanner for the scan's settings: the holder's preview with
/// two frames, then those frames, the second one's top moved down `nudge`
/// mm (as by hand, before the scan). Gives the areas scanned.
fn scripted_holder(h: &mut Harness<'_, App>, prefix: &str, nudge: f64) -> Vec<plenka_roll::settings::AreaMm> {
    use plenka_drivers::transport::mock::{scan_image_script, v850_identity, MockTransport};
    use plenka_roll::scanning::{frame_request, frames_in, preview_request};
    use std::sync::Mutex;
    let a = h.state().scan.args(prefix).unwrap();
    let req = preview_request(&a);
    let p = req.to_parameters(&v850_identity()).unwrap();
    let mut areas: Vec<_> = {
        let det = frames_in(&crate::testroll::holder_image(0, 0, p.width / 2, p.height / 2), &a.detect);
        det.frames.iter().map(|f| f.to_mm(100.0)).collect()
    };
    assert_eq!(areas.len(), 2);
    areas[1].1 += nudge;
    let mut frames = Vec::new();
    for &area in &areas {
        let req = frame_request(&a, area);
        let fp = req.to_parameters(&v850_identity()).unwrap();
        frames.extend(scan_image_script(&req, &crate::testroll::holder_image(fp.x_offset, fp.y_offset, fp.width, fp.height).data, 1 << 16));
    }
    let scripts = Mutex::new(vec![frames, scan_image_script(&req, &crate::testroll::holder_preview(2, p.width, p.height).data, 1 << 16)]);
    h.state_mut().scan.opener = Arc::new(move |_, _| {
        let script = scripts.lock().unwrap().pop().expect("opened twice only");
        Ok((Box::new(plenka_drivers::esci::Esci::new(MockTransport::new(script))), Some("Perfection V850".into())))
    });
    areas
}

/// The report for support, from the "?" menu: written with the interface's
/// lines and the Scan screen's error, or its failure told.
#[test]
fn the_report_for_support() {
    let d = synthetic_roll("support", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.get_by_label("?").click();
    h.run_steps(2);
    h.get_by_label("Report for support…");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    let ask: crate::work::Asker = |said, _| format!("{} lines\n{}", said.len(), said.join("\n"));
    h.state_mut().scan.status = Some(Err("the scanner refuses the FS commands".into()));
    let (file, ctx) = (d.join("report.txt"), h.ctx.clone());
    h.state_mut().write_support(&ctx, file.clone(), ask);
    assert!(h.state().supporting);
    wait(&mut h, "the report", |a| !a.supporting);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("1 frames") && text.contains("Scan screen: the scanner refuses the FS commands"), "{text}");
    assert!(h.state().toast.as_ref().unwrap().0.starts_with("Report written: "));
    h.state_mut().write_support(&ctx, d.join("none/report.txt"), ask);
    wait(&mut h, "the failure", |a| !a.supporting);
    assert!(h.state().errors.last().unwrap().contains("report.txt: "));
}

/// The next batch from the roll's screen: Ctrl+P previews the holder into
/// the roll open and shows the Scan screen, Ctrl+Enter scans the frames,
/// which join the roll.
#[test]
fn the_next_batch_from_the_keys() {
    let d = synthetic_roll("next-batch", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let before = h.state().frames.len();
    {
        let s = &mut h.state_mut().scan;
        (s.resolution, s.ice, s.preview_resolution) = (100, false, 200);
    }
    let prefix = plenka_roll::files::roll_prefix(&format!("{}/", d.display())).unwrap();
    scripted_holder(&mut h, &prefix, 0.0);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::P);
    h.run_steps(2);
    assert_eq!((h.state().screen, h.state().scan.folder()), (Screen::Scan, Some(d.as_path())));
    wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
    assert!(h.state().scan.ready(), "{:?}", h.state().scan.status);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Enter);
    wait(&mut h, "the scan", |a| a.screen == Screen::Roll && a.frames.len() == before + 2 && !a.scan.busy());
}

/// Frames scanned into the roll open join it one by one; a new batch's
/// black level goes into its settings without reopening it.
#[test]
fn frames_join_the_roll_as_they_are_scanned() {
    let d = synthetic_roll("join", 3);
    // Frame 3 is "scanned" later.
    let later = d.join("r-03.tiff");
    let kept = d.join("later.bin");
    std::fs::rename(&later, &kept).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    assert_eq!(h.state().frames.len(), 2);
    let before = h.state().work.measure_round;
    std::fs::rename(&kept, &later).unwrap();
    let ctx = h.ctx.clone();
    let scanned = |first, black| Scanned { path: later.clone(), first, dir: d.clone(), black, frame_size: None, slide: first };
    h.state_mut().scanned(&ctx, scanned(false, None));
    assert_eq!(h.state().frames.len(), 3);
    settle(&mut h);
    // Measured alone: the others were not measured again.
    assert_eq!(h.state().work.measure_round, before);
    assert!(h.state().frames.iter().all(|f| f.measured.is_some() && f.texture.is_some()));
    // The same frame again (a batch's first, with the holder's black): the
    // black level set, the roll not reopened, every frame measured again.
    let shown = h.state().frames[0].shown;
    h.state_mut().scanned(&ctx, scanned(true, Some([0.001; 3])));
    assert_eq!((h.state().frames.len(), h.state().frames[0].shown), (3, shown));
    assert_eq!(h.state().settings.roll.get("black").and_then(|v| v.as_str()), Some("0.00100,0.00100,0.00100"));
    let file = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
    assert!(file.roll.contains_key("black"));
    // Slides are not inverted.
    assert_eq!(file.roll.get("film").and_then(|v| v.as_str()), Some("slide"));
    assert_eq!(h.state().resolved.as_ref().unwrap().roll.film, plenka_roll::settings::RollFilm::Slide);
    settle(&mut h);
    assert!(h.state().work.measure_round > before);
    // A batch's first frame into another roll: what the scan adds goes to
    // its file, then it opens.
    let other = synthetic_roll("join-other", 1);
    let first = Scanned { path: other.join("r-01.tiff"), first: true, dir: other.clone(), black: Some([0.002; 3]), frame_size: Some("135".into()), slide: false };
    h.state_mut().scanned(&ctx, first);
    let file = SettingsFile::load(&other.join(FILE_NAME)).unwrap();
    assert_eq!(file.roll.get("black").and_then(|v| v.as_str()), Some("0.00200,0.00200,0.00200"));
    assert_eq!(file.roll.get(plenka_roll::settings_file::FRAME_SIZE).and_then(|v| v.as_str()), Some("135"));
    assert_eq!(h.state().dir.as_deref(), Some(other.as_path()));
    assert!(h.state().log.iter().any(|l| l.ends_with("the holder's black level, the frame format")), "{:?}", h.state().log);
    settle(&mut h);
}

/// Each field of the recipes' window edits the recipe shown; a recipe
/// renamed is followed by the default ones and the roll's export; two of
/// one name, or a file that cannot be written, are told.
#[test]
fn the_recipe_fields_edit_the_recipe() {
    let d = synthetic_roll("recipe-fields", 1);
    let conf = plenka_roll::testutil::tmp_dir("gui-recipe-fields");
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1500.0));
    h.state_mut().recipes_window.path = Some(conf.join("recipes.toml"));
    settle(&mut h);
    h.state_mut().set(None, "export", Some(toml::Value::Array(vec!["tiff".into()])));
    h.state_mut().resolve();
    h.state_mut().recipes_window.open = true;
    h.run_steps(6);
    let recipe = |h: &Harness<'_, App>, name: &str| h.state().recipes.get(name).cloned().unwrap();
    let pick = |h: &mut Harness<'_, App>, combo: &str, item: &str| {
        h.get(By::new().role(Role::ComboBox).label(combo)).click();
        h.run_steps(2);
        h.get_by_label(item).click();
        h.run_steps(2);
    };
    // The TIFF one, renamed: the default and the roll follow.
    let name = || By::new().role(Role::TextInput).label("Recipe");
    h.get(name()).focus();
    h.get(name()).type_text("-print");
    h.run_steps(2);
    assert_eq!(h.state().recipes.default, ["tiff-print"]);
    assert_eq!(h.state().resolved.as_ref().unwrap().roll.export, ["tiff-print"]);
    // Its only default can not be unticked.
    assert!(h.get(By::new().role(Role::CheckBox).label("Exported by default").include_labels()).accesskit_node().is_disabled());
    pick(&mut h, "Bits", "8");
    pick(&mut h, "Color space", "Adobe RGB");
    h.get(By::new().role(Role::CheckBox).label("lossless").include_labels()).click();
    h.run_steps(2);
    let names = || By::new().role(Role::TextInput).label("File names");
    h.get(names()).focus();
    h.get(names()).type_text("{number}-{frame}-print");
    h.run_steps(2);
    let print = recipe(&h, "tiff-print");
    assert_eq!((print.bits, print.color_space, print.compression), (8, plenka_roll::settings::ColorSpaceArg::AdobeRgb, plenka_roll::settings::Compression::None));
    assert_eq!(print.file_name.as_deref(), Some("{number}-{frame}-print"));
    assert_eq!(plenka_roll::recipes::Recipes::load(&conf.join("recipes.toml")).unwrap(), h.state().recipes);
    // The JPEG one: exported by default too, then made a DNG (no size).
    h.get(By::new().role(Role::Button).label("jpeg")).click();
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("Reduce to").include_labels()).click();
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("Exported by default").include_labels()).click();
    h.run_steps(2);
    assert_eq!(h.state().recipes.default, ["tiff-print", "jpeg"]);
    assert_eq!(recipe(&h, "jpeg").size, Some(1920));
    pick(&mut h, "Format", "DNG");
    assert_eq!((recipe(&h, "jpeg").format, recipe(&h, "jpeg").size), (plenka_roll::settings::OutFormat::Dng, None));
    h.get(By::new().role(Role::CheckBox).label("Exported by default").include_labels()).click();
    h.run_steps(2);
    assert_eq!(h.state().recipes.default, ["tiff-print"]);
    // Two of one name: told, not saved.
    let saved = h.state().recipes.clone();
    let mut twice = saved.clone();
    twice.list[1].name = "tiff-print".into();
    h.state_mut().recipes_changed(twice);
    h.run_steps(2);
    h.get_by_label_contains("two recipes are named tiff-print");
    assert_eq!(plenka_roll::recipes::Recipes::load(&conf.join("recipes.toml")).unwrap(), saved);
    // A file that cannot be written: told.
    std::fs::remove_file(conf.join("recipes.toml")).unwrap();
    std::fs::create_dir(conf.join("recipes.toml")).unwrap();
    h.state_mut().recipes_changed(saved);
    h.run_steps(2);
    assert!(h.state().recipes_window.error.as_deref().is_some_and(|e| e.contains("recipes.toml")), "{:?}", h.state().recipes_window.error);
}

/// The signatures' window: each field edits the signature shown, saved as
/// it goes; what does not do is told and not saved.
#[test]
fn the_signature_fields_edit_the_signature() {
    use plenka_roll::signatures::{Ink, Signatures};
    let d = synthetic_roll("signature-fields", 1);
    let conf = plenka_roll::testutil::tmp_dir("gui-signature-fields");
    let file = conf.join("signatures.toml");
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    h.state_mut().signing.path = Some(file.clone());
    settle(&mut h);
    let mut recipes = h.state().recipes.clone();
    recipes.list[0].signature = Some("signature".into());
    h.state_mut().recipes_changed(recipes);
    h.state_mut().signing.open = true;
    h.run_steps(4);
    let click = |h: &mut Harness<'_, App>, role: Role, label: &str| {
        h.get(By::new().role(role).label(label)).click();
        h.run_steps(3);
    };
    let tick = |h: &mut Harness<'_, App>, label: &str| {
        h.get(By::new().role(Role::CheckBox).label(label).include_labels()).click();
        h.run_steps(3);
    };
    let slide = |h: &mut Harness<'_, App>, label: &str, v: f64| {
        // The window's, after the light table's Size.
        h.get_all(By::new().role(Role::Slider).label(label)).last().unwrap().set_value_accesskit(v);
        h.run_steps(3);
    };
    let s = |h: &Harness<'_, App>| h.state().signatures.list[0].clone();
    click(&mut h, Role::Button, "Add");
    // Renamed once its field is left: the recipe follows.
    let name = || By::new().role(Role::TextInput).label("Name");
    h.get(name()).focus();
    h.get(name()).type_text("-web");
    h.run_steps(3);
    assert_eq!(s(&h).name, "signature");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(s(&h).name, "signature-web");
    assert_eq!(h.state().recipes.list[0].signature.as_deref(), Some("signature-web"));
    // A field put at the end of the text.
    click(&mut h, Role::Button, "Insert a field");
    h.get_by_label_contains("{frame}").click();
    h.run_steps(3);
    assert_eq!(s(&h).text, "© {author}{frame}");
    // The user's font, then plenka's again.
    let mut all = h.state().signatures.clone();
    all.list[0].font = Some(conf.join("mine.ttf"));
    h.state_mut().signatures_changed(all);
    h.run_steps(3);
    h.get_by_label("mine.ttf");
    click(&mut h, Role::Button, "Inter");
    assert_eq!(s(&h).font, None);
    // The numbers; in the middle, no margin to set.
    for (label, v) in [("Size", 12.0), ("Side margin", 4.0), ("Top margin", 6.0), ("Angle", 15.0), ("Opacity", 40.0)] {
        slide(&mut h, label, v);
    }
    let now = s(&h);
    assert_eq!((now.size, now.margin, now.angle, now.opacity), (12.0, (4.0, 6.0), 15.0, 40.0));
    let margin = |h: &Harness<'_, App>, label: &str| !h.get(By::new().role(Role::Slider).label(label)).accesskit_node().is_disabled();
    assert_eq!((margin(&h, "Side margin"), margin(&h, "Top margin")), (true, true));
    click(&mut h, Role::RadioButton, "Bottom");
    assert_eq!((margin(&h, "Side margin"), margin(&h, "Top margin")), (false, true));
    // Turned already: repeated, it keeps its angle.
    tick(&mut h, "Repeat over the picture");
    slide(&mut h, "Spacing", 30.0);
    let now = s(&h);
    assert_eq!((now.anchor, now.tile, now.angle, now.gap), ((0, 1), true, 15.0, 30.0));
    let shadow = now.shadow;
    tick(&mut h, "Shadow");
    assert_eq!(s(&h).shadow, !shadow);
    click(&mut h, Role::ComboBox, "Color");
    h.get_by_label("chosen").click();
    h.run_steps(3);
    assert_eq!(s(&h).color, Ink::Rgb([255; 3]));
    assert_eq!(Signatures::load(&file).unwrap().list, h.state().signatures.list);
    // A picture instead, in its own colors, and none chosen yet: told, not
    // saved. The text comes back with its automatic color.
    let saved = std::fs::read_to_string(&file).unwrap();
    click(&mut h, Role::Button, "Picture");
    let now = s(&h);
    assert_eq!((now.image, now.color, now.size), (Some(PathBuf::new()), Ink::Own, 10.0));
    h.get_by_label("Choose a PNG…");
    assert!(h.state().signing.error.is_some());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), saved);
    click(&mut h, Role::Button, "Text");
    let now = s(&h);
    assert_eq!((now.image, now.color, now.text.as_str()), (None, Ink::Auto, "© {author}{frame}"));
    assert_eq!(h.state().signing.error, None);
    // Two of one name.
    let saved = std::fs::read_to_string(&file).unwrap();
    let mut twice = h.state().signatures.clone();
    twice.list.push(twice.list[0].clone());
    h.state_mut().signatures_changed(twice);
    h.run_steps(2);
    h.get_by_label_contains("two signatures are named signature-web");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), saved);
    // A file that cannot be written: told.
    h.state_mut().signing.path = Some(conf.to_path_buf());
    let mut one = h.state().signatures.clone();
    one.list.pop();
    h.state_mut().signatures_changed(one);
    assert!(h.state().signing.error.is_some());
    // Removed: the recipe signs no more.
    h.state_mut().signing.path = Some(file.clone());
    h.run_steps(3);
    click(&mut h, Role::Button, "Remove");
    assert_eq!(h.state().recipes.list[0].signature, None);
    assert!(Signatures::load(&file).unwrap().list.is_empty());
}

/// A signature renamed through the name of another, letter by letter: the
/// recipes of the other stay its own (they went with the one renamed), as
/// the frame's; its own follow. A name taken is refused, and said; a name
/// typed is kept when another signature is chosen or the window closed.
#[test]
fn a_signature_renamed_leaves_the_others_recipes() {
    use plenka_roll::signatures::Signature;
    let d = synthetic_roll("signature-renamed", 1);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    settle(&mut h);
    let mut all = h.state().signatures.clone();
    all.list = vec![Signature::new("ab"), Signature::new("a")];
    h.state_mut().signatures_changed(all);
    let mut recipes = h.state().recipes.clone();
    (recipes.list[0].signature, recipes.list[1].signature) = (Some("ab".into()), Some("a".into()));
    h.state_mut().recipes_changed(recipes);
    h.state_mut().set(Some(1), "signature", Some(toml::Value::String("ab".into())));
    h.state_mut().resolve();
    (h.state_mut().signing.open, h.state_mut().signing.shown) = (true, 1);
    h.run_steps(4);
    let name = || By::new().role(Role::TextInput).label("Name");
    let type_in = |h: &mut Harness<'_, App>, text: &str| {
        h.get(name()).focus();
        h.get(name()).type_text(text);
        h.run_steps(3);
    };
    let state = |h: &Harness<'_, App>| {
        let a = h.state();
        let of = |i: usize| a.recipes.list[i].signature.clone().unwrap();
        (a.signatures.names().join(" "), of(0), of(1), a.settings.frames[&1]["signature"].as_str().unwrap().to_string())
    };
    let is = |names: &str, first: &str, second: &str| (names.to_string(), first.to_string(), second.to_string(), "ab".to_string());
    // "ab" on the way: refused if left there.
    type_in(&mut h, "b");
    assert_eq!(state(&h), is("ab a", "ab", "a"));
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(state(&h), is("ab a", "ab", "a"));
    h.get_by_label_contains("a signature is already named ab");
    // Gone through.
    type_in(&mut h, "b");
    type_in(&mut h, "c");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(state(&h), is("ab abc", "ab", "abc"));
    assert_eq!(h.state().signing.error, None);
    // Another signature chosen while typing.
    type_in(&mut h, "d");
    h.get(By::new().role(Role::Button).label("ab")).click();
    h.run_steps(3);
    assert_eq!((state(&h), h.state().signing.shown), (is("ab abcd", "ab", "abcd"), 0));
    // The window closed while typing.
    h.state_mut().signing.shown = 1;
    h.run_steps(2);
    type_in(&mut h, "e");
    h.get(By::new().role(Role::Button).label("Close window")).click();
    h.run_steps(3);
    assert!(!h.state().signing.open);
    assert_eq!(state(&h), is("ab abcde", "ab", "abcde"));
}

/// The signature given in the recipes' window, and the recipe whose
/// signature the frame view shows when several sign.
#[test]
fn the_signature_of_each_recipe() {
    use plenka_roll::signatures::Signature;
    let d = synthetic_roll("recipes-sign", 1);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    settle(&mut h);
    let mut all = h.state().signatures.clone();
    all.list = ["one", "two"].map(|n| Signature { text: n.into(), ..Signature::new(n) }).to_vec();
    h.state_mut().signatures_changed(all);
    h.state_mut().set(None, "export", Some(toml::Value::Array(vec!["tiff".into(), "jpeg".into()])));
    h.state_mut().resolve();
    h.state_mut().recipes_window.open = true;
    h.run_steps(6);
    let pick = |h: &mut Harness<'_, App>, combo: &str, item: &str| {
        h.get(By::new().role(Role::ComboBox).label(combo)).click();
        h.run_steps(3);
        h.get(By::new().role(Role::Button).label(item)).click();
        h.run_steps(3);
    };
    let signed = |h: &Harness<'_, App>, name: &str| h.state().recipes.get(name).unwrap().signature.clone();
    pick(&mut h, "Signature", "one");
    assert_eq!(signed(&h, "tiff").as_deref(), Some("one"));
    pick(&mut h, "Signature", "none");
    assert_eq!(signed(&h, "tiff"), None);
    let mut recipes = h.state().recipes.clone();
    for r in &mut recipes.list {
        r.signature = match r.name.as_str() {
            "tiff" => Some("one".into()),
            "jpeg" => Some("two".into()),
            _ => None,
        };
    }
    h.state_mut().recipes_changed(recipes);
    h.state_mut().recipes_window.open = false;
    h.state_mut().selected = Some(0);
    h.state_mut().open_view();
    settle(&mut h);
    let shown = |h: &Harness<'_, App>| h.state().signature_of(0).unwrap().map(|s| s.name);
    h.get(By::new().role(Role::Button).label("Signature")).click();
    h.run_steps(3);
    assert_eq!(shown(&h).as_deref(), Some("one"), "the first recipe's");
    pick(&mut h, "Signature", "jpeg");
    assert_eq!(shown(&h).as_deref(), Some("two"));
    assert!(h.state().shows_signature());
}

/// A signature made in its window, given to a recipe, seen in the frame
/// view, not on a frame that has none; the export signs as shown.
#[test]
fn a_signature_seen_then_exported() {
    let d = synthetic_roll("signed", 3);
    let conf = plenka_roll::testutil::tmp_dir("gui-signatures");
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    h.state_mut().signing.path = Some(conf.join("signatures.toml"));
    settle(&mut h);
    h.get_by_label("Export").click();
    h.run_steps(2);
    h.get_by_label("Signatures…").click();
    h.run_steps(6);
    h.get_by_label("Add").click();
    h.run_steps(4);
    // No author yet: nothing to write, and said.
    h.get_by_label_contains("Nothing to write");
    let name = || By::new().role(Role::TextInput).label("Name");
    assert!(h.query_all(name()).count() >= 1);
    let text = || By::new().role(Role::MultilineTextInput).label("Text");
    h.get(text()).focus();
    h.get(text()).type_text(" Proof");
    h.run_steps(4);
    // The line goes with its only field; without it, it stays.
    let mut all = h.state().signatures.clone();
    assert!(all.list[0].text.contains("Proof"));
    all.list[0].text = "Proof".into();
    h.state_mut().signatures_changed(all);
    h.run_steps(4);
    assert!(h.query_by_label_contains("Nothing to write").is_none());
    h.get(By::new().role(Role::RadioButton).label("Top left")).click();
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("Repeat over the picture").include_labels()).click();
    h.run_steps(4);
    let s = h.state().signatures.list[0].clone();
    assert_eq!((s.name.as_str(), s.anchor, s.tile, s.angle), ("signature", (-1, -1), true, -30.0));
    assert!(s.text.contains("Proof"));
    h.get(By::new().role(Role::CheckBox).label("Repeat over the picture").include_labels()).click();
    h.run_steps(4);
    // Duplicated, and the copy removed.
    h.get_by_label("Duplicate").click();
    h.run_steps(2);
    assert_eq!(h.state().signatures.names(), ["signature", "signature 2"]);
    h.get(By::new().role(Role::Button).label("Remove")).click();
    h.run_steps(2);
    assert_eq!(plenka_roll::signatures::Signatures::load(&conf.join("signatures.toml")).unwrap().list, h.state().signatures.list);
    // Named by a recipe; renamed, the recipe follows.
    h.state_mut().signing.open = false;
    let mut recipes = h.state().recipes.clone();
    recipes.list[0].signature = Some("signature".into());
    h.state_mut().recipes_changed(recipes);
    h.state_mut().set(Some(3), "signature", Some(toml::Value::String("signature".into())));
    h.state_mut().signature_renamed("signature", Some("proof"));
    let mut all = h.state().signatures.clone();
    (all.list[0].name, all.list[0].angle, all.list[0].size) = ("proof".into(), 0.0, 20.0);
    h.state_mut().signatures_changed(all);
    h.state_mut().resolve();
    assert_eq!(h.state().recipes.list[0].signature.as_deref(), Some("proof"));
    assert_eq!(h.state().settings.frames[&3]["signature"].as_str(), Some("proof"));
    // Frame 2 not signed.
    h.state_mut().selected = Some(1);
    h.run_steps(3);
    h.get(By::new().role(Role::ComboBox).label("Frame 2")).click();
    h.run_steps(3);
    h.get_by_label("not signed").click();
    h.run_steps(3);
    assert_eq!(h.state().settings.frames[&2]["signature"].as_str(), Some("none"));
    // The frame view: the button, the layer.
    h.state_mut().selected = Some(0);
    h.state_mut().open_view();
    settle(&mut h);
    h.get(By::new().role(Role::Button).label("Signature")).click();
    h.run_steps(3);
    assert!(h.state().signing.on && h.state().shows_signature());
    h.state_mut().select(1);
    settle(&mut h);
    assert!(h.state().signature_of(1).unwrap().is_none());
    // The export signs frames 1 and 3.
    let outputs = h.state().export_outputs().unwrap();
    assert_eq!(outputs.iter().map(|o| o[0].signature.is_some()).collect::<Vec<_>>(), [true, false, true]);
    // A picture that is not there: told, over the frame and by the export.
    let mut all = h.state().signatures.clone();
    all.list[0].image = Some(conf.join("gone.png"));
    h.state_mut().signatures_changed(all);
    h.state_mut().select(0);
    h.run_steps(3);
    assert!(!h.state().shows_signature());
    // Removed: the recipe no longer signs.
    h.state_mut().signature_renamed("proof", None);
    assert_eq!(h.state().recipes.list[0].signature, None);
    assert!(!h.state().settings.frames.contains_key(&3));
}

/// A recipe added in the recipes' window (saved in the user's file), the
/// roll exported by it and the default one, each into its folder, with the
/// contact sheet at the roll's root.
#[test]
fn export_by_recipes_with_a_contact_sheet() {
    let d = synthetic_roll("export", 3);
    let conf = plenka_roll::testutil::tmp_dir("gui-recipes");
    // Tall enough for the Recipes button under every setting.
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1500.0));
    h.state_mut().recipes_window.path = Some(conf.join("recipes.toml"));
    settle(&mut h);
    h.get_by_label("Export").click();
    h.run_steps(2);
    h.get_by_label("Recipes…").click();
    h.run_steps(2);
    // A window takes a few frames to be laid out.
    h.run_steps(4);
    h.get_by_label("Add").click();
    h.run_steps(2);
    let folder = || By::new().role(Role::TextInput).label("Folder");
    h.get(folder()).focus();
    h.get(folder()).type_text("-web");
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("Reduce to").include_labels()).click();
    h.run_steps(2);
    let added = h.state().recipes.get("recipe").cloned().unwrap();
    assert_eq!((added.folder.as_str(), added.format, added.size), ("recipe-web", plenka_roll::settings::OutFormat::Jpeg, Some(1920)));
    let saved = plenka_roll::recipes::Recipes::load(&conf.join("recipes.toml")).unwrap();
    assert_eq!(saved, h.state().recipes);
    // Duplicated under a free name, then removed.
    h.get_by_label("Duplicate").click();
    h.run_steps(2);
    let names = |h: &Harness<'_, App>| h.state().recipes.list.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&h).len(), saved.list.len() + 1);
    assert!(h.state().recipes.list.iter().any(|r| r.name != "recipe" && r.folder == r.name && r.size == Some(1920)), "{:?}", names(&h));
    h.get(By::new().role(Role::Button).label("Remove")).click();
    h.run_steps(2);
    assert_eq!(h.state().recipes, saved);
    // One that will not do: told, not saved.
    h.state_mut().recipes_changed(plenka_roll::recipes::Recipes { list: vec![plenka_roll::recipes::Recipe { folder: "../x".into(), ..added.clone() }], default: vec!["recipe".into()] });
    h.run_steps(2);
    h.get_by_label_contains("the folder is a name");
    assert_eq!(plenka_roll::recipes::Recipes::load(&conf.join("recipes.toml")).unwrap(), saved);
    h.state_mut().recipes_changed(saved);
    h.state_mut().recipes_window.open = false;
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("recipe").include_labels()).click();
    h.run_steps(2);
    h.get_by_label("Make a contact sheet").click();
    h.run_steps(2);
    // Named after the folder, without a number; then after the roll's
    // number in the information, by a name of the roll's.
    let name = d.file_name().unwrap().to_string_lossy().into_owned();
    h.get_by_label_contains(&sep(&format!("tiff/{name}-01.tiff…\nrecipe-web/{name}-01.jpg…")));
    h.state_mut().info.file.set(None, "number", "2026-06");
    h.state_mut().set(None, "name", Some(toml::Value::String("{number}_{frame}".into())));
    h.state_mut().resolve();
    h.run_steps(2);
    h.get_by_label_contains(&sep("recipe-web/2026-06_01.jpg…\n2026-06-contact.pdf"));
    // A name that will not do: told, no export.
    h.state_mut().set(None, "name", Some(toml::Value::String("{number}".into())));
    h.state_mut().resolve();
    h.run_steps(2);
    assert!(h.state().resolved.is_err() && h.get_by_label("Export positives").accesskit_node().is_disabled());
    h.state_mut().set(None, "name", Some(toml::Value::String("{number}_{frame}".into())));
    h.state_mut().resolve();
    h.run_steps(2);
    h.get_by_label("Export positives").click();
    wait(&mut h, "the export", |a| a.export.as_ref().is_some_and(|e| e.done.is_some()));
    assert_eq!(h.state().export.as_ref().unwrap().done, Some(Ok(())));
    assert!(d.join("tiff/2026-06_01.tiff").exists() && d.join("recipe-web/2026-06_03.jpg").exists() && d.join("2026-06-contact.pdf").exists());
    h.state_mut().save();
    let file = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
    assert_eq!(file.roll.get("export").map(|v| v.to_string()), Some("[\"tiff\", \"recipe\"]".into()));
    assert_eq!(file.roll.get("contact-sheet").and_then(|v| v.as_bool()), Some(true));
    // Exported again: asked first, as the folders hold the first export;
    // cancelled, nothing touched.
    std::fs::write(d.join("tiff/old.tiff"), b"x").unwrap();
    h.get_by_label("Export positives").click();
    h.run_steps(4);
    h.get_by_label_contains("These folders already hold files");
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert!(h.state().replace.is_none() && h.query_by_label_contains("These folders already hold files").is_none());
    assert!(d.join("tiff/old.tiff").exists());
    // Emptied, then written again.
    h.get_by_label("Export positives").click();
    h.run_steps(4);
    h.get_by_label("Empty and export").click();
    wait(&mut h, "the export", |a| a.export.as_ref().is_some_and(|e| e.done.is_some()));
    assert_eq!(h.state().export.as_ref().unwrap().done, Some(Ok(())));
    assert!(!d.join("tiff/old.tiff").exists() && d.join("tiff/2026-06_01.tiff").exists() && d.join("r-01.tiff").exists());
    assert!(h.state().log.iter().any(|l| l.starts_with("Emptied tiff: ")), "{:?}", h.state().log);
}

/// Pictures of the window, to look at and for the user guide: the roll in
/// `PLENKA_GUI_ROLL` (else a synthetic one; it is written to: give a copy),
/// each in English and French, to `target/plenka-gui-shots/{en,fr}/`.
/// `PLENKA_GUI_PREVIEW`, a 100 dpi preview of a holder of B&W 6x6 (a gray
/// `preview.tiff` of a V850), is what the Scan screen shows.
/// `cargo test --release -p plenka-gui shots -- --ignored`
#[test]
#[ignore]
fn shots() {
    use crate::i18n::{set, Lang};
    let synthetic = synthetic_roll("shots", 6);
    let real = std::env::var_os("PLENKA_GUI_ROLL").map(PathBuf::from);
    let dir = real.clone().unwrap_or_else(|| synthetic.to_path_buf());
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/plenka-gui-shots");
    for lang in ["en", "fr"] {
        std::fs::create_dir_all(out.join(lang)).unwrap();
    }
    let mut h = harness(dir, true);
    if real.is_some() {
        // Few frames, large: two in a row.
        h.state_mut().thumb = 505.0;
    }
    let shot = |h: &mut Harness<'_, App>, name: &str| {
        h.remove_cursor();
        for (lang, folder) in [(Lang::En, "en"), (Lang::Fr, "fr")] {
            set(lang);
            h.run_steps(3);
            let img = h.render().expect("rendered");
            img.save(out.join(folder).join(format!("{name}.png"))).unwrap();
        }
        // English again, by which the widgets are found.
        set(Lang::En);
        h.run_steps(2);
    };
    h.run_steps(3);
    shot(&mut h, "measuring");
    settle(&mut h);
    shot(&mut h, "light-table");
    // Several frames selected: the light table, their settings, the export.
    h.state_mut().select(1);
    h.state_mut().extend_to(3);
    h.state_mut().panel.target = Target::Frame;
    shot(&mut h, "selection");
    h.state_mut().tab = Tab::Export;
    h.state_mut().export_part = true;
    shot(&mut h, "selection-export");
    (h.state_mut().tab, h.state_mut().export_part, h.state_mut().panel.target) = (Tab::Settings, false, Target::Roll);
    h.state_mut().select(1);
    let as_opened = h.state().settings.roll.clone();
    h.state_mut().selected = Some(1);
    h.run_steps(2);
    h.get_by_label("Frame 2").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::CheckBox, "Exposure").click();
    h.run_steps(2);
    settle(&mut h);
    shot(&mut h, "frame-settings");
    // Further down: the color, the geometry.
    h.get(By::new().role(Role::Slider).label("G")).scroll_to_me();
    h.run_steps(6);
    shot(&mut h, "frame-color");
    h.get_by_role_and_label(Role::CheckBox, "Exposure").scroll_to_me();
    h.run_steps(6);
    h.state_mut().view.open = true;
    h.run_steps(2);
    shot(&mut h, "frame-preview");
    settle(&mut h);
    shot(&mut h, "frame");
    h.get_by_label("100%").click();
    h.run_steps(2);
    settle(&mut h);
    shot(&mut h, "frame-100");
    h.get_by_label("Fit").click();
    h.state_mut().set(None, "contrast", Some(toml::Value::Float(0.6)));
    h.state_mut().changed(None);
    h.get_by_label("Compare").click();
    settle(&mut h);
    shot(&mut h, "compare");
    h.state_mut().set(None, "contrast", as_opened.get("contrast").cloned());
    h.state_mut().changed(None);
    settle(&mut h);
    h.get_by_label("Ring").click();
    ring_rendered(&mut h);
    shot(&mut h, "ring");
    h.state_mut().view.ring.mode = ring::Mode::Tone;
    ring_rendered(&mut h);
    shot(&mut h, "ring-tone");
    h.state_mut().view.ring.mode = ring::Mode::Color;
    h.get_by_label("Ring").click();
    h.run_steps(2);
    // Cropped on the positive, square (6x6).
    h.get_by_label("Crop picture").click();
    h.state_mut().set(None, "ratio", Some(toml::Value::String("6x6".into())));
    h.state_mut().changed(None);
    settle(&mut h);
    shot(&mut h, "crop");
    h.state_mut().set(None, "ratio", None);
    h.state_mut().changed(None);
    // Turned, the golden spiral over it: the guide's roll ends with a
    // horizon that leans by 3.6 degrees.
    let (i, angle) = if real.is_some() { (h.state().frames.len() - 1, 3.6) } else { (1, 3.0) };
    h.state_mut().selected = Some(i);
    settle(&mut h);
    h.state_mut().set_angle(i, angle);
    h.state_mut().view.crop.overlay = crop::Overlay::Spiral;
    settle(&mut h);
    shot(&mut h, "crop-turned");
    h.state_mut().set_angle(i, 0.0);
    h.state_mut().view.crop.overlay = crop::Overlay::Thirds;
    h.state_mut().selected = Some(1);
    h.get_by_label("Crop picture").click();
    settle(&mut h);
    // A curve on the roll, and the pipette taken up for its black point.
    h.get_by_label("Whole roll").click();
    h.state_mut().set(None, "curve", Some(toml::Value::String("0.25:0.18,0.75:0.84".into())));
    h.state_mut().changed(None);
    h.state_mut().start_pick(0, None);
    settle(&mut h);
    shot(&mut h, "curve-pick");
    h.key_press(egui::Key::Escape);
    // The list of curves open: the classic ones, and one of the user's.
    h.state_mut().curves.set("Soft S", &plenka_filmscan::curve::Curve::parse("0.2:0.16,0.8:0.86").unwrap()).unwrap();
    h.get(By::new().role(Role::ComboBox).label("Preset")).click();
    h.run_steps(3);
    shot(&mut h, "curve-presets");
    h.get(By::new().role(Role::ComboBox).label("Preset")).click();
    h.run_steps(2);
    h.state_mut().set(None, "curve", None);
    h.state_mut().changed(None);
    settle(&mut h);
    h.get_by_label("Negative").click();
    h.run_steps(2);
    shot(&mut h, "negative");
    h.get_by_label("Positive").click();
    h.get_by_label("Information").click();
    h.run_steps(2);
    settle(&mut h);
    shot(&mut h, "information");
    h.key_press(egui::Key::F1);
    h.run_steps(6);
    shot(&mut h, "help");
    h.key_press(egui::Key::F1);
    h.run_steps(2);
    // The Export tab, a contact sheet asked.
    h.get_by_label("Export").click();
    h.state_mut().set(None, "contact-sheet", Some(toml::Value::Boolean(true)));
    h.state_mut().resolve();
    h.run_steps(3);
    shot(&mut h, "export");
    h.state_mut().set(None, "contact-sheet", None);
    h.state_mut().resolve();
    // The light theme, on the light table.
    h.get_by_label("Settings").click();
    h.state_mut().view.open = false;
    h.get_by_label("Light theme").click();
    h.run_steps(2);
    shot(&mut h, "light-theme");
    // On black and on white.
    h.state_mut().backdrop = views::Backdrop::Black;
    shot(&mut h, "light-theme-on-black");
    h.state_mut().backdrop = views::Backdrop::White;
    shot(&mut h, "light-theme-on-white");
    h.state_mut().backdrop = views::Backdrop::Gray;
    h.get_by_label("Dark theme").click();
    h.run_steps(2);
    // The export recipes' window (laid out over a few frames), as saved
    // in the user's configuration (nothing is changed here).
    h.state_mut().recipes_window.path = Some(PathBuf::from("~/.config/plenka/recipes.toml"));
    h.state_mut().recipes_window.open = true;
    h.run_steps(6);
    shot(&mut h, "recipes");
    h.state_mut().recipes_window.open = false;
    h.run_steps(2);
    // A signature: its window, then over the frame.
    let small = plenka_roll::signatures::Signature { text: "© Jeanne Martin\n{film}".into(), size: 5.0, ..plenka_roll::signatures::Signature::new("small") };
    let proof = plenka_roll::signatures::Signature { text: "Proof".into(), tile: true, angle: -30.0, ..plenka_roll::signatures::Signature::new("proof") };
    let signatures = plenka_roll::signatures::Signatures { list: vec![small, proof], dir: PathBuf::new() };
    h.state_mut().signing.path = Some(PathBuf::from("~/.config/plenka/signatures.toml"));
    h.state_mut().signatures = signatures;
    h.state_mut().signing.open = true;
    h.run_steps(6);
    shot(&mut h, "signatures");
    h.state_mut().signing.shown = 1;
    h.run_steps(3);
    shot(&mut h, "signatures-tile");
    h.state_mut().signing.open = false;
    h.state_mut().recipes.list[0].signature = Some("small".into());
    h.state_mut().signing.on = true;
    let was_open = h.state().view.open;
    h.state_mut().open_view();
    settle(&mut h);
    shot(&mut h, "signature-frame");
    h.state_mut().signing.on = false;
    h.state_mut().recipes.list[0].signature = None;
    if !was_open {
        h.state_mut().close_view();
    }
    settle(&mut h);
    // The Performance window, on what this run timed.
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::P);
    h.run_steps(6);
    shot(&mut h, "performance");
    h.state_mut().perf.open = false;
    // Asked before an export empties the folders of an earlier one.
    let roll_dir = h.state().dir.clone().unwrap();
    h.state_mut().replace = Some(vec![roll_dir.join("tiff"), roll_dir.join("jpeg-1920")]);
    h.run_steps(4);
    shot(&mut h, "replace");
    h.state_mut().replace = None;
    // An error: the banner until dismissed, the report's title.
    h.state_mut().fail("export: tiff/2026-06-01.tiff: No space left on device (os error 28)".into());
    h.state_mut().fail("frame 3: r-03.tiff: not a TIFF file".into());
    h.state_mut().frames[1].error = Some("r-02.tiff: not a TIFF file".into());
    shot(&mut h, "error");
    h.state_mut().report = true;
    shot(&mut h, "report");
    h.state_mut().report = false;
    h.state_mut().errors.clear();
    h.get_by_label("?").click();
    h.run_steps(3);
    shot(&mut h, "help-menu");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    h.state_mut().errors.clear();
    h.state_mut().frames[1].error = None;
    h.run_steps(2);
    // Scanning, on a scripted scanner: the holder's preview.
    use plenka_drivers::transport::mock::{scan_image_script, v850_identity, MockTransport};
    let tmp = plenka_roll::testutil::tmp_dir("gui-shots-scan");
    let preview = std::env::var_os("PLENKA_GUI_PREVIEW").map(PathBuf::from);
    h.get_by_label("Scan").click();
    h.run_steps(2);
    // Not into the roll shown, which may be the user's; the top bar shows
    // the folder the pictures scan into (beside the guide's roll).
    let d = match &real {
        Some(r) if preview.is_some() => r.with_file_name("2026-015"),
        _ => tmp.join("roll"),
    };
    h.state_mut().scan.set_folder(Some(&d));
    h.state_mut().path_input = d.display().to_string();
    if preview.is_some() {
        h.state_mut().scan.film = crate::scan::Film::Bw;
        h.state_mut().scan.frame_size = "6x6".into();
    }
    let a = h.state().scan.args(&d.join("x").display().to_string()).unwrap();
    let req = plenka_roll::scanning::preview_request(&a);
    let p = req.to_parameters(&v850_identity()).unwrap();
    let image = match &preview {
        Some(f) => plenka_roll::tiff::read(f).expect("PLENKA_GUI_PREVIEW"),
        None => crate::testroll::holder_image(0, 0, p.width, p.height),
    };
    assert_eq!((image.width, image.height, image.color), (p.width, p.height, req.color), "the preview's size");
    let script = std::sync::Mutex::new(Some(scan_image_script(&req, &image.data, 1 << 16)));
    h.state_mut().scan.opener = Arc::new(move |_, _| {
        let script = script.lock().unwrap().take().expect("one preview");
        Ok((Box::new(plenka_drivers::esci::Esci::new(MockTransport::new(script))), None))
    });
    // The window laid out for the new folder before the click.
    h.run_steps(2);
    h.get_by_label("Preview").click();
    wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
    h.state_mut().scan.selected = Some(1);
    h.run_steps(2);
    shot(&mut h, "scan");
}

/// A change is saved without a click; a snapshot restored brings its
/// settings back (the state before kept as a version too); undo and redo
/// go back and forth.
#[test]
fn the_theme_is_toggled_and_kept() {
    let d = synthetic_roll("theme", 1);
    let mut h = harness(d.clone(), false);
    h.run_steps(2);
    let start = h.ctx.theme();
    let (to, label) = match start {
        egui::Theme::Dark => (egui::Theme::Light, "Light theme"),
        egui::Theme::Light => (egui::Theme::Dark, "Dark theme"),
    };
    h.get_by_label(label).click();
    h.run_steps(2);
    assert_eq!(h.ctx.theme(), to);
    assert_eq!(h.state().theme, to.into());
}

#[test]
fn settings_are_saved_kept_and_restored() {
    let d = synthetic_roll("history", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    h.state_mut().saving.autosave_delay = Duration::ZERO;
    settle(&mut h);
    let on_disk = || SettingsFile::load(&d.join(FILE_NAME)).unwrap().roll.get("exposure").and_then(|v| v.as_float());
    let exposure = || By::new().role(Role::Slider).label("Exposure");
    h.get_all(exposure()).next().unwrap().set_value_accesskit(1.5);
    h.run_steps(3);
    assert_eq!(on_disk(), Some(1.5));
    h.get_by_label("saved");
    let dir = d.clone();
    h.state_mut().snapshot(&dir, true, "bright");
    h.get_all(exposure()).next().unwrap().set_value_accesskit(2.0);
    h.run_steps(3);
    assert_eq!(on_disk(), Some(2.0));
    // Restored: the version named, the state before kept automatically.
    let versions = plenka_roll::history::list(&d);
    assert_eq!(versions.iter().map(|v| v.label.as_str()).collect::<Vec<_>>(), ["bright", "opened"]);
    let ctx = h.ctx.clone();
    h.state_mut().restore(&ctx, &versions[0]);
    h.run_steps(2);
    assert_eq!(on_disk(), Some(1.5));
    assert_eq!(plenka_roll::history::list(&d)[0].label, "before restore");
    settle(&mut h);
    // Undo the restore (with the keys), redo it.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(2);
    assert_eq!(on_disk(), Some(2.0));
    assert_eq!(h.state().settings.roll.get("exposure").and_then(|v| v.as_float()), Some(2.0));
    h.state_mut().redo(&ctx);
    h.run_steps(2);
    assert_eq!(on_disk(), Some(1.5));
    // Undone to the start: the file as it was opened.
    while !h.state().saving.undo.is_empty() {
        h.state_mut().undo(&ctx);
    }
    h.run_steps(2);
    assert_eq!(on_disk(), None);
    assert_eq!(std::fs::read_to_string(d.join(FILE_NAME)).unwrap(), "crop = \"none\"\nrotate = \"0\"\n");
    settle(&mut h);
}

/// Recompute measures every frame again, and takes a scan that came in
/// the folder.
#[test]
fn recompute_measures_the_roll_again() {
    let d = synthetic_roll("recompute", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let round = h.state().work.measure_round;
    std::fs::copy(d.join("r-01.tiff"), d.join("r-03.tiff")).unwrap();
    h.get_by_role_and_label(Role::Button, "Recompute").click();
    h.run_steps(2);
    assert!(h.state().work.measure_round > round);
    assert_eq!(h.state().frames.len(), 3);
    settle(&mut h);
    let a = h.state();
    assert!(a.frames.iter().all(|f| f.measured.is_some() && f.texture.is_some()));
    assert_eq!(a.frames.iter().map(|f| f.number).collect::<Vec<_>>(), [1, 2, 3]);
}

/// What was on its way for the frames at their former places, when a
/// scan comes before them, is not shown on others.
#[test]
fn late_previews_do_not_land_on_another_frame() {
    let d = synthetic_roll("late-previews", 3);
    let (first, kept) = (d.join("r-01.tiff"), d.join("first.bin"));
    std::fs::rename(&first, &kept).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    std::fs::rename(&kept, &first).unwrap();
    let (ctx, tx) = (h.ctx.clone(), h.state().work.tx.clone());
    let (generation, round) = (h.state().work.generation.load(Ordering::Relaxed), h.state().work.measure_round);
    let a = h.state_mut();
    a.recompute(&ctx);
    assert_eq!(a.frames.iter().map(|f| f.number).collect::<Vec<_>>(), [1, 2, 3]);
    let late = || egui::ColorImage::filled([1, 1], egui::Color32::RED);
    for (generation, round) in [(generation, None), (0, Some(round))] {
        for index in 0..3 {
            tx.send(Msg::Preview { index, generation, round, image: late(), orient: Default::default() }).unwrap();
        }
    }
    a.receive(&ctx);
    assert!(a.frames.iter().all(|f| f.light.as_ref().is_none_or(|(size, _)| *size != [1, 1])));
    settle(&mut h);
}

/// The dust an export found goes to the frames it exported, wherever they
/// are since, and never to another roll's.
#[test]
fn an_export_marks_its_own_frames() {
    let d = synthetic_roll("export-marks", 2);
    let other = synthetic_roll("export-marks-other", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let ctx = h.ctx.clone();
    let dust = plenka_roll::convert::Dirt::Specks(9.0);
    let marked = |h: &Harness<'_, App>| h.state().frames.iter().map(|f| f.dirt.is_some()).collect::<Vec<_>>();
    // Exported in another order than the frames' now.
    let scans = vec![d.join("r-02.tiff"), d.join("r-01.tiff")];
    let under_way = |a: &mut App| a.export = Some(Export { cancel: Default::default(), scans: scans.clone(), pass: Pass::Render, at: 1, count: 2, done: None });
    let done = || Msg::ExportDone(Ok(vec![Some(dust), None]));
    under_way(h.state_mut());
    h.state().work.tx.send(done()).unwrap();
    h.state_mut().receive(&ctx);
    assert_eq!(marked(&h), [false, true]);
    // Another roll opened before the end.
    under_way(h.state_mut());
    h.state_mut().open(&ctx, &other);
    settle(&mut h);
    h.state().work.tx.send(done()).unwrap();
    h.state_mut().receive(&ctx);
    assert_eq!(marked(&h), [false, false]);
    assert_eq!(h.state().export.as_ref().unwrap().done, Some(Ok(())));
}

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
    assert_eq!(h.state().settings.frames[&3].len(), 2);
    settle(&mut h);
}

/// The wheel: a notch over a slider moves it a step, the panel not
/// scrolled.
#[test]
fn the_wheel_over_a_slider() {
    let d = synthetic_roll("wheel", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let slider = h.get_by_role_and_label(Role::Slider, "Contrast").rect();
    let at = slider.center();
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(1);
    h.event(wheel(1.0, egui::Modifiers::NONE));
    h.run_steps(3);
    assert_eq!(h.state().settings.roll.get("contrast").and_then(|v| v.as_float()), Some(0.02));
    assert_eq!(h.state().panel.offset, 0.0);
    // Shift: a fine step down.
    h.event(wheel(-1.0, egui::Modifiers::SHIFT));
    h.run_steps(3);
    assert_eq!(h.state().settings.roll.get("contrast").and_then(|v| v.as_float()), Some(0.016));
    settle(&mut h);
}

/// A notch of the wheel, up (`lines` > 0) or down.
fn wheel(lines: f32, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, lines),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers,
    }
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

/// The wheel and + − zoom the frame view and the holder's preview.
#[test]
fn the_wheel_zooms() {
    let d = synthetic_roll("zoom", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    settle(&mut h);
    let middle = egui::pos2(500.0, 450.0);
    let zoomed = |h: &mut Harness<'_, App>, scale: &dyn Fn(&App) -> Option<f32>| {
        h.event(egui::Event::PointerMoved(middle));
        h.run_steps(1);
        assert_eq!(scale(h.state()), None, "fits first");
        h.event(wheel(3.0, egui::Modifiers::NONE));
        h.run_steps(10);
        let s = scale(h.state()).expect("zoomed in by the wheel");
        h.key_press(egui::Key::Minus);
        h.run_steps(2);
        assert!(scale(h.state()).is_none_or(|t| t < s), "and out by −");
        h.key_press(egui::Key::Plus);
        h.key_press(egui::Key::Plus);
        h.run_steps(2);
        assert!(scale(h.state()).is_some(), "in by +");
        h.key_press(egui::Key::F);
        h.run_steps(2);
        assert_eq!(scale(h.state()), None, "F fits");
    };
    zoomed(&mut h, &|a| a.view.look.zoom.scale);
    // The holder's preview, from a scripted scanner.
    use plenka_drivers::transport::mock::{scan_image_script, v850_identity, MockTransport};
    let tmp = plenka_roll::testutil::tmp_dir("gui-zoom-scan");
    let scan = tmp.join("roll");
    h.get_by_label("Scan").click();
    h.run_steps(2);
    h.state_mut().scan.set_folder(Some(&scan));
    let a = h.state().scan.args(&scan.join("x").display().to_string()).unwrap();
    let req = plenka_roll::scanning::preview_request(&a);
    let p = req.to_parameters(&v850_identity()).unwrap();
    let script = std::sync::Mutex::new(Some(scan_image_script(&req, &crate::testroll::holder_image(0, 0, p.width, p.height).data, 1 << 16)));
    h.state_mut().scan.opener = Arc::new(move |_, _| {
        let script = script.lock().unwrap().take().expect("one preview");
        Ok((Box::new(plenka_drivers::esci::Esci::new(MockTransport::new(script))), None))
    });
    h.run_steps(2);
    h.get_by_label("Preview").click();
    wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
    assert!(h.state().scan.previewed(), "{:?}", h.state().scan.status);
    zoomed(&mut h, &|a| a.scan.zoom().scale);
}

/// Each kind of control (text, three sliders, choice), the roll's and the
/// frame's, for a negative and a slide; the export panel's every choice.
#[test]
fn every_kind_of_control_and_the_export_choices() {
    let d = synthetic_roll("controls", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 2600.0));
    settle(&mut h);
    let roll = |h: &Harness<'_, App>, k: &str| h.state().settings.roll.get(k).map(|v| v.to_string());
    h.get_by_label("Advanced").click();
    h.run_steps(2);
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
    h.get(By::new().role(Role::Slider).label("R")).set_value_accesskit(0.5);
    h.run_steps(2);
    assert_eq!(roll(&h, "balance"), Some("\"0.5,0,0\"".into()));
    settle(&mut h);

    // The export panel.
    let pick = |h: &mut Harness<'_, App>, combo: &str, item: &str| {
        h.get_by_label(combo).click();
        h.run_steps(2);
        h.get_by_label(item).click();
        h.run_steps(2);
    };
    // The recipes: the default one ticked, which stays while it is the only one.
    h.get_by_label("Export").click();
    h.run_steps(2);
    let recipe = |name: &'static str| By::new().role(Role::CheckBox).label(name).include_labels();
    assert!(h.get(recipe("tiff")).accesskit_node().is_disabled());
    h.get(recipe("jpeg")).click();
    h.run_steps(2);
    assert_eq!(roll(&h, "export"), Some("[\"tiff\", \"jpeg\"]".into()));
    h.get(recipe("tiff")).click();
    h.run_steps(2);
    assert_eq!(roll(&h, "export"), Some("[\"jpeg\"]".into()));
    assert_eq!(h.state().resolved.as_ref().unwrap().roll.export, ["jpeg"]);
    h.get_by_label("Make a contact sheet").click();
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("Per strip").include_labels()).click();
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
    h.get_by_label("Settings").click();
    h.run_steps(2);

    // The frame's own: its balance, moved from the roll's, and its Advanced rows.
    h.state_mut().selected = Some(1);
    h.run_steps(2);
    h.get_by_label("Frame 2").click();
    h.run_steps(2);
    // Advanced stays open, as the roll's was.
    h.get(By::new().role(Role::Slider).label("G")).set_value_accesskit(-0.25);
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&2].get("balance").map(|v| v.to_string()), Some("\"0.5,-0.25,0\"".into()));
    assert!(h.query_all_by_label("Sharpen µm").next().is_some());

    // A slide: its own controls.
    h.get_by_label("Whole roll").click();
    h.run_steps(2);
    pick(&mut h, "Film", "slide");
    assert_eq!(roll(&h, "film"), Some("\"slide\"".into()));
    assert!(h.query_by_label("Film base").is_none());
    settle(&mut h);
}

/// The History menu: a version kept by name (typed in the menu, which
/// stays open), undo and redo, a version restored.
#[test]
fn the_history_menu() {
    let d = synthetic_roll("history-menu", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    h.state_mut().saving.autosave_delay = Duration::ZERO;
    settle(&mut h);
    let exposure = || By::new().role(Role::Slider).label("Exposure");
    let now = |h: &Harness<'_, App>| h.state().settings.roll.get("exposure").and_then(|v| v.as_float());
    let click = |h: &mut Harness<'_, App>, label: &str| {
        h.get_by_label(label).click();
        h.run_steps(3);
    };
    let open = |h: &mut Harness<'_, App>| {
        for _ in 0..2 {
            if h.query_by_label("Keep").is_none() {
                h.get_by_label("History").click();
                h.run_steps(3);
            }
        }
        assert!(h.query_by_label("Keep").is_some(), "the menu opens");
    };
    open(&mut h);
    // Its age is told too (`age`, tested alone: a slow run makes it "1 min ago").
    h.get_by_label("opened");
    // A change from elsewhere closes it.
    h.get_all(exposure()).next().unwrap().set_value_accesskit(1.5);
    h.run_steps(3);
    open(&mut h);
    let name = || By::new().role(Role::TextInput).label("Snapshot");
    h.get(name()).click();
    h.run_steps(2);
    h.get(name()).type_text("bright");
    h.run_steps(2);
    click(&mut h, "Keep");
    assert!(h.state().saving.snapshot_name.is_empty(), "{:?}", h.state().saving.snapshot_name);
    assert_eq!(plenka_roll::history::list(&d)[0].label, "bright");
    click(&mut h, "Undo");
    assert_eq!(now(&h), None);
    click(&mut h, "Redo");
    assert_eq!(now(&h), Some(1.5));
    h.get_all(exposure()).next().unwrap().set_value_accesskit(2.0);
    h.run_steps(3);
    // Restored from the menu: the newest version, the one named.
    open(&mut h);
    h.get_all_by_label("Restore").next().unwrap().click();
    h.run_steps(3);
    assert_eq!(now(&h), Some(1.5));
    assert!(h.query_by_label("Keep").is_none(), "closed");
    settle(&mut h);
}

#[test]
fn versions_named_and_dated() {
    assert_eq!((history::automatic("opened"), history::automatic("mine")), ("opened", "mine"));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let ages: Vec<String> = [10, 300, 7200, 3 * 86400].iter().map(|s| history::age(now - s)).collect();
    assert_eq!(ages, ["just now", "5 min ago", "2 h ago", "3 days ago"]);
}



/// The Scan screen's choices, and the frames of a preview edited: one
/// removed with its button, one moved with the arrows, one deleted with
/// the key; a choice changed after the preview asks for another.
#[test]
fn the_scan_screen_s_choices_and_frames() {
    let tmp = plenka_roll::testutil::tmp_dir("gui-scan-choices");
    let d = tmp.join("roll");
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1200.0));
    h.get_by_label("Scan").click();
    h.run_steps(2);
    let pick = |h: &mut Harness<'_, App>, combo: &str, item: &str| {
        h.get(By::new().role(Role::ComboBox).label(combo)).click();
        h.run_steps(2);
        h.get_by_label(item).click();
        h.run_steps(2);
    };
    pick(&mut h, "Multisampling", "2x");
    pick(&mut h, "Preview at", "200 dpi");
    pick(&mut h, "Resolution", "1200 dpi");
    pick(&mut h, "Format", "6x7");
    pick(&mut h, "Film on", "Glass");
    pick(&mut h, "Film", "B&W negative");
    h.get_by_label("Detection").click();
    h.run_steps(2);
    h.get(By::new().role(Role::SpinButton).label("Margin")).set_value_accesskit(1.5);
    h.get(By::new().role(Role::SpinButton).label("Shortest frame")).set_value_accesskit(30.0);
    h.run_steps(2);
    let c = h.state().scan.choices();
    assert_eq!((c.samples, c.preview_resolution, c.resolution, c.frame_size.as_str(), c.glass, c.film), (2, 200, 1200, "6x7", true, crate::scan::Film::Bw));
    assert_eq!((c.margin, c.min_frame), (1.5, 30.0));
    // Back to what the scripted holder has.
    pick(&mut h, "Film", "Color negative");
    pick(&mut h, "Film on", "Holder");
    pick(&mut h, "Format", "auto");
    {
        let s = &mut h.state_mut().scan;
        (s.resolution, s.ice, s.margin, s.min_frame) = (100, false, 0.5, 15.0);
    }
    h.run_steps(2);
    let prefix = plenka_roll::files::roll_prefix(&format!("{}/", d.display())).unwrap();
    scripted_holder(&mut h, &prefix, 0.0);
    h.get_by_label("Preview").click();
    wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
    assert_eq!(h.state().scan.areas.len(), 2, "{:?}", h.state().scan.status);
    let first = h.state().scan.areas[0];
    // Moved: right 0.1 mm, down 1 mm.
    h.state_mut().scan.selected = Some(0);
    h.run_steps(2);
    h.get_by_label("Frame 1: 0.0 x 0.0 mm".replace("0.0 x 0.0", &format!("{:.1} x {:.1}", first.2, first.3)).as_str());
    h.key_press(egui::Key::ArrowRight);
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowDown);
    h.run_steps(2);
    let moved = h.state().scan.areas[0];
    assert!((moved.0 - first.0 - 0.1).abs() < 1e-9 && (moved.1 - first.1 - 1.0).abs() < 1e-9, "{first:?} {moved:?}");
    h.get_by_label("Remove").click();
    h.run_steps(2);
    assert_eq!(h.state().scan.areas.len(), 1);
    h.state_mut().scan.selected = Some(0);
    h.run_steps(1);
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert!(h.state().scan.areas.is_empty());
    h.get_by_label("no frames: draw them on the preview");
    pick(&mut h, "Film", "Slide");
    h.get_by_label("the film, its place or the format changed: preview again");
    assert!(!h.state().scan.ready());
}

#[derive(Default)]
struct Storage(std::collections::HashMap<String, String>);

impl eframe::Storage for Storage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

/// A roll whose files do not read: told in the report, and the frame that
/// does not read marked; the top bar's Open, Recent and "?" menu; what is
/// remembered at exit.
#[test]
fn the_top_bar_the_report_and_broken_files() {
    let d = synthetic_roll("broken", 2);
    std::fs::write(d.join(FILE_NAME), "crop = [").unwrap();
    std::fs::write(d.join(plenka_roll::roll::FILE_NAME), "title = ").unwrap();
    std::fs::write(d.join("r-03.tiff"), b"not a tiff").unwrap();
    let other = synthetic_roll("other", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let log = h.state().log.join("\n");
    assert!(log.contains("the settings start from the defaults") && log.contains("the information starts empty"), "{log}");
    assert!(log.contains("frame 3: "), "{log}");
    assert!(h.state().frames[2].error.is_some());
    // The report, from the "?" menu: a window.
    h.get_by_label("?").click();
    h.run_steps(2);
    h.get_by_label_contains("Report (").click();
    h.run_steps(2);
    assert!(h.state().report);
    h.get_by_label_contains("the settings start from the defaults");
    h.state_mut().report = false;
    h.run_steps(2);

    // The roll's menu, named by its folder: a folder that is not one,
    // then the other roll.
    let name = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
    h.get(By::new().role(Role::Button).label(&name(&d))).click();
    h.run_steps(2);
    h.state_mut().path_input = d.join("none").display().to_string();
    h.run_steps(1);
    h.get(By::new().role(Role::Button).label("Open")).click();
    h.run_steps(2);
    assert!(h.state().log.last().unwrap().ends_with("not a folder"));
    assert!(h.state().errors.last().unwrap().ends_with("not a folder"));
    h.get_by_label_contains("Error: ");
    h.state_mut().path_input = other.display().to_string();
    h.run_steps(1);
    h.get(By::new().role(Role::Button).label("Open")).click();
    h.run_steps(2);
    assert_eq!(h.state().dir.as_deref(), Some(other.as_path()));
    // The next scans go to the roll open.
    assert_eq!(h.state().scan.folder(), Some(other.as_path()));
    settle(&mut h);
    // Back through the rolls opened before, in the same menu.
    h.get(By::new().role(Role::Button).label(&name(&other))).click();
    h.run_steps(2);
    h.get_by_label("Recent");
    // Listed as the folder's real path (macOS: /private/var/…).
    let real = plain(d.canonicalize().unwrap());
    h.get_by_label(&real.display().to_string()).click();
    h.run_steps(2);
    assert_eq!(h.state().dir.as_deref(), Some(real.as_path()));
    settle(&mut h);

    // The "?" menu: the keys' help, a theme.
    h.get_by_label("?").click();
    h.run_steps(2);

    h.get_by_label("Keyboard and mouse F1").click();
    // A window takes a few frames to be laid out.
    h.run_steps(6);
    assert!(h.state().help);
    // Below the top bar, out of the way of its menus.
    assert!(h.get_by_label("Keyboard and mouse").rect().min.y > h.get_by_label("?").rect().max.y);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().help);
    h.get_by_label("?").click();
    h.run_steps(2);
    h.get_by_label("Light").click();
    h.run_steps(2);
    assert_eq!(h.state().theme, egui::ThemePreference::Light);
    // The Performance window, from the menu: the frames measured are
    // timed, by stage; Ctrl+Shift+P closes it (not Ctrl+P's preview).
    h.get_by_label("?").click();
    h.run_steps(2);
    h.get_by_label("Performance Ctrl+Shift+P").click();
    h.run_steps(6);
    assert!(h.state().perf.open);
    h.get_by_label("Keep statistics");
    h.get_by_label("By stage");
    assert!(!h.get_all_by_label("measure").collect::<Vec<_>>().is_empty());
    h.get_by_label("Vector instructions:");
    h.get_by_label(plenka_filmscan::simd::level().name());
    // Its buttons: the summary copied, statistics kept (not in the tests:
    // no file), the times shown forgotten.
    h.get_by_label("Copy the summary").click();
    h.run_steps(2);
    h.get_by_label("Keep statistics").click();
    h.run_steps(2);
    assert!(!h.state().perf_stats_off);
    h.get_by_label("Clear").click();
    h.run_steps(4);
    // A job under way, with its Stop: a frame being measured again. The
    // jobs listed are the whole process's (other tests' too), the Stop on
    // the first of each kind: whichever it is, it stops this measuring.
    {
        let _job = plenka_roll::perf::job("measure", Some(99));
        h.state_mut().frames[0].remeasuring = true;
        for _ in 0..20 {
            h.run_steps(2);
            if h.state().measuring() == 0 {
                break;
            }
            if let Some(stop) = h.query_all(By::new().role(Role::Button).label_contains("measure frame")).next() {
                stop.click();
            }
        }
        assert_eq!(h.state().measuring(), 0);
        assert!(h.state().log.iter().any(|l| l == "Measuring stopped: 1 frames left"), "{:?}", h.state().log);
    }
    // The jobs shown by kind, then all (the buttons move as other tests
    // add records: clicked by name, not by place, until they take).
    let choose = |h: &mut Harness<'_, App>, label: &str, want: Option<&str>| {
        for _ in 0..20 {
            h.run_steps(2);
            if h.state().perf.kind.as_deref() == want {
                return;
            }
            if let Some(b) = h.query_all(By::new().role(Role::Button).label(label)).next() {
                b.click_accesskit();
            }
        }
        panic!("the jobs of {want:?} not shown");
    };
    choose(&mut h, "measure", Some("measure"));
    choose(&mut h, "All", None);
    // Each kind of work stopped from there (whether under way or not).
    for kind in ["measure", "preview", "view", "export", "ring"] {
        let _ = h.state().stoppable(kind);
        h.state_mut().stop_kind(kind);
    }
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::P);
    h.run_steps(2);
    assert!(!h.state().perf.open);
    assert_eq!(h.state().screen, Screen::Roll);

    let mut storage = Storage::default();
    eframe::App::save(h.state_mut(), &mut storage);
    let kept: Remembered = eframe::get_value(&storage, eframe::APP_KEY).unwrap();
    assert_eq!(kept.recent.first().map(PathBuf::as_path), Some(real.as_path()));
    assert_eq!(kept.theme, egui::ThemePreference::Light);
}

/// A frame's menu on the light table (the right button): turned, copied
/// onto another, reset; a dusty frame told on its tile and in its panel.
#[test]
fn the_light_table_s_frame_menu_and_a_dusty_frame() {
    let d = synthetic_roll("frame-menu", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    let action = |h: &mut Harness<'_, App>, tile: &str, item: &str| {
        h.get_by_label(tile).click_secondary();
        h.run_steps(2);
        // The menu's, not the bar's over the table.
        h.get_all_by_label_contains(item).last().unwrap().click();
        h.run_steps(2);
    };
    action(&mut h, "r-01.tiff", "Turn right");
    assert_eq!(h.state().selected, Some(0));
    assert_eq!(h.state().settings.frames[&1].get("rotate").map(|v| v.to_string()), Some("\"90\"".into()));
    action(&mut h, "r-01.tiff", "Turn left");
    action(&mut h, "r-01.tiff", "Turn left");
    assert_eq!(h.state().settings.frames[&1].get("rotate").map(|v| v.to_string()), Some("\"270\"".into()));
    action(&mut h, "r-01.tiff", "Copy settings");
    assert_eq!(h.state().toast.as_ref().map(|t| t.0.as_str()), Some("frame 1's settings copied"));
    let copied = h.state().frame_settings_text(0);
    h.state_mut().select(1);
    h.event(egui::Event::Paste(copied));
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&2].get("rotate").map(|v| v.to_string()), Some("\"270\"".into()));
    action(&mut h, "r-02.tiff", "Reset frame settings");
    assert!(!h.state().settings.frames.contains_key(&2));
    action(&mut h, "r-02.tiff", "Paste settings");
    settle(&mut h);

    // Dusty: on its tile, and in its own panel.
    h.state_mut().frames[1].dirt = Some(plenka_roll::convert::Dirt::Infrared(5.0));
    h.state_mut().set(Some(2), "contrast", Some(toml::Value::Float(0.3)));
    h.state_mut().changed(Some(1));
    h.run_steps(2);
    h.get_by_label("Frame 2").click();
    h.run_steps(2);
    h.get_by_label_contains("clean the film and scan it again");
    h.get_by_label("Reset frame").click();
    h.run_steps(2);
    assert!(!h.state().settings.frames.contains_key(&2));
    settle(&mut h);
}

/// A frame deleted from the filmstrip: its scan and infrared pass gone,
/// its own settings and information removed, the next frame shown; the
/// Delete key asks too, and Cancel keeps the frame.
#[test]
fn a_frame_deleted() {
    let d = synthetic_roll("delete", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().set(Some(2), "contrast", Some(toml::Value::Float(0.3)));
    h.state_mut().set(Some(3), "contrast", Some(toml::Value::Float(0.2)));
    h.state_mut().info.file.set(Some(2), "note", "two");
    h.state_mut().info.file.set(Some(3), "note", "three");
    h.state_mut().changed(None);
    h.state_mut().select(1);
    h.state_mut().view.open = true;
    settle(&mut h);
    // An infrared pass (written now: it is not read).
    std::fs::write(d.join("r-02-ir.tiff"), b"").unwrap();
    h.get_by_label("r-02.tiff").click_secondary();
    h.run_steps(2);
    h.get_by_label_contains("Delete frame").click();
    h.run_steps(4);
    h.get_by_label_contains("Delete frame 2?");
    h.get_by_label("Move to trash").click();
    h.run_steps(2);
    let a = h.state();
    assert_eq!(a.frames.iter().map(|f| f.number).collect::<Vec<_>>(), [1, 3]);
    assert_eq!((a.selected, a.view.open), (Some(1), true));
    assert!(!d.join("r-02.tiff").exists() && !d.join("r-02-ir.tiff").exists() && d.join("r-03.tiff").exists());
    assert!(!a.settings.frames.contains_key(&2) && a.settings.frames.contains_key(&3));
    let settings = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
    assert!(!settings.frames.contains_key(&2) && settings.frames.contains_key(&3));
    let info = std::fs::read_to_string(d.join(plenka_roll::roll::FILE_NAME)).unwrap();
    assert!(!info.contains("two") && info.contains("three"), "{info}");
    assert!(a.log.iter().any(|l| l.ends_with("r-02-ir.tiff: moved to the trash")), "{:?}", a.log);
    settle(&mut h);
    assert!(h.state().frames.iter().all(|f| f.texture.is_some()));
    // The Delete key asks; Cancel keeps the frame.
    h.key_press(egui::Key::Delete);
    h.run_steps(2);
    assert_eq!(h.state().delete, [1]);
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert_eq!((h.state().delete.len(), h.state().frames.len()), (0, 2));
    assert!(d.join("r-03.tiff").exists());
    // Not while a frame is measured.
    let measured = h.state_mut().frames[1].measured.take();
    h.state_mut().delete_frames(&[1]);
    assert_eq!(h.state().frames.len(), 2);
    assert!(h.state().toast.as_ref().unwrap().0.starts_with("not while"));
    h.state_mut().frames[1].measured = measured;
    // A scan that cannot be removed: told, the frame kept.
    std::fs::remove_file(d.join("r-03.tiff")).unwrap();
    h.state_mut().delete_frames(&[1]);
    assert_eq!(h.state().frames.len(), 2);
    assert!(h.state().errors.last().unwrap().contains("r-03.tiff"), "{:?}", h.state().errors);
}

/// Frames selected with the mouse and the keys, on the light table and the
/// filmstrip; Ctrl+A in a field left to its text.
#[test]
fn several_frames_selected() {
    use egui::{Key, Modifiers};
    let d = synthetic_roll("select", 5);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let click = |h: &mut Harness<'_, App>, n: usize, m: Modifiers| {
        h.get_by_label(&format!("r-0{n}.tiff")).click_modifiers(m);
        h.run_steps(2);
    };
    let press = |h: &mut Harness<'_, App>, m: Modifiers, k: Key| {
        h.key_press_modifiers(m, k);
        h.run_steps(2);
    };
    let now = |h: &Harness<'_, App>| (h.state().selected, h.state().selection());
    click(&mut h, 2, Modifiers::NONE);
    assert_eq!(now(&h), (Some(1), vec![1]));
    click(&mut h, 4, Modifiers::COMMAND);
    assert_eq!(now(&h), (Some(1), vec![1, 3]));
    h.get_by_label("2 of 5 selected");
    // The active one taken out: another takes its place.
    click(&mut h, 2, Modifiers::COMMAND);
    assert_eq!(now(&h), (Some(3), vec![3]));
    click(&mut h, 2, Modifiers::SHIFT);
    assert_eq!(now(&h), (Some(3), vec![1, 2, 3]));
    // The arrows go on from there.
    press(&mut h, Modifiers::SHIFT, Key::ArrowLeft);
    assert_eq!(now(&h), (Some(3), vec![0, 1, 2, 3]));
    press(&mut h, Modifiers::SHIFT, Key::End);
    assert_eq!(now(&h), (Some(3), vec![3, 4]));
    press(&mut h, Modifiers::NONE, Key::ArrowLeft);
    assert_eq!(now(&h), (Some(2), vec![2]));
    press(&mut h, Modifiers::COMMAND, Key::A);
    assert_eq!(now(&h), (Some(2), vec![0, 1, 2, 3, 4]));
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert_eq!(now(&h), (Some(2), vec![2]));
    h.get_by_label("Select all").click();
    h.run_steps(2);
    assert_eq!(h.state().selection().len(), 5);
    // The last one taken out: none.
    click(&mut h, 1, Modifiers::NONE);
    click(&mut h, 1, Modifiers::COMMAND);
    assert_eq!(now(&h), (None, vec![]));
    // The Select menu: by a mark, inverted; none so: left as it is.
    h.state_mut().set(Some(3), "contrast", Some(toml::Value::Float(0.3)));
    h.state_mut().changed(None);
    let select = |h: &mut Harness<'_, App>, item: &str| {
        h.get_by_label("Select").click();
        h.run_steps(2);
        h.get_by_label(item).click();
        h.run_steps(2);
    };
    select(&mut h, "Frames with settings of their own");
    assert_eq!(now(&h), (Some(2), vec![2]));
    select(&mut h, "Dusty frames");
    assert_eq!(now(&h), (Some(2), vec![2]));
    select(&mut h, "Invert the selection");
    assert_eq!(now(&h).1, [0, 1, 3, 4]);
    // The right button keeps the selection it is in, else takes its frame.
    h.get_by_label("r-05.tiff").click_secondary();
    h.run_steps(2);
    h.get_by_label("4 frames selected");
    // The menu's keys: Escape closes it alone, the others do nothing.
    press(&mut h, Modifiers::NONE, Key::M);
    assert!(!h.state().settings.frames.contains_key(&1));
    press(&mut h, Modifiers::NONE, Key::Escape);
    assert!(h.query_by_label("4 frames selected").is_none());
    assert_eq!(now(&h).1, [0, 1, 3, 4]);
    h.get_by_label("r-03.tiff").click_secondary();
    h.run_steps(2);
    assert_eq!(now(&h), (Some(2), vec![2]));
    press(&mut h, Modifiers::NONE, Key::Escape);
    // The filmstrip: the frame shown stays, and is never taken out alone.
    press(&mut h, Modifiers::NONE, Key::Enter);
    click(&mut h, 3, Modifiers::COMMAND);
    assert_eq!(now(&h), (Some(2), vec![2]));
    click(&mut h, 4, Modifiers::COMMAND);
    assert_eq!((now(&h), h.state().view.open), ((Some(2), vec![2, 3]), true));
    h.state_mut().close_view();
    h.run_steps(2);
    // In a field, Ctrl+A is its text's; what is typed is for both frames.
    h.state_mut().info.file.set(Some(4), "note", "four");
    h.get_by_label("Information").click();
    h.run_steps(2);
    let note = || By::new().role(Role::MultilineTextInput).label("Note");
    let notes = h.get_all(note()).count();
    assert!(notes >= 1);
    h.get_all(note()).last().unwrap().focus();
    h.run_steps(2);
    press(&mut h, Modifiers::COMMAND, Key::A);
    assert_eq!(now(&h).1, [2, 3]);
    h.get_all(note()).last().unwrap().type_text("both");
    h.run_steps(2);
    let info = &h.state().info.file;
    assert_eq!((info.text(Some(3), "note"), info.text(Some(4), "note"), info.text(Some(5), "note")), ("both".into(), "both".into(), String::new()));
}

/// What is done to the selected frames: a setting changed (only their
/// previews rendered again, one step to undo), pasted, reset, turned,
/// mirrored, deleted, one that can not be staying.
#[test]
fn several_frames_edited_and_deleted() {
    use egui::{Key, Modifiers};
    let d = synthetic_roll("group", 5);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    let own = |h: &Harness<'_, App>, n: u32, k: &str| h.state().settings.frames.get(&n).and_then(|t| t.get(k)).cloned();
    h.state_mut().set(Some(2), "picture", Some(toml::Value::String("1,1,20,10".into())));
    h.state_mut().setting_changed("picture", Some(1));
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().click(3, selection::Click::Toggle);
    h.state_mut().panel.target = Target::Frame;
    h.state_mut().panel.active = "contrast";
    h.state_mut().save();
    let shown = |h: &Harness<'_, App>| h.state().frames.iter().map(|f| f.shown).collect::<Vec<_>>();
    let before = shown(&h);
    h.run_steps(2);
    h.get_by_label_contains("Frames 2, 4: what you change is set on each of them");
    h.key_press(Key::PageUp);
    h.run_steps(2);
    settle(&mut h);
    let contrast = own(&h, 2, "contrast");
    assert!(contrast.is_some() && own(&h, 4, "contrast") == contrast);
    // The crop stays the one frame's.
    assert!(own(&h, 2, "picture").is_some() && own(&h, 4, "picture").is_none());
    let after = shown(&h);
    let again: Vec<usize> = (0..5).filter(|&i| after[i] != before[i]).collect();
    assert_eq!(again, [1, 3]);
    h.state_mut().save();
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!((own(&h, 2, "contrast"), own(&h, 4, "contrast")), (None, None));
    // A tick in the panel; the active setting back, though the active frame
    // has none.
    h.get_by_role_and_label(Role::CheckBox, "Exposure").click();
    h.run_steps(2);
    assert!(own(&h, 2, "exposure").is_some() && own(&h, 4, "exposure") == own(&h, 2, "exposure"));
    h.state_mut().set(Some(2), "exposure", None);
    h.state_mut().panel.active = "exposure";
    h.key_press(Key::Backspace);
    h.run_steps(2);
    assert_eq!(own(&h, 4, "exposure"), None);
    // Pasted, mirrored, turned (each from its own), reset.
    h.event(egui::Event::Paste("rotate = \"90\"\n".into()));
    h.run_steps(2);
    let text = |s: &str| Some(toml::Value::String(s.into()));
    assert_eq!((own(&h, 2, "rotate"), own(&h, 4, "rotate")), (text("90"), text("90")));
    h.state_mut().set(Some(4), "rotate", text("180"));
    h.key_press(Key::R);
    h.key_press(Key::M);
    h.run_steps(2);
    assert_eq!((own(&h, 2, "rotate"), own(&h, 4, "rotate")), (text("180"), text("270")));
    assert_eq!((own(&h, 2, "mirror"), own(&h, 4, "mirror")), (Some(toml::Value::Boolean(true)), Some(toml::Value::Boolean(true))));
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::R);
    h.run_steps(2);
    assert!(own(&h, 2, "picture").is_some() && !h.state().settings.frames.contains_key(&4));
    assert_eq!(h.state().settings.frames[&2].len(), 1);
    settle(&mut h);
    // Deleted: 1, 2 and 4, but 2's scan can not be removed.
    h.state_mut().set(Some(5), "contrast", Some(toml::Value::Float(0.2)));
    h.state_mut().changed(None);
    h.state_mut().click(0, selection::Click::Toggle);
    settle(&mut h);
    std::fs::remove_file(d.join("r-02.tiff")).unwrap();
    h.key_press(Key::Delete);
    h.run_steps(4);
    h.get_by_label("Delete 3 frames (1, 2, 4)?");
    h.get_by_label("Move to trash").click();
    h.run_steps(2);
    let a = h.state();
    assert_eq!(a.frames.iter().map(|f| f.number).collect::<Vec<_>>(), [2, 3, 5]);
    assert_eq!((a.selected, a.selection()), (Some(0), vec![0]));
    assert!(!d.join("r-01.tiff").exists() && !d.join("r-04.tiff").exists() && d.join("r-05.tiff").exists());
    assert!(a.settings.frames.contains_key(&2) && a.settings.frames.contains_key(&5));
    assert!(a.errors.last().unwrap().contains("r-02.tiff"), "{:?}", a.errors);
}

/// The bar over the light table and the menu, on several frames.
#[test]
fn the_selection_s_bar_and_menu() {
    use egui::{Key, Modifiers};
    let d = synthetic_roll("bar", 4);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    let own = |h: &Harness<'_, App>, n: u32, k: &str| h.state().settings.frames.get(&n).and_then(|t| t.get(k)).map(|v| v.to_string());
    let button = |h: &mut Harness<'_, App>, label: &str| {
        h.get(By::new().role(Role::Button).label(label)).click();
        h.run_steps(2);
    };
    let toast = |h: &Harness<'_, App>| h.state().toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    // Nothing selected: nothing to act on.
    assert!(h.get(By::new().role(Role::Button).label("Turn left")).accesskit_node().is_disabled());
    h.state_mut().select(1);
    h.key_press_modifiers(Modifiers::SHIFT, Key::Home);
    h.run_steps(2);
    assert_eq!(h.state().selection(), [0, 1]);
    button(&mut h, "Turn right");
    assert_eq!((own(&h, 1, "rotate"), own(&h, 2, "rotate"), own(&h, 3, "rotate")), (Some("\"90\"".into()), Some("\"90\"".into()), None));
    button(&mut h, "Turn left");
    assert_eq!((own(&h, 1, "rotate"), own(&h, 2, "rotate")), (Some("\"0\"".into()), Some("\"0\"".into())));
    // Mirrored alike, though one was already; then back.
    h.state_mut().set(Some(1), "mirror", Some(toml::Value::Boolean(true)));
    h.state_mut().resolve();
    button(&mut h, "Mirror");
    assert_eq!((own(&h, 1, "mirror"), own(&h, 2, "mirror")), (Some("true".into()), Some("true".into())));
    button(&mut h, "Mirror");
    assert_eq!((own(&h, 1, "mirror"), toast(&h).as_str()), (Some("false".into()), "2 frames not mirrored"));
    button(&mut h, "Reset settings");
    assert!(h.state().settings.frames.is_empty());
    h.key_press(Key::V);
    h.run_steps(2);
    assert_eq!(toast(&h), "the 2 selected frames' own settings");
    button(&mut h, "Delete…");
    h.run_steps(2);
    h.get_by_label("Delete 2 frames (1, 2)?");
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert!(h.state().delete.is_empty() && h.state().frames.len() == 4);
    settle(&mut h);
    // A row down: the last frame, two frames a row.
    h.state_mut().thumb = 480.0;
    h.state_mut().select(1);
    h.run_steps(3);
    assert_eq!(h.state().columns, 2);
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    h.run_steps(2);
    assert_eq!(h.state().selection(), [1, 2, 3]);
    // The menu, on them all.
    h.state_mut().thumb = 220.0;
    h.state_mut().select(1);
    h.state_mut().extend_to(2);
    h.run_steps(3);
    let menu = |h: &mut Harness<'_, App>, tile: &str, item: &str| {
        h.get_by_label(tile).click_secondary();
        h.run_steps(2);
        h.get_all_by_label_contains(item).last().unwrap().click();
        h.run_steps(2);
    };
    menu(&mut h, "r-03.tiff", "Export 2 frames");
    wait(&mut h, "the export", |a| a.export.as_ref().is_some_and(|e| e.done.is_some()));
    assert_eq!(h.state().export.as_ref().unwrap().done, Some(Ok(())));
    let mut written: Vec<String> = std::fs::read_dir(d.join("tiff")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    written.sort();
    assert_eq!(written.len(), 2);
    assert!(written[0].ends_with("-02.tiff") && written[1].ends_with("-03.tiff"), "{written:?}");
    h.run_steps(2);
    menu(&mut h, "r-03.tiff", "Delete 2 frames…");
    assert_eq!(h.state().delete, [1, 2]);
    h.state_mut().delete.clear();
    h.run_steps(2);
    menu(&mut h, "r-01.tiff", "Select all");
    assert_eq!(h.state().selection().len(), 4);
    // Another roll: nothing selected, nothing left of the selection.
    h.key_press_modifiers(Modifiers::SHIFT, Key::End);
    h.run_steps(2);
    assert!(h.state().reach.is_some());
    let ctx = h.ctx.clone();
    h.state_mut().open(&ctx, &d);
    assert!(h.state().selection().is_empty() && h.state().reach.is_none());
    settle(&mut h);
}

/// What changes the active frame's own settings changes the others'
/// selected: a section reset, the ring, the pipette, the signature; never
/// where their pictures are.
#[test]
fn every_way_to_set_the_selected_frames() {
    let d = synthetic_roll("group-ways", 3);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 2600.0));
    settle(&mut h);
    let own = |h: &Harness<'_, App>, n: u32, k: &str| h.state().settings.frames.get(&n).and_then(|t| t.get(k)).cloned();
    let float = |v: f64| Some(toml::Value::Float(v));
    for (n, angle) in [(1, 1.0), (2, 2.0)] {
        h.state_mut().set(Some(n), "angle", float(angle));
        h.state_mut().set(Some(n), "mirror", Some(toml::Value::Boolean(true)));
    }
    h.state_mut().changed(None);
    h.state_mut().select(0);
    h.state_mut().extend_to(1);
    h.state_mut().panel.target = Target::Frame;
    settle(&mut h);
    // The active frame's angle goes with its section, frame 2's stays.
    h.get_by_label("reset Geometry").click();
    h.run_steps(2);
    assert_eq!((own(&h, 1, "angle"), own(&h, 1, "mirror")), (None, None));
    assert_eq!((own(&h, 2, "angle"), own(&h, 2, "mirror")), (float(2.0), None));
    // Neither does the active setting's reset take it.
    h.state_mut().set(Some(1), "angle", float(1.0));
    h.state_mut().panel.active = "angle";
    h.state_mut().reset_active();
    assert_eq!((own(&h, 1, "angle"), own(&h, 2, "angle")), (None, float(2.0)));
    settle(&mut h);
    // Set back on the active frame, which had none: on the other too.
    h.state_mut().set(Some(2), "contrast", float(0.3));
    let before = h.state().settings.frames.get(&1).cloned().unwrap_or_default();
    let changed = h.state_mut().spread(0, &before, Some("contrast"));
    assert_eq!((changed, own(&h, 2, "contrast")), (work::Which::Frames([0, 1].into()), None));
    // The ring and the pipette, in the frame view.
    h.state_mut().open_view();
    settle(&mut h);
    h.get_by_label("Ring").click();
    ring_rendered(&mut h);
    h.state_mut().view.ring.mode = ring::Mode::Tone;
    ring_rendered(&mut h);
    h.get_by_label_contains("Darker, more contrast").click();
    h.run_steps(3);
    assert!(own(&h, 1, "exposure").is_some() && own(&h, 1, "contrast").is_some());
    assert_eq!((own(&h, 2, "exposure"), own(&h, 2, "contrast")), (own(&h, 1, "exposure"), own(&h, 1, "contrast")));
    assert!(h.state().toast.as_ref().unwrap().0.starts_with("frames 1, 2: "));
    ring_rendered(&mut h);
    h.get_by_label("Ring").click();
    settle(&mut h);
    let pick = views::Pick { end: 0, frame: Some(1) };
    h.state_mut().pick_at(0, work::Orient::default(), (0.5, 0.5), pick);
    assert!(own(&h, 1, "black-point").is_some() && own(&h, 2, "black-point") == own(&h, 1, "black-point"));
    settle(&mut h);
    // The signature.
    let mut recipes = h.state().recipes.clone();
    recipes.list[0].signature = Some("signature".into());
    h.state_mut().recipes = recipes;
    h.get_by_label("Export").click();
    h.run_steps(3);
    h.get(By::new().role(Role::ComboBox).label("2 frames")).click();
    h.run_steps(3);
    h.get_by_label("not signed").click();
    h.run_steps(3);
    let none = Some(toml::Value::String("none".into()));
    assert_eq!((own(&h, 1, "signature"), own(&h, 2, "signature"), own(&h, 3, "signature")), (none.clone(), none, None));
    // Frame 3, not selected, was left alone all along.
    assert!(!h.state().settings.frames.contains_key(&3));
}

/// Only the frames changed are measured again; a render stopped by a newer
/// one has its frames rendered by it.
#[test]
fn only_what_changed_is_done_again() {
    let d = synthetic_roll("which", 4);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let measured = |h: &Harness<'_, App>| h.state().frames.iter().map(|f| f.measured.clone().unwrap()).collect::<Vec<_>>();
    let before = measured(&h);
    for n in [1, 3] {
        h.state_mut().set(Some(n), "deskew", Some(toml::Value::String("none".into())));
    }
    h.state_mut().setting_changed_in("deskew", work::Which::Frames([0, 2].into()));
    settle(&mut h);
    let same: Vec<bool> = before.iter().zip(measured(&h)).map(|(a, b)| std::sync::Arc::ptr_eq(a, &b)).collect();
    assert_eq!(same, [false, true, false, true]);
    // Frame 1's render under way when frame 2 changes.
    let before: Vec<u64> = h.state().frames.iter().map(|f| f.shown).collect();
    assert_eq!(h.state().work.launched, None);
    h.state_mut().work.launched = Some(work::Which::from(Some(0)));
    h.state_mut().changed(Some(1));
    settle(&mut h);
    let again: Vec<bool> = h.state().frames.iter().zip(&before).map(|(f, b)| f.shown > *b).collect();
    assert_eq!((again, h.state().work.launched.clone()), (vec![true, true, false, false], None));
    // All of them with any: all.
    let mut which = Some(work::Which::from(Some(1)));
    work::Which::All.added_to(&mut which);
    assert_eq!(which, Some(work::Which::All));
}

/// The selected frames exported: their files alone written, the folders not
/// emptied, the contact sheet left; the top bar's button still the roll's.
#[test]
fn the_selection_exported() {
    let d = synthetic_roll("export-part", 3);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    h.state_mut().set(None, "contact-sheet", Some(toml::Value::Boolean(true)));
    // A frame with settings of its own.
    h.state_mut().set(Some(2), "contrast", Some(toml::Value::Float(0.3)));
    h.state_mut().changed(None);
    settle(&mut h);
    let done = |h: &mut Harness<'_, App>| {
        wait(h, "the export", |a| a.export.as_ref().is_some_and(|e| e.done.is_some()));
        assert_eq!(h.state().export.as_ref().unwrap().done, Some(Ok(())));
        h.run_steps(2);
    };
    h.get_by_label("Export positives").click();
    done(&mut h);
    let name = d.file_name().unwrap().to_string_lossy().into_owned();
    let file = |n: u32| d.join(format!("tiff/{name}-0{n}.tiff"));
    let whole = std::fs::read(file(2)).unwrap();
    let sheet = d.join(format!("{name}-contact.pdf"));
    // Marks, to see what is written again.
    for p in [&file(1), &file(2), &file(3), &sheet, &d.join("tiff/other.tiff")] {
        std::fs::write(p, b"x").unwrap();
    }
    h.get_by_label("Export").click();
    h.state_mut().select(1);
    h.run_steps(2);
    h.get_by_label("Selection (1)").click();
    h.run_steps(2);
    h.get_by_label_contains(&sep(&format!("tiff/{name}-02.tiff…")));
    assert!(h.query_by_label_contains("-contact.pdf").is_none());
    h.get_by_label("Export frame 2").click();
    h.run_steps(1);
    assert!(h.state().replace.is_none());
    done(&mut h);
    let marked = |p: &std::path::Path| std::fs::read(p).unwrap() == b"x";
    assert_eq!(std::fs::read(file(2)).unwrap(), whole);
    assert!(marked(&file(1)) && marked(&file(3)) && marked(&sheet) && marked(&d.join("tiff/other.tiff")));
    // Two, from the bar over the light table.
    h.state_mut().select_all();
    h.state_mut().click(1, selection::Click::Toggle);
    h.run_steps(2);
    h.get_by_label("Export the 2 selected frames");
    h.get_by_label("Export selection").click();
    h.run_steps(1);
    done(&mut h);
    assert!(!marked(&file(1)) && !marked(&file(3)) && marked(&sheet));
    // The whole roll's still asks.
    h.get_by_label("Export positives").click();
    h.run_steps(4);
    assert!(h.state().replace.is_some());
}

/// The roll's exposure: auto unticked (the value kept), ticked again,
/// moved by hand; a setting's reset button; a frame's exposure
/// moved; a light dust note.
#[test]
fn exposure_by_hand_and_settings_reset() {
    let d = synthetic_roll("reset", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1400.0));
    settle(&mut h);
    let roll = |h: &Harness<'_, App>, k: &str| h.state().settings.roll.get(k).cloned();
    // The exposure's auto, the first (the black and white points' follow).
    let auto = || By::new().role(Role::CheckBox).label("auto").include_labels();
    h.get_all(auto()).next().unwrap().click();
    h.run_steps(2);
    assert!(roll(&h, "exposure").is_some());
    h.get_all(auto()).next().unwrap().click();
    h.run_steps(2);
    assert!(roll(&h, "exposure").is_none());
    let exposure = || By::new().role(Role::Slider).label("Exposure");
    h.get_all(exposure()).next().unwrap().set_value_accesskit(1.25);
    h.run_steps(2);
    assert_eq!(roll(&h, "exposure").and_then(|v| v.as_float()), Some(1.25));
    h.get_all(auto()).next().unwrap().click();
    h.run_steps(2);
    assert!(roll(&h, "exposure").is_none());
    // Contrast set, then reset.
    let contrast = || By::new().role(Role::Slider).label("Contrast");
    h.get_all(contrast()).next().unwrap().set_value_accesskit(0.3);
    h.run_steps(2);
    assert!(roll(&h, "contrast").is_some());
    // The reset on its row (crop has one too).
    let y = h.get_all(contrast()).next().unwrap().rect().center().y;
    h.get_all_by_label("reset").min_by_key(|n| (n.rect().center().y - y).abs() as i32).unwrap().click();
    h.run_steps(2);
    assert!(roll(&h, "contrast").is_none());
    assert!(roll(&h, "crop").is_some());
    settle(&mut h);

    // Frame 1: a little dust, its own exposure moved.
    h.state_mut().frames[0].dirt = Some(plenka_roll::convert::Dirt::Infrared(0.01));
    h.state_mut().selected = Some(0);
    h.run_steps(2);
    h.get_by_label("Frame 1").click();
    h.run_steps(2);
    assert!(h.query_by_label_contains("clean the film").is_none());
    h.get_by_label_contains("dust: ");
    h.get_all(exposure()).last().unwrap().set_value_accesskit(-0.5);
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&1].get("exposure").and_then(|v| v.as_float()), Some(-0.5));
    settle(&mut h);
}

/// The frame view's buttons and keys: previous and next, N for the
/// negative, C to compare, Set as before, Fit, Escape; closed when no
/// frame is selected.
#[test]
fn the_frame_view_s_buttons_and_keys() {
    let d = synthetic_roll("view-keys", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().selected = Some(1);
    h.state_mut().view.open = true;
    h.run_steps(2);
    h.get_by_label("‹").click();
    h.run_steps(2);
    assert_eq!(h.state().selected, Some(0));
    h.get_by_label("›").click();
    h.run_steps(2);
    assert_eq!(h.state().selected, Some(1));
    h.key_press(egui::Key::N);
    h.run_steps(2);
    assert!(h.state().view.look.scan);
    h.key_press(egui::Key::N);
    h.run_steps(2);
    assert!(!h.state().view.look.scan);
    h.key_press(egui::Key::C);
    h.run_steps(2);
    assert!(h.state().view.compare);
    settle(&mut h);
    h.get_by_label("Set as before").click();
    h.get_by_label("Fit").click();
    h.run_steps(2);
    h.key_press(egui::Key::C);
    h.run_steps(2);
    assert!(!h.state().view.compare);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().view.open);
    h.state_mut().view.open = true;
    h.state_mut().selected = None;
    h.run_steps(2);
    assert!(!h.state().view.open);
    settle(&mut h);
}

/// An export stopped: told as failed, in the report too; the report keeps
/// its last 500 lines; dust counted in specks.
#[test]
fn an_export_stopped_and_a_long_report() {
    let d = synthetic_roll("export-stopped", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    // An export under way (set here: a small roll is exported before Stop
    // could be clicked), stopped, then told it failed.
    let cancel = Arc::new(AtomicBool::new(false));
    h.state_mut().export = Some(Export { cancel: cancel.clone(), scans: Vec::new(), pass: Pass::Render, at: 1, count: 3, done: None });
    h.run_steps(2);
    h.get_by_label("Stop").click();
    h.run_steps(2);
    assert!(cancel.load(Ordering::Relaxed));
    h.state().work.tx.send(Msg::ExportDone(Err(plenka_roll::progress::Cancelled.to_string()))).unwrap();
    h.run_steps(2);
    let done = h.state().export.as_ref().and_then(|e| e.done.clone());
    assert!(matches!(done, Some(Err(_))), "{done:?}");
    h.run_steps(2);
    h.get_by_label("export failed (see the report)").click();
    h.run_steps(2);
    assert!(h.state().report);
    h.state_mut().report = false;
    assert!(h.state().log.iter().any(|l| l.starts_with("export: ")), "{:?}", h.state().log);
    // Stopped: no error in the banner. Failed: there until dismissed.
    assert!(h.state().errors.is_empty());
    h.state().work.tx.send(Msg::ExportDone(Err("No space left on device".into()))).unwrap();
    h.run_steps(2);
    h.get_by_label("Error: export: No space left on device");
    h.get_by_label("Report").click();
    h.run_steps(2);
    h.get_by_label_contains("1 error)");
    h.get_by_label("Dismiss").click();
    h.run_steps(2);
    assert!(h.query_by_label_contains("Error: ").is_none() && h.state().errors.is_empty());
    assert!(h.state().log.iter().any(|l| l == "export: No space left on device"));

    for i in 0..600 {
        h.state().work.tx.send(Msg::Line(format!("line {i}"))).unwrap();
    }
    h.run_steps(2);
    assert_eq!((h.state().log.len(), h.state().log.last().map(String::as_str)), (500, Some("line 599")));

    h.state_mut().frames[0].dirt = Some(plenka_roll::convert::Dirt::Specks(3.0));
    h.state_mut().selected = Some(0);
    h.run_steps(2);
    h.get_by_label("Frame 1").click();
    h.run_steps(2);
    h.get_by_label_contains("dust specks per cm²");
    settle(&mut h);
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
    // H the histogram, Tab the side panel, B the filmstrip in the frame view.
    let hidden = h.state().hide_histogram;
    press(&mut h, egui::Modifiers::NONE, egui::Key::H);
    assert_eq!(h.state().hide_histogram, !hidden);
    press(&mut h, egui::Modifiers::NONE, egui::Key::H);
    press(&mut h, egui::Modifiers::NONE, egui::Key::Tab);
    assert!(h.state().hide_panel && h.query_by_label("Settings").is_none());
    press(&mut h, egui::Modifiers::NONE, egui::Key::Tab);
    assert!(!h.state().hide_panel);
    press(&mut h, egui::Modifiers::NONE, egui::Key::Enter);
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

/// Step until the ring's six variants are rendered.
fn ring_rendered(h: &mut Harness<'_, App>) {
    wait(h, "the ring's variants", |a| a.view.ring.ready());
    h.step();
}

/// The ring-around: a click on a variant takes its color, the roll's or
/// the frame's, and the ring goes on around it.
#[test]
fn the_ring_takes_the_color_clicked() {
    let d = synthetic_roll("ring", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().view.open = true;
    settle(&mut h);
    h.get_by_label("Ring").click();
    h.run_steps(2);
    assert!(h.state().view.ring.open);
    ring_rendered(&mut h);
    h.get_by_role_and_label(Role::Button, "Bluer").click();
    h.run_steps(2);
    // The roll's, the brightness kept.
    assert_eq!(h.state().settings.roll.get("balance").and_then(|v| v.as_str()), Some("-0.01,-0.01,0.09"));
    assert!(!h.state().settings.frames.contains_key(&2));
    settle(&mut h);
    ring_rendered(&mut h);
    // Its opposite takes it back: no balance left to write.
    h.get_by_role_and_label(Role::Button, "Yellower").click();
    h.run_steps(2);
    assert!(!h.state().settings.roll.contains_key("balance"), "{:?}", h.state().settings.roll);
    settle(&mut h);
    // The frame's own, when its settings are edited.
    h.state_mut().panel.target = Target::Frame;
    ring_rendered(&mut h);
    h.get_by_label("0.2").click();
    h.run_steps(2);
    ring_rendered(&mut h);
    h.get_by_role_and_label(Role::Button, "Redder").click();
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&2].get("balance").and_then(|v| v.as_str()), Some("0.16,-0.04,-0.04"));
    assert!(!h.state().settings.roll.contains_key("balance"));
    settle(&mut h);
    h.state_mut().save();
    let file = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
    assert_eq!(file.frames[&2].get("balance").and_then(|v| v.as_str()), Some("0.16,-0.04,-0.04"));
    // G closes it.
    h.key_press(egui::Key::G);
    h.run_steps(2);
    assert!(!h.state().view.ring.open);
}

/// A frame scanned out of focus is marked soft; the others are not.
#[test]
fn a_blurred_frame_is_soft() {
    let d = synthetic_roll("soft", 4);
    // Frame 2 blurred: a 5 x 5 box, three times.
    let path = d.join("r-02.tiff");
    let mut img = plenka_roll::tiff::read(&path).unwrap();
    let (w, h) = (img.width as usize, img.height as usize);
    let at = |data: &[u8], i: usize| u16::from_le_bytes([data[2 * i], data[2 * i + 1]]) as f32;
    for _ in 0..3 {
        let src = img.data.clone();
        for y in 2..h - 2 {
            for x in 2..w - 2 {
                for c in 0..3 {
                    let sum: f32 = (0..25).map(|k| at(&src, ((y + k / 5 - 2) * w + x + k % 5 - 2) * 3 + c)).sum();
                    let v = (sum / 25.0).round() as u16;
                    img.data[2 * ((y * w + x) * 3 + c)..][..2].copy_from_slice(&v.to_le_bytes());
                }
            }
        }
    }
    plenka_roll::tiff::write(std::fs::File::create(&path).unwrap(), &img).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let a = h.state();
    let median = a.focus_median();
    let shares: Vec<f32> = (0..4).map(|i| a.focus_of(i, median).expect("measured").1).collect();
    assert!(shares[1] < SOFT, "{shares:?}");
    assert!(shares.iter().enumerate().all(|(i, s)| i == 1 || *s >= SOFT), "{shares:?}");
    // Said in the frame's settings.
    h.state_mut().select(1);
    h.state_mut().panel.target = Target::Frame;
    h.run_steps(2);
    assert!(h.query_all(By::new().label_contains("soft, or little detail")).count() == 1);
}

/// The ring in tone: a click moves the exposure and the contrast, the
/// roll's (its automatic exposure then set) or the frame's.
#[test]
fn the_tone_ring_takes_exposure_and_contrast() {
    let d = synthetic_roll("tone-ring", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().view.open = true;
    h.state_mut().view.ring.open = true;
    h.state_mut().view.ring.mode = ring::Mode::Tone;
    settle(&mut h);
    ring_rendered(&mut h);
    let value = |h: &Harness<'_, App>, frame: Option<usize>, key: &str| h.state().number(frame, key).unwrap().0;
    let (e, c) = (value(&h, None, "exposure"), value(&h, None, "contrast"));
    assert!(!h.state().settings.roll.contains_key("exposure"), "automatic");
    h.get_by_role_and_label(Role::Button, "Lighter, more contrast").click();
    h.run_steps(2);
    let float = |t: &toml::Table, key: &str| t.get(key).and_then(|v| v.as_float()).map(|v| v as f32);
    let roll = &h.state().settings.roll;
    assert_eq!(float(roll, "exposure"), Some(round(e + 0.2) as f32));
    assert_eq!(float(roll, "contrast"), Some(round(c + 0.2) as f32));
    assert!(!h.state().settings.frames.contains_key(&2));
    settle(&mut h);
    // The frame's own: only its exposure, as Darker leaves the contrast.
    h.state_mut().panel.target = Target::Frame;
    ring_rendered(&mut h);
    let e2 = value(&h, Some(1), "exposure");
    h.get_by_role_and_label(Role::Button, "Darker").click();
    h.run_steps(2);
    let own = &h.state().settings.frames[&2];
    assert_eq!(float(own, "exposure"), Some(round(e2 - 0.2) as f32));
    assert!(!own.contains_key("contrast"), "{own:?}");
    settle(&mut h);
    ring_rendered(&mut h);
    assert!((value(&h, Some(1), "exposure") - (e2 - 0.2)).abs() < 1e-3);
}

/// Where the slow filters run, in words: the filters the card runs faster,
/// or none.
#[test]
fn the_graphics_card_says_what_it_runs() {
    use crate::accel::State;
    assert_eq!(gpu_state_text(&State::On("Card".into(), vec!["guided", "deblur"])), "In use: Card (grain, deblur)");
    assert_eq!(gpu_state_text(&State::On("Card".into(), Vec::new())), "Card: not faster than the processor here, which works");
    assert_eq!(gpu_state_text(&State::Off), "The processor works");
}

/// Cropping (K) asked as the roll opens, before the frame view ever drew a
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
    h.key_press(egui::Key::K);
    h.run_steps(1);
    assert!(h.state().view.open && h.state().view.cropping && h.state().view.detail.is_none());
    wait(&mut h, "the whole scan for the crop", |a| a.view.detail.as_ref().is_some_and(|d| d.whole && d.index == 0));
    settle(&mut h);
}
