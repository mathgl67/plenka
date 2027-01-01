// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The frame view: its render, its zoom, before and after, the ring.

use super::*;
use crate::app::views::Tool;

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
    h.get_by_label("Sheet").click();
    h.run_steps(2);
    assert!(!h.state().view.open);
    settle(&mut h);
    assert!(h.state().frames.iter().all(|f| f.shown >= now[2]), "the others rendered");
}

/// Before and after: the frame as it was before the first change since
/// it was shown, kept through the next changes; Compare from here takes the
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
    h.get_by_label("Before/after").click();
    h.run_steps(2);
    assert!(h.state().view.has(Tool::Compare));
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
    assert_eq!(now.span.full.x, b.span.full.y);
    in_menu(&mut h, "Show", "Compare from here");
    let (before, now) = gens(&h);
    assert_eq!(before.map(|b| b.1), now);
    h.get_by_label("›").click();
    h.run_steps(2);
    assert!(h.state().view.before.is_none() && h.state().view.has(Tool::Compare));
    h.get_by_label("Sheet").click();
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
    go(&mut h, Step::Scan);
    h.run_steps(2);
    h.state_mut().scan.set_folder(Some(&scan));
    let a = h.state().scan.args(&scan.join("x").display().to_string()).unwrap();
    let req = plenka_roll::scanning::preview_request(&a);
    let p = req.to_parameters(&v850_identity()).unwrap();
    let script = std::sync::Mutex::new(Some(scan_image_script(&req, &crate::testroll::holder_image(0, 0, p.width, p.height).data, 1 << 16)));
    h.state_mut().scan.opener = Arc::new(move |_, _| {
        let script = script.lock().unwrap().take().expect("one preview");
        Ok(plenka_roll::scanning::Session { scanner: Box::new(plenka_drivers::esci::Esci::new(MockTransport::new(script))), model: None, id: "04b8:0151@1".into() })
    });
    h.run_steps(2);
    h.get(By::new().role(Role::Button).label("Preview")).click();
    wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
    assert!(h.state().scan.previewed(), "{:?}", h.state().scan.status);
    zoomed(&mut h, &|a| a.scan.zoom().scale);
}

/// The frame view's buttons and keys: previous and next, N for the
/// negative, C to compare, Compare from here, Fit, Escape; closed when no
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
    h.key_press(egui::Key::A);
    h.run_steps(2);
    assert!(h.state().view.has(Tool::Compare));
    settle(&mut h);
    in_menu(&mut h, "Show", "Compare from here");
    h.get_by_label("Fit").click();
    h.run_steps(2);
    h.key_press(egui::Key::A);
    h.run_steps(2);
    assert!(!h.state().view.has(Tool::Compare));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().view.open);
    h.state_mut().view.open = true;
    h.state_mut().selected = None;
    h.run_steps(2);
    assert!(!h.state().view.open);
    settle(&mut h);
}

/// The ring-around: a click on a variant takes its color, the frame's
/// alone, and the ring goes on around it.
#[test]
fn the_ring_takes_the_color_clicked() {
    let d = synthetic_roll("ring", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().view.open = true;
    go(&mut h, Step::Frame);
    settle(&mut h);
    h.get_by_label("Variants").click();
    h.run_steps(2);
    assert!(h.state().view.has(Tool::Ring));
    ring_rendered(&mut h);
    h.get_by_role_and_label(Role::Button, "Bluer").click();
    h.run_steps(2);
    // The frame's alone, the brightness kept.
    assert_eq!(h.state().settings.frames[&2].get("balance").and_then(|v| v.as_str()), Some("-0.01,-0.01,0.09"));
    assert!(!h.state().settings.roll.contains_key("balance"));
    settle(&mut h);
    ring_rendered(&mut h);
    // Its opposite takes it back.
    h.get_by_role_and_label(Role::Button, "Yellower").click();
    h.run_steps(2);
    assert_eq!(h.state().settings.frames[&2].get("balance").and_then(|v| v.as_str()), Some("0,0,0"));
    settle(&mut h);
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
    assert!(!h.state().view.has(Tool::Ring));
}

/// The ring in tone: a click moves the exposure and the contrast of
/// the frame alone.
#[test]
fn the_tone_ring_takes_exposure_and_contrast() {
    let d = synthetic_roll("tone-ring", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().view.open = true;
    h.state_mut().view.tool = Tool::Ring;
    h.state_mut().view.ring.mode = ring::Mode::Tone;
    settle(&mut h);
    ring_rendered(&mut h);
    let value = |h: &Harness<'_, App>, frame: Option<usize>, key: &str| h.state().number(frame, key).unwrap().0;
    let (e, c) = (value(&h, Some(1), "exposure"), value(&h, None, "contrast"));
    assert!(!h.state().settings.roll.contains_key("exposure"), "automatic");
    h.get_by_role_and_label(Role::Button, "Lighter, more contrast").click();
    h.run_steps(2);
    let float = |t: &toml::Table, key: &str| t.get(key).and_then(|v| v.as_float()).map(|v| v as f32);
    let own = &h.state().settings.frames[&2];
    assert_eq!(float(own, "exposure"), Some(round(e + 0.2) as f32));
    assert_eq!(float(own, "contrast"), Some(round(c + 0.2) as f32));
    assert!(!h.state().settings.roll.contains_key("exposure"));
    h.state_mut().reset_frames(&[1]);
    settle(&mut h);
    // Only its exposure, as Darker leaves the contrast.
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

/// On black and white the ring is in tone, where alone it changes
/// something; the mode chosen on color comes back with a color roll.
#[test]
fn the_ring_of_black_and_white_is_in_tone() {
    let (bw, color) = (bw_roll("bw-ring", 2), synthetic_roll("bw-ring-color", 1));
    let mut h = harness(bw.clone(), false);
    settle(&mut h);
    let open = |h: &mut Harness<'_, App>| {
        h.state_mut().select(0);
        h.state_mut().open_view();
        settle(h);
        h.key_press(egui::Key::G);
        h.run_steps(2);
        assert!(h.state().view.has(Tool::Ring));
        ring_rendered(h);
    };
    open(&mut h);
    assert_eq!((h.state().ring_mode(), h.state().view.ring.mode), (ring::Mode::Tone, ring::Mode::Color));
    for (name, _, _) in ring::TONES {
        h.get_by_role_and_label(Role::Button, name);
    }
    assert!(h.query_by_label("Color").is_none() && h.query_by_label("Bluer").is_none());
    // The tone's step, and a click that never writes a balance.
    h.get_by_label("0.4").click();
    h.run_steps(2);
    ring_rendered(&mut h);
    let e = h.state().number(Some(0), "exposure").unwrap().0;
    h.get_by_role_and_label(Role::Button, "Darker").click();
    h.run_steps(2);
    let own = &h.state().settings.frames[&1];
    assert_eq!(own.get("exposure").and_then(|v| v.as_float()).map(|v| v as f32), Some(round(e - 0.4) as f32));
    assert!(!own.contains_key("balance") && !h.state().settings.roll.contains_key("balance"), "{own:?}");
    settle(&mut h);
    ring_rendered(&mut h);
    // A color roll: its own mode again, both offered.
    let ctx = h.ctx.clone();
    h.state_mut().open(&ctx, &color);
    settle(&mut h);
    h.state_mut().view.tool = Tool::None;
    open(&mut h);
    assert_eq!(h.state().ring_mode(), ring::Mode::Color);
    h.get_by_role_and_label(Role::Button, "Bluer");
    // The bar's, left of the settings' section of that name.
    h.get_all_by_label("Tone").min_by(|a, b| a.rect().left().total_cmp(&b.rect().left())).unwrap().click();
    h.run_steps(2);
    ring_rendered(&mut h);
    assert_eq!(h.state().ring_mode(), ring::Mode::Tone);
    settle(&mut h);
}

/// The Negative view shows the scan as measured last: not the picture made
/// before the frame was measured again.
#[test]
fn the_negative_view_follows_the_measuring() {
    let d = synthetic_roll("negative-again", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    h.run_steps(2);
    h.get_by_label("Negative").click();
    h.run_steps(2);
    let texture = |h: &Harness<'_, App>| h.state().view.scan_texture.as_ref().expect("the scan shown").2.id();
    let before = texture(&h);
    h.run_steps(2);
    assert_eq!(texture(&h), before, "kept while the frame is the same");
    let ctx = h.ctx.clone();
    h.state_mut().recompute(&ctx);
    wait(&mut h, "the frame measured again", |a| a.measuring() == 0 && a.work.analysis.is_some() && !a.busy());
    h.run_steps(2);
    assert!(h.state().view.look.scan);
    assert_ne!(texture(&h), before);
}

/// Compare keeps the frame before a setting that is measured again too.
#[test]
fn compare_has_the_frame_before_a_crop() {
    let d = synthetic_roll("compare-crop", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    settle(&mut h);
    assert!(h.state().view.before.is_none());
    h.state_mut().set(Some(1), "angle", Some(toml::Value::Float(2.0)));
    h.state_mut().setting_changed("angle", Some(0));
    assert!(h.state().view.before.is_some());
    settle(&mut h);
}

/// A held: the frame before the changes alone, until released, the tool in
/// hand kept; tapped: before and after side by side.
#[test]
fn the_key_of_compare_held_shows_the_frame_before() {
    let d = synthetic_roll("peek", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    settle(&mut h);
    h.key_press(egui::Key::M);
    h.key_press(egui::Key::M);
    h.key_press(egui::Key::ArrowUp);
    h.run_steps(2);
    settle(&mut h);
    assert!(h.state().view.before.is_some());
    h.key_press(egui::Key::M);
    h.run_steps(2);
    h.key_down(egui::Key::A);
    h.run_steps(1);
    assert!(!h.state().view.peek);
    std::thread::sleep(views::HELD_AFTER);
    h.run_steps(2);
    assert!(h.state().view.peek && h.state().masking());
    h.get_by_label("Before/after");
    h.key_up(egui::Key::A);
    h.run_steps(2);
    let v = &h.state().view;
    assert!(!v.peek && !v.has(Tool::Compare) && h.state().masking());
    h.key_press(egui::Key::A);
    h.run_steps(2);
    assert!(h.state().view.has(Tool::Compare) && !h.state().masking());
    settle(&mut h);
}

/// In the smallest window every step and tool is seen, in its column left of
/// the picture, and the whole bar over it; cropping
/// leaves the picture's room as it was.
#[test]
fn the_tools_fit_in_a_small_window() {
    let dir = synthetic_roll("small-tools", 2);
    let mut h = harness_sized(dir.to_path_buf(), false, egui::vec2(960.0, 600.0));
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().view.open = true;
    settle(&mut h);
    let bar = h.get_by_label("Show").rect();
    let (fit, full) = (h.get_by_label("Fit").rect(), h.get_by_label("100%").rect());
    assert!((fit.center().y - full.center().y).abs() < 1.0, "together: {fit:?} {full:?}");
    assert!(bar.right() < 960.0 && bar.bottom() < h.get_by_label("Histogram").rect().top(), "{bar:?}");
    for name in ["Crop", "Masks", "Retouch", "Variants", "Print", "Scan", "Sheet", "Frame", "Info", "Export"] {
        let r = h.get(By::new().role(Role::Button).label(name)).rect();
        assert!(r.right() < 100.0 && r.bottom() < h.get_by_label("?").rect().top(), "{name}: {r:?}");
    }
    let top = |h: &Harness<'_, App>| h.get(By::new().role(Role::Button).label("Crop")).rect().top();
    let before = top(&h);
    h.key_press(egui::Key::C);
    settle(&mut h);
    assert!(h.state().view.has(Tool::Crop) && top(&h) == before);
    h.get(By::new().role(Role::ComboBox).label("Ratio"));
}

/// J, the bar's button and the histogram's corners show where the positive
/// is clipped, over whatever render shows it; the values under the pointer
/// are those of the place, turned or not.
#[test]
fn clipping_and_values_are_told_over_the_picture() {
    let d = synthetic_roll("clipping", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().set(None, "exposure", Some(toml::Value::Float(3.0)));
    h.state_mut().set(None, "shoulder", Some(toml::Value::Float(1.0)));
    h.state_mut().changed(None);
    h.state_mut().select(1);
    h.state_mut().view.open = true;
    settle(&mut h);
    let marks = |h: &Harness<'_, App>| h.state().on_screen(1).and_then(|d| d.clips).map(|c| c.iter().map(|l| l.len()).sum::<usize>());
    assert_eq!(marks(&h), None);
    h.key_press(egui::Key::J);
    h.run_steps(2);
    settle(&mut h);
    assert!(h.state().view.clipping && marks(&h).is_some_and(|n| n > 0), "{:?}", marks(&h));
    assert!(h.state().view.detail.as_ref().unwrap().clips.is_some());
    // Kept through a change, on the preview that comes first too.
    h.state_mut().set(None, "exposure", Some(toml::Value::Float(2.9)));
    h.state_mut().changed(None);
    settle(&mut h);
    assert!(marks(&h).is_some_and(|n| n > 0));
    h.get_by_label("Show").click();
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("Clipping (J)")).click();
    h.run_steps(2);
    // Open until left.
    h.get(By::new().role(Role::CheckBox).label("Clipping (J)"));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state().view.open);
    h.run_steps(2);
    assert_eq!((h.state().view.clipping, marks(&h)), (false, None));
    // The histogram's right corner.
    let at = h.get_by_label("Histogram").rect().right_bottom() - egui::vec2(5.0, 5.0);
    for pressed in [true, false] {
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(1);
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
    }
    h.run_steps(2);
    assert!(h.state().view.clipping);
    settle(&mut h);

    let read = |h: &Harness<'_, App>, o: work::Orient, x: f32| h.state().readout(1, o, (x, 0.5)).expect("measured");
    let o = h.state().frames[1].orient;
    let (left, right) = (read(&h, o, 0.1), read(&h, o, 0.9));
    assert!(left.starts_with("R ") && left.contains("density") && left != right, "{left} {right}");
    // Turned a half turn: the other side's density, no value until the
    // preview is turned too.
    let turned = work::Orient { quarters: (o.quarters + 2) % 4, ..o };
    let half = read(&h, turned, 0.1);
    assert!(half.starts_with("density") && right.ends_with(&half), "{half} {right}");
}

/// D shows what the infrared cleaning repairs, where it is on the picture;
/// nothing to show without an infrared pass.
#[test]
fn the_defects_found_are_shown() {
    use plenka_drivers::esci::job::{ColorFormat, Image};
    let d = synthetic_roll("defects", 2);
    // An infrared pass for the first: a speck in the lower right quarter.
    let ir: Vec<u8> = (0..200 * 300u32).flat_map(|k| if (225..228).contains(&(k % 300)) && (150..153).contains(&(k / 300)) { 6000u16 } else { 58000 }.to_le_bytes()).collect();
    let ir = Image { width: 300, height: 200, color: ColorFormat::Gray16, resolution: 2400, data: ir };
    plenka_roll::tiff::write(std::fs::File::create(d.join("r-01-ir.tiff")).unwrap(), &ir).unwrap();
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    settle(&mut h);
    assert!(h.state().has_defects(0) && !h.state().has_defects(1));
    h.key_press(egui::Key::D);
    h.run_steps(2);
    wait(&mut h, "the defects", |a| a.view.defects.shown.is_some());
    let shown = h.state().view.defects.shown.clone().unwrap();
    assert_eq!((shown.width, shown.height, shown.levels[0].len()), (300, 200, 1));
    // The threshold raised: found again.
    let before = shown.generation;
    h.state_mut().set(None, "ice-threshold", Some(toml::Value::Float(0.2)));
    h.state_mut().setting_changed("ice-threshold", None);
    settle(&mut h);
    wait(&mut h, "the defects again", |a| a.view.defects.shown.as_ref().is_some_and(|d| d.generation > before));
    // The other frame has none.
    h.key_press(egui::Key::ArrowRight);
    settle(&mut h);
    let ctx = h.ctx.clone();
    assert!(h.state_mut().defects_shown(&ctx, 1).is_none());
    h.key_press(egui::Key::ArrowLeft);
    settle(&mut h);
    h.get_by_label("Show").click();
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("Dust (D)")).click();
    h.run_steps(2);
    assert!(!h.state().view.defects.on && h.state().view.defects.shown.is_none());
}

/// The sheet and the frame view from one another, by the column's buttons, at
/// the same place in both: the frame selected, else the last seen, else the
/// first.
#[test]
fn from_the_light_table_to_the_frame_view_and_back() {
    let d = synthetic_roll("places", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let go = |h: &mut Harness<'_, App>, to: &str| {
        let rect = h.get_by_label(to).rect();
        h.get_by_label(to).click();
        h.run_steps(2);
        assert_eq!(h.get_by_label(to).rect(), rect, "it does not move");
        (h.state().view.open, h.state().selected)
    };
    assert_eq!(go(&mut h, "Frame"), (true, Some(0)));
    assert_eq!(go(&mut h, "Sheet"), (false, Some(0)));
    h.state_mut().select(2);
    h.run_steps(2);
    assert_eq!(go(&mut h, "Frame"), (true, Some(2)));
    // Where one is already: nothing.
    assert_eq!(go(&mut h, "Frame"), (true, Some(2)));
    go(&mut h, "Sheet");
    h.state_mut().select_none();
    h.run_steps(2);
    assert_eq!(go(&mut h, "Frame"), (true, Some(2)));
    // Several selected stay so.
    go(&mut h, "Sheet");
    h.state_mut().select_all();
    h.run_steps(2);
    assert_eq!(go(&mut h, "Frame"), (true, Some(2)));
    assert_eq!(h.state().selection(), [0, 1, 2]);
}

/// From the Negative view, every tool goes back to the positive, by its button
/// or its key; what was behind comes back.
#[test]
fn the_tools_from_the_negative_view() {
    let d = synthetic_roll("tools-negative", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    h.run_steps(2);
    let tools = [("Crop", egui::Key::C, Tool::Crop), ("Masks", egui::Key::M, Tool::Masks), ("Retouch", egui::Key::S, Tool::Retouch), ("Print", egui::Key::T, Tool::Print), ("Variants", egui::Key::G, Tool::Ring), ("Before/after", egui::Key::A, Tool::Compare)];
    for (name, key, tool) in tools {
        for by_key in [false, true] {
            h.state_mut().view.tool = Tool::None;
            h.state_mut().view.look.scan = true;
            h.run_steps(2);
            if by_key {
                h.key_press(key);
            } else {
                h.get_by_label(name).click();
            }
            h.run_steps(3);
            assert_eq!((h.state().view.tool, h.state().view.look.scan), (tool, false), "{name}, {by_key}");
        }
    }
    // The ring in hand, the negative looked at: the ring again, not left.
    h.state_mut().view.tool = Tool::Ring;
    h.state_mut().view.look.scan = true;
    h.run_steps(2);
    h.key_press(egui::Key::G);
    h.run_steps(2);
    assert_eq!((h.state().view.tool, h.state().view.look.scan), (Tool::Ring, false));
}

/// Info and Export put the tool down, its work kept, and show every frame.
#[test]
fn another_step_puts_the_tool_down() {
    let d = synthetic_roll("tab-tool", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    h.run_steps(2);
    let circle = "circle,0.5,0.5,0.2,0.2,exposure=1";
    h.state_mut().set(Some(1), "zone", Some(toml::Value::Array(vec![circle.into()])));
    for key in [egui::Key::C, egui::Key::M, egui::Key::S, egui::Key::T] {
        for tab in ["Info", "Export"] {
            h.key_press(key);
            h.run_steps(2);
            assert!(h.state().on_frame_alone(), "{key:?}");
            h.get(By::new().role(Role::Button).label(tab)).click();
            h.run_steps(2);
            assert_eq!((h.state().view.tool, h.state().view.open), (Tool::None, false), "{key:?}, {tab}");
            go(&mut h, Step::Sheet);
        }
    }
    assert!(h.state().settings.frames[&1].contains_key("zone"));
    // By the steps' keys too.
    h.key_press(egui::Key::M);
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    h.run_steps(2);
    assert_eq!((h.state().view.tool, h.state().task), (Tool::None, Task::Export));
}

/// A frame large is turned, rejected and deleted from the bar, as on the
/// sheet: by icons, or a menu where there is no room; with a tool in hand it
/// is only turned.
#[test]
fn a_frame_large_has_the_sheet_s_actions() {
    for (width, menu) in [(1400.0, false), (960.0, true)] {
        let d = synthetic_roll("view-actions", 2);
        let mut h = harness_sized(d.clone(), false, egui::vec2(width, 700.0));
        settle(&mut h);
        h.state_mut().select(0);
        go(&mut h, Step::Frame);
        settle(&mut h);
        let n = h.state().frames[0].number;
        // In the menu, its key follows the name.
        let named = |name: &'static str| By::new().role(Role::Button).predicate(move |n| n.label().is_some_and(|l| l.starts_with(name)));
        let act = |h: &mut Harness<'_, App>, name: &'static str| {
            if menu {
                h.get_by_label("Actions").click();
                h.run_steps(3);
            }
            h.get(named(name)).click();
            h.run_steps(3);
        };
        act(&mut h, "Turn right");
        assert!(h.state().settings.frames[&n].contains_key("rotate"));
        act(&mut h, "Reject");
        assert!(h.state().rejected(0) && h.state().view.open);
        settle(&mut h);
        act(&mut h, "No longer rejected");
        assert!(!h.state().rejected(0));
        settle(&mut h);
        act(&mut h, "Delete…");
        assert_eq!(h.state().delete, [0]);
        h.state_mut().delete.clear();
        go(&mut h, Step::Tool(Tool::Crop));
        settle(&mut h);
        if menu {
            h.get_by_label("Actions").click();
            h.run_steps(3);
        }
        assert!(h.get(named("Delete…")).accesskit_node().is_disabled());
        assert!(!h.get(named("Turn right")).accesskit_node().is_disabled());
        settle(&mut h);
    }
}

/// The split between before and after is dragged, the image staying where it is.
#[test]
fn the_split_is_dragged() {
    let d = synthetic_roll("split", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().view.open = true;
    settle(&mut h);
    h.get_by_label("Before/after").click();
    h.run_steps(2);
    h.state_mut().set(None, "contrast", Some(toml::Value::Float(0.3)));
    h.state_mut().changed(None);
    settle(&mut h);
    let r = h.state().view.on_screen_at.expect("drawn");
    assert_eq!(h.state().view.split, 0.5);
    drag(&mut h, r.center(), egui::pos2(r.left() + r.width() * 0.25, r.center().y));
    assert!((h.state().view.split - 0.25).abs() < 0.02 && !h.state().view.splitting, "{}", h.state().view.split);
    assert_eq!(h.state().view.on_screen_at, Some(r));
}

/// A frame that cannot be rendered: told by its number, and not asked for again and again.
#[test]
fn a_render_that_fails_is_told() {
    let d = synthetic_roll("detail-failed", 2);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().view.open = true;
    settle(&mut h);
    let (generation, edge) = h.state().view.detail.as_ref().map(|d| (d.generation, d.edge)).unwrap();
    h.state().work.tx.send(Msg::Detail { index: 1, generation, edge, whole: false, result: Err("the scan is gone".into()) }).unwrap();
    h.run_steps(3);
    assert_eq!(h.state().errors, ["frame 2: the scan is gone"]);
    assert_eq!(h.state().view.failed, Some((1, generation, edge, false)));
    assert!(h.state().view.asked.is_none());
}

/// The render of the frame stopped from the Performance window: not asked again by itself, the
/// preview stays.
#[test]
fn the_render_of_a_frame_stopped() {
    let d = synthetic_roll("view-stopped", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    assert!(stepped_until(&mut h, |h| h.state().view.asked.is_some()), "a render asked");
    assert!(h.state().stoppable("view"));
    h.state_mut().stop_kind("view");
    assert!(h.state().view.asked.is_none() && h.state().view.failed.is_some());
    h.run_steps(10);
    assert!(h.state().view.asked.is_none() && h.state().frames[0].texture.is_some());
    // A change asks for another.
    h.state_mut().set(None, "contrast", Some(toml::Value::Float(0.2)));
    h.state_mut().changed(None);
    settle(&mut h);
    assert!(h.state().view.detail.is_some());
}

/// The background of the pictures, by its squares.
#[test]
fn the_background_is_chosen() {
    let d = synthetic_roll("backdrop", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(0);
    go(&mut h, Step::Frame);
    settle(&mut h);
    h.get_by_label("Show").click();
    h.run_steps(3);
    for name in ["Background: black", "Background: white", "Background: middle gray"] {
        let square = || By::new().role(Role::RadioButton).label(name);
        h.get(square()).click();
        h.run_steps(2);
        assert_eq!(h.get(square()).accesskit_node().toggled(), Some(egui::accesskit::Toggled::True), "{name}");
    }
    settle(&mut h);
}
