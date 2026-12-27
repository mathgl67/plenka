// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What the keys do. Which key does what, and where, is the table of
//! `keymap.rs`, which the help (F1) also shows: a new key is a row there and
//! its action here.

use crate::i18n::{t, tr};
use crate::keymap::{self, place, Act};
use super::settings_panel::{label_of, stepped, FINE};
use crate::work::Which;
use super::quit::Quit;
use super::{value_text, App, Screen, Tab, Target};
use eframe::egui;
use egui::{Key, Modifiers};
use plenka_roll::settings::Rotate;
use std::time::{Duration, Instant};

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

/// How long what a key did stays shown: the time to see it, that to read
/// each of its letters, and no more than this.
const TOAST: Duration = Duration::from_millis(1200);
const TOAST_LETTER: Duration = Duration::from_millis(40);
const TOAST_MOST: Duration = Duration::from_secs(6);

/// How long `text` stays shown.
pub(super) fn toast_time(text: &str) -> Duration {
    (TOAST + TOAST_LETTER * text.chars().count() as u32).min(TOAST_MOST)
}

impl App {
    /// What is in front of the roll takes the keys: a list open, a question
    /// asked, a window of its own (recipes, signatures, borders, the report). Escape
    /// closes the window; the others leave nothing to the roll behind but
    /// what is typed in a field, which egui gives it.
    pub(super) fn keys_in_front(&mut self, ctx: &egui::Context) {
        // The Escape that takes the keyboard from a widget (egui did it
        // already) does nothing else.
        let focused = ctx.egui_wants_keyboard_input();
        // A question has the focus itself: its Escape is an answer.
        let question = self.asked();
        if std::mem::replace(&mut self.had_focus, focused) && !focused && !self.popup_open && !question {
            ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        }
        let window = self.reciping.window.open || self.signing.window.open || self.bordering.open || self.report || self.new_roll.is_some();
        self.front = self.popup_open || question || window;
        if question && !self.popup_open {
            // Enter and Space press its button, the arrows and Tab choose it.
            let own = [Key::Escape, Key::Tab, Key::Enter, Key::Space, Key::ArrowLeft, Key::ArrowRight];
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { key, pressed: true, .. } if !own.contains(key))));
            return;
        }
        if focused {
            return;
        }
        if !self.popup_open && (window || self.perf.open) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            // One at a time.
            if self.new_roll.take().is_some() {
                return;
            }
            for open in [&mut self.signing.window.open, &mut self.bordering.open, &mut self.reciping.window.open, &mut self.report, &mut self.perf.open] {
                if std::mem::take(open) {
                    break;
                }
            }
        }
        if self.front {
            // Escape is the list's; Tab goes through the controls. Over a
            // window alone, the keys with Ctrl still work.
            let hard = self.popup_open;
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { key, modifiers, pressed: true, .. } if !matches!(key, Key::Escape | Key::Tab) && (hard || !(modifiers.command || *key == Key::F1)))));
        }
    }

    /// Whether a question is asked: every one goes here.
    fn asked(&self) -> bool {
        !self.delete.is_empty() || self.others.is_some() || self.leaving.is_some() || matches!(self.quit, Quit::Asked | Quit::Stopping)
    }

    /// What is on the screen, for the keys (`keymap::place`).
    pub(super) fn place(&self) -> u8 {
        if self.screen == Screen::Scan {
            place::SCAN
        } else if !self.view.open {
            place::TABLE
        } else if self.cropping() {
            if self.view.crop.lines { place::LINES } else { place::CROP }
        } else if self.masking() {
            place::MASKS
        } else if self.retouching() {
            place::RETOUCH
        } else {
            place::VIEW
        }
    }

    /// Whether a key of `act` was pressed where we are, and is meant for
    /// what is there: no text being typed, nothing in front.
    pub(super) fn pressed(&self, ctx: &egui::Context, act: Act) -> bool {
        self.count(ctx, act) > 0
    }

    /// How many times, as [`App::pressed`].
    pub(super) fn count(&self, ctx: &egui::Context, act: Act) -> usize {
        if self.front || ctx.text_edit_focused() { 0 } else { keymap::count(ctx, act, self.place()) }
    }

    /// The keys, those with Ctrl that work even while typing first; the
    /// others not while text is being typed or something is in front.
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        let at = self.place();
        let global = |act| keymap::pressed(ctx, act, at);
        if global(Act::Performance) {
            self.perf.open = !self.perf.open;
        }
        for (act, tab) in [(Act::SettingsTab, Tab::Settings), (Act::InformationTab, Tab::Information), (Act::ExportTab, Tab::Export)] {
            if global(act) {
                self.show_tab(ctx, tab);
            }
        }
        if global(Act::LightTable) {
            self.show_light_table(ctx);
        }
        if global(Act::Export) && self.dir.is_some() {
            if self.screen == Screen::Roll && self.tab == Tab::Export && !self.hide_panel {
                self.export_as_shown(ctx);
            } else {
                self.show_tab(ctx, Tab::Export);
            }
        }
        if global(Act::Save) && self.dir.is_some() {
            self.save();
            self.say(if self.saving.failed.is_some() { tr!("not saved") } else { tr!("saved") }.into());
        }
        if global(Act::OpenRoll) {
            self.browse(ctx);
        }
        if ctx.text_edit_focused() {
            return;
        }
        if global(Act::Help) {
            self.help = !self.help;
        }
        if self.help && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.help = false;
        }
        if self.front {
            return;
        }
        if self.pressed(ctx, Act::FullScreen) {
            let now = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!now));
        }
        self.scan_keys(ctx);
        if self.screen != Screen::Roll || self.dir.is_none() || self.frames.is_empty() {
            return;
        }
        if self.pressed(ctx, Act::Histogram) {
            self.hide_histogram = !self.hide_histogram;
        }
        if self.pressed(ctx, Act::SidePanel) {
            self.hide_panel = !self.hide_panel;
        }
        if self.pressed(ctx, Act::Filmstrip) {
            self.hide_filmstrip = !self.hide_filmstrip;
        }
        if self.pressed(ctx, Act::Background) {
            self.backdrop = self.backdrop.next();
            self.say(self.backdrop.name().to_string());
        }
        // Escape on the light table stops the work under way (in the frame
        // view it goes back to the light table, which stops its render).
        if !self.view.open && self.working() && ctx.memory(|m| m.top_modal_layer().is_none()) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.stop_work();
        }
        if !self.view.open && self.selected.is_some() && ctx.memory(|m| m.top_modal_layer().is_none()) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.select_fewer();
        }
        self.selection_keys(ctx);
        if self.masking() {
            self.zone_keys(ctx);
        } else if self.retouching() {
            self.retouch_keys(ctx);
        }
        self.frame_keys(ctx);
        self.setting_keys(ctx);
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

    /// A tab of the side panel, shown if hidden: the information with its
    /// first field typed in, the others with the keyboard left to the roll.
    pub(super) fn show_tab(&mut self, ctx: &egui::Context, tab: Tab) {
        (self.screen, self.tab, self.hide_panel, self.focus_info) = (Screen::Roll, tab, false, tab == Tab::Information);
        if tab != Tab::Information {
            surrender_focus(ctx);
        }
    }

    /// The next batch: Ctrl+P shows the Scan screen; there, it previews the
    /// holder for the roll open, and Ctrl+Enter scans the frames found.
    fn scan_keys(&mut self, ctx: &egui::Context) {
        if self.pressed(ctx, Act::OpenScan) {
            self.screen = Screen::Scan;
        } else if self.pressed(ctx, Act::Preview) && !self.scan.busy() {
            self.scan.preview(&self.work.tx, ctx);
        } else if self.pressed(ctx, Act::Scan) && self.scan.ready() {
            self.scan.scan(&self.work.tx, ctx);
        }
    }

    /// The selection: Ctrl+A every frame; Shift with the arrows (Up and Down
    /// on the light table), Home, End, from the active frame to there.
    fn selection_keys(&mut self, ctx: &egui::Context) {
        if self.pressed(ctx, Act::SelectAll) {
            self.select_all();
        }
        let shown = self.frames_shown();
        let last = shown.len().saturating_sub(1);
        let at = self.reach.or(self.selected).and_then(|i| shown.iter().position(|&j| j == i)).unwrap_or(0);
        let (left, right) = (self.count(ctx, Act::ExtendLeft), self.count(ctx, Act::ExtendRight));
        let (up, down) = (self.count(ctx, Act::ExtendUp), self.count(ctx, Act::ExtendDown));
        let to = if self.pressed(ctx, Act::ExtendFirst) {
            Some(0)
        } else if self.pressed(ctx, Act::ExtendLast) {
            Some(last)
        } else if left + right > 0 {
            Some((at + right).saturating_sub(left).min(last))
        } else if up + down > 0 {
            Some(row_moved(at, down as isize - up as isize, self.columns, last))
        } else {
            None
        };
        if let Some(&to) = to.and_then(|k| shown.get(k)) {
            self.extend_to(to);
            self.reveal = true;
        }
    }

    /// Through the frames: arrows (Up and Down a row of the light table),
    /// Home, End; Enter shows the frame large, then ends the tool in hand,
    /// then goes back; the frames turned, mirrored, reset, deleted.
    fn frame_keys(&mut self, ctx: &egui::Context) {
        // Their places among those shown.
        let shown = self.frames_shown();
        let last = shown.len().saturating_sub(1);
        let (left, right) = (self.count(ctx, Act::Previous), self.count(ctx, Act::Next));
        let (up, down) = (self.count(ctx, Act::RowUp), self.count(ctx, Act::RowDown));
        let (home, end) = (self.pressed(ctx, Act::First), self.pressed(ctx, Act::Last));
        let at = self.selected.and_then(|i| shown.iter().position(|&j| j == i));
        let to = if home {
            Some(0)
        } else if end {
            Some(last)
        } else if left + right > 0 {
            Some(match at {
                Some(i) => (i + right).saturating_sub(left).min(last),
                None => 0,
            })
        } else if up + down > 0 {
            Some(match at {
                Some(i) => row_moved(i, down as isize - up as isize, self.columns, last),
                None => 0,
            })
        } else {
            None
        };
        if let Some(&j) = to.and_then(|k| shown.get(k)) {
            self.select(j);
            self.reveal = true;
        }
        if self.pressed(ctx, Act::OpenFrame) && self.selected.is_some() {
            self.open_view();
        } else if self.pressed(ctx, Act::Done) {
            self.step_back();
        }
        let all = self.selection();
        if self.pressed(ctx, Act::DeleteFrames) && !all.is_empty() {
            if self.files_busy() {
                self.say(tr!("not while frames are measured, exported or scanned").into());
            } else {
                self.delete = all.clone();
            }
        }
        if self.pressed(ctx, Act::ResetFrames) {
            self.reset_frames(&all);
        }
        if self.pressed(ctx, Act::TurnLeft) {
            self.turn_frames(&all, -1);
        }
        if self.pressed(ctx, Act::TurnRight) {
            self.turn_frames(&all, 1);
        }
        if self.pressed(ctx, Act::Mirror) {
            self.mirror_frames(&all);
        }
        if self.pressed(ctx, Act::Reject) {
            self.reject_frames(&all);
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

    /// The active setting chosen (its digit, or the one beside) and moved,
    /// for the roll or the selected frame (V switches); the pipette.
    fn setting_keys(&mut self, ctx: &egui::Context) {
        // The pipette: the black point, the white one, a gray (those of the
        // film), then put down.
        let analysed = self.work.analysis.is_some() && self.frames.iter().any(|f| f.proxy.is_some());
        if self.pressed(ctx, Act::Pipette) && analysed {
            let frame = self.selected.filter(|_| self.panel.target == Target::Frame).map(|i| self.frames[i].number);
            let mut aims = self.aims().into_iter();
            // Past the one in hand.
            if let Some(p) = self.view.picking() {
                aims.by_ref().find(|a| *a == p.aim);
            }
            match aims.next() {
                Some(aim) => self.start_pick(aim, frame),
                None => self.view.put_down_pick(),
            }
        }
        for (n, key) in keymap::CHOSEN.into_iter().enumerate() {
            if self.pressed(ctx, Act::Choose(n)) && self.stepped_keys().contains(&key) {
                self.choose_setting(key);
            }
        }
        let (back, on) = (self.count(ctx, Act::SettingBefore), self.count(ctx, Act::SettingAfter));
        if back + on > 0 {
            let keys = self.stepped_keys();
            if !keys.is_empty() {
                let at = keys.iter().position(|k| *k == self.panel.active).unwrap_or(0) as isize;
                let to = (at + on as isize - back as isize).rem_euclid(keys.len() as isize) as usize;
                self.choose_setting(keys[to]);
            }
        }
        if self.pressed(ctx, Act::SettingDefault) {
            self.reset_active();
        }
        // A tool that works on the frame alone: nothing to choose.
        if self.pressed(ctx, Act::Target) && self.selected.is_some() && !self.on_frame_alone() {
            self.choose_target(if self.panel.target == Target::Roll { Target::Frame } else { Target::Roll });
            self.say(match self.panel.target {
                Target::Roll => tr!("the whole roll's settings").to_string(),
                Target::Frame => match &self.selection()[..] {
                    &[i] => tr!("frame {}'s own settings", self.frames[i].number),
                    all => tr!("the {} selected frames' own settings", all.len()),
                },
            });
        }
        let steps = |up, down| self.count(ctx, up) as f32 - self.count(ctx, down) as f32;
        let steps = steps(Act::SettingUp, Act::SettingDown) + FINE * steps(Act::SettingUpFine, Act::SettingDownFine);
        if steps != 0.0 && stepped(self.panel.active) {
            self.nudge(self.panel.active, steps);
        }
    }

    /// Setting `key` active, shown in the panel, and how to move it said.
    fn choose_setting(&mut self, key: &'static str) {
        (self.panel.active, self.panel.reveal) = (key, true);
        let at = self.place();
        self.say(tr!("{}: {}, {} to change it", label_of(key), keymap::keys_at(Act::SettingUp, at), keymap::keys_at(Act::SettingDown, at)));
    }

    /// Move setting `key` `steps` steps, for the target, and say so.
    pub(super) fn nudge(&mut self, key: &'static str, steps: f32) {
        let frame = self.selected.filter(|_| self.panel.target == Target::Frame);
        if frame.is_some() && !plenka_roll::settings_file::PER_FRAME.contains(&key) {
            return self.say(tr!("{}: the roll's setting, not a frame's", label_of(key)));
        }
        let before = frame.and_then(|i| self.settings.frames.get(&self.frames[i].number)).cloned().unwrap_or_default();
        let Some(v) = self.step_setting(frame, key, steps) else { return };
        let changed = frame.map_or(Which::All, |i| self.spread(i, &before, Some(key)));
        self.setting_changed_in(key, changed);
        let v = super::settings_panel::tidy(v, self.number(frame, key).map_or(1.0, |n| n.2));
        self.say(match frame {
            Some(_) if !self.also.is_empty() => tr!("{} {} ({} frames)", label_of(key), v, self.selection().len()),
            Some(i) => tr!("{} {} (frame {})", label_of(key), v, self.frames[i].number),
            None => tr!("{} {} (whole roll)", label_of(key), v),
        });
    }

    /// Turn frame `i` a quarter turn right (1) or left (-1): its own
    /// rotation, from the one it has.
    pub(super) fn turn(&mut self, i: usize, quarters: i32) {
        let Ok(res) = &self.resolved else { return };
        let n = self.frames[i].number;
        let own = self.settings.frames.get(&n).and_then(|t| t.get("rotate")).map(value_text).and_then(|s| s.parse::<i32>().ok());
        let voted = self.frames[i].measured.as_ref().and_then(|_| self.work.analysis.as_ref()?.rotations.get(self.item_of(i)?)).map(|&r| r as i32);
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
                // Nothing is lost: told, not a banner to dismiss.
                self.log.push(format!("paste: {e}"));
                self.say(e);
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
        let left = toast_time(text).saturating_sub(at.elapsed());
        if left.is_zero() {
            self.toast = None;
            return;
        }
        // Under a menu open: the Show menu's own switches say something.
        let order = if self.popup_open { egui::Order::Middle } else { egui::Order::Foreground };
        let painter = ui.ctx().layer_painter(egui::LayerId::new(order, egui::Id::unique("toast")));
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
            // What acts on this screen first, the columns about as long.
            let sections = keymap::help(self.place());
            let rows = |s: &[&keymap::Section]| s.iter().map(|s| s.rows.len() + 1).sum::<usize>();
            let split = (1..sections.len()).min_by_key(|&k| rows(&sections[..k]).abs_diff(rows(&sections[k..]))).unwrap_or(0);
            egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).show(ui, |ui| ui.horizontal_top(|ui| {
                for (k, half) in [&sections[..split], &sections[split..]].into_iter().enumerate() {
                    if k > 0 {
                        ui.add_space(HELP_GAP);
                    }
                    ui.vertical(|ui| {
                        ui.set_width(column);
                        egui::Grid::new(("help", k)).num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                            for section in half {
                                ui.strong(t(section.title));
                                ui.end_row();
                                for row in section.rows {
                                    ui.monospace(row.keys());
                                    ui.add(egui::Label::new(row.what()).wrap());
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
