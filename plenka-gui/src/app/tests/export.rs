// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The export, its recipes and the signatures.

use super::*;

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
    // Taken once the field is left, and the other rolls thought of.
    assert_eq!(h.state().recipes.default, ["tiff"]);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    h.get_by_label_contains("Other rolls may still be exported by “tiff”");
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
    click(&mut h, Role::Button, "Remove signature-web");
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
    // Its signature edited, and back; closed, both are.
    let open = |h: &Harness<'_, App>| (h.state().recipes_window.open, h.state().signing.open, h.state().signing.shown);
    pick(&mut h, "Signature", "two");
    h.get_by_label("Edit…").click();
    h.run_steps(4);
    assert_eq!(open(&h), (true, true, 1));
    h.get_by_label("‹ Recipes").click();
    h.run_steps(4);
    assert_eq!(open(&h), (true, false, 1));
    h.get_by_label("Edit…").click();
    h.run_steps(4);
    h.get_by_label("Close window").click();
    h.run_steps(4);
    assert_eq!(open(&h), (false, false, 1));
    h.state_mut().recipes_window.open = true;
    h.run_steps(4);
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
    h.get(By::new().role(Role::Button).label("As exported")).click();
    h.run_steps(3);
    assert_eq!(shown(&h).as_deref(), Some("one"), "the first recipe's");
    pick(&mut h, "As exported", "jpeg");
    assert_eq!(shown(&h).as_deref(), Some("two"));
    assert!(h.state().shows_signature());
}

/// A recipe's border set in its window, by a preset then by its fields, and
/// seen around the frame, which stays where it is when zoomed in.
#[test]
fn a_border_set_then_seen_then_exported() {
    let d = synthetic_roll("recipe-border", 2);
    let conf = plenka_roll::testutil::tmp_dir("gui-recipe-border");
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    h.state_mut().recipes_window.path = Some(conf.join("recipes.toml"));
    settle(&mut h);
    h.state_mut().recipes_window.open = true;
    h.run_steps(6);
    let pick = |h: &mut Harness<'_, App>, combo: &str, item: &str| {
        h.get(By::new().role(Role::ComboBox).label(combo)).click();
        h.run_steps(3);
        h.get(By::new().role(Role::Button).label(item)).click();
        h.run_steps(3);
    };
    let border = |h: &Harness<'_, App>| h.state().recipes.list[0].border.clone();
    assert!(border(&h).is_none() && h.query_by_label("Width").is_none());
    pick(&mut h, "Style", "Black, white line");
    let b = border(&h).unwrap();
    assert_eq!((b.color, b.line_color), ([0; 3], [255; 3]));
    pick(&mut h, "Border color", "off-white");
    pick(&mut h, "Ratio", "1:1");
    h.get(By::new().role(Role::CheckBox).label("turned as the picture").include_labels()).click();
    h.run_steps(3);
    let b = border(&h).unwrap();
    assert_eq!((b.color, b.ratio, b.turn), ([245, 241, 230], Some((1.0, 1.0)), false));
    assert_eq!(plenka_roll::recipes::Recipes::load(&conf.join("recipes.toml")).unwrap(), h.state().recipes);
    // The export has it.
    assert_eq!(h.state().export_outputs().unwrap()[1][0].border.as_ref(), Some(&b));
    // Around the frame: a square, the picture in its middle.
    h.state_mut().recipes_window.open = false;
    h.state_mut().selected = Some(0);
    h.state_mut().open_view();
    settle(&mut h);
    let at = |h: &Harness<'_, App>| h.state().view.on_screen_at.unwrap();
    let plain = at(&h);
    h.get(By::new().role(Role::Button).label("As exported")).click();
    settle(&mut h);
    let framed = at(&h);
    assert!(framed.width() < plain.width() && (framed.center() - plain.center()).length() < 1.0, "{plain:?} {framed:?}");
    // Zoomed in on a corner: it does not move when the border goes.
    h.state_mut().view.look.zoom.scale = Some(2.0 * plain.width() / 100.0);
    h.state_mut().view.look.zoom.center = h.state().view.inset.to_pos2();
    h.run_steps(3);
    h.state_mut().view.look.zoom.center += egui::vec2(80.0, 60.0);
    h.run_steps(3);
    let near = at(&h);
    h.get(By::new().role(Role::Button).label("As exported")).click();
    h.run_steps(3);
    assert!((at(&h).min - near.min).length() < 1.0, "{near:?} {:?}", at(&h));
    // None again.
    h.state_mut().recipes_window.open = true;
    h.run_steps(6);
    pick(&mut h, "Style", "none");
    assert!(border(&h).is_none());
}

/// Whatever the border's sliders and its ratio are set to, in any order, the
/// recipe does, is saved, and is read back the same.
#[test]
fn a_border_s_controls_never_spoil_the_recipes() {
    let d = synthetic_roll("border-sliders", 1);
    let conf = plenka_roll::testutil::tmp_dir("gui-border-sliders");
    let path = conf.join("recipes.toml");
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    h.state_mut().recipes_window.path = Some(path.clone());
    settle(&mut h);
    let start = plenka_filmscan::border::Border { ratio: Some((1.0, 1.0)), ..plenka_filmscan::border::Border::parse("5").unwrap() };
    h.state_mut().recipes.list[0].border = Some(start);
    h.state_mut().recipes_window.open = true;
    h.run_steps(6);
    let set = |h: &mut Harness<'_, App>, name: &str, v: f64| {
        h.get(By::new().role(Role::Slider).label(name)).set_value_accesskit(v);
        h.run_steps(3);
        let a = h.state();
        assert_eq!(a.recipes_window.error, None, "{name} {v}");
        // A gap without its line is not written.
        let mut want = a.recipes.clone();
        want.list[0].border.as_mut().filter(|b| b.line == 0.0).into_iter().for_each(|b| b.gap = 0.0);
        assert_eq!(plenka_roll::recipes::Recipes::load(&path).unwrap(), want, "{name} {v}");
        a.recipes.list[0].border.clone().unwrap()
    };
    // The line held in the border; the border kept as wide as the line.
    let b = set(&mut h, "Line", 10.0);
    assert_eq!((b.width, b.line), (5.0, 5.0));
    assert_eq!(set(&mut h, "Line", 0.5).line, 0.5);
    assert_eq!(set(&mut h, "Gap", 50.0).gap, 4.5);
    assert_eq!(set(&mut h, "Width", 3.0).width, 5.0);
    assert_eq!(set(&mut h, "Width", 1.0).width, 0.0);
    // Without a border, as far as the widest one could hold.
    set(&mut h, "Gap", 50.0);
    let b = set(&mut h, "Line", 10.0);
    assert_eq!((b.line, b.gap), (10.0, 40.0));
    assert_eq!(set(&mut h, "Width", 40.0).width, 50.0);
    // A gap left from a line taken away does not hold the next one back.
    set(&mut h, "Line", 0.0);
    set(&mut h, "Width", 2.0);
    let b = set(&mut h, "Line", 1.0);
    assert_eq!((b.line, b.gap), (1.0, 1.0));
    assert_eq!(set(&mut h, "More below", 100.0).bottom, 100.0);
    assert_eq!(set(&mut h, "Uneven edge", 100.0).rough, 100.0);
    // The ratio's sides: the other follows past 10:1.
    for (k, want) in [(0, (100.0, 10.0)), (1, (100.0, 100.0))] {
        h.get_all(By::new().role(Role::SpinButton).label("Ratio")).nth(k).unwrap().set_value_accesskit(100.0);
        h.run_steps(3);
        assert_eq!(h.state().recipes_window.error, None);
        assert_eq!(h.state().recipes.list[0].border.as_ref().unwrap().ratio, Some(want));
        assert_eq!(plenka_roll::recipes::Recipes::load(&path).unwrap(), h.state().recipes);
    }
}

/// The tools on a picture shown in its border: a mask, a stroke and the
/// pipette fall on the same place of the photograph as without it.
#[test]
fn the_tools_in_a_border() {
    let d = synthetic_roll("border-tools", 1);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1100.0));
    settle(&mut h);
    let mut recipes = h.state().recipes.clone();
    // Not centered: more below.
    recipes.list[0].border = Some(plenka_filmscan::border::Border::parse("8,bottom=30").unwrap());
    h.state_mut().recipes_changed(recipes);
    h.state_mut().select(0);
    h.state_mut().open_view();
    settle(&mut h);
    let used = |h: &mut Harness<'_, App>| {
        let img = h.state().view.on_screen_at.unwrap();
        let at = |x: f32, y: f32| img.min + egui::vec2(x, y) * img.size();
        h.key_press(egui::Key::M);
        h.run_steps(2);
        h.get_by_label("Circle").click();
        h.run_steps(2);
        drag(h, at(0.3, 0.4), at(0.4, 0.5));
        h.key_press(egui::Key::S);
        h.run_steps(2);
        settle(h);
        drag(h, at(0.6, 0.3), at(0.7, 0.3));
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        h.state_mut().leave_tools();
        settle(h);
        h.state_mut().start_pick(0, Some(1));
        h.run_steps(2);
        // In a step: a slow press is not a click.
        h.event(egui::Event::PointerMoved(at(0.2, 0.6)));
        h.run_steps(1);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at(0.2, 0.6), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        }
        h.run_steps(2);
        assert!(h.state().view.picking.is_none(), "picked");
        let own = h.state().settings.frames[&1].clone();
        let text = |k: &str| own[k].as_array().unwrap()[0].as_str().unwrap().to_string();
        let circle = plenka_filmscan::zone::Zone::parse(&text("zone")).unwrap();
        let stroke = plenka_filmscan::retouch::Stamp::parse(&text("retouch")).unwrap();
        let black: Vec<f32> = own["black-point"].as_str().unwrap().split(',').map(|v| v.parse().unwrap()).collect();
        let plenka_filmscan::zone::Shape::Circle { center, .. } = circle.shape else { panic!("{circle:?}") };
        h.state_mut().settings.frames.clear();
        h.state_mut().resolve();
        h.state_mut().setting_changed_in("zone", work::Which::All);
        settle(h);
        (center, stroke.points[0], black, img)
    };
    let (center, stroke, black, plain) = used(&mut h);
    h.get(By::new().role(Role::Button).label("As exported")).click();
    settle(&mut h);
    let (center_in, stroke_in, black_in, framed) = used(&mut h);
    assert!(framed.width() < 0.95 * plain.width(), "the border is shown: {plain:?} {framed:?}");
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1) < 0.1;
    assert!(near(center, center_in) && near(stroke, stroke_in), "{center:?} {center_in:?} {stroke:?} {stroke_in:?}");
    assert!(black.iter().zip(&black_in).all(|(a, b)| (a - b).abs() < 0.02), "{black:?} {black_in:?}");
}

/// A signature laid in the border: set in its window, dragged above or
/// below, seen in the frame view.
#[test]
fn a_caption_in_the_border() {
    use plenka_roll::signatures::Signature;
    let d = synthetic_roll("caption", 1);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    settle(&mut h);
    let mut all = h.state().signatures.clone();
    all.list = vec![Signature { text: "Ilford".into(), tile: true, angle: -30.0, ..Signature::new("caption") }];
    h.state_mut().signatures_changed(all);
    let mut recipes = h.state().recipes.clone();
    recipes.list[0].signature = Some("caption".into());
    recipes.list[0].border = Some(plenka_filmscan::border::Border::parse("5,bottom=15").unwrap());
    h.state_mut().recipes_changed(recipes);
    h.state_mut().signing.open = true;
    h.run_steps(6);
    h.get_by_label("In the border").click();
    h.run_steps(4);
    let s = h.state().signatures.list[0].clone();
    assert_eq!((s.in_border, s.anchor, s.tile, s.angle), (true, (0, 1), false, 0.0));
    assert!(h.query_by_label("Shadow").is_none() && h.get(By::new().role(Role::RadioButton).label("Center")).accesskit_node().is_disabled());
    // Clicked at the top left: over the picture, never beside its middle.
    let photo = h.get_by_label("The signature's place on the photograph").rect();
    for (at, anchor) in [(photo.min + egui::vec2(9.0, 9.0), (-1, -1)), (photo.center() + egui::vec2(0.0, 9.0), (0, 1))] {
        h.hover_at(at);
        h.drag_at(at);
        h.drop_at(at);
        h.run_steps(4);
        assert_eq!(h.state().signatures.list[0].anchor, anchor);
    }
    h.state_mut().signing.open = false;
    h.state_mut().selected = Some(0);
    h.state_mut().open_view();
    settle(&mut h);
    h.get(By::new().role(Role::Button).label("As exported")).click();
    h.run_steps(4);
    assert!(h.state().shows_signature());
    // Under the photograph; on it once the border goes.
    let under = |h: &Harness<'_, App>| (h.state().signing.drawn_at.unwrap(), h.state().view.on_screen_at.unwrap());
    let (at, img) = under(&h);
    assert!(at.top() >= img.bottom() && at.height() > 5.0 && (at.center().x - img.center().x).abs() < 1.0, "{at:?} {img:?}");
    h.state_mut().recipes.list[0].border = None;
    h.run_steps(4);
    let (at, img) = under(&h);
    assert_eq!(at, img);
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
    h.get_by_label("Without a value on frame 1: {author} (Information tab)");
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
    // Dragged on the photograph, by the nearest of the nine places; or
    // chosen among them.
    let photo = h.get_by_label("The signature's place on the photograph").rect();
    drag(&mut h, photo.right_bottom() - egui::vec2(20.0, 20.0), photo.center_top() + egui::vec2(3.0, 15.0));
    assert_eq!(h.state().signatures.list[0].anchor, (0, -1));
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
    h.get_by_label("Duplicate signature").click();
    h.run_steps(2);
    assert_eq!(h.state().signatures.names(), ["signature", "signature 2"]);
    h.get(By::new().role(Role::Button).label("Remove signature 2")).click();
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
    h.get(By::new().role(Role::Button).label("As exported")).click();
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
    // What it writes, for example.
    let roll = d.file_name().unwrap().to_string_lossy().into_owned();
    h.get_by_label(&sep(&format!("recipe-web/{roll}-01.jpg")));
    let added = h.state().recipes.get("recipe").cloned().unwrap();
    assert_eq!((added.folder.as_str(), added.format, added.size), ("recipe-web", plenka_roll::settings::OutFormat::Jpeg, Some(1920)));
    let saved = plenka_roll::recipes::Recipes::load(&conf.join("recipes.toml")).unwrap();
    assert_eq!(saved, h.state().recipes);
    // Duplicated under a free name, then removed.
    h.get_by_label("Duplicate recipe").click();
    h.run_steps(2);
    let names = |h: &Harness<'_, App>| h.state().recipes.list.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&h).len(), saved.list.len() + 1);
    assert!(h.state().recipes.list.iter().any(|r| r.name != "recipe" && r.folder == r.name && r.size == Some(1920)), "{:?}", names(&h));
    h.get(By::new().role(Role::Button).label("Remove recipe 2")).click();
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
    h.get_by_label("tiff: 4 files");
    h.get_by_label("Move to trash and export").click();
    wait(&mut h, "the export", |a| a.export.as_ref().is_some_and(|e| e.done.is_some()));
    assert_eq!(h.state().export.as_ref().unwrap().done, Some(Ok(())));
    assert!(!d.join("tiff/old.tiff").exists() && d.join("tiff/2026-06_01.tiff").exists() && d.join("r-01.tiff").exists());
    assert!(h.state().log.iter().any(|l| l.starts_with("Emptied tiff: ")), "{:?}", h.state().log);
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
    h.get_by_label(&keys("Export frame 2 (Ctrl+E)")).click();
    h.run_steps(1);
    assert!(h.state().replace.is_none());
    done(&mut h);
    let marked = |p: &std::path::Path| std::fs::read(p).unwrap() == b"x";
    assert_eq!(std::fs::read(file(2)).unwrap(), whole);
    assert!(marked(&file(1)) && marked(&file(3)) && marked(&sheet) && marked(&d.join("tiff/other.tiff")));
    // Two, from the bar over the light table.
    h.state_mut().select_all();
    h.state_mut().click(1, crate::app::selection::Click::Toggle);
    h.run_steps(2);
    h.get_by_label(&keys("Export the 2 selected frames (Ctrl+E)"));
    h.get_by_label("Export selection").click();
    h.run_steps(1);
    done(&mut h);
    assert!(!marked(&file(1)) && !marked(&file(3)) && marked(&sheet));
    // The whole roll's still asks.
    h.get_by_label("Export positives").click();
    h.run_steps(4);
    assert!(h.state().replace.is_some());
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
    let scans = h.state().frames.iter().map(|f| f.path.clone()).collect();
    h.state_mut().export = Some(Export { cancel: cancel.clone(), scans, pass: Pass::Render, at: 1, count: 3, done: None });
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
    h.get_by_label("dust: 3.0/cm²");
    settle(&mut h);
}

/// A recipe's name can be emptied while typed; a recipe just added is
/// renamed without a warning, a name taken is refused.
#[test]
fn a_recipe_is_renamed_once_its_name_is_typed() {
    let d = synthetic_roll("recipe-name", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().recipes_window.open = true;
    h.run_steps(4);
    h.get(By::new().role(Role::Button).label("Add")).click();
    h.run_steps(2);
    let name = || By::new().role(Role::TextInput).label("Recipe");
    let names = |h: &Harness<'_, App>| h.state().recipes.list.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    let retype = |h: &mut Harness<'_, App>, text: &str| {
        h.get(name()).focus();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.key_press(egui::Key::Backspace);
        h.run_steps(2);
        assert_eq!(h.get(name()).value().as_deref().unwrap_or_default(), "");
        h.get(name()).type_text(text);
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
    };
    retype(&mut h, "web");
    assert_eq!(names(&h), ["tiff", "jpeg", "dng", "web"]);
    assert_eq!(h.state().recipes_window.gone, None);
    retype(&mut h, "jpeg");
    assert_eq!(names(&h), ["tiff", "jpeg", "dng", "web"]);
    h.get_by_label_contains("a recipe is already named jpeg");
}

/// "exported" is said of the roll exported, not of one opened after it.
#[test]
fn exported_is_said_of_its_roll() {
    let (a, b) = (synthetic_roll("exported-a", 1), synthetic_roll("exported-b", 1));
    let mut h = harness(a.clone(), false);
    settle(&mut h);
    let ctx = h.ctx.clone();
    h.state_mut().ask_export(&ctx);
    wait(&mut h, "the export", |a| !a.exporting());
    h.run_steps(2);
    assert_eq!(h.query_all_by_label("exported").count(), 1);
    h.state_mut().open(&ctx, &b);
    settle(&mut h);
    assert_eq!(h.query_all_by_label("exported").count(), 0);
}

/// Closing the window during an export asks first; Stop and quit stops it,
/// then the window closes. Nothing under way: it closes.
#[test]
fn closing_during_an_export_asks() {
    use super::super::quit::Quit;
    let d = synthetic_roll("quit", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let close = |h: &mut Harness<'_, App>| {
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        h.step();
        h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.clear();
        h.run_steps(2);
    };
    close(&mut h);
    assert_eq!(h.state().quit, Quit::No);
    let cancel = Arc::new(AtomicBool::new(false));
    h.state_mut().export = Some(Export { cancel: cancel.clone(), scans: Vec::new(), pass: Pass::Render, at: 0, count: 1, done: None });
    close(&mut h);
    assert_eq!(h.state().quit, Quit::Asked);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().quit, Quit::No);
    close(&mut h);
    h.get_by_label("Stop and quit").click();
    h.run_steps(2);
    assert_eq!(h.state().quit, Quit::Stopping);
    assert!(cancel.load(Ordering::Relaxed));
    h.state_mut().export.as_mut().unwrap().done = Some(Ok(()));
    h.run_steps(2);
    assert_eq!(h.state().quit, Quit::Now);
}

/// Ctrl+E on the Export tab does what its button says: the selection alone
/// when it is chosen there.
#[test]
fn the_export_key_exports_what_the_tab_shows() {
    let d = synthetic_roll("export-key", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(1);
    (h.state_mut().tab, h.state_mut().export_part) = (Tab::Export, true);
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    wait(&mut h, "the export", |a| a.export.as_ref().is_some_and(|e| e.done.is_some()));
    let files = std::fs::read_dir(d.join("tiff")).unwrap().count();
    assert_eq!(files, 1, "frame 2 alone");
}

/// The question at closing: Go on working leaves the export alone, Quit now
/// does not wait for it, and one done meanwhile closes.
#[test]
fn closing_goes_on_or_does_not_wait() {
    use super::super::quit::Quit;
    let d = synthetic_roll("quit-now", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let cancel = Arc::new(AtomicBool::new(false));
    h.state_mut().export = Some(Export { cancel: cancel.clone(), scans: Vec::new(), pass: Pass::Render, at: 0, count: 1, done: None });
    h.state_mut().quit = Quit::Asked;
    h.run_steps(2);
    h.get_by_label("Go on working").click();
    h.run_steps(2);
    assert_eq!((h.state().quit, cancel.load(Ordering::Relaxed)), (Quit::No, false));
    h.state_mut().quit = Quit::Stopping;
    h.run_steps(2);
    h.get_by_label("Quit now").click();
    h.run_steps(2);
    assert_eq!(h.state().quit, Quit::Now);
}

/// The recipes' and signatures' windows without a roll: an example of a roll
/// made up, and a word in place of the photograph. A click beside closes.
#[test]
fn the_libraries_without_a_roll() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| App::new(cc, None));
    h.run_steps(2);
    h.state_mut().recipes_window.open = true;
    h.run_steps(3);
    h.get_by_label(&sep("tiff/2026-014-01.tiff"));
    h.state_mut().signing.open = true;
    h.run_steps(3);
    h.get_by_label("Add").click();
    h.run_steps(3);
    h.get_by_label("Open a roll to see it on a frame");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.state().recipes_window.open && !h.state().signing.open);
    let beside = egui::pos2(20.0, 880.0);
    h.event(egui::Event::PointerMoved(beside));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: beside, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
    }
    h.run_steps(3);
    assert!(!h.state().recipes_window.open);
}
