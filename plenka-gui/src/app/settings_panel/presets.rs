// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Presets (`plenka_roll::presets`): the menu that lays one on the roll or
//! on the frames edited, the window that saves the settings shown as one, and
//! the window of the user's presets.

use super::*;
use crate::app::by_hand::File;
use crate::app::library::{self, free_name, Card, Gone, Typed};
use plenka_roll::presets::{Preset, BUILT_IN, KEYS, OF_ONE_FILM};
use std::collections::BTreeSet;

/// The width of the window that saves a preset, points.
const DRAFT: f32 = 420.0;

/// The width of the menu, points: its longest line in French.
const MENU: f32 = 190.0;

/// The characters of a name at most, typed here: it fits in the menu.
const NAME: usize = 40;

/// The presets' windows.
#[derive(Default)]
pub(in crate::app) struct Presetting {
    /// The user's presets.
    pub(in crate::app) window: library::Window<Preset>,
    /// The one being saved.
    pub(in crate::app) draft: Option<Draft>,
}

/// A preset being made of the settings shown.
pub(in crate::app) struct Draft {
    pub(in crate::app) name: String,
    /// The settings changed, those ticked go in it.
    settings: toml::Table,
    pub(in crate::app) ticked: BTreeSet<String>,
    pub(in crate::app) error: Option<String>,
    /// Just opened: the name takes the keyboard.
    opened: bool,
}

impl library::Thing for Preset {
    fn name(&self) -> &str {
        &self.name
    }
    fn rename(&mut self, name: &str) {
        self.name = name.into();
    }
}

/// A preset's name on the screen: those plenka comes with, translated.
pub(in crate::app) fn shown_name(name: &str) -> &str {
    BUILT_IN.iter().find(|b| b.0 == name).map_or(name, |b| t(b.0))
}

/// The one of `list` named `name`, as written or as shown.
fn named<'a>(list: &'a [Preset], name: &str) -> Option<&'a Preset> {
    list.iter().find(|p| p.name == name).or_else(|| list.iter().find(|p| shown_name(&p.name) == name))
}

fn taken(list: &[Preset], name: &str) -> bool {
    named(list, name).is_some()
}

/// The names of the presets plenka comes with, to translate.
#[cfg(test)]
pub(super) fn texts() -> impl Iterator<Item = &'static str> {
    BUILT_IN.iter().map(|b| b.0)
}

/// Whether two values set the same: `0`, `0.0` and `"0"` do.
fn same(a: &toml::Value, b: &toml::Value) -> bool {
    let (a, b) = (value_text(a), value_text(b));
    match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(a), Ok(b)) => (a - b).abs() < 1e-6,
        _ => a == b,
    }
}

/// `settings` by group of the panel, in its order.
fn grouped(settings: &toml::Table) -> Vec<(&'static str, Vec<(&'static str, &toml::Value)>)> {
    let of = |g: Group| {
        let exposure = (g == Group::Essentials).then_some("exposure");
        let keys = exposure.into_iter().chain(CONTROLS.iter().filter(move |c| c.group == g).map(|c| c.key));
        keys.filter_map(|k| settings.get(k).map(|v| (k, v))).collect::<Vec<_>>()
    };
    GROUPS.iter().map(|(g, title, _)| (t(title), of(*g))).filter(|(_, s)| !s.is_empty()).collect()
}

/// `settings` in words, in the panel's order.
fn in_words(settings: &toml::Table) -> String {
    grouped(settings).into_iter().flat_map(|(_, s)| s).map(|(k, v)| own_text(k, v)).collect::<Vec<_>>().join(", ")
}

impl App {
    /// The frames a preset is laid on; none: the roll.
    fn preset_frames(&self) -> Option<Vec<usize>> {
        self.selected.filter(|_| self.panel.target == Target::Frame).map(|i| self.edited(i))
    }

    /// The settings of `preset` that are of use on this film, for a `frame`
    /// or the roll; the names of the others.
    fn of_use(&self, preset: &toml::Table, frame: bool) -> (toml::Table, Vec<String>) {
        let film = self.film();
        let shown = |key: &str| key == "exposure" || CONTROLS.iter().any(|c| c.key == key && film.shows(c.when));
        let (used, not): (Vec<_>, Vec<_>) = preset.iter().partition(|(k, _)| shown(k) && (!frame || PER_FRAME.contains(&k.as_str())));
        (used.into_iter().map(|(k, v)| (k.clone(), v.clone())).collect(), not.into_iter().map(|(k, _)| name_of(k)).collect())
    }

    /// Whether all that `preset` sets here is so already.
    fn in_force(&self, preset: &toml::Table) -> bool {
        let frames = self.preset_frames();
        let (used, _) = self.of_use(preset, frames.is_some());
        let roll = &self.settings.roll;
        let set = |own: Option<&toml::Table>| used.iter().all(|(k, v)| own.and_then(|t| t.get(k)).or(roll.get(k)).is_some_and(|now| same(now, v)));
        !used.is_empty() && match &frames {
            Some(of) => of.iter().all(|&i| set(self.settings.frames.get(&self.frames[i].number))),
            None => set(None),
        }
    }

    /// The Presets button and its menu: a preset clicked is laid on what the
    /// panel edits.
    pub(super) fn presets_menu(&mut self, ui: &mut egui::Ui) {
        let mut chosen = None;
        let button = ui.menu_button(tr!("Presets"), |ui| {
            ui.set_min_width(MENU);
            let on = match self.preset_frames().as_deref() {
                None => tr!("On the whole roll").to_string(),
                Some(&[i]) => tr!("On frame {}", self.frames[i].number),
                Some(of) => tr!("On {} frames", of.len()),
            };
            ui.weak(on);
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for p in &self.presets.list {
                    if ui.selectable_label(self.in_force(&p.settings), shown_name(&p.name)).on_hover_text(in_words(&p.settings)).clicked() {
                        chosen = Some(p.clone());
                        ui.close();
                    }
                }
            });
            ui.separator();
            if ui.button(tr!("Save these settings…")).on_hover_text(tr!("Keep the settings changed here under a name, for any roll")).clicked() {
                self.draft_preset();
            }
            if ui.button(tr!("Manage presets…")).on_hover_text(tr!("Rename, copy or remove your presets")).clicked() {
                self.presetting.window.open = true;
            }
        });
        button.response.on_hover_text(tr!("Settings kept under a name: one changes the settings it holds, the others stay"));
        if let Some(p) = chosen {
            self.lay_preset(&p);
        }
    }

    /// `preset` laid on the roll, or on the frames edited: one step for undo.
    pub(in crate::app) fn lay_preset(&mut self, preset: &Preset) {
        let name = shown_name(&preset.name).to_string();
        let frames = self.preset_frames();
        let (used, aside) = self.of_use(&preset.settings, frames.is_some());
        if used.is_empty() {
            self.say(tr!("“{}” sets nothing here: {}", name, aside.join(", ")));
            return;
        }
        // What was changed just before is a step of its own.
        self.save();
        let mut said = match frames.as_deref() {
            None => tr!("“{}” on the whole roll", name),
            Some(&[i]) => tr!("“{}” on frame {}", name, self.frames[i].number),
            Some(of) => tr!("“{}” on {} frames", name, of.len()),
        };
        match frames {
            None => {
                let before = self.settings.roll.clone();
                self.settings.roll.extend(used.clone());
                let changed: Vec<&'static str> = KEYS.iter().copied().filter(|k| before.get(*k) != self.settings.roll.get(*k)).collect();
                for k in &changed {
                    self.panel.texts.remove(&text_key(None, k));
                }
                if !changed.is_empty() {
                    self.setting_changed(first_to_measure(&changed, |_| true), None);
                }
                let own: Vec<usize> = (0..self.frames.len()).filter(|&i| self.settings.frames.get(&self.frames[i].number).is_some_and(|t| used.keys().any(|k| t.contains_key(k)))).collect();
                if !own.is_empty() {
                    said += &tr!("; own values kept: frames {}", self.numbers_of(&own));
                }
            }
            Some(of) => {
                for i in of {
                    let mut own = self.settings.frames.get(&self.frames[i].number).cloned().unwrap_or_default();
                    own.extend(used.clone());
                    self.replace_frame(i, own);
                }
            }
        }
        self.save();
        if !aside.is_empty() {
            said += &tr!("; not used here: {}", aside.join(", "));
        }
        self.say(said);
    }

    /// Begin a preset of the settings changed on what the panel edits: a
    /// frame's over the roll's, as it is seen.
    pub(in crate::app) fn draft_preset(&mut self) {
        let mut settings = self.settings.roll.clone();
        if let Some(i) = self.selected.filter(|_| self.panel.target == Target::Frame) {
            settings.extend(self.settings.frames.get(&self.frames[i].number).cloned().unwrap_or_default());
        }
        settings.retain(|k, _| KEYS.contains(&k));
        let (settings, _) = self.of_use(&settings, false);
        let ticked = settings.keys().filter(|k| !OF_ONE_FILM.contains(&k.as_str())).cloned().collect();
        self.presetting.window.open = false;
        self.presetting.draft = Some(Draft { name: String::new(), settings, ticked, error: None, opened: true });
    }

    /// The window that saves a preset, over the rest.
    pub(in crate::app) fn preset_draft_window(&mut self, ctx: &egui::Context) {
        let Some(mut draft) = self.presetting.draft.take() else { return };
        let (mut save, mut close) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("preset-draft")).show(ctx, |ui| {
            ui.set_width(DRAFT);
            ui.heading(tr!("Save a preset"));
            if draft.settings.is_empty() {
                ui.label(tr!("No setting a preset can keep is changed here yet."));
                ui.add_space(look::GAP);
                close = ui.button(tr!("Close")).clicked();
                return;
            }
            if self.presetting.window.path.is_none() {
                notice::warning(ui, unread());
            }
            ui.weak(tr!("Only the settings ticked are kept, and changed where the preset is used."));
            ui.add_space(look::GAP);
            let field = ui
                .horizontal(|ui| {
                    let label = ui.label(tr!("Name"));
                    ui.add(egui::TextEdit::singleline(&mut draft.name).char_limit(NAME).desired_width(ui.available_width())).labelled_by(label.id)
                })
                .inner;
            if std::mem::take(&mut draft.opened) {
                field.request_focus();
            }
            if field.changed() {
                draft.error = None;
            }
            let replaces = taken(&self.presets.list, draft.name.trim());
            ui.add_space(look::GAP);
            egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 330.0).clamp(80.0, 420.0)).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                for (title, settings) in grouped(&draft.settings) {
                    ui.weak(title);
                    for (key, value) in settings {
                        let mut on = draft.ticked.contains(key);
                        let r = widgets::checkbox(ui, &mut on, own_text(key, value));
                        if OF_ONE_FILM.contains(&key) {
                            r.on_hover_text(tr!("Seldom suits another film: ticked, it goes in the preset"));
                        }
                        if on {
                            draft.ticked.insert(key.into());
                        } else {
                            draft.ticked.remove(key);
                        }
                    }
                }
            });
            ui.add_space(look::GAP);
            // The line's place is kept: the buttons stay where they are.
            let can = !draft.name.trim().is_empty() && !draft.ticked.is_empty();
            match &draft.error {
                Some(e) => notice::error(ui, e.clone()),
                None if draft.name.trim().is_empty() => ui.weak(tr!("Give it a name")),
                None if draft.ticked.is_empty() => ui.weak(tr!("Tick one setting at least")),
                None if replaces => ui.weak(tr!("A preset has this name already: it is replaced")),
                None => ui.weak(count(draft.ticked.len())),
            };
            ui.add_space(look::GAP);
            ui.horizontal(|ui| {
                save = widgets::primary_button(ui, can, if replaces { tr!("Replace") } else { tr!("Save") }, false).clicked();
                close = ui.button(tr!("Cancel")).clicked();
            });
            // Enter never loses anything: a preset is replaced by its button.
            save |= can && !replaces && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        });
        if save {
            match self.keep_preset(&draft) {
                Ok(()) => {
                    let name = draft.name.trim();
                    self.say(if self.presetting.window.path.is_some() { tr!("preset “{}” saved", name) } else { tr!("preset “{}” kept until plenka is closed", name) });
                    return;
                }
                Err(e) => draft.error = Some(crate::app::in_words(&format!("{e:#}"))),
            }
        }
        if !close && !modal.should_close() {
            self.presetting.draft = Some(draft);
        }
    }

    /// The preset `draft` among the user's, and in their file; as before if
    /// it cannot be.
    fn keep_preset(&mut self, draft: &Draft) -> anyhow::Result<()> {
        self.catch_up(File::Presets);
        let typed = draft.name.trim();
        let name = named(&self.presets.list, typed).map_or(typed, |p| &p.name).to_string();
        let settings = draft.settings.iter().filter(|(k, _)| draft.ticked.contains(*k)).map(|(k, v)| (k.clone(), v.clone())).collect();
        let preset = Preset { name, settings };
        preset.check()?;
        let mut all = self.presets.clone();
        all.set(preset);
        self.store_presets(all).inspect_err(|e| {
            self.ask_about(File::Presets, e);
        })
    }

    /// The window of the user's presets, when open.
    pub(in crate::app) fn presets_window(&mut self, ctx: &egui::Context) {
        if !self.presetting.window.open {
            self.presetting.window.gone = None;
            return;
        }
        let mut window = std::mem::take(&mut self.presetting.window);
        let mut edited = self.presets.clone();
        let mut typing = window.typing.take();
        let (mut left, mut back, mut add) = (false, false, false);
        let saved = window.saved(unread());
        let about = tr!("Settings for any roll. A roll keeps the values, not the name: a preset changed here changes no roll.");
        let frame = library::Frame { id: "presets", title: tr!("Presets"), about: format!("{about}\n{saved}"), size: egui::vec2(720.0, 520.0) };
        let closed = frame.show(ctx, |ui| {
            let (mut list, fields) = library::columns(ui, ui.available_rect_before_wrap(), library::LIST);
            if let Some(gone) = &window.gone {
                back = library::gone(ui, &mut list, shown_name(&gone.thing.name), tr!("The rolls it was used on keep their settings"));
            }
            let card = |ui: &mut egui::Ui, p: &Preset, chosen: bool| {
                let lines = vec![count(p.settings.len())];
                library::card(ui, &Card { name: shown_name(&p.name), lines, chosen, kept: None }, None)
            };
            let copy = |all: &[Preset], p: Preset| Preset { name: free_name(shown_name(&p.name), |n| taken(all, n)), ..p };
            let new = |_: &[Preset]| {
                add = true;
                None
            };
            if let Some((at, thing)) = window.list(ui, ("presets-list", list), &mut edited.list, card, copy, new) {
                window.gone = Some(Gone { at, thing, places: Vec::new(), recipes: Vec::new() });
            }
            library::column(ui, "preset", fields, |ui| {
                window.notices(ui, saved);
                let Some(p) = edited.list.get_mut(window.shown) else {
                    ui.weak(tr!("No presets yet: change some settings, then save them under a name"));
                    return;
                };
                ui.horizontal(|ui| {
                    let label = ui.label(tr!("Name"));
                    let mut name = typing.as_ref().filter(|t| t.0 == p.name).map_or_else(|| shown_name(&p.name).to_string(), |t| t.1.clone());
                    let field = ui.add(egui::TextEdit::singleline(&mut name).char_limit(NAME).desired_width(240.0)).labelled_by(label.id);
                    if field.changed() {
                        typing = Some((p.name.clone(), name));
                    }
                    left = field.lost_focus();
                });
                ui.add_space(look::GAP);
                let mut out = None;
                let alone = p.settings.len() == 1;
                for (title, settings) in grouped(&p.settings) {
                    ui.weak(title);
                    for (key, value) in settings {
                        ui.horizontal(|ui| {
                            let why = if alone { tr!("A preset holds one setting at least") } else { tr!("Take it out of the preset") };
                            if ui.add_enabled(!alone, |ui: &mut egui::Ui| icons::button(ui, Icon::Cross, &tr!("Remove {}", name_of(key)), why)).clicked() {
                                out = Some(key);
                            }
                            ui.label(own_text(key, value));
                        });
                    }
                }
                if let Some(key) = out {
                    p.settings.remove(key);
                }
                ui.add_space(look::GAP);
                ui.add(egui::Label::new(egui::RichText::new(tr!("To change its values: use it, move the settings, then save them under the same name.")).weak()).wrap());
            });
        });
        let mut refused = None;
        match window.drawn(closed, &edited.list, (typing, left), shown_name, |n| taken(&edited.list, n)) {
            Typed::Taken(to) => refused = Some(tr!("a preset is already named {}", to)),
            Typed::Renamed(from, to) => edited.list.iter_mut().filter(|p| p.name == from).for_each(|p| p.name = to.clone()),
            _ => {}
        }
        if back {
            window.put_back(&mut edited.list, taken);
        }
        let mut changed = false;
        if edited != self.presets {
            self.presets = edited;
            changed = true;
        }
        self.presetting.window = window;
        if changed {
            let problem = library::problem(&self.presets.list, Preset::check, |n| tr!("two presets are named {}", n));
            self.store(File::Presets, problem);
        }
        if refused.is_some() {
            self.presetting.window.error = refused;
        }
        if add {
            self.draft_preset();
        }
    }
}

/// How many settings, in words.
fn count(n: usize) -> String {
    if n == 1 { tr!("1 setting").to_string() } else { tr!("{} settings", n) }
}

/// That the presets are not saved.
fn unread() -> &'static str {
    tr!("Not saved: the presets' file did not read (see the report)")
}
