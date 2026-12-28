// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The frames selected on the light table and the filmstrip: the active one
//! (`App::selected`: shown large, its values in the panel) and those
//! selected with it (`App::also`). What acts on a frame (turned, reset,
//! deleted, its own settings changed, exported) acts on all of them; the
//! crop and its angle stay the active frame's.

use crate::look;
use crate::widgets::{segmented, Segment};
use crate::icons::{self, Icon};
use super::views::THUMBS;
use super::{App, Target};
use crate::i18n::tr;
use crate::keymap::{hint, Act};
use crate::work::Which;
use eframe::egui;
use plenka_roll::settings_file::{PERSPECTIVE_LINES, REJECT};
use std::collections::BTreeSet;

/// A frame's own settings that a change never gives to the others selected:
/// where its picture is, its masks, its retouching.
pub(super) const ALONE: &[&str] = &["picture", "angle", "perspective", "stretch", PERSPECTIVE_LINES, "zone", "retouch"];

/// The light table's bar has the frames' size from this width on, points: a
/// second row otherwise.
const SIZE_FROM: f32 = 800.0;

/// The height of a row of the bar, and of the frame view's: a segmented
/// choice's.
pub(super) fn bar_height(ui: &egui::Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y + 4.0
}

/// What a click on a frame does to the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Click {
    /// A plain click: this frame alone.
    Only,
    /// Ctrl: added, or taken out.
    Toggle,
    /// Shift: every frame from the active one to it.
    Extend,
    /// The right button: the selection kept if the frame is in it.
    Menu,
}

impl Click {
    /// The click `resp` had, by the keys held.
    pub(super) fn of(ui: &egui::Ui, resp: &egui::Response) -> Option<Click> {
        if resp.secondary_clicked() {
            return Some(Click::Menu);
        }
        let m = ui.input(|i| i.modifiers);
        resp.clicked().then_some(if m.shift {
            Click::Extend
        } else if m.command {
            Click::Toggle
        } else {
            Click::Only
        })
    }
}

/// The frames the Select menu finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Marked {
    Own,
    Dusty,
    Soft,
    Rejected,
}

/// The active frame of the selection `of`: `now` if it is in it, else the
/// nearest one.
fn active_of(of: &BTreeSet<usize>, now: Option<usize>) -> Option<usize> {
    let now = now.unwrap_or(0);
    of.iter().copied().min_by_key(|i| i.abs_diff(now))
}

/// Frame numbers (in order) in words: "1-3, 5".
pub(super) fn numbers(of: &[u32]) -> String {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for &n in of {
        match runs.last_mut() {
            Some(r) if r.1 + 1 == n => r.1 = n,
            _ => runs.push((n, n)),
        }
    }
    let text = |&(a, b): &(u32, u32)| match b - a {
        0 => a.to_string(),
        1 => format!("{a}, {b}"),
        _ => format!("{a}-{b}"),
    };
    runs.iter().map(text).collect::<Vec<_>>().join(", ")
}

/// Which frames the light table and the filmstrip show, the keys go through.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Showing {
    #[default]
    All,
    /// Those not rejected.
    Kept,
    Rejected,
}

impl App {
    /// The frames shown (`Showing`), in order.
    pub(super) fn frames_shown(&self) -> Vec<usize> {
        (0..self.frames.len()).filter(|&i| self.shows(i)).collect()
    }

    fn shows(&self, i: usize) -> bool {
        match self.showing {
            Showing::All => true,
            Showing::Kept => !self.rejected(i),
            Showing::Rejected => self.rejected(i),
        }
    }

    /// No frame selected that is not shown: a frame rejected while only those
    /// kept are leaves its place to the next. None left to show: all are.
    pub(super) fn follow_showing(&mut self) {
        if self.showing == Showing::All {
            return;
        }
        let shown = self.frames_shown();
        let Some(&last) = shown.last() else {
            self.showing = Showing::All;
            return;
        };
        if let Some(i) = self.selected.filter(|i| !shown.contains(i)) {
            self.select(shown.iter().copied().find(|&j| j > i).unwrap_or(last));
            self.reveal = true;
        }
        self.also.retain(|i| shown.contains(i));
        self.reach = self.reach.filter(|i| shown.contains(i));
    }

    /// The frames selected, in order, the active one among them.
    pub(super) fn selection(&self) -> Vec<usize> {
        let all: BTreeSet<usize> = self.also.iter().copied().chain(self.selected).filter(|&i| i < self.frames.len()).collect();
        all.into_iter().collect()
    }

    pub(super) fn is_selected(&self, i: usize) -> bool {
        self.selected == Some(i) || self.also.contains(&i)
    }

    /// The numbers of frames `of`, in words.
    pub(super) fn numbers_of(&self, of: &[usize]) -> String {
        numbers(&of.iter().map(|&i| self.frames[i].number).collect::<Vec<_>>())
    }

    /// Frame `i` active, the others selected left as they are.
    fn show_active(&mut self, i: usize) {
        if self.selected != Some(i) {
            self.selected = Some(i);
            self.view.before = None;
            self.view.zones.forget();
            self.view.retouch.forget();
            self.view.print.forget(true);
            self.view.crop.drop_gesture();
            self.view.look = super::views::Look { scan: self.view.look.scan, ..Default::default() };
        }
    }

    /// Frame `i` alone selected.
    pub(super) fn select(&mut self, i: usize) {
        self.also.clear();
        self.reach = None;
        self.show_active(i);
    }

    /// The active frame alone if others are selected with it, else none.
    pub(super) fn select_fewer(&mut self) {
        match self.selected {
            Some(i) if !self.also.is_empty() => self.select(i),
            _ => self.select_these(BTreeSet::new()),
        }
    }

    /// No frame selected.
    pub(super) fn select_none(&mut self) {
        self.select_these(BTreeSet::new());
    }

    /// Exactly these frames selected; none only on the light table (the
    /// frame view shows one).
    fn select_these(&mut self, these: BTreeSet<usize>) {
        self.reach = None;
        match active_of(&these, self.selected) {
            Some(i) => {
                self.show_active(i);
                self.also = these;
                self.also.remove(&i);
            }
            None if !self.view.open => {
                self.selected = None;
                self.also.clear();
            }
            None => {}
        }
    }

    /// Frame `i`, one of those selected, the active one; they stay selected.
    pub(super) fn make_active(&mut self, i: usize) {
        let these = self.selection().into_iter().collect();
        self.show_active(i);
        self.select_these(these);
    }

    /// Frame `i` clicked.
    pub(super) fn click(&mut self, i: usize, click: Click) {
        match click {
            Click::Only => self.select(i),
            Click::Menu if self.is_selected(i) => {}
            Click::Menu => self.select(i),
            Click::Extend => self.extend_to(i),
            Click::Toggle => {
                let mut these: BTreeSet<usize> = self.selection().into_iter().collect();
                if !these.remove(&i) {
                    these.insert(i);
                }
                self.select_these(these);
            }
        }
    }

    /// Every frame from the active one to `i` selected.
    pub(super) fn extend_to(&mut self, i: usize) {
        let from = self.selected.unwrap_or(i);
        self.select_these((from.min(i)..=from.max(i)).filter(|&j| self.shows(j)).collect());
        self.reach = Some(i);
    }

    pub(super) fn select_all(&mut self) {
        self.select_these(self.frames_shown().into_iter().collect());
    }

    fn invert_selection(&mut self) {
        let these = self.frames_shown().into_iter().filter(|&i| !self.is_selected(i)).collect();
        self.select_these(these);
    }

    /// Whether frame `i` is rejected: dimmed, and never exported.
    pub(super) fn rejected(&self, i: usize) -> bool {
        self.settings.frames.get(&self.frames[i].number).and_then(|t| t.get(REJECT)).and_then(toml::Value::as_bool).unwrap_or(false)
    }

    /// Those of `of` an export writes.
    pub(super) fn not_rejected(&self, of: impl IntoIterator<Item = usize>) -> Vec<usize> {
        of.into_iter().filter(|&i| !self.rejected(i)).collect()
    }

    /// Frames `of` rejected, or all taken back if they all were. No picture
    /// changes: nothing is rendered again.
    pub(super) fn reject_frames(&mut self, of: &[usize]) {
        if of.is_empty() {
            return;
        }
        let back = self.not_rejected(of.iter().copied()).is_empty();
        for &i in of {
            self.set(Some(self.frames[i].number), REJECT, (!back).then_some(toml::Value::Boolean(true)));
        }
        self.resolve();
        self.say(match (of, back) {
            (&[i], false) => tr!("frame {} rejected: left out of the export", self.frames[i].number),
            (&[i], true) => tr!("frame {} no longer rejected", self.frames[i].number),
            (_, false) => tr!("{} frames rejected: left out of the export", of.len()),
            (_, true) => tr!("{} frames no longer rejected", of.len()),
        });
        self.follow_showing();
    }

    /// The frames `marked` so on the light table; none: told, the selection
    /// left.
    pub(super) fn select_marked(&mut self, marked: Marked) {
        let median = self.focus_median();
        let these: BTreeSet<usize> = self
            .frames_shown()
            .into_iter()
            .filter(|&i| match marked {
                Marked::Own => !self.set_apart(i).is_empty(),
                Marked::Dusty => self.dusty(i).is_some(),
                Marked::Rejected => self.rejected(i),
                Marked::Soft => self.focus_of(i, median).is_some_and(|f| f.1 < super::SOFT),
            })
            .collect();
        if these.is_empty() {
            self.say(tr!("no such frame").into());
        } else {
            self.select_these(these);
        }
    }

    /// The frames a change of frame `i`'s own settings is for: those
    /// selected with it, while the panel edits the frame's.
    pub(super) fn edited(&self, i: usize) -> Vec<usize> {
        if self.panel.target == Target::Frame && self.is_selected(i) { self.selection() } else { vec![i] }
    }

    /// Give the frames selected with frame `i` what changed in its own
    /// settings since `before`, and `key`, the one just set (it may have had
    /// that value already, the others not): the frames changed.
    pub(super) fn spread(&mut self, i: usize, before: &toml::Table, key: Option<&str>) -> Which {
        let all = self.edited(i);
        let now = self.settings.frames.get(&self.frames[i].number).cloned().unwrap_or_default();
        let differ = before.keys().chain(now.keys()).filter(|k| before.get(*k) != now.get(*k)).map(String::as_str);
        let keys: BTreeSet<&str> = differ.chain(key).filter(|k| !ALONE.contains(k)).collect();
        if keys.is_empty() {
            return Which::from(Some(i));
        }
        for &j in all.iter().filter(|&&j| j != i) {
            let n = self.frames[j].number;
            for &k in &keys {
                self.set(Some(n), k, now.get(k).cloned());
                self.panel.texts.remove(&super::settings_panel::text_key(Some(n), k));
            }
        }
        Which::Frames(all.into_iter().collect())
    }

    /// Over the light table: how many frames are selected, what selects
    /// them, and, once some are, what is done to them.
    pub(super) fn selection_bar(&mut self, ui: &mut egui::Ui) {
        let all = self.selection();
        // The size at the right end, the rest wrapped in what it leaves.
        let row = egui::vec2(ui.available_width(), bar_height(ui));
        ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Min), |ui| {
            self.size_slider(ui);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true), |ui| self.selection_actions(ui, &all));
        });
        ui.add_space(look::TIGHT);
    }

    /// The frames' size, where there is room for it: the keys and the wheel
    /// do it too.
    fn size_slider(&mut self, ui: &mut egui::Ui) {
        if ui.available_width() < SIZE_FROM {
            return;
        }
        // As the buttons, in the middle of the first row.
        let row = egui::vec2(0.0, bar_height(ui));
        ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let size = ui.add(egui::Slider::new(&mut self.thumb, THUMBS.0..=THUMBS.1).show_value(false)).on_hover_text(tr!("The frames' size on the light table (+ -, Ctrl+wheel)"));
            let label = ui.label(tr!("Size"));
            size.labelled_by(label.id);
        });
    }

    /// What selects frames, and what is done to `all`, those selected: greyed
    /// while none is, so that nothing moves, nor the frames under the bar,
    /// between the two clicks of a double-click.
    fn selection_actions(&mut self, ui: &mut egui::Ui, all: &[usize]) {
        let some = !all.is_empty();
        let icon = |ui: &mut egui::Ui, on: bool, icon: Icon, name: &str, hover: &str| ui.add_enabled(on, |ui: &mut egui::Ui| icons::button(ui, icon, name, hover));
        self.place_switch(ui);
        ui.separator();
        // As high without the choice of the frames shown as with it.
        ui.set_min_height(bar_height(ui));
        let n = self.frames.len();
        let count = match (some, n) {
            (true, n) => tr!("{} of {} selected", all.len(), n),
            (false, 1) => tr!("1 frame").to_string(),
            (false, n) => tr!("{} frames", n),
        };
        // As wide as it gets: digits are of one width.
        let font = egui::TextStyle::Body.resolve(ui.style());
        let widest = ui.painter().layout_no_wrap(tr!("{} of {} selected", n, n), font, ui.visuals().text_color()).size().x.ceil();
        ui.allocate_ui_with_layout(egui::vec2(widest, bar_height(ui)), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(widest);
            ui.label(count);
        });
        if ui.add_enabled(all.len() < self.frames_shown().len(), egui::Button::new(tr!("Select all"))).on_hover_text(hint(tr!("Every frame; Ctrl+click adds a frame, Shift+click all those up to it"), Act::SelectAll)).clicked() {
            self.select_all();
        }
        ui.menu_button(tr!("Select by…"), |ui| {
            if ui.button(tr!("Invert the selection")).clicked() {
                self.invert_selection();
            }
            ui.separator();
            for (marked, text) in [(Marked::Own, tr!("Frames with their own settings")), (Marked::Dusty, tr!("Dusty frames")), (Marked::Soft, tr!("Soft frames")), (Marked::Rejected, tr!("Rejected frames"))] {
                if ui.button(text).clicked() {
                    self.select_marked(marked);
                }
            }
        });
        // Nothing to choose while none is rejected.
        if self.showing != Showing::All || (0..self.frames.len()).any(|i| self.rejected(i)) {
            let which = [Segment::new(Showing::All, tr!("All")).hover(tr!("Every frame, the rejected ones dimmed")), Segment::new(Showing::Kept, tr!("Kept")).hover(tr!("The rejected frames hidden: one rejected gives way to the next")), Segment::new(Showing::Rejected, tr!("Rejected")).hover(tr!("The rejected frames alone, to take some back"))];
            segmented(ui, &mut self.showing, &which, false);
        }
        let busy = self.files_busy();
        ui.separator();
        if icon(ui, some, Icon::TurnLeft, tr!("Turn left"), &hint(tr!("Turn left"), Act::TurnLeft)).clicked() {
            self.turn_frames(all, -1);
        }
        if icon(ui, some, Icon::TurnRight, tr!("Turn right"), &hint(tr!("Turn right"), Act::TurnRight)).clicked() {
            self.turn_frames(all, 1);
        }
        if icon(ui, some, Icon::Mirror, tr!("Mirror"), &hint(tr!("Mirror"), Act::Mirror)).clicked() {
            self.mirror_frames(all);
        }
        let own = all.iter().any(|&i| self.settings.frames.contains_key(&self.frames[i].number));
        if icon(ui, own, Icon::Reset, tr!("Reset settings"), &hint(tr!("The selected frames back to the roll's settings, their pictures, masks and retouching kept"), Act::ResetFrames)).clicked() {
            self.reset_frames(all);
        }
        ui.separator();
        // The frames are seen in theirs, then.
        if self.tab == super::Tab::Export {
            let i = self.selected.or(all.first().copied()).unwrap_or(0);
            if let Some((mark, v)) = self.mark_menus(ui, i, some) {
                self.give_frames(mark, all, v.as_deref());
            }
        }
        let back = some && self.not_rejected(all.iter().copied()).is_empty();
        let (name, about) = if back { (tr!("No longer rejected"), tr!("The selected frames exported again")) } else { (tr!("Reject"), tr!("The selected frames left out of the export; their scans stay")) };
        if icon(ui, some, Icon::Reject, name, &hint(about, Act::Reject)).clicked() {
            self.reject_frames(all);
        }
        let delete = if busy { tr!("Not while frames are measured, exported, scanned or protected").to_string() } else { hint(tr!("The selected frames' scans to the trash, after asking"), Act::DeleteFrames) };
        if icon(ui, some && !busy, Icon::Trash, tr!("Delete…"), &delete).clicked() {
            self.delete = all.to_vec();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_active_frame_stays_or_the_nearest_takes_its_place() {
        let of = BTreeSet::from([1, 4, 6]);
        assert_eq!(active_of(&of, Some(4)), Some(4));
        assert_eq!(active_of(&of, Some(7)), Some(6));
        assert_eq!(active_of(&of, None), Some(1));
        assert_eq!(active_of(&BTreeSet::new(), Some(2)), None);
    }

    #[test]
    fn numbers_in_words() {
        assert_eq!(numbers(&[1, 2, 3, 5, 7, 8]), "1-3, 5, 7, 8");
        assert_eq!(numbers(&[4]), "4");
        assert_eq!(numbers(&[]), "");
    }
}
