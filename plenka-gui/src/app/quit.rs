// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The window closed while a scan or an export is under way: asked first,
//! then the work stopped and waited for. Closed, or another roll opened, with
//! changes that cannot be saved: asked too.

use super::App;
use crate::i18n::tr;
use crate::question::{self, danger, safe};
use eframe::egui;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// Closing the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Quit {
    #[default]
    No,
    /// Asked, as work is under way.
    Asked,
    /// The work told to stop, waited for.
    Stopping,
    /// The window closes, whatever is under way.
    Now,
}

/// What would lose changes that could not be saved: held, and asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Leaving {
    /// Another roll opened, this folder's.
    Open(PathBuf),
    /// The window closed.
    Quit,
}

impl App {
    /// Whether an export is being written.
    pub(super) fn exporting(&self) -> bool {
        self.export.as_ref().is_some_and(|e| e.done.is_none())
    }

    /// The window asked to close: held while a scan or an export is under
    /// way, and the question asked.
    pub(super) fn quit_window(&mut self, ctx: &egui::Context) {
        // A folder watched holds nothing between two pictures.
        let scan = self.scan.busy() && !self.scan.watching();
        let import = self.import_busy() || self.scan.taking();
        let rest = scan || self.exporting() || self.protection.busy() || import;
        // A camera driven gets its settings back first; nothing to ask for that.
        if ctx.input(|i| i.viewport().close_requested()) && self.scan.driving() && !rest && self.quit == Quit::No {
            self.scan.stop();
            self.quit = Quit::Stopping;
        }
        let import = import || self.scan.driving();
        let work = rest || import;
        if ctx.input(|i| i.viewport().close_requested()) && work && self.quit != Quit::Now {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.quit == Quit::No {
                self.quit = Quit::Asked;
            }
        } else if ctx.input(|i| i.viewport().close_requested()) && self.quit != Quit::Now && self.save_fails() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.leaving = Some(Leaving::Quit);
        }
        if !matches!(self.quit, Quit::Asked | Quit::Stopping) {
            return;
        }
        // Done meanwhile: nothing holds the window any more.
        if !work {
            self.close_saved(ctx);
            return;
        }
        let stopping = self.quit == Quit::Stopping;
        let export = self.exporting();
        let title = if scan { tr!("Quit during the scan?") } else if export { tr!("Quit during the export?") } else if import { tr!("Quit during the import?") } else { tr!("Quit during the work on the scans' protection?") };
        let body = |ui: &mut egui::Ui| {
            ui.label(if scan {
                tr!("The scanner is at work. The frames already scanned are kept.")
            } else if export {
                tr!("The positives already written are kept, the others are not made.")
            } else if import {
                tr!("The pictures already imported are kept.")
            } else {
                tr!("The scans are safe: what was begun is left out, to do again.")
            });
            if stopping {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr!("stopping, then the window closes"));
                });
            }
        };
        // Told to stop, it is no longer a question: Escape changes nothing.
        let answers: &[_] = if stopping { &[danger(Quit::Now, tr!("Quit now"))] } else { &[safe(Quit::No, tr!("Go on working")), danger(Quit::Stopping, tr!("Stop and quit"))] };
        match question::ask(ctx, "quit", title, body, answers, if stopping { Quit::Stopping } else { Quit::No }) {
            Some(Quit::Now) => self.close_saved(ctx),
            Some(Quit::Stopping) if !stopping => {
                self.quit = Quit::Stopping;
                self.scan.stop();
                self.protection.stop();
                self.stop_import();
                if let Some(e) = &self.export {
                    e.cancel.store(true, Ordering::Relaxed);
                }
            }
            Some(Quit::No) => self.quit = Quit::No,
            _ => {}
        }
    }

    /// Asks before changes that cannot be saved are lost.
    pub(super) fn leaving_window(&mut self, ctx: &egui::Context) {
        let Some(leaving) = self.leaving.clone() else { return };
        #[derive(Clone, Copy, PartialEq)]
        enum Do {
            Save,
            Stay,
            Discard,
        }
        let body = |ui: &mut egui::Ui| {
            ui.label(tr!("The roll's settings or information could not be written in its folder. If you go on, the changes since the last save are lost."));
        };
        let answers = [safe(Do::Save, tr!("Save again")), safe(Do::Stay, tr!("Cancel")), danger(Do::Discard, tr!("Discard the changes"))];
        match question::ask(ctx, "leaving", tr!("Changes not saved"), body, &answers, Do::Stay) {
            None => {}
            // Still not saved: asked again.
            Some(Do::Save) if self.save_fails() => {}
            Some(Do::Stay) => self.leaving = None,
            Some(Do::Save | Do::Discard) => {
                self.leaving = None;
                match leaving {
                    Leaving::Open(dir) => self.open_now(ctx, &dir),
                    Leaving::Quit => self.close(ctx),
                }
            }
        }
    }

    /// Close the window, asking first if changes cannot be saved.
    fn close_saved(&mut self, ctx: &egui::Context) {
        if self.save_fails() {
            (self.quit, self.leaving) = (Quit::No, Some(Leaving::Quit));
        } else {
            self.close(ctx);
        }
    }

    fn close(&mut self, ctx: &egui::Context) {
        self.quit = Quit::Now;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}
