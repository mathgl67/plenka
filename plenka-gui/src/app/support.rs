// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The report for support ("?" menu): one text file the user sends, with
//! what the scanner answers and what went wrong (`plenka_roll::support`).

use super::App;
use crate::i18n::tr;
use crate::work::{self, Asker, ToApp};
use eframe::egui;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Where to write it, asked in the system's dialog.
pub(super) fn pick() -> Option<PathBuf> {
    rfd::FileDialog::new().set_file_name("plenka-report.txt").add_filter("txt", &["txt"]).save_file()
}

impl App {
    /// Write the report to `path`, off the interface thread: the scanner
    /// may take a while to answer `ask`.
    pub(super) fn write_support(&mut self, ctx: &egui::Context, path: PathBuf, ask: Asker) {
        let mut said = self.log.clone();
        // The Scan screen's own error is not in the log.
        if let Some(Err(e)) = &self.scan.status {
            said.push(format!("Scan screen: {e}"));
        }
        self.supporting = true;
        self.say(tr!("Asking the scanner… the report follows").into());
        let to = ToApp { tx: self.work.tx.clone(), ctx: ctx.clone(), cancel: Arc::new(AtomicBool::new(false)) };
        work::support(path, said, ask, to);
    }

    /// The report is written, or not.
    pub(super) fn support_written(&mut self, result: Result<PathBuf, String>) {
        self.supporting = false;
        match result {
            Ok(path) => {
                self.log.push(format!("Report for support: {}", path.display()));
                self.say(tr!("Report written: {}", path.display()));
            }
            Err(e) => self.fail(e),
        }
    }
}
