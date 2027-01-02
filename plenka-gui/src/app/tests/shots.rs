// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Pictures of the interface, for the guide and to look at (ignored).

use super::*;
use crate::app::views::Tool;
use crate::i18n::{set, t, tr, Lang};

/// The window as it is, in both languages, to `out`'s folders.
pub(super) fn shoot(h: &mut Harness<'_, App>, out: &Path, name: &str) {
    h.remove_cursor();
    // What a step before said, in one language.
    h.state_mut().toast = None;
    for (lang, folder) in [(Lang::En, "en"), (Lang::Fr, "fr")] {
        set(lang);
        h.run_steps(3);
        let img = h.render().expect("rendered");
        img.save(out.join(folder).join(format!("{name}.png"))).unwrap();
        // Nothing in it is wider than the panel at its narrowest.
        if name.starts_with("narrow") {
            let left = h.get_all(By::new().role(Role::Label).label(h.state().step().title())).next().expect("the title").rect().left();
            assert!(left > 640.0, "{folder}/{name}: the panel starts at {left}");
        }
    }
    // English again, by which the widgets are found.
    set(Lang::En);
    h.run_steps(2);
}

/// Pictures of the presets, as [`shots`] makes them: the menu, both windows.
/// Not with it in one run (the language is the program's).
#[test]
#[ignore]
fn pictures_of_presets() {
    let dir = synthetic_roll("preset-shots", 4);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/plenka-gui-shots");
    for lang in ["en", "fr"] {
        std::fs::create_dir_all(out.join(lang)).unwrap();
    }
    let mut h = harness(dir.to_path_buf(), true);
    settle(&mut h);
    let a = h.state_mut();
    a.presetting.window.path = Some(PathBuf::from("~/.config/plenka/presets.toml"));
    a.settings.roll = "contrast = 0.2\nclarity = 0.15\nexposure = 1.5\nsaturation = 0.1\ngrain = 0.3\ncurve = \"0.2:0.16,0.8:0.86\"\n".parse().unwrap();
    a.changed(None);
    settle(&mut h);
    let ctx = h.ctx.clone();
    for (theme, size, name) in [(egui::ThemePreference::Dark, egui::vec2(1400.0, 900.0), "dark"), (egui::ThemePreference::Light, egui::vec2(1400.0, 900.0), "light"), (egui::ThemePreference::Dark, egui::vec2(960.0, 600.0), "small")] {
        h.state_mut().set_theme(&ctx, theme);
        h.set_size(size);
        settle(&mut h);
        h.state_mut().draft_preset();
        h.state_mut().presetting.draft.as_mut().unwrap().name = "Portra".into();
        shoot(&mut h, &out, &format!("preset-save-{name}"));
        h.state_mut().presetting.draft = None;
        h.state_mut().presetting.window.open = true;
        h.run_steps(4);
        shoot(&mut h, &out, &format!("presets-{name}"));
        h.state_mut().presetting.window.open = false;
        h.run_steps(2);
        h.get(By::new().role(Role::Button).label("Presets")).click();
        h.run_steps(3);
        shoot(&mut h, &out, &format!("presets-menu-{name}"));
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        // The question about a file changed by hand.
        h.state_mut().by_hand.asked.push(crate::app::by_hand::File::Presets);
        shoot(&mut h, &out, &format!("by-hand-{name}"));
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
    }
    // On frames, the panel at its narrowest, with a curve of the user's.
    h.state_mut().select(0);
    h.state_mut().extend_to(2);
    h.run_steps(3);
    let edge = h.get_by_label("Histogram").rect().left() - 8.0;
    super::drag(&mut h, egui::pos2(edge, 300.0), egui::pos2(690.0, 300.0));
    settle(&mut h);
    shoot(&mut h, &out, "narrow-presets");
}

/// Pictures of the Print tool and of what counts in stops, as [`shots`] makes
/// them, on the black and white roll in `PLENKA_GUI_ROLL` (a copy) if given.
#[test]
#[ignore]
fn pictures_of_prints() {
    use crate::app::print::Vary;
    let synthetic = bw_roll("print-shots", 4);
    let dir = std::env::var_os("PLENKA_GUI_ROLL").map_or_else(|| synthetic.to_path_buf(), PathBuf::from);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/plenka-gui-shots");
    for lang in ["en", "fr"] {
        std::fs::create_dir_all(out.join(lang)).unwrap();
    }
    let mut h = harness(dir, true);
    settle(&mut h);
    let last = h.state().frames.len() - 1;
    h.state_mut().select(last);
    h.state_mut().open_view();
    settle(&mut h);
    // Toned, its two tints in the panel.
    h.state_mut().set(None, "toning", Some(toml::Value::String("sepia".into())));
    h.state_mut().changed(None);
    settle(&mut h);
    h.get_by_label("Toning").scroll_to_me();
    settle(&mut h);
    shoot(&mut h, &out, "toning");
    h.state_mut().set(None, "toning", None);
    h.state_mut().changed(None);
    settle(&mut h);
    let strip = |h: &mut Harness<'_, App>, vary, one, name: &str| {
        h.state_mut().view.print.one_place = one;
        h.state_mut().show_strip(Some(vary));
        h.run_steps(2);
        let start = std::time::Instant::now();
        wait(h, "the strip", |a| a.view.print.ready());
        eprintln!("{name}: {:.0?}", start.elapsed());
        shoot(h, &out, name);
    };
    let ctx = h.ctx.clone();
    for (theme, size, name) in [(egui::ThemePreference::Dark, egui::vec2(1400.0, 900.0), "dark"), (egui::ThemePreference::Light, egui::vec2(960.0, 600.0), "small")] {
        h.state_mut().set_theme(&ctx, theme);
        h.set_size(size);
        h.state_mut().open_print(true);
        settle(&mut h);
        shoot(&mut h, &out, &format!("print-{name}"));
        strip(&mut h, Vary::Exposure, false, &format!("print-exposures-{name}"));
        strip(&mut h, Vary::Grade, true, &format!("print-grades-{name}"));
        h.state_mut().stops.on = true;
        h.key_press(egui::Key::G);
        ring_rendered(&mut h);
        shoot(&mut h, &out, &format!("ring-stops-{name}"));
        h.key_press(egui::Key::M);
        h.run_steps(2);
        let n = h.state().frames[last].number;
        h.state_mut().set(Some(n), "zone", Some(toml::Value::Array(vec![toml::Value::String("circle:20,20,8,8;exposure=-0.8".into())])));
        h.state_mut().changed(Some(last));
        h.state_mut().view.zones.chosen = Some(0);
        settle(&mut h);
        shoot(&mut h, &out, &format!("masks-stops-{name}"));
        h.state_mut().set(Some(n), "zone", None);
        h.state_mut().changed(Some(last));
        settle(&mut h);
    }
    // The panel at its narrowest.
    h.key_press(egui::Key::T);
    h.run_steps(3);
    let edge = h.get_by_label("Histogram").rect().left() - 8.0;
    super::drag(&mut h, egui::pos2(edge, 300.0), egui::pos2(690.0, 300.0));
    settle(&mut h);
    strip(&mut h, Vary::Grade, false, "narrow-print");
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
    let shot = |h: &mut Harness<'_, App>, name: &str| shoot(h, &out, name);
    h.run_steps(3);
    shot(&mut h, "measuring");
    settle(&mut h);
    shot(&mut h, "light-table");
    // Several frames selected: the sheet, their settings, the export.
    h.state_mut().select(1);
    h.state_mut().extend_to(3);
    shot(&mut h, "selection");
    h.state_mut().task = Task::Export;
    shot(&mut h, "selection-export");
    h.state_mut().task = Task::Settings;
    h.state_mut().select(1);
    let as_opened = h.state().settings.roll.clone();
    h.state_mut().selected = Some(1);
    h.run_steps(2);
    go(&mut h, Step::Frame);
    h.run_steps(2);
    unfold(&mut h, &["Geometry", "Cleaning"]);
    h.state_mut().step_setting(Some(1), "exposure", 3.0);
    h.state_mut().changed(Some(1));
    h.run_steps(2);
    settle(&mut h);
    // Its own exposure in view, after the groups unfolded.
    h.get_by_role_and_label(Role::Slider, "Exposure").scroll_to_me();
    h.run_steps(30);
    shot(&mut h, "frame-settings");
    // Further down: the color, the geometry.
    h.get_all(By::new().role(Role::CheckBox).label("Mirror").include_labels()).next().unwrap().scroll_to_me();
    h.run_steps(30);
    assert!(h.state().panel.offset > 0.0, "scrolled");
    shot(&mut h, "frame-color");
    h.get_by_role_and_label(Role::Slider, "Exposure").scroll_to_me();
    h.run_steps(6);
    // Rejected frames, all shown.
    h.state_mut().reject_frames(&[3]);
    h.run_steps(4);
    shot(&mut h, "rejected-frames");
    h.state_mut().reject_frames(&[3]);
    h.state_mut().reject_frames(&[1]);
    h.run_steps(4);
    shot(&mut h, "rejected-large");
    h.state_mut().reject_frames(&[1]);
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
    h.get_by_label("Show").click();
    h.run_steps(4);
    shot(&mut h, "show-menu");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    h.state_mut().set(None, "contrast", Some(toml::Value::Float(0.6)));
    h.state_mut().changed(None);
    h.get_by_label("Before/after").click();
    settle(&mut h);
    shot(&mut h, "compare");
    h.state_mut().set(None, "contrast", as_opened.get("contrast").cloned());
    h.state_mut().changed(None);
    settle(&mut h);
    h.get(By::new().role(Role::Button).label("Variants")).click();
    ring_rendered(&mut h);
    shot(&mut h, "ring");
    h.state_mut().view.ring.mode = ring::Mode::Tone;
    ring_rendered(&mut h);
    shot(&mut h, "ring-tone");
    h.state_mut().view.ring.mode = ring::Mode::Color;
    h.get(By::new().role(Role::Button).label("Variants")).click();
    h.run_steps(2);
    // Masks: a gradient that darkens the top, a circle not set yet.
    h.key_press(egui::Key::M);
    h.run_steps(2);
    let (w, t) = {
        let s = h.state().shown_of(1, Default::default()).unwrap();
        ((s.size.0 * s.place.dx.0, s.size.1 * s.place.dy.1), s.place.origin)
    };
    let at = |x: f64, y: f64| format!("{:.2},{:.2}", t.0 + x * w.0, t.1 + y * w.1);
    let zone = |s: String| toml::Value::String(s);
    let gradient = zone(format!("gradient:{},{};exposure=-1.2;clarity=0.3", at(0.5, 0.1), at(0.5, 0.55)));
    let circle = zone(format!("circle:{},{:.2},{:.2}", at(0.35, 0.65), w.0 * 0.16, w.1 * 0.16));
    h.state_mut().set(Some(2), "zone", Some(toml::Value::Array(vec![gradient, circle])));
    h.state_mut().changed(Some(1));
    h.state_mut().view.zones.chosen = Some(1);
    settle(&mut h);
    shot(&mut h, "masks");
    h.state_mut().view.zones.chosen = Some(0);
    shot(&mut h, "masks-gradient");
    let brush = zone(format!("brush;paint={:.2},0.6,1:{} {} {}", w.1 * 0.12, at(0.2, 0.3), at(0.3, 0.45), at(0.25, 0.7)));
    h.state_mut().set(Some(2), "zone", Some(toml::Value::Array(vec![brush])));
    h.state_mut().changed(Some(1));
    h.run_steps(3);
    h.get_by_label("Paint").click();
    h.run_steps(2);
    settle(&mut h);
    shot(&mut h, "masks-brush");
    // The same, stopped at the picture's edges.
    h.state_mut().put_zone_down();
    h.state_mut().view.zones.tint = true;
    h.get_by_label("Grain and sharpness").click();
    h.run_steps(3);
    h.get_by_label("Follow the edges").click();
    h.get_by_label("Tones").click();
    settle(&mut h);
    shot(&mut h, "masks-follow");
    h.state_mut().view.zones.tint = false;
    h.state_mut().set(Some(2), "zone", None);
    h.state_mut().changed(Some(1));
    h.key_press(egui::Key::M);
    settle(&mut h);
    // Retouched: a speck, another, a hair, its source shown.
    h.key_press(egui::Key::S);
    h.run_steps(2);
    let size = w.1 * 0.03;
    let stroke = |s: String| toml::Value::String(format!("heal:{size:.2}:{s}"));
    let all = vec![stroke(at(0.3, 0.3)), stroke(at(0.7, 0.25)), stroke(format!("{} {} {};from={:.2},{:.2}", at(0.4, 0.5), at(0.5, 0.56), at(0.55, 0.7), w.0 * 0.12, -w.1 * 0.05))];
    h.state_mut().set(Some(2), "retouch", Some(toml::Value::Array(all)));
    h.state_mut().changed(Some(1));
    h.state_mut().view.retouch.chosen = Some(2);
    settle(&mut h);
    shot(&mut h, "retouch");
    h.state_mut().set(Some(2), "retouch", None);
    h.state_mut().changed(Some(1));
    h.key_press(egui::Key::S);
    settle(&mut h);
    // Cropped on the positive, square (6x6).
    h.get(By::new().role(Role::Button).label("Crop")).click();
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
    h.state_mut().view.crop.overlay = crate::app::crop::Overlay::Spiral;
    settle(&mut h);
    shot(&mut h, "crop-turned");
    h.state_mut().set_angle(i, 0.0);
    h.state_mut().view.crop.overlay = crate::app::crop::Overlay::Thirds;
    h.state_mut().selected = Some(1);
    h.get(By::new().role(Role::Button).label("Crop")).click();
    settle(&mut h);
    // A curve on the roll, and the pipette taken up for its black point.
    go(&mut h, Step::Sheet);
    h.state_mut().set(None, "curve", Some(toml::Value::String("0.25:0.18,0.75:0.84".into())));
    h.state_mut().changed(None);
    h.get_by_label("Graph").click();
    h.state_mut().start_pick(crate::app::views::Aim::Black, None);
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
    go(&mut h, Step::Frame);
    h.get_by_label("Negative").click();
    h.run_steps(2);
    shot(&mut h, "negative");
    h.get_by_label("Positive").click();
    h.get_by_label("Info").click();
    h.run_steps(2);
    settle(&mut h);
    // Those of a frame, then the roll's.
    shot(&mut h, "information-frame");
    h.state_mut().select_none();
    h.run_steps(3);
    shot(&mut h, "information");
    let earlier = RollFile::parse("camera = \"Pentax 645\"\nlenses = [\"SMC 75 mm f/2.8\", \"SMC 45 mm f/2.8\", \"SMC 150 mm f/3.5\"]", "t").unwrap();
    h.state_mut().known.learn(Path::new("/earlier"), &earlier);
    h.get(By::new().role(Role::TextInput).label("Lenses")).focus();
    h.run_steps(3);
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(3);
    shot(&mut h, "information-known");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    go(&mut h, Step::Sheet);
    h.state_mut().select(1);
    settle(&mut h);
    h.key_press(egui::Key::F1);
    h.run_steps(6);
    shot(&mut h, "help");
    h.state_mut().keys.filter = "mask".into();
    shot(&mut h, "help-found");
    h.key_press(egui::Key::F1);
    h.run_steps(2);
    // The Export tab, a contact sheet asked.
    go(&mut h, Step::Export);
    h.state_mut().set(None, "contact-sheet", Some(toml::Value::Boolean(true)));
    h.state_mut().resolve();
    h.run_steps(3);
    shot(&mut h, "export");
    // Ticked in French, the sheet is in French: the French guide's picture.
    h.state_mut().info.file.set_lang(plenka_roll::roll::Lang::Fr);
    shot(&mut h, "export-french");
    h.state_mut().info.file.set_lang(plenka_roll::roll::Lang::En);
    // Exported: what opens the folders and the sheet.
    let dir = h.state().dir.clone().unwrap();
    let scans = h.state().frames.iter().map(|f| f.path.clone()).collect();
    let made = Made { files: 7, folders: ["jpeg", "tiff"].map(|n| dir.join(n)).into(), contact: Some(dir.join("2026-06-contact.pdf")), began: None, took: std::time::Duration::from_secs(12) };
    h.state_mut().export = Some(Export { cancel: Default::default(), scans, pass: Pass::Render, at: 3, count: 3, made, done: Some(Ok(())) });
    h.run_steps(2);
    shot(&mut h, "exported");
    h.state_mut().export = None;
    h.run_steps(2);
    h.state_mut().set(None, "contact-sheet", None);
    h.state_mut().resolve();
    // The light theme, on the sheet.
    go(&mut h, Step::Sheet);
    h.state_mut().view.open = false;
    let ctx = h.ctx.clone();
    h.state_mut().set_theme(&ctx, egui::ThemePreference::Light);
    h.run_steps(2);
    shot(&mut h, "light-theme");
    // On black and on white.
    h.state_mut().backdrop = views::Backdrop::Black;
    shot(&mut h, "light-theme-on-black");
    h.state_mut().backdrop = views::Backdrop::White;
    shot(&mut h, "light-theme-on-white");
    h.state_mut().backdrop = views::Backdrop::Gray;
    h.state_mut().set_theme(&ctx, egui::ThemePreference::Dark);
    h.run_steps(2);
    // The export recipes' window (laid out over a few frames), as saved
    // in the user's configuration (nothing is changed here).
    h.state_mut().reciping.window.path = Some(PathBuf::from("~/.config/plenka/recipes.toml"));
    h.state_mut().reciping.window.open = true;
    h.run_steps(6);
    shot(&mut h, "recipes");
    // One that takes the roll's border, brought to a ratio.
    let (recipe, own) = (h.state().library.recipes.list[0].clone(), h.state().settings.roll.get("border").cloned());
    h.state_mut().set(None, "border", Some(toml::Value::String("Filed carrier".into())));
    h.state_mut().resolve();
    h.state_mut().library.recipes.list[0].ratio = Some((4.0, 5.0));
    h.run_steps(3);
    shot(&mut h, "recipes-border");
    h.state_mut().library.recipes.list[0].ratio = None;
    h.state_mut().reciping.window.open = false;
    // The borders' window, then the border around the frame.
    h.state_mut().bordering.path = Some(PathBuf::from("~/.config/plenka/borders.toml"));
    (h.state_mut().bordering.open, h.state_mut().bordering.shown) = (true, 3);
    h.run_steps(6);
    shot(&mut h, "borders");
    h.state_mut().bordering.open = false;
    h.state_mut().task = Task::Export;
    h.run_steps(3);
    shot(&mut h, "export-border");
    let was_open = h.state().view.open;
    h.state_mut().select(1);
    h.state_mut().open_view();
    settle(&mut h);
    shot(&mut h, "border-frame");
    h.state_mut().task = Task::Settings;
    h.state_mut().library.recipes.list[0] = recipe;
    h.state_mut().set(None, "border", own);
    h.state_mut().resolve();
    if !was_open {
        h.state_mut().close_view();
    }
    h.state_mut().reciping.window.open = true;
    settle(&mut h);
    // One renamed: the other rolls thought of.
    h.state_mut().reciping.gone = Some("jpeg".into());
    h.run_steps(2);
    shot(&mut h, "recipes-renamed");
    h.state_mut().reciping.gone = None;
    // The window closed during an export.
    h.state_mut().export = Some(Export { cancel: Default::default(), scans: Vec::new(), pass: Pass::Render, at: 1, count: 3, made: Default::default(), done: None });
    h.state_mut().quit = super::super::quit::Quit::Asked;
    h.run_steps(2);
    shot(&mut h, "quit");
    (h.state_mut().export, h.state_mut().quit) = (None, Default::default());
    h.run_steps(2);
    h.state_mut().reciping.window.open = false;
    h.run_steps(2);
    // A signature: its window, then over the frame.
    let small = plenka_roll::signatures::Signature { text: "© Jeanne Martin\n{film}".into(), size: 5.0, ..plenka_roll::signatures::Signature::new("small") };
    let proof = plenka_roll::signatures::Signature { text: "Proof".into(), tile: true, angle: -30.0, ..plenka_roll::signatures::Signature::new("proof") };
    let signatures = plenka_roll::signatures::Signatures { list: vec![small, proof], dir: PathBuf::new() };
    h.state_mut().signing.window.path = Some(PathBuf::from("~/.config/plenka/signatures.toml"));
    h.state_mut().library.signatures = signatures;
    h.state_mut().signing.window.open = true;
    h.run_steps(6);
    shot(&mut h, "signatures");
    h.state_mut().signing.window.shown = 1;
    h.run_steps(3);
    shot(&mut h, "signatures-tile");
    // A caption under the photograph.
    let sample = h.state().library.signatures.list[0].clone();
    h.state_mut().library.signatures.list[0] = plenka_roll::signatures::Signature { text: "{film}  ·  {location}".into(), size: 4.0, in_border: true, anchor: (0, 1), ..sample.clone() };
    h.state_mut().signing.window.shown = 0;
    h.run_steps(4);
    shot(&mut h, "signatures-border");
    h.state_mut().library.signatures.list[0] = sample;
    h.state_mut().signing.window.open = false;
    h.state_mut().library.recipes.list[0].signature = Some("small".into());
    h.state_mut().task = Task::Export;
    let was_open = h.state().view.open;
    h.state_mut().select(1);
    h.state_mut().open_view();
    settle(&mut h);
    shot(&mut h, "signature-frame");
    h.state_mut().task = Task::Settings;
    h.state_mut().library.recipes.list[0].signature = None;
    if !was_open {
        h.state_mut().close_view();
    }
    settle(&mut h);
    // The Performance window, on what this run timed.
    crate::keymap::run(crate::keymap::Act::Performance);
    h.run_steps(6);
    shot(&mut h, "performance");
    h.state_mut().perf.open = false;
    // Asked before the files beside the export's go to the trash.
    let roll_dir = h.state().dir.clone().unwrap();
    h.state_mut().others = Some((37..40).map(|n| roll_dir.join(format!("tiff/2026-06-{n}.tiff"))).collect());
    h.run_steps(4);
    shot(&mut h, "others");
    h.state_mut().others = None;
    // An error: the banner until dismissed, the report's title.
    h.state_mut().fail("export: tiff/2026-06-01.tiff: No space left on device (os error 28)".into());
    h.state_mut().fail("frame 3: r-03.tiff: not a little-endian TIFF".into());
    h.state_mut().frames[1].error = Some("r-02.tiff: not a little-endian TIFF".into());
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
    h.get_by_label("Preferences").click();
    h.run_steps(3);
    shot(&mut h, "preferences");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    // The largest interface.
    h.state_mut().size = 150;
    h.run_steps(6);
    shot(&mut h, "size-150");
    h.state_mut().size = 100;
    h.run_steps(6);
    // Scanning, on a scripted scanner: the holder's preview.
    use plenka_drivers::transport::mock::{scan_image_script, v850_identity, MockTransport};
    let tmp = plenka_roll::testutil::tmp_dir("gui-shots-scan");
    let preview = std::env::var_os("PLENKA_GUI_PREVIEW").map(PathBuf::from);
    go(&mut h, Step::Scan);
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
        Ok(plenka_roll::scanning::Session { scanner: Box::new(plenka_drivers::esci::Esci::new(MockTransport::new(script))), model: None, id: "04b8:0151@1".into() })
    });
    // The window laid out for the new folder before the click.
    h.run_steps(2);
    h.get(By::new().role(Role::Button).label("Preview")).click();
    wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
    h.state_mut().scan.selected = Some(1);
    h.run_steps(2);
    shot(&mut h, "scan");
    h.state_mut().scan.turn(1);
    h.run_steps(2);
    shot(&mut h, "scan-turned");
    h.state_mut().scan.turn(-1);
    // One moved up to be short, then another film: the preview out of date.
    let last = h.state().scan.areas.len() - 1;
    h.state_mut().scan.areas[last].3 *= 0.6;
    h.run_steps(2);
    shot(&mut h, "scan-doubt");
    let film = std::mem::replace(&mut h.state_mut().scan.film, crate::scan::Film::Slide);
    h.run_steps(2);
    shot(&mut h, "scan-stale");
    h.state_mut().scan.film = film;
    // Two scanners of a model, then the one chosen switched off.
    let id = |port: &str| format!("04b8:0151@{port}");
    let two = ["1.4", "2"].map(|p| plenka_roll::device::Connected { id: id(p), name: "Perfection V850 Pro".into(), can: plenka_roll::device::Can::ALL });
    let ctx = h.ctx.clone();
    for (n, port, name) in [(2, "2", "scan-two-scanners"), (1, "2", "scan-scanner-gone")] {
        let scan = &mut h.state_mut().scan;
        scan.device = Some(id(port));
        scan.receive(crate::work::Msg::Scanners(Ok(two[..n].to_vec())), &ctx).ok().unwrap();
        h.run_steps(2);
        shot(&mut h, name);
    }
    // The finest scan of an OpticFilm, without infrared.
    let film = plenka_roll::device::Connected { id: "07b3:1436@3".into(), name: "Plustek OpticFilm 135i".into(), can: plenka_roll::device::Can { glass: false, samples: false, infrared_to: 3600, resolutions: &[600, 1200, 3600, 7200], ejects: true, ..plenka_roll::device::Can::ALL } };
    let scan = &mut h.state_mut().scan;
    (scan.device, scan.resolution) = (None, 7200);
    scan.receive(crate::work::Msg::Scanners(Ok(vec![film])), &ctx).ok().unwrap();
    h.run_steps(2);
    shot(&mut h, "scan-finest");
    h.state_mut().scan.resolution = 2400;
    // A holder scanned without a preview.
    let canon = plenka_roll::device::Connected { id: "04a9:3042@3".into(), name: "Canon CanoScan FS4000US".into(), can: plenka_roll::device::Can { glass: false, samples: false, resolutions: &[500, 1000, 2000, 4000], pictures: true, ejects: true, ..plenka_roll::device::Can::ALL } };
    let scan = &mut h.state_mut().scan;
    scan.device = None;
    scan.receive(crate::work::Msg::Scanners(Ok(vec![canon])), &ctx).ok().unwrap();
    h.run_steps(2);
    h.get_by_label("Without a preview").click();
    h.run_steps(3);
    shot(&mut h, "scan-pictures");
    let scan = &mut h.state_mut().scan;
    scan.receive(crate::work::Msg::Scanners(Ok(Vec::new())), &ctx).ok().unwrap();
    h.set_size(egui::vec2(960.0, 600.0));
    settle(&mut h);
    shot(&mut h, "scan-small");
    // The smallest window, then the first start.
    h.state_mut().screen = Screen::Roll;
    h.set_size(egui::vec2(960.0, 600.0));
    settle(&mut h);
    shot(&mut h, "small");
    // The panel as narrow as it goes, then back.
    let edge = h.get_by_label("Histogram").rect().left() - 8.0;
    let drag = |h: &mut Harness<'_, App>, from: f32, to: f32| {
        h.hover_at(egui::pos2(from, 300.0));
        h.run_steps(2);
        h.drag_at(egui::pos2(from, 300.0));
        h.run_steps(2);
        h.hover_at(egui::pos2(to, 300.0));
        h.run_steps(2);
        h.drop_at(egui::pos2(to, 300.0));
        h.run_steps(4);
    };
    drag(&mut h, edge, 690.0);
    settle(&mut h);
    unfold(&mut h, &["Sharpness"]);
    shot(&mut h, "narrow");
    h.set_size(egui::vec2(960.0, 1500.0));
    settle(&mut h);
    shot(&mut h, "narrow-tall");
    h.set_size(egui::vec2(960.0, 600.0));
    settle(&mut h);
    for (tab, name) in [(Task::Information, "narrow-information"), (Task::Export, "narrow-export")] {
        h.state_mut().task = tab;
        h.run_steps(4);
        shot(&mut h, name);
    }
    h.state_mut().task = Task::Settings;
    h.state_mut().select(1);
    h.state_mut().open_view();
    for (tool, name) in [(Tool::Crop, "narrow-crop"), (Tool::Masks, "narrow-masks"), (Tool::Retouch, "narrow-retouch")] {
        h.state_mut().view.tool = tool;
        settle(&mut h);
        shot(&mut h, name);
    }
    h.state_mut().close_view();
    h.state_mut().select_none();
    h.run_steps(4);
    shot(&mut h, "narrow-roll");
    let narrow = h.get_by_label("Histogram").rect().left() - 8.0;
    drag(&mut h, narrow, edge);
    h.state_mut().screen = Screen::Scan;
    h.run_steps(4);
    let title = |h: &Harness<'_, App>| h.get_all(By::new().role(Role::Label).label("Scan")).next().unwrap().rect().left() - 8.0;
    let wide = title(&h);
    drag(&mut h, wide, 690.0);
    shot(&mut h, "narrow-scan");
    let narrow = title(&h);
    drag(&mut h, narrow, wide);
    h.state_mut().screen = Screen::Roll;
    h.run_steps(4);
    h.state_mut().help = true;
    shot(&mut h, "small-help");
    h.state_mut().help = false;
    h.state_mut().select(1);
    h.state_mut().open_view();
    settle(&mut h);
    h.state_mut().view.tool = Tool::Crop;
    settle(&mut h);
    shot(&mut h, "small-crop");
    // The two windows in the smallest one, and in the light theme.
    h.state_mut().view.tool = Tool::None;
    let one = |name: &str| plenka_roll::signatures::Signature { text: "© Jeanne Martin".into(), ..plenka_roll::signatures::Signature::new(name) };
    h.state_mut().library.signatures.list = ["small", "large"].map(one).to_vec();
    h.state_mut().library.recipes.list[1].signature = Some("small".into());
    h.state_mut().reciping.window.path = Some(PathBuf::from("~/.config/plenka/recipes.toml"));
    h.state_mut().reciping.window.open = true;
    h.run_steps(6);
    shot(&mut h, "small-recipes");
    h.state_mut().reciping.window.open = false;
    h.state_mut().bordering.open = true;
    h.run_steps(6);
    shot(&mut h, "small-borders");
    h.state_mut().bordering.open = false;
    h.state_mut().signing.window.path = Some(PathBuf::from("~/.config/plenka/signatures.toml"));
    h.state_mut().signing.window.open = true;
    h.run_steps(6);
    shot(&mut h, "small-signatures");
    let ctx = h.ctx.clone();
    h.state_mut().set_theme(&ctx, egui::ThemePreference::Light);
    h.set_size(egui::vec2(1400.0, 900.0));
    h.run_steps(6);
    shot(&mut h, "light-signatures");
    h.state_mut().signing.window.open = false;
    h.state_mut().reciping.window.open = true;
    h.run_steps(6);
    shot(&mut h, "light-recipes");
    h.state_mut().set_theme(&ctx, egui::ThemePreference::Dark);
    h.state_mut().reciping.window.open = false;
    h.state_mut().library.recipes.list[1].signature = None;
    h.state_mut().save_cover();
    let recent = h.state().dir.clone().expect("open");
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).wgpu().build_eframe(|cc| App::new(cc, None));
    shot(&mut h, "first-start");
    h.state_mut().recent = vec![recent.clone(), recent.parent().expect("a folder").to_path_buf()];
    shot(&mut h, "start");
    h.state_mut().rolls_in = recent.parent().map(Path::to_path_buf);
    h.get_by_label("New roll…").click();
    h.run_steps(3);
    h.state_mut().new_roll.as_mut().expect("asked").name = "2026-021".into();
    h.run_steps(2);
    shot(&mut h, "new-roll");
}

/// Pictures of the window that imports, as [`pictures_of_presets`]: a roll's
/// previews as a lab's files, one that gives no resolution, one that is no picture.
#[test]
#[ignore]
fn pictures_of_import() {
    let dir = std::env::var_os("PLENKA_GUI_ROLL").map(PathBuf::from);
    let made = synthetic_roll("import-shots", 5);
    let from = plenka_roll::testutil::tmp_dir("gui-import-shots");
    for (n, p) in plenka_roll::files::roll_scans(dir.as_deref().unwrap_or(&made)).into_iter().take(5) {
        let (img, _) = plenka_roll::import::Source::open(&p).unwrap().preview(900).unwrap();
        plenka_roll::output::write_tiff(&img, &from.join(format!("lab_{n:04}.tif"))).unwrap();
    }
    std::fs::write(from.join("notes.jpg"), "x").unwrap();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/plenka-gui-shots");
    for lang in ["en", "fr"] {
        std::fs::create_dir_all(out.join(lang)).unwrap();
    }
    let mut h = harness(made.to_path_buf(), true);
    settle(&mut h);
    let ctx = h.ctx.clone();
    h.state_mut().ask_import(&ctx, vec![from.to_path_buf()]);
    wait(&mut h, "the pictures", |a| a.importing.as_ref().is_some_and(|i| !i.looking()));
    shoot(&mut h, &out, "import");
    h.get_by_label("A new roll").click();
    h.run_steps(3);
    h.get_by_label("Positives").click();
    h.state_mut().importing.as_mut().unwrap().choose("135", "2026-022");
    shoot(&mut h, &out, "import-ready");
    h.state_mut().set_theme(&ctx, egui::ThemePreference::Light);
    h.set_size(egui::vec2(900.0, 640.0));
    h.run_steps(6);
    shoot(&mut h, &out, "import-small");
}

/// Pictures of the Scan screen with a camera: its folder to choose, ready, watched.
#[test]
#[ignore]
fn pictures_of_the_camera() {
    let card = plenka_roll::testutil::tmp_dir("gui-camera-shots");
    std::fs::write(card.join("DSC_0001.NEF"), "x").unwrap();
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/plenka-gui-shots");
    for lang in ["en", "fr"] {
        std::fs::create_dir_all(out.join(lang)).unwrap();
    }
    let made = synthetic_roll("camera-shots", 2);
    let mut h = harness(made.to_path_buf(), true);
    settle(&mut h);
    h.state_mut().screen = Screen::Scan;
    h.state_mut().scan.camera.chosen = true;
    let picture = card.join("p.tif");
    let data = vec![128; 540 * 360 * 3];
    let img = plenka_drivers::esci::job::Image { width: 540, height: 360, color: plenka_drivers::esci::job::ColorFormat::Rgb24, resolution: 300, data };
    plenka_roll::output::write_tiff(&img, &picture).unwrap();
    h.state_mut().scan.camera.connect = super::import::film_camera(&picture);
    std::fs::remove_file(&picture).unwrap();
    h.state_mut().scan.frame_size = "135".into();
    shoot(&mut h, &out, "camera-usb");
    h.get_by_label("Connect the camera").click();
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        h.step();
    }
    use plenka_roll::camera::{Found, Told};
    h.state_mut().scan.camera_told(Told::Levels { levels: super::import::levels(-2.1, false), test: true });
    h.state_mut().scan.camera_told(Told::Searched(Found::Sharp));
    shoot(&mut h, &out, "camera-driven");
    use plenka_roll::camera::{Compared, Tilt};
    h.state_mut().scan.camera_told(Told::Compared(Compared::Sides(Tilt { across: Some(3.2), down: Some(-0.4) })));
    h.state_mut().scan.camera_told(Told::Searched(Found::Sharp));
    shoot(&mut h, &out, "camera-not-parallel");
    h.state_mut().scan.camera_told(Told::Searching);
    shoot(&mut h, &out, "camera-searching");
    h.state_mut().scan.camera_told(Told::Searched(Found::Sharp));
    h.state_mut().scan.camera_told(Told::Exposed(plenka_roll::camera::Exposed::Dark(1.5)));
    shoot(&mut h, &out, "camera-too-dark");
    // Ready: both parts folded, a frame taken.
    h.state_mut().scan.camera_told(Told::Levels { levels: super::import::levels(-0.6, false), test: true });
    h.run_steps(3);
    h.get_by_label_contains("Take frame").click();
    wait(&mut h, "the picture", |a| a.frames.len() == 3 && a.frames[2].texture.is_some() && a.scan.last_taken().is_none());
    h.state_mut().scan.camera_told(Told::Levels { levels: super::import::levels(-0.6, false), test: false });
    shoot(&mut h, &out, "camera-taken");
    h.state_mut().scan.camera_told(Told::Levels { levels: super::import::levels(-0.1, false), test: false });
    h.state_mut().scan.camera_told(Told::Searched(Found::Lost));
    h.state_mut().scan.camera_told(Told::AtTheEnd);
    shoot(&mut h, &out, "camera-troubles");
    // One whose lens is not moved from here, then one without live view.
    use plenka_drivers::ptp::Abilities;
    for (live_view, name) in [(true, "camera-no-focus"), (false, "camera-no-view")] {
        let can = Abilities { live_view, ..Abilities::default() };
        h.state_mut().scan.camera_told(Told::State(plenka_roll::camera::State { model: "ILCE-6000".into(), battery: "67%".into(), mode: "M".into(), was: "M".into(), can, ..Default::default() }));
        shoot(&mut h, &out, name);
    }
    h.state_mut().scan.stop();
    wait(&mut h, "the end", |a| !a.scan.watching());
    h.state_mut().scan.camera.driven = false;
    h.state_mut().scan.frame_size = "auto".into();
    shoot(&mut h, &out, "camera");
    h.state_mut().scan.frame_size = "135".into();
    h.state_mut().scan.camera.folder = Some(card.to_path_buf());
    shoot(&mut h, &out, "camera-ready");
    h.get_by_label("Watch the folder").click();
    h.run_steps(5);
    shoot(&mut h, &out, "camera-watching");
    h.state_mut().scan.stop();
    wait(&mut h, "the end", |a| !a.scan.watching());
}

/// The guide's picture of the perspective: frame 1 of the roll in
/// `PLENKA_GUI_PERSPECTIVE` (written to: give a copy), put right by the
/// `perspective-lines` its plenka.toml gives, to
/// `target/plenka-gui-shots/{en,fr}/perspective.png`.
#[test]
#[ignore]
fn perspective_shot() {
    let Some(dir) = std::env::var_os("PLENKA_GUI_PERSPECTIVE").map(PathBuf::from) else { return };
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/plenka-gui-shots");
    let mut h = harness(dir, true);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    settle(&mut h);
    h.key_press(egui::Key::C);
    h.run_steps(2);
    h.state_mut().take_lines(true);
    let lines = h.state().lines_of(0);
    h.state_mut().set_lines(0, &lines);
    settle(&mut h);
    h.remove_cursor();
    h.state_mut().toast = None;
    for (lang, folder) in [(Lang::En, "en"), (Lang::Fr, "fr")] {
        std::fs::create_dir_all(out.join(folder)).unwrap();
        set(lang);
        h.run_steps(3);
        h.render().expect("rendered").save(out.join(folder).join("perspective.png")).unwrap();
    }
    set(Lang::En);
}

/// The clipping shown and the values under the pointer, on frame 1 of the
/// roll in `PLENKA_GUI_CLIPPING` (give a copy), then what its infrared
/// cleaning repairs, whole and at 100 %, to
/// `target/plenka-gui-shots/{en,fr}/{clipping,defects,defects-close}.png`,
/// and it rejected (`en/rejected.png`).
#[test]
#[ignore]
fn clipping_shot() {
    let Some(dir) = std::env::var_os("PLENKA_GUI_CLIPPING").map(PathBuf::from) else { return };
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/plenka-gui-shots");
    let mut h = harness(dir, true);
    settle(&mut h);
    h.state_mut().select(0);
    h.state_mut().open_view();
    settle(&mut h);
    h.key_press(egui::Key::J);
    h.run_steps(2);
    settle(&mut h);
    let at = h.state().view.on_screen_at.expect("drawn").center();
    for (lang, folder) in [(Lang::En, "en"), (Lang::Fr, "fr")] {
        std::fs::create_dir_all(out.join(folder)).unwrap();
        set(lang);
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(3);
        h.render().expect("rendered").save(out.join(folder).join("clipping.png")).unwrap();
    }
    set(Lang::En);
    h.key_press(egui::Key::J);
    h.key_press(egui::Key::D);
    h.run_steps(2);
    wait(&mut h, "the defects", |a| a.view.defects.shown.is_some());
    for name in ["defects", "defects-close"] {
        for (lang, folder) in [(Lang::En, "en"), (Lang::Fr, "fr")] {
            set(lang);
            h.run_steps(3);
            h.render().expect("rendered").save(out.join(folder).join(format!("{name}.png"))).unwrap();
        }
        set(Lang::En);
        h.key_press(egui::Key::Z);
        settle(&mut h);
    }
    // Rejected, as the sheet shows it.
    h.state_mut().close_view();
    h.state_mut().reject_frames(&[0]);
    h.run_steps(6);
    h.render().expect("rendered").save(out.join("en").join("rejected.png")).unwrap();
}

/// Each step in the smallest window and in a wide one.
#[test]
#[ignore]
fn pictures_of_a_frame_off_the_roll() {
    let d = bw_roll("off-shots", 5);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/plenka-gui-shots");
    for lang in ["en", "fr"] {
        std::fs::create_dir_all(out.join(lang)).unwrap();
    }
    let mut h = harness(d.to_path_buf(), true);
    settle(&mut h);
    h.set_size(egui::vec2(1100.0, 760.0));
    h.state_mut().set(Some(1), "contrast", Some(toml::Value::Float(0.2)));
    h.state_mut().setting_changed("contrast", Some(0));
    settle(&mut h);
    h.state_mut().count_frames(&[3, 4]);
    h.state_mut().select(0);
    settle(&mut h);
    shoot(&mut h, &out, "off-the-roll-sheet");
    let at = egui::pos2(200.0, 150.0);
    for pressed in [true, false] {
        h.event(egui::Event::PointerMoved(at));
        h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
        h.run_steps(2);
    }
    h.get_by(|n| n.role() == Role::Button && n.label().is_some_and(|l| l.starts_with("Bring to the roll"))).click();
    h.run_steps(4);
    shoot(&mut h, &out, "off-the-roll-menu");
    h.key_press(egui::Key::Escape);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    let size = std::mem::replace(&mut h.state_mut().thumb, 130.0);
    settle(&mut h);
    shoot(&mut h, &out, "off-the-roll-small");
    h.state_mut().thumb = size;
    go(&mut h, Step::Frame);
    settle(&mut h);
    shoot(&mut h, &out, "off-the-roll-frame");
}

#[test]
#[ignore]
fn pictures_of_the_steps() {
    let dir = synthetic_roll("step-shots", 5);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/plenka-gui-shots");
    for lang in ["en", "fr"] {
        std::fs::create_dir_all(out.join(lang)).unwrap();
    }
    let mut h = harness(dir.to_path_buf(), true);
    settle(&mut h);
    h.state_mut().set(Some(2), "contrast", Some(toml::Value::Float(0.2)));
    h.state_mut().info.file.set(Some(2), "note", "The old bridge, from the bank");
    h.state_mut().changed(None);
    let steps = [("scan", Step::Scan), ("sheet", Step::Sheet), ("frame", Step::Frame), ("crop", Step::Tool(Tool::Crop)), ("info", Step::Information), ("export", Step::Export)];
    for (size, wide) in [(egui::vec2(960.0, 600.0), "small"), (egui::vec2(1400.0, 900.0), "wide")] {
        h.set_size(size);
        for (name, step) in steps {
            h.state_mut().select(1);
            go(&mut h, step);
            settle(&mut h);
            shoot(&mut h, &out, &format!("step-{name}-{wide}"));
            if matches!(step, Step::Sheet | Step::Information | Step::Export) {
                h.state_mut().select(1);
                h.state_mut().extend_to(2);
                h.run_steps(3);
                shoot(&mut h, &out, &format!("step-{name}-frames-{wide}"));
            }
        }
    }
}

/// The keys' window: where we are, a key waited for, one that is taken, one
/// refused, the keys changed, all reset, and in the smallest window.
#[test]
#[ignore]
fn pictures_of_the_keys() {
    let dir = synthetic_roll("key-shots", 5);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/plenka-gui-shots");
    for (lang, name) in [(Lang::En, "en"), (Lang::Fr, "fr")] {
        let out = out.join(name);
        std::fs::create_dir_all(&out).unwrap();
        let shot = |h: &mut Harness<'_, App>, name: &str| {
            h.run_steps(4);
            h.render().unwrap().save(out.join(format!("keys-{name}.png"))).unwrap();
        };
        let click = |h: &mut Harness<'_, App>, label: &str| {
            h.get_all_by_label(label).last().unwrap().click();
            h.run_steps(3);
        };
        let mut h = harness_sized(dir.clone(), true, egui::vec2(1280.0, 800.0));
        settle(&mut h);
        // The program took its own.
        set(lang);
        h.state_mut().select(1);
        h.run_steps(2);
        h.key_press(egui::Key::F1);
        shot(&mut h, "here");
        let change = |act: &'static str, key: &str| tr!("Change the key of {}: {}", t(act), key);
        h.state_mut().keys.filter = tr!("Masks").into();
        h.run_steps(3);
        shot(&mut h, "found");
        h.state_mut().keys.filter.clear();
        h.state_mut().keys.shown = crate::app::keyboard::Shown::Cat(crate::keymap::Cat::Tools);
        h.run_steps(3);
        click(&mut h, &change("Crop", "C"));
        shot(&mut h, "waiting");
        h.key_press(egui::Key::M);
        shot(&mut h, "taken");
        click(&mut h, tr!("Replace"));
        click(&mut h, &change("Crop", "M"));
        h.key_press(egui::Key::Tab);
        shot(&mut h, "refused");
        h.key_press(egui::Key::Escape);
        h.state_mut().keys.shown = crate::app::keyboard::Shown::Changed;
        shot(&mut h, "changed");
        click(&mut h, tr!("Reset all the keys…"));
        shot(&mut h, "reset");
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        h.state_mut().help = false;
        h.state_mut().user_keys = Default::default();
        h.state_mut().use_keys();
        h.state_mut().palette = crate::app::palette::Palette::remembering(&["turn-right", "invert-selection", "crop"].map(String::from));
        h.state_mut().open_palette();
        shot(&mut h, "palette");
        h.state_mut().palette.typed = if name == "fr" { "tourn" } else { "turn" }.into();
        shot(&mut h, "palette-found");
        h.state_mut().palette.typed = if name == "fr" { "masque" } else { "mask" }.into();
        shot(&mut h, "palette-not-now");
        drop(h);
        let mut h = harness_sized(dir.clone(), true, egui::vec2(960.0, 600.0));
        settle(&mut h);
        set(lang);
        let ctx = h.ctx.clone();
        h.state_mut().set_theme(&ctx, egui::ThemePreference::Light);
        h.state_mut().select(1);
        h.state_mut().open_view();
        settle(&mut h);
        h.state_mut().view.tool = Tool::Masks;
        h.key_press(egui::Key::F1);
        shot(&mut h, "small");
        h.state_mut().help = false;
        h.run_steps(3);
        h.state_mut().open_palette();
        shot(&mut h, "palette-small");
    }
    set(Lang::En);
}
