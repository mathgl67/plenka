// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Undo, redo, and the History menu: snapshots of the roll's files
//! (`plenka.toml`, `roll.toml`) kept in `.plenka/history`, restored.

use plenka_filmscan::{retouch::Stamp, zone::Zone};
use crate::i18n::tr;
use crate::keymap::{self, Act};
use super::information::Info;
use super::settings_panel::REMEASURE;
use super::App;
use eframe::egui;
use plenka_roll::history::{self, Version};
use plenka_roll::roll::RollFile;
use plenka_roll::settings_file::{SettingsFile, FILE_NAME};

/// Where the item at `chosen` of `was` is in `now`, after an undo or a redo:
/// at its place in a list as long (it may have changed), else where the same
/// one is.
fn still<T: PartialEq>(chosen: Option<usize>, was: &[T], now: &[T]) -> Option<usize> {
    let k = chosen.filter(|&k| k < was.len())?;
    if was.len() == now.len() { Some(k) } else { now.iter().position(|t| *t == was[k]) }
}

impl App {
    /// Whether the settings or the information differ from the files.
    pub(super) fn unsaved(&self) -> bool {
        self.texts_now() != self.texts_saved()
    }

    /// Saved, or not yet, or not written.
    pub(super) fn save_state(&self, ui: &mut egui::Ui) {
        if self.dir.is_none() {
            return;
        }
        if self.saving.failed.is_some() {
            ui.colored_label(ui.visuals().error_fg_color, tr!("not saved")).on_hover_text(tr!("plenka.toml or roll.toml could not be written: see the report"));
        } else if self.unsaved() {
            ui.weak(tr!("saving…")).on_hover_text(tr!("The settings in plenka.toml, the information in roll.toml: saved as they change"));
        } else {
            ui.weak(tr!("saved")).on_hover_text(tr!("The settings in plenka.toml, the information in roll.toml: saved as they change"));
        }
    }

    /// Ctrl+Z, Ctrl+Shift+Z (and Ctrl+Y), unless a text is being typed.
    pub(super) fn undo_keys(&mut self, ctx: &egui::Context) {
        if self.dir.is_none() {
            return;
        }
        let (undo, redo) = (self.pressed(ctx, Act::Undo), self.pressed(ctx, Act::Redo));
        if undo {
            self.undo(ctx);
        } else if redo {
            self.redo(ctx);
        }
    }

    /// Back to the settings and information before the last change.
    pub(super) fn undo(&mut self, ctx: &egui::Context) {
        // A change not saved yet is the step undone.
        self.save();
        let Some(texts) = self.saving.undo.pop() else { return };
        self.saving.redo.push(self.texts_saved());
        self.apply(ctx, texts);
    }

    pub(super) fn redo(&mut self, ctx: &egui::Context) {
        // A change not saved yet starts a new history: nothing to redo.
        self.save();
        let Some(texts) = self.saving.redo.pop() else { return };
        self.saving.undo.push(self.texts_saved());
        self.apply(ctx, texts);
    }

    /// Edit these texts (settings, information) and save them, without a
    /// step for undo; the frames are measured again if a setting the
    /// measurement depends on changed, else rendered again.
    fn apply(&mut self, ctx: &egui::Context, (settings, info): (String, String)) {
        let settings = match SettingsFile::parse(&settings, FILE_NAME) {
            Ok(s) => s,
            Err(e) => return self.fail(format!("{e:#}")),
        };
        let info = match RollFile::parse(&info, plenka_roll::roll::FILE_NAME) {
            Ok(f) => f,
            Err(e) => return self.fail(format!("{e:#}")),
        };
        let was = self.drawn_by_hand();
        let remeasure = measured_differ(&self.settings, &settings);
        self.settings = settings;
        let saved = std::mem::take(&mut self.info.saved);
        self.info = Info::new(info);
        self.info.saved = saved;
        self.panel.texts.clear();
        self.write(false);
        if remeasure {
            self.resolve();
            self.work.remeasure = Some(crate::work::Which::All);
            self.work.recrop = false;
        } else {
            self.changed(None);
        }
        // No gesture goes on; what was chosen still is, if it is there.
        self.view.crop.drop_gesture();
        let now = self.drawn_by_hand();
        let (zones, retouch) = (&mut self.view.zones, &mut self.view.retouch);
        let chosen = (still(zones.chosen, &was.0, &now.0), still(retouch.chosen, &was.1, &now.1));
        zones.drop_gesture();
        retouch.forget();
        (zones.chosen, retouch.chosen) = chosen;
        ctx.request_repaint();
    }

    /// The active frame's masks and strokes.
    fn drawn_by_hand(&self) -> (Vec<Zone>, Vec<Stamp>) {
        self.selected.filter(|&i| i < self.frames.len()).map(|i| (self.zones_of(i), self.stamps_of(i))).unwrap_or_default()
    }

    /// Restore version `v`, the files as they are kept first (and the
    /// restore a step for undo).
    pub(super) fn restore(&mut self, ctx: &egui::Context, v: &Version) {
        let Some(dir) = self.dir.clone() else { return };
        let files = match history::load(v) {
            Ok(f) => f,
            Err(e) => return self.fail(format!("history: {e:#}")),
        };
        self.save();
        self.snapshot(&dir, false, "before restore");
        let before = self.texts_saved();
        self.apply(ctx, (files.settings.unwrap_or_default(), files.info.unwrap_or_default()));
        if self.texts_saved() != before {
            self.saving.undo.push(before);
            self.saving.redo.clear();
        }
        self.log.push(format!("restored {}", v.path.display()));
    }

    /// The History menu: undo, redo, a named snapshot, the versions kept.
    pub(super) fn history_menu(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(self.dir.is_some(), |ui| {
            // Open through clicks inside: the snapshot's name is typed in it.
            let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            egui::containers::menu::MenuButton::new(tr!("History")).config(config).ui(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.saving.undo.is_empty() || self.unsaved(), egui::Button::new(tr!("Undo"))).on_hover_text(keymap::keys_of(Act::Undo)).clicked() {
                        self.undo(ui.ctx());
                    }
                    if ui.add_enabled(!self.saving.redo.is_empty(), egui::Button::new(tr!("Redo"))).on_hover_text(keymap::keys_of(Act::Redo)).clicked() {
                        self.redo(ui.ctx());
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    let label = ui.label(tr!("Snapshot"));
                    ui.add(egui::TextEdit::singleline(&mut self.saving.snapshot_name).desired_width(160.0).hint_text(tr!("name"))).labelled_by(label.id);
                    let name = self.saving.snapshot_name.trim().to_string();
                    if ui.add_enabled(!name.is_empty(), egui::Button::new(tr!("Keep"))).on_hover_text(tr!("Keep the settings and information as they are, by this name")).clicked()
                        && let Some(dir) = self.dir.clone()
                    {
                        self.save();
                        self.snapshot(&dir, true, &name);
                        self.saving.snapshot_name.clear();
                    }
                });
                ui.separator();
                let versions = self.dir.as_deref().map(history::list).unwrap_or_default();
                if versions.is_empty() {
                    ui.weak(tr!("no versions kept yet"));
                }
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    egui::Grid::new("versions").num_columns(3).show(ui, |ui| {
                        for v in &versions {
                            if v.named {
                                ui.strong(&v.label);
                            } else {
                                ui.weak(automatic(&v.label));
                            }
                            ui.label(age(v.time));
                            if ui.button(tr!("Restore")).on_hover_text(v.path.display().to_string()).clicked() {
                                self.restore(ui.ctx(), v);
                                ui.close();
                            }
                            ui.end_row();
                        }
                    });
                });
            })
            .0
            .on_hover_text(tr!("Undo, redo, and the versions of the settings and information kept in .plenka/history"));
        });
    }
}

/// The name of a version kept automatically, as shown (the folder's in
/// English).
pub(super) fn automatic(label: &str) -> String {
    match label {
        "opened" => tr!("opened").into(),
        "export" => tr!("export").into(),
        "before restore" => tr!("before restore").into(),
        other => match (other.strip_prefix("before deleting frame "), other.strip_prefix("before deleting frames ")) {
            (Some(n), _) => tr!("before deleting frame {}", n),
            (_, Some(n)) => tr!("before deleting frames {}", n),
            _ => other.into(),
        },
    }
}

/// How long ago `time` (seconds since 1970) was.
pub(super) fn age(time: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    match now.saturating_sub(time) {
        0..60 => tr!("just now").to_string(),
        s @ 60..3600 => tr!("{} min ago", s / 60),
        s @ 3600..86400 => tr!("{} h ago", s / 3600),
        s => tr!("{} days ago", s / 86400),
    }
}

/// Whether the settings the measurement depends on differ, for the roll or
/// a frame.
fn measured_differ(a: &SettingsFile, b: &SettingsFile) -> bool {
    let frames = a.frames.keys().chain(b.frames.keys());
    let tables = std::iter::once((Some(&a.roll), Some(&b.roll))).chain(frames.map(|n| (a.frames.get(n), b.frames.get(n))));
    tables.into_iter().any(|(x, y)| REMEASURE.iter().any(|k| x.and_then(|t| t.get(*k)) != y.and_then(|t| t.get(*k))))
}
