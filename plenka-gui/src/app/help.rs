// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The "?" menu, and the pages of the user guide.

use super::{support, App};
use crate::i18n::{self, t, tr};
use crate::keymap::{self, Act};
use eframe::egui;

/// Where the guide is published.
const GUIDE: &str = "https://mathgl67.github.io/plenka/";

/// The guide's `page` ("tone"), in the interface's language; `version`: a
/// build of `main` ("0.4.0 (3d401f4)") has its own.
fn address(page: &str, version: &str) -> String {
    let dev = if version.contains('(') { "dev/" } else { "" };
    let lang = match i18n::lang() {
        i18n::Lang::Fr => "fr",
        _ => "en",
    };
    format!("{GUIDE}{dev}{lang}/{page}.html")
}

/// Show the guide's `page` in the browser.
pub(super) fn open_guide(ctx: &egui::Context, page: &str) {
    ctx.open_url(egui::OpenUrl::new_tab(address(page, plenka_roll::VERSION)));
}

impl App {
    /// The "?" menu: what explains the interface, and what it did.
    pub(super) fn help_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("?", |ui| {
            // Each entry and its key on one line.
            ui.set_min_width(250.0);
            if ui.add(crate::widgets::menu_entry(tr!("Keyboard and mouse"), keymap::keys_of(Act::Help))).clicked() {
                self.help = !self.help;
                ui.close();
            }
            if ui.add(crate::widgets::menu_entry(t("Find an action…"), keymap::keys_of(Act::Palette))).on_hover_text(tr!("Every action by its name, those without a key too")).clicked() {
                self.open_palette();
                ui.close();
            }
            if ui.button(tr!("User guide")).on_hover_text(tr!("In your browser")).clicked() {
                open_guide(ui.ctx(), "introduction");
                ui.close();
            }
            ui.separator();
            let mut report = egui::RichText::new(self.report_title());
            if !self.errors.is_empty() {
                report = report.color(ui.visuals().error_fg_color);
            }
            if ui.button(report).on_hover_text(tr!("Every line of the work: frames measured, dusty frames, files written, errors")).clicked() {
                self.report = true;
                ui.close();
            }
            let idle = !self.supporting && !self.scan.busy();
            let hover = if idle { tr!("One file to send to have your scanner supported, or a problem understood: the version, what the scanner answers, the errors; no picture. Nothing is sent by itself") } else { tr!("The scanner is busy: wait for the end of the work") };
            if ui.add_enabled(idle, egui::Button::new(tr!("Report for support…"))).on_hover_text(hover).on_disabled_hover_text(hover).clicked() {
                ui.close();
                if let Some(path) = support::pick() {
                    self.write_support(ui.ctx(), path, plenka_roll::support::report);
                }
            }
            if ui.add(crate::widgets::menu_entry(tr!("Performance"), keymap::keys_of(Act::Performance))).on_hover_text(tr!("How long the work takes: the jobs under way, each stage's times")).clicked() {
                self.perf.open = !self.perf.open;
                ui.close();
            }
            ui.separator();
            ui.weak(format!("plenka {}", plenka_roll::VERSION));
        })
        .response
        .on_hover_text(keymap::hint(tr!("Keyboard and mouse, user guide, report"), Act::Help));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_of_the_version() {
        assert_eq!(address("tone", "0.4.0"), "https://mathgl67.github.io/plenka/en/tone.html");
        assert_eq!(address("tone", "0.4.0 (3d401f4)"), "https://mathgl67.github.io/plenka/dev/en/tone.html");
    }
}
