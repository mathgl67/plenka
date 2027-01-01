// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The export, its recipes and the signatures.

use super::*;
use crate::app::views::Tool;

/// Each field of the recipes' window edits the recipe shown; a recipe
/// renamed is followed by the default ones and the roll's export; two of
/// one name, or a file that cannot be written, are told.
#[test]
fn the_recipe_fields_edit_the_recipe() {
    let d = synthetic_roll("recipe-fields", 1);
    let conf = plenka_roll::testutil::tmp_dir("gui-recipe-fields");
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1500.0));
    h.state_mut().reciping.window.path = Some(conf.join("recipes.toml"));
    settle(&mut h);
    h.state_mut().set(None, "export", Some(toml::Value::Array(vec!["tiff".into()])));
    h.state_mut().resolve();
    h.state_mut().reciping.window.open = true;
    h.run_steps(6);
    let recipe = |h: &Harness<'_, App>, name: &str| h.state().library.recipes.get(name).cloned().unwrap();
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
    assert_eq!(h.state().library.recipes.default, ["tiff"]);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    h.get_by_label_contains("Other rolls may still be exported by “tiff”");
    assert_eq!(h.state().library.recipes.default, ["tiff-print"]);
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
    assert_eq!(plenka_roll::recipes::Recipes::load(&conf.join("recipes.toml")).unwrap(), h.state().library.recipes);
    // The JPEG one: exported by default too, then made a DNG (no size).
    h.get(By::new().role(Role::Button).label("jpeg")).click();
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("Reduce to").include_labels()).click();
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("Exported by default").include_labels()).click();
    h.run_steps(2);
    assert_eq!(h.state().library.recipes.default, ["tiff-print", "jpeg"]);
    assert_eq!(recipe(&h, "jpeg").size, Some(1920));
    pick(&mut h, "Format", "DNG");
    assert_eq!((recipe(&h, "jpeg").format, recipe(&h, "jpeg").size), (plenka_roll::settings::OutFormat::Dng, None));
    h.get(By::new().role(Role::CheckBox).label("Exported by default").include_labels()).click();
    h.run_steps(2);
    assert_eq!(h.state().library.recipes.default, ["tiff-print"]);
    // Two of one name: told, not saved.
    let saved = h.state().library.recipes.clone();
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
    assert!(h.state().reciping.window.error.as_deref().is_some_and(|e| e.contains("recipes.toml")), "{:?}", h.state().reciping.window.error);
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
    h.state_mut().signing.window.path = Some(file.clone());
    settle(&mut h);
    let mut recipes = h.state().library.recipes.clone();
    recipes.list[0].signature = Some("signature".into());
    h.state_mut().recipes_changed(recipes);
    h.state_mut().signing.window.open = true;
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
        // The window's, after the sheet's Size.
        h.get_all(By::new().role(Role::Slider).label(label)).last().unwrap().set_value_accesskit(v);
        h.run_steps(3);
    };
    let s = |h: &Harness<'_, App>| h.state().library.signatures.list[0].clone();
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
    assert_eq!(h.state().library.recipes.list[0].signature, Some("signature-web".into()));
    // A field put at the end of the text.
    click(&mut h, Role::Button, "Insert a field");
    h.get_by_label_contains("{frame}").click();
    h.run_steps(3);
    assert_eq!(s(&h).text, "© {author}{frame}");
    // The user's font, then plenka's again.
    let mut all = h.state().library.signatures.clone();
    all.list[0].font = Some(conf.join("mine.ttf"));
    h.state_mut().signatures_changed(all);
    h.run_steps(3);
    h.get_by_label("mine.ttf");
    click(&mut h, Role::Button, "Inter");
    assert_eq!(s(&h).font, None);
    // The numbers; in the middle, no margin to set.
    for (label, v) in [("Size", 12.0), ("Side margin", 4.0), ("Top or bottom margin", 6.0), ("Angle", 15.0), ("Opacity", 40.0)] {
        slide(&mut h, label, v);
    }
    let now = s(&h);
    assert_eq!((now.size, now.margin, now.angle, now.opacity), (12.0, (4.0, 6.0), 15.0, 40.0));
    let margin = |h: &Harness<'_, App>, label: &str| !h.get(By::new().role(Role::Slider).label(label)).accesskit_node().is_disabled();
    assert_eq!((margin(&h, "Side margin"), margin(&h, "Top or bottom margin")), (true, true));
    click(&mut h, Role::RadioButton, "Bottom");
    assert_eq!((margin(&h, "Side margin"), margin(&h, "Top or bottom margin")), (false, true));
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
    assert_eq!(Signatures::load(&file).unwrap().list, h.state().library.signatures.list);
    // A picture instead, in its own colors, and none chosen yet: told, not
    // saved. The text comes back with its automatic color.
    let saved = std::fs::read_to_string(&file).unwrap();
    click(&mut h, Role::Button, "Picture");
    let now = s(&h);
    assert_eq!((now.image, now.color, now.size), (Some(PathBuf::new()), Ink::Own, 10.0));
    h.get_by_label("Choose a PNG…");
    assert!(h.state().signing.window.error.is_some());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), saved);
    click(&mut h, Role::Button, "Text");
    let now = s(&h);
    assert_eq!((now.image, now.color, now.text.as_str()), (None, Ink::Auto, "© {author}{frame}"));
    assert_eq!(h.state().signing.window.error, None);
    // Two of one name.
    let saved = std::fs::read_to_string(&file).unwrap();
    let mut twice = h.state().library.signatures.clone();
    twice.list.push(twice.list[0].clone());
    h.state_mut().signatures_changed(twice);
    h.run_steps(2);
    h.get_by_label_contains("two signatures are named signature-web");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), saved);
    // A file that cannot be written: told.
    h.state_mut().signing.window.path = Some(conf.to_path_buf());
    let mut one = h.state().library.signatures.clone();
    one.list.pop();
    h.state_mut().signatures_changed(one);
    assert!(h.state().signing.window.error.is_some());
    // Removed: the recipe signs no more.
    h.state_mut().signing.window.path = Some(file.clone());
    h.run_steps(3);
    click(&mut h, Role::Button, "Remove signature-web");
    assert_eq!(h.state().library.recipes.list[0].signature, None);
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
    let mut all = h.state().library.signatures.clone();
    all.list = vec![Signature::new("ab"), Signature::new("a")];
    h.state_mut().signatures_changed(all);
    let mut recipes = h.state().library.recipes.clone();
    (recipes.list[0].signature, recipes.list[1].signature) = (Some("ab".into()), Some("a".into()));
    h.state_mut().recipes_changed(recipes);
    h.state_mut().set(Some(1), "signature", Some(toml::Value::String("ab".into())));
    h.state_mut().resolve();
    (h.state_mut().signing.window.open, h.state_mut().signing.window.shown) = (true, 1);
    h.run_steps(4);
    let name = || By::new().role(Role::TextInput).label("Name");
    let type_in = |h: &mut Harness<'_, App>, text: &str| {
        h.get(name()).focus();
        h.get(name()).type_text(text);
        h.run_steps(3);
    };
    let state = |h: &Harness<'_, App>| {
        let a = h.state();
        let of = |i: usize| a.library.recipes.list[i].signature.clone().unwrap();
        (a.library.signatures.names().join(" "), of(0), of(1), a.settings.frames[&1]["signature"].as_str().unwrap().to_string())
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
    assert_eq!(h.state().signing.window.error, None);
    // Another signature chosen while typing.
    type_in(&mut h, "d");
    h.get(By::new().role(Role::Button).label("ab")).click();
    h.run_steps(3);
    assert_eq!((state(&h), h.state().signing.window.shown), (is("ab abcd", "ab", "abcd"), 0));
    // The window closed while typing.
    h.state_mut().signing.window.shown = 1;
    h.run_steps(2);
    type_in(&mut h, "e");
    h.get(By::new().role(Role::Button).label("Close window")).click();
    h.run_steps(3);
    assert!(!h.state().signing.window.open);
    assert_eq!(state(&h), is("ab abcde", "ab", "abcde"));
}

/// The roll's signature and border: chosen, they go on its files and are
/// seen on the frames; on some of the files only; a frame's own; each step
/// undone. The recipes are never changed.
#[test]
fn the_roll_s_signature_and_border() {
    use plenka_roll::signatures::Signature;
    let d = synthetic_roll("roll-dress", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    settle(&mut h);
    let mut all = h.state().library.signatures.clone();
    all.list = ["one", "two"].map(|n| Signature { text: n.into(), size: 20.0, ..Signature::new(n) }).to_vec();
    h.state_mut().signatures_changed(all);
    let recipes = h.state().library.recipes.clone();
    go(&mut h, Step::Export);
    h.run_steps(3);
    let combo = |label: &'static str| By::new().role(Role::ComboBox).label(label);
    let pick = |h: &mut Harness<'_, App>, list: &'static str, item: &str| {
        h.get(combo(list)).click();
        h.run_steps(3);
        h.get(By::new().role(Role::Button).label(item)).click();
        h.run_steps(3);
    };
    let roll = |h: &Harness<'_, App>, k: &str| h.state().settings.roll.get(k).map(super::super::value_text);
    let of = |h: &Harness<'_, App>, i: usize| h.state().export_outputs().unwrap()[i].iter().map(|o| (o.signature.as_ref().map(|s| s.name.clone()), o.border.as_ref().map(|b| b.width))).collect::<Vec<_>>();
    // Nothing by default; chosen, on the file, with nothing else to do.
    assert_eq!(of(&h, 0), [(None, None)]);
    pick(&mut h, "Border", "Black line on white");
    assert_eq!((roll(&h, "border").as_deref(), of(&h, 0)), (Some("Black line on white"), vec![(None, Some(8.0))]));
    assert!(h.query(combo("Files with the border")).is_none(), "one file: nothing to choose");
    // Three recipes: on each but the DNG.
    h.state_mut().set(None, "export", Some(toml::Value::Array(vec!["tiff".into(), "jpeg".into(), "dng".into()])));
    h.state_mut().resolve();
    h.run_steps(3);
    pick(&mut h, "Signature", "one");
    let one = Some("one".to_string());
    assert_eq!(of(&h, 0), [(one.clone(), Some(8.0)), (one.clone(), Some(8.0)), (None, None)]);
    let tick = |h: &mut Harness<'_, App>, name: &str| {
        // The list's, after the recipes'.
        h.get_all(By::new().role(Role::CheckBox).label(name).include_labels()).last().unwrap().click();
        h.run_steps(3);
    };
    // The signature on the JPEG alone, which keeps the last one.
    h.get(combo("Files with the signature")).click();
    h.run_steps(3);
    tick(&mut h, "tiff");
    assert_eq!(of(&h, 0), [(None, Some(8.0)), (one.clone(), Some(8.0)), (None, None)]);
    assert_eq!(roll(&h, "signature-on").as_deref(), Some("[\"jpeg\"]"));
    assert!(h.get_all(By::new().role(Role::CheckBox).label("jpeg").include_labels()).last().unwrap().accesskit_node().is_disabled());
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    // Not exported now, the JPEG stays the only one signed: said.
    h.state_mut().set(None, "export", None);
    h.state_mut().resolve();
    h.run_steps(3);
    assert_eq!(h.get(combo("Files with the signature")).accesskit_node().value().as_deref(), Some("no file"));
    h.state_mut().set(None, "export", Some(toml::Value::Array(vec!["tiff".into(), "jpeg".into()])));
    h.state_mut().resolve();
    h.run_steps(3);
    // Seen as the recipe that gives the most, or as the one chosen.
    let shown = |h: &Harness<'_, App>| (h.state().signature_of(0).unwrap().map(|s| s.name), h.state().border_of(0).unwrap().map(|b| b.width));
    assert_eq!(shown(&h), (one.clone(), Some(8.0)));
    pick(&mut h, "Seen as", "tiff");
    assert_eq!(shown(&h), (None, Some(8.0)));
    h.state_mut().task = Task::Settings;
    h.run_steps(3);
    assert_eq!(shown(&h), (None, None), "as rendered, in the other tabs");
    h.state_mut().task = Task::Export;
    h.run_steps(3);
    // Every file again.
    h.get(combo("Files with the signature")).click();
    h.run_steps(3);
    tick(&mut h, "tiff");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!((roll(&h, "signature-on"), h.query(combo("Seen as")).is_none()), (None, true));
    // Frame 2: its own border by its menu, not signed by the panel; said,
    // then as the roll again.
    h.state_mut().select(1);
    h.run_steps(3);
    h.get(By::new().role(Role::Button).label("r-02.tiff")).click_secondary();
    h.run_steps(3);
    h.get_all(By::new().role(Role::Button).label("Border")).last().unwrap().click();
    h.run_steps(3);
    h.get(By::new().role(Role::Button).label("Thin white")).click();
    h.run_steps(3);
    h.get(combo("Signature")).click();
    h.run_steps(3);
    h.get(By::new().role(Role::Button).label("no signature")).click();
    h.run_steps(3);
    h.get_by_label("Whole roll").click();
    h.run_steps(3);
    assert_eq!((of(&h, 0)[1].clone(), of(&h, 1)[1].clone()), ((one.clone(), Some(8.0)), (None, Some(3.0))));
    assert_eq!(h.get_all_by_label("frame 2 has its own").count(), 2);
    h.get_by_label("Border: every frame as the roll").click();
    h.run_steps(3);
    assert_eq!(of(&h, 1)[1], (None, Some(8.0)));
    // Back to none, and undone.
    h.state_mut().save();
    pick(&mut h, "Border", "no border");
    assert_eq!((roll(&h, "border"), shown(&h).1), (None, None));
    h.state_mut().save();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    settle(&mut h);
    assert_eq!(roll(&h, "border").as_deref(), Some("Black line on white"));
    assert_eq!(h.state().library.recipes, recipes);
    // Seen in the windows of the recipes and of the borders too.
    h.state_mut().select(0);
    for of in ["recipes", "borders"] {
        let a = h.state_mut();
        a.forget_layers();
        if of == "recipes" { a.reciping.window.open = true } else { a.bordering.open = true }
        h.run_steps(3);
        assert!(h.state().previews_signature(), "{of}");
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
    }
    // A name that is no longer there: said, and no export.
    h.state_mut().set(None, "border", Some(toml::Value::String("gone".into())));
    h.state_mut().resolve();
    h.run_steps(3);
    h.get_by_label("gone: no such border");
    assert!(!h.state().export_ready() && h.state().export_outputs().unwrap_err().contains("no border named"));
}

/// The sheet shows the frames as they are exported while the Export
/// tab is open, and plain in the others.
#[test]
fn the_light_table_shows_the_export() {
    let d = synthetic_roll("table-dress", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 900.0));
    settle(&mut h);
    let mut all = h.state().library.signatures.clone();
    all.list = vec![plenka_roll::signatures::Signature { text: "one".into(), size: 20.0, ..plenka_roll::signatures::Signature::new("one") }];
    h.state_mut().signatures_changed(all);
    h.state_mut().set(None, "signature", Some(toml::Value::String("one".into())));
    h.state_mut().resolve();
    h.run_steps(3);
    assert_eq!(h.state().tiles_signed(), 0);
    h.state_mut().task = Task::Export;
    h.run_steps(3);
    assert_eq!(h.state().tiles_signed(), 2);
}

/// A recipe renamed is followed by the roll's lists of files; removed, it
/// leaves them.
#[test]
fn the_roll_s_files_follow_the_recipes() {
    let d = synthetic_roll("on-follow", 1);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    settle(&mut h);
    for (key, names) in [("signature-on", vec!["jpeg"]), ("border-on", vec!["tiff", "jpeg"])] {
        h.state_mut().set(None, key, Some(toml::Value::Array(names.into_iter().map(toml::Value::from).collect())));
    }
    h.state_mut().resolve();
    let on = |h: &Harness<'_, App>| { let r = &h.state().resolved.as_ref().unwrap().roll; (r.signature_on.clone(), r.border_on.clone()) };
    (h.state_mut().reciping.window.open, h.state_mut().reciping.window.shown) = (true, 1);
    h.run_steps(5);
    let name = || By::new().role(Role::TextInput).label("Recipe");
    h.get_all(name()).last().unwrap().focus();
    h.run_steps(1);
    h.key_press(egui::Key::End);
    h.get_all(name()).last().unwrap().type_text("-web");
    h.run_steps(3);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(on(&h), (vec!["jpeg-web".to_string()], vec!["tiff".to_string(), "jpeg-web".into()]));
    h.get(By::new().role(Role::Button).label("Remove jpeg-web")).click();
    h.run_steps(3);
    assert_eq!(on(&h), (vec![], vec!["tiff".to_string()]));
}

/// A recipe's ratio set in its window; the signature of a 0.4.0 one taken
/// off.
#[test]
fn a_recipe_s_ratio_and_old_signature() {
    let d = synthetic_roll("recipe-takes", 1);
    let path = plenka_roll::testutil::tmp_dir("gui-recipe-takes").join("recipes.toml");
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    h.state_mut().reciping.window.path = Some(path.clone());
    settle(&mut h);
    h.state_mut().reciping.window.open = true;
    h.run_steps(6);
    let tick = |h: &mut Harness<'_, App>, label: &str| {
        h.get(By::new().role(Role::CheckBox).label(label).include_labels()).click();
        h.run_steps(3);
    };
    let r = |h: &Harness<'_, App>| h.state().library.recipes.list[0].clone();
    assert_eq!((r(&h).signature, r(&h).ratio), (None, None));
    assert!(h.query_by_label_contains("signed by").is_none());
    h.state_mut().library.recipes.list[0].signature = Some("small".into());
    h.run_steps(3);
    tick(&mut h, "signed by small");
    assert_eq!(r(&h).signature, None);
    h.get(By::new().role(Role::ComboBox).label("Ratio")).click();
    h.run_steps(3);
    h.get(By::new().role(Role::Button).label("1:1")).click();
    h.run_steps(3);
    tick(&mut h, "turned as the picture");
    assert_eq!((r(&h).ratio, r(&h).turn), (Some((1.0, 1.0)), false));
    // The ratio's sides: the other follows past 10:1.
    for (k, want) in [(0, (100.0, 10.0)), (1, (100.0, 100.0))] {
        h.get_all(By::new().role(Role::SpinButton).label("Ratio")).nth(k).unwrap().set_value_accesskit(100.0);
        h.run_steps(3);
        assert_eq!((h.state().reciping.window.error.clone(), r(&h).ratio), (None, Some(want)));
        assert_eq!(plenka_roll::recipes::Recipes::load(&path).unwrap(), h.state().library.recipes);
    }
    // A DNG takes none.
    h.get(By::new().role(Role::ComboBox).label("Format")).click();
    h.run_steps(3);
    h.get(By::new().role(Role::Button).label("DNG")).click();
    h.run_steps(3);
    assert_eq!((r(&h).ratio, h.state().reciping.window.error.clone()), (None, None));
}

/// A border made in its window, from one there; renamed, the roll and its
/// frame follow; seen around the frame, which stays where it is when zoomed
/// in; removed, the roll has none.
#[test]
fn a_border_made_then_seen_then_exported() {
    use plenka_roll::borders::Borders;
    let d = synthetic_roll("borders-window", 2);
    let file = plenka_roll::testutil::tmp_dir("gui-borders-window").join("borders.toml");
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    h.state_mut().bordering.path = Some(file.clone());
    settle(&mut h);
    go(&mut h, Step::Export);
    h.run_steps(3);
    let click = |h: &mut Harness<'_, App>, label: &str| {
        h.get(By::new().role(Role::Button).label(label)).click();
        h.run_steps(4);
    };
    click(&mut h, "Edit the borders");
    click(&mut h, "Black line on white");
    click(&mut h, "Duplicate Black line on white");
    let shown = |h: &Harness<'_, App>| h.state().library.borders.list[h.state().bordering.shown].clone();
    assert_eq!((shown(&h).name.as_str(), shown(&h).border.line), ("Black line on white 2", 0.7));
    h.get(By::new().role(Role::ComboBox).label("Border color")).click();
    h.run_steps(3);
    click(&mut h, "off-white");
    assert_eq!(shown(&h).border.color, plenka_filmscan::border::OFF_WHITE);
    assert_eq!(Borders::load(&file).unwrap(), h.state().library.borders);
    // The roll's, and frame 2's: renamed, they follow.
    for n in [None, Some(2)] {
        h.state_mut().set(n, "border", Some(toml::Value::String("Black line on white 2".into())));
    }
    h.state_mut().resolve();
    let rename = |h: &mut Harness<'_, App>, more: &str| {
        let name = || By::new().role(Role::TextInput).label("Name");
        // The window's, after the Export step's.
        h.get_all(name()).last().unwrap().focus();
        h.run_steps(2);
        h.get_all(name()).last().unwrap().type_text(more);
        h.run_steps(3);
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
    };
    rename(&mut h, "b");
    assert_eq!(shown(&h).name, "Black line on white 2b");
    let named = |h: &Harness<'_, App>| {
        let of = |t: &toml::Table| t.get("border").and_then(|v| v.as_str()).map(String::from);
        (of(&h.state().settings.roll), h.state().settings.frames.get(&2).and_then(of))
    };
    let new = Some("Black line on white 2b".to_string());
    assert_eq!(named(&h), (new.clone(), new));
    // Refused: a name another has, what would be read as its values.
    let name = || By::new().role(Role::TextInput).label("Name");
    h.get_all(name()).last().unwrap().focus();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    rename(&mut h, "Mat");
    assert_eq!((h.state().bordering.error.as_deref(), shown(&h).name.as_str()), (Some("a border is already named Mat"), "Black line on white 2b"));
    rename(&mut h, "=1");
    assert!(h.state().bordering.error.as_ref().unwrap().contains("cannot name a border"));
    let mut twice = h.state().library.borders.clone();
    twice.list[0].name = "Mat".into();
    h.state_mut().borders_changed(twice);
    assert_eq!(h.state().bordering.error.as_deref(), Some("two borders are named Mat"));
    let saved = Borders::load(&file).unwrap();
    h.state_mut().borders_changed(saved);
    assert_eq!(h.state().bordering.error, None);
    let made = shown(&h).border;
    click(&mut h, "Close window");
    assert!(!h.state().bordering.open);
    // The export has it.
    assert_eq!(h.state().export_outputs().unwrap()[1][0].border.as_ref(), Some(&made));
    // Around the frame, the picture in its middle.
    h.state_mut().select(0);
    h.state_mut().open_view();
    settle(&mut h);
    let at = |h: &Harness<'_, App>| h.state().view.on_screen_at.unwrap();
    h.state_mut().task = Task::Settings;
    settle(&mut h);
    let plain = at(&h);
    h.state_mut().task = Task::Export;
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
    h.state_mut().task = Task::Settings;
    h.run_steps(3);
    assert!((at(&h).min - near.min).length() < 1.0, "{near:?} {:?}", at(&h));
    // Removed: the roll and the frame have none.
    h.state_mut().task = Task::Export;
    h.run_steps(3);
    click(&mut h, "Edit the borders");
    assert_eq!(shown(&h).border, made, "on the roll's");
    click(&mut h, "Remove Black line on white 2b");
    assert_eq!((named(&h), Borders::load(&file).unwrap().list.len()), ((None, None), 6));
    // All of them, then one added.
    for _ in 0..6 {
        let name = shown(&h).name;
        click(&mut h, &format!("Remove {name}"));
    }
    h.get_by_label("Add a border, to choose it in Export");
    click(&mut h, "Add");
    assert_eq!(Borders::load(&file).unwrap().names(), ["border"]);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!h.state().bordering.open);
}

/// Whatever a border's sliders are set to, in any order, it does, is saved,
/// and is read back the same.
#[test]
fn a_border_s_controls_never_spoil_the_borders() {
    use plenka_roll::borders::{Borders, Named};
    let d = synthetic_roll("border-sliders", 1);
    let path = plenka_roll::testutil::tmp_dir("gui-border-sliders").join("borders.toml");
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    settle(&mut h);
    h.state_mut().bordering.path = Some(path.clone());
    h.state_mut().library.borders = Borders { list: vec![Named { name: "mine".into(), border: plenka_filmscan::border::Border::parse("5").unwrap() }] };
    h.state_mut().bordering.open = true;
    h.run_steps(6);
    let set = |h: &mut Harness<'_, App>, name: &str, v: f64| {
        h.get(By::new().role(Role::Slider).label(name)).set_value_accesskit(v);
        h.run_steps(3);
        let a = h.state();
        assert_eq!(a.bordering.error, None, "{name} {v}");
        // A gap without its line is not written.
        let mut want = a.library.borders.clone();
        want.list.iter_mut().map(|b| &mut b.border).filter(|b| b.line == 0.0).for_each(|b| b.gap = 0.0);
        assert_eq!(Borders::load(&path).unwrap(), want, "{name} {v}");
        a.library.borders.list[0].border.clone()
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
    // Nothing at all to draw, on the way: kept.
    assert!(set(&mut h, "Width", 0.0).is_none());
    set(&mut h, "Width", 2.0);
    let b = set(&mut h, "Line", 1.0);
    assert_eq!((b.line, b.gap), (1.0, 1.0));
    assert_eq!(set(&mut h, "More below", 100.0).bottom, 100.0);
    assert_eq!(set(&mut h, "Uneven edge", 100.0).rough, 100.0);
}

/// The tools on a picture shown in its border: a mask, a stroke and the
/// pipette fall on the same place of the photograph as without it.
#[test]
fn the_tools_in_a_border() {
    let d = synthetic_roll("border-tools", 1);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1100.0));
    settle(&mut h);
    // Not centered: more below.
    h.state_mut().set(None, "border", Some(toml::Value::String("8,bottom=30".into())));
    h.state_mut().resolve();
    h.state_mut().select(0);
    h.state_mut().open_view();
    settle(&mut h);
    let used = |h: &mut Harness<'_, App>, tab: Task| {
        // A tool taken up shows the settings: the Export step again, or not.
        let show = |h: &mut Harness<'_, App>| {
            h.state_mut().task = tab;
            h.run_steps(3);
        };
        let img = h.state().view.on_screen_at.unwrap();
        let at = |x: f32, y: f32| img.min + egui::vec2(x, y) * img.size();
        h.key_press(egui::Key::M);
        h.run_steps(2);
        h.get_by_label("Circle").click();
        h.run_steps(2);
        show(h);
        drag(h, at(0.3, 0.4), at(0.4, 0.5));
        h.key_press(egui::Key::S);
        h.run_steps(2);
        settle(h);
        show(h);
        drag(h, at(0.6, 0.3), at(0.7, 0.3));
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        h.state_mut().leave_tools();
        settle(h);
        h.state_mut().start_pick(crate::app::views::Aim::Black, Some(1));
        h.run_steps(2);
        show(h);
        // In a step: a slow press is not a click.
        h.event(egui::Event::PointerMoved(at(0.2, 0.6)));
        h.run_steps(1);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at(0.2, 0.6), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        }
        h.run_steps(2);
        assert!(h.state().view.picking().is_none(), "picked");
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
    let (center, stroke, black, plain) = used(&mut h, Task::Settings);
    h.state_mut().task = Task::Export;
    settle(&mut h);
    let (center_in, stroke_in, black_in, framed) = used(&mut h, Task::Export);
    assert!(framed.width() < 0.95 * plain.width(), "the border is shown: {plain:?} {framed:?}");
    // Not around the whole scan of the crop, nor the ring's variants.
    let size = egui::vec2(300.0, 200.0);
    assert!(h.state().border_shown(0, size).is_some());
    h.state_mut().view.tool = Tool::Crop;
    assert!(h.state().border_shown(0, size).is_none());
    h.state_mut().view.tool = Tool::None;
    h.state_mut().view.tool = Tool::Ring;
    assert!(h.state().border_shown(0, size).is_none());
    h.state_mut().view.tool = Tool::None;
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
    let mut all = h.state().library.signatures.clone();
    all.list = vec![Signature { text: "Ilford".into(), tile: true, angle: -30.0, ..Signature::new("caption") }];
    h.state_mut().signatures_changed(all);
    for (key, v) in [("signature", "caption"), ("border", "5,bottom=15")] {
        h.state_mut().set(None, key, Some(toml::Value::String(v.into())));
    }
    h.state_mut().resolve();
    h.state_mut().signing.window.open = true;
    h.run_steps(6);
    h.get_by_label("In the border").click();
    h.run_steps(4);
    let s = h.state().library.signatures.list[0].clone();
    assert_eq!((s.in_border, s.anchor, s.tile, s.angle), (true, (0, 1), false, 0.0));
    assert!(h.query_by_label("Shadow").is_none() && h.get(By::new().role(Role::RadioButton).label("Center")).accesskit_node().is_disabled());
    // Clicked at the top left: over the picture, never beside its middle.
    let photo = h.get_by_label("The signature's place on the photograph").rect();
    for (at, anchor) in [(photo.min + egui::vec2(9.0, 9.0), (-1, -1)), (photo.center() + egui::vec2(0.0, 9.0), (0, 1))] {
        h.hover_at(at);
        h.drag_at(at);
        h.drop_at(at);
        h.run_steps(4);
        assert_eq!(h.state().library.signatures.list[0].anchor, anchor);
    }
    h.state_mut().signing.window.open = false;
    h.state_mut().selected = Some(0);
    h.state_mut().open_view();
    settle(&mut h);
    h.state_mut().task = Task::Export;
    h.run_steps(4);
    assert!(h.state().shows_signature());
    // Under the photograph; on it once the border goes.
    let under = |h: &Harness<'_, App>| (h.state().signing.drawn_at.unwrap(), h.state().view.on_screen_at.unwrap());
    let (at, img) = under(&h);
    assert!(at.top() >= img.bottom() && at.height() > 5.0 && (at.center().x - img.center().x).abs() < 1.0, "{at:?} {img:?}");
    h.state_mut().set(None, "border-on", Some(toml::Value::Array(vec!["jpeg".into()])));
    h.state_mut().resolve();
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
    h.state_mut().signing.window.path = Some(conf.join("signatures.toml"));
    settle(&mut h);
    go(&mut h, Step::Export);
    h.run_steps(2);
    h.get_by_label("Edit the signatures").click();
    h.run_steps(6);
    h.get_by_label("Add").click();
    h.run_steps(4);
    // No author yet: nothing to write, and said.
    h.get_by_label_contains("Nothing to write");
    h.get_by_label("Without a value on frame 1: {author} (see Info)");
    let name = || By::new().role(Role::TextInput).label("Name");
    assert!(h.query_all(name()).count() >= 1);
    let text = || By::new().role(Role::MultilineTextInput).label("Text");
    h.get(text()).focus();
    h.get(text()).type_text(" Proof");
    h.run_steps(4);
    // The line goes with its only field; without it, it stays.
    let mut all = h.state().library.signatures.clone();
    assert!(all.list[0].text.contains("Proof"));
    all.list[0].text = "Proof".into();
    h.state_mut().signatures_changed(all);
    h.run_steps(4);
    assert!(h.query_by_label_contains("Nothing to write").is_none());
    // Dragged on the photograph, by the nearest of the nine places; or
    // chosen among them.
    let photo = h.get_by_label("The signature's place on the photograph").rect();
    drag(&mut h, photo.right_bottom() - egui::vec2(20.0, 20.0), photo.center_top() + egui::vec2(3.0, 15.0));
    assert_eq!(h.state().library.signatures.list[0].anchor, (0, -1));
    h.get(By::new().role(Role::RadioButton).label("Top left")).click();
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("Repeat over the picture").include_labels()).click();
    h.run_steps(4);
    let s = h.state().library.signatures.list[0].clone();
    assert_eq!((s.name.as_str(), s.anchor, s.tile, s.angle), ("signature", (-1, -1), true, -30.0));
    assert!(s.text.contains("Proof"));
    h.get(By::new().role(Role::CheckBox).label("Repeat over the picture").include_labels()).click();
    h.run_steps(4);
    // Duplicated, and the copy removed.
    h.get_by_label("Duplicate signature").click();
    h.run_steps(2);
    assert_eq!(h.state().library.signatures.names(), ["signature", "signature 2"]);
    h.get(By::new().role(Role::Button).label("Remove signature 2")).click();
    h.run_steps(2);
    assert_eq!(plenka_roll::signatures::Signatures::load(&conf.join("signatures.toml")).unwrap().list, h.state().library.signatures.list);
    // Named by a recipe; renamed, the recipe follows.
    h.state_mut().signing.window.open = false;
    let mut recipes = h.state().library.recipes.clone();
    recipes.list[0].signature = Some("signature".into());
    h.state_mut().recipes_changed(recipes);
    h.state_mut().set(Some(3), "signature", Some(toml::Value::String("signature".into())));
    h.state_mut().signature_renamed("signature", Some("proof"));
    let mut all = h.state().library.signatures.clone();
    (all.list[0].name, all.list[0].angle, all.list[0].size) = ("proof".into(), 0.0, 20.0);
    h.state_mut().signatures_changed(all);
    h.state_mut().resolve();
    assert_eq!(h.state().library.recipes.list[0].signature, Some("proof".into()));
    assert_eq!(h.state().settings.frames[&3]["signature"].as_str(), Some("proof"));
    // Frame 2 not signed.
    h.state_mut().select(1);
    h.run_steps(3);
    go(&mut h, Step::Export);
    h.state_mut().select(1);
    h.run_steps(3);
    h.get(By::new().role(Role::ComboBox).label("Signature")).click();
    h.run_steps(3);
    h.get(By::new().role(Role::Button).label("no signature")).click();
    h.run_steps(3);
    assert_eq!(h.state().settings.frames[&2]["signature"].as_str(), Some("none"));
    // The frame view: the button, the layer.
    h.state_mut().selected = Some(0);
    h.state_mut().open_view();
    settle(&mut h);
    h.state_mut().task = Task::Export;
    h.run_steps(3);
    assert!(h.state().shows_signature());
    h.state_mut().select(1);
    settle(&mut h);
    assert!(h.state().signature_of(1).unwrap().is_none());
    // The export signs frames 1 and 3.
    let outputs = h.state().export_outputs().unwrap();
    assert_eq!(outputs.iter().map(|o| o[0].signature.is_some()).collect::<Vec<_>>(), [true, false, true]);
    // A picture that is not there: told, over the frame and by the export.
    let mut all = h.state().library.signatures.clone();
    all.list[0].image = Some(conf.join("gone.png"));
    h.state_mut().signatures_changed(all);
    h.state_mut().select(0);
    h.run_steps(3);
    assert!(!h.state().shows_signature());
    // Removed: the recipe no longer signs.
    h.state_mut().signature_renamed("proof", None);
    assert_eq!(h.state().library.recipes.list[0].signature, None);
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
    h.state_mut().reciping.window.path = Some(conf.join("recipes.toml"));
    settle(&mut h);
    go(&mut h, Step::Export);
    h.run_steps(2);
    h.get_by_label("Edit the recipes").click();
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
    let added = h.state().library.recipes.get("recipe").cloned().unwrap();
    assert_eq!((added.folder.as_str(), added.format, added.size), ("recipe-web", plenka_roll::settings::OutFormat::Jpeg, Some(1920)));
    let saved = plenka_roll::recipes::Recipes::load(&conf.join("recipes.toml")).unwrap();
    assert_eq!(saved, h.state().library.recipes);
    // Duplicated under a free name, then removed.
    h.get_by_label("Duplicate recipe").click();
    h.run_steps(2);
    let names = |h: &Harness<'_, App>| h.state().library.recipes.list.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&h).len(), saved.list.len() + 1);
    assert!(h.state().library.recipes.list.iter().any(|r| r.name != "recipe" && r.folder == r.name && r.size == Some(1920)), "{:?}", names(&h));
    h.get(By::new().role(Role::Button).label("Remove recipe 2")).click();
    h.run_steps(2);
    assert_eq!(h.state().library.recipes, saved);
    // One that will not do: told, not saved.
    h.state_mut().recipes_changed(plenka_roll::recipes::Recipes { list: vec![plenka_roll::recipes::Recipe { folder: "../x".into(), ..added.clone() }], default: vec!["recipe".into()] });
    h.run_steps(2);
    h.get_by_label_contains("the folder is a name");
    assert_eq!(plenka_roll::recipes::Recipes::load(&conf.join("recipes.toml")).unwrap(), saved);
    h.state_mut().recipes_changed(saved);
    h.state_mut().reciping.window.open = false;
    h.run_steps(2);
    h.get(By::new().role(Role::CheckBox).label("recipe").include_labels()).click();
    h.run_steps(2);
    h.get_by_label("Contact sheet (PDF)").click();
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
    assert!(h.state().resolved.is_err() && !h.state().can_export());
    h.state_mut().set(None, "name", Some(toml::Value::String("{number}_{frame}".into())));
    h.state_mut().resolve();
    h.run_steps(2);
    export_roll(&mut h);
    wait(&mut h, "the export", |a| a.export.as_ref().is_some_and(|e| e.done.is_some()));
    assert_eq!(h.state().export.as_ref().unwrap().done, Some(Ok(())));
    assert!(d.join("tiff/2026-06_01.tiff").exists() && d.join("recipe-web/2026-06_03.jpg").exists() && d.join("2026-06-contact.pdf").exists());
    h.state_mut().save();
    let file = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
    assert_eq!(file.roll.get("export").map(|v| v.to_string()), Some("[\"tiff\", \"recipe\"]".into()));
    assert_eq!(file.roll.get("contact-sheet").and_then(|v| v.as_bool()), Some(true));
    // Told how many, how long; the folders to open.
    h.run_steps(2);
    h.get_by_label_contains("7 files written in ");
    h.get_by_label(&sep("Open tiff/"));
    h.get_by_label(&sep("Open recipe-web/"));
    // The contact sheet, in none of them; gone since, told.
    std::fs::rename(d.join("2026-06-contact.pdf"), d.join("moved.pdf")).unwrap();
    h.get_by_label("Open 2026-06-contact.pdf").click();
    h.run_steps(2);
    h.get_by_label_contains("2026-06-contact.pdf: ");
    std::fs::rename(d.join("moved.pdf"), d.join("2026-06-contact.pdf")).unwrap();
    // Exported again: nothing asked, its own files replaced, the other kept.
    std::fs::write(d.join("tiff/old.tiff"), b"x").unwrap();
    std::fs::write(d.join("tiff/2026-06_01.tiff"), b"x").unwrap();
    export_roll(&mut h);
    wait(&mut h, "the export", |a| a.export.as_ref().is_some_and(|e| e.done.is_some()));
    assert_eq!(h.state().export.as_ref().unwrap().done, Some(Ok(())));
    assert!(d.join("tiff/old.tiff").exists() && std::fs::metadata(d.join("tiff/2026-06_01.tiff")).unwrap().len() > 1 && d.join("r-01.tiff").exists());
    // Told; sent to the trash once asked, the export's own left.
    h.run_steps(2);
    h.get_by_label("1 other file there, kept");
    h.get_by_label("Move to trash…").click();
    h.run_steps(4);
    h.get_by_label(&sep("tiff/old.tiff"));
    h.get_by_label("Cancel").click();
    h.run_steps(2);
    assert!(h.state().others.is_none() && d.join("tiff/old.tiff").exists());
    h.get_by_label("Move to trash…").click();
    h.run_steps(4);
    h.get_by_label("Move it to the trash").click();
    h.run_steps(3);
    assert!(!d.join("tiff/old.tiff").exists() && d.join("tiff/2026-06_01.tiff").exists() && d.join("r-01.tiff").exists());
    assert!(h.query_by_label("1 other file there, kept").is_none());
}

/// The last recipe can be unticked: nothing is exported until one is ticked,
/// and the roll's setting stays.
#[test]
fn no_recipe_ticked_exports_nothing() {
    let d = synthetic_roll("export-none", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    go(&mut h, Step::Export);
    h.run_steps(2);
    let tick = |h: &mut Harness<'_, App>, name: &str| {
        h.get(By::new().role(Role::CheckBox).label(name).include_labels()).click();
        h.run_steps(2);
    };
    tick(&mut h, "tiff");
    assert!(!h.state().can_export() && h.state().settings.roll.get("export").is_none());
    h.get_by_label_contains("Tick a recipe to export");
    assert!(h.get_by_label(&keys("Export the frame (Ctrl+E)")).accesskit_node().is_disabled());
    tick(&mut h, "jpeg");
    assert!(h.state().can_export());
    assert_eq!(h.state().settings.roll.get("export").map(|v| v.to_string()), Some("[\"jpeg\"]".into()));
    // Left so: the roll's again.
    tick(&mut h, "jpeg");
    assert!(!h.state().can_export());
    go(&mut h, Step::Sheet);
    h.run_steps(2);
    assert!(h.state().can_export());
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
    let under_way = |a: &mut App| a.export = Some(Export { cancel: Default::default(), scans: scans.clone(), pass: Pass::Render, at: 1, count: 2, made: Default::default(), done: None });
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
/// emptied, the contact sheet left; then the whole roll.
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
    export_roll(&mut h);
    done(&mut h);
    let name = d.file_name().unwrap().to_string_lossy().into_owned();
    let file = |n: u32| d.join(format!("tiff/{name}-0{n}.tiff"));
    let whole = std::fs::read(file(2)).unwrap();
    let sheet = d.join(format!("{name}-contact.pdf"));
    // Marks, to see what is written again.
    for p in [&file(1), &file(2), &file(3), &sheet, &d.join("tiff/other.tiff")] {
        std::fs::write(p, b"x").unwrap();
    }
    go(&mut h, Step::Export);
    h.state_mut().select(1);
    h.run_steps(2);
    h.get_by_label_contains(&sep(&format!("tiff/{name}-02.tiff…")));
    // Not among the files to write; the last export's, to open.
    assert!(h.query_by_label_contains(&format!("…\n{name}-contact.pdf")).is_none());
    h.get_by_label(&format!("Open {name}-contact.pdf"));
    h.get_by_label(&keys("Export frame 2: tiff (Ctrl+E)")).click();
    h.run_steps(1);
    done(&mut h);
    assert!(h.query_by_label_contains("-contact.pdf").is_none());
    let marked = |p: &std::path::Path| std::fs::read(p).unwrap() == b"x";
    assert_eq!(std::fs::read(file(2)).unwrap(), whole);
    assert!(marked(&file(1)) && marked(&file(3)) && marked(&sheet) && marked(&d.join("tiff/other.tiff")));
    // Two.
    h.state_mut().select_all();
    h.state_mut().click(1, crate::app::selection::Click::Toggle);
    h.run_steps(2);
    h.get_by_label(&keys("Export the 2 selected frames: tiff (Ctrl+E)")).click();
    h.run_steps(1);
    done(&mut h);
    assert!(!marked(&file(1)) && !marked(&file(3)) && marked(&sheet));
    // The whole roll, its other file kept.
    h.get_by_label("Whole roll").click();
    h.run_steps(2);
    h.get_by_label(&keys("Export 3 frames: tiff (Ctrl+E)")).click();
    h.run_steps(1);
    done(&mut h);
    assert!(!marked(&sheet) && marked(&d.join("tiff/other.tiff")));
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
    h.state_mut().export = Some(Export { cancel: cancel.clone(), scans, pass: Pass::Render, at: 1, count: 3, made: Default::default(), done: None });
    h.run_steps(2);
    // Said on the column's button, from any step; stopped at its own.
    assert_eq!(h.state().badge(Step::Export).as_deref(), Some("1/3"));
    go(&mut h, Step::Export);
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
    go(&mut h, Step::Frame);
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
    h.state_mut().reciping.window.open = true;
    h.run_steps(4);
    h.get(By::new().role(Role::Button).label("Add")).click();
    h.run_steps(2);
    let name = || By::new().role(Role::TextInput).label("Recipe");
    let names = |h: &Harness<'_, App>| h.state().library.recipes.list.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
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
    assert_eq!(h.state().reciping.gone, None);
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
    h.state_mut().export = Some(Export { cancel: cancel.clone(), scans: Vec::new(), pass: Pass::Render, at: 0, count: 1, made: Default::default(), done: None });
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

/// Ctrl+E at the Export step does what its button says: the frames selected
/// alone.
#[test]
fn the_export_key_exports_what_the_step_shows() {
    let d = synthetic_roll("export-key", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    h.state_mut().select(1);
    h.state_mut().task = Task::Export;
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
    h.state_mut().export = Some(Export { cancel: cancel.clone(), scans: Vec::new(), pass: Pass::Render, at: 0, count: 1, made: Default::default(), done: None });
    h.state_mut().quit = Quit::Asked;
    h.run_steps(2);
    h.get_by_label("Go on working").click();
    h.run_steps(2);
    assert_eq!((h.state().quit, cancel.load(Ordering::Relaxed)), (Quit::No, false));
    h.state_mut().quit = Quit::Stopping;
    h.run_steps(3);
    // The only answer loses something: Enter does not give it.
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(h.state().quit, Quit::Stopping);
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
    h.state_mut().reciping.window.open = true;
    h.run_steps(3);
    h.get_by_label(&sep("tiff/2026-014-01.tiff"));
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!h.state().reciping.window.open);
    for signature in [true, false] {
        (h.state_mut().signing.window.open, h.state_mut().bordering.open) = (signature, !signature);
        h.run_steps(3);
        h.get_by_label("Add").click();
        h.run_steps(3);
        h.get_by_label("Open a roll to see it on a frame");
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        assert!(!h.state().signing.window.open && !h.state().bordering.open);
    }
    h.state_mut().reciping.window.open = true;
    h.run_steps(3);
    let beside = egui::pos2(20.0, 880.0);
    h.event(egui::Event::PointerMoved(beside));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: beside, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
    }
    h.run_steps(3);
    assert!(!h.state().reciping.window.open);
}

/// A thing removed while a name is typed: the name goes with it, or is taken
/// by the one it was typed for; what the roll names never is one that is not
/// there.
#[test]
fn removed_while_a_name_is_typed() {
    use plenka_roll::signatures::Signature;
    let d = synthetic_roll("removed-typing", 1);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    settle(&mut h);
    let mut all = h.state().library.signatures.clone();
    all.list = vec![Signature::new("ab"), Signature::new("a")];
    h.state_mut().signatures_changed(all);
    let all = h.state().library.clone();
    // The first one, that the roll names, is removed; `typed` in another's
    // name.
    for (key, first, typed) in [("signature", "ab", 0), ("signature", "ab", 1), ("border", "Thin white", 0), ("border", "Thin white", 1), ("export", "tiff", 0), ("export", "tiff", 1)] {
        let a = h.state_mut();
        a.library = all.clone();
        let named = toml::Value::String(first.into());
        a.set(None, key, Some(if key == "export" { toml::Value::Array(vec![named]) } else { named }));
        a.resolve();
        let (open, shown) = match key {
            "signature" => (&mut a.signing.window.open, &mut a.signing.window.shown),
            "border" => (&mut a.bordering.open, &mut a.bordering.shown),
            _ => (&mut a.reciping.window.open, &mut a.reciping.window.shown),
        };
        (*open, *shown) = (true, typed);
        h.run_steps(4);
        let field = || By::new().role(Role::TextInput).label(if key == "export" { "Recipe" } else { "Name" });
        h.get_all(field()).last().unwrap().focus();
        h.run_steps(2);
        h.key_press(egui::Key::End);
        h.run_steps(1);
        h.get_all(field()).last().unwrap().type_text("Z");
        h.run_steps(3);
        let card = h.get(By::new().role(Role::Button).label(first)).rect();
        h.hover_at(card.center());
        h.run_steps(2);
        h.get(By::new().role(Role::Button).label(&format!("Remove {first}"))).click();
        h.run_steps(4);
        let names = |l: &plenka_roll::library::Library| match key {
            "signature" => l.signatures.names(),
            "border" => l.borders.names(),
            _ => l.recipes.list.iter().map(|r| r.name.clone()).collect(),
        };
        let mut left = names(&all)[1..].to_vec();
        if typed == 1 {
            left[0].push('Z');
        }
        assert_eq!(names(&h.state().library), left, "{key} {typed}");
        // A recipe removed stays ticked, and is said to be gone.
        let now = h.state().settings.roll.get(key).map(super::super::value_text);
        assert_eq!(now.as_deref(), (key == "export").then_some("[\"tiff\"]"), "{key} {typed}");
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        h.state_mut().set(None, key, None);
    }
}

/// Recipes and borders with long names: the panel keeps its width, a recipe
/// its row; a DNG alone has none, and it is said.
#[test]
fn long_names_keep_the_export_tab() {
    let d = synthetic_roll("long-names", 1);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1100.0, 900.0));
    settle(&mut h);
    go(&mut h, Step::Export);
    h.run_steps(3);
    let right = |h: &Harness<'_, App>| h.get(By::new().role(Role::Button).label("Export")).rect().left();
    let before = right(&h);
    let mut l = h.state().library.clone();
    let long = |n: usize| format!("{n} a recipe for the prints on a heavy cotton paper, with a very long name");
    l.recipes.list.extend((0..3).map(|n| plenka_roll::recipes::Recipe::new(&long(n), plenka_roll::settings::OutFormat::Jpeg)));
    l.borders.list[0].name = "a border for the prints on a heavy cotton paper".into();
    l.signatures.list = vec![plenka_roll::signatures::Signature::new("a signature for the prints on a heavy cotton paper")];
    let (border, signature) = (l.borders.list[0].name.clone(), l.signatures.list[0].name.clone());
    h.state_mut().library = l;
    h.state_mut().set(None, "export", Some(toml::Value::Array((0..3).map(|n| toml::Value::String(long(n))).collect())));
    h.state_mut().set(None, "border", Some(toml::Value::String(border)));
    h.state_mut().set(None, "signature", Some(toml::Value::String(signature)));
    h.state_mut().resolve();
    h.run_steps(6);
    assert_eq!(right(&h), before, "the panel is not wider");
    let tops: Vec<f32> = (0..3).map(|n| h.get(By::new().role(Role::CheckBox).label(&long(n)).include_labels()).rect().top()).collect();
    assert!(tops.windows(2).all(|t| (18.0..45.0).contains(&(t[1] - t[0]))), "{tops:?}");
    h.state_mut().set(None, "border-on", Some(toml::Value::Array((0..2).map(|n| toml::Value::String(long(n))).collect())));
    h.state_mut().resolve();
    h.run_steps(6);
    assert_eq!(right(&h), before, "nor for the files listed");
    h.state_mut().set(None, "export", Some(toml::Value::Array(vec![long(0).into()])));
    h.state_mut().resolve();
    let ctx = h.ctx.clone();
    h.state_mut().ask_export(&ctx);
    wait(&mut h, "the export", |a| !a.exporting());
    h.run_steps(6);
    h.get_by_label_contains("Open 0 a recipe");
    assert_eq!(right(&h), before, "nor for the folder to open");
    h.state_mut().set(None, "export", Some(toml::Value::Array(vec!["dng".into()])));
    h.state_mut().resolve();
    h.run_steps(3);
    assert_eq!(h.query_all_by_label_contains("On no file: a DNG has none").count(), 2);
}

/// From its window, a border or a signature is made the roll's; removed, it
/// is put back where it was, named by what named it.
#[test]
fn used_from_its_window_removed_and_put_back() {
    use plenka_roll::signatures::Signature;
    let d = synthetic_roll("put-back", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    settle(&mut h);
    let mut all = h.state().library.signatures.clone();
    all.list = vec![Signature::new("ab"), Signature::new("a")];
    h.state_mut().signatures_changed(all);
    h.state_mut().library.recipes.list[1].signature = Some("a".into());
    let click = |h: &mut Harness<'_, App>, role: Role, label: &str| {
        h.get(By::new().role(role).label(label).include_labels()).click();
        h.run_steps(4);
    };
    for (key, name) in [("signature", "a"), ("border", "White line on black")] {
        let a = h.state_mut();
        let (open, shown) = if key == "border" { (&mut a.bordering.open, &mut a.bordering.shown) } else { (&mut a.signing.window.open, &mut a.signing.window.shown) };
        (*open, *shown) = (true, 1);
        h.run_steps(4);
        let named = |h: &Harness<'_, App>| [None, Some(1), Some(2)].map(|n: Option<u32>| {
            let s = &h.state().settings;
            n.map_or(Some(&s.roll), |n| s.frames.get(&n)).and_then(|t| t.get(key)).and_then(|v| v.as_str()).map(String::from)
        });
        click(&mut h, Role::CheckBox, "Use for this roll");
        let its = Some(name.to_string());
        assert_eq!(named(&h), [its.clone(), None, None]);
        click(&mut h, Role::CheckBox, "Use for this roll");
        assert_eq!(named(&h), [None, None, None]);
        click(&mut h, Role::CheckBox, "Use for this roll");
        for n in [1, 2] {
            h.state_mut().set(Some(n), key, Some(toml::Value::String(name.into())));
        }
        h.state_mut().resolve();
        let library = h.state().library.clone();
        click(&mut h, Role::Button, &format!("Remove {name}"));
        assert_eq!(named(&h), [None, None, None]);
        assert_ne!(h.state().library, library);
        // Another one chosen meanwhile stays.
        h.state_mut().set(Some(2), key, Some(toml::Value::String("none".into())));
        click(&mut h, Role::Button, "Put back");
        assert_eq!(h.state().library, library);
        assert_eq!(named(&h), [its.clone(), its, Some("none".into())]);
        assert!(h.query_by_label("Put back").is_none());
        // Closed: it is gone for good.
        click(&mut h, Role::Button, &format!("Remove {name}"));
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        let a = h.state_mut();
        if key == "border" { a.bordering.open = true } else { a.signing.window.open = true }
        h.run_steps(3);
        assert!(h.query_by_label("Put back").is_none());
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
    }
}

/// The bar's button rejects too; those kept alone shown, a frame rejected
/// gives way to the next, the keys and Select all pass over it.
#[test]
fn rejected_frames_are_hidden() {
    use crate::app::selection::Showing;
    let d = synthetic_roll("reject-hide", 4);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let click = |h: &mut Harness<'_, App>, name: &str| {
        h.get_by_label(name).click();
        h.run_steps(3);
    };
    h.state_mut().select(1);
    h.run_steps(2);
    h.get(By::new().role(Role::Button).label("Show")).click();
    h.run_steps(3);
    assert!(h.get_by_label("Those kept").accesskit_node().is_disabled());
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    click(&mut h, "Reject");
    assert!(h.state().rejected(1) && h.state().selected == Some(1));
    in_menu(&mut h, "Show", "Those kept");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_label("r-02.tiff").is_none());
    assert_eq!(h.state().selected, Some(2));
    h.key_press(egui::Key::X);
    h.run_steps(3);
    assert_eq!((h.state().rejected(2), h.state().selected), (true, Some(3)));
    h.key_press(egui::Key::ArrowLeft);
    h.run_steps(2);
    assert_eq!(h.state().selected, Some(0));
    h.state_mut().extend_to(3);
    assert_eq!(h.state().selection(), [0, 3]);
    // The frame view goes over them too.
    h.state_mut().select(0);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    click(&mut h, "›");
    assert_eq!(h.state().selected, Some(3));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    in_menu(&mut h, "Show", "Those rejected");
    assert_eq!(h.state().frames_shown(), [1, 2]);
    h.state_mut().select_all();
    h.run_steps(2);
    // None left there: all are shown.
    click(&mut h, "No longer rejected");
    assert_eq!((h.state().showing, h.state().frames_shown().len()), (Showing::All, 4));
    settle(&mut h);
}

/// X rejects the selected frames, takes them back; nothing is measured nor
/// rendered again, and no export writes them.
#[test]
fn rejected_frames_are_not_exported() {
    let d = synthetic_roll("reject", 3);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let shown = h.state().work.generation.load(Ordering::Relaxed);
    let press = |h: &mut Harness<'_, App>| {
        h.key_press(egui::Key::X);
        h.run_steps(2);
    };
    let which = |h: &Harness<'_, App>| (0..3).filter(|&i| h.state().rejected(i)).collect::<Vec<_>>();
    h.state_mut().select(1);
    press(&mut h);
    assert_eq!(which(&h), [1]);
    assert!(h.state().set_apart(1).is_empty() && h.state().apart_text(1).is_none());
    // Not copied, kept by a reset.
    assert_eq!(h.state().frame_settings_text(1), "");
    h.state_mut().reset_frames(&[1]);
    assert_eq!(which(&h), [1]);
    // Two, one of them rejected: both; again: none.
    h.state_mut().select_all();
    press(&mut h);
    assert_eq!(which(&h), [0, 1, 2]);
    assert!(!h.state().can_export());
    press(&mut h);
    assert_eq!(which(&h), []);
    assert!(h.state().settings.frames.is_empty());
    h.state_mut().select(1);
    press(&mut h);
    assert_eq!(h.state().work.generation.load(Ordering::Relaxed), shown);
    let ctx = h.ctx.clone();
    // Alone, or with the roll.
    h.state_mut().ask_export_selection(&ctx);
    assert!(h.state().export.is_none() && h.state().toast.as_ref().unwrap().0.contains("not exported"));
    go(&mut h, Step::Export);
    h.run_steps(2);
    h.get_by_label_contains("Export 2 frames");
    h.state_mut().ask_export(&ctx);
    assert_eq!(h.state().export.as_ref().unwrap().count, 2);
    wait(&mut h, "the export", |a| a.export.as_ref().is_some_and(|e| e.done.is_some()));
    let mut written: Vec<String> = std::fs::read_dir(d.join("tiff")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    written.sort();
    assert!(written.len() == 2 && written[0].ends_with("-01.tiff") && written[1].ends_with("-03.tiff"), "{written:?}");
    assert!(std::fs::read_to_string(d.join("plenka.toml")).unwrap().contains("[frames.2]\nreject = true"));
}

/// The recipes' file broken by hand meanwhile: a signature renamed from its
/// own window cannot be followed in it. It is left as it is, and said over the
/// view, the recipes' window being closed; in it, once open.
#[test]
fn recipes_not_saved_are_told_outside_their_window() {
    let d = synthetic_roll("recipes-broken", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    let path = d.join("recipes.toml");
    std::fs::write(&path, "[web\n").unwrap();
    h.state_mut().reciping.window.path = Some(path.clone());
    let mut recipes = h.state().library.recipes.clone();
    recipes.list[0].signature = Some("proof".into());
    h.state_mut().library.recipes = recipes.clone();
    h.state_mut().signature_renamed("proof", Some("mine"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "[web\n");
    assert!(h.state().errors.last().unwrap().contains("left as it is"));
    // Its own window says it itself.
    h.state_mut().errors.clear();
    h.state_mut().reciping.window.open = true;
    h.state_mut().recipes_changed(recipes.clone());
    assert!(h.state().errors.is_empty() && h.state().reciping.window.error.as_ref().unwrap().contains("left as it is"));
    // Mended, as it was: saved again.
    std::fs::write(&path, plenka_roll::recipes::Recipes::default().to_toml()).unwrap();
    h.state_mut().recipes_changed(recipes);
    assert!(h.state().reciping.window.error.is_none());
    assert!(std::fs::read_to_string(&path).unwrap().contains("proof"));
}

/// The positives' name: what is typed is the roll's once it reads, a field of the menu added
/// after a dash, emptied it is the usual one.
#[test]
fn the_files_name_typed() {
    let d = synthetic_roll("name-typed", 1);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1500.0));
    settle(&mut h);
    go(&mut h, Step::Export);
    h.run_steps(3);
    let set = |h: &Harness<'_, App>| h.state().settings.roll.get("name").and_then(|v| v.as_str()).map(String::from);
    let name = || By::new().role(Role::TextInput).label("Name");
    let typed = |h: &mut Harness<'_, App>, text: &str| {
        h.get(name()).focus();
        h.run_steps(1);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.key_press(egui::Key::Backspace);
        h.run_steps(2);
        h.get(name()).type_text(text);
        h.run_steps(2);
    };
    typed(&mut h, "{frame}-{nothing}");
    assert_eq!(set(&h), None, "no such field");
    typed(&mut h, "{frame}");
    assert_eq!(set(&h).as_deref(), Some("{frame}"));
    h.get_by_label("Insert a field").click();
    h.run_steps(3);
    h.get_by_label_contains("{film}").click();
    h.run_steps(3);
    assert_eq!(set(&h).as_deref(), Some("{frame}-{film}"));
    typed(&mut h, "");
    assert_eq!(set(&h), None);
}

/// The contact sheet's own choices: how many frames a strip has, the language of its labels,
/// which is kept with the roll's information.
#[test]
fn the_contact_sheet_s_strips_and_language() {
    let d = synthetic_roll("contact-rows", 2);
    let mut h = harness_sized(d.clone(), false, egui::vec2(1400.0, 1500.0));
    settle(&mut h);
    h.state_mut().set(None, "contact-sheet", Some(true.into()));
    h.state_mut().resolve();
    go(&mut h, Step::Export);
    h.run_steps(3);
    h.get(By::new().role(Role::SpinButton).label("Frames per strip")).set_value_accesskit(5.0);
    h.run_steps(3);
    assert_eq!(h.state().settings.roll.get("contact-row").and_then(|v| v.as_integer()), Some(5));
    h.get(By::new().role(Role::ComboBox).label("Labels")).click();
    h.run_steps(3);
    h.get_by_label("Français").click();
    h.run_steps(3);
    assert!(h.state().info.file.says_lang() && h.state().info.file.lang() == plenka_roll::roll::Lang::Fr);
}

/// "exported", said in the bar from the other steps, leads to what was written.
#[test]
fn exported_leads_to_the_files() {
    let d = synthetic_roll("exported-link", 1);
    let mut h = harness(d.clone(), false);
    settle(&mut h);
    export_roll(&mut h);
    wait(&mut h, "the export", |a| !a.exporting());
    h.run_steps(2);
    h.get_by_label("exported").click();
    h.run_steps(3);
    assert_eq!(h.state().step(), Step::Export);
    h.get_by_label_contains("1 file written in ");
}

/// The long edge and the quality of a recipe, by its fields; the export stopped from the
/// Performance window.
#[test]
fn a_recipe_s_numbers_then_stopped() {
    let d = synthetic_roll("recipe-numbers", 2);
    let conf = plenka_roll::testutil::tmp_dir("gui-recipe-numbers");
    let mut h = harness_sized(d.clone(), false, egui::vec2(1500.0, 1500.0));
    h.state_mut().reciping.window.path = Some(conf.join("recipes.toml"));
    settle(&mut h);
    let mut recipes = h.state().library.recipes.clone();
    let at = recipes.list.iter().position(|r| r.name == "jpeg").unwrap();
    recipes.list[at].size = Some(1000);
    h.state_mut().recipes_changed(recipes);
    (h.state_mut().reciping.window.open, h.state_mut().reciping.window.shown) = (true, at);
    h.run_steps(4);
    h.get(By::new().role(Role::SpinButton).label("Reduce to")).set_value_accesskit(640.0);
    h.run_steps(3);
    h.get(By::new().role(Role::Slider).label("Quality")).set_value_accesskit(72.0);
    h.run_steps(3);
    let r = &h.state().library.recipes.list[at];
    assert_eq!((r.size, r.quality), (Some(640), 72));
    h.state_mut().reciping.window.open = false;
    h.run_steps(2);
    export_roll(&mut h);
    h.state_mut().stop_kind("export");
    let e = h.state().export.as_ref().expect("an export");
    assert!(e.cancel.load(Ordering::Relaxed));
    wait(&mut h, "the export's end", |a| a.export.as_ref().is_none_or(|e| e.done.is_some()));
    settle(&mut h);
}
