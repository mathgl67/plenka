// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Looking at an image (zoom and pan), and rectangles in mm over it:
//! moved, their edges dragged, drawn on empty space. The holder's frames
//! on the Scan screen, a frame's picture in the Negative view.

use crate::look::over;
use crate::keymap::{self, Act};
use crate::work::Orient;
use eframe::egui;

use plenka_roll::settings::AreaMm;

/// How an image is looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Zoom {
    /// Screen points per pixel of the image; `None`: the whole image fits.
    pub scale: Option<f32>,
    /// The image's point at the middle of the view (when `scale` is set).
    pub center: egui::Pos2,
    /// A double click is the caller's: it does not zoom.
    pub keep_clicks: bool,
    /// The drag under way moves the image.
    panning: bool,
}

impl Zoom {
    /// The image, of `size` pixels as it is shown, turned a quarter clockwise:
    /// its same point stays at the middle.
    pub fn turn(&mut self, size: egui::Vec2) {
        self.center = egui::pos2(size.y - self.center.y, self.center.x);
    }
}

/// Room for an image of `size` pixels, looked at through `zoom`: dragged
/// to move, scrolled to zoom around the pointer, double-clicked for 100 %
/// or the whole image, + and − to zoom, F to fit, 1 for 100 %; `scale_to`:
/// a new scale (`None` fits). A drag of the main button that `grabs` (from
/// where it started, given the image's place and scale) is left to the
/// caller, unless Space is held; the other buttons' drags move the image.
/// The room is filled with `fill`; with a `mat`, the image is fitted with
/// some air around it (`mat_margin`), drawn in that color: a passe-partout
/// on which to judge it, the rest of the room left to the theme. Gives the
/// room, the image's place on the screen, its scale (points per pixel) and
/// the room's response.
pub fn canvas(
    ui: &mut egui::Ui,
    zoom: &mut Zoom,
    size: egui::Vec2,
    scale_to: Option<Option<f32>>,
    (fill, mat): (egui::Color32, Option<egui::Color32>),
    grabs: &dyn Fn(egui::Pos2, egui::Rect, f32) -> bool,
) -> (egui::Rect, egui::Rect, f32, egui::Response) {
    let (area, resp) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
    let painter = ui.painter_at(area);
    let ppp = ui.ctx().pixels_per_point();
    let margin = if mat.is_some() { mat_margin(area.size()) } else { 0.0 };
    let inner = (area.size() - egui::Vec2::splat(2.0 * margin)).max(egui::Vec2::splat(1.0));
    let fit = (inner.x / size.x).min(inner.y / size.y);
    let mut scale = zoom.scale.unwrap_or(fit);
    let mut center = if zoom.scale.is_some() { zoom.center } else { (size / 2.0).to_pos2() };
    // The image's point under `p` stays there when the scale becomes `new`.
    let zoom_at = |p: egui::Pos2, new: f32, center: &mut egui::Pos2, scale: &mut f32| {
        let at = *center + (p - area.center()) / *scale;
        *center = at - (p - area.center()) / new;
        *scale = new;
    };
    let (min, max) = (fit.min(1.0 / ppp), (16.0 / ppp).max(fit));
    let keys = !ui.ctx().text_edit_focused();
    let key = |act| keys && keymap::pressed(ui.ctx(), act, keymap::place::ANY);
    let mut toggle = false;
    let scale_to = scale_to.or_else(|| {
        toggle = key(Act::ZoomToggle);
        if key(Act::ZoomWhole) {
            Some(None)
        } else if key(Act::ZoomIn) {
            Some(Some((scale * ZOOM_STEP).clamp(min, max)))
        } else if key(Act::ZoomOut) {
            Some(Some((scale / ZOOM_STEP).clamp(min, max)))
        } else {
            None
        }
    });
    if let Some(s) = scale_to {
        scale = s.unwrap_or(fit);
        if s.is_none() {
            center = (size / 2.0).to_pos2();
        }
    }
    // Space held: the main button moves the image too.
    let space = keys && ui.input(|i| i.key_down(egui::Key::Space));
    if space && resp.hovered() {
        ui.ctx().set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
    }
    if resp.drag_started() {
        let img = egui::Rect::from_min_size(area.center() - center.to_vec2() * scale, size * scale);
        let from = ui.input(|i| i.pointer.press_origin()).unwrap_or(area.center());
        zoom.panning = space || !resp.drag_started_by(egui::PointerButton::Primary) || !grabs(from, img, scale);
    }
    if zoom.panning && resp.dragged() {
        center -= resp.drag_delta() / scale;
    }
    if resp.drag_stopped() {
        zoom.panning = false;
    }
    if let Some(p) = resp.hover_pos() {
        let (factor, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta().y));
        let factor = factor * (scroll * 0.002).exp();
        if factor != 1.0 {
            let new = (scale * factor).clamp(min, max);
            zoom_at(p, new, &mut center, &mut scale);
        }
        toggle |= resp.double_clicked() && !zoom.keep_clicks;
    }
    if toggle {
        if scale > fit * 1.01 {
            (scale, center) = (fit, (size / 2.0).to_pos2());
        } else {
            // 100 %, or twice as near an image smaller than that; where the
            // pointer is.
            let near = if 1.0 / ppp > fit * 1.01 { 1.0 / ppp } else { fit * 2.0 };
            zoom_at(resp.hover_pos().unwrap_or(area.center()), near, &mut center, &mut scale);
        }
    }
    // The image stays in the room: centred where it is smaller (zoomed
    // in, it may cover the mat's margins up to the room's edges).
    for (c, s, room) in [(&mut center.x, size.x, area.width()), (&mut center.y, size.y, area.height())] {
        let half = room / 2.0 / scale;
        *c = if s * scale <= room { s / 2.0 } else { c.clamp(half, s - half) };
    }
    zoom.scale = (scale > fit * 1.001 || scale < fit * 0.999).then_some(scale);
    zoom.center = center;
    let img = egui::Rect::from_min_size(area.center() - center.to_vec2() * scale, size * scale);
    painter.rect_filled(area, 0.0, fill);
    if let Some(mat) = mat {
        painter.rect_filled(img.expand(margin).intersect(area), 0.0, mat);
    }
    (area, img, scale, resp)
}

/// The air around an image on its mat, in a room of `room` points.
pub fn mat_margin(room: egui::Vec2) -> f32 {
    (0.04 * room.min_elem()).clamp(12.0, 40.0)
}

/// The Scan screen's room around its preview.
pub const SCAN_FILL: egui::Color32 = egui::Color32::from_gray(16);

/// How much + and − zoom.
const ZOOM_STEP: f32 = 1.25;

/// The scale in a corner of the view, over the image.
pub fn zoom_label(painter: &egui::Painter, area: egui::Rect, scale: f32) {
    corner_label(painter, area, egui::Align2::RIGHT_BOTTOM, format!("{:.0} %", scale * painter.pixels_per_point() * 100.0));
}

/// A small label in the corner `corner` of the view, over the image.
pub fn corner_label(painter: &egui::Painter, area: egui::Rect, corner: egui::Align2, text: String) {
    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(crate::look::SMALL), over::TEXT);
    let at = corner.align_size_within_rect(galley.size(), area.shrink2(egui::vec2(8.0, 6.0))).min;
    painter.rect_filled(egui::Rect::from_min_size(at - egui::vec2(4.0, 2.0), galley.size() + egui::vec2(8.0, 4.0)), crate::look::CORNER, over::PATCH);
    painter.galley(at, galley, over::TEXT);
}

/// An image of `size_mm` drawn at `img` on the screen.
#[derive(Clone, Copy)]
pub struct Placed {
    pub img: egui::Rect,
    pub size_mm: (f64, f64),
}

/// Pointer distance to an edge that grabs it, points.
const TOLERANCE: f32 = 6.0;

impl Placed {
    /// Screen points per mm.
    fn scale(&self) -> f32 {
        self.img.width() / self.size_mm.0 as f32
    }

    pub fn on_screen(&self, a: &AreaMm) -> egui::Rect {
        let s = self.scale();
        egui::Rect::from_min_size(self.img.min + egui::vec2(a.0 as f32, a.1 as f32) * s, egui::vec2(a.2 as f32, a.3 as f32) * s)
    }

    pub fn mm_at(&self, p: egui::Pos2) -> (f64, f64) {
        let s = self.scale();
        (((p.x - self.img.min.x) / s) as f64, ((p.y - self.img.min.y) / s) as f64)
    }

    /// What is under `p`: a rectangle's edges, or the rectangle (the last
    /// drawn first).
    pub fn hit(&self, p: egui::Pos2, rects: &[AreaMm]) -> Option<Drag> {
        for (i, a) in rects.iter().enumerate().rev() {
            let r = self.on_screen(a);
            if !r.expand(TOLERANCE).contains(p) {
                continue;
            }
            let e = [(p.x - r.left()).abs() < TOLERANCE, (p.x - r.right()).abs() < TOLERANCE, (p.y - r.top()).abs() < TOLERANCE, (p.y - r.bottom()).abs() < TOLERANCE];
            return Some(if e.iter().any(|&b| b) { Drag::Edges(i, e) } else { Drag::Move(i) });
        }
        None
    }
}

/// A rectangle being dragged: moved, some of its edges (left, right, top,
/// bottom) moved, or drawn from a corner.
#[derive(Clone, Copy, Debug)]
pub enum Drag {
    Move(usize),
    Edges(usize, [bool; 4]),
    New(usize, (f64, f64)),
}

/// Rectangles edited with the pointer: no smaller than `min_mm`, within
/// the image; `can_add`: a drag on empty space draws a new one.
pub struct Editor {
    drag: Option<Drag>,
    can_add: bool,
    min_mm: f64,
    ratio: Option<f64>,
}

impl Editor {
    pub fn new(can_add: bool, min_mm: f64) -> Editor {
        Editor { drag: None, can_add, min_mm, ratio: None }
    }

    /// Edges dragged keep the rectangles' width over height at `ratio`.
    pub fn set_ratio(&mut self, ratio: Option<f64>) {
        self.ratio = ratio;
    }

    /// The drag under way given up: the rectangles changed under it.
    pub fn drop_drag(&mut self) {
        self.drag = None;
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Edit `rects` over `at` through `resp` (the room's, from [`canvas`]).
    /// `selected` follows the clicks and drags. Gives the rectangle whose
    /// drag just ended.
    pub fn edit(&mut self, ui: &egui::Ui, resp: &egui::Response, at: &Placed, rects: &mut Vec<AreaMm>, selected: &mut Option<usize>) -> Option<usize> {
        let (wmm, hmm) = at.size_mm;
        if matches!(self.drag, Some(Drag::Move(i) | Drag::Edges(i, _) | Drag::New(i, _)) if i >= rects.len()) {
            self.drag = None;
        }
        // A small image allows smaller rectangles.
        let min_mm = self.min_mm.min(wmm.min(hmm) / 4.0);
        if self.drag.is_none() && let Some(p) = resp.hover_pos() {
            match at.hit(p, rects) {
                Some(Drag::Edges(_, e)) if (e[0] || e[1]) && (e[2] || e[3]) => ui.ctx().set_cursor_icon(egui::CursorIcon::Move),
                Some(Drag::Edges(_, e)) if e[0] || e[1] => ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal),
                Some(Drag::Edges(..)) => ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical),
                Some(Drag::Move(_)) => ui.ctx().set_cursor_icon(egui::CursorIcon::Grab),
                _ => {}
            }
        }
        if resp.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
        {
            self.drag = match at.hit(p, rects) {
                Some(d) => Some(d),
                None if self.can_add => {
                    let start = at.mm_at(p);
                    rects.push((start.0, start.1, 0.0, 0.0));
                    Some(Drag::New(rects.len() - 1, start))
                }
                None => None,
            };
            if let Some(Drag::Move(i) | Drag::Edges(i, _) | Drag::New(i, _)) = self.drag {
                *selected = Some(i);
            }
        }
        if let Some(d) = self.drag
            && resp.dragged()
        {
            let delta = resp.drag_delta() / at.scale();
            let (dx, dy) = (delta.x as f64, delta.y as f64);
            match d {
                Drag::Move(i) => rects[i] = moved(rects[i], (dx, dy), at.size_mm),
                Drag::Edges(i, edges) => {
                    rects[i] = match self.ratio {
                        Some(k) => resized_keeping(rects[i], edges, (dx, dy), at.size_mm, min_mm, k),
                        None => resized(rects[i], edges, (dx, dy), at.size_mm, min_mm),
                    }
                }
                Drag::New(i, start) => {
                    if let Some(p) = resp.interact_pointer_pos() {
                        rects[i] = drawn(start, at.mm_at(p), at.size_mm);
                    }
                }
            }
        }
        let mut done = None;
        if resp.drag_stopped()
            && let Some(d) = self.drag.take()
        {
            match d {
                // A rectangle drawn too small is a slip of the hand.
                Drag::New(i, _) if too_small(rects[i], min_mm) => {
                    rects.remove(i);
                    *selected = None;
                }
                Drag::Move(i) | Drag::Edges(i, _) | Drag::New(i, _) => done = Some(i),
            }
        }
        if resp.clicked() {
            *selected = resp.interact_pointer_pos().and_then(|p| match at.hit(p, rects) {
                Some(Drag::Move(i) | Drag::Edges(i, _)) => Some(i),
                _ => None,
            });
        }
        done
    }
}

/// `v` within `lo..=hi`; where the bounds cross, the lower one wins
/// (never panics, unlike `f64::clamp`).
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    v.min(hi).max(lo)
}

/// `a` moved by `(dx, dy)` mm, within an image of `size` mm.
pub fn moved(a: AreaMm, (dx, dy): (f64, f64), (wmm, hmm): (f64, f64)) -> AreaMm {
    (clamp(a.0 + dx, 0.0, wmm - a.2), clamp(a.1 + dy, 0.0, hmm - a.3), a.2, a.3)
}

/// The size of a scan of `scan` mm as shown turned by `o`.
pub fn shown_size(o: Orient, (w, h): (f64, f64)) -> (f64, f64) {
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

/// `r`, in mm of the scan (`scan` mm), as shown turned by `o`.
pub fn to_shown(r: AreaMm, o: Orient, scan: (f64, f64)) -> AreaMm {
    mapped(r, o.matrix(), scan, shown_size(o, scan))
}

/// `r`, as shown turned by `o`, in mm of the scan.
pub fn to_scan(r: AreaMm, o: Orient, scan: (f64, f64)) -> AreaMm {
    let m = o.matrix();
    // Orthogonal: the inverse is the transpose.
    mapped(r, [[m[0][0], m[1][0]], [m[0][1], m[1][1]]], shown_size(o, scan), scan)
}

/// The image of `texture` over `img`, turned by `o`.
pub fn turned_image(texture: egui::TextureId, img: egui::Rect, o: Orient, tint: egui::Color32) -> egui::Mesh {
    let (m, size) = (o.matrix(), if o.quarters % 2 == 1 { img.size().yx() } else { img.size() });
    let mut mesh = egui::Mesh::with_texture(texture);
    for uv in [egui::pos2(0.0, 0.0), egui::pos2(1.0, 0.0), egui::pos2(1.0, 1.0), egui::pos2(0.0, 1.0)] {
        let p = (uv - egui::pos2(0.5, 0.5)) * size;
        let pos = img.center() + egui::vec2(m[0][0] as f32 * p.x + m[0][1] as f32 * p.y, m[1][0] as f32 * p.x + m[1][1] as f32 * p.y);
        mesh.vertices.push(egui::epaint::Vertex { pos, uv, color: tint });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    mesh
}

/// `a` with its `edges` (left, right, top, bottom) moved by `(dx, dy)` mm,
/// within an image of `size` mm, no smaller than `min_mm`; the opposite
/// edges stay.
fn resized(mut a: AreaMm, [l, r, t, b]: [bool; 4], (dx, dy): (f64, f64), (wmm, hmm): (f64, f64), min_mm: f64) -> AreaMm {
    if l {
        let x = clamp(a.0 + dx, 0.0, a.0 + a.2 - min_mm);
        a.2 += a.0 - x;
        a.0 = x;
    }
    if r {
        a.2 = clamp(a.2 + dx, min_mm, wmm - a.0);
    }
    if t {
        let y = clamp(a.1 + dy, 0.0, a.1 + a.3 - min_mm);
        a.3 += a.1 - y;
        a.1 = y;
    }
    if b {
        a.3 = clamp(a.3 + dy, min_mm, hmm - a.1);
    }
    a
}

/// `a` with its `edges` moved by `(dx, dy)` mm, keeping its width over
/// height at `k`: an edge alone takes the other side along, about its
/// middle; a corner follows the larger of the two moves, the opposite
/// corner staying. Within an image of `size` mm (both sides made smaller
/// together rather than cut), no smaller than `min_mm` where it fits.
fn resized_keeping(a: AreaMm, [l, r, t, b]: [bool; 4], (dx, dy): (f64, f64), (wmm, hmm): (f64, f64), min_mm: f64, k: f64) -> AreaMm {
    let (horizontal, vertical) = (l || r, t || b);
    let dw = if l { -dx } else if r { dx } else { 0.0 };
    let dh = if t { -dy } else if b { dy } else { 0.0 };
    // The new width, from the edge (or the larger move of a corner).
    let mut w = if horizontal && (!vertical || dw.abs() >= (dh * k).abs()) { a.2 + dw } else { (a.3 + dh) * k };
    w = w.max(min_mm.max(min_mm * k));
    // Room: from the edges that stay, or about the middle.
    let (cx, cy) = (a.0 + a.2 / 2.0, a.1 + a.3 / 2.0);
    let room_w = if l { a.0 + a.2 } else if r { wmm - a.0 } else { 2.0 * cx.min(wmm - cx) };
    let room_h = if t { a.1 + a.3 } else if b { hmm - a.1 } else { 2.0 * cy.min(hmm - cy) };
    w = w.min(room_w).min(room_h * k);
    let h = w / k;
    let x = if l { a.0 + a.2 - w } else if r { a.0 } else { cx - w / 2.0 };
    let y = if t { a.1 + a.3 - h } else if b { a.1 } else { cy - h / 2.0 };
    (x, y, w, h)
}

/// The rectangle drawn from corner `start` to the pointer at `to` (mm),
/// within an image of `size` mm, whichever way it is dragged.
fn drawn(start: (f64, f64), to: (f64, f64), (wmm, hmm): (f64, f64)) -> AreaMm {
    // Both: a drag may start on the margin around the image.
    let within = |p: (f64, f64)| (p.0.clamp(0.0, wmm), p.1.clamp(0.0, hmm));
    let (start, (x, y)) = (within(start), within(to));
    (start.0.min(x), start.1.min(y), (x - start.0).abs(), (y - start.1).abs())
}

/// A rectangle drawn this small is a slip of the hand.
fn too_small(a: AreaMm, min_mm: f64) -> bool {
    a.2 < min_mm || a.3 < min_mm
}

#[cfg(test)]
mod tests {
    use super::*;

    const IMAGE: (f64, f64) = (100.0, 50.0);

    #[test]
    fn a_moved_rectangle_stays_in_the_image() {
        let a = (10.0, 10.0, 30.0, 20.0);
        assert_eq!(moved(a, (5.0, -2.0), IMAGE), (15.0, 8.0, 30.0, 20.0));
        assert_eq!(moved(a, (-50.0, 100.0), IMAGE), (0.0, 30.0, 30.0, 20.0));
        // Larger than the image: pinned to its corner, not a panic.
        assert_eq!(moved((0.0, 0.0, 120.0, 20.0), (5.0, 0.0), IMAGE).0, 0.0);
    }

    /// A picture's pixels, a frame on it and the point looked at turn together.
    #[test]
    fn the_image_turns_with_its_rectangles() {
        let a = (10.0, 5.0, 30.0, 20.0);
        for quarters in 0..4 {
            let o = Orient { mirror: false, quarters };
            let (w, h) = shown_size(o, IMAGE);
            let img = egui::Rect::from_min_size(egui::pos2(7.0, 3.0), egui::vec2(w as f32, h as f32) * 2.0);
            let seen = Placed { img, size_mm: (w, h) }.on_screen(&to_shown(a, o, IMAGE));
            let mesh = turned_image(egui::TextureId::default(), img, o, egui::Color32::WHITE);
            // Where the mesh puts the image's point (x, y), mm.
            let [zero, right, _, down] = [0, 1, 2, 3].map(|k| mesh.vertices[k].pos);
            let at = |x: f32, y: f32| zero + (right - zero) * (x / IMAGE.0 as f32) + (down - zero) * (y / IMAGE.1 as f32);
            let drawn = egui::Rect::from_two_pos(at(10.0, 5.0), at(40.0, 25.0));
            assert!((drawn.min - seen.min).length() < 1e-3 && (drawn.max - seen.max).length() < 1e-3, "{quarters}: {drawn:?} {seen:?}");
        }
        let mut z = Zoom { scale: Some(1.0), center: egui::pos2(10.0, 5.0), ..Zoom::default() };
        z.turn(egui::vec2(100.0, 50.0));
        assert_eq!(z.center, egui::pos2(45.0, 10.0));
    }

    #[test]
    fn edges_move_alone_and_keep_a_least_size() {
        let a = (10.0, 10.0, 30.0, 20.0);
        // The left edge: the right one stays.
        assert_eq!(resized(a, [true, false, false, false], (4.0, 0.0), IMAGE, 5.0), (14.0, 10.0, 26.0, 20.0));
        // No narrower than the least size, from either side.
        assert_eq!(resized(a, [true, false, false, false], (40.0, 0.0), IMAGE, 5.0), (35.0, 10.0, 5.0, 20.0));
        assert_eq!(resized(a, [false, true, false, false], (-40.0, 0.0), IMAGE, 5.0), (10.0, 10.0, 5.0, 20.0));
        // Corners: two edges; never past the image.
        assert_eq!(resized(a, [false, true, false, true], (100.0, 100.0), IMAGE, 5.0), (10.0, 10.0, 90.0, 40.0));
        assert_eq!(resized(a, [true, false, true, false], (-100.0, -100.0), IMAGE, 5.0), (0.0, 0.0, 40.0, 30.0));
    }

    #[test]
    fn edges_keep_the_ratio() {
        let close = |a: AreaMm, b: AreaMm| [a.0 - b.0, a.1 - b.1, a.2 - b.2, a.3 - b.3].iter().all(|d| d.abs() < 1e-9);
        let a = (20.0, 10.0, 30.0, 20.0);
        // The right edge: the height follows about the middle.
        assert!(close(resized_keeping(a, [false, true, false, false], (6.0, 0.0), IMAGE, 2.0, 1.5), (20.0, 8.0, 36.0, 24.0)));
        // The top edge: the width follows about the middle, the bottom stays.
        assert!(close(resized_keeping(a, [false, false, true, false], (0.0, -4.0), IMAGE, 2.0, 1.5), (17.0, 6.0, 36.0, 24.0)));
        // A corner: the larger move decides, the opposite corner stays;
        // smaller too.
        assert!(close(resized_keeping(a, [false, true, false, true], (3.0, 4.0), IMAGE, 2.0, 1.5), (20.0, 10.0, 36.0, 24.0)));
        assert!(close(resized_keeping(a, [true, false, true, false], (6.0, 1.0), IMAGE, 2.0, 1.5), (26.0, 14.0, 24.0, 16.0)));
        // Never past the image: both sides held back together.
        let big = resized_keeping(a, [false, true, false, true], (100.0, 100.0), IMAGE, 2.0, 1.5);
        assert!(close(big, (20.0, 10.0, 60.0, 40.0)), "{big:?}");
        let wide = resized_keeping(a, [false, true, false, false], (100.0, 0.0), IMAGE, 2.0, 1.5);
        assert!(close(wide, (20.0, 0.0, 60.0, 40.0)), "{wide:?}");
        // Not smaller than the least size.
        let small = resized_keeping(a, [false, true, false, false], (-40.0, 0.0), IMAGE, 2.0, 1.5);
        assert!(close(small, (20.0, 19.0, 3.0, 2.0)), "{small:?}");
    }

    #[test]
    fn drawn_either_way_within_the_image() {
        assert_eq!(drawn((20.0, 30.0), (10.0, 5.0), IMAGE), (10.0, 5.0, 10.0, 25.0));
        assert_eq!(drawn((20.0, 30.0), (150.0, 80.0), IMAGE), (20.0, 30.0, 80.0, 20.0));
        assert_eq!(drawn((100.0, -10.0), (60.0, 30.0), IMAGE), (60.0, 0.0, 40.0, 30.0));
        assert!(too_small(drawn((20.0, 30.0), (22.0, 50.0), IMAGE), 5.0));
        assert!(!too_small(drawn((20.0, 30.0), (30.0, 40.0), IMAGE), 5.0));
    }

    #[test]
    fn what_is_under_the_pointer() {
        // 2 points per mm.
        let at = Placed { img: egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(200.0, 100.0)), size_mm: IMAGE };
        let rects = [(10.0, 10.0, 30.0, 20.0), (20.0, 15.0, 10.0, 10.0)];
        assert_eq!(at.mm_at(egui::pos2(120.0, 140.0)), (10.0, 20.0));
        assert_eq!(at.on_screen(&rects[0]), egui::Rect::from_min_size(egui::pos2(120.0, 120.0), egui::vec2(60.0, 40.0)));
        // Inside the last drawn: it is taken first.
        assert!(matches!(at.hit(egui::pos2(150.0, 140.0), &rects), Some(Drag::Move(1))));
        // On the first one's left edge, then its bottom-right corner.
        assert!(matches!(at.hit(egui::pos2(121.0, 130.0), &rects), Some(Drag::Edges(0, [true, false, false, false]))));
        assert!(matches!(at.hit(egui::pos2(179.0, 159.0), &rects), Some(Drag::Edges(0, [false, true, false, true]))));
        assert!(at.hit(egui::pos2(250.0, 180.0), &rects).is_none());
    }

    /// The room and its rectangles driven by the pointer and the keys, as a
    /// user would.
    mod by_hand {
        use super::*;
        use egui_kittest::Harness;

        struct State {
            zoom: Zoom,
            editor: Editor,
            rects: Vec<AreaMm>,
            selected: Option<usize>,
            done: Option<usize>,
            img: egui::Rect,
        }

        // A 1000 x 500 px image of 100 x 50 mm.
        fn harness(can_add: bool) -> Harness<'static, State> {
            let state = State { zoom: Zoom::default(), editor: Editor::new(can_add, 2.0), rects: Vec::new(), selected: None, done: None, img: egui::Rect::NOTHING };
            let mut h = Harness::builder().with_size(egui::vec2(400.0, 300.0)).with_step_dt(1.0 / 60.0).build_ui_state(
                move |ui, s: &mut State| {
                    let editing = s.editor.dragging();
                    let (_, img, _, resp) = canvas(ui, &mut s.zoom, egui::vec2(1000.0, 500.0), None, (SCAN_FILL, None), &|_, _, _| editing || can_add);
                    s.img = img;
                    let at = Placed { img, size_mm: (100.0, 50.0) };
                    if let Some(i) = s.editor.edit(ui, &resp, &at, &mut s.rects, &mut s.selected) {
                        s.done = Some(i);
                    }
                },
                state,
            );
            h.run_steps(2);
            h
        }

        fn at(h: &Harness<'_, State>, mm: (f32, f32)) -> egui::Pos2 {
            let img = h.state().img;
            img.min + egui::vec2(mm.0, mm.1) * img.width() / 100.0
        }

        fn button(h: &mut Harness<'_, State>, pos: egui::Pos2, button: egui::PointerButton, pressed: bool) {
            h.event(egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE });
        }

        fn drag(h: &mut Harness<'_, State>, from: egui::Pos2, to: egui::Pos2, b: egui::PointerButton) {
            h.event(egui::Event::PointerMoved(from));
            h.run_steps(1);
            button(h, from, b, true);
            h.run_steps(1);
            for k in 1..=4 {
                h.event(egui::Event::PointerMoved(from + (to - from) * k as f32 / 4.0));
                h.run_steps(1);
            }
            button(h, to, b, false);
            h.run_steps(2);
        }

        fn double_click(h: &mut Harness<'_, State>, pos: egui::Pos2) {
            // Apart from the clicks before.
            h.run_steps(30);
            h.event(egui::Event::PointerMoved(pos));
            h.run_steps(1);
            for _ in 0..2 {
                button(h, pos, egui::PointerButton::Primary, true);
                h.step();
                button(h, pos, egui::PointerButton::Primary, false);
                h.step();
            }
            h.run_steps(2);
        }

        #[test]
        fn rectangles_drawn_selected_and_moved() {
            let mut h = harness(true);
            let (from, to) = (at(&h, (10.0, 10.0)), at(&h, (40.0, 30.0)));
            drag(&mut h, from, to, egui::PointerButton::Primary);
            assert_eq!((h.state().rects.len(), h.state().done, h.state().selected), (1, Some(0), Some(0)));
            let r = h.state().rects[0];
            assert!((r.0 - 10.0).abs() < 1.0 && (r.2 - 30.0).abs() < 1.0, "{r:?}");
            // A slip of the hand draws nothing.
            let p = at(&h, (70.0, 40.0));
            drag(&mut h, p, p + egui::vec2(8.0, 0.0), egui::PointerButton::Primary);
            assert_eq!((h.state().rects.len(), h.state().selected), (1, None));
            // Clicked: selected; clicked beside: not.
            for (mm, selected) in [((25.0, 20.0), Some(0)), ((80.0, 45.0), None)] {
                let p = at(&h, mm);
                h.event(egui::Event::PointerMoved(p));
                h.run_steps(1);
                button(&mut h, p, egui::PointerButton::Primary, true);
                button(&mut h, p, egui::PointerButton::Primary, false);
                h.run_steps(2);
                assert_eq!(h.state().selected, selected);
            }
            // Moved by its middle; its right edge, then its corner, dragged.
            let (a, b) = (at(&h, (25.0, 20.0)), at(&h, (35.0, 20.0)));
            drag(&mut h, a, b, egui::PointerButton::Primary);
            assert!((h.state().rects[0].0 - 20.0).abs() < 1.0, "{:?}", h.state().rects[0]);
            let (a, b) = (at(&h, (50.0, 20.0)), at(&h, (60.0, 20.0)));
            drag(&mut h, a, b, egui::PointerButton::Primary);
            assert!((h.state().rects[0].2 - 40.0).abs() < 1.0, "{:?}", h.state().rects[0]);
            for mm in [(20.0, 15.0), (40.0, 10.0), (20.0, 10.0)] {
                h.event(egui::Event::PointerMoved(at(&h, mm)));
                h.run_steps(1);
            }
            let (a, b) = (at(&h, (20.0, 10.0)), at(&h, (15.0, 5.0)));
            drag(&mut h, a, b, egui::PointerButton::Primary);
            assert!((h.state().rects[0].1 - 5.0).abs() < 1.0, "{:?}", h.state().rects[0]);

            // Without adding, a drag on empty space does nothing.
            let mut h = harness(false);
            let (a, b) = (at(&h, (10.0, 10.0)), at(&h, (40.0, 30.0)));
            drag(&mut h, a, b, egui::PointerButton::Primary);
            assert!(h.state().rects.is_empty());
        }

        #[test]
        fn zoomed_panned_and_fitted() {
            let mut h = harness(false);
            let fit = h.state().img.width() / 1000.0;
            // Double-click: 100 %; again: the whole image.
            let middle = at(&h, (50.0, 25.0));
            double_click(&mut h, middle);
            assert_eq!(h.state().zoom.scale, Some(1.0));
            double_click(&mut h, middle);
            assert_eq!(h.state().zoom.scale, None);
            // + zooms, the other button pans, F fits, Z goes from
            // the whole image to 100 % and back, - zooms out.
            h.key_press(egui::Key::Plus);
            h.run_steps(1);
            assert_eq!(h.state().zoom.scale, Some(fit * ZOOM_STEP));
            h.key_press(egui::Key::Z);
            h.run_steps(1);
            assert_eq!(h.state().zoom.scale, None);
            h.key_press(egui::Key::Z);
            h.run_steps(1);
            assert_eq!(h.state().zoom.scale, Some(1.0));
            let center = h.state().zoom.center;
            let p = egui::pos2(200.0, 150.0);
            drag(&mut h, p, p + egui::vec2(50.0, 0.0), egui::PointerButton::Secondary);
            // (less the first move, which starts the drag)
            let panned = h.state().zoom.center;
            assert!(center.x - panned.x > 30.0 && (panned.y - center.y).abs() < 1.0, "{panned:?} {center:?}");
            // Space held: the main button pans too.
            h.event(egui::Event::Key { key: egui::Key::Space, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
            drag(&mut h, p, p + egui::vec2(-20.0, 0.0), egui::PointerButton::Primary);
            h.event(egui::Event::Key { key: egui::Key::Space, physical_key: None, pressed: false, repeat: false, modifiers: egui::Modifiers::NONE });
            assert!(h.state().zoom.center.x - panned.x > 10.0, "{:?} {panned:?}", h.state().zoom.center);
            h.key_press(egui::Key::Minus);
            h.run_steps(1);
            assert_eq!(h.state().zoom.scale, Some(1.0 / ZOOM_STEP));
            h.key_press(egui::Key::F);
            h.run_steps(1);
            assert_eq!(h.state().zoom.scale, None);
            // A small image: twice as near on the double click.
            let mut h = Harness::builder().with_size(egui::vec2(400.0, 300.0)).with_step_dt(1.0 / 60.0).build_ui_state(
                |ui, z: &mut Zoom| {
                    canvas(ui, z, egui::vec2(100.0, 50.0), None, (SCAN_FILL, None), &|_, _, _| false);
                },
                Zoom::default(),
            );
            h.run_steps(1);
            h.event(egui::Event::PointerMoved(egui::pos2(200.0, 150.0)));
            h.run_steps(1);
            for _ in 0..2 {
                for pressed in [true, false] {
                    h.event(egui::Event::PointerButton { pos: egui::pos2(200.0, 150.0), button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
                    h.step();
                }
            }
            h.run_steps(2);
            let s = h.state().scale.unwrap();
            assert!(s > 7.0, "{s}");
        }
    }
}
