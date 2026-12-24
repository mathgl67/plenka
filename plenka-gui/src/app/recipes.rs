// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The export recipes' window: the user's recipes (recipes.toml in their
//! configuration folder), added, duplicated, removed and edited; saved on
//! each change that does.

use crate::look;
use super::{slider, App};
use crate::i18n::tr;
use eframe::egui;
use plenka_roll::recipes::{Recipe, Recipes};
use plenka_roll::settings::{ColorSpaceArg, Compression, OutFormat};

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
    /// A name being typed: the recipe's, and what is typed. The recipe takes
    /// it once the field is left, as a signature does.
    pub(super) typing: Option<(String, String)>,
    /// The recipes added since the window opened: no roll names them yet.
    pub(super) fresh: Vec<String>,
    /// The recipe last renamed or removed, which other rolls may name.
    pub(super) gone: Option<String>,
}

/// A name not taken yet: `base`, else `base 2`, `base 3`…
fn free_name(recipes: &Recipes, base: &str) -> String {
    (1..).map(|n| if n == 1 { base.to_string() } else { format!("{base} {n}") }).find(|n| recipes.get(n).is_none()).expect("a free name")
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

impl App {
    /// The recipes' window, when open.
    pub(super) fn recipes_window(&mut self, ctx: &egui::Context) {
        if !self.recipes_window.open {
            return;
        }
        let mut open = true;
        let mut edited = self.recipes.clone();
        let mut renamed = None;
        let mut removed = None;
        let mut typing = self.recipes_window.typing.take();
        let mut left = false;
        egui::Window::new(tr!("Export recipes")).id(egui::Id::unique("recipes")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(egui::RichText::new(tr!("Each recipe writes the positives into its folder of the roll. A roll is exported by the recipes ticked in its Export settings, else by those exported by default.")).weak());
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    for (i, r) in edited.list.iter().enumerate() {
                        if ui.selectable_label(self.recipes_window.shown == i, &r.name).clicked() {
                            self.recipes_window.shown = i;
                        }
                    }
                    ui.add_space(look::GAP);
                    if ui.button(tr!("Add")).clicked() {
                        let name = free_name(&edited, tr!("recipe"));
                        edited.list.push(Recipe::new(&name, OutFormat::Jpeg));
                        self.recipes_window.fresh.push(name);
                        self.recipes_window.shown = edited.list.len() - 1;
                    }
                    let shown = self.recipes_window.shown.min(edited.list.len().saturating_sub(1));
                    if ui.button(tr!("Duplicate")).clicked()
                        && let Some(r) = edited.list.get(shown).cloned()
                    {
                        let name = free_name(&edited, &r.name);
                        self.recipes_window.fresh.push(name.clone());
                        edited.list.insert(shown + 1, Recipe { folder: name.clone(), name, ..r });
                        self.recipes_window.shown = shown + 1;
                    }
                    if ui.add_enabled(edited.list.len() > 1, egui::Button::new(tr!("Remove"))).clicked() {
                        let gone = edited.list.remove(shown);
                        edited.default.retain(|d| *d != gone.name);
                        removed = Some(gone.name);
                        if edited.default.is_empty() {
                            edited.default.push(edited.list[0].name.clone());
                        }
                        self.recipes_window.shown = shown.min(edited.list.len() - 1);
                    }
                });
                ui.add_space(look::WIDE);
                let shown = self.recipes_window.shown.min(edited.list.len().saturating_sub(1));
                if edited.list.get(shown).is_some() {
                    left = self.recipe_fields(ui, &mut edited, shown, &mut typing);
                }
            });
            if let Some(e) = &self.recipes_window.error {
                super::notice::error(ui, e.clone());
            }
            if let Some(gone) = &self.recipes_window.gone {
                super::notice::warning(ui, tr!("Other rolls may still be exported by “{}”: tick another recipe in their Export tab", gone));
            }
            let saved = match &self.recipes_window.path {
                Some(p) => tr!("Saved in {}", p.display()),
                None => tr!("Not saved: the recipes' file did not read (see the report)").to_string(),
            };
            ui.label(egui::RichText::new(saved).weak());
        });
        self.recipes_window.open = open;
        // The name typed is taken once its field is left: by Enter, another
        // field, another recipe, or the window closed.
        let shown = edited.list.get(self.recipes_window.shown).map(|r| r.name.clone());
        let mut refused = None;
        if let Some((from, to)) = typing {
            if !left && open && shown.as_ref() == Some(&from) {
                self.recipes_window.typing = Some((from, to));
            } else {
                let to = to.trim().to_string();
                if to != from && edited.get(&to).is_some() {
                    refused = Some(tr!("a recipe is already named {}", to));
                } else if to != from
                    && !to.is_empty()
                    && let Some(r) = edited.list.iter_mut().find(|r| r.name == from)
                {
                    r.name = to.clone();
                    edited.default.iter_mut().filter(|d| **d == from).for_each(|d| *d = to.clone());
                    renamed = Some((from, to));
                }
            }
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
        if let Some((from, to)) = renamed {
            self.recipe_renamed(&from, &to);
        }
        if edited != self.recipes {
            self.recipes_changed(edited);
        }
        if refused.is_some() {
            self.recipes_window.error = refused;
        }
    }

    /// The fields of recipe `i`, its name kept in `typing` while typed:
    /// true when that field is left.
    fn recipe_fields(&mut self, ui: &mut egui::Ui, recipes: &mut Recipes, i: usize, typing: &mut Option<(String, String)>) -> bool {
        let mut left = false;
        let default_now = recipes.default.contains(&recipes.list[i].name);
        let last_default = default_now && recipes.default.len() == 1;
        let mut default = default_now;
        let r = &mut recipes.list[i];
        let names = self.signatures.names();
        let mut signatures = false;
        egui::Grid::new("recipe").num_columns(2).min_col_width(84.0).show(ui, |ui| {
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
                (r.size, r.signature) = (None, None);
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
            if r.format != OutFormat::Dng {
                signatures |= super::signature::recipe_row(ui, r, &names);
            }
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
            ui.label("");
            ui.add_enabled_ui(!last_default, |ui| crate::widgets::checkbox(ui, &mut default, tr!("Exported by default"))).inner
                .on_hover_text(tr!("By the rolls that tick no recipe"))
                .on_disabled_hover_text(tr!("One recipe at least is exported by default"));
            ui.end_row();
        });
        self.signing.open |= signatures;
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
        self.recipes = edited;
        self.recipes_window.error = problem(&self.recipes);
        if self.recipes_window.error.is_none()
            && let Some(path) = &self.recipes_window.path
            && let Err(e) = self.recipes.save(path)
        {
            self.recipes_window.error = Some(format!("{e:#}"));
        }
    }

    /// A recipe renamed: the default ones and the roll open follow it.
    fn recipe_renamed(&mut self, from: &str, to: &str) {
        let Ok(res) = &self.resolved else { return };
        if res.roll.export.iter().any(|n| n == from) {
            let names: Vec<toml::Value> = res.roll.export.iter().map(|n| toml::Value::String(if n == from { to.to_string() } else { n.clone() })).collect();
            self.set(None, "export", Some(toml::Value::Array(names)));
            self.resolve();
        }
    }
}
