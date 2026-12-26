// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A question asked over the window, alike everywhere: the answer that loses
//! nothing first and with the keyboard's focus (Enter gives it), what removes
//! or loses something apart, in the color of the errors.

use crate::look;
use eframe::egui;

/// The questions' width, points.
const WIDTH: f32 = 420.0;
/// The room before an answer that removes something, points.
const APART: f32 = 24.0;

/// An answer that can be given.
#[derive(Clone, Copy)]
pub struct Answer<'a, T> {
    value: T,
    text: &'a str,
    /// It removes or loses something.
    danger: bool,
}

/// An answer that loses nothing.
pub fn safe<T>(value: T, text: &str) -> Answer<'_, T> {
    Answer { value, text, danger: false }
}

/// An answer that removes or loses something.
pub fn danger<T>(value: T, text: &str) -> Answer<'_, T> {
    Answer { value, text, danger: true }
}

/// Ask `title`, `body` under it: the answer given, if one is. The first
/// safe one of `answers` has the focus until Tab moves it; Escape, or a click beside
/// the question, gives `no`.
pub fn ask<T: Copy>(ctx: &egui::Context, id: &str, title: &str, body: impl FnOnce(&mut egui::Ui), answers: &[Answer<'_, T>], no: T) -> Option<T> {
    let mut given = None;
    let modal = egui::Modal::new(egui::Id::unique(id)).show(ctx, |ui| {
        ui.set_max_width(WIDTH);
        ui.heading(title);
        body(ui);
        ui.add_space(look::GAP);
        ui.horizontal(|ui| {
            let mut mine = Vec::new();
            for a in answers {
                let r = if a.danger {
                    ui.add_space(APART);
                    let color = ui.visuals().error_fg_color;
                    ui.add(egui::Button::new(egui::RichText::new(a.text).color(color)).fill(color.gamma_multiply(look::TINT)).stroke(egui::Stroke::new(1.0, color)))
                } else {
                    ui.button(a.text)
                };
                if r.clicked() {
                    given = Some(a.value);
                }
                mine.push((r, a.danger));
            }
            // The keyboard is the question's: not left to what is behind,
            // nor lost by a click on the text.
            if !mine.iter().any(|(r, _)| r.has_focus())
                && let Some((first, _)) = mine.iter().find(|(_, danger)| !danger)
            {
                first.request_focus();
            }
        });
    });
    given.or(modal.should_close().then_some(no))
}
