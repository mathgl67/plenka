// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Print tool (T): the frame printed as under an enlarger, its exposure
//! in stops (more darkens) and, in black and white, its contrast as a paper's
//! grade, the highlights held (`plenka_filmscan::print`). It writes the
//! frame's own `exposure` and `contrast`, nothing else.
//!
//! Test strips: seven prints side by side, the exposure or the grade a step
//! apart, across the whole picture or of one place of it again and again. A
//! click takes one; the strip stays as it is, to try another.
//!
//! The stops are also those of the variants (`ring.rs`) and of the masks
//! (`zones.rs`), when these count in stops ([`Stops`]).

use super::settings_panel::EXPOSURE;
use super::views::{tag, Tool};
use super::{round, App, Tab};
use crate::i18n::tr;
use crate::keymap::{hint, Act};
use crate::look;
use crate::widgets::{self, Segment};
use crate::work::{self, Item, Tiles};
use eframe::egui;
use plenka_filmscan::negative::Analysis;
use plenka_filmscan::print::{grade_of, next_grade, Print, Settings, GRADES};
use plenka_roll::convert::{bw_params, own_analysis};
use plenka_roll::settings::{ConvertArgs, ExposureArg, RollFilm};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// The steps of exposure offered, in twelfths of a stop, and their names.
pub(super) const STEPS: [(u8, &str); 3] = [(4, "1/3"), (2, "1/6"), (1, "1/12")];
/// How far from a twelfth, in twelfths, an exposure still is that one: what
/// is written is rounded.
const NEAR: f32 = 0.05;
/// The prints of a strip.
const PRINTS: usize = 7;
/// The long edge of the scan the prints are made from, at most: seven at once
/// at full size would take gigabytes.
const EDGE: usize = 3072;
/// The share of the picture's sides one place takes.
const PLACE: f32 = 1.0 / 3.0;

/// How the variants and the masks count the exposure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Stops {
    /// In stops under the enlarger, not in EV.
    pub(super) on: bool,
    /// The step, in twelfths of a stop.
    pub(super) step: u8,
}

impl Stops {
    pub(super) fn new(on: bool, step: Option<u8>) -> Stops {
        Stops { on, step: step.filter(|s| STEPS.iter().any(|t| t.0 == *s)).unwrap_or(STEPS[0].0) }
    }

    /// The step, in stops.
    pub(super) fn size(self) -> f32 {
        self.step as f32 / 12.0
    }
}

/// `stops` as a printer writes them: "+1 1/3"; "≈" before what is between
/// two twelfths.
pub(super) fn stops_text(stops: f32) -> String {
    let twelfths = (stops * 12.0).round();
    let near = if (stops * 12.0 - twelfths).abs() > NEAR { "≈ " } else { "" };
    let n = twelfths.abs() as u32;
    let (whole, rest) = (n / 12, n % 12);
    let part = match rest {
        0 => String::new(),
        6 => "1/2".into(),
        r if r % 4 == 0 => format!("{}/3", r / 4),
        r if r % 3 == 0 => format!("{}/4", r / 3),
        r if r % 2 == 0 => format!("{}/6", r / 2),
        r => format!("{r}/12"),
    };
    let sign = if twelfths > 0.0 { "+" } else if twelfths < 0.0 { "-" } else { "" };
    match (whole, rest) {
        (0, 0) => format!("{near}0"),
        (0, _) => format!("{near}{sign}{part}"),
        (_, 0) => format!("{near}{sign}{whole}"),
        _ => format!("{near}{sign}{whole} {part}"),
    }
}

/// What is typed for stops: "1/3", "-1 1/6", "0.5".
pub(super) fn parse_stops(text: &str) -> Option<f64> {
    let text = text.trim().trim_start_matches('≈').trim();
    let (sign, text) = text.strip_prefix('-').map_or((1.0, text.strip_prefix('+').unwrap_or(text)), |rest| (-1.0, rest));
    let mut sum = 0.0;
    for part in text.split_whitespace() {
        let positive = |t: &str| t.replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0);
        sum += match part.split_once('/') {
            Some((a, b)) => positive(a)? / positive(b).filter(|b| *b > 0.0)?,
            None => positive(part)?,
        };
    }
    (!text.trim().is_empty()).then_some(sign * sum)
}

/// The multiple of `step` twelfths next to `stops`, darker or lighter.
fn next_stop(stops: f32, step: u8, darker: bool) -> f32 {
    let (at, near) = (stops * 12.0 / step as f32, NEAR / step as f32);
    let to = if darker { (at + near).floor() + 1.0 } else { (at - near).ceil() - 1.0 };
    to * step as f32 / 12.0
}

/// A grade by its name; "≈" before it when the range `r` is between two.
pub(super) fn grade_text(r: f32) -> String {
    let (k, exact) = grade_of(r);
    format!("{}{}", if exact { "" } else { "≈ " }, GRADES[k].0)
}

/// What a strip varies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Vary {
    Exposure,
    Grade,
}

/// An exposure, in stops from the roll's, and a contrast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Exposed {
    pub(super) stops: f32,
    pub(super) contrast: f32,
}

impl Exposed {
    /// As near as what is written says.
    fn is(self, other: Exposed) -> bool {
        (self.stops - other.stops).abs() * 12.0 < NEAR && (self.contrast - other.contrast).abs() < 0.002
    }
}

/// A frame under the enlarger.
#[derive(Clone, Copy)]
pub(super) struct Easel {
    pub(super) print: Print,
    /// The roll's settings for it: no stop.
    base: Settings,
    pub(super) now: Exposed,
    /// Black and white: it has grades.
    bw: bool,
}

impl Easel {
    /// The settings of `to`, as they are written; none beyond their range.
    fn settings(&self, to: Exposed) -> Option<Settings> {
        let s = self.print.settings(to.stops, to.contrast);
        let within = |v: f32, r: std::ops::RangeInclusive<f32>| r.contains(&(round(v) as f32));
        within(s.exposure, EXPOSURE).then(|| Settings { exposure: round(s.exposure) as f32, contrast: round(s.contrast) as f32 })
    }

    /// The contrast of grade `k`.
    fn contrast_of(&self, k: usize) -> f32 {
        round(self.print.contrast(GRADES[k].1)) as f32
    }

    /// Whether `print` is what the frame has: a grade is the same one however
    /// its contrast was rounded or set.
    fn has(&self, print: Exposed) -> bool {
        let grade = |e: Exposed| grade_of(self.print.range(e.contrast));
        print.is(self.now) || (Exposed { contrast: self.now.contrast, ..print }.is(self.now) && grade(self.now).1 && grade(print) == grade(self.now))
    }

    /// The contrast of the half grade next to `contrast`; none past the last.
    pub(super) fn beside(&self, contrast: f32, harder: bool) -> Option<f32> {
        next_grade(self.print.range(contrast), harder).map(|k| self.contrast_of(k))
    }

    /// The prints of a strip around `at`, lighter or softer first.
    fn strip(&self, vary: Vary, at: Exposed, step: u8, whole: bool) -> [Exposed; PRINTS] {
        match vary {
            Vary::Exposure => {
                let middle = (at.stops * 12.0 / step as f32).round();
                std::array::from_fn(|k| Exposed { stops: (middle + k as f32 - (PRINTS / 2) as f32) * step as f32 / 12.0, contrast: at.contrast })
            }
            Vary::Grade => {
                // Whole grades: all of them. By halves, those around it.
                let grade = |k: usize| if whole { [0, 1, 3, 5, 7, 9, 11][k] } else { k };
                let first = if whole { 0 } else { grade_of(self.print.range(at.contrast)).0.saturating_sub(PRINTS / 2).min(GRADES.len() - PRINTS) };
                std::array::from_fn(|k| Exposed { stops: at.stops, contrast: self.contrast_of(grade(first + k)) })
            }
        }
    }
}

/// A strip on the screen.
struct Strip {
    vary: Vary,
    /// What it is made around.
    at: Exposed,
    /// The print taken from it: as long as the frame has it, the strip stays.
    taken: Exposed,
}

/// What the tiles are of: made again when it changes, not at each render of
/// the roll.
#[derive(PartialEq)]
struct Asked {
    frame: usize,
    /// The settings but the exposure and the contrast: the roll's, the
    /// frame's.
    tables: [toml::Table; 2],
    an: Analysis,
    /// Each print, and the part of the picture shown of it.
    prints: Vec<(Option<Settings>, [f32; 4])>,
    /// The long edge of the scan they are made from.
    edge: Option<usize>,
}

/// The tool's state.
#[derive(Default)]
pub(super) struct PrintTool {
    strip: Option<Strip>,
    /// The strips show one place again and again, not the whole picture.
    pub(super) one_place: bool,
    /// The strips of grades go by whole grades.
    pub(super) whole_grades: bool,
    /// The middle of the place shown, by the exposure's strips and by the
    /// grades', mm of the straightened scan (none yet: the picture's middle).
    places: [Option<(f64, f64)>; 2],
    asked: Option<Asked>,
    /// Whether the tiles come from the scan, not from its small preview.
    sharp: bool,
    /// The key of the tiles wanted: a newer one stops the older work.
    key: Arc<AtomicU64>,
    tiles: [Option<egui::TextureHandle>; PRINTS],
    /// How light each is.
    #[cfg(test)]
    lights: [Option<f32>; PRINTS],
    failed: Option<String>,
}

impl PrintTool {
    /// No strip: another frame (`places` forgotten too), or the tool left.
    pub(super) fn forget(&mut self, places: bool) {
        self.close();
        if places {
            self.places = Default::default();
        }
    }

    /// The strip put away, its work stopped.
    fn close(&mut self) {
        (self.strip, self.asked, self.failed) = (None, None, None);
        self.tiles = Default::default();
        work::tiles_key(&self.key);
    }

    /// The strip shown.
    pub(super) fn testing(&self) -> Option<Vary> {
        self.strip.as_ref().map(|s| s.vary)
    }

    /// The key of the tiles: another one once they are made again.
    #[cfg(test)]
    pub(super) fn made(&self) -> u64 {
        self.key.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub(super) fn failed(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    #[cfg(test)]
    pub(super) fn sharp(&self) -> bool {
        self.sharp
    }

    /// How light each tile is, 0 to 255.
    #[cfg(test)]
    pub(super) fn shades(&self) -> Vec<f32> {
        self.lights.iter().flatten().copied().collect()
    }

    #[cfg(test)]
    pub(super) fn ready(&self) -> bool {
        self.asked.as_ref().is_some_and(|a| a.prints.iter().zip(&self.tiles).all(|(p, t)| p.0.is_none() || t.is_some()))
    }
}

/// `args` with the exposure and the contrast of `s`.
pub(super) fn with(args: &ConvertArgs, s: Settings) -> ConvertArgs {
    ConvertArgs { exposure: ExposureArg(Some(s.exposure)), contrast: s.contrast, ..args.clone() }
}

/// What strips show, sides 0 to 1 of the picture: print `k`'s band of the
/// whole, or the place around `middle`, held inside.
fn part(k: usize, middle: Option<egui::Pos2>) -> [f32; 4] {
    match middle {
        None => [k as f32 / PRINTS as f32, 0.0, (k + 1) as f32 / PRINTS as f32, 1.0],
        Some(p) => {
            let from = |v: f32| (v - PLACE / 2.0).clamp(0.0, 1.0 - PLACE);
            let (x, y) = (from(p.x), from(p.y));
            [x, y, x + PLACE, y + PLACE]
        }
    }
}

impl App {
    /// The Print tool is at work on the frame shown.
    pub(super) fn printing(&self) -> bool {
        self.view.open && self.view.has(Tool::Print) && !self.view.look.scan && self.selected.is_some_and(|i| i < self.frames.len())
    }

    /// A test strip is shown in place of the picture.
    pub(super) fn strip_shown(&self) -> bool {
        self.printing() && self.view.print.strip.is_some()
    }

    /// The Print tool taken up, or left.
    pub(super) fn open_print(&mut self, open: bool) {
        self.view.print.forget(false);
        self.view.put_down(Tool::Print);
        if open {
            self.leave_tools();
            self.show_positive();
            self.view.tool = Tool::Print;
            (self.tab, self.hide_panel) = (Tab::Settings, false);
            self.follow_target();
        }
    }

    /// The roll is of slides: nothing is printed from a negative.
    pub(super) fn is_slide(&self) -> bool {
        self.resolved.as_ref().is_ok_and(|r| r.roll.film == RollFilm::Slide)
    }

    /// Frame `i` under the enlarger, the roll's settings its base; none on a
    /// slide, nor before it is analysed.
    pub(super) fn easel(&self, i: usize) -> Option<Easel> {
        let res = self.resolved.as_ref().ok()?;
        let fa = res.frames.get(&self.frames.get(i)?.number).unwrap_or(&res.roll);
        let an = self.work.analysis.as_ref()?.of_frame(self.item_of(i)?);
        let bw = an.ends.len() == 1;
        // On color, the contrast is not the tool's: that of the frame.
        let contrast = if bw { res.roll.contrast } else { fa.contrast };
        let roll = ConvertArgs { exposure: res.roll.exposure, ..fa.clone() };
        let an = own_analysis(an, &roll);
        let base = Settings { exposure: an.exposure, contrast };
        let print = Print::new(&an, &bw_params(fa).tone, fa.local, base)?;
        let exposure = self.number(Some(i), "exposure")?.0;
        let now = Exposed { stops: print.stops(Settings { exposure, contrast: fa.contrast }), contrast: fa.contrast };
        Some(Easel { print, base, now, bw })
    }

    /// The whole roll under the enlarger, around its own settings.
    pub(super) fn roll_print(&self) -> Option<Print> {
        let roll = &self.resolved.as_ref().ok()?.roll;
        let base = Settings { exposure: self.number(None, "exposure")?.0, contrast: roll.contrast };
        Print::new(&self.work.analysis.as_ref()?.analysis, &bw_params(roll).tone, roll.local, base)
    }

    /// Frame `i` printed as `to`: a step for undo. Back at the roll's
    /// settings, it has none of its own.
    fn expose(&mut self, i: usize, to: Exposed) {
        let Some(easel) = self.easel(i) else { return };
        let Some(s) = easel.settings(to) else { return self.say(tr!("no further: the exposure is at its end").into()) };
        let n = self.frames[i].number;
        let back = to.is(Exposed { stops: 0.0, contrast: easel.base.contrast });
        let value = |v: f32| (!back).then(|| toml::Value::Float(round(v)));
        self.save();
        self.set(Some(n), "exposure", value(s.exposure));
        if easel.bw {
            self.set(Some(n), "contrast", value(s.contrast));
        }
        self.changed(Some(i));
        self.save();
        let text = self.exposed_text(&easel, to);
        self.say(tr!("frame {}: {}", n, text));
    }

    /// An exposure and a grade in words.
    fn exposed_text(&self, easel: &Easel, e: Exposed) -> String {
        if easel.bw { tr!("exposure {}, grade {}", stops_text(e.stops), grade_text(easel.print.range(e.contrast))) } else { tr!("exposure {}", stops_text(e.stops)) }
    }

    /// Settings of frame `i` in words, in stops.
    pub(super) fn print_text(&self, easel: &Easel, s: Settings) -> String {
        self.exposed_text(easel, Exposed { stops: easel.print.stops(s), contrast: s.contrast })
    }

    /// The exposure a step darker or lighter.
    fn step_exposure(&mut self, i: usize, darker: bool) {
        let Some(e) = self.easel(i) else { return };
        self.expose(i, Exposed { stops: next_stop(e.now.stops, self.stops.step, darker), ..e.now });
    }

    /// The grade half a grade harder or softer.
    fn step_grade(&mut self, i: usize, harder: bool) {
        let Some(e) = self.easel(i).filter(|e| e.bw) else { return };
        match e.beside(e.now.contrast, harder) {
            Some(contrast) => self.expose(i, Exposed { contrast, ..e.now }),
            None => self.say(if harder { tr!("no harder grade") } else { tr!("no softer grade") }.into()),
        }
    }

    /// The tool's keys, instead of the settings'.
    pub(super) fn print_keys(&mut self, ctx: &egui::Context) {
        let Some(i) = self.selected else { return };
        for (act, up) in [(Act::Darker, true), (Act::Lighter, false)] {
            for _ in 0..self.count(ctx, act) {
                self.step_exposure(i, up);
            }
        }
        for (act, up) in [(Act::Harder, true), (Act::Softer, false)] {
            for _ in 0..self.count(ctx, act) {
                self.step_grade(i, up);
            }
        }
    }

    /// The choice of EV or stops, for the variants and the masks alike.
    pub(super) fn stops_switch(&mut self, ui: &mut egui::Ui) {
        let choices = [Segment::new(false, tr!("EV")).hover(tr!("Exposure in stops of light: more is lighter")), Segment::new(true, tr!("Stops")).hover(tr!("Exposure in stops under the enlarger: more is darker"))];
        widgets::segmented(ui, &mut self.stops.on, &choices, false);
    }

    /// The choice of the step of exposure.
    pub(super) fn stop_steps(&mut self, ui: &mut egui::Ui) {
        let hover = tr!("Stops under the enlarger a step is");
        let choices = STEPS.map(|(step, name)| Segment::new(step, name).hover(hover));
        widgets::segmented(ui, &mut self.stops.step, &choices, false);
    }

    /// The side panel while the tool is at work.
    pub(super) fn print_panel(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.selected else { return };
        let n = self.frames[i].number;
        if widgets::tool_band(ui, &tr!("Print of frame {} alone", n)) {
            self.open_print(false);
            self.save();
            return;
        }
        ui.add_space(look::TIGHT);
        let Some(easel) = self.easel(i) else {
            ui.weak(tr!("Once the frame is measured."));
            return;
        };
        let about = if easel.bw { tr!("As under the enlarger: find the highlights with the exposure, then the shadows with the grade, which holds the highlights.") } else { tr!("As under the enlarger, the exposure in stops. The grades are for black and white.") };
        ui.add(egui::Label::new(egui::RichText::new(about).weak()).wrap());
        ui.add_space(look::GAP);
        widgets::heading(ui, tr!("Exposure time"));
        ui.horizontal(|ui| {
            ui.label(tr!("step"));
            self.stop_steps(ui);
        });
        let e = easel.now;
        let room = |up| easel.settings(Exposed { stops: next_stop(e.stops, self.stops.step, up), ..e }).is_some();
        let can = [room(false), room(true)];
        if let Some(darker) = stepper(ui, &stops_text(e.stops), tr!("Stops from the roll's exposure"), [(tr!("Lighter"), Act::Lighter), (tr!("Darker"), Act::Darker)], can) {
            self.step_exposure(i, darker);
        }
        if easel.bw {
            ui.add_space(look::GAP);
            widgets::heading(ui, tr!("Grade"));
            let r = easel.print.range(e.contrast);
            let can = [false, true].map(|harder| easel.beside(e.contrast, harder).is_some());
            if let Some(harder) = stepper(ui, &grade_text(r), tr!("The paper's grade, by halves"), [(tr!("Softer"), Act::Softer), (tr!("Harder"), Act::Harder)], can) {
                self.step_grade(i, harder);
            }
            let held = easel.print.held(e.contrast);
            let (r, contrast) = (format!("{r:.0}"), format!("{:.2}", e.contrast));
            let about = if held.abs() < 0.005 { tr!("ISO R {}, contrast {}", r, contrast) } else { tr!("ISO R {}, contrast {}; {} EV to hold the highlights", r, contrast, format!("{held:+.2}")) };
            ui.add(egui::Label::new(egui::RichText::new(about).weak()).wrap());
        }
        let back = Exposed { stops: 0.0, contrast: easel.base.contrast };
        ui.add_space(look::TIGHT);
        if ui.add_enabled(!e.is(back), egui::Button::new(tr!("As the roll"))).on_hover_text(if easel.bw { tr!("The roll's exposure and contrast again") } else { tr!("The roll's exposure again") }).clicked() {
            self.expose(i, back);
        }
        ui.add_space(look::GAP);
        self.strip_rows(ui, &easel);
        ui.add_space(look::GAP);
        let local = self.resolved.as_ref().ok().map_or(0.0, |r| r.frames.get(&n).unwrap_or(&r.roll).local);
        if local > 0.0 {
            ui.add(egui::Label::new(egui::RichText::new(tr!("Local tone {} softens the large areas: at 0, a straight print.", format!("{local:.2}"))).weak()).wrap());
        }
        if easel.bw {
            ui.add(egui::Label::new(egui::RichText::new(tr!("A DNG takes the exposure, not the grade.")).weak()).wrap());
        }
    }

    /// The panel's choice of a test strip.
    fn strip_rows(&mut self, ui: &mut egui::Ui, easel: &Easel) {
        widgets::heading(ui, tr!("Test strip"));
        let was = self.view.print.testing();
        let mut vary = was;
        let choices = [
            Segment::new(None, tr!("None")).hover(tr!("The picture")),
            Segment::new(Some(Vary::Exposure), tr!("Exposure time")).hover(tr!("Seven exposures a step apart, lighter to darker: click the right one")),
            Segment::new(Some(Vary::Grade), tr!("Grade")).hover(if easel.bw { tr!("Seven grades, softer to harder, the highlights held: click the right one") } else { tr!("The grades are for black and white") }).enabled(easel.bw),
        ];
        if widgets::segmented(ui, &mut vary, &choices, true) {
            self.show_strip(vary);
        }
        let tool = &mut self.view.print;
        ui.add_enabled_ui(vary.is_some(), |ui| {
            let places = [Segment::new(false, tr!("Whole picture")).hover(tr!("Each band its own part of the picture")), Segment::new(true, tr!("One place")).hover(tr!("The same place in each print: move it on the small picture"))];
            widgets::segmented(ui, &mut tool.one_place, &places, true);
            if vary == Some(Vary::Grade) {
                let grades = [Segment::new(false, tr!("Half grades")).hover(tr!("Around the grade it has")), Segment::new(true, tr!("Whole grades")).hover(tr!("From 00 to 5"))];
                widgets::segmented(ui, &mut tool.whole_grades, &grades, true);
            }
        });
    }

    /// A strip shown around what the frame has, or the picture again.
    pub(super) fn show_strip(&mut self, vary: Option<Vary>) {
        let easel = self.selected.and_then(|i| self.easel(i));
        self.view.print.close();
        self.view.print.strip = vary.zip(easel).map(|(vary, e)| Strip { vary, at: e.now, taken: e.now });
    }

    /// The prints of the strip shown for frame `i`: around what it has, but
    /// as they were when that was taken from it.
    fn prints(&mut self, i: usize) -> Option<(Easel, [Exposed; PRINTS])> {
        let easel = self.easel(i)?;
        let (step, whole) = (self.stops.step, self.view.print.whole_grades);
        let s = self.view.print.strip.as_mut()?;
        if !s.taken.is(easel.now) {
            (s.at, s.taken) = (easel.now, easel.now);
        }
        Some((easel, easel.strip(s.vary, s.at, step, whole)))
    }

    /// Ask the tiles of frame `i`'s strip, unless they are there or asked:
    /// the parts `parts` of the picture, `zoom` screen pixels per pixel of
    /// the scan.
    fn ask_strip(&mut self, ctx: &egui::Context, i: usize, prints: Vec<(Option<Settings>, [f32; 4])>, zoom: f32) {
        if self.work.analysis.is_none() || self.work.stale.is_some() || self.work.analysed != self.work.generation.load(Ordering::Relaxed) {
            return;
        }
        let (Some(roll), Ok(res)) = (&self.work.analysis, &self.resolved) else { return };
        let f = &self.frames[i];
        let (Some(measured), Some(proxy), Some(k)) = (f.measured.clone(), f.proxy.clone(), self.item_of(i)) else { return };
        let (w, h) = proxy.whole().scan;
        let full = self.work.viewer.loaded(&f.path);
        let but = |t: Option<&toml::Table>| {
            let mut t = t.cloned().unwrap_or_default();
            t.retain(|key, _| key != "exposure" && key != "contrast");
            t
        };
        let tables = [but(Some(&self.settings.roll)), but(self.settings.frames.get(&f.number))];
        let want = Asked { frame: i, tables, an: roll.of_frame(k).clone(), prints, edge: Some(super::views::screen_edge(zoom, w.max(h)).unwrap_or(EDGE).min(EDGE)) };
        let same = self.view.print.asked.as_ref() == Some(&want);
        if same && (self.view.print.sharp || full.is_none()) {
            return;
        }
        let fa = res.frames.get(&f.number).unwrap_or(&res.roll).clone();
        let variants = want.prints.iter().enumerate().filter_map(|(slot, (s, part))| Some(work::Variant { slot, args: with(&fa, (*s)?), part: Some(*part) })).collect();
        let sharp = full.is_some();
        let frame = self.roll_frames().swap_remove(i);
        let key = work::tiles_key(&self.view.print.key);
        let item = Item { index: i, frame, measured, proxy: full.unwrap_or(proxy) };
        let job = work::RingJob { tiles: Tiles::Strip, item, k, roll: roll.clone(), edge: want.edge, variants, key };
        let to = work::ToApp { tx: self.work.tx.clone(), ctx: ctx.clone(), cancel: Default::default() };
        work::ring(job, self.view.print.key.clone(), to);
        let tool = &mut self.view.print;
        if !same {
            tool.tiles = Default::default();
        }
        (tool.asked, tool.sharp, tool.failed) = (Some(want), sharp, None);
    }

    /// A tile rendered (or not) for the strip asked as `key`.
    pub(super) fn strip_tile(&mut self, ctx: &egui::Context, key: u64, slot: usize, result: Result<egui::ColorImage, String>) {
        let tool = &mut self.view.print;
        if key != tool.key.load(Ordering::Relaxed) {
            return;
        }
        match result {
            Ok(image) => {
                #[cfg(test)]
                {
                    tool.lights[slot] = Some(image.pixels().iter().map(|c| c.g() as f32).sum::<f32>() / image.pixels().len() as f32);
                }
                tool.tiles[slot] = Some(ctx.load_texture(format!("strip-{slot}"), image, egui::TextureOptions::LINEAR));
            }
            Err(e) => tool.failed = Some(e),
        }
    }

    /// The test strip of frame `i`, in place of the picture: bands across it,
    /// or a place again and again, beside the picture it is moved on.
    pub(super) fn strip_view(&mut self, ui: &mut egui::Ui, i: usize) {
        let room = ui.available_rect_before_wrap();
        ui.allocate_rect(room, egui::Sense::hover());
        let (Some(picture), Some((easel, prints))) = (self.frames[i].texture.clone(), self.prints(i)) else {
            ui.put(room, egui::Spinner::new());
            return;
        };
        let Some(shown) = self.as_shown(i) else { return };
        let Some(vary) = self.view.print.testing() else { return };
        let one = self.view.print.one_place;
        let aspect = picture.aspect_ratio();
        let gap = 12.0;
        let fitted = |w: f32, h: f32| egui::vec2(w.min(h * aspect), (w / aspect).min(h)).max(egui::Vec2::splat(16.0));
        let unit = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1.0, 1.0));
        let middle = one.then(|| self.view.print.places[vary as usize].map_or(unit.center(), |at| shown.screen(at, unit)));
        // Where each print is on the screen; the picture last, for one place.
        let (cells, all): (Vec<egui::Rect>, egui::Rect) = if one {
            let size = fitted((room.width() - 5.0 * gap) / 4.0, (room.height() - 3.0 * gap) / 2.0);
            let whole = egui::Rect::from_center_size(room.center(), egui::vec2(4.0 * size.x + 3.0 * gap, 2.0 * size.y + gap));
            ((0..=PRINTS).map(|k| egui::Rect::from_min_size(whole.min + egui::vec2((k % 4) as f32 * (size.x + gap), (k / 4) as f32 * (size.y + gap)), size)).collect(), whole)
        } else {
            let whole = egui::Rect::from_center_size(room.center(), fitted(room.width() - 2.0 * gap, room.height() - 2.0 * gap));
            let width = whole.width() / PRINTS as f32;
            ((0..PRINTS).map(|k| egui::Rect::from_min_size(whole.min + egui::vec2(k as f32 * width, 0.0), egui::vec2(width, whole.height()))).collect(), whole)
        };
        // Not at each step of a place dragged.
        if !ui.input(|inp| inp.pointer.any_down()) || self.view.print.asked.is_none() {
            let across = if one { cells[0].width() / PLACE } else { all.width() };
            let zoom = across * ui.ctx().pixels_per_point() / shown.width_px().max(1.0) as f32;
            let of = prints.iter().enumerate().map(|(k, p)| (easel.settings(*p), part(k, middle))).collect();
            self.ask_strip(&ui.ctx().clone(), i, of, zoom);
        }
        let painter = ui.painter_at(room);
        painter.rect_filled(all.expand(gap), 0.0, self.backdrop.color());
        let mut chosen = None;
        for (k, print) in prints.into_iter().enumerate() {
            let rect = cells[k];
            let can = easel.settings(print).is_some();
            let label = match vary {
                Vary::Exposure => stops_text(print.stops),
                Vary::Grade => grade_text(easel.print.range(print.contrast)),
            };
            let resp = ui.interact(rect, ui.scope_id().with(("strip", k)), if can { egui::Sense::click() } else { egui::Sense::hover() });
            let on = easel.has(print);
            let name = self.exposed_text(&easel, print);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, can, on, &name));
            match &self.view.print.tiles[k] {
                Some(tex) if can => egui::Image::new(tex).paint_at(ui, rect),
                _ => {
                    painter.rect_filled(rect, 0.0, egui::Color32::from_gray(if ui.visuals().dark_mode { 36 } else { 208 }));
                    if can {
                        egui::Spinner::new().paint_at(ui, egui::Rect::from_center_size(rect.center(), egui::vec2(20.0, 20.0)));
                    }
                }
            }
            if on || resp.hovered() && can {
                // Inside, seen whole between two bands.
                let color = if on { ui.visuals().selection.stroke.color } else { ui.visuals().widgets.hovered.fg_stroke.color };
                painter.rect_stroke(rect, 0.0, egui::Stroke::new(2.0, color), egui::StrokeKind::Inside);
            }
            tag(&painter, rect.center_bottom() - egui::vec2(0.0, 6.0), egui::Align2::CENTER_BOTTOM, &label);
            let about = if !can {
                tr!("Beyond the exposure's range").to_string()
            } else if on {
                tr!("What the frame has: {}", name)
            } else {
                tr!("Click to take this: {}", name)
            };
            if resp.on_hover_text(about).clicked() {
                chosen = Some(print);
            }
        }
        if let Some(p) = middle {
            self.place_view(ui, &picture, cells[PRINTS], p, vary, &shown);
        }
        if let Some(e) = &self.view.print.failed {
            tag(&painter, room.center_top() + egui::vec2(0.0, 8.0), egui::Align2::CENTER_TOP, e);
        }
        if let Some(to) = chosen {
            self.expose(i, to);
            // The strip stays, whatever was rounded.
            if let (Some(e), Some(s)) = (self.easel(i), &mut self.view.print.strip) {
                s.taken = e.now;
            }
        }
    }

    /// The whole picture in `rect`, the place around `middle` (0 to 1 of it)
    /// outlined: clicked or dragged, it is moved there.
    fn place_view(&mut self, ui: &egui::Ui, picture: &egui::TextureHandle, rect: egui::Rect, middle: egui::Pos2, vary: Vary, shown: &super::zones::Shown) {
        let resp = ui.interact(rect, ui.scope_id().with("strip-place"), egui::Sense::click_and_drag());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Place of the strip")));
        egui::Image::new(picture).paint_at(ui, rect);
        let [x0, y0, x1, y1] = part(0, Some(middle));
        let at = |x: f32, y: f32| rect.min + egui::vec2(x, y) * rect.size();
        let painter = ui.painter_at(rect);
        let place = egui::Rect::from_min_max(at(x0, y0), at(x1, y1));
        painter.rect_stroke(place, 0.0, egui::Stroke::new(3.5, egui::Color32::from_black_alpha(110)), egui::StrokeKind::Inside);
        painter.rect_stroke(place, 0.0, egui::Stroke::new(1.5, super::crop::AMBER), egui::StrokeKind::Inside);
        tag(&painter, rect.center_bottom() - egui::vec2(0.0, 6.0), egui::Align2::CENTER_BOTTOM, tr!("Place shown"));
        if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.clicked() || resp.dragged() || resp.drag_stopped()) {
            self.view.print.places[vary as usize] = Some(shown.mm(p.clamp(rect.min, rect.max), rect));
        }
        resp.on_hover_text(tr!("Click or drag to choose the place the strip shows")).on_hover_cursor(egui::CursorIcon::Crosshair);
    }
}

/// A value between a button that takes it down and one that takes it up,
/// each named with its key, greyed when it cannot (`can`): which was clicked.
fn stepper(ui: &mut egui::Ui, value: &str, hover: &str, [down, up]: [(&str, Act); 2], can: [bool; 2]) -> Option<bool> {
    let mut out = None;
    ui.horizontal(|ui| {
        let width = ((ui.available_width() - 2.0 * ui.spacing().item_spacing.x) / 3.0).max(40.0);
        let mut button = |ui: &mut egui::Ui, (name, act): (&str, Act), can: bool, to: bool| {
            if ui.add_enabled(can, egui::Button::new(name).min_size(egui::vec2(width, 26.0))).on_hover_text(hint(name, act)).clicked() {
                out = Some(to);
            }
        };
        button(ui, down, can[0], false);
        ui.add_sized([width, 26.0], egui::Label::new(egui::RichText::new(value).heading())).on_hover_text(hover);
        button(ui, up, can[1], true);
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_as_they_are_written() {
        for (twelfths, text) in [(0, "0"), (4, "+1/3"), (-4, "-1/3"), (2, "+1/6"), (1, "+1/12"), (6, "+1/2"), (9, "+3/4"), (8, "+2/3"), (12, "+1"), (-14, "-1 1/6"), (17, "+1 5/12"), (-24, "-2")] {
            assert_eq!(stops_text(twelfths as f32 / 12.0), text);
        }
        assert_eq!(stops_text(0.29), "≈ +1/4");
        // What the rounding of a setting leaves is not between two.
        assert_eq!((stops_text(1.0 / 3.0 + 0.001), stops_text(-0.001)), ("+1/3".into(), "0".into()));
    }

    #[test]
    fn stops_typed() {
        for n in -30..=30 {
            let v = parse_stops(&stops_text(n as f32 / 12.0)).unwrap();
            assert!((v - n as f64 / 12.0).abs() < 1e-6, "{n}: {v}");
        }
        assert_eq!((parse_stops(" 0,5 "), parse_stops("≈ -1/4")), (Some(0.5), Some(-0.25)));
        for bad in ["", "-", "a", "1/0", "1/", "--1", "nan", "1/-3"] {
            assert_eq!(parse_stops(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_next_stop_is_a_multiple_of_the_step() {
        let twelfths = |s: f32, step, darker| (next_stop(s / 12.0, step, darker) * 12.0).round();
        assert_eq!((twelfths(0.0, 4, true), twelfths(4.0, 4, true), twelfths(4.0, 4, false)), (4.0, 8.0, 0.0));
        // From between two: the nearest that way.
        assert_eq!((twelfths(1.0, 4, true), twelfths(1.0, 4, false), twelfths(-1.0, 4, false)), (4.0, 0.0, -4.0));
        // Rounded a little off, as written.
        assert_eq!((twelfths(3.99, 4, true), twelfths(4.01, 4, false), twelfths(0.99, 1, true)), (8.0, 0.0, 2.0));
    }

    #[test]
    fn the_part_of_the_picture_shown() {
        assert_eq!((part(0, None)[0], part(6, None)[2]), (0.0, 1.0));
        assert_eq!(part(2, None)[2], part(3, None)[0]);
        // A place near an edge is held inside, as large.
        for p in [egui::pos2(0.0, 1.0), egui::pos2(0.5, 0.5), egui::pos2(-3.0, 9.0)] {
            let [x0, y0, x1, y1] = part(4, Some(p));
            assert!(x0 >= 0.0 && y0 >= 0.0 && x1 <= 1.0001 && y1 <= 1.0001 && (x1 - x0 - PLACE).abs() < 1e-5 && (y1 - y0 - PLACE).abs() < 1e-5);
        }
    }

    #[test]
    fn a_step_kept_is_one_offered() {
        assert_eq!((Stops::new(true, Some(2)).step, Stops::new(false, Some(7)).step, Stops::new(false, None).step), (2, 4, 4));
    }
}
