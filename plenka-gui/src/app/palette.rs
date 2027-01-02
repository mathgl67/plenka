// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The palette (Ctrl+Shift+P): an action found by its name and done by Enter,
//! its key beside it. What is done goes through `keymap::run`, as if its key
//! were pressed: nothing here knows how. What cannot be done where one is
//! comes last, with the reason (`App::can`).

use super::App;
use crate::i18n::{folded, tr};
use crate::keymap::{self, place, Act, Entry, ENTRIES};
use crate::look;
use eframe::egui;
use egui::{Event, Key, Modifiers};

const SIZE: egui::Vec2 = egui::vec2(620.0, 360.0);
const ROW: f32 = 26.0;
/// Where the category is, from the left.
const CATEGORY: f32 = 350.0;
/// How many of the actions done last are remembered, and how many of them
/// shown first: more would push away those of where one is.
const REMEMBERED: usize = 20;
const RECENT: usize = 5;

/// An action of [`ENTRIES`], and why it cannot be done.
type Row = (usize, Option<&'static str>);

#[derive(Default)]
pub(super) struct Palette {
    pub(super) open: bool,
    pub(super) typed: String,
    /// The row chosen, and whether it is to be brought in view.
    chosen: usize,
    reveal: bool,
    /// The last one first.
    recent: Vec<Act>,
}

impl Palette {
    /// With the actions done last in the runs before, as [`Palette::recent`]
    /// gave them; one of another version, unknown here, is left out.
    pub(super) fn remembering(ids: &[String]) -> Palette {
        let known = |id: &String| offered().find(|(_, e)| e.id == *id && !once(e.act)).map(|(_, e)| e.act);
        Palette { recent: ids.iter().filter_map(known).take(REMEMBERED).collect(), ..Palette::default() }
    }

    /// The actions done last, by their names in `keys.toml`.
    pub(super) fn recent(&self) -> Vec<String> {
        self.recent.iter().filter_map(|a| offered().find(|(_, e)| e.act == *a)).map(|(_, e)| e.id.to_string()).collect()
    }
}

/// Not among the last ones done: what Enter should not do again by habit.
fn once(act: Act) -> bool {
    matches!(act, Act::DeleteFrames | Act::Export | Act::Scan | Act::Eject | Act::Recompute)
}

/// The actions offered: not those of a key held or pressed again and again,
/// nor the palette itself.
fn offered() -> impl Iterator<Item = (usize, &'static Entry)> {
    ENTRIES.iter().enumerate().filter(|(_, e)| !e.in_hand && e.act != Act::Palette)
}

/// How well `e` answers `words` (folded), the less the better; none: not at all.
fn rank(e: &Entry, words: &[&str]) -> Option<usize> {
    let (name, english) = (folded(e.name()), folded(e.english()));
    let (cats, what) = (folded(&e.cats.iter().map(|c| c.name()).collect::<Vec<_>>().join(" ")), folded(e.what()));
    let of = |w: &str| {
        let begins = |text: &str| text.split(|c: char| !c.is_alphanumeric()).any(|x| x.starts_with(w));
        [name.starts_with(w), begins(&name), name.contains(w), begins(&cats), begins(&english), what.contains(w)].iter().position(|yes| *yes)
    };
    words.iter().map(|w| of(w)).sum()
}

impl App {
    /// The actions to show, and why some cannot be done: those found by what
    /// is typed, the last done first among those that answer as well; nothing
    /// typed, the last ones done, then those of here. And how many of the last
    /// ones come first so.
    fn palette_rows(&self) -> (Vec<Row>, usize) {
        let typed = folded(self.palette.typed.trim());
        let words: Vec<&str> = typed.split_whitespace().collect();
        let last = |act: Act| self.palette.recent.iter().position(|a| *a == act);
        let mut recent = 0;
        let mut rows: Vec<((bool, usize, usize), Row)> = if words.is_empty() {
            let first: Vec<Act> = self.palette.recent.iter().copied().filter(|a| self.can(*a).is_ok()).take(RECENT).collect();
            recent = first.len();
            let own = super::keyboard::cats_at(self.place());
            let order = |e: &Entry| match first.iter().position(|a| *a == e.act) {
                Some(k) => k,
                None => RECENT + e.cats.iter().filter_map(|c| own.iter().position(|o| o == c)).min().unwrap_or(own.len()),
            };
            offered().filter(|(_, e)| self.can(e.act).is_ok()).map(|(i, e)| ((false, order(e), 0), (i, None))).collect()
        } else {
            offered()
                .filter_map(|(i, e)| {
                    let why = self.can(e.act).err();
                    Some(((why.is_some(), rank(e, &words)?, last(e.act).unwrap_or(REMEMBERED)), (i, why)))
                })
                .collect()
        };
        // Alike ones in the table's order.
        rows.sort_by_key(|r| r.0);
        (rows.into_iter().map(|r| r.1).collect(), recent)
    }

    pub(super) fn open_palette(&mut self) {
        let recent = std::mem::take(&mut self.palette.recent);
        self.palette = Palette { open: true, recent, ..Palette::default() };
    }

    fn close_palette(&mut self, ctx: &egui::Context) {
        self.palette.open = false;
        // The keys are the roll's again.
        ctx.memory_mut(|m| m.focused().inspect(|&f| m.surrender_focus(f)));
        ctx.request_repaint();
    }

    /// The palette has the keys: Up, Down, Enter, Escape or its own; the rest
    /// is the field's.
    pub(super) fn palette_in_front(&mut self, ctx: &egui::Context) {
        let none = Modifiers::NONE;
        if ctx.input_mut(|i| i.consume_key(none, Key::Escape)) || keymap::pressed(ctx, Act::Palette, place::ANY) {
            return self.close_palette(ctx);
        }
        let (rows, _) = self.palette_rows();
        let last = rows.len().saturating_sub(1);
        let (up, down) = ctx.input_mut(|i| (i.count_and_consume_key(none, Key::ArrowUp), i.count_and_consume_key(none, Key::ArrowDown)));
        if up + down > 0 {
            self.palette.chosen = (self.palette.chosen + down).saturating_sub(up).min(last);
            self.palette.reveal = true;
        }
        if ctx.input_mut(|i| i.consume_key(none, Key::Enter))
            && let Some(&(i, None)) = rows.get(self.palette.chosen)
        {
            return self.palette_done(ctx, ENTRIES[i].act);
        }
        // F1 and the like wait.
        ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Key { key, pressed: true, .. } if matches!(key, Key::Tab) || key.name().len() > 1 && key.name().starts_with('F'))));
    }

    /// `act` done in the next frame, the palette gone.
    fn palette_done(&mut self, ctx: &egui::Context, act: Act) {
        self.close_palette(ctx);
        if !once(act) {
            self.palette.recent.retain(|a| *a != act);
            self.palette.recent.insert(0, act);
            self.palette.recent.truncate(REMEMBERED);
        }
        keymap::run(act);
    }

    pub(super) fn palette_window(&mut self, ctx: &egui::Context) {
        if !self.palette.open {
            return;
        }
        let (rows, recent) = self.palette_rows();
        self.palette.chosen = self.palette.chosen.min(rows.len().saturating_sub(1));
        let id = egui::Id::unique("palette");
        // At the top: the picture is seen under it.
        let area = egui::Modal::default_area(id).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 48.0));
        let mut done = None;
        let modal = egui::Modal::new(id).area(area).show(ctx, |ui| {
            ui.set_width(SIZE.x);
            ui.set_height(SIZE.y);
            let field = ui.add(egui::TextEdit::singleline(&mut self.palette.typed).desired_width(f32::INFINITY).hint_text(tr!("What to do: crop, turn, export…")));
            field.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, tr!("Find an action")));
            if field.changed() {
                (self.palette.chosen, self.palette.reveal) = (0, true);
            }
            if !field.has_focus() {
                field.request_focus();
            }
            ui.add_space(look::GAP);
            let all = ui.available_rect_before_wrap();
            let (list, foot) = all.split_top_bottom_at_y(all.bottom() - 24.0);
            super::library::column(ui, "palette-list", list, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if rows.is_empty() {
                    ui.weak(tr!("No action is so named"));
                }
                let titled = self.palette.typed.trim().is_empty();
                for (k, &(i, why)) in rows.iter().enumerate() {
                    if titled && k == 0 && recent > 0 {
                        title(ui, tr!("Used recently"));
                    }
                    if titled && k == recent {
                        title(ui, &tr!("Here: {}", self.step().name()));
                    }
                    if self.palette_row(ui, k, i, why) && why.is_none() {
                        done = Some(ENTRIES[i].act);
                    }
                }
            });
            ui.painter().hline(foot.x_range(), foot.top(), ui.visuals().widgets.noninteractive.bg_stroke);
            if let Some(&(i, why)) = rows.get(self.palette.chosen) {
                let text = match why {
                    Some(why) => tr!("Not now: {}", why),
                    None => tr!("{}: {}", ENTRIES[i].name(), ENTRIES[i].what()),
                };
                let line = ui.scope_builder(egui::UiBuilder::new().max_rect(foot.with_min_y(foot.top() + look::TIGHT)), |ui| ui.add(egui::Label::new(egui::RichText::new(text).weak()).truncate()));
                line.inner.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, "about"));
            }
        });
        self.palette.reveal = false;
        if let Some(act) = done {
            self.palette_done(ctx, act);
        } else if modal.should_close() {
            self.close_palette(ctx);
        }
    }

    /// A row: the name, its category or why it cannot be done, its key.
    /// Whether it was clicked.
    fn palette_row(&mut self, ui: &mut egui::Ui, k: usize, i: usize, why: Option<&str>) -> bool {
        let e = &ENTRIES[i];
        let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width() - look::GAP, ROW), egui::Sense::click());
        // The pointer chooses when it moves, not when the list does under it.
        if r.hovered() && ui.input(|i| i.pointer.is_moving()) {
            self.palette.chosen = k;
        }
        let chosen = self.palette.chosen == k;
        if chosen && self.palette.reveal {
            // The first one with its title.
            ui.scroll_to_rect(if k == 0 { rect.with_min_y(rect.top() - ROW) } else { rect }, None);
        }
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, why.is_none(), chosen, e.name()));
        let v = ui.visuals();
        let (strong, weak) = match (chosen, why) {
            (true, None) => (v.selection.stroke.color, v.selection.stroke.color),
            (_, None) => (v.text_color(), v.weak_text_color()),
            _ => (v.weak_text_color(), v.weak_text_color()),
        };
        let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        if chosen {
            p.rect_filled(rect, look::CORNER, if why.is_none() { v.selection.bg_fill } else { v.faint_bg_color });
        }
        let (text, small) = (egui::FontId::proportional(look::TEXT), egui::FontId::proportional(look::SMALL));
        let at = |x: f32| egui::pos2(rect.left() + x, rect.center().y);
        p.text(at(look::GAP), egui::Align2::LEFT_CENTER, e.name(), text.clone(), strong);
        p.text(at(CATEGORY), egui::Align2::LEFT_CENTER, e.cats[0].name(), small, weak);
        p.text(rect.right_center() - egui::vec2(look::GAP, 0.0), egui::Align2::RIGHT_CENTER, keymap::keys_of(e.act), text, weak);
        r.clicked()
    }
}

/// Over the actions of a part of the list.
fn title(ui: &mut egui::Ui, text: &str) {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    ui.painter().text(rect.left_center() + egui::vec2(look::GAP, 2.0), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(look::SMALL), ui.visuals().weak_text_color());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best(typed: &str) -> Option<&'static str> {
        let typed = folded(typed);
        let words: Vec<&str> = typed.split_whitespace().collect();
        offered().filter_map(|(_, e)| Some((rank(e, &words)?, e))).min_by_key(|r| r.0).map(|r| r.1.id)
    }

    #[test]
    fn an_action_is_found_by_its_name_first() {
        assert_eq!(best("crop"), Some("crop"));
        assert_eq!(best("turn r"), Some("turn-right"));
        assert_eq!(best("full scr"), Some("full-screen"));
        assert_eq!(best("xyzzy"), None);
        // By what it does, when nothing is so named.
        assert_eq!(best("magenta"), Some("defects"));
    }

    /// Kept from a run to the next, without what this version does not know nor
    /// what is not to be done again by habit.
    #[test]
    fn the_last_ones_are_remembered() {
        let ids = ["crop", "from-later", "delete-frames", "turn-right"].map(String::from);
        let p = Palette::remembering(&ids);
        assert_eq!(p.recent, [Act::Crop, Act::TurnRight]);
        assert_eq!(p.recent(), ["crop", "turn-right"]);
        let many: Vec<String> = offered().map(|(_, e)| e.id.to_string()).collect();
        assert_eq!(Palette::remembering(&many).recent.len(), REMEMBERED);
    }

    /// One row an action: no name twice, nothing to guess.
    #[test]
    fn each_action_is_offered_once() {
        let mut acts: Vec<String> = offered().map(|(_, e)| format!("{:?}", e.act)).collect();
        let n = acts.len();
        acts.sort();
        acts.dedup();
        assert_eq!(acts.len(), n);
    }
}
