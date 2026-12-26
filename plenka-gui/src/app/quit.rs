// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The window closed while a scan or an export is under way: asked first,
//! then the work stopped and waited for. Closed, or another roll opened, with
//! changes that cannot be saved: asked too.

use crate::look;
use super::App;
use crate::i18n::tr;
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
        let work = self.scan.busy() || self.exporting();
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
        let modal = egui::Modal::new(egui::Id::unique("quit")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(if self.scan.busy() { tr!("Quit during the scan?") } else { tr!("Quit during the export?") });
            ui.label(if self.scan.busy() { tr!("The scanner is at work. The frames already scanned are kept.") } else { tr!("The positives already written are kept, the others are not made.") });
            ui.add_space(look::GAP);
            ui.horizontal(|ui| {
                if stopping {
                    ui.spinner();
                    ui.label(tr!("stopping"));
                    if ui.button(tr!("Quit now")).on_hover_text(tr!("Without waiting for the work to stop")).clicked() {
                        self.close_saved(ctx);
                    }
                } else if ui.button(tr!("Stop and quit")).clicked() {
                    self.quit = Quit::Stopping;
                    self.scan.stop();
                    if let Some(e) = &self.export {
                        e.cancel.store(true, Ordering::Relaxed);
                    }
                }
                if !stopping && ui.button(tr!("Go on working")).clicked() {
                    self.quit = Quit::No;
                }
            });
        });
        if !stopping && self.quit == Quit::Asked && modal.should_close() {
            self.quit = Quit::No;
        }
    }

    /// Asks before changes that cannot be saved are lost.
    pub(super) fn leaving_window(&mut self, ctx: &egui::Context) {
        let Some(leaving) = self.leaving.clone() else { return };
        let (mut again, mut discard, mut stay) = (false, false, false);
        let modal = egui::Modal::new(egui::Id::unique("leaving")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(tr!("Changes not saved"));
            ui.label(tr!("The roll's settings or information could not be written in its folder. If you go on, the changes since the last save are lost."));
            ui.add_space(look::GAP);
            ui.horizontal(|ui| {
                again = ui.button(tr!("Save again")).clicked();
                discard = ui.button(tr!("Discard the changes")).clicked();
                stay = ui.button(tr!("Cancel")).clicked();
            });
        });
        if discard || (again && !self.save_fails()) {
            self.leaving = None;
            match leaving {
                Leaving::Open(dir) => self.open_now(ctx, &dir),
                Leaving::Quit => self.close(ctx),
            }
        } else if stay || (!again && modal.should_close()) {
            self.leaving = None;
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
