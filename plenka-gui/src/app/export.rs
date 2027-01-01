// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Export step: the positives' names, the recipes the roll is exported
//! by, its signature and its border, the contact sheet (the roll's settings,
//! saved in plenka.toml, which change no preview), the files the export
//! writes, and the export.

use crate::look;
use crate::i18n::{t, tr};
use crate::keymap::{hint, Act};
use crate::widgets;
use super::settings_panel::{text_key, weak, Change};
use super::steps::Step;
use super::{border, notice, value_text, App};
use eframe::egui;
use plenka_roll::borders::Choice;
use plenka_roll::recipes::Recipe;
use plenka_roll::roll::Lang;
use plenka_roll::settings::ConvertArgs;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// The contact sheet's turns of the strips: value, name.
pub(super) const TURNS: [(&str, &str); 3] = [("auto", "auto"), ("0", "as scanned"), ("180", "upside down")];

/// The contact sheet's page orientations: value, name.
pub(super) const PAGES: [(&str, &str); 3] = [("auto", "auto"), ("portrait", "portrait"), ("landscape", "landscape")];

/// The names' column, points.
const NAMES: f32 = 96.0;
/// The room of the button beside a list of signatures or borders.
const EDIT: f32 = 92.0;

/// How long the files beside the export's are taken as last seen.
const OTHERS_KEPT: Duration = Duration::from_secs(2);
/// How many of them the hover text names.
const NAMES_SHOWN: usize = 12;

/// The letters the export's button gives to the recipes' names.
const RECIPES_NAMED: usize = 20;

/// A duration in words, a second at least.
fn lasted(d: Duration) -> String {
    match d.as_secs().max(1) {
        s @ 0..60 => tr!("{} s", s),
        s => tr!("{} min {} s", s / 60, s % 60),
    }
}

/// The fields a positive's name can have, added at the end of `name`, apart
/// from what is there; whether one was.
fn field_menu(ui: &mut egui::Ui, name: &mut String) -> bool {
    let fields = [
        ("number", tr!("Roll number")),
        ("frame", tr!("Frame number")),
        ("roll", tr!("Roll's folder")),
        ("scan", tr!("Scan's file name")),
        ("film", tr!("Film")),
        ("camera", tr!("Camera")),
        ("date", tr!("Date")),
        ("recipe", tr!("Recipe")),
    ];
    let mut added = false;
    ui.menu_button(tr!("Insert a field"), |ui| {
        for (key, title) in fields {
            if ui.button(format!("{title}  {{{key}}}")).clicked() {
                if !name.is_empty() && !name.ends_with(['-', '_', ' ', '.']) {
                    name.push('-');
                }
                name.push_str(&format!("{{{key}}}"));
                added = true;
                ui.close();
            }
        }
    });
    added
}

/// What a roll gives its positives when they are exported, chosen among the
/// user's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    Signature,
    Border,
}

impl Mark {
    const ALL: [Mark; 2] = [Mark::Signature, Mark::Border];

    fn key(self) -> &'static str {
        match self { Mark::Signature => "signature", Mark::Border => "border" }
    }

    fn name(self) -> &'static str {
        match self { Mark::Signature => tr!("Signature"), Mark::Border => tr!("Border") }
    }

    /// The roll's key for the recipes whose files have it.
    fn on_key(self) -> &'static str {
        match self { Mark::Signature => "signature-on", Mark::Border => "border-on" }
    }

    fn on(self, a: &ConvertArgs) -> &[String] {
        match self { Mark::Signature => &a.signature_on, Mark::Border => &a.border_on }
    }

    /// What the list of those recipes is called.
    fn on_name(self) -> &'static str {
        match self { Mark::Signature => tr!("Files with the signature"), Mark::Border => tr!("Files with the border") }
    }

    /// What having none is called.
    fn none(self) -> &'static str {
        match self { Mark::Signature => tr!("no signature"), Mark::Border => tr!("no border") }
    }

    fn hint(self) -> &'static str {
        match self { Mark::Signature => tr!("Laid over the roll's positives, never on a DNG"), Mark::Border => tr!("Around the roll's positives, never on a DNG") }
    }

    fn library(self) -> &'static str {
        match self { Mark::Signature => tr!("Your signatures and watermarks, for all your rolls: a text or a picture"), Mark::Border => tr!("Your borders, for all your rolls: added, edited, removed") }
    }

    fn edit(self) -> &'static str {
        match self { Mark::Signature => tr!("Edit the signatures"), Mark::Border => tr!("Edit the borders") }
    }
}

/// Edit…, of the window where `mark`s are made: the one `now` chosen, by its
/// place among `names`.
fn edit_button(ui: &mut egui::Ui, mark: Mark, now: Option<&str>, names: &[(String, String)]) -> Option<(Mark, Option<usize>)> {
    let b = ui.button(tr!("Edit…")).on_hover_text(mark.library());
    b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, mark.edit()));
    b.clicked().then(|| (mark, now.and_then(|r| names.iter().position(|n| n.0 == r))))
}

/// A list of `names` (as written, as shown) for `mark`, `now` chosen;
/// `unset`: what no choice is called, what "none" is, and whether it is
/// offered too. The choice made.
fn choose(ui: &mut egui::Ui, mark: Mark, now: Option<&str>, (unset, no, offer): (&str, &str, bool), names: &[(String, String)]) -> Option<Option<String>> {
    let none = plenka_roll::signatures::NONE;
    let shown = |v: Option<&str>| match v {
        None => unset.to_string(),
        Some(v) if v == none => no.to_string(),
        Some(v) => names.iter().find(|n| n.0 == v).map_or(v, |n| n.1.as_str()).to_string(),
    };
    let mut to = None;
    let offered = std::iter::once(None).chain(offer.then_some(Some(none))).chain(names.iter().map(|n| Some(n.0.as_str())));
    // As wide as the panel lets it, not as its text: a long name is cut.
    let width = (ui.available_width() - EDIT).max(100.0);
    let combo = egui::ComboBox::from_id_salt(("export-mark", mark.key()))
        .width(width)
        .truncate()
        .selected_text(shown(now));
    let r = ui
        .scope(|ui| {
            ui.set_max_width(width);
            combo.show_ui(ui, |ui| {
                for v in offered {
                    if ui.selectable_label(v == now, shown(v)).clicked() && v != now {
                        to = Some(v.map(str::to_string));
                    }
                }
            })
        })
        .inner
        .response
        .on_hover_text(mark.hint());
    r.widget_info(|| egui::WidgetInfo { current_text_value: Some(shown(now)), ..egui::WidgetInfo::labeled(egui::Role::ComboBox, true, mark.name()) });
    to
}

/// Whether `r` is one of `recipes`.
fn chosen_has(recipes: &[Recipe], r: &Recipe) -> bool {
    recipes.iter().any(|x| x.name == r.name)
}

/// What an export of the selection does.
pub(super) fn part_hint() -> &'static str {
    tr!("The positives of the selected frames only, as in an export of the whole roll: their files replaced, the others and the contact sheet left as they are")
}

impl App {
    /// The Export step: what is written, what it is dressed with, where. Of
    /// the frames selected, else of the whole roll.
    pub(super) fn export_panel(&mut self, ui: &mut egui::Ui) {
        let Ok(res) = &self.resolved else {
            let e = self.resolved.as_ref().err().cloned().unwrap_or_default();
            notice::error(ui, e);
            return;
        };
        let roll = res.roll.clone();
        // The recipes ticked: the roll's, else the user's default ones.
        let chosen = self.exported_by();
        widgets::heading(ui, tr!("What is written"));
        let mut set = self.recipe_rows(ui, &chosen);
        set = self.contact_rows(ui, &roll).or(set);
        ui.add_space(look::GAP);
        widgets::heading(ui, tr!("Signature and border"));
        let part = self.selection();
        if part.is_empty() {
            self.mark_rows(ui, &roll, &chosen);
        } else {
            self.own_mark_rows(ui, &part);
        }
        ui.add_space(look::GAP);
        widgets::heading(ui, tr!("Where"));
        egui::Grid::new("export").num_columns(2).min_col_width(NAMES).show(ui, |ui| {
            set = self.name_row(ui, &roll).or(set.take());
        });
        if let Some((key, v)) = set {
            self.set(None, key, v);
            self.resolve();
        }
        self.export_files(ui, &roll);
    }

    /// The signature and the border of the frames `part` alone, over the
    /// roll's.
    fn own_mark_rows(&mut self, ui: &mut egui::Ui, part: &[usize]) {
        let active = self.selected.and_then(|i| self.frames.get(i)).and_then(|f| self.settings.frames.get(&f.number));
        let now = Mark::ALL.map(|m| active.and_then(|t| t.get(m.key())).map(value_text));
        let (mut given, mut edit) = (None, None);
        egui::Grid::new("export-own-dress").num_columns(2).min_col_width(NAMES).show(ui, |ui| {
            for (mark, now) in Mark::ALL.into_iter().zip(&now) {
                ui.label(mark.name());
                let names = self.mark_names(mark);
                ui.horizontal(|ui| {
                    if let Some(v) = choose(ui, mark, now.as_deref(), (tr!("as the roll"), mark.none(), true), &names) {
                        given = Some((mark, v));
                    }
                    edit = edit_button(ui, mark, now.as_deref(), &names).or(edit);
                });
                ui.end_row();
                self.gone_rows(ui, mark);
            }
        });
        self.edit_marks(edit);
        if let Some((mark, v)) = given {
            self.give_frames(mark, part, v.as_deref());
        }
    }

    /// In the grid of the signature and the border: the names of `mark` used
    /// that the user's file no longer has. No export while there is one.
    fn gone_rows(&self, ui: &mut egui::Ui, mark: Mark) {
        let used = std::iter::once(&self.settings.roll).chain(self.settings.frames.values()).filter_map(|t| t.get(mark.key())).map(value_text);
        let gone: std::collections::BTreeSet<String> = used.filter(|v| self.unknown(mark, v)).collect();
        for name in &gone {
            ui.label("");
            notice::error(ui, match mark { Mark::Signature => tr!("{}: no such signature", name), Mark::Border => tr!("{}: no such border", name) });
            ui.end_row();
        }
    }

    /// The window of the signatures or of the borders, on the one said by
    /// `edit_button`.
    fn edit_marks(&mut self, edit: Option<(Mark, Option<usize>)>) {
        if let Some((mark, shown)) = edit {
            let (open, at) = match mark { Mark::Signature => (&mut self.signing.window.open, &mut self.signing.window.shown), Mark::Border => (&mut self.bordering.open, &mut self.bordering.shown) };
            (*open, *at) = (true, shown.unwrap_or(*at));
        }
    }

    /// The positives' name (`--name`), typed: the setting it changes.
    fn name_row(&mut self, ui: &mut egui::Ui, roll: &ConvertArgs) -> Option<Change> {
        let mut set = None;
        // Within the panel, however narrow.
        let width = (ui.max_rect().width() - NAMES - look::WIDE - 2.0 * look::GAP).clamp(100.0, 200.0);
        let label = ui.label(tr!("Name"));
        let tk = text_key(None, "name");
        let mut text = self.panel.texts.get(&tk).cloned().unwrap_or_else(|| roll.name.clone().unwrap_or_else(|| plenka_roll::files::NAME.into()));
        let (r, inserted) = ui
            .vertical(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(width).hint_text(plenka_roll::files::NAME));
                (r, field_menu(ui, &mut text))
            })
            .inner;
        let r = r
            .labelled_by(label.id)
            .on_hover_text(tr!("The positives' names: {number} (the roll's, else its folder's name), {frame} (01, 02…), {roll} (the folder's name), {scan} (the scan's file name), {film}, {camera}, {date} (from the information, left out when not there), {recipe}"));
        if r.changed() || inserted {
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

    /// The recipes that export the roll: those ticked, else those by default.
    pub(super) fn exported_by(&self) -> Vec<String> {
        match &self.resolved {
            _ if self.panel.no_recipe => Vec::new(),
            Ok(a) if !a.roll.export.is_empty() => a.roll.export.clone(),
            _ => self.library.recipes.default.clone(),
        }
    }

    /// A box per recipe, the roll's ticked; those the roll names that do not
    /// exist; the recipes' window. The setting changed.
    fn recipe_rows(&mut self, ui: &mut egui::Ui, chosen: &[String]) -> Option<Change> {
        let mut set = None;
        for recipe in &self.library.recipes.list {
            let mut on = chosen.contains(&recipe.name);
            let summary = super::recipes::in_short(recipe);
            let check = ui
                .scope(|ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let r = widgets::checkbox(ui, &mut on, &recipe.name);
                    ui.indent(&recipe.name, |ui| ui.label(egui::RichText::new(&summary).weak().small()));
                    r
                })
                .inner
                .on_hover_text(format!("{}/: {summary}", recipe.folder));
            // The last one: the roll keeps it until another is ticked.
            if check.changed() && !on && chosen.len() == 1 {
                self.panel.no_recipe = true;
            } else if check.changed() {
                self.panel.no_recipe = false;
                let names: Vec<toml::Value> = self.library.recipes.list.iter().filter(|r| if r.name == recipe.name { on } else { chosen.contains(&r.name) }).map(|r| toml::Value::String(r.name.clone())).collect();
                set = Some(("export", Some(toml::Value::Array(names))));
            }
        }
        if self.panel.no_recipe {
            notice::warning(ui, tr!("Tick a recipe to export"));
        }
        // Named by the roll, not among the recipes.
        for gone in chosen.iter().filter(|n| self.library.recipes.get(n).is_none()) {
            notice::error(ui, tr!("{}: no such recipe", gone));
        }
        let edit = ui.button(tr!("Edit…")).on_hover_text(tr!("Your export recipes: what each one writes, into which folder"));
        edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Edit the recipes")));
        if edit.clicked() {
            self.reciping.window.open = true;
        }
        set
    }

    /// Whether the roll or a frame has a signature, or a border.
    fn any_mark(&self, mark: Mark) -> bool {
        std::iter::once(&self.settings.roll).chain(self.settings.frames.values()).filter_map(|t| t.get(mark.key())).any(|v| value_text(v) != plenka_roll::signatures::NONE)
    }

    /// The signature or the border `v` given to `places` (a frame, or the
    /// roll).
    pub(super) fn give_mark(&mut self, mark: Mark, places: &[Option<u32>], v: Option<&str>) {
        for p in places {
            self.set(*p, mark.key(), v.map(|v| toml::Value::String(v.into())));
        }
        self.resolve();
    }

    /// The signature or the border given to the frames `all` (their places
    /// in the roll).
    pub(super) fn give_frames(&mut self, mark: Mark, all: &[usize], v: Option<&str>) {
        let places: Vec<Option<u32>> = all.iter().filter_map(|&i| self.frames.get(i)).map(|f| Some(f.number)).collect();
        self.give_mark(mark, &places, v);
    }

    /// Whether the signature or the border `name` is the roll's.
    pub(super) fn roll_has(&self, mark: Mark, name: &str) -> bool {
        self.settings.roll.get(mark.key()).is_some_and(|v| value_text(v) == name)
    }

    /// In the window of the signatures or the borders: whether the roll has
    /// the one shown, `name`. What is asked.
    pub(super) fn for_roll(&self, ui: &mut egui::Ui, mark: Mark, name: &str) -> Option<bool> {
        self.dir.as_ref()?;
        let mut on = self.roll_has(mark, name);
        let changed = widgets::checkbox(ui, &mut on, tr!("Use for this roll")).on_hover_text(mark.hint()).changed();
        ui.add_space(look::TIGHT);
        changed.then_some(on)
    }

    /// Menus of the signatures and of the borders for the selected frames,
    /// frame `i`'s own ticked: the one chosen, none: the roll's.
    pub(super) fn mark_menus(&self, ui: &mut egui::Ui, i: usize) -> Option<(Mark, Option<String>)> {
        let own = self.frames.get(i).and_then(|f| self.settings.frames.get(&f.number));
        let mut to = None;
        for mark in Mark::ALL {
            let now = own.and_then(|t| t.get(mark.key())).map(value_text);
            let none = plenka_roll::signatures::NONE.to_string();
            ui.menu_button(mark.name(), |ui| {
                let names = [(None, tr!("as the roll").to_string()), (Some(none), mark.none().to_string())];
                let names = names.into_iter().chain(self.mark_names(mark).into_iter().map(|(n, shown)| (Some(n), shown)));
                for (v, shown) in names {
                    if ui.selectable_label(v == now, shown).clicked() {
                        to = Some((mark, v));
                        ui.close();
                    }
                }
            })
            .response
            .on_hover_text(tr!("The selected frames' own, in place of the roll's"));
        }
        to
    }

    /// The roll's signature and border: which one, on which files, what is
    /// wrong with them, the frames that have their own; then the recipe seen
    /// on the frames, when several give something else.
    fn mark_rows(&mut self, ui: &mut egui::Ui, roll: &ConvertArgs, chosen: &[String]) {
        let mut given: Option<(Mark, Vec<Option<u32>>, Option<String>)> = None;
        let (mut edit, mut on) = (None, None);
        // Those that may have one.
        let recipes: Vec<Recipe> = chosen.iter().filter_map(|c| self.library.recipes.get(c)).filter(|r| r.takes(&[])).cloned().collect();
        egui::Grid::new("export-dress").num_columns(2).min_col_width(NAMES).show(ui, |ui| {
            for mark in Mark::ALL {
                let names = self.mark_names(mark);
                // A signature an old recipe names itself: none is said, then.
                let by_recipe = mark == Mark::Signature && recipes.iter().any(|r| r.signature.is_some());
                let now = self.settings.roll.get(mark.key()).map(value_text);
                ui.label(mark.name());
                ui.horizontal(|ui| {
                    let unset = (if by_recipe { tr!("as the recipes say") } else { mark.none() }, mark.none(), by_recipe);
                    if let Some(v) = choose(ui, mark, now.as_deref(), unset, &names) {
                        given = Some((mark, vec![None], v));
                    }
                    edit = edit_button(ui, mark, now.as_deref(), &names).or(edit);
                });
                ui.end_row();
                self.gone_rows(ui, mark);
                if self.any_mark(mark) {
                    let on_all = recipes.iter().all(|r| r.takes(mark.on(roll)));
                    if recipes.is_empty() {
                        ui.label("");
                        notice::warning(ui, tr!("On no file: a DNG has none"));
                        ui.end_row();
                    } else if recipes.len() > 1 || !on_all {
                        ui.weak(tr!("on:"));
                        on = self.files_with(ui, mark, mark.on(roll), &recipes).map(|v| (mark, v)).or(on.take());
                        ui.end_row();
                    }
                }
                // The frames that do otherwise.
                let own: Vec<u32> = self.settings.frames.iter().filter(|(_, t)| t.contains_key(mark.key())).map(|(n, _)| *n).collect();
                if !own.is_empty() {
                    ui.label("");
                    ui.horizontal(|ui| {
                        let list = own.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
                        let said = if let [n] = own[..] { tr!("frame {} has its own", n) } else { tr!("{} frames have their own", own.len()) };
                        ui.scope(|ui| {
                            look::own(ui);
                            ui.label(said).on_hover_text(tr!("Frames {}: right-click a frame to choose its own", list));
                        });
                        let b = ui.button(tr!("As the roll")).on_hover_text(tr!("These frames back to the roll's"));
                        b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("{}: every frame as the roll", mark.name())));
                        if b.clicked() {
                            given = Some((mark, own.iter().map(|n| Some(*n)).collect(), None));
                        }
                    });
                    ui.end_row();
                }
            }
            self.shown_by(ui);
        });
        self.edit_marks(edit);
        if let Some((mark, names)) = on {
            self.set(None, mark.on_key(), (!names.is_empty()).then(|| toml::Value::Array(names.into_iter().map(toml::Value::String).collect())));
            self.resolve();
        }
        if let Some((mark, places, v)) = given {
            self.give_mark(mark, &places, v.as_deref());
        }
    }

    /// The files of the roll's `recipes` that have the signature, or the
    /// border: a box each. The roll's list as changed, empty: all.
    fn files_with(&self, ui: &mut egui::Ui, mark: Mark, on: &[String], recipes: &[Recipe]) -> Option<Vec<String>> {
        let with: Vec<&str> = recipes.iter().filter(|r| r.takes(on)).map(|r| r.name.as_str()).collect();
        let text = match with.len() {
            0 => tr!("no file").to_string(),
            n if n == recipes.len() => tr!("all the files").to_string(),
            _ => with.join(", "),
        };
        let mut to = None;
        let width = (ui.available_width() - EDIT).max(100.0);
        let shown = if with.is_empty() { egui::RichText::new(&text).color(ui.visuals().warn_fg_color) } else { egui::RichText::new(&text) };
        let combo = egui::ComboBox::from_id_salt(("export-on", mark.key())).width(width).truncate().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).selected_text(shown);
        let r = ui
            .scope(|ui| {
                ui.set_max_width(width);
                combo.show_ui(ui, |ui| {
                    for r in recipes {
                        let mut has = r.takes(on);
                        // None at all: the list above says it.
                        let last = has && with.len() == 1;
                        if ui.add_enabled_ui(!last, |ui| widgets::checkbox(ui, &mut has, &r.name)).inner.on_disabled_hover_text(mark.none()).changed() {
                            let takes = |x: &Recipe| if x.name == r.name { has } else { x.takes(on) };
                            // All those exported: whatever is exported later too.
                            let all = recipes.iter().all(takes);
                            // Those not exported now stay as they were.
                            let kept = |x: &&Recipe| if chosen_has(recipes, x) { takes(x) } else { on.contains(&x.name) };
                            to = Some(if all { Vec::new() } else { self.library.recipes.list.iter().filter(kept).map(|x| x.name.clone()).collect() });
                        }
                    }
                })
            })
            .inner
            .response
            .on_hover_text(tr!("This roll's files that have it; a DNG never does"));
        r.widget_info(|| egui::WidgetInfo { current_text_value: Some(text.clone()), ..egui::WidgetInfo::labeled(egui::Role::ComboBox, true, mark.on_name()) });
        to
    }

    /// The user's signatures, or borders: as written, as shown.
    fn mark_names(&self, mark: Mark) -> Vec<(String, String)> {
        match mark {
            Mark::Signature => self.library.signatures.names().into_iter().map(|n| (n.clone(), n)).collect(),
            Mark::Border => self.library.borders.names().into_iter().map(|n| (n.clone(), border::shown_name(&n).to_string())).collect(),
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
        let check = widgets::checkbox(ui, &mut contact, tr!("Contact sheet (PDF)")).on_hover_text(tr!("A one-page PDF of the roll, frames as on the film, with the roll's information"));
        if check.changed() {
            set = Some(("contact-sheet", contact.then_some(toml::Value::Boolean(true))));
            // In the interface's language, until one is chosen.
            if contact && !self.info.file.says_lang() && crate::i18n::lang() == crate::i18n::Lang::Fr {
                self.info.file.set_lang(Lang::Fr);
            }
        }
        if !contact {
            return set;
        }
        if !self.selection().is_empty() {
            ui.weak(tr!("Left as it is: only an export of the whole roll makes it"));
        }
        ui.indent("contact", |ui| {
            egui::Grid::new("contact-sheet").num_columns(2).min_col_width(NAMES - ui.spacing().indent).show(ui, |ui| {
                let mut on = roll.contact_row.is_some();
                let check = widgets::checkbox(ui, &mut on, tr!("Frames per strip")).on_hover_text(tr!("For scans that do not record their place in the holder; off: from the frame size"));
                if check.changed() {
                    set = Some(("contact-row", on.then_some(toml::Value::Integer(6))));
                }
                let mut n = roll.contact_row.unwrap_or(6);
                ui.scope(|ui| {
                    if !on {
                        weak(ui);
                    }
                    if ui.add(egui::DragValue::new(&mut n).custom_parser(crate::app::typed_number).range(1..=40)).labelled_by(check.id).changed() {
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
                // The roll's information (`roll.toml`), not a setting.
                let label = ui.label(tr!("Labels"));
                let was = self.info.file.lang();
                let mut lang = was;
                let name = |l| if l == Lang::Fr { "Français" } else { "English" };
                let combo = egui::ComboBox::from_id_salt("contact-lang").selected_text(name(lang)).show_ui(ui, |ui| {
                    for l in [Lang::En, Lang::Fr] {
                        ui.selectable_value(&mut lang, l, name(l));
                    }
                });
                combo.response.labelled_by(label.id).on_hover_text(tr!("The language printed on the contact sheet, not the interface's"));
                if lang != was {
                    self.info.file.set_lang(lang);
                }
                ui.end_row();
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
    fn export_files(&mut self, ui: &mut egui::Ui, roll: &ConvertArgs) {
        let part = self.selection();
        let first = part.first().copied().unwrap_or(0);
        if let Some(dir) = self.dir.clone().filter(|_| !self.panel.no_recipe) {
            // The name being typed, or the one set; each recipe's first file.
            let typed = self.panel.texts.get(&text_key(None, "name")).filter(|t| !t.trim().is_empty()).map(|t| plenka_roll::files::parse_name(t.trim()).map(|_| ()));
            match (typed, self.export_outputs()) {
                (Some(Err(e)), _) | (_, Err(e)) => {
                    notice::error(ui, e);
                }
                (_, Ok(outputs)) => {
                    let mut lines: Vec<String> = outputs.get(first).into_iter().flatten().map(|o| o.path.strip_prefix(&dir).unwrap_or(&o.path).display().to_string()).map(|p| format!("{p}…")).collect();
                    if let Some(c) = self.export_args().and_then(|a| a.contact).filter(|_| roll.contact_sheet && part.is_empty()) {
                        lines.push(c.strip_prefix(&dir).unwrap_or(&c).display().to_string());
                    }
                    // The roll's folder by its name, the whole path under the pointer.
                    let name = dir.file_name().map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().into_owned());
                    lines.insert(0, tr!("Into {}:", format!("{name}{}", std::path::MAIN_SEPARATOR)));
                    ui.label(egui::RichText::new(lines.join("\n")).weak()).on_hover_text(dir.display().to_string());
                    self.other_files_row(ui, outputs);
                }
            }
        }
    }

    /// The files beside those the whole roll's export writes: how many, and
    /// what sends them to the trash (asked first). Looked for again every two
    /// seconds at most.
    fn other_files_row(&mut self, ui: &mut egui::Ui, outputs: Vec<Vec<plenka_roll::convert::Output>>) {
        let Some(dir) = self.dir.clone().filter(|_| !self.exporting()) else { return };
        let written: Vec<_> = outputs.into_iter().enumerate().filter(|(i, _)| !self.rejected(*i)).flat_map(|(_, o)| o).map(|o| o.path).collect();
        if !self.others_seen.as_ref().is_some_and(|(at, of, _)| at.elapsed() < OTHERS_KEPT && *of == written) {
            let scans: Vec<_> = self.frames.iter().map(|f| f.path.clone()).collect();
            let others = plenka_roll::convert::other_files(&dir, written.iter().map(|p| p.as_path()), &scans);
            self.others_seen = Some((Instant::now(), written, others));
        }
        let Some((.., others)) = self.others_seen.as_ref().filter(|s| !s.2.is_empty()) else { return };
        let text = if others.len() == 1 { tr!("1 other file there, kept").to_string() } else { tr!("{} other files there, kept", others.len()) };
        let mut names: Vec<String> = others.iter().take(NAMES_SHOWN).map(|p| p.strip_prefix(&dir).unwrap_or(p).display().to_string()).collect();
        if others.len() > NAMES_SHOWN {
            names.push("…".into());
        }
        let clicked = ui
            .horizontal(|ui| {
                ui.label(text).on_hover_text(names.join("\n"));
                ui.button(tr!("Move to trash…")).on_hover_text(tr!("Files of an earlier export (a frame removed since, a former name), or yours: listed, then asked")).clicked()
            })
            .inner;
        if clicked {
            self.others = Some(others.clone());
        }
    }

    /// Whether the roll can be exported now.
    pub(super) fn export_ready(&self) -> bool {
        self.dir.is_some() && self.resolved.is_ok() && !self.panel.no_recipe && !self.not_rejected(0..self.frames.len()).is_empty() && self.export_outputs().is_ok()
    }

    /// Whether an export can start: the roll ready, none under way.
    pub(super) fn can_export(&self) -> bool {
        self.export_ready() && self.export.as_ref().is_none_or(|e| e.done.is_some())
    }

    /// The export of the selected frames.
    pub(super) fn ask_export_selection(&mut self, ctx: &egui::Context) {
        let part = self.selection();
        if !part.is_empty() && self.not_rejected(part.iter().copied()).is_empty() {
            self.say(tr!("rejected frames are not exported").into());
        } else if !part.is_empty() && self.can_export() {
            self.start_export(ctx, Some(&part));
        }
    }

    /// What the Export step's button does: the selection, else the whole roll.
    pub(super) fn export_as_shown(&mut self, ctx: &egui::Context) {
        if !self.selection().is_empty() {
            self.ask_export_selection(ctx);
        } else {
            self.ask_export(ctx);
        }
    }

    /// The export of the whole roll: only its own files are replaced, sent to
    /// the trash, so nothing is asked.
    pub(super) fn ask_export(&mut self, ctx: &egui::Context) {
        if self.can_export() {
            self.start_export(ctx, None);
        }
    }

    /// The recipes ticked, for the export's button: named when they are few.
    fn recipes_named(&self) -> String {
        let chosen = self.resolved.as_ref().ok().and_then(|r| self.library.recipes.chosen(&r.roll.export).ok()).unwrap_or_default();
        let names = chosen.iter().map(|r| r.name.as_str()).collect::<Vec<_>>().join(", ");
        match chosen.len() {
            _ if names.chars().count() <= RECIPES_NAMED => names,
            1 => names.chars().take(RECIPES_NAMED).chain(['…']).collect(),
            n => tr!("{} recipes", n),
        }
    }

    /// The export's button, or its progress and Stop while it runs, then
    /// how it went: for the frames and the recipes it says.
    pub(super) fn export_button(&mut self, ui: &mut egui::Ui) {
        match &self.export {
            Some(e) if e.done.is_none() => {
                let text = if e.pass == plenka_roll::progress::Pass::Analysis { tr!("measuring {} / {}", e.at, e.count) } else { tr!("writing {} / {}", e.at, e.count) };
                let width = ui.available_width() - 60.0;
                ui.horizontal(|ui| {
                    ui.add(egui::ProgressBar::new(e.at as f32 / e.count.max(1) as f32).desired_width(width).text(text));
                    if ui.button(tr!("Stop")).clicked() {
                        e.cancel.store(true, Ordering::Relaxed);
                    }
                });
            }
            _ => {
                let selected = self.selection();
                let part = (!selected.is_empty()).then(|| self.not_rejected(selected));
                let ready = self.export_ready() && part.as_ref().is_none_or(|p| !p.is_empty());
                let written = self.not_rejected(0..self.frames.len()).len();
                let text = match part.as_deref() {
                    Some(&[i]) => tr!("Export frame {}", self.frames[i].number),
                    Some(part) => tr!("Export the {} selected frames", part.len()),
                    None if written == 1 => tr!("Export the frame").to_string(),
                    None => tr!("Export {} frames", written),
                };
                let recipes = self.recipes_named();
                let text = if self.panel.no_recipe || recipes.is_empty() { text } else { tr!("{}: {}", text, recipes) };
                let text = hint(text, Act::Export);
                let hover = if part.is_some() { part_hint() } else { tr!("Write the positives by the roll's recipes, each into its folder, with the roll's information") };
                if widgets::primary_button(ui, ready, &text, true).on_hover_text(hover).clicked() {
                    self.export_as_shown(ui.ctx());
                }
                self.export_outcome(ui, true);
            }
        }
    }

    /// How this roll's last export ended; `wide`: at the Export step, with
    /// what it wrote and the way to it; else in the bar, from the others.
    pub(super) fn export_outcome(&mut self, ui: &mut egui::Ui, wide: bool) {
        // Of this roll: another may have been opened since.
        let export = self.export.as_ref().filter(|e| e.scans.first().and_then(|s| s.parent()) == self.dir.as_deref());
        match export.and_then(|e| Some((e.done.as_ref()?, &e.made))) {
            _ if !wide && self.step() == Step::Export => {}
            Some((Ok(()), _)) if !wide => {
                if ui.link(tr!("exported")).on_hover_text(tr!("Show the files, in Export")).clicked() {
                    self.go(ui.ctx(), Step::Export);
                }
            }
            Some((Ok(()), made)) => {
                let took = lasted(made.took);
                ui.label(if made.files == 1 { tr!("1 file written in {}", took) } else { tr!("{} files written in {}", made.files, took) });
                let mut failed = None;
                ui.scope(|ui| {
                    // A long name does not widen the panel.
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    let mut button = |path: &std::path::Path, end: &str, open: fn(&std::path::Path) -> std::io::Result<()>| {
                        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                        if ui.button(tr!("Open {}", format!("{name}{end}"))).on_hover_text(path.display().to_string()).clicked()
                            && let Err(e) = open(path)
                        {
                            failed = Some(format!("{}: {e}", path.display()));
                        }
                    };
                    for dir in &made.folders {
                        button(dir, std::path::MAIN_SEPARATOR_STR, super::perf::open_folder);
                    }
                    // The contact sheet is beside these folders, not in them.
                    if let Some(sheet) = &made.contact {
                        button(sheet, "", super::perf::open_path);
                    }
                });
                if let Some(e) = failed {
                    self.fail(e);
                }
            }
            Some((Err(_), _)) => {
                let failed = egui::RichText::new(tr!("export failed (see the report)")).color(ui.visuals().error_fg_color);
                if ui.link(failed).clicked() {
                    self.report = true;
                }
            }
            None => {}
        }
    }
}
