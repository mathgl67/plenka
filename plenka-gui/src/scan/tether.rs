// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Scan screen with a camera driven by USB (`plenka_roll::camera::drive`): its live
//! view, its exposure and its focus, each picture taken joining the roll.

use super::{Job, ScanScreen};
use crate::app::in_words;
use crate::i18n::tr;
use crate::look;
use crate::widgets::{self, segmented, Segment};
use crate::work::Slot;
use eframe::egui;
use plenka_drivers::ptp::{Choices, Dial};
use plenka_roll::camera::{Do, State, Told};
use std::sync::mpsc::Sender;

/// The steps of the lens' motor the buttons move it by.
const STEPS: [i32; 3] = [1000, 150, 20];
/// The part magnified for a click on the live view: a pixel of the picture is one there.
const ONE_TO_ONE: u32 = 640;

/// A camera being driven.
pub struct Tether {
    ask: Sender<Do>,
    /// Where its live view arrives.
    slot: Slot,
    state: Option<State>,
    texture: Option<egui::TextureHandle>,
    /// How sharp the live view is, evened out, and at best since it was last begun again.
    sharp: f32,
    best: f32,
    magnify: Option<u32>,
    pub positive: bool,
    pub shooting: bool,
    /// What the camera said last that is not usual.
    note: Option<String>,
}

impl Tether {
    pub fn new(ask: Sender<Do>, slot: Slot, positive: bool) -> Tether {
        Tether { ask, slot, state: None, texture: None, sharp: 0.0, best: 0.0, magnify: None, positive, shooting: false, note: None }
    }

    fn ask(&mut self, what: Do) {
        self.note = None;
        // Its end is told by itself.
        let _ = self.ask.send(what);
    }

    fn magnify(&mut self, wide: Option<u32>) {
        (self.magnify, self.sharp, self.best) = (wide, 0.0, 0.0);
        self.ask(Do::Magnify(wide));
    }

    /// The latest live view, if one came since the last time.
    fn follow(&mut self, ctx: &egui::Context) {
        let Some(s) = self.slot.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
        // One of before the magnifier changed says nothing of the sharpness now.
        if self.magnify.is_none() == (s.shown == s.whole) {
            self.sharp = if self.sharp == 0.0 { s.sharpness } else { self.sharp * 0.7 + s.sharpness * 0.3 };
            self.best = self.best.max(self.sharp);
        }
        let image = egui::ColorImage::from_rgb([s.width, s.height], &s.rgb);
        match &mut self.texture {
            Some(t) => t.set(image, egui::TextureOptions::LINEAR),
            None => self.texture = Some(ctx.load_texture("live-view", image, egui::TextureOptions::LINEAR)),
        }
    }
}

/// A dial's name.
fn name(dial: Dial) -> &'static str {
    match dial {
        Dial::Aperture => tr!("Aperture"),
        Dial::Shutter => tr!("Shutter"),
        Dial::Iso => tr!("ISO"),
    }
}

impl ScanScreen {
    /// Whether a camera is driven.
    pub fn driving(&self) -> bool {
        self.camera.tether.is_some()
    }

    /// Release the camera driven.
    pub fn shoot(&mut self) {
        if let Some(t) = self.camera.tether.as_mut().filter(|t| t.state.is_some() && !t.shooting) {
            t.shooting = true;
            t.ask(Do::Shoot);
        }
    }

    pub(super) fn camera_told(&mut self, told: Told) {
        let Some(t) = &mut self.camera.tether else { return };
        match told {
            Told::State(s) => t.state = Some(s),
            Told::Shooting(on) => t.shooting = on,
            Told::AtTheEnd => t.note = Some(tr!("The lens is at the end of its travel").into()),
            Told::Trouble(e) => t.note = Some(in_words(&e)),
            Told::Seen(_) | Told::Taken(_) => {}
        }
    }

    /// The camera's settings, its focus and its release.
    pub(super) fn tether_controls(&mut self, ui: &mut egui::Ui) {
        let taken = if let Some(Job::Watch { taken, now, .. }) = &self.job { Some((*taken, now.is_some())) } else { None };
        let mut stop = false;
        let Some(t) = &mut self.camera.tether else { return };
        t.follow(ui.ctx());
        let Some(state) = t.state.clone() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr!("connecting to the camera"));
            });
            return;
        };
        ui.label(egui::RichText::new(tr!("{}, battery {}", state.model, state.battery)).weak());
        egui::Grid::new("camera-dials").num_columns(2).min_col_width(84.0).show(ui, |ui| {
            for (dial, c) in &state.dials {
                dial_row(ui, t, *dial, c);
            }
        });
        ui.add_space(look::GAP);
        widgets::heading(ui, tr!("Live view"));
        widgets::checkbox(ui, &mut t.positive, tr!("As a positive")).on_hover_text(tr!("The film's picture inverted, to frame it: its colors are not those of the scan"))
            .changed().then(|| t.ask(Do::Positive(t.positive)));
        let mut wide = t.magnify;
        let of = [
            Segment::new(None, tr!("Whole")),
            Segment::new(Some(1920), "3x"),
            Segment::new(Some(960), "6x"),
            Segment::new(Some(ONE_TO_ONE), "1:1").hover(tr!("A pixel of the picture is one of the live view: focus on the film's grain")),
        ];
        if segmented(ui, &mut wide, &of, true) {
            t.magnify(wide);
        }
        ui.add_space(look::GAP);
        widgets::heading(ui, tr!("Focus"));
        ui.horizontal(|ui| {
            for (steps, text) in STEPS.iter().map(|s| -s).zip(["<<<", "<<", "<"]) {
                if ui.button(text).on_hover_text(tr!("Nearer, by {} steps of the lens' motor", -steps)).clicked() {
                    t.ask(Do::Focus(steps));
                }
            }
            for (steps, text) in STEPS.iter().rev().zip([">", ">>", ">>>"]) {
                if ui.button(text).on_hover_text(tr!("Further, by {} steps of the lens' motor", steps)).clicked() {
                    t.ask(Do::Focus(*steps));
                }
            }
            if ui.button(tr!("Auto")).on_hover_text(tr!("The camera focuses by itself")).clicked() {
                t.ask(Do::Autofocus);
            }
        });
        let share = if t.best > 0.0 { t.sharp / t.best } else { 0.0 };
        let bar = ui.add(egui::ProgressBar::new(share).text(tr!("sharpness: {}% of the best seen", (share * 100.0).round())));
        if bar.interact(egui::Sense::click()).on_hover_text(tr!("Move the focus until it is highest. Click: begin again, after the film moved")).clicked() {
            (t.sharp, t.best) = (0.0, 0.0);
        }
        ui.add_space(look::GAP);
        let text = if t.shooting { tr!("Taking the picture…") } else { tr!("Take the picture") };
        let shoot = widgets::primary_button(ui, !t.shooting, text, true).on_hover_text(crate::keymap::hint(tr!("The frame joins the roll, inverted; the camera's own button does the same"), crate::keymap::Act::Scan)).clicked();
        if let Some((n, importing)) = taken {
            ui.horizontal(|ui| {
                if importing {
                    ui.spinner();
                }
                ui.label(match n {
                    0 if importing => tr!("the first picture joins the roll").to_string(),
                    0 => tr!("no picture taken yet").to_string(),
                    1 => tr!("1 picture taken").to_string(),
                    n => tr!("{} pictures taken", n),
                });
            });
        }
        if ui.button(tr!("Disconnect")).on_hover_text(tr!("The camera gets its own settings back; the pictures taken are kept")).clicked() {
            stop = true;
        }
        if let Some(note) = &t.note {
            crate::app::notice::warning(ui, note.clone());
        }
        if stop {
            self.stop();
        }
        if shoot {
            self.shoot();
        }
    }

    /// The live view, in the middle of the window.
    pub(super) fn tether_ui(&mut self, ui: &mut egui::Ui) {
        let Some(t) = &mut self.camera.tether else { return };
        t.follow(ui.ctx());
        let Some(texture) = &t.texture else {
            ui.centered_and_justified(|ui| ui.spinner());
            return;
        };
        let (room, size) = (ui.available_rect_before_wrap(), texture.resolution_vec2());
        let scale = (room.width() / size.x).min(room.height() / size.y);
        let at = egui::Rect::from_center_size(room.center(), size * scale);
        let shown = ui.put(at, egui::Image::new((texture.id(), at.size())).sense(egui::Sense::click())).on_hover_text(tr!("Click: its middle magnified, or the whole picture"));
        if t.shooting {
            ui.put(egui::Rect::from_center_size(at.center(), egui::Vec2::splat(48.0)), egui::Spinner::new().size(48.0));
        }
        if shown.clicked() {
            t.magnify(if t.magnify.is_none() { Some(ONE_TO_ONE) } else { None });
        }
    }
}

fn dial_row(ui: &mut egui::Ui, t: &mut Tether, dial: Dial, c: &Choices) {
    let label = ui.label(name(dial));
    ui.add_enabled_ui(c.free && !t.shooting, |ui| {
        egui::ComboBox::from_id_salt(name(dial)).selected_text(dial.told(c.now)).show_ui(ui, |ui| {
            // Bulb would never end.
            for &v in c.all.iter().filter(|&&v| dial.number(v).is_some()) {
                if ui.selectable_label(v == c.now, dial.told(v)).clicked() && v != c.now {
                    t.ask(Do::Set(dial, v));
                }
            }
        }).response.labelled_by(label.id);
    });
    ui.end_row();
}
