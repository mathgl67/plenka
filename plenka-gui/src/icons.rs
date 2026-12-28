// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The interface's icons, painted (egui's fonts have few symbols), and
//! the button that shows one, its name on hover.

use crate::look;
use eframe::egui;
use egui::{pos2, vec2, Color32, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    TurnLeft,
    TurnRight,
    Mirror,
    Trash,
    Duplicate,
    Cross,
    /// Open: what it stands by is shown.
    Eye(bool),
    Reset,
    Undo,
    Redo,
    Pipette,
    Crop,
    Masks,
    Retouch,
    Print,
    Ring,
    Sliders,
    Gear,
    /// Crossed out: left out of the export.
    Reject,
    /// A line to draw along a horizon.
    Level,
    /// An outline upright and lying.
    Outline,
    /// A front leaning, put right.
    Upright,
    Verticals,
    Lines,
    /// The steps of a roll.
    Scanner,
    Sheet,
    Picture,
    Info,
    Export,
}

/// An icon's button, points.
pub const SIZE: f32 = 20.0;

/// A button showing `icon`, called `name`, `hover` said under the pointer
/// (its name, its key).
pub fn button(ui: &mut egui::Ui, icon: Icon, name: &str, hover: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(SIZE), egui::Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    let ground = if resp.hovered() || resp.has_focus() {
        let fill = ui.visuals().widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(rect, look::CORNER, fill);
        fill
    } else {
        ui.visuals().panel_fill
    };
    paint(ui.painter(), icon, rect, ui.style().interact(&resp).fg_stroke.color, ground);
    resp.on_hover_text(hover).on_disabled_hover_text(hover)
}

/// A button with `icon` before its `text`; `on`: whether what it switches is
/// on, none for an action.
pub fn labelled(ui: &mut egui::Ui, icon: Icon, text: &str, on: Option<bool>) -> egui::Response {
    let salt = egui::IdSalt::new("icon");
    let what = (egui::Atom::custom(salt, Vec2::splat(SIZE - 2.0)), text);
    let button = match on {
        Some(on) => egui::Button::selectable(on, what).frame_when_inactive(true),
        None => egui::Button::new(what),
    };
    let out = button.atom_ui(ui);
    if let Some(rect) = out.rect(salt) {
        let v = ui.style().interact_selectable(&out.response, on == Some(true));
        paint(ui.painter(), icon, rect, v.fg_stroke.color, v.weak_bg_fill);
    }
    out.response
}

/// `icon` in the middle of `rect`, in `color`, drawn for [`SIZE`]; a hollow is
/// `ground`'s.
pub fn paint(p: &egui::Painter, icon: Icon, rect: Rect, color: Color32, ground: Color32) {
    let c = rect.center();
    let s = Stroke::new(1.5, color);
    match icon {
        Icon::TurnLeft => turn(p, c, -1.0, s),
        Icon::TurnRight => turn(p, c, 1.0, s),
        Icon::Mirror => {
            // The axis, a side full, its reflection empty.
            for k in 0..3 {
                let y = c.y - 7.0 + k as f32 * 5.5;
                p.vline(c.x, y..=y + 3.0, s);
            }
            let side = |d: f32| vec![c + vec2(d * 2.5, -5.0), c + vec2(d * 2.5, 5.0), c + vec2(d * 8.0, 5.0)];
            p.add(Shape::convex_polygon(side(-1.0), color, Stroke::NONE));
            p.add(Shape::closed_line(side(1.0), Stroke::new(1.0, color)));
        }
        Icon::Trash => {
            p.hline(c.x - 6.0..=c.x + 6.0, c.y - 4.5, s);
            p.hline(c.x - 2.0..=c.x + 2.0, c.y - 7.0, s);
            p.add(Shape::line(vec![c + vec2(-4.5, -4.5), c + vec2(-3.5, 7.0), c + vec2(3.5, 7.0), c + vec2(4.5, -4.5)], s));
            for x in [-1.3, 1.3] {
                p.vline(c.x + x, c.y - 1.5..=c.y + 4.0, Stroke::new(1.0, color));
            }
        }
        Icon::Duplicate => {
            for d in [-2.0, 2.0] {
                p.rect_stroke(Rect::from_center_size(c + Vec2::splat(d), Vec2::splat(9.0)), 1.0, s, StrokeKind::Middle);
            }
        }
        Icon::Cross => {
            p.line_segment([c - vec2(4.5, 4.5), c + vec2(4.5, 4.5)], s);
            p.line_segment([c - vec2(4.5, -4.5), c + vec2(4.5, -4.5)], s);
        }
        Icon::Eye(open) => {
            let lid = |up: f32| (0..=12).map(|i| i as f32 / 12.0).map(|t| c + vec2((t * 2.0 - 1.0) * 7.0, -up * 5.0 * (t * std::f32::consts::PI).sin())).collect::<Vec<_>>();
            p.add(Shape::line(lid(-1.0), s));
            if open {
                p.add(Shape::line(lid(1.0), s));
                p.circle_filled(c, 2.2, color);
            }
        }
        Icon::Reset => reset(p, rect, s),
        Icon::Undo => back(p, c, -1.0, s),
        Icon::Redo => back(p, c, 1.0, s),
        Icon::Pipette => {
            // Slanted: the bulb, the collar, the glass.
            let (along, side) = (vec2(1.0, -1.0) * 0.707, vec2(1.0, 1.0) * 0.707);
            p.line_segment([c + along * 4.5, c + along * 6.5], Stroke::new(5.0, color));
            p.line_segment([c + along * 2.2 - side * 4.0, c + along * 2.2 + side * 4.0], s);
            p.add(Shape::line(vec![c + along * 2.0 - side * 1.9, c - along * 5.5 - side * 1.9, c - along * 8.0, c - along * 5.5 + side * 1.9, c + along * 2.0 + side * 1.9], Stroke::new(1.2, color)));
        }
        Icon::Crop => {
            // Two corners, each past the other.
            for d in [1.0, -1.0] {
                p.add(Shape::line(vec![c + vec2(-4.5, -8.5) * d, c + vec2(-4.5, 4.5) * d, c + vec2(8.5, 4.5) * d], s));
            }
        }
        Icon::Masks => {
            // A circle, soft to a side.
            p.circle_stroke(c, 7.5, s);
            for k in 0..5 {
                let x = 1.0 + k as f32 * 1.4;
                let y = (6.0f32.powi(2) - x * x).sqrt();
                p.vline(c.x + x, c.y - y..=c.y + y, Stroke::new(1.4, color.gamma_multiply(1.0 - k as f32 * 0.18)));
            }
        }
        Icon::Retouch => {
            // A stamp: its handle, its base, what it lays.
            p.circle_filled(c - vec2(0.0, 5.0), 3.0, color);
            p.line_segment([c - vec2(0.0, 4.0), c + vec2(0.0, 2.0)], Stroke::new(2.5, color));
            p.rect_filled(Rect::from_center_size(c + vec2(0.0, 3.0), vec2(13.0, 4.0)), 1.0, color);
            p.hline(c.x - 6.5..=c.x + 6.5, c.y + 8.0, s);
        }
        Icon::Print => {
            // An enlarger: its head, its light, its easel.
            p.rect_filled(Rect::from_center_size(c - vec2(0.0, 6.0), vec2(7.0, 5.0)), 1.0, color);
            for x in [-1.0, 1.0] {
                p.line_segment([c + vec2(x * 1.5, -3.0), c + vec2(x * 5.5, 5.5)], Stroke::new(1.0, color));
            }
            p.hline(c.x - 8.0..=c.x + 8.0, c.y + 7.0, Stroke::new(2.0, color));
        }
        Icon::Ring => {
            p.rect_filled(Rect::from_center_size(c, vec2(5.0, 4.0)), 1.0, color);
            for k in 0..6 {
                p.circle_filled(c + Vec2::angled(k as f32 * std::f32::consts::FRAC_PI_3) * 7.5, 1.8, color);
            }
        }
        Icon::Scanner => {
            // Its bed, its lid open.
            p.rect_stroke(Rect::from_center_size(c + vec2(0.0, 4.0), vec2(17.0, 6.0)), 1.0, s, StrokeKind::Middle);
            p.line_segment([c + vec2(-8.0, 0.5), c + vec2(6.5, -7.0)], s);
            p.hline(c.x - 5.0..=c.x + 1.0, c.y + 4.0, Stroke::new(1.0, color));
        }
        Icon::Sheet => {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                p.rect_filled(Rect::from_center_size(c + vec2(x * 4.5, y * 3.8), vec2(7.0, 5.6)), 1.0, color);
            }
        }
        Icon::Picture => {
            p.rect_stroke(Rect::from_center_size(c, vec2(17.0, 13.0)), 1.0, s, StrokeKind::Middle);
            p.add(Shape::line(vec![c + vec2(-8.0, 4.5), c + vec2(-3.0, -0.5), c + vec2(0.5, 3.0), c + vec2(3.5, 0.5), c + vec2(8.0, 4.5)], s));
            p.circle_filled(c + vec2(3.5, -3.0), 1.5, color);
        }
        Icon::Info => {
            p.circle_stroke(c, 7.5, s);
            p.circle_filled(c - vec2(0.0, 3.5), 1.2, color);
            p.vline(c.x, c.y - 0.8..=c.y + 4.5, Stroke::new(1.8, color));
        }
        Icon::Export => {
            p.vline(c.x, c.y - 7.5..=c.y + 3.0, s);
            p.add(Shape::line(vec![c + vec2(-4.0, -3.5), c + vec2(0.0, -7.5), c + vec2(4.0, -3.5)], s));
            p.add(Shape::line(vec![c + vec2(-7.5, 1.5), c + vec2(-7.5, 7.0), c + vec2(7.5, 7.0), c + vec2(7.5, 1.5)], s));
        }
        Icon::Sliders => {
            for (y, x) in [(-4.0, 2.5), (0.0, -2.5), (4.0, 1.0)] {
                p.hline(c.x - 6.0..=c.x + 6.0, c.y + y, Stroke::new(1.0, color));
                p.circle_filled(c + vec2(x, y), 1.8, color);
            }
        }
        Icon::Gear => {
            for i in 0..8 {
                let d = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([c + d * 4.5, c + d * 8.0], Stroke::new(3.0, color));
            }
            p.circle_filled(c, 5.8, color);
            p.circle_filled(c, 2.4, ground);
        }
        Icon::Reject => {
            p.circle_stroke(c, 6.5, s);
            p.line_segment([c - vec2(4.6, 4.6), c + vec2(4.6, 4.6)], s);
        }
        Icon::Level => {
            // The line drawn, and what is level.
            p.hline(c.x - 7.0..=c.x + 7.0, c.y + 4.5, Stroke::new(1.0, color));
            p.line_segment([c + vec2(-7.0, 1.0), c + vec2(7.0, -5.0)], s);
            for d in [vec2(-7.0, 1.0), vec2(7.0, -5.0)] {
                p.circle_filled(c + d, 2.0, color);
            }
        }
        Icon::Outline => {
            p.rect_stroke(Rect::from_center_size(c + vec2(-3.0, 0.0), vec2(8.0, 13.0)), 1.0, s, StrokeKind::Middle);
            p.rect_stroke(Rect::from_center_size(c + vec2(1.0, 2.5), vec2(13.0, 8.0)), 1.0, Stroke::new(1.0, color), StrokeKind::Middle);
        }
        Icon::Upright => {
            // A front that leans, in the one it becomes.
            p.rect_stroke(Rect::from_center_size(c, vec2(14.0, 13.0)), 0.0, Stroke::new(1.0, color), StrokeKind::Middle);
            p.add(Shape::closed_line(vec![c + vec2(-2.5, -3.5), c + vec2(2.5, -3.5), c + vec2(4.5, 4.0), c + vec2(-4.5, 4.0)], s));
        }
        Icon::Verticals => {
            for x in [-5.0, 0.0, 5.0] {
                p.vline(c.x + x, c.y - 6.5..=c.y + 6.5, s);
            }
        }
        Icon::Lines => {
            for (a, b) in [(vec2(-5.5, 6.0), vec2(-3.0, -6.0)), (vec2(5.5, 6.0), vec2(3.0, -6.0))] {
                p.line_segment([c + a, c + b], s);
                for d in [a, b] {
                    p.circle_filled(c + d, 2.0, color);
                }
            }
        }
    }
}

/// A frame, and over it an arrow turning towards `d` (-1 left, 1 right).
fn turn(p: &egui::Painter, c: Pos2, d: f32, s: Stroke) {
    p.rect_stroke(Rect::from_center_size(c + vec2(-d * 2.0, 4.0), vec2(10.0, 6.0)), 1.0, s, StrokeKind::Middle);
    // A quarter of a circle, from over the frame down to its side.
    let (o, r) = (c + vec2(-d * 1.0, 2.0), 7.5);
    let at = |a: f32| pos2(o.x + d * r * a.sin(), o.y - r * a.cos());
    let line: Vec<Pos2> = (0..=10).map(|k| at((-20.0 + 80.0 * k as f32 / 10.0).to_radians())).collect();
    p.add(Shape::line(line, s));
    let tip = at(88f32.to_radians());
    p.add(Shape::convex_polygon(vec![tip + vec2(0.0, 1.0), tip + vec2(-3.2, -3.6), tip + vec2(3.2, -3.6)], s.color, Stroke::NONE));
}

/// An arrow to a side (`d`: 1 right, -1 left), its tail folded under it.
fn back(p: &egui::Painter, c: Pos2, d: f32, s: Stroke) {
    let at = |x: f32, y: f32| c + vec2(d * x, y);
    // A half circle from the arrow's line to the tail's.
    let bend = (0..=12).map(|k| (k as f32 / 12.0 * std::f32::consts::PI).sin_cos()).map(|(sin, cos)| at(-2.5 - 4.0 * sin, 1.0 - 4.0 * cos));
    p.add(Shape::line(std::iter::once(at(4.0, -3.0)).chain(bend).chain([at(3.0, 5.0)]).collect(), s));
    p.add(Shape::convex_polygon(vec![at(7.5, -3.0), at(3.0, -6.5), at(3.0, 0.5)], s.color, Stroke::NONE));
}

/// A round arrow turning back.
fn reset(p: &egui::Painter, rect: Rect, s: Stroke) {
    let (c, r) = (rect.center(), rect.width().min(rect.height()) * 0.3);
    let at = |a: f32| c + vec2(a.cos(), a.sin()) * r;
    // From the upper right, round the bottom, to the upper left: the gap
    // at the top, the head at the start, pointing back up.
    let (from, to) = (-60f32.to_radians(), 210f32.to_radians());
    let line: Vec<Pos2> = (0..=24).map(|k| at(from + (to - from) * k as f32 / 24.0)).collect();
    p.add(Shape::line(line, s));
    // The line leaves its start along `along`: the head points the other way.
    let tip = at(from);
    let along = vec2(-from.sin(), from.cos());
    let out = vec2(from.cos(), from.sin());
    let head = vec![tip - along * 3.5, tip + out * 3.0, tip - out * 3.0];
    p.add(Shape::convex_polygon(head, s.color, Stroke::NONE));
}
