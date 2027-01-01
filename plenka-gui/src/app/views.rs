// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The central views: the sheet, and one frame large (the
//! positive at full size, or the negative with the picture's place).

use crate::icons::{self, Icon};
use crate::look::{self, over};
use crate::i18n::tr;
use crate::keymap::{hint, keys_of, place, Act};
use super::export::Mark;
use super::crop::Bend;
use super::selection::Click;
use super::App;
use crate::rects::{canvas, corner_label, zoom_label, Zoom};
use crate::widgets::{checkbox, segmented, Segment};
use crate::work::{self, Item};
use plenka_roll::recipes::Recipe;
use eframe::egui;

/// Tiles of an image, placed in its pixels.
pub(super) type Tiles = Vec<(egui::Rect, egui::TextureHandle)>;

/// A frame rendered for the frame view, as textures: at full size, or
/// reduced for the screen (or the sheet's preview). A clone shares
/// the textures.
#[derive(Clone)]
pub(super) struct DetailView {
    pub(super) index: usize,
    pub(super) generation: u64,
    /// The long edge of the scan it was rendered from; None: full size.
    pub(super) edge: Option<usize>,
    /// The whole scan, not cut to the picture (to crop on the positive).
    pub(super) whole: bool,
    /// What it covers of the picture, in pixels of the full size.
    pub(super) span: work::Span,
    pub(super) width: usize,
    pub(super) height: usize,
    /// How it is turned and mirrored: the before of Compare is drawn
    /// turned to the frame as it is now.
    pub(super) orient: work::Orient,
    /// Level `k`, the frame halved `k` times: its tiles, placed in that
    /// level's pixels.
    pub(super) levels: Vec<Tiles>,
    /// Over each level, where it is clipped (the tiles that are). None: not
    /// looked for, `FrameView::clipping` being off.
    pub(super) clips: Option<Vec<Tiles>>,
    /// At full size, only the tiles seen (`work::tiles_seen`): their places.
    /// None: all of them.
    pub(super) have: Option<Vec<[usize; 2]>>,
    /// Drawn under the tiles of a partial one: what was shown before it
    /// (complete).
    pub(super) under: Option<Box<DetailView>>,
}

impl DetailView {
    /// Without its marks of what is clipped.
    fn plain(mut self) -> DetailView {
        self.clips = None;
        self.under = self.under.map(|u| Box::new(u.plain()));
        self
    }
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

/// What the pictures are seen on, a mat with some air around each (the
/// rest of the screen is the theme's): middle gray by default, as black or
/// white around a picture make it look lighter or darker than it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Backdrop {
    #[default]
    Gray,
    Black,
    White,
}

impl Backdrop {
    pub(super) const ALL: [Backdrop; 3] = [Backdrop::Gray, Backdrop::Black, Backdrop::White];

    /// Its color: the gray reflects 18 % (sRGB 119), as a gray card.
    pub(super) fn color(self) -> egui::Color32 {
        match self {
            Backdrop::Gray => egui::Color32::from_gray(119),
            Backdrop::Black => egui::Color32::BLACK,
            Backdrop::White => egui::Color32::WHITE,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Backdrop::Gray => tr!("Background: middle gray"),
            Backdrop::Black => tr!("Background: black"),
            Backdrop::White => tr!("Background: white"),
        }
    }

    /// The next one (F9).
    pub(super) fn next(self) -> Backdrop {
        let i = Backdrop::ALL.iter().position(|&b| b == self).unwrap_or(0);
        Backdrop::ALL[(i + 1) % Backdrop::ALL.len()]
    }

    /// The color a picture is seen on, the same for every frame, selected or
    /// not: a lighter one makes the picture look darker.
    pub(super) fn cell(self) -> egui::Color32 {
        match self {
            Backdrop::Gray => egui::Color32::from_gray(119),
            Backdrop::Black => egui::Color32::BLACK,
            Backdrop::White => egui::Color32::WHITE,
        }
    }

    /// Text drawn straight on it.
    fn text(self) -> egui::Color32 {
        match self {
            Backdrop::Black => egui::Color32::from_gray(200),
            _ => egui::Color32::BLACK,
        }
    }
}

/// The three backgrounds as small squares to click, the one in use
/// outlined.
pub(super) fn backdrop_choice(ui: &mut egui::Ui, now: &mut Backdrop) {
    // Gray, black, white from the left, in a bar laid out either way.
    let mut order = Backdrop::ALL;
    if ui.layout().main_dir() == egui::Direction::RightToLeft {
        order.reverse();
    }
    for b in order {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
        // Drawn smaller than what is clicked.
        let rect = rect.shrink(4.0);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, *now == b, b.name()));
        let edge = if *now == b { ui.visuals().selection.stroke } else { egui::Stroke::new(1.0, ui.visuals().widgets.inactive.fg_stroke.color.gamma_multiply(0.5)) };
        ui.painter().rect_filled(rect.shrink(2.0), 2.0, b.color());
        ui.painter().rect_stroke(rect.shrink(if *now == b { 0.5 } else { 2.0 }), 3.0, edge, egui::StrokeKind::Inside);
        if resp.on_hover_text(hint(b.name(), Act::Background)).clicked() {
            *now = b;
        }
    }
}

/// The frame view: one frame, large, instead of the sheet.
pub(super) struct FrameView {
    pub(super) open: bool,
    /// The frame it last showed, when closed.
    pub(super) last: Option<usize>,
    pub(super) look: Look,
    /// The scale the bar asked, for the picture drawn next (`Some(None)`: fit).
    pub(super) scale_to: Option<Option<f32>>,
    /// Where the picture is in its border, as the zoom's center counts it.
    pub(super) inset: egui::Vec2,
    pub(super) detail: Option<DetailView>,
    /// The render that replaces it, being uploaded.
    pub(super) uploading: Option<Uploading>,
    /// The render asked and not come yet: (frame, generation, edge,
    /// whole).
    pub(super) asked: Option<(usize, u64, Option<usize>, bool)>,
    /// The render that failed: (frame, generation, edge, whole).
    pub(super) failed: Option<(usize, u64, Option<usize>, bool)>,
    /// Since when the frame's render is awaited.
    pub(super) rendering_since: Option<std::time::Instant>,
    /// Pixels of the screen per pixel of the full-size frame, as last
    /// drawn (0 before).
    pub(super) zoom_px: f32,
    /// The part of the positive seen, pixels of its full size (left, top,
    /// right, bottom), as last drawn: the full size renders the tiles there.
    pub(super) seen: Option<[f32; 4]>,
    /// The viewer keeps a frame loaded.
    pub(super) kept: bool,
    /// The selected frame's scan, from its reduced copy.
    pub(super) scan_texture: Option<(usize, std::sync::Weak<plenka_roll::convert::Proxy>, egui::TextureHandle)>,
    /// The picture's outline, dragged on the positive.
    pub(super) crop: super::crop::CropTool,
    /// The tool in hand.
    pub(super) tool: Tool,
    /// The frame as it was before the first change since the frame view
    /// showed it (or as Compare from here kept it).
    pub(super) before: Option<DetailView>,
    /// Since when its key (A) is down, not yet known tapped or held.
    pub(super) compare_since: Option<std::time::Instant>,
    /// That key held: the frame before the changes alone, until released.
    pub(super) peek: bool,
    /// Where the picture is clipped, shown over it (J).
    pub(super) clipping: bool,
    /// What the infrared cleaning found, shown over it (D).
    pub(super) defects: super::defects::Defects,
    /// Where before and after meet, side by side: 0 to 1 of the image's
    /// width on the screen.
    pub(super) split: f32,
    /// The drag under way moves the split.
    pub(super) splitting: bool,
    /// The ring-around instead of the frame alone.
    pub(super) ring: super::ring::Ring,
    /// Where the positive was last drawn.
    #[cfg(test)]
    pub(super) on_screen_at: Option<egui::Rect>,
    /// The Masks tool (M).
    pub(super) zones: super::zones::ZoneTool,
    /// The Retouch tool (S).
    pub(super) retouch: super::retouch::RetouchTool,
    /// The Print tool (T).
    pub(super) print: super::print::PrintTool,
}

/// What is in hand in the frame view, one thing at a time. The crop, the
/// ring and Compare are kept behind the Negative view, back with the
/// positive; the masks, the retouching and the print are left there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Tool {
    #[default]
    None,
    /// Cropping on the positive (C): the whole scan rendered, the
    /// picture's outline over it.
    Crop,
    /// Masks (M).
    Masks,
    /// Retouching (S).
    Retouch,
    /// Printing (T): exposure in stops, grade, test strips.
    Print,
    /// The ring-around instead of the frame alone (G).
    Ring,
    /// Before and after side by side (A): before left of the split.
    Compare,
    /// The pipette: a click on the positive sets a black or white point, or
    /// the balance.
    Pick(Pick),
}

impl FrameView {
    pub(super) fn has(&self, tool: Tool) -> bool {
        self.tool == tool
    }

    /// `tool` put down, if it is the one in hand.
    pub(super) fn put_down(&mut self, tool: Tool) {
        if self.tool == tool {
            self.tool = Tool::None;
        }
    }

    /// The pipette put down, if in hand.
    pub(super) fn put_down_pick(&mut self) {
        if self.picking().is_some() {
            self.tool = Tool::None;
        }
    }

    /// What the pipette in hand sets.
    pub(super) fn picking(&self) -> Option<Pick> {
        if let Tool::Pick(p) = self.tool { Some(p) } else { None }
    }
}

/// What a click of the pipette should be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Aim {
    /// Black or white: the point of that name.
    Black,
    White,
    /// Gray, as bright as it is: the balance.
    Gray,
}

impl Aim {
    pub(super) const ALL: [Aim; 3] = [Aim::Black, Aim::White, Aim::Gray];

    /// The setting it sets.
    pub(super) fn key(self) -> &'static str {
        match self {
            Aim::Black => "black-point",
            Aim::White => "white-point",
            Aim::Gray => "balance",
        }
    }

    /// That of the setting `key`.
    pub(super) fn of(key: &str) -> Option<Aim> {
        Aim::ALL.into_iter().find(|a| a.key() == key)
    }
}

/// What the pipette sets: of the roll (`frame` None) or of the frame
/// numbered `frame`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pick {
    pub(super) aim: Aim,
    pub(super) frame: Option<u32>,
}

impl Default for FrameView {
    fn default() -> FrameView {
        FrameView {
            open: false,
            last: None,
            look: Look::default(),
            scale_to: None,
            inset: egui::Vec2::ZERO,
            detail: None,
            uploading: None,
            asked: None,
            failed: None,
            rendering_since: None,
            zoom_px: 0.0,
            seen: None,
            kept: false,
            scan_texture: None,
            crop: Default::default(),
            tool: Tool::None,
            before: None,
            compare_since: None,
            peek: false,
            clipping: false,
            defects: Default::default(),
            split: 0.5,
            splitting: false,
            ring: Default::default(),
            #[cfg(test)]
            on_screen_at: None,
            zones: Default::default(),
            retouch: Default::default(),
            print: Default::default(),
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

/// How long the key of Compare is down before it is held, not tapped.
pub(super) const HELD_AFTER: std::time::Duration = std::time::Duration::from_millis(250);

/// How long a render lasts before the view says so.
const RENDERING_AFTER: std::time::Duration = std::time::Duration::from_millis(400);

/// How near the split a drag takes it, points.
const SPLIT_GRAB: f32 = 8.0;

/// Paint `d` at `scale` (points per pixel of the full-size frame), centered
/// on `center`: the smallest of its levels still as fine as the screen;
/// turned to `to` (the orientation of what it is compared with) if it is not.
/// `bend`: how the crop tool straightens it.
fn paint_detail(painter: &egui::Painter, d: &DetailView, to: work::Orient, center: egui::Pos2, scale: f32, ppp: f32, bend: Option<&Bend>) {
    if let Some(under) = &d.under {
        paint_detail(painter, under, to, center, scale, ppp, bend);
    }
    let half = d.span.full * scale / 2.0;
    // Points per pixel of its own, across and down.
    let own = d.span.at.size() * scale / egui::vec2(d.width.max(1) as f32, d.height.max(1) as f32);
    let corner = d.span.at.min.to_vec2() * scale - half;
    let mut k = 0;
    while k + 1 < d.levels.len() && 0.5f32.powi(k as i32 + 1) >= own.max_elem() * ppp {
        k += 1;
    }
    let s = own * (1u32 << k) as f32;
    let t = d.orient.towards(to);
    // A point of `d`, from its center, to the screen.
    let place = |p: egui::Vec2| {
        let q = egui::vec2(t[0][0] as f32 * p.x + t[0][1] as f32 * p.y, t[1][0] as f32 * p.x + t[1][1] as f32 * p.y);
        center + q
    };
    for (at, tex) in d.levels[k].iter().chain(d.clips.iter().flat_map(|c| &c[k])) {
        let r = egui::Rect::from_min_size((at.min.to_vec2() * s + corner).to_pos2(), at.size() * s);
        super::crop::paint_bent(painter, tex.id(), r, &|p| place(p.to_vec2()), bend);
    }
}

/// A label over the image, at `at` (anchored by `align`).
pub(super) fn tag(painter: &egui::Painter, at: egui::Pos2, align: egui::Align2, text: &str) {
    tag_colored(painter, at, align, text.into(), over::TEXT);
}

/// [`tag`] in `color`: the rectangle of its patch.
fn tag_colored(painter: &egui::Painter, at: egui::Pos2, align: egui::Align2, text: String, color: egui::Color32) -> egui::Rect {
    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(look::TEXT), color);
    let r = align.anchor_size(at, galley.size());
    let patch = r.expand2(egui::vec2(4.0, 2.0));
    painter.rect_filled(patch, look::CORNER, over::PATCH);
    painter.galley(r.min, galley, color);
    patch
}

/// The room a frame's number takes with its sliders and the edges.
const NUMBERED: f32 = 64.0;

/// What the sheet's menu does to a frame, or to those selected with
/// it.
#[derive(Clone)]
enum FrameAction {
    /// Shown large.
    Open,
    TurnLeft,
    TurnRight,
    Mirror,
    Copy,
    Paste,
    Reset,
    Reject,
    /// Left out of the roll's analysis, or counted again.
    Count,
    /// Brought to the roll as it is now: its look kept, or its settings.
    ToRoll(bool),
    SelectAll,
    /// A signature or a border of its own; none: the roll's.
    Give(Mark, Option<String>),
    Export,
    Renumber,
    Delete,
}

/// What a frame's menu chose: the frame, the action.
type MenuChoice = (usize, FrameAction);

/// The line under a frame at the Information step, points.
const CAPTION: f32 = 22.0;

/// Around a frame's picture in its tile, points.
const TILE_MARGIN: f32 = 10.0;

/// The sheet's tiles' long over short side: the median of the
/// frames' (each laid flat), 3:2 until one is shown; at most 2.5 (a
/// panoramic frame shown smaller in the box rather than very flat tiles).
fn tile_aspect(aspects: impl Iterator<Item = f32>) -> f32 {
    let mut a: Vec<f32> = aspects.filter(|a| a.is_finite() && *a > 0.0).map(|a| a.max(1.0 / a)).collect();
    if a.is_empty() {
        return 1.5;
    }
    a.sort_by(f32::total_cmp);
    a[a.len() / 2].min(2.5)
}

/// The filmstrip's frames' height, points: less in a window that is not tall.
fn filmstrip_height(ctx: &egui::Context) -> f32 {
    if ctx.content_rect().height() < TALL { 64.0 } else { 96.0 }
}

/// The height from which a window has room for all, points.
pub(super) const TALL: f32 = 700.0;

/// The sheet's frames, smallest and largest, points.
pub(super) const THUMBS: (f32, f32) = (100.0, 480.0);
/// How much + and - change the frames' size on the sheet.
const THUMB_STEP: f32 = 1.25;

/// The room the actions' icons take in the bar, points.
const ACTIONS: f32 = 220.0;

/// The Show menu: open until a click beside it, each choice is seen on the
/// pictures.
pub(super) fn show_menu(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    let stay = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    egui::containers::menu::MenuButton::new(tr!("Show")).config(stay).ui(ui, body);
}

impl App {
    /// Ctrl+wheel (or a pinch) over the frames, + and - anywhere: larger
    /// or smaller frames; a key always changes how many a row holds
    /// (`fitting`), else nothing would be seen of it.
    fn thumb_keys(&mut self, ui: &egui::Ui, fitting: &dyn Fn(f32) -> usize) {
        let mut key = false;
        let mut factor = if ui.rect_contains_pointer(ui.max_rect()) { ui.input(|i| i.zoom_delta()) } else { 1.0 };
        if self.pressed(ui.ctx(), Act::Larger) {
            (factor, key) = (THUMB_STEP, true);
        } else if self.pressed(ui.ctx(), Act::Smaller) {
            (factor, key) = (1.0 / THUMB_STEP, true);
        }
        if factor != 1.0 {
            let was = fitting(self.thumb);
            loop {
                let last = self.thumb;
                self.thumb = (last * factor).clamp(THUMBS.0, THUMBS.1);
                if !key || self.thumb == last || fitting(self.thumb) != was {
                    break;
                }
            }
        }
    }

    /// Escape or Enter in the frame view: what is in hand put down, else
    /// the tool left, else back to the sheet.
    pub(super) fn step_back(&mut self) {
        self.view.crop.drop_gesture();
        if self.view.picking().is_some() {
            self.end_pick();
        } else if self.view.crop.lines && self.cropping() {
            self.view.crop.put_lines_down();
        } else if self.view.crop.level {
            self.view.crop.level = false;
        } else if self.cropping() {
            self.view.tool = Tool::None;
        } else if self.masking() && self.view.zones.busy() {
            self.put_zone_down();
        } else if self.masking() {
            self.open_masks(false);
        } else if self.retouching() && self.view.retouch.busy() {
            self.put_stroke_down();
        } else if self.retouching() {
            self.open_retouch(false);
        } else if self.strip_shown() {
            self.show_strip(None);
        } else if self.printing() {
            self.open_print(false);
        } else if !self.view.look.scan && (self.view.has(Tool::Ring) || self.view.has(Tool::Compare)) {
            self.view.tool = Tool::None;
        } else {
            self.close_view();
        }
    }

    /// A tool is in hand whose work is the frame's alone, whatever the
    /// settings edit: the crop, the masks, the retouching, the print.
    pub(super) fn on_frame_alone(&self) -> bool {
        self.cropping() || self.masking() || self.retouching() || self.printing()
    }

    /// The crop tool is at work on the frame shown.
    pub(super) fn cropping(&self) -> bool {
        self.view.open && self.view.has(Tool::Crop) && !self.view.look.scan && self.selected.is_some_and(|i| i < self.frames.len())
    }

    /// From the Negative view, back to the positive, where the tools work.
    pub(super) fn show_positive(&mut self) {
        if self.view.look.scan {
            self.view.look = Look::default();
        }
    }

    /// The tool or the pipette in hand put down, its work kept: what the
    /// panel shows from now on is not its own.
    pub(super) fn put_tools_down(&mut self) {
        self.view.put_down_pick();
        if self.on_frame_alone() {
            self.leave_tools();
            self.view.tool = Tool::None;
            self.follow_target();
        }
    }

    /// The crop tool taken up on the active frame, its panel beside it: the
    /// frame view opened on the positive.
    pub(super) fn start_crop(&mut self) {
        if !self.view.open {
            self.open_view();
        }
        self.show_positive();
        self.leave_tools();
        self.view.tool = Tool::Crop;
        (self.task, self.hide_panel) = (super::Task::Settings, false);
        self.follow_target();
    }

    /// `tool` taken up in place of the one in hand, or put down.
    pub(super) fn toggle(&mut self, tool: Tool) {
        // Behind the Negative view, it comes back with the positive.
        let to = if self.view.has(tool) && !self.view.look.scan { Tool::None } else { tool };
        self.show_positive();
        self.leave_tools();
        self.view.tool = to;
    }

    /// The key of Compare: tapped, before and after side by side (`can`: not
    /// in the ring nor the Negative view); held, the frame before alone.
    fn compare_key(&mut self, ctx: &egui::Context, can: bool) -> bool {
        if self.pressed(ctx, Act::Compare) && can {
            self.view.compare_since = Some(std::time::Instant::now());
        }
        let Some(since) = self.view.compare_since else { return false };
        let down = ctx.input(|i| i.focused && i.key_down(egui::Key::A));
        let left = HELD_AFTER.saturating_sub(since.elapsed());
        if down {
            self.view.peek = left.is_zero() && can;
            ctx.request_repaint_after(left);
            return false;
        }
        self.view.compare_since = None;
        can && !std::mem::take(&mut self.view.peek)
    }

    /// The frame that the frame view opens on: the active one, else the
    /// last seen there, else the first.
    pub(super) fn frame_to_open(&self) -> Option<usize> {
        let shown = self.frames_shown();
        self.selected.or(self.view.last.filter(|i| shown.contains(i))).or(shown.first().copied())
    }

    /// The frame view's part of the bar (frame `i`): the previous and next
    /// frames, how it is looked at, fit or 100%, what is shown with it. The
    /// scale asked waits for the picture (`FrameView::scale_to`).
    pub(super) fn frame_view_bar(&mut self, ui: &mut egui::Ui, i: usize) {
        let ctx = ui.ctx().clone();
        // At another step, a frame is large in passing.
        if self.task != super::Task::Settings && ui.button(tr!("All the frames")).on_hover_text(tr!("Back to every frame (Escape)")).clicked() {
            self.close_view();
            return;
        }
        // The arrows are the roll screen's (keys.rs).
        let shown = self.frames_shown();
        let before = shown.iter().rev().find(|&&j| j < i).copied();
        let after = shown.iter().find(|&&j| j > i).copied();
        let mut go = None;
        if ui.add_enabled(before.is_some(), egui::Button::new("‹")).on_hover_text(hint(tr!("Previous frame"), Act::Previous)).clicked() {
            go = before;
        }
        ui.label(tr!("Frame {}", self.frames[i].number));
        if ui.add_enabled(after.is_some(), egui::Button::new("›")).on_hover_text(hint(tr!("Next frame"), Act::Next)).clicked() {
            go = after;
        }
        self.look_switch(ui);
        let scan = self.view.look.scan;
        // Tiles in place of the picture.
        let ring = self.view.has(Tool::Ring) || self.strip_shown();
        // The zoom's keys are the canvas'.
        if ui.add_enabled(!ring || scan, egui::Button::new(tr!("Fit"))).on_hover_text(hint(tr!("The whole image; zoom with the wheel or + -"), Act::ZoomWhole)).clicked() {
            self.view.scale_to = Some(None);
        }
        if ui.add_enabled(!ring || scan, egui::Button::new("100%")).on_hover_text(hint(tr!("One pixel of the image per pixel of the screen"), Act::ZoomToggle)).clicked() {
            self.view.scale_to = Some(Some(1.0 / ctx.pixels_per_point()));
        }
        let clips = !scan && !ring;
        let dusts = clips && self.has_defects(i);
        show_menu(ui, |ui| {
            let mut strip = !self.hide_filmstrip;
            if checkbox(ui, &mut strip, hint(tr!("Filmstrip"), Act::Filmstrip)).on_hover_text(tr!("The roll's frames under this one")).changed() {
                self.hide_filmstrip = !strip;
            }
            let mut on = self.view.clipping;
            let r = ui.add_enabled_ui(clips, |ui| checkbox(ui, &mut on, hint(tr!("Clipping"), Act::Clipping))).inner;
            if r.on_hover_text(tr!("Where the picture is clipped: in red, white in a channel; in blue, black in a channel")).changed() {
                self.show_clipping(on);
            }
            let mut on = self.view.defects.on;
            let r = ui.add_enabled_ui(dusts, |ui| checkbox(ui, &mut on, hint(tr!("Dust"), Act::Defects))).inner;
            let r = r.on_hover_text(tr!("What the infrared cleaning repairs, in magenta: to set its threshold (Cleaning)")).on_disabled_hover_text(tr!("For the positive of a scan with an infrared pass"));
            if r.changed() {
                self.show_defects(on);
            }
            self.backdrop_row(ui);
            ui.separator();
            let compares = self.view.has(Tool::Compare) && !scan;
            if ui.add_enabled(compares, egui::Button::new(tr!("Compare from here"))).on_hover_text(tr!("Compare the next changes with the frame as it is now")).clicked() {
                self.view.before = self.on_screen(i).map(DetailView::plain);
                ui.close();
            }
        });
        // What the sheet does to frames, without going back to it.
        let (all, part) = (self.selection(), self.place() == place::VIEW);
        if ui.available_size_before_wrap().x > ACTIONS {
            ui.separator();
            self.action_icons(ui, &all, part);
        } else {
            self.action_menu(ui, &all, part);
        }
        if clips && self.pressed(&ctx, Act::Clipping) {
            self.show_clipping(!self.view.clipping);
        }
        if dusts && self.pressed(&ctx, Act::Defects) {
            self.show_defects(!self.view.defects.on);
        }
        if let Some(j) = go {
            self.select(j);
        }
    }

    /// How the frame is looked at: the positive, the negative, or before and
    /// after the changes.
    fn look_switch(&mut self, ui: &mut egui::Ui) {
        #[derive(Clone, Copy, PartialEq)]
        enum As {
            Positive,
            Negative,
            Compare,
        }
        let ctx = ui.ctx().clone();
        let was = if self.view.look.scan {
            As::Negative
        } else if self.view.has(Tool::Compare) {
            As::Compare
        } else {
            As::Positive
        };
        // The variants are already side by side.
        let can = was == As::Negative || !self.view.has(Tool::Ring);
        let negative = hint(tr!("The negative as scanned, straightened, and the picture's place"), Act::Negative);
        let about = if self.view.before.is_some() {
            tr!("Before and after: the frame before your changes on the left, as it is now on the right; drag the line between them. Its key held: the frame before alone")
        } else {
            tr!("Before and after, once a setting has changed")
        };
        let about = hint(about, Act::Compare);
        let looks = [
            Segment::new(As::Positive, tr!("Positive")),
            Segment::new(As::Negative, tr!("Negative")).hover(&negative),
            Segment::new(As::Compare, tr!("Before/after")).hover(&about).enabled(can),
        ];
        let mut to = was;
        segmented(ui, &mut to, &looks, false);
        if self.pressed(&ctx, Act::Negative) {
            to = if was == As::Negative { As::Positive } else { As::Negative };
        }
        if self.compare_key(&ctx, can) {
            to = if was == As::Compare { As::Positive } else { As::Compare };
        }
        if to == was {
            return;
        }
        match to {
            As::Negative => {
                self.view.put_down(Tool::Compare);
                self.view.look = Look { scan: true, ..Look::default() };
                self.leave_tools();
            }
            As::Positive => {
                self.show_positive();
                self.view.put_down(Tool::Compare);
            }
            As::Compare => self.toggle(Tool::Compare),
        }
    }

    /// The pictures' background, in the Show menu.
    pub(super) fn backdrop_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(tr!("Background"));
            ui.spacing_mut().item_spacing.x = 0.0;
            backdrop_choice(ui, &mut self.backdrop);
        });
    }

    /// Show where the picture is clipped, or no longer: the render on the
    /// screen is asked again, to be looked over (its steps are kept).
    pub(super) fn show_clipping(&mut self, on: bool) {
        self.view.clipping = on;
        self.say(if on { tr!("clipping: white in red, black in blue") } else { tr!("clipping hidden") }.to_string());
    }

    /// Frame `i`'s preview looked over for what is clipped, if shown.
    fn look_for_clips(&mut self, ctx: &egui::Context, i: usize) {
        let Some(f) = self.frames.get_mut(i).filter(|f| self.view.clipping && f.clips.is_none()) else { return };
        let Some(image) = &f.image else { return };
        f.clips = Some(super::gauges::clips(image).map(|m| ctx.load_texture(format!("clips-{i}"), m, egui::TextureOptions::LINEAR)));
    }

    /// The keys of the crop tool, and what it had in hand let go with it.
    pub(super) fn crop_keys(&mut self, ctx: &egui::Context) {
        if !self.cropping() {
            self.view.crop.put_lines_down();
            self.view.crop.level = false;
            self.view.crop.drop_gesture();
            return;
        }
        if self.pressed(ctx, Act::Lines) {
            self.take_lines(!self.view.crop.lines);
        }
        if self.pressed(ctx, Act::Spiral) {
            self.view.crop.spiral = (self.view.crop.spiral + 1) % 4;
        } else if self.pressed(ctx, Act::Guide) {
            self.view.crop.overlay = self.view.crop.overlay.next();
            self.say(self.view.crop.overlay.name().to_string());
        }
    }

    /// Over the corner of the picture's room, that its render is under way,
    /// once it has lasted: not in the bar, whose rows (and so the picture's
    /// size) it would change, nor a blink at each step of a drag.
    fn rendering_mark(&mut self, ui: &egui::Ui, i: usize, area: egui::Rect) {
        let ctx = ui.ctx();
        if !self.view.asked.is_some_and(|(j, ..)| j == i) && self.detail_wanted(ctx).is_none() {
            self.view.rendering_since = None;
            return;
        }
        let left = RENDERING_AFTER.saturating_sub(self.view.rendering_since.get_or_insert_with(std::time::Instant::now).elapsed());
        if !left.is_zero() {
            ctx.request_repaint_after(left);
            return;
        }
        let at = area.right_top() + egui::vec2(-12.0, 10.0);
        let patch = tag_colored(&ui.painter_at(area), at, egui::Align2::RIGHT_TOP, tr!("rendering").into(), over::TEXT);
        egui::Spinner::new().color(egui::Color32::from_gray(230)).paint_at(ui, egui::Rect::from_center_size(patch.left_center() - egui::vec2(12.0, 0.0), egui::Vec2::splat(14.0)));
    }

    /// The render the frame view needs, if any: the selected frame, on
    /// the roll's newest analysis, reduced to what the zoom shows (`Some`
    /// long edge of the scan) or at full size (None, once the pointer is
    /// released); the whole scan while cropping.
    pub(super) fn detail_wanted(&self, ctx: &egui::Context) -> Option<(usize, Option<usize>, bool)> {
        let i = self.selected.filter(|_| self.view.open && !self.view.look.scan && !self.view.has(Tool::Ring) && self.view.zoom_px > 0.0)?;
        if self.work.analysis.is_none() || self.work.stale.is_some() || self.work.analysed != self.work.generation.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        let f = self.frames.get(i)?;
        f.measured.as_ref()?;
        self.item_of(i)?;
        let (w, h) = f.proxy.as_ref()?.whole().scan;
        let edge = screen_edge(self.view.zoom_px, w.max(h));
        let whole = self.view.has(Tool::Crop);
        let key = (i, self.work.analysed, edge, whole);
        let fine = |d: &DetailView| match (d.edge, edge) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(have), Some(want)) => have >= want,
        };
        // At full size, partial: every tile around what is seen is there.
        let seen = self.view.seen.filter(|_| edge.is_none() && !whole);
        let complete = |d: &DetailView| match (&d.have, seen) {
            (Some(have), Some(seen)) => work::tiles_seen(d.width, d.height, seen, have).is_empty(),
            (Some(_), None) => false,
            (None, _) => true,
        };
        let enough = |d: &DetailView| (d.index, d.generation, d.whole) == (i, self.work.analysed, whole) && fine(d) && complete(d) && (d.clips.is_some() || !self.view.clipping);
        let uploading = self.view.uploading.as_ref().is_some_and(|u| enough(&u.view));
        if self.view.detail.as_ref().is_some_and(enough) || uploading || self.view.failed == Some(key) || self.view.asked == Some(key) {
            return None;
        }
        // Full size waits for the pointer: not at each step of a drag.
        if edge.is_none() && ctx.input(|i| i.pointer.any_down()) {
            return None;
        }
        Some((i, edge, whole))
    }
    /// Ask the render the frame view needs, instead of one still waiting.
    pub(super) fn request_detail(&mut self, ctx: &egui::Context) {
        if !self.view.open && self.view.kept {
            self.work.viewer.forget();
            (self.view.kept, self.view.asked, self.view.before) = (false, None, None);
        }
        let (Some((i, edge, whole)), Some(roll), Ok(res)) = (self.detail_wanted(ctx), &self.work.analysis, &self.resolved) else { return };
        let f = &self.frames[i];
        let (Some(measured), Some(proxy), Some(k)) = (f.measured.clone(), f.proxy.clone(), self.item_of(i)) else { return };
        let frame = self.roll_frames().swap_remove(i);
        let item = Item { index: i, frame, measured, proxy };
        // At full size, the tiles seen, but those there already.
        let seen = self.view.seen.filter(|_| edge.is_none() && !whole);
        let have = self
            .view
            .detail
            .as_ref()
            .filter(|d| (d.index, d.generation, d.edge, d.whole) == (i, self.work.analysed, None, whole) && (d.clips.is_some() || !self.view.clipping))
            .and_then(|d| d.have.clone())
            .unwrap_or_default();
        let request = work::ViewRequest { item, k, roll: roll.clone(), args: res.roll.clone(), generation: self.work.analysed, edge, whole, seen, have };
        self.work.viewer.ask(request);
        self.view.asked = Some((i, self.work.analysed, edge, whole));
        self.view.kept = true;
    }
    pub(super) fn light_table(&mut self, ui: &mut egui::Ui) {
        if self.dir.is_none() {
            self.no_roll(ui);
            return;
        }
        let gap = 10.0;
        let room = ui.available_width();
        // As many frames a row as fit at the size asked, widened to fill it.
        let fitting = |thumb: f32| (((room + gap) / (thumb + gap)).floor() as usize).max(1);
        self.thumb_keys(ui, &fitting);
        // Tiles shaped as the roll's frames, laid flat: a turned frame
        // fits in the same box.
        let aspect = tile_aspect(self.frames.iter().filter_map(|f| f.texture.as_ref()).map(|t| t.aspect_ratio()));
        let width = ((room + gap) / fitting(self.thumb) as f32 - gap).floor();
        let size = egui::vec2(width, (width - 2.0 * TILE_MARGIN) / aspect + 2.0 * TILE_MARGIN);
        // What is known about each frame, under it.
        let captions = self.task == super::Task::Information;
        let caption = egui::vec2(0.0, if captions { CAPTION } else { 0.0 });
        let mut clicked = None;
        let mut zoom = false;
        let mut menu = None;
        let mut visible = Vec::new();
        let reveal = std::mem::take(&mut self.reveal);
        let median = self.focus_median();
        let by = self.recipe_shown().cloned();
        // Under the frames: a click beside them selects none.
        let table = ui.interact(ui.available_rect_before_wrap(), ui.scope_id().with("table"), egui::Sense::click());
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
            ui.horizontal_wrapped(|ui| {
                let mut first_row = None;
                for (k, i) in self.frames_shown().into_iter().enumerate() {
                    let (whole, resp) = ui.allocate_exact_size(size + caption, egui::Sense::click());
                    let rect = egui::Rect::from_min_size(whole.min, size);
                    if captions && ui.is_rect_visible(whole) {
                        self.paint_caption(ui, i, egui::Rect::from_min_max(rect.left_bottom(), whole.max));
                    }
                    // The frames in the first row: the grid's columns.
                    if *first_row.get_or_insert(rect.top()) == rect.top() {
                        self.columns = k + 1;
                    }
                    if ui.is_rect_visible(rect) {
                        visible.push(i);
                    }
                    // The frame the keys moved to, or extended the selection to.
                    if self.reach.or(self.selected) == Some(i) && reveal {
                        resp.scroll_to_me(None);
                    }
                    let (click, action) = self.tile(ui, i, rect, resp.clone(), (median, by.as_ref()));
                    clicked = clicked.or(click);
                    menu = menu.take().or(action);
                    if resp.double_clicked() && ui.input(|i| i.modifiers.is_none()) {
                        zoom = true;
                    }
                }
            });
        });
        self.visible = visible;
        if let Some((i, click)) = clicked {
            self.click(i, click);
        } else if table.clicked() && ui.input(|i| i.modifiers.is_none()) {
            self.select_none();
        }
        if zoom {
            self.open_view();
        }
        self.frame_action(ui.ctx(), menu);
    }

    /// Frame `i`'s tile in `rect` (sheet or filmstrip), its response
    /// `resp`: painted with its marks (`median`: the roll's focus) as recipe
    /// `by` writes it, its hover text and context menu.
    /// The frame clicked, and the menu's action.
    fn tile(&mut self, ui: &egui::Ui, i: usize, rect: egui::Rect, resp: egui::Response, (median, by): (Option<f32>, Option<&Recipe>)) -> (Option<(usize, Click)>, Option<MenuChoice>) {
        let selected = self.is_selected(i);
        ui.painter().rect_filled(rect, look::CORNER, self.backdrop.cell());
        let at = self.paint_tile(ui, i, rect.shrink(TILE_MARGIN), by);
        let f = &self.frames[i];
        // Named for screen readers (and the tests): its scan's file.
        let name = f.path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &name));
        let dusty = self.dusty(i);
        let focus = self.focus_of(i, median);
        let soft = focus.is_some_and(|f| f.1 < super::SOFT);
        paint_frame(ui, rect, f, at, (selected, self.selected == Some(i), resp.hovered()), self.backdrop, !self.set_apart(i).is_empty(), dusty.is_some(), soft);
        // Where the filmstrip has no room for it, the hover text says it.
        let mark = if self.uncounted(i) { Some(tr!("not counted")) } else { self.work.apart.contains_key(&i).then(|| tr!("off the roll")) };
        let room = |text: &str| ui.painter().layout_no_wrap(text.into(), egui::FontId::proportional(look::TEXT), over::TEXT).size().x + NUMBERED < rect.width();
        if let Some(text) = mark.filter(|t| room(t)) {
            tag_colored(ui.painter(), rect.right_top() + egui::vec2(-8.0, 5.0), egui::Align2::RIGHT_TOP, text.into(), over::TEXT);
        }
        if self.rejected(i) {
            // Inside the selection's ring.
            ui.painter().rect_filled(rect.shrink(4.0), look::CORNER, over::REJECTED);
            tag_colored(ui.painter(), rect.center(), egui::Align2::CENTER_CENTER, tr!("rejected").into(), over::TEXT);
        }
        let mut hover = match dusty {
            Some(d) => tr!("{}\ndust: {}", f.path.display(), super::dust(d)),
            None => f.path.display().to_string(),
        };
        if let Some(focus) = focus {
            hover.push('\n');
            hover.push_str(&super::focus_text(focus));
        }
        if let Some(own) = self.apart_text(i) {
            hover.push('\n');
            hover.push_str(&tr!("Own settings: {}", own));
        }
        for more in self.apart_words(i).into_iter().chain(self.uncounted(i).then(|| tr!("left out of the roll's analysis").to_string())) {
            hover.push('\n');
            hover.push_str(&more);
        }
        let resp = resp.on_hover_text(hover);
        let clicked = Click::of(ui, &resp).map(|c| (i, c));
        let mut menu = None;
        resp.context_menu(|ui| {
            // Asked for the menu open alone: it looks at the files' paths.
            let of = if selected { self.selection() } else { vec![i] };
            let written = self.not_rejected(of.iter().copied()).len();
            let state = MenuState { count: of.len(), busy: self.files_busy(), can_export: written > 0 && self.can_export(), rejected: written == 0, large: self.view.open, apart: !self.off_the_roll(&of).is_empty(), uncounted: of.iter().all(|&i| self.uncounted(i)) };
            let marks = |ui: &mut egui::Ui| self.mark_menus(ui, i).map(|(m, v)| FrameAction::Give(m, v));
            if let Some(action) = frame_menu(ui, state, marks) {
                menu = Some((i, action));
            }
        });
        (clicked, menu)
    }

    /// Frame `i`'s dirt when it is too dusty: to clean and scan again.
    pub(super) fn dusty(&self, i: usize) -> Option<plenka_roll::convert::Dirt> {
        self.frames[i].dirt.filter(|d| self.resolved.as_ref().is_ok_and(|r| d.too_much(&r.roll)))
    }

    /// Do what a frame's context menu chose, to every frame selected with
    /// it (the settings copied are its own).
    fn frame_action(&mut self, ctx: &egui::Context, menu: Option<MenuChoice>) {
        let Some((i, action)) = menu else { return };
        if !self.is_selected(i) {
            self.select(i);
        }
        let all = self.selection();
        match action {
            FrameAction::Open => {
                self.make_active(i);
                self.open_view();
            }
            FrameAction::TurnLeft => self.turn_frames(&all, -1),
            FrameAction::TurnRight => self.turn_frames(&all, 1),
            FrameAction::Mirror => self.mirror_frames(&all),
            FrameAction::Copy => self.copy_frame(ctx, i),
            // The system's clipboard, read in the next frame.
            FrameAction::Paste => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            FrameAction::Reset => self.reset_frames(&all),
            FrameAction::Reject => self.reject_frames(&all),
            FrameAction::Count => self.count_frames(&all),
            FrameAction::ToRoll(look) => self.bring_to_roll(&all, look),
            FrameAction::SelectAll => self.select_all(),
            FrameAction::Give(mark, v) => self.give_frames(mark, &all, v.as_deref()),
            FrameAction::Export => self.ask_export_selection(ctx),
            FrameAction::Renumber => self.ask_renumber(),
            FrameAction::Delete => self.delete = all,
        }
    }

    /// The roll's frames in a row under the frame view, as in a film
    /// strip: a click shows another frame, the selected one kept in view.
    pub(super) fn filmstrip(&mut self, ui: &mut egui::Ui) {
        let aspect = tile_aspect(self.frames.iter().filter_map(|f| f.texture.as_ref()).map(|t| t.aspect_ratio()));
        let height = filmstrip_height(ui.ctx());
        let size = egui::vec2((height - 2.0 * TILE_MARGIN) * aspect + 2.0 * TILE_MARGIN, height);
        let reveal = std::mem::take(&mut self.reveal) || self.strip_shown != self.selected;
        self.strip_shown = self.selected;
        let median = self.focus_median();
        let by = self.recipe_shown().cloned();
        let (mut clicked, mut menu, mut visible) = (None, None, Vec::new());
        ui.add_space(look::TIGHT);
        egui::ScrollArea::horizontal().id_salt("filmstrip").show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.horizontal(|ui| {
                for i in self.frames_shown() {
                    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                    if ui.is_rect_visible(rect) {
                        visible.push(i);
                    }
                    if self.selected == Some(i) && reveal {
                        resp.scroll_to_me(Some(egui::Align::Center));
                    }
                    let (click, action) = self.tile(ui, i, rect, resp, (median, by.as_ref()));
                    clicked = clicked.or(click);
                    menu = menu.take().or(action);
                }
            });
        });
        self.visible = visible;
        if let Some((i, click)) = clicked {
            self.click(i, click);
        }
        self.frame_action(ui.ctx(), menu);
    }
    /// The selected frame large, whole; the settings then edit it.
    pub(super) fn open_view(&mut self) {
        self.view.open = true;
        // Timed until its render shows, on the analysis there is.
        let generation = self.work.generation.load(std::sync::atomic::Ordering::Relaxed);
        self.work.waiting = Some(super::messages::Waiting { previews: true, ..super::messages::Waiting::now(Some(generation)) });
        self.view.look = Look::default();
        self.follow_target();
    }
    /// Back to the sheet; no frame selected if the pipette was picking for the
    /// roll: its settings again.
    pub(super) fn close_view(&mut self) {
        let of_roll = self.picks_for_the_roll();
        self.view.open = false;
        self.view.last = self.selected;
        if of_roll {
            self.view.put_down_pick();
            self.select_none();
        }
        self.leave_tools();
        self.follow_target();
    }
    /// What the frame view shows of frame `i`: its render, unless the
    /// preview is newer (it comes first after a change); while cropping,
    /// only the render of the whole scan.
    pub(super) fn on_screen(&self, i: usize) -> Option<DetailView> {
        self.on_screen_as(i, self.view.has(Tool::Crop))
    }
    /// What the frame view shows of frame `i` cut to its picture, or of
    /// its whole scan (`whole`).
    fn on_screen_as(&self, i: usize, whole: bool) -> Option<DetailView> {
        let f = self.frames.get(i)?;
        if let Some(d) = self.view.detail.as_ref().filter(|d| d.index == i && d.whole == whole && (whole || d.generation >= f.shown || f.texture.is_none())) {
            return Some(if self.view.clipping { d.clone() } else { d.clone().plain() });
        }
        if whole {
            return None;
        }
        let t = f.texture.as_ref()?;
        let [w, h] = t.resolution();
        let at = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32));
        Some(DetailView { index: i, generation: f.shown, edge: Some(w.max(h)), whole: false, span: f.span, width: w, height: h, orient: f.orient, levels: vec![vec![(at, t.clone())]], clips: f.clips.as_ref().filter(|_| self.view.clipping).map(|c| vec![c.iter().map(|c| (at, c.clone())).collect()]), have: None, under: None })
    }
    /// Keep what the frame view shows as the frame before the changes,
    /// unless it keeps one already.
    pub(super) fn keep_before(&mut self) {
        let Some(i) = self.selected.filter(|_| self.view.open && !self.view.before.as_ref().is_some_and(|b| Some(b.index) == self.selected)) else { return };
        // The picture, not the whole scan being cropped.
        self.view.before = self.on_screen_as(i, false).map(DetailView::plain);
    }
    /// The ring's row under the frame view's bar: color or tone, and the
    /// step a click moves.
    fn ring_bar(&mut self, ui: &mut egui::Ui) {
        use super::ring::Mode;
        let bw = self.is_bw();
        let mode = self.ring_mode();
        let prints = self.ring_prints();
        ui.horizontal(|ui| {
            let ring = &mut self.view.ring;
            if bw {
                // No balance to vary: the mode chosen on color is kept.
                ui.label(tr!("Tone")).on_hover_text(tr!("Eight variants of exposure and contrast"));
            } else {
                ui.selectable_value(&mut ring.mode, Mode::Color, tr!("Color")).on_hover_text(tr!("Six variants of color balance"));
                ui.selectable_value(&mut ring.mode, Mode::Tone, tr!("Tone")).on_hover_text(tr!("Eight variants of exposure and contrast"));
            }
            ui.separator();
            if prints {
                self.stops_switch(ui);
                if self.stops.on {
                    ui.label(tr!("step"));
                    self.stop_steps(ui);
                    ui.weak(tr!("and half a grade, the highlights held"));
                    return;
                }
            }
            let ring = &mut self.view.ring;
            ui.label(tr!("step"));
            let (step, steps, hint) = match mode {
                Mode::Color => (&mut ring.step, super::ring::STEPS, tr!("Stops of color a click moves")),
                Mode::Tone => (&mut ring.tone_step, super::ring::TONE_STEPS, tr!("Stops of exposure, and as much contrast, a click moves")),
            };
            for s in steps {
                ui.selectable_value(step, s, format!("{s}")).on_hover_text(hint);
            }
        });
    }

    /// One frame, large: the positive at full size (the preview until it
    /// is rendered) or the scan with the picture's place.
    pub(super) fn frame_view(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.selected.filter(|&i| i < self.frames.len()) else {
            self.close_view();
            return;
        };
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        if !self.front && !ctx.egui_wants_keyboard_input() && ctx.input(|inp| inp.key_pressed(egui::Key::Escape)) {
            self.step_back();
            if !self.view.open {
                return;
            }
        }
        let scale_to = self.view.scale_to.take();
        if self.view.look.scan && self.view.picking().is_some() {
            self.view.tool = Tool::None;
        }
        if !self.view.look.scan && self.view.has(Tool::Ring) {
            self.ring_bar(ui);
        }
        self.keep_center(i);
        if self.view.look.scan {
            self.scan_view(ui, i, scale_to);
            return;
        }
        if self.view.has(Tool::Ring) {
            self.ring_view(ui, i);
            return;
        }
        if self.strip_shown() {
            self.strip_view(ui, i);
            return;
        }
        self.look_for_clips(&ctx, i);
        let Some(now) = self.on_screen(i) else {
            // Nothing to draw yet (the whole scan being cropped, asked
            // before the view ever drew): the zoom that fits it in the room,
            // which the render is asked at; the canvas sets it once drawn.
            if self.view.zoom_px <= 0.0
                && let Some((w, h)) = self.frames.get(i).and_then(|f| f.proxy.as_ref()).map(|p| p.whole().scan)
            {
                let room = ui.available_size();
                self.view.zoom_px = (room.x / w.max(1) as f32).min(room.y / h.max(1) as f32).max(0.0) * ppp;
            }
            ui.centered_and_justified(|ui| ui.spinner());
            return;
        };
        // The picture's own size, whatever render shows it: it stays still
        // when one replaces another.
        let size = now.span.full;
        let zones = self.zones_shown(i, now.orient);
        let strokes = self.strokes_shown(i, now.orient);
        // Dots painted quickly are not a double click.
        self.view.look.zoom.keep_clicks = strokes.is_some() || zones.as_ref().is_some_and(|z| z.painting());
        if self.view.has(Tool::Crop) {
            let paint = |painter: &egui::Painter, img: egui::Rect, scale: f32, bend: &Bend| paint_detail(painter, &now, now.orient, img.center(), scale, ppp, Some(bend));
            let (area, scale) = self.crop_canvas(ui, i, now.orient, size, scale_to, &paint);
            self.rendering_mark(ui, i, area);
            self.view.zoom_px = scale * ppp;
            return;
        }
        let dress = self.border_shown(i, size);
        let peek = self.view.peek;
        let before = self.view.before.clone().filter(|b| (self.view.has(Tool::Compare) || peek) && b.index == i);
        // The split's place on the screen: across the part of the image seen.
        let room = ui.available_rect_before_wrap();
        let split_x = |img: egui::Rect, split: f32| {
            let seen = img.intersect(room);
            seen.min.x + split * seen.width()
        };
        let split = self.view.split;
        let on_split = |p: egui::Pos2, img: egui::Rect| before.is_some() && !peek && (p.x - split_x(img, split)).abs() <= SPLIT_GRAB;
        let grabs = |p: egui::Pos2, img: egui::Rect, _| on_split(p, img) || (strokes.is_some() && img.contains(p)) || zones.as_ref().is_some_and(|z| z.grabs(p, img));
        // With its border, the whole is what is fitted and moved.
        let inside = |out: egui::Rect, scale: f32| dress.as_ref().map_or(out, |d| egui::Rect::from_min_size(out.min + d.picture.min.to_vec2() * scale, size * scale));
        let (area, out, scale, resp) = canvas(ui, &mut self.view.look.zoom, dress.as_ref().map_or(size, |d| d.size), scale_to, (ui.visuals().panel_fill, Some(self.backdrop.color())), &|p, out, scale| grabs(p, inside(out, scale), scale));
        let img = inside(out, scale);
        self.view.zoom_px = scale * ppp;
        #[cfg(test)]
        {
            self.view.on_screen_at = Some(img);
        }
        // What is seen, in pixels of the full size.
        let shown = img.intersect(area);
        let px = |p: egui::Pos2| (p - img.min) / scale;
        self.view.seen = (shown.width() > 0.0 && shown.height() > 0.0).then(|| {
            let (a, b) = (px(shown.min), px(shown.max));
            [a.x, a.y, b.x, b.y]
        });
        if resp.drag_started() {
            let from = ctx.input(|inp| inp.pointer.press_origin());
            self.view.splitting = from.is_some_and(|p| on_split(p, img));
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
        if let Some(d) = &dress {
            d.paint(&painter, out, scale);
        }
        match &before {
            Some(b) if peek => {
                paint_detail(&painter, b, now.orient, img.center(), scale, ppp, None);
                tag(&painter, area.center_top() + egui::vec2(0.0, 8.0), egui::Align2::CENTER_TOP, tr!("before"));
            }
            Some(b) => {
                let x = split_x(img, self.view.split);
                let left = painter.with_clip_rect(area.intersect(egui::Rect::everything_left_of(x)));
                let right = painter.with_clip_rect(area.intersect(egui::Rect::everything_right_of(x)));
                paint_detail(&left, b, now.orient, img.center(), scale, ppp, None);
                paint_detail(&right, &now, now.orient, img.center(), scale, ppp, None);
                let (top, bottom) = (seen.min.y.max(area.min.y), seen.max.y.min(area.max.y));
                let near = resp.hover_pos().is_some_and(|p| (p.x - x).abs() <= SPLIT_GRAB);
                if near || self.view.splitting {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                painter.line_segment([egui::pos2(x, top), egui::pos2(x, bottom)], egui::Stroke::new(1.5, egui::Color32::from_gray(235)));
                painter.circle(egui::pos2(x, (top + bottom) / 2.0), 6.0, egui::Color32::from_gray(235), egui::Stroke::new(1.0, egui::Color32::from_gray(40)));
                self.paint_signature(&right, i, (dress.as_ref().map(|d| (d, out)), img), size);
                tag(&left, egui::pos2(x - 8.0, top + 8.0), egui::Align2::RIGHT_TOP, tr!("before"));
                tag(&right, egui::pos2(x + 8.0, top + 8.0), egui::Align2::LEFT_TOP, tr!("after"));
            }
            None => {
                paint_detail(&painter, &now, now.orient, img.center(), scale, ppp, None);
                self.paint_signature(&painter, i, (dress.as_ref().map(|d| (d, out)), img), size);
                if self.view.has(Tool::Compare) || peek {
                    tag(&painter, area.center_top() + egui::vec2(0.0, 8.0), egui::Align2::CENTER_TOP, tr!("no change yet: before and after once a setting changes"));
                }
            }
        }
        if let Some(d) = self.defects_shown(&ctx, i).filter(|_| !peek) {
            paint_detail(&painter, &d, now.orient, img.center(), scale, ppp, None);
        }
        if let Some(zones) = zones.filter(|_| !peek) {
            self.edit_zones(ui, i, zones, &resp, &painter, img);
        }
        if let Some(strokes) = strokes.filter(|_| !peek) {
            self.edit_strokes(ui, i, strokes, &resp, &painter, img);
        }
        if self.rejected(i) && !peek {
            tag(&painter, seen.left_top() + egui::vec2(8.0, 8.0), egui::Align2::LEFT_TOP, tr!("rejected: left out of the export"));
        }
        if let Some(pick) = self.view.picking() {
            let text = match pick.aim {
                Aim::Black => tr!("Click what should be black (Escape: cancel)"),
                Aim::White => tr!("Click what should be white (Escape: cancel)"),
                Aim::Gray => tr!("Click what should be gray, neither black nor white (Escape: cancel)"),
            };
            tag(&painter, area.center_top() + egui::vec2(0.0, 8.0), egui::Align2::CENTER_TOP, text);
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            if let Some(p) = resp.interact_pointer_pos().filter(|p| resp.clicked() && img.contains(*p)) {
                let at = ((p.x - img.min.x) / img.width(), (p.y - img.min.y) / img.height());
                if self.pick_at(i, now.orient, at, pick) {
                    self.end_pick();
                }
            }
        }
        // Nothing moves for it: in its corner, there while the pointer is
        // on the picture.
        if let Some(p) = resp.hover_pos().filter(|p| img.contains(*p) && !peek)
            && let Some(text) = self.readout(i, now.orient, ((p.x - img.min.x) / img.width(), (p.y - img.min.y) / img.height()))
        {
            corner_label(&painter, area, egui::Align2::LEFT_BOTTOM, text);
        }
        zoom_label(&painter, area, scale);
        self.rendering_mark(ui, i, area);
    }

    /// The pipette taken up to set what `aim` says of the roll or of frame
    /// `frame`: the frame view opened on the positive
    /// (the selected frame, else the first).
    pub(super) fn start_pick(&mut self, aim: Aim, frame: Option<u32>) {
        if let Some(i) = self.frame_to_open().filter(|_| self.selected.is_none()) {
            self.select(i);
        }
        if !self.view.open {
            (self.view.open, self.view.look) = (true, Look::default());
        }
        self.view.look.scan = false;
        self.leave_tools();
        self.view.tool = Tool::Pick(Pick { aim, frame });
        self.follow_target();
    }

    /// The pipette in hand picks for the whole roll: a frame is large for the
    /// time of a click, the step is still the sheet's.
    pub(super) fn picks_for_the_roll(&self) -> bool {
        self.view.open && self.view.picking().is_some_and(|p| p.frame.is_none())
    }

    /// The pipette put down; the sheet again if it picked for the roll.
    pub(super) fn end_pick(&mut self) {
        if self.picks_for_the_roll() {
            self.close_view();
        } else {
            self.view.put_down_pick();
        }
    }

    /// The pipette clicked on frame `i` at `at` (fractions of the positive
    /// shown, turned by `orient`): the point set to the densities there, or
    /// the balance to what makes it gray; whether it was.
    pub(super) fn pick_at(&mut self, i: usize, orient: work::Orient, at: (f32, f32), pick: Pick) -> bool {
        let (key, number) = (pick.aim.key(), self.frames[i].number);
        if pick.aim == Aim::Gray {
            // A frame with a balance of its own would not show the roll's.
            let own = pick.frame.is_some() || self.settings.frames.get(&number).is_some_and(|t| t.contains_key(key));
            let Some(b) = self.gray_at(i, orient, at, !own) else {
                self.say(tr!("too dark or too colored there to be made gray").to_string());
                return false;
            };
            let b = b.map(|v| (v * 100.0).round() / 100.0 + 0.0);
            self.say(tr!("balance: {}", super::ring::balance_text(b)));
            self.picked(i, key, own, super::settings_panel::point_value(&b));
            return true;
        }
        let Some(d) = self.densities_at(i, orient, at, pick.frame.is_none()) else { return false };
        self.picked(i, key, pick.frame.is_some(), super::settings_panel::point_value(&d));
        true
    }

    /// `key` set to the `value` picked on frame `i`: its `own`, or the
    /// roll's.
    fn picked(&mut self, i: usize, key: &str, own: bool, value: toml::Value) {
        let number = self.frames[i].number;
        self.log.push(format!("{key} picked on frame {number}: {}", value.as_str().unwrap_or_default()));
        let before = self.settings.frames.get(&number).cloned().unwrap_or_default();
        // For the frame clicked: another may have come since the pick began.
        self.set(own.then_some(number), key, Some(value));
        let changed = if own { self.spread(i, &before, Some(key)) } else { work::Which::All };
        self.setting_changed_in(key, changed);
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
        if self.view.scan_texture.as_ref().is_none_or(|(j, of, _)| *j != i || of.as_ptr() != std::sync::Arc::as_ptr(&proxy)) {
            let image = scan_image(whole.planes, whole.width, whole.height);
            self.view.scan_texture = Some((i, std::sync::Arc::downgrade(&proxy), ui.ctx().load_texture("scan", image, egui::TextureOptions::LINEAR)));
        }
        let size = egui::vec2(whole.scan.0 as f32, whole.scan.1 as f32);
        let texture = self.view.scan_texture.as_ref().expect("made above").2.clone();
        let paint = |painter: &egui::Painter, img: egui::Rect, bend: &Bend| super::crop::paint_bent(painter, texture.id(), img, &|p| p, Some(bend));
        self.crop_shown(ui, i, size, scale_to, &paint);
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

/// Paint over frame `f` of the sheet in `rect`, its preview painted at
/// `picture` (a spinner while it comes): its number with a dot when it has settings of its own
/// (`own`) and its own rotation, the `dusty` and `soft` marks.
#[allow(clippy::too_many_arguments)]
fn paint_frame(ui: &egui::Ui, rect: egui::Rect, f: &super::Frame, picture: Option<egui::Rect>, (selected, active, hovered): (bool, bool, bool), backdrop: Backdrop, apart: bool, dusty: bool, soft: bool) {
    let painter = ui.painter().clone();
    if let Some(at) = picture {
        if f.shown == 0 {
            // On its own analysis until the roll's is ready.
            painter.rect_filled(at, 0.0, egui::Color32::from_black_alpha(90));
        }
    } else if f.error.is_some() {
        tag_colored(&painter, rect.center(), egui::Align2::CENTER_CENTER, tr!("failed").into(), over::ERROR);
    } else if f.stopped {
        painter.text(rect.center(), egui::Align2::CENTER_CENTER, tr!("not measured"), egui::FontId::proportional(look::TEXT), backdrop.text());
    } else {
        egui::Spinner::new().color(backdrop.text()).paint_at(ui, egui::Rect::from_center_size(rect.center(), egui::vec2(24.0, 24.0)));
    }
    if selected {
        // The active frame's edge thicker than those selected with it.
        // Dark on both sides: seen on any background, in both themes.
        let width = if active { 3.0 } else { 1.5 };
        painter.rect_stroke(rect.expand(1.0), look::CORNER, egui::Stroke::new(width + 2.0, over::EDGE), egui::StrokeKind::Inside);
        painter.rect_stroke(rect, look::CORNER, egui::Stroke::new(width, over::RING), egui::StrokeKind::Inside);
    } else if hovered {
        // Outside the cell: what surrounds the picture does not change.
        painter.rect_stroke(rect, look::CORNER, egui::Stroke::new(1.5, ui.visuals().text_color()), egui::StrokeKind::Outside);
    }
    // The frame's number; sliders when its settings set it apart, quieter
    // than what it may need.
    let warn = over::WARN;
    let number = tag_colored(&painter, rect.left_top() + egui::vec2(8.0, 5.0), egui::Align2::LEFT_TOP, f.number.to_string(), over::TEXT);
    if apart {
        let at = egui::Rect::from_min_size(number.right_top() + egui::vec2(look::TIGHT, 0.0), egui::vec2(icons::SIZE, number.height()));
        painter.rect_filled(at, look::CORNER, over::PATCH);
        icons::paint(&painter, Icon::Sliders, at, over::TEXT, over::PATCH);
    }
    if dusty {
        tag_colored(&painter, rect.left_bottom() + egui::vec2(8.0, -5.0), egui::Align2::LEFT_BOTTOM, tr!("dusty").into(), warn);
    }
    if soft {
        tag_colored(&painter, rect.right_bottom() + egui::vec2(-8.0, -5.0), egui::Align2::RIGHT_BOTTOM, tr!("maybe soft").into(), warn);
    }
}

/// What a frame's context menu depends on: how many frames it acts on,
/// whether the files are in use (no deleting), whether an export can start.
#[derive(Clone, Copy)]
struct MenuState {
    count: usize,
    busy: bool,
    can_export: bool,
    /// All of them.
    rejected: bool,
    /// The frame view is open: nothing to open.
    large: bool,
    /// Some keep an analysis the roll has left behind.
    apart: bool,
    /// All of them are left out of the roll's analysis.
    uncounted: bool,
}

/// A frame's context menu (sheet, filmstrip), `marks` its signature's
/// and its border's: the action chosen.
fn frame_menu(ui: &mut egui::Ui, MenuState { count, busy, can_export, rejected, large, apart, uncounted }: MenuState, marks: impl FnOnce(&mut egui::Ui) -> Option<FrameAction>) -> Option<FrameAction> {
    if count > 1 {
        ui.weak(tr!("{} frames selected", count));
    }
    if !large {
        if ui.add(egui::Button::new(tr!("Frame view")).shortcut_text(keys_of(Act::OpenFrame))).clicked() {
            ui.close();
            return Some(FrameAction::Open);
        }
        ui.separator();
    }
    let items = [
        (FrameAction::TurnLeft, tr!("Turn left"), keys_of(Act::TurnLeft)),
        (FrameAction::TurnRight, tr!("Turn right"), keys_of(Act::TurnRight)),
        (FrameAction::Mirror, tr!("Mirror"), keys_of(Act::Mirror)),
        (FrameAction::Copy, tr!("Copy settings"), "Ctrl+C".to_string()),
        (FrameAction::Paste, tr!("Paste settings"), "Ctrl+V".to_string()),
        (FrameAction::Reset, tr!("Reset frame settings"), keys_of(Act::ResetFrames)),
        (FrameAction::Reject, if rejected { tr!("No longer rejected") } else { tr!("Reject") }, keys_of(Act::Reject)),
        (FrameAction::Count, if uncounted { tr!("Count in the roll again") } else { tr!("Leave out of the roll's analysis") }, String::new()),
        (FrameAction::SelectAll, tr!("Select all"), keys_of(Act::SelectAll)),
    ];
    for (action, text, keys) in items {
        // Beside what else ties the frame to the roll.
        if apart && matches!(action, FrameAction::Count) {
            let chosen = ui.menu_button(tr!("Bring to the roll as it is now"), super::App::to_roll_menu).inner.flatten();
            if let Some(look) = chosen {
                ui.close();
                return Some(FrameAction::ToRoll(look));
            }
        }
        if ui.add(egui::Button::new(text).shortcut_text(keys)).clicked() {
            ui.close();
            return Some(action);
        }
    }
    ui.separator();
    let given = marks(ui);
    if given.is_some() {
        ui.close();
        return given;
    }
    ui.separator();
    let export = if count > 1 { tr!("Export {} frames", count) } else { tr!("Export this frame").to_string() };
    if ui.add_enabled(can_export, egui::Button::new(export)).on_hover_text(super::export::part_hint()).clicked() {
        ui.close();
        return Some(FrameAction::Export);
    }
    if ui.add_enabled(!busy, egui::Button::new(tr!("Renumber…"))).on_disabled_hover_text(tr!("Not while frames are measured, exported, scanned or protected")).clicked() {
        ui.close();
        return Some(FrameAction::Renumber);
    }
    let delete = if count > 1 { tr!("Delete {} frames…", count) } else { tr!("Delete frame…").to_string() };
    if ui.add_enabled(!busy, egui::Button::new(delete).shortcut_text(keys_of(Act::DeleteFrames))).on_disabled_hover_text(tr!("Not while frames are measured, exported, scanned or protected")).clicked() {
        ui.close();
        return Some(FrameAction::Delete);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{over, tile_aspect, Backdrop};
    use crate::look::{contrast, laid};
    use eframe::egui::Color32;

    /// What a frame's cell says is read on every background, its tags on
    /// any picture; the ring is seen by its amber or its dark edges.
    #[test]
    fn the_frames_marks_are_seen_on_every_background() {
        for b in Backdrop::ALL {
            let cell = b.cell();
            assert!(contrast(b.text(), cell) >= 4.5, "{b:?}: {:.2}", contrast(b.text(), cell));
            assert!(contrast(over::RING, cell).max(contrast(over::EDGE, cell)) >= 3.0, "{b:?}");
        }
        assert!(contrast(over::RING, over::EDGE) >= 3.0);
        for picture in [0, 119, 255].map(Color32::from_gray) {
            let patch = laid(over::PATCH, picture);
            for text in [over::TEXT, over::WARN, over::ERROR] {
                assert!(contrast(text, patch) >= 4.5, "{text:?} on {picture:?}: {:.2}", contrast(text, patch));
            }
        }
    }

    #[test]
    fn tiles_take_the_frames_usual_shape() {
        assert_eq!(tile_aspect(std::iter::empty()), 1.5);
        // Turned frames count laid flat; the median wins over one odd frame.
        assert_eq!(tile_aspect([1.5, 1.0 / 1.5, 1.5, 1.0].into_iter()), 1.5);
        assert_eq!(tile_aspect([1.0, 1.0, 3.0].into_iter()), 1.0);
        assert_eq!(tile_aspect([3.5].into_iter()), 2.5);
    }
}
