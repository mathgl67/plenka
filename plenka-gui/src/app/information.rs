// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Information step: what is known about the roll and its frames
//! (`roll.toml`).

use crate::look;
use crate::i18n::{t, tr};
use super::{known, App};
use eframe::egui;
use crate::widgets;
use plenka_roll::roll::RollFile;

/// The groups of the roll's fields. A frame's few are in one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    /// What names the roll, over the groups.
    Title,
    Shooting,
    Film,
    Development,
    Notes,
}

impl Part {
    const GROUPS: [Part; 4] = [Part::Shooting, Part::Film, Part::Development, Part::Notes];

    fn name(self) -> &'static str {
        match self {
            Part::Title => "",
            Part::Shooting => "Shooting",
            Part::Film => "Film",
            Part::Development => "Development",
            Part::Notes => "Notes",
        }
    }

    /// Where the field `key` goes.
    fn of(key: &str) -> Part {
        match key {
            "location" | "shot" | "author" | "camera" | "lenses" | "lens" | "filters" | "aperture" | "speed" => Part::Shooting,
            "film" | "format" | "ei" => Part::Film,
            "developer" | "dilution" | "time" | "temperature" | "agitation" | "developed" | "lab" => Part::Development,
            "note" => Part::Notes,
            _ => Part::Title,
        }
    }
}

/// The groups' names, for the translation.
#[cfg(test)]
pub(super) fn texts() -> Vec<&'static str> {
    Part::GROUPS.map(Part::name).to_vec()
}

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
    /// What is known about the frames selected, else about the roll:
    /// `roll.toml`. One at a time, the header says which.
    pub(super) fn information_panel(&mut self, ui: &mut egui::Ui) {
        match self.selected.and_then(|i| self.frames.get(i)).map(|f| f.number) {
            Some(n) => self.frames_information(ui, n),
            None => self.roll_information(ui),
        }
        if let Err(e) = self.info.file.roll() {
            super::notice::error(ui, format!("{e:#}"));
        }
    }

    fn frames_information(&mut self, ui: &mut egui::Ui, n: u32) {
        let others: Vec<u32> = self.selection().iter().map(|&i| self.frames[i].number).filter(|&m| m != n).collect();
        ui.weak(if others.is_empty() { tr!("A field left empty takes the roll's.") } else { tr!("What you type is written for each of them.") });
        ui.add_space(look::TIGHT);
        self.info_fields(ui, Some(n), &others, None);
    }

    fn roll_information(&mut self, ui: &mut egui::Ui) {
        ui.add(egui::Label::new(egui::RichText::new(tr!("Printed on the contact sheet, and written in each positive (XMP, EXIF). Select frames for theirs.")).weak()).wrap());
        self.as_the_last_roll(ui);
        ui.add_space(look::TIGHT);
        self.info_fields(ui, None, &[], Some(Part::Title));
        for part in Part::GROUPS {
            // Those filled in later, or never: folded until asked.
            let open = matches!(part, Part::Shooting | Part::Film);
            let id = egui::Id::unique(("information", part.name()));
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open);
            let width = ui.available_width();
            widgets::section_header(ui, t(part.name()), width, &mut state, None);
            if !state.is_open() {
                // Folded, it still says what it has.
                let has: Vec<String> = RollFile::fields(None).filter(|f| Part::of(f.key) == part).map(|f| self.info.file.text(None, f.key)).filter(|v| !v.is_empty()).collect();
                if !has.is_empty() {
                    ui.add(egui::Label::new(egui::RichText::new(has.join(", ").replace('\n', " ")).weak()).truncate());
                }
            }
            state.show_body_unindented(ui, |ui| self.info_fields(ui, None, &[], Some(part)));
        }
    }

    /// What is known about frame `i` of its own, in a line under it.
    pub(super) fn paint_caption(&self, ui: &egui::Ui, i: usize, rect: egui::Rect) {
        let n = self.frames[i].number;
        let known: Vec<String> = RollFile::fields(Some(n)).map(|f| self.info.file.text(Some(n), f.key)).filter(|v| !v.is_empty()).collect();
        let (text, color) = if known.is_empty() { (tr!("nothing noted").to_string(), ui.visuals().weak_text_color()) } else { (known.join(", ").replace('\n', " "), ui.visuals().text_color()) };
        let mut job = egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(look::TEXT), color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 2.0 * look::TIGHT);
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(egui::pos2(rect.left() + look::TIGHT, rect.center().y - galley.size().y / 2.0), galley, color);
    }

    /// A button for the camera and the film of the roll opened before this one,
    /// where this one says none.
    fn as_the_last_roll(&mut self, ui: &mut egui::Ui) {
        let Some(dir) = &self.dir else { return };
        let mut fill = self.known.last(&super::canonical(dir));
        fill.retain(|(key, _)| self.info.file.text(None, key).is_empty());
        if fill.is_empty() {
            return;
        }
        let what: Vec<&str> = fill.iter().map(|(_, v)| v.as_str()).collect();
        if ui.button(tr!("As the last roll")).on_hover_text(tr!("The camera and the film left empty: {}", what.join(", "))).clicked() {
            for (key, v) in &fill {
                self.info.file.set(None, key, v);
            }
            self.info.typing = None;
        }
    }

    /// The information fields of the roll, or of frame `n` (the roll's
    /// value shown faintly where the frame sets none); what is typed is
    /// also for the frames `others`, a field that differs among them shown
    /// empty. Only those of `part`, if given.
    fn info_fields(&mut self, ui: &mut egui::Ui, frame: Option<u32>, others: &[u32], part: Option<Part>) {
        // One column of names for every part. No `Grid`: it keeps the widths it
        // had, and would widen for good a panel made narrower.
        let font = egui::TextStyle::Body.resolve(ui.style());
        let long = |name: &str| ui.painter().layout_no_wrap(name.to_string(), font.clone(), egui::Color32::WHITE).size().x;
        let names = RollFile::fields(None).chain(RollFile::fields(Some(1))).map(|f| long(t(f.title()))).fold(84.0, f32::max).ceil();
        // Within the panel, however narrow.
        let width = (ui.available_width() - names - look::WIDE - 2.0 * look::GAP).max(100.0);
        for field in RollFile::fields(frame).filter(|f| part.is_none_or(|p| Part::of(f.key) == p)) {
            ui.horizontal(|ui| {
                let row = egui::vec2(names, ui.spacing().interact_size.y);
                let label = ui.allocate_ui_with_layout(row, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_width(names);
                    ui.label(t(field.title()))
                }).inner;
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
                let r = ui.add(edit.desired_width(width).hint_text(if inherited.is_empty() || differ { hint } else { &inherited })).labelled_by(label.id);
                if std::mem::take(&mut self.focus_info) {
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
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A field added to `roll.toml` gets its group here.
    #[test]
    fn every_field_has_its_group() {
        let title: Vec<&str> = RollFile::fields(None).map(|f| f.key).filter(|k| Part::of(k) == Part::Title).collect();
        assert_eq!(title, ["number", "description"]);
        assert!(RollFile::fields(Some(1)).all(|f| Part::of(f.key) != Part::Title));
    }
}
