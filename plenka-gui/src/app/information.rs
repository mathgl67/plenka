// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Information tab: what is known about the roll and its frames
//! (`roll.toml`).

use crate::i18n::{t, tr};
use super::App;
use eframe::egui;
use plenka_roll::roll::{Lang, RollFile};

/// What is known about the roll (`roll.toml`), as edited.
pub(super) struct Info {
    pub(super) file: RollFile,
    /// The file as last saved.
    pub(super) saved: String,
    /// The text of the field being typed in, by (frame, key): what is
    /// stored is trimmed, the field shows what was typed.
    pub(super) typing: Option<(Option<u32>, &'static str, String)>,
}

impl Info {
    pub(super) fn new(file: RollFile) -> Info {
        Info { saved: file.to_string(), file, typing: None }
    }
}

impl App {
    /// What is known about the roll and the selected frame: `roll.toml`.
    pub(super) fn information_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new(tr!("Printed on the contact sheet, and written in each positive (XMP, EXIF).")).weak());
        ui.horizontal(|ui| {
            let combo_label = ui.label(tr!("Contact sheet labels"));
            let mut lang = self.info.file.lang();
            egui::ComboBox::from_id_salt("lang").selected_text(if lang == Lang::Fr { "Français" } else { "English" }).show_ui(ui, |ui| {
                ui.selectable_value(&mut lang, Lang::En, "English");
                ui.selectable_value(&mut lang, Lang::Fr, "Français");
            }).response.labelled_by(combo_label.id);
            if lang != self.info.file.lang() {
                self.info.file.set_lang(lang);
            }
        });
        ui.heading(tr!("Roll"));
        self.info_fields(ui, None, &[]);
        ui.separator();
        match self.selected.and_then(|i| self.frames.get(i)) {
            Some(f) => {
                let n = f.number;
                let all = self.selection();
                let others: Vec<u32> = all.iter().map(|&i| self.frames[i].number).filter(|&m| m != n).collect();
                if others.is_empty() {
                    ui.heading(tr!("Frame {}", n));
                } else {
                    ui.heading(tr!("Frames {}", self.numbers_of(&all)));
                    ui.weak(tr!("What you type is written for each of them."));
                }
                self.info_fields(ui, Some(n), &others);
            }
            None => {
                ui.label(tr!("Select a frame for what is known about it."));
            }
        }
        if let Err(e) = self.info.file.roll() {
            super::notice::error(ui, format!("{e:#}"));
        }
    }
    /// The information fields of the roll, or of frame `n` (the roll's
    /// value shown faintly where the frame sets none); what is typed is
    /// also for the frames `others`, a field that differs among them shown
    /// empty.
    fn info_fields(&mut self, ui: &mut egui::Ui, frame: Option<u32>, others: &[u32]) {
        egui::Grid::new(("info", frame)).num_columns(2).min_col_width(84.0).show(ui, |ui| {
            for (i, field) in RollFile::fields(frame).enumerate() {
                let label = ui.label(t(field.title()));
                let own = self.info.file.text(frame, field.key);
                let differ = others.iter().any(|&m| self.info.file.text(Some(m), field.key) != own);
                let mut text = match &self.info.typing {
                    Some((f, k, t)) if *f == frame && *k == field.key => t.clone(),
                    _ if differ => String::new(),
                    _ => own,
                };
                let inherited = match (frame, field.key) {
                    (None, _) => String::new(),
                    (Some(_), "lens") => Some(self.info.file.text(None, "lenses")).filter(|l| !l.contains(',')).unwrap_or_default(),
                    (Some(_), k) => self.info.file.text(None, k),
                };
                let edit = if matches!(field.key, "description" | "note") {
                    egui::TextEdit::multiline(&mut text).desired_rows(2)
                } else {
                    egui::TextEdit::singleline(&mut text)
                };
                let hint = if differ { tr!("different values") } else if field.list { tr!("comma-separated") } else { "" };
                let r = ui.add(edit.desired_width(190.0).hint_text(if inherited.is_empty() || differ { hint } else { &inherited })).labelled_by(label.id);
                if frame.is_none() && i == 0 && std::mem::take(&mut self.focus_info) {
                    r.request_focus();
                }
                if r.changed() {
                    for f in std::iter::once(frame).chain(others.iter().map(|&m| Some(m))) {
                        self.info.file.set(f, field.key, &text);
                    }
                    self.info.typing = Some((frame, field.key, text));
                } else if r.lost_focus() && self.info.typing.as_ref().is_some_and(|(f, k, _)| *f == frame && *k == field.key) {
                    self.info.typing = None;
                }
                ui.end_row();
            }
        });
    }
}
