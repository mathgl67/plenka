// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Signatures: their window (the user's signatures.toml, saved on each
//! change that does), and the one an export will lay over a frame, shown
//! over the frame view by the export's own code ([`Assets::stamp`]), as a
//! layer: nothing is rendered again.

use crate::look;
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
    /// The layers last drawn: the frame view's, the window's.
    layers: [Option<(String, Option<Layer>)>; 2],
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

/// Whose layer: the frame view's or the window's.
#[derive(Clone, Copy)]
enum Of {
    View,
    Window,
}

/// The largest side of a layer's texture.
const TEXTURE: usize = 4096;

/// The window's preview, points.
const PREVIEW: egui::Vec2 = egui::vec2(380.0, 300.0);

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
    /// The roll's recipes that sign.
    fn signing_recipes(&self) -> Vec<&Recipe> {
        let Ok(res) = &self.resolved else { return Vec::new() };
        self.recipes.chosen(&res.roll.export).unwrap_or_default().into_iter().filter(|r| r.signature.is_some()).collect()
    }

    /// The signature an export will lay over frame `i`, by the recipe the
    /// frame view shows.
    pub(super) fn signature_of(&self, i: usize) -> Result<Option<Signature>, String> {
        let recipes = self.signing_recipes();
        let shown = recipes.iter().find(|r| Some(&r.name) == self.signing.recipe.as_ref()).or(recipes.first());
        let (Some(r), Ok(res)) = (shown, &self.resolved) else { return Ok(None) };
        let own = res.frames.get(&self.frames[i].number).unwrap_or(&res.roll);
        self.signatures.of_recipe(r, own).map_err(|e| format!("{e:#}"))
    }

    /// The frame view's Signature button, when a recipe of the roll signs,
    /// and the recipe shown when several do; `can`: the view shows the
    /// positive as exported.
    pub(super) fn signature_button(&mut self, ui: &mut egui::Ui, can: bool) {
        let names: Vec<String> = self.signing_recipes().iter().map(|r| r.name.clone()).collect();
        if names.is_empty() {
            return;
        }
        let button = ui
            .add_enabled(can, |ui: &mut egui::Ui| super::views::tool(ui, crate::icons::Icon::Signature, self.signing.on && can, tr!("Signature"), None))
            .on_hover_text(tr!("The signature the export will lay over this frame"));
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
            combo.response.labelled_by(button.id).on_hover_text(tr!("The recipe whose signature is shown"));
        }
    }

    /// Frame `i`'s signature over its picture, drawn at `img` on the
    /// screen (`full`: its size at full size), when asked.
    pub(super) fn paint_signature(&mut self, painter: &egui::Painter, i: usize, img: egui::Rect, full: egui::Vec2) {
        if !self.signing.on {
            return;
        }
        let drawn = self.signature_of(i).and_then(|s| match s {
            Some(s) => self.signature_layer(painter.ctx(), Of::View, i, &s, layer_size(full, img.width() * painter.ctx().pixels_per_point())),
            None => Ok(None),
        });
        match drawn {
            Ok(layer) => paint(painter, img, layer),
            Err(e) => super::views::tag(painter, img.intersect(painter.clip_rect()).center_top() + egui::vec2(0.0, 8.0), egui::Align2::CENTER_TOP, &e),
        }
    }

    /// `s` (its files' places whole) on frame `i`, a picture of `size`:
    /// drawn, or as last drawn if nothing changed.
    fn signature_layer(&mut self, ctx: &egui::Context, of: Of, i: usize, s: &Signature, size: (usize, usize)) -> Result<Option<Layer>, String> {
        let f = &self.frames[i];
        let roll = self.info.file.roll().unwrap_or_default();
        let value = signatures::values(&roll, f.number, &plenka_roll::files::folder_name(&f.path));
        let key = format!("{s:?} {:?} {size:?} {i} {}", signatures::expand(&s.text, &value), f.shown);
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
            let ink = match &f.light {
                Some(([w, h], gray)) => assets.stamp(s, &value, (*w, *h)).map(|m| signatures::ink(s, &m, std::slice::from_ref(gray)))?,
                None => [255; 3],
            };
            let [l, t, r, b] = stamp.bounds();
            if l >= r || t >= b {
                return None;
            }
            let pixels = stamp.layer(ink).into_iter().map(|[r, g, b, a]| egui::Color32::from_rgba_premultiplied(r, g, b, a)).collect();
            let texture = ctx.load_texture("signature", egui::ColorImage::new([r - l, b - t], pixels), egui::TextureOptions::LINEAR);
            let at = |x: usize, y: usize| egui::pos2(x as f32 / size.0 as f32, y as f32 / size.1 as f32);
            Some(Layer { texture, place: egui::Rect::from_min_max(at(l, t), at(r, b)) })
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
        let mut open = true;
        let mut edited = self.signatures.clone();
        let mut renamed = None;
        let mut typing = self.signing.typing.take();
        let mut left = false;
        egui::Window::new(tr!("Signatures")).id(egui::Id::unique("signatures")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label(egui::RichText::new(tr!("A signature or a watermark, laid over the positives of the recipes that name it (Export, Recipes…); never on DNG.")).weak());
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    for (i, s) in edited.list.iter().enumerate() {
                        if ui.selectable_label(self.signing.shown == i, &s.name).clicked() {
                            self.signing.shown = i;
                        }
                    }
                    ui.add_space(look::GAP);
                    if ui.button(tr!("Add")).clicked() {
                        let name = free_name(&edited, tr!("signature"));
                        edited.list.push(Signature::new(&name));
                        self.signing.shown = edited.list.len() - 1;
                    }
                    let shown = self.signing.shown;
                    let some = shown < edited.list.len();
                    if ui.add_enabled(some, egui::Button::new(tr!("Duplicate"))).clicked() {
                        let s = edited.list[shown].clone();
                        edited.list.insert(shown + 1, Signature { name: free_name(&edited, &s.name), ..s });
                        self.signing.shown = shown + 1;
                    }
                    if ui.add_enabled(some, egui::Button::new(tr!("Remove"))).clicked() {
                        let gone = edited.list.remove(shown);
                        self.signing.shown = shown.min(edited.list.len().saturating_sub(1));
                        renamed = Some((gone.name, None));
                    }
                });
                ui.add_space(look::WIDE);
                if let Some(s) = edited.list.get_mut(self.signing.shown) {
                    ui.vertical(|ui| left = signature_fields(ui, s, &mut typing));
                    ui.add_space(look::WIDE);
                    let s = edited.placed(&edited.list[self.signing.shown]);
                    ui.vertical(|ui| self.signature_preview(ui, &s));
                }
            });
            if let Some(e) = &self.signing.error {
                notice::error(ui, e.clone());
            }
            let saved = match &self.signing.path {
                Some(p) => tr!("Saved in {}", p.display()),
                None => tr!("Not saved: the signatures' file did not read (see the report)").to_string(),
            };
            ui.label(egui::RichText::new(saved).weak());
        });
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

    /// `s` on the selected frame, else the first with a preview.
    fn signature_preview(&mut self, ui: &mut egui::Ui, s: &Signature) {
        let shown = self.selected.into_iter().chain(0..self.frames.len()).find(|&i| self.frames.get(i).is_some_and(|f| f.texture.is_some()));
        let Some(i) = shown else {
            ui.add_sized(PREVIEW, egui::Label::new(egui::RichText::new(tr!("Open a roll to see it on a frame")).weak()));
            return;
        };
        let texture = self.frames[i].texture.clone().expect("a frame with a preview");
        let size = texture.resolution_vec2();
        let (room, _) = ui.allocate_exact_size(PREVIEW, egui::Sense::hover());
        let img = egui::Rect::from_center_size(room.center(), size * (room.width() / size.x).min(room.height() / size.y));
        let painter = ui.painter_at(room);
        painter.image(texture.id(), img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        // The frame's proportions, as fine as the screen.
        let full = size * (8192.0 / size.x);
        match self.signature_layer(ui.ctx(), Of::Window, i, s, layer_size(full, img.width() * ui.ctx().pixels_per_point())) {
            Ok(layer) => {
                let nothing = layer.is_none();
                paint(&painter, img, layer);
                ui.label(egui::RichText::new(tr!("On frame {}", self.frames[i].number)).weak());
                if nothing {
                    notice::warning(ui, tr!("Nothing to write on this frame: the fields have no value (Information tab)").to_string());
                }
            }
            Err(e) => {
                notice::error(ui, e);
            }
        }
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

/// The fields of signature `s`, its name in `typing` while it is typed;
/// true when the name's field is left.
fn signature_fields(ui: &mut egui::Ui, s: &mut Signature, typing: &mut Option<(String, String)>) -> bool {
    let mut left = false;
    egui::Grid::new("signature").num_columns(2).min_col_width(84.0).show(ui, |ui| {
        let label = ui.label(tr!("Name"));
        let mut name = typing.as_ref().filter(|(of, _)| *of == s.name).map_or_else(|| s.name.clone(), |(_, name)| name.clone());
        let field = ui.add(egui::TextEdit::singleline(&mut name).desired_width(180.0)).labelled_by(label.id);
        if field.changed() {
            *typing = Some((s.name.clone(), name));
        }
        left = field.lost_focus();
        ui.end_row();
        ui.label(tr!("Content"));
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
                    ui.add(egui::TextEdit::multiline(&mut s.text).desired_rows(2).desired_width(220.0)).labelled_by(label.id).on_hover_text(tr!("The fields in braces take the roll's information; one without a value goes with its separator"));
                    ui.menu_button(tr!("Insert a field"), |ui| {
                        for (key, title) in fields() {
                            if ui.button(format!("{title}  {{{key}}}")).clicked() {
                                s.text.push_str(&format!("{{{key}}}"));
                                ui.close();
                            }
                        }
                    });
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
        let label = ui.label(tr!("Size"));
        ui.add(slider(&mut s.size, 1.0..=60.0).logarithmic(true).fixed_decimals(1).suffix(" %")).labelled_by(label.id).on_hover_text(tr!("The height of a line, or of the picture, in percent of the photograph's short edge: the same at every export size"));
        ui.end_row();
        if !s.tile {
            ui.label(tr!("Place"));
            egui::Grid::new("signature-anchor").spacing([2.0, 2.0]).show(ui, |ui| {
                for (k, (name, at)) in ANCHORS.iter().enumerate() {
                    let r = ui.radio(s.anchor == *at, "");
                    let name = t(anchor_name(name));
                    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, s.anchor == *at, name));
                    if r.on_hover_text(name).clicked() {
                        s.anchor = *at;
                    }
                    if k % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
            ui.end_row();
            for (name, side, v) in [(tr!("Side margin"), s.anchor.0, &mut s.margin.0), (tr!("Top margin"), s.anchor.1, &mut s.margin.1)] {
                let label = ui.label(name);
                ui.add_enabled(side != 0, slider(v, 0.0..=20.0).fixed_decimals(1).suffix(" %")).labelled_by(label.id).on_hover_text(tr!("From the edge, in percent of the short edge"));
                ui.end_row();
            }
        }
        let label = ui.label(tr!("Angle"));
        let r = ui.add(slider(&mut s.angle, signatures::ANGLE).step_by(1.0).fixed_decimals(0).suffix("°")).labelled_by(label.id).on_hover_text(tr!("Clockwise positive; double-click: level"));
        if r.double_clicked() {
            s.angle = 0.0;
        }
        ui.end_row();
        let label = ui.label(tr!("Opacity"));
        ui.add(slider(&mut s.opacity, signatures::OPACITY).fixed_decimals(0).suffix(" %")).labelled_by(label.id);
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
        ui.label("");
        crate::widgets::checkbox(ui, &mut s.shadow, tr!("Shadow")).on_hover_text(tr!("A soft shadow (a glow around a dark ink), to read it on any background"));
        ui.end_row();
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
    fn a_layer_as_fine_as_the_screen() {
        let full = egui::vec2(6000.0, 4000.0);
        assert_eq!(layer_size(full, 9000.0), (6000, 4000));
        let (w, h) = layer_size(full, 1200.0);
        assert!((1200..1700).contains(&w) && (w * 2).abs_diff(h * 3) <= 3, "{w} x {h}");
        assert_eq!(layer_size(full, 1201.0), layer_size(full, 1300.0));
    }
}
