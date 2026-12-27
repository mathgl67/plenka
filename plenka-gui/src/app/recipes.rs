// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The export recipes' window: the user's recipes (recipes.toml in their
//! configuration folder), added, duplicated, removed and edited; saved on
//! each change that does.

use crate::look;
use super::library::{self, free_name, Card, Frame, Typed};
use super::{slider, App};
use crate::i18n::tr;
use eframe::egui;
use plenka_roll::recipes::{Recipe, Recipes};
use plenka_roll::settings::{ColorSpaceArg, Compression, OutFormat};
use std::path::Path;

/// The width of a recipe's fields.
const FIELDS: f32 = 340.0;

const FORMATS: [(OutFormat, &str); 3] = [(OutFormat::Tiff, "TIFF"), (OutFormat::Jpeg, "JPEG"), (OutFormat::Dng, "DNG")];
const SPACES: [(ColorSpaceArg, &str); 3] = [(ColorSpaceArg::Srgb, "sRGB"), (ColorSpaceArg::AdobeRgb, "Adobe RGB"), (ColorSpaceArg::Prophoto, "ProPhoto")];

/// The recipes' window, and what other rolls may not follow.
#[derive(Default)]
pub(super) struct Reciping {
    pub(super) window: library::Window<Recipe>,
    /// The recipes added since the window opened: no roll names them yet.
    pub(super) fresh: Vec<String>,
    /// The recipe last renamed or removed, which other rolls may name.
    pub(super) gone: Option<String>,
}

impl library::Thing for Recipe {
    fn name(&self) -> &str {
        &self.name
    }
    fn rename(&mut self, name: &str) {
        self.name = name.into();
    }
}

/// What `r` writes, in a few words: "JPEG, 1920 px, sRGB".
pub(super) fn in_short(r: &Recipe) -> String {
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
        let files = plenka_roll::convert::positive_paths(&scans, &dir.join(&r.folder), &template, (r.format.ext(), Some(&r.name)), &roll).map_err(|e| format!("{e:#}"))?;
        let file = &files[self.selected.filter(|&i| i < files.len()).unwrap_or(0)];
        Ok(file.strip_prefix(dir).unwrap_or(file).display().to_string())
    }

    /// The recipes' window, when open.
    pub(super) fn recipes_window(&mut self, ctx: &egui::Context) {
        if !self.reciping.window.open {
            return;
        }
        let mut edited = self.library.recipes.clone();
        let mut renamed = None;
        let mut removed = None;
        let mut typing = self.reciping.window.typing.take();
        let mut left = false;
        let saved = self.reciping.window.saved(tr!("Not saved: the recipes' file did not read (see the report)"));
        let about = tr!("Each recipe writes the positives into its folder of the roll. A roll is exported by the recipes ticked in its Export settings, else by those exported by default.");
        let frame = Frame { id: "recipes", title: tr!("Export recipes"), about: format!("{about}\n{saved}"), size: egui::vec2(1120.0, 640.0) };
        let closed = frame.show(ctx, |ui| {
            let (list, rest) = library::columns(ui, ui.available_rect_before_wrap(), library::LIST);
            let this_roll = if self.dir.is_some() { self.exported_by() } else { Vec::new() };
            let Reciping { window, fresh, .. } = &mut self.reciping;
            let (by_default, one) = (edited.default.clone(), edited.list.len() == 1);
            let card = |ui: &mut egui::Ui, r: &Recipe, chosen: bool| {
                let mut lines = vec![in_short(r)];
                let by_default = by_default.contains(&r.name).then(|| tr!("exported by default").to_string());
                let signed = r.signature.as_ref().map(|s| tr!("signed by {}", s));
                let exported = this_roll.contains(&r.name).then(|| tr!("this roll's").to_string());
                let more: Vec<String> = exported.into_iter().chain(by_default).chain(signed).collect();
                if !more.is_empty() {
                    lines.push(more.join(", "));
                }
                library::card(ui, &Card { name: &r.name, lines, chosen, kept: one.then_some(tr!("One recipe at least is kept")) }, None)
            };
            let before = edited.names();
            let copy = |all: &[Recipe], r: Recipe| {
                let name = free_name(&r.name, |n| library::has(all, n));
                Recipe { folder: name.clone(), name, ..r }
            };
            let new = |all: &[Recipe]| Some(Recipe::new(&free_name(tr!("recipe"), |n| library::has(all, n)), OutFormat::Jpeg));
            if let Some((_, gone)) = window.list(ui, ("recipes-list", list), &mut edited.list, card, copy, new) {
                edited.default.retain(|d| *d != gone.name);
                removed = Some(gone.name);
                if edited.default.is_empty() {
                    edited.default.push(edited.list[0].name.clone());
                }
            }
            fresh.extend(edited.names().into_iter().filter(|n| !before.contains(n)));
            let shown = self.reciping.window.shown.min(edited.list.len().saturating_sub(1));
            // A photograph as it writes it, then what sets it.
            let (photo, rest) = library::columns(ui, rest, (rest.width() - FIELDS - 2.0 * look::GAP).max(160.0));
            if let Some(r) = edited.list.get(shown) {
                ui.scope_builder(egui::UiBuilder::new().max_rect(photo), |ui| self.recipe_preview(ui, r));
            }
            // What it writes, always seen under its fields.
            let foot = 44.0;
            library::column(ui, "recipe", rest.with_max_y(rest.bottom() - foot), |ui| {
                self.reciping.window.notices(ui, saved);
                if let Some(gone) = &self.reciping.gone {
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
        let mut refused = None;
        match self.reciping.window.drawn(closed, &edited.list, (typing, left), |n| n, |n| edited.get(n).is_some()) {
            Typed::Taken(to) => refused = Some(tr!("a recipe is already named {}", to)),
            Typed::Renamed(from, to) => {
                edited.list.iter_mut().filter(|r| r.name == from).for_each(|r| r.name = to.clone());
                edited.default.iter_mut().filter(|d| **d == from).for_each(|d| *d = to.clone());
                renamed = Some((from, to));
            }
            _ => {}
        }
        for (from, to) in renamed.iter().map(|(from, to)| (from, Some(to))).chain(removed.iter().map(|r| (r, None))) {
            let fresh = &mut self.reciping.fresh;
            match fresh.iter().position(|f| f == from) {
                Some(k) => {
                    fresh.remove(k);
                    fresh.extend(to.cloned());
                }
                None => self.reciping.gone = Some(from.clone()),
            }
        }
        if !self.reciping.window.open {
            (self.reciping.gone, self.reciping.fresh) = (None, Vec::new());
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
            self.reciping.window.error = refused;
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
        let all = &self.library.recipes;
        let untold = self.reciping.window.changed(library::problem(&all.list, Recipe::check, |n| tr!("two recipes are named {}", n)), |path| all.save(path));
        untold.into_iter().for_each(|e| self.fail(e));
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
