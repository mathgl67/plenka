// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The column at the left of every screen: the steps of a roll, from its scan
//! to its export, the tools of one frame among them. The step says what one
//! does; the middle shows what it takes to do it, the side panel holds its
//! settings alone, under a header that says whose they are.
//!
//! The step is not kept: it is read from what is on the screen
//! (`App::step`), and `App::go` alone changes it.

use super::settings_panel::Target;
use super::views::Tool;
use super::{App, Screen, Task};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::keymap::{hint, short_key, Act};
use crate::look;
use crate::widgets;
use eframe::egui;

/// What is done, one thing at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Step {
    Scan,
    /// The roll's frames, the roll's settings.
    Sheet,
    /// One frame large, its own settings.
    Frame,
    /// One frame, with a tool in hand.
    Tool(Tool),
    Information,
    Export,
}

impl Step {
    /// In the column's order, by groups.
    pub(super) const GROUPS: [&'static [Step]; 4] = [
        &[Step::Scan],
        &[Step::Sheet, Step::Frame],
        &[Step::Tool(Tool::Crop), Step::Tool(Tool::Masks), Step::Tool(Tool::Retouch), Step::Tool(Tool::Print), Step::Tool(Tool::Ring)],
        &[Step::Information, Step::Export],
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Step::Scan => tr!("Scan"),
            Step::Sheet => tr!("Sheet"),
            Step::Frame => tr!("Frame"),
            Step::Tool(Tool::Crop) => tr!("Crop"),
            Step::Tool(Tool::Masks) => tr!("Masks"),
            Step::Tool(Tool::Retouch) => tr!("Retouch"),
            Step::Tool(Tool::Print) => tr!("Print"),
            Step::Tool(_) => tr!("Variants"),
            Step::Information => tr!("Info"),
            Step::Export => tr!("Export"),
        }
    }

    /// What the side panel is called.
    pub(super) fn title(self) -> &'static str {
        match self {
            Step::Sheet | Step::Frame => tr!("Settings"),
            Step::Information => tr!("Information"),
            s => s.name(),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Step::Scan => Icon::Scanner,
            Step::Sheet => Icon::Sheet,
            Step::Frame => Icon::Picture,
            Step::Tool(Tool::Crop) => Icon::Crop,
            Step::Tool(Tool::Masks) => Icon::Masks,
            Step::Tool(Tool::Retouch) => Icon::Retouch,
            Step::Tool(Tool::Print) => Icon::Print,
            Step::Tool(_) => Icon::Ring,
            Step::Information => Icon::Info,
            Step::Export => Icon::Export,
        }
    }

    /// Its key; a tool's is a letter, in the corner of its button.
    pub(super) fn act(self) -> Act {
        match self {
            Step::Scan => Act::OpenScan,
            Step::Sheet => Act::LightTable,
            Step::Frame => Act::FrameStep,
            Step::Tool(Tool::Crop) => Act::Crop,
            Step::Tool(Tool::Masks) => Act::Masks,
            Step::Tool(Tool::Retouch) => Act::Retouch,
            Step::Tool(Tool::Print) => Act::Print,
            Step::Tool(_) => Act::Ring,
            Step::Information => Act::InformationStep,
            Step::Export => Act::ExportStep,
        }
    }

    fn about(self) -> &'static str {
        match self {
            Step::Scan => tr!("Scan into the roll open"),
            Step::Sheet => tr!("Every frame of the roll, and the settings they share"),
            Step::Frame => tr!("One frame large, and its own settings (or double-click it on the sheet)"),
            Step::Tool(Tool::Crop) => tr!("Crop on the positive: the whole frame, the picture's outline to drag, held to a ratio"),
            Step::Tool(Tool::Masks) => tr!("Make a part of the picture lighter or darker, dodged and burnt: a circle or a gradient dragged on it, or the brush"),
            Step::Tool(Tool::Retouch) => tr!("Cover dust, a hair or a scratch with a clean place near: click it, or paint along it"),
            Step::Tool(Tool::Print) => tr!("As under the enlarger: the exposure in stops, the paper's grade, test strips"),
            Step::Tool(_) => tr!("The frame among variants of its color or tone: click the one that looks right, again until it is"),
            Step::Information => tr!("What is known about the roll and its frames, written in each positive"),
            Step::Export => tr!("What the export writes, and the button that starts it"),
        }
    }
}

/// The column, and a button of it, points; lower buttons in a window that is
/// not tall.
pub(super) const COLUMN: f32 = 76.0;
const TALLEST: f32 = 50.0;
const LOWEST: f32 = 38.0;
/// Between two groups.
const APART: f32 = 9.0;
/// The help and the preferences, at the foot.
const FOOT: f32 = 28.0;

/// A step's button: its icon, its name under it, its key in the corner if it
/// is a letter; `badge`: how far its work is.
fn button(ui: &mut egui::Ui, step: Step, on: bool, height: f32, badge: Option<&str>) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::click());
    let enabled = ui.is_enabled();
    r.widget_info(|| egui::WidgetInfo { current_text_value: badge.map(String::from), ..egui::WidgetInfo::selected(egui::Role::Button, enabled, on, step.name()) });
    let v = ui.visuals();
    let (fill, color, weak) = if on {
        (v.selection.bg_fill, v.selection.stroke.color, v.selection.stroke.color)
    } else {
        let w = ui.style().interact(&r);
        (if r.hovered() || r.has_focus() { w.weak_bg_fill } else { egui::Color32::TRANSPARENT }, w.fg_stroke.color, v.weak_text_color())
    };
    let p = ui.painter();
    p.rect_filled(rect, look::CORNER, fill);
    let small = egui::FontId::proportional(look::SMALL);
    let icon = egui::pos2(rect.center().x, rect.top() + (height - look::SMALL - 5.0) / 2.0 + 1.0);
    icons::paint(p, step.icon(), egui::Rect::from_center_size(icon, egui::Vec2::splat(icons::SIZE)), color, v.panel_fill);
    p.text(rect.center_bottom() - egui::vec2(0.0, 2.0), egui::Align2::CENTER_BOTTOM, step.name(), small.clone(), color);
    if let Some(badge) = badge {
        let (fill, color) = widgets::accent(ui);
        let galley = p.layout_no_wrap(badge.to_string(), small, color);
        let at = egui::Align2::RIGHT_TOP.anchor_size(rect.right_top() + egui::vec2(-5.0, 3.0), galley.size());
        p.rect_filled(at.expand2(egui::vec2(4.0, 1.0)), look::ROUND, fill);
        p.galley(at.min, galley, color);
    } else if let Some(key) = short_key(step.act()).filter(|_| matches!(step, Step::Tool(_))) {
        p.text(rect.right_top() + egui::vec2(-5.0, 3.0), egui::Align2::RIGHT_TOP, key, small, weak);
    }
    r
}

impl App {
    /// What is done now.
    pub(super) fn step(&self) -> Step {
        match self.task {
            _ if self.screen == Screen::Scan => Step::Scan,
            Task::Information => Step::Information,
            Task::Export => Step::Export,
            Task::Settings if !self.view.open || self.picks_for_the_roll() => Step::Sheet,
            Task::Settings if self.cropping() => Step::Tool(Tool::Crop),
            Task::Settings if self.masking() => Step::Tool(Tool::Masks),
            Task::Settings if self.retouching() => Step::Tool(Tool::Retouch),
            Task::Settings if self.printing() => Step::Tool(Tool::Print),
            Task::Settings if self.view.has(Tool::Ring) && !self.view.look.scan => Step::Tool(Tool::Ring),
            Task::Settings => Step::Frame,
        }
    }

    /// Whether step `s` can be gone to: a frame to work on, a roll open.
    pub(super) fn can_go(&self, s: Step) -> bool {
        match s {
            Step::Scan => true,
            Step::Frame => self.frame_to_open().is_some(),
            Step::Tool(Tool::Print) => self.frame_to_open().is_some() && !self.is_slide(),
            Step::Tool(_) => self.frame_to_open().is_some(),
            Step::Sheet | Step::Information | Step::Export => self.dir.is_some(),
        }
    }

    /// To step `s`; a tool in hand is put down by its own.
    pub(super) fn go(&mut self, ctx: &egui::Context, s: Step) {
        if !self.can_go(s) {
            return;
        }
        let now = self.step();
        self.focus_info = false;
        match s {
            Step::Scan => self.screen = Screen::Scan,
            Step::Sheet => {
                (self.screen, self.task) = (Screen::Roll, Task::Settings);
                if self.view.open {
                    self.close_view();
                }
                self.reveal = true;
            }
            Step::Frame => {
                (self.screen, self.task) = (Screen::Roll, Task::Settings);
                self.show_a_frame();
                self.leave_tools();
                self.view.tool = Tool::None;
            }
            Step::Tool(t) => {
                (self.screen, self.task) = (Screen::Roll, Task::Settings);
                self.show_a_frame();
                if now == s {
                    self.put_tool_down(t);
                } else {
                    self.take_tool(t);
                }
            }
            Step::Information | Step::Export => {
                self.put_tools_down();
                self.view.last = self.selected.or(self.view.last);
                if self.view.open {
                    self.close_view();
                }
                (self.screen, self.hide_panel) = (Screen::Roll, false);
                if s == Step::Information {
                    self.task = Task::Information;
                } else {
                    self.task = Task::Export;
                    // The whole roll, but for frames selected together: not
                    // the one last looked at, alone.
                    if self.also.is_empty() {
                        self.select_none();
                    }
                }
            }
        }
        // A tool's letter leaves the keyboard where it is.
        if !matches!(s, Step::Tool(_)) {
            super::keys::surrender_focus(ctx);
        }
        self.follow_target();
    }

    /// The frame view opened, if it is not, on `frame_to_open`; those selected
    /// stay so.
    fn show_a_frame(&mut self) {
        if let Some(i) = self.frame_to_open().filter(|_| !self.view.open) {
            if self.selected != Some(i) {
                self.select(i);
            }
            self.open_view();
        }
    }

    /// Tool `t` taken up on the frame shown.
    fn take_tool(&mut self, t: Tool) {
        match t {
            Tool::Crop => self.start_crop(),
            Tool::Masks => self.open_masks(true),
            Tool::Retouch => self.open_retouch(true),
            Tool::Print => self.open_print(true),
            t => self.toggle(t),
        }
    }

    fn put_tool_down(&mut self, t: Tool) {
        match t {
            Tool::Masks => self.open_masks(false),
            Tool::Retouch => self.open_retouch(false),
            Tool::Print => self.open_print(false),
            t => self.view.put_down(t),
        }
    }

    /// The column: the steps, then the help and the preferences. On a small
    /// window it still holds in the height.
    pub(super) fn column(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.spacing_mut().item_spacing.y = 1.0;
        let count = Step::GROUPS.iter().map(|g| g.len()).sum::<usize>() as f32;
        let apart = (Step::GROUPS.len() - 1) as f32 * (APART + 1.0);
        let height = ((ui.available_height() - FOOT - look::GAP - apart) / count - 1.0).floor().clamp(LOWEST, TALLEST);
        let now = self.step();
        let mut to = None;
        let foot = egui::Panel::bottom("column-foot").resizable(false).show_separator_line(false).exact_size(FOOT).frame(egui::Frame::NONE);
        foot.show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(look::TIGHT);
                self.help_menu(ui);
                self.preferences_menu(ui);
            });
        });
        egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            for (g, group) in Step::GROUPS.iter().enumerate() {
                if g > 0 {
                    ui.add(egui::Separator::default().horizontal().spacing(APART));
                }
                for &s in *group {
                    let badge = self.badge(s);
                    let can = self.can_go(s);
                    let no = if s == Step::Tool(Tool::Print) && self.is_slide() { tr!("A slide is not printed from a negative") } else if self.dir.is_none() { tr!("Open a roll first") } else { tr!("No frame yet: scan some") };
                    let r = ui.add_enabled_ui(can, |ui| button(ui, s, now == s, height, badge.as_deref())).inner;
                    if r.on_hover_text(hint(s.about(), s.act())).on_disabled_hover_text(no).clicked() || (matches!(s, Step::Tool(_)) && self.pressed(&ctx, s.act())) {
                        to = Some(s);
                    }
                }
            }
        });
        if let Some(s) = to {
            self.go(&ctx, s);
        }
        self.crop_keys(&ctx);
    }

    /// How far the work of step `s` is, while another may be shown.
    pub(super) fn badge(&self, s: Step) -> Option<String> {
        match s {
            Step::Scan => self.scan.badge(),
            Step::Export => self.export.as_ref().filter(|e| e.done.is_none()).map(|e| format!("{}/{}", e.at, e.count)),
            _ => None,
        }
    }

    /// Whether the side panel is about frames, not the roll: tinted, then.
    pub(super) fn about_frames(&self) -> bool {
        match self.task {
            // What is scanned is no frame of the roll yet.
            _ if self.selected.is_none() || self.screen == Screen::Scan => false,
            Task::Settings => self.panel.target == Target::Frame,
            Task::Information | Task::Export => true,
        }
    }

    /// Over the side panel, at every step: what it holds and whose it is, the
    /// way back to the whole roll, or a tool's Done.
    pub(super) fn step_header(&mut self, ui: &mut egui::Ui) {
        let step = self.step();
        let own = self.about_frames();
        let all = self.selection();
        let scope = match (own, &all[..]) {
            (true, &[i]) => self.frame_scope(i),
            (true, _) if self.on_frame_alone() => self.frame_scope(self.selected.unwrap_or(0)),
            (true, _) => tr!("Frames {}", self.numbers_of(&all)),
            (false, _) => tr!("The whole roll").to_string(),
        };
        let (mut done, mut roll) = (false, false);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.on_frame_alone() || step == Step::Tool(Tool::Ring) {
                    done = ui.button(hint(tr!("Done"), Act::Done)).on_hover_text(tr!("The tool put down, what it did kept")).clicked();
                } else if own && !self.view.open {
                    roll = ui.button(tr!("Whole roll")).on_hover_text(tr!("No frame selected: back to what is the whole roll's (or click beside the frames)")).clicked();
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.heading(step.title()));
            });
        });
        // What is scanned is no frame of the roll yet.
        if step != Step::Scan {
            let mut text = egui::RichText::new(&scope);
            text = if own { text.color(ui.visuals().hyperlink_color) } else { text.weak() };
            ui.add(egui::Label::new(text).truncate()).on_hover_text(&scope);
        }
        if done && let Step::Tool(t) = step {
            self.put_tool_down(t);
            self.save();
        }
        if roll {
            self.select_none();
            self.follow_target();
        }
    }

    /// Whose the settings are while frame `i` alone is worked on: its own, or
    /// the roll's masks and strokes, until they are changed there.
    fn frame_scope(&self, i: usize) -> String {
        let n = self.frames[i].number;
        let of_roll = |key: &str| self.settings.roll.contains_key(key) && !self.settings.frames.get(&n).is_some_and(|t| t.contains_key(key));
        if self.masking() && of_roll("zone") {
            tr!("The roll's masks: changed here, they become frame {}'s own", n)
        } else if self.retouching() && of_roll("retouch") {
            tr!("The roll's strokes: changed here, they become frame {}'s own", n)
        } else {
            tr!("Frame {} alone", n)
        }
    }
}
