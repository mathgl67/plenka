// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Masks tool (M): circles, gradients and brush strokes drawn on the
//! positive, each mask with settings of its own (`--zone`), as LightCraft does it: a tile taken
//! up and the shape dragged on the picture, a pin on each mask, handles on
//! the chosen one, its area tinted while it changes nothing yet, its sliders
//! in the side panel. A mask is always the active frame's: drawn over the
//! roll's, they become that frame's.
//!
//! Places are in mm of the straightened scan ([`Shown`] leads there from
//! the screen). Each gesture is a step for undo. The brush paints a mask of
//! its own, or adds to and erases the chosen one; it stays in hand until
//! put down.

use crate::look;
use crate::icons::{self, Icon};
use super::crop::AMBER;
use super::settings_panel::pointer_slider;
use super::print::{parse_stops, stops_text, Stops};
use super::{round, slider, App, Tab};
use crate::i18n::tr;
use crate::keymap::{hint, keys_of, Act};
use crate::widgets;
use crate::work::Orient;
use super::views::Tool;
use eframe::egui;
use egui::Key;
use plenka_filmscan::frames::Rect;
use plenka_filmscan::stop::Stop;
use plenka_filmscan::perspective::Homography;
use plenka_filmscan::zone::{simplified, Fit, Place, Shape, Stroke, Tones, Zone, MAX_POINTS, MAX_STOPS, MAX_ZONES};
use plenka_roll::settings::Rotate;
use std::ops::RangeInclusive;

/// How near a pin or a handle the pointer takes it, points.
const REACH: f32 = 10.0;
/// How far the handle that turns a circle is from its edge, points.
const TURN_AWAY: f32 = 24.0;
/// The smallest radius or gradient drawn, mm.
const MIN_MM: f64 = 0.1;
/// The largest radius drawn, mm.
const MAX_MM: f64 = 500.0;
/// A drag shorter than this (points) is a click: a shape of a usual size.
const SHORT: f32 = 6.0;
/// The long edge of the tint, pixels.
const TINT_EDGE: f32 = 900.0;
/// The brush's diameter, mm.
const BRUSH: RangeInclusive<f32> = 0.2..=60.0;
/// How much [ and ] and a notch of the wheel change it.
const BRUSH_STEP: f32 = 1.2;
/// How far a stroke kept may be from the one drawn, mm at most, and as a
/// share of the brush.
const STROKE_OFF: (f64, f64) = (0.05, 0.02);
/// The key of the masks in the text copied (not `zone`: their places are
/// from the picture's center, not the scan's corner).
const COPIED: &str = "masks";

/// What a tile draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Circle,
    Gradient,
    /// The next stroke starts a mask of its own.
    Brush,
}

/// The brush, kept from a frame to the next.
#[derive(Clone, Copy, Debug)]
pub(super) struct Brush {
    /// Its diameter, mm (none yet: a tenth of the picture).
    pub(super) size: Option<f32>,
    pub(super) feather: f32,
    opacity: f32,
}

impl Default for Brush {
    fn default() -> Brush {
        Brush { size: None, feather: 0.5, opacity: 1.0 }
    }
}

/// A stroke being painted.
struct Painting {
    /// The masks before it, the one painted on among them.
    zones: Vec<Zone>,
    index: usize,
    erase: bool,
    /// As drawn, mm.
    path: Vec<(f64, f64)>,
}

/// What a drag holds of a mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grab {
    Move,
    /// An end of an ellipse's axis: the first radius or the second.
    Radius(usize),
    Turn,
    /// A gradient's end: where it is whole (0), where it is gone (1).
    End(usize),
}

/// A mask being drawn or changed on the picture.
struct Drag {
    index: usize,
    held: Held,
    from: egui::Pos2,
}

/// What a drag changes.
enum Held {
    /// A shape being drawn.
    New(Kind),
    /// A mask by one of its handles, as it was when the drag began.
    Mask(Grab, Zone),
}

/// The tool's state.
#[derive(Default)]
pub(super) struct ZoneTool {
    /// The mask whose handles and sliders show, by its place in the list.
    pub(super) chosen: Option<usize>,
    /// The tile taken up: the next drag draws it.
    pub(super) creating: Option<Kind>,
    /// The chosen mask's area always tinted (O).
    pub(super) tint: bool,
    drag: Option<Drag>,
    /// The brush is in hand: to add (false) or to erase.
    pub(super) painting: Option<bool>,
    pub(super) brush: Brush,
    /// The area painted not tinted while the brush is in hand (O).
    bare: bool,
    stroke: Option<Painting>,
    /// The tint was drawn.
    #[cfg(test)]
    pub(super) tinted: bool,
    /// A slider of the panel is held: no tint over what it changes.
    sliding: bool,
    /// One of those of its tones, set by the area they leave: tinted.
    toning: bool,
    /// The mask under the pointer in the panel's list.
    listed: Option<usize>,
    /// The tint as last made, for the mask and place it was made for.
    layer: Option<(Zone, Place, egui::TextureHandle)>,
}

impl ZoneTool {
    /// Another frame: nothing of the former one's held.
    pub(super) fn forget(&mut self) {
        *self = ZoneTool { tint: self.tint, brush: self.brush, ..ZoneTool::default() };
    }

    /// A tile or the brush is in hand.
    pub(super) fn busy(&self) -> bool {
        self.creating.is_some() || self.painting.is_some()
    }

    /// Nothing in hand, no gesture under way ([`App::put_zone_down`] for one
    /// given up).
    fn put_down(&mut self) {
        (self.creating, self.painting, self.drag, self.stroke) = (None, None, None, None);
    }

    /// The gesture under way given up, what is in hand kept.
    pub(super) fn drop_gesture(&mut self) {
        (self.drag, self.stroke) = (None, None);
    }

    /// Take up `kind`, or put it down (None).
    fn take(&mut self, kind: Option<Kind>) {
        self.put_down();
        (self.creating, self.painting) = (kind, (kind == Some(Kind::Brush)).then_some(false));
    }
}

/// Where the positive on the screen is on the scan.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shown {
    /// The picture's, in pixels of the scan at full size.
    pub(super) place: Place,
    /// The picture's size in them.
    pub(super) size: (f64, f64),
    /// How it is turned on the screen.
    pub(super) orient: Orient,
}

impl Shown {
    /// The place in mm of a point at `at` (fractions of the picture as
    /// shown).
    fn mm_at(&self, at: (f64, f64)) -> (f64, f64) {
        let m = self.orient.matrix();
        let (x, y) = (at.0 - 0.5, at.1 - 0.5);
        // Shown = M picture, M orthogonal.
        let (u, v) = (m[0][0] as f64 * x + m[1][0] as f64 * y, m[0][1] as f64 * x + m[1][1] as f64 * y);
        self.place.at((u + 0.5) * self.size.0, (v + 0.5) * self.size.1)
    }

    pub(super) fn mm(&self, p: egui::Pos2, img: egui::Rect) -> (f64, f64) {
        self.mm_at((((p.x - img.min.x) / img.width()) as f64, ((p.y - img.min.y) / img.height()) as f64))
    }

    pub(super) fn screen(&self, mm: (f64, f64), img: egui::Rect) -> egui::Pos2 {
        let m = self.orient.matrix();
        let (x, y) = self.place.pixel(mm);
        let (u, v) = (x / self.size.0 - 0.5, y / self.size.1 - 0.5);
        let (a, b) = (m[0][0] as f64 * u + m[0][1] as f64 * v, m[1][0] as f64 * u + m[1][1] as f64 * v);
        egui::pos2(img.min.x + (a + 0.5) as f32 * img.width(), img.min.y + (b + 0.5) as f32 * img.height())
    }

    /// The place of a picture of `w` x `h` pixels turned as on the screen.
    fn turned(&self, (w, h): (usize, usize)) -> Place {
        // From its pixels to the picture's: as `mm_at`.
        let m = self.orient.matrix();
        let (sw, sh) = self.size;
        let row = |k: usize, size: f64| {
            let (a, b) = (m[0][k] as f64, m[1][k] as f64);
            [a / w as f64 * size, b / h as f64 * size, (0.5 - (a + b) / 2.0) * size]
        };
        let ([a, b, c], [d, e, f]) = (row(0, sw), row(1, sh));
        self.place.through(&Homography([a, b, c, d, e, f, 0.0, 0.0, 1.0]))
    }

    /// The picture's width and height on the scan, mm, by the length of a
    /// pixel in its middle.
    pub(super) fn size_mm(&self) -> (f64, f64) {
        let p = self.place.pixel_mm(self.size.0 / 2.0, self.size.1 / 2.0);
        (self.size.0 * p.0, self.size.1 * p.1)
    }

    /// The picture's width as it is shown, in pixels of the scan.
    pub(super) fn width_px(&self) -> f64 {
        if self.orient.quarters % 2 == 1 { self.size.1 } else { self.size.0 }
    }

    /// The middle of the picture, mm.
    fn center(&self) -> (f64, f64) {
        self.mm_at((0.5, 0.5))
    }

    /// The way right on the screen: a unit vector on the scan.
    fn right(&self) -> (f64, f64) {
        self.way((0.0, 0.5), (1.0, 0.5))
    }

    /// The way down.
    fn down(&self) -> (f64, f64) {
        self.way((0.5, 0.0), (0.5, 1.0))
    }

    fn way(&self, from: (f64, f64), to: (f64, f64)) -> (f64, f64) {
        let (a, b) = (self.mm_at(from), self.mm_at(to));
        let d = (b.0 - a.0).hypot(b.1 - a.1).max(1e-9);
        ((b.0 - a.0) / d, (b.1 - a.1) / d)
    }

    /// Mask `z` of the scan placed on the picture as shown: mm right and
    /// down from its middle.
    fn lifted(&self, z: &Zone) -> Zone {
        let (c, r, d) = (self.center(), self.right(), self.down());
        z.carried(|p| {
            let (x, y) = (p.0 - c.0, p.1 - c.1);
            (x * r.0 + y * r.1, x * d.0 + y * d.1)
        })
    }

    /// Back on this scan, a mask another picture's [`Shown::lifted`] gave.
    fn laid(&self, z: &Zone) -> Zone {
        let (c, r, d) = (self.center(), self.right(), self.down());
        z.carried(|p| (c.0 + p.0 * r.0 + p.1 * d.0, c.1 + p.0 * r.1 + p.1 * d.1))
    }
}

/// `degrees` from -90 (left out) to 90: an ellipse half a turn on is the
/// same.
fn half_turn(degrees: f64) -> f64 {
    let a = degrees.rem_euclid(180.0);
    if a > 90.0 { a - 180.0 } else { a }
}

/// An ellipse about `center` with `rx` along `right` (a unit vector) and
/// `ry` across it, its angle the smallest that says so.
fn ellipse(center: (f64, f64), right: (f64, f64), rx: f64, ry: f64) -> Shape {
    let angle = half_turn(right.1.atan2(right.0).to_degrees());
    let (rx, ry) = (rx.clamp(MIN_MM, MAX_MM), ry.clamp(MIN_MM, MAX_MM));
    let feather = 0.5;
    // On its side: the radii exchanged rather than turned.
    if angle.abs() > 45.0 {
        let angle = if angle > 0.0 { angle - 90.0 } else { angle + 90.0 };
        return Shape::Circle { center, radii: (ry, rx), angle, feather };
    }
    Shape::Circle { center, radii: (rx, ry), angle, feather }
}

/// `p` straight across or straight up from `from`, whichever is nearer.
fn straight(p: egui::Pos2, from: egui::Pos2) -> egui::Pos2 {
    if (p.x - from.x).abs() >= (p.y - from.y).abs() { egui::pos2(p.x, from.y) } else { egui::pos2(from.x, p.y) }
}

/// The shape drawn by a drag from `a` to `b` on the screen; by a click
/// (`b` as near), one of a usual size there.
fn drawn(kind: Kind, a: egui::Pos2, b: egui::Pos2, shift: bool, shown: &Shown, img: egui::Rect) -> Shape {
    let click = (b - a).length() < SHORT;
    let side = img.width().min(img.height());
    match kind {
        Kind::Circle => {
            let d = if click { egui::Vec2::splat(side * 0.15) } else { (b - a).abs() };
            let d = if shift { egui::Vec2::splat(d.max_elem()) } else { d };
            let scale = shown_scale(shown, img);
            ellipse(shown.mm(a, img), shown.right(), d.x as f64 * scale, d.y as f64 * scale)
        }
        Kind::Gradient => {
            let b = if click { a + egui::vec2(0.0, side * 0.3) } else if shift { straight(b, a) } else { b };
            let (from, to) = (shown.mm(a, img), shown.mm(b, img));
            // Zoomed far in, a short one would be nothing once written.
            let (d, len) = ((to.0 - from.0, to.1 - from.1), (to.0 - from.0).hypot(to.1 - from.1));
            let k = if len < MIN_MM { MIN_MM / len.max(1e-9) } else { 1.0 };
            Shape::Gradient { from, to: (from.0 + d.0 * k, from.1 + d.1 * k) }
        }
        Kind::Brush => Shape::Brush,
    }
}

/// mm per point of the screen.
pub(super) fn shown_scale(shown: &Shown, img: egui::Rect) -> f64 {
    let (a, b) = (shown.mm_at((0.0, 0.5)), shown.mm_at((1.0, 0.5)));
    (b.0 - a.0).hypot(b.1 - a.1) / img.width().max(1.0) as f64
}

/// Mask `z` with what `grab` holds dragged from `a` to `b` on the screen.
fn dragged(z: &Zone, grab: Grab, a: egui::Pos2, b: egui::Pos2, shift: bool, shown: &Shown, img: egui::Rect) -> Zone {
    let (from, to) = (shown.mm(a, img), shown.mm(b, img));
    let mut out = z.clone();
    match (&mut out.shape, grab) {
        (_, Grab::Move) => return z.moved((to.0 - from.0, to.1 - from.1)),
        (Shape::Circle { center, radii, angle, .. }, Grab::Radius(k)) => {
            let (s, c) = angle.to_radians().sin_cos();
            let axis = if k == 0 { (c, s) } else { (-s, c) };
            let r = ((to.0 - center.0) * axis.0 + (to.1 - center.1) * axis.1).abs().clamp(MIN_MM, MAX_MM);
            match (shift, k) {
                (true, _) => *radii = (r, r),
                (_, 0) => radii.0 = r,
                _ => radii.1 = r,
            }
        }
        (Shape::Circle { center, angle, .. }, Grab::Turn) => {
            let way = |p: (f64, f64)| (p.1 - center.1).atan2(p.0 - center.0).to_degrees();
            let mut now = *angle + way(to) - way(from);
            if shift {
                now = (now / 15.0).round() * 15.0;
            }
            *angle = half_turn(now);
        }
        (Shape::Gradient { from: whole, to: gone }, Grab::End(k)) => {
            let other = if k == 0 { *gone } else { *whole };
            let p = if shift { shown.mm(straight(b, shown.screen(other, img)), img) } else { to };
            if (p.0 - other.0).hypot(p.1 - other.1) >= MIN_MM {
                *(if k == 0 { whole } else { gone }) = p;
            }
        }
        _ => {}
    }
    out
}

/// The masks of the frame shown, on the picture.
pub(super) struct OnPicture {
    shown: Shown,
    zones: Vec<Zone>,
    chosen: Option<usize>,
    creating: bool,
    painting: bool,
}

/// Where a mask's pin is, mm.
fn pin(z: &Zone) -> Option<(f64, f64)> {
    match z.shape {
        Shape::Circle { center, .. } => Some(center),
        Shape::Gradient { from, to } => Some(((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0)),
        Shape::Brush => z.strokes.first().and_then(|s| s.points.first()).copied(),
    }
}

/// The handles of `z` on the screen, but its pin.
fn handles(z: &Zone, shown: &Shown, img: egui::Rect) -> Vec<(Grab, egui::Pos2)> {
    match z.shape {
        Shape::Circle { center, radii, angle, .. } => {
            let (s, c) = angle.to_radians().sin_cos();
            let at = |u: f64, v: f64| shown.screen((center.0 + u * c - v * s, center.1 + u * s + v * c), img);
            let (middle, ends) = (at(0.0, 0.0), [at(0.0, -radii.1), at(0.0, radii.1)]);
            // On the end that is up on the screen, however the scan lies.
            let up = if ends[1].y < ends[0].y { ends[1] } else { ends[0] };
            vec![
                (Grab::Radius(0), at(radii.0, 0.0)),
                (Grab::Radius(0), at(-radii.0, 0.0)),
                (Grab::Radius(1), ends[0]),
                (Grab::Radius(1), ends[1]),
                (Grab::Turn, up + (up - middle).normalized() * TURN_AWAY),
            ]
        }
        Shape::Gradient { from, to } => vec![(Grab::End(0), shown.screen(from, img)), (Grab::End(1), shown.screen(to, img))],
        Shape::Brush => Vec::new(),
    }
}

impl OnPicture {
    /// The mask, and what of it, under `p`: the nearest pin or handle in
    /// reach, the chosen mask's first.
    fn hit(&self, p: egui::Pos2, img: egui::Rect) -> Option<(usize, Grab)> {
        // Not under the brush.
        if self.painting {
            return None;
        }
        let chosen = self.chosen.and_then(|k| Some((k, self.zones.get(k)?)));
        let mut all: Vec<(usize, Grab, egui::Pos2)> = chosen.into_iter().flat_map(|(k, z)| handles(z, &self.shown, img).into_iter().map(move |(g, at)| (k, g, at))).collect();
        let order = chosen.map(|c| c.0).into_iter().chain((0..self.zones.len()).filter(|k| Some(*k) != self.chosen));
        all.extend(order.filter_map(|k| Some((k, Grab::Move, self.shown.screen(pin(&self.zones[k])?, img)))));
        // The first of those as near.
        all.into_iter().map(|(k, g, at)| (k, g, at.distance(p))).filter(|h| h.2 <= REACH).min_by(|a, b| a.2.total_cmp(&b.2)).map(|(k, g, _)| (k, g))
    }

    /// Whether a drag from `p` is the tool's (else it moves the image).
    pub(super) fn grabs(&self, p: egui::Pos2, img: egui::Rect) -> bool {
        ((self.creating || self.painting) && img.contains(p)) || self.hit(p, img).is_some()
    }

    pub(super) fn painting(&self) -> bool {
        self.painting
    }
}

/// A line seen on any picture: light on dark.
pub(super) fn outline(painter: &egui::Painter, points: Vec<egui::Pos2>, width: f32, alpha: u8) {
    painter.add(egui::Shape::line(points.clone(), egui::Stroke::new(width + 2.0, egui::Color32::from_black_alpha(alpha / 2))));
    painter.add(egui::Shape::line(points, egui::Stroke::new(width, egui::Color32::from_white_alpha(alpha))));
}

/// The outline of the chosen mask, and its handles.
fn paint_shape(painter: &egui::Painter, z: &Zone, shown: &Shown, img: egui::Rect) {
    match z.shape {
        Shape::Circle { center, radii, angle, feather } => {
            let (s, c) = angle.to_radians().sin_cos();
            let ring = |k: f64| -> Vec<egui::Pos2> {
                (0..=96)
                    .map(|i| {
                        let (v, u) = (i as f64 / 96.0 * std::f64::consts::TAU).sin_cos();
                        let (u, v) = (u * radii.0 * k, v * radii.1 * k);
                        shown.screen((center.0 + u * c - v * s, center.1 + u * s + v * c), img)
                    })
                    .collect()
            };
            outline(painter, ring(1.0), 1.5, 230);
            // Whole within this one.
            if feather > 0.02 && feather < 0.98 {
                outline(painter, ring(1.0 - feather), 1.0, 110);
            }
        }
        Shape::Gradient { from, to } => {
            let (a, b) = (shown.screen(from, img), shown.screen(to, img));
            let across = (b - a).normalized().rot90() * painter.clip_rect().size().length() * 2.0;
            outline(painter, vec![a - across, a + across], 1.5, 230);
            outline(painter, vec![b - across, b + across], 1.0, 110);
            outline(painter, vec![a, b], 1.0, 160);
        }
        // Its strokes' paths, those that erase fainter.
        Shape::Brush => {
            for s in &z.strokes {
                outline(painter, s.points.iter().map(|&p| shown.screen(p, img)).collect(), 1.0, if s.erase { 70 } else { 150 });
            }
        }
    }
    for (grab, at) in handles(z, shown, img) {
        if grab == Grab::Turn {
            painter.circle(at, 5.0, egui::Color32::TRANSPARENT, egui::Stroke::new(3.5, egui::Color32::from_black_alpha(140)));
            painter.circle(at, 5.0, egui::Color32::TRANSPARENT, egui::Stroke::new(2.0, egui::Color32::WHITE));
        } else {
            painter.circle(at, 5.0, egui::Color32::WHITE, egui::Stroke::new(1.5, egui::Color32::from_black_alpha(180)));
        }
    }
}

/// The name of mask `k` in the list.
fn name(z: &Zone, k: usize) -> String {
    match z.shape {
        Shape::Circle { .. } => tr!("Circle {}", k + 1),
        Shape::Gradient { .. } => tr!("Gradient {}", k + 1),
        Shape::Brush => tr!("Brush {}", k + 1),
    }
}

/// The steps [ ] and Shift+wheel ask of a brush's size.
impl App {
    pub(super) fn size_steps(&self, ctx: &egui::Context) -> f32 {
        let keys = self.count(ctx, Act::BrushLarger) as f32 - self.count(ctx, Act::BrushSmaller) as f32;
        let wheel = ctx.input(|i| {
            let notches = i.events.iter().map(|e| match e {
                egui::Event::MouseWheel { unit, delta, modifiers, .. } if modifiers.shift && !modifiers.command => {
                    let d = delta.x + delta.y;
                    if *unit == egui::MouseWheelUnit::Point { d / 50.0 } else { d }
                }
                _ => 0.0,
            });
            notches.sum::<f32>()
        });
        keys + wheel
    }
}

/// A tile: what it draws, chosen while it is taken up.
fn tile(ui: &mut egui::Ui, kind: Kind, on: bool, enabled: bool, width: f32) -> bool {
    let (text, hover) = match kind {
        Kind::Circle => (tr!("Circle"), tr!("Then drag on the picture from the middle of what to change (Shift: a perfect circle); a click sets one of a usual size")),
        Kind::Gradient => (tr!("Gradient"), tr!("Then drag on the picture from where the effect is whole to where it ends (Shift: straight); a click sets one of a usual size")),
        Kind::Brush => (tr!("Brush"), tr!("Then paint on the picture what to change; Ctrl erases, [ ] or Shift+wheel sizes the brush")),
    };
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 54.0), sense);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, text));
    let chosen = ui.visuals().selection;
    let look = ui.style().interact(&resp);
    let (fill, color) = if on { (chosen.bg_fill, chosen.stroke.color) } else if enabled { (look.weak_bg_fill, look.fg_stroke.color) } else { (look.weak_bg_fill, ui.visuals().weak_text_color()) };
    let p = ui.painter();
    p.rect_filled(rect, crate::look::CORNER, fill);
    let c = rect.center() - egui::vec2(0.0, 9.0);
    match kind {
        Kind::Circle => {
            p.circle_stroke(c, 9.0, egui::Stroke::new(1.5, color));
            p.circle_filled(c, 4.0, color.gamma_multiply(0.6));
        }
        Kind::Gradient => {
            for (k, a) in [1.0, 0.65, 0.4, 0.2].into_iter().enumerate() {
                let y = c.y - 8.0 + k as f32 * 5.0;
                p.hline(c.x - 12.0..=c.x + 12.0, y, egui::Stroke::new(3.0, color.gamma_multiply(a)));
            }
        }
        Kind::Brush => {
            // A stroke, thick to thin.
            for k in 0..=24 {
                let t = k as f32 / 24.0;
                p.circle_filled(c + egui::vec2(t * 24.0 - 12.0, (t * std::f32::consts::TAU).sin() * 5.0), 4.0 - 2.5 * t, color);
            }
        }
    }
    p.text(rect.center_bottom() - egui::vec2(0.0, 6.0), egui::Align2::CENTER_BOTTOM, text, egui::TextStyle::Body.resolve(ui.style()), color);
    resp.on_hover_text(hover).clicked()
}

/// What the panel's sliders did.
#[derive(Default)]
pub(super) struct Moves {
    pub(super) changed: bool,
    pub(super) began: bool,
    pub(super) ended: bool,
    held: bool,
}

/// The names' column in the panel, points.
const NAMES: f32 = 92.0;

/// A mask's slider: `v` from `default` (a double click goes back to it).
pub(super) fn number(ui: &mut egui::Ui, m: &mut Moves, name: &str, hover: &str, v: &mut f32, range: RangeInclusive<f32>, default: f32) {
    number_as(ui, m, name, hover, v, range, default, false);
}

/// A mask's exposure `ev` as a printer counts it: stops under the enlarger
/// of `stop` EV each, by steps; burnt in, more, darkens, dodged lightens.
fn local_exposure(ui: &mut egui::Ui, m: &mut Moves, ev: &mut f32, stop: f32, by: Stops) {
    let step = by.size();
    // As many steps as the mask's exposure has room for.
    let most = (MAX_STOPS / stop / step + 1e-3).floor().max(1.0) * step;
    let was = -*ev / stop;
    let mut v = was;
    number_with(ui, m, tr!("Local exposure"), tr!("In stops under the enlarger: burnt in, more, it darkens; dodged, less, it lightens"), &mut v, -most..=most, 0.0, |s| s.step_by(step as f64).custom_formatter(|v, _| stops_text(v as f32)).custom_parser(parse_stops));
    if v != was {
        *ev = round(-v * stop).clamp(-MAX_STOPS as f64, MAX_STOPS as f64) as f32 + 0.0;
    }
}

/// [`number`], its rail in equal ratios (`log`).
#[allow(clippy::too_many_arguments)]
pub(super) fn number_as(ui: &mut egui::Ui, m: &mut Moves, name: &str, hover: &str, v: &mut f32, range: RangeInclusive<f32>, default: f32, log: bool) {
    number_with(ui, m, name, hover, v, range, default, |s| s.logarithmic(log).fixed_decimals(2));
}

/// [`number`], its slider as `look` makes it.
#[allow(clippy::too_many_arguments)]
fn number_with(ui: &mut egui::Ui, m: &mut Moves, name: &str, hover: &str, v: &mut f32, range: RangeInclusive<f32>, default: f32, look: impl FnOnce(egui::Slider<'_>) -> egui::Slider<'_>) {
    ui.horizontal(|ui| {
        let h = ui.spacing().interact_size.y;
        let label = ui
            .allocate_ui_with_layout(egui::vec2(NAMES, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(NAMES);
                ui.label(name).on_hover_text(hover).id
            })
            .inner;
        ui.spacing_mut().interact_size.x = 52.0;
        ui.spacing_mut().slider_width = (ui.available_width() - 52.0 - 28.0).max(60.0);
        let r = pointer_slider(ui, look(slider(v, range)), label).on_hover_text(hover);
        m.held |= r.dragged() || r.is_pointer_button_down_on();
        m.began |= r.drag_started();
        m.ended |= r.drag_stopped() || r.clicked();
        if super::settings_panel::reset_asked(&r) {
            *v = default;
            (m.changed, m.ended) = (true, true);
        } else if r.changed() {
            *v = round(*v) as f32;
            m.changed = true;
        }
    });
}

impl App {
    /// The Masks tool is at work on the frame shown.
    pub(super) fn masking(&self) -> bool {
        self.view.open && self.view.has(Tool::Masks) && !self.view.look.scan && self.selected.is_some_and(|i| i < self.frames.len())
    }

    /// The Masks tool taken up, or left.
    pub(super) fn open_masks(&mut self, open: bool) {
        self.view.zones = ZoneTool { tint: self.view.zones.tint, brush: self.view.zones.brush, ..ZoneTool::default() };
        self.view.put_down(Tool::Masks);
        if open {
            self.view.retouch.forget();
            self.view.print.forget(false);
            self.show_positive();
            self.view.tool = Tool::Masks;
            // Its list and sliders are in the side panel.
            (self.tab, self.hide_panel) = (Tab::Settings, false);
            self.follow_target();
        }
    }

    /// Frame `i`'s masks: its own, else the roll's.
    pub(super) fn zones_of(&self, i: usize) -> Vec<Zone> {
        let Ok(res) = &self.resolved else { return Vec::new() };
        res.frames.get(&self.frames[i].number).unwrap_or(&res.roll).zone.clone()
    }

    /// Frame `i`'s masks set to `zones`, its own.
    fn set_zones(&mut self, i: usize, zones: &[Zone]) {
        let n = self.frames[i].number;
        let roll = self.settings.roll.contains_key("zone");
        let list = toml::Value::Array(zones.iter().map(|z| toml::Value::String(z.text())).collect());
        // None, over the roll's: said by an empty list.
        let value = (!zones.is_empty() || roll).then_some(list);
        if self.settings.frames.get(&n).and_then(|t| t.get("zone")) == value.as_ref() {
            return;
        }
        self.set(Some(n), "zone", value);
        self.changed(Some(i));
    }

    /// [`App::set_zones`] as a step of its own for undo.
    fn step_zones(&mut self, i: usize, zones: &[Zone]) {
        self.save();
        self.set_zones(i, zones);
        self.save();
    }

    /// Where frame `i`'s positive is on its scan, shown turned by `orient`.
    pub(super) fn shown_of(&self, i: usize, orient: Orient) -> Option<Shown> {
        let f = self.frames.get(i)?;
        let (proxy, measured, roll) = (f.proxy.as_ref()?, f.measured.as_ref()?, self.work.analysis.as_ref()?);
        let res = self.resolved.as_ref().ok()?;
        let fa = res.frames.get(&f.number).unwrap_or(&res.roll);
        let whole = proxy.whole();
        let full = whole.scan;
        let r = proxy.picture(fa, roll, measured).unwrap_or(Rect { x: 0, y: 0, width: full.0, height: full.1 });
        let place = Place::of_scan(full, whole.resolution as f64, full).cut(full, (r.x, r.y), plenka_roll::convert::warp_of(fa, measured.upright));
        Some(Shown { place, size: (r.width as f64, r.height as f64), orient })
    }

    /// [`App::shown_of`], turned as the settings and the roll's vote say
    /// (the preview of a frame out of view may be late).
    pub(super) fn as_shown(&self, i: usize) -> Option<Shown> {
        let n = self.frames.get(i).filter(|f| f.measured.is_some())?.number;
        let res = self.resolved.as_ref().ok()?;
        let fa = res.frames.get(&n).unwrap_or(&res.roll);
        let turned = match fa.rotation(i, n) {
            Rotate::Angle(a) => a,
            Rotate::Auto => *self.work.analysis.as_ref()?.rotations.get(self.item_of(i)?)?,
        };
        self.shown_of(i, Orient::new(fa.mirror, turned))
    }

    /// Frame `i`'s masks on the picture, while the tool is at work.
    pub(super) fn zones_shown(&self, i: usize, orient: Orient) -> Option<OnPicture> {
        if !self.masking() {
            return None;
        }
        let zones = self.zones_of(i);
        let chosen = self.view.zones.chosen.filter(|&k| k < zones.len());
        Some(OnPicture { shown: self.shown_of(i, orient)?, zones, chosen, creating: self.view.zones.creating.is_some(), painting: self.view.zones.painting.is_some() })
    }

    /// The brush's diameter, mm, on a picture shown as `shown`.
    fn brush_size(&self, shown: &Shown) -> f32 {
        let (w, h) = shown.size_mm();
        self.view.zones.brush.size.unwrap_or((w.min(h) * 0.1) as f32).clamp(*BRUSH.start(), *BRUSH.end())
    }

    /// The brush on frame `i`: a stroke added to the chosen mask, or
    /// starting one, through `resp`, the picture's; a click paints a dot.
    fn paint_strokes(&mut self, ui: &egui::Ui, i: usize, on: &mut OnPicture, resp: &egui::Response, img: egui::Rect) {
        let Some(erase) = self.view.zones.painting else { return };
        let (space, command, origin) = ui.input(|inp| (inp.key_down(Key::Space), inp.modifiers.command, inp.pointer.press_origin()));
        let from = if resp.clicked() { resp.interact_pointer_pos() } else { origin.filter(|_| resp.drag_started_by(egui::PointerButton::Primary)) };
        if let Some(p) = from.filter(|p| !space && img.contains(*p)) {
            // What was changed before is a step of its own.
            self.save();
            let mut zones = on.zones.clone();
            let index = match on.chosen.filter(|_| self.view.zones.creating.is_none()) {
                Some(k) => k,
                None if self.room_for_one(&zones) => {
                    zones.push(Zone::new(Shape::Brush));
                    zones.len() - 1
                }
                None => return,
            };
            // Nothing to erase on an empty one.
            let empty = zones[index].shape == Shape::Brush && !zones[index].invert && zones[index].strokes.is_empty();
            self.view.zones.stroke = Some(Painting { zones, index, erase: (erase != command) && !empty, path: vec![on.shown.mm(p, img)] });
            (self.view.zones.creating, self.view.zones.chosen) = (None, Some(index));
        }
        let size = self.brush_size(&on.shown) as f64;
        let brush = self.view.zones.brush;
        let Some(s) = &mut self.view.zones.stroke else { return };
        if resp.dragged() || resp.drag_stopped() {
            // Every place the pointer went through since the last frame.
            let moves = ui.input(|inp| inp.events.iter().filter_map(|e| if let egui::Event::PointerMoved(p) = e { Some(*p) } else { None }).collect::<Vec<_>>());
            s.path.extend(moves.into_iter().chain(resp.interact_pointer_pos()).map(|p| on.shown.mm(p, img)));
            s.path.dedup();
        }
        let points = simplified(&s.path, STROKE_OFF.0.min(size * STROKE_OFF.1));
        let mut zones = s.zones.clone();
        let there: usize = zones[s.index].strokes.iter().map(|t| t.points.len()).sum();
        let full = there + points.len() > MAX_POINTS;
        if !full {
            zones[s.index].strokes.push(Stroke { erase: s.erase, size, feather: round(brush.feather), opacity: brush.opacity, points });
            self.set_zones(i, &zones);
            on.zones = zones;
        }
        if full || resp.drag_stopped() || !resp.dragged() {
            self.view.zones.stroke = None;
            self.save();
        }
        if full {
            self.view.zones.put_down();
            self.say(tr!("this mask holds no more strokes: start another").into());
        }
    }

    /// The brush under the pointer: its size, where it is whole, and
    /// whether it adds or erases.
    fn paint_brush(&self, ui: &egui::Ui, shown: &Shown, painter: &egui::Painter, resp: &egui::Response, img: egui::Rect) {
        let (Some(erase), Some(p)) = (self.view.zones.painting, resp.hover_pos().or(resp.interact_pointer_pos()).filter(|p| img.contains(*p))) else { return };
        if ui.input(|i| i.key_down(Key::Space)) {
            return;
        }
        let erase = self.view.zones.stroke.as_ref().map_or(erase != ui.input(|i| i.modifiers.command), |s| s.erase);
        let r = (self.brush_size(shown) as f64 / 2.0 / shown_scale(shown, img)) as f32;
        let ring = |r: f32, alpha: u8| {
            painter.circle_stroke(p, r, egui::Stroke::new(3.0, egui::Color32::from_black_alpha(alpha / 2)));
            painter.circle_stroke(p, r, egui::Stroke::new(1.5, egui::Color32::from_white_alpha(alpha)));
        };
        ring(r, 230);
        let hard = r * (1.0 - self.view.zones.brush.feather);
        if hard > 2.0 && r - hard > 2.0 {
            ring(hard, 110);
        }
        for (width, color) in [(3.5, egui::Color32::from_black_alpha(150)), (1.5, egui::Color32::WHITE)] {
            let s = egui::Stroke::new(width, color);
            painter.line_segment([p - egui::vec2(4.0, 0.0), p + egui::vec2(4.0, 0.0)], s);
            if !erase {
                painter.line_segment([p - egui::vec2(0.0, 4.0), p + egui::vec2(0.0, 4.0)], s);
            }
        }
        ui.set_cursor_icon(egui::CursorIcon::None);
    }

    /// Whether a mask more is allowed over `zones`: else says so, and puts
    /// the tile down.
    fn room_for_one(&mut self, zones: &[Zone]) -> bool {
        let room = zones.len() < MAX_ZONES;
        if !room {
            self.view.zones.put_down();
            self.say(tr!("{} masks at most", MAX_ZONES));
        }
        room
    }

    /// Escape, a tile or the brush in hand: put down. A shape not drawn to
    /// its end is not kept; a stroke is, as far as it went.
    pub(super) fn put_zone_down(&mut self) {
        let new = self.view.zones.drag.take().filter(|d| matches!(d.held, Held::New(_)));
        self.view.zones.put_down();
        if let (Some(d), Some(i)) = (new, self.selected) {
            let mut zones = self.zones_of(i);
            if d.index < zones.len() {
                zones.remove(d.index);
                self.set_zones(i, &zones);
            }
            self.view.zones.chosen = None;
        }
        self.save();
    }

    /// The shapes of frame `i` drawn, moved and sized through `resp`, the
    /// picture's; a click chooses one.
    fn drag_shapes(&mut self, ui: &egui::Ui, i: usize, on: &mut OnPicture, resp: &egui::Response, img: egui::Rect) {
        let (shift, space, origin) = ui.input(|inp| (inp.modifiers.shift, inp.key_down(Key::Space), inp.pointer.press_origin()));
        let (shown, creating) = (on.shown, self.view.zones.creating);
        if resp.drag_started_by(egui::PointerButton::Primary)
            && !space
            && let Some(p) = origin
        {
            if let Some(kind) = creating.filter(|_| img.contains(p)) {
                if self.room_for_one(&on.zones) {
                    // What was changed before is a step of its own.
                    self.save();
                    self.view.zones.drag = Some(Drag { index: on.zones.len(), held: Held::New(kind), from: p });
                }
            } else if let Some((k, grab)) = on.hit(p, img) {
                self.save();
                self.view.zones.chosen = Some(k);
                self.view.zones.drag = Some(Drag { index: k, held: Held::Mask(grab, on.zones[k].clone()), from: p });
            }
        }
        if let Some(d) = &self.view.zones.drag {
            if let Some(p) = resp.interact_pointer_pos() {
                let z = match &d.held {
                    Held::Mask(grab, start) => dragged(start, *grab, d.from, p, shift, &shown, img),
                    Held::New(kind) => Zone::new(drawn(*kind, d.from, p, shift, &shown, img)),
                };
                let k = d.index;
                match on.zones.get_mut(k) {
                    Some(old) => *old = z,
                    None => on.zones.push(z),
                }
                self.view.zones.chosen = Some(k.min(on.zones.len() - 1));
                self.set_zones(i, &on.zones);
            }
            if resp.drag_stopped() || !resp.dragged() {
                self.view.zones.put_down();
                self.save();
            }
        } else if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            if let Some(kind) = creating.filter(|_| img.contains(p)) {
                if self.room_for_one(&on.zones) {
                    on.zones.push(Zone::new(drawn(kind, p, p, false, &shown, img)));
                    self.step_zones(i, &on.zones);
                    self.view.zones.chosen = Some(on.zones.len() - 1);
                    self.view.zones.put_down();
                }
            } else {
                self.view.zones.chosen = on.hit(p, img).map(|h| h.0);
            }
        }
    }

    /// The masks of frame `i` drawn over the picture at `img`, and changed
    /// through `resp`, the picture's.
    pub(super) fn edit_zones(&mut self, ui: &egui::Ui, i: usize, mut on: OnPicture, resp: &egui::Response, painter: &egui::Painter, img: egui::Rect) {
        let space = ui.input(|inp| inp.key_down(Key::Space));
        let (shown, creating) = (on.shown, self.view.zones.creating);
        let painting = on.painting;
        // The panel says them again at each of its passes: hidden, nothing.
        let (listed, shy) = (self.view.zones.listed.take(), std::mem::take(&mut self.view.zones.sliding));
        let toning = std::mem::take(&mut self.view.zones.toning);
        if painting {
            self.paint_strokes(ui, i, &mut on, resp, img);
        } else {
            self.drag_shapes(ui, i, &mut on, resp, img);
        }
        on.chosen = self.view.zones.chosen.filter(|&k| k < on.zones.len());
        let under = resp.hover_pos().and_then(|p| on.hit(p, img));
        let held = self.view.zones.drag.is_some();
        if resp.hovered() && !space {
            if held {
                ui.set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if creating.is_some() {
                ui.set_cursor_icon(egui::CursorIcon::Crosshair);
            } else if under.is_some() {
                ui.set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
        // The tint: a mask that changes nothing yet, one whose pin (or row in
        // the list) is under the pointer, or the chosen one when asked.
        let pointed = under.filter(|u| u.1 == Grab::Move && !held).map(|u| u.0).or(listed);
        // Under the brush, always: what is painted is seen.
        let shows = if painting { !self.view.zones.bare } else { self.view.zones.tint };
        let tinted = pointed.or(on.chosen.filter(|&k| shows || toning || !on.zones[k].is_set())).filter(|&k| !shy && k < on.zones.len());
        #[cfg(test)]
        {
            self.view.zones.tinted = tinted.is_some();
        }
        if let Some(k) = tinted {
            self.paint_tint(ui, i, &on.zones[k], &shown, painter, img);
        }
        // Under the brush, the picture alone.
        if painting {
            self.paint_brush(ui, &shown, painter, resp, img);
        }
        if let Some(k) = on.chosen.filter(|_| !shy && !painting) {
            paint_shape(painter, &on.zones[k], &shown, img);
        }
        for (k, z) in on.zones.iter().enumerate().filter(|_| !painting) {
            let Some(at) = pin(z).map(|p| shown.screen(p, img)) else { continue };
            let color = if on.chosen == Some(k) { AMBER } else { egui::Color32::from_gray(225) };
            painter.circle_filled(at, 8.0, crate::look::over::PATCH);
            if z.off {
                painter.circle_stroke(at, 5.0, egui::Stroke::new(1.5, color));
            } else {
                painter.circle_filled(at, 5.5, color);
            }
        }
        let text = match self.view.zones.creating {
            Some(Kind::Circle) => tr!("Drag from the middle of what to change (Escape: cancel)"),
            Some(Kind::Gradient) => tr!("Drag from where the effect is whole to where it ends (Escape: cancel)"),
            Some(Kind::Brush) => tr!("Paint what to change (Escape: put the brush down)"),
            None => return,
        };
        super::views::tag(painter, painter.clip_rect().center_top() + egui::vec2(0.0, 8.0), egui::Align2::CENTER_TOP, text);
    }

    /// The weights of frame `i`'s mask `area`, that follows the edges or
    /// keeps to some tones, from the frame's preview.
    fn fit_of(&self, i: usize, area: &Zone) -> Option<Fit> {
        let f = self.frames.get(i)?;
        let (proxy, measured, roll) = (f.proxy.as_ref()?, f.measured.as_ref()?, self.work.analysis.as_ref()?);
        let res = self.resolved.as_ref().ok()?;
        let fa = res.frames.get(&f.number).unwrap_or(&res.roll);
        let cut = proxy.cut(fa, roll, measured);
        let an = self.item_of(i).map_or(&roll.analysis, |k| roll.of_frame(k));
        let an = plenka_roll::convert::own_analysis(an, fa);
        Fit::until(area, &cut.planes, cut.img.width as usize, cut.img.height as usize, &cut.place, cut.film, &an.tone_fn(fa.black.unwrap_or([0.0; 3])), Stop::NEVER).ok()
    }

    /// Where mask `z` of frame `i` acts, in red over the picture.
    fn paint_tint(&mut self, ui: &egui::Ui, i: usize, z: &Zone, shown: &Shown, painter: &egui::Painter, img: egui::Rect) {
        let k = TINT_EDGE / img.width().max(img.height()).max(1.0);
        let size = [(img.width() * k).round().max(1.0) as usize, (img.height() * k).round().max(1.0) as usize];
        let place = shown.turned((size[0], size[1]));
        // Its settings change nothing here.
        let area = z.area();
        if self.view.zones.layer.as_ref().is_none_or(|l| l.0 != area || l.1 != place) {
            let weights = match area.fitted().then(|| self.fit_of(i, &area)).flatten() {
                Some(fit) => fit.seen(&place, size[0], size[1]),
                None => area.weights(&place, Rect { x: 0, y: 0, width: size[0], height: size[1] }),
            };
            let red = |w: f32| egui::Color32::from_rgba_unmultiplied(235, 30, 30, (w * 130.0).round() as u8);
            let image = egui::ColorImage::new(size, weights.into_iter().map(red).collect());
            match &mut self.view.zones.layer {
                Some(l) => {
                    l.2.set(image, egui::TextureOptions::LINEAR);
                    (l.0, l.1) = (area, place);
                }
                none => *none = Some((area, place, ui.ctx().load_texture("mask", image, egui::TextureOptions::LINEAR))),
            }
        }
        if let Some((_, _, t)) = &self.view.zones.layer {
            painter.image(t.id(), img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
    }

    /// The tool's keys, instead of the settings': O the tint, Delete the
    /// chosen mask (never the frame).
    pub(super) fn zone_keys(&mut self, ctx: &egui::Context) {
        let (tint, delete) = (self.pressed(ctx, Act::MaskTint), self.pressed(ctx, Act::DeletePart));
        if tint && self.view.zones.painting.is_some() {
            self.view.zones.bare = !self.view.zones.bare;
            self.say(if self.view.zones.bare { tr!("the picture without the red of the mask") } else { tr!("the mask in red while painting") }.into());
        } else if tint {
            self.view.zones.tint = !self.view.zones.tint;
            self.say(if self.view.zones.tint { tr!("the chosen mask always in red") } else { tr!("the chosen mask in red until it changes something") }.into());
        }
        if self.view.zones.painting.is_some()
            && let Some(shown) = self.selected.and_then(|i| self.shown_of(i, Orient::default()))
        {
            let steps = self.size_steps(ctx);
            if steps != 0.0 {
                let size = (self.brush_size(&shown) * BRUSH_STEP.powf(steps)).clamp(*BRUSH.start(), *BRUSH.end());
                self.view.zones.brush.size = Some(size);
            }
        }
        if delete && let (Some(i), Some(k)) = (self.selected, self.view.zones.chosen) {
            self.remove_zone(i, k);
        }
    }

    fn remove_zone(&mut self, i: usize, k: usize) {
        let mut zones = self.zones_of(i);
        if k < zones.len() {
            zones.remove(k);
            self.step_zones(i, &zones);
        }
        (self.view.zones.chosen, self.view.zones.drag, self.view.zones.stroke) = (None, None, None);
        self.view.zones.put_down();
    }

    /// Ctrl+C in the tool: the chosen mask (all of them if none is) as
    /// text, placed from the middle of the picture as it is shown.
    pub(super) fn copy_zones(&mut self, ctx: &egui::Context, i: usize) {
        let zones = self.zones_of(i);
        let chosen = self.view.zones.chosen.filter(|&k| k < zones.len());
        let Some(shown) = self.as_shown(i).filter(|_| !zones.is_empty()) else {
            self.say(tr!("no mask to copy").into());
            return;
        };
        let texts: Vec<toml::Value> = zones.iter().enumerate().filter(|(k, _)| chosen.is_none_or(|c| c == *k)).map(|(_, z)| toml::Value::String(shown.lifted(z).text())).collect();
        self.say(if texts.len() == 1 { tr!("1 mask copied").into() } else { tr!("{} masks copied", texts.len()) });
        let table: toml::Table = [(COPIED.to_string(), toml::Value::Array(texts))].into_iter().collect();
        ctx.copy_text(toml::to_string(&table).unwrap_or_default());
    }

    /// Masks in `text` (as [`App::copy_zones`] gives them) added to the
    /// selected frames, each at the same place of its picture, however it is
    /// turned. False if the text is not of masks.
    pub(super) fn paste_zones(&mut self, text: &str) -> bool {
        let Some(list) = text.parse::<toml::Table>().ok().and_then(|t| t.get(COPIED)?.as_array().cloned()) else { return false };
        let new: Result<Vec<Zone>, String> = list.iter().take(MAX_ZONES + 1).map(|v| Zone::parse(v.as_str().unwrap_or_default())).collect();
        let new = match new {
            Ok(z) => z,
            Err(e) => {
                self.say(tr!("not pasted: {}", e));
                return true;
            }
        };
        if new.is_empty() {
            self.say(tr!("no mask to paste").into());
            return true;
        }
        self.save();
        let all = self.selection();
        let mut done = 0;
        for &i in &all {
            let mut zones = self.zones_of(i);
            let Some(shown) = self.as_shown(i) else { continue };
            if zones.len() + new.len() > MAX_ZONES {
                continue;
            }
            zones.extend(new.iter().map(|z| shown.laid(z)));
            self.set_zones(i, &zones);
            if self.selected == Some(i) && self.masking() {
                self.view.zones.chosen = Some(zones.len() - 1);
            }
            done += 1;
        }
        self.save();
        self.say(if done < all.len() {
            tr!("masks pasted on {} of {} frames: the others are not measured yet, or would have more than {} masks", done, all.len(), MAX_ZONES)
        } else if let [i] = all[..] {
            tr!("masks pasted on frame {}", self.frames[i].number)
        } else {
            tr!("masks pasted on {} frames", done)
        });
        true
    }

    /// The brush taken up for the chosen mask, to add or to erase.
    fn brush_buttons(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let tool = &mut self.view.zones;
            for (erase, text, hover) in [(false, tr!("Paint"), tr!("The brush adds to this mask")), (true, tr!("Erase"), tr!("The brush takes away from this mask: a tree out of a sky (or Ctrl while painting)"))] {
                let on = tool.creating.is_none() && tool.painting == Some(erase);
                if ui.add(egui::Button::new(text).selected(on)).on_hover_text(hover).clicked() {
                    (tool.creating, tool.painting) = (None, (!on).then_some(erase));
                }
            }
        });
    }

    /// The brush's own sliders, while it is in hand.
    fn brush_sliders(&mut self, ui: &mut egui::Ui, i: usize) {
        if self.view.zones.painting.is_none() {
            return;
        }
        let Some(shown) = self.shown_of(i, Orient::default()) else { return };
        ui.separator();
        let now = self.brush_size(&shown);
        let mut size = now;
        let mut m = Moves::default();
        number_as(ui, &mut m, tr!("Brush mm"), tr!("The brush's diameter on the film, for the next strokes ([ ] or Shift+wheel)"), &mut size, BRUSH, now, true);
        if m.changed {
            self.view.zones.brush.size = Some(size);
        }
        let brush = &mut self.view.zones.brush;
        number(ui, &mut m, tr!("Brush edge"), tr!("How soft its edge is, for the next strokes"), &mut brush.feather, 0.0..=1.0, 0.5);
        number(ui, &mut m, tr!("Brush opacity"), tr!("How much the next strokes add or erase; going over a stroke again does not make it stronger"), &mut brush.opacity, 0.05..=1.0, 1.0);
    }

    /// The side panel while the tool is at work: the tiles, the frame's
    /// masks, the chosen one's settings.
    pub(super) fn zones_panel(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.selected else { return };
        let n = self.frames[i].number;
        let mut zones = self.zones_of(i);
        let color = self.frames[i].measured.as_ref().is_none_or(|m| m.samples.channels() == 3);
        let roll = !zones.is_empty() && !self.settings.frames.get(&n).is_some_and(|t| t.contains_key("zone"));
        if widgets::tool_band(ui, &if roll { tr!("The roll's masks: changed here, they become frame {}'s own", n) } else { tr!("Masks of frame {} alone", n) }) {
            self.open_masks(false);
            self.save();
            return;
        }
        ui.add_space(look::TIGHT);
        let room = zones.len() < MAX_ZONES;
        ui.horizontal(|ui| {
            let width = (ui.available_width() - ui.spacing().item_spacing.x * 2.0 - 12.0) / 3.0;
            for kind in [Kind::Circle, Kind::Gradient, Kind::Brush] {
                let on = self.view.zones.creating == Some(kind);
                if tile(ui, kind, on, room, width) {
                    self.view.zones.take((!on).then_some(kind));
                }
            }
        });
        ui.add_space(look::GAP);
        if zones.is_empty() {
            ui.weak(tr!("Take a shape, then drag on the picture: a part of it made lighter or darker, as when dodging and burning under the enlarger."));
        }
        // A step for undo: the list changed by a click.
        let mut step = false;
        self.view.zones.listed = None;
        let mut remove = None;
        let mut copy = None;
        for (k, z) in zones.iter_mut().enumerate() {
            let name = name(z, k);
            let row = ui.horizontal(|ui| {
                let (label, hover) = if z.off { (tr!("Show {}", name), tr!("Not applied: click to apply it")) } else { (tr!("Hide {}", name), tr!("Applied: click to see the picture without it")) };
                let on = !z.off;
                if icons::button(ui, Icon::Eye(on), &label, hover).clicked() {
                    z.off = !z.off;
                    step = true;
                }
                let width = (ui.available_width() - 2.0 * (20.0 + ui.spacing().item_spacing.x) - 12.0).max(40.0);
                let chosen = self.view.zones.chosen == Some(k);
                let mut title = egui::RichText::new(&name);
                if z.off {
                    title = title.weak();
                }
                if ui.add(egui::Button::selectable(chosen, title).right_text("").min_size(egui::vec2(width, 22.0))).clicked() {
                    self.view.zones.chosen = (!chosen).then_some(k);
                }
                if icons::button(ui, Icon::Duplicate, &tr!("Duplicate {}", name), tr!("Another one in the same place")).clicked() {
                    copy = Some(k);
                }
                if icons::button(ui, Icon::Cross, &tr!("Delete {}", name), &hint(tr!("Delete this mask"), Act::DeletePart)).clicked() {
                    remove = Some(k);
                }
            });
            if ui.rect_contains_pointer(row.response.rect) {
                self.view.zones.listed = Some(k);
            }
        }
        if let Some(k) = copy.filter(|_| room) {
            zones.insert(k + 1, zones[k].clone());
            self.view.zones.chosen = Some(k + 1);
            step = true;
        }
        if let Some(k) = remove {
            self.remove_zone(i, k);
            return;
        }
        if zones.len() > 1 && ui.horizontal(|ui| widgets::at_the_end(ui, tr!("Clear all"), tr!("Delete every mask of this frame"))).inner {
            self.say(tr!("{} masks removed ({})", zones.len(), keys_of(Act::Undo)));
            zones.clear();
            step = true;
            self.view.zones.chosen = None;
        }
        let mut m = Moves::default();
        let mut toning = false;
        if let Some(k) = self.view.zones.chosen.filter(|&k| k < zones.len()) {
            ui.add_space(look::GAP);
            widgets::heading(ui, &name(&zones[k], k));
            // A mask painted: the brush is its shape.
            let painted = zones[k].shape == Shape::Brush;
            if painted {
                self.brush_buttons(ui);
            }
            let easel = self.easel(i);
            if easel.is_some() {
                ui.horizontal(|ui| {
                    self.stops_switch(ui);
                    if self.stops.on {
                        self.stop_steps(ui);
                    }
                });
            }
            let z = &mut zones[k];
            match easel.filter(|_| self.stops.on) {
                Some(e) => local_exposure(ui, &mut m, &mut z.exposure, e.print.local_stop(e.now.contrast), self.stops),
                None => number(ui, &mut m, tr!("Exposure"), tr!("Lighter or darker, in stops"), &mut z.exposure, -MAX_STOPS..=MAX_STOPS, 0.0),
            }
            number(ui, &mut m, tr!("Contrast"), tr!("Contrast around middle grey, on the luminance (hues stay)"), &mut z.contrast, -1.0..=1.0, 0.0);
            number(ui, &mut m, tr!("Clarity"), tr!("Texture brought out (clouds, bark), or smoothed below 0"), &mut z.clarity, -1.0..=1.0, 0.0);
            if color {
                number(ui, &mut m, tr!("Saturation"), tr!("-1: gray, 1: twice the chroma, hue and luminance kept"), &mut z.saturation, -1.0..=1.0, 0.0);
                egui::CollapsingHeader::new(tr!("Balance")).id_salt("mask-balance").default_open(z.balance != [0.0; 3]).show_unindented(ui, |ui| {
                    for (v, name) in z.balance.iter_mut().zip([tr!("Red"), tr!("Green"), tr!("Blue")]) {
                        number(ui, &mut m, name, tr!("Stops of this color added or taken away"), v, -1.0..=1.0, 0.0);
                    }
                });
            }
            egui::CollapsingHeader::new(tr!("Grain and sharpness")).id_salt("mask-detail").default_open(z.grain != 0.0 || z.sharpen != 0.0).show_unindented(ui, |ui| {
                number(ui, &mut m, tr!("Grain"), tr!("Softens the grain here more than the frame's own setting does; below 0, less"), &mut z.grain, -1.0..=1.0, 0.0);
                number(ui, &mut m, tr!("Sharpen"), tr!("Sharpens here more than the frame's own setting does; below 0, less"), &mut z.sharpen, -1.0..=1.0, 0.0);
            });
            ui.separator();
            number(ui, &mut m, tr!("Amount"), tr!("How much of all this is applied"), &mut z.amount, 0.0..=1.0, 1.0);
            if let Shape::Circle { feather, .. } = &mut z.shape {
                let mut v = *feather as f32;
                number(ui, &mut m, tr!("Feather"), tr!("How soft its edge is"), &mut v, 0.0..=1.0, 0.5);
                if v != *feather as f32 {
                    *feather = round(v);
                }
            }
            let mut invert = z.invert;
            if widgets::checkbox(ui, &mut invert, tr!("Invert")).on_hover_text(tr!("Everything but this shape")).changed() {
                // What was painted, inside out too when there is only that.
                if z.shape == Shape::Brush { *z = z.turned_over() } else { z.invert = invert }
                step = true;
            }
            if widgets::checkbox(ui, &mut z.follow, tr!("Follow the edges")).on_hover_text(tr!("The mask stops at the edges of the picture near its own: a roof under a sky, without painting along it")).changed() {
                step = true;
            }
            egui::CollapsingHeader::new(tr!("Tones")).id_salt("mask-tones").default_open(z.tones.limits()).show_unindented(ui, |ui| {
                let held = std::mem::take(&mut m.held);
                let t = &mut z.tones;
                number(ui, &mut m, tr!("Darkest"), tr!("The mask leaves darker tones alone. Raise it to keep to the highlights: a sky, without the trees in front of it"), &mut t.from, 0.0..=1.0, 0.0);
                t.to = t.to.max(t.from);
                number(ui, &mut m, tr!("Lightest"), tr!("The mask leaves lighter tones alone. Lower it to keep to the shadows"), &mut t.to, 0.0..=1.0, 1.0);
                t.from = t.from.min(t.to);
                number(ui, &mut m, tr!("Softness"), tr!("How gradually the mask fades beyond these tones"), &mut t.soft, 0.0..=1.0, Tones::ALL.soft);
                toning = std::mem::replace(&mut m.held, held);
            });
            if !painted {
                ui.add_space(look::TIGHT);
                ui.weak(tr!("Refine with the brush"));
                self.brush_buttons(ui);
            }
            // The brush's own while it is in hand.
            let painting = self.view.zones.painting.is_some();
            let mut shows = if painting { !self.view.zones.bare } else { self.view.zones.tint };
            let r = widgets::checkbox(ui, &mut shows, hint(tr!("Always show the mask in red"), Act::MaskTint)).on_hover_text(tr!("Colors in red the part of the picture this mask changes; unticked, only until it changes something. Never in the export"));
            if r.changed() {
                *(if painting { &mut self.view.zones.bare } else { &mut self.view.zones.tint }) = shows != painting;
            }
        } else if self.view.zones.painting.is_some() {
            ui.add_space(look::GAP);
            widgets::heading(ui, tr!("Brush"));
        }
        self.brush_sliders(ui, i);
        (self.view.zones.sliding, self.view.zones.toning) = (m.held, toning);
        if step {
            self.step_zones(i, &zones);
        } else {
            if m.began {
                self.save();
            }
            if m.changed {
                self.set_zones(i, &zones);
            }
            if m.ended {
                self.save();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).hypot(a.1 - b.1) < 1e-3
    }

    /// Every way a 30 x 20 mm picture cut from a scan is shown, where it is
    /// drawn.
    fn all_shown() -> Vec<(Shown, egui::Rect)> {
        let scan = Place::of_scan((4000, 3000), 2540.0, (4000, 3000));
        let mut all = Vec::new();
        for degrees in [0.0, 7.0, -20.0] {
            for k in 0..8 {
                let orient = Orient { mirror: k >= 4, quarters: k % 4 };
                let size = if k % 2 == 1 { egui::vec2(400.0, 600.0) } else { egui::vec2(600.0, 400.0) };
                let shown = Shown { place: scan.cut((4000, 3000), (500, 400), degrees), size: (3000.0, 2000.0), orient };
                all.push((shown, egui::Rect::from_min_size(egui::pos2(40.0, 30.0), size)));
            }
        }
        all
    }

    #[test]
    fn the_screen_and_the_scan() {
        for (s, img) in all_shown() {
            for p in [img.min, img.max, img.center(), img.min + egui::vec2(123.0, 45.0)] {
                assert!(s.screen(s.mm(p, img), img).distance(p) < 1e-2, "{s:?}");
            }
            // 30 mm over 600 points.
            assert!((shown_scale(&s, img) - 0.05).abs() < 1e-6);
            // The tint's place: its middle, its corners.
            let t = s.turned((60, 40));
            assert!(close(t.at(30.0, 20.0), s.center()) && close(t.at(60.0, 0.0), s.mm(img.right_top(), img)));
        }
    }

    /// What is drawn is where it was drawn, however the picture is turned.
    #[test]
    fn shapes_as_they_are_drawn() {
        for (s, img) in all_shown() {
            let a = img.center();
            let circle = Zone::new(drawn(Kind::Circle, a, a + egui::vec2(100.0, -40.0), false, &s, img));
            let weight = |z: &Zone, p: egui::Pos2| {
                let (x, y) = s.mm(p, img);
                z.weights(&Place { origin: (x, y), dx: (1e-6, 0.0), dy: (0.0, 1e-6), ..Place::default() }, Rect { x: 0, y: 0, width: 1, height: 1 })[0]
            };
            assert!(weight(&circle, a) == 1.0 && weight(&circle, a + egui::vec2(98.0, 0.0)) > 0.0 && weight(&circle, a + egui::vec2(102.0, 0.0)) == 0.0);
            assert!(weight(&circle, a + egui::vec2(0.0, 38.0)) > 0.0 && weight(&circle, a + egui::vec2(0.0, 42.0)) == 0.0);
            let Shape::Circle { angle, .. } = circle.shape else { panic!() };
            assert!(angle.abs() <= 45.0);
            // Shift: as wide as high.
            let Shape::Circle { radii, .. } = drawn(Kind::Circle, a, a + egui::vec2(100.0, -40.0), true, &s, img) else { panic!() };
            assert!((radii.0 - 5.0).abs() < 1e-3 && (radii.1 - 5.0).abs() < 1e-3);
            // A gradient down the screen, straight with Shift.
            let down = Zone::new(drawn(Kind::Gradient, a, a + egui::vec2(12.0, 90.0), true, &s, img));
            for x in [-150.0, 0.0, 150.0] {
                let at = |y: f32| weight(&down, a + egui::vec2(x, y));
                assert!(at(-5.0) == 1.0 && (at(45.0) - 0.5).abs() < 0.01 && at(95.0) == 0.0);
            }
        }
    }

    /// However near its ends on the screen, a gradient drawn is one that
    /// reads back.
    #[test]
    fn a_tiny_gradient_reads_back() {
        for (s, _) in all_shown() {
            // Zoomed far in: 0.0005 mm a point.
            let img = egui::Rect::from_min_size(egui::pos2(-30_000.0, -20_000.0), egui::vec2(60_000.0, 40_000.0));
            let a = egui::pos2(100.0, 100.0);
            for d in [egui::vec2(7.0, 0.0), egui::vec2(-5.0, 6.0)] {
                let z = Zone::new(drawn(Kind::Gradient, a, a + d, false, &s, img));
                assert!(Zone::parse(&z.text()).is_ok(), "{}", z.text());
            }
        }
    }

    /// Lifted from one picture and laid on another, a mask is at the same
    /// place of what is shown, whatever way each is turned.
    #[test]
    fn a_mask_from_a_picture_to_another() {
        let all = all_shown();
        let (from, img) = &all[0];
        let a = img.center() + egui::vec2(-120.0, -90.0);
        let circle = Zone::new(drawn(Kind::Circle, a, a + egui::vec2(60.0, 25.0), false, from, *img));
        let sky = Zone::new(drawn(Kind::Gradient, a, a + egui::vec2(0.0, 70.0), false, from, *img));
        for (to, there) in &all {
            let c = to.laid(&from.lifted(&circle));
            let at = there.center() + egui::vec2(-120.0, -90.0);
            assert!(to.screen(pin(&c).unwrap(), *there).distance(at) < 0.1, "{to:?}");
            let wide = handles(&c, to, *there).into_iter().filter(|h| matches!(h.0, Grab::Radius(_))).map(|h| (h.1 - at).abs());
            assert!(wide.clone().any(|d| (d - egui::vec2(60.0, 0.0)).length() < 0.1) && wide.clone().any(|d| (d - egui::vec2(0.0, 25.0)).length() < 0.1), "{to:?}");
            let Shape::Gradient { from: whole, to: gone } = to.laid(&from.lifted(&sky)).shape else { panic!() };
            assert!(to.screen(whole, *there).distance(at) < 0.1 && to.screen(gone, *there).distance(at + egui::vec2(0.0, 70.0)) < 0.1, "{to:?}");
        }
    }

    #[test]
    fn handles_change_what_they_hold() {
        for (s, img) in all_shown() {
            let a = img.center();
            let z = Zone::new(drawn(Kind::Circle, a, a + egui::vec2(100.0, 40.0), false, &s, img));
            for (grab, at) in handles(&z, &s, img) {
                // Held and not moved: the same.
                let same = dragged(&z, grab, at, at, false, &s, img);
                let (Shape::Circle { radii: r, angle: t, .. }, Shape::Circle { radii, angle, center, .. }) = (same.shape, z.shape) else { panic!() };
                assert!(close(r, radii) && (t - angle).abs() < 1e-3, "{grab:?}");
                if let Grab::Radius(k) = grab {
                    // Twice as far.
                    let Shape::Circle { radii: r, center: c, .. } = dragged(&z, grab, at, a + (at - a) * 2.0, false, &s, img).shape else { panic!() };
                    let want = if k == 0 { (radii.0 * 2.0, radii.1) } else { (radii.0, radii.1 * 2.0) };
                    assert!(close(r, want) && close(c, center), "{grab:?}: {r:?} for {want:?}");
                    // Shift: a perfect circle.
                    let Shape::Circle { radii: r, .. } = dragged(&z, grab, at, a + (at - a) * 2.0, true, &s, img).shape else { panic!() };
                    let one = if k == 0 { want.0 } else { want.1 };
                    assert!(close(r, (one, one)), "{grab:?}: {r:?}");
                }
                if grab == Grab::Turn {
                    // Shift: by 15 degrees.
                    let Shape::Circle { angle, .. } = dragged(&z, grab, at, at + egui::vec2(31.0, 17.0), true, &s, img).shape else { panic!() };
                    assert!((angle / 15.0 - (angle / 15.0).round()).abs() < 1e-6, "{angle}");
                    // A quarter turn: its handle goes with the pointer.
                    let to = a + (at - a).rot90();
                    let turned = dragged(&z, grab, at, to, false, &s, img);
                    assert!(handles(&turned, &s, img).iter().any(|h| h.0 == Grab::Radius(1) && (h.1 - a).normalized().dot((to - a).normalized()).abs() > 0.999));
                }
            }
            let g = Zone::new(drawn(Kind::Gradient, a, a + egui::vec2(0.0, 90.0), false, &s, img));
            let end = a + egui::vec2(0.0, 90.0);
            let moved = dragged(&g, Grab::End(1), end, end + egui::vec2(8.0, 50.0), true, &s, img);
            assert!(handles(&moved, &s, img)[1].1.distance(a + egui::vec2(0.0, 140.0)) < 0.05);
            // Its ends never meet.
            assert_eq!(dragged(&g, Grab::End(1), end, a, false, &s, img), g);
        }
    }
}
