// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The keyboard on the roll's screen: through the frames, the active
//! setting moved, a frame turned, a frame's settings copied to another; and
//! the help that lists the keys and what the mouse does. On any screen, the
//! scan's keys: the next batch previewed, its frames scanned; and, even
//! while typing, Ctrl+I (the Information tab) and Ctrl+L (the light table).
//!
//! A new key goes in [`App::shortcuts`] and in [`HELP`].

use crate::i18n::{t, tr};
use super::settings_panel::{label_of, stepped, FINE};
use crate::work::Which;
use super::quit::Quit;
use super::{value_text, App, Screen, Tab, Target};

/// The key to the Information tab and back.
const INFO_KEY: egui::KeyboardShortcut = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::I);
/// The key to export the roll.
const EXPORT_KEY: egui::KeyboardShortcut = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::E);
/// The Performance window, from any screen (before Ctrl+P, which it
/// would also match).
const PERF_KEY: egui::KeyboardShortcut = egui::KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::P);
/// The key to the light table, from any screen.
const LIGHT_TABLE_KEY: egui::KeyboardShortcut = egui::KeyboardShortcut::new(Modifiers::COMMAND, Key::L);
use eframe::egui;
use egui::{Key, Modifiers};
use plenka_roll::settings::Rotate;
use std::time::{Duration, Instant};

/// The settings a letter makes active.
const LETTERS: &[(Key, &str, &str)] = &[(Key::E, "E", "exposure"), (Key::T, "T", "contrast"), (Key::S, "S", "saturation"), (Key::L, "L", "local")];

/// The letter that makes setting `key` active, if one does.
pub(super) fn letter(key: &str) -> Option<&'static str> {
    LETTERS.iter().find(|l| l.2 == key).map(|l| l.1)
}

/// The keys and the mouse, as the help shows them.
const HELP: &[(&str, &[(&str, &str)])] = &[
    (
        "Frames",
        &[
            ("Left, Right", "previous, next frame"),
            ("Up, Down", "the frame above, below on the light table"),
            ("Home End", "first, last frame"),
            ("Enter", "the frame large; Escape: back to the light table"),
            ("Ctrl+L", "the light table, from any screen, even while typing"),
            ("R, Shift+R", "turn the selected frames right, left"),
            ("M", "mirror the selected frames, or back"),
            ("Ctrl+Shift+R", "the selected frames back to the roll's settings"),
            ("Delete", "delete the selected frames: their scans to the trash, after asking"),
            ("Ctrl+C, Ctrl+V", "copy the frame's own settings, paste them on the selected frames"),
            ("right click", "the same on a frame of the light table"),
            ("+ -, Ctrl+wheel", "larger or smaller frames on the light table"),
        ],
    ),
    (
        "Settings",
        &[
            ("V", "the whole roll's settings, or the selected frame's"),
            ("E T S L", "make Exposure, Contrast, Saturation, Local tone the active setting (or click a setting's name)"),
            ("[ ]", "the previous, the next setting active"),
            ("Page Up, Page Down", "move the active setting a step; with Shift, a fine step"),
            ("Backspace", "the active setting back to its default (a frame's: to the roll's)"),
            ("Shift+B, Shift+W", "pick the black point, the white point in the frame view"),
            ("wheel on the active setting", "move it a step a notch; with Shift, a fine step; Ctrl+wheel: any setting"),
            ("wheel elsewhere", "scroll the settings"),
            ("double-click a name", "the roll's setting back to its default"),
            ("Ctrl+Z, Ctrl+Shift+Z", "undo, redo"),
            ("H", "show or hide the histogram"),
            ("J", "the pictures' background: middle gray, black, white"),
            ("Ctrl+E", "export the roll's positives (the Export tab has its names, recipes and contact sheet)"),
            ("Ctrl+I", "the Information tab, typing in its first field; again: back to the settings"),
        ],
    ),
    (
        "Selection",
        &[
            ("Ctrl+A", "select all the frames; Escape: only one"),
            ("Ctrl+click, Shift+click", "add or remove a frame; all those up to it"),
            ("Shift+arrows", "extend the selection (also Home, End)"),
        ],
    ),
    (
        "Scanning",
        &[
            ("Ctrl+P", "preview the holder, for the next batch, from any screen"),
            ("Ctrl+Enter", "scan the frames of the preview; the roll comes back with the first one"),
            ("Ctrl+Shift+P", "the Performance window: how long the work takes"),
            ("Escape", "on the light table: stop the work under way, else only one frame selected"),
        ],
    ),
    (
        "Frame view and scan",
        &[
            ("wheel, + -", "zoom in, out"),
            ("F, 1", "the whole image, 100 %"),
            ("drag, Space+drag", "move the image (right or middle button on the scan's frames)"),
            ("double-click", "100 %, or the whole image"),
            ("N", "the negative and the picture's place"),
            ("C", "compare before and after"),
            ("B", "show or hide the filmstrip under the frame"),
            ("P", "hide or show the side panel"),
            ("Tab, Shift+Tab", "the next, the previous control (Space: click it); Escape: the keyboard back to these keys"),
            ("F11", "the window full screen, or back"),
            ("K", "crop on the positive: the picture's outline to drag, held to a ratio; Escape: done"),
            ("drag outside the outline", "turn the picture (cropping); with Shift, by half degrees"),
            ("Ctrl+drag", "draw a line that should be level or upright: the picture is turned to make it so"),
            ("O, Shift+O", "the crop's guide: thirds, golden ratio, spiral, diagonals, grid, none; turn the spiral"),
            ("D", "the masks: a circle, a gradient or brush strokes on the picture, lighter or darker; Escape: done"),
            ("[ ], Shift+wheel", "with the masks' brush: a smaller, a larger one; Ctrl: erase"),
            ("O, Delete", "in the masks: see the chosen one in red, delete it (Ctrl+C, Ctrl+V: copy, paste on the selected frames)"),
            ("Q", "retouch: click dust, paint along a hair or a scratch, it is covered with a clean place; Escape: done"),
            ("[ ], /, O, Delete", "in the retouching: the width, another source, the outlines, delete the chosen stroke"),
            ("G", "the ring-around: the frame among variants of its color or tone, click the one that looks right"),
            ("Delete, arrows", "remove, move the selected frame of the holder (Shift: 1 mm)"),
        ],
    ),
];

/// The help's texts, to translate.
#[cfg(test)]
pub(super) fn texts() -> Vec<&'static str> {
    HELP.iter().flat_map(|(title, rows)| std::iter::once(*title).chain(rows.iter().flat_map(|(k, w)| [*k, *w]))).collect()
}

/// The widget that has the keyboard gives it up (a field typed in).
fn surrender_focus(ctx: &egui::Context) {
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
}

/// Frame `i` moved `rows` rows (down if positive) in a grid of `columns`
/// frames a row, `last` the last frame: where there is no frame in that
/// column, the last one of a lower row; no row there, `i` stays.
fn row_moved(i: usize, rows: isize, columns: usize, last: usize) -> usize {
    let columns = columns.max(1) as isize;
    let to = i as isize + rows * columns;
    if to < 0 {
        // Above the first row: as far up as whole rows go.
        i % columns as usize
    } else if to as usize > last {
        // A row below, shorter: its last frame; else stay.
        let below = (last / columns as usize) as isize;
        if (i as isize / columns) < below { last } else { i }
    } else {
        to as usize
    }
}

/// A column of the help, points.
const HELP_COLUMN: f32 = 470.0;

/// The space between the help's columns, and around them in the window.
const HELP_GAP: f32 = 24.0;

/// How long what a key did stays shown.
const TOAST: Duration = Duration::from_millis(1200);

impl App {
    /// What is in front of the roll takes the keys: a list open, a question
    /// asked, a window of its own (recipes, signatures, the report). Escape
    /// closes the window; the others leave nothing to the roll behind but
    /// what is typed in a field, which egui gives it.
    pub(super) fn keys_in_front(&mut self, ctx: &egui::Context) {
        // The Escape that takes the keyboard from a widget (egui did it
        // already) does nothing else.
        let focused = ctx.egui_wants_keyboard_input();
        if std::mem::replace(&mut self.had_focus, focused) && !focused && !self.popup_open {
            ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        }
        let question = !self.delete.is_empty() || self.replace.is_some() || matches!(self.quit, Quit::Asked | Quit::Stopping);
        let window = self.recipes_window.open || self.signing.open || self.report;
        self.front = self.popup_open || question || window;
        if focused {
            return;
        }
        if !self.popup_open && !question && (window || self.perf.open) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            // The last one opened from another first: the signatures, from
            // the recipes.
            for open in [&mut self.signing.open, &mut self.recipes_window.open, &mut self.report, &mut self.perf.open] {
                if std::mem::take(open) {
                    break;
                }
            }
        }
        if self.front {
            // Escape is the list's or the question's; Tab goes through the
            // controls. Over a window alone, the keys with Ctrl still work.
            let hard = self.popup_open || question;
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { key, modifiers, pressed: true, .. } if !matches!(key, Key::Escape | Key::Tab) && (hard || !(modifiers.command || *key == Key::F1)))));
        }
    }

    /// The keys of the roll's screen, unless text is being typed or a menu
    /// is open.
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_shortcut(&PERF_KEY)) {
            self.perf.open = !self.perf.open;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&INFO_KEY)) {
            self.toggle_information(ctx);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&LIGHT_TABLE_KEY)) {
            self.show_light_table(ctx);
        }
        if self.screen == Screen::Roll && ctx.input_mut(|i| i.consume_shortcut(&EXPORT_KEY)) {
            self.ask_export(ctx);
        }
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F1) || i.consume_key(Modifiers::NONE, Key::Questionmark)) {
            self.help = !self.help;
        }
        if self.help && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.help = false;
        }
        if self.front {
            return;
        }
        self.scan_keys(ctx);
        if self.screen != Screen::Roll || self.dir.is_none() || self.frames.is_empty() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::H)) {
            self.hide_histogram = !self.hide_histogram;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::J)) {
            self.backdrop = self.backdrop.next();
            self.say(self.backdrop.name().to_string());
        }
        // Escape on the light table stops the work under way (in the frame
        // view it goes back to the light table, which stops its render).
        if !self.view.open && self.working() && ctx.memory(|m| m.top_modal_layer().is_none()) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.stop_work();
        }
        if !self.view.open && !self.also.is_empty() && ctx.memory(|m| m.top_modal_layer().is_none()) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.also.clear();
            self.reach = None;
        }
        self.panel_keys(ctx);
        self.selection_keys(ctx);
        // Before the frames' keys: Delete is the mask's there. The settings
        // are not shown while the masks are.
        let masking = self.masking();
        let retouching = self.retouching();
        if masking {
            self.zone_keys(ctx);
        } else if retouching {
            self.retouch_keys(ctx);
        }
        self.frame_keys(ctx);
        if !masking && !retouching {
            self.setting_keys(ctx);
        }
        self.clipboard(ctx);
    }

    /// Ctrl+L: the roll's screen, its light table, the keyboard left to it
    /// (a field typed in loses it).
    fn show_light_table(&mut self, ctx: &egui::Context) {
        (self.screen, self.focus_info) = (Screen::Roll, false);
        if self.view.open {
            self.close_view();
        }
        self.reveal = true;
        surrender_focus(ctx);
    }

    /// Ctrl+I: the Information tab with its first field typed in, or back
    /// to the settings from it (the field left).
    fn toggle_information(&mut self, ctx: &egui::Context) {
        if self.screen == Screen::Roll && self.tab == Tab::Information {
            self.tab = Tab::Settings;
            self.focus_info = false;
            surrender_focus(ctx);
        } else {
            (self.screen, self.tab, self.focus_info) = (Screen::Roll, Tab::Information, true);
        }
    }

    /// The next batch: Ctrl+P previews the holder for the roll open and
    /// shows the Scan screen to check the frames found; Ctrl+Enter scans
    /// them.
    fn scan_keys(&mut self, ctx: &egui::Context) {
        let (preview, scan) = ctx.input_mut(|i| (i.consume_shortcut(&crate::scan::PREVIEW_KEY), i.consume_shortcut(&crate::scan::SCAN_KEY)));
        if preview {
            if self.scan.busy() {
                self.say(tr!("a scan is under way").into());
                return;
            }
            self.screen = Screen::Scan;
            self.scan.preview(&self.work.tx, ctx);
        } else if scan {
            if self.scan.ready() {
                self.scan.scan(&self.work.tx, ctx);
            } else if !self.scan.busy() {
                self.screen = Screen::Scan;
            }
        }
    }

    /// The selection: Ctrl+A every frame; Shift with the arrows (Up and Down
    /// on the light table), Home, End, from the active frame to there.
    /// Before the keys alone, which would also match with Shift.
    fn selection_keys(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
            self.select_all();
        }
        let last = self.frames.len() - 1;
        let columns = if self.view.open { 0 } else { self.columns };
        let at = self.reach.or(self.selected).unwrap_or(0).min(last);
        let to = ctx.input_mut(|i| {
            let mut key = |k| i.count_and_consume_key(Modifiers::SHIFT, k);
            let (left, right) = (key(Key::ArrowLeft), key(Key::ArrowRight));
            let (home, end) = (key(Key::Home), key(Key::End));
            let (up, down) = if columns > 0 { (key(Key::ArrowUp), key(Key::ArrowDown)) } else { (0, 0) };
            if home > 0 {
                Some(0)
            } else if end > 0 {
                Some(last)
            } else if left + right > 0 {
                Some((at + right).saturating_sub(left).min(last))
            } else if up + down > 0 {
                Some(row_moved(at, down as isize - up as isize, columns, last))
            } else {
                None
            }
        });
        if let Some(to) = to {
            self.extend_to(to);
            self.reveal = true;
        }
    }

    /// Through the frames: arrows (Up and Down a row of the light table),
    /// Home, End; Enter shows the frame large; R turns it.
    fn frame_keys(&mut self, ctx: &egui::Context) {
        let last = self.frames.len() - 1;
        let (left, right, up, down, home, end, enter) = ctx.input_mut(|i| {
            (
                i.count_and_consume_key(Modifiers::NONE, Key::ArrowLeft),
                i.count_and_consume_key(Modifiers::NONE, Key::ArrowRight),
                i.count_and_consume_key(Modifiers::NONE, Key::ArrowUp),
                i.count_and_consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::Home),
                i.consume_key(Modifiers::NONE, Key::End),
                i.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        let at = self.selected.filter(|&i| i <= last);
        let to = if home {
            Some(0)
        } else if end {
            Some(last)
        } else if left + right > 0 {
            Some(match at {
                Some(i) => (i + right).saturating_sub(left).min(last),
                None => 0,
            })
        } else if (up + down > 0) && !self.view.open {
            Some(match at {
                Some(i) => row_moved(i, down as isize - up as isize, self.columns, last),
                None => 0,
            })
        } else {
            None
        };
        if let Some(j) = to {
            self.select(j);
            self.reveal = true;
        }
        if enter && self.selected.is_some() && !self.view.open {
            self.open_view();
        }
        let all = self.selection();
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete)) && !all.is_empty() {
            if self.files_busy() {
                self.say(tr!("not while frames are measured, exported or scanned").into());
            } else {
                self.delete = all.clone();
            }
        }
        let reset = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::R));
        let (left_turn, right_turn) = ctx.input_mut(|i| (i.consume_key(Modifiers::SHIFT, Key::R), i.consume_key(Modifiers::NONE, Key::R)));
        let mirror = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::M));
        if reset {
            self.reset_frames(&all);
        } else if left_turn {
            self.turn_frames(&all, -1);
        } else if right_turn {
            self.turn_frames(&all, 1);
        }
        if mirror {
            self.mirror_frames(&all);
        }
    }

    /// The panels: B the filmstrip under the frame view, P the side panel,
    /// F11 the window full screen. (Tab goes through the controls.)
    fn panel_keys(&mut self, ctx: &egui::Context) {
        let (strip, side, full) = ctx.input_mut(|i| (!i.modifiers.shift && i.consume_key(Modifiers::NONE, Key::B), !i.modifiers.shift && i.consume_key(Modifiers::NONE, Key::P), i.consume_key(Modifiers::NONE, Key::F11)));
        if strip && self.view.open {
            self.hide_filmstrip = !self.hide_filmstrip;
        }
        if side {
            self.hide_panel = !self.hide_panel;
        }
        if full {
            let now = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!now));
        }
    }

    /// Frames `of` mirrored, or back, as the active one turns out: their own.
    pub(super) fn mirror_frames(&mut self, of: &[usize]) {
        let (Ok(res), Some(&first)) = (&self.resolved, of.first()) else { return };
        let active = self.selected.filter(|i| of.contains(i)).unwrap_or(first);
        let now = res.frames.get(&self.frames[active].number).unwrap_or(&res.roll).mirror;
        for &i in of {
            self.set(Some(self.frames[i].number), "mirror", Some(toml::Value::Boolean(!now)));
        }
        self.setting_changed_in("mirror", Which::Frames(of.iter().copied().collect()));
        self.say(match (of, now) {
            (&[i], true) => tr!("frame {} not mirrored", self.frames[i].number),
            (&[i], false) => tr!("frame {} mirrored", self.frames[i].number),
            (_, true) => tr!("{} frames not mirrored", of.len()),
            (_, false) => tr!("{} frames mirrored", of.len()),
        });
    }

    /// Frames `of` turned as [`App::turn`] does, each from its own rotation.
    pub(super) fn turn_frames(&mut self, of: &[usize], quarters: i32) {
        for &i in of {
            self.turn(i, quarters);
        }
        if of.len() > 1 {
            self.say(if quarters < 0 { tr!("{} frames turned left", of.len()) } else { tr!("{} frames turned right", of.len()) });
        }
    }

    /// Frames `of` back to the roll's settings.
    pub(super) fn reset_frames(&mut self, of: &[usize]) {
        for &i in of {
            self.reset_frame(i);
        }
        match of {
            [] => {}
            &[i] => self.say(tr!("frame {}: the roll's settings", self.frames[i].number)),
            _ => self.say(tr!("{} frames: the roll's settings", of.len())),
        }
    }

    /// The active setting chosen (its letter) and moved (Page Up, Page
    /// Down), for the roll or the selected frame (V switches).
    fn setting_keys(&mut self, ctx: &egui::Context) {
        // The pipette first: Shift+B and Shift+W, before the letters.
        let (black, white) = ctx.input_mut(|i| (i.consume_key(Modifiers::SHIFT, Key::B), i.consume_key(Modifiers::SHIFT, Key::W)));
        let analysed = self.work.analysis.is_some() && self.frames.iter().any(|f| f.proxy.is_some());
        if (black || white) && analysed && self.points_shown() {
            let frame = self.selected.filter(|_| self.panel.target == Target::Frame).map(|i| self.frames[i].number);
            self.start_pick(if black { 0 } else { 1 }, frame);
        }
        let (letter, switch) = ctx.input_mut(|i| (LETTERS.iter().find(|l| i.consume_key(Modifiers::NONE, l.0)).map(|l| l.2), i.consume_key(Modifiers::NONE, Key::V)));
        // [ ]: the previous, the next setting active.
        let (back, on) = ctx.input_mut(|i| (i.count_and_consume_key(Modifiers::NONE, Key::OpenBracket), i.count_and_consume_key(Modifiers::NONE, Key::CloseBracket)));
        if back + on > 0 {
            let keys = self.stepped_keys();
            if !keys.is_empty() {
                let at = keys.iter().position(|k| *k == self.panel.active).unwrap_or(0) as isize;
                let to = (at + on as isize - back as isize).rem_euclid(keys.len() as isize) as usize;
                self.panel.active = keys[to];
                self.panel.reveal = true;
                self.say(tr!("{}: Page Up, Page Down to change it", label_of(keys[to])));
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace)) {
            self.reset_active();
        }
        if let Some(key) = letter {
            self.panel.active = key;
            self.say(tr!("{}: Page Up, Page Down to change it", label_of(key)));
        }
        if switch && self.selected.is_some() {
            self.panel.target = if self.panel.target == Target::Roll { Target::Frame } else { Target::Roll };
            self.say(match self.panel.target {
                Target::Roll => tr!("the whole roll's settings").to_string(),
                Target::Frame => match &self.selection()[..] {
                    &[i] => tr!("frame {}'s own settings", self.frames[i].number),
                    all => tr!("the {} selected frames' own settings", all.len()),
                },
            });
        }
        let steps = ctx.input_mut(|i| {
            let fine = i.count_and_consume_key(Modifiers::SHIFT, Key::PageUp) as f32 - i.count_and_consume_key(Modifiers::SHIFT, Key::PageDown) as f32;
            let whole = i.count_and_consume_key(Modifiers::NONE, Key::PageUp) as f32 - i.count_and_consume_key(Modifiers::NONE, Key::PageDown) as f32;
            whole + fine * FINE
        });
        if steps != 0.0 && stepped(self.panel.active) {
            self.nudge(self.panel.active, steps);
        }
    }

    /// Move setting `key` `steps` steps, for the target, and say so.
    pub(super) fn nudge(&mut self, key: &'static str, steps: f32) {
        let frame = self.selected.filter(|_| self.panel.target == Target::Frame);
        let before = frame.and_then(|i| self.settings.frames.get(&self.frames[i].number)).cloned().unwrap_or_default();
        let Some(v) = self.step_setting(frame, key, steps) else { return };
        let changed = frame.map_or(Which::All, |i| self.spread(i, &before, Some(key)));
        self.setting_changed_in(key, changed);
        let v = super::round(v);
        self.say(match frame {
            Some(_) if !self.also.is_empty() => tr!("{} {} ({} frames)", label_of(key), v, self.selection().len()),
            Some(i) => tr!("{} {} (frame {})", label_of(key), v, self.frames[i].number),
            None => format!("{} {v}", label_of(key)),
        });
    }

    /// Turn frame `i` a quarter turn right (1) or left (-1): its own
    /// rotation, from the one it has.
    pub(super) fn turn(&mut self, i: usize, quarters: i32) {
        let Ok(res) = &self.resolved else { return };
        let n = self.frames[i].number;
        let own = self.settings.frames.get(&n).and_then(|t| t.get("rotate")).map(value_text).and_then(|s| s.parse::<i32>().ok());
        let voted = self.frames[i].measured.as_ref().and_then(|_| self.work.analysis.as_ref()?.rotations.get(self.item_of(i))).map(|&r| r as i32);
        let set = match res.roll.rotation(i, n) {
            Rotate::Angle(a) => Some(a as i32),
            Rotate::Auto => None,
        };
        let now = own.or(voted).or(set).unwrap_or(0);
        let angle = (now + 90 * quarters).rem_euclid(360);
        self.set(Some(n), "rotate", Some(toml::Value::String(angle.to_string())));
        self.setting_changed("rotate", Some(i));
        self.say(tr!("frame {} turned to {}°", n, angle));
    }

    /// Ctrl+C copies the selected frame's own settings (as text, also for
    /// plenka.toml), or its masks in the Masks tool; Ctrl+V pastes them on
    /// those selected.
    fn clipboard(&mut self, ctx: &egui::Context) {
        let Some(i) = self.selected.filter(|_| !self.front) else { return };
        let (copy, paste) = ctx.input(|inp| {
            let copy = inp.events.iter().any(|e| matches!(e, egui::Event::Copy));
            let paste = inp.events.iter().find_map(|e| match e {
                egui::Event::Paste(t) => Some(t.clone()),
                _ => None,
            });
            (copy, paste)
        });
        if copy && self.masking() {
            self.copy_zones(ctx, i);
        } else if copy {
            self.copy_frame(ctx, i);
        }
        if let Some(text) = paste
            && !self.paste_zones(&text)
        {
            self.paste_frames(&text);
        }
    }

    pub(super) fn copy_frame(&mut self, ctx: &egui::Context, i: usize) {
        let text = self.frame_settings_text(i);
        let n = self.frames[i].number;
        self.say(if text.is_empty() { tr!("frame {} has no settings of its own: the roll's copied", n) } else { tr!("frame {}'s settings copied", n) });
        ctx.copy_text(text);
    }

    /// The settings in `text` pasted on the selected frames.
    fn paste_frames(&mut self, text: &str) {
        let all = self.selection();
        match all.iter().try_for_each(|&i| self.paste_frame_settings(i, text)) {
            Ok(()) => self.say(match all[..] {
                [i] => tr!("settings pasted on frame {}", self.frames[i].number),
                _ => tr!("settings pasted on {} frames", all.len()),
            }),
            Err(e) => {
                self.fail(format!("paste: {e}"));
                self.say(tr!("not pasted: {}", e));
            }
        }
    }

    /// Show what a key did, a moment.
    pub(super) fn say(&mut self, text: String) {
        self.toast = Some((text, Instant::now()));
    }

    /// What a key just did, over the top of the view.
    pub(super) fn show_toast(&mut self, ui: &egui::Ui) {
        let Some((text, at)) = &self.toast else { return };
        let left = TOAST.saturating_sub(at.elapsed());
        if left.is_zero() {
            self.toast = None;
            return;
        }
        let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("toast")));
        super::views::tag(&painter, ui.max_rect().center_top() + egui::vec2(0.0, 40.0), egui::Align2::CENTER_TOP, text);
        ui.ctx().request_repaint_after(left);
    }

    /// The keys and the mouse, in a window (F1, ?).
    pub(super) fn help_window(&mut self, ctx: &egui::Context) {
        let mut open = self.help;
        // Centered, below the top bar: the sections in two columns, a grid
        // each (its columns aligned across its sections).
        let window = egui::Window::new(tr!("Keyboard and mouse")).id(egui::Id::unique("help")).open(&mut open).collapsible(false).resizable(false);
        // Under the top bar, within the window, scrolled when it is not tall enough.
        let screen = ctx.content_rect().size();
        let column = HELP_COLUMN.min((screen.x - 5.0 * HELP_GAP) / 2.0);
        let height = (screen.y - 125.0).max(200.0);
        window.anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 45.0)).show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height(height).show(ui, |ui| ui.horizontal_top(|ui| {
                for (k, half) in [&HELP[..2], &HELP[2..]].into_iter().enumerate() {
                    if k > 0 {
                        ui.add_space(HELP_GAP);
                    }
                    ui.vertical(|ui| {
                        ui.set_width(column);
                        egui::Grid::new(("help", k)).num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                            for (title, rows) in half {
                                ui.strong(t(title));
                                ui.end_row();
                                for (keys, what) in *rows {
                                    ui.monospace(t(keys));
                                    ui.add(egui::Label::new(t(what)).wrap());
                                    ui.end_row();
                                }
                            }
                        });
                    });
                }
            }));
        });
        self.help &= open;
    }
}

#[cfg(test)]
mod tests {
    use super::row_moved;

    /// 10 frames, 4 a row: 0-3, 4-7, 8-9.
    #[test]
    fn up_and_down_move_a_row() {
        assert_eq!(row_moved(1, 1, 4, 9), 5);
        assert_eq!(row_moved(5, -1, 4, 9), 1);
        assert_eq!(row_moved(1, 2, 4, 9), 9);
        // The last row is short: its last frame.
        assert_eq!(row_moved(6, 1, 4, 9), 9);
        assert_eq!(row_moved(9, -1, 4, 9), 5);
        // No row there: the frame stays, or goes up as far as rows go.
        assert_eq!(row_moved(2, -1, 4, 9), 2);
        assert_eq!(row_moved(9, 1, 4, 9), 9);
        assert_eq!(row_moved(6, -3, 4, 9), 2);
        // One column: previous, next.
        assert_eq!(row_moved(3, 1, 1, 9), 4);
        assert_eq!(row_moved(0, 1, 0, 9), 1);
    }
}
