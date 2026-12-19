// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The central views: the light table, and one frame large (the
//! positive at full size, or the negative with the picture's place).

use crate::i18n::tr;
use super::App;
use crate::rects::{canvas, zoom_label, Editor, Placed, Zoom};
use crate::work::{self, Item};
use eframe::egui;
use plenka_roll::settings::AreaMm;

/// A frame rendered for the frame view, as textures: at full size, or
/// reduced for the screen (or the light table's preview). A clone shares
/// the textures.
#[derive(Clone)]
pub(super) struct DetailView {
    pub(super) index: usize,
    pub(super) generation: u64,
    /// The long edge of the scan it was rendered from; None: full size.
    pub(super) edge: Option<usize>,
    /// Its pixels per pixel of the full size.
    pub(super) per_full: f32,
    pub(super) width: usize,
    pub(super) height: usize,
    /// How it is turned and mirrored: the before of Compare is drawn
    /// turned to the frame as it is now.
    pub(super) orient: work::Orient,
    /// Level `k`, the frame halved `k` times: its tiles, placed in that
    /// level's pixels.
    pub(super) levels: Vec<Vec<(egui::Rect, egui::TextureHandle)>>,
}

/// A render on its way to the screen: its tiles go to the graphics card a
/// few per frame of the interface, the coarsest level first (a full-size
/// 4x5 sheet is half a gigabyte), and it is shown once all are there.
pub(super) struct Uploading {
    pub(super) view: DetailView,
    /// Level, place, pixels.
    pub(super) tiles: std::collections::VecDeque<(usize, egui::Rect, egui::ColorImage)>,
}

/// Bytes of tiles sent to the graphics card per frame of the interface.
pub(super) const UPLOAD_PER_FRAME: usize = 48 << 20;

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
    /// The render that replaces it, being uploaded.
    pub(super) uploading: Option<Uploading>,
    /// The render asked and not come yet: (frame, generation, edge).
    pub(super) asked: Option<(usize, u64, Option<usize>)>,
    /// The render that failed: (frame, generation, edge).
    pub(super) failed: Option<(usize, u64, Option<usize>)>,
    /// Pixels of the screen per pixel of the full-size frame, as last
    /// drawn (0 before).
    pub(super) zoom_px: f32,
    /// The viewer keeps a frame loaded.
    pub(super) kept: bool,
    /// The selected frame's scan, from its reduced copy.
    pub(super) scan_texture: Option<(usize, egui::TextureHandle)>,
    /// The picture of a frame being dragged in the Negative view.
    pub(super) crop_editor: Editor,
    pub(super) crop_edit: Option<(usize, AreaMm)>,
    /// Where the Negative view drew the picture.
    pub(super) picture_on_screen: Option<egui::Rect>,
    /// The frame as it was before the first change since the frame view
    /// showed it (or as Set as before kept it).
    pub(super) before: Option<DetailView>,
    /// Before and after side by side: before left of `split` (0 to 1 of
    /// the image's width on the screen), after right of it.
    pub(super) compare: bool,
    pub(super) split: f32,
    /// The drag under way moves the split.
    pub(super) splitting: bool,
    /// The ring-around instead of the frame alone.
    pub(super) ring: super::ring::Ring,
}

impl Default for FrameView {
    fn default() -> FrameView {
        FrameView {
            open: false,
            look: Look::default(),
            detail: None,
            uploading: None,
            asked: None,
            failed: None,
            zoom_px: 0.0,
            kept: false,
            scan_texture: None,
            crop_editor: Editor::new(false, MIN_PICTURE_MM),
            crop_edit: None,
            picture_on_screen: None,
            before: None,
            compare: false,
            split: 0.5,
            splitting: false,
            ring: Default::default(),
        }
    }
}

/// The long edge of the scan to render for a zoom of `zoom_px` screen
/// pixels per pixel of the scan (long edge `full`): in steps of 512 pixels,
/// at least 1024; None: full size, once that is most of it.
pub(super) fn screen_edge(zoom_px: f32, full: usize) -> Option<usize> {
    let need = (zoom_px.max(0.0) * full as f32).ceil() as usize;
    let edge = need.div_ceil(512).max(2) * 512;
    (edge * 4 < full * 3).then_some(edge)
}

/// How near the split a drag takes it, points.
const SPLIT_GRAB: f32 = 8.0;

/// Paint `d` at `scale` (points per pixel of the full-size frame), centred
/// on `center`: the smallest of its levels still as fine as the screen.
/// Draw `d` centered on `center`, turned to `to` (the orientation of what
/// it is compared with) if it is not.
fn paint_detail(painter: &egui::Painter, d: &DetailView, to: work::Orient, center: egui::Pos2, scale: f32, ppp: f32) {
    let half = egui::vec2(d.width as f32, d.height as f32) / d.per_full * scale / 2.0;
    let scale = scale / d.per_full;
    let mut k = 0;
    while k + 1 < d.levels.len() && 0.5f32.powi(k as i32 + 1) >= scale * ppp {
        k += 1;
    }
    let s = scale * (1u32 << k) as f32;
    let t = d.orient.towards(to);
    // A point of `d`, from its center, to the screen.
    let place = |p: egui::Vec2| center + egui::vec2(t[0][0] as f32 * p.x + t[0][1] as f32 * p.y, t[1][0] as f32 * p.x + t[1][1] as f32 * p.y);
    for (at, tex) in &d.levels[k] {
        let r = egui::Rect::from_min_size((at.min.to_vec2() * s - half).to_pos2(), at.size() * s);
        let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].map(|p| place(p.to_vec2()));
        if !painter.clip_rect().intersects(egui::Rect::from_points(&corners)) {
            continue;
        }
        let mut mesh = egui::Mesh::with_texture(tex.id());
        for (p, uv) in corners.into_iter().zip([egui::pos2(0.0, 0.0), egui::pos2(1.0, 0.0), egui::pos2(1.0, 1.0), egui::pos2(0.0, 1.0)]) {
            mesh.vertices.push(egui::epaint::Vertex { pos: p, uv, color: egui::Color32::WHITE });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(mesh);
    }
}

/// A label over the image, at `at` (anchored by `align`).
pub(super) fn tag(painter: &egui::Painter, at: egui::Pos2, align: egui::Align2, text: &str) {
    let galley = painter.layout_no_wrap(text.into(), egui::FontId::proportional(13.0), egui::Color32::from_gray(230));
    let r = align.anchor_size(at, galley.size());
    painter.rect_filled(r.expand2(egui::vec2(4.0, 2.0)), 3.0, egui::Color32::from_black_alpha(150));
    painter.galley(r.min, galley, egui::Color32::from_gray(230));
}

/// What the light table's menu does to a frame.
#[derive(Clone, Copy)]
enum FrameAction {
    TurnLeft,
    TurnRight,
    Copy,
    Paste,
    Reset,
}

/// The light table's frames, smallest and largest, points.
pub(super) const THUMBS: (f32, f32) = (100.0, 480.0);
/// How much + and - change the frames' size on the light table.
const THUMB_STEP: f32 = 1.25;

/// The smallest picture set by hand, mm.
const MIN_PICTURE_MM: f64 = 5.0;

impl App {
    /// Ctrl+wheel (or a pinch) over the frames, + and - anywhere: larger
    /// or smaller frames.
    fn thumb_keys(&mut self, ui: &egui::Ui) {
        let mut factor = if ui.rect_contains_pointer(ui.max_rect()) { ui.input(|i| i.zoom_delta()) } else { 1.0 };
        if !ui.ctx().egui_wants_keyboard_input() && !ui.ctx().any_popup_open() {
            let key = |k: egui::Key| ui.input(|i| i.key_pressed(k) && !i.modifiers.command);
            if key(egui::Key::Plus) || key(egui::Key::Equals) {
                factor *= THUMB_STEP;
            } else if key(egui::Key::Minus) {
                factor /= THUMB_STEP;
            }
        }
        if factor != 1.0 {
            self.thumb = (self.thumb * factor).clamp(THUMBS.0, THUMBS.1);
        }
    }

    /// The frame view's bar (frame `i`): back to the light table, the
    /// previous and next frames, positive or negative, fit or 100%,
    /// compare. The frame to go to, and the scale asked (`Some(None)`: fit).
    fn frame_view_bar(&mut self, ui: &mut egui::Ui, i: usize) -> (Option<usize>, Option<Option<f32>>) {
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        let keys = !ctx.egui_wants_keyboard_input();
        let key = |k: egui::Key| keys && ctx.input(|inp| inp.key_pressed(k));
        let mut go = None;
        let mut scale_to = None;
        ui.horizontal(|ui| {
            if ui.button(tr!("Light table")).on_hover_text(tr!("Back to the light table (Escape)")).clicked() || key(egui::Key::Escape) {
                self.view.open = false;
            }
            ui.separator();
            // The arrows are the roll screen's (keys.rs).
            if ui.add_enabled(i > 0, egui::Button::new("‹")).on_hover_text(tr!("Previous frame (Left arrow)")).clicked() {
                go = Some(i - 1);
            }
            ui.label(tr!("Frame {}", self.frames[i].number));
            let last = i + 1 >= self.frames.len();
            if ui.add_enabled(!last, egui::Button::new("›")).on_hover_text(tr!("Next frame (Right arrow)")).clicked() {
                go = Some(i + 1);
            }
            ui.separator();
            let mut scan = self.view.look.scan;
            ui.selectable_value(&mut scan, false, tr!("Positive"));
            ui.selectable_value(&mut scan, true, tr!("Negative")).on_hover_text(tr!("The negative as scanned, straightened, and the picture's place (N)"));
            if key(egui::Key::N) {
                scan = !scan;
            }
            if scan != self.view.look.scan {
                self.view.look = Look { scan, ..Look::default() };
            }
            if !self.view.look.scan {
                ui.separator();
                let ring = &mut self.view.ring;
                ui.toggle_value(&mut ring.open, tr!("Ring")).on_hover_text(tr!("The frame among variants of its color or tone: click the one that looks right, again until it is (G)"));
                if key(egui::Key::G) {
                    ring.open = !ring.open;
                }
                if ring.open {
                    use super::ring::Mode;
                    ui.selectable_value(&mut ring.mode, Mode::Color, tr!("Color")).on_hover_text(tr!("Six variants of color balance"));
                    ui.selectable_value(&mut ring.mode, Mode::Tone, tr!("Tone")).on_hover_text(tr!("Eight variants of exposure and contrast"));
                    ui.label(tr!("step"));
                    let (step, steps, hint) = match ring.mode {
                        Mode::Color => (&mut ring.step, super::ring::STEPS, tr!("Stops of color a click moves")),
                        Mode::Tone => (&mut ring.tone_step, super::ring::TONE_STEPS, tr!("Stops of exposure, and as much contrast, a click moves")),
                    };
                    for s in steps {
                        ui.selectable_value(step, s, format!("{s}")).on_hover_text(hint);
                    }
                    return;
                }
            }
            ui.separator();
            // F, 1, + and − are the canvas'.
            if ui.button(tr!("Fit")).on_hover_text(tr!("The whole image (F); zoom with the wheel or + -")).clicked() {
                scale_to = Some(None);
            }
            if ui.button("100%").on_hover_text(tr!("One pixel of the image per pixel of the screen (1)")).clicked() {
                scale_to = Some(Some(1.0 / ppp));
            }
            if !self.view.look.scan {
                ui.separator();
                let hint = if self.view.before.is_some() {
                    tr!("Before and after: the frame before your changes on the left, as it is now on the right; drag the line between them (C)")
                } else {
                    tr!("Before and after, once a setting has changed (C)")
                };
                ui.toggle_value(&mut self.view.compare, tr!("Compare")).on_hover_text(hint);
                if key(egui::Key::C) {
                    self.view.compare = !self.view.compare;
                }
                if self.view.compare && ui.button(tr!("Set as before")).on_hover_text(tr!("Compare the next changes with the frame as it is now")).clicked() {
                    self.view.before = self.on_screen(i);
                }
            }
            if !self.view.look.scan && (self.view.asked.is_some_and(|(j, ..)| j == i) || self.detail_wanted(&ctx).is_some()) {
                ui.spinner();
                ui.label(tr!("rendering"));
            }
        });
        (go, scale_to)
    }

    /// The render the frame view needs, if any: the selected frame, on
    /// the roll's newest analysis, reduced to what the zoom shows (`Some`
    /// long edge of the scan) or at full size (None, once the pointer is
    /// released).
    pub(super) fn detail_wanted(&self, ctx: &egui::Context) -> Option<(usize, Option<usize>)> {
        let i = self.selected.filter(|_| self.view.open && !self.view.look.scan && !self.view.ring.open && self.view.zoom_px > 0.0)?;
        if self.work.analysis.is_none() || self.work.stale.is_some() || self.work.analysed != self.work.generation.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        let f = self.frames.get(i)?;
        f.measured.as_ref()?;
        let (w, h) = f.proxy.as_ref()?.whole().scan;
        let edge = screen_edge(self.view.zoom_px, w.max(h));
        let key = (i, self.work.analysed, edge);
        let fine = |d: &DetailView| match (d.edge, edge) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(have), Some(want)) => have >= want,
        };
        let enough = |d: &DetailView| (d.index, d.generation) == (i, self.work.analysed) && fine(d);
        let uploading = self.view.uploading.as_ref().is_some_and(|u| enough(&u.view));
        if self.view.detail.as_ref().is_some_and(enough) || uploading || self.view.failed == Some(key) || self.view.asked == Some(key) {
            return None;
        }
        // Full size waits for the pointer: not at each step of a drag.
        if edge.is_none() && ctx.input(|i| i.pointer.any_down()) {
            return None;
        }
        Some((i, edge))
    }
    /// Ask the render the frame view needs, instead of one still waiting.
    pub(super) fn request_detail(&mut self, ctx: &egui::Context) {
        if !self.view.open && self.view.kept {
            self.work.viewer.forget();
            (self.view.kept, self.view.asked, self.view.before) = (false, None, None);
        }
        let (Some((i, edge)), Some(roll), Ok(res)) = (self.detail_wanted(ctx), &self.work.analysis, &self.resolved) else { return };
        let f = &self.frames[i];
        let (Some(measured), Some(proxy)) = (f.measured.clone(), f.proxy.clone()) else { return };
        let frame = self.roll_frames().swap_remove(i);
        let item = Item { index: i, frame, measured, proxy };
        let request = work::ViewRequest { item, k: self.item_of(i), roll: roll.clone(), args: res.roll.clone(), generation: self.work.analysed, edge };
        self.work.viewer.ask(request);
        self.view.asked = Some((i, self.work.analysed, edge));
        self.view.kept = true;
    }
    pub(super) fn light_table(&mut self, ui: &mut egui::Ui) {
        if self.dir.is_none() {
            ui.centered_and_justified(|ui| ui.label(tr!("Open the folder of a scanned roll (plenka-gui <folder>, or the field above).")));
            return;
        }
        self.thumb_keys(ui);
        let size = egui::vec2(self.thumb, self.thumb);
        let mut clicked = None;
        let mut zoom = false;
        let mut menu = None;
        let mut visible = Vec::new();
        let reveal = std::mem::take(&mut self.reveal);
        let median = self.focus_median();
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
            ui.horizontal_wrapped(|ui| {
                let mut first_row = None;
                for (i, f) in self.frames.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                    // Named for screen readers (and the tests): its scan's file.
                    let name = f.path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                    // The frames in the first row: the grid's columns.
                    if *first_row.get_or_insert(rect.top()) == rect.top() {
                        self.columns = i + 1;
                    }
                    if ui.is_rect_visible(rect) {
                        visible.push(i);
                    }
                    let selected = self.selected == Some(i);
                    if selected && reveal {
                        resp.scroll_to_me(None);
                    }
                    // Too dusty: to clean and scan again.
                    let dusty = f.dirt.filter(|d| self.resolved.as_ref().is_ok_and(|r| d.too_much(&r.roll)));
                    let focus = self.focus_of(i, median);
                    let soft = focus.is_some_and(|f| f.1 < super::SOFT);
                    paint_frame(ui, rect, f, selected, self.settings.frames.get(&f.number), dusty.is_some(), soft);
                    let mut hover = match dusty {
                        Some(d) => tr!("{}\ndust: {}", f.path.display(), super::dust(d)),
                        None => f.path.display().to_string(),
                    };
                    if let Some(focus) = focus {
                        hover.push('\n');
                        hover.push_str(&super::focus_text(focus));
                    }
                    let resp = resp.on_hover_text(hover);
                    if resp.clicked() || resp.secondary_clicked() {
                        clicked = Some(i);
                    }
                    resp.context_menu(|ui| {
                        if let Some(action) = frame_menu(ui) {
                            menu = Some((i, action));
                        }
                    });
                    if resp.double_clicked() {
                        zoom = true;
                    }
                }
            });
        });
        self.visible = visible;
        if let Some(i) = clicked {
            self.select(i);
        }
        if zoom {
            self.open_view();
        }
        if let Some((i, action)) = menu {
            self.select(i);
            match action {
                FrameAction::TurnLeft => self.turn(i, -1),
                FrameAction::TurnRight => self.turn(i, 1),
                FrameAction::Copy => self.copy_frame(ui.ctx(), i),
                // The system's clipboard, read in the next frame.
                FrameAction::Paste => ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste),
                FrameAction::Reset => self.reset_frame(i),
            }
        }
    }
    /// The selected frame large, whole.
    pub(super) fn open_view(&mut self) {
        self.view.open = true;
        self.view.look = Look::default();
    }
    /// What the frame view shows of frame `i`: its render, unless the
    /// preview is newer (it comes first after a change).
    pub(super) fn on_screen(&self, i: usize) -> Option<DetailView> {
        let f = self.frames.get(i)?;
        if let Some(d) = self.view.detail.as_ref().filter(|d| d.index == i && (d.generation >= f.shown || f.texture.is_none())) {
            return Some(d.clone());
        }
        let (t, whole) = (f.texture.as_ref()?, f.proxy.as_ref()?.whole());
        let [w, h] = t.resolution();
        let at = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32));
        let per_full = whole.width as f32 / whole.scan.0 as f32;
        Some(DetailView { index: i, generation: f.shown, edge: Some(w.max(h)), per_full, width: w, height: h, orient: f.orient, levels: vec![vec![(at, t.clone())]] })
    }
    /// Keep what the frame view shows as the frame before the changes,
    /// unless it keeps one already.
    pub(super) fn keep_before(&mut self) {
        let Some(i) = self.selected.filter(|_| self.view.open && !self.view.before.as_ref().is_some_and(|b| Some(b.index) == self.selected)) else { return };
        self.view.before = self.on_screen(i);
    }
    pub(super) fn select(&mut self, i: usize) {
        if self.selected != Some(i) {
            self.selected = Some(i);
            self.view.before = None;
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
        let (go, scale_to) = self.frame_view_bar(ui, i);
        if let Some(j) = go {
            self.select(j);
            return;
        }
        if self.view.look.scan {
            self.scan_view(ui, i, scale_to);
            return;
        }
        if self.view.ring.open {
            self.ring_view(ui, i);
            return;
        }
        let Some(now) = self.on_screen(i) else {
            ui.centered_and_justified(|ui| ui.spinner());
            return;
        };
        let size = egui::vec2(now.width as f32, now.height as f32) / now.per_full;
        let before = self.view.before.clone().filter(|b| self.view.compare && b.index == i);
        // The split's place on the screen: across the part of the image seen.
        let room = ui.available_rect_before_wrap();
        let split_x = |img: egui::Rect, split: f32| {
            let seen = img.intersect(room);
            seen.min.x + split * seen.width()
        };
        let split = self.view.split;
        let grabs = |p: egui::Pos2, img: egui::Rect, _| before.is_some() && (p.x - split_x(img, split)).abs() <= SPLIT_GRAB;
        let (area, img, scale, resp) = canvas(ui, &mut self.view.look.zoom, size, scale_to, &grabs);
        self.view.zoom_px = scale * ppp;
        if resp.drag_started() {
            let from = ctx.input(|inp| inp.pointer.press_origin());
            self.view.splitting = from.is_some_and(|p| grabs(p, img, scale));
        }
        let seen = img.intersect(area);
        if self.view.splitting && seen.width() > 0.0 {
            if let Some(p) = resp.interact_pointer_pos() {
                self.view.split = ((p.x - seen.min.x) / seen.width()).clamp(0.0, 1.0);
            }
            if resp.drag_stopped() || !resp.dragged() {
                self.view.splitting = false;
            }
        }
        let painter = ui.painter_at(area);
        match &before {
            Some(b) => {
                let x = split_x(img, self.view.split);
                let left = painter.with_clip_rect(area.intersect(egui::Rect::everything_left_of(x)));
                let right = painter.with_clip_rect(area.intersect(egui::Rect::everything_right_of(x)));
                paint_detail(&left, b, now.orient, img.center(), scale, ppp);
                paint_detail(&right, &now, now.orient, img.center(), scale, ppp);
                let (top, bottom) = (seen.min.y.max(area.min.y), seen.max.y.min(area.max.y));
                let near = resp.hover_pos().is_some_and(|p| (p.x - x).abs() <= SPLIT_GRAB);
                if near || self.view.splitting {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                painter.line_segment([egui::pos2(x, top), egui::pos2(x, bottom)], egui::Stroke::new(1.5, egui::Color32::from_gray(235)));
                painter.circle(egui::pos2(x, (top + bottom) / 2.0), 6.0, egui::Color32::from_gray(235), egui::Stroke::new(1.0, egui::Color32::from_gray(40)));
                tag(&left, egui::pos2(x - 8.0, top + 8.0), egui::Align2::RIGHT_TOP, tr!("before"));
                tag(&right, egui::pos2(x + 8.0, top + 8.0), egui::Align2::LEFT_TOP, tr!("after"));
            }
            None => {
                paint_detail(&painter, &now, now.orient, img.center(), scale, ppp);
                if self.view.compare {
                    tag(&painter, area.center_top() + egui::vec2(0.0, 8.0), egui::Align2::CENTER_TOP, tr!("no change yet: before and after once a setting changes"));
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
        let mut rects: Vec<AreaMm> = match (self.view.crop_edit, &self.work.analysis, &f.measured) {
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
            let size = format!("{:.1} x {:.1}", r.2, r.3);
            let text = if by_hand || self.view.crop_editor.dragging() {
                tr!("picture {} mm: set by hand", size)
            } else {
                tr!("picture {} mm: drag its edges to set it by hand", size)
            };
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

/// Paint frame `f` of the light table in `rect`: its preview (a spinner
/// while it comes), its number with a dot when it has settings of its own
/// (`own`) and its own rotation, the `dusty` and `soft` marks.
fn paint_frame(ui: &egui::Ui, rect: egui::Rect, f: &super::Frame, selected: bool, own: Option<&toml::Table>, dusty: bool, soft: bool) {
    let painter = ui.painter().clone();
    let cell = match (ui.visuals().dark_mode, selected) {
        (true, true) => 58,
        (true, false) => 36,
        (false, true) => 178,
        (false, false) => 208,
    };
    painter.rect_filled(rect, 4.0, egui::Color32::from_gray(cell));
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
    // The frame's number, a dot when it has settings of its own, and its
    // own rotation.
    let mut label = f.number.to_string();
    if own.is_some() {
        label.push_str(" •");
    }
    if let Some(r) = own.and_then(|t| t.get("rotate")) {
        label.push_str(&format!(" {}°", super::value_text(r)));
    }
    let galley = painter.layout_no_wrap(label, egui::FontId::proportional(13.0), egui::Color32::from_gray(220));
    let at = rect.left_top() + egui::vec2(6.0, 4.0);
    painter.rect_filled(egui::Rect::from_min_size(at - egui::vec2(3.0, 1.0), galley.size() + egui::vec2(6.0, 2.0)), 3.0, egui::Color32::from_black_alpha(150));
    painter.galley(at, galley, egui::Color32::from_gray(220));
    if dusty {
        let galley = painter.layout_no_wrap("dusty".into(), egui::FontId::proportional(13.0), egui::Color32::from_rgb(255, 200, 90));
        let at = rect.left_bottom() + egui::vec2(6.0, -4.0 - galley.size().y);
        painter.rect_filled(egui::Rect::from_min_size(at - egui::vec2(3.0, 1.0), galley.size() + egui::vec2(6.0, 2.0)), 3.0, egui::Color32::from_black_alpha(150));
        painter.galley(at, galley, egui::Color32::from_rgb(255, 200, 90));
    }
    if soft {
        let galley = painter.layout_no_wrap(tr!("soft?").into(), egui::FontId::proportional(13.0), egui::Color32::from_rgb(255, 200, 90));
        let at = rect.right_bottom() + egui::vec2(-6.0 - galley.size().x, -4.0 - galley.size().y);
        painter.rect_filled(egui::Rect::from_min_size(at - egui::vec2(3.0, 1.0), galley.size() + egui::vec2(6.0, 2.0)), 3.0, egui::Color32::from_black_alpha(150));
        painter.galley(at, galley, egui::Color32::from_rgb(255, 200, 90));
    }
}

/// A frame's context menu on the light table: the action chosen.
fn frame_menu(ui: &mut egui::Ui) -> Option<FrameAction> {
    let items = [
        (FrameAction::TurnLeft, tr!("Turn left"), "Shift+R"),
        (FrameAction::TurnRight, tr!("Turn right"), "R"),
        (FrameAction::Copy, tr!("Copy settings"), "Ctrl+C"),
        (FrameAction::Paste, tr!("Paste settings"), "Ctrl+V"),
        (FrameAction::Reset, tr!("Reset frame settings"), ""),
    ];
    for (action, text, keys) in items {
        if ui.add(egui::Button::new(text).shortcut_text(keys)).clicked() {
            ui.close();
            return Some(action);
        }
    }
    None
}
