// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A border on the screen: its rows in the borders' window
//! ([`super::borders`]), a recipe's ratio, the photograph beside them, and
//! the border around the frame view's picture. All from the export's own
//! [`Border::layout`]; the picture is not rendered again.

use super::{slider, App};
use crate::i18n::{t, tr};
use crate::look;
use super::views::Tool;
use eframe::egui;
use plenka_filmscan::border::{self, Border, Layout, Side};
use plenka_roll::borders::{BUILT_IN, INSTANT};
use plenka_roll::recipes::Recipe;
use plenka_roll::signatures::{self, Signature};

/// The ratios offered.
const RATIOS: [(f32, f32); 5] = [(1.0, 1.0), (4.0, 5.0), (5.0, 7.0), (3.0, 2.0), (16.0, 9.0)];

/// A border's name on the screen: those plenka comes with, translated.
pub(super) fn shown_name(name: &str) -> &str {
    BUILT_IN.iter().find(|b| b.0 == name).map_or(name, |b| t(b.0))
}

/// The texts of the borders plenka comes with and of the colors, to
/// translate.
#[cfg(test)]
pub(super) fn texts() -> Vec<&'static str> {
    BUILT_IN.iter().map(|p| p.0).chain(border::COLORS.iter().map(|c| c.0)).collect()
}

/// To three decimals: what is read is what is written.
fn tidy(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

/// The width asked, the line kept inside: none at all, or all the line
/// needs, where a border can be that wide.
fn width_for(asked: f32, line: f32, gap: f32) -> f32 {
    let least = tidy(line + gap);
    if line == 0.0 || asked >= least {
        asked
    } else if asked < least / 2.0 || least > *border::WIDTH.end() {
        0.0
    } else {
        least
    }
}

/// The ratio's side that was not set, brought near enough the one that was:
/// no longer than [`border::MOST_RATIO`].
fn side_for(set: f32, other: f32) -> f32 {
    other.clamp(set / border::MOST_RATIO, set * border::MOST_RATIO)
}

/// A color's row: those that have a name, or any.
fn color_row(ui: &mut egui::Ui, id: &str, name: &str, color: &mut [u8; 3]) {
    let label = ui.label(name);
    ui.horizontal(|ui| {
        let now = border::COLORS.iter().find(|c| c.1 == *color).map_or_else(|| border::color_text(*color), |c| t(c.0).to_string());
        egui::ComboBox::from_id_salt(id)
            .selected_text(now)
            .show_ui(ui, |ui| {
                for (n, c) in border::COLORS {
                    ui.selectable_value(color, c, t(n));
                }
            })
            .response
            .labelled_by(label.id)
            .on_hover_text(tr!("On black and white, a color is written as a gray"));
        ui.color_edit_button_srgb(color).labelled_by(label.id);
    });
    ui.end_row();
}

/// The rows of a border's fields.
pub(super) fn rows(ui: &mut egui::Ui, b: &mut Border) {
    // Lengths, in percent of the picture's short edge.
    let length = |ui: &mut egui::Ui, name: &str, hint: &str, v: &mut f32, most: f32| {
        let label = ui.label(name);
        let s = slider(v, 0.0..=most).step_by(0.1).fixed_decimals(1).suffix(" %");
        let changed = ui.add(s).labelled_by(label.id).on_hover_text(hint).changed();
        if changed {
            *v = tidy(*v);
        }
        ui.end_row();
        changed
    };
    let mut width = b.width;
    if length(ui, tr!("Width"), tr!("On every side, in percent of the picture's short edge: the same look at every size"), &mut width, *border::WIDTH.end()) {
        b.width = width_for(width, b.line, b.gap);
    }
    color_row(ui, "border-color", tr!("Border color"), &mut b.color);
    length(ui, tr!("More below"), tr!("Added at the bottom, as on an instant print or a mat"), &mut b.bottom, *border::BOTTOM.end());
    // The line stays in the border, or in the widest there is; its gap,
    // hidden without a line, gives way to it.
    let room = if b.width > 0.0 { b.width } else { *border::WIDTH.end() };
    if length(ui, tr!("Line"), tr!("A thin line around the picture; 0: none"), &mut b.line, room.min(*border::LINE.end())) {
        b.gap = b.gap.min(tidy(room - b.line));
    }
    if b.line > 0.0 {
        color_row(ui, "border-line-color", tr!("Line color"), &mut b.line_color);
        length(ui, tr!("Gap"), tr!("Between the picture and the line; 0: against it"), &mut b.gap, tidy(room - b.line).max(0.0));
        let label = ui.label(tr!("Uneven edge"));
        ui.add(slider(&mut b.rough, border::ROUGH).step_by(1.0).fixed_decimals(0).suffix(" %")).labelled_by(label.id).on_hover_text(tr!("The line's outer edge, as that of a negative carrier filed by hand; 0: straight"));
        ui.end_row();
    }
}

/// The rows of a recipe's ratio.
pub(super) fn ratio_rows(ui: &mut egui::Ui, r: &mut Recipe) {
    let label = ui.label(tr!("Ratio"));
    ui.horizontal(|ui| {
        let text = |r: (f32, f32)| format!("{}:{}", r.0, r.1);
        egui::ComboBox::from_id_salt("recipe-ratio")
            .width(70.0)
            .selected_text(r.ratio.map_or_else(|| tr!("free").to_string(), text))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut r.ratio, None, tr!("free"));
                for of in RATIOS {
                    ui.selectable_value(&mut r.ratio, Some(of), text(of));
                }
            })
            .response
            .labelled_by(label.id)
            .on_hover_text(tr!("The file's width and height, the picture never cut: the border grows to reach it, or white is added"));
        if let Some((w, h)) = &mut r.ratio {
            // Taken once typed: 16 is not 1 on the way.
            let mut side = |v: &mut f32| ui.add(egui::DragValue::new(v).custom_parser(crate::app::typed_number).range(1.0..=100.0).speed(0.05).max_decimals(2).update_while_editing(false)).labelled_by(label.id).changed();
            if side(w) {
                *h = side_for(*w, *h);
            }
            if side(h) {
                *w = side_for(*h, *w);
            }
        }
    });
    ui.end_row();
    if r.ratio.is_some() {
        ui.label("");
        crate::widgets::checkbox(ui, &mut r.turn, tr!("turned as the picture")).on_hover_text(tr!("3:2 becomes 2:3 around an upright picture; else the ratio is taken as written, for an upright 4:5 whatever the picture"));
        ui.end_row();
    }
}

/// A border around a picture on the screen, in the picture's pixels.
pub(super) struct Dress {
    /// The whole's size.
    pub(super) size: egui::Vec2,
    /// The picture's place in it.
    pub(super) picture: egui::Rect,
    line: Option<(egui::Rect, egui::Rect)>,
    paper: egui::Color32,
    ink: egui::Color32,
    border: Border,
    layout: Layout,
}

/// The line between `inner` and `outer` (on the screen) with its uneven
/// `edge`, a step a `pixel` of the screen, where `seen`; `scale` points a
/// pixel of the file, whose corner is at `min`.
fn uneven(edge: &border::Edge, seen: egui::Rect, (min, scale, pixel): (egui::Pos2, f32, f32), (inner, outer): (egui::Rect, egui::Rect), ink: egui::Color32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    for side in [Side::Top, Side::Right, Side::Bottom, Side::Left] {
        let level = matches!(side, Side::Top | Side::Bottom);
        // Along the side, and across it from outside.
        let (from, to, origin) = if level {
            let (a, b) = edge.ends(side);
            ((min.x + a * scale).max(seen.left()), (min.x + b * scale).min(seen.right()), min.x)
        } else {
            (inner.top().max(seen.top()), inner.bottom().min(seen.bottom()), min.y)
        };
        let (edge_at, inside) = match side {
            Side::Top => (outer.top(), inner.top()),
            Side::Bottom => (outer.bottom(), inner.bottom()),
            Side::Left => (outer.left(), inner.left()),
            Side::Right => (outer.right(), inner.right()),
        };
        if from >= to {
            continue;
        }
        let steps = ((to - from) / pixel).ceil() as u32;
        for k in 0..=steps {
            let at = (from + k as f32 * pixel).min(to);
            let start = edge_at + (inside - edge_at).signum() * edge.missing(side, (at - origin) / scale) * scale;
            // A soft pixel on the edge, then the ink.
            let half = (inside - edge_at).signum() * pixel / 2.0;
            for (v, color) in [(start - half, egui::Color32::TRANSPARENT), (start + half, ink), (inside, ink)] {
                mesh.colored_vertex(if level { egui::pos2(at, v) } else { egui::pos2(v, at) }, color);
            }
            if k > 0 {
                let i = mesh.vertices.len() as u32;
                for j in [i - 6, i - 5] {
                    mesh.add_triangle(j, j + 1, j + 3);
                    mesh.add_triangle(j + 1, j + 3, j + 4);
                }
            }
        }
    }
    mesh
}

impl Dress {
    /// `b` around a picture of `size` pixels, in `gray` or in color.
    pub(super) fn new(b: &Border, size: egui::Vec2, gray: bool) -> Dress {
        let layout = b.layout((size.x.round() as usize).max(1), (size.y.round() as usize).max(1), None);
        let Layout { width, height, picture, line } = layout.clone();
        let rect = |[x, y, w, h]: [usize; 4]| egui::Rect::from_min_size(egui::pos2(x as f32, y as f32), egui::vec2(w as f32, h as f32));
        let color = |c| {
            let [r, g, b] = border::on_screen(c, gray);
            egui::Color32::from_rgb(r, g, b)
        };
        Dress { size: egui::vec2(width as f32, height as f32), picture: rect(picture), line: line.map(|(a, b)| (rect(a), rect(b))), paper: color(b.color), ink: color(b.line_color), border: b.clone(), layout }
    }

    /// The signature `s`, when it goes in this border: as it is stamped on
    /// the band's place, in the picture's pixels, and its ink.
    pub(super) fn signed(&self, s: &Signature) -> Option<(Signature, egui::Rect, [u8; 3])> {
        let (s, [x, y, w, h]) = signatures::in_band(s, &self.layout)?;
        let ink = signatures::ink_in_border(&s, self.border.color);
        Some((s, egui::Rect::from_min_size(egui::pos2(x as f32, y as f32), egui::vec2(w as f32, h as f32)), ink))
    }

    /// What is painted inside the line, under the picture: its ink when it
    /// is against the picture, or paper would show through where the
    /// picture's edge falls between two pixels.
    fn under(&self) -> egui::Color32 {
        if self.line.is_some_and(|l| l.0 == self.picture) { self.ink } else { self.paper }
    }

    /// Paint it at `out`, `scale` points a pixel, the picture to be drawn
    /// over it. A line is a pixel of the screen at least.
    pub(super) fn paint(&self, painter: &egui::Painter, out: egui::Rect, scale: f32) {
        painter.rect_filled(out, 0.0, self.paper);
        if let Some((inner, outer)) = self.line {
            let at = |r: egui::Rect| egui::Rect::from_min_size(out.min + r.min.to_vec2() * scale, r.size() * scale);
            let (inner, outer) = (at(inner), at(outer));
            let thick = (outer.width() - inner.width()) / 2.0;
            let pixel = 1.0 / painter.pixels_per_point();
            match self.layout.edge(&self.border).filter(|_| thick >= 2.0 * pixel) {
                Some(edge) => {
                    painter.add(uneven(&edge, painter.clip_rect(), (out.min, scale, pixel), (inner, outer), self.ink));
                }
                None => {
                    painter.rect_filled(outer.expand((pixel - thick).max(0.0)), 0.0, self.ink);
                }
            }
            painter.rect_filled(inner, 0.0, self.under());
        }
    }
}

impl App {
    /// The border signature `s` is seen in, in its own window: the one of
    /// the frame it is seen on, where it has room, else a wide white one.
    pub(super) fn border_for(&self, s: &Signature) -> Border {
        let of = self.frame_signed().and_then(|i| self.args_of(i)).and_then(|a| a.border.as_ref()).and_then(|c| self.library.borders.chosen(c).ok().flatten());
        of.filter(|b| signatures::in_band(s, &b.layout(3000, 2000, None)).is_some()).unwrap_or(INSTANT)
    }

    /// Whether frame `i` is black and white.
    pub(super) fn in_gray(&self, i: usize) -> bool {
        self.frames.get(i).and_then(|f| f.proxy.as_ref()).is_some_and(|p| p.is_gray())
    }

    /// The border the frame view shows around frame `i`, a picture of
    /// `size` pixels, at the Export step.
    pub(super) fn border_shown(&self, i: usize, size: egui::Vec2) -> Option<Dress> {
        let alone = self.view.look.scan || self.view.has(Tool::Crop) || self.view.has(Tool::Ring);
        if alone {
            return None;
        }
        let b = self.border_of(i).ok()??;
        Some(Dress::new(&b, size, self.in_gray(i)))
    }

    /// The zoom's center is counted in what the canvas holds, the border
    /// too: what is seen of the picture stays there as a border comes or
    /// goes.
    pub(super) fn keep_center(&mut self, i: usize) {
        let inset = self.on_screen(i).and_then(|now| self.border_shown(i, now.span.full)).map_or(egui::Vec2::ZERO, |d| d.picture.min.to_vec2());
        self.view.look.zoom.center += inset - self.view.inset;
        self.view.inset = inset;
    }

    /// A photograph as recipe `r` writes it, in the room left.
    pub(super) fn recipe_preview(&mut self, ui: &mut egui::Ui, r: &Recipe) {
        let default = plenka_roll::settings::ConvertArgs::default();
        let a = self.frame_signed().and_then(|i| self.args_of(i)).unwrap_or(&default);
        let both = self.library.borders.of_recipe(r, a).and_then(|b| Ok((b.unwrap_or_default(), self.library.signatures.of_recipe(r, a)?)));
        let (border, signature, told) = match both {
            Ok((b, s)) => (b, s, None),
            Err(e) => (Border::default(), None, Some(format!("{e:#}"))),
        };
        self.dressed_preview(ui, &border, signature.as_ref(), told);
    }

    /// A photograph in `border`, signed, in the room left: the frame
    /// selected, else the first one, else a gray one; `told`: what is wrong,
    /// said under it.
    pub(super) fn dressed_preview(&mut self, ui: &mut egui::Ui, border: &Border, signature: Option<&Signature>, told: Option<String>) {
        let frame = self.frame_signed();
        let texture = frame.and_then(|i| self.frames[i].texture.clone());
        // As fine as the export, for the line.
        let small = texture.as_ref().map_or(egui::vec2(3.0, 2.0), |t| t.resolution_vec2());
        let size = small * (4000.0 / small.max_elem());
        let dress = Dress::new(border, size, frame.is_some_and(|i| self.in_gray(i)));
        let room = ui.available_rect_before_wrap();
        // Under it, whose it is; around it, a gray a white border shows on.
        let (mat, under) = room.split_top_bottom_at_y(room.bottom() - 24.0);
        ui.painter().rect_filled(mat, look::CORNER, super::views::Backdrop::Gray.color());
        let inner = mat.shrink(look::WIDE);
        let scale = (inner.width() / dress.size.x).min(inner.height() / dress.size.y).max(0.001);
        let out = egui::Rect::from_center_size(inner.center(), dress.size * scale);
        let img = egui::Rect::from_min_size(out.min + dress.picture.min.to_vec2() * scale, size * scale);
        let painter = ui.painter_at(mat);
        if !border.is_none() {
            dress.paint(&painter, out, scale);
        }
        let mut told = told.map_or(Ok(()), Err);
        match (&texture, frame) {
            (Some(t), Some(i)) => {
                painter.image(t.id(), img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                if let Some(s) = signature {
                    told = self.paint_signature_on(&painter, s, i, (Some((&dress, out)), img));
                }
            }
            _ => {
                painter.rect_filled(img, 0.0, egui::Color32::from_gray(90));
            }
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(under.with_min_y(under.top() + look::TIGHT)), |ui| match (told, frame) {
            (Err(e), _) => {
                ui.add(egui::Label::new(egui::RichText::new(&e).color(ui.visuals().error_fg_color)).truncate()).on_hover_text(e);
            }
            (_, Some(i)) => {
                ui.weak(tr!("On frame {}", self.frames[i].number));
            }
            _ => {
                ui.weak(tr!("Open a roll to see it on a frame"));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An uneven line is drawn within its place, only where it is seen.
    #[test]
    fn an_uneven_line_on_the_screen() {
        let b = Border::parse("8,line=2,rough=80").unwrap();
        let d = Dress::new(&b, egui::vec2(3000.0, 2000.0), true);
        let edge = d.layout.edge(&b).unwrap();
        let (inner, outer) = d.line.unwrap();
        let min = egui::Pos2::ZERO;
        let all = uneven(&edge, egui::Rect::EVERYTHING, (min, 1.0, 1.0), (inner, outer), d.ink);
        assert!(all.is_valid() && outer.expand(0.51).contains_rect(all.calc_bounds()));
        let part = egui::Rect::from_min_size(outer.min, egui::vec2(300.0, 200.0));
        let few = uneven(&edge, part, (min, 1.0, 1.0), (inner, outer), d.ink);
        assert!(few.is_valid() && !few.is_empty() && few.vertices.len() < all.vertices.len() / 10);
        assert!(uneven(&edge, egui::Rect::from_min_size(inner.center(), egui::Vec2::ZERO), (min, 1.0, 1.0), (inner, outer), d.ink).is_empty());
    }

    /// No paper shows between a picture and the line against it.
    #[test]
    fn a_line_against_the_picture() {
        let under = |s: &str| Dress::new(&Border::parse(s).unwrap(), egui::vec2(3000.0, 2000.0), false).under();
        assert_eq!(["8,line=1", "8,line=1,gap=1", "8"].map(under), [egui::Color32::BLACK, egui::Color32::WHITE, egui::Color32::WHITE]);
    }

    #[test]
    fn a_width_holds_its_line() {
        assert_eq!([8.0, 1.0, 0.3, 0.0].map(|w| width_for(w, 0.3, 1.5)), [8.0, 1.8, 0.0, 0.0]);
        assert_eq!(width_for(0.3, 0.0, 1.5), 0.3);
        for w in [0.0, 0.5, 1.0, 1.7, 1.8] {
            let b = Border { width: width_for(w, 0.3, 1.5), line: 0.3, gap: 1.5, ..Border::default() };
            b.check().unwrap();
        }
        // More than a border can hold: none.
        assert_eq!(width_for(40.0, 10.0, 45.0), 0.0);
        assert_eq!([(16.0, 1.0), (1.0, 16.0), (4.0, 5.0)].map(|(a, b)| side_for(a, b)), [1.6, 10.0, 5.0]);
    }
}
