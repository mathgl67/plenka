// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The settings: the roll's settings, the selected frame's, the
//! export's (all written to `plenka.toml`).
//!
//! Every conversion option of `plenka convert` that changes a positive has a
//! control here ([`CONTROLS`], the export's by hand), except the paths
//! given for one run (`--contact`, `--roll`, `--settings`).

mod curves;
mod points;
mod presets;

pub(super) use points::point_value;
pub(super) use presets::Presetting;

use crate::look;
use crate::icons::{self, Icon};
use crate::i18n::{t, tr};
use crate::keymap::{self, hint, Act};
use super::selection::ALONE;
use super::views::Aim;
use super::{notice, round, value_text, App};
use crate::widgets;
use crate::work::Which;
use super::histogram::{self, Histogram};
use points::{mean, point_range, shifted, POINT_STEP};
use eframe::egui;
use plenka_filmscan::toning::{Toning, TONERS};
use plenka_roll::convert::Dirt;
use plenka_roll::settings::{self, ConvertArgs};
use plenka_roll::settings_file::{FILM, FRAME_SIZE, PERSPECTIVE_LINES, PER_FRAME, REFERENCE, REJECT, SettingsFile, UNCOUNTED};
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
    /// A toner, or the tints of the shadows and the highlights.
    Toning,
}

/// Whose settings the panel shows, and the keys and the wheel
/// change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Target {
    #[default]
    Roll,
    /// The selected frame's own.
    Frame,
}

/// A setting changed in a panel: its key, and its value (none: unset).
pub(super) type Change = (&'static str, Option<toml::Value>);

/// The settings' state.
pub(super) struct Panel {
    /// Whose settings are edited: the roll's or the selected frame's.
    pub(super) target: Target,
    /// The setting the keys move (a number, or "exposure").
    pub(super) active: &'static str,
    /// The wheel's turn over a setting not yet a whole step.
    pub(super) wheel: f32,
    /// How far the panel is scrolled.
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
    /// The last recipe ticked was unticked: another is to be, nothing is
    /// exported nor saved until then.
    pub(super) no_recipe: bool,
    /// Only the settings changed are shown.
    pub(super) changed_only: bool,
    /// The active setting to bring into view (chosen by [ ]).
    pub(super) reveal: bool,
    /// What the foot of the panel explains.
    foot: Foot,
}

/// The setting explained at the foot of the panel: the one the pointer rests
/// on, else the active one.
#[derive(Default)]
struct Foot {
    /// The one under the pointer, in this frame.
    over: Option<&'static str>,
    /// The one it came on, and when: only passed over, on the way to the
    /// foot, it is not explained.
    came: Option<(&'static str, f64)>,
    /// The one it rested on, and the one active then.
    rested: Option<(&'static str, &'static str)>,
}

/// How long the pointer rests on a setting before it is explained, seconds.
const REST: f64 = 0.25;

impl Default for Panel {
    fn default() -> Panel {
        Panel { target: Target::default(), active: "exposure", wheel: 0.0, offset: 0.0, texts: Default::default(), curve_drag: None, curve_name: None, curve_error: None, no_recipe: false, changed_only: false, reveal: false, foot: Foot::default() }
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
    /// Where `--dust` works: B&W negatives, color without an infrared pass.
    Specks,
    /// Negatives: slides are not analysed.
    Negative,
    ColorNegative,
    ColorSlide,
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    /// What most rolls need, first.
    Essentials,
    Tone,
    Color,
    /// The film itself, and how the roll is analysed.
    Film,
    Geometry,
    Sharpness,
    Cleaning,
}

/// The groups in their order: their title, whether they are unfolded until
/// the user folds them.
const GROUPS: &[(Group, &str, bool)] = &[
    (Group::Essentials, "Essentials", true),
    (Group::Tone, "Tone", true),
    (Group::Color, "Color", true),
    (Group::Film, "Film", false),
    (Group::Geometry, "Geometry", false),
    (Group::Sharpness, "Sharpness", false),
    (Group::Cleaning, "Cleaning", false),
];

/// A setting: its option, label, help, place and how it is edited.
struct Control {
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    group: Group,
    /// Under the group's **More**: seldom needed.
    more: bool,
    when: When,
    kind: Kind,
}

const fn control(key: &'static str, label: &'static str, group: Group, when: When, kind: Kind, hint: &'static str) -> Control {
    Control { key, label, hint, group, more: false, when, kind }
}

/// A [`control`] under its group's **More**.
const fn more(key: &'static str, label: &'static str, group: Group, when: When, kind: Kind, hint: &'static str) -> Control {
    Control { key, label, hint, group, more: true, when, kind }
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
    control("contrast", "Contrast", G::Essentials, W::Always, K::Number(plenka_filmscan::tone::CONTRAST, 0.02, |a| a.contrast), "Contrast around middle grey, on the luminance (hues stay)"),
    control("black-point", "Black point", G::Essentials, W::Negative, K::Point(0, |a| a.black_point.0.clone()), "The film density rendered black; auto: measured on the roll (Black clip %). Pick: click in the frame view what should be black"),
    control("white-point", "White point", G::Essentials, W::Negative, K::Point(1, |a| a.white_point.0.clone()), "The film density rendered white (the exposure then 0 when auto); auto: measured on the roll (White clip %). Pick: click in the frame view what should be white"),
    control("saturation", "Saturation", G::Essentials, W::Color, K::Number(-1.0..=1.0, 0.02, |a| a.saturation), "-1: gray, 1: twice the chroma, hue and luminance kept"),
    control("balance", "Balance", G::Essentials, W::Color, K::Rgb(-1.0..=1.0, |a| a.balance), "Stops per channel on top of the automatic balance: +R warms, -G removes green"),
    control("curve", "Curve", G::Tone, W::Always, K::Curve, "The gray levels of the positive, in (across) and out (up), the frame's histogram behind: click to add a point, drag it, double-click or right-click to remove it; on the luminance, hues stay"),
    control("local", "Local tone", G::Tone, W::Always, K::Number(0.0..=1.0, 0.02, |a| a.local), "Dodge and burn: large bright and dark areas towards middle grey, the detail kept"),
    control("highlights", "Highlights", G::Tone, W::Always, K::Number(-1.0..=1.0, 0.02, |a| a.highlights), "The light areas alone: below 0 darker, a sky nearly white gets its clouds back; above, lighter. The rest and the colors stay"),
    control("shadows", "Shadows", G::Tone, W::Always, K::Number(-1.0..=1.0, 0.02, |a| a.shadows), "The dark areas alone: above 0 lighter, what lies in the dark shows; below, darker. The rest and the colors stay"),
    control("clarity", "Clarity", G::Tone, W::Always, K::Number(0.0..=1.0, 0.02, |a| a.clarity), "Local contrast: mid-scale texture brought out, no halos, grain left alone"),
    control("vignette", "Vignette", G::Tone, W::Always, K::Number(-3.0..=3.0, 0.1, |a| a.vignette), "The picture's corners darker (negative) or lighter, in stops, as burnt in under the enlarger; it follows the crop; 0: off (not on DNG)"),
    control("vignette-size", "Vignette size", G::Tone, W::Always, K::Number(0.0..=1.0, 0.02, |a| a.vignette_size), "How much of the picture the vignette leaves alone, from the center to the corners; smaller: a wider, softer fall-off"),
    control("shoulder", "Shoulder", G::Tone, W::Always, K::Number(0.0..=1.0, 0.02, |a| a.shoulder), "Highlights above this knee fade to white instead of clipping: the lower, the more gently; 1: off"),
    control("preserve-hue", "Keep hue", G::Tone, W::Color, K::Number(0.0..=1.0, 0.02, |a| a.preserve_hue), "How much the shoulder keeps the hue of bright colors (an orange sunset stays orange); 0: channel by channel"),
    control("toning", "Toning", G::Tone, W::Gray, K::Toning, "A black and white positive colored as a print in a toner's bath, its tones unmoved: selenium (cold shadows), sepia (warm), gold (cool highlights), selenium and gold (both), then its tints by hand. The files are in color (not on DNG)"),
    control("balance-shadows", "Shadow balance", G::Color, W::Color, K::Rgb(-1.0..=1.0, |a| a.balance_shadows), "The balance of the shadows alone, in stops: for a cast they have and the rest has not (green shadows). Middle gray stays"),
    control("balance-highlights", "Highlight balance", G::Color, W::Color, K::Rgb(-1.0..=1.0, |a| a.balance_highlights), "The balance of the highlights alone, in stops: for a cast they have and the rest has not (pink clouds). Middle gray stays"),
    control("vibrance", "Vibrance", G::Color, W::Color, K::Number(-1.0..=1.0, 0.02, |a| a.vibrance), "Saturation of the muted colors only: skin and foliage gain, vivid colors stay"),
    control("slide-color", "Slide colors", G::Color, W::ColorSlide, K::Number(0.0..=1.0, 0.02, |a| a.slide_color), "The scanner's own colors corrected, grays kept: without it, blues and greens are dull. For scans of the V700, V750, V800 and V850; 0: off"),
    control("restore", "Faded colors", G::Color, W::Color, K::Number(0.0..=1.0, 0.02, |a| a.restore), "Old film whose dyes faded: each layer matched to the least faded one, the lost contrast and colors given back; 0: off"),
    control("rotate", "Rotate", G::Geometry, W::Always, K::Choice(rotations, "auto"), "auto: the roll's vote, a frame turned on its own only on a strong cue"),
    control("angle", "Angle", G::Geometry, W::Always, K::Number(-45.0..=45.0, 0.05, |a| a.angle as f32), "Turns the picture by a few degrees, clockwise positive (a horizon made level); the crop shrinks so that no corner is empty. In the frame view's crop: drag outside the outline, or draw a level line"),
    control("mirror", "Mirror", G::Geometry, W::Always, K::Switch(|a| a.mirror), "Left-right, before rotating (film scanned emulsion side up)"),
    control("crop", "Crop", G::Geometry, W::Always, K::Choice(auto_none, "auto"), "auto: the picture alone, without the film's rebate and the holder"),
    control("ratio", "Ratio", G::Geometry, W::Always, K::Text(ratio, "free"), "The picture's proportions, long side to short: a film format (135, 645, 6x7, 4x5…), W:H (3:2, 7:5) or free; the crop tool offers them"),
    control("deskew", "Straighten", G::Geometry, W::Always, K::Choice(auto_none, "auto"), "auto: the picture's edges made straight"),
    control(FILM, "Film", G::Film, W::Always, K::Choice(films, "negative"), "negative: inverted; slide: the film's own colors, only exposed"),
    control(FRAME_SIZE, "Frame size", G::Film, W::Always, K::Choice(frame_sizes, "auto"), "The picture size for the crop when the roll has too few frames to measure it"),
    control("deblur", "Deblur", G::Sharpness, W::Always, K::Number(0.0..=20.0, 0.5, |a| a.deblur), "The scanner's blur undone, in µm on the film (try 5 to 10); 0: off"),
    control("sharpen", "Sharpen", G::Sharpness, W::Always, K::Number(0.0..=2.0, 0.05, |a| a.sharpen), "Detail added: 0 off, 0.5 moderate, 1 doubled (not on DNG)"),
    control("grain", "Grain", G::Sharpness, W::Always, K::Number(0.0..=1.0, 0.02, |a| a.grain), "Soften the luminance grain (edges kept)"),
    control("color-noise", "Color noise", G::Sharpness, W::Color, K::Number(0.0..=1.0, 0.02, |a| a.color_noise), "Remove the color speckle of the grain"),
    control("dust", "Dust specks", G::Cleaning, W::Specks, K::Switch(|a| a.dust), "Remove dust specks, without infrared (color: the small ones on even areas; look at the result at 100%)"),
    control("film-gamma", "Film gamma", G::Film, W::Negative, K::Number(0.3..=1.2, 0.01, |a| a.film_gamma), "Film contrast: about 0.55-0.7 for normal development (lower: more contrast)"),
    control("base", "Film base", G::Film, W::Negative, K::Text(base, "measured"), "Film base transmission: one value (B&W) or r,g,b; empty: measured on the roll"),
    more("neutral-mids", "Neutral mids", G::Color, W::ColorNegative, K::Number(0.0..=1.0, 0.02, |a| a.neutral_mids), "How much the near-gray midtones are made neutral (removes a cast); 0: off"),
    more("black-clip", "Black clip %", G::Tone, W::Negative, K::Number(0.0..=2.0, 0.05, |a| a.black_clip as f32), "Percent of pixels clipped to black"),
    more("white-clip", "White clip %", G::Tone, W::Negative, K::Number(0.0..=2.0, 0.05, |a| a.white_clip as f32), "Percent of pixels clipped to white"),
    control("frame-exposure", "Even out", G::Tone, W::Always, K::Number(0.0..=1.0, 0.05, |a| a.frame_exposure), "How far each frame's automatic exposure goes from the roll's (0: a dark frame stays dark) to its own (1: every frame as light); not with a white point set by hand"),
    more("adapt", "Adapt frames", G::Film, W::Always, K::Number(0.0..=1.0, 0.05, |a| a.adapt), "How far each frame's black and white points go from the roll's (0) to its own (1); not with Each frame alone"),
    more("per-frame", "Each frame alone", G::Film, W::Always, K::Switch(|a| a.per_frame), "Analyse each frame alone (its own film base, black and white points, contrast, exposure, crop and orientation) instead of the roll as a whole: for frames of different films or test strips"),
    more("sharpen-radius", "Sharpen µm", G::Sharpness, W::Always, K::Number(2.0..=40.0, 1.0, |a| a.sharpen_radius), "Sharpening radius on the film, µm (the V850 resolves about 10)"),
    more("sharpen-threshold", "Sharpen threshold", G::Sharpness, W::Always, K::Number(0.0..=0.1, 0.002, |a| a.sharpen_threshold), "Fainter detail is not sharpened (spares grain and noise)"),
    control("ice-width", "Infrared mm", G::Cleaning, W::Infrared, K::Number(0.1..=1.5, 0.05, |a| a.ice_width as f32), "Infrared cleaning: widest defect removed, mm"),
    control("ice-threshold", "Infrared threshold", G::Cleaning, W::Infrared, K::Number(0.01..=0.3, 0.005, |a| a.ice_threshold), "Infrared cleaning: drop in infrared that marks a defect"),
    more("dust-size", "Dust mm", G::Cleaning, W::Gray, K::Number(0.1..=2.0, 0.05, |a| a.dust_args.dust_size as f32), "Largest speck removed, mm"),
    more("dust-strength", "Dust strength", G::Cleaning, W::Specks, K::Number(1.0..=20.0, 0.5, |a| a.dust_args.dust_strength), "Detection threshold (higher removes less)"),
    more("dust-uniformity", "Dust uniformity", G::Cleaning, W::Specks, K::Number(0.0..=30.0, 1.0, |a| a.dust_args.dust_uniformity), "Contrast required over the speck's surroundings (higher spares highlights); 0: off"),
    more("dust-warn", "Dusty over %", G::Cleaning, W::Infrared, K::Number(0.0..=10.0, 0.1, |a| a.dust_warn as f32), "Mark frames with more than this percent repaired by infrared (clean rolls: 0.2-0.6); 0: off"),
    more("dust-warn-specks", "Dusty over /cm²", G::Cleaning, W::Specks, K::Number(0.0..=100.0, 1.0, |a| a.dust_warn_specks as f32), "Mark frames with more specks removed per cm² (clean rolls: about 5); 0: off"),
    more("black", "Black level", G::Film, W::Color, K::Text(black, "r,g,b"), "What the opaque holder reads, measured on the preview when scanned here"),
];

/// What the exposure does.
const EXPOSURE_HELP: &str = "How light the positive is, in stops (1 more: twice the light); A: measured on the roll";

/// The guide's page that tells about setting `key`.
fn page(key: &str) -> &'static str {
    let group = CONTROLS.iter().find(|c| c.key == key).map(|c| c.group);
    match key {
        "saturation" | "balance" | "preserve-hue" => "color",
        "slide-color" | FILM => "slides",
        "film-gamma" | "toning" => "black-and-white",
        FRAME_SIZE => "crop",
        _ => match group {
            None | Some(Group::Essentials | Group::Tone) => "tone",
            Some(Group::Color) => "color",
            Some(Group::Film) => "conversion",
            Some(Group::Geometry) => "crop",
            Some(Group::Sharpness) => "sharpness",
            Some(Group::Cleaning) => "dust",
        },
    }
}

/// The exposure sliders' range, stops.
pub(super) const EXPOSURE: RangeInclusive<f32> = -3.0..=8.0;

/// The part of a number's range its rail goes through: what is used, finer
/// under the pointer. The value's box takes all of it.
fn rail(key: &str, range: &RangeInclusive<f32>) -> RangeInclusive<f32> {
    match key {
        "exposure" => -2.0..=5.0,
        "angle" => -10.0..=10.0,
        "contrast" => -1.0..=1.0,
        _ => range.clone(),
    }
}

/// A choice's value as shown: "auto" and "none" translated, the others
/// (angles, formats) as written.
fn t_value(v: &str) -> String {
    match v {
        "auto" => tr!("auto").to_string(),
        "none" => tr!("none").to_string(),
        "negative" => tr!("negative").to_string(),
        "slide" => tr!("slide").to_string(),
        "selenium" => tr!("selenium").to_string(),
        "sepia" => tr!("sepia").to_string(),
        "gold" => tr!("gold").to_string(),
        "selenium-gold" => tr!("selenium and gold").to_string(),
        other => other.to_string(),
    }
}

/// The name of setting `key` within a sentence: "exposure".
pub(super) fn name_of(key: &str) -> String {
    let name = match key {
        "exposure" => tr!("Exposure"),
        "zone" => tr!("Masks"),
        "retouch" => tr!("Retouch"),
        "picture" => return tr!("crop by hand").to_string(),
        REJECT => return tr!("rejected").to_string(),
        REFERENCE => return tr!("the roll it is set on").to_string(),
        UNCOUNTED => return tr!("left out of the roll's analysis").to_string(),
        "signature" => tr!("Signature"),
        "border" => tr!("Border"),
        "perspective" => tr!("Perspective"),
        "stretch" => tr!("Stretch"),
        _ => CONTROLS.iter().find(|c| c.key == key).map_or(key, |c| t(c.label)),
    };
    // "Exposure" in a list is "exposure".
    let mut chars = name.chars();
    chars.next().into_iter().flat_map(char::to_lowercase).chain(chars).collect()
}

/// A frame's own setting in words: its name, and its value when it is short.
fn own_text(key: &str, value: &toml::Value) -> String {
    let control = CONTROLS.iter().find(|c| c.key == key);
    let name = name_of(key);
    let signed = key == "exposure" || matches!(control.map(|c| &c.kind), Some(Kind::Number(range, ..)) if *range.start() < 0.0);
    let number = value.as_float().or(value.as_integer().map(|n| n as f64));
    let shown = match (value, number) {
        (toml::Value::Array(a), _) => a.len().to_string(),
        (toml::Value::Boolean(on), _) => if *on { tr!("on") } else { tr!("off") }.to_string(),
        (_, Some(n)) if key == "rotate" => format!("{n}°"),
        // As written: no more digits than were set.
        (_, Some(n)) if signed => format!("{:+}", (n * 1000.0).round() / 1000.0),
        (_, Some(n)) => format!("{}", (n * 1000.0).round() / 1000.0),
        (v, None) => t_value(&super::value_text(v)),
    };
    let unit = if key == "rotate" && value.as_str().is_some_and(|v| v.parse::<u16>().is_ok()) { "°" } else { "" };
    if shown.chars().count() > 20 { name } else { format!("{name} {shown}{unit}") }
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
    v.extend(super::export::TURNS.iter().chain(&super::export::PAGES).map(|x| x.1));
    v.extend(presets::texts());
    v.extend([OWN, EXPOSURE_HELP]);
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
/// picture, the masks and the strokes drawn by hand are that frame's.
const NOT_COPIED: &[&str] = &["picture", "zone", "retouch", PERSPECTIVE_LINES, REJECT, UNCOUNTED];

/// Whether a frame keeps its own `key` when its settings are replaced: the
/// perspective's lines go with the perspective they made.
fn is_kept(key: &str) -> bool {
    NOT_COPIED.contains(&key) && key != PERSPECTIVE_LINES
}

/// The hint of a frame's own setting.
const OWN: &str = "Changed here, it is this frame's own; the dot before its name gives the roll's back";

/// What is asked by a setting's mark, its name double-clicked or its menu.
#[derive(Clone, Copy, PartialEq)]
enum Asked {
    /// Back to the default, or the roll's.
    Back,
    /// The value shown kept: set by hand, or the frame's own.
    Keep,
}

/// Whether a setting is set where it is edited, for its mark.
#[derive(Clone, Copy, PartialEq)]
enum State {
    /// The default, or the roll's.
    Plain,
    /// Measured (the exposure, the points): it has a value to keep.
    Auto,
    Set,
}

/// The rows of a group shown at once: those always there, those under
/// **More**, or, changed ones only, both.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Main,
    More,
    Changed,
}

/// The settings set where they are edited.
type Keys = std::collections::BTreeSet<String>;

/// Draw what follows weak: an automatic value, still editable.
pub(super) fn weak(ui: &mut egui::Ui) {
    let c = ui.visuals().weak_text_color();
    ui.visuals_mut().override_text_color = Some(c);
    ui.style_mut().visuals.widgets.inactive.fg_stroke.color = c;
}

/// Settings the frames' measurement depends on: they are measured again.
pub(super) const REMEASURE: &[&str] = &["crop", "deskew", "ice-width", "ice-threshold", "black", FILM, "ratio", "picture", "angle", "perspective", "stretch"];

/// The [`REMEASURE`] keys that change only where the picture is cut: the
/// frames are measured again without searching their lean and borders.
pub(super) const RECROP: &[&str] = &["crop", "ratio", "picture", "angle", "perspective", "stretch"];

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
            When::Specks => self.shows(When::Gray) || (self.color != Some(false) && !self.infrared),
            When::Negative => !self.slide,
            When::ColorNegative => !self.slide && self.color != Some(false),
            When::ColorSlide => self.slide && self.color != Some(false),
        }
    }
}

/// The toners to choose from; once one is chosen, the tints of the shadows
/// and of the highlights, a hue and a strength each, which make it one's own.
fn toning_widget(ui: &mut egui::Ui, now: &Toning, frame: Option<u32>, label: egui::Id, hint: &str, out: &mut Option<Option<toml::Value>>) {
    let set = |t: Toning| Some((frame.is_some() || !t.is_none()).then(|| toml::Value::String(t.text())));
    ui.vertical(|ui| {
        egui::ComboBox::from_id_salt(("toning", frame))
            .selected_text(now.name().map_or_else(|| tr!("own tints").to_string(), t_value))
            .show_ui(ui, |ui| {
                for (name, t) in std::iter::once(("none", Toning::default())).chain(TONERS) {
                    if ui.selectable_label(*now == t, t_value(name)).clicked() {
                        *out = set(t);
                    }
                }
            })
            .response
            .labelled_by(label)
            .on_hover_text(hint);
        if now.is_none() {
            return;
        }
        let mut t = *now;
        let mut moved = false;
        let (sw, h) = (ui.spacing().slider_width, ui.spacing().interact_size.y);
        ui.spacing_mut().slider_width = sw - LETTER_W - ui.spacing().item_spacing.x;
        for (tint, seen, hue, strength) in [
            (&mut t.shadows, 0.1, tr!("Hue of the shadows"), tr!("Strength in the shadows")),
            (&mut t.highlights, 0.45, tr!("Hue of the highlights"), tr!("Strength in the highlights")),
        ] {
            // The tint as it is on a gray of its end.
            let color = Toning { shadows: *tint, highlights: *tint }.of(seen).map(|v| (plenka_filmscan::negative::srgb_encode(v) * 255.0).round() as u8);
            for (v, most, name, swatch) in [(&mut tint.hue, 360.0, hue, true), (&mut tint.strength, 100.0, strength, false)] {
                ui.horizontal(|ui| {
                    let (rect, r) = ui.allocate_exact_size(egui::vec2(LETTER_W, h), egui::Sense::hover());
                    if swatch {
                        ui.painter().rect_filled(egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(LETTER_W)), 2.0, egui::Color32::from_rgb(color[0], color[1], color[2]));
                    }
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, name));
                    moved |= fine_slider(ui, v, (0.0..=most, 0.0..=most), |s| s.step_by(1.0).fixed_decimals(0), r.id).on_hover_text(name).changed();
                });
            }
        }
        ui.spacing_mut().slider_width = sw;
        if moved {
            *out = set(t);
        }
    });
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

    /// Whether the roll is known to be black and white: a frame measured
    /// has one channel.
    pub(super) fn is_bw(&self) -> bool {
        self.film().color == Some(false)
    }

    /// A setting's text as the file has it: the frame's own, else the
    /// roll's.
    fn text_of(&self, frame: Option<u32>, key: &str) -> Option<String> {
        frame.and_then(|n| self.settings.frames.get(&n)).and_then(|t| t.get(key)).or_else(|| self.settings.roll.get(key)).map(value_text)
    }

    /// The widget of setting `c`, its value from `args` (the roll's, or
    /// frame `frame`'s resolved settings); `inherited`: a frame's value
    /// taken from the roll (editable: a change makes it the frame's own,
    /// drawn in the accent). Returns the new value when it changed (`None`
    /// inside: unset).
    fn widget(&mut self, ui: &mut egui::Ui, c: &Control, args: &ConvertArgs, frame: Option<u32>, inherited: bool, label: egui::Id) -> (Option<Option<toml::Value>>, egui::Rect) {
        let mut out = None;
        let rect = ui
            .scope(|ui| {
                if frame.is_some() && !inherited {
                    look::own(ui);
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
                let places = shown_decimals(*step, v);
                let rail = rail(c.key, range);
                let r = fine_slider(ui, &mut v, (rail.clone(), range.clone()), |s| s.fixed_decimals(places), label).on_hover_text(t(c.hint));
                // Where the roll's default is (a frame's: the roll's value,
                // marked by its row).
                if frame.is_none() {
                    let film = self.film();
                    default_mark(ui, r.rect, v, get(defaults(film.slide)), rail);
                }
                // Double-clicked: the roll's default, or the frame back to
                // the roll's.
                if reset_asked(&r) {
                    *out = Some(None);
                } else if r.changed() {
                    *out = Some(Some(toml::Value::Float(tidy(v, *step))));
                }
            }
            Kind::Switch(get) => {
                let mut on = get(args);
                if widgets::checkbox(ui, &mut on, "").labelled_by(label).on_hover_text(t(c.hint)).changed() {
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
                for (k, (name, color)) in CHANNELS.into_iter().zip(look::channels(ui.visuals().dark_mode)).enumerate() {
                    ui.horizontal(|ui| {
                        let l = ui.add_sized([LETTER_W, h], egui::Label::new(egui::RichText::new(name).color(color).strong()));
                        // Several rows have these letters.
                        l.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{} {name}", t(c.label))));
                        let r = fine_slider(ui, &mut v[k], (range.clone(), range.clone()), |s| s.step_by(0.01), l.id).on_hover_text(t(c.hint));
                        if reset_asked(&r) {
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
            // The graph under the row, as wide as the panel (`curve_graph`).
            Kind::Curve => {
                let curve = args.curve.clone().unwrap_or_default();
                ui.horizontal(|ui| {
                    self.curve_presets(ui, &curve, frame, out);
                    curves::graph_button(ui);
                });
            }
            Kind::Toning => toning_widget(ui, &args.toning, frame, label, t(c.hint), out),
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

    /// A setting was set: render again, or measure again first.
    pub(super) fn setting_changed(&mut self, key: &str, frame: Option<usize>) {
        self.setting_changed_in(key, frame.into());
    }

    /// [`App::setting_changed`], for these frames.
    pub(super) fn setting_changed_in(&mut self, key: &str, frames: Which) {
        if REMEASURE.contains(&key) {
            self.keep_before();
            self.keep_references(&frames);
            self.resolve();
            // Light while every change waiting is a crop's.
            self.work.recrop = RECROP.contains(&key) && (self.work.remeasure.is_none() || self.work.recrop);
            frames.added_to(&mut self.work.remeasure);
        } else {
            self.changed_in(frames);
        }
    }

    /// The name of setting `key` at the start of its row, its mark before it
    /// (`state`), its digit after it: a number clicked becomes the active
    /// setting (the keys and the wheel move it), highlighted. In the accent
    /// when it is a `frame`'s own. What is asked of it, by the mark, a
    /// double-click or its menu.
    fn name(&mut self, ui: &mut egui::Ui, key: &'static str, label: &str, hint: &str, state: State, frame: bool) -> (egui::Response, Option<Asked>) {
        let bg = ui.painter().add(egui::Shape::Noop);
        let mut asked = None;
        let row = ui.horizontal(|ui| {
            asked = mark(ui, label, state, frame);
            let r = ui
                .scope(|ui| {
                    if frame && state == State::Set {
                        look::own(ui);
                    }
                    // The longest names are cut in a narrow panel (none with a digit or a pipette).
                    let name = egui::Label::new(label).sense(egui::Sense::click());
                    ui.add(if keymap::digit(key).is_none() && Aim::of(key).is_none() { name.truncate() } else { name })
                })
                .inner
                .on_hover_text(hint);
            self.after_name(ui, key);
            r
        });
        let r = row.inner;
        if state == State::Set && r.double_clicked() {
            asked = Some(Asked::Back);
        }
        r.context_menu(|ui| {
            let (back, keep) = if frame { (tr!("Back to the roll's"), tr!("Keep this value for the frame")) } else { (tr!("Back to the default"), tr!("Keep this value")) };
            if ui.add_enabled(state == State::Set, egui::Button::new(back)).clicked() {
                asked = Some(Asked::Back);
            }
            if ui.add_enabled(state != State::Set, egui::Button::new(keep)).clicked() {
                asked = Some(Asked::Keep);
            }
        });
        self.activate(ui, key, &r, bg, row.response.rect);
        (r, asked)
    }

    /// After a setting's name: its digit; the pipette of a black or white
    /// point, of the balance.
    fn after_name(&mut self, ui: &mut egui::Ui, key: &str) {
        if let Some(l) = keymap::digit(key) {
            ui.weak(l);
        }
        let Some(aim) = Aim::of(key) else { return };
        let ready = self.frames.iter().any(|f| f.proxy.is_some()) && self.work.analysis.is_some();
        let hint = keymap::hint(
            match aim {
                Aim::Black => tr!("Click in the frame view what should be black"),
                Aim::White => tr!("Click in the frame view what should be white"),
                Aim::Gray => tr!("Click in the frame view what should be gray"),
            },
            Act::Pipette,
        );
        if ui.add_enabled(ready, |ui: &mut egui::Ui| icons::button(ui, Icon::Pipette, tr!("Pick"), &hint)).clicked() {
            let frame = self.selected.filter(|_| self.panel.target == Target::Frame).map(|i| self.frames[i].number);
            self.start_pick(aim, frame);
        }
    }

    fn activate(&mut self, ui: &egui::Ui, key: &'static str, name: &egui::Response, bg: egui::layers::ShapeIdx, rect: egui::Rect) {
        if !stepped(key) {
            return;
        }
        if name.clicked() {
            self.panel.active = key;
        }
        if self.panel.active == key {
            // A ground, and a bar before it.
            let (v, at) = (ui.visuals(), rect.expand(2.0));
            let bar = egui::Rect::from_min_max(at.min - egui::vec2(3.0, 0.0), egui::pos2(at.min.x - 1.0, at.max.y));
            let ground = egui::Shape::rect_filled(at, look::CORNER, v.widgets.inactive.weak_bg_fill);
            ui.painter().set(bg, egui::Shape::Vec(vec![ground, egui::Shape::rect_filled(bar, 0.0, v.text_color())]));
            // Chosen by [ ]: brought into view.
            if std::mem::take(&mut self.panel.reveal) {
                name.scroll_to_me(Some(egui::Align::Center));
            }
        }
    }

    /// The numbers [ and ] go through, in the panel's order (those under
    /// **More** left out): the roll's, or those a frame has.
    pub(super) fn stepped_keys(&self) -> Vec<&'static str> {
        let (film, frame) = (self.film(), self.panel.target == Target::Frame);
        let shown = |c: &&Control| !c.more && film.shows(c.when) && (!frame || PER_FRAME.contains(&c.key)) && stepped(c.key);
        // The panel's order: the groups', then the controls' in each.
        let mut keys = vec!["exposure"];
        for &(group, ..) in GROUPS {
            keys.extend(CONTROLS.iter().filter(|c| c.group == group).filter(shown).map(|c| c.key));
        }
        keys
    }

    /// What the pipette can set for the film: slides have no points, B&W has
    /// no balance.
    pub(super) fn aims(&self) -> Vec<Aim> {
        Aim::ALL.into_iter().filter(|a| CONTROLS.iter().any(|c| c.key == a.key() && self.film().shows(c.when))).collect()
    }

    /// The active setting back: the roll's to its default, the frame's to
    /// the roll's.
    pub(super) fn reset_active(&mut self) {
        let key = self.panel.active;
        let frame = self.selected.filter(|_| self.panel.target == Target::Frame);
        // The roll's, or that of each frame selected.
        let of = frame.map(|i| if ALONE.contains(&key) { vec![i] } else { self.edited(i) });
        let numbers: Vec<Option<u32>> = of.as_ref().map_or(vec![None], |of| of.iter().map(|&i| Some(self.frames[i].number)).collect());
        let set = numbers.iter().any(|n| match n {
            Some(n) => self.settings.frames.get(n).is_some_and(|t| t.contains_key(key)),
            None => self.settings.roll.contains_key(key),
        });
        if !set {
            return;
        }
        for &n in &numbers {
            self.set(n, key, None);
            self.panel.texts.remove(&text_key(n, key));
        }
        self.setting_changed_in(key, of.map_or(Which::All, |of| Which::Frames(of.into_iter().collect())));
        self.say(match numbers[0] {
            Some(_) if numbers.len() > 1 => tr!("{}: the roll's ({} frames)", label_of(key), numbers.len()),
            Some(n) => tr!("{}: the roll's (frame {})", label_of(key), n),
            None => tr!("{}: the default (whole roll)", label_of(key)),
        });
    }

    /// The steps the wheel turned over `rect`, a setting's row, this frame (a
    /// notch a step, Shift: [`FINE`]), with Ctrl held; without it, none: the
    /// wheel scrolls the panel, whatever is under the pointer.
    fn wheel_over(&mut self, ui: &egui::Ui, rect: egui::Rect) -> f32 {
        let ctrl = |i: &egui::InputState| i.events.iter().any(|e| matches!(e, egui::Event::MouseWheel { modifiers, .. } if modifiers.command));
        if !ui.input(ctrl) || !ui.rect_contains_pointer(rect) {
            return 0.0;
        }
        // Notches, a fine one FINE of a notch (Shift).
        let notches: f32 = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::MouseWheel { unit, delta, modifiers, .. } => {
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

    /// The exposure frame `i` is rendered with; `roll`, the roll's, while it
    /// is not analysed.
    pub(super) fn frame_exposure(&self, i: usize, roll: f32) -> f32 {
        self.work.analysis.as_ref().zip(self.item_of(i)).map_or(roll, |(a, k)| a.of_frame(k).exposure)
    }

    /// Move a number setting (or the exposure) `steps` of its step, for the
    /// roll or frame `i` (which then has it as its own). Gives the new
    /// value, if it changed.
    pub(super) fn step_setting(&mut self, frame: Option<usize>, key: &str, steps: f32) -> Option<f32> {
        if frame.is_some() && !PER_FRAME.contains(&key) {
            return None;
        }
        let (v, range, step) = self.number(frame, key)?;
        let new = tidy((v + steps * step).clamp(*range.start(), *range.end()), step) as f32;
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
        self.set(n, key, Some(toml::Value::Float(tidy(new, step))));
        Some(new)
    }

    /// The names' column as wide as the longest name shown (with its mark
    /// and its digit), within what a
    /// short slider leaves; the sliders as wide as what is
    /// left lets them, beside their value: the same for the roll and a frame, so
    /// that nothing moves from one to the other.
    /// Those under **More**, many and long, have their own.
    fn lay_out(&self, ui: &mut egui::Ui, film: Film, more: bool) -> Columns {
        ui.spacing_mut().interact_size.x = VALUE_W;
        let text_w = |s: &str| egui::WidgetText::from(s).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x;
        let sp = ui.spacing().item_spacing.x;
        // What stands after a name: its digit, the pipette.
        let after = |key: &str| keymap::digit(key).map_or(0.0, |l| sp + text_w(&l)) + if Aim::of(key).is_some() { sp + icons::SIZE } else { 0.0 };
        let names = CONTROLS.iter().filter(|c| film.shows(c.when) && c.more == more).map(|c| (c.key, t(c.label))).chain((!more).then_some(("exposure", tr!("Exposure"))));
        let longest = names.map(|(key, name)| text_w(name) + after(key)).fold(0.0, f32::max);
        // Clear of the scroll bar, which floats over the panel's edge.
        let full = ui.available_width() - SCROLL_GAP;
        let names = (longest + MARK_W + sp + 6.0).min((full * 0.5).max(full - VALUE_W - 2.0 * sp - SLIDER));
        ui.spacing_mut().slider_width = (full - names - VALUE_W - 2.0 * sp).max(SLIDER);
        Columns { names }
    }

    /// A row: the setting's name in its column, then `body` beside it, top
    /// against top (a body may take several lines). The name's response and
    /// what is asked there, the body's result, and the row's place.
    fn row<R>(&mut self, ui: &mut egui::Ui, cols: Columns, name: impl FnOnce(&mut App, &mut egui::Ui) -> (egui::Response, Option<Asked>), body: impl FnOnce(&mut App, &mut egui::Ui, egui::Id) -> R) -> ((egui::Response, Option<Asked>), R, egui::Rect) {
        let h = ui.spacing().interact_size.y;
        let out = ui.horizontal_top(|ui| {
            let n = ui
                .allocate_ui_with_layout(egui::vec2(cols.names, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_size(egui::vec2(cols.names, h));
                    name(self, ui)
                })
                .inner;
            let b = ui.vertical(|ui| body(self, ui, n.0.id)).inner;
            (n, b)
        });
        let (n, b) = out.inner;
        (n, b, out.response.rect)
    }

    /// The rows of the settings in `which` group, `part` of them: the roll's,
    /// or frame `i`'s, whose settings `args` are; those of `set` are set there.
    #[allow(clippy::too_many_arguments)]
    fn rows(&mut self, ui: &mut egui::Ui, args: &ConvertArgs, i: Option<usize>, film: Film, which: Group, part: Part, set: &Keys, cols: Columns) -> Option<&'static str> {
        let n = i.map(|i| self.frames[i].number);
        let mut changed = None;
        let shown = |c: &&Control| match part {
            Part::Changed => set.contains(c.key),
            part => c.more == (part == Part::More),
        };
        for c in CONTROLS.iter().filter(|c| c.group == which && film.shows(c.when) && (n.is_none() || PER_FRAME.contains(&c.key))).filter(shown) {
            let table = n.map_or(Some(&self.settings.roll), |n| self.settings.frames.get(&n));
            let is_set = table.is_some_and(|t| t.contains_key(c.key));
            let state = match c.kind {
                _ if is_set => State::Set,
                Kind::Point(..) if n.is_none() => State::Auto,
                _ => State::Plain,
            };
            let hint = if n.is_some() { format!("{}\n{}", t(c.hint), t(OWN)) } else { t(c.hint).to_string() };
            // Without effect: no vignette to size.
            let idle = c.key == "vignette-size" && args.vignette == 0.0;
            let ((label, asked), (mut v, rect), row) = self.row(ui, cols, |app, ui| app.name(ui, c.key, t(c.label), &hint, state, n.is_some()), |app, ui, id| {
                if idle {
                    ui.disable();
                }
                app.widget(ui, c, args, n, !is_set, id)
            });
            self.pointed(ui, c.key, row);
            if matches!(c.kind, Kind::Curve) {
                v = self.curve_graph(ui, args, n, label.id).or(v);
            }
            // A frame's own number: where the roll's is, marked on the rail.
            if let (true, true, Kind::Number(range, _, get), Ok(res)) = (is_set, n.is_some(), &c.kind, &self.resolved) {
                roll_mark(ui, rect, get(&res.roll), rail(c.key, range));
            }
            if let Some(v) = v {
                self.set(n, c.key, v);
                changed = Some(c.key);
            }
            if let Some(asked) = asked {
                let v = if asked == Asked::Keep { self.own_value(n, c, args) } else { None };
                self.set(n, c.key, v);
                self.panel.texts.remove(&text_key(n, c.key));
                changed = Some(c.key);
            }
            if !idle && matches!(c.kind, Kind::Number(..) | Kind::Point(..)) {
                let steps = self.wheel_over(ui, label.rect.union(rect));
                if steps != 0.0 && self.step_setting(i, c.key, steps).is_some() {
                    changed = Some(c.key);
                }
            }
        }
        changed
    }

    /// The exposure: the roll's, automatic (`auto`, the analysis') or set by
    /// hand; or frame `i`'s, its own or the roll's (`auto`: with the frame's
    /// adaptation).
    fn exposure_row(&mut self, ui: &mut egui::Ui, args: &ConvertArgs, i: Option<usize>, auto: f32, cols: Columns) -> Option<&'static str> {
        const KEY: &str = "exposure";
        let n = i.map(|i| self.frames[i].number);
        let own = n.is_none_or(|n| self.settings.frames.get(&n).is_some_and(|t| t.contains_key(KEY)));
        let set = args.exposure.0.filter(|_| own);
        let state = if set.is_some() { State::Set } else if n.is_none() { State::Auto } else { State::Plain };
        let hint = if n.is_some() { t(OWN).to_string() } else { tr!("Stops of exposure; auto: the roll's analysis ({} EV)", format!("{auto:+.2}")) };
        let mut stops = set.unwrap_or(auto);
        let ((name, asked), r, row) = self.row(
            ui,
            cols,
            |app, ui| app.name(ui, KEY, tr!("Exposure"), &hint, state, n.is_some()),
            |_, ui, label| {
                ui.scope(|ui| {
                    match state {
                        State::Auto => weak(ui),
                        State::Set if n.is_some() => look::own(ui),
                        _ => {}
                    }
                    fine_slider(ui, &mut stops, (rail(KEY, &EXPOSURE), EXPOSURE), |s| s.step_by(0.05).fixed_decimals(2), label)
                })
                .inner
            },
        );
        self.pointed(ui, KEY, row);
        if set.is_some() {
            let rail = rail(KEY, &EXPOSURE);
            if n.is_some() { roll_mark(ui, r.rect, auto, rail) } else { default_mark(ui, r.rect, stops, auto, rail) }
        }
        let mut changed = None;
        if reset_asked(&r) || asked == Some(Asked::Back) {
            self.set(n, KEY, None);
            changed = Some(KEY);
        } else if r.changed() || asked == Some(Asked::Keep) {
            self.set(n, KEY, Some(toml::Value::Float(round(stops))));
            changed = Some(KEY);
        }
        let steps = self.wheel_over(ui, name.rect.union(r.rect));
        if steps != 0.0 && self.step_setting(i, KEY, steps).is_some() {
            changed = Some(KEY);
        }
        changed
    }

    /// The groups of settings: the roll's, or frame `i`'s (`args`), `auto` its
    /// exposure when it is not set. `set`: the settings set there, by one of the
    /// frames selected; `extra`: rows of its own a group starts with. The
    /// setting changed, or the group to put back.
    fn groups(&mut self, ui: &mut egui::Ui, args: &ConvertArgs, i: Option<usize>, auto: f32, set: &Keys, extra: impl Fn(&mut App, &mut egui::Ui, Group)) -> (Option<&'static str>, Option<Group>) {
        let (film, frame) = (self.film(), i.is_some());
        let active = self.panel.active;
        let reveal = self.panel.reveal;
        // Moved to by the keys: seen, whatever is hidden.
        if reveal && !set.contains(active) {
            self.panel.changed_only = false;
        }
        let only = self.panel.changed_only;
        let (mut changed, mut back, mut none) = (None, None, true);
        for &(group, name, open) in GROUPS {
            let keys = group_keys(group, film, frame);
            let any = keys.iter().any(|k| set.contains(*k));
            let by_hand = group == Group::Geometry && set.contains("picture");
            if keys.is_empty() || (only && !any && !by_hand) {
                continue;
            }
            none = false;
            let id = egui::Id::unique(("section", name));
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open);
            if reveal && keys.contains(&active) && !state.is_open() {
                state.set_open(true);
            }
            ui.add_space(look::TIGHT);
            let hover = any.then(|| tr!("These settings back to their defaults (a frame's: back to the roll's)"));
            let width = ui.available_width() - SCROLL_GAP;
            let mut body = |app: &mut App, ui: &mut egui::Ui| {
                if let (Group::Geometry, false, Some(&j)) = (group, only, app.selected.as_ref()) {
                    let text = tr!("Crop frame {}…", app.frames[j].number);
                    if icons::labelled(ui, Icon::Crop, &text, None).on_hover_text(hint(tr!("In the frame view: its picture's outline to drag, turn, put right"), Act::Crop)).clicked() {
                        app.start_crop();
                    }
                }
                extra(app, ui, group);
                // Each part has its own columns.
                let mut part = |app: &mut App, ui: &mut egui::Ui, part: Part| {
                    ui.scope(|ui| {
                        let cols = app.lay_out(ui, film, part == Part::More);
                        if group == Group::Essentials && (part == Part::Main || set.contains("exposure")) {
                            changed = app.exposure_row(ui, args, i, auto, cols).or(changed);
                        }
                        changed = app.rows(ui, args, i, film, group, part, set, cols).or(changed);
                    });
                };
                if only {
                    part(app, ui, Part::Changed);
                    return;
                }
                part(app, ui, Part::Main);
                let more: Vec<&str> = CONTROLS.iter().filter(|c| c.more && keys.contains(&c.key)).map(|c| c.key).collect();
                if !more.is_empty() {
                    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id.with("more"), false);
                    widgets::more_header(ui, t(name), &mut state, more.iter().any(|k| set.contains(*k)));
                    state.show_body_unindented(ui, |ui| part(app, ui, Part::More));
                }
            };
            if only {
                // Unfolded for the time being: what the user folded stays so.
                if widgets::plain_header(ui, t(name), width, hover) {
                    back = Some(group);
                }
                body(self, ui);
            } else {
                if widgets::section_header(ui, t(name), width, &mut state, hover) {
                    back = Some(group);
                }
                state.show_body_unindented(ui, |ui| body(self, ui));
            }
        }
        if none {
            ui.add_space(look::GAP);
            ui.weak(if frame { tr!("Nothing of its own: this frame follows the roll") } else { tr!("Nothing changed: every setting is at its default") });
        }
        (changed, back)
    }

    /// The row of `key`, at `row`: explained while the pointer rests on it.
    fn pointed(&mut self, ui: &egui::Ui, key: &'static str, row: egui::Rect) {
        // As far as the next row, and across the panel.
        let row = row.with_max_x(ui.max_rect().right()).expand2(egui::vec2(0.0, look::TIGHT / 2.0));
        if ui.rect_contains_pointer(row) {
            self.panel.foot.over = Some(key);
        }
    }

    /// The setting to explain, at `now` (seconds); `inside`: the pointer is in
    /// the panel.
    fn explained(&mut self, now: f64, inside: bool) -> &'static str {
        let active = self.panel.active;
        let foot = &mut self.panel.foot;
        match foot.over.take() {
            Some(key) if foot.came.is_some_and(|(k, since)| k == key && now - since >= REST) => foot.rested = Some((key, active)),
            Some(key) if foot.came.is_none_or(|(k, _)| k != key) => foot.came = Some((key, now)),
            Some(_) => {}
            None => foot.came = None,
        }
        // Another one made active is what is looked at.
        foot.rested = foot.rested.filter(|r| inside && r.1 == active);
        foot.rested.map_or(active, |r| r.0)
    }

    /// The foot of the panel: what the setting under the pointer, else the
    /// active one, does, and its page of the guide.
    pub(super) fn setting_help(&mut self, ui: &mut egui::Ui) {
        let inside = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| ui.max_rect().x_range().contains(p.x));
        let key = self.explained(ui.input(|i| i.time), inside);
        if self.panel.foot.came.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(REST));
        }
        let text = CONTROLS.iter().find(|c| c.key == key).map_or(EXPOSURE_HELP, |c| c.hint);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(look::TIGHT);
                if ui.link(tr!("In the guide")).on_hover_text(tr!("Its page of the user guide, in your browser")).clicked() {
                    super::help::open_guide(ui.ctx(), page(key));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    // Read with what it does, not as the row's name again.
                    let r = ui.add(egui::Label::new(egui::RichText::new(label_of(key)).strong()).truncate());
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{}: {}", label_of(key), t(text))));
                });
            });
        });
        // Always as high: what is above stays put.
        let rows = if ui.ctx().content_rect().height() < super::views::TALL { 1 } else { 2 };
        let font = egui::TextStyle::Body.resolve(ui.style());
        let mut job = egui::text::LayoutJob::simple(t(text).to_string(), font, ui.visuals().weak_text_color(), ui.available_width());
        job.wrap.max_rows = rows;
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let height = rows as f32 * ui.text_style_height(&egui::TextStyle::Body);
        let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::hover());
        let cut = galley.elided;
        ui.painter().galley(rect.min, galley, ui.visuals().weak_text_color());
        if cut {
            r.on_hover_text(t(text));
        }
    }

    /// The line over the settings: the presets, only the settings changed or
    /// all, and `reset`, a button at its end (its text, its hover text; none for
    /// the roll) that can be used or not. True when it is clicked. The presets
    /// have a line of their own where all would not fit, whatever is edited: the
    /// sliders stay where they are.
    fn filter_line(&mut self, ui: &mut egui::Ui, reset: Option<(String, &str, bool)>) -> bool {
        // As high with the button as without.
        let height = ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y + 2.0;
        let font = egui::TextStyle::Button.resolve(ui.style());
        let long = |text: &str| ui.painter().layout_no_wrap(text.to_string(), font.clone(), egui::Color32::WHITE).size().x;
        let texts = long(tr!("Presets")) + long(tr!("Changed only")) + long(tr!("Reset frame")).max(long(&tr!("Reset {} frames", self.frames.len().max(2))));
        // The two buttons' sides, the box to tick, what is between them.
        let sides = 4.0 * ui.spacing().button_padding.x + ui.spacing().icon_width + ui.spacing().icon_spacing + 3.0 * ui.spacing().item_spacing.x + SCROLL_GAP;
        let together = texts + sides <= ui.available_width();
        if !together {
            self.presets_menu(ui);
        }
        ui.horizontal(|ui| {
            ui.set_min_height(height);
            if together {
                self.presets_menu(ui);
            }
            widgets::checkbox(ui, &mut self.panel.changed_only, tr!("Changed only")).on_hover_text(tr!("Only the settings changed here, unfolded"));
            let Some((text, hover, can)) = reset else { return false };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(SCROLL_GAP);
                ui.add_enabled(can, egui::Button::new(text)).on_hover_text(hover).clicked()
            })
            .inner
        })
        .inner
    }

    /// The histogram at the top of the panel: the selected frame's, else
    /// the roll's (all its frames').
    pub(super) fn histogram_view(&mut self, ui: &mut egui::Ui) {
        let (hist, what) = match self.selected.and_then(|i| self.frames.get(i)) {
            Some(f) => (f.histogram.clone(), tr!("frame {}", f.number)),
            None => (Histogram::mean(&self.frames.iter().filter_map(|f| f.histogram.as_ref()).collect::<Vec<_>>()), tr!("the roll").to_string()),
        };
        // Where it is clipped: on the positive large.
        let shown = self.view.open && !self.view.look.scan && !self.view.has(super::views::Tool::Ring);
        if histogram::show(ui, hist.as_ref(), &what, HISTOGRAM_HEIGHT, shown.then_some(self.view.clipping)) {
            self.show_clipping(!self.view.clipping);
        }
    }

    /// Whose the settings are: the frames selected have theirs, at every step;
    /// none selected, the roll's (and while the pipette picks for it on a frame
    /// large).
    pub(super) fn follow_target(&mut self) {
        let frames = self.selected.is_some() && !self.picks_for_the_roll();
        self.panel.target = if frames { Target::Frame } else { Target::Roll };
    }

    /// What sets frame `i` apart from the roll: the keys of its own
    /// settings, but its rotation (the picture shows it).
    pub(super) fn set_apart(&self, i: usize) -> Vec<&str> {
        self.settings.frames.get(&self.frames[i].number).into_iter().flat_map(|t| t.keys()).map(String::as_str).filter(|k| !["rotate", PERSPECTIVE_LINES, REJECT, REFERENCE, UNCOUNTED].contains(k)).collect()
    }

    /// What sets frame `i` apart, in words: "exposure +0.3, rotate 90°".
    pub(super) fn apart_text(&self, i: usize) -> Option<String> {
        if self.set_apart(i).is_empty() {
            return None;
        }
        let own = self.settings.frames.get(&self.frames[i].number)?;
        Some(own.iter().filter(|(k, _)| ![PERSPECTIVE_LINES, REJECT, REFERENCE, UNCOUNTED].contains(&k.as_str())).map(|(k, v)| own_text(k, v)).collect::<Vec<_>>().join(", "))
    }

    /// The roll in one line: its picture's size, the frames with settings of their own.
    fn roll_line(&self, ui: &mut egui::Ui, per_frame: bool) {
        let mut parts = Vec::new();
        if let Some(an) = &self.work.analysis {
            if per_frame {
                parts.push(tr!("each frame analysed alone").to_string());
            } else if let (Some(w), Some(h)) = an.size {
                parts.push(tr!("picture {} mm", format!("{w:.1} x {h:.1}")));
            }
        }
        let apart: Vec<usize> = (0..self.frames.len()).filter(|&i| !self.set_apart(i).is_empty()).collect();
        if !apart.is_empty() {
            let who = self.numbers_of(&apart);
            parts.push(if apart.len() == 1 { tr!("own settings: frame {}", who) } else { tr!("own settings: frames {}", who) });
        }
        one_line(ui, |ui| {
            let r = ui.add(egui::Label::new(egui::RichText::new(parts.join("  ·  ")).weak()).truncate());
            if !apart.is_empty() {
                r.on_hover_text(tr!("The settings these frames have of their own: what you change here leaves them as they are"));
            }
        });
    }

    /// Several frames edited, in one line: whose values the panel shows.
    fn several_line(&self, ui: &mut egui::Ui, active: u32, all: &[usize]) {
        let long = tr!("Frames {}: each takes what you change; the values shown are frame {}'s", self.numbers_of(all), active);
        one_line(ui, |ui| {
            ui.add(egui::Label::new(egui::RichText::new(tr!("each takes the change; frame {}'s values", active)).weak()).truncate()).on_hover_text(long);
        });
    }

    /// Frame `i` in one line: its dust, its sharpness, its lean; what
    /// needs care in the warnings' color, told under the pointer.
    /// How it is to be brought to the roll, when asked there.
    fn frame_line(&self, ui: &mut egui::Ui, i: usize, roll: &ConvertArgs) -> Option<bool> {
        let f = &self.frames[i];
        let mut parts: Vec<(String, bool, String)> = Vec::new();
        if self.rejected(i) {
            parts.push((tr!("rejected").into(), false, keymap::hint(tr!("Left out of the export"), Act::Reject)));
        }
        if self.uncounted(i) {
            parts.push((tr!("not counted").into(), false, tr!("left out of the roll's analysis").into()));
        }
        let apart = self.apart_words(i);
        if let Some(d) = f.dirt {
            let long = super::dust(d);
            let bad = d.too_much(roll);
            let short = match d {
                Dirt::Infrared(p) if bad => tr!("dusty: {}%", format!("{p:.2}")),
                Dirt::Infrared(p) => tr!("dust: {}%", format!("{p:.2}")),
                Dirt::Specks(n) if bad => tr!("dusty: {}/cm²", format!("{n:.1}")),
                Dirt::Specks(n) => tr!("dust: {}/cm²", format!("{n:.1}")),
            };
            parts.push((short, bad, if bad { tr!("{}: clean the film and scan it again", long) } else { long }));
        }
        if let Some(focus) = self.focus_of(i, self.focus_median()) {
            let soft = focus.1 < super::SOFT;
            let more = tr!("How much fine detail the scan holds, against the roll's other frames: low for a soft frame (focus, movement), and also for a picture with little detail (sky, a plain wall)");
            let share = format!("{:.0}", focus.1 * 100.0);
            parts.push((if soft { tr!("maybe soft: {}%", share) } else { tr!("focus: {}%", share) }, soft, format!("{}\n{more}", super::focus_text(focus))));
        }
        // Under a twentieth of a degree, nothing to tell.
        if let Some(s) = f.measured.as_ref().and_then(|m| m.skew).filter(|s| s.horizontal.abs().max(s.vertical.abs()) >= 0.05) {
            let (h, v) = (format!("{:+.2}", -s.horizontal), format!("{:+.2}", -s.vertical));
            let most = if s.horizontal.abs() >= s.vertical.abs() { &h } else { &v };
            parts.push((tr!("leaning: {}°", most), false, tr!("straightened {}° / {}°", &h, &v)));
        }
        one_line(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            let mut chosen = None;
            if let Some(text) = &apart {
                let r = ui.menu_button(text, Self::to_roll_menu);
                chosen = r.inner.flatten();
                r.response.on_hover_text(tr!("Set by eye, this frame stays as it was while the roll's analysis moves with the frames scanned. Click to bring it to the roll as it is now"));
                if !parts.is_empty() {
                    ui.weak("·");
                }
            }
            for (k, (text, bad, hover)) in parts.into_iter().enumerate() {
                if k > 0 {
                    ui.weak("·");
                }
                let color = if bad { ui.visuals().warn_fg_color } else { ui.visuals().weak_text_color() };
                if bad {
                    notice::mark(ui, color);
                }
                ui.label(egui::RichText::new(text).color(color)).on_hover_text(hover);
            }
            chosen
        })
    }

    /// The settings: the whole roll's, or the selected frame's.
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
        self.roll_line(ui, roll.per_frame);
        self.filter_line(ui, None);
        let set: Keys = self.settings.roll.keys().cloned().collect();
        let (mut changed, back) = self.groups(ui, &roll, None, auto_exposure, &set, |_, _, _| {});
        if let Some(group) = back {
            let keys = group_keys(group, film, false);
            changed = Some(first_to_measure(&keys, |k| self.settings.roll.contains_key(k)));
            for &k in &keys {
                self.set(None, k, None);
                self.panel.texts.remove(&text_key(None, k));
            }
        }
        if let Some(key) = changed {
            self.setting_changed(key, None);
        }
    }

    /// The value of setting `c` kept: frame `n`'s own, the one it gets from
    /// the roll until changed; or the roll's.
    fn own_value(&self, n: Option<u32>, c: &Control, fa: &ConvertArgs) -> Option<toml::Value> {
        match &c.kind {
            Kind::Number(_, _, get) => Some(toml::Value::Float(round(get(fa)))),
            Kind::Switch(get) => Some(toml::Value::Boolean(get(fa))),
            Kind::Choice(_, default) => Some(toml::Value::String(self.text_of(n, c.key).unwrap_or_else(|| default.to_string()))),
            Kind::Rgb(_, get) => {
                let v = get(fa).unwrap_or([0.0; 3]);
                Some(toml::Value::String(format!("{},{},{}", v[0], v[1], v[2])))
            }
            Kind::Text(..) => self.text_of(n, c.key).map(toml::Value::String),
            Kind::Point(end, get) => Some(point_value(&self.point_now(*end, get(fa).as_deref(), n))),
            Kind::Curve => Some(toml::Value::String(fa.curve.clone().unwrap_or_default().text())),
            Kind::Toning => Some(toml::Value::String(fa.toning.text())),
        }
    }

    /// The selected frame's own settings, over the roll's.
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
        // The frames edited with it.
        let all = self.edited(i);
        if all.len() > 1 {
            self.several_line(ui, n, &all);
        } else if let Some(look) = self.frame_line(ui, i, &roll) {
            self.bring_to_roll(&[i], look);
            return;
        }
        let numbers: Vec<u32> = all.iter().map(|&j| self.frames[j].number).collect();
        let (text, hover) = if all.len() > 1 {
            (tr!("Reset {} frames", all.len()), tr!("The roll's settings for the selected frames (their pictures, masks and retouching kept)"))
        } else {
            (tr!("Reset frame").to_string(), tr!("The roll's settings for this frame (its picture, masks and retouching kept)"))
        };
        let can = numbers.iter().any(|n| self.settings.frames.contains_key(n));
        if self.filter_line(ui, Some((text, hover, can))) {
            self.reset_frames(&all);
        }
        let frame_exposure = self.frame_exposure(i, roll_exposure);
        // Set on the frame, or on another selected with it.
        let shared = numbers.iter().filter(|m| **m != n).filter_map(|n| self.settings.frames.get(n)).flat_map(|t| t.keys()).filter(|k| !ALONE.contains(&k.as_str()));
        let set: Keys = own.keys().chain(shared).cloned().collect();
        let by_hand = std::cell::Cell::new(false);
        let (mut changed, back) = self.groups(ui, &fa, Some(i), frame_exposure, &set, |_, ui, group| {
            if let (Group::Geometry, Some((l, t, w, h))) = (group, fa.picture) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr!("picture by hand {} mm", format!("{w:.1} x {h:.1}")))
                        .on_hover_text(tr!("at {} mm in the straightened scan; drawn with the crop tool", format!("{l:.1}, {t:.1}")));
                    by_hand.set(by_hand.get() | ui.button(tr!("Reset crop")).clicked());
                });
            }
        });
        if by_hand.get() {
            self.set(Some(n), "picture", None);
            self.setting_changed("picture", Some(i));
        }
        if let Some(group) = back {
            let keys = group_keys(group, film, true);
            changed = Some(first_to_measure(&keys, |k| numbers.iter().any(|n| self.settings.frames.get(n).is_some_and(|t| t.contains_key(k)))));
            // Where the picture is: the active frame's alone.
            let each = numbers.iter().flat_map(|m| keys.iter().map(move |k| (m, k)));
            for (&m, &k) in each.filter(|(m, k)| **m == n || !ALONE.contains(*k)) {
                self.set(Some(m), k, None);
                self.panel.texts.remove(&text_key(Some(m), k));
            }
        }
        if let Some(key) = changed {
            // Only these frames' previews change (the roll's analysis runs
            // again anyway: it places a frame's own rotation). The others
            // selected take what changed, a section reset included.
            self.spread(i, &own, Some(key));
            self.setting_changed_in(key, Which::Frames(all.into_iter().collect()));
        }
    }

    /// Frame `i` back to the roll's settings, its picture drawn by hand
    /// kept.
    pub(super) fn reset_frame(&mut self, i: usize) {
        let n = self.frames[i].number;
        let Some(own) = self.settings.frames.get(&n).cloned() else { return };
        let kept: toml::Table = own.iter().filter(|(k, _)| is_kept(k) || *k == REFERENCE).map(|(k, v)| (k.clone(), v.clone())).collect();
        // With its masks, the analysis they were drawn on (`keep_references`
        // drops it else).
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
        let table: toml::Table = text.parse().map_err(|_| tr!("the clipboard holds no settings").to_string())?;
        if let Some(k) = table.keys().find(|k| !PER_FRAME.contains(&k.as_str()) && *k != REFERENCE) {
            return Err(tr!("not pasted: {}", tr!("{}: not a frame's setting", k)));
        }
        // Checked as the file would be read.
        SettingsFile { frames: [(n, table.clone())].into(), ..Default::default() }.check("the clipboard").map_err(|e| tr!("not pasted: {}", format!("{e:#}")))?;
        // The analysis it was set on is this film's alone.
        let ours = self.copied_reference.as_ref().is_some_and(|(dir, r)| Some(dir) == self.dir.as_ref() && table.get(REFERENCE) == Some(r));
        let mut new: toml::Table = table.into_iter().filter(|(k, _)| !NOT_COPIED.contains(&k.as_str()) && (ours || k != REFERENCE)).collect();
        if let Some(own) = self.settings.frames.get(&n) {
            new.extend(own.iter().filter(|(k, _)| is_kept(k)).map(|(k, v)| (k.clone(), v.clone())));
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
        // A setting the measurement depends on, a crop's last.
        let mut differ: Vec<&str> = REMEASURE.iter().copied().filter(|k| old.get(*k) != new.get(*k)).collect();
        differ.sort_by_key(|k| RECROP.contains(k));
        let measured = differ.first().copied();
        if new.is_empty() {
            self.settings.frames.remove(&n);
        } else {
            self.settings.frames.insert(n, new);
        }
        self.panel.texts.retain(|k, _| !k.starts_with(&format!("{n}:")));
        self.setting_changed(measured.unwrap_or_default(), Some(i));
    }
}

/// A slider that gives the keyboard back once dragged: the arrows move
/// through the frames and the active setting, not the slider last dragged. A
/// click is its number's (egui's rails sense drags alone), which keeps the
/// keyboard: to be typed.
pub(super) fn pointer_slider(ui: &mut egui::Ui, s: egui::Slider<'_>, label: egui::Id) -> egui::Response {
    let r = ui.add(s).labelled_by(label);
    if r.drag_stopped() {
        r.surrender_focus();
    }
    r
}

/// A [`pointer_slider`] whose rail goes through `rail`, its value's box
/// through `limits`. With Shift held, the rail moves the value by [`FINE`] of
/// the pointer's way, from where it is: from then on, to the end of the drag, the
/// handle no longer jumps under the pointer.
pub(super) fn fine_slider(ui: &mut egui::Ui, v: &mut f32, (rail, limits): (RangeInclusive<f32>, RangeInclusive<f32>), how: impl FnOnce(egui::Slider<'_>) -> egui::Slider<'_>, label: egui::Id) -> egui::Response {
    let (before, width) = (*v, ui.spacing().slider_width);
    let place = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(width, ui.spacing().interact_size.y)).expand(4.0);
    let (held, shift, by) = ui.input(|i| (i.pointer.primary_down() && i.pointer.press_origin().is_some_and(|p| place.contains(p)), i.modifiers.shift, i.pointer.delta().x));
    let key = label.with("fine");
    let from: Option<f32> = ui.data(|d| d.get_temp(key));
    // The frame the button is released too: the slider would jump there.
    let fine = from.is_some() || (held && shift);
    let clamping = if rail == limits { egui::SliderClamping::Edits } else { egui::SliderClamping::Never };
    let get_set = |new: Option<f64>| {
        if let Some(new) = new.filter(|_| !fine) {
            *v = new as f32;
        }
        *v as f64
    };
    let bounds = *rail.start() as f64..=*rail.end() as f64;
    let mut r = pointer_slider(ui, how(egui::Slider::from_get_set(bounds, get_set).clamping(clamping).custom_parser(crate::app::typed_number)), label);
    if fine && ui.ctx().is_being_dragged(r.id) {
        let span = (rail.end() - rail.start()) / width.max(1.0);
        let now = (from.unwrap_or(before) + by * span * if shift { FINE } else { 1.0 }).clamp(*limits.start(), *limits.end());
        ui.data_mut(|d| d.insert_temp(key, now));
        *v = now;
        if now != before {
            r.mark_changed();
        }
    } else if from.is_some() && !held {
        ui.data_mut(|d| d.remove::<f32>(key));
    }
    if *v != before {
        *v = v.clamp(*limits.start(), *limits.end());
    }
    r
}

/// The rail of a slider double-clicked: back to its default. egui's sliders
/// sense drags only, so that their `double_clicked` never comes (but from
/// the value's box, where it selects the number to type another).
pub(super) fn reset_asked(r: &egui::Response) -> bool {
    r.ctx.drag_stopped_id() == Some(r.id) && r.ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary))
}

/// The values' boxes' width, points (0.00, 0.000 and 1.000 alike).
const VALUE_W: f32 = 52.0;
/// The shortest slider, points.
const SLIDER: f32 = 60.0;
/// The mark before a setting's name, points.
const MARK_W: f32 = 14.0;
/// The channel letter before each slider of the balance, points.
const LETTER_W: f32 = 12.0;
/// The histogram's height, points.
const HISTOGRAM_HEIGHT: f32 = 84.0;
/// Room left on the right for the scroll bar, points.
const SCROLL_GAP: f32 = 12.0;

/// The decimals shown of a value moved by `step` (a fine step seen).
fn decimals(step: f32) -> usize {
    (-step.log10()).ceil().clamp(0.0, 4.0) as usize
}

/// `v` for the file, moved by `step`: to 3 decimals, more where a fine
/// step is smaller (it would be rounded away).
pub(super) fn tidy(v: f32, step: f32) -> f64 {
    super::round_to(v, decimals(step * FINE).max(3))
}

/// The decimals shown of `v`, moved by `step`: the step's, more for a
/// value set finer (Shift).
fn shown_decimals(step: f32, v: f32) -> usize {
    let (few, all) = (decimals(step), decimals(step * FINE));
    (few..all).find(|&n| {
        let k = 10f32.powi(n as i32);
        ((v * k).round() / k - v).abs() < 1e-5
    }).unwrap_or(all)
}

/// The settings nobody set, a negative's or a slide's.
fn defaults(slide: bool) -> &'static ConvertArgs {
    static OF: std::sync::OnceLock<[ConvertArgs; 2]> = std::sync::OnceLock::new();
    let of = |film: &str| {
        let mut s = plenka_roll::settings_file::SettingsFile::default();
        s.roll.insert(FILM.into(), toml::Value::String(film.into()));
        s.resolve(&Default::default(), "").map_or_else(|_| ConvertArgs::default(), |r| r.roll)
    };
    &OF.get_or_init(|| [of("negative"), of("slide")])[slide as usize]
}

/// The channels' letters.
const CHANNELS: [&str; 3] = ["R", "G", "B"];

/// The panel's columns: the names' width.
#[derive(Clone, Copy)]
struct Columns {
    names: f32,
}

/// The keys of the settings of `group` shown for `film` (a frame's: those
/// a frame has), the exposure with the essentials'.
fn group_keys(group: Group, film: Film, frame: bool) -> Vec<&'static str> {
    let exposure = (group == Group::Essentials).then_some("exposure");
    exposure.into_iter().chain(CONTROLS.iter().filter(|c| c.group == group && film.shows(c.when) && (!frame || PER_FRAME.contains(&c.key))).map(|c| c.key)).collect()
}

/// Of the settings `keys` put back, those `set` until now, the one that asks
/// for the most: the frames measured wholly again, measured for a crop, or
/// rendered.
fn first_to_measure(keys: &[&'static str], set: impl Fn(&str) -> bool) -> &'static str {
    let work = |k: &&str| if !REMEASURE.contains(k) { 2 } else if RECROP.contains(k) { 1 } else { 0 };
    keys.iter().copied().filter(|k| set(k)).min_by_key(work).or(keys.first().copied()).unwrap_or_default()
}

/// `body` on one line, cut at the panel's edge, there even when it is empty:
/// what is below stays put.
fn one_line<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ui.spacing().interact_size.y), egui::Sense::hover());
    let mut line = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    line.set_clip_rect(rect.intersect(ui.clip_rect()));
    body(&mut line)
}

/// The mark before the name of a setting (`label`), in its own column: a dot
/// when it is set (amber, a `frame`'s own), which puts it back, an arrow under
/// the pointer; an A when it is automatic, which keeps the value measured.
fn mark(ui: &mut egui::Ui, label: &str, state: State, frame: bool) -> Option<Asked> {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(MARK_W, ui.spacing().interact_size.y), egui::Sense::hover());
    if state == State::Plain {
        return None;
    }
    let r = ui.interact(rect, egui::Id::unique(("mark", label)), egui::Sense::click());
    let color = ui.style().interact(&r).fg_stroke.color;
    if state == State::Auto {
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("auto {}", label)));
        let color = if r.hovered() || r.has_focus() { color } else { ui.visuals().weak_text_color() };
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "A", egui::FontId::proportional(look::SMALL), color);
        return r.on_hover_text(tr!("Automatic: measured on the roll; click to keep this value")).clicked().then_some(Asked::Keep);
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("reset {}", label)));
    if r.hovered() || r.has_focus() {
        icons::paint(ui.painter(), Icon::Reset, egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(MARK_W)), color, ui.visuals().panel_fill);
    } else {
        ui.painter().circle_filled(rect.center(), 3.0, if frame { ui.visuals().hyperlink_color } else { ui.visuals().text_color() });
    }
    let hover = if frame { tr!("This frame's own: back to the roll's (or double-click the name or the slider)") } else { tr!("Back to the default (or double-click the name or the slider)") };
    r.on_hover_text(hover).clicked().then_some(Asked::Back)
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

/// Where the default `value` is, over the rail of the slider drawn in
/// `rect`: a short line, once the slider (at `now`) has left it.
fn default_mark(ui: &egui::Ui, rect: egui::Rect, now: f32, value: f32, range: RangeInclusive<f32>) {
    let s = ui.spacing();
    let height = ui.text_style_height(&egui::TextStyle::Body).max(s.interact_size.y);
    let r = height / 2.5;
    let (lo, hi) = (rect.min.x + r, rect.min.x + s.slider_width - r);
    let span = range.end() - range.start();
    if span <= 0.0 || hi <= lo {
        return;
    }
    let at = |v: f32| lo + ((v - range.start()) / span).clamp(0.0, 1.0) * (hi - lo);
    if (at(now) - at(value)).abs() < r {
        return;
    }
    let y = rect.min.y + height / 2.0;
    ui.painter().vline(at(value), y - 6.0..=y + 6.0, egui::Stroke::new(1.5, ui.visuals().widgets.inactive.bg_fill));
}

/// The wheel's notch, points (egui's line).
const LINE_POINTS: f32 = 40.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// A section put back asks for the work of what was set in it: the
    /// frames straightened again, not only cut again.
    #[test]
    fn a_reset_asks_for_the_most_work() {
        let keys = group_keys(Group::Geometry, Film { color: None, infrared: false, slide: false }, false);
        let first = |set: &[&str]| first_to_measure(&keys, |k| set.contains(&k));
        assert_eq!(first(&["angle", "crop", "deskew", "mirror"]), "deskew");
        assert_eq!((first(&["mirror", "crop"]), first(&["mirror"])), ("crop", "mirror"));
    }

    /// The page of the guide a setting opens is there (not in the package).
    #[test]
    fn every_setting_has_its_page() {
        let book = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../book");
        if !book.exists() {
            return;
        }
        for key in CONTROLS.iter().map(|c| c.key).chain(["exposure"]) {
            for lang in ["en", "fr"] {
                let file = book.join(lang).join("src").join(format!("{}.md", page(key)));
                assert!(file.exists(), "{key}: {}", file.display());
            }
        }
    }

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
                Kind::Toning => format!("{} = \"sepia\"", c.key),
                Kind::Text(..) => format!("{} = \"0.001,0.001,0.001\"", c.key),
            };
            plenka_roll::settings_file::SettingsFile::parse(&text, "t").unwrap_or_else(|e| panic!("{}: {e:#}", c.key));
        }
        // Set in the crop tool, not here.
        assert!(REMEASURE.iter().filter(|k| !["picture", "perspective", "stretch"].contains(k)).all(|k| CONTROLS.iter().any(|c| c.key == *k)));
    }

    /// What a control shows is what the file says of its own setting, and the
    /// default is within its range.
    #[test]
    fn every_control_shows_its_own_setting() {
        use plenka_roll::settings_file::{Layer, SettingsFile};
        let roll = |text: &str| SettingsFile::parse(text, "t").unwrap().resolve(&Layer::default(), "t").unwrap_or_else(|e| panic!("{text}: {e:#}")).roll;
        let default = roll("");
        for c in CONTROLS {
            match &c.kind {
                Kind::Number(range, _, get) => {
                    assert!(range.contains(&get(&default)), "{}: {} by default", c.key, get(&default));
                    let v = range.start() + 0.7 * (range.end() - range.start());
                    let shown = get(&roll(&format!("{} = {v}", c.key)));
                    assert!((shown - v).abs() < 1e-3, "{}: {shown}, not {v}", c.key);
                }
                Kind::Switch(get) => assert!(!get(&default) && get(&roll(&format!("{} = true", c.key))), "{}", c.key),
                Kind::Rgb(_, get) => assert_eq!(get(&roll(&format!("{} = \"0.1,0,-0.1\"", c.key))), Some([0.1, 0.0, -0.1]), "{}", c.key),
                Kind::Point(_, get) => {
                    assert_eq!(get(&default), None, "{}: measured", c.key);
                    assert_eq!(get(&roll(&format!("{} = \"0.3,0.35,0.4\"", c.key))), Some(vec![0.3, 0.35, 0.4]), "{}", c.key);
                }
                Kind::Choice(..) | Kind::Text(..) | Kind::Curve | Kind::Toning => {}
            }
        }
    }
}
