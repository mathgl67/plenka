// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Settings tab: the roll's settings, the selected frame's, the
//! export's (all written to `plenka.toml`).
//!
//! Every conversion option of `plenka convert` that changes a positive has a
//! control here ([`CONTROLS`], the export's by hand), except the paths
//! given for one run (`--contact`, `--roll`, `--settings`).

use crate::i18n::{t, tr};
use super::{keys, notice, round, slider, value_text, App};
use crate::widgets::{self, Segment};
use super::histogram::{self, Histogram};
use eframe::egui;
use plenka_roll::settings::{self, ConvertArgs};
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
    /// A black (0) or white (1) point: auto, or densities set by hand or
    /// picked on the frame.
    Point(usize, fn(&ConvertArgs) -> Option<Vec<f32>>),
    /// The point curve, edited on a graph.
    Curve,
}

/// When a setting is shown.
/// Whose settings the Settings tab shows, and the keys and the wheel
/// change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Target {
    #[default]
    Roll,
    /// The selected frame's own.
    Frame,
}

/// A setting changed in a panel: its key, and its value (none: unset).
type Change = (&'static str, Option<toml::Value>);

/// The Settings tab's state.
pub(super) struct Panel {
    /// Whose settings are edited: the roll's or the selected frame's.
    pub(super) target: Target,
    /// The setting Page Up/Down move (a number, or "exposure").
    pub(super) active: &'static str,
    /// The wheel's turn over a setting not yet a whole step.
    pub(super) wheel: f32,
    /// When the panel last scrolled, and where it was.
    pub(super) scrolled: Option<std::time::Instant>,
    pub(super) offset: f32,
    /// Text settings while they are typed (not valid yet), by
    /// [`text_key`].
    pub(super) texts: std::collections::BTreeMap<String, String>,
    /// The curve's point being dragged.
    pub(super) curve_drag: Option<usize>,
    /// The name being typed to keep the curve as one of the user's (the
    /// field open), and why it could not be.
    pub(super) curve_name: Option<String>,
    pub(super) curve_error: Option<String>,
}

impl Default for Panel {
    fn default() -> Panel {
        Panel { target: Target::default(), active: "exposure", wheel: 0.0, scrolled: None, offset: 0.0, texts: Default::default(), curve_drag: None, curve_name: None, curve_error: None }
    }
}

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

const GROUPS: &[(Group, &str)] = &[(Group::Tone, "Tone"), (Group::Color, "Color"), (Group::Geometry, "Geometry"), (Group::Sharpness, "Sharpness"), (Group::Cleaning, "Cleaning"), (Group::Advanced, "Advanced")];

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
    std::iter::once("auto").chain(plenka_filmscan::frames::FRAME_SIZES.iter().map(|f| f.0)).collect()
}
fn black(s: &str) -> Result<(), String> {
    settings::parse_black(s).map(|_| ())
}
fn ratio(s: &str) -> Result<(), String> {
    settings::parse_ratio(s).map(|_| ())
}
fn base(s: &str) -> Result<(), String> {
    settings::parse_base(s).map(|_| ())
}

/// The settings with a control, in their order on the panel.
const CONTROLS: &[Control] = &[
    control("black-point", "Black point", G::Tone, W::Negative, K::Point(0, |a| a.black_point.0.clone()), "The film density rendered black; auto: measured on the roll (Black clip %). Pick: click in the frame view what should be black"),
    control("white-point", "White point", G::Tone, W::Negative, K::Point(1, |a| a.white_point.0.clone()), "The film density rendered white (the exposure then 0 when auto); auto: measured on the roll (White clip %). Pick: click in the frame view what should be white"),
    control("contrast", "Contrast", G::Tone, W::Always, K::Number(-1.0..=1.0, 0.02, |a| a.contrast), "Contrast around middle grey, on the luminance (hues stay)"),
    control("curve", "Curve", G::Tone, W::Always, K::Curve, "The gray levels of the positive, in (across) and out (up), the frame's histogram behind: click to add a point, drag it, double-click or right-click to remove it; on the luminance, hues stay"),
    control("local", "Local tone", G::Tone, W::Always, K::Number(0.0..=1.0, 0.02, |a| a.local), "Dodge and burn: large bright and dark areas towards middle grey, the detail kept"),
    control("clarity", "Clarity", G::Tone, W::Always, K::Number(0.0..=1.0, 0.02, |a| a.clarity), "Local contrast: mid-scale texture brought out, no halos, grain left alone"),
    control("shoulder", "Shoulder", G::Tone, W::Always, K::Number(0.0..=1.0, 0.02, |a| a.shoulder), "Highlights above this knee roll off to white instead of clipping; 1: off"),
    control("preserve-hue", "Keep hue", G::Tone, W::Color, K::Number(0.0..=1.0, 0.02, |a| a.preserve_hue), "How much the shoulder keeps the hue of bright colors (an orange sunset stays orange); 0: channel by channel"),
    control("saturation", "Saturation", G::Color, W::Color, K::Number(-1.0..=1.0, 0.02, |a| a.saturation), "-1: gray, 1: twice the chroma, hue and luminance kept"),
    control("vibrance", "Vibrance", G::Color, W::Color, K::Number(-1.0..=1.0, 0.02, |a| a.vibrance), "Saturation of the muted colors only: skin and foliage gain, vivid colors stay"),
    control("restore", "Restore faded colors", G::Color, W::Color, K::Number(0.0..=1.0, 0.02, |a| a.restore), "Old film whose dyes faded: each layer matched to the least faded one, the lost contrast and colors given back; 0: off"),
    control("balance", "Balance", G::Color, W::Color, K::Rgb(-1.0..=1.0, |a| a.balance), "Stops per channel on top of the automatic balance: +R warms, -G removes green"),
    control("rotate", "Rotate", G::Geometry, W::Always, K::Choice(rotations, "auto"), "auto: the roll's vote, a frame turned on its own only on a strong cue"),
    control("mirror", "Mirror", G::Geometry, W::Always, K::Switch(|a| a.mirror), "Left-right, before rotating (film scanned emulsion side up)"),
    control("crop", "Crop", G::Geometry, W::Always, K::Choice(auto_none, "auto"), "auto: the picture alone, without the film's rebate and the holder"),
    control("ratio", "Ratio", G::Geometry, W::Always, K::Text(ratio, "free"), "The picture's proportions, long side to short: a film format (135, 645, 6x7, 4x5…), W:H (3:2, 7:5) or free; the crop bar of the frame view offers them"),
    control("deskew", "Straighten", G::Geometry, W::Always, K::Choice(auto_none, "auto"), "auto: the picture's edges made straight"),
    control(FILM, "Film", G::Geometry, W::Always, K::Choice(films, "negative"), "negative: inverted; slide: the film's own colors, only exposed"),
    control(FRAME_SIZE, "Frame size", G::Geometry, W::Always, K::Choice(frame_sizes, "auto"), "The picture size for the crop when the roll has too few frames to measure it"),
    control("deblur", "Deblur", G::Sharpness, W::Always, K::Number(0.0..=20.0, 0.5, |a| a.deblur), "The scanner's blur undone, in µm on the film (try 5 to 10); 0: off"),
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
pub(super) const EXPOSURE: RangeInclusive<f32> = -3.0..=8.0;

/// The contact sheet's turns of the strips: value, name.
const TURNS: [(&str, &str); 3] = [("auto", "auto"), ("0", "as scanned"), ("180", "upside down")];

/// The contact sheet's page orientations: value, name.
const PAGES: [(&str, &str); 3] = [("auto", "auto"), ("portrait", "portrait"), ("landscape", "landscape")];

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
    v.extend(super::curve::NAMES.iter().map(|n| n.1));
    v.extend(TURNS.iter().chain(&PAGES).map(|x| x.1));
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
    key == "exposure" || CONTROLS.iter().any(|c| c.key == key && matches!(c.kind, Kind::Number(..) | Kind::Point(..)))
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
            Kind::Number(range, step, get) => {
                let mut v = get(args);
                let r = pointer_slider(ui, slider(&mut v, range.clone()).fixed_decimals(decimals(*step * FINE)), label).on_hover_text(t(c.hint));
                // Double-clicked: the roll's default, or the frame back to
                // the roll's.
                if r.double_clicked() {
                    *out = Some(None);
                } else if r.changed() {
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
                // The channel's letter, in its color, before its slider: the
                // values in the column of the others.
                let (sw, h) = (ui.spacing().slider_width, ui.spacing().interact_size.y);
                ui.spacing_mut().slider_width = sw - LETTER_W - ui.spacing().item_spacing.x;
                for (k, (name, color)) in CHANNELS.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let l = ui.add_sized([LETTER_W, h], egui::Label::new(egui::RichText::new(*name).color(*color).strong()));
                        let r = pointer_slider(ui, slider(&mut v[k], range.clone()).step_by(0.01), l.id).on_hover_text(t(c.hint));
                        if r.double_clicked() {
                            v[k] = 0.0;
                            moved = true;
                        }
                        moved |= r.changed();
                    });
                }
                ui.spacing_mut().slider_width = sw;
                if moved {
                    let v = v.map(|x| round(x) as f32);
                    *out = Some((frame.is_some() || v != [0.0; 3]).then(|| toml::Value::String(format!("{},{},{}", v[0], v[1], v[2]))));
                }
            }
            Kind::Point(end, get) => self.point_widget(ui, c, *end, get(args), frame, label, out),
            // The graph and the presets under the row, as wide as the panel
            // (`curve_graph`).
            Kind::Curve => {}
            Kind::Text(check, hint) => {
                let tk = text_key(frame, c.key);
                let mut text = self.panel.texts.get(&tk).cloned().unwrap_or_else(|| self.text_of(frame, c.key).unwrap_or_default());
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(150.0).hint_text(t(hint))).labelled_by(label).on_hover_text(t(c.hint));
                if r.changed() {
                    let t = text.trim();
                    if t.is_empty() {
                        *out = Some(None);
                    } else if check(t).is_ok() {
                        *out = Some(Some(toml::Value::String(t.to_string())));
                    }
                    self.panel.texts.insert(tk, text);
                } else if r.lost_focus() {
                    self.panel.texts.remove(&tk);
                }
            }
        }
    }

    /// The black (`end` 0) or white (1) point's widget: their mean on a
    /// slider; auto (the roll's alone: a frame's is its own or the roll's)
    /// and Pick; each channel's density (color).
    #[allow(clippy::too_many_arguments)]
    fn point_widget(&mut self, ui: &mut egui::Ui, c: &Control, end: usize, set: Option<Vec<f32>>, frame: Option<u32>, label: egui::Id, out: &mut Option<Option<toml::Value>>) {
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
                if ui.checkbox(&mut auto, tr!("auto")).on_hover_text(t(c.hint)).changed() {
                    *out = Some((!auto).then(|| point_value(&v)));
                }
            }
            let busy = self.frames.iter().all(|f| f.proxy.is_none()) || self.work.analysis.is_none();
            let hint = if end == 0 { tr!("Click in the frame view what should be black (Shift+B)") } else { tr!("Click in the frame view what should be white (Shift+W)") };
            if ui.add_enabled(!busy, egui::Button::new(tr!("Pick"))).on_hover_text(hint).clicked() {
                self.start_pick(end, frame);
            }
        });
        if v.len() == 3 {
            ui.horizontal(|ui| {
                if measured {
                    weak(ui);
                }
                ui.spacing_mut().interact_size.x = 0.0;
                ui.spacing_mut().item_spacing.x = 3.0;
                // Each channel's letter in its color, then its density.
                for (k, x) in v.iter_mut().enumerate() {
                    ui.label(egui::RichText::new(CHANNELS[k].0).color(CHANNELS[k].1).small());
                    let d = egui::DragValue::new(x).range(0.0..=4.0).speed(0.002).fixed_decimals(3);
                    moved |= ui.add(d).labelled_by(label).on_hover_text(t(c.hint)).changed();
                    ui.add_space(4.0);
                }
            });
        }
        if moved {
            *out = Some(Some(point_value(&v)));
        }
    }

    /// The curves to choose from (the classic ones, then the user's), the
    /// one shown matching `curve`; the current one kept under a name, or
    /// the user's shown deleted. A choice sets `out`: a classic curve by
    /// its name, the user's by its points.
    fn curve_presets(&mut self, ui: &mut egui::Ui, curve: &plenka_filmscan::curve::Curve, frame: Option<u32>, out: &mut Option<Option<toml::Value>>) {
        let classic = curve.name_of();
        let mine = self.curves.name_of(curve).map(str::to_string);
        let shown = match (classic, &mine) {
            (Some(id), _) => super::curve::NAMES.iter().find(|n| n.0 == id).map_or(id.to_string(), |n| t(n.1).to_string()),
            (None, Some(name)) => name.clone(),
            (None, None) => tr!("custom").to_string(),
        };
        let mut chosen: Option<toml::Value> = None;
        ui.horizontal(|ui| {
            let label = ui.label(tr!("Preset"));
            egui::ComboBox::from_id_salt(("curve-preset", frame))
                .selected_text(shown)
                .width(100.0)
                // Tall enough for the classic curves and a few of the
                // user's without scrolling.
                .height(480.0)
                .show_ui(ui, |ui| {
                    for &(id, name) in super::curve::NAMES {
                        if ui.selectable_label(classic == Some(id), t(name)).clicked() {
                            chosen = Some(toml::Value::String(id.to_string()));
                        }
                    }
                    if !self.curves.list.is_empty() {
                        ui.separator();
                    }
                    for (name, c) in &self.curves.list {
                        if ui.selectable_label(mine.as_deref() == Some(name), name).clicked() {
                            chosen = Some(toml::Value::String(c.text()));
                        }
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text(tr!("Classic curves, and yours (kept in your configuration folder)"));
            if self.panel.curve_name.is_none() && ui.button(tr!("Save…")).on_hover_text(tr!("Keep this curve under a name, for any roll")).clicked() {
                self.panel.curve_name = Some(mine.clone().unwrap_or_default());
                self.panel.curve_error = None;
            }
            if let Some(name) = mine.as_deref().filter(|_| self.panel.curve_name.is_none())
                && ui.button(tr!("Remove")).on_hover_text(tr!("Remove {} from your curves", name)).clicked()
            {
                self.curves.remove(name);
                self.save_curves();
            }
        });
        if let Some(v) = chosen {
            let identity = v.as_str().is_some_and(|s| plenka_filmscan::curve::Curve::parse(s).is_ok_and(|c| c.is_identity()));
            *out = Some((frame.is_some() || !identity).then_some(v));
        }
        if let Some(mut name) = self.panel.curve_name.take() {
            let mut keep = true;
            ui.horizontal(|ui| {
                let label = ui.label(tr!("Name"));
                let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(100.0)).labelled_by(label.id);
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button(tr!("Save")).clicked() || enter {
                    match self.curves.set(name.trim(), curve) {
                        Ok(()) => {
                            self.save_curves();
                            keep = false;
                        }
                        Err(e) => self.panel.curve_error = Some(format!("{e:#}")),
                    }
                }
                if ui.button(tr!("Cancel")).clicked() {
                    keep = false;
                }
            });
            if keep {
                self.panel.curve_name = Some(name);
                if let Some(e) = &self.panel.curve_error {
                    notice::error(ui, e.clone());
                }
            } else {
                self.panel.curve_error = None;
            }
        }
    }

    /// The user's curves written to their file, if they have one.
    fn save_curves(&mut self) {
        let Some(path) = self.curves_path.clone() else { return };
        match self.curves.save(&path) {
            Ok(()) => self.log.push(format!("saved {}", path.display())),
            Err(e) => self.fail(format!("{e:#}")),
        }
    }

    /// The values of the black (`end` 0) or white (1) point of the roll or
    /// of frame `frame`: those set, else the analysis' (a channel each).
    fn point_now(&self, end: usize, set: Option<&[f32]>, frame: Option<u32>) -> Vec<f32> {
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

    /// A setting was set: render again, or measure again first.
    pub(super) fn setting_changed(&mut self, key: &str, frame: Option<usize>) {
        if REMEASURE.contains(&key) {
            self.resolve();
            self.work.remeasure = match (self.work.remeasure, frame) {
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
            self.panel.active = key;
        }
        if self.panel.active == key {
            let fill = ui.visuals().selection.bg_fill.gamma_multiply(0.45);
            ui.painter().set(bg, egui::Shape::rect_filled(rect.expand(2.0), 3.0, fill));
        }
    }

    /// The steps the wheel turned over `rect` this frame (a notch a step,
    /// Shift: [`FINE`]), the scroll taken from the panel; none while the
    /// panel is scrolling (the pointer only passing over the row).
    fn wheel_over(&mut self, ui: &egui::Ui, rect: egui::Rect) -> f32 {
        if !ui.rect_contains_pointer(rect) || self.panel.scrolled.is_some_and(|t| t.elapsed() < WHEEL_GRACE) {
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
        self.panel.wheel += notches / FINE;
        let fine_steps = self.panel.wheel.trunc();
        self.panel.wheel -= fine_steps;
        fine_steps * FINE
    }

    /// The value of a number setting (or the exposure) for the roll, or
    /// frame `i`'s (its own, else what it gets), its range and step.
    pub(super) fn number(&self, frame: Option<usize>, key: &str) -> Option<(f32, RangeInclusive<f32>, f32)> {
        let res = self.resolved.as_ref().ok()?;
        let n = frame.map(|i| self.frames[i].number);
        let args = n.and_then(|n| res.frames.get(&n)).unwrap_or(&res.roll);
        if key == "exposure" {
            let roll_auto = self.work.analysis.as_ref().map_or(0.0, |a| a.analysis.exposure);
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
            Kind::Point(end, get) => Some((mean(&self.point_now(*end, get(args).as_deref(), n)), point_range(*end), POINT_STEP)),
            _ => None,
        }
    }

    /// The exposure frame `i` is rendered with.
    fn frame_exposure(&self, i: usize, roll: f32) -> f32 {
        self.work.analysis.as_ref().map_or(roll, |a| a.of_frame(self.item_of(i)).exposure)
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
        let n = frame.map(|i| self.frames[i].number);
        // A point: every channel moved alike, their balance kept.
        if let Some(Kind::Point(end, get)) = CONTROLS.iter().find(|c| c.key == key).map(|c| &c.kind) {
            let args = self.resolved.as_ref().ok().map(|r| n.and_then(|n| r.frames.get(&n)).unwrap_or(&r.roll).clone())?;
            let now = self.point_now(*end, get(&args).as_deref(), n);
            self.set(n, key, Some(point_value(&shifted(&now, new - v))));
            return Some(new);
        }
        self.set(n, key, Some(toml::Value::Float(round(new))));
        Some(new)
    }

    /// The names' column as wide as the longest name shown (with its
    /// letter, and a frame's tick), within half the panel; the sliders as
    /// wide as what is left lets them, beside their value and the row's
    /// reset.
    /// Those of the Advanced section, many and long, are its own.
    fn lay_out(&self, ui: &mut egui::Ui, film: Film, frame: bool, advanced: bool) -> Columns {
        ui.spacing_mut().interact_size.x = VALUE_W;
        let text_w = |s: &str| egui::WidgetText::from(s).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x;
        let shown = |c: &&Control| film.shows(c.when) && (!frame || PER_FRAME.contains(&c.key)) && (c.group == Group::Advanced) == advanced;
        let names = CONTROLS.iter().filter(shown).map(|c| t(c.label)).chain([tr!("Exposure")]);
        let longest = names.map(text_w).fold(0.0, f32::max);
        let sp = ui.spacing().item_spacing.x;
        let tick = if frame { ui.spacing().icon_width + ui.spacing().icon_spacing } else { 0.0 };
        // Clear of the scroll bar, which floats over the panel's edge.
        let full = ui.available_width() - SCROLL_GAP;
        let names = (longest + text_w("E") + sp + tick + 6.0).min(full * 0.5);
        let col = full - names - sp;
        ui.spacing_mut().slider_width = (col - VALUE_W - RESET_W - 2.0 * sp).max(60.0);
        Columns { names, right: ui.max_rect().left() + full }
    }

    /// A row: the setting's name in its column, then `body` beside it, top
    /// against top (a body may take several lines). The name's response,
    /// the body's result, and the row's place.
    fn row<R>(&mut self, ui: &mut egui::Ui, cols: Columns, name: impl FnOnce(&mut App, &mut egui::Ui) -> egui::Response, body: impl FnOnce(&mut App, &mut egui::Ui, egui::Id) -> R) -> (egui::Response, R, egui::Rect) {
        let h = ui.spacing().interact_size.y;
        let out = ui.horizontal_top(|ui| {
            let n = ui
                .allocate_ui_with_layout(egui::vec2(cols.names, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_size(egui::vec2(cols.names, h));
                    name(self, ui)
                })
                .inner;
            let b = ui.vertical(|ui| body(self, ui, n.id)).inner;
            (n, b)
        });
        let (n, b) = out.inner;
        (n, b, out.response.rect)
    }

    /// The curve's graph, under its row, as wide as the panel: the
    /// frame's histogram behind, the roll's (all its frames') for the
    /// roll. The setting's new value when it changed.
    /// Under it, the presets.
    fn curve_graph(&mut self, ui: &mut egui::Ui, args: &ConvertArgs, frame: Option<u32>, label: egui::Id, inherited: bool) -> Option<Option<toml::Value>> {
        let curve = args.curve.clone().unwrap_or_default();
        let hist = match frame {
            Some(n) => self.frames.iter().find(|f| f.number == n).and_then(|f| f.histogram.clone()),
            None => Histogram::mean(&self.frames.iter().filter_map(|f| f.histogram.as_ref()).collect::<Vec<_>>()),
        }
        .map(|h| h.luma);
        let side = (ui.available_width() - SCROLL_GAP).min(CURVE_MAX);
        let hint = CONTROLS.iter().find(|c| c.key == "curve").map_or("", |c| t(c.hint));
        let mut out = super::curve::editor(ui, side, &curve, hist.as_deref(), &mut self.panel.curve_drag, label, hint).map(|new| (frame.is_some() || !new.is_identity()).then(|| toml::Value::String(new.text())));
        ui.scope(|ui| {
            if inherited {
                weak(ui);
            }
            self.curve_presets(ui, &curve, frame, &mut out);
        });
        out
    }

    /// The roll's rows of the settings in `which` group.
    fn roll_rows(&mut self, ui: &mut egui::Ui, roll: &ConvertArgs, film: Film, which: Group, cols: Columns) -> Option<&'static str> {
        let mut changed = None;
        for c in CONTROLS.iter().filter(|c| c.group == which && film.shows(c.when)) {
            let set = self.settings.roll.contains_key(c.key);
            let top = ui.cursor().top();
            let (label, (mut v, rect), _) = self.row(ui, cols, |app, ui| app.name(ui, c.key, t(c.label), t(c.hint)), |app, ui, id| app.widget(ui, c, roll, None, false, id));
            if matches!(c.kind, Kind::Curve) {
                v = self.curve_graph(ui, roll, None, label.id, false).or(v);
            }
            // Its reset at the row's end, only when set: nothing moves when
            // it comes.
            let reset = set && reset_button(ui, cols, top, c.key);
            if let Some(v) = v {
                self.set(None, c.key, v);
                changed = Some(c.key);
            }
            if set && (label.double_clicked() || reset) {
                self.set(None, c.key, None);
                self.panel.texts.remove(&text_key(None, c.key));
                changed = Some(c.key);
            }
            if matches!(c.kind, Kind::Number(..) | Kind::Point(..)) {
                let steps = self.wheel_over(ui, label.rect.union(rect));
                if steps != 0.0 && self.step_setting(None, c.key, steps).is_some() {
                    changed = Some(c.key);
                }
            }
        }
        changed
    }

    /// The roll's exposure: auto (the analysis'), or stops set by hand.
    fn roll_exposure(&mut self, ui: &mut egui::Ui, roll: &ConvertArgs, auto_exposure: f32, cols: Columns) -> Option<&'static str> {
        let set = roll.exposure.0.is_some();
        let top = ui.cursor().top();
        let mut changed = None;
        let (name, (), rect) = self.row(
            ui,
            cols,
            |app, ui| app.name(ui, "exposure", tr!("Exposure"), tr!("Stops of exposure; auto: the roll's analysis")),
            |app, ui, label| {
                let mut auto = !set;
                let mut stops = roll.exposure.0.unwrap_or(auto_exposure);
                // Moved while auto: the value set by hand, auto off.
                let r = ui.scope(|ui| {
                    if auto {
                        weak(ui);
                    }
                    pointer_slider(ui, slider(&mut stops, EXPOSURE).step_by(0.05).fixed_decimals(2), label)
                });
                if r.inner.double_clicked() {
                    app.set(None, "exposure", None);
                    changed = Some("exposure");
                } else if r.inner.changed() {
                    app.set(None, "exposure", Some(toml::Value::Float(round(stops))));
                    changed = Some("exposure");
                }
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut auto, tr!("auto")).changed() {
                        let v = if auto { None } else { Some(toml::Value::Float(round(stops))) };
                        app.set(None, "exposure", v);
                        changed = Some("exposure");
                    }
                    ui.weak(tr!("analysis: {} EV", format!("{auto_exposure:+.2}")));
                });
            },
        );
        if set && (reset_button(ui, cols, top, "exposure") || name.double_clicked()) {
            self.set(None, "exposure", None);
            changed = Some("exposure");
        }
        let steps = self.wheel_over(ui, name.rect.union(rect));
        if steps != 0.0 && self.step_setting(None, "exposure", steps).is_some() {
            changed = Some("exposure");
        }
        changed
    }

    /// A group of settings under its title, folded or not (remembered); the
    /// title's reset (when one of `keys` is set) puts them all back. True
    /// when it was clicked.
    fn section(&mut self, ui: &mut egui::Ui, title: &str, default_open: bool, can_reset: bool, body: impl FnOnce(&mut App, &mut egui::Ui)) -> bool {
        let id = egui::Id::unique(("section", title));
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
        ui.add_space(4.0);
        let reset = widgets::section_header(ui, title, ui.available_width() - SCROLL_GAP, &mut state, can_reset.then(|| tr!("These settings back to their defaults (a frame's: back to the roll's)")));
        state.show_body_unindented(ui, |ui| body(self, ui));
        reset
    }

    /// The histogram at the top of the panel: the selected frame's, else
    /// the roll's (all its frames').
    pub(super) fn histogram_view(&mut self, ui: &mut egui::Ui) {
        let (hist, what) = match self.selected.and_then(|i| self.frames.get(i)) {
            Some(f) => (f.histogram.clone(), tr!("frame {}", f.number)),
            None => (Histogram::mean(&self.frames.iter().filter_map(|f| f.histogram.as_ref()).collect::<Vec<_>>()), tr!("the roll").to_string()),
        };
        histogram::show(ui, hist.as_ref(), &what, HISTOGRAM_HEIGHT);
    }

    /// Whose settings the tab edits, above them (not scrolled away): the
    /// roll's or the selected frame's, chosen, then said on a band, amber
    /// for a frame.
    pub(super) fn target_header(&mut self, ui: &mut egui::Ui) {
        let frame = self.selected.and_then(|i| self.frames.get(i)).map(|f| f.number);
        if frame.is_none() {
            self.panel.target = Target::Roll;
        }
        let frame_text = frame.map_or(tr!("Frame").to_string(), |n| tr!("Frame {}", n));
        let segments = [
            Segment::new(Target::Roll, tr!("Whole roll")).hover(tr!("The settings of every frame (V)")),
            Segment::new(Target::Frame, frame_text).hover(tr!("The selected frame's own settings, over the roll's (V)")).enabled(frame.is_some()),
        ];
        widgets::segmented(ui, &mut self.panel.target, &segments, true);
        ui.add_space(4.0);
        match (self.panel.target, frame) {
            (Target::Frame, Some(n)) => {
                let (fill, color) = widgets::accent(ui);
                widgets::band(ui, fill, color, tr!("Only frame {}: what you change is its own; unticked settings follow the roll", n)).on_hover_text(t(OWN));
            }
            _ => {
                let own: Vec<String> = self
                    .frames
                    .iter()
                    .filter(|f| self.settings.frames.get(&f.number).is_some_and(|t| t.keys().any(|k| !NOT_COPIED.contains(&k.as_str()))))
                    .map(|f| f.number.to_string())
                    .collect();
                let mut text = tr!("Whole roll: what you change applies to its {} frames", self.frames.len());
                if !own.is_empty() {
                    text = format!("{text}\n{}", tr!("with settings of their own: {}", own.join(", ")));
                }
                let v = ui.visuals();
                let (fill, color) = (v.widgets.inactive.weak_bg_fill, v.text_color());
                widgets::band(ui, fill, color, text);
            }
        }
    }

    /// The Settings tab: the whole roll's, or the selected frame's.
    pub(super) fn settings_panel(&mut self, ui: &mut egui::Ui) {
        let Ok(res) = &self.resolved else {
            let e = self.resolved.as_ref().err().cloned().unwrap_or_default();
            notice::error(ui, e);
            return;
        };
        let roll = res.roll.clone();
        let film = self.film();
        let auto_exposure = self.work.analysis.as_ref().map_or(0.0, |a| a.analysis.exposure);
        if self.panel.target == Target::Frame {
            self.frame_panel(ui, auto_exposure, film);
            return;
        }
        if let Some(an) = &self.work.analysis {
            if roll.per_frame {
                ui.weak(tr!("each frame analysed alone"));
            } else if let (Some(w), Some(h)) = an.size {
                ui.weak(tr!("picture {} mm", format!("{w:.1} x {h:.1}")));
            }
        }
        let mut changed = None;
        for &(group, name) in GROUPS {
            if !CONTROLS.iter().any(|c| c.group == group && film.shows(c.when)) {
                continue;
            }
            let cols = self.lay_out(ui, film, false, group == Group::Advanced);
            let title = if group == Group::Advanced { tr!("Advanced") } else { t(name) };
            let keys = group_keys(group, film, false);
            let can_reset = keys.iter().any(|k| self.settings.roll.contains_key(*k));
            let reset = self.section(ui, title, group != Group::Advanced, can_reset, |app, ui| {
                if group == Group::Tone {
                    changed = app.roll_exposure(ui, &roll, auto_exposure, cols).or(changed);
                }
                changed = app.roll_rows(ui, &roll, film, group, cols).or(changed);
            });
            if reset {
                for &k in &keys {
                    self.set(None, k, None);
                    self.panel.texts.remove(&text_key(None, k));
                }
                changed = Some(first_to_measure(&keys));
            }
        }
        if let Some(key) = changed {
            self.setting_changed(key, None);
        }
        ui.add_space(8.0);
        ui.separator();
        egui::CollapsingHeader::new(tr!("Export")).id_salt("export").default_open(true).show(ui, |ui| self.export_panel(ui));
    }

    /// The positives' names, the recipes the roll is exported by, and the
    /// contact sheet: the roll's settings (saved in plenka.toml), which
    /// change no preview.
    fn export_panel(&mut self, ui: &mut egui::Ui) {
        let Ok(res) = &self.resolved else { return };
        let roll = res.roll.clone();
        // The recipes ticked: the roll's, else the user's default ones.
        let chosen: Vec<String> = if roll.export.is_empty() { self.recipes.default.clone() } else { roll.export.clone() };
        let mut set = None;
        egui::Grid::new("export").num_columns(2).min_col_width(84.0).show(ui, |ui| {
            // Each row drawn; the last one changed wins, as one change
            // comes at a time.
            let name = self.name_row(ui, &roll);
            let recipes = self.recipe_rows(ui, &chosen);
            let contact = self.contact_rows(ui, &roll);
            set = contact.or(recipes).or(name);
        });
        if let Some((key, v)) = set {
            self.set(None, key, v);
            self.resolve();
        }
        self.export_files(ui, &roll);
    }

    /// The positives' name (`--name`), typed: the setting it changes.
    fn name_row(&mut self, ui: &mut egui::Ui, roll: &ConvertArgs) -> Option<Change> {
        let mut set = None;
        let label = ui.label(tr!("Name"));
        let tk = text_key(None, "name");
        let mut text = self.panel.texts.get(&tk).cloned().unwrap_or_else(|| roll.name.clone().unwrap_or_else(|| plenka_roll::files::NAME.into()));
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
            self.panel.texts.insert(tk, text);
        } else if r.lost_focus() {
            self.panel.texts.remove(&tk);
        }
        ui.end_row();
        set
    }

    /// A box per recipe, the roll's ticked; those the roll names that do
    /// not exist; the recipes' window. The setting changed.
    fn recipe_rows(&mut self, ui: &mut egui::Ui, chosen: &[String]) -> Option<Change> {
        let mut set = None;
        let mut label = Some(ui.label(tr!("Recipes")));
        for recipe in &self.recipes.list {
            if label.is_none() {
                ui.label("");
            }
            label = None;
            let mut on = chosen.contains(&recipe.name);
            // The last one stays: a roll is exported by one at least.
            let last = on && chosen.len() == 1;
            let check = ui
                .add_enabled(!last, egui::Checkbox::new(&mut on, &recipe.name))
                .on_hover_text(format!("{}/: {}", recipe.folder, recipe.summary()))
                .on_disabled_hover_text(tr!("The roll is exported by one recipe at least"));
            if check.changed() {
                let names: Vec<toml::Value> = self.recipes.list.iter().filter(|r| if r.name == recipe.name { on } else { chosen.contains(&r.name) }).map(|r| toml::Value::String(r.name.clone())).collect();
                set = Some(("export", Some(toml::Value::Array(names))));
            }
            ui.end_row();
        }
        // Named by the roll, not among the recipes.
        for gone in chosen.iter().filter(|n| self.recipes.get(n).is_none()) {
            ui.label("");
            notice::error(ui, tr!("{}: no such recipe", gone));
            ui.end_row();
        }
        ui.label("");
        if ui.button(tr!("Recipes…")).on_hover_text(tr!("Your export recipes: what each one writes, into which folder")).clicked() {
            self.recipes_window.open = true;
        }
        ui.end_row();
        set
    }

    /// The contact sheet, and how it is laid out when asked. The setting
    /// changed.
    fn contact_rows(&mut self, ui: &mut egui::Ui, roll: &ConvertArgs) -> Option<Change> {
        let mut set = None;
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
            let hover = tr!("Turn the strips: auto, upside down when most frames are brighter at the bottom");
            set = self.choice_row(ui, tr!("Strips"), "contact-turn", &TURNS, hover).or(set);
            let hover = tr!("The page: auto, landscape when the frames are drawn larger");
            set = self.choice_row(ui, tr!("Page"), "contact-orientation", &PAGES, hover).or(set);
        }
        set
    }

    /// A row choosing the roll's `key` among `choices` (value, name), "auto"
    /// written as no key. The setting changed.
    fn choice_row(&self, ui: &mut egui::Ui, label: &str, key: &'static str, choices: &[(&'static str, &'static str)], hover: &str) -> Option<Change> {
        let mut set = None;
        let combo_label = ui.label(label);
        let now = self.settings.roll.get(key).map_or("auto".to_string(), value_text);
        let shown = choices.iter().find(|x| x.0 == now).map_or(now.as_str(), |x| t(x.1));
        egui::ComboBox::from_id_salt(key)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for &(v, n) in choices {
                    if ui.selectable_label(now == v, t(n)).clicked() {
                        set = Some((key, (v != "auto").then(|| toml::Value::String(v.into()))));
                    }
                }
            })
            .response
            .labelled_by(combo_label.id)
            .on_hover_text(hover);
        ui.end_row();
        set
    }

    /// Where the export writes: each recipe's first file, the contact
    /// sheet; or why it cannot.
    fn export_files(&self, ui: &mut egui::Ui, roll: &ConvertArgs) {
        if let Some(dir) = &self.dir {
            // The name being typed, or the one set; each recipe's first file.
            let typed = self.panel.texts.get(&text_key(None, "name")).filter(|t| !t.trim().is_empty()).map(|t| plenka_roll::files::parse_name(t.trim()).map(|_| ()));
            match (typed, self.export_outputs()) {
                (Some(Err(e)), _) | (_, Err(e)) => {
                    notice::error(ui, e);
                }
                (_, Ok(outputs)) => {
                    let mut lines: Vec<String> = outputs.first().into_iter().flatten().map(|o| o.path.strip_prefix(dir).unwrap_or(&o.path).display().to_string()).map(|p| format!("{p}…")).collect();
                    if let Some(c) = self.export_args().and_then(|a| a.contact).filter(|_| roll.contact_sheet) {
                        lines.push(c.strip_prefix(dir).unwrap_or(&c).display().to_string());
                    }
                    lines.insert(0, tr!("Into {}:", format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR)));
                    ui.label(egui::RichText::new(lines.join("\n")).weak());
                }
            }
        }
    }

    /// The frame's rows of the settings in `which` group: each one its own
    /// (a checkbox) or the roll's.
    fn frame_rows(&mut self, ui: &mut egui::Ui, i: usize, fa: &ConvertArgs, film: Film, which: Group, cols: Columns) -> Option<&'static str> {
        let n = self.frames[i].number;
        let own = self.settings.frames.get(&n).cloned().unwrap_or_default();
        let mut changed = None;
        for c in CONTROLS.iter().filter(|c| PER_FRAME.contains(&c.key) && film.shows(c.when) && c.group == which) {
            let mut on = own.contains_key(c.key);
            let inherited = !on;
            let hint = format!("{}\n{}", t(c.hint), t(OWN));
            let mut ticked = false;
            // Changed without the tick first: the change makes it its own.
            let (check, (mut v, rect), _) = self.row(
                ui,
                cols,
                |app, ui| {
                    let r = app.own_box(ui, c.key, t(c.label), &mut on, &hint);
                    ticked = r.changed();
                    r
                },
                |app, ui, id| app.widget(ui, c, fa, Some(n), inherited, id),
            );
            if matches!(c.kind, Kind::Curve) {
                v = self.curve_graph(ui, fa, Some(n), check.id, inherited).or(v);
            }
            if ticked {
                let v = if on { self.own_value(n, c, fa) } else { None };
                self.set(Some(n), c.key, v);
                self.panel.texts.remove(&text_key(Some(n), c.key));
                changed = Some(c.key);
            }
            // Its own number: where the roll's is, marked on the rail.
            if let (true, Kind::Number(range, _, get), Ok(res)) = (on, &c.kind, &self.resolved) {
                roll_mark(ui, rect, get(&res.roll), range.clone());
            }
            if let Some(v) = v {
                self.set(Some(n), c.key, v);
                changed = Some(c.key);
            }
            if matches!(c.kind, Kind::Number(..) | Kind::Point(..)) {
                let steps = self.wheel_over(ui, check.rect.union(rect));
                if steps != 0.0 && self.step_setting(Some(i), c.key, steps).is_some() {
                    changed = Some(c.key);
                }
            }
        }
        changed
    }

    /// Frame `i`'s exposure: its own, or the roll's (the analysis', with
    /// the frame's adaptation).
    fn frame_exposure_row(&mut self, ui: &mut egui::Ui, i: usize, fa: &ConvertArgs, frame_exposure: f32, cols: Columns) -> Option<&'static str> {
        let n = self.frames[i].number;
        let mut on = self.settings.frames.get(&n).is_some_and(|t| t.contains_key("exposure"));
        let was = on;
        let mut stops = fa.exposure.0.filter(|_| on).unwrap_or(frame_exposure);
        let mut changed = None;
        let mut ticked = false;
        let (check, r, _) = self.row(
            ui,
            cols,
            |app, ui| {
                let r = app.own_box(ui, "exposure", tr!("Exposure"), &mut on, t(OWN));
                ticked = r.changed();
                r
            },
            |_, ui, label| {
                ui.scope(|ui| {
                    if !was {
                        weak(ui);
                    }
                    pointer_slider(ui, slider(&mut stops, EXPOSURE).step_by(0.05).fixed_decimals(2), label)
                })
                .inner
            },
        );
        if ticked {
            self.set(Some(n), "exposure", on.then(|| toml::Value::Float(round(stops))));
            changed = Some("exposure");
        }
        if r.double_clicked() {
            self.set(Some(n), "exposure", None);
            changed = Some("exposure");
        } else if r.changed() {
            self.set(Some(n), "exposure", Some(toml::Value::Float(round(stops))));
            changed = Some("exposure");
        }
        if on {
            roll_mark(ui, r.rect, frame_exposure, EXPOSURE);
        }
        let steps = self.wheel_over(ui, check.rect.union(r.rect));
        if steps != 0.0 && self.step_setting(Some(i), "exposure", steps).is_some() {
            changed = Some("exposure");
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
            Kind::Point(end, get) => Some(point_value(&self.point_now(*end, get(fa).as_deref(), Some(n)))),
            Kind::Curve => Some(toml::Value::String(fa.curve.clone().unwrap_or_default().text())),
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
        if let Some(e) = &self.frames[i].error {
            notice::error(ui, e.clone());
        }
        if let Some(d) = self.frames[i].dirt {
            let text = tr!("dust: {}", super::dust(d));
            if d.too_much(&roll) {
                notice::warning(ui, tr!("{}: clean the film and scan it again", text));
            } else {
                ui.label(text);
            }
        }
        if let Some(focus) = self.focus_of(i, self.focus_median()) {
            let text = super::focus_text(focus);
            let r = if focus.1 < super::SOFT { notice::warning(ui, tr!("{}: soft, or little detail", text)) } else { ui.label(text) };
            r.on_hover_text(tr!("How much fine detail the scan holds, against the roll's other frames: low for a soft frame (focus, movement), and also for a picture with little detail (sky, a plain wall)"));
        }
        if let Some(s) = self.frames[i].measured.as_ref().and_then(|m| m.skew) {
            ui.label(tr!("straightened {}° / {}°", format!("{:+.2}", -s.horizontal), format!("{:+.2}", -s.vertical)));
        }
        if let Some((l, t, w, h)) = fa.picture {
            ui.horizontal(|ui| {
                ui.label(tr!("picture by hand {} mm", format!("{w:.1} x {h:.1}")))
                    .on_hover_text(tr!("at {} mm in the straightened scan; drawn in the Negative view or on the positive (K)", format!("{l:.1}, {t:.1}")));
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
        for &(group, name) in GROUPS {
            if group != Group::Tone && !CONTROLS.iter().any(|c| c.group == group && PER_FRAME.contains(&c.key) && film.shows(c.when)) {
                continue;
            }
            let cols = self.lay_out(ui, film, true, group == Group::Advanced);
            let title = if group == Group::Advanced { tr!("Advanced") } else { t(name) };
            let keys = group_keys(group, film, true);
            let can_reset = keys.iter().any(|k| own.contains_key(*k));
            let reset = self.section(ui, title, group != Group::Advanced, can_reset, |app, ui| {
                if group == Group::Tone {
                    changed = app.frame_exposure_row(ui, i, &fa, frame_exposure, cols).or(changed);
                }
                changed = app.frame_rows(ui, i, &fa, film, group, cols).or(changed);
            });
            if reset {
                for &k in &keys {
                    self.set(Some(n), k, None);
                    self.panel.texts.remove(&text_key(Some(n), k));
                }
                changed = Some(first_to_measure(&keys));
            }
        }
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
        self.panel.texts.retain(|k, _| !k.starts_with(&format!("{n}:")));
        self.setting_changed(measured.unwrap_or_default(), Some(i));
    }
}

/// The range of a black (`end` 0) or white (1) point's slider, density.
fn point_range(end: usize) -> RangeInclusive<f32> {
    if end == 0 { 0.0..=1.5 } else { 0.0..=3.5 }
}

/// A point's step for the keys and the wheel, density.
const POINT_STEP: f32 = 0.01;

fn mean(v: &[f32]) -> f32 {
    v.iter().sum::<f32>() / v.len().max(1) as f32
}

/// Densities `v` each moved by `by`, within what a point takes.
fn shifted(v: &[f32], by: f32) -> Vec<f32> {
    v.iter().map(|x| (x + by).clamp(0.0, 4.0)).collect()
}

/// Densities as the setting has them: one, or r,g,b, to the thousandth.
pub(super) fn point_value(v: &[f32]) -> toml::Value {
    toml::Value::String(v.iter().map(|x| format!("{}", (x * 1000.0).round() / 1000.0)).collect::<Vec<_>>().join(","))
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

/// The values' boxes' width, points (0.00, 0.000 and 1.000 alike).
const VALUE_W: f32 = 52.0;
/// A row's reset button, square, points.
const RESET_W: f32 = 18.0;
/// The channel letter before each slider of the balance, points.
const LETTER_W: f32 = 12.0;
/// The curve's graph at most, points.
const CURVE_MAX: f32 = 300.0;
/// The histogram's height, points.
const HISTOGRAM_HEIGHT: f32 = 84.0;
/// Room left on the right for the scroll bar, points.
const SCROLL_GAP: f32 = 12.0;

/// The decimals shown of a value moved by `step` (a fine step seen).
fn decimals(step: f32) -> usize {
    (-step.log10()).ceil().clamp(0.0, 4.0) as usize
}

/// The channels' letters and colors.
const CHANNELS: [(&str, egui::Color32); 3] = [("R", egui::Color32::from_rgb(232, 96, 86)), ("G", egui::Color32::from_rgb(104, 196, 104)), ("B", egui::Color32::from_rgb(96, 146, 244))];

/// The panel's columns: the names' width; the right end of the rows.
#[derive(Clone, Copy)]
struct Columns {
    names: f32,
    right: f32,
}

/// The keys of the settings of `group` shown for `film` (a frame's: those
/// a frame has), the exposure with the tone's.
fn group_keys(group: Group, film: Film, frame: bool) -> Vec<&'static str> {
    let exposure = (group == Group::Tone).then_some("exposure");
    exposure.into_iter().chain(CONTROLS.iter().filter(|c| c.group == group && film.shows(c.when) && (!frame || PER_FRAME.contains(&c.key))).map(|c| c.key)).collect()
}

/// Of settings put back, one the frames are measured again for if there
/// is one (it also renders), else the first.
fn first_to_measure(keys: &[&'static str]) -> &'static str {
    keys.iter().copied().find(|k| REMEASURE.contains(k)).or(keys.first().copied()).unwrap_or_default()
}

/// The reset of setting `key`, at the right end of the row whose top is
/// `top`: a round arrow. True when clicked.
fn reset_button(ui: &egui::Ui, cols: Columns, top: f32, key: &str) -> bool {
    let h = ui.spacing().interact_size.y;
    let rect = egui::Rect::from_center_size(egui::pos2(cols.right - RESET_W / 2.0, top + h / 2.0), egui::vec2(RESET_W, RESET_W));
    let resp = ui.interact(rect, egui::Id::unique(("reset", key)), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("reset")));
    widgets::reset_icon(ui.painter(), rect, ui.style().interact(&resp).fg_stroke.color);
    resp.on_hover_text(tr!("Back to the default (or double-click the name or the slider)")).clicked()
}

/// The roll's value of a setting a frame has its own of, marked under the
/// rail of the frame's slider drawn in `rect` (its left as the rail's): a
/// small triangle, pointing up at the value.
fn roll_mark(ui: &egui::Ui, rect: egui::Rect, value: f32, range: RangeInclusive<f32>) {
    let s = ui.spacing();
    let height = ui.text_style_height(&egui::TextStyle::Body).max(s.interact_size.y);
    let r = height / 2.5;
    let (lo, hi) = (rect.min.x + r, rect.min.x + s.slider_width - r);
    let span = range.end() - range.start();
    if span <= 0.0 || hi <= lo {
        return;
    }
    let x = lo + ((value - range.start()) / span).clamp(0.0, 1.0) * (hi - lo);
    let y = rect.min.y + height / 2.0 + 3.0;
    let color = ui.visuals().widgets.inactive.fg_stroke.color;
    ui.painter().add(egui::Shape::convex_polygon(vec![egui::pos2(x, y), egui::pos2(x + 3.5, y + 5.0), egui::pos2(x - 3.5, y + 5.0)], color, egui::Stroke::NONE));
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
                Kind::Text(..) if c.key == "ratio" => format!("{} = \"3:2\"", c.key),
                Kind::Point(..) => format!("{} = \"0.3,0.35,0.4\"", c.key),
                Kind::Curve => format!("{} = \"0.25:0.2,0.75:0.8\"", c.key),
                Kind::Text(..) => format!("{} = \"0.001,0.001,0.001\"", c.key),
            };
            plenka_roll::settings_file::SettingsFile::parse(&text, "t").unwrap_or_else(|e| panic!("{}: {e:#}", c.key));
        }
        assert!(REMEASURE.iter().all(|k| CONTROLS.iter().any(|c| c.key == *k)));
    }
}
