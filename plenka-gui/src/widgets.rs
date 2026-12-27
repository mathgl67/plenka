// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The interface's own widgets, drawn alike everywhere: a segmented
//! choice, a tool's band, a section's title, the accent button.

use crate::icons::{self, Icon};
use crate::look;
use eframe::egui;

/// One choice of a [`segmented`] control: its value, text, hover text, and
/// whether it can be chosen.
pub struct Segment<'a, T> {
    pub value: T,
    pub text: String,
    pub hover: Option<&'a str>,
    pub enabled: bool,
    /// What is one frame's alone: in the accent when chosen.
    pub own: bool,
}

impl<'a, T> Segment<'a, T> {
    pub fn new(value: T, text: impl Into<String>) -> Segment<'a, T> {
        Segment { value, text: text.into(), hover: None, enabled: true, own: false }
    }
    pub fn hover(mut self, hover: &'a str) -> Segment<'a, T> {
        self.hover = Some(hover);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Segment<'a, T> {
        self.enabled = enabled;
        self
    }
    pub fn own(mut self) -> Segment<'a, T> {
        self.own = true;
        self
    }
}

/// Choices side by side in one rounded box, the chosen one filled; `full`: as wide as the space left, the choices sharing it. True
/// when another choice was clicked.
pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, segments: &[Segment<'_, T>], full: bool) -> bool {
    let mut changed = false;
    let fill = ui.visuals().extreme_bg_color;
    egui::Frame::new().fill(fill).corner_radius(look::CORNER + 2).inner_margin(2).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.horizontal(|ui| {
            let n = segments.len().max(1) as f32;
            let width = if full { ((ui.available_width() - 2.0 * (n - 1.0)) / n).max(0.0) } else { 0.0 };
            for s in segments {
                let on = *value == s.value;
                let mut b = if on && s.own {
                    let (fill, color) = accent(ui);
                    egui::Button::new(egui::RichText::new(&s.text).color(color)).fill(fill).corner_radius(look::CORNER)
                } else {
                    egui::Button::selectable(on, &s.text).corner_radius(look::CORNER)
                };
                if full {
                    b = b.min_size(egui::vec2(width, 0.0));
                }
                let mut r = ui.add_enabled(s.enabled, b);
                if let Some(h) = s.hover {
                    r = r.on_hover_text(h).on_disabled_hover_text(h);
                }
                if r.clicked() && !on {
                    *value = s.value;
                    changed = true;
                }
            }
        });
    });
    changed
}

/// At the right end of a row, a small button, away from what is used often:
/// whether it is clicked.
pub fn at_the_end(ui: &mut egui::Ui, text: &str, hover: &str) -> bool {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.small_button(text).on_hover_text(hover).clicked()).inner
}

/// A box to tick, outlined: filled with a gray that is seen, an empty one
/// would look ticked.
pub fn checkbox<'a>(ui: &mut egui::Ui, on: &'a mut bool, text: impl egui::IntoAtoms<'a>) -> egui::Response {
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for w in [&mut w.inactive, &mut w.hovered, &mut w.active] {
            w.bg_stroke = egui::Stroke::new(1.0, w.bg_fill);
            w.bg_fill = w.weak_bg_fill;
        }
        ui.checkbox(on, text)
    })
    .inner
}

/// A section's title across the panel: a triangle (folded or not), the
/// title, a line to the end; the whole of it folds and unfolds the section.
/// With `reset` (its hover text), a reset at the end: true when clicked.
/// `width`: the header's.
pub fn section_header(ui: &mut egui::Ui, title: &str, width: f32, state: &mut egui::collapsing_header::CollapsingState, reset: Option<&str>) -> bool {
    let h = ui.spacing().interact_size.y + 2.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    if resp.clicked() {
        state.toggle(ui);
    }
    let openness = state.openness(ui.ctx());
    let v = ui.visuals();
    let color = if resp.hovered() { v.strong_text_color() } else { v.text_color() };
    let painter = ui.painter();
    // The triangle, from pointing right (folded) to down.
    let c = egui::pos2(rect.left() + 6.0, rect.center().y);
    let angle = (1.0 - openness) * -std::f32::consts::FRAC_PI_2;
    let rot = egui::emath::Rot2::from_angle(angle);
    let tri = [egui::vec2(-4.0, -2.5), egui::vec2(4.0, -2.5), egui::vec2(0.0, 3.0)].map(|p| c + rot * p).to_vec();
    painter.add(egui::Shape::convex_polygon(tri, color, egui::Stroke::NONE));
    let galley = egui::WidgetText::from(egui::RichText::new(title).strong()).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
    let text_at = egui::pos2(rect.left() + 16.0, rect.center().y - galley.size().y / 2.0);
    let text_end = text_at.x + galley.size().x;
    painter.galley(text_at, galley, color);
    let end = rect.right() - if reset.is_some() { 24.0 } else { 0.0 };
    if end > text_end + 8.0 {
        let line = egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color);
        painter.hline(text_end + 8.0..=end, rect.center().y, line);
    }
    let Some(hover) = reset else { return false };
    let r = egui::Rect::from_center_size(egui::pos2(rect.right() - 9.0, rect.center().y), egui::vec2(18.0, 18.0));
    // More room to click it than it is drawn in.
    let resp = ui.interact(r.expand(3.0), resp.id.with("reset"), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::tr!("reset {}", title)));
    icons::paint(ui.painter(), Icon::Reset, r, ui.style().interact(&resp).fg_stroke.color, ui.visuals().panel_fill);
    resp.on_hover_text(hover).clicked()
}

/// A [`section_header`] that does not fold.
pub fn plain_header(ui: &mut egui::Ui, title: &str, width: f32, reset: Option<&str>) -> bool {
    let id = egui::Id::unique(("plain", title));
    let mut open = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
    open.set_open(true);
    section_header(ui, title, width, &mut open, reset)
}

/// **More**, under the rows of section `title`: folds and unfolds the seldom
/// used ones; `marked`, a dot after it: some are changed.
pub fn more_header(ui: &mut egui::Ui, title: &str, state: &mut egui::collapsing_header::CollapsingState, marked: bool) {
    let text = if state.is_open() { crate::i18n::tr!("Less") } else { crate::i18n::tr!("More…") };
    ui.horizontal(|ui| {
        let r = ui.add(egui::Button::new(egui::RichText::new(text).small()).frame_when_inactive(false));
        if marked && !state.is_open() {
            ui.painter().circle_filled(r.rect.right_center() + egui::vec2(6.0, 0.0), 3.0, ui.visuals().text_color());
        }
        if r.clicked() {
            state.toggle(ui);
        }
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::tr!("more {}", title)));
    });
}

/// The widget that has the keyboard, ringed: whatever it is, painted or
/// egui's. Not a text's field, whose cursor says it.
pub fn focus_ring(ctx: &egui::Context) {
    let Some(id) = ctx.memory(|m| m.focused()).filter(|_| !ctx.text_edit_focused()) else { return };
    let Some(r) = ctx.read_response(id) else { return };
    // Inside of what is seen of it: a ring around would be cut at the edge
    // of a list that scrolls.
    let seen = r.rect.expand(1.0).intersect(r.interact_rect.expand(1.0));
    let v = &ctx.global_style().visuals;
    let painter = ctx.layer_painter(r.layer_id);
    for (width, color) in [(4.0, v.extreme_bg_color), (2.0, look::focus(v))] {
        painter.rect_stroke(seen, look::CORNER, egui::Stroke::new(width, color), egui::StrokeKind::Middle);
    }
}

/// The band of a tool of the frame view, in its panel: whose it is (`text`),
/// and Done, true when clicked.
pub fn tool_band(ui: &mut egui::Ui, text: &str) -> bool {
    let (fill, color) = accent(ui);
    let mut done = false;
    egui::Frame::new().fill(fill).corner_radius(look::CORNER).inner_margin(egui::Margin { left: 8, right: 4, top: 4, bottom: 4 }).show(ui, |ui| {
        // In a row: alone, a layout from the right takes all the height left.
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let name = crate::keymap::hint(crate::i18n::tr!("Done"), crate::keymap::Act::Done);
                done = ui.button(name).on_hover_text(crate::i18n::tr!("The tool put down, what it did kept")).clicked();
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(egui::RichText::new(text).color(color)).wrap()));
            });
        });
    });
    done
}

/// A title across the panel, a line after it.
pub fn heading(ui: &mut egui::Ui, title: &str) {
    ui.horizontal(|ui| {
        let r = ui.label(egui::RichText::new(title).strong());
        let rect = ui.available_rect_before_wrap();
        ui.painter().hline(rect.left() + 4.0..=rect.right(), r.rect.center().y, egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color));
    });
}

/// The button of a screen's main action, in the accent; `wide`: across the
/// space left.
pub fn primary_button(ui: &mut egui::Ui, enabled: bool, text: &str, wide: bool) -> egui::Response {
    let (fill, color) = accent(ui);
    let mut b = egui::Button::new(egui::RichText::new(text).color(if enabled { color } else { ui.visuals().weak_text_color() })).corner_radius(look::CORNER);
    if enabled {
        b = b.fill(fill);
    }
    if wide {
        // `add_sized` centers the text.
        let size = egui::vec2(ui.available_width(), 30.0);
        return ui.add_enabled_ui(enabled, |ui| ui.add_sized(size, b)).inner;
    }
    ui.add_enabled(enabled, b)
}

/// The accent's fill and its text's color, for the theme of `ui`.
pub fn accent(ui: &egui::Ui) -> (egui::Color32, egui::Color32) {
    look::accent(ui.visuals().dark_mode)
}

/// `base` taken `t` (0..1) of the way to `to`.
pub fn mix(base: egui::Color32, to: egui::Color32, t: f32) -> egui::Color32 {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    egui::Color32::from_rgb(m(base.r(), to.r()), m(base.g(), to.g()), m(base.b(), to.b()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_goes_from_one_color_to_the_other() {
        let (a, b) = (egui::Color32::from_rgb(0, 100, 200), egui::Color32::from_rgb(200, 100, 0));
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, 0.5), egui::Color32::from_rgb(100, 100, 100));
    }
}
