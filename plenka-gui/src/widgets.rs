// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The interface's own widgets, drawn alike everywhere: a segmented
//! choice, a colored band, a section's title, the accent button, small
//! painted icons (egui's fonts have few symbols).

use eframe::egui;

/// One choice of a [`segmented`] control: its value, text, hover text, and
/// whether it can be chosen.
pub struct Segment<'a, T> {
    pub value: T,
    pub text: String,
    pub hover: Option<&'a str>,
    pub enabled: bool,
}

impl<'a, T> Segment<'a, T> {
    pub fn new(value: T, text: impl Into<String>) -> Segment<'a, T> {
        Segment { value, text: text.into(), hover: None, enabled: true }
    }
    pub fn hover(mut self, hover: &'a str) -> Segment<'a, T> {
        self.hover = Some(hover);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Segment<'a, T> {
        self.enabled = enabled;
        self
    }
}

/// Choices side by side in one rounded box, the chosen one filled with the
/// accent; `full`: as wide as the space left, the choices sharing it. True
/// when another choice was clicked.
pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, segments: &[Segment<'_, T>], full: bool) -> bool {
    let mut changed = false;
    let fill = ui.visuals().extreme_bg_color;
    egui::Frame::new().fill(fill).corner_radius(6).inner_margin(2).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.horizontal(|ui| {
            let n = segments.len().max(1) as f32;
            let width = if full { ((ui.available_width() - 2.0 * (n - 1.0)) / n).max(0.0) } else { 0.0 };
            for s in segments {
                let on = *value == s.value;
                let mut b = egui::Button::selectable(on, &s.text).corner_radius(4);
                if full {
                    b = b.min_size(egui::vec2(width, 0.0));
                }
                let mut r = ui.add_enabled(s.enabled, b);
                if let Some(h) = s.hover {
                    r = r.on_hover_text(h);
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

/// A band across the panel: `text` on `fill`, in `color`.
pub fn band(ui: &mut egui::Ui, fill: egui::Color32, color: egui::Color32, text: impl Into<egui::WidgetText>) -> egui::Response {
    egui::Frame::new()
        .fill(fill)
        .corner_radius(4)
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.visuals_mut().override_text_color = Some(color);
            ui.add(egui::Label::new(text).wrap())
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
    let resp = ui.interact(r, resp.id.with("reset"), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::tr!("reset {}", title)));
    reset_icon(ui.painter(), r, ui.style().interact(&resp).fg_stroke.color);
    resp.on_hover_text(hover).clicked()
}

/// A round arrow turning back, in `rect`: what a reset looks like.
pub fn reset_icon(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let (c, r) = (rect.center(), rect.width().min(rect.height()) * 0.3);
    let at = |a: f32| c + egui::vec2(a.cos(), a.sin()) * r;
    // From the upper right, round the bottom, to the upper left: the gap
    // at the top, the head at the start, pointing back up.
    let (from, to) = (-60f32.to_radians(), 210f32.to_radians());
    let line: Vec<egui::Pos2> = (0..=24).map(|k| at(from + (to - from) * k as f32 / 24.0)).collect();
    let stroke = egui::Stroke::new(1.5, color);
    painter.add(egui::Shape::line(line, stroke));
    // The line leaves its start along `along`: the head points the other way.
    let tip = at(from);
    let along = egui::vec2(-from.sin(), from.cos());
    let out = egui::vec2(from.cos(), from.sin());
    let head = vec![tip - along * 3.5, tip + out * 3.0, tip - out * 3.0];
    painter.add(egui::Shape::convex_polygon(head, color, egui::Stroke::NONE));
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
    let mut b = egui::Button::new(egui::RichText::new(text).color(if enabled { color } else { ui.visuals().weak_text_color() })).corner_radius(4);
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
    let v = ui.visuals();
    (v.selection.bg_fill, v.selection.stroke.color)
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
