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
