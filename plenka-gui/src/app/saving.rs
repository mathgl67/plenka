// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Saving the roll's settings and information: automatic, a second after
//! the last change; each save a step for undo.

use super::App;
use eframe::egui;
use plenka_roll::settings_file::FILE_NAME;
use std::path::Path;
use std::time::{Duration, Instant};

/// How many steps undo keeps.
const UNDO: usize = 200;

/// A step back, or forth.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Step {
    /// To these texts: the settings, the information.
    Texts((String, String)),
    /// The frames numbered so.
    Renumbered(plenka_roll::renumber::Renumbering),
}

/// What was saved, and when to save next.
pub(super) struct Saving {
    /// The settings as last saved.
    pub(super) saved: String,
    /// Since when the settings or the information differ from the files:
    /// saved once `autosave_delay` passed with the pointer released.
    pub(super) dirty_since: Option<Instant>,
    pub(super) autosave_delay: Duration,
    /// The references of frames were made again since the last save
    /// (`reference.rs`): alone, they are no step for undo.
    pub(super) renewed: bool,
    /// The texts (settings, information) a save failed to write: not tried
    /// again until they change.
    pub(super) failed: Option<(String, String)>,
    /// The texts saved before each save, for undo; and those undone.
    pub(super) undo: Vec<Step>,
    pub(super) redo: Vec<Step>,
    /// The name typed for a snapshot.
    pub(super) snapshot_name: String,
}

impl Default for Saving {
    fn default() -> Saving {
        Saving {
            saved: String::new(),
            dirty_since: None,
            autosave_delay: Duration::from_secs(1),
            renewed: false,
            failed: None,
            undo: Vec::new(),
            redo: Vec::new(),
            snapshot_name: String::new(),
        }
    }
}

impl Saving {
    /// A step for undo; nothing is left to redo.
    pub(super) fn record(&mut self, step: Step) {
        self.undo.push(step);
        self.redo.clear();
        if self.undo.len() > UNDO {
            self.undo.remove(0);
        }
    }
}

impl App {
    /// The texts of the settings and the information as edited.
    pub(super) fn texts_now(&self) -> (String, String) {
        (self.settings.to_toml(), self.info.file.to_string())
    }

    /// The texts as last saved.
    pub(super) fn texts_saved(&self) -> (String, String) {
        (self.saving.saved.clone(), self.info.saved.clone())
    }

    /// Save what changed (the settings, the information), a step for undo.
    pub(super) fn save(&mut self) {
        self.write(true);
    }

    /// Save what changed; whether it could not be, and would be lost.
    pub(super) fn save_fails(&mut self) -> bool {
        self.save();
        self.dir.is_some() && self.saving.failed.is_some()
    }

    /// Save what changed; `record`: the texts saved before are a step for
    /// undo (not when undoing).
    pub(super) fn write(&mut self, record: bool) {
        let Some(dir) = self.dir.clone() else { return };
        let before = self.texts_saved();
        let mut ok = true;
        if self.settings.to_toml() != self.saving.saved {
            let path = dir.join(FILE_NAME);
            match self.settings.save(&path) {
                Ok(()) => {
                    self.saving.saved = self.settings.to_toml();
                    self.log.push(format!("saved {}", path.display()));
                }
                Err(e) => {
                    self.fail(format!("{e:#}"));
                    ok = false;
                }
            }
        }
        ok &= self.save_info(&dir);
        self.saving.dirty_since = None;
        self.saving.failed = (!ok).then(|| self.texts_now());
        let after = self.texts_saved();
        let renewed = std::mem::take(&mut self.saving.renewed) && before.1 == after.1 && super::reference::alike(&before.0, &after.0);
        if record && !renewed && before != after {
            self.saving.record(Step::Texts(before));
        }
    }

    /// Save a second after the last change, once the pointer is released
    /// (not at each step of a drag, nor at each key typed).
    pub(super) fn autosave(&mut self, ctx: &egui::Context) {
        let now = self.texts_now();
        if self.dir.is_none() || now == self.texts_saved() || self.saving.failed.as_ref() == Some(&now) {
            self.saving.dirty_since = None;
            return;
        }
        let since = *self.saving.dirty_since.get_or_insert_with(Instant::now);
        let left = self.saving.autosave_delay.saturating_sub(since.elapsed());
        if !left.is_zero() || ctx.input(|i| i.pointer.any_down()) {
            ctx.request_repaint_after(left.max(Duration::from_millis(100)));
            return;
        }
        self.save();
    }

    /// Keep the roll's files as a version in its history.
    pub(super) fn snapshot(&mut self, dir: &Path, named: bool, label: &str) {
        match plenka_roll::history::snapshot(dir, named, label) {
            Ok(Some(v)) if named => self.log.push(format!("snapshot {}", v.path.display())),
            Ok(_) => {}
            Err(e) => self.fail(format!("history: {e:#}")),
        }
    }

    /// Save the information if it changed (the export reads it from the
    /// file). False if it could not be written.
    pub(super) fn save_info(&mut self, dir: &Path) -> bool {
        let text = self.info.file.to_string();
        if text == self.info.saved {
            return true;
        }
        let path = dir.join(plenka_roll::roll::FILE_NAME);
        match self.info.file.save(&path) {
            Ok(()) => {
                self.info.saved = text;
                self.known.learn(&super::canonical(dir), &self.info.file);
                self.log.push(format!("saved {}", path.display()));
                true
            }
            Err(e) => {
                self.fail(format!("{e:#}"));
                false
            }
        }
    }
}
