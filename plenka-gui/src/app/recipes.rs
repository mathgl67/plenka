// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The export recipes' window: the user's recipes (recipes.toml in their
//! configuration folder), added, duplicated, removed and edited; saved on
//! each change that does.

use crate::look;
use super::library::{self, free_name, Asked, Card, Frame, Left, Typed};
use super::{slider, App};
use crate::i18n::tr;
use eframe::egui;
use plenka_roll::recipes::{Recipe, Recipes};
use plenka_roll::settings::{ColorSpaceArg, Compression, OutFormat};
use std::path::Path;

/// The width of a recipe's fields, and the least left for its photograph.
const FIELDS: f32 = 340.0;
const PHOTO: f32 = 240.0;

const FORMATS: [(OutFormat, &str); 3] = [(OutFormat::Tiff, "TIFF"), (OutFormat::Jpeg, "JPEG"), (OutFormat::Dng, "DNG")];
const SPACES: [(ColorSpaceArg, &str); 3] = [(ColorSpaceArg::Srgb, "sRGB"), (ColorSpaceArg::AdobeRgb, "Adobe RGB"), (ColorSpaceArg::Prophoto, "ProPhoto")];

/// The recipes' window: open, the recipe shown, what does not do; and
/// where the recipes are saved (none in the tests, or when the file did
/// not read: it is left as it is).
pub(super) struct RecipesWindow {
    pub(super) path: Option<std::path::PathBuf>,
    pub(super) open: bool,
    pub(super) shown: usize,
    pub(super) error: Option<String>,
    /// A name being typed ([`library::typed`]).
    pub(super) typing: Option<(String, String)>,
    /// The recipes added since the window opened: no roll names them yet.
    pub(super) fresh: Vec<String>,
    /// The recipe last renamed or removed, which other rolls may name.
    pub(super) gone: Option<String>,
}

/// What does not do in `recipes`, the first thing.
fn problem(recipes: &Recipes) -> Option<String> {
    for (i, r) in recipes.list.iter().enumerate() {
        if let Err(e) = r.check() {
            return Some(format!("{e:#}"));
        }
        if recipes.list[..i].iter().any(|o| o.name == r.name) {
            return Some(tr!("two recipes are named {}", r.name));
        }
    }
    None
}

/// What `r` writes, in a few words: "JPEG, 1920 px, sRGB".
fn in_short(r: &Recipe) -> String {
    let format = FORMATS.iter().find(|f| f.0 == r.format).map_or("", |f| f.1);
    if r.format == OutFormat::Dng {
        return format.into();
    }
    let size = r.size.map_or_else(|| tr!("full size").to_string(), |s| format!("{s} px"));
    let space = SPACES.iter().find(|s| s.0 == r.color_space).map_or("", |s| s.1);
    let ratio = r.ratio.map_or_else(String::new, |(w, h)| format!(", {w}:{h}"));
    format!("{format}, {size}{ratio}, {space}")
}

impl App {
    /// The file `r` writes of the frame selected, else of the first one (of
    /// a roll made up, without one open), from the roll's folder; or why it
    /// writes none.
    fn example(&self, r: &Recipe) -> Result<String, String> {
        let made_up = (Path::new("2026-014"), vec![(1, Path::new("2026-014/01.tiff")), (2, Path::new("2026-014/02.tiff"))]);
        let (dir, scans) = match &self.dir {
            Some(d) if !self.frames.is_empty() => (d.as_path(), self.frames.iter().map(|f| (f.number, f.path.as_path())).collect()),
            _ => made_up,
        };
        let roll = self.info.file.roll().unwrap_or_default();
        let named = self.resolved.as_ref().ok().and_then(|a| a.roll.name.clone());
        let template = r.file_name.clone().or(named).unwrap_or_else(|| plenka_roll::files::NAME.into());
        let files = plenka_roll::convert::positive_paths(&scans, &dir.join(&r.folder), &template, r.format.ext(), &roll).map_err(|e| format!("{e:#}"))?;
        let file = &files[self.selected.filter(|&i| i < files.len()).unwrap_or(0)];
        Ok(file.strip_prefix(dir).unwrap_or(file).display().to_string())
    }

    /// The recipes' window, when open.
    pub(super) fn recipes_window(&mut self, ctx: &egui::Context) {
        if !self.recipes_window.open {
            return;
        }
        let mut edited = self.library.recipes.clone();
        let mut renamed = None;
        let mut removed = None;
        let mut typing = self.recipes_window.typing.take();
        let mut left = false;
        let saved = match &self.recipes_window.path {
            Some(p) => tr!("Saved in {}", p.display()),
            None => tr!("Not saved: the recipes' file did not read (see the report)").to_string(),
        };
        let about = tr!("Each recipe writes the positives into its folder of the roll. A roll is exported by the recipes ticked in its Export settings, else by those exported by default.");
        let frame = Frame { id: "recipes", title: tr!("Export recipes"), about: format!("{about}\n{saved}"), size: egui::vec2(1080.0, 640.0) };
        let closed = frame.show(ctx, |ui| {
            let (list, rest) = library::columns(ui, ui.available_rect_before_wrap(), library::LIST);
            library::column(ui, "recipes-list", list, |ui| {
                let shown = self.recipes_window.shown.min(edited.list.len().saturating_sub(1));
                let mut asked = None;
                for (i, r) in edited.list.iter().enumerate() {
                    let mut lines = vec![in_short(r)];
                    let by_default = edited.default.contains(&r.name).then(|| tr!("exported by default").to_string());
                    let signed = r.signature.as_ref().map(|s| tr!("signed by {}", s));
                    let more: Vec<String> = by_default.into_iter().chain(signed).collect();
                    if !more.is_empty() {
                        lines.push(more.join(", "));
                    }
                    let kept = (edited.list.len() == 1).then_some(tr!("One recipe at least is kept"));
                    let card = Card { name: &r.name, lines, chosen: i == shown, kept };
                    asked = library::card(ui, &card, None).map(|a| (i, a)).or(asked);
                }
                match asked {
                    Some((i, Asked::Show)) => self.recipes_window.shown = i,
                    Some((i, Asked::Duplicate)) => {
                        let r = edited.list[i].clone();
                        let name = free_name(&r.name, |n| edited.get(n).is_some());
                        self.recipes_window.fresh.push(name.clone());
                        edited.list.insert(i + 1, Recipe { folder: name.clone(), name, ..r });
                        self.recipes_window.shown = i + 1;
                    }
                    Some((i, Asked::Remove)) => {
                        let gone = edited.list.remove(i);
                        edited.default.retain(|d| *d != gone.name);
                        removed = Some(gone.name);
                        if edited.default.is_empty() {
                            edited.default.push(edited.list[0].name.clone());
                        }
                        self.recipes_window.shown = if shown > i { shown - 1 } else { shown }.min(edited.list.len() - 1);
                    }
                    None => {}
                }
                ui.add_space(look::TIGHT);
                if ui.button(tr!("Add")).clicked() {
                    let name = free_name(tr!("recipe"), |n| edited.get(n).is_some());
                    edited.list.push(Recipe::new(&name, OutFormat::Jpeg));
                    self.recipes_window.fresh.push(name);
                    self.recipes_window.shown = edited.list.len() - 1;
                }
            });
            let shown = self.recipes_window.shown.min(edited.list.len().saturating_sub(1));
            // A photograph as it writes it, where there is room.
            let (rest, photo) = if rest.width() > FIELDS + PHOTO { library::columns(ui, rest, FIELDS) } else { (rest, egui::Rect::NOTHING) };
            if photo.is_positive() && let Some(r) = edited.list.get(shown) {
                ui.scope_builder(egui::UiBuilder::new().max_rect(photo), |ui| self.recipe_preview(ui, r));
            }
            // What it writes, always seen under its fields.
            let foot = 44.0;
            library::column(ui, "recipe", rest.with_max_y(rest.bottom() - foot), |ui| {
                if let Some(e) = &self.recipes_window.error {
                    super::notice::error(ui, e.clone());
                } else if self.recipes_window.path.is_none() {
                    super::notice::warning(ui, saved);
                }
                if let Some(gone) = &self.recipes_window.gone {
                    super::notice::warning(ui, tr!("Other rolls may still be exported by “{}”: tick another recipe in their Export tab", gone));
                }
                if edited.list.get(shown).is_some() {
                    left = Self::recipe_fields(ui, &mut edited, shown, &mut typing);
                }
            });
            if let Some(r) = edited.list.get(shown) {
                ui.scope_builder(egui::UiBuilder::new().max_rect(rest.with_min_y(rest.bottom() - foot + look::GAP)), |ui| {
                    ui.weak(tr!("For example"));
                    match self.example(r) {
                        Ok(file) => ui.add(egui::Label::new(file).truncate()),
                        Err(e) => ui.add(egui::Label::new(egui::RichText::new(&e).color(ui.visuals().error_fg_color)).truncate()).on_hover_text(e),
                    }
                });
            }
        });
        let open = closed == Left::No;
        self.recipes_window.open = open;
        // The name typed is taken once its field is left: by Enter, another
        // field, another recipe, or the window closed.
        let shown = edited.list.get(self.recipes_window.shown).map(|r| r.name.clone());
        let mut refused = None;
        let left = left || !open || typing.as_ref().is_some_and(|t| shown.as_ref() != Some(&t.0));
        match library::typed(typing, left, |n| edited.get(n).is_some()) {
            Typed::Still(typing) => self.recipes_window.typing = Some(typing),
            Typed::Taken(to) => refused = Some(tr!("a recipe is already named {}", to)),
            Typed::Renamed(from, to) => {
                edited.list.iter_mut().filter(|r| r.name == from).for_each(|r| r.name = to.clone());
                edited.default.iter_mut().filter(|d| **d == from).for_each(|d| *d = to.clone());
                renamed = Some((from, to));
            }
            Typed::Same => {}
        }
        for (from, to) in renamed.iter().map(|(from, to)| (from, Some(to))).chain(removed.iter().map(|r| (r, None))) {
            let fresh = &mut self.recipes_window.fresh;
            match fresh.iter().position(|f| f == from) {
                Some(k) => {
                    fresh.remove(k);
                    fresh.extend(to.cloned());
                }
                None => self.recipes_window.gone = Some(from.clone()),
            }
        }
        if !open {
            (self.recipes_window.gone, self.recipes_window.fresh) = (None, Vec::new());
        }
        if let Some(gone) = removed {
            self.recipe_renamed(&gone, None);
        }
        if let Some((from, to)) = renamed {
            self.recipe_renamed(&from, Some(&to));
        }
        if edited != self.library.recipes {
            self.recipes_changed(edited);
        }
        if refused.is_some() {
            self.recipes_window.error = refused;
        }
    }

    /// The fields of recipe `i`, its name kept in `typing` while typed:
    /// true when that field is left.
    fn recipe_fields(ui: &mut egui::Ui, recipes: &mut Recipes, i: usize, typing: &mut Option<(String, String)>) -> bool {
        let mut left = false;
        let default_now = recipes.default.contains(&recipes.list[i].name);
        let last_default = default_now && recipes.default.len() == 1;
        let mut default = default_now;
        let r = &mut recipes.list[i];
        let file_names = |ui: &mut egui::Ui, r: &mut Recipe| {
            let label = ui.label(tr!("File names"));
            let mut names = r.file_name.clone().unwrap_or_default();
            if ui
                .add(egui::TextEdit::singleline(&mut names).desired_width(150.0).hint_text(tr!("the roll's")))
                .labelled_by(label.id)
                .on_hover_text(tr!("Names of this recipe's own, as the roll's Name: else the roll's"))
                .changed()
            {
                r.file_name = (!names.trim().is_empty()).then(|| names.trim().to_string());
            }
            ui.end_row();
        };
        let group = |id: &str| egui::Grid::new(id).num_columns(2).min_col_width(104.0);
        crate::widgets::heading(ui, tr!("File"));
        group("recipe-file").show(ui, |ui| {
            let label = ui.label(tr!("Recipe"));
            let mut name = typing.as_ref().filter(|t| t.0 == r.name).map_or_else(|| r.name.clone(), |t| t.1.clone());
            let field = ui.add(egui::TextEdit::singleline(&mut name).desired_width(150.0)).labelled_by(label.id);
            left = field.lost_focus();
            if field.changed() {
                *typing = Some((r.name.clone(), name));
            }
            ui.end_row();
            let label = ui.label(tr!("Folder"));
            ui.add(egui::TextEdit::singleline(&mut r.folder).desired_width(150.0)).labelled_by(label.id).on_hover_text(tr!("In the roll's folder"));
            ui.end_row();
            file_names(ui, r);
            ui.label("");
            ui.add_enabled_ui(!last_default, |ui| crate::widgets::checkbox(ui, &mut default, tr!("Exported by default"))).inner
                .on_hover_text(tr!("By the rolls that tick no recipe"))
                .on_disabled_hover_text(tr!("One recipe at least is exported by default"));
            ui.end_row();
        });
        ui.add_space(look::GAP);
        crate::widgets::heading(ui, tr!("Picture"));
        group("recipe-picture").show(ui, |ui| {
            let label = ui.label(tr!("Format"));
            let now = FORMATS.iter().find(|f| f.0 == r.format).map_or("", |f| f.1);
            egui::ComboBox::from_id_salt("recipe-format")
                .selected_text(now)
                .show_ui(ui, |ui| {
                    for (f, n) in FORMATS {
                        ui.selectable_value(&mut r.format, f, n);
                    }
                })
                .response
                .labelled_by(label.id);
            ui.end_row();
            if r.format == OutFormat::Dng {
                (r.size, r.signature, r.ratio) = (None, None, None);
            } else {
                let mut on = r.size.is_some();
                let check = crate::widgets::checkbox(ui, &mut on, tr!("Reduce to"));
                if check.changed() {
                    r.size = on.then_some(r.size.unwrap_or(1920));
                }
                ui.horizontal(|ui| {
                    let mut px = r.size.unwrap_or(1920);
                    let drag = ui.add_enabled(on, egui::DragValue::new(&mut px).range(16..=20000).speed(10).suffix(" px")).labelled_by(check.id);
                    if drag.changed() {
                        r.size = Some(px);
                    }
                    ui.label(tr!("long edge"));
                });
                ui.end_row();
                super::border::ratio_rows(ui, r);
                let label = ui.label(tr!("Color space"));
                let now = SPACES.iter().find(|s| s.0 == r.color_space).map_or("", |s| s.1);
                egui::ComboBox::from_id_salt("recipe-space")
                    .selected_text(now)
                    .show_ui(ui, |ui| {
                        for (c, n) in SPACES {
                            ui.selectable_value(&mut r.color_space, c, n);
                        }
                    })
                    .response
                    .labelled_by(label.id)
                    .on_hover_text(tr!("Wider spaces keep saturated colors sRGB clips: for 16-bit TIFF and editing"));
                ui.end_row();
            }
            match r.format {
                OutFormat::Jpeg => {
                    let label = ui.label(tr!("Quality"));
                    let mut q = r.quality as f32;
                    if ui.add(slider(&mut q, 50.0..=100.0).step_by(1.0).fixed_decimals(0)).labelled_by(label.id).changed() {
                        r.quality = q.round() as u8;
                    }
                    ui.end_row();
                }
                OutFormat::Tiff => {
                    let label = ui.label(tr!("Bits"));
                    egui::ComboBox::from_id_salt("recipe-bits")
                        .selected_text(r.bits.to_string())
                        .show_ui(ui, |ui| {
                            for b in [8u8, 16] {
                                ui.selectable_value(&mut r.bits, b, b.to_string());
                            }
                        })
                        .response
                        .labelled_by(label.id);
                    ui.end_row();
                }
                OutFormat::Dng => {}
            }
            if r.format != OutFormat::Jpeg {
                ui.label(tr!("Compression"));
                let mut on = r.compression == Compression::Lossless;
                let hint = tr!("Smaller files, the pixels kept exactly (16-bit color scans about a third smaller, grainy B&W less); every program reads them. Without it the files write faster");
                if crate::widgets::checkbox(ui, &mut on, tr!("lossless")).on_hover_text(hint).changed() {
                    r.compression = if on { Compression::Lossless } else { Compression::None };
                }
                ui.end_row();
            }
        });
        // As 0.4.0's recipes: the roll chooses, now.
        if let Some(s) = r.signature.clone() {
            ui.add_space(look::GAP);
            let mut signs = true;
            let hint = tr!("A signature of the recipe's own, from plenka 0.4.0, until a roll chooses one in its Export tab; unticked, it goes for good");
            if crate::widgets::checkbox(ui, &mut signs, tr!("signed by {}", s)).on_hover_text(hint).changed() {
                r.signature = None;
            }
        }
        let name = recipes.list[i].name.clone();
        if default != default_now {
            if default {
                recipes.default.push(name);
            } else {
                recipes.default.retain(|d| *d != name);
            }
        }
        left
    }

    /// The recipes edited: kept, and saved when they do.
    pub(super) fn recipes_changed(&mut self, edited: Recipes) {
        self.library.recipes = edited;
        self.recipes_window.error = problem(&self.library.recipes);
        if self.recipes_window.error.is_none()
            && let Some(path) = &self.recipes_window.path
            && let Err(e) = self.library.recipes.save(path)
        {
            self.recipes_window.error = Some(format!("{e:#}"));
        }
    }

    /// A recipe renamed, or gone: the roll open follows.
    fn recipe_renamed(&mut self, from: &str, to: Option<&str>) {
        let Ok(res) = &self.resolved else { return };
        let roll = res.roll.clone();
        let mut changed = false;
        for (key, names) in [("export", &roll.export), ("signature-on", &roll.signature_on), ("border-on", &roll.border_on)] {
            // One gone that exports the roll is told in its Export tab.
            if names.iter().any(|n| n == from) && (to.is_some() || key != "export") {
                let names: Vec<toml::Value> = names.iter().filter_map(|n| if n == from { to } else { Some(n.as_str()) }).map(|n| toml::Value::String(n.into())).collect();
                self.set(None, key, (!names.is_empty()).then_some(toml::Value::Array(names)));
                changed = true;
            }
        }
        if changed {
            self.resolve();
        }
    }
}
