// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The frames selected on the sheet and the filmstrip: the active one
//! (`App::selected`: shown large, its values in the panel) and those
//! selected with it (`App::also`). What acts on a frame (turned, reset,
//! deleted, its own settings changed, exported) acts on all of them; the
//! crop and its angle stay the active frame's.

use crate::icons::{self, Icon};
use super::views::{show_menu, THUMBS};
use super::{App, Target};
use crate::i18n::tr;
use crate::keymap::{hint, hints, keys_of, Act};
use crate::work::Which;
use eframe::egui;
use plenka_roll::settings_file::{PERSPECTIVE_LINES, REFERENCE, REJECT};
use std::collections::BTreeSet;

/// A frame's own settings that a change never gives to the others selected:
/// where its picture is, its masks, its retouching.
pub(super) const ALONE: &[&str] = &["picture", "angle", "perspective", "stretch", PERSPECTIVE_LINES, "zone", "retouch"];

/// The height of a row of the bar, and of the frame view's: a segmented
/// choice's.
pub(super) fn bar_height(ui: &egui::Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y + 5.0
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
    /// Kept as they were set, the roll having moved since.
    Apart,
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

/// Which frames the sheet and the filmstrip show, the keys go through.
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

    /// Exactly these frames selected; none only on the sheet (the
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

    pub(super) fn invert_selection(&mut self) {
        let these = self.frames_shown().into_iter().filter(|&i| !self.is_selected(i)).collect();
        self.select_these(these);
    }

    /// Whether there is something to choose in [`Showing`].
    pub(super) fn any_rejected(&self) -> bool {
        self.showing != Showing::All || (0..self.frames.len()).any(|i| self.rejected(i))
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

    /// The frames `marked` so on the sheet; none: told, the selection
    /// left.
    pub(super) fn select_marked(&mut self, marked: Marked) {
        let median = self.focus_median();
        let these: BTreeSet<usize> = self
            .frames_shown()
            .into_iter()
            .filter(|&i| match marked {
                Marked::Own => !self.set_apart(i).is_empty(),
                Marked::Apart => self.work.apart.contains_key(&i),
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
        let keys: BTreeSet<&str> = differ.chain(key).filter(|k| !ALONE.contains(k) && *k != REFERENCE).collect();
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

    /// The sheet's part of the bar: how many frames are selected, what selects
    /// them, what is done to them (greyed while none is, so that nothing moves
    /// between the two clicks of a double-click), and how the sheet is shown.
    pub(super) fn selection_bar(&mut self, ui: &mut egui::Ui) {
        let all = &self.selection()[..];
        let some = !all.is_empty();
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
        ui.menu_button(tr!("Select"), |ui| {
            let more = all.len() < self.frames_shown().len();
            if ui.add_enabled(more, crate::widgets::menu_entry(tr!("Select all"), keys_of(Act::SelectAll))).on_hover_text(tr!("Every frame; Ctrl+click adds a frame, Shift+click all those up to it")).clicked() {
                self.select_all();
            }
            if ui.button(tr!("Invert the selection")).clicked() {
                self.invert_selection();
            }
            ui.separator();
            for (marked, text) in [(Marked::Own, tr!("Frames with their own settings")), (Marked::Apart, tr!("Frames off the roll")), (Marked::Dusty, tr!("Dusty frames")), (Marked::Soft, tr!("Soft frames")), (Marked::Rejected, tr!("Rejected frames"))] {
                if ui.button(text).clicked() {
                    self.select_marked(marked);
                }
            }
        });
        show_menu(ui, |ui| {
            // Nothing to choose while none is rejected.
            let rejected = self.any_rejected();
            ui.add_enabled_ui(rejected, |ui| {
                for (which, text, hover) in [
                    (Showing::All, tr!("All the frames"), tr!("Every frame, the rejected ones dimmed")),
                    (Showing::Kept, tr!("Those kept"), tr!("The rejected frames hidden: one rejected gives way to the next")),
                    (Showing::Rejected, tr!("Those rejected"), tr!("The rejected frames alone, to take some back")),
                ] {
                    ui.radio_value(&mut self.showing, which, text).on_hover_text(hover);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                let label = ui.label(tr!("Size"));
                let size = ui.add(egui::Slider::new(&mut self.thumb, THUMBS.0..=THUMBS.1).show_value(false));
                size.on_hover_text(hints(tr!("The frames' size on the sheet, or Ctrl+wheel"), &[Act::Larger, Act::Smaller])).labelled_by(label.id);
            });
            self.backdrop_row(ui);
        });
        ui.separator();
        self.action_icons(ui, all, true);
    }

    /// What is done to the frames `all`, as icons: the sheet's, and a frame
    /// large's; `part`: to reject and delete them too, no tool in hand.
    pub(super) fn action_icons(&mut self, ui: &mut egui::Ui, all: &[usize], part: bool) {
        for a in self.actions(all, part) {
            if ui.add_enabled(a.on, |ui: &mut egui::Ui| icons::button(ui, a.icon, a.name, &a.about)).clicked() {
                self.act_on(all, a.act);
            }
        }
    }

    /// The same by name, in a menu, where the bar has no room for the icons.
    pub(super) fn action_menu(&mut self, ui: &mut egui::Ui, all: &[usize], part: bool) {
        ui.menu_button(tr!("Actions"), |ui| {
            for a in self.actions(all, part) {
                if ui.add_enabled(a.on, crate::widgets::menu_entry(a.name, keys_of(a.act))).on_hover_text(a.about).clicked() {
                    self.act_on(all, a.act);
                }
            }
        });
    }

    fn actions(&self, all: &[usize], part: bool) -> [Action; 6] {
        let some = !all.is_empty();
        let own = all.iter().any(|&i| self.settings.frames.contains_key(&self.frames[i].number));
        let back = some && self.not_rejected(all.iter().copied()).is_empty();
        let (reject, about) = if back { (tr!("No longer rejected"), tr!("The selected frames exported again")) } else { (tr!("Reject"), tr!("The selected frames left out of the export; their scans stay")) };
        let busy = self.files_busy();
        let delete = if busy { tr!("Not while frames are measured, exported, scanned or protected").to_string() } else { hint(tr!("The selected frames' scans to the trash, after asking"), Act::DeleteFrames) };
        let a = |on, icon, name, about, act| Action { on, icon, name, about, act };
        [
            a(some, Icon::TurnLeft, tr!("Turn left"), hint(tr!("Turn left"), Act::TurnLeft), Act::TurnLeft),
            a(some, Icon::TurnRight, tr!("Turn right"), hint(tr!("Turn right"), Act::TurnRight), Act::TurnRight),
            a(some, Icon::Mirror, tr!("Mirror"), hint(tr!("Mirror"), Act::Mirror), Act::Mirror),
            a(own, Icon::Reset, tr!("Reset settings"), hint(tr!("The selected frames back to the roll's settings, their pictures, masks and retouching kept"), Act::ResetFrames), Act::ResetFrames),
            a(some && part, Icon::Reject, reject, hint(about, Act::Reject), Act::Reject),
            a(some && part && !busy, Icon::Trash, tr!("Delete…"), delete, Act::DeleteFrames),
        ]
    }

    fn act_on(&mut self, all: &[usize], act: Act) {
        match act {
            Act::TurnLeft => self.turn_frames(all, -1),
            Act::TurnRight => self.turn_frames(all, 1),
            Act::Mirror => self.mirror_frames(all),
            Act::ResetFrames => self.reset_frames(all),
            Act::Reject => self.reject_frames(all),
            _ => self.delete = all.to_vec(),
        }
    }
}

/// One of [`App::actions`]: what its icon says, and its key's [`Act`].
struct Action {
    on: bool,
    icon: Icon,
    name: &'static str,
    about: String,
    act: Act,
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
