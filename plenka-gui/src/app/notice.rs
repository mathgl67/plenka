// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Errors and warnings drawn so that they are seen: a tinted box with a
//! mark, not only colored text.

use crate::look;
use eframe::egui;

/// An error in a tinted box: the text's response (its accessible name).
pub(crate) fn error(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    let color = ui.visuals().error_fg_color;
    boxed(ui, text.into(), color)
}

/// A warning in a tinted box: the text's response.
pub(crate) fn warning(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    let color = ui.visuals().warn_fg_color;
    boxed(ui, text.into(), color)
}

/// `text` in `color`, after a "!" mark, in a box tinted with it.
fn boxed(ui: &mut egui::Ui, text: String, color: egui::Color32) -> egui::Response {
    egui::Frame::new()
        .fill(color.gamma_multiply(look::TINT))
        .stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.7)))
        .corner_radius(crate::look::CORNER)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                mark(ui, color);
                ui.add(egui::Label::new(egui::RichText::new(text).color(color).strong()).wrap())
            })
            .inner
        })
        .inner
}

/// A disc with "!" in it.
pub(crate) fn mark(ui: &mut egui::Ui, color: egui::Color32) {
    let size = ui.text_style_height(&egui::TextStyle::Body);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let painter = ui.painter();
    painter.circle_filled(rect.center(), size * 0.45, color);
    let ink = if ui.visuals().dark_mode { egui::Color32::BLACK } else { egui::Color32::WHITE };
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, "!", egui::FontId::proportional(size * 0.8), ink);
}
