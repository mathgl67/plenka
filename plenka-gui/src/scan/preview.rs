// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The holder's preview on the Scan screen: seen turned, its frames moved, resized, drawn and
//! removed.

use super::{Job, ScanScreen};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::keymap::{self, Act};
use crate::look::over;
use crate::rects::{canvas, shown_size, to_scan, to_shown, turned_image, zoom_label, Placed};
use eframe::egui;
use plenka_roll::settings::AreaMm;
use std::time::Instant;

impl ScanScreen {
    pub(super) fn remove(&mut self, i: usize) {
        self.areas.remove(i);
        self.selected = None;
        self.editor.drop_drag();
    }

    /// Show the preview turned a quarter more, right (1) or left (-1). Only
    /// what is seen: the frames are scanned as before.
    pub fn turn(&mut self, quarters: i32) {
        // A drag under way is in the axes shown.
        let Some(shown) = self.shown.as_ref().filter(|_| !self.editor.dragging()) else { return };
        let size = shown.texture.resolution_vec2();
        for _ in 0..quarters.rem_euclid(4) {
            self.zoom.turn(if self.turned.quarters % 2 == 1 { size.yx() } else { size });
            self.turned.quarters = (self.turned.quarters + 1) % 4;
        }
    }

    /// The buttons that turn the preview.
    pub(super) fn turn_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(tr!("Turn the preview"));
            for (icon, name, act, quarters) in [(Icon::TurnLeft, tr!("Turn left"), Act::TurnLeft, -1), (Icon::TurnRight, tr!("Turn right"), Act::TurnRight, 1)] {
                let hover = keymap::hint(tr!("{}: on the screen only, the scans stay as they are", name), act);
                if icons::button(ui, icon, name, &hover).clicked() {
                    self.turn(quarters);
                }
            }
        });
    }

    /// The holder's preview with the frames on it, to edit.
    pub fn preview_ui(&mut self, ui: &mut egui::Ui) {
        if self.camera.chosen {
            self.camera_ui(ui);
            return;
        }
        let Some(shown) = &self.shown else {
            if let Some(Job::Preview { since, percent }) = self.job {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.4);
                    ui.add(egui::Spinner::new().size(32.0));
                    ui.add_space(crate::look::GAP);
                    ui.label(previewing(since, percent));
                });
            } else {
                ui.centered_and_justified(|ui| ui.label(tr!("Preview the holder to find the frames.")));
            }
            return;
        };
        let stale = self.stale();
        let (held_mm, turned) = (shown.size_mm, self.turned);
        let size = shown.texture.resolution_vec2();
        let size = if turned.quarters % 2 == 1 { size.yx() } else { size };
        let texture = shown.texture.id();
        // An outdated preview is looked at, not edited; a drawing by its ticks.
        let idle = !self.busy() && !stale && !self.drawn();
        let (area, img, scale, resp) = canvas(ui, &mut self.zoom, size, None, (crate::rects::SCAN_FILL, None), &|_, _, _| idle);
        let painter = ui.painter_at(area);
        painter.add(turned_image(texture, img, turned, egui::Color32::from_gray(if stale { 90 } else { 255 })));
        // The frames as they are seen, edited there.
        let size_mm = shown_size(turned, held_mm);
        let seen: Vec<AreaMm> = self.areas.iter().map(|&a| to_shown(a, turned, held_mm)).collect();
        let mut areas = seen.clone();
        let at = Placed { img, size_mm };
        #[cfg(test)]
        {
            self.on_screen = Some(img);
        }
        if !idle {
            // A job began: its end changes the frames.
            self.editor.drop_drag();
        } else {
            self.editor.edit(ui, &resp, &at, &mut areas, &mut self.selected);
        }
        let keys = idle && !ui.ctx().egui_wants_keyboard_input();
        // The arrows move the selected frame, as it is seen: 0.1 mm, 1 mm
        // with Shift.
        if keys && let Some(i) = self.selected.filter(|&i| i < areas.len()) {
            let (dx, dy) = ui.input_mut(|inp| {
                let mm = if inp.modifiers.shift { 1.0 } else { 0.1 };
                let mut n = |k| inp.count_and_consume_key(egui::Modifiers::NONE, k) as f64 * mm;
                (n(egui::Key::ArrowRight) - n(egui::Key::ArrowLeft), n(egui::Key::ArrowDown) - n(egui::Key::ArrowUp))
            });
            if dx != 0.0 || dy != 0.0 {
                areas[i] = crate::rects::moved(areas[i], (dx, dy), size_mm);
            }
        }
        // Back in the scanner's axes, those changed alone: the others stay as
        // detection gave them, to the bit (`doubts`).
        self.areas.resize(areas.len(), (0.0, 0.0, 0.0, 0.0));
        for (i, a) in areas.iter().enumerate().filter(|&(i, a)| seen.get(i) != Some(a)) {
            // (within the holder, whatever the rounding)
            self.areas[i] = crate::rects::moved(to_scan(*a, turned, held_mm), (0.0, 0.0), held_mm);
        }
        if keys
            && keymap::pressed(ui.ctx(), Act::RemoveArea, keymap::place::SCAN)
            && let Some(i) = self.selected.filter(|&i| i < areas.len())
        {
            self.remove(i);
            areas.remove(i);
        }
        let first = self.batch().map_or(1, |b| b.1);
        let scanning = match self.job {
            Some(Job::Frames { at, .. }) => Some(at),
            _ => None,
        };
        let doubts = self.doubts();
        for (i, a) in areas.iter().enumerate() {
            let r = at.on_screen(a);
            // Amber, what is selected, as on the sheet.
            let (color, width) = if self.selected == Some(i) || scanning == Some(i) {
                (over::RING, 2.5)
            } else {
                (egui::Color32::from_rgb(80, 200, 255), 1.5)
            };
            let color = if stale { color.gamma_multiply(0.4) } else { color };
            let unsure = if doubts.iter().any(|d| d.0 == i) { " ?" } else { "" };
            painter.rect_stroke(r, 0.0, egui::Stroke::new(width + over::HALO, over::SHADOW), egui::StrokeKind::Middle);
            painter.rect_stroke(r, 0.0, egui::Stroke::new(width, color), egui::StrokeKind::Middle);
            let galley = painter.layout_no_wrap(format!("{}{unsure}", first as usize + i), egui::FontId::proportional(crate::look::TEXT), egui::Color32::BLACK);
            let at = r.left_top() + egui::vec2(3.0, 3.0);
            painter.rect_filled(egui::Rect::from_min_size(at - egui::vec2(2.0, 1.0), galley.size() + egui::vec2(4.0, 2.0)), 2.0, color);
            painter.galley(at, galley, egui::Color32::BLACK);
        }
        if stale {
            let galley = painter.layout_no_wrap(tr!("Out of date: preview again").to_string(), egui::FontId::proportional(crate::look::TEXT), over::TEXT);
            let r = egui::Rect::from_center_size(area.center(), galley.size() + egui::vec2(24.0, 12.0));
            painter.rect_filled(r, crate::look::CORNER, over::PATCH);
            painter.galley(r.min + egui::vec2(12.0, 6.0), galley, over::TEXT);
        }
        zoom_label(&painter, area, scale);
    }
}

/// The holder of `size_mm` with its pictures' windows, for one not previewed.
pub(super) fn drawing(windows: &[AreaMm], size_mm: (f64, f64)) -> egui::ColorImage {
    /// Pixels in a mm.
    const FINE: f64 = 4.0;
    let size = [size_mm.0, size_mm.1].map(|v| (v * FINE).round() as usize);
    let mut pixels = vec![egui::Color32::from_gray(20); size[0] * size[1]];
    for &(l, t, w, h) in windows {
        let [x0, x1, y0, y1] = [l + 0.5, l + w - 0.5, t + 0.5, t + h - 0.5].map(|v| (v * FINE).round() as usize);
        for row in pixels.chunks_mut(size[0]).take(y1).skip(y0) {
            row[x0..x1].fill(egui::Color32::from_gray(70));
        }
    }
    egui::ColorImage::new(size, pixels)
}

/// What the preview is doing, and for how long.
pub(super) fn previewing(since: Instant, percent: Option<f64>) -> String {
    let s = since.elapsed().as_secs();
    let doing = match percent {
        None => tr!("the scanner gets ready").to_string(),
        Some(p) if p < 100.0 => tr!("scanning the holder, {} %", format!("{p:.0}")),
        Some(_) => tr!("finding the frames").to_string(),
    };
    format!("{doing} ({}:{:02})", s / 60, s % 60)
}
