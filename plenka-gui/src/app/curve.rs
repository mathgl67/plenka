// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The point curve's editor (`curve`): the curve over the frame's
//! histogram, its points placed and dragged.

use eframe::egui;
use plenka_filmscan::curve::{Curve, MAX_POINTS};

/// The classic curves' names as shown ([`plenka_filmscan::curve::PRESETS`]).
pub(super) const NAMES: &[(&str, &str)] = &[
    ("linear", "Linear"),
    ("low-contrast", "Low contrast"),
    ("medium-contrast", "Medium contrast"),
    ("strong-contrast", "Strong contrast"),
    ("matte", "Matte"),
    ("brighter", "Brighter"),
    ("darker", "Darker"),
    ("open-shadows", "Open shadows"),
];

/// The histogram's bins.
pub(super) const BINS: usize = 64;

/// The editor's side, points: a slider and its value's width, so that its
/// reset button fits beside it without widening the panel.
const SIDE: f32 = 160.0;

/// How near a point the pointer takes it, points.
const GRAB: f32 = 8.0;

/// Nearest two points may come, in x.
const GAP: f32 = 0.01;

/// The luminance histogram of a preview (sRGB-encoded), `BINS` bins, the
/// square root of the counts scaled to 1 at the highest: the shape of the
/// tones, the clipped ends not dwarfing the rest.
pub(super) fn histogram(image: &egui::ColorImage) -> Vec<f32> {
    let mut counts = vec![0u32; BINS];
    for p in image.pixels() {
        let y = 0.2126 * p.r() as f32 + 0.7152 * p.g() as f32 + 0.0722 * p.b() as f32;
        counts[((y / 256.0 * BINS as f32) as usize).min(BINS - 1)] += 1;
    }
    let max = counts.iter().copied().max().unwrap_or(0).max(1) as f32;
    counts.iter().map(|&n| (n as f32 / max).sqrt()).collect()
}

/// What a press at `at` (0..1 in x and y) does to `points`: the point it
/// takes (the nearest within `grab`, in the same units), or one added
/// there (`None`: no room for another).
fn press(points: &mut Vec<(f32, f32)>, at: (f32, f32), grab: (f32, f32)) -> Option<usize> {
    let d = |p: &(f32, f32)| ((p.0 - at.0) / grab.0).powi(2) + ((p.1 - at.1) / grab.1).powi(2);
    if let Some((i, _)) = points.iter().enumerate().map(|(i, p)| (i, d(p))).filter(|(_, d)| *d <= 1.0).min_by(|a, b| a.1.total_cmp(&b.1)) {
        return Some(i);
    }
    let i = points.iter().position(|p| p.0 > at.0)?;
    let room = points[i].0 - points[i - 1].0 >= 2.0 * GAP && points.len() < MAX_POINTS;
    if !room {
        return None;
    }
    let x = at.0.clamp(points[i - 1].0 + GAP, points[i].0 - GAP);
    points.insert(i, (x, at.1.clamp(0.0, 1.0)));
    Some(i)
}

/// Point `i` moved to `to`: between its neighbours, the ends up and down
/// only.
fn moved(points: &mut [(f32, f32)], i: usize, to: (f32, f32)) {
    let n = points.len();
    let x = if i == 0 {
        0.0
    } else if i == n - 1 {
        1.0
    } else {
        to.0.clamp(points[i - 1].0 + GAP, points[i + 1].0 - GAP)
    };
    points[i] = (x, to.1.clamp(0.0, 1.0));
}

/// Point `i` removed, unless an end.
fn removed(points: &mut Vec<(f32, f32)>, i: usize) -> bool {
    if i == 0 || i + 1 >= points.len() {
        return false;
    }
    points.remove(i);
    true
}

/// The mean of the frames' histograms (`None`: none yet).
pub(super) fn mean(hists: &[&[f32]]) -> Option<Vec<f32>> {
    let first = hists.first()?;
    let mut sum = vec![0.0; first.len()];
    for h in hists {
        sum.iter_mut().zip(h.iter()).for_each(|(s, v)| *s += v);
    }
    let max = sum.iter().cloned().fold(0.0, f32::max).max(1e-6);
    Some(sum.iter().map(|s| s / max).collect())
}

/// The editor of `curve`, `hist` drawn behind it, the point being dragged
/// kept in `drag`; labelled by `label`. The new curve when it changed.
pub(super) fn editor(ui: &mut egui::Ui, curve: &Curve, hist: Option<&[f32]>, drag: &mut Option<usize>, label: egui::Id, hint: &str) -> Option<Curve> {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(SIDE, SIDE), egui::Sense::click_and_drag());
    let resp = resp.labelled_by(label).on_hover_text(hint);
    let to_screen = |p: (f32, f32)| egui::pos2(rect.left() + p.0 * rect.width(), rect.bottom() - p.1 * rect.height());
    let of_screen = |p: egui::Pos2| ((p.x - rect.left()) / rect.width(), (rect.bottom() - p.y) / rect.height());
    let grab = (GRAB / rect.width(), GRAB / rect.height());
    let mut points = curve.points().to_vec();
    let mut changed = false;
    if resp.drag_started()
        && let Some(p) = ui.input(|i| i.pointer.press_origin())
    {
        let before = points.len();
        *drag = press(&mut points, of_screen(p), grab);
        changed = points.len() != before;
    }
    if let (Some(i), Some(p)) = (*drag, resp.interact_pointer_pos())
        && resp.dragged()
        && i < points.len()
    {
        let old = points[i];
        moved(&mut points, i, of_screen(p));
        changed |= points[i] != old;
    }
    if resp.drag_stopped() {
        *drag = None;
    }
    if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.clicked() || resp.double_clicked() || resp.secondary_clicked()) {
        let at = of_screen(p);
        let near = points.iter().position(|q| ((q.0 - at.0) / grab.0).powi(2) + ((q.1 - at.1) / grab.1).powi(2) <= 1.0);
        match near {
            // A point double-clicked or right-clicked goes.
            Some(i) if resp.double_clicked() || resp.secondary_clicked() => changed |= removed(&mut points, i),
            Some(_) => {}
            None if resp.clicked() => {
                let before = points.len();
                press(&mut points, at, grab);
                changed |= points.len() != before;
            }
            None => {}
        }
    }
    paint(ui, rect, &Curve::new(&points), hist, *drag, &to_screen);
    if resp.hovered() || drag.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    changed.then(|| Curve::new(&points))
}

/// The grid, the histogram, the diagonal, the curve and its points.
fn paint(ui: &egui::Ui, rect: egui::Rect, curve: &Curve, hist: Option<&[f32]>, drag: Option<usize>, to_screen: &dyn Fn((f32, f32)) -> egui::Pos2) {
    let v = ui.visuals();
    let painter = ui.painter_at(rect.expand(4.0));
    painter.rect_filled(rect, 2.0, v.extreme_bg_color);
    let weak = v.weak_text_color();
    if let Some(h) = hist.filter(|h| !h.is_empty()) {
        let w = rect.width() / h.len() as f32;
        let fill = weak.gamma_multiply(0.35);
        for (k, &y) in h.iter().enumerate() {
            let top = rect.bottom() - y * rect.height();
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(rect.left() + k as f32 * w, top), egui::pos2(rect.left() + (k + 1) as f32 * w, rect.bottom())), 0.0, fill);
        }
    }
    let grid = egui::Stroke::new(1.0, weak.gamma_multiply(0.4));
    for q in 1..4 {
        let f = q as f32 / 4.0;
        painter.line_segment([to_screen((f, 0.0)), to_screen((f, 1.0))], grid);
        painter.line_segment([to_screen((0.0, f)), to_screen((1.0, f))], grid);
    }
    painter.line_segment([to_screen((0.0, 0.0)), to_screen((1.0, 1.0))], egui::Stroke::new(1.0, weak.gamma_multiply(0.7)));
    painter.rect_stroke(rect, 2.0, egui::Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color), egui::StrokeKind::Inside);
    let f = curve.evaluator();
    let line: Vec<egui::Pos2> = (0..=128).map(|k| k as f32 / 128.0).map(|x| to_screen((x, f(x)))).collect();
    let accent = v.selection.bg_fill;
    painter.add(egui::Shape::line(line, egui::Stroke::new(2.0, v.strong_text_color())));
    for (k, &p) in curve.points().iter().enumerate() {
        let fill = if drag == Some(k) { accent } else { v.panel_fill };
        painter.circle(to_screen(p), 4.0, fill, egui::Stroke::new(1.5, v.strong_text_color()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_added_taken_moved_and_removed() {
        let mut p = vec![(0.0, 0.0), (1.0, 1.0)];
        let grab = (0.04, 0.04);
        // A press on nothing adds a point there.
        assert_eq!(press(&mut p, (0.5, 0.7), grab), Some(1));
        assert_eq!(p, vec![(0.0, 0.0), (0.5, 0.7), (1.0, 1.0)]);
        // Near one, takes it.
        assert_eq!(press(&mut p, (0.51, 0.69), grab), Some(1));
        assert_eq!(p.len(), 3);
        // Moved past its neighbour: held before it; the ends move up and
        // down only.
        moved(&mut p, 1, (1.2, -0.3));
        assert_eq!(p[1], (0.99, 0.0));
        moved(&mut p, 0, (0.3, 0.1));
        assert_eq!(p[0], (0.0, 0.1));
        // The ends stay; another goes.
        assert!(!removed(&mut p, 0) && !removed(&mut p, 2));
        assert!(removed(&mut p, 1) && p.len() == 2);
    }

    #[test]
    fn no_more_points_than_the_curve_takes() {
        let mut p: Vec<(f32, f32)> = (0..MAX_POINTS).map(|k| (k as f32 / (MAX_POINTS - 1) as f32, 0.5)).collect();
        assert_eq!(press(&mut p, (0.03, 0.9), (0.001, 0.001)), None);
        assert_eq!(p.len(), MAX_POINTS);
    }

    #[test]
    fn every_classic_curve_has_a_name() {
        let ids: Vec<&str> = plenka_filmscan::curve::PRESETS.iter().map(|p| p.0).collect();
        assert_eq!(ids, NAMES.iter().map(|n| n.0).collect::<Vec<_>>());
    }

    #[test]
    fn the_histogram_peaks_at_one() {
        let mut px = vec![egui::Color32::from_gray(10); 4];
        px[3] = egui::Color32::from_gray(250);
        let img = egui::ColorImage::new([4, 1], px);
        let h = histogram(&img);
        assert_eq!(h.len(), BINS);
        assert_eq!(h[2], 1.0);
        assert!((h[BINS - 2] - (1.0f32 / 3.0).sqrt()).abs() < 1e-6);
    }
}
