//! The central views: the light table, and one frame large (the
//! positive at full size, or the negative with the picture's place).

use super::App;
use crate::rects::{canvas, zoom_label, Editor, Placed, Zoom};
use crate::work::{self, Item};
use eframe::egui;
use plenka_roll::settings::AreaMm;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// A frame at full size in the frame view, as textures.
pub(super) struct DetailView {
    pub(super) index: usize,
    pub(super) generation: u64,
    pub(super) width: usize,
    pub(super) height: usize,
    /// Level `k`, the frame halved `k` times: its tiles, placed in that
    /// level's pixels.
    pub(super) levels: Vec<Vec<(egui::Rect, egui::TextureHandle)>>,
}

/// Where the frame view looks.
#[derive(Default)]
pub(super) struct Look {
    pub(super) zoom: Zoom,
    /// The scan (the negative, uncropped) instead of the positive.
    pub(super) scan: bool,
}

/// The frame view: one frame, large, instead of the light table.
pub(super) struct FrameView {
    pub(super) open: bool,
    pub(super) look: Look,
    pub(super) detail: Option<DetailView>,
    /// The full-size render under way: (frame, generation).
    pub(super) detail_job: Option<(usize, u64)>,
    /// The full-size render that failed: (frame, generation).
    pub(super) detail_failed: Option<(usize, u64)>,
    /// The selected frame's scan, from its reduced copy.
    pub(super) scan_texture: Option<(usize, egui::TextureHandle)>,
    /// The picture of a frame being dragged in the Negative view.
    pub(super) crop_editor: Editor,
    pub(super) crop_edit: Option<(usize, AreaMm)>,
    /// Where the Negative view drew the picture.
    pub(super) picture_on_screen: Option<egui::Rect>,
}

impl Default for FrameView {
    fn default() -> FrameView {
        FrameView {
            open: false,
            look: Look::default(),
            detail: None,
            detail_job: None,
            detail_failed: None,
            scan_texture: None,
            crop_editor: Editor::new(false, MIN_PICTURE_MM),
            crop_edit: None,
            picture_on_screen: None,
        }
    }
}

/// The smallest picture set by hand, mm.
const MIN_PICTURE_MM: f64 = 5.0;

impl App {
    /// The frame the frame view needs rendered at full size, if any: the
    /// selected one, once the roll's previews are done.
    pub(super) fn detail_wanted(&self) -> Option<usize> {
        let i = self.selected.filter(|_| self.view.open && !self.busy() && self.analysis.is_some())?;
        self.frames.get(i)?.measured.as_ref()?;
        let key = (i, self.rendered);
        let have = self.view.detail.as_ref().is_some_and(|d| (d.index, d.generation) == key);
        (!have && self.view.detail_failed != Some(key)).then_some(i)
    }
    /// Start the full-size render the frame view needs, one at a time.
    pub(super) fn request_detail(&mut self, ctx: &egui::Context) {
        if self.view.detail_job.is_some() {
            return;
        }
        let (Some(i), Some(roll), Ok(res)) = (self.detail_wanted(), &self.analysis, &self.resolved) else { return };
        let f = &self.frames[i];
        let (Some(measured), Some(proxy)) = (f.measured.clone(), f.proxy.clone()) else { return };
        let frame = self.roll_frames().swap_remove(i);
        let item = Item { index: i, frame, measured, proxy };
        work::detail(item, self.item_of(i), roll.clone(), res.roll.clone(), self.rendered, self.to_app(ctx, Arc::new(AtomicBool::new(false))));
        self.view.detail_job = Some((i, self.rendered));
    }
    pub(super) fn light_table(&mut self, ui: &mut egui::Ui) {
        if self.dir.is_none() {
            ui.centered_and_justified(|ui| ui.label("Open the folder of a scanned roll (plenka-gui <folder>, or the field above)."));
            return;
        }
        let size = egui::vec2(self.thumb, self.thumb);
        let mut clicked = None;
        let mut zoom = false;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
            ui.horizontal_wrapped(|ui| {
                for (i, f) in self.frames.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                    let painter = ui.painter().clone();
                    let selected = self.selected == Some(i);
                    painter.rect_filled(rect, 4.0, if selected { egui::Color32::from_gray(58) } else { egui::Color32::from_gray(36) });
                    if let Some(t) = &f.texture {
                        let room = rect.shrink(10.0);
                        let img = t.resolution_vec2() * (room.size() / t.resolution_vec2()).min_elem();
                        let at = egui::Rect::from_center_size(room.center(), img);
                        egui::Image::new(t).paint_at(ui, at);
                        if f.shown == 0 {
                            // On its own analysis until the roll's is ready.
                            painter.rect_filled(at, 0.0, egui::Color32::from_black_alpha(90));
                        }
                    } else if f.error.is_some() {
                        painter.text(rect.center(), egui::Align2::CENTER_CENTER, "failed", egui::FontId::proportional(14.0), ui.visuals().error_fg_color);
                    } else {
                        egui::Spinner::new().paint_at(ui, egui::Rect::from_center_size(rect.center(), egui::vec2(24.0, 24.0)));
                    }
                    if selected {
                        painter.rect_stroke(rect, 4.0, egui::Stroke::new(2.0, ui.visuals().selection.stroke.color), egui::StrokeKind::Inside);
                    }
                    // The frame's number, and a dot when it has settings of its own.
                    let own = self.settings.frames.contains_key(&f.number);
                    let label = if own { format!("{} •", f.number) } else { f.number.to_string() };
                    let galley = painter.layout_no_wrap(label, egui::FontId::proportional(13.0), egui::Color32::from_gray(220));
                    let at = rect.left_top() + egui::vec2(6.0, 4.0);
                    painter.rect_filled(egui::Rect::from_min_size(at - egui::vec2(3.0, 1.0), galley.size() + egui::vec2(6.0, 2.0)), 3.0, egui::Color32::from_black_alpha(150));
                    painter.galley(at, galley, egui::Color32::from_gray(220));
                    // Too dusty: to clean and scan again.
                    let dusty = f.dirt.filter(|d| self.resolved.as_ref().is_ok_and(|r| d.too_much(&r.roll)));
                    if dusty.is_some() {
                        let galley = painter.layout_no_wrap("dusty".into(), egui::FontId::proportional(13.0), egui::Color32::from_rgb(255, 200, 90));
                        let at = rect.left_bottom() + egui::vec2(6.0, -4.0 - galley.size().y);
                        painter.rect_filled(egui::Rect::from_min_size(at - egui::vec2(3.0, 1.0), galley.size() + egui::vec2(6.0, 2.0)), 3.0, egui::Color32::from_black_alpha(150));
                        painter.galley(at, galley, egui::Color32::from_rgb(255, 200, 90));
                    }
                    let hover = match dusty {
                        Some(d) => format!("{}\ndust: {}", f.path.display(), d.describe()),
                        None => f.path.display().to_string(),
                    };
                    let resp = resp.on_hover_text(hover);
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                    if resp.double_clicked() {
                        zoom = true;
                    }
                }
            });
        });
        if let Some(i) = clicked {
            self.select(i);
        }
        if zoom {
            self.view.open = true;
            self.view.look = Look::default();
        }
    }
    pub(super) fn select(&mut self, i: usize) {
        if self.selected != Some(i) {
            self.selected = Some(i);
            self.view.look = Look { scan: self.view.look.scan, ..Look::default() };
        }
    }
    /// One frame, large: the positive at full size (the preview until it
    /// is rendered) or the scan with the picture's place.
    pub(super) fn frame_view(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.selected.filter(|&i| i < self.frames.len()) else {
            self.view.open = false;
            return;
        };
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        let keys = !ctx.egui_wants_keyboard_input();
        let key = |k: egui::Key| keys && ctx.input(|inp| inp.key_pressed(k));
        let mut go = None;
        let mut scale_to = None;
        ui.horizontal(|ui| {
            if ui.button("Light table").on_hover_text("Back to the light table (Escape)").clicked() || key(egui::Key::Escape) {
                self.view.open = false;
            }
            ui.separator();
            if ui.add_enabled(i > 0, egui::Button::new("‹")).on_hover_text("Previous frame (←)").clicked() || (key(egui::Key::ArrowLeft) && i > 0) {
                go = Some(i - 1);
            }
            ui.label(format!("Frame {}", self.frames[i].number));
            let last = i + 1 >= self.frames.len();
            if ui.add_enabled(!last, egui::Button::new("›")).on_hover_text("Next frame (→)").clicked() || (key(egui::Key::ArrowRight) && !last) {
                go = Some(i + 1);
            }
            ui.separator();
            let mut scan = self.view.look.scan;
            ui.selectable_value(&mut scan, false, "Positive");
            ui.selectable_value(&mut scan, true, "Negative").on_hover_text("The negative as scanned, straightened, and the picture's place (N)");
            if key(egui::Key::N) {
                scan = !scan;
            }
            if scan != self.view.look.scan {
                self.view.look = Look { scan, ..Look::default() };
            }
            ui.separator();
            if ui.button("Fit").on_hover_text("F").clicked() || key(egui::Key::F) {
                scale_to = Some(None);
            }
            if ui.button("100%").on_hover_text("One pixel of the image per pixel of the screen (1)").clicked() || key(egui::Key::Num1) {
                scale_to = Some(Some(1.0 / ppp));
            }
            if self.view.detail_job.is_some_and(|(j, _)| j == i) || self.detail_wanted().is_some() && !self.view.look.scan {
                ui.spinner();
                ui.label("rendering at full size");
            }
        });
        if let Some(j) = go {
            self.select(j);
            return;
        }
        let f = &self.frames[i];
        if self.view.look.scan {
            self.scan_view(ui, i, scale_to);
            return;
        }
        let detail = self.view.detail.as_ref().filter(|d| d.index == i);
        let size = match (detail, &f.texture, &f.proxy) {
            (Some(d), ..) => egui::vec2(d.width as f32, d.height as f32),
            (None, Some(t), Some(p)) => {
                // The preview, at the size of the frame.
                let whole = p.whole();
                t.resolution_vec2() * (whole.scan.0 as f32 / whole.width as f32)
            }
            _ => {
                ui.centered_and_justified(|ui| ui.spinner());
                return;
            }
        };
        let (area, img, scale, _) = canvas(ui, &mut self.view.look.zoom, size, scale_to, &|_, _, _| false);
        let painter = ui.painter_at(area);
        match detail {
            Some(d) => {
                // The smallest level still as fine as the screen.
                let mut k = 0;
                while k + 1 < d.levels.len() && 0.5f32.powi(k as i32 + 1) >= scale * ppp {
                    k += 1;
                }
                let s = scale * (1u32 << k) as f32;
                for (at, t) in &d.levels[k] {
                    let r = egui::Rect::from_min_size(img.min + at.min.to_vec2() * s, at.size() * s);
                    if painter.clip_rect().intersects(r) {
                        painter.image(t.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                    }
                }
            }
            None => {
                if let Some(t) = &f.texture {
                    painter.image(t.id(), img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                }
            }
        }
        zoom_label(&painter, area, scale);
    }
    /// The scan of frame `i` from its reduced copy, and the picture's
    /// place in it, the rest darkened.
    fn scan_view(&mut self, ui: &mut egui::Ui, i: usize, scale_to: Option<Option<f32>>) {
        let f = &self.frames[i];
        let Some(proxy) = f.proxy.clone() else {
            ui.centered_and_justified(|ui| ui.spinner());
            return;
        };
        let whole = proxy.whole();
        if self.view.scan_texture.as_ref().is_none_or(|(j, _)| *j != i) {
            let image = scan_image(whole.planes, whole.width, whole.height);
            self.view.scan_texture = Some((i, ui.ctx().load_texture("scan", image, egui::TextureOptions::LINEAR)));
        }
        let size = egui::vec2(whole.scan.0 as f32, whole.scan.1 as f32);
        let mm = |px: usize| px as f64 / whole.resolution as f64 * 25.4;
        let size_mm = (mm(whole.scan.0), mm(whole.scan.1));
        // The picture: as dragged, else as set by hand or placed on the roll.
        let Ok(res) = &self.resolved else { return };
        let fa = res.frames.get(&f.number).unwrap_or(&res.roll);
        let by_hand = fa.picture.is_some();
        let n = f.number;
        let mut rects: Vec<AreaMm> = match (self.view.crop_edit, &self.analysis, &f.measured) {
            (Some((j, r)), _, _) if j == i => vec![r],
            // Uncropped: the whole scan, to drag inwards.
            (_, Some(an), Some(m)) => vec![proxy.picture(fa, an, m).map_or((0.0, 0.0, size_mm.0, size_mm.1), |r| (mm(r.x), mm(r.y), mm(r.width), mm(r.height)))],
            _ => Vec::new(),
        };
        let (area, img, scale, resp) = {
            let grabs = |p, img, _| Placed { img, size_mm }.hit(p, &rects).is_some();
            canvas(ui, &mut self.view.look.zoom, size, scale_to, &grabs)
        };
        let at = Placed { img, size_mm };
        if let Some(0) = self.view.crop_editor.edit(ui, &resp, &at, &mut rects, &mut None) {
            let r = rects[0];
            self.view.crop_edit = None;
            self.set(Some(n), "picture", Some(toml::Value::String(format!("{:.2},{:.2},{:.2},{:.2}", r.0, r.1, r.2, r.3))));
            self.changed(Some(i));
        } else if self.view.crop_editor.dragging() {
            self.view.crop_edit = rects.first().map(|r| (i, *r));
        }
        let painter = ui.painter_at(area);
        let texture = &self.view.scan_texture.as_ref().expect("made above").1;
        painter.image(texture.id(), img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        self.view.picture_on_screen = rects.first().map(|r| at.on_screen(r));
        if let Some(r) = rects.first() {
            let p = at.on_screen(r);
            let shade = egui::Color32::from_black_alpha(140);
            painter.rect_filled(egui::Rect::from_min_max(img.min, egui::pos2(img.max.x, p.min.y)), 0.0, shade);
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(img.min.x, p.max.y), img.max), 0.0, shade);
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(img.min.x, p.min.y), egui::pos2(p.min.x, p.max.y)), 0.0, shade);
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(p.max.x, p.min.y), egui::pos2(img.max.x, p.max.y)), 0.0, shade);
            painter.rect_stroke(p, 0.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(255, 200, 40)), egui::StrokeKind::Outside);
            let how = if by_hand || self.view.crop_editor.dragging() { "set by hand" } else { "drag its edges to set it by hand" };
            let text = format!("picture {:.1} x {:.1} mm: {how}", r.2, r.3);
            painter.text(p.left_bottom() + egui::vec2(4.0, 4.0), egui::Align2::LEFT_TOP, text, egui::FontId::proportional(13.0), egui::Color32::from_rgb(255, 200, 40));
        }
        zoom_label(&painter, area, scale);
    }
}

/// The scan's linear planes for the screen: the negative as the eye sees
/// it on a light table, brightest at white.
fn scan_image(planes: &[Vec<f32>], w: usize, h: usize) -> egui::ColorImage {
    let top = planes.iter().flat_map(|p| p.iter()).fold(1e-6f32, |m, &v| m.max(v));
    let byte = |v: f32| ((v / top).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    let rgb: Vec<u8> = match planes {
        [r, g, b] => r.iter().zip(g).zip(b).flat_map(|((&r, &g), &b)| [byte(r), byte(g), byte(b)]).collect(),
        _ => planes[0].iter().flat_map(|&v| [byte(v); 3]).collect(),
    };
    egui::ColorImage::from_rgb([w, h], &rgb)
}

