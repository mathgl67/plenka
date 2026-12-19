// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Settings tab: the roll's settings, the selected frame's, the
//! export's (all written to `plenka.toml`).
//!
//! Every conversion option of `plenka convert` that changes a positive has a
//! control here ([`CONTROLS`], the export's by hand), except the paths
//! given for one run (`--contact`, `--roll`, `--settings`).

use crate::i18n::{t, tr};
use super::{keys, round, slider, value_text, App, Target};
use eframe::egui;
use plenka_roll::convert;
use plenka_roll::settings::{self, ColorSpaceArg, ConvertArgs, OutFormat};
use plenka_roll::settings_file::{FILM, FRAME_SIZE, PER_FRAME};
use std::ops::RangeInclusive;

/// How a setting is edited.
enum Kind {
    /// A number in a range, its step for the keys and the wheel, its value
    /// in the resolved settings.
    Number(RangeInclusive<f32>, f32, fn(&ConvertArgs) -> f32),
    /// On or off.
    Switch(fn(&ConvertArgs) -> bool),
    /// One of these texts; the second is the default.
    Choice(fn() -> Vec<&'static str>, &'static str),
    /// r,g,b, each in the range.
    Rgb(RangeInclusive<f32>, fn(&ConvertArgs) -> Option<[f32; 3]>),
    /// Text checked by the option's parser; a hint shown when empty.
    Text(fn(&str) -> Result<(), String>, &'static str),
}

/// When a setting is shown.
#[derive(Clone, Copy, PartialEq)]
enum When {
    Always,
    /// Color film.
    Color,
    /// B&W film.
    Gray,
    /// Scans with an infrared pass.
    Infrared,
    /// Negatives: slides are not analysed.
    Negative,
    ColorNegative,
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Tone,
    Color,
    Geometry,
    Sharpness,
    Cleaning,
    Advanced,
}

const GROUPS: &[(Group, &str)] = &[(Group::Tone, "Tone"), (Group::Color, "Color"), (Group::Geometry, "Geometry"), (Group::Sharpness, "Sharpness"), (Group::Cleaning, "Cleaning")];

/// A setting: its option, label, help, place and how it is edited.
struct Control {
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    group: Group,
    when: When,
    kind: Kind,
}

const fn control(key: &'static str, label: &'static str, group: Group, when: When, kind: Kind, hint: &'static str) -> Control {
    Control { key, label, hint, group, when, kind }
}

use Group as G;
use Kind as K;
use When as W;

fn rotations() -> Vec<&'static str> {
    vec!["auto", "0", "90", "180", "270"]
}
fn auto_none() -> Vec<&'static str> {
    vec!["auto", "none"]
}
fn films() -> Vec<&'static str> {
    vec!["negative", "slide"]
}
fn frame_sizes() -> Vec<&'static str> {
    std::iter::once("auto").chain(filmscan::frames::FRAME_SIZES.iter().map(|f| f.0)).collect()
}
fn black(s: &str) -> Result<(), String> {
    settings::parse_black(s).map(|_| ())
}
fn base(s: &str) -> Result<(), String> {
    settings::parse_base(s).map(|_| ())
}

/// The settings with a control, in their order on the panel.
const CONTROLS: &[Control] = &[
    control("contrast", "Contrast", G::Tone, W::Always, K::Number(-1.0..=1.0, 0.02, |a| a.contrast), "Contrast around middle grey, on the luminance (hues stay)"),
    control("local", "Local tone", G::Tone, W::Always, K::Number(0.0..=1.0, 0.02, |a| a.local), "Dodge and burn: large bright and dark areas towards middle grey, the detail kept"),
    control("clarity", "Clarity", G::Tone, W::Always, K::Number(0.0..=1.0, 0.02, |a| a.clarity), "Local contrast: mid-scale texture brought out, no halos, grain left alone"),
    control("shoulder", "Shoulder", G::Tone, W::Always, K::Number(0.0..=1.0, 0.02, |a| a.shoulder), "Highlights above this knee roll off to white instead of clipping; 1: off"),
    control("saturation", "Saturation", G::Color, W::Color, K::Number(-1.0..=1.0, 0.02, |a| a.saturation), "-1: gray, 1: colors twice as far from gray"),
    control("balance", "Balance", G::Color, W::Color, K::Rgb(-1.0..=1.0, |a| a.balance), "Stops per channel on top of the automatic balance: +R warms, -G removes green"),
    control("rotate", "Rotate", G::Geometry, W::Always, K::Choice(rotations, "auto"), "auto: the roll's vote, a frame turned on its own only on a strong cue"),
    control("mirror", "Mirror", G::Geometry, W::Always, K::Switch(|a| a.mirror), "Left-right, before rotating (film scanned emulsion side up)"),
    control("crop", "Crop", G::Geometry, W::Always, K::Choice(auto_none, "auto"), "auto: the picture alone, without the film's rebate and the holder"),
    control("deskew", "Straighten", G::Geometry, W::Always, K::Choice(auto_none, "auto"), "auto: the picture's edges made straight"),
    control(FILM, "Film", G::Geometry, W::Always, K::Choice(films, "negative"), "negative: inverted; slide: the film's own colors, only exposed"),
    control(FRAME_SIZE, "Frame size", G::Geometry, W::Always, K::Choice(frame_sizes, "auto"), "The picture size for the crop when the roll has too few frames to measure it"),
    control("sharpen", "Sharpen", G::Sharpness, W::Always, K::Number(0.0..=2.0, 0.05, |a| a.sharpen), "Detail added: 0 off, 0.5 moderate, 1 doubled (not on DNG)"),
    control("grain", "Grain", G::Sharpness, W::Always, K::Number(0.0..=1.0, 0.02, |a| a.grain), "Soften the luminance grain (edges kept)"),
    control("color-noise", "Color noise", G::Sharpness, W::Color, K::Number(0.0..=1.0, 0.02, |a| a.color_noise), "Remove the color speckle of the grain"),
    control("dust", "Dust specks", G::Cleaning, W::Gray, K::Switch(|a| a.dust), "Remove dust specks (B&W film, which has no infrared cleaning)"),
    control("film-gamma", "Film gamma", G::Advanced, W::Negative, K::Number(0.3..=1.2, 0.01, |a| a.film_gamma), "Film contrast: about 0.55-0.7 for normal development (lower: more contrast)"),
    control("neutral-mids", "Neutral mids", G::Advanced, W::ColorNegative, K::Number(0.0..=1.0, 0.02, |a| a.neutral_mids), "How much the near-gray midtones are made neutral (removes a cast); 0: off"),
    control("black-clip", "Black clip %", G::Advanced, W::Negative, K::Number(0.0..=2.0, 0.05, |a| a.black_clip as f32), "Percent of pixels clipped to black"),
    control("white-clip", "White clip %", G::Advanced, W::Negative, K::Number(0.0..=2.0, 0.05, |a| a.white_clip as f32), "Percent of pixels clipped to white"),
    control("adapt", "Adapt frames", G::Advanced, W::Always, K::Number(0.0..=1.0, 0.05, |a| a.adapt), "How far each frame departs from the roll's analysis towards its own (not with Each frame alone)"),
    control("per-frame", "Each frame alone", G::Advanced, W::Always, K::Switch(|a| a.per_frame), "Analyse each frame alone (its own film base, black and white points, contrast, exposure, crop and orientation) instead of the roll as a whole: for frames of different films or test strips"),
    control("sharpen-radius", "Sharpen µm", G::Advanced, W::Always, K::Number(2.0..=40.0, 1.0, |a| a.sharpen_radius), "Sharpening radius on the film, µm (the V850 resolves about 10)"),
    control("sharpen-threshold", "Sharpen threshold", G::Advanced, W::Always, K::Number(0.0..=0.1, 0.002, |a| a.sharpen_threshold), "Fainter detail is not sharpened (spares grain and noise)"),
    control("ice-width", "Infrared mm", G::Advanced, W::Infrared, K::Number(0.1..=1.5, 0.05, |a| a.ice_width as f32), "Infrared cleaning: widest defect removed, mm"),
    control("ice-threshold", "Infrared threshold", G::Advanced, W::Infrared, K::Number(0.01..=0.3, 0.005, |a| a.ice_threshold), "Infrared cleaning: drop in infrared that marks a defect"),
    control("dust-size", "Dust mm", G::Advanced, W::Gray, K::Number(0.1..=2.0, 0.05, |a| a.dust_args.dust_size as f32), "Largest speck removed, mm"),
    control("dust-strength", "Dust strength", G::Advanced, W::Gray, K::Number(1.0..=20.0, 0.5, |a| a.dust_args.dust_strength), "Detection threshold (higher removes less)"),
    control("dust-uniformity", "Dust uniformity", G::Advanced, W::Gray, K::Number(0.0..=30.0, 1.0, |a| a.dust_args.dust_uniformity), "Contrast required over the speck's surroundings (higher spares highlights); 0: off"),
    control("dust-warn", "Dusty over %", G::Advanced, W::Infrared, K::Number(0.0..=10.0, 0.1, |a| a.dust_warn as f32), "Mark frames with more than this percent repaired by infrared (clean rolls: 0.2-0.6); 0: off"),
    control("dust-warn-specks", "Dusty over /cm²", G::Advanced, W::Gray, K::Number(0.0..=100.0, 1.0, |a| a.dust_warn_specks as f32), "Mark frames with more specks removed per cm² (clean rolls: about 5); 0: off"),
    control("black", "Black level", G::Advanced, W::Color, K::Text(black, "r,g,b"), "What the opaque holder reads, measured on the preview when scanned here"),
    control("base", "Film base", G::Advanced, W::Negative, K::Text(base, "measured"), "Film base transmission: one value (B&W) or r,g,b; empty: measured on the roll"),
];

/// The exposure sliders' range, stops.
const EXPOSURE: RangeInclusive<f32> = -3.0..=8.0;

/// The contact sheet's turns of the strips: value, name.
const TURNS: [(&str, &str); 3] = [("auto", "auto"), ("0", "as scanned"), ("180", "upside down")];

/// A choice's value as shown: "auto" and "none" translated, the others
/// (angles, formats) as written.
fn t_value(v: &str) -> String {
    match v {
        "auto" => tr!("auto").to_string(),
        "none" => tr!("none").to_string(),
        "negative" => tr!("negative").to_string(),
        "slide" => tr!("slide").to_string(),
        other => other.to_string(),
    }
}

/// The texts of the panel's tables, to translate.
#[cfg(test)]
pub(super) fn texts() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = CONTROLS.iter().flat_map(|c| [c.label, c.hint]).collect();
    v.extend(CONTROLS.iter().filter_map(|c| match c.kind {
        Kind::Text(_, hint) => Some(hint),
        _ => None,
    }));
    v.extend(GROUPS.iter().map(|g| g.1));
    v.extend(TURNS.iter().map(|x| x.1));
    v.push(OWN);
    v
}

/// The exposure's step for the keys and the wheel, stops.
const EXPOSURE_STEP: f32 = 0.1;

/// A step with Shift held, of the setting's step.
pub(super) const FINE: f32 = 0.2;

/// The name of setting `key` on the panel.
pub(super) fn label_of(key: &str) -> &'static str {
    if key == "exposure" {
        return tr!("Exposure");
    }
    CONTROLS.iter().find(|c| c.key == key).map_or("", |c| t(c.label))
}

/// Whether `key` is moved by steps (the keys, the wheel): a number.
pub(super) fn stepped(key: &str) -> bool {
    key == "exposure" || CONTROLS.iter().any(|c| c.key == key && matches!(c.kind, Kind::Number(..)))
}

/// Settings that are a frame's own but not copied to another frame: the
/// picture drawn by hand is that frame's.
const NOT_COPIED: &[&str] = &["picture"];

/// The hint of a frame's ticks.
const OWN: &str = "Ticked: this frame's own value (changing the value ticks it); untick for the roll's";

/// Draw what follows weak: a value taken from elsewhere (the roll's, or
/// automatic), still editable.
fn weak(ui: &mut egui::Ui) {
    let c = ui.visuals().weak_text_color();
    ui.visuals_mut().override_text_color = Some(c);
    ui.style_mut().visuals.widgets.inactive.fg_stroke.color = c;
}

/// Settings the frames' measurement depends on: they are measured again.
pub(super) const REMEASURE: &[&str] = &["crop", "deskew", "ice-width", "ice-threshold", "black", FILM];

/// The key of a text being typed: the roll's (`frame` None) or a frame's.
pub(super) fn text_key(frame: Option<u32>, key: &str) -> String {
    match frame {
        None => format!("roll:{key}"),
        Some(n) => format!("{n}:{key}"),
    }
}

/// What the panel knows of the roll.
#[derive(Clone, Copy)]
struct Film {
    /// Color or B&W, once a frame is measured.
    color: Option<bool>,
    infrared: bool,
    slide: bool,
}

impl Film {
    fn shows(self, w: When) -> bool {
        match w {
            When::Always => true,
            When::Color => self.color != Some(false),
            When::Gray => !self.slide && self.color != Some(true),
            When::Infrared => self.infrared,
            When::Negative => !self.slide,
            When::ColorNegative => !self.slide && self.color != Some(false),
        }
    }
}

impl App {
    /// Set `key` in a settings table: the roll's, or frame `n`'s.
    pub(super) fn set(&mut self, frame: Option<u32>, key: &str, value: Option<toml::Value>) {
        let table = match frame {
            None => &mut self.settings.roll,
            Some(n) => self.settings.frames.entry(n).or_default(),
        };
        match value {
            Some(v) => {
                table.insert(key.to_string(), v);
            }
            None => {
                table.remove(key);
            }
        }
        if let Some(n) = frame
            && self.settings.frames.get(&n).is_some_and(|t| t.is_empty())
        {
            self.settings.frames.remove(&n);
        }
    }

    fn film(&self) -> Film {
        let color = self.frames.iter().find_map(|f| f.measured.as_ref()).map(|m| m.samples.channels() == 3);
        Film { color, infrared: self.infrared, slide: self.resolved.as_ref().is_ok_and(|r| r.roll.film == settings::RollFilm::Slide) }
    }

    /// A setting's text as the file has it: the frame's own, else the
    /// roll's.
    fn text_of(&self, frame: Option<u32>, key: &str) -> Option<String> {
        frame.and_then(|n| self.settings.frames.get(&n)).and_then(|t| t.get(key)).or_else(|| self.settings.roll.get(key)).map(value_text)
    }

    /// The widget of setting `c`, its value from `args` (the roll's, or
    /// frame `frame`'s resolved settings); `inherited`: a frame's value
    /// taken from the roll, drawn weak (still editable: a change makes it
    /// the frame's own). Returns the new value when it changed (`None`
    /// inside: unset).
    fn widget(&mut self, ui: &mut egui::Ui, c: &Control, args: &ConvertArgs, frame: Option<u32>, inherited: bool, label: egui::Id) -> (Option<Option<toml::Value>>, egui::Rect) {
        let mut out = None;
        let rect = ui
            .scope(|ui| {
                if inherited {
                    weak(ui);
                }
                self.widget_inner(ui, c, args, frame, label, &mut out);
            })
            .response
            .rect;
        (out, rect)
    }

    fn widget_inner(&mut self, ui: &mut egui::Ui, c: &Control, args: &ConvertArgs, frame: Option<u32>, label: egui::Id, out: &mut Option<Option<toml::Value>>) {
        match &c.kind {
            Kind::Number(range, _, get) => {
                let mut v = get(args);
                if pointer_slider(ui, slider(&mut v, range.clone()), label).on_hover_text(t(c.hint)).changed() {
                    *out = Some(Some(toml::Value::Float(round(v))));
                }
            }
            Kind::Switch(get) => {
                let mut on = get(args);
                if ui.checkbox(&mut on, "").labelled_by(label).on_hover_text(t(c.hint)).changed() {
                    // A frame's off turns off the roll's on.
                    *out = Some((on || frame.is_some()).then_some(toml::Value::Boolean(on)));
                }
            }
            Kind::Choice(values, default) => {
                let current = self.text_of(frame, c.key).unwrap_or_else(|| default.to_string());
                egui::ComboBox::from_id_salt((c.key, frame))
                    .selected_text(t_value(&current))
                    .show_ui(ui, |ui| {
                        // A frame turns by its own angle, not by a vote of its own.
                        for v in values().into_iter().filter(|v| !(frame.is_some() && c.key == "rotate" && *v == "auto")) {
                            if ui.selectable_label(current == v, t_value(v)).clicked() {
                                *out = Some((frame.is_some() || v != *default).then(|| toml::Value::String(v.to_string())));
                            }
                        }
                    })
                    .response
                    .labelled_by(label)
                    .on_hover_text(t(c.hint));
            }
            Kind::Rgb(range, get) => {
                let mut v = get(args).unwrap_or([0.0; 3]);
                let mut moved = false;
                ui.vertical(|ui| {
                    for (k, name) in ["R", "G", "B"].iter().enumerate() {
                        ui.horizontal(|ui| {
                            let l = ui.label(*name);
                            moved |= pointer_slider(ui, slider(&mut v[k], range.clone()).step_by(0.01), l.id).on_hover_text(t(c.hint)).changed();
                        });
                    }
                });
                if moved {
                    let v = v.map(|x| round(x) as f32);
                    *out = Some((frame.is_some() || v != [0.0; 3]).then(|| toml::Value::String(format!("{},{},{}", v[0], v[1], v[2]))));
                }
            }
            Kind::Text(check, hint) => {
                let tk = text_key(frame, c.key);
                let mut text = self.texts.get(&tk).cloned().unwrap_or_else(|| self.text_of(frame, c.key).unwrap_or_default());
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(150.0).hint_text(t(hint))).labelled_by(label).on_hover_text(t(c.hint));
                if r.changed() {
                    let t = text.trim();
                    if t.is_empty() {
                        *out = Some(None);
                    } else if check(t).is_ok() {
                        *out = Some(Some(toml::Value::String(t.to_string())));
                    }
                    self.texts.insert(tk, text);
                } else if r.lost_focus() {
                    self.texts.remove(&tk);
                }
            }
        }
    }

    /// A setting was set: render again, or measure again first.
    pub(super) fn setting_changed(&mut self, key: &str, frame: Option<usize>) {
        if REMEASURE.contains(&key) {
            self.resolve();
            self.remeasure = match (self.remeasure, frame) {
                (None, Some(i)) => Some(Some(i)),
                (Some(Some(j)), Some(i)) if i == j => Some(Some(i)),
                _ => Some(None),
            };
        } else {
            self.changed(frame);
        }
    }

    /// The name of setting `key` at the start of its row, its shortcut
    /// letter after it: a number clicked becomes the active setting (↑/↓
    /// and the wheel move it), highlighted.
    fn name(&mut self, ui: &mut egui::Ui, key: &'static str, label: &str, hint: &str) -> egui::Response {
        let bg = ui.painter().add(egui::Shape::Noop);
        let row = ui.horizontal(|ui| {
            let r = ui.add(egui::Label::new(label).sense(egui::Sense::click())).on_hover_text(hint);
            if let Some(l) = keys::letter(key) {
                ui.weak(l);
            }
            r
        });
        self.activate(ui, key, &row.inner, bg, row.response.rect);
        row.inner
    }

    /// A frame's tick of setting `key` (its own value, or the roll's), its
    /// shortcut letter after it; clicked, the setting becomes the active
    /// one, as [`App::name`].
    fn own_box(&mut self, ui: &mut egui::Ui, key: &'static str, label: &str, on: &mut bool, hint: &str) -> egui::Response {
        let bg = ui.painter().add(egui::Shape::Noop);
        let row = ui.horizontal(|ui| {
            let r = ui.checkbox(on, label).on_hover_text(hint);
            if let Some(l) = keys::letter(key) {
                ui.weak(l);
            }
            r
        });
        self.activate(ui, key, &row.inner, bg, row.response.rect);
        row.inner
    }

    fn activate(&mut self, ui: &egui::Ui, key: &'static str, name: &egui::Response, bg: egui::layers::ShapeIdx, rect: egui::Rect) {
        if !stepped(key) {
            return;
        }
        if name.clicked() {
            self.active = key;
        }
        if self.active == key {
            let fill = ui.visuals().selection.bg_fill.gamma_multiply(0.45);
            ui.painter().set(bg, egui::Shape::rect_filled(rect.expand(2.0), 3.0, fill));
        }
    }

    /// The steps the wheel turned over `rect` this frame (a notch a step,
    /// Shift: [`FINE`]), the scroll taken from the panel; none while the
    /// panel is scrolling (the pointer only passing over the row).
    fn wheel_over(&mut self, ui: &egui::Ui, rect: egui::Rect) -> f32 {
        if !ui.rect_contains_pointer(rect) || self.panel_scrolled.is_some_and(|t| t.elapsed() < WHEEL_GRACE) {
            return 0.0;
        }
        // Notches, a fine one FINE of a notch (Shift).
        let notches: f32 = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::MouseWheel { unit, delta, modifiers, .. } if !modifiers.command => {
                        let d = delta.x + delta.y;
                        let n = match unit {
                            egui::MouseWheelUnit::Line => d,
                            egui::MouseWheelUnit::Point => d / LINE_POINTS,
                            egui::MouseWheelUnit::Page => d * 5.0,
                        };
                        Some(if modifiers.shift { n * FINE } else { n })
                    }
                    _ => None,
                })
                .sum()
        });
        ui.ctx().input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
        // Whole steps of the fine step: a touchpad's small moves add up.
        self.wheel += notches / FINE;
        let fine_steps = self.wheel.trunc();
        self.wheel -= fine_steps;
        fine_steps * FINE
    }

    /// The value of a number setting (or the exposure) for the roll, or
    /// frame `i`'s (its own, else what it gets), its range and step.
    fn number(&self, frame: Option<usize>, key: &str) -> Option<(f32, RangeInclusive<f32>, f32)> {
        let res = self.resolved.as_ref().ok()?;
        let n = frame.map(|i| self.frames[i].number);
        let args = n.and_then(|n| res.frames.get(&n)).unwrap_or(&res.roll);
        if key == "exposure" {
            let roll_auto = self.analysis.as_ref().map_or(0.0, |a| a.analysis.exposure);
            let v = match frame {
                None => res.roll.exposure.0.unwrap_or(roll_auto),
                Some(i) => {
                    let own = n.and_then(|n| self.settings.frames.get(&n)).is_some_and(|t| t.contains_key("exposure"));
                    args.exposure.0.filter(|_| own).unwrap_or_else(|| self.frame_exposure(i, roll_auto))
                }
            };
            return Some((v, EXPOSURE, EXPOSURE_STEP));
        }
        match &CONTROLS.iter().find(|c| c.key == key)?.kind {
            Kind::Number(range, step, get) => Some((get(args), range.clone(), *step)),
            _ => None,
        }
    }

    /// The exposure frame `i` is rendered with.
    fn frame_exposure(&self, i: usize, roll: f32) -> f32 {
        self.analysis.as_ref().map_or(roll, |a| a.of_frame(self.item_of(i)).exposure)
    }

    /// Move a number setting (or the exposure) `steps` of its step, for the
    /// roll or frame `i` (which then has it as its own). Gives the new
    /// value, if it changed.
    pub(super) fn step_setting(&mut self, frame: Option<usize>, key: &str, steps: f32) -> Option<f32> {
        let (v, range, step) = self.number(frame, key)?;
        let new = round((v + steps * step).clamp(*range.start(), *range.end())) as f32;
        let own = frame.is_none_or(|i| self.settings.frames.get(&self.frames[i].number).is_some_and(|t| t.contains_key(key)));
        if new == v && own {
            return None;
        }
        self.set(frame.map(|i| self.frames[i].number), key, Some(toml::Value::Float(round(new))));
        Some(new)
    }

    /// The roll's rows of the settings in `which` group.
    fn roll_rows(&mut self, ui: &mut egui::Ui, roll: &ConvertArgs, film: Film, which: Group) -> Option<&'static str> {
        let mut changed = None;
        for c in CONTROLS.iter().filter(|c| c.group == which && film.shows(c.when)) {
            let label = self.name(ui, c.key, t(c.label), t(c.hint));
            let (v, rect) = self.widget(ui, c, roll, None, false, label.id);
            if let Some(v) = v {
                self.set(None, c.key, v);
                changed = Some(c.key);
            }
            let set = self.settings.roll.contains_key(c.key);
            if set && (label.double_clicked() || ui.small_button(tr!("reset")).on_hover_text(tr!("Back to the default (or double-click the name)")).clicked()) {
                self.set(None, c.key, None);
                self.texts.remove(&text_key(None, c.key));
                changed = Some(c.key);
            }
            if matches!(c.kind, Kind::Number(..)) {
                let steps = self.wheel_over(ui, label.rect.union(rect));
                if steps != 0.0 && self.step_setting(None, c.key, steps).is_some() {
                    changed = Some(c.key);
                }
            }
            ui.end_row();
        }
        changed
    }

    /// The Settings tab: the whole roll's, or the selected frame's.
    pub(super) fn settings_panel(&mut self, ui: &mut egui::Ui) {
        let Ok(res) = &self.resolved else {
            let e = self.resolved.as_ref().err().cloned().unwrap_or_default();
            ui.colored_label(ui.visuals().error_fg_color, e);
            return;
        };
        let roll = res.roll.clone();
        let film = self.film();
        let frame = self.selected.and_then(|i| self.frames.get(i)).map(|f| f.number);
        if frame.is_none() {
            self.target = Target::Roll;
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.target, Target::Roll, tr!("Whole roll")).on_hover_text(tr!("The settings of every frame (V)"));
            ui.add_enabled_ui(frame.is_some(), |ui| {
                let text = frame.map_or(tr!("Frame").to_string(), |n| tr!("Frame {}", n));
                ui.selectable_value(&mut self.target, Target::Frame, text).on_hover_text(tr!("The selected frame's own settings, over the roll's (V)"));
            });
        });
        ui.separator();
        let auto_exposure = self.analysis.as_ref().map_or(0.0, |a| a.analysis.exposure);
        if self.target == Target::Frame {
            self.frame_panel(ui, auto_exposure, film);
            return;
        }
        if let Some(an) = &self.analysis {
            let stops = format!("{:+.2}", an.analysis.exposure);
            ui.label(if roll.exposure.0.is_none() { tr!("exposure {} stops (auto)", stops) } else { tr!("exposure {} stops", stops) });
            if roll.per_frame {
                ui.label(tr!("each frame analysed alone"));
            } else if let (Some(w), Some(h)) = an.size {
                ui.label(tr!("picture {} mm", format!("{w:.1} x {h:.1}")));
            }
        }
        let mut changed = None;
        // Its rows depend on the film: a grid of their own (a grid keeps
        // its rows' heights).
        egui::Grid::new(("roll", film.color, film.slide)).num_columns(3).show(ui, |ui| {
            for &(group, name) in GROUPS {
                if !CONTROLS.iter().any(|c| c.group == group && film.shows(c.when)) {
                    continue;
                }
                ui.label(egui::RichText::new(t(name)).strong());
                ui.end_row();
                if group == Group::Tone {
                    // Exposure: auto, or stops.
                    let exposure = self.name(ui, "exposure", tr!("Exposure"), tr!("Stops of exposure; auto: the roll's analysis"));
                    let mut auto = roll.exposure.0.is_none();
                    let mut stops = roll.exposure.0.unwrap_or(auto_exposure);
                    let row = ui.horizontal(|ui| {
                        if ui.checkbox(&mut auto, tr!("auto")).changed() {
                            let v = if auto { None } else { Some(toml::Value::Float(round(stops))) };
                            self.set(None, "exposure", v);
                            changed = Some("exposure");
                        }
                        // Moved while auto: the value set by hand, auto off.
                        let r = ui.scope(|ui| {
                            if auto {
                                weak(ui);
                            }
                            pointer_slider(ui, slider(&mut stops, EXPOSURE).step_by(0.05).fixed_decimals(2), exposure.id)
                        });
                        if r.inner.changed() {
                            self.set(None, "exposure", Some(toml::Value::Float(round(stops))));
                            changed = Some("exposure");
                        }
                    });
                    if exposure.double_clicked() && !auto {
                        self.set(None, "exposure", None);
                        changed = Some("exposure");
                    }
                    let steps = self.wheel_over(ui, exposure.rect.union(row.response.rect));
                    if steps != 0.0 && self.step_setting(None, "exposure", steps).is_some() {
                        changed = Some("exposure");
                    }
                    ui.end_row();
                }
                changed = self.roll_rows(ui, &roll, film, group).or(changed);
            }
        });
        egui::CollapsingHeader::new(tr!("Advanced")).id_salt("roll-advanced").show(ui, |ui| {
            egui::Grid::new(("roll-advanced-grid", film.color, film.slide)).num_columns(3).show(ui, |ui| {
                changed = self.roll_rows(ui, &roll, film, Group::Advanced).or(changed);
            });
        });
        if let Some(key) = changed {
            self.setting_changed(key, None);
        }
        ui.separator();
        egui::CollapsingHeader::new(tr!("Export")).id_salt("export").default_open(true).show(ui, |ui| self.export_panel(ui));
    }

    /// The positives' format and the contact sheet: the roll's settings
    /// (saved in plenka.toml), which change no preview.
    fn export_panel(&mut self, ui: &mut egui::Ui) {
        let Ok(res) = &self.resolved else { return };
        let roll = res.roll.clone();
        let format = roll.format.unwrap_or(OutFormat::Tiff);
        let mut set = None;
        egui::Grid::new("export").num_columns(2).min_col_width(84.0).show(ui, |ui| {
            let label = ui.label(tr!("Name"));
            let tk = text_key(None, "name");
            let mut text = self.texts.get(&tk).cloned().unwrap_or_else(|| roll.name.clone().unwrap_or_else(|| plenka_roll::files::NAME.into()));
            let r = ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(150.0).hint_text(plenka_roll::files::NAME))
                .labelled_by(label.id)
                .on_hover_text(tr!("The positives' names: {number} (the roll's, else its folder's name), {frame} (01, 02…), {roll} (the folder's name), {scan} (the scan's file name)"));
            if r.changed() {
                let name = text.trim();
                if name.is_empty() || name == plenka_roll::files::NAME {
                    set = Some(("name", None));
                } else if plenka_roll::files::parse_name(name).is_ok() {
                    set = Some(("name", Some(toml::Value::String(name.into()))));
                }
                self.texts.insert(tk, text);
            } else if r.lost_focus() {
                self.texts.remove(&tk);
            }
            ui.end_row();
            let combo_label = ui.label(tr!("Format"));
            let names = [(OutFormat::Tiff, "TIFF"), (OutFormat::Jpeg, "JPEG"), (OutFormat::Dng, "DNG")];
            let name = |f: OutFormat| names.iter().find(|n| n.0 == f).map_or("", |n| n.1);
            egui::ComboBox::from_id_salt("out-format")
                .selected_text(name(format))
                .show_ui(ui, |ui| {
                    for (f, n) in names {
                        if ui.selectable_label(f == format, n).clicked() {
                            set = Some(("format", (f != OutFormat::Tiff).then(|| toml::Value::String(n.to_lowercase()))));
                        }
                    }
                })
                .response
                .labelled_by(combo_label.id)
                .on_hover_text(tr!("DNG: linear, before the tone curve, for raw converters"));
            ui.end_row();
            if format != OutFormat::Dng {
                let combo_label = ui.label(tr!("Color space"));
                let spaces = [(ColorSpaceArg::Srgb, "sRGB", "srgb"), (ColorSpaceArg::AdobeRgb, "Adobe RGB", "adobe-rgb"), (ColorSpaceArg::Prophoto, "ProPhoto", "prophoto")];
                let now = spaces.iter().find(|s| s.0 == roll.color_space).map_or("", |s| s.1);
                egui::ComboBox::from_id_salt("color-space")
                    .selected_text(now)
                    .show_ui(ui, |ui| {
                        for (c, n, key) in spaces {
                            if ui.selectable_label(c == roll.color_space, n).clicked() {
                                set = Some(("color-space", (c != ColorSpaceArg::Srgb).then(|| toml::Value::String(key.into()))));
                            }
                        }
                    })
                    .response
                    .labelled_by(combo_label.id)
                    .on_hover_text(tr!("Wider spaces keep saturated colors sRGB clips: for 16-bit TIFF and editing"));
                ui.end_row();
            }
            match format {
                OutFormat::Tiff => {
                    let combo_label = ui.label(tr!("Bits"));
                    egui::ComboBox::from_id_salt("output-depth")
                        .selected_text(roll.output_depth.to_string())
                        .show_ui(ui, |ui| {
                            for d in [8u8, 16] {
                                if ui.selectable_label(roll.output_depth == d, d.to_string()).clicked() {
                                    set = Some(("output-depth", (d != 16).then_some(toml::Value::Integer(d as i64))));
                                }
                            }
                        })
                        .response
                        .labelled_by(combo_label.id);
                    ui.end_row();
                }
                OutFormat::Jpeg => {
                    let label = ui.label(tr!("Quality"));
                    let mut q = roll.jpeg_quality as f32;
                    if ui.add(slider(&mut q, 50.0..=100.0).step_by(1.0).fixed_decimals(0)).labelled_by(label.id).changed() {
                        set = Some(("jpeg-quality", Some(toml::Value::Integer(q.round() as i64))));
                    }
                    ui.end_row();
                }
                OutFormat::Dng => {}
            }
            if format != OutFormat::Dng {
                let mut on = roll.resize.is_some();
                let check = ui.checkbox(&mut on, tr!("Reduce to"));
                if check.changed() {
                    set = Some(("resize", on.then_some(toml::Value::Integer(3000))));
                }
                ui.horizontal(|ui| {
                    if !on {
                        weak(ui);
                    }
                    let mut px = roll.resize.unwrap_or(3000);
                    if ui.add(egui::DragValue::new(&mut px).range(16..=20000).speed(10).suffix(" px")).labelled_by(check.id).changed() {
                        set = Some(("resize", Some(toml::Value::Integer(px as i64))));
                    }
                    ui.label(tr!("long edge"));
                });
                ui.end_row();
            }
            let label = ui.label(tr!("Copies"));
            let tk = text_key(None, "extra");
            let mut text = self.texts.get(&tk).cloned().unwrap_or_else(|| {
                self.settings.roll.get("extra").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default()
            });
            let r = ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(150.0).hint_text("jpeg:2048"))
                .labelled_by(label.id)
                .on_hover_text(tr!("Reduced copies next to each positive, FORMAT:PX (jpeg or tiff, long edge), comma-separated"));
            if r.changed() {
                let items: Vec<&str> = text.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
                if items.iter().all(|i| settings::parse_extra(i).is_ok()) {
                    let v = (!items.is_empty()).then(|| toml::Value::Array(items.iter().map(|s| toml::Value::String(s.to_string())).collect()));
                    set = Some(("extra", v));
                }
                self.texts.insert(tk, text);
            } else if r.lost_focus() {
                self.texts.remove(&tk);
            }
            ui.end_row();
            ui.label("");
            let mut contact = roll.contact_sheet;
            let check = ui.checkbox(&mut contact, tr!("Contact sheet")).on_hover_text(tr!("A one-page PDF of the roll, frames as on the film, with the roll's information"));
            if check.changed() {
                set = Some(("contact-sheet", contact.then_some(toml::Value::Boolean(true))));
            }
            ui.end_row();
            if contact {
                let mut on = roll.contact_row.is_some();
                let check = ui.checkbox(&mut on, tr!("Per strip")).on_hover_text(tr!("Frames per strip, for scans that do not record their place in the holder; off: from the frame size"));
                if check.changed() {
                    set = Some(("contact-row", on.then_some(toml::Value::Integer(6))));
                }
                let mut n = roll.contact_row.unwrap_or(6);
                ui.scope(|ui| {
                    if !on {
                        weak(ui);
                    }
                    if ui.add(egui::DragValue::new(&mut n).range(1..=40).suffix(tr!(" frames"))).labelled_by(check.id).changed() {
                        set = Some(("contact-row", Some(toml::Value::Integer(n as i64))));
                    }
                });
                ui.end_row();
                let combo_label = ui.label(tr!("Strips"));
                let turns = TURNS;
                let now = self.settings.roll.get("contact-turn").map_or("auto".to_string(), value_text);
                let shown = turns.iter().find(|x| x.0 == now).map_or(now.as_str(), |x| t(x.1));
                egui::ComboBox::from_id_salt("contact-turn")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (v, n) in turns {
                            if ui.selectable_label(now == v, t(n)).clicked() {
                                set = Some(("contact-turn", (v != "auto").then(|| toml::Value::String(v.into()))));
                            }
                        }
                    })
                    .response
                    .labelled_by(combo_label.id)
                    .on_hover_text(tr!("Turn the strips: auto, upside down when most frames are brighter at the bottom"));
                ui.end_row();
            }
        });
        if let Some((key, v)) = set {
            self.set(None, key, v);
            self.resolve();
        }
        if let Some(dir) = &self.dir {
            let f = &self.roll_frames();
            let mut lines = vec![tr!("Into {}/", dir.join("positives").display())];
            // The name being typed, or the one set.
            let typed = self.texts.get(&text_key(None, "name")).filter(|t| !t.trim().is_empty()).map(|t| plenka_roll::files::parse_name(t.trim()).map(|_| ()));
            match (typed, self.positive_names()) {
                (Some(Err(e)), _) | (_, Err(e)) => {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                _ => {
                    if let Some(first) = f.first().and_then(|f| f.output.file_name()) {
                        lines.push(tr!("as {}…", first.to_string_lossy()));
                    }
                }
            }
            let roll = &self.resolved.as_ref().expect("resolved").roll;
            if let Some(c) = convert::contact_path(f, roll).and_then(|c| c.file_name().map(|n| n.to_string_lossy().into_owned())) {
                lines.push(tr!("and {}", c));
            }
            ui.label(egui::RichText::new(lines.join("\n")).weak());
        }
    }

    /// The frame's rows of the settings `c` passes: each one its own (a
    /// checkbox) or the roll's.
    fn frame_rows(&mut self, ui: &mut egui::Ui, i: usize, fa: &ConvertArgs, film: Film, keep: impl Fn(&Control) -> bool) -> Option<&'static str> {
        let n = self.frames[i].number;
        let own = self.settings.frames.get(&n).cloned().unwrap_or_default();
        let mut changed = None;
        for c in CONTROLS.iter().filter(|c| PER_FRAME.contains(&c.key) && film.shows(c.when) && keep(c)) {
            let mut on = own.contains_key(c.key);
            let check = self.own_box(ui, c.key, t(c.label), &mut on, &format!("{}\n{}", t(c.hint), t(OWN)));
            if check.changed() {
                let v = if on { self.own_value(n, c, fa) } else { None };
                self.set(Some(n), c.key, v);
                self.texts.remove(&text_key(Some(n), c.key));
                changed = Some(c.key);
            }
            // Changed without the tick first: the change makes it its own.
            let (v, rect) = self.widget(ui, c, fa, Some(n), !on, check.id);
            if let Some(v) = v {
                self.set(Some(n), c.key, v);
                changed = Some(c.key);
            }
            if matches!(c.kind, Kind::Number(..)) {
                let steps = self.wheel_over(ui, check.rect.union(rect));
                if steps != 0.0 && self.step_setting(Some(i), c.key, steps).is_some() {
                    changed = Some(c.key);
                }
            }
            ui.end_row();
        }
        changed
    }

    /// Frame `n`'s own value of setting `c` when ticked: the one it gets
    /// from the roll, until changed.
    fn own_value(&self, n: u32, c: &Control, fa: &ConvertArgs) -> Option<toml::Value> {
        match &c.kind {
            Kind::Number(_, _, get) => Some(toml::Value::Float(round(get(fa)))),
            Kind::Switch(get) => Some(toml::Value::Boolean(get(fa))),
            Kind::Choice(_, default) => Some(toml::Value::String(self.text_of(Some(n), c.key).unwrap_or_else(|| default.to_string()))),
            Kind::Rgb(_, get) => {
                let v = get(fa).unwrap_or([0.0; 3]);
                Some(toml::Value::String(format!("{},{},{}", v[0], v[1], v[2])))
            }
            Kind::Text(..) => self.text_of(Some(n), c.key).map(toml::Value::String),
        }
    }

    /// The selected frame's own settings: each one on or off.
    fn frame_panel(&mut self, ui: &mut egui::Ui, roll_exposure: f32, film: Film) {
        let Some(i) = self.selected else {
            ui.label(tr!("Select a frame for its own settings."));
            return;
        };
        let Ok(res) = &self.resolved else { return };
        let n = self.frames[i].number;
        let fa = res.frames.get(&n).cloned().unwrap_or_else(|| res.roll.clone());
        let roll = res.roll.clone();
        let own = self.settings.frames.get(&n).cloned().unwrap_or_default();
        ui.label(egui::RichText::new(tr!("Ticked: this frame's own value; unticked: the roll's.")).weak());
        if let Some(e) = &self.frames[i].error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        if let Some(d) = self.frames[i].dirt {
            let text = tr!("dust: {}", super::dust(d));
            if d.too_much(&roll) {
                ui.colored_label(ui.visuals().warn_fg_color, tr!("{}: clean the film and scan it again", text));
            } else {
                ui.label(text);
            }
        }
        if let Some(s) = self.frames[i].measured.as_ref().and_then(|m| m.skew) {
            ui.label(tr!("straightened {}° / {}°", format!("{:+.2}", -s.horizontal), format!("{:+.2}", -s.vertical)));
        }
        if let Some((l, t, w, h)) = fa.picture {
            ui.horizontal(|ui| {
                ui.label(tr!("picture by hand {} mm", format!("{w:.1} x {h:.1}")))
                    .on_hover_text(tr!("at {} mm in the straightened scan; drawn in the Negative view", format!("{l:.1}, {t:.1}")));
                if ui.button(tr!("Reset crop")).clicked() {
                    self.set(Some(n), "picture", None);
                    self.changed(Some(i));
                }
            });
        }
        if !own.is_empty() && ui.button(tr!("Reset frame")).on_hover_text(tr!("The roll's settings for this frame (its picture drawn by hand kept)")).clicked() {
            self.reset_frame(i);
        }
        let frame_exposure = self.frame_exposure(i, roll_exposure);
        let mut changed = None;
        egui::Grid::new(("frame", film.color, film.slide)).num_columns(2).show(ui, |ui| {
            let mut on = own.contains_key("exposure");
            let mut stops = fa.exposure.0.filter(|_| on).unwrap_or(frame_exposure);
            let check = self.own_box(ui, "exposure", tr!("Exposure"), &mut on, t(OWN));
            if check.changed() {
                self.set(Some(n), "exposure", on.then(|| toml::Value::Float(round(stops))));
                changed = Some("exposure");
            }
            let r = ui.scope(|ui| {
                if !on {
                    weak(ui);
                }
                pointer_slider(ui, slider(&mut stops, EXPOSURE).step_by(0.05).fixed_decimals(2), check.id)
            });
            if r.inner.changed() {
                self.set(Some(n), "exposure", Some(toml::Value::Float(round(stops))));
                changed = Some("exposure");
            }
            let steps = self.wheel_over(ui, check.rect.union(r.response.rect));
            if steps != 0.0 && self.step_setting(Some(i), "exposure", steps).is_some() {
                changed = Some("exposure");
            }
            ui.end_row();
            changed = self.frame_rows(ui, i, &fa, film, |c| c.group != Group::Advanced).or(changed);
        });
        egui::CollapsingHeader::new(tr!("Advanced")).id_salt("frame-advanced").show(ui, |ui| {
            egui::Grid::new(("frame-advanced-grid", film.color, film.slide)).num_columns(2).show(ui, |ui| {
                changed = self.frame_rows(ui, i, &fa, film, |c| c.group == Group::Advanced).or(changed);
            });
        });
        if let Some(key) = changed {
            // Only this frame's preview changes (the roll's analysis runs
            // again anyway: it places the frame's own rotation).
            self.setting_changed(key, Some(i));
        }
    }

    /// Frame `i` back to the roll's settings, its picture drawn by hand
    /// kept.
    pub(super) fn reset_frame(&mut self, i: usize) {
        let n = self.frames[i].number;
        let Some(own) = self.settings.frames.get(&n).cloned() else { return };
        let kept: toml::Table = own.iter().filter(|(k, _)| NOT_COPIED.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        self.replace_frame(i, kept);
    }

    /// The settings copied from frame `i`, as `plenka.toml` has them.
    pub(super) fn frame_settings_text(&self, i: usize) -> String {
        let own = self.settings.frames.get(&self.frames[i].number).cloned().unwrap_or_default();
        let copied: toml::Table = own.into_iter().filter(|(k, _)| !NOT_COPIED.contains(&k.as_str())).collect();
        toml::to_string(&copied).unwrap_or_default()
    }

    /// Settings pasted on frame `i` (text as [`App::frame_settings_text`]
    /// gives it): its own settings become these, its picture kept. An error
    /// if the text is not a frame's settings.
    pub(super) fn paste_frame_settings(&mut self, i: usize, text: &str) -> Result<(), String> {
        let n = self.frames[i].number;
        let table: toml::Table = text.parse().map_err(|e| tr!("not settings: {}", e))?;
        if let Some(k) = table.keys().find(|k| !PER_FRAME.contains(&k.as_str())) {
            return Err(tr!("{}: not a frame's setting", k));
        }
        // Checked as the file would be read.
        let mut doc = toml::Table::new();
        doc.insert("frames".into(), toml::Value::Table([(n.to_string(), toml::Value::Table(table.clone()))].into_iter().collect()));
        plenka_roll::settings_file::SettingsFile::parse(&toml::to_string(&doc).unwrap_or_default(), "the clipboard").map_err(|e| format!("{e:#}"))?;
        let mut new: toml::Table = table.into_iter().filter(|(k, _)| !NOT_COPIED.contains(&k.as_str())).collect();
        if let Some(own) = self.settings.frames.get(&n) {
            new.extend(own.iter().filter(|(k, _)| NOT_COPIED.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())));
        }
        self.replace_frame(i, new);
        Ok(())
    }

    /// Frame `i`'s own settings replaced: measured again if a setting the
    /// measurement depends on changed, else rendered again.
    fn replace_frame(&mut self, i: usize, new: toml::Table) {
        let n = self.frames[i].number;
        let old = self.settings.frames.get(&n).cloned().unwrap_or_default();
        if old == new {
            return;
        }
        // A setting the measurement depends on, if one changed.
        let measured = REMEASURE.iter().copied().find(|k| old.get(*k) != new.get(*k));
        if new.is_empty() {
            self.settings.frames.remove(&n);
        } else {
            self.settings.frames.insert(n, new);
        }
        self.texts.retain(|k, _| !k.starts_with(&format!("{n}:")));
        self.setting_changed(measured.unwrap_or_default(), Some(i));
    }
}

/// A slider that gives the keyboard back once the pointer is done with it:
/// the arrows move through the frames and the active setting, not the
/// slider last dragged.
fn pointer_slider(ui: &mut egui::Ui, s: egui::Slider<'_>, label: egui::Id) -> egui::Response {
    let r = ui.add(s).labelled_by(label);
    if r.drag_stopped() || r.clicked() {
        r.surrender_focus();
    }
    r
}

/// The wheel's notch, points (egui's line).
const LINE_POINTS: f32 = 40.0;

/// After the panel scrolled, the wheel goes on scrolling it this long,
/// even over a slider.
const WHEEL_GRACE: std::time::Duration = std::time::Duration::from_millis(500);

#[cfg(test)]
mod tests {
    use super::*;

    /// Every control is a conversion setting the file takes, and those of
    /// a frame are per-frame settings or the roll's alone.
    #[test]
    fn every_control_is_a_setting() {
        for c in CONTROLS {
            let text = match &c.kind {
                Kind::Number(range, _, _) => format!("{} = {}", c.key, range.start().max(0.01)),
                Kind::Switch(_) => format!("{} = true", c.key),
                Kind::Choice(values, default) => {
                    assert!(values().contains(default), "{}", c.key);
                    format!("{} = \"{}\"", c.key, values()[1])
                }
                Kind::Rgb(..) => format!("{} = \"0.1,0,-0.1\"", c.key),
                Kind::Text(..) => format!("{} = \"0.001,0.001,0.001\"", c.key),
            };
            plenka_roll::settings_file::SettingsFile::parse(&text, "t").unwrap_or_else(|e| panic!("{}: {e:#}", c.key));
        }
        assert!(REMEASURE.iter().all(|k| CONTROLS.iter().any(|c| c.key == *k)));
    }
}
