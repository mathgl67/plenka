// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The borders' window: the user's borders (borders.toml in their
//! configuration folder), added, duplicated, removed and edited; saved on
//! each change that does.

use super::border::{self, shown_name, Dress};
use super::export::Mark;
use super::library::{self, free_name, Card, Frame, Gone, Typed};
use super::App;
use crate::i18n::tr;
use crate::look;
use eframe::egui;
use plenka_filmscan::border::Border;
use plenka_roll::borders::{Borders, Named, NONE};

/// The width of a border's settings in the window, points.
const FIELDS: f32 = 330.0;

/// The borders' window.
pub(super) type Bordering = library::Window<Named>;

impl library::Thing for Named {
    fn name(&self) -> &str {
        &self.name
    }
    fn rename(&mut self, name: &str) {
        self.name = name.into();
    }
}

/// Whether `name` is a border's, as written or as shown.
fn taken(list: &[Named], name: &str) -> bool {
    list.iter().any(|b| b.name == name || shown_name(&b.name) == name)
}

/// `b` in a card: around the lower corner of a picture, large enough to
/// tell a line from another.
fn paint_card(p: &egui::Painter, room: egui::Rect, b: &Border) {
    p.rect_filled(room, look::CORNER, super::views::Backdrop::Gray.color());
    let p = p.with_clip_rect(room.shrink2(egui::vec2(look::GAP, 0.0)).intersect(p.clip_rect()));
    let dress = Dress::new(b, egui::vec2(3000.0, 2000.0), false);
    let scale = (room.width() - 2.0 * look::GAP) / dress.size.x;
    let out = egui::Rect::from_min_size(egui::pos2(room.left() + look::GAP, room.bottom() - look::TIGHT - dress.size.y * scale), dress.size * scale);
    dress.paint(&p, out, scale);
    p.rect_filled(egui::Rect::from_min_size(out.min + dress.picture.min.to_vec2() * scale, dress.picture.size() * scale), 0.0, egui::Color32::from_gray(90));
}

impl App {
    /// The borders' window, when open.
    pub(super) fn borders_window(&mut self, ctx: &egui::Context) {
        if !self.bordering.open {
            self.bordering.gone = None;
            return;
        }
        let mut edited = self.library.borders.clone();
        let mut renamed = library::Names::new();
        let mut typing = self.bordering.typing.take();
        let mut left = false;
        let (mut back, mut for_roll) = (false, None);
        let saved = self.bordering.saved(tr!("Not saved: the borders' file did not read (see the report)"));
        let about = tr!("A border around the positives of the rolls and frames that name it (Export); never on DNG.");
        let frame = Frame { id: "borders", title: tr!("Borders"), about: format!("{about}\n{saved}"), size: egui::vec2(1120.0, 640.0) };
        let closed = frame.show(ctx, |ui| {
            let (mut list, rest) = library::columns(ui, ui.available_rect_before_wrap(), library::LIST);
            if let Some(gone) = &self.bordering.gone {
                back = library::gone(ui, &mut list, shown_name(&gone.thing.name), tr!("Other rolls may still name it"));
            }
            let mut window = std::mem::take(&mut self.bordering);
            let card = |ui: &mut egui::Ui, b: &Named, chosen: bool| {
                let picture = |p: &egui::Painter, room: egui::Rect| paint_card(p, room, &b.border);
                let lines = self.roll_has(Mark::Border, &b.name).then(|| tr!("this roll's").to_string()).into_iter().collect();
                library::card(ui, &Card { name: shown_name(&b.name), lines, chosen, kept: None }, Some(&picture))
            };
            let copy = |all: &[Named], b: Named| Named { name: free_name(shown_name(&b.name), |n| taken(all, n)), ..b };
            let new = |all: &[Named]| Some(Named { name: free_name(tr!("border"), |n| taken(all, n)), border: Border { width: 5.0, ..Border::default() } });
            if let Some((at, thing)) = window.list(ui, ("borders-list", list), &mut edited.list, card, copy, new) {
                renamed.push((thing.name.clone(), None));
                window.gone = Some(Gone { at, thing, places: Vec::new(), recipes: Vec::new() });
            }
            self.bordering = window;
            let (photo, fields) = library::columns(ui, rest, (rest.width() - FIELDS - 2.0 * look::GAP).max(160.0));
            let shown = edited.list.get(self.bordering.shown).map(|b| b.border.clone());
            ui.scope_builder(egui::UiBuilder::new().max_rect(photo), |ui| match &shown {
                Some(b) => {
                    // With the frame's signature, which may go in it.
                    let s = self.frame_signed().and_then(|i| self.args_of(i)).and_then(|a| a.signature.as_deref()).and_then(|s| self.library.signatures.chosen(s).ok().flatten());
                    self.dressed_preview(ui, b, s.as_ref(), None);
                }
                None => {
                    ui.weak(tr!("Add a border, to choose it in the Export tab"));
                }
            });
            library::column(ui, "border", fields, |ui| {
                self.bordering.notices(ui, saved);
                if let Some(b) = edited.list.get_mut(self.bordering.shown) {
                    for_roll = self.for_roll(ui, Mark::Border, &b.name);
                    egui::Grid::new("border-fields").num_columns(2).min_col_width(92.0).show(ui, |ui| {
                        let label = ui.label(tr!("Name"));
                        let mut name = typing.as_ref().filter(|t| t.0 == b.name).map_or_else(|| shown_name(&b.name).to_string(), |t| t.1.clone());
                        let field = ui.add(egui::TextEdit::singleline(&mut name).desired_width(180.0)).labelled_by(label.id);
                        if field.changed() {
                            typing = Some((b.name.clone(), name));
                        }
                        left = field.lost_focus();
                        ui.end_row();
                        border::rows(ui, &mut b.border);
                    });
                }
            });
        });
        let mut refused = None;
        match self.bordering.drawn(closed, &edited.list, (typing, left), shown_name, |n| taken(&edited.list, n)) {
            Typed::Taken(to) => refused = Some(tr!("a border is already named {}", to)),
            Typed::Renamed(from, to) => match (Named { name: to.clone(), border: Border::default() }).check() {
                // "5" or "none" would be read as something else.
                Err(_) => refused = Some(tr!("“{}” cannot name a border: a number, a “=” and “{}” have their own meaning", to, NONE)),
                Ok(()) => {
                    edited.list.iter_mut().filter(|b| b.name == from).for_each(|b| b.name = to.clone());
                    renamed.push((from, Some(to)));
                }
            },
            _ => {}
        }
        if edited != self.library.borders {
            self.borders_changed(edited);
        }
        for (from, to) in renamed {
            let places = self.name_changed("border", &from, to.as_deref());
            if to.is_none() {
                self.bordering.gone_from(&from, places);
            }
        }
        if let Some(on) = for_roll
            && let Some(name) = self.library.borders.list.get(self.bordering.shown).map(|b| b.name.clone())
        {
            self.give_mark(Mark::Border, &[None], on.then_some(name.as_str()));
        }
        if back {
            let mut all = self.library.borders.clone();
            if let Some((name, places, _)) = self.bordering.put_back(&mut all.list, taken) {
                self.borders_changed(all);
                self.named_again("border", &places, &name);
            }
        }
        if refused.is_some() {
            self.bordering.error = refused;
        }
    }

    /// The borders edited: kept, and saved when they do.
    pub(super) fn borders_changed(&mut self, edited: Borders) {
        self.library.borders = edited;
        let all = &self.library.borders;
        let untold = self.bordering.changed(library::problem(&all.list, Named::check, |n| tr!("two borders are named {}", n)), |path| all.save(path));
        untold.into_iter().for_each(|e| self.fail(e));
    }
}
