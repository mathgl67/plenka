// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Cropping, the same in the Negative view and on the positive (C): the
//! picture's outline dragged, held to the frame's `--ratio`, with a guide
//! over it ([`Overlay`]: thirds, golden ratio, spiral…); the picture turned
//! by a few degrees (`--angle`), dragged outside the outline or levelled
//! along a line drawn (**Level**, or Ctrl+drag), the image turned on the
//! screen at once; and the crop panel (the ratio, the roll's or the frame's
//! own, Turn, the angle, Level, the guide, Reset crop). The picture is kept
//! and written in mm of the straightened scan turned by the angle
//! (`--picture`), shown turned and mirrored as the view draws the frame
//! ([`Orient`]).

use crate::look::{self, over};
use super::App;
use crate::i18n::tr;
use crate::keymap::{hint, keys_of, Act};
use crate::rects::{canvas, zoom_label, Editor, Placed};
use crate::work::Orient;
use eframe::egui;
use plenka_filmscan::perspective::Warp;
use plenka_roll::settings::{self, AreaMm, Ratio};

/// The smallest picture set by hand, mm.
const MIN_PICTURE_MM: f64 = 5.0;

/// Common ratios, long side to short, offered besides the film formats.
pub(super) const RATIOS: &[&str] = &["3:2", "4:3", "5:4", "1:1", "16:9", "2:1"];

/// The outline's color.
pub(super) const AMBER: egui::Color32 = egui::Color32::from_rgb(255, 200, 40);

/// The largest angle, degrees, either way (beyond: `--rotate`).
pub(super) const MAX_ANGLE: f64 = 45.0;

/// The guide drawn over the picture's outline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Overlay {
    #[default]
    Thirds,
    Golden,
    Spiral,
    Diagonals,
    Grid,
    None,
}

impl Overlay {
    pub(super) const ALL: [Overlay; 6] = [Overlay::Thirds, Overlay::Golden, Overlay::Spiral, Overlay::Diagonals, Overlay::Grid, Overlay::None];

    pub(super) fn name(self) -> &'static str {
        match self {
            Overlay::Thirds => tr!("Rule of thirds"),
            Overlay::Golden => tr!("Golden ratio"),
            Overlay::Spiral => tr!("Golden spiral"),
            Overlay::Diagonals => tr!("Diagonals"),
            Overlay::Grid => tr!("Grid"),
            Overlay::None => tr!("No guide"),
        }
    }

    /// The next one (O).
    pub(super) fn next(self) -> Overlay {
        let i = Overlay::ALL.iter().position(|&o| o == self).unwrap_or(0);
        Overlay::ALL[(i + 1) % Overlay::ALL.len()]
    }
}

/// A drag of the crop tool that is not the outline's.
#[derive(Clone, Copy, Debug)]
enum Gesture {
    /// The picture turned by a drag outside its outline: the pointer's
    /// direction from the outline's center when it started (radians), the
    /// angle on the screen then (degrees).
    Turn { from: f32, start: f64 },
    /// A line drawn along what should be level, from there.
    Level { from: egui::Pos2 },
}

/// The turn, degrees (positive clockwise on the screen), that makes the
/// line from `a` to `b` level, or upright when it is nearer upright.
pub(super) fn level_angle(a: egui::Pos2, b: egui::Pos2) -> f64 {
    let d = b - a;
    if d.length() < 1e-3 {
        return 0.0;
    }
    // Its direction, -90 (exclusive) to 90 degrees, y down.
    let mut phi = (d.y as f64).atan2(d.x as f64).to_degrees();
    if phi <= -90.0 {
        phi += 180.0;
    } else if phi > 90.0 {
        phi -= 180.0;
    }
    if phi.abs() <= 45.0 { -phi } else if phi > 0.0 { 90.0 - phi } else { -90.0 - phi }
}

/// `r` (mm, in an image of `size` mm) shrunk about its center, its
/// proportions kept, until it lies within `region` straightened by `warp`
/// about the image's center (as the conversion cuts it,
/// [`plenka_roll::convert::cut_rect`]).
pub(super) fn fit_turned(r: AreaMm, region: AreaMm, size: (f64, f64), warp: impl Into<Warp>) -> AreaMm {
    let warp = warp.into();
    if warp.is_none() {
        return r;
    }
    let edges = |a: AreaMm| [a.0, a.1, a.0 + a.2, a.1 + a.3];
    let k = warp.fit_scale(edges(r), edges(region), (size.0 / 2.0, size.1 / 2.0), size.0.max(size.1) / 2.0).max(0.01);
    let (w, h) = (r.2 * k, r.3 * k);
    (r.0 + (r.2 - w) / 2.0, r.1 + (r.3 - h) / 2.0, w, h)
}

/// The points of the golden spiral stretched over `r`, from its widest
/// arc inwards, turned to `corner` (0 to 3: mirrored left-right, then
/// upside down, as the guide is turned by Shift+O).
pub(super) fn spiral_points(r: egui::Rect, corner: u8) -> Vec<egui::Pos2> {
    const PHI: f32 = std::f32::consts::GOLDEN_RATIO;
    // In a golden rectangle PHI x 1: a square cut from it (from its left,
    // top, right, bottom in turn) leaves a golden rectangle; a quarter
    // circle in each square.
    let mut pts = Vec::new();
    let (mut x, mut y, mut w, mut h) = (0.0f32, 0.0f32, PHI, 1.0f32);
    for k in 0..10 {
        let (cx, cy, rad, a0) = match k % 4 {
            0 => {
                let s = h;
                let c = (x + s, y + s, s, 180.0f32);
                (x, w) = (x + s, w - s);
                c
            }
            1 => {
                let s = w;
                let c = (x, y + s, s, 270.0);
                (y, h) = (y + s, h - s);
                c
            }
            2 => {
                let s = h;
                let c = (x + w - s, y, s, 0.0);
                w -= s;
                c
            }
            _ => {
                let s = w;
                let c = (x + s, y + h - s, s, 90.0);
                h -= s;
                c
            }
        };
        for j in 0..=12 {
            let a = (a0 + 90.0 * j as f32 / 12.0).to_radians();
            pts.push((cx + rad * a.cos(), cy + rad * a.sin()));
        }
    }
    pts.into_iter()
        .map(|(u, v)| {
            let u = u / PHI;
            let (u, v) = match corner % 4 {
                0 => (u, v),
                1 => (1.0 - u, v),
                2 => (1.0 - u, 1.0 - v),
                _ => (u, 1.0 - v),
            };
            egui::pos2(r.min.x + u * r.width(), r.min.y + v * r.height())
        })
        .collect()
}

/// The picture's outline being dragged, and the crop panel's state.
pub(super) struct CropTool {
    editor: Editor,
    /// The picture being dragged: frame, mm in the straightened scan.
    editing: Option<(usize, AreaMm)>,
    /// The ratio being typed (the Custom field open).
    pub(super) custom: Option<String>,
    /// The Custom field just opened: it takes the keyboard.
    focus_custom: bool,
    /// Where the view drew the picture.
    pub(super) on_screen: Option<egui::Rect>,
    /// A turn or a level line being dragged.
    gesture: Option<Gesture>,
    /// The angle on the screen being dragged: frame, degrees.
    turning: Option<(usize, f64)>,
    /// The level line being drawn, on the screen.
    line: Option<(egui::Pos2, egui::Pos2)>,
    /// The Level tool taken: the next drag draws a line.
    pub(super) level: bool,
    /// The guide over the outline (kept between runs).
    pub(super) overlay: Overlay,
    /// How the spiral is turned, 0 to 3 (Shift+O; kept between runs).
    pub(super) spiral: u8,
}

impl Default for CropTool {
    fn default() -> CropTool {
        CropTool { editor: Editor::new(false, MIN_PICTURE_MM), editing: None, custom: None, focus_custom: false, on_screen: None, gesture: None, turning: None, line: None, level: false, overlay: Overlay::default(), spiral: 0 }
    }
}

/// The size of a scan of `scan` mm as shown turned by `o`.
pub(super) fn shown_size(o: Orient, (w, h): (f64, f64)) -> (f64, f64) {
    if o.quarters % 2 == 1 { (h, w) } else { (w, h) }
}

/// `m` applied to `r` (mm, in an image of `from` mm), into an image of
/// `to` mm: about the images' centers.
fn mapped(r: AreaMm, m: [[i32; 2]; 2], from: (f64, f64), to: (f64, f64)) -> AreaMm {
    let at = |x: f64, y: f64| {
        let (u, v) = (x - from.0 / 2.0, y - from.1 / 2.0);
        (m[0][0] as f64 * u + m[0][1] as f64 * v + to.0 / 2.0, m[1][0] as f64 * u + m[1][1] as f64 * v + to.1 / 2.0)
    };
    let (a, b) = (at(r.0, r.1), at(r.0 + r.2, r.1 + r.3));
    (a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

/// `r`, in mm of the straightened scan (`scan` mm), as shown turned by `o`.
pub(super) fn to_shown(r: AreaMm, o: Orient, scan: (f64, f64)) -> AreaMm {
    mapped(r, o.matrix(), scan, shown_size(o, scan))
}

/// `r`, as shown turned by `o`, in mm of the straightened scan.
pub(super) fn to_scan(r: AreaMm, o: Orient, scan: (f64, f64)) -> AreaMm {
    let m = o.matrix();
    // Orthogonal: the inverse is the transpose.
    mapped(r, [[m[0][0], m[1][0]], [m[0][1], m[1][1]]], shown_size(o, scan), scan)
}

/// `r` turned the other way (portrait for landscape), its proportions
/// kept: the largest that fits in an image of `size` mm, about the same
/// center as far as it can.
pub(super) fn turned(r: AreaMm, (wmm, hmm): (f64, f64)) -> AreaMm {
    let (w, h) = (r.3, r.2);
    let s = (wmm / w).min(hmm / h).min(1.0);
    // w * (wmm / w) can come out an ulp past wmm: held within the scan,
    // and placed with min/max (`f64::clamp` panics when its max is below 0).
    let (w, h) = ((w * s).min(wmm), (h * s).min(hmm));
    let (cx, cy) = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    ((cx - w / 2.0).min(wmm - w).max(0.0), (cy - h / 2.0).min(hmm - h).max(0.0), w, h)
}

/// The proportion of a `w` x `h` picture as shown, "1.50:1", and the
/// common ratio or film format it is within 1 % of: "1.50:1 ~3:2".
pub(super) fn proportion(w: f64, h: f64) -> String {
    let k = w.max(h) / w.min(h).max(1e-9);
    let named = RATIOS.iter().copied().chain(plenka_filmscan::frames::FRAME_SIZES.iter().map(|f| f.0)).find(|n| settings::parse_ratio(n).ok().and_then(|r| r.value()).is_some_and(|v| (v / k - 1.0).abs() < 0.01));
    match named {
        Some(n) => format!("{k:.2}:1 ~{n}"),
        None => format!("{k:.2}:1"),
    }
}

impl CropTool {
    /// The picture of frame `i`: as dragged, else `given`.
    fn picture(&self, i: usize, given: AreaMm) -> AreaMm {
        self.editing.filter(|e| e.0 == i).map_or(given, |e| e.1)
    }

    pub(super) fn dragging(&self) -> bool {
        self.editor.dragging() || self.gesture.is_some()
    }

    /// The angle on the screen being dragged for frame `i`, degrees.
    fn turning(&self, i: usize) -> Option<f64> {
        self.turning.filter(|t| t.0 == i).map(|t| t.1)
    }

    /// The outline `r` (as shown) held to `ratio` (long over short),
    /// turned as it is.
    fn hold_to(&mut self, ratio: Option<f64>, r: AreaMm) {
        self.editor.set_ratio(ratio.map(|k| if r.2 >= r.3 { k } else { 1.0 / k }));
    }

    /// The outline `rects[0]` of frame `i`, shown turned by `o` from a
    /// scan of `scan` mm, edited through `resp`. The picture, in mm of the
    /// scan, once a drag ends.
    fn edit(&mut self, ui: &egui::Ui, resp: &egui::Response, at: &Placed, i: usize, (o, scan): (Orient, (f64, f64)), rects: &mut Vec<AreaMm>) -> Option<AreaMm> {
        let done = self.editor.edit(ui, resp, at, rects, &mut None);
        if done.is_some() {
            self.editing = None;
            return Some(to_scan(rects[0], o, scan));
        }
        if self.editor.dragging() {
            self.editing = Some((i, to_scan(rects[0], o, scan)));
        }
        None
    }

    /// The outline `r` over the image, the rest darkened, the guide in it
    /// (a fine grid while the picture is turned); its size, proportion and
    /// angle under it.
    fn paint(&mut self, painter: &egui::Painter, at: &Placed, r: &AreaMm, by_hand: bool, angle: f64) {
        let p = at.on_screen(r);
        // The room around the outline darkened (beyond the image too: a
        // turned image passes its corners).
        let room = painter.clip_rect();
        let shade = egui::Color32::from_black_alpha(140);
        painter.rect_filled(egui::Rect::from_min_max(room.min, egui::pos2(room.max.x, p.min.y)), 0.0, shade);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(room.min.x, p.max.y), room.max), 0.0, shade);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(room.min.x, p.min.y), egui::pos2(p.min.x, p.max.y)), 0.0, shade);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(p.max.x, p.min.y), egui::pos2(room.max.x, p.max.y)), 0.0, shade);
        let strong = self.editor.dragging() || self.turning.is_some();
        let guide = egui::Stroke::new(1.0, if strong { over::GUIDE_STRONG } else { over::GUIDE });
        // Under each line a darker one, wider: seen on a sky too.
        let shadow = |s: egui::Stroke| egui::Stroke::new(s.width + over::HALO, over::SHADOW);
        if self.turning.is_some() {
            // Fine lines to set an edge or a horizon against.
            let fine = egui::Stroke::new(1.0, over::GUIDE);
            for stroke in [shadow(fine), fine] {
                for k in 1..9 {
                    let (x, y) = (p.min.x + p.width() * k as f32 / 9.0, p.min.y + p.height() * k as f32 / 9.0);
                    painter.line_segment([egui::pos2(x, p.min.y), egui::pos2(x, p.max.y)], stroke);
                    painter.line_segment([egui::pos2(p.min.x, y), egui::pos2(p.max.x, y)], stroke);
                }
            }
        } else {
            for stroke in [shadow(guide), guide] {
                paint_overlay(painter, p, self.overlay, self.spiral, stroke);
            }
        }
        painter.rect_stroke(p.expand(0.75), 0.0, shadow(egui::Stroke::new(1.5, AMBER)), egui::StrokeKind::Middle);
        painter.rect_stroke(p, 0.0, egui::Stroke::new(1.5, AMBER), egui::StrokeKind::Outside);
        if let Some((a, b)) = self.line {
            painter.line_segment([a, b], shadow(egui::Stroke::new(2.0, AMBER)));
            painter.line_segment([a, b], egui::Stroke::new(2.0, AMBER));
            painter.circle_filled(a, 3.0, AMBER);
            painter.circle_filled(b, 3.0, AMBER);
        }
        let size = format!("{:.1} x {:.1}", r.2, r.3);
        let text = if by_hand || self.editor.dragging() {
            tr!("picture {} mm: set by hand", size)
        } else {
            tr!("picture {} mm: drag its edges to set it by hand", size)
        };
        let mut text = format!("{text}, {}", proportion(r.2, r.3));
        if angle != 0.0 || self.turning.is_some() {
            text = format!("{text}, {}", tr!("turned {}°", format!("{angle:+.2}")));
        }
        // Under the outline where there is room, else inside it (the picture
        // fit to the view reaches its bottom), on a tag's ground.
        let room = painter.clip_rect().bottom() - p.bottom() > 24.0;
        let (at, align) = if room { (p.left_bottom() + egui::vec2(0.0, 6.0), egui::Align2::LEFT_TOP) } else { (p.left_bottom() + egui::vec2(6.0, -6.0), egui::Align2::LEFT_BOTTOM) };
        super::views::tag(painter, at, align, &text);
        self.on_screen = Some(p);
    }
}

/// The guide `overlay` over the outline `p`; the spiral turned to `corner`.
pub(super) fn paint_overlay(painter: &egui::Painter, p: egui::Rect, overlay: Overlay, corner: u8, stroke: egui::Stroke) {
    let vline = |k: f32| {
        let x = p.min.x + p.width() * k;
        painter.line_segment([egui::pos2(x, p.min.y), egui::pos2(x, p.max.y)], stroke);
    };
    let hline = |k: f32| {
        let y = p.min.y + p.height() * k;
        painter.line_segment([egui::pos2(p.min.x, y), egui::pos2(p.max.x, y)], stroke);
    };
    match overlay {
        Overlay::Thirds => {
            for k in [1.0 / 3.0, 2.0 / 3.0] {
                vline(k);
                hline(k);
            }
        }
        Overlay::Golden => {
            for k in [0.381_966, 0.618_034] {
                vline(k);
                hline(k);
            }
        }
        Overlay::Grid => {
            for k in 1..6 {
                vline(k as f32 / 6.0);
            }
            for k in 1..4 {
                hline(k as f32 / 4.0);
            }
        }
        Overlay::Diagonals => {
            // Corner to corner, and from each corner at 45 degrees.
            painter.line_segment([p.left_top(), p.right_bottom()], stroke);
            painter.line_segment([p.right_top(), p.left_bottom()], stroke);
            let s = p.width().min(p.height());
            for (c, dx, dy) in [(p.left_top(), 1.0, 1.0), (p.right_top(), -1.0, 1.0), (p.right_bottom(), -1.0, -1.0), (p.left_bottom(), 1.0, -1.0)] {
                painter.line_segment([c, c + egui::vec2(dx * s, dy * s)], stroke);
            }
        }
        Overlay::Spiral => {
            painter.add(egui::Shape::line(spiral_points(p, corner), stroke));
        }
        Overlay::None => {}
    }
}

/// The corners of `r` turned by `turn` (radians, clockwise on the screen)
/// about `center`: left top, right top, right bottom, left bottom.
pub(super) fn turned_corners(r: egui::Rect, center: egui::Pos2, turn: f32) -> [egui::Pos2; 4] {
    let (s, c) = turn.sin_cos();
    [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].map(|p| {
        let d = p - center;
        center + egui::vec2(c * d.x - s * d.y, s * d.x + c * d.y)
    })
}

/// `texture` drawn over `r` turned by `turn` (radians, clockwise) about
/// its center.
pub(super) fn paint_turned(painter: &egui::Painter, texture: egui::TextureId, r: egui::Rect, turn: f32) {
    let mut mesh = egui::Mesh::with_texture(texture);
    for (p, uv) in turned_corners(r, r.center(), turn).into_iter().zip([egui::pos2(0.0, 0.0), egui::pos2(1.0, 0.0), egui::pos2(1.0, 1.0), egui::pos2(0.0, 1.0)]) {
        mesh.vertices.push(egui::epaint::Vertex { pos: p, uv, color: egui::Color32::WHITE });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

/// What the crop tool needs of a frame: its picture (mm of the
/// straightened scan turned by its angle; None before it is measured), the
/// same at no angle, the scan's size in mm, the ratio it is held to,
/// whether the picture was set by hand, its angle (the positive's, and the
/// roll's) and mirror.
pub(super) struct CropState {
    picture: Option<AreaMm>,
    straight: Option<AreaMm>,
    pub(super) scan: (f64, f64),
    ratio: Option<f64>,
    by_hand: bool,
    pub(super) angle: f64,
    roll_angle: f64,
    mirror: bool,
    /// What straightens it besides its angle.
    warp: Warp,
}

impl CropState {
    /// The angle the image is turned by on the screen, for the angle
    /// `angle` of the positive: the scan (`scan_view`) is not mirrored.
    fn on_screen(&self, angle: f64, scan_view: bool) -> f64 {
        if scan_view && self.mirror { -angle } else { angle }
    }

    /// The picture as the conversion cuts it once turned by `angle` (the
    /// positive's): the picture at no angle shrunk to fit.
    fn picture_at(&self, angle: f64) -> Option<AreaMm> {
        let straight = self.straight?;
        let whole = (0.0, 0.0, self.scan.0, self.scan.1);
        let degrees = if self.mirror { -angle } else { angle };
        Some(fit_turned(straight, if self.by_hand { whole } else { straight }, self.scan, Warp { degrees, ..self.warp }))
    }
}

impl App {
    /// Frame `i`'s picture, as the views draw it.
    pub(super) fn crop_state(&self, i: usize) -> Option<CropState> {
        let f = self.frames.get(i)?;
        let proxy = f.proxy.as_ref()?;
        let whole = proxy.whole();
        let mm = |px: usize| px as f64 / whole.resolution as f64 * 25.4;
        let scan = (mm(whole.scan.0), mm(whole.scan.1));
        let res = self.resolved.as_ref().ok()?;
        let fa = res.frames.get(&f.number).unwrap_or(&res.roll);
        let area = |r: Option<plenka_filmscan::frames::Rect>| r.map_or((0.0, 0.0, scan.0, scan.1), |r| (mm(r.x), mm(r.y), mm(r.width), mm(r.height)));
        let (picture, straight) = match (&self.work.analysis, &f.measured) {
            (Some(an), Some(m)) => {
                let flat = settings::ConvertArgs { angle: 0.0, perspective: Default::default(), stretch: 0.0, ..fa.clone() };
                (Some(area(proxy.picture(fa, an, m))), Some(area(proxy.picture(&flat, an, m))))
            }
            _ => (None, None),
        };
        Some(CropState { picture, straight, scan, ratio: fa.ratio.value(), by_hand: fa.picture.is_some(), angle: fa.angle, roll_angle: res.roll.angle, mirror: fa.mirror, warp: plenka_roll::convert::warp_of(fa) })
    }

    /// Frame `i`'s angle set to `angle` (the positive's, degrees): its own,
    /// as its picture is, unless it is the roll's.
    pub(super) fn set_angle(&mut self, i: usize, angle: f64) {
        let Some(st) = self.crop_state(i) else { return };
        let angle = (angle.clamp(-MAX_ANGLE, MAX_ANGLE) * 100.0).round() / 100.0;
        let n = self.frames[i].number;
        let value = ((angle - st.roll_angle).abs() >= 0.005).then_some(toml::Value::Float(angle));
        self.set(Some(n), "angle", value);
        self.changed(Some(i));
        self.setting_changed("angle", Some(i));
    }

    /// Frame `i` drawn by `paint` (given the image's place on the screen,
    /// its scale and the angle it is turned by on the screen, radians) on
    /// a canvas of `size` pixels, shown turned by `o`, with its picture's
    /// outline to drag, the picture turned by a drag outside it or levelled
    /// along a line drawn; `scan_view`: the scan, not mirrored. The room and
    /// the scale.
    pub(super) fn crop_canvas(&mut self, ui: &mut egui::Ui, i: usize, (o, scan_view): (Orient, bool), size: egui::Vec2, scale_to: Option<Option<f32>>, paint: &dyn Fn(&egui::Painter, egui::Rect, f32, f32)) -> (egui::Rect, f32) {
        let Some(st) = self.crop_state(i) else {
            ui.centered_and_justified(|ui| ui.spinner());
            return (egui::Rect::NOTHING, 1.0);
        };
        let shown_mm = shown_size(o, st.scan);
        // The angle on the screen: as dragged, else the frame's.
        let screen = self.view.crop.turning(i).unwrap_or_else(|| st.on_screen(st.angle, scan_view));
        let angle = st.on_screen(screen, scan_view);
        let picture = if self.view.crop.turning(i).is_some() { st.picture_at(angle) } else { st.picture };
        let mut rects: Vec<AreaMm> = picture.map(|p| vec![to_shown(self.view.crop.picture(i, p), o, st.scan)]).unwrap_or_default();
        let (area, img, scale, resp) = {
            // The main button's drags are the tool's: the outline, a turn
            // outside it, a level line (Space+drag still moves the image).
            let grabs = |_, _, _| !rects.is_empty();
            canvas(ui, &mut self.view.look.zoom, size, scale_to, (ui.visuals().panel_fill, Some(self.backdrop.color())), &grabs)
        };
        let at = Placed { img, size_mm: shown_mm };
        if let Some(&first) = rects.first() {
            self.view.crop.hold_to(st.ratio, first);
        }
        let ctx = ui.ctx().clone();
        let space = ctx.input(|inp| inp.key_down(egui::Key::Space));
        // A turn or a level line starts where the outline is not grabbed.
        if !rects.is_empty() && !space && resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = ctx.input(|inp| inp.pointer.press_origin())
        {
            let level = self.view.crop.level || ctx.input(|inp| inp.modifiers.command);
            let center = at.on_screen(&rects[0]).center();
            self.view.crop.gesture = if level {
                Some(Gesture::Level { from: p })
            } else if at.hit(p, &rects).is_none() {
                Some(Gesture::Turn { from: (p - center).angle(), start: screen })
            } else {
                None
            };
        }
        match self.view.crop.gesture {
            Some(Gesture::Turn { from, start }) => {
                let center = at.on_screen(&rects[0]).center();
                if let Some(p) = resp.interact_pointer_pos() {
                    let mut swept = ((p - center).angle() - from).to_degrees() as f64;
                    swept -= 360.0 * (swept / 360.0).round();
                    let mut now = start + swept;
                    if ctx.input(|inp| inp.modifiers.shift) {
                        now = (now * 2.0).round() / 2.0;
                    }
                    self.view.crop.turning = Some((i, now.clamp(-MAX_ANGLE, MAX_ANGLE)));
                }
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                if resp.drag_stopped() || !resp.dragged() {
                    self.view.crop.gesture = None;
                    if let Some((_, now)) = self.view.crop.turning.take() {
                        self.set_angle(i, st.on_screen(now, scan_view));
                    }
                }
            }
            Some(Gesture::Level { from }) => {
                if let Some(p) = resp.interact_pointer_pos() {
                    self.view.crop.line = Some((from, p));
                }
                ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
                if resp.drag_stopped() || !resp.dragged() {
                    self.view.crop.gesture = None;
                    self.view.crop.level = false;
                    if let Some((a, b)) = self.view.crop.line.take()
                        && (b - a).length() > 8.0
                    {
                        self.set_angle(i, st.on_screen(screen + level_angle(a, b), scan_view));
                    }
                }
            }
            None => {
                if !rects.is_empty()
                    && let Some(r) = self.view.crop.edit(ui, &resp, &at, i, (o, st.scan), &mut rects)
                {
                    let n = self.frames[i].number;
                    self.set(Some(n), "picture", Some(toml::Value::String(format!("{:.2},{:.2},{:.2},{:.2}", r.0, r.1, r.2, r.3))));
                    // Shown at once; the frame measured again once released.
                    self.changed(Some(i));
                    self.setting_changed("picture", Some(i));
                }
                // Outside the outline, a drag turns the picture.
                if !self.view.crop.dragging()
                    && let Some(p) = resp.hover_pos()
                {
                    if self.view.crop.level || ctx.input(|inp| inp.modifiers.command) {
                        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
                    } else if !rects.is_empty() && at.hit(p, &rects).is_none() && !space {
                        ctx.set_cursor_icon(egui::CursorIcon::Alias);
                    }
                }
            }
        }
        let painter = ui.painter_at(area);
        paint(&painter, img, scale, (screen as f32).to_radians());
        self.view.crop.on_screen = None;
        if let Some(r) = rects.first() {
            self.view.crop.paint(&painter, &at, r, st.by_hand, angle);
        }
        zoom_label(&painter, area, scale);
        (area, scale)
    }

    /// The crop panel of frame `i`: its ratio (a film format, a common one,
    /// typed, or free), the roll's or this frame's own; Turn; Reset crop.
    pub(super) fn crop_panel(&mut self, ui: &mut egui::Ui, i: usize) {
        let Some(st) = self.crop_state(i) else { return };
        let n = self.frames[i].number;
        let own = self.settings.frames.get(&n).is_some_and(|t| t.contains_key("ratio"));
        let Ok(res) = &self.resolved else { return };
        let fa = res.frames.get(&n).unwrap_or(&res.roll);
        let current = match &fa.ratio {
            Ratio::Free => "free".to_string(),
            Ratio::Fixed { text, .. } => text.clone(),
        };
        // The roll's format first, when it is one.
        let format = self.settings.roll.get(plenka_roll::settings_file::FRAME_SIZE).and_then(|v| v.as_str()).filter(|s| settings::parse_ratio(s).is_ok_and(|r| r != Ratio::Free)).map(str::to_string);
        let mut chosen: Option<String> = None;
        let mut scope = own;
        // A row: its name, then what sets it.
        let names = 92.0;
        let named = |ui: &mut egui::Ui, name: &str| {
            let h = ui.spacing().interact_size.y;
            ui.allocate_ui_with_layout(egui::vec2(names, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(names);
                ui.label(name)
            })
            .inner
        };
        crate::widgets::heading(ui, tr!("Crop"));
        let how = if self.view.look.scan { tr!("Drag the outline or its edges; outside it, the picture turns.") } else { tr!("Drag the outline or its edges; outside it, the picture turns. Enter ends it.") };
        ui.add(egui::Label::new(egui::RichText::new(how).weak()).wrap());
        ui.add_space(look::TIGHT);
        ui.horizontal(|ui| {
            let label = named(ui, tr!("Ratio"));
            let shown = |v: &str| if v == "free" { tr!("free").to_string() } else { v.to_string() };
            egui::ComboBox::from_id_salt("ratio")
                .selected_text(shown(&current))
                .height(600.0)
                .show_ui(ui, |ui| {
                    let mut item = |ui: &mut egui::Ui, value: &str, text: String| {
                        if ui.selectable_label(value == current, text).clicked() {
                            chosen = Some(value.to_string());
                        }
                    };
                    item(ui, "free", tr!("free").to_string());
                    if let Some(f) = &format {
                        item(ui, f, format!("{f} ({})", tr!("the roll's format")));
                    }
                    ui.separator();
                    for (name, along, across, _) in plenka_filmscan::frames::FRAME_SIZES {
                        item(ui, name, format!("{name}  {:.2}", along.max(*across) / along.min(*across)));
                    }
                    ui.separator();
                    for r in RATIOS {
                        item(ui, r, r.to_string());
                    }
                    ui.separator();
                    if ui.selectable_label(false, tr!("Custom…")).clicked() {
                        self.view.crop.custom = Some(String::new());
                        self.view.crop.focus_custom = true;
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text(tr!("The picture's proportions, long side to short, turned as the picture is: it is cut to them about its center"));
            if let Some(text) = &mut self.view.crop.custom {
                let field = ui.add(egui::TextEdit::singleline(text).hint_text("W:H").desired_width(70.0)).labelled_by(label.id);
                if std::mem::take(&mut self.view.crop.focus_custom) {
                    field.request_focus();
                }
                let ok = settings::parse_ratio(text).is_ok();
                if !ok && !text.is_empty() {
                    ui.colored_label(ui.visuals().error_fg_color, tr!("W:H, such as 7:5"));
                }
                if field.lost_focus() {
                    if ok && !text.trim().is_empty() {
                        chosen = Some(text.trim().to_string());
                    }
                    self.view.crop.custom = None;
                }
            }
        });
        // Whose ratio it is, under it: the outline and the angle are always
        // the frame's.
        {
            let whose = [
                crate::widgets::Segment::new(false, tr!("the roll's ratio")).hover(tr!("The ratio is the roll's, for every frame without its own; the outline and the angle are this frame's")),
                crate::widgets::Segment::new(true, tr!("this frame's ratio")).own().hover(tr!("This frame's own ratio (free: any proportions drawn by hand)")),
            ];
            crate::widgets::segmented(ui, &mut scope, &whose, true);
        }
        ui.add_space(look::TIGHT);
        ui.horizontal(|ui| {
            let label = named(ui, tr!("Angle"));
            let mut angle = self.view.crop.turning(i).map_or(st.angle, |a| st.on_screen(a, self.view.look.scan)) as f32;
            ui.spacing_mut().slider_width = (ui.available_width() - 90.0).max(60.0);
            let r = ui
                .add(super::slider(&mut angle, -MAX_ANGLE as f32..=MAX_ANGLE as f32).step_by(0.05).fixed_decimals(2).suffix("°"))
                .labelled_by(label.id)
                .on_hover_text(tr!("Turns the picture, clockwise positive; the outline shrinks so that no corner is empty. Or drag outside the outline; Shift: by half degrees"));
            if r.changed() {
                self.set_angle(i, angle as f64);
            }
            if r.drag_stopped() || r.clicked() {
                r.surrender_focus();
            }
        });
        ui.horizontal(|ui| {
            let label = named(ui, tr!("Guide"));
            let mut overlay = self.view.crop.overlay;
            egui::ComboBox::from_id_salt("overlay")
                .selected_text(overlay.name())
                .show_ui(ui, |ui| {
                    for o in Overlay::ALL {
                        ui.selectable_value(&mut overlay, o, o.name());
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text(hint(tr!("The guide over the picture's outline"), Act::Guide));
            self.view.crop.overlay = overlay;
            if overlay == Overlay::Spiral && ui.button(tr!("Turn the spiral")).on_hover_text(keys_of(Act::Spiral)).clicked() {
                self.view.crop.spiral = (self.view.crop.spiral + 1) % 4;
            }
        });
        ui.add_space(look::TIGHT);
        ui.horizontal_wrapped(|ui| {
            let level = ui
                .add(egui::Button::selectable(self.view.crop.level, tr!("Level")).frame_when_inactive(true))
                .on_hover_text(tr!("Draw a line along what should be level (a horizon) or upright: the picture is turned to make it so (or Ctrl+drag)"));
            if level.clicked() {
                self.view.crop.level = !self.view.crop.level;
            }
            if let Some(p) = st.picture
                && ui.button(tr!("Turn")).on_hover_text(tr!("The picture turned the other way: portrait for landscape")).clicked()
            {
                let r = turned(self.view.crop.picture(i, p), st.scan);
                self.set(Some(n), "picture", Some(toml::Value::String(format!("{:.2},{:.2},{:.2},{:.2}", r.0, r.1, r.2, r.3))));
                self.changed(Some(i));
                self.setting_changed("picture", Some(i));
            }
            let own_angle = self.settings.frames.get(&n).is_some_and(|t| t.contains_key("angle"));
            if (st.by_hand || own_angle) && ui.button(tr!("Reset crop")).on_hover_text(tr!("The picture found again, not turned (the roll's angle)")).clicked() {
                self.set(Some(n), "picture", None);
                self.set(Some(n), "angle", None);
                self.changed(Some(i));
                self.setting_changed("picture", Some(i));
            }
        });
        ui.add_space(look::GAP);
        if scope != own {
            self.set(Some(n), "ratio", scope.then(|| toml::Value::String(current.clone())));
            self.changed(Some(i));
            self.setting_changed("ratio", Some(i));
        }
        if let Some(v) = chosen {
            let frame = scope.then_some(n);
            self.set(frame, "ratio", Some(toml::Value::String(v)));
            self.changed(if scope { Some(i) } else { None });
            self.setting_changed("ratio", scope.then_some(i));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: AreaMm, b: AreaMm) -> bool {
        [a.0 - b.0, a.1 - b.1, a.2 - b.2, a.3 - b.3].iter().all(|d| d.abs() < 1e-9)
    }

    #[test]
    fn the_picture_turned_and_back() {
        let scan = (40.0, 30.0);
        let r = (5.0, 2.0, 20.0, 10.0);
        for mirror in [false, true] {
            for quarters in 0..4 {
                let o = Orient { mirror, quarters };
                let s = to_shown(r, o, scan);
                let size = shown_size(o, scan);
                assert!(s.0 >= 0.0 && s.1 >= 0.0 && s.0 + s.2 <= size.0 + 1e-9 && s.1 + s.3 <= size.1 + 1e-9, "{o:?}: {s:?}");
                assert!(close(to_scan(s, o, scan), r), "{o:?}");
            }
        }
        // As shown: unchanged; mirrored: from the right; a quarter turn
        // clockwise: the scan's top on the right.
        assert!(close(to_shown(r, Orient::default(), scan), r));
        assert!(close(to_shown(r, Orient { mirror: true, quarters: 0 }, scan), (15.0, 2.0, 20.0, 10.0)));
        assert!(close(to_shown(r, Orient { mirror: false, quarters: 1 }, scan), (18.0, 5.0, 10.0, 20.0)));
    }

    #[test]
    fn turned_within_the_scan() {
        // 24 x 16 about (20, 15): 16 x 24, as tall as it fits.
        assert!(close(turned((8.0, 7.0, 24.0, 16.0), (40.0, 30.0)), (12.0, 3.0, 16.0, 24.0)));
        // Too tall: made smaller, its proportions kept.
        let t = turned((0.0, 5.0, 36.0, 24.0), (40.0, 30.0));
        assert!(close(t, (t.0, 0.0, 20.0, 30.0)) && (t.0 - 8.0).abs() < 1e-9, "{t:?}");
        // Pictures too large once turned, where h * (hmm / h) rounds past
        // hmm: within the scan, no panic.
        for k in 1..2000 {
            let hmm = 24.0 + k as f64 * 0.0137;
            for wide in [30.0, 33.3, 35.9, 37.1] {
                let t = turned((0.5, 0.5, wide, hmm - 1.0), (38.0, hmm));
                assert!(t.0 >= 0.0 && t.1 >= 0.0 && t.0 + t.2 <= 38.0 && t.1 + t.3 <= hmm, "{t:?}");
            }
        }
    }

    #[test]
    fn a_line_is_levelled_or_made_upright() {
        let at = |deg: f32| egui::pos2(100.0 * deg.to_radians().cos(), 100.0 * deg.to_radians().sin());
        let o = egui::pos2(0.0, 0.0);
        // Down to the right by 3 degrees: turned back by 3.
        assert!((level_angle(o, at(3.0)) + 3.0).abs() < 1e-4);
        // Drawn leftwards, the same line.
        assert!((level_angle(at(3.0), o) + 3.0).abs() < 1e-4);
        // Nearly upright, leaning right at the bottom: made upright.
        assert!((level_angle(o, at(86.0)) - 4.0).abs() < 1e-4);
        assert!((level_angle(o, at(-86.0)) + 4.0).abs() < 1e-4);
        assert_eq!(level_angle(o, o), 0.0);
    }

    #[test]
    fn a_turned_outline_fits_in_the_scan() {
        let scan = (36.0, 24.0);
        let whole = (0.0, 0.0, 36.0, 24.0);
        assert!(close(fit_turned(whole, whole, scan, 0.0), whole));
        let f = fit_turned(whole, whole, scan, 5.0);
        // Smaller, same center, same proportions.
        assert!(f.2 < 36.0 && ((f.0 + f.2 / 2.0) - 18.0).abs() < 1e-9 && ((f.1 + f.3 / 2.0) - 12.0).abs() < 1e-9 && (f.2 / f.3 - 1.5).abs() < 1e-9, "{f:?}");
        // Its corners, turned back, within the scan.
        let (s, c) = 5f64.to_radians().sin_cos();
        for (x, y) in [(f.0, f.1), (f.0 + f.2, f.1), (f.0, f.1 + f.3), (f.0 + f.2, f.1 + f.3)] {
            let (dx, dy) = (x - 18.0, y - 12.0);
            let (bx, by) = (18.0 + c * dx + s * dy, 12.0 - s * dx + c * dy);
            assert!((-1e-9..=36.0 + 1e-9).contains(&bx) && (-1e-9..=24.0 + 1e-9).contains(&by), "{bx},{by}");
        }
    }

    #[test]
    fn the_spiral_winds_inwards_in_its_box() {
        let r = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(300.0, 200.0));
        for corner in 0..4 {
            let p = spiral_points(r, corner);
            assert!(p.iter().all(|q| r.expand(0.01).contains(*q)), "{corner}");
            // It starts at a corner of the box and ends near the golden point.
            assert!([r.left_bottom(), r.right_bottom(), r.left_top(), r.right_top()].iter().any(|c| c.distance(p[0]) < 0.5), "{corner}: {:?}", p[0]);
        }
        let end = *spiral_points(r, 0).last().unwrap();
        let golden = egui::pos2(r.min.x + r.width() * 0.7236, r.min.y + r.height() * 0.7236);
        assert!(end.distance(golden) < 0.05 * r.width(), "{end:?}");
    }

    #[test]
    fn the_guides_go_round() {
        let mut o = Overlay::Thirds;
        for _ in 0..Overlay::ALL.len() {
            o = o.next();
        }
        assert_eq!(o, Overlay::Thirds);
    }

    #[test]
    fn proportions_named() {
        assert_eq!(proportion(36.0, 24.0), "1.50:1 ~3:2");
        assert_eq!(proportion(56.0, 56.0), "1.00:1 ~1:1");
        assert_eq!(proportion(56.0, 69.0), "1.23:1 ~6x7");
        assert_eq!(proportion(70.0, 50.0), "1.40:1");
    }
}
