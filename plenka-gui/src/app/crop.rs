// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Cropping, the same in the Negative view and on the positive (K): the
//! picture's outline dragged, held to the frame's `--ratio`, with the
//! thirds over it; and the crop bar (the ratio, the roll's or the frame's
//! own, Turn, Reset crop). The picture is kept and written in mm of the
//! straightened scan (`--picture`), shown turned and mirrored as the view
//! draws the frame ([`Orient`]).

use super::App;
use crate::i18n::tr;
use crate::rects::{canvas, zoom_label, Editor, Placed};
use crate::work::Orient;
use eframe::egui;
use plenka_roll::settings::{self, AreaMm, Ratio};

/// The smallest picture set by hand, mm.
const MIN_PICTURE_MM: f64 = 5.0;

/// Common ratios, long side to short, offered besides the film formats.
pub(super) const RATIOS: &[&str] = &["3:2", "4:3", "5:4", "1:1", "16:9", "2:1"];

/// The outline's color.
const AMBER: egui::Color32 = egui::Color32::from_rgb(255, 200, 40);

/// The picture's outline being dragged, and the crop bar's state.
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
}

impl Default for CropTool {
    fn default() -> CropTool {
        CropTool { editor: Editor::new(false, MIN_PICTURE_MM), editing: None, custom: None, focus_custom: false, on_screen: None }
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
    let (w, h) = (w * s, h * s);
    let (cx, cy) = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    ((cx - w / 2.0).clamp(0.0, wmm - w), (cy - h / 2.0).clamp(0.0, hmm - h), w, h)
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
        self.editor.dragging()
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

    /// The outline `r` over the image, the rest darkened, the thirds in
    /// it; its size and proportion under it.
    fn paint(&mut self, painter: &egui::Painter, at: &Placed, r: &AreaMm, by_hand: bool) {
        let p = at.on_screen(r);
        let img = at.img;
        let shade = egui::Color32::from_black_alpha(140);
        painter.rect_filled(egui::Rect::from_min_max(img.min, egui::pos2(img.max.x, p.min.y)), 0.0, shade);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(img.min.x, p.max.y), img.max), 0.0, shade);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(img.min.x, p.min.y), egui::pos2(p.min.x, p.max.y)), 0.0, shade);
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(p.max.x, p.min.y), egui::pos2(img.max.x, p.max.y)), 0.0, shade);
        let thirds = egui::Stroke::new(1.0, egui::Color32::from_white_alpha(if self.dragging() { 150 } else { 70 }));
        for k in [1.0, 2.0] {
            let (x, y) = (p.min.x + p.width() * k / 3.0, p.min.y + p.height() * k / 3.0);
            painter.line_segment([egui::pos2(x, p.min.y), egui::pos2(x, p.max.y)], thirds);
            painter.line_segment([egui::pos2(p.min.x, y), egui::pos2(p.max.x, y)], thirds);
        }
        painter.rect_stroke(p, 0.0, egui::Stroke::new(1.5, AMBER), egui::StrokeKind::Outside);
        let size = format!("{:.1} x {:.1}", r.2, r.3);
        let text = if by_hand || self.dragging() {
            tr!("picture {} mm: set by hand", size)
        } else {
            tr!("picture {} mm: drag its edges to set it by hand", size)
        };
        let text = format!("{text}, {}", proportion(r.2, r.3));
        // Under the outline where there is room, else inside it (the picture
        // fit to the view reaches its bottom), on a tag's ground.
        let room = painter.clip_rect().bottom() - p.bottom() > 24.0;
        let (at, align) = if room { (p.left_bottom() + egui::vec2(0.0, 6.0), egui::Align2::LEFT_TOP) } else { (p.left_bottom() + egui::vec2(6.0, -6.0), egui::Align2::LEFT_BOTTOM) };
        super::views::tag(painter, at, align, &text);
        self.on_screen = Some(p);
    }
}

/// What the crop tool needs of a frame: its picture (mm of the
/// straightened scan; None before it is measured), the scan's size in mm,
/// the ratio it is held to, whether the picture was set by hand.
pub(super) struct CropState {
    picture: Option<AreaMm>,
    pub(super) scan: (f64, f64),
    ratio: Option<f64>,
    by_hand: bool,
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
        let picture = match (&self.work.analysis, &f.measured) {
            (Some(an), Some(m)) => Some(proxy.picture(fa, an, m).map_or((0.0, 0.0, scan.0, scan.1), |r| (mm(r.x), mm(r.y), mm(r.width), mm(r.height)))),
            _ => None,
        };
        Some(CropState { picture, scan, ratio: fa.ratio.value(), by_hand: fa.picture.is_some() })
    }

    /// Frame `i` drawn by `paint` (given the image's place on the screen
    /// and its scale) on a canvas of `size` pixels, shown turned by `o`,
    /// with its picture's outline to drag. The room and the scale.
    pub(super) fn crop_canvas(&mut self, ui: &mut egui::Ui, i: usize, o: Orient, size: egui::Vec2, scale_to: Option<Option<f32>>, paint: &dyn Fn(&egui::Painter, egui::Rect, f32)) -> (egui::Rect, f32) {
        let Some(st) = self.crop_state(i) else {
            ui.centered_and_justified(|ui| ui.spinner());
            return (egui::Rect::NOTHING, 1.0);
        };
        let shown_mm = shown_size(o, st.scan);
        let mut rects: Vec<AreaMm> = st.picture.map(|p| vec![to_shown(self.view.crop.picture(i, p), o, st.scan)]).unwrap_or_default();
        let (area, img, scale, resp) = {
            let grabs = |p, img, _| Placed { img, size_mm: shown_mm }.hit(p, &rects).is_some();
            canvas(ui, &mut self.view.look.zoom, size, scale_to, &grabs)
        };
        let at = Placed { img, size_mm: shown_mm };
        if let Some(&first) = rects.first() {
            self.view.crop.hold_to(st.ratio, first);
        }
        if !rects.is_empty()
            && let Some(r) = self.view.crop.edit(ui, &resp, &at, i, (o, st.scan), &mut rects)
        {
            let n = self.frames[i].number;
            self.set(Some(n), "picture", Some(toml::Value::String(format!("{:.2},{:.2},{:.2},{:.2}", r.0, r.1, r.2, r.3))));
            // Shown at once; the frame measured again once released.
            self.changed(Some(i));
            self.setting_changed("picture", Some(i));
        }
        let painter = ui.painter_at(area);
        paint(&painter, img, scale);
        self.view.crop.on_screen = None;
        if let Some(r) = rects.first() {
            self.view.crop.paint(&painter, &at, r, st.by_hand);
        }
        zoom_label(&painter, area, scale);
        (area, scale)
    }

    /// The crop bar of frame `i`: its ratio (a film format, a common one,
    /// typed, or free), the roll's or this frame's own; Turn; Reset crop.
    pub(super) fn crop_bar(&mut self, ui: &mut egui::Ui, i: usize) {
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
        ui.horizontal(|ui| {
            let label = ui.label(tr!("Ratio"));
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
            ui.separator();
            ui.selectable_value(&mut scope, false, tr!("For the roll")).on_hover_text(tr!("The ratio is the roll's, for every frame without its own"));
            ui.selectable_value(&mut scope, true, tr!("For this frame")).on_hover_text(tr!("This frame's own ratio (free: any proportions drawn by hand)"));
            ui.separator();
            if let Some(p) = st.picture
                && ui.button(tr!("Turn")).on_hover_text(tr!("The picture turned the other way: portrait for landscape")).clicked()
            {
                let r = turned(self.view.crop.picture(i, p), st.scan);
                self.set(Some(n), "picture", Some(toml::Value::String(format!("{:.2},{:.2},{:.2},{:.2}", r.0, r.1, r.2, r.3))));
                self.changed(Some(i));
                self.setting_changed("picture", Some(i));
            }
            if st.by_hand && ui.button(tr!("Reset crop")).clicked() {
                self.set(Some(n), "picture", None);
                self.changed(Some(i));
                self.setting_changed("picture", Some(i));
            }
        });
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
    }

    #[test]
    fn proportions_named() {
        assert_eq!(proportion(36.0, 24.0), "1.50:1 ~3:2");
        assert_eq!(proportion(56.0, 56.0), "1.00:1 ~1:1");
        assert_eq!(proportion(56.0, 69.0), "1.23:1 ~6x7");
        assert_eq!(proportion(70.0, 50.0), "1.40:1");
    }
}
