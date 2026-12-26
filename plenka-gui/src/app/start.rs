// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What shows without a roll: a button to open one, and the rolls opened
//! before, each with its first frame (its cover, a small picture kept in
//! the roll's `.plenka/` when it closes).

use super::{App, Screen};
use crate::i18n::tr;
use crate::{look, widgets};
use eframe::egui;
use plenka_drivers::esci::job::{ColorFormat, Image};
use std::path::{Path, PathBuf};

/// A roll's cover, in its folder.
const COVER: &str = ".plenka/cover.tiff";
/// Its long side, pixels.
const COVER_SIDE: usize = 240;
/// The room of one on the screen, points.
const ROOM: egui::Vec2 = egui::vec2(96.0, 64.0);
/// How many rolls are shown.
const SHOWN: usize = 6;

/// The covers, and the one of the roll open.
#[derive(Default)]
pub(super) struct Covers {
    /// The first frame's latest render, not yet written.
    new: Option<egui::ColorImage>,
    /// Those read for the start screen (none: no cover).
    read: std::collections::HashMap<PathBuf, Option<egui::TextureHandle>>,
}

/// `image` reduced to a cover's size: each pixel the mean of those it
/// covers.
fn reduced(image: &egui::ColorImage) -> Image {
    let [w, h] = image.resolution();
    let by = w.max(h).div_ceil(COVER_SIDE).max(1);
    let (cw, ch) = ((w / by).max(1), (h / by).max(1));
    let mut data = Vec::with_capacity(cw * ch * 3);
    for y in 0..ch {
        for x in 0..cw {
            let mut sum = [0u32; 3];
            let mut n = 0;
            for v in y * by..((y + 1) * by).min(h) {
                for p in &image.pixels()[v * w + x * by..v * w + ((x + 1) * by).min(w)] {
                    for (s, c) in sum.iter_mut().zip([p.r(), p.g(), p.b()]) {
                        *s += c as u32;
                    }
                    n += 1;
                }
            }
            data.extend(sum.map(|s| (s / n.max(1)) as u8));
        }
    }
    Image { width: cw as u32, height: ch as u32, color: ColorFormat::Rgb24, resolution: 72, data }
}

/// The cover of the roll in `dir`. The folder may hold anything: a large
/// file, or another kind of picture, is no cover.
fn read(dir: &Path) -> Option<egui::ColorImage> {
    let path = dir.join(COVER);
    let most = (COVER_SIDE * COVER_SIDE * 3) as u64;
    if std::fs::metadata(&path).ok()?.len() > 2 * most || plenka_roll::tiff::pixel_bytes(&path).ok()? > most {
        return None;
    }
    let img = plenka_roll::tiff::read(&path).ok()?;
    let size = [img.width as usize, img.height as usize];
    (img.color == ColorFormat::Rgb24 && size[0] * size[1] > 0 && img.data.len() == size[0] * size[1] * 3).then(|| egui::ColorImage::from_rgb(size, &img.data))
}

impl App {
    /// Frame `index`'s render: the first one's is the roll's cover.
    pub(super) fn cover_seen(&mut self, index: usize, generation: u64, image: &egui::ColorImage) {
        if index == 0 && generation > 0 {
            self.covers.new = Some(image.clone());
        }
    }

    /// Write the cover of the roll open, if it changed.
    pub(super) fn save_cover(&mut self) {
        let (Some(image), Some(dir)) = (self.covers.new.take(), self.dir.clone()) else { return };
        let path = dir.join(COVER);
        // Of no consequence: without it the roll has no picture there.
        let written = plenka_roll::files::inside(&dir, &path).is_ok() && path.parent().is_some_and(|p| dir.is_dir() && std::fs::create_dir_all(p).is_ok()) && plenka_roll::output::write_tiff(&reduced(&image), &path).is_ok();
        if written {
            self.covers.read.clear();
        }
    }

    /// No roll open: what to do, a button for it, the rolls opened before.
    pub(super) fn no_roll(&mut self, ui: &mut egui::Ui) {
        let recent: Vec<PathBuf> = self.recent.iter().filter(|d| d.is_dir()).take(SHOWN).cloned().collect();
        let mut chosen = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                let rows = recent.len() as f32 * (ROOM.y + 3.0 * look::GAP);
                ui.add_space(((ui.available_height() - 130.0 - rows) * 0.4).max(20.0));
                ui.heading(tr!("No roll open"));
                ui.label(tr!("A roll is a folder: open one already scanned, or create one to scan into."));
                ui.add_space(look::GAP);
                if widgets::primary_button(ui, true, tr!("Open or create a roll…"), false).clicked() {
                    chosen = crate::scan::pick_folder(&self.path_input);
                }
                if recent.is_empty() {
                    return;
                }
                ui.add_space(look::WIDE);
                ui.weak(tr!("Recent"));
                for d in recent {
                    let ctx = ui.ctx().clone();
                    let cover = self.covers.read.entry(d.clone()).or_insert_with(|| read(&d).map(|i| ctx.load_texture("cover", i, egui::TextureOptions::LINEAR)));
                    if roll_card(ui, &d, cover.as_ref()).clicked() {
                        self.screen = Screen::Roll;
                        chosen = Some(d);
                    }
                }
            });
        });
        if let Some(d) = chosen {
            self.path_input = d.display().to_string();
            self.open(ui.ctx(), &d);
        }
    }
}

/// A roll opened before: its cover, its name, its folder's.
fn roll_card(ui: &mut egui::Ui, dir: &Path, cover: Option<&egui::TextureHandle>) -> egui::Response {
    let width = ui.available_width().min(460.0);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, ROOM.y + 2.0 * look::GAP), egui::Sense::click());
    let name = dir.file_name().map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().into_owned());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, dir.display().to_string()));
    let v = ui.style().interact(&r);
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, look::CORNER, v.weak_bg_fill);
    let room = egui::Rect::from_min_size(rect.min + egui::Vec2::splat(look::GAP), ROOM);
    match cover {
        Some(t) => {
            let size = t.resolution_vec2() * (room.size() / t.resolution_vec2()).min_elem();
            egui::Image::new(t).paint_at(ui, egui::Rect::from_center_size(room.center(), size));
        }
        None => {
            p.rect_filled(room, look::CORNER, ui.visuals().extreme_bg_color);
        }
    }
    let at = room.right_center() + egui::vec2(look::GAP + look::TIGHT, 0.0);
    p.text(at, egui::Align2::LEFT_BOTTOM, name, egui::FontId::proportional(look::TEXT), v.text_color());
    let parent = dir.parent().map(|d| d.display().to_string()).unwrap_or_default();
    p.text(at + egui::vec2(0.0, look::TIGHT), egui::Align2::LEFT_TOP, parent, egui::FontId::proportional(look::SMALL), ui.visuals().weak_text_color());
    r.on_hover_text(dir.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cover_written_and_read_back() {
        let tmp = plenka_roll::testutil::tmp_dir("gui-cover");
        assert!(read(&tmp).is_none());
        let image = egui::ColorImage::new([960, 640], vec![egui::Color32::from_rgb(10, 100, 200); 960 * 640]);
        let path = tmp.join(COVER);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        plenka_roll::output::write_tiff(&reduced(&image), &path).unwrap();
        let back = read(&tmp).unwrap();
        assert_eq!((back.resolution(), back.pixels()[0]), ([240, 160], image.pixels()[0]));
        // Not a cover: another file, a larger picture.
        std::fs::write(&path, b"no picture").unwrap();
        assert!(read(&tmp).is_none());
        let large = Image { width: 900, height: 900, color: ColorFormat::Rgb24, resolution: 72, data: vec![7; 900 * 900 * 3] };
        plenka_roll::output::write_tiff(&large, &path).unwrap();
        assert!(read(&tmp).is_none());
    }
}
