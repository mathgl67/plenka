// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Looking at an image (zoom and pan), and rectangles in mm over it:
//! moved, their edges dragged, drawn on empty space. The holder's frames
//! on the Scan screen, a frame's picture in the Negative view.

use eframe::egui;

use plenka_roll::settings::AreaMm;

/// How an image is looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Zoom {
    /// Screen points per pixel of the image; `None`: the whole image fits.
    pub scale: Option<f32>,
    /// The image's point at the middle of the view (when `scale` is set).
    pub center: egui::Pos2,
    /// The drag under way moves the image.
    panning: bool,
}

/// Room for an image of `size` pixels, looked at through `zoom`: dragged
/// to move, scrolled to zoom around the pointer, double-clicked for 100 %
/// or the whole image, + and − to zoom, F to fit, 1 for 100 %; `scale_to`:
/// a new scale (`None` fits). A drag of the main button that `grabs` (from
/// where it started, given the image's place and scale) is left to the
/// caller, unless Space is held; the other buttons' drags move the image.
/// Gives the room, the image's place on the screen, its scale (points per
/// pixel) and the room's response.
pub fn canvas(
    ui: &mut egui::Ui,
    zoom: &mut Zoom,
    size: egui::Vec2,
    scale_to: Option<Option<f32>>,
    grabs: &dyn Fn(egui::Pos2, egui::Rect, f32) -> bool,
) -> (egui::Rect, egui::Rect, f32, egui::Response) {
    let (area, resp) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
    let painter = ui.painter_at(area);
    let ppp = ui.ctx().pixels_per_point();
    let fit = (area.width() / size.x).min(area.height() / size.y);
    let mut scale = zoom.scale.unwrap_or(fit);
    let mut center = if zoom.scale.is_some() { zoom.center } else { (size / 2.0).to_pos2() };
    // The image's point under `p` stays there when the scale becomes `new`.
    let zoom_at = |p: egui::Pos2, new: f32, center: &mut egui::Pos2, scale: &mut f32| {
        let at = *center + (p - area.center()) / *scale;
        *center = at - (p - area.center()) / new;
        *scale = new;
    };
    let (min, max) = (fit.min(1.0 / ppp), (16.0 / ppp).max(fit));
    let keys = !ui.ctx().egui_wants_keyboard_input();
    let key = |k: egui::Key| keys && ui.input(|i| i.key_pressed(k) && !i.modifiers.command);
    let scale_to = scale_to.or_else(|| {
        if key(egui::Key::F) {
            Some(None)
        } else if key(egui::Key::Num1) {
            Some(Some(1.0 / ppp))
        } else if key(egui::Key::Plus) || key(egui::Key::Equals) {
            Some(Some((scale * ZOOM_STEP).clamp(min, max)))
        } else if key(egui::Key::Minus) {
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
        if resp.double_clicked() {
            if scale > fit * 1.01 {
                (scale, center) = (fit, (size / 2.0).to_pos2());
            } else {
                // 100 %, or twice as near an image smaller than that.
                let near = if 1.0 / ppp > fit * 1.01 { 1.0 / ppp } else { fit * 2.0 };
                zoom_at(p, near, &mut center, &mut scale);
            }
        }
    }
    // The image stays in the room: centred where it is smaller.
    for (c, s, room) in [(&mut center.x, size.x, area.width()), (&mut center.y, size.y, area.height())] {
        let half = room / 2.0 / scale;
        *c = if s * scale <= room { s / 2.0 } else { c.clamp(half, s - half) };
    }
    zoom.scale = (scale > fit * 1.001 || scale < fit * 0.999).then_some(scale);
    zoom.center = center;
    let img = egui::Rect::from_min_size(area.center() - center.to_vec2() * scale, size * scale);
    painter.rect_filled(area, 0.0, egui::Color32::from_gray(16));
    (area, img, scale, resp)
}

/// How much + and − zoom.
const ZOOM_STEP: f32 = 1.25;

/// The scale in a corner of the view, over the image.
pub fn zoom_label(painter: &egui::Painter, area: egui::Rect, scale: f32) {
    let text = format!("{:.0} %", scale * painter.pixels_per_point() * 100.0);
    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(12.0), egui::Color32::from_gray(220));
    let at = area.right_bottom() - galley.size() - egui::vec2(8.0, 6.0);
    painter.rect_filled(egui::Rect::from_min_size(at - egui::vec2(4.0, 2.0), galley.size() + egui::vec2(8.0, 4.0)), 3.0, egui::Color32::from_black_alpha(150));
    painter.galley(at, galley, egui::Color32::from_gray(220));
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
}

impl Editor {
    pub fn new(can_add: bool, min_mm: f64) -> Editor {
        Editor { drag: None, can_add, min_mm }
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Edit `rects` over `at` through `resp` (the room's, from [`canvas`]).
    /// `selected` follows the clicks and drags. Gives the rectangle whose
    /// drag just ended.
    pub fn edit(&mut self, ui: &egui::Ui, resp: &egui::Response, at: &Placed, rects: &mut Vec<AreaMm>, selected: &mut Option<usize>) -> Option<usize> {
        let (wmm, hmm) = at.size_mm;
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
                Drag::Edges(i, edges) => rects[i] = resized(rects[i], edges, (dx, dy), at.size_mm, min_mm),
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

/// The rectangle drawn from corner `start` to the pointer at `to` (mm),
/// within an image of `size` mm, whichever way it is dragged.
fn drawn(start: (f64, f64), to: (f64, f64), (wmm, hmm): (f64, f64)) -> AreaMm {
    let (x, y) = (to.0.clamp(0.0, wmm), to.1.clamp(0.0, hmm));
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
    fn drawn_either_way_within_the_image() {
        assert_eq!(drawn((20.0, 30.0), (10.0, 5.0), IMAGE), (10.0, 5.0, 10.0, 25.0));
        assert_eq!(drawn((20.0, 30.0), (150.0, 80.0), IMAGE), (20.0, 30.0, 80.0, 20.0));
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
}
