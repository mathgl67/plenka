// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Signatures: their window (the user's signatures.toml, saved on each
//! change that does), and the one an export will lay over a frame, shown
//! over the frame view by the export's own code ([`Assets::stamp`]), as a
//! layer: nothing is rendered again.

use crate::look::{self, over};
use super::export::Mark;
use super::library::{self, free_name, Asked, Card, Frame, Gone, Left, Typed};
use super::{notice, slider, App, Tab};
use crate::i18n::{t, tr};
use crate::widgets::{segmented, Segment};
use eframe::egui;
use plenka_filmscan::border::Border;
use plenka_roll::recipes::Recipe;
use plenka_roll::settings::ConvertArgs;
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
    /// A name being typed ([`library::typed`]).
    typing: Option<(String, String)>,
    /// The last one removed.
    gone: Option<Gone<Signature>>,
    /// The recipe the frames are shown by in the Export tab, when several
    /// give something else ([`App::recipe_shown`]).
    pub(super) recipe: Option<String>,
    /// The files last read, for these places.
    assets: Option<FilesRead>,
    /// Where the frame view's was last drawn: on the picture, or its band
    /// of the border.
    #[cfg(test)]
    pub(super) drawn_at: Option<egui::Rect>,
    /// The layers last drawn.
    layers: std::collections::HashMap<Of, (String, Option<Layer>)>,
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

/// A signature laid over a positive, a border around it.
type Dressed = (Option<Signature>, Option<Border>);

/// A signature as a texture, and its place on the picture (0 to 1).
#[derive(Clone)]
struct Layer {
    texture: egui::TextureHandle,
    place: egui::Rect,
}

/// Where a picture is on the screen, after the border it is in and that
/// border's place, if any.
pub(super) type Placed<'a> = (Option<(&'a super::border::Dress, egui::Rect)>, egui::Rect);

/// Whose layer: the frame view's, a window's, a frame's tile's.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Of {
    View,
    Window,
    Tile(usize),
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

impl App {
    /// The settings frame `i` is exported with.
    pub(super) fn args_of(&self, i: usize) -> Option<&ConvertArgs> {
        let res = self.resolved.as_ref().ok()?;
        Some(self.frames.get(i).and_then(|f| res.frames.get(&f.number)).unwrap_or(&res.roll))
    }

    /// The roll's recipes that lay something over a positive or put
    /// something around it; of those that do the same on every frame, the
    /// first.
    fn dressing_recipes(&self) -> Vec<&Recipe> {
        let Ok(res) = &self.resolved else { return Vec::new() };
        let mut seen: Vec<Vec<Result<Dressed, String>>> = Vec::new();
        let dresses = |r: &&Recipe| {
            let all: Vec<_> = std::iter::once(&res.roll).chain(res.frames.values()).map(|a| self.dressed(r, a)).collect();
            let new = all.iter().any(|d| *d != Ok((None, None))) && !seen.contains(&all);
            if new {
                seen.push(all);
            }
            new
        };
        self.library.recipes.chosen(&res.roll.export).unwrap_or_default().into_iter().filter(dresses).collect()
    }

    /// What `r` lays over the positive of a frame of settings `a`, and puts
    /// around it.
    fn dressed(&self, r: &Recipe, a: &ConvertArgs) -> Result<Dressed, String> {
        let both = self.library.signatures.of_recipe(r, a).and_then(|s| Ok((s, self.library.borders.of_recipe(r, a)?)));
        both.map_err(|e| format!("{e:#}"))
    }

    /// The signature and the border an export will give frame `i`, by the
    /// recipe the frame view shows.
    fn dress_of(&self, i: usize) -> Result<Dressed, String> {
        match (self.recipe_shown(), self.args_of(i)) {
            (Some(r), Some(a)) => self.dressed(r, a),
            _ => Ok((None, None)),
        }
    }

    #[cfg(test)]
    pub(super) fn signature_of(&self, i: usize) -> Result<Option<Signature>, String> {
        self.dress_of(i).map(|d| d.0)
    }

    pub(super) fn border_of(&self, i: usize) -> Result<Option<Border>, String> {
        self.dress_of(i).map(|d| d.1)
    }

    /// The recipe whose signature and border the frames are shown in, the
    /// Export tab open: the one chosen, else the first that gives the most.
    pub(super) fn recipe_shown(&self) -> Option<&Recipe> {
        let res = self.resolved.as_ref().ok().filter(|_| self.tab == Tab::Export)?;
        let recipes = self.dressing_recipes();
        let gives = |r: &Recipe| {
            let all = || std::iter::once(&res.roll).chain(res.frames.values()).filter_map(|a| self.dressed(r, a).ok());
            all().any(|d| d.0.is_some()) as u8 + all().any(|d| d.1.is_some()) as u8
        };
        let most = recipes.iter().map(|r| gives(r)).max();
        recipes.iter().find(|r| Some(&r.name) == self.signing.recipe.as_ref()).or(recipes.iter().find(|r| Some(gives(r)) == most)).copied()
    }

    /// In the Export tab's grid: the recipe the frames are shown by, when
    /// several give something else.
    pub(super) fn shown_by(&mut self, ui: &mut egui::Ui) {
        let names: Vec<String> = self.dressing_recipes().iter().map(|r| r.name.clone()).collect();
        let Some(now) = self.recipe_shown().map(|r| r.name.clone()).filter(|_| names.len() > 1) else { return };
        let label = ui.label(tr!("Seen as"));
        let width = (ui.available_width() - 92.0).max(100.0);
        ui.scope(|ui| {
            ui.set_max_width(width);
            let combo = egui::ComboBox::from_id_salt("signature-recipe").width(width).truncate().selected_text(&now).show_ui(ui, |ui| {
                for n in &names {
                    if ui.selectable_label(*n == now, n).clicked() {
                        self.signing.recipe = Some(n.clone());
                    }
                }
            });
            combo.response.labelled_by(label.id).on_hover_text(tr!("The recipe whose files the frames are shown as, while this tab is open"));
        });
        ui.end_row();
    }

    /// Frame `i`'s preview painted in `room` as recipe `by` writes it, else
    /// alone. Its place.
    pub(super) fn paint_tile(&mut self, ui: &egui::Ui, i: usize, room: egui::Rect, by: Option<&Recipe>) -> Option<egui::Rect> {
        let texture = self.frames[i].texture.clone()?;
        let small = texture.resolution_vec2();
        let (signature, border) = by.zip(self.args_of(i)).and_then(|(r, a)| self.dressed(r, a).ok()).unwrap_or_default();
        // As fine as the export, for the line.
        let size = small * (4000.0 / small.max_elem());
        let dress = border.map(|b| super::border::Dress::new(&b, size, self.in_gray(i)));
        let whole = dress.as_ref().map_or(size, |d| d.size);
        let scale = (room.size() / whole).min_elem();
        let out = egui::Rect::from_center_size(room.center(), whole * scale);
        let img = dress.as_ref().map_or(out, |d| egui::Rect::from_min_size(out.min + d.picture.min.to_vec2() * scale, size * scale));
        if let Some(d) = &dress {
            d.paint(ui.painter(), out, scale);
        }
        egui::Image::new(&texture).paint_at(ui, img);
        if let Some(s) = signature {
            // Why it cannot is said by the Export tab.
            let full = img.size() * (8192.0 / img.width());
            let _ = self.paint_placed(ui.painter(), Of::Tile(i), i, &s, (dress.as_ref().map(|d| (d, out)), img), full);
        }
        Some(out)
    }

    /// Frame `i`'s signature over its picture, drawn at `img` on the
    /// screen (`full`: its size at full size), the Export tab open.
    pub(super) fn paint_signature(&mut self, painter: &egui::Painter, i: usize, (dress, img): Placed<'_>, full: egui::Vec2) {
        let drawn = self.dress_of(i).and_then(|(s, _)| match s {
            Some(s) => self.paint_placed(painter, Of::View, i, &s, (dress, img), full),
            None => Ok(false),
        });
        match drawn {
            Ok(_) => {}
            Err(e) => super::views::tag(painter, img.intersect(painter.clip_rect()).center_top() + egui::vec2(0.0, 8.0), egui::Align2::CENTER_TOP, &e),
        }
    }

    /// `s` on frame `i`, drawn at `img` in a window; why it is not.
    pub(super) fn paint_signature_on(&mut self, painter: &egui::Painter, s: &Signature, i: usize, at: Placed<'_>) -> Result<(), String> {
        // The frame's proportions, as fine as the screen.
        let full = at.1.size() * (8192.0 / at.1.width());
        self.paint_placed(painter, Of::Window, i, s, at, full).map(|_| ())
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
        let key = format!("{s:?} {ink:?} {:?} {size:?} {i} {} {}", signatures::expand(&s.text, &value), f.shown, f.path.display());
        if let Some((k, layer)) = self.signing.layers.get(&of)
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
        self.signing.layers.insert(of, (key, layer.clone()));
        Ok(layer)
    }

    /// Whether the frame view last drew a signature.
    #[cfg(test)]
    pub(super) fn shows_signature(&self) -> bool {
        matches!((self.signing.layers.get(&Of::View), &self.signing.assets), (Some((_, Some(_))), Some((_, _, Ok(_)))))
    }

    /// How many frames of the light table were drawn with a signature.
    #[cfg(test)]
    pub(super) fn tiles_signed(&self) -> usize {
        self.signing.layers.iter().filter(|(of, (_, layer))| matches!(of, Of::Tile(_)) && layer.is_some()).count()
    }

    #[cfg(test)]
    pub(super) fn forget_layers(&mut self) {
        self.signing.layers = Default::default();
    }

    /// Whether a window last drew a signature.
    #[cfg(test)]
    pub(super) fn previews_signature(&self) -> bool {
        matches!(self.signing.layers.get(&Of::Window), Some((_, Some(_))))
    }

    /// The signatures' window, when open.
    pub(super) fn signatures_window(&mut self, ctx: &egui::Context) {
        if !self.signing.open {
            self.signing.gone = None;
            return;
        }
        let mut edited = self.library.signatures.clone();
        let mut renamed = library::Names::new();
        let mut typing = self.signing.typing.take();
        let mut left = false;
        let (mut back, mut for_roll) = (false, None);
        let saved = match &self.signing.path {
            Some(p) => tr!("Saved in {}", p.display()),
            None => tr!("Not saved: the signatures' file did not read (see the report)").to_string(),
        };
        let about = tr!("A signature or a watermark, laid over the positives of the rolls and frames that name it (Export); never on DNG.");
        let frame = Frame { id: "signatures", title: tr!("Signatures"), about: format!("{about}\n{saved}"), size: egui::vec2(1120.0, 640.0) };
        let closed = frame.show(ctx, |ui| {
            let (mut list, rest) = library::columns(ui, ui.available_rect_before_wrap(), library::LIST);
            if let Some(gone) = &self.signing.gone {
                back = library::gone(ui, &mut list, &gone.thing.name);
            }
            library::column(ui, "signatures-list", list, |ui| {
                let shown = self.signing.shown;
                let mut asked = None;
                for (i, s) in edited.list.iter().enumerate() {
                    let layer = self.signature_card(ui.ctx(), &edited.placed(s));
                    let picture = |p: &egui::Painter, room: egui::Rect| {
                        p.rect_filled(room, look::CORNER, CARD);
                        paint(p, room, layer.clone());
                    };
                    let card = Card { name: &s.name, lines: self.roll_has(Mark::Signature, &s.name).then(|| tr!("this roll's").to_string()).into_iter().collect(), chosen: i == shown, kept: None };
                    asked = library::card(ui, &card, Some(&picture)).map(|a| (i, a)).or(asked);
                }
                match asked {
                    Some((i, Asked::Show)) => self.signing.shown = i,
                    Some((i, Asked::Duplicate)) => {
                        let s = edited.list[i].clone();
                        edited.list.insert(i + 1, Signature { name: free_name(&s.name, |n| edited.get(n).is_some()), ..s });
                        self.signing.shown = i + 1;
                    }
                    Some((i, Asked::Remove)) => {
                        let gone = edited.list.remove(i);
                        self.signing.shown = if shown > i { shown - 1 } else { shown }.min(edited.list.len().saturating_sub(1));
                        renamed.push((gone.name.clone(), None));
                        let recipes = self.library.recipes.list.iter().filter(|r| r.signature.as_ref() == Some(&gone.name)).map(|r| r.name.clone()).collect();
                        self.signing.gone = Some(Gone { at: i, thing: gone, places: Vec::new(), recipes });
                    }
                    None => {}
                }
                ui.add_space(look::TIGHT);
                if ui.button(tr!("Add")).clicked() {
                    let name = free_name(tr!("signature"), |n| edited.get(n).is_some());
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
                    for_roll = self.for_roll(ui, Mark::Signature, &s.name);
                    left = signature_fields(ui, s, &mut typing, empty.as_deref());
                }
            });
        });
        let open = closed == Left::No;
        self.signing.open = open;
        // The name typed is taken once its field is left: by Enter, another
        // field, another signature, or the window closed.
        let shown = edited.list.get(self.signing.shown).map(|s| s.name.clone());
        let mut refused = None;
        let left = left || !open || typing.as_ref().is_some_and(|t| shown.as_ref() != Some(&t.0));
        match library::typed(typing, left, |n| edited.get(n).is_some()) {
            Typed::Still(typing) => self.signing.typing = Some(typing),
            Typed::Taken(to) => refused = Some(tr!("a signature is already named {}", to)),
            Typed::Renamed(from, to) if to != NONE => {
                edited.list.iter_mut().filter(|s| s.name == from).for_each(|s| s.name = to.clone());
                renamed.push((from, Some(to)));
            }
            _ => {}
        }
        if edited != self.library.signatures {
            self.signatures_changed(edited);
        }
        for (from, to) in renamed {
            let places = self.signature_renamed(&from, to.as_deref());
            if let Some(gone) = self.signing.gone.as_mut().filter(|g| to.is_none() && g.thing.name == from) {
                gone.places = places;
            }
        }
        if let Some(on) = for_roll
            && let Some(name) = self.library.signatures.list.get(self.signing.shown).map(|s| s.name.clone())
        {
            self.give_mark(Mark::Signature, &[None], on.then_some(name.as_str()));
        }
        if back && let Some(Gone { at, mut thing, places, recipes }) = self.signing.gone.take() {
            let mut all = self.library.signatures.clone();
            thing.name = free_name(&thing.name, |n| all.get(n).is_some());
            let (at, name) = (at.min(all.list.len()), thing.name.clone());
            all.list.insert(at, thing);
            self.signing.shown = at;
            self.signatures_changed(all);
            if !recipes.is_empty() {
                let mut all = self.library.recipes.clone();
                all.list.iter_mut().filter(|r| recipes.contains(&r.name)).for_each(|r| r.signature = Some(name.clone()));
                self.recipes_changed(all);
            }
            self.named_again("signature", &places, &name);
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
        self.library.signatures = edited;
        self.signing.error = problem(&self.library.signatures);
        if self.signing.error.is_none()
            && let Some(path) = &self.signing.path
            && let Err(e) = self.library.signatures.save(path)
        {
            self.signing.error = Some(format!("{e:#}"));
        }
    }

    /// A signature renamed, or removed (`to` none): the roll open follows
    /// it, and the recipes that name it themselves.
    pub(super) fn signature_renamed(&mut self, from: &str, to: Option<&str>) -> Vec<Option<u32>> {
        let mut recipes = self.library.recipes.clone();
        recipes.list.iter_mut().filter(|r| r.signature.as_deref() == Some(from)).for_each(|r| r.signature = to.map(str::to_string));
        if recipes != self.library.recipes {
            self.recipes_changed(recipes);
        }
        self.name_changed("signature", from, to)
    }

    /// The signature or the border (`key`) named `from` has the name `to`,
    /// or is gone: the roll open and its frames follow. Those that did.
    pub(super) fn name_changed(&mut self, key: &str, from: &str, to: Option<&str>) -> Vec<Option<u32>> {
        let named = |t: &toml::Table| t.get(key).and_then(|v| v.as_str()) == Some(from);
        let mut places: Vec<Option<u32>> = self.settings.frames.iter().filter(|(_, t)| named(t)).map(|(n, _)| Some(*n)).collect();
        places.extend(named(&self.settings.roll).then_some(None));
        for p in &places {
            self.set(*p, key, to.map(|s| toml::Value::String(s.into())));
        }
        if !places.is_empty() {
            self.resolve();
        }
        places
    }

    /// The signature or the border `name` (`key`) put back where it was
    /// named, unless another one was chosen there since.
    pub(super) fn named_again(&mut self, key: &str, places: &[Option<u32>], name: &str) {
        for p in places {
            let table = match p {
                None => Some(&self.settings.roll),
                Some(n) => self.settings.frames.get(n),
            };
            if !table.is_some_and(|t| t.contains_key(key)) {
                self.set(*p, key, Some(toml::Value::String(name.into())));
            }
        }
        self.resolve();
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
        ui.horizontal(|ui| segmented(ui, &mut border, &[Segment::new(false, tr!("On the photograph")), Segment::new(true, tr!("In the border")).hover(tr!("A caption under the photograph or over it, in the border if it is wide enough; else on the photograph"))], false));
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
            for (name, side, down, v) in [(tr!("Side margin"), s.anchor.0, false, &mut s.margin.0), (tr!("Top or bottom margin"), s.anchor.1, true, &mut s.margin.1)] {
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
