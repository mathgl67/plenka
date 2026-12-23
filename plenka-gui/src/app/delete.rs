// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Deleting frames from the roll: their scans and infrared passes sent to
//! the system's trash, their own settings and information removed, after a
//! confirmation. The positives already exported stay.

use crate::i18n::tr;
use super::App;
use crate::work::Which;
use eframe::egui;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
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

    /// Asks before the frames `delete` are deleted.
    pub(super) fn delete_window(&mut self, ctx: &egui::Context) {
        self.delete.retain(|&i| i < self.frames.len());
        if self.delete.is_empty() {
            return;
        }
        let which = self.delete.clone();
        let files: Vec<PathBuf> = which.iter().flat_map(|&i| plenka_roll::files::frame_files(&self.frames[i].path)).collect();
        let dir = self.dir.clone().unwrap_or_default();
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique("delete-frame")).show(ctx, |ui| {
            match which[..] {
                [i] => {
                    ui.heading(tr!("Delete frame {}?", self.frames[i].number));
                    ui.label(tr!("These files go to the trash; the frame's own settings and information are removed:"));
                }
                _ => {
                    ui.heading(tr!("Delete {} frames ({})?", which.len(), self.numbers_of(&which)));
                    ui.label(tr!("These files go to the trash; the frames' own settings and information are removed:"));
                }
            }
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for p in &files {
                    ui.monospace(p.strip_prefix(&dir).unwrap_or(p).display().to_string());
                }
            });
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
            self.delete.clear();
            if yes {
                self.delete_frames(&which);
            }
        }
    }

    /// Delete frames `which` (in order): their files to the trash, then
    /// their settings and information; the roll analysed again without them.
    /// One whose scan can not be removed stays.
    pub(super) fn delete_frames(&mut self, which: &[usize]) {
        let Some(dir) = self.dir.clone() else { return };
        if self.files_busy() {
            self.say(tr!("not while frames are measured, exported or scanned").into());
            return;
        }
        // What the roll was, in its history (History brings the settings
        // and information back; the trash, the files).
        self.save();
        self.snapshot(&dir, false, &format!("before deleting frame{} {}", if which.len() > 1 { "s" } else { "" }, self.numbers_of(which)));
        let gone: BTreeSet<usize> = which.iter().copied().filter(|&i| self.discard_files(i)).collect();
        if gone.is_empty() {
            return;
        }
        let numbers = self.numbers_of(&gone.iter().copied().collect::<Vec<_>>());
        for &i in gone.iter().rev() {
            let n = self.frames[i].number;
            self.settings.frames.remove(&n);
            self.info.file.remove_frame(n);
            self.frames.remove(i);
        }
        self.info.typing = None;
        self.panel.texts.clear();
        // The work under way knew the frames by their place: what it sends
        // now is dropped (an older generation), and the roll analysed again.
        let generation = self.work.generation.fetch_add(1, Ordering::Relaxed) + 1;
        for f in &mut self.frames {
            f.shown = f.shown.max(generation);
        }
        self.work.remeasure = match self.work.remeasure.take() {
            Some(Which::Frames(f)) => Some(Which::Frames(f.into_iter().filter_map(|i| place_after(i, &gone)).collect())).filter(|w| *w != Which::Frames(BTreeSet::new())),
            other => other,
        };
        self.work.launched = None;
        self.work.viewer.forget();
        self.work.analysis = None;
        self.work.analysis_cache = Default::default();
        self.visible.clear();
        let view_open = self.view.open;
        self.view = Default::default();
        // The active frame, or the one that took its place; those selected
        // that stay.
        let active = self.selected.unwrap_or(0);
        let at = active - gone.range(..active).count();
        self.selected = if self.frames.is_empty() { None } else { Some(at.min(self.frames.len() - 1)) };
        self.also = self.also.iter().filter_map(|&i| place_after(i, &gone)).collect();
        self.reach = None;
        self.view.open = view_open && self.selected.is_some();
        self.infrared = self.frames.iter().any(|f| plenka_roll::files::ir_path(&f.path).exists());
        self.changed(None);
        self.save();
        self.say(if gone.len() > 1 { tr!("frames {} deleted", numbers) } else { tr!("frame {} deleted", numbers) });
    }

    /// Frame `i`'s files to the trash; whether its scan is gone.
    fn discard_files(&mut self, i: usize) -> bool {
        for p in plenka_roll::files::frame_files(&self.frames[i].path) {
            match discard(&p) {
                Ok(()) => self.log.push(format!("{}: moved to the trash", p.display())),
                Err(e) => {
                    self.fail(format!("{}: {e}", p.display()));
                    // The scan still there: the frame stays.
                    if p == self.frames[i].path {
                        return false;
                    }
                }
            }
        }
        true
    }
}

/// Where frame `i` is once the frames `gone` are; none if it is one.
fn place_after(i: usize, gone: &BTreeSet<usize>) -> Option<usize> {
    (!gone.contains(&i)).then(|| i - gone.range(..i).count())
}
