// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Deleting a frame from the roll: its scan and its infrared pass sent to
//! the system's trash, its own settings and information removed, after a
//! confirmation. The positives already exported stay.

use crate::i18n::tr;
use super::App;
use eframe::egui;
use std::path::Path;
use std::sync::atomic::Ordering;

/// Send `path` to the system's trash; the tests remove it instead, the
/// user's trash left alone.
fn discard(path: &Path) -> Result<(), String> {
    if cfg!(test) {
        std::fs::remove_file(path).map_err(|e| e.to_string())
    } else {
        trash::delete(path).map_err(|e| e.to_string())
    }
}

impl App {
    /// Whether the roll's files are in use: frames being measured, an
    /// export or a scan under way (no frame is deleted then).
    pub(super) fn files_busy(&self) -> bool {
        self.measuring() > 0 || self.export.as_ref().is_some_and(|e| e.done.is_none()) || self.scan.busy()
    }

    /// Asks before frame `delete` is deleted.
    pub(super) fn delete_window(&mut self, ctx: &egui::Context) {
        let Some(i) = self.delete.filter(|&i| i < self.frames.len()) else {
            self.delete = None;
            return;
        };
        let f = &self.frames[i];
        let files = plenka_roll::files::frame_files(&f.path);
        let dir = self.dir.clone().unwrap_or_default();
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique("delete-frame")).show(ctx, |ui| {
            ui.heading(tr!("Delete frame {}?", f.number));
            ui.label(tr!("These files go to the trash; the frame's own settings and information are removed:"));
            for p in &files {
                ui.monospace(p.strip_prefix(&dir).unwrap_or(p).display().to_string());
            }
            ui.label(egui::RichText::new(tr!("The positives already exported stay.")).weak());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr!("Move to trash")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr!("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
        }
        if let Some(yes) = answer {
            self.delete = None;
            if yes {
                self.delete_frame(i);
            }
        }
    }

    /// Delete frame `i`: its files to the trash, then its settings and
    /// information; the roll analysed again without it.
    pub(super) fn delete_frame(&mut self, i: usize) {
        let Some(dir) = self.dir.clone() else { return };
        if self.files_busy() {
            self.say(tr!("not while frames are measured, exported or scanned").into());
            return;
        }
        let n = self.frames[i].number;
        // What the roll was, in its history (History brings the settings
        // and information back; the trash, the files).
        self.save();
        self.snapshot(&dir, false, &format!("before deleting frame {n}"));
        for p in plenka_roll::files::frame_files(&self.frames[i].path) {
            match discard(&p) {
                Ok(()) => self.log.push(format!("{}: moved to the trash", p.display())),
                Err(e) => {
                    self.fail(format!("{}: {e}", p.display()));
                    // The scan still there: the frame stays.
                    if p == self.frames[i].path {
                        return;
                    }
                }
            }
        }
        self.settings.frames.remove(&n);
        self.info.file.remove_frame(n);
        self.info.typing = None;
        self.panel.texts.clear();
        self.frames.remove(i);
        // The work under way knew the frames by their place: what it sends
        // now is dropped (an older generation), and the roll analysed again.
        let generation = self.work.generation.fetch_add(1, Ordering::Relaxed) + 1;
        for f in &mut self.frames {
            f.shown = f.shown.max(generation);
        }
        self.work.remeasure = match self.work.remeasure {
            Some(Some(j)) if j == i => None,
            Some(Some(j)) if j > i => Some(Some(j - 1)),
            other => other,
        };
        self.work.viewer.forget();
        self.work.analysis = None;
        self.work.analysis_cache = Default::default();
        self.visible.clear();
        let view_open = self.view.open;
        self.view = Default::default();
        self.selected = if self.frames.is_empty() { None } else { Some(i.min(self.frames.len() - 1)) };
        self.view.open = view_open && self.selected.is_some();
        self.infrared = self.frames.iter().any(|f| plenka_roll::files::ir_path(&f.path).exists());
        self.changed(None);
        self.save();
        self.say(tr!("frame {} deleted", n));
    }
}
