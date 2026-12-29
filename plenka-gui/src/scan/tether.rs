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
use plenka_roll::camera::{Do, Found, Levels, State, Told, Verdict, STOPS, WELL};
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
    focus: Focus,
    /// How the last picture was exposed.
    levels: Option<Levels>,
    magnify: Option<u32>,
    pub positive: bool,
    pub shooting: bool,
    /// What the camera said last that is not usual.
    note: Option<String>,
}

/// What is known of the focus.
#[derive(Clone, Copy, PartialEq)]
enum Focus {
    /// Never searched, or the lens moved since.
    Unknown,
    Searching,
    /// Searched, the lens left at its best; the sharpness then, once it is seen, with how many views.
    Sharp(f32, u32),
    /// The picture is no longer the one it was searched on.
    Changed,
    Nothing,
    Lost,
}

/// The live view's sharpness is even after so many views; it has changed from this share.
const EVEN: u32 = 15;
const CHANGED: f32 = 0.08;

impl Tether {
    pub fn new(ask: Sender<Do>, slot: Slot, positive: bool) -> Tether {
        Tether { ask, slot, state: None, texture: None, sharp: 0.0, best: 0.0, focus: Focus::Unknown, levels: None, magnify: None, positive, shooting: false, note: None }
    }

    fn ask(&mut self, what: Do) {
        self.note = None;
        // Its end is told by itself.
        let _ = self.ask.send(what);
    }

    fn magnify(&mut self, wide: Option<u32>) {
        (self.magnify, self.sharp, self.best) = (wide, 0.0, 0.0);
        if let Focus::Sharp(..) = self.focus {
            self.focus = Focus::Sharp(0.0, 0);
        }
        self.ask(Do::Magnify(wide));
    }

    /// The latest live view, if one came since the last time.
    fn follow(&mut self, ctx: &egui::Context) {
        let Some(s) = self.slot.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
        // One of before the magnifier changed says nothing of the sharpness now.
        if self.magnify.is_none() == (s.shown == s.whole) {
            self.sharp = if self.sharp == 0.0 { s.sharpness } else { self.sharp * 0.7 + s.sharpness * 0.3 };
            self.best = self.best.max(self.sharp);
            self.focus = match self.focus {
                Focus::Sharp(_, n) if n < EVEN => Focus::Sharp(self.sharp, n + 1),
                Focus::Sharp(then, _) if (self.sharp / then.max(1e-6) - 1.0).abs() > CHANGED => Focus::Changed,
                same => same,
            };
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

    /// What the camera driven has `dial` on, for the tests.
    #[cfg(test)]
    pub fn dial(&self, dial: Dial) -> Option<u32> {
        self.camera.tether.as_ref()?.state.as_ref()?.dials.iter().find(|(d, _)| *d == dial).map(|(_, c)| c.now)
    }

    /// Whether a picture asked of the camera has not come yet, for the tests.
    #[cfg(test)]
    pub fn shooting(&self) -> bool {
        self.camera.tether.as_ref().is_some_and(|t| t.shooting)
    }

    /// Release the camera driven.
    pub fn shoot(&mut self) {
        self.release(Do::Shoot);
    }

    fn release(&mut self, what: Do) {
        if let Some(t) = self.camera.tether.as_mut().filter(|t| t.state.is_some() && !t.shooting && t.focus != Focus::Searching) {
            t.shooting = true;
            t.ask(what);
        }
    }

    pub fn camera_told(&mut self, told: Told) {
        let Some(t) = &mut self.camera.tether else { return };
        match told {
            Told::State(s) => t.state = Some(s),
            Told::Shooting(on) => t.shooting = on,
            Told::Levels(l) => t.levels = Some(l),
            Told::Searching => t.focus = Focus::Searching,
            Told::Searched(found) => {
                (t.sharp, t.best) = (0.0, 0.0);
                t.focus = match found {
                    Found::Sharp => Focus::Sharp(0.0, 0),
                    Found::Nothing => Focus::Nothing,
                    Found::Lost => Focus::Lost,
                    Found::Stopped => Focus::Unknown,
                };
            }
            Told::AtTheEnd => t.note = Some(tr!("The lens is at the end of its travel").into()),
            Told::Trouble(e) => t.note = Some(in_words(&e)),
            Told::Seen(_) | Told::Taken(_) => {}
        }
    }

    /// The camera's settings, its focus and its release.
    pub(super) fn tether_controls(&mut self, ui: &mut egui::Ui) {
        let taken = if let Some(Job::Watch { taken, now, .. }) = &self.job { Some((*taken, now.is_some())) } else { None };
        let (mut stop, mut test) = (false, false);
        let Some(t) = &mut self.camera.tether else { return };
        t.follow(ui.ctx());
        let Some(state) = t.state.clone() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr!("connecting to the camera"));
            });
            return;
        };
        // Some do not tell it.
        let told = if state.battery.is_empty() { state.model.clone() } else { tr!("{}, battery {}", state.model, state.battery).to_string() };
        ui.label(egui::RichText::new(told).weak());
        egui::Grid::new("camera-dials").num_columns(2).min_col_width(84.0).show(ui, |ui| {
            for (dial, c) in &state.dials {
                dial_row(ui, t, *dial, c);
            }
        });
        ui.add_space(look::GAP);
        widgets::heading(ui, tr!("Exposure"));
        exposure(ui, t, &state);
        let free = !t.shooting && t.focus != Focus::Searching;
        if ui.add_enabled(free, egui::Button::new(tr!("Test the exposure"))).on_hover_text(tr!("A picture is taken and measured, then dropped: it does not join the roll")).clicked() {
            test = true;
        }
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
        focus(ui, t);
        ui.add_enabled_ui(free, |ui| ui.horizontal(|ui| {
            if ui.button(tr!("Focus")).on_hover_text(tr!("The lens is moved to both sides of the sharpest place, then left there: on the film's grain, in the middle of the picture. About 20 seconds")).clicked() {
                t.focus = Focus::Searching;
                t.ask(Do::Search);
            }
            let nearer = STEPS.iter().map(|s| -s).zip(["<<<", "<<", "<"]);
            for (steps, text) in nearer.chain(STEPS.iter().rev().copied().zip([">", ">>", ">>>"])) {
                let hover = if steps < 0 { tr!("Nearer, by {} steps of the lens' motor", -steps) } else { tr!("Further, by {} steps of the lens' motor", steps) };
                if ui.button(text).on_hover_text(hover).clicked() {
                    t.focus = Focus::Unknown;
                    t.ask(Do::Focus(steps));
                }
            }
        }));
        let share = if t.best > 0.0 { t.sharp / t.best } else { 0.0 };
        let bar = ui.add(egui::ProgressBar::new(share).text(tr!("sharpness")));
        if bar.interact(egui::Sense::click()).on_hover_text(tr!("To focus by hand, with the arrows or the lens' ring: go past the highest, then come back to it. Click: begin again")).clicked() {
            (t.sharp, t.best) = (0.0, 0.0);
        }
        ui.add_space(look::GAP);
        let text = if t.shooting { tr!("Taking the picture…") } else { tr!("Take the picture") };
        let shoot = widgets::primary_button(ui, free, text, true).on_hover_text(crate::keymap::hint(tr!("The frame joins the roll, inverted; the camera's own button does the same"), crate::keymap::Act::Scan)).clicked();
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
        if test {
            self.release(Do::Test);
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

/// Whether the film is sharp, in words.
fn focus(ui: &mut egui::Ui, t: &Tether) {
    match t.focus {
        Focus::Searching => drop(ui.horizontal(|ui| {
            ui.spinner();
            ui.label(tr!("focusing: do not touch the stand"));
        })),
        Focus::Sharp(..) => drop(ui.strong(tr!("Sharp"))),
        Focus::Unknown => drop(ui.label(egui::RichText::new(tr!("Not checked: press Focus")).weak())),
        Focus::Changed => drop(ui.label(egui::RichText::new(tr!("The picture changed: press Focus to check")).weak())),
        Focus::Nothing => drop(crate::app::notice::warning(ui, tr!("Nothing to focus on in the middle: put a detail of the film there"))),
        Focus::Lost => drop(crate::app::notice::warning(ui, tr!("Not sharp: the search failed, try again"))),
    }
}

/// How the last picture was exposed, or would be with the settings changed since.
fn exposure(ui: &mut egui::Ui, t: &mut Tether, state: &State) {
    let Some(l) = &t.levels else {
        ui.label(egui::RichText::new(tr!("Not measured yet: the live view does not show it")).weak());
        return;
    };
    let shift = l.shift(state);
    spread(ui, l, shift);
    let stops = |v: f32| format!("{v:.1}");
    match l.verdict(shift) {
        Verdict::Right => drop(ui.strong(tr!("Well exposed"))),
        Verdict::Under(by) => drop(crate::app::notice::warning(ui, tr!("Underexposed by {} EV", stops(by)))),
        Verdict::Over(by) => drop(crate::app::notice::warning(ui, tr!("Overexposed by {} EV", stops(by)))),
        Verdict::Burnt => drop(crate::app::notice::warning(ui, tr!("Overexposed: the film's clearest parts are lost"))),
        Verdict::Unknown => drop(ui.label(tr!("It was overexposed: test the new settings"))),
    }
    if let Some(v) = l.better(state)
        && ui.add_enabled(!t.shooting && t.focus != Focus::Searching, egui::Button::new(tr!("Set the shutter to {}", Dial::Shutter.told(v)))).clicked()
    {
        t.ask(Do::Set(Dial::Shutter, v));
    }
}

/// The light of the last picture, `shift` stops brighter, up to the sensor's most on the
/// right; where the clearest parts are to be is lit.
fn spread(ui: &mut egui::Ui, l: &Levels, shift: f32) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 56.0), egui::Sense::hover());
    let (v, painter) = (ui.visuals(), ui.painter_at(rect));
    painter.rect_filled(rect, look::CORNER, v.extreme_bg_color);
    let at = |stops: f32| rect.right() + rect.width() * stops / STOPS as f32;
    painter.rect_filled(egui::Rect::from_x_y_ranges(at(WELL[0])..=at(WELL[1]), rect.y_range()), 0.0, look::accent(v.dark_mode).0.gamma_multiply(0.35));
    for s in 1..STOPS {
        painter.vline(at(-(s as f32)), rect.y_range(), egui::Stroke::new(1.0, v.weak_text_color().gamma_multiply(0.2)));
    }
    for (n, color) in l.spread.iter().zip(look::channels(v.dark_mode)) {
        let part = STOPS as f32 / n.len().max(1) as f32;
        // The square root: the little there is of the clearest is seen too. Past the most, it is lost.
        let line = n.iter().enumerate().map(|(k, y)| egui::pos2(at(((k as f32 + 0.5) * part - STOPS as f32 + shift).min(0.0)), rect.bottom() - 1.0 - y.sqrt() * (rect.height() - 6.0))).collect();
        painter.add(egui::Shape::line(line, egui::Stroke::new(1.5, color)));
    }
    resp.on_hover_text(tr!("The raw values of the last picture, a line each stop, up to the sensor's most on the right. The film's clearest parts are to end in the lit band. It moves with the settings: what a picture would give now"));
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
