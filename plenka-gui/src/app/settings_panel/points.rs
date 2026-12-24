// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The black and white points' widget: auto, their densities, Pick.

use crate::look;
use super::*;

/// The range of a black (`end` 0) or white (1) point's slider, density.
pub(super) fn point_range(end: usize) -> RangeInclusive<f32> {
    if end == 0 { 0.0..=1.5 } else { 0.0..=3.5 }
}

/// A point's step for the keys and the wheel, density.
pub(super) const POINT_STEP: f32 = 0.01;

pub(super) fn mean(v: &[f32]) -> f32 {
    v.iter().sum::<f32>() / v.len().max(1) as f32
}

/// Densities `v` each moved by `by`, within what a point takes.
pub(super) fn shifted(v: &[f32], by: f32) -> Vec<f32> {
    v.iter().map(|x| (x + by).clamp(0.0, 4.0)).collect()
}

/// Densities as the setting has them: one, or r,g,b, to the thousandth.
pub(in crate::app) fn point_value(v: &[f32]) -> toml::Value {
    toml::Value::String(v.iter().map(|x| format!("{}", (x * 1000.0).round() / 1000.0)).collect::<Vec<_>>().join(","))
}

impl App {
    /// The black (`end` 0) or white (1) point's widget: their mean on a
    /// slider; auto (the roll's alone: a frame's is its own or the roll's)
    /// and Pick; each channel's density (color).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn point_widget(&mut self, ui: &mut egui::Ui, c: &Control, end: usize, set: Option<Vec<f32>>, frame: Option<u32>, label: egui::Id, out: &mut Option<Option<toml::Value>>) {
        let mut v = self.point_now(end, set.as_deref(), frame);
        let mut moved = false;
        let measured = set.is_none() && frame.is_none();
        // One slider for all channels: their mean, each moved alike.
        let before = mean(&v);
        let mut m = before;
        let r = ui.scope(|ui| {
            if measured {
                weak(ui);
            }
            pointer_slider(ui, slider(&mut m, point_range(end)).step_by(POINT_STEP as f64).fixed_decimals(3), label).on_hover_text(t(c.hint))
        });
        if r.inner.double_clicked() {
            *out = Some(None);
            return;
        }
        if r.inner.changed() {
            v = shifted(&v, m - before);
            moved = true;
        }
        ui.horizontal(|ui| {
            if frame.is_none() {
                let mut auto = set.is_none();
                if crate::widgets::checkbox(ui, &mut auto, tr!("auto")).on_hover_text(t(c.hint)).changed() {
                    *out = Some((!auto).then(|| point_value(&v)));
                }
            }
            let busy = self.frames.iter().all(|f| f.proxy.is_none()) || self.work.analysis.is_none();
            let hint = keymap::hint(if end == 0 { tr!("Click in the frame view what should be black") } else { tr!("Click in the frame view what should be white") }, Act::Pipette);
            if ui.add_enabled(!busy, egui::Button::new(tr!("Pick"))).on_hover_text(hint).clicked() {
                self.start_pick(end, frame);
            }
        });
        // Each channel's, once set: automatic, the slider says enough.
        if v.len() == 3 && set.is_some() {
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.x = 0.0;
                ui.spacing_mut().item_spacing.x = 3.0;
                // Each channel's letter in its color, then its density.
                let colors = look::channels(ui.visuals().dark_mode);
                for (k, x) in v.iter_mut().enumerate() {
                    ui.label(egui::RichText::new(CHANNELS[k]).color(colors[k]).small());
                    let d = egui::DragValue::new(x).range(0.0..=4.0).speed(0.002).fixed_decimals(3);
                    moved |= ui.add(d).labelled_by(label).on_hover_text(t(c.hint)).changed();
                    ui.add_space(look::TIGHT);
                }
            });
        }
        if moved {
            *out = Some(Some(point_value(&v)));
        }
    }

    /// The values of the black (`end` 0) or white (1) point of the roll or
    /// of frame `frame`: those set, else the analysis' (a channel each).
    pub(super) fn point_now(&self, end: usize, set: Option<&[f32]>, frame: Option<u32>) -> Vec<f32> {
        let an = self.work.analysis.as_ref();
        let channels = an.map_or(if self.film().color == Some(false) { 1 } else { 3 }, |a| a.analysis.bases.len());
        if let Some(v) = set {
            return (0..channels).map(|c| v.get(c).or(v.first()).copied().unwrap_or(0.0)).collect();
        }
        let i = frame.and_then(|n| self.frames.iter().position(|f| f.number == n));
        let ends = an.map(|a| match i {
            Some(i) => a.of_frame(self.item_of(i)).ends.clone(),
            None => a.analysis.ends.clone(),
        });
        match ends {
            Some(e) => e.iter().map(|e| if end == 0 { e.0 } else { e.1 }).collect(),
            None => vec![if end == 0 { 0.1 } else { 1.2 }; channels],
        }
    }
}
