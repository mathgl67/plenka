// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The frames renumbered as the negative numbers them: the window that asks
//! how, showing the roll in its new order, and what follows
//! (`plenka_roll::renumber`), a step for undo.

use super::saving::Step;
use super::{information::Info, App};
use crate::i18n::tr;
use crate::widgets::{self, segmented, Segment};
use crate::work::Which;
use crate::look;
use eframe::egui;
use plenka_roll::files::LAST_NUMBER;
use plenka_roll::renumber::{self, Moves, Renumbering};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// A frame's cell: its picture's room, and the width of a number's field.
const CELL: egui::Vec2 = egui::vec2(116.0, 84.0);
const FIELD: f32 = 46.0;

/// How the frames are numbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// The last one first.
    Reversed,
    /// The last one first in each strip of film.
    Strips,
    /// On from a number.
    From,
    /// As typed under each.
    Typed,
}

/// The window's state.
pub(super) struct Asking {
    pub(super) way: Way,
    pub(super) first: u32,
    /// Of the frames selected, not of the roll.
    pub(super) part: bool,
    /// The numbers typed, by frame (its number now).
    typed: BTreeMap<u32, String>,
    /// By strip, for the whole roll and for the selection; why not.
    pub(super) strips: [Result<Moves, String>; 2],
    /// The frames as shown (their numbers now): not sorted again while a
    /// number is typed, a cell would leave from under the pointer.
    order: Vec<u32>,
    /// Some positives of the roll are exported.
    exported: bool,
    /// Show the Export step once renumbered.
    then_export: bool,
}

impl Asking {
    /// The numbers asked for `frames` (those chosen); one that is not a
    /// number is 0, refused as such.
    fn wanted(&self, frames: &[u32]) -> Moves {
        match self.way {
            Way::Reversed => renumber::reversed(frames),
            Way::Strips => self.strips[usize::from(self.part)].clone().unwrap_or_default(),
            Way::From => renumber::numbered_from(frames, self.first),
            Way::Typed => frames.iter().map(|&n| (n, self.typed.get(&n).map_or(n, |t| t.trim().parse().unwrap_or(0)))).collect(),
        }
    }
}

impl App {
    /// Ask how the frames are renumbered: those selected when there are
    /// several, else the roll's.
    pub(super) fn ask_renumber(&mut self) {
        if self.frames.is_empty() || self.files_busy() {
            return;
        }
        let scans: Vec<_> = self.frames.iter().map(|f| (f.number, f.path.clone())).collect();
        let all: Vec<u32> = scans.iter().map(|s| s.0).collect();
        let chosen: Vec<u32> = self.selection().iter().map(|&i| self.frames[i].number).collect();
        let strips = [&all, &chosen].map(|of| renumber::strips_reversed(&scans, of).map_err(|e| e.to_string()));
        let exported = self.export_outputs().is_ok_and(|frames| frames.iter().flatten().any(|o| o.path.exists()));
        self.renumbering = Some(Asking { way: Way::Reversed, first: if chosen.len() > 1 { chosen[0] } else { 1 }, part: chosen.len() > 1, typed: BTreeMap::new(), strips, order: all, exported, then_export: false });
    }

    /// In the roll's menu: whether it was clicked.
    pub(super) fn renumber_item(&mut self, ui: &mut egui::Ui) -> bool {
        let busy = self.files_busy();
        let about = if busy { tr!("Not while frames are measured, exported, scanned or protected") } else { tr!("Number the frames as the negative does: the last one first, from a number, by hand") };
        let clicked = ui.add_enabled(!busy && !self.frames.is_empty(), egui::Button::new(tr!("Renumber…"))).on_hover_text(about).on_disabled_hover_text(about).clicked();
        if clicked {
            self.ask_renumber();
        }
        clicked
    }

    /// The window that asks how, over the rest.
    pub(super) fn renumber_window(&mut self, ctx: &egui::Context) {
        let Some(mut asking) = self.renumbering.take() else { return };
        if self.frames.is_empty() {
            return;
        }
        let all: Vec<u32> = self.frames.iter().map(|f| f.number).collect();
        let selected: Vec<u32> = self.selection().iter().map(|&i| self.frames[i].number).collect();
        let (mut close, mut done) = (false, None);
        let room = ctx.content_rect().size();
        let modal = egui::Modal::new(egui::Id::unique("renumber")).show(ctx, |ui| {
            ui.set_width((room.x - 80.0).min(860.0));
            ui.heading(tr!("Renumber the frames"));
            ui.label(egui::RichText::new(tr!("As the negative numbers them. The scans are renamed; each frame keeps its settings and its information.")).weak());
            ui.add_space(look::GAP);
            ui.horizontal_wrapped(|ui| {
                if !selected.is_empty() {
                    let of = [Segment::new(false, tr!("Whole roll")), Segment::new(true, if selected.len() > 1 { tr!("{} selected", selected.len()) } else { tr!("Frame {}", selected[0]) })];
                    segmented(ui, &mut asking.part, &of, false);
                }
                let strips = &asking.strips[usize::from(asking.part)];
                let by_strip = if strips.is_ok() { tr!("The last one first in each strip of film, the strips in their order") } else { tr!("The scans do not say where they were in the holder: the strips are not known") };
                let ways = [
                    Segment::new(Way::Reversed, tr!("Last one first")).hover(tr!("The whole order the other way round")),
                    Segment::new(Way::Strips, tr!("Strip by strip")).hover(by_strip).enabled(strips.is_ok()),
                    Segment::new(Way::From, tr!("From a number")).hover(tr!("In the same order, from the number of the first frame")),
                    Segment::new(Way::Typed, tr!("By hand")).hover(tr!("Type the number under each frame")),
                ];
                let chosen = if asking.part { &selected } else { &all };
                let before = asking.wanted(chosen);
                if segmented(ui, &mut asking.way, &ways, false) && asking.way == Way::Typed {
                    // From what was shown.
                    asking.typed = before.iter().map(|(n, to)| (*n, to.to_string())).collect();
                }
                if asking.way == Way::From {
                    // One control with its name: they do not part on two rows.
                    ui.add(egui::DragValue::new(&mut asking.first).custom_parser(crate::app::typed_number).prefix(format!("{} ", tr!("First number:"))).range(1..=LAST_NUMBER).speed(0.1)).on_hover_text(tr!("The number of the first frame"));
                }
            });
            ui.add_space(look::GAP);
            let chosen = if asking.part { &selected } else { &all };
            // Strip by strip was chosen for the other frames.
            if asking.way == Way::Strips && asking.strips[usize::from(asking.part)].is_err() {
                asking.way = Way::Reversed;
            }
            let height = (room.y - 330.0).clamp(CELL.y + 40.0, 460.0);
            let wanted = asking.wanted(chosen);
            let typing = self.renumber_cells(ui, height, &mut asking, chosen, &wanted);
            let wanted = asking.wanted(chosen);
            if !typing {
                asking.order.sort_by_key(|n| wanted.get(n).copied().unwrap_or(*n));
            }
            let how = Renumbering::new(&all, &wanted);
            let count = how.as_ref().map_or(0, |h| h.changes().len());
            ui.add_space(look::GAP);
            // The line's place is kept: the buttons stay where they are.
            match &how {
                Ok(_) if count == 0 => ui.weak(tr!("Every frame has this number already")),
                Ok(_) => ui.label(""),
                Err(_) => ui.colored_label(ui.visuals().error_fg_color, trouble(&all, &wanted)),
            };
            if asking.exported {
                ui.weak(tr!("The positives already exported keep their former numbers: export the roll again to replace them."));
                widgets::checkbox(ui, &mut asking.then_export, tr!("Then go to Export"));
            }
            ui.add_space(look::GAP);
            ui.horizontal(|ui| {
                let text = match count {
                    0 => tr!("Renumber the frames").to_string(),
                    1 => tr!("Renumber 1 frame").to_string(),
                    _ => tr!("Renumber {} frames", count),
                };
                if widgets::primary_button(ui, count > 0, &text, false).clicked() {
                    done = how.ok();
                }
                close = ui.button(tr!("Cancel")).clicked();
            });
        });
        if let Some(how) = done {
            if self.renumber(ctx, &how) {
                self.saving.record(Step::Renumbered(how.inverse()));
                self.say(tr!("frames renumbered: {} (Undo takes it back)", how.changes().len()));
                if asking.then_export {
                    self.go(ctx, super::steps::Step::Export);
                }
            }
        } else if !close && !modal.should_close() {
            self.renumbering = Some(asking);
        }
    }

    /// The roll in its new order, the number of each of the `chosen` under
    /// it, to type; whether one is being typed.
    fn renumber_cells(&self, ui: &mut egui::Ui, height: f32, asking: &mut Asking, chosen: &[u32], wanted: &Moves) -> bool {
        let all: Vec<u32> = self.frames.iter().map(|f| f.number).collect();
        let wrong = renumber::conflicts(&all, wanted);
        let mut typing = false;
        egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(look::GAP, look::GAP);
            ui.horizontal_wrapped(|ui| {
                for n in asking.order.clone() {
                    let Some(frame) = self.frames.iter().find(|f| f.number == n) else { continue };
                    let own = chosen.contains(&n);
                    let size = CELL + egui::vec2(0.0, ui.spacing().interact_size.y + look::TIGHT);
                    // A room of its own, whatever is in it: the cells of a
                    // row stay level.
                    let (cell, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    let mut within = ui.new_child(egui::UiBuilder::new().id_salt(("cell", n)).max_rect(cell).layout(egui::Layout::top_down(egui::Align::Center)));
                    {
                        let ui = &mut within;
                        ui.spacing_mut().item_spacing.y = look::TIGHT;
                        let (rect, _) = ui.allocate_exact_size(CELL, egui::Sense::hover());
                        ui.painter().rect_filled(rect, look::CORNER, self.backdrop.cell());
                        if let Some(t) = &frame.texture {
                            let by = ((rect.size() - egui::Vec2::splat(2.0 * look::TIGHT)) / t.resolution_vec2()).min_elem();
                            let image = egui::Image::new(t).tint(if own { egui::Color32::WHITE } else { egui::Color32::WHITE.gamma_multiply(0.4) });
                            image.paint_at(ui, egui::Rect::from_center_size(rect.center(), t.resolution_vec2() * by));
                        }
                        if wrong.contains(&n) {
                            ui.painter().rect_stroke(rect, look::CORNER, egui::Stroke::new(2.0, ui.visuals().error_fg_color), egui::StrokeKind::Inside);
                        }
                        if !own {
                            ui.weak(n.to_string()).on_hover_text(tr!("Not selected: it keeps its number"));
                            continue;
                        }
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = look::TIGHT;
                            let before = ui.add_sized([32.0, ui.spacing().interact_size.y], egui::Label::new(egui::RichText::new(format!("{n} ›")).weak()));
                            let mut text = match asking.way {
                                Way::Typed => asking.typed.get(&n).cloned().unwrap_or_else(|| n.to_string()),
                                _ => wanted.get(&n).copied().unwrap_or(n).to_string(),
                            };
                            let mut edit = egui::TextEdit::singleline(&mut text).id_salt(("number", n)).desired_width(FIELD).char_limit(10);
                            if wrong.contains(&n) {
                                edit = edit.text_color(ui.visuals().error_fg_color);
                            }
                            let r = ui.add(edit).labelled_by(before.id);
                            typing |= r.has_focus();
                            if r.changed() {
                                if asking.way != Way::Typed {
                                    // The others stay as shown.
                                    asking.typed = wanted.iter().map(|(n, to)| (*n, to.to_string())).collect();
                                    asking.way = Way::Typed;
                                }
                                asking.typed.insert(n, text);
                            }
                        });
                    }
                }
            });
        });
        typing
    }

    /// Renumber the frames, the roll's files and what is shown of it; whether
    /// it was done (else said, and all is as it was).
    pub(super) fn renumber(&mut self, ctx: &egui::Context, how: &Renumbering) -> bool {
        let Some(dir) = self.dir.clone() else { return false };
        if self.files_busy() {
            self.say(tr!("not while frames are measured, exported, scanned or protected").into());
            return false;
        }
        // On what the files say.
        if self.save_fails() {
            return false;
        }
        self.snapshot(&dir, false, "before renumbering");
        // Stopped between the two halves of its work, it is tried again.
        let done = renumber::apply(&dir, how).or_else(|e| if matches!(renumber::resume(&dir), Ok(true)) { Ok(()) } else { Err(e) });
        let read = done.and_then(|()| plenka_roll::history::Files::read(&dir)).and_then(|f| {
            let settings = plenka_roll::settings_file::SettingsFile::parse(&f.settings.unwrap_or_default(), plenka_roll::settings_file::FILE_NAME)?;
            Ok((settings, plenka_roll::roll::RollFile::parse(&f.info.unwrap_or_default(), plenka_roll::roll::FILE_NAME)?))
        });
        let (settings, info) = match read {
            Ok(texts) => texts,
            Err(e) => {
                self.fail(format!("{e:#}"));
                if renumber::pending(&dir) {
                    // Half done: what is shown is no longer what the files
                    // say, and would be saved over it.
                    self.open_now(ctx, &dir);
                }
                return false;
            }
        };
        self.settings = settings;
        self.saving.saved = self.settings.to_toml();
        self.info = Info::new(info);
        self.panel.texts.clear();
        self.follow_numbers(&dir, how);
        self.look_at_protection();
        self.log.push(format!("renumbered: {}", how.changes().iter().map(|(a, b)| format!("{a} -> {b}")).collect::<Vec<_>>().join(", ")));
        true
    }

    /// The frames under their new numbers, in order, with their measurements;
    /// those selected still are.
    fn follow_numbers(&mut self, dir: &Path, how: &Renumbering) {
        let paths: BTreeMap<u32, _> = plenka_roll::files::roll_scans(dir).into_iter().collect();
        let mut moved: Vec<(usize, super::Frame)> = std::mem::take(&mut self.frames).into_iter().enumerate().collect();
        for (_, f) in &mut moved {
            f.number = how.of(f.number);
            if let Some(p) = paths.get(&f.number) {
                f.path = p.clone();
            }
        }
        moved.sort_by_key(|(_, f)| f.number);
        let mut place = vec![0; moved.len()];
        for (now, (was, _)) in moved.iter().enumerate() {
            place[*was] = now;
        }
        self.frames = moved.into_iter().map(|(_, f)| f).collect();
        let follow = |of: &BTreeSet<usize>| of.iter().filter_map(|&i| place.get(i).copied()).collect::<BTreeSet<usize>>();
        self.selected = self.selected.and_then(|i| place.get(i).copied());
        self.also = follow(&self.also);
        self.work.remeasure = match self.work.remeasure.take() {
            Some(Which::Frames(f)) => Some(Which::Frames(follow(&f))),
            other => other,
        };
        let open = self.view.open;
        self.places_changed();
        self.view.open = open && self.selected.is_some();
        self.reveal = true;
        self.changed(None);
    }

    /// End a renumbering of the roll in `dir` that was cut short, before its
    /// scans are listed.
    pub(super) fn resume_renumbering(&mut self, dir: &Path) {
        match renumber::resume(dir) {
            Ok(true) => self.log.push(format!("{}: a renumbering of the frames cut short was ended", dir.display())),
            Ok(false) => {}
            Err(e) => self.fail(format!("{e:#}")),
        }
    }
}

/// Why `wanted` will not do, in words.
fn trouble(all: &[u32], wanted: &Moves) -> String {
    let wrong = renumber::conflicts(all, wanted);
    let to = |n: &u32| wanted.get(n).copied().unwrap_or(*n);
    match wrong.iter().find(|n| !(1..=LAST_NUMBER).contains(&to(n))) {
        Some(n) => tr!("Frame {} needs a number, 1 or more", n),
        None => tr!("Two frames would have the number {}", wrong.first().map_or(0, to)),
    }
}
