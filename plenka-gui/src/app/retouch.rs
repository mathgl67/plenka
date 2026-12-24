// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Retouch tool (Q): dust, hairs and scratches covered by hand on the
//! positive (`--retouch`). A click covers a speck, a drag follows a hair;
//! the clean place it is covered with is found, and moved by its outline.
//! Strokes are always the active frame's.
//!
//! On the screen, places are in mm of the straightened scan ([`Shown`]);
//! the strokes keep them on the scan as read ([`Proxy::read`]). Each gesture
//! is a step for undo; a stroke is laid once painted, not on the way.

use super::crop::AMBER;
use super::zones::{number, number_as, outline, shown_scale, Moves, Shown};
use super::{round, App, Tab, Target};
use crate::i18n::tr;
use crate::widgets;
use crate::work::Orient;
use eframe::egui;
use egui::{Key, Modifiers};
use plenka_filmscan::retouch::{Kind, Stamp, FEATHER, MAX_POINTS, MAX_SIZE, MAX_STAMPS};
use plenka_filmscan::zone::simplified;
use plenka_roll::convert::Proxy;
use std::ops::RangeInclusive;
use std::sync::Arc;

/// The stroke's width, mm.
const SIZE: RangeInclusive<f32> = 0.05..=MAX_SIZE as f32;
/// Its width at first, a share of the picture's short side.
const FIRST: f64 = 0.012;
/// How much [ and ] and a notch of the wheel change it.
const STEP: f32 = 1.2;
/// The smallest outline drawn, and taken by the pointer, points.
const SMALL: f32 = 6.0;
/// How far a stroke kept may be from the one drawn, mm at most, and as a
/// share of its width.
const OFF: (f64, f64) = (0.03, 0.05);

/// What a drag holds.
enum Held {
    /// A stroke being painted, mm of the straightened scan.
    Path(Vec<(f64, f64)>),
    /// The chosen stroke moved with its source, or its source alone, as it
    /// was when the drag began there (mm).
    Stroke(Stamp, (f64, f64)),
    Source(Stamp, (f64, f64)),
}

/// The tool's state.
pub(super) struct RetouchTool {
    pub(super) open: bool,
    /// The stroke whose source shows, by its place in the list.
    pub(super) chosen: Option<usize>,
    kind: Kind,
    /// mm (none yet: from the picture's size).
    size: Option<f32>,
    feather: f32,
    /// The strokes' outlines are not drawn (O).
    pub(super) hidden: bool,
    held: Option<Held>,
}

impl Default for RetouchTool {
    fn default() -> RetouchTool {
        RetouchTool { open: false, chosen: None, kind: Kind::Heal, size: None, feather: FEATHER as f32, hidden: false, held: None }
    }
}

impl RetouchTool {
    /// Nothing chosen nor held: another frame, or the tool left.
    pub(super) fn forget(&mut self) {
        (self.chosen, self.held) = (None, None);
    }

    #[cfg(test)]
    pub(super) fn set_size(&mut self, mm: f32) {
        self.size = Some(mm);
    }

    /// Something Escape puts down before the tool.
    pub(super) fn busy(&self) -> bool {
        self.chosen.is_some() || self.held.is_some()
    }
}

/// The strokes of the frame shown, on the picture.
pub(super) struct Strokes {
    shown: Shown,
    proxy: Arc<Proxy>,
    stamps: Vec<Stamp>,
    chosen: Option<usize>,
}

/// What is under the pointer.
#[derive(Clone, Copy, PartialEq)]
enum Under {
    Stroke(usize),
    Source(usize),
}

impl Strokes {
    /// The path of `s` on the screen, moved by `way` mm; and its radius.
    fn path(&self, s: &Stamp, way: (f64, f64), img: egui::Rect) -> (Vec<egui::Pos2>, f32) {
        let at = s.points.iter().map(|&p| self.proxy.straightened(p)).map(|p| self.shown.screen((p.0 + way.0, p.1 + way.1), img)).collect();
        (at, ((s.size / 2.0 / shown_scale(&self.shown, img)) as f32).max(SMALL))
    }

    /// Where the source of stroke `k` begins on the screen.
    #[cfg(test)]
    pub(super) fn source_at(&self, k: usize, img: egui::Rect) -> egui::Pos2 {
        self.path(&self.stamps[k], self.stamps[k].from.unwrap(), img).0[0]
    }

    /// Where stroke `k` begins on the screen.
    #[cfg(test)]
    pub(super) fn stroke_at(&self, k: usize, img: egui::Rect) -> egui::Pos2 {
        self.path(&self.stamps[k], (0.0, 0.0), img).0[0]
    }

    /// The chosen stroke's source first, unless its stroke is nearer; then
    /// the nearest stroke.
    fn hit(&self, p: egui::Pos2, img: egui::Rect) -> Option<Under> {
        // How far from its middle, when within it.
        let on = |s: &Stamp, way: (f64, f64)| {
            let (path, r) = self.path(s, way, img);
            Some(away(p, &path)).filter(|d| *d <= r)
        };
        let strokes = (0..self.stamps.len()).filter_map(|k| Some((on(&self.stamps[k], (0.0, 0.0))?, Under::Stroke(k))));
        let source = self.chosen.and_then(|k| Some((on(&self.stamps[k], self.stamps[k].from?)?, Under::Source(k))));
        source.into_iter().chain(strokes).min_by(|a, b| a.0.total_cmp(&b.0)).map(|h| h.1)
    }
}

/// How far `p` is from `path`.
fn away(p: egui::Pos2, path: &[egui::Pos2]) -> f32 {
    let to = |a: egui::Pos2, b: egui::Pos2| {
        let way = b - a;
        let t = if way.length_sq() > 0.0 { ((p - a).dot(way) / way.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
        p.distance(a + way * t)
    };
    path.windows(2).map(|s| to(s[0], s[1])).chain(path.first().map(|&a| to(a, a))).fold(f32::INFINITY, f32::min)
}

/// The outline of a stroke of radius `r` along `path`, closed.
fn around(path: &[egui::Pos2], r: f32) -> Vec<egui::Pos2> {
    let mut path = path.to_vec();
    path.dedup_by(|a, b| a.distance(*b) < 0.5);
    let arc = |c: egui::Pos2, from: f32, turn: f32| (0..=16).map(move |k| c + egui::Vec2::angled(from + turn * k as f32 / 16.0) * r);
    let (Some(&first), Some(&last)) = (path.first(), path.last()) else { return Vec::new() };
    if path.len() < 2 {
        return arc(first, 0.0, std::f32::consts::TAU).collect();
    }
    let ways: Vec<egui::Vec2> = path.windows(2).map(|s| (s[1] - s[0]).normalized()).collect();
    // A side of the path: at each place, away from it.
    let side = |sign: f32| -> Vec<egui::Pos2> {
        (0..path.len())
            .map(|k| {
                let way = (ways[k.max(1) - 1] + ways[k.min(ways.len() - 1)]).normalized();
                path[k] + way.rot90() * (sign * r)
            })
            .collect()
    };
    let pi = std::f32::consts::PI;
    let mut out = side(1.0);
    out.extend(arc(last, ways[ways.len() - 1].rot90().angle(), pi));
    out.extend(side(-1.0).into_iter().rev());
    out.extend(arc(first, (-ways[0].rot90()).angle(), pi));
    out
}

impl App {
    /// The Retouch tool is at work on the frame shown.
    pub(super) fn retouching(&self) -> bool {
        self.view.open && self.view.retouch.open && !self.view.look.scan && self.selected.is_some_and(|i| i < self.frames.len())
    }

    /// The Retouch tool taken up, or left.
    pub(super) fn open_retouch(&mut self, open: bool) {
        self.view.retouch.forget();
        if open {
            self.open_masks(false);
            (self.view.cropping, self.view.ring.open, self.view.compare, self.view.picking) = (false, false, false, None);
            (self.tab, self.hide_panel, self.panel.target) = (Tab::Settings, false, Target::Frame);
        }
        self.view.retouch.open = open;
    }

    /// The tools that draw on the positive left: another one is taken.
    pub(super) fn leave_tools(&mut self) {
        self.open_masks(false);
        self.open_retouch(false);
    }

    /// Escape: the stroke under way or the one chosen let go.
    pub(super) fn put_stroke_down(&mut self) {
        self.view.retouch.forget();
        self.save();
    }

    /// Frame `i`'s strokes: its own, else the roll's.
    pub(super) fn stamps_of(&self, i: usize) -> Vec<Stamp> {
        let Ok(res) = &self.resolved else { return Vec::new() };
        res.frames.get(&self.frames[i].number).unwrap_or(&res.roll).retouch.clone()
    }

    /// The strokes of the active frame were `was` before an undo or a redo:
    /// the one chosen still is, if it is there; no gesture goes on.
    pub(super) fn strokes_restored(&mut self, was: &[Stamp]) {
        let now = self.selected.filter(|&i| i < self.frames.len()).map(|i| self.stamps_of(i)).unwrap_or_default();
        let chosen = self.view.retouch.chosen.filter(|&k| k < was.len());
        self.view.retouch.forget();
        self.view.retouch.chosen = if was.len() == now.len() { chosen } else { chosen.and_then(|k| now.iter().position(|s| *s == was[k])) };
    }

    /// Frame `i`'s strokes set to `stamps`, its own.
    fn set_stamps(&mut self, i: usize, stamps: &[Stamp]) {
        let n = self.frames[i].number;
        let roll = self.settings.roll.contains_key("retouch");
        let list = toml::Value::Array(stamps.iter().map(|s| toml::Value::String(s.text())).collect());
        // None, over the roll's: said by an empty list.
        let value = (!stamps.is_empty() || roll).then_some(list);
        if self.settings.frames.get(&n).and_then(|t| t.get("retouch")) == value.as_ref() {
            return;
        }
        self.set(Some(n), "retouch", value);
        self.changed(Some(i));
    }

    /// [`App::set_stamps`] as a step of its own for undo.
    fn step_stamps(&mut self, i: usize, stamps: &[Stamp]) {
        self.save();
        self.set_stamps(i, stamps);
        self.save();
    }

    /// Frame `i`'s strokes on the picture, while the tool is at work.
    pub(super) fn strokes_shown(&self, i: usize, orient: Orient) -> Option<Strokes> {
        if !self.retouching() {
            return None;
        }
        let stamps = self.stamps_of(i);
        let chosen = self.view.retouch.chosen.filter(|&k| k < stamps.len());
        Some(Strokes { shown: self.shown_of(i, orient)?, proxy: self.frames[i].proxy.clone()?, stamps, chosen })
    }

    /// The next stroke's width, mm, on a picture shown as `shown`.
    fn stroke_size(&self, shown: &Shown) -> f32 {
        let (w, h) = (shown.size.0 * shown.place.dx.0.hypot(shown.place.dx.1), shown.size.1 * shown.place.dy.0.hypot(shown.place.dy.1));
        self.view.retouch.size.unwrap_or((w.min(h) * FIRST) as f32).clamp(*SIZE.start(), *SIZE.end())
    }

    /// The clean place for `s` on frame `i`, another than `avoid`: searched
    /// on the scan the view has loaded, else on the preview.
    fn source_of(&self, i: usize, s: &Stamp, avoid: Option<(f64, f64)>) -> Option<(f64, f64)> {
        let f = self.frames.get(i)?;
        let full = self.work.viewer.loaded(&f.path);
        full.as_ref().or(f.proxy.as_ref())?.source(s, avoid)
    }

    /// The stroke painted along `path` (mm, straightened) laid on frame `i`,
    /// its source found.
    fn lay_stroke(&mut self, i: usize, on: &mut Strokes, path: &[(f64, f64)]) {
        let size = self.stroke_size(&on.shown) as f64;
        let points: Vec<(f64, f64)> = simplified(path, OFF.0.min(size * OFF.1)).into_iter().map(|p| on.proxy.read(p)).collect();
        if on.stamps.len() >= MAX_STAMPS {
            return self.say(tr!("{} strokes at most", MAX_STAMPS));
        }
        if points.len() > MAX_POINTS {
            return self.say(tr!("this stroke is too long: paint it in several").into());
        }
        let tool = &self.view.retouch;
        let mut s = Stamp { kind: tool.kind, size: hundredth(size), feather: round(tool.feather), points, from: None };
        s.from = self.source_of(i, &s, None);
        if s.kind == Kind::Clone && s.from.is_none() {
            return self.say(tr!("no clean place found near: a smaller stroke, or Heal").into());
        }
        on.stamps.push(s);
        self.step_stamps(i, &on.stamps);
        self.view.retouch.chosen = Some(on.stamps.len() - 1);
    }

    /// The strokes of frame `i` drawn over the picture at `img`; painted,
    /// chosen and moved through `resp`, the picture's.
    pub(super) fn edit_strokes(&mut self, ui: &egui::Ui, i: usize, mut on: Strokes, resp: &egui::Response, painter: &egui::Painter, img: egui::Rect) {
        let (space, origin) = ui.input(|inp| (inp.key_down(Key::Space), inp.pointer.press_origin()));
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = origin.filter(|p| !space && img.contains(*p))
        {
            let at = on.shown.mm(p, img);
            // What was changed before is a step of its own.
            self.save();
            self.view.retouch.held = Some(match on.hit(p, img) {
                Some(Under::Source(k)) => Held::Source(on.stamps[k].clone(), at),
                Some(Under::Stroke(k)) => {
                    self.view.retouch.chosen = Some(k);
                    Held::Stroke(on.stamps[k].clone(), at)
                }
                None => {
                    self.view.retouch.chosen = None;
                    Held::Path(vec![at])
                }
            });
        } else if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos().filter(|p| !space && img.contains(*p))
        {
            match on.hit(p, img) {
                Some(Under::Stroke(k) | Under::Source(k)) => self.view.retouch.chosen = Some(k),
                None => {
                    let at = on.shown.mm(p, img);
                    self.lay_stroke(i, &mut on, &[at]);
                }
            }
        }
        if let Some(mut held) = self.view.retouch.held.take() {
            let over = resp.drag_stopped() || !resp.dragged();
            let now = resp.interact_pointer_pos().map(|p| on.shown.mm(p, img));
            let source = matches!(held, Held::Source(..));
            match held {
                Held::Path(ref mut path) => {
                    // Every place the pointer went through since the last frame.
                    let moves = ui.input(|inp| inp.events.iter().filter_map(|e| if let egui::Event::PointerMoved(p) = e { Some(*p) } else { None }).collect::<Vec<_>>());
                    path.extend(moves.into_iter().map(|p| on.shown.mm(p, img)).chain(now));
                    path.dedup();
                    if over {
                        self.lay_stroke(i, &mut on, path);
                    }
                }
                Held::Stroke(ref start, from) | Held::Source(ref start, from) => {
                    if let (Some(k), Some(p)) = (self.view.retouch.chosen.filter(|&k| k < on.stamps.len()), now) {
                        on.stamps[k] = moved(start, (p.0 - from.0, p.1 - from.1), source, &on.proxy);
                        self.set_stamps(i, &on.stamps);
                    }
                    if over {
                        self.save();
                    }
                }
            }
            self.view.retouch.held = (!over).then_some(held);
        }
        on.chosen = self.view.retouch.chosen.filter(|&k| k < on.stamps.len());
        self.paint_strokes_shown(ui, &on, resp, painter, img, space);
    }

    /// The outlines of the strokes, the source of the chosen one, and the
    /// brush under the pointer.
    fn paint_strokes_shown(&self, ui: &egui::Ui, on: &Strokes, resp: &egui::Response, painter: &egui::Painter, img: egui::Rect, space: bool) {
        let tool = &self.view.retouch;
        let under = resp.hover_pos().filter(|p| img.contains(*p)).and_then(|p| on.hit(p, img));
        for (k, s) in on.stamps.iter().enumerate().filter(|(k, _)| !tool.hidden && Some(*k) != on.chosen) {
            let (path, r) = on.path(s, (0.0, 0.0), img);
            outline(painter, around(&path, r), 1.0, if under == Some(Under::Stroke(k)) { 230 } else { 120 });
        }
        if let Some(s) = on.chosen.map(|k| &on.stamps[k]) {
            let (path, r) = on.path(s, (0.0, 0.0), img);
            // The way to the source, from edge to edge.
            if let Some(f) = s.from {
                let (source, _) = on.path(s, f, img);
                let way = source[0] - path[0];
                if way.length() > 2.0 * r {
                    let n = way.normalized() * r;
                    painter.line_segment([path[0] + n, source[0] - n], egui::Stroke::new(1.0, egui::Color32::from_white_alpha(170)));
                }
                let edge = around(&source, r);
                painter.add(egui::Shape::line(edge.clone(), egui::Stroke::new(3.0, egui::Color32::from_black_alpha(90))));
                painter.extend(egui::Shape::dashed_line(&edge, egui::Stroke::new(1.5, egui::Color32::WHITE), 4.0, 3.0));
            }
            let edge = around(&path, r);
            painter.add(egui::Shape::line(edge.clone(), egui::Stroke::new(3.5, egui::Color32::from_black_alpha(110))));
            painter.add(egui::Shape::line(edge, egui::Stroke::new(1.5, AMBER)));
        }
        let r = (self.stroke_size(&on.shown) as f64 / 2.0 / shown_scale(&on.shown, img)) as f32;
        match &tool.held {
            Some(Held::Path(path)) => {
                let path: Vec<egui::Pos2> = path.iter().map(|&p| on.shown.screen(p, img)).collect();
                outline(painter, around(&path, r.max(1.5)), 1.5, 230);
            }
            Some(_) => ui.set_cursor_icon(egui::CursorIcon::Grabbing),
            None => {}
        }
        if let Some(p) = resp.hover_pos().or(resp.interact_pointer_pos()).filter(|p| tool.held.is_none() && !space && img.contains(*p)) {
            if under.is_some() {
                ui.set_cursor_icon(egui::CursorIcon::Grab);
            } else {
                // Too small to be seen: the pointer stays too.
                outline(painter, around(&[p], r.max(1.5)), 1.5, 230);
                ui.set_cursor_icon(if r > SMALL { egui::CursorIcon::None } else { egui::CursorIcon::Crosshair });
            }
        }
        if on.stamps.is_empty() && tool.held.is_none() {
            super::views::tag(painter, painter.clip_rect().center_top() + egui::vec2(0.0, 8.0), egui::Align2::CENTER_TOP, tr!("Click a speck, or paint along a hair (Space+drag: move the image)"));
        }
    }

    /// The tool's keys, instead of the settings': the width, another source,
    /// the outlines, Delete the chosen stroke (never the frame).
    pub(super) fn retouch_keys(&mut self, ctx: &egui::Context) {
        let Some(i) = self.selected else { return };
        let (hide, other, delete) = ctx.input_mut(|inp| {
            (
                inp.consume_key(Modifiers::NONE, Key::O),
                inp.consume_key(Modifiers::NONE, Key::Slash),
                inp.consume_key(Modifiers::NONE, Key::Delete) | inp.consume_key(Modifiers::NONE, Key::Backspace),
            )
        });
        if hide {
            self.view.retouch.hidden = !self.view.retouch.hidden;
            self.say(if self.view.retouch.hidden { tr!("the strokes without their outlines") } else { tr!("the strokes outlined") }.into());
        }
        let steps = super::zones::size_steps(ctx);
        if steps != 0.0
            && let Some(shown) = self.shown_of(i, Orient::default())
        {
            let mut stamps = self.stamps_of(i);
            let chosen = self.view.retouch.chosen.and_then(|k| stamps.get_mut(k));
            let was = chosen.as_ref().map_or_else(|| self.stroke_size(&shown), |s| s.size as f32);
            // A hundredth of a mm at least.
            let size = (was * STEP.powf(steps)).clamp(*SIZE.start(), *SIZE.end());
            let size = if (size - was).abs() < 0.01 { (was + 0.01 * steps.signum()).clamp(*SIZE.start(), *SIZE.end()) } else { size };
            self.view.retouch.size = Some(size);
            if let Some(s) = chosen {
                s.size = hundredth(size as f64);
                if let Some(p) = &self.frames[i].proxy {
                    *s = held(s.clone(), p);
                }
                self.set_stamps(i, &stamps);
            }
        }
        if other {
            self.another_source(i);
        }
        if delete {
            self.remove_stroke(i);
        }
    }

    /// Another clean place for the chosen stroke.
    fn another_source(&mut self, i: usize) {
        let mut stamps = self.stamps_of(i);
        let Some(s) = self.view.retouch.chosen.and_then(|k| stamps.get_mut(k)) else { return };
        match self.source_of(i, s, s.from) {
            Some(f) => {
                s.from = Some(f);
                self.step_stamps(i, &stamps);
            }
            None => self.say(tr!("no other clean place found near").into()),
        }
    }

    fn remove_stroke(&mut self, i: usize) {
        let mut stamps = self.stamps_of(i);
        if let Some(k) = self.view.retouch.chosen.filter(|&k| k < stamps.len()) {
            stamps.remove(k);
            self.step_stamps(i, &stamps);
        }
        self.view.retouch.forget();
    }

    /// The side panel while the tool is at work: the next stroke's settings,
    /// or the chosen one's.
    pub(super) fn retouch_panel(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.selected else { return };
        let n = self.frames[i].number;
        let mut stamps = self.stamps_of(i);
        let (fill, text) = widgets::accent(ui);
        let roll = !stamps.is_empty() && !self.settings.frames.get(&n).is_some_and(|t| t.contains_key("retouch"));
        widgets::band(ui, fill, text, if roll { tr!("The roll's strokes: changed here, they become frame {}'s own", n) } else { tr!("Strokes of frame {} alone", n) });
        ui.add_space(4.0);
        ui.add(egui::Label::new(egui::RichText::new(tr!("Click a speck, or paint along a hair or a scratch: it is covered with a clean place near, that you can move. Not in the DNG, which is edited again.")).weak()).wrap());
        ui.add_space(6.0);
        let chosen = self.view.retouch.chosen.filter(|&k| k < stamps.len());
        widgets::heading(ui, &chosen.map_or_else(|| tr!("Next stroke").to_string(), |k| tr!("Stroke {} of {}", k + 1, stamps.len())));
        let Some(shown) = self.shown_of(i, Orient::default()) else { return };
        let first = self.stroke_size(&shown);
        let (mut kind, mut size, mut feather) = match chosen.map(|k| &stamps[k]) {
            Some(s) => (s.kind, s.size as f32, s.feather as f32),
            None => (self.view.retouch.kind, first, self.view.retouch.feather),
        };
        let kinds = [
            widgets::Segment::new(Kind::Heal, tr!("Heal")).hover(tr!("The grain of the clean place, the tone of what is around the defect")),
            widgets::Segment::new(Kind::Clone, tr!("Clone")).hover(tr!("The clean place copied as it is: along an edge, on a pattern")),
        ];
        if widgets::segmented(ui, &mut kind, &kinds, true) {
            self.view.retouch.kind = kind;
            if let Some(k) = chosen {
                stamps[k].kind = kind;
                if stamps[k].from.is_none() {
                    stamps[k].from = self.source_of(i, &stamps[k], None);
                }
                if kind == Kind::Clone && stamps[k].from.is_none() {
                    self.say(tr!("no clean place found near: a smaller stroke, or Heal").into());
                } else {
                    self.step_stamps(i, &stamps);
                }
            }
        }
        ui.add_space(4.0);
        let mut m = Moves::default();
        number_as(ui, &mut m, tr!("Width mm"), tr!("The stroke's width on the film: a little more than the defect's ([ ] or Shift+wheel)"), &mut size, SIZE, first, true);
        number(ui, &mut m, tr!("Softness"), tr!("How soft its edge is"), &mut feather, 0.0..=1.0, FEATHER as f32);
        if m.began {
            self.save();
        }
        if m.changed {
            (self.view.retouch.size, self.view.retouch.feather) = (Some(size), feather);
            if let Some(k) = chosen {
                (stamps[k].size, stamps[k].feather) = (hundredth(size as f64), round(feather));
                if let Some(p) = &self.frames[i].proxy {
                    stamps[k] = held(stamps[k].clone(), p);
                }
                self.set_stamps(i, &stamps);
            }
        }
        if m.ended {
            self.save();
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(chosen.is_some(), egui::Button::new(tr!("Another source"))).on_hover_text(tr!("Cover it with another clean place (/); or drag the dashed outline")).clicked() {
                self.another_source(i);
            }
            if ui.add_enabled(chosen.is_some(), egui::Button::new(tr!("Delete stroke"))).on_hover_text(tr!("Delete this stroke (Delete)")).clicked() {
                self.remove_stroke(i);
            }
        });
        ui.separator();
        ui.label(match stamps.len() {
            0 => tr!("No stroke yet").to_string(),
            1 => tr!("1 stroke").to_string(),
            n => tr!("{} strokes", n),
        });
        let mut outlined = !self.view.retouch.hidden;
        if ui.checkbox(&mut outlined, tr!("Outline the strokes (O)")).changed() {
            self.view.retouch.hidden = !outlined;
        }
        if stamps.len() > 1 && ui.button(tr!("Clear all")).on_hover_text(tr!("Delete every stroke of this frame")).clicked() {
            self.view.retouch.forget();
            self.step_stamps(i, &[]);
        }
    }
}

/// `v` mm as a stroke keeps it.
fn hundredth(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Stroke `s` moved by `way` mm with its source, or its `source` alone.
fn moved(s: &Stamp, way: (f64, f64), source: bool, proxy: &Proxy) -> Stamp {
    let mut s = s.clone();
    if source {
        // Never on the stroke itself: nothing would be covered.
        let was = s.from;
        s.from = was.map(|f| (hundredth(f.0 + way.0), hundredth(f.1 + way.1)));
        s.from = proxy.from_within(&s).filter(|f| *f != (0.0, 0.0)).or(was);
        s
    } else {
        for p in &mut s.points {
            let at = proxy.straightened(*p);
            *p = proxy.read((at.0 + way.0, at.1 + way.1));
        }
        held(s, proxy)
    }
}

/// `s`, moved or made wider, its source as the render takes it, whole in
/// the scan: the outline shows what is used. A source the scan's edge would
/// push onto the stroke goes to its other side.
fn held(mut s: Stamp, proxy: &Proxy) -> Stamp {
    let Some(f) = s.from else { return s };
    let long = |f: (f64, f64)| f.0.hypot(f.1);
    let within = |f| proxy.from_within(&Stamp { from: Some(f), ..s.clone() }).unwrap_or(f);
    let mut best = within(f);
    if long(best) < s.size.min(long(f)) {
        let other = within((-f.0, -f.1));
        best = if long(other) > long(best) { other } else { best };
    }
    // No room at all: as it was.
    s.from = Some(best).filter(|f| *f != (0.0, 0.0)).or(s.from);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_goes_around() {
        let (a, b, c) = (egui::pos2(0.0, 0.0), egui::pos2(50.0, 0.0), egui::pos2(80.0, 40.0));
        for path in [&[a][..], &[a, a], &[a, b], &[a, b, c]] {
            let out = around(path, 5.0);
            assert!(out.len() > 16 && out.iter().all(|p| (4.0..5.5).contains(&away(*p, path))), "{path:?} {out:?}");
        }
        assert!(around(&[], 5.0).is_empty() && away(a, &[]).is_infinite());
        assert_eq!((away(egui::pos2(25.0, 3.0), &[a, b]), away(egui::pos2(-3.0, 4.0), &[a, b])), (3.0, 5.0));
    }
}
