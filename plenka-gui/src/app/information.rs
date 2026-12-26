// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Information tab: what is known about the roll and its frames
//! (`roll.toml`).

use crate::i18n::{t, tr};
use super::{known, App};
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
    /// The suggestions under the field that has the keyboard.
    offer: Option<Offer>,
}

/// The list under a field: what earlier rolls had there ([`known::Known`]).
struct Offer {
    frame: Option<u32>,
    key: &'static str,
    /// The one the arrows are on.
    at: Option<usize>,
    /// One was taken: no list until something is typed.
    done: bool,
    /// Where it was drawn: a click there takes the keyboard from the field.
    rect: egui::Rect,
}

impl Info {
    pub(super) fn new(file: RollFile) -> Info {
        Info { saved: file.to_string(), file, typing: None, offer: None }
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
                let shown = text.clone();
                let edit = if matches!(field.key, "description" | "note") {
                    egui::TextEdit::multiline(&mut text).desired_rows(2)
                } else {
                    egui::TextEdit::singleline(&mut text)
                };
                let hint = if differ { tr!("different values") } else if field.list { tr!("comma-separated") } else { "" };
                let is_it = |o: &&mut Offer| o.frame == frame && o.key == field.key;
                let offers = match (&self.info.offer, &self.dir) {
                    (Some(o), Some(dir)) if o.frame == frame && o.key == field.key && !o.done => {
                        let at: Vec<Option<u32>> = std::iter::once(frame).chain(others.iter().map(|&m| Some(m))).collect();
                        self.known.offers(&super::canonical(dir), &self.info.file, &at, field.key, field.list, &shown)
                    }
                    _ => Vec::new(),
                };
                // Before the field takes these keys.
                let mut chosen = None;
                if let Some(o) = self.info.offer.as_mut().filter(is_it).filter(|_| !offers.is_empty()) {
                    let pressed = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
                    if pressed(egui::Key::ArrowDown) {
                        o.at = Some(o.at.map_or(0, |k| (k + 1).min(offers.len() - 1)));
                    }
                    if pressed(egui::Key::ArrowUp) {
                        o.at = o.at.and_then(|k| k.checked_sub(1));
                    }
                    if let Some(k) = o.at.filter(|&k| k < offers.len())
                        && pressed(egui::Key::Enter)
                    {
                        chosen = Some(offers[k].clone());
                    }
                }
                let r = ui.add(edit.desired_width(190.0).hint_text(if inherited.is_empty() || differ { hint } else { &inherited })).labelled_by(label.id);
                if frame.is_none() && i == 0 && std::mem::take(&mut self.focus_info) {
                    r.request_focus();
                }
                if r.gained_focus() && known::kind(field.key).is_some() {
                    self.info.offer = Some(Offer { frame, key: field.key, at: None, done: false, rect: egui::Rect::NOTHING });
                }
                if let Some(o) = self.info.offer.as_mut().filter(is_it) {
                    if r.changed() {
                        (o.at, o.done) = (None, false);
                    }
                    o.rect = egui::Rect::NOTHING;
                    if !offers.is_empty() && !o.done {
                        // The keyboard stays in the field: the list is not in Tab's way.
                        let list = egui::Popup::from_response(&r).open(true).close_behavior(egui::PopupCloseBehavior::IgnoreClicks).gap(2.0).width(r.rect.width()).layout(egui::Layout::top_down_justified(egui::Align::Min)).show(|ui| {
                            for (k, v) in offers.iter().enumerate() {
                                let b = egui::Button::selectable(o.at == Some(k), v).truncate().sense(egui::Sense::CLICK);
                                if ui.add(b).clicked() {
                                    chosen = Some(v.clone());
                                }
                            }
                        });
                        o.rect = list.map_or(o.rect, |l| l.response.rect);
                    }
                    let over = ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| o.rect.contains(p));
                    if !r.has_focus() && !over && chosen.is_none() {
                        self.info.offer = None;
                    } else if chosen.is_some() {
                        (o.at, o.done) = (None, true);
                    }
                }
                if let Some(v) = &chosen {
                    text = known::taken(&text, v, field.list);
                    // Ready to go on after it.
                    r.request_focus();
                    let mut state = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
                    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(text.chars().count()))));
                    state.store(ui.ctx(), r.id);
                }
                if r.changed() || chosen.is_some() {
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
