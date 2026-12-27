// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A new roll (a name, and the folder its own goes in, remembered), and a
//! folder of scans opened, chosen in the system's dialog or dropped on the
//! window.

use super::{keymap, App, Screen};
use crate::i18n::tr;
use crate::{look, widgets};
use eframe::egui;
use std::path::{Path, PathBuf};

/// The new roll asked about.
pub(super) struct NewRoll {
    pub(super) name: String,
    /// The folder its folder goes in.
    pub(super) parent: String,
    /// Just opened: its name has the keyboard.
    fresh: bool,
}

impl NewRoll {
    fn dir(&self) -> PathBuf {
        Path::new(self.parent.trim()).join(self.name.trim())
    }

    /// Why it cannot be made; empty: no name yet.
    fn refused(&self) -> Option<&'static str> {
        let name = self.name.trim();
        // Windows' rules everywhere: a roll is copied from one system to another.
        let bad = |c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c);
        let dir = self.dir();
        if name.is_empty() {
            Some("")
        } else if name.contains(bad) || name.ends_with('.') {
            Some(tr!("A folder's name cannot end with a dot, nor have any of / \\ : * ? \" < > |"))
        } else if !Path::new(self.parent.trim()).is_dir() {
            Some(tr!("The folder to put it in does not exist"))
        } else if dir.exists() && !std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_none()) {
            Some(tr!("There is one of this name already: to go on with it, open it"))
        } else {
            None
        }
    }
}

/// Where the first roll goes, unless another folder is chosen.
fn home() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    Some(home.join("Pictures")).filter(|p| p.is_dir()).unwrap_or(home)
}

impl App {
    /// Ask for a new roll's name.
    pub(super) fn ask_new_roll(&mut self) {
        let beside = || self.recent.iter().filter_map(|d| d.parent()).find(|p| p.is_dir()).map(Path::to_path_buf);
        let parent = self.rolls_in.clone().filter(|p| p.is_dir()).or_else(beside).unwrap_or_else(home);
        self.new_roll = Some(NewRoll { name: String::new(), parent: parent.display().to_string(), fresh: true });
    }

    /// The new roll's name and place asked; then it is open, to scan into
    /// (the scan makes its folder).
    pub(super) fn new_roll_window(&mut self, ctx: &egui::Context) {
        let Some(new) = &mut self.new_roll else { return };
        let (mut create, mut close) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("new-roll")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.heading(tr!("New roll"));
            ui.label(egui::RichText::new(tr!("A roll is a folder: its scans, its settings and its positives go there.")).weak());
            ui.add_space(look::GAP);
            let mut enter = false;
            egui::Grid::new("new-roll").num_columns(2).min_col_width(84.0).show(ui, |ui| {
                let label = ui.label(tr!("Name"));
                let r = ui.add(egui::TextEdit::singleline(&mut new.name).desired_width(320.0).hint_text("2026-001")).labelled_by(label.id);
                if std::mem::take(&mut new.fresh) {
                    r.request_focus();
                }
                enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.end_row();
                let label = ui.label(tr!("In the folder"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut new.parent).desired_width(230.0)).labelled_by(label.id);
                    if ui.button(tr!("Browse…")).clicked()
                        && let Some(d) = crate::scan::pick_folder(&new.parent)
                    {
                        new.parent = d.display().to_string();
                    }
                });
                ui.end_row();
            });
            let refused = new.refused();
            // The line's place is kept: the buttons stay where they are.
            match refused {
                Some("") => ui.label(""),
                Some(why) => ui.colored_label(ui.visuals().warn_fg_color, why),
                None => ui.add(egui::Label::new(egui::RichText::new(new.dir().display().to_string()).weak()).truncate()),
            };
            ui.add_space(look::GAP);
            ui.horizontal(|ui| {
                create = widgets::primary_button(ui, refused.is_none(), tr!("Create"), false).clicked() || (enter && refused.is_none());
                close = ui.button(tr!("Cancel")).clicked();
            });
        });
        if create {
            let (dir, parent) = (new.dir(), PathBuf::from(new.parent.trim()));
            self.rolls_in = Some(parent);
            self.new_roll = None;
            self.open_folder(ctx, &dir);
        } else if close || modal.should_close() {
            self.new_roll = None;
        }
    }

    /// Open the roll in `dir`: on its light table, or on the Scan screen
    /// when it has no scan yet.
    pub(super) fn open_folder(&mut self, ctx: &egui::Context, dir: &Path) {
        self.resume_renumbering(dir);
        self.path_input = dir.display().to_string();
        self.screen = if plenka_roll::files::roll_scans(dir).is_empty() { Screen::Scan } else { Screen::Roll };
        self.open(ctx, dir);
    }

    /// The two buttons that give a roll: a new one, a folder of scans. The
    /// first in the accent when `main`. Whether one was clicked.
    pub(super) fn roll_buttons(&mut self, ui: &mut egui::Ui, main: bool) -> bool {
        let new = if main { widgets::primary_button(ui, true, tr!("New roll…"), false) } else { ui.button(tr!("New roll…")) };
        if new.on_hover_text(tr!("Name a folder, to scan into")).clicked() {
            self.ask_new_roll();
            return true;
        }
        let hover = keymap::hint(tr!("A roll already scanned, or scans to convert"), keymap::Act::OpenRoll);
        if ui.button(tr!("Open a folder of scans…")).on_hover_text(hover).clicked() {
            self.browse(ui.ctx());
            return true;
        }
        false
    }

    /// A folder held over the window: what dropping it does. Dropped (or one
    /// of its scans), it is opened.
    pub(super) fn dropped(&mut self, ctx: &egui::Context) {
        let (over, path) = ctx.input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.first().map(|f| f.path().to_path_buf())));
        // A question or a window in front is answered first.
        if self.front {
            return;
        }
        if let Some(path) = path {
            let dir = if path.is_dir() { Some(path.clone()) } else { path.parent().filter(|d| plenka_roll::files::roll_scans(d).iter().any(|s| s.1 == path)).map(Path::to_path_buf) };
            match dir {
                Some(d) => self.open_folder(ctx, &d),
                None => self.fail(format!("{}: not a folder", path.display())),
            }
        } else if over {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop")));
            let all = ctx.content_rect();
            painter.rect_filled(all, 0.0, look::over::PATCH);
            painter.text(all.center(), egui::Align2::CENTER_CENTER, tr!("Drop a roll's folder to open it"), egui::TextStyle::Heading.resolve(&ctx.global_style()), look::over::TEXT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_roll_s_name() {
        let d = plenka_roll::testutil::tmp_dir("gui-new-name");
        std::fs::create_dir_all(d.join("full/x")).unwrap();
        std::fs::create_dir(d.join("empty")).unwrap();
        std::fs::write(d.join("file"), "x").unwrap();
        let why = |name: &str, parent: &Path| NewRoll { name: name.into(), parent: parent.display().to_string(), fresh: false }.refused();
        assert_eq!((why(" ", &d), why("2026-001 ", &d), why("empty", &d)), (Some(""), None, None));
        for name in ["a/b", r"a\b", "..", ".", "a:b", "a\nb"] {
            assert!(why(name, &d).is_some_and(|w| w.starts_with("A folder's name")), "{name}");
        }
        assert!(why("full", &d).is_some_and(|w| w.starts_with("There is one")) && why("file", &d).is_some());
        assert!(why("a", &d.join("none")).is_some_and(|w| w.contains("does not exist")));
        assert!(why("a", Path::new("")).is_some());
    }
}
