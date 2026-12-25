// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Export tab: the positives' names, the recipes the roll is exported
//! by, its signature and its border, the contact sheet (the roll's settings,
//! saved in plenka.toml, which change no preview), the files the export
//! writes, and the export.

use crate::look;
use crate::i18n::{t, tr};
use crate::keymap::{hint, Act};
use crate::widgets;
use super::settings_panel::{text_key, weak, Change};
use super::{border, notice, value_text, App};
use eframe::egui;
use plenka_roll::borders::Choice;
use plenka_roll::recipes::{Recipe, Signed};
use plenka_roll::settings::{ConvertArgs, OutFormat};
use std::sync::atomic::Ordering;

/// The contact sheet's turns of the strips: value, name.
pub(super) const TURNS: [(&str, &str); 3] = [("auto", "auto"), ("0", "as scanned"), ("180", "upside down")];

/// The contact sheet's page orientations: value, name.
pub(super) const PAGES: [(&str, &str); 3] = [("auto", "auto"), ("portrait", "portrait"), ("landscape", "landscape")];

/// The names' column, points.
const NAMES: f32 = 96.0;

/// What a roll gives its positives when they are exported, chosen among the
/// user's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Signature,
    Border,
}

impl Mark {
    fn key(self) -> &'static str {
        match self { Mark::Signature => "signature", Mark::Border => "border" }
    }

    fn name(self) -> &'static str {
        match self { Mark::Signature => tr!("Signature"), Mark::Border => tr!("Border") }
    }

    /// What having none is called.
    fn none(self) -> &'static str {
        match self { Mark::Signature => tr!("no signature"), Mark::Border => tr!("no border") }
    }

    fn hint(self) -> &'static str {
        match self { Mark::Signature => tr!("Laid over the roll's positives, by the recipes ticked under it"), Mark::Border => tr!("Around the roll's positives, by the recipes ticked under it") }
    }

    fn library(self) -> &'static str {
        match self { Mark::Signature => tr!("Your signatures and watermarks, for all your rolls: a text or a picture"), Mark::Border => tr!("Your borders, for all your rolls: added, edited, removed") }
    }

    fn edit(self) -> &'static str {
        match self { Mark::Signature => tr!("Edit the signatures"), Mark::Border => tr!("Edit the borders") }
    }

    /// Its box for `recipe`, named.
    fn on(self, recipe: &str) -> String {
        match self { Mark::Signature => tr!("Signature on {}", recipe), Mark::Border => tr!("Border on {}", recipe) }
    }

    fn taken(self, r: &Recipe) -> bool {
        match self { Mark::Signature => r.signature.signs(), Mark::Border => r.border }
    }

    fn take(self, r: &mut Recipe, on: bool) {
        match self {
            Mark::Signature => r.signature = if on { Signed::Roll } else { Signed::No },
            Mark::Border => r.border = on,
        }
    }
}

/// A list of `names` (as written, as shown) labelled by `label`, `now`
/// chosen; `unset`: what no choice is called, what "none" is, and whether it
/// is offered too. The choice made.
fn choose(ui: &mut egui::Ui, id: (&str, u32), label: egui::Id, now: Option<&str>, (unset, no, offer): (&str, &str, bool), names: &[(String, String)], hint: &str) -> Option<Option<String>> {
    let none = plenka_roll::signatures::NONE;
    let shown = |v: Option<&str>| match v {
        None => unset.to_string(),
        Some(v) if v == none => no.to_string(),
        Some(v) => names.iter().find(|n| n.0 == v).map_or(v, |n| n.1.as_str()).to_string(),
    };
    let mut to = None;
    let offered = std::iter::once(None).chain(offer.then_some(Some(none))).chain(names.iter().map(|n| Some(n.0.as_str())));
    egui::ComboBox::from_id_salt(("export-mark", id))
        .width(140.0)
        .truncate()
        .selected_text(shown(now))
        .show_ui(ui, |ui| {
            for v in offered {
                if ui.selectable_label(v == now, shown(v)).clicked() && v != now {
                    to = Some(v.map(str::to_string));
                }
            }
        })
        .response
        .labelled_by(label)
        .on_hover_text(hint);
    to
}

/// What an export of the selection does.
pub(super) fn part_hint() -> &'static str {
    tr!("The positives of the selected frames only, as in an export of the whole roll: their files replaced, the others and the contact sheet left as they are")
}

impl App {
    /// The Export tab.
    pub(super) fn export_panel(&mut self, ui: &mut egui::Ui) {
        let Ok(res) = &self.resolved else {
            let e = self.resolved.as_ref().err().cloned().unwrap_or_default();
            notice::error(ui, e);
            return;
        };
        let roll = res.roll.clone();
        // The recipes ticked: the roll's, else the user's default ones.
        let chosen: Vec<String> = if roll.export.is_empty() { self.library.recipes.default.clone() } else { roll.export.clone() };
        let mut set = None;
        widgets::heading(ui, tr!("Positives"));
        egui::Grid::new("export").num_columns(2).min_col_width(NAMES).show(ui, |ui| {
            // Each row drawn; the last one changed wins, as one change
            // comes at a time.
            let name = self.name_row(ui, &roll);
            let recipes = self.recipe_rows(ui, &chosen);
            set = recipes.or(name);
        });
        ui.add_space(look::GAP);
        widgets::heading(ui, tr!("Signature and border"));
        egui::Grid::new("export-dress").num_columns(2).min_col_width(NAMES).show(ui, |ui| {
            self.mark_rows(ui, Mark::Signature, &chosen);
            self.mark_rows(ui, Mark::Border, &chosen);
        });
        ui.add_space(look::GAP);
        widgets::heading(ui, tr!("Contact sheet"));
        set = self.contact_rows(ui, &roll).or(set);
        if let Some((key, v)) = set {
            self.set(None, key, v);
            self.resolve();
        }
        ui.add_space(look::GAP);
        widgets::heading(ui, tr!("Frames"));
        let selected = self.selection();
        self.export_part &= !selected.is_empty();
        let whole = widgets::Segment::new(false, tr!("Whole roll")).hover(tr!("Every frame, the folders emptied first"));
        let part = widgets::Segment::new(true, tr!("Selection ({})", selected.len())).hover(part_hint()).enabled(!selected.is_empty());
        widgets::segmented(ui, &mut self.export_part, &[whole, part], true);
        ui.add_space(look::GAP);
        widgets::heading(ui, tr!("Files"));
        self.export_files(ui, &roll);
        ui.add_space(look::GAP);
        self.export_button(ui, true);
    }

    /// The positives' name (`--name`), typed: the setting it changes.
    fn name_row(&mut self, ui: &mut egui::Ui, roll: &ConvertArgs) -> Option<Change> {
        let mut set = None;
        let label = ui.label(tr!("Name"));
        let tk = text_key(None, "name");
        let mut text = self.panel.texts.get(&tk).cloned().unwrap_or_else(|| roll.name.clone().unwrap_or_else(|| plenka_roll::files::NAME.into()));
        let r = ui
            .add(egui::TextEdit::singleline(&mut text).desired_width(150.0).hint_text(plenka_roll::files::NAME))
            .labelled_by(label.id)
            .on_hover_text(tr!("The positives' names: {number} (the roll's, else its folder's name), {frame} (01, 02…), {roll} (the folder's name), {scan} (the scan's file name)"));
        if r.changed() {
            let name = text.trim();
            if name.is_empty() || name == plenka_roll::files::NAME {
                set = Some(("name", None));
            } else if plenka_roll::files::parse_name(name).is_ok() {
                set = Some(("name", Some(toml::Value::String(name.into()))));
            }
            self.panel.texts.insert(tk, text);
        } else if r.lost_focus() {
            self.panel.texts.remove(&tk);
        }
        ui.end_row();
        set
    }

    /// A box per recipe, the roll's ticked; those the roll names that do
    /// not exist; the recipes' window. The setting changed.
    fn recipe_rows(&mut self, ui: &mut egui::Ui, chosen: &[String]) -> Option<Change> {
        let mut set = None;
        let mut label = Some(ui.label(tr!("Recipes")));
        for recipe in &self.library.recipes.list {
            if label.is_none() {
                ui.label("");
            }
            label = None;
            let mut on = chosen.contains(&recipe.name);
            // The last one stays: a roll is exported by one at least.
            let last = on && chosen.len() == 1;
            let check = ui
                .add_enabled_ui(!last, |ui| crate::widgets::checkbox(ui, &mut on, &recipe.name))
                .inner
                .on_hover_text(format!("{}/: {}", recipe.folder, recipe.summary()))
                .on_disabled_hover_text(tr!("The roll is exported by one recipe at least"));
            if check.changed() {
                let names: Vec<toml::Value> = self.library.recipes.list.iter().filter(|r| if r.name == recipe.name { on } else { chosen.contains(&r.name) }).map(|r| toml::Value::String(r.name.clone())).collect();
                set = Some(("export", Some(toml::Value::Array(names))));
            }
            ui.end_row();
        }
        // Named by the roll, not among the recipes.
        for gone in chosen.iter().filter(|n| self.library.recipes.get(n).is_none()) {
            ui.label("");
            notice::error(ui, tr!("{}: no such recipe", gone));
            ui.end_row();
        }
        ui.label("");
        if ui.button(tr!("Recipes…")).on_hover_text(tr!("Your export recipes: what each one writes, into which folder")).clicked() {
            self.recipes_window.open = true;
        }
        ui.end_row();
        set
    }

    /// The signature's rows, or the border's: the roll's, the recipes that
    /// take it, the selected frames' own.
    fn mark_rows(&mut self, ui: &mut egui::Ui, mark: Mark, chosen: &[String]) {
        let key = mark.key();
        let names: Vec<(String, String)> = match mark {
            Mark::Signature => self.library.signatures.names().into_iter().map(|n| (n.clone(), n)).collect(),
            Mark::Border => self.library.borders.names().into_iter().map(|n| (n.clone(), border::shown_name(&n).to_string())).collect(),
        };
        let recipes: Vec<&Recipe> = chosen.iter().filter_map(|c| self.library.recipes.get(c)).filter(|r| r.format != OutFormat::Dng).collect();
        // A signature an old recipe names itself: none is said, then.
        let by_recipe = mark == Mark::Signature && recipes.iter().any(|r| matches!(r.signature, Signed::Named(_)));
        let roll = self.settings.roll.get(key).map(value_text);
        let label = ui.label(mark.name());
        let (mut to, mut edit) = (None, false);
        ui.horizontal(|ui| {
            let unset = (if by_recipe { tr!("as the recipes say") } else { mark.none() }, mark.none(), by_recipe);
            to = choose(ui, (key, 0), label.id, roll.as_deref(), unset, &names, mark.hint());
            let b = ui.button(tr!("Edit…")).on_hover_text(mark.library());
            b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, mark.edit()));
            edit = b.clicked();
        });
        ui.end_row();
        // The recipes it goes on.
        ui.label("");
        let mut ticked = None;
        ui.horizontal_wrapped(|ui| {
            if recipes.is_empty() {
                ui.weak(tr!("not on DNG"));
                return;
            }
            ui.weak(tr!("on:"));
            for r in &recipes {
                let mut on = mark.taken(r);
                let c = widgets::checkbox(ui, &mut on, &r.name).on_hover_text(tr!("Kept in the recipe: for all the rolls exported by it"));
                c.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, mark.on(&r.name)));
                if c.changed() {
                    ticked = Some((r.name.clone(), on));
                }
            }
        });
        ui.end_row();
        let named = |v: Option<String>| v.is_some_and(|v| v != plenka_roll::signatures::NONE);
        let anywhere = named(roll.clone()) || self.settings.frames.values().any(|t| named(t.get(key).map(value_text)));
        if anywhere && !recipes.iter().any(|r| mark.taken(r)) {
            ui.label("");
            notice::warning(ui, tr!("On no file: tick a recipe it goes on").to_string());
            ui.end_row();
        }
        let mut set: Vec<(Option<u32>, Option<String>)> = to.into_iter().map(|v| (None, v)).collect();
        // The selected frames' own, the active one's shown.
        if let Some(n) = self.selected.and_then(|i| self.frames.get(i)).map(|f| f.number) {
            let own = self.settings.frames.get(&n).and_then(|t| t.get(key)).map(value_text);
            let all = self.selection();
            let label = ui.label(if all.len() > 1 { tr!("{} frames", all.len()) } else { tr!("Frame {}", n) });
            if let Some(v) = choose(ui, (key, n), label.id, own.as_deref(), (tr!("as the roll"), mark.none(), true), &names, tr!("The selected frames' own, in place of the roll's")) {
                set.extend(all.iter().map(|&i| (Some(self.frames[i].number), v.clone())));
            }
            ui.end_row();
        }
        // A name the user's file no longer has.
        let used = |t: &toml::Table| t.get(key).map(value_text);
        let gone: std::collections::BTreeSet<String> = std::iter::once(&self.settings.roll).chain(self.settings.frames.values()).filter_map(used).filter(|v| self.unknown(mark, v)).collect();
        for name in gone {
            ui.label("");
            notice::error(ui, match mark { Mark::Signature => tr!("{}: no such signature", name), Mark::Border => tr!("{}: no such border", name) });
            ui.end_row();
        }
        if let Some((name, on)) = ticked {
            let mut recipes = self.library.recipes.clone();
            recipes.list.iter_mut().filter(|r| r.name == name).for_each(|r| mark.take(r, on));
            self.recipes_changed(recipes);
        }
        if edit {
            let shown = roll.and_then(|r| names.iter().position(|n| n.0 == r));
            let (open, at) = match mark { Mark::Signature => (&mut self.signing.open, &mut self.signing.shown), Mark::Border => (&mut self.bordering.open, &mut self.bordering.shown) };
            (*open, *at) = (true, shown.unwrap_or(*at));
        }
        if !set.is_empty() {
            for (n, v) in set {
                self.set(n, key, v.map(toml::Value::String));
            }
            self.resolve();
        }
    }

    /// Whether `value` names a signature or a border that is not among the
    /// user's.
    fn unknown(&self, mark: Mark, value: &str) -> bool {
        match mark {
            Mark::Signature => self.library.signatures.chosen(value).is_err(),
            Mark::Border => Choice::parse(value).is_ok_and(|c| self.library.borders.chosen(&c).is_err()),
        }
    }

    /// The contact sheet, and how it is laid out when asked. The setting
    /// changed.
    fn contact_rows(&mut self, ui: &mut egui::Ui, roll: &ConvertArgs) -> Option<Change> {
        let mut set = None;
        let mut contact = roll.contact_sheet;
        let check = widgets::checkbox(ui, &mut contact, tr!("Make a contact sheet")).on_hover_text(tr!("A one-page PDF of the roll, frames as on the film, with the roll's information"));
        if check.changed() {
            set = Some(("contact-sheet", contact.then_some(toml::Value::Boolean(true))));
        }
        if !contact {
            return set;
        }
        ui.indent("contact", |ui| {
            egui::Grid::new("contact-sheet").num_columns(2).min_col_width(NAMES - ui.spacing().indent).show(ui, |ui| {
                let mut on = roll.contact_row.is_some();
                let check = widgets::checkbox(ui, &mut on, tr!("Per strip")).on_hover_text(tr!("Frames per strip, for scans that do not record their place in the holder; off: from the frame size"));
                if check.changed() {
                    set = Some(("contact-row", on.then_some(toml::Value::Integer(6))));
                }
                let mut n = roll.contact_row.unwrap_or(6);
                ui.scope(|ui| {
                    if !on {
                        weak(ui);
                    }
                    if ui.add(egui::DragValue::new(&mut n).range(1..=40).suffix(tr!(" frames"))).labelled_by(check.id).changed() {
                        set = Some(("contact-row", Some(toml::Value::Integer(n as i64))));
                    }
                });
                ui.end_row();
                let hover = tr!("Turn the strips: auto, upside down when most frames are brighter at the bottom");
                if let Some(c) = self.choice_row(ui, tr!("Strips"), "contact-turn", &TURNS, hover) {
                    set = Some(c);
                }
                let hover = tr!("The page: auto, landscape when the frames are drawn larger");
                if let Some(c) = self.choice_row(ui, tr!("Page"), "contact-orientation", &PAGES, hover) {
                    set = Some(c);
                }
            });
        });
        set
    }

    /// A row choosing the roll's `key` among `choices` (value, name), "auto"
    /// written as no key. The setting changed.
    fn choice_row(&self, ui: &mut egui::Ui, label: &str, key: &'static str, choices: &[(&'static str, &'static str)], hover: &str) -> Option<Change> {
        let mut set = None;
        let combo_label = ui.label(label);
        let now = self.settings.roll.get(key).map_or("auto".to_string(), value_text);
        let shown = choices.iter().find(|x| x.0 == now).map_or(now.as_str(), |x| t(x.1));
        egui::ComboBox::from_id_salt(key)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for &(v, n) in choices {
                    if ui.selectable_label(now == v, t(n)).clicked() {
                        set = Some((key, (v != "auto").then(|| toml::Value::String(v.into()))));
                    }
                }
            })
            .response
            .labelled_by(combo_label.id)
            .on_hover_text(hover);
        ui.end_row();
        set
    }

    /// Where the export writes: each recipe's first file (of the frames
    /// exported), the contact sheet; or why it cannot.
    fn export_files(&self, ui: &mut egui::Ui, roll: &ConvertArgs) {
        let first = self.selection().first().copied().filter(|_| self.export_part).unwrap_or(0);
        if let Some(dir) = &self.dir {
            // The name being typed, or the one set; each recipe's first file.
            let typed = self.panel.texts.get(&text_key(None, "name")).filter(|t| !t.trim().is_empty()).map(|t| plenka_roll::files::parse_name(t.trim()).map(|_| ()));
            match (typed, self.export_outputs()) {
                (Some(Err(e)), _) | (_, Err(e)) => {
                    notice::error(ui, e);
                }
                (_, Ok(outputs)) => {
                    let mut lines: Vec<String> = outputs.get(first).into_iter().flatten().map(|o| o.path.strip_prefix(dir).unwrap_or(&o.path).display().to_string()).map(|p| format!("{p}…")).collect();
                    if let Some(c) = self.export_args().and_then(|a| a.contact).filter(|_| roll.contact_sheet && !self.export_part) {
                        lines.push(c.strip_prefix(dir).unwrap_or(&c).display().to_string());
                    }
                    lines.insert(0, tr!("Into {}:", format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR)));
                    ui.label(egui::RichText::new(lines.join("\n")).weak());
                }
            }
        }
    }

    /// Whether the roll can be exported now.
    pub(super) fn export_ready(&self) -> bool {
        self.dir.is_some() && self.resolved.is_ok() && !self.frames.is_empty() && self.export_outputs().is_ok()
    }

    /// Whether an export can start: the roll ready, none under way.
    pub(super) fn can_export(&self) -> bool {
        self.export_ready() && self.export.as_ref().is_none_or(|e| e.done.is_some())
    }

    /// The export of the selected frames asked: nothing emptied, so nothing
    /// to ask about.
    pub(super) fn ask_export_selection(&mut self, ctx: &egui::Context) {
        let part = self.selection();
        if !part.is_empty() && self.can_export() {
            self.start_export(ctx, Vec::new(), Some(&part));
        }
    }

    /// What the Export tab's button does: the whole roll, or the selection.
    pub(super) fn export_as_shown(&mut self, ctx: &egui::Context) {
        if self.export_part && !self.selection().is_empty() {
            self.ask_export_selection(ctx);
        } else {
            self.ask_export(ctx);
        }
    }

    /// The export of the whole roll asked (the button, Ctrl+E): started, or the folders to
    /// empty first asked about.
    pub(super) fn ask_export(&mut self, ctx: &egui::Context) {
        if !self.can_export() {
            return;
        }
        let folders = self.export_folders();
        if folders.is_empty() {
            self.start_export(ctx, folders, None);
        } else {
            self.replace = Some(folders.into_iter().map(|f| (f.clone(), plenka_roll::convert::files_in(&f))).collect());
        }
    }

    /// The export's button, or its progress and Stop while it runs, then
    /// how it went. `wide`: the tab's, across it, for the frames it says
    /// (the top bar's is "Export positives", always the whole roll's).
    pub(super) fn export_button(&mut self, ui: &mut egui::Ui, wide: bool) {
        match &self.export {
            Some(e) if e.done.is_none() => {
                let text = if e.pass == plenka_roll::progress::Pass::Analysis { tr!("measuring {} / {}", e.at, e.count) } else { tr!("writing {} / {}", e.at, e.count) };
                let width = if wide { ui.available_width() - 60.0 } else { 160.0 };
                ui.horizontal(|ui| {
                    ui.add(egui::ProgressBar::new(e.at as f32 / e.count.max(1) as f32).desired_width(width).text(text));
                    if ui.button(tr!("Stop")).clicked() {
                        e.cancel.store(true, Ordering::Relaxed);
                    }
                });
            }
            _ => {
                let ready = self.export_ready();
                let part = (wide && self.export_part).then(|| self.selection());
                let text = match part.as_deref() {
                    Some(&[i]) => tr!("Export frame {}", self.frames[i].number),
                    Some(part) => tr!("Export the {} selected frames", part.len()),
                    None if wide && self.frames.len() == 1 => tr!("Export the frame").to_string(),
                    None if wide => tr!("Export {} frames", self.frames.len()),
                    None => tr!("Export positives").to_string(),
                };
                let text = if wide { hint(text, Act::Export) } else { text };
                let hover = if part.is_some() { part_hint() } else { tr!("Write the positives by the roll's recipes, each into its folder, with the roll's information") };
                let clicked = widgets::primary_button(ui, ready, &text, wide).on_hover_text(hover).clicked();
                if clicked && part.is_some() {
                    self.ask_export_selection(ui.ctx());
                } else if clicked {
                    self.ask_export(ui.ctx());
                }
                if wide {
                    self.export_outcome(ui);
                }
            }
        }
    }

    /// How this roll's last export ended.
    pub(super) fn export_outcome(&mut self, ui: &mut egui::Ui) {
        // Of this roll: another may have been opened since.
        match self.export.as_ref().filter(|e| e.scans.first().and_then(|s| s.parent()) == self.dir.as_deref()).and_then(|e| e.done.as_ref()) {
            Some(Ok(())) => {
                ui.label(tr!("exported"));
            }
            Some(Err(_)) => {
                let failed = egui::RichText::new(tr!("export failed (see the report)")).color(ui.visuals().error_fg_color);
                if ui.link(failed).clicked() {
                    self.report = true;
                }
            }
            None => {}
        }
    }
}
