// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The "?" menu, the keys' window (F1), and the pages of the user guide.

use super::{support, App};
use crate::i18n::{self, tr, t};
use crate::keymap::{self, Act};
use crate::{look, widgets};
use eframe::egui;
use egui::collapsing_header::CollapsingState;
use std::collections::BTreeSet;

/// Where the guide is published.
const GUIDE: &str = "https://mathgl67.github.io/plenka/";

/// A column of the keys' window, points.
const COLUMN: f32 = 470.0;
/// The space between its columns, and around them in the window.
const AROUND: f32 = 24.0;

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

/// What is typed over the keys' window, and the sections folded or unfolded
/// against what they are at first; both go with the window.
#[derive(Default)]
pub(super) struct Keys {
    pub(super) filter: String,
    turned: BTreeSet<&'static str>,
}

/// The rows of `section` where each word of `filter` is, in the keys or in
/// what they do; all of them when it is the title that has them.
fn matching(section: &'static keymap::Section, filter: &str) -> Vec<&'static keymap::Row> {
    let filter = filter.to_lowercase();
    let has = |text: String| filter.split_whitespace().all(|w| text.to_lowercase().contains(w));
    let whole = has(t(section.title).to_string());
    section.rows.iter().filter(|r| whole || has(format!("{} {}", r.keys(), r.what()))).collect()
}

impl App {
    /// The "?" menu: what explains the interface, and what it did.
    pub(super) fn help_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("?", |ui| {
            if ui.add(egui::Button::new(tr!("Keyboard and mouse")).shortcut_text("F1")).clicked() {
                self.help = !self.help;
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
            if ui.add(egui::Button::new(tr!("Performance")).shortcut_text(keymap::keys_of(Act::Performance))).on_hover_text(tr!("How long the work takes: the jobs under way, each stage's times")).clicked() {
                self.perf.open = !self.perf.open;
                ui.close();
            }
            ui.separator();
            ui.weak(format!("plenka {}", plenka_roll::VERSION));
        })
        .response
        .on_hover_text(tr!("Keyboard and mouse (F1), user guide, report"));
    }

    /// The keys and the mouse, in a window (F1, ?): on the left those of the
    /// screen or of the tool in hand; on the right the others, folded.
    pub(super) fn help_window(&mut self, ctx: &egui::Context) {
        if !self.help {
            self.keys = Keys::default();
            return;
        }
        let mut open = true;
        let window = egui::Window::new(tr!("Keyboard and mouse")).id(egui::Id::unique("help")).open(&mut open).collapsible(false).resizable(false);
        // Under the top bar, within the window, scrolled when it is not tall enough.
        let screen = ctx.content_rect().size();
        let column = COLUMN.min((screen.x - 5.0 * AROUND) / 2.0);
        let height = (screen.y - 160.0).max(200.0);
        let sections = keymap::help(self.place());
        let keys = &mut self.keys;
        window.anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 45.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let label = ui.label(tr!("Find"));
                ui.add(egui::TextEdit::singleline(&mut keys.filter).desired_width(240.0).hint_text(tr!("a key, or a word"))).labelled_by(label.id);
            });
            ui.add_space(look::GAP);
            let found: Vec<_> = sections.iter().map(|&s| (s, matching(s, &keys.filter))).filter(|(_, rows)| !rows.is_empty()).collect();
            let all = keys.filter.trim().is_empty();
            // Filtered: what is found, all of it, the columns about as long.
            let long = |s: &[(&keymap::Section, Vec<&keymap::Row>)]| s.iter().map(|s| s.1.len() + 1).sum::<usize>();
            let split = if all { 1 } else { (1..=found.len()).min_by_key(|&k| long(&found[..k]).abs_diff(long(&found[k..]))).unwrap_or(0) };
            egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).show(ui, |ui| {
                ui.set_width(2.0 * column + AROUND);
                if found.is_empty() {
                    ui.weak(tr!("No key does that"));
                }
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = AROUND;
                    for (k, half) in [&found[..split], &found[split..]].into_iter().enumerate() {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.x = look::GAP;
                            ui.set_width(column);
                            for (section, rows) in half {
                                keys.section(ui, section, rows, (all, k == 0), column);
                            }
                        });
                    }
                });
            });
        });
        self.help &= open;
    }
}

impl Keys {
    /// `section`'s `rows`; `all`: nothing is typed, and it folds, unfolded at
    /// first if it is the screen's `own`.
    fn section(&mut self, ui: &mut egui::Ui, section: &'static keymap::Section, rows: &[&keymap::Row], (all, own): (bool, bool), width: f32) {
        let title = t(section.title);
        if all {
            let shown = own != self.turned.contains(section.title);
            let mut state = CollapsingState::load_with_default_open(ui.ctx(), ui.scope_id().with(section.title), shown);
            state.set_open(shown);
            widgets::section_header(ui, title, width, &mut state, None);
            if state.is_open() != shown && !self.turned.remove(section.title) {
                self.turned.insert(section.title);
            }
            if !shown {
                return;
            }
        } else {
            widgets::heading(ui, title);
        }
        egui::Grid::new(("help", section.title)).num_columns(2).min_col_width(100.0).spacing([16.0, 4.0]).show(ui, |ui| {
            for row in rows {
                ui.monospace(row.keys());
                ui.add(egui::Label::new(row.what()).wrap());
                ui.end_row();
            }
        });
        ui.add_space(look::GAP);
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

    #[test]
    fn keys_found_by_what_they_do() {
        let all = keymap::help(keymap::place::TABLE);
        let found = |filter: &str| all.iter().flat_map(|s| matching(s, filter)).map(|r| r.keys()).collect::<Vec<_>>();
        assert_eq!(found("DUST retouch"), ["S"]);
        assert!(found("mirror").contains(&"H".to_string()));
        assert!(found("nothing like it").is_empty());
        // A section by its title: all of its rows, beside those that say it.
        assert_eq!(found("light table").iter().filter(|k| *k == "Escape").count(), 1);
        assert_eq!(found("").len(), all.iter().map(|s| s.rows.len()).sum::<usize>());
    }
}
