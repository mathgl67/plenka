// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Deleting frames from the roll: their scans and infrared passes sent to
//! the system's trash, their own settings and information removed, after a
//! confirmation. The positives already exported stay.

use crate::i18n::tr;
use crate::question::{self, danger, safe};
use super::App;
use crate::work::Which;
use eframe::egui;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// Send `files` to the system's trash; the tests remove them instead, the
/// user's trash left alone.
pub(crate) fn discard(files: &[PathBuf]) -> Result<(), String> {
    if cfg!(test) {
        files.iter().try_for_each(std::fs::remove_file).map_err(|e| e.to_string())
    } else {
        match plenka_roll::sandbox::flatpak_id() {
            Some(_) => discard_by_portal(files),
            None => trash::delete_all(files).map_err(|e| e.to_string()),
        }
    }
}

/// In a Flatpak, the home folder's trash is a hidden folder of the
/// application: `gio` asks the desktop's portal, which has the user's.
fn discard_by_portal(files: &[PathBuf]) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    let done = std::process::Command::new("gio").args(["trash", "--"]).args(files).output().map_err(|e| format!("gio: {e}"))?;
    if done.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&done.stderr).trim().to_string()) }
}

impl App {
    /// Whether the roll's files are in use: frames being measured, an
    /// export, a scan or work on their parity under way (no frame is deleted then).
    pub(super) fn files_busy(&self) -> bool {
        self.measuring() > 0 || self.export.as_ref().is_some_and(|e| e.done.is_none()) || self.scan.busy() || self.protection.busy() || self.import_busy()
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
        let title = match which[..] {
            [i] => tr!("Delete frame {}?", self.frames[i].number),
            _ => tr!("Delete {} frames ({})?", which.len(), self.numbers_of(&which)),
        };
        let trash = match which[..] {
            [i] => tr!("Move frame {} to the trash", self.frames[i].number),
            _ => tr!("Move {} frames to the trash", which.len()),
        };
        let body = |ui: &mut egui::Ui| {
            ui.label(match which[..] {
                [_] => tr!("These files go to the trash; the frame's own settings and information are removed:"),
                _ => tr!("These files go to the trash; the frames' own settings and information are removed:"),
            });
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for p in &files {
                    ui.monospace(p.strip_prefix(&dir).unwrap_or(p).display().to_string());
                }
            });
            ui.label(egui::RichText::new(tr!("The positives already exported stay.")).weak());
        };
        let answer = question::ask(ctx, "delete-frame", &title, body, &[safe(false, tr!("Cancel")), danger(true, &trash)], false);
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
            self.say(tr!("not while frames are measured, exported, scanned or protected").into());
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
        self.keep_all();
        let numbers = self.numbers_of(&gone.iter().copied().collect::<Vec<_>>());
        for &i in gone.iter().rev() {
            let n = self.frames[i].number;
            self.settings.frames.remove(&n);
            self.info.file.remove_frame(n);
            self.frames.remove(i);
        }
        self.info.typing = None;
        self.panel.texts.clear();
        self.work.remeasure = match self.work.remeasure.take() {
            Some(Which::Frames(f)) => Some(Which::Frames(f.into_iter().filter_map(|i| place_after(i, &gone)).collect())).filter(|w| *w != Which::Frames(BTreeSet::new())),
            other => other,
        };
        // The roll is analysed again without them.
        let view_open = self.view.open;
        self.places_changed();
        // The active frame, or the one that took its place; those selected
        // that stay.
        let active = self.selected.unwrap_or(0);
        let at = active - gone.range(..active).count();
        self.selected = if self.frames.is_empty() { None } else { Some(at.min(self.frames.len() - 1)) };
        self.also = self.also.iter().filter_map(|&i| place_after(i, &gone)).collect();
        self.view.open = view_open && self.selected.is_some();
        self.infrared = self.frames.iter().any(|f| plenka_roll::files::ir_path(&f.path).exists());
        self.changed(None);
        self.save();
        self.look_at_protection();
        self.say(if gone.len() > 1 { tr!("frames {} deleted", numbers) } else { tr!("frame {} deleted", numbers) });
    }

    /// Frame `i`'s files to the trash; whether its scan is gone.
    fn discard_files(&mut self, i: usize) -> bool {
        for p in plenka_roll::files::frame_files(&self.frames[i].path) {
            match discard(std::slice::from_ref(&p)) {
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
