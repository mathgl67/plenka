// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Signatures: their window (the user's signatures.toml, saved on each
//! change that does), and the one an export will lay over a frame, shown
//! over the frame view by the export's own code ([`Assets::stamp`]), as a
//! layer: nothing is rendered again.

use crate::look::{self, over};
use super::library::{self, Asked, Card, Frame, Left};
use super::{notice, slider, App};
use crate::i18n::{t, tr};
use crate::widgets::{segmented, Segment};
use eframe::egui;
use plenka_roll::recipes::Recipe;
use plenka_roll::signatures::{self, Assets, Ink, Signature, Signatures, ANCHORS, NONE};
use std::path::{Path, PathBuf};

/// The signatures' state: their window, their file (none in the tests, or
/// when it did not read: it is left as it is), what the frame view shows.
#[derive(Default)]
pub(super) struct Signing {
    pub(super) path: Option<PathBuf>,
    pub(super) open: bool,
    pub(super) shown: usize,
    pub(super) error: Option<String>,
    /// A name being typed: the signature's, and what is typed. The
    /// signature takes it once the field is left, so that the recipes do
    /// not follow each letter (through another signature's name).
    typing: Option<(String, String)>,
    /// The frame view shows the signature.
    pub(super) on: bool,
    /// By which recipe, when several sign (else the first).
    pub(super) recipe: Option<String>,
    /// The files last read, for these places.
    assets: Option<FilesRead>,
    /// Where the frame view's was last drawn: on the picture, or its band
    /// of the border.
    #[cfg(test)]
    pub(super) drawn_at: Option<egui::Rect>,
    /// The layers last drawn: the frame view's, the window's.
    layers: [Option<(String, Option<Layer>)>; 2],
    /// Those of the list's cards, by the signature's name.
    cards: std::collections::HashMap<String, (String, Option<Layer>)>,
}

impl Signing {
    /// With the signatures' file.
    pub(super) fn new(path: Option<PathBuf>) -> Signing {
        Signing { path, ..Default::default() }
    }
}

/// A signature's files read: its picture's and its font's places, and
/// what came of it.
type FilesRead = (Option<PathBuf>, Option<PathBuf>, Result<Assets, String>);

/// A signature as a texture, and its place on the picture (0 to 1).
#[derive(Clone)]
struct Layer {
    texture: egui::TextureHandle,
    place: egui::Rect,
}

/// Where a picture is on the screen, after the border it is in and that
/// border's place, if any.
pub(super) type Placed<'a> = (Option<(&'a super::border::Dress, egui::Rect)>, egui::Rect);

/// Whose layer: the frame view's or the window's.
#[derive(Clone, Copy)]
enum Of {
    View,
    Window,
}

/// The largest side of a layer's texture.
const TEXTURE: usize = 4096;

/// The width of a signature's settings in the window, points.
const FIELDS: f32 = 330.0;

/// What a signature is seen on in its card: a middle gray, that white and
/// dark inks show on.
const CARD: egui::Color32 = egui::Color32::from_gray(90);

/// The size to draw a layer at for a picture of `full` pixels, `screen`
/// pixels wide on the screen: a little finer than the screen, in steps (a
/// zoom does not draw it anew each frame), never past the full size.
fn layer_size(full: egui::Vec2, screen: f32) -> (usize, usize) {
    let mut k = 1.0f32;
    while full.x * k * std::f32::consts::FRAC_1_SQRT_2 >= screen && full.x * k > 64.0 {
        k *= std::f32::consts::FRAC_1_SQRT_2;
    }
    let to = |v: f32| ((v * k).round() as usize).max(1);
    (to(full.x), to(full.y))
}

/// The signature of a recipe chosen in its fields (`names`: the user's);
/// true when their window is asked.
pub(super) fn recipe_row(ui: &mut egui::Ui, r: &mut Recipe, names: &[String]) -> bool {
    let label = ui.label(tr!("Signature"));
    let mut open = false;
    ui.horizontal(|ui| {
        let now = r.signature.clone().unwrap_or_else(|| tr!("none").into());
        egui::ComboBox::from_id_salt("recipe-signature")
            .selected_text(now)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut r.signature, None, tr!("none"));
                for n in names {
                    ui.selectable_value(&mut r.signature, Some(n.clone()), n);
                }
            })
            .response
            .labelled_by(label.id)
            .on_hover_text(tr!("Laid over the positives of this recipe"));
        open = ui.button(tr!("Edit…")).on_hover_text(tr!("Your signatures: added, edited, removed")).clicked();
    });
    ui.end_row();
    open
}

/// A file asked in the system's dialog, starting where `now` is.
fn pick_file(kind: &str, extensions: &[&str], now: Option<&Path>) -> Option<PathBuf> {
    let dialog = rfd::FileDialog::new().add_filter(kind, extensions);
    match now.and_then(Path::parent).filter(|d| d.is_dir()) {
        Some(d) => dialog.set_directory(d),
        None => dialog,
    }
    .pick_file()
}

/// What does not do in `all`, the first thing.
fn problem(all: &Signatures) -> Option<String> {
    for (i, s) in all.list.iter().enumerate() {
        if let Err(e) = s.check() {
            return Some(format!("{e:#}"));
        }
        if all.list[..i].iter().any(|o| o.name == s.name) {
            return Some(tr!("two signatures are named {}", s.name));
        }
    }
    None
}

/// A name not taken yet: `base`, else `base 2`, `base 3`…
fn free_name(all: &Signatures, base: &str) -> String {
    (1..).map(|n| if n == 1 { base.to_string() } else { format!("{base} {n}") }).find(|n| all.get(n).is_none()).expect("a free name")
}

impl App {
    /// The roll's recipes that lay something over the positives or around
    /// them: a signature, a border.
    fn dressing_recipes(&self) -> Vec<&Recipe> {
        let Ok(res) = &self.resolved else { return Vec::new() };
        self.recipes.chosen(&res.roll.export).unwrap_or_default().into_iter().filter(|r| r.signature.is_some() || r.bordered().is_some()).collect()
    }

    /// The signature an export will lay over frame `i`, by the recipe the
    /// frame view shows.
    pub(super) fn signature_of(&self, i: usize) -> Result<Option<Signature>, String> {
        self.recipe_shown().map_or(Ok(None), |r| self.signature_by(r, i))
    }

    /// The recipe whose signature and border the frame view shows: the one
    /// chosen, else the first.
    pub(super) fn recipe_shown(&self) -> Option<&Recipe> {
        let recipes = self.dressing_recipes();
        recipes.iter().find(|r| Some(&r.name) == self.signing.recipe.as_ref()).or(recipes.first()).copied()
    }

    /// The signature recipe `r` lays over frame `i`.
    fn signature_by(&self, r: &Recipe, i: usize) -> Result<Option<Signature>, String> {
        let Ok(res) = &self.resolved else { return Ok(None) };
        let own = res.frames.get(&self.frames[i].number).unwrap_or(&res.roll);
        self.signatures.of_recipe(r, own).map_err(|e| format!("{e:#}"))
    }

    /// The frame view's button that shows the signature and the border of a
    /// recipe of the roll, when one has them, and the recipe shown when
    /// several do; `can`: the view shows the positive.
    pub(super) fn dress_button(&mut self, ui: &mut egui::Ui, can: bool) {
        let names: Vec<String> = self.dressing_recipes().iter().map(|r| r.name.clone()).collect();
        if names.is_empty() {
            return;
        }
        let button = ui
            .add_enabled(can, |ui: &mut egui::Ui| super::views::tool(ui, crate::icons::Icon::Framed, self.signing.on && can, tr!("As exported"), None))
            .on_hover_text(tr!("The signature and the border the export will give this frame"));
        if button.clicked() {
            self.signing.on = !self.signing.on;
        }
        if self.signing.on && can && names.len() > 1 {
            let now = self.signing.recipe.clone().filter(|r| names.contains(r)).unwrap_or_else(|| names[0].clone());
            let combo = egui::ComboBox::from_id_salt("signature-recipe").width(ui.available_width() - look::GAP).truncate().selected_text(&now).show_ui(ui, |ui| {
                for n in &names {
                    if ui.selectable_label(*n == now, n).clicked() {
                        self.signing.recipe = Some(n.clone());
                    }
                }
            });
            combo.response.labelled_by(button.id).on_hover_text(tr!("The recipe whose signature and border are shown"));
        }
    }

    /// Frame `i`'s signature over its picture, drawn at `img` on the
    /// screen (`full`: its size at full size), when asked.
    pub(super) fn paint_signature(&mut self, painter: &egui::Painter, i: usize, (dress, img): Placed<'_>, full: egui::Vec2) {
        if !self.signing.on {
            return;
        }
        let drawn = self.signature_of(i).and_then(|s| match s {
            Some(s) => self.paint_placed(painter, Of::View, i, &s, (dress, img), full),
            None => Ok(false),
        });
        match drawn {
            Ok(_) => {}
            Err(e) => super::views::tag(painter, img.intersect(painter.clip_rect()).center_top() + egui::vec2(0.0, 8.0), egui::Align2::CENTER_TOP, &e),
        }
    }

    /// Recipe `r`'s signature on frame `i`, drawn at `img` in the recipes'
    /// window; why it is not.
    pub(super) fn paint_signature_by(&mut self, painter: &egui::Painter, r: &Recipe, i: usize, at: Placed<'_>) -> Result<(), String> {
        let Some(s) = self.signature_by(r, i)? else { return Ok(()) };
        // The frame's proportions, as fine as the screen.
        let full = at.1.size() * (8192.0 / at.1.width());
        self.paint_placed(painter, Of::Window, i, &s, at, full).map(|_| ())
    }

    /// `s` on frame `i` drawn over its picture, of `full` pixels, or in its
    /// border when it goes there; whether there is something to draw.
    fn paint_placed(&mut self, painter: &egui::Painter, of: Of, i: usize, s: &Signature, (dress, img): Placed<'_>, full: egui::Vec2) -> Result<bool, String> {
        let ppp = painter.ctx().pixels_per_point();
        let below = dress.and_then(|(d, out)| Some((d.signed(s)?, out.min, img.width() / d.picture.width())));
        let (layer, at) = match below {
            Some(((s, band, ink), min, scale)) => {
                let at = egui::Rect::from_min_size(min + band.min.to_vec2() * scale, band.size() * scale);
                (self.signature_layer(painter.ctx(), of, i, &s, layer_size(band.size() * (full.x / img.width() * scale), at.width() * ppp), Some(ink))?, at)
            }
            None => (self.signature_layer(painter.ctx(), of, i, s, layer_size(full, img.width() * ppp), None)?, img),
        };
        let some = layer.is_some();
        #[cfg(test)]
        if matches!(of, Of::View) {
            self.signing.drawn_at = some.then_some(at);
        }
        paint(painter, at, layer);
        Ok(some)
    }

    /// `s` (its files' places whole) on frame `i`, a picture of `size`:
    /// drawn, or as last drawn if nothing changed; in `ink`, else in the one
    /// that shows on the picture.
    fn signature_layer(&mut self, ctx: &egui::Context, of: Of, i: usize, s: &Signature, size: (usize, usize), ink: Option<[u8; 3]>) -> Result<Option<Layer>, String> {
        let f = &self.frames[i];
        let roll = self.info.file.roll().unwrap_or_default();
        let value = signatures::values(&roll, f.number, &plenka_roll::files::folder_name(&f.path));
        let key = format!("{s:?} {ink:?} {:?} {size:?} {i} {}", signatures::expand(&s.text, &value), f.shown);
        if let Some((k, layer)) = &self.signing.layers[of as usize]
            && *k == key
        {
            return Ok(layer.clone());
        }
        if !self.signing.assets.as_ref().is_some_and(|(image, font, _)| (image, font) == (&s.image, &s.font)) {
            let read = Assets::load(s).map_err(|e| format!("{e:#}"));
            self.signing.assets = Some((s.image.clone(), s.font.clone(), read));
        }
        let assets = match &self.signing.assets {
            Some((_, _, Ok(a))) => a,
            Some((_, _, Err(e))) => return Err(e.clone()),
            None => return Ok(None),
        };
        // Smaller if its texture would be too large.
        let (mut size, mut stamp) = (size, assets.stamp(s, &value, size));
        while stamp.as_ref().is_some_and(|m| m.bounds()[2] - m.bounds()[0] > TEXTURE || m.bounds()[3] - m.bounds()[1] > TEXTURE) {
            size = (size.0 / 2, size.1 / 2);
            stamp = assets.stamp(s, &value, size);
        }
        let layer = stamp.and_then(|stamp| {
            let ink = match (ink, &f.light) {
                (Some(ink), _) => ink,
                (_, Some(([w, h], gray))) => assets.stamp(s, &value, (*w, *h)).map(|m| signatures::ink(s, &m, std::slice::from_ref(gray)))?,
                _ => [255; 3],
            };
            drawn(ctx, &stamp, ink, size)
        });
        self.signing.layers[of as usize] = Some((key, layer.clone()));
        Ok(layer)
    }

    /// The selected frames' own signature (`[frames.N]`; the active one's
    /// shown), when a recipe of
    /// `chosen` signs.
    pub(super) fn frame_signature_row(&mut self, ui: &mut egui::Ui, chosen: &[String]) {
        let Some(n) = self.selected.and_then(|i| self.frames.get(i)).map(|f| f.number) else { return };
        let own = self.settings.frames.get(&n).and_then(|t| t.get("signature")).map(super::value_text);
        if own.is_none() && !chosen.iter().filter_map(|c| self.recipes.get(c)).any(|r| r.signature.is_some()) {
            return;
        }
        let mut now = own.clone();
        let all = self.selection();
        let label = ui.label(if all.len() > 1 { tr!("{} frames", all.len()) } else { tr!("Frame {}", n) });
        let shown = |v: &Option<String>| match v.as_deref() {
            None => tr!("signed as the recipes say").to_string(),
            Some(NONE) => tr!("not signed").to_string(),
            Some(s) => tr!("signed by {}", s),
        };
        egui::ComboBox::from_id_salt("frame-signature")
            .selected_text(shown(&now))
            .width(190.0)
            .show_ui(ui, |ui| {
                for v in [None, Some(NONE.to_string())].into_iter().chain(self.signatures.names().into_iter().map(Some)) {
                    let text = shown(&v);
                    ui.selectable_value(&mut now, v, text);
                }
            })
            .response
            .labelled_by(label.id)
            .on_hover_text(tr!("This frame's signature, in place of that of the recipes that sign"));
        ui.end_row();
        if now != own {
            for i in all {
                self.set(Some(self.frames[i].number), "signature", now.clone().map(toml::Value::String));
            }
            self.resolve();
        }
    }

    /// Whether the frame view last drew a signature.
    #[cfg(test)]
    pub(super) fn shows_signature(&self) -> bool {
        matches!((&self.signing.layers[Of::View as usize], &self.signing.assets), (Some((_, Some(_))), Some((_, _, Ok(_)))))
    }

    /// The signatures' window, when open.
    pub(super) fn signatures_window(&mut self, ctx: &egui::Context) {
        if !self.signing.open {
            return;
        }
        let mut edited = self.signatures.clone();
        let mut renamed = None;
        let mut typing = self.signing.typing.take();
        let mut left = false;
        let saved = match &self.signing.path {
            Some(p) => tr!("Saved in {}", p.display()),
            None => tr!("Not saved: the signatures' file did not read (see the report)").to_string(),
        };
        let about = tr!("A signature or a watermark, laid over the positives of the recipes that name it (Export, Recipes…); never on DNG.");
        let back = self.recipes_window.open.then_some(tr!("Recipes"));
        let frame = Frame { id: "signatures", title: tr!("Signatures"), about: format!("{about}\n{saved}"), size: egui::vec2(1120.0, 640.0), back };
        let closed = frame.show(ctx, |ui| {
            let (list, rest) = library::columns(ui, ui.available_rect_before_wrap(), library::LIST);
            library::column(ui, "signatures-list", list, |ui| {
                let shown = self.signing.shown;
                let mut asked = None;
                for (i, s) in edited.list.iter().enumerate() {
                    let layer = self.signature_card(ui.ctx(), &edited.placed(s));
                    let picture = |p: &egui::Painter, room: egui::Rect| {
                        p.rect_filled(room, look::CORNER, CARD);
                        paint(p, room, layer.clone());
                    };
                    let card = Card { name: &s.name, lines: Vec::new(), chosen: i == shown, kept: None };
                    asked = library::card(ui, &card, Some(&picture)).map(|a| (i, a)).or(asked);
                }
                match asked {
                    Some((i, Asked::Show)) => self.signing.shown = i,
                    Some((i, Asked::Duplicate)) => {
                        let s = edited.list[i].clone();
                        edited.list.insert(i + 1, Signature { name: free_name(&edited, &s.name), ..s });
                        self.signing.shown = i + 1;
                    }
                    Some((i, Asked::Remove)) => {
                        let gone = edited.list.remove(i);
                        self.signing.shown = if shown > i { shown - 1 } else { shown }.min(edited.list.len().saturating_sub(1));
                        renamed = Some((gone.name, None));
                    }
                    None => {}
                }
                ui.add_space(look::TIGHT);
                if ui.button(tr!("Add")).clicked() {
                    let name = free_name(&edited, tr!("signature"));
                    edited.list.push(Signature::new(&name));
                    self.signing.shown = edited.list.len() - 1;
                }
            });
            // The photograph first, large; what sets the signature beside it.
            let (photo, fields) = library::columns(ui, rest, (rest.width() - FIELDS - 2.0 * look::GAP).max(160.0));
            let empty = edited.list.get(self.signing.shown).and_then(|s| self.fields_empty(s));
            if self.signing.shown < edited.list.len() {
                let s = edited.placed(&edited.list[self.signing.shown]);
                let to = ui.scope_builder(egui::UiBuilder::new().max_rect(photo), |ui| self.signature_preview(ui, &s)).inner;
                if let Some(to) = to {
                    edited.list[self.signing.shown].anchor = to;
                }
            } else {
                ui.scope_builder(egui::UiBuilder::new().max_rect(photo), |ui| ui.weak(tr!("Add a signature: a text, or a picture of yours")));
            }
            library::column(ui, "signature", fields, |ui| {
                if let Some(e) = &self.signing.error {
                    notice::error(ui, e.clone());
                } else if self.signing.path.is_none() {
                    notice::warning(ui, saved);
                }
                if let Some(s) = edited.list.get_mut(self.signing.shown) {
                    left = signature_fields(ui, s, &mut typing, empty.as_deref());
                }
            });
        });
        let open = closed == Left::No;
        if closed == Left::Closed {
            // Both: the way back is Back's, or Escape's.
            self.recipes_window.open = false;
        }
        self.signing.open = open;
        // The name typed is taken once its field is left: by Enter, another
        // field, another signature, or the window closed.
        let shown = edited.list.get(self.signing.shown).map(|s| s.name.clone());
        let mut refused = None;
        if let Some((from, to)) = typing {
            if !left && open && shown.as_ref() == Some(&from) {
                self.signing.typing = Some((from, to));
            } else {
                let to = to.trim();
                if to != from && edited.get(to).is_some() {
                    refused = Some(tr!("a signature is already named {}", to));
                } else if to != from
                    && !to.is_empty()
                    && to != NONE
                    && let Some(s) = edited.list.iter_mut().find(|s| s.name == from)
                {
                    s.name = to.to_string();
                    renamed = Some((from, Some(to.to_string())));
                }
            }
        }
        if edited != self.signatures {
            self.signatures_changed(edited);
        }
        if let Some((from, to)) = renamed {
            self.signature_renamed(&from, to.as_deref());
        }
        if refused.is_some() {
            self.signing.error = refused;
        }
    }

    /// The frame a signature is seen on: the selected one, else the first
    /// with a preview.
    pub(super) fn frame_signed(&self) -> Option<usize> {
        self.selected.into_iter().chain(0..self.frames.len()).find(|&i| self.frames.get(i).is_some_and(|f| f.texture.is_some()))
    }

    /// The fields in the text of `s` that have no value on the frame it is
    /// seen on, said: they go without a word in the photograph.
    fn fields_empty(&self, s: &Signature) -> Option<String> {
        let i = self.frame_signed().filter(|_| s.image.is_none())?;
        let f = &self.frames[i];
        let value = signatures::values(&self.info.file.roll().unwrap_or_default(), f.number, &plenka_roll::files::folder_name(&f.path));
        let known = signatures::field_names();
        let mut empty: Vec<&str> = Vec::new();
        for field in s.text.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0) {
            if known.contains(&field) && !empty.contains(&field) && value(field).is_none_or(|v| v.trim().is_empty()) {
                empty.push(field);
            }
        }
        let names: Vec<String> = empty.iter().map(|f| format!("{{{f}}}")).collect();
        (!names.is_empty()).then(|| tr!("Without a value on frame {}: {} (Information tab)", f.number, names.join(", ")))
    }

    /// `s` alone, for its card: drawn, or as last drawn. Its text's fields
    /// without a value by their names.
    fn signature_card(&mut self, ctx: &egui::Context, s: &Signature) -> Option<Layer> {
        let ppp = ctx.pixels_per_point();
        let to = |v: f32| ((v * ppp).round() as usize).max(1);
        let size = (to(library::LIST - 2.0 * look::GAP), to(library::PICTURE));
        let i = self.frame_signed();
        let of_frame = i.map(|i| &self.frames[i]).map(|f| signatures::values(&self.info.file.roll().unwrap_or_default(), f.number, &plenka_roll::files::folder_name(&f.path)));
        let value = |k: &str| of_frame.as_ref().and_then(|v| v(k)).filter(|v| !v.trim().is_empty()).or_else(|| Some(format!("{{{k}}}")));
        let lines = s.text.lines().count().max(1) as f32;
        let small = Signature { anchor: (0, 0), margin: (2.0, 2.0), size: if s.image.is_some() { 84.0 } else { (84.0 / lines).min(44.0) }, angle: 0.0, opacity: 100.0, shadow: false, tile: false, in_border: false, ..s.clone() };
        let key = format!("{small:?} {:?} {size:?}", signatures::expand(&s.text, value));
        if let Some((k, layer)) = self.signing.cards.get(&s.name)
            && *k == key
        {
            return layer.clone();
        }
        let layer = Assets::load(&small).ok().and_then(|a| a.stamp(&small, value, size)).and_then(|stamp| {
            let ink = if let Ink::Rgb(c) = s.color { c } else { [255; 3] };
            drawn(ctx, &stamp, ink, size)
        });
        self.signing.cards.insert(s.name.clone(), (key, layer.clone()));
        layer
    }

    /// `s` on a photograph, as large as the room; the place it is dragged
    /// to, or clicked.
    fn signature_preview(&mut self, ui: &mut egui::Ui, s: &Signature) -> Option<(i8, i8)> {
        let Some(i) = self.frame_signed() else {
            ui.weak(tr!("Open a roll to see it on a frame"));
            return None;
        };
        let texture = self.frames[i].texture.clone().expect("a frame with a preview");
        let size = texture.resolution_vec2();
        // In a border, for one that goes there: the picture and all that is
        // around it.
        let full = size * (4000.0 / size.max_elem());
        let dress = s.in_border.then(|| super::border::Dress::new(&self.border_for(s), full, self.in_gray(i)));
        let whole = dress.as_ref().map_or(full, |d| d.size);
        let room = ui.available_size() - egui::vec2(0.0, 60.0);
        let scale = (room.x / whole.x).min(room.y / whole.y).max(0.001);
        let (out, resp) = ui.allocate_exact_size(whole * scale, if s.tile { egui::Sense::hover() } else { egui::Sense::click_and_drag() });
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("The signature's place on the photograph")));
        let painter = ui.painter_at(out);
        let img = dress.as_ref().map_or(out, |d| {
            d.paint(&painter, out, scale);
            egui::Rect::from_min_size(out.min + d.picture.min.to_vec2() * scale, full * scale)
        });
        painter.image(texture.id(), img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        let mut to = None;
        if !s.tile {
            let place = |p| match place_at(out, p) {
                // Under the picture or over it.
                (x, 0) if s.in_border => (x, if p.y < out.center().y { -1 } else { 1 }),
                at => at,
            };
            if resp.dragged() || resp.clicked() {
                to = resp.interact_pointer_pos().map(place);
            }
            if resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                // The nine places, the one it takes filled.
                for (_, at) in ANCHORS.into_iter().filter(|a| !s.in_border || a.1.1 != 0) {
                    let c = out.center() + egui::vec2(at.0 as f32, at.1 as f32) * out.size() / if s.in_border { 2.3 } else { 3.0 };
                    let on = to == Some(at);
                    painter.circle(c, if on { 6.0 } else { 4.0 }, if on { over::RING } else { over::PATCH }, egui::Stroke::new(1.5, over::TEXT));
                }
            } else if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        }
        // The frame's proportions, as fine as the screen.
        let full = size * (8192.0 / size.x);
        match self.paint_placed(&painter, Of::Window, i, s, (dress.as_ref().map(|d| (d, out)), img), full) {
            Ok(some) => {
                let nothing = !some;
                let on = tr!("On frame {}", self.frames[i].number);
                ui.weak(if s.tile { on } else { format!("{on}  ·  {}", if s.in_border { tr!("drag it to one of the six places") } else { tr!("drag it to one of the nine places") }) });
                if nothing {
                    notice::warning(ui, tr!("Nothing to write on this frame: the fields have no value (Information tab)").to_string());
                }
            }
            Err(e) => {
                notice::error(ui, e);
            }
        }
        to
    }

    /// The signatures edited: kept, and saved when they do.
    pub(super) fn signatures_changed(&mut self, edited: Signatures) {
        self.signatures = edited;
        self.signing.error = problem(&self.signatures);
        if self.signing.error.is_none()
            && let Some(path) = &self.signing.path
            && let Err(e) = self.signatures.save(path)
        {
            self.signing.error = Some(format!("{e:#}"));
        }
    }

    /// A signature renamed, or removed (`to` none): the recipes and the
    /// roll open follow it.
    pub(super) fn signature_renamed(&mut self, from: &str, to: Option<&str>) {
        let mut recipes = self.recipes.clone();
        recipes.list.iter_mut().filter(|r| r.signature.as_deref() == Some(from)).for_each(|r| r.signature = to.map(str::to_string));
        if recipes != self.recipes {
            self.recipes_changed(recipes);
        }
        let named = |t: &toml::Table| t.get("signature").and_then(|v| v.as_str()) == Some(from);
        let mut places: Vec<Option<u32>> = self.settings.frames.iter().filter(|(_, t)| named(t)).map(|(n, _)| Some(*n)).collect();
        places.extend(named(&self.settings.roll).then_some(None));
        for p in &places {
            self.set(*p, "signature", to.map(|s| toml::Value::String(s.into())));
        }
        if !places.is_empty() {
            self.resolve();
        }
    }
}

/// `stamp`, made for a picture of `size`, as a layer in `ink`; none when
/// nothing of it is on the picture.
fn drawn(ctx: &egui::Context, stamp: &plenka_filmscan::overlay::Stamp, ink: [u8; 3], size: (usize, usize)) -> Option<Layer> {
    let [l, t, r, b] = stamp.bounds();
    if l >= r || t >= b {
        return None;
    }
    let pixels = stamp.layer(ink).into_iter().map(|[r, g, b, a]| egui::Color32::from_rgba_premultiplied(r, g, b, a)).collect();
    let texture = ctx.load_texture("signature", egui::ColorImage::new([r - l, b - t], pixels), egui::TextureOptions::LINEAR);
    let at = |x: usize, y: usize| egui::pos2(x as f32 / size.0 as f32, y as f32 / size.1 as f32);
    Some(Layer { texture, place: egui::Rect::from_min_max(at(l, t), at(r, b)) })
}

/// The place of the nine that `p`, on the photograph at `img`, is nearest.
fn place_at(img: egui::Rect, p: egui::Pos2) -> (i8, i8) {
    let of = |v: f32, from: f32, size: f32| ((v - from) / size.max(1.0) * 3.0).floor().clamp(0.0, 2.0) as i8 - 1;
    (of(p.x, img.left(), img.width()), of(p.y, img.top(), img.height()))
}

/// Paint `layer` over the picture at `img`.
fn paint(painter: &egui::Painter, img: egui::Rect, layer: Option<Layer>) {
    if let Some(Layer { texture, place }) = layer {
        let at = |p: egui::Pos2| img.min + p.to_vec2() * img.size();
        painter.image(texture.id(), egui::Rect::from_min_max(at(place.min), at(place.max)), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    }
}

/// The fields offered for a text: their key and what they are.
fn fields() -> Vec<(&'static str, &'static str)> {
    let title = |k: &str| plenka_roll::roll::FIELDS.iter().find(|f| f.key == k).map_or("", |f| t(f.title()));
    let mut v: Vec<(&str, &str)> = ["author", "film", "camera", "lens", "location", "number"].map(|k| (k, title(k))).to_vec();
    v.insert(1, ("year", tr!("Year (of the shot, else of the development)")));
    v.push(("frame", tr!("Frame number")));
    v
}

/// The fields of signature `s`, its name in `typing` while it is typed,
/// `empty` what is said of its text's fields without a value;
/// true when the name's field is left.
fn signature_fields(ui: &mut egui::Ui, s: &mut Signature, typing: &mut Option<(String, String)>, empty: Option<&str>) -> bool {
    let mut left = false;
    let group = |id: &str| egui::Grid::new(id).num_columns(2).min_col_width(92.0);
    crate::widgets::heading(ui, tr!("Content"));
    group("signature-content").show(ui, |ui| {
        let label = ui.label(tr!("Name"));
        let mut name = typing.as_ref().filter(|(of, _)| *of == s.name).map_or_else(|| s.name.clone(), |(_, name)| name.clone());
        let field = ui.add(egui::TextEdit::singleline(&mut name).desired_width(180.0)).labelled_by(label.id);
        if field.changed() {
            *typing = Some((s.name.clone(), name));
        }
        left = field.lost_focus();
        ui.end_row();
        ui.label(tr!("Kind"));
        let mut picture = s.image.is_some();
        ui.horizontal(|ui| segmented(ui, &mut picture, &[Segment::new(false, tr!("Text")), Segment::new(true, tr!("Picture"))], false));
        if picture != s.image.is_some() {
            (s.image, s.color, s.size) = if picture { (Some(PathBuf::new()), Ink::Own, 10.0) } else { (None, Ink::Auto, 3.5) };
            if s.text.trim().is_empty() {
                s.text = Signature::new("").text;
            }
        }
        ui.end_row();
        match &mut s.image {
            Some(path) => {
                ui.label(tr!("File"));
                let shown = path.file_name().map_or_else(|| tr!("Choose a PNG…").to_string(), |n| n.to_string_lossy().into_owned());
                let hover = tr!("A PNG, transparent around the signature or the logo: {}", path.display());
                if ui.button(shown).on_hover_text(hover).clicked()
                    && let Some(p) = pick_file("PNG", &["png"], Some(path))
                {
                    *path = p;
                }
                ui.end_row();
            }
            None => {
                let label = ui.label(tr!("Text"));
                ui.vertical(|ui| {
                    ui.add(egui::TextEdit::multiline(&mut s.text).desired_rows(2).desired_width(200.0)).labelled_by(label.id).on_hover_text(tr!("The fields in braces take the roll's information; one without a value goes with its separator"));
                    ui.menu_button(tr!("Insert a field"), |ui| {
                        for (key, title) in fields() {
                            if ui.button(format!("{title}  {{{key}}}")).clicked() {
                                s.text.push_str(&format!("{{{key}}}"));
                                ui.close();
                            }
                        }
                    });
                    if let Some(empty) = empty {
                        ui.add(egui::Label::new(egui::RichText::new(empty).color(ui.visuals().warn_fg_color)).wrap());
                    }
                });
                ui.end_row();
                ui.label(tr!("Font"));
                ui.horizontal(|ui| {
                    let shown = s.font.as_ref().and_then(|p| p.file_name()).map_or_else(|| "Inter".to_string(), |n| n.to_string_lossy().into_owned());
                    if ui.button(shown).on_hover_text(tr!("Choose a font file (.ttf, .otf), a handwritten one for instance")).clicked()
                        && let Some(p) = pick_file(tr!("Fonts"), &["ttf", "otf"], s.font.as_deref())
                    {
                        s.font = Some(p);
                    }
                    if s.font.is_some() && ui.button("Inter").on_hover_text(tr!("Back to plenka's font")).clicked() {
                        s.font = None;
                    }
                });
                ui.end_row();
            }
        }
    });
    ui.add_space(look::GAP);
    crate::widgets::heading(ui, tr!("Place"));
    group("signature-place").show(ui, |ui| {
        ui.label(tr!("Laid"));
        let mut border = s.in_border;
        ui.horizontal(|ui| segmented(ui, &mut border, &[Segment::new(false, tr!("On the photograph")), Segment::new(true, tr!("In the border")).hover(tr!("A caption under the photograph or over it, in the border of the recipes that have one wide enough; else on the photograph"))], false));
        if border != s.in_border {
            s.in_border = border;
            if border {
                // A caption: under the middle, level.
                (s.anchor, s.tile, s.angle) = ((0, 1), false, 0.0);
            }
        }
        ui.end_row();
        if !s.tile {
            ui.label(tr!("Position"));
            egui::Grid::new("signature-anchor").spacing([2.0, 2.0]).show(ui, |ui| {
                for (k, (name, at)) in ANCHORS.iter().enumerate() {
                    // The border has no middle row.
                    let can = !s.in_border || at.1 != 0;
                    let r = ui.add_enabled(can, egui::RadioButton::new(s.anchor == *at, ""));
                    let name = t(anchor_name(name));
                    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, can, s.anchor == *at, name));
                    if r.on_hover_text(name).clicked() {
                        s.anchor = *at;
                    }
                    if k % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
            ui.end_row();
            for (name, side, down, v) in [(tr!("Side margin"), s.anchor.0, false, &mut s.margin.0), (tr!("Top margin"), s.anchor.1, true, &mut s.margin.1)] {
                let label = ui.label(name);
                ui.add_enabled(side != 0 && !(s.in_border && down), slider(v, 0.0..=20.0).fixed_decimals(1).suffix(" %")).labelled_by(label.id).on_hover_text(tr!("From the edge, in percent of the short edge"));
                ui.end_row();
            }
        }
        let label = ui.label(tr!("Angle"));
        let r = ui.add(slider(&mut s.angle, signatures::ANGLE).step_by(1.0).fixed_decimals(0).suffix("°")).labelled_by(label.id).on_hover_text(tr!("Clockwise positive; double-click: level"));
        if super::settings_panel::reset_asked(&r) {
            s.angle = 0.0;
        }
        ui.end_row();
        if s.in_border {
            return;
        }
        ui.label("");
        if crate::widgets::checkbox(ui, &mut s.tile, tr!("Repeat over the picture")).on_hover_text(tr!("A watermark over the whole photograph, for proofs")).changed() && s.tile && s.angle == 0.0 {
            // Across the picture, as proofs are marked.
            s.angle = -30.0;
        }
        ui.end_row();
        if s.tile {
            let label = ui.label(tr!("Spacing"));
            ui.add(slider(&mut s.gap, signatures::GAP).fixed_decimals(0).suffix(" %")).labelled_by(label.id);
            ui.end_row();
        }
    });
    ui.add_space(look::GAP);
    crate::widgets::heading(ui, tr!("Look"));
    group("signature-look").show(ui, |ui| {
        let label = ui.label(tr!("Size"));
        ui.add(slider(&mut s.size, 1.0..=60.0).logarithmic(true).fixed_decimals(1).suffix(" %")).labelled_by(label.id).on_hover_text(tr!("The height of a line, or of the picture, in percent of the photograph's short edge: the same at every export size"));
        ui.end_row();
        let label = ui.label(tr!("Color"));
        ui.horizontal(|ui| {
            let auto = (Ink::Auto, tr!("auto"));
            let own = (Ink::Own, tr!("the picture's"));
            let chosen = (Ink::Rgb(if let Ink::Rgb(c) = s.color { c } else { [255; 3] }), tr!("chosen"));
            let choices = if s.image.is_some() { vec![own, auto, chosen] } else { vec![auto, chosen] };
            let now = choices.iter().find(|c| c.0 == s.color).unwrap_or(&choices[0]).1;
            egui::ComboBox::from_id_salt("signature-color")
                .selected_text(now)
                .show_ui(ui, |ui| {
                    for (c, n) in choices {
                        ui.selectable_value(&mut s.color, c, n);
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text(tr!("auto: white, or dark where the photograph is light under it; gray on B&W"));
            if let Ink::Rgb(c) = &mut s.color {
                ui.color_edit_button_srgb(c).labelled_by(label.id);
            }
        });
        ui.end_row();
        let label = ui.label(tr!("Opacity"));
        ui.add(slider(&mut s.opacity, signatures::OPACITY).fixed_decimals(0).suffix(" %")).labelled_by(label.id);
        ui.end_row();
        if s.in_border {
            return;
        }
        ui.label("");
        crate::widgets::checkbox(ui, &mut s.shadow, tr!("Shadow")).on_hover_text(tr!("A soft shadow (a glow around a dark ink), to read it on any background"));
        ui.end_row();
    });
    left
}

/// A place's name on the screen.
fn anchor_name(key: &str) -> &'static str {
    match key {
        "top-left" => "Top left",
        "top" => "Top",
        "top-right" => "Top right",
        "left" => "Left",
        "center" => "Center",
        "right" => "Right",
        "bottom-left" => "Bottom left",
        "bottom" => "Bottom",
        _ => "Bottom right",
    }
}

/// The texts of the places, to translate.
#[cfg(test)]
pub(super) fn texts() -> Vec<&'static str> {
    ANCHORS.iter().map(|a| anchor_name(a.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_of_the_nine_places() {
        let img = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(300.0, 150.0));
        for (_, at) in ANCHORS {
            assert_eq!(place_at(img, img.center() + egui::vec2(at.0 as f32 * 100.0, at.1 as f32 * 50.0)), at);
        }
        // Dragged past the edge: the edge's.
        assert_eq!(place_at(img, egui::pos2(900.0, 0.0)), (1, -1));
    }

    #[test]
    fn a_layer_as_fine_as_the_screen() {
        let full = egui::vec2(6000.0, 4000.0);
        assert_eq!(layer_size(full, 9000.0), (6000, 4000));
        let (w, h) = layer_size(full, 1200.0);
        assert!((1200..1700).contains(&w) && (w * 2).abs_diff(h * 3) <= 3, "{w} x {h}");
        assert_eq!(layer_size(full, 1201.0), layer_size(full, 1300.0));
    }
}
