// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The gear's menu: how the interface looks and works, kept between runs.

use super::{gpu_state_text, App};
use crate::i18n::{self, tr};
use crate::icons::{self, Icon};
use crate::keymap::{self, Act};
use crate::{look, widgets};
use eframe::egui;

/// The interface's sizes, percent.
pub(super) const SIZES: [u16; 5] = [90, 100, 110, 125, 150];

/// The smallest window, points.
pub(crate) const SMALLEST: egui::Vec2 = egui::vec2(960.0, 600.0);

/// The size `by` sizes from `now` (0: 100 %).
pub(super) fn sized(now: u16, by: isize) -> u16 {
    if by == 0 {
        return 100;
    }
    let at = SIZES.iter().position(|s| *s >= now).unwrap_or(SIZES.len() - 1);
    SIZES[at.saturating_add_signed(by).min(SIZES.len() - 1)]
}

impl App {
    /// The interface drawn at the size chosen; the smallest window goes with it.
    pub(super) fn follow_size(&mut self, ctx: &egui::Context) {
        let zoom = self.size as f32 / 100.0;
        if ctx.zoom_factor() != zoom {
            ctx.set_zoom_factor(zoom);
        } else if self.window_for != self.size {
            self.window_for = self.size;
            // Never more than the screen has.
            let room = ctx.input(|i| i.viewport().monitor_size).unwrap_or(egui::Vec2::INFINITY);
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(SMALLEST.min(room * 0.9)));
        }
    }

    pub(super) fn preferences_menu(&mut self, ui: &mut egui::Ui) {
        let button = icons::button(ui, Icon::Gear, tr!("Preferences"), tr!("Preferences: theme, language, size of the interface, graphics card"));
        // Open while several are set.
        egui::Popup::menu(&button).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.strong(tr!("Theme"));
            ui.horizontal(|ui| {
                for (t, name) in [(egui::ThemePreference::System, tr!("As the system")), (egui::ThemePreference::Light, tr!("Light")), (egui::ThemePreference::Dark, tr!("Dark"))] {
                    if ui.radio(self.theme == t, name).clicked() {
                        self.set_theme(ui.ctx(), t);
                    }
                }
            });
            ui.add_space(look::GAP);
            ui.strong(tr!("The interface's language"));
            ui.horizontal(|ui| {
                let now = i18n::lang();
                for &(l, name) in i18n::LANGS {
                    if ui.radio(now == l, name).clicked() {
                        i18n::set(l);
                        self.lang = Some(l);
                    }
                }
            });
            ui.add_space(look::GAP);
            ui.strong(tr!("The interface's size")).on_hover_text(keymap::hints(tr!("Of its texts and its buttons"), &[Act::InterfaceLarger, Act::InterfaceSmaller, Act::InterfaceNormal]));
            let sizes = SIZES.map(|s| widgets::Segment::new(s, format!("{s} %")));
            ui.horizontal(|ui| widgets::segmented(ui, &mut self.size, &sizes, false));
            ui.add_space(look::GAP);
            self.gpu_choice(ui);
            ui.add_space(look::GAP);
            if plenka_roll::notify::CAN {
                ui.strong(tr!("Notifications"));
                self.notify_choice(ui);
                ui.add_space(look::GAP);
            }
            ui.strong(tr!("Performance"));
            self.keep_statistics(ui);
            ui.add_space(look::GAP);
            ui.strong(tr!("Keyboard"));
            if ui.button(tr!("Change the keys…")).on_hover_text(keymap::hint(tr!("What each key does, and to change it"), Act::Help)).clicked() {
                self.help = true;
                ui.close();
            }
        });
    }

    /// Graphics acceleration: Auto or Off, and where the work runs.
    fn gpu_choice(&mut self, ui: &mut egui::Ui) {
        use crate::accel::State;
        let state = crate::accel::state();
        ui.strong(tr!("Graphics acceleration"));
        let fixed = matches!(state, State::NotBuilt | State::OffByEnvironment);
        ui.horizontal(|ui| {
            for (off, name) in [(false, tr!("Auto")), (true, tr!("Off"))] {
                let hover = if off { tr!("The processor does all the work") } else { tr!("The frame view's slow filters (deblur, grain, sharpening) on the graphics card, if there is one; the export stays on the processor") };
                if ui.add_enabled(!fixed, egui::RadioButton::new(self.gpu_off == off, name)).on_hover_text(hover).clicked() {
                    self.gpu_off = off;
                    crate::accel::allow(!off);
                }
            }
        });
        ui.weak(gpu_state_text(&state));
    }

    pub(super) fn set_theme(&mut self, ctx: &egui::Context, theme: egui::ThemePreference) {
        self.theme = theme;
        ctx.set_theme(theme);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_a_step_at_a_time() {
        assert_eq!((sized(100, 1), sized(100, -1), sized(125, 0)), (110, 90, 100));
        assert_eq!((sized(150, 1), sized(90, -1)), (150, 90));
        // One that is no longer offered.
        assert_eq!((sized(120, 0), sized(120, -1)), (100, 110));
    }
}
