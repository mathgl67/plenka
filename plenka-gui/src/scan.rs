// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Scanning a roll: the holder's preview, the frames found on it (moved,
//! resized, added or removed by hand), then each frame scanned into the
//! folder of the roll open, numbered on after the scans already there.

use crate::look::over;
use crate::i18n::{self, tr};
use crate::keymap::{self, Act};
use crate::rects::{canvas, zoom_label, Editor, Placed, Zoom};
use crate::work::{self, HolderPreview, Msg, Opener, ToApp};
use eframe::egui;
use plenka_roll::settings::ScanFramesArgs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use plenka_roll::settings::AreaMm;

/// The smallest frame, mm.
const MIN_MM: f64 = 5.0;

/// The usual ones; any other in `RESOLUTION_DPI` can be typed.
pub const RESOLUTIONS: &[u32] = &[800, 1200, 1600, 2400, 3200, 4800, 6400];
pub const RESOLUTION_DPI: std::ops::RangeInclusive<u32> = 100..=6400;
pub const PREVIEW_RESOLUTIONS: &[u32] = &[100, 200, 300, 400];
/// The detection's margin and shortest frame offered, mm.
const MARGIN_MM: std::ops::RangeInclusive<f64> = -3.0..=5.0;
const MIN_FRAME_MM: std::ops::RangeInclusive<f64> = 5.0..=100.0;


/// The film to scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Film {
    Color,
    Bw,
    Slide,
}

impl Film {
    const ALL: [Film; 3] = [Film::Color, Film::Bw, Film::Slide];

    fn name(self) -> &'static str {
        match self {
            Film::Color => tr!("Color negative"),
            Film::Bw => tr!("B&W negative"),
            Film::Slide => tr!("Slide"),
        }
    }

    /// `--film` and `--mode`.
    fn options(self) -> [&'static str; 4] {
        match self {
            Film::Color => ["--film", "color", "--mode", "color"],
            Film::Bw => ["--film", "bw", "--mode", "gray"],
            Film::Slide => ["--film", "slide", "--mode", "color"],
        }
    }
}

/// What is under way.
enum Job {
    Preview,
    /// The holder is being given back.
    Eject,
    /// `at`: the frame being scanned; `written`: the frames whose files
    /// are, the one before `at` often still being written.
    Frames { at: usize, count: usize, percent: f64, written: usize },
}

/// The preview shown, and what it was scanned for.
struct Shown {
    texture: egui::TextureHandle,
    /// Its size, mm.
    size_mm: (f64, f64),
    /// The film, the place and the format it was detected for.
    key: Key,
}

/// The film, on the glass, the frame format.
type Key = (Film, bool, String);

/// A frame scanned: its file, whether it is the batch's first, the roll's
/// folder, the black level of its holder, the frame format chosen (not
/// "auto"), and whether it is a slide.
pub struct Scanned {
    pub path: PathBuf,
    pub first: bool,
    pub dir: PathBuf,
    pub black: Option<[f32; 3]>,
    pub frame_size: Option<String>,
    pub slide: bool,
}

/// The scan's settings the interface keeps between runs.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Choices {
    pub film: Film,
    /// Film on the glass (area 2), else in the holder.
    pub glass: bool,
    pub frame_size: String,
    pub resolution: u32,
    pub preview_resolution: u32,
    pub samples: u32,
    pub ice: bool,
    /// Detection: film kept around each frame found, mm.
    pub margin: f64,
    /// Detection: the shortest frame, mm.
    pub min_frame: f64,
}

impl Default for Choices {
    fn default() -> Choices {
        Choices { film: Film::Color, glass: false, frame_size: "auto".into(), resolution: 2400, preview_resolution: 100, samples: 1, ice: true, margin: 1.0, min_frame: 15.0 }
    }
}

pub struct ScanScreen {
    /// The roll open, where the scans go (`App::open` sets it).
    folder: Option<PathBuf>,
    pub film: Film,
    /// Film on the glass (area 2: 8x10 and other sheets), else in the
    /// holder.
    pub glass: bool,
    /// A name of `FRAME_SIZES`, or "auto".
    pub frame_size: String,
    pub resolution: u32,
    /// "Custom…" chosen: the resolution typed (also shown for a value not
    /// in the list).
    custom_resolution: bool,
    pub preview_resolution: u32,
    pub ice: bool,
    /// Multisampling: each line read this many times and averaged.
    pub samples: u32,
    /// Detection: film kept around each frame, mm; the shortest frame, mm.
    pub margin: f64,
    pub min_frame: f64,
    pub areas: Vec<AreaMm>,
    pub selected: Option<usize>,
    shown: Option<Shown>,
    black: Option<[f32; 3]>,
    /// The batch under way: `<folder>/<name>`, and its first frame's
    /// number (its own, should another roll be opened meanwhile).
    running: Option<(String, u32)>,
    editor: Editor,
    /// Where the holder's preview was drawn.
    #[cfg(test)]
    pub on_screen: Option<egui::Rect>,
    zoom: Zoom,
    job: Option<Job>,
    /// What the person has to do for the work to go on.
    asked: Option<&'static str>,
    /// The scanner of the last preview drew the holder in.
    ejects: bool,
    cancel: Arc<AtomicBool>,
    pub status: Option<Result<String, String>>,
    pub opener: Opener,
}

/// The texts of the scanner's requests, for the translation.
#[cfg(test)]
pub(crate) fn texts() -> Vec<&'static str> {
    [&plenka_roll::plustek::ASKS[..], &plenka_roll::plustek::EJECTED].concat()
}

impl ScanScreen {
    pub fn new(opener: Opener) -> ScanScreen {
        let c = Choices::default();
        ScanScreen {
            folder: None,
            film: c.film,
            glass: c.glass,
            frame_size: c.frame_size,
            resolution: c.resolution,
            custom_resolution: false,
            preview_resolution: c.preview_resolution,
            ice: c.ice,
            samples: c.samples,
            margin: c.margin,
            min_frame: c.min_frame,
            areas: Vec::new(),
            selected: None,
            shown: None,
            black: None,
            running: None,
            editor: Editor::new(true, MIN_MM),
            #[cfg(test)]
            on_screen: None,
            zoom: Zoom::default(),
            job: None,
            asked: None,
            ejects: false,
            cancel: Arc::new(AtomicBool::new(false)),
            status: None,
            opener,
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// The roll open: the next batch goes there (a batch under way goes
    /// on into its own).
    pub fn set_folder(&mut self, dir: Option<&Path>) {
        self.folder = dir.map(Path::to_path_buf);
    }

    #[cfg(test)]
    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// Where the frames go: `<folder>/<name>` and the number of the first
    /// (after the scans there already; the batch under way's while it is).
    fn batch(&self) -> Option<(String, u32)> {
        if self.running.is_some() {
            return self.running.clone();
        }
        let prefix = plenka_roll::files::folder_prefix(self.folder.as_deref()?);
        let first = plenka_roll::files::scanned_frames(&prefix).last().map_or(1, |(n, _)| n + 1);
        Some((prefix, first))
    }

    pub fn choices(&self) -> Choices {
        Choices {
            film: self.film,
            glass: self.glass,
            frame_size: self.frame_size.clone(),
            resolution: self.resolution,
            preview_resolution: self.preview_resolution,
            samples: self.samples,
            ice: self.ice,
            margin: self.margin,
            min_frame: self.min_frame,
        }
    }

    /// Take `c`, keeping what is not a valid choice any more.
    pub fn choose(&mut self, c: Choices) {
        let size = c.frame_size == "auto" || plenka_filmscan::frames::FRAME_SIZES.iter().any(|f| f.0 == c.frame_size);
        self.film = c.film;
        self.glass = c.glass;
        self.ice = c.ice;
        if size {
            self.frame_size = c.frame_size;
        }
        if RESOLUTION_DPI.contains(&c.resolution) {
            self.resolution = c.resolution;
        }
        if PREVIEW_RESOLUTIONS.contains(&c.preview_resolution) {
            self.preview_resolution = c.preview_resolution;
        }
        if (1..=4).contains(&c.samples) {
            self.samples = c.samples;
        }
        if (MARGIN_MM).contains(&c.margin) {
            self.margin = c.margin;
        }
        if (MIN_FRAME_MM).contains(&c.min_frame) {
            self.min_frame = c.min_frame;
        }
    }

    /// How the preview is looked at.
    #[cfg(test)]
    pub fn zoom(&self) -> Zoom {
        self.zoom
    }

    /// Whether a preview is shown.
    pub fn previewed(&self) -> bool {
        self.shown.is_some()
    }

    /// The scan's settings, as `plenka scan-frames` takes them.
    pub(crate) fn args(&self, prefix: &str) -> anyhow::Result<ScanFramesArgs> {
        let resolution = self.resolution.to_string();
        let samples = self.samples.to_string();
        let preview = self.preview_resolution.to_string();
        let (margin, min_frame) = (format!("--margin={}", self.margin), self.min_frame.to_string());
        let mut o = vec!["--min-frame", &min_frame, &margin, "-r", &resolution, "--preview-resolution", &preview, "--samples", &samples, "-o", prefix];
        o.extend(self.film.options());
        if self.glass {
            o.push("--source");
            o.push("glass");
        }
        if self.ice && self.film != Film::Bw && !self.glass {
            o.push("--ice");
        }
        if self.frame_size != "auto" {
            o.push("--frame-size");
            o.push(&self.frame_size);
        }
        plenka_roll::scanning::scan_frames_args(&o)
    }

    fn key(&self) -> Key {
        (self.film, self.glass, self.frame_size.clone())
    }

    /// Take a message of the scan's; give back the others.
    pub fn receive(&mut self, m: Msg, ctx: &egui::Context) -> Result<Option<Scanned>, Msg> {
        // Whatever comes next, it is done (or given up).
        if matches!(m, Msg::Transfer(_) | Msg::HolderPreview(_) | Msg::ScanDone(_)) {
            self.asked = None;
        }
        match m {
            Msg::Ask(what) => self.asked = Some(what),
            Msg::Ejected(r) => {
                self.job = None;
                self.status = Some(r.map(|s| i18n::t(s).to_string()));
            }
            Msg::HolderPreview(r) => {
                self.job = None;
                match r {
                    Ok(HolderPreview { image, dpi, areas, black, ejects }) => {
                        self.ejects = ejects;
                        let [w, h] = image.resolution();
                        let size_mm = (w as f64 / dpi * 25.4, h as f64 / dpi * 25.4);
                        let texture = ctx.load_texture("holder-preview", image, egui::TextureOptions::LINEAR);
                        self.shown = Some(Shown { texture, size_mm, key: self.key() });
                        self.status = areas.is_empty().then(|| Ok(tr!("no frames found: draw them on the preview").to_string()));
                        (self.areas, self.black, self.selected, self.zoom) = (areas, black, None, Zoom::default());
                    }
                    Err(e) => self.status = Some(Err(e)),
                }
            }
            Msg::ScanFrame { index, count } => {
                let written = match self.job {
                    Some(Job::Frames { written, .. }) if index > 0 => written,
                    _ => 0,
                };
                self.job = Some(Job::Frames { at: index, count, percent: 0.0, written });
            }
            Msg::Transfer(p) => {
                if let Some(Job::Frames { percent, .. }) = &mut self.job {
                    *percent = p;
                }
            }
            Msg::FrameScanned(path) => {
                let first = match &mut self.job {
                    Some(Job::Frames { written, .. }) => {
                        *written += 1;
                        *written == 1
                    }
                    _ => false,
                };
                let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
                let frame_size = (self.frame_size != "auto").then(|| self.frame_size.clone());
                return Ok(Some(Scanned { path, first, dir, black: self.black, frame_size, slide: self.film == Film::Slide }));
            }
            Msg::ScanDone(r) => {
                self.running = None;
                let written = match self.job.take() {
                    Some(Job::Frames { written, .. }) => written,
                    _ => 0,
                };
                match r {
                    Ok(()) => {
                        self.status = Some(Ok(if self.areas.len() == 1 { tr!("1 frame scanned").to_string() } else { tr!("{} frames scanned", self.areas.len()) }));
                        // The next batch goes on after these.
                        (self.shown, self.areas) = (None, Vec::new());
                    }
                    Err(e) => {
                        // The frames scanned are kept: Scan goes on with the
                        // rest, numbered after them.
                        let done = written.min(self.areas.len());
                        self.areas.drain(..done);
                        self.selected = None;
                        let kept = if done == 1 { tr!(" (1 frame scanned and kept)").to_string() } else if done > 0 { tr!(" ({} frames scanned and kept)", done) } else { String::new() };
                        self.status = Some(Err(format!("{e}{kept}")));
                    }
                }
            }
            other => return Err(other),
        }
        Ok(None)
    }

    fn job_report(&mut self, tx: &std::sync::mpsc::Sender<Msg>, ctx: &egui::Context) -> ToApp {
        self.cancel = Arc::new(AtomicBool::new(false));
        ToApp { tx: tx.clone(), ctx: ctx.clone(), cancel: self.cancel.clone() }
    }

    /// Scan the holder's preview into the roll's folder (created if it is
    /// missing).
    pub fn preview(&mut self, tx: &std::sync::mpsc::Sender<Msg>, ctx: &egui::Context) {
        let Some(folder) = self.folder.clone() else {
            self.status = Some(Err(tr!("Open or create a roll first: its folder receives the scans.").into()));
            return;
        };
        let result = (|| {
            let prefix = plenka_roll::files::roll_prefix(&format!("{}/", folder.display()))?;
            let first = plenka_roll::files::scanned_frames(&prefix).last().map_or(1, |(n, _)| n + 1);
            let a = self.args(&prefix)?;
            Ok::<_, anyhow::Error>((prefix, first, a))
        })();
        match result {
            Ok((prefix, first, a)) => {
                let batch = if first > 1 { format!("-{first:02}") } else { String::new() };
                self.job = Some(Job::Preview);
                self.status = None;
                let to = self.job_report(tx, ctx);
                work::scan_preview(self.opener.clone(), a, prefix, batch, to);
            }
            Err(e) => self.status = Some(Err(format!("{e:#}"))),
        }
    }

    /// Scan the frames.
    pub fn scan(&mut self, tx: &std::sync::mpsc::Sender<Msg>, ctx: &egui::Context) {
        let Some((prefix, first)) = self.batch() else { return };
        match self.args(&prefix) {
            Ok(a) => {
                self.running = Some((prefix.clone(), first));
                self.job = Some(Job::Frames { at: 0, count: self.areas.len(), percent: 0.0, written: 0 });
                self.status = None;
                let to = self.job_report(tx, ctx);
                work::scan_frames(self.opener.clone(), a, self.areas.clone(), first, prefix, to);
            }
            Err(e) => self.status = Some(Err(format!("{e:#}"))),
        }
    }

    /// Whether the frames of the preview can be scanned now.
    pub fn ready(&self) -> bool {
        !self.busy() && self.folder.is_some() && self.previewed() && self.not_ready().is_none()
    }

    /// Why the frames cannot be scanned now, if they cannot.
    fn not_ready(&self) -> Option<&'static str> {
        let shown = self.shown.as_ref()?;
        if shown.key != self.key() {
            Some(tr!("the film, its place or the format changed: preview again"))
        } else if self.areas.is_empty() {
            Some(tr!("no frames: draw them on the preview"))
        } else {
            None
        }
    }

    /// The film, its place and its format.
    fn film_grid(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("scan-film").num_columns(2).min_col_width(84.0).show(ui, |ui| {
            let combo_label = ui.label(tr!("Film"));
            egui::ComboBox::from_id_salt("film").selected_text(self.film.name()).show_ui(ui, |ui| {
                for f in Film::ALL {
                    ui.selectable_value(&mut self.film, f, f.name());
                }
            }).response.labelled_by(combo_label.id);
            ui.end_row();
            let combo_label = ui.label(tr!("Film on"));
            egui::ComboBox::from_id_salt("source")
                .selected_text(if self.glass { tr!("Glass") } else { tr!("Holder") })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.glass, false, tr!("Holder"));
                    ui.selectable_value(&mut self.glass, true, tr!("Glass"));
                })
                .response
                .labelled_by(combo_label.id)
                .on_hover_text(tr!("Holder: film in the holders. Glass: film laid on the glass (8x10 and other sheets), focused on the glass, without infrared cleaning"));
            ui.end_row();
            let combo_label = ui.label(tr!("Format"));
            egui::ComboBox::from_id_salt("format").selected_text(if self.frame_size == "auto" { tr!("auto").to_string() } else { self.frame_size.clone() }).show_ui(ui, |ui| {
                for name in std::iter::once("auto").chain(plenka_filmscan::frames::FRAME_SIZES.iter().map(|f| f.0)) {
                    ui.selectable_value(&mut self.frame_size, name.to_string(), if name == "auto" { tr!("auto") } else { name });
                }
            }).response.labelled_by(combo_label.id);
            ui.end_row();
        });
    }

    /// The preview's resolution.
    fn preview_grid(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("scan-preview").num_columns(2).min_col_width(84.0).show(ui, |ui| {
            let combo_label = ui.label(tr!("Preview at"));
            egui::ComboBox::from_id_salt("preview-resolution").selected_text(format!("{} dpi", self.preview_resolution)).show_ui(ui, |ui| {
                for &r in PREVIEW_RESOLUTIONS {
                    ui.selectable_value(&mut self.preview_resolution, r, format!("{r} dpi"));
                }
            }).response.labelled_by(combo_label.id).on_hover_text(tr!("The holder's preview: finer to place the frames by hand, slower"));
            ui.end_row();
        });
    }

    /// How the frames are scanned: resolution, samples, infrared.
    fn quality_grid(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("scan-quality").num_columns(2).min_col_width(84.0).show(ui, |ui| {
            let combo_label = ui.label(tr!("Resolution"));
            ui.horizontal(|ui| {
                let custom = self.custom_resolution || !RESOLUTIONS.contains(&self.resolution);
                let shown = if custom { tr!("Custom…").to_string() } else { format!("{} dpi", self.resolution) };
                egui::ComboBox::from_id_salt("resolution").selected_text(shown).show_ui(ui, |ui| {
                    for &r in RESOLUTIONS {
                        if ui.selectable_label(!custom && self.resolution == r, format!("{r} dpi")).clicked() {
                            (self.resolution, self.custom_resolution) = (r, false);
                        }
                    }
                    if ui.selectable_label(custom, tr!("Custom…")).clicked() {
                        self.custom_resolution = true;
                    }
                }).response.labelled_by(combo_label.id);
                if custom {
                    // Not while typing: "3" on the way to 3000 is no choice.
                    ui.add(egui::DragValue::new(&mut self.resolution).range(RESOLUTION_DPI).speed(10).suffix(" dpi").update_while_editing(false))
                        .labelled_by(combo_label.id)
                        .on_hover_text(tr!("Any other resolution: type it here"));
                }
            });
            ui.end_row();
            let combo_label = ui.label(tr!("Multisampling"));
            egui::ComboBox::from_id_salt("samples")
                .selected_text(if self.samples == 1 { tr!("off").to_string() } else { format!("{}x", self.samples) })
                .show_ui(ui, |ui| {
                    for n in 1..=4u32 {
                        ui.selectable_value(&mut self.samples, n, if n == 1 { tr!("off").to_string() } else { format!("{n}x") });
                    }
                })
                .response
                .labelled_by(combo_label.id)
                .on_hover_text(tr!("Each line read several times and averaged: less noise in the shadows, as many times slower"));
            ui.end_row();
            ui.label("");
            // Off where it cannot be, the choice kept for the next color film.
            let can = self.film != Film::Bw && !self.glass;
            let mut ice = self.ice && can;
            let check = ui.add_enabled_ui(can, |ui| crate::widgets::checkbox(ui, &mut ice, tr!("Infrared cleaning"))).inner;
            if check.changed() {
                self.ice = ice;
            }
            check.on_hover_text(tr!("Digital ICE: an infrared pass finds the dust (not for silver B&W film, which blocks infrared, nor on the glass)"));
            ui.end_row();
        });
    }

    /// The detection's settings, folded.
    fn detection(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(tr!("Detection")).id_salt("detection").show(ui, |ui| {
            egui::Grid::new("scan-detection").num_columns(2).min_col_width(84.0).show(ui, |ui| {
                let label = ui.label(tr!("Margin"));
                ui.add(egui::DragValue::new(&mut self.margin).range(MARGIN_MM).speed(0.1).fixed_decimals(1).suffix(" mm"))
                    .labelled_by(label.id)
                    .on_hover_text(tr!("Film kept around each frame found (negative: inside it); at the next preview"));
                ui.end_row();
                let label = ui.label(tr!("Shortest frame"));
                ui.add(egui::DragValue::new(&mut self.min_frame).range(MIN_FRAME_MM).speed(0.5).fixed_decimals(0).suffix(" mm"))
                    .labelled_by(label.id)
                    .on_hover_text(tr!("Shorter pieces of film are not frames; at the next preview"));
                ui.end_row();
            });
        });
    }

    /// The step to do now, of those the panel shows.
    /// None without a roll: its folder comes first, in the middle of the window.
    fn step(&self) -> usize {
        if self.folder.is_none() {
            return 0;
        }
        match (self.previewed(), self.not_ready()) {
            (false, _) => 2,
            (true, None) => 4,
            // Another film, or none found: previewed again, or drawn.
            (true, Some(_)) if self.areas.is_empty() && self.shown.as_ref().is_some_and(|s| s.key == self.key()) => 3,
            (true, Some(_)) => 2,
        }
    }

    /// After a preview: the frames found, and the selected one.
    fn frames_found(&mut self, ui: &mut egui::Ui, idle: bool) {
        let Some((_, first)) = self.batch().filter(|_| self.previewed()) else {
            ui.label(egui::RichText::new(tr!("The preview shows those found, to correct before the scan.")).weak());
            return;
        };
        let n = self.areas.len() as u32;
        if n > 0 {
            ui.label(match (first > 1, n) {
                (true, 1) => tr!("Frame {} of the roll", first),
                (true, _) => tr!("Frames {} to {} of the roll", first, first + n - 1),
                (false, 1) => tr!("1 frame").to_string(),
                (false, _) => tr!("{} frames", n),
            });
        }
        egui::CollapsingHeader::new(tr!("Editing the frames")).id_salt("scan-editing").show(ui, |ui| {
            ui.label(egui::RichText::new(tr!("Drag a frame to move it, its edges to resize it; drag on the holder to add one; Delete removes the selected one, the arrows move it (Shift: 1 mm). Scroll or + - to zoom; drag with Space held or the right button to move the view.")).weak());
        });
        if let Some(i) = self.selected.filter(|&i| i < self.areas.len()) {
            let (_, _, w, h) = self.areas[i];
            ui.horizontal(|ui| {
                ui.label(tr!("Frame {}: {} mm", first as usize + i, format!("{w:.1} x {h:.1}")));
                if ui.add_enabled(idle, egui::Button::new(tr!("Remove"))).clicked() {
                    self.remove(i);
                }
            });
        }
        if let Some(why) = self.not_ready() {
            ui.label(why);
        }
    }

    /// The scan's settings and actions, for the side panel: the steps in
    /// their order, the one to do now marked.
    pub fn controls(&mut self, ui: &mut egui::Ui, tx: &std::sync::mpsc::Sender<Msg>) {
        let ctx = ui.ctx().clone();
        ui.heading(tr!("Scan a roll"));
        ui.label(egui::RichText::new(tr!("Film in the holder or on the glass, the scanner plugged in and free.")).weak());
        if self.folder.is_none() {
            ui.label(tr!("Open or create a roll first: its folder receives the scans."));
        }
        let idle = !self.busy();
        let now = self.step();
        step_heading(ui, 1, tr!("Film"), now);
        ui.add_enabled_ui(idle, |ui| self.film_grid(ui));
        step_heading(ui, 2, tr!("Preview"), now);
        ui.add_enabled_ui(idle, |ui| {
            self.preview_grid(ui);
            self.detection(ui);
        });
        let what = if self.glass { tr!("Scan the glass at {} dpi and find the frames", self.preview_resolution) } else { tr!("Scan the holder at {} dpi and find the frames", self.preview_resolution) };
        let hover = keymap::hint(what, Act::Preview);
        // In the accent while it is what to do.
        let can = idle && self.folder.is_some();
        let preview = if now == 2 {
            crate::widgets::primary_button(ui, can, tr!("Preview"), true)
        } else {
            ui.add_enabled_ui(can, |ui| ui.add_sized(action_size(ui), egui::Button::new(tr!("Preview")))).inner
        };
        if preview.on_hover_text(hover).clicked() {
            self.preview(tx, &ctx);
        }
        step_heading(ui, 3, tr!("Frames"), now);
        self.frames_found(ui, idle);
        step_heading(ui, 4, tr!("Scan"), now);
        ui.add_enabled_ui(idle, |ui| self.quality_grid(ui));
        if let Some(dir) = &self.folder {
            ui.label(egui::RichText::new(destination(dir)).weak());
        }
        let text = match self.areas.len() {
            0 => tr!("Scan the frames").to_string(),
            1 => tr!("Scan 1 frame").to_string(),
            n => tr!("Scan {} frames", n),
        };
        let ready = self.ready();
        let hover = keymap::hint(tr!("Each frame at the resolution set, into the roll's folder"), Act::Scan);
        let scan = if now == 4 {
            crate::widgets::primary_button(ui, ready, &text, true)
        } else {
            ui.add_enabled_ui(ready, |ui| ui.add_sized(action_size(ui), egui::Button::new(text))).inner
        };
        if scan.on_hover_text(hover).clicked() {
            self.scan(tx, &ctx);
        }
        self.progress(ui, tx, &ctx);
        match &self.status {
            Some(Ok(s)) => {
                ui.label(s);
            }
            Some(Err(e)) => {
                crate::app::notice::error(ui, e.clone());
            }
            None => {}
        }
    }

    /// What the scan is doing, and its Stop button.
    pub fn progress(&mut self, ui: &mut egui::Ui, tx: &std::sync::mpsc::Sender<Msg>, ctx: &egui::Context) {
        match &self.job {
            Some(Job::Preview) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr!("preview"));
                });
            }
            Some(Job::Frames { at, count, percent, .. }) => {
                let done = (*at as f64 + percent / 100.0) / (*count).max(1) as f64;
                ui.add(egui::ProgressBar::new(done as f32).desired_width(200.0).text(tr!("scanning frame {} of {}, {} %", at + 1, count, format!("{percent:.0}"))));
            }
            Some(Job::Eject) => {
                ui.spinner();
            }
            None => {}
        }
        if let Some(what) = self.asked {
            ui.strong(i18n::t(what));
        }
        if self.ejects && !self.busy() && ui.button(tr!("Eject the holder")).on_hover_text(tr!("The scanner gives the film holder back")).clicked() {
            self.job = Some(Job::Eject);
            self.status = None;
            let to = self.job_report(tx, ctx);
            work::eject(to);
        }
        if self.busy() && !matches!(self.job, Some(Job::Eject)) && ui.button(tr!("Stop scan")).on_hover_text(tr!("The frames scanned are kept")).clicked() {
            self.stop();
        }
    }

    /// Stop the preview or the scan under way.
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub fn size_mm(&self) -> Option<(f64, f64)> {
        self.shown.as_ref().map(|s| s.size_mm)
    }

    fn remove(&mut self, i: usize) {
        self.areas.remove(i);
        self.selected = None;
        self.editor.drop_drag();
    }

    /// The holder's preview with the frames on it, to edit.
    pub fn preview_ui(&mut self, ui: &mut egui::Ui) {
        let Some(shown) = &self.shown else {
            ui.centered_and_justified(|ui| {
                if matches!(self.job, Some(Job::Preview)) {
                    ui.spinner();
                } else {
                    ui.label(tr!("Preview the holder to find the frames."));
                }
            });
            return;
        };
        let size_mm = shown.size_mm;
        let size = shown.texture.resolution_vec2();
        let texture = shown.texture.id();
        let idle = !self.busy();
        let (area, img, scale, resp) = canvas(ui, &mut self.zoom, size, None, (crate::rects::SCAN_FILL, None), &|_, _, _| idle);
        let painter = ui.painter_at(area);
        painter.image(texture, img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        let at = Placed { img, size_mm };
        #[cfg(test)]
        {
            self.on_screen = Some(img);
        }
        if !idle {
            // A job began: its end changes the frames.
            self.editor.drop_drag();
        } else {
            self.editor.edit(ui, &resp, &at, &mut self.areas, &mut self.selected);
        }
        let keys = idle && !ui.ctx().egui_wants_keyboard_input();
        if keys
            && keymap::pressed(ui.ctx(), Act::RemoveArea, keymap::place::SCAN)
            && let Some(i) = self.selected
        {
            self.remove(i);
        }
        // The arrows move the selected frame: 0.1 mm, 1 mm with Shift.
        if keys && let Some(i) = self.selected.filter(|&i| i < self.areas.len()) {
            let (dx, dy) = ui.input_mut(|inp| {
                let mm = if inp.modifiers.shift { 1.0 } else { 0.1 };
                let mut n = |k| inp.count_and_consume_key(egui::Modifiers::NONE, k) as f64 * mm;
                (n(egui::Key::ArrowRight) - n(egui::Key::ArrowLeft), n(egui::Key::ArrowDown) - n(egui::Key::ArrowUp))
            });
            if dx != 0.0 || dy != 0.0 {
                self.areas[i] = crate::rects::moved(self.areas[i], (dx, dy), size_mm);
            }
        }
        let first = self.batch().map_or(1, |b| b.1);
        let scanning = match self.job {
            Some(Job::Frames { at, .. }) => Some(at),
            _ => None,
        };
        for (i, a) in self.areas.iter().enumerate() {
            let r = at.on_screen(a);
            let (color, width) = if self.selected == Some(i) || scanning == Some(i) {
                (egui::Color32::from_rgb(80, 200, 255), 2.5)
            } else {
                (egui::Color32::from_rgb(255, 200, 40), 1.5)
            };
            painter.rect_stroke(r, 0.0, egui::Stroke::new(width + over::HALO, over::SHADOW), egui::StrokeKind::Middle);
            painter.rect_stroke(r, 0.0, egui::Stroke::new(width, color), egui::StrokeKind::Middle);
            let galley = painter.layout_no_wrap(format!("{}", first as usize + i), egui::FontId::proportional(crate::look::TEXT), egui::Color32::BLACK);
            let at = r.left_top() + egui::vec2(3.0, 3.0);
            painter.rect_filled(egui::Rect::from_min_size(at - egui::vec2(2.0, 1.0), galley.size() + egui::vec2(4.0, 2.0)), 2.0, color);
            painter.galley(at, galley, egui::Color32::BLACK);
        }
        zoom_label(&painter, area, scale);
    }
}

/// The heading of step `n`, its number in a disc, filled for the one to do
/// `now`.
fn step_heading(ui: &mut egui::Ui, n: usize, title: &str, now: usize) {
    use crate::look;
    ui.add_space(look::GAP);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(20.0), egui::Sense::hover());
        let v = ui.visuals();
        let (fill, color) = if n == now { (v.selection.bg_fill, v.selection.stroke.color) } else { (v.widgets.inactive.weak_bg_fill, v.text_color()) };
        ui.painter().circle_filled(rect.center(), 9.0, fill);
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, n.to_string(), egui::FontId::proportional(look::SMALL), color);
        crate::widgets::heading(ui, title);
    });
}

/// The size of the screen's Preview button: the panel's width, taller than
/// a button, as Scan's.
fn action_size(ui: &egui::Ui) -> egui::Vec2 {
    egui::vec2(ui.available_width(), 30.0)
}

/// Ask for a folder (the system's dialog, where one can be created too),
/// starting at `from` or its nearest existing parent.
pub fn pick_folder(from: &str) -> Option<PathBuf> {
    // No dialog in the tests.
    if cfg!(test) {
        return None;
    }
    let mut start = PathBuf::from(from.trim());
    while !start.as_os_str().is_empty() && !start.is_dir() {
        start = start.parent().map(PathBuf::from).unwrap_or_default();
    }
    let dialog = rfd::FileDialog::new();
    let dialog = if start.as_os_str().is_empty() { dialog } else { dialog.set_directory(&start) };
    dialog.pick_folder()
}

/// Where the scans of the roll in `dir` go, in words: the files' names,
/// the folder (created when missing), and the frame this batch starts at.
fn destination(dir: &Path) -> String {
    let dir = if dir.is_absolute() { dir.to_path_buf() } else { std::env::current_dir().map(|c| c.join(dir)).unwrap_or_else(|_| dir.to_path_buf()) };
    let prefix = plenka_roll::files::folder_prefix(&dir);
    let name = |n: &str| plenka_roll::files::roll_file(&prefix, n).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let mut lines = vec![tr!("Scans: {0}, {1}… in {2}", name("01.tiff"), name("02.tiff"), dir.display())];
    if !dir.exists() {
        lines.push(tr!("The folder is created.").into());
    } else {
        let earlier = plenka_roll::files::scanned_frames(&prefix);
        if let Some((last, _)) = earlier.last() {
            lines.push(tr!("{} scans there already: this batch starts at frame {}.", earlier.len(), last + 1));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use plenka_roll::settings::{FilmArg, FilmSourceArg, ModeArg};

    /// Film on the glass: area 2, never an infrared pass.
    #[test]
    fn film_on_the_glass_has_no_infrared() {
        let mut s = ScanScreen::new(work::usb_scanner());
        (s.film, s.ice) = (Film::Color, true);
        let a = s.args("roll/roll").unwrap();
        assert!(a.ice && a.source == FilmSourceArg::Holder);
        s.glass = true;
        let a = s.args("roll/roll").unwrap();
        assert!(!a.ice && a.source == FilmSourceArg::Glass);
        assert!(s.choices().glass);
    }

    /// Slides: raw transmission in color, infrared allowed, dark gaps.
    #[test]
    fn each_film_is_scanned_as_itself() {
        let mut s = ScanScreen::new(work::usb_scanner());
        s.ice = true;
        for (film, arg, mode, ice) in [
            (Film::Color, FilmArg::Color, ModeArg::Color, true),
            (Film::Bw, FilmArg::Bw, ModeArg::Gray, false),
            (Film::Slide, FilmArg::Slide, ModeArg::Color, true),
        ] {
            s.film = film;
            let a = s.args("roll/roll").unwrap();
            assert!(a.detect.film == arg && a.mode == mode && a.ice == ice, "{film:?}");
        }
    }

    /// The scan's messages: the preview, each frame, the end; an error
    /// keeps the frames scanned and goes on with the others.
    #[test]
    fn a_batch_s_messages() {
        let ctx = egui::Context::default();
        let mut s = ScanScreen::new(work::usb_scanner());
        (s.film, s.frame_size) = (Film::Slide, "135".into());
        s.set_folder(Some(Path::new("roll")));
        let image = egui::ColorImage::new([100, 50], vec![egui::Color32::GRAY; 5000]);
        let areas = vec![(1.0, 1.0, 24.0, 36.0), (30.0, 1.0, 24.0, 36.0), (60.0, 1.0, 24.0, 36.0)];
        let preview = |areas: Vec<AreaMm>| Msg::HolderPreview(Ok(HolderPreview { image: image.clone(), dpi: 100.0, areas, black: Some([0.001; 3]), ejects: true }));
        s.job = Some(Job::Preview);
        assert!(s.receive(preview(Vec::new()), &ctx).ok().unwrap().is_none());
        assert_eq!(s.status, Some(Ok("no frames found: draw them on the preview".into())));
        assert_eq!(s.not_ready(), Some("no frames: draw them on the preview"));
        s.receive(preview(areas.clone()), &ctx).ok().unwrap();
        assert!(s.previewed() && s.ready() && s.status.is_none());
        assert!((s.shown.as_ref().unwrap().size_mm.0 - 25.4).abs() < 1e-9);

        // The first frame, written while the second is scanned, then the
        // third, which fails half way; the
        // frames go to the batch's folder whatever roll is opened meanwhile.
        s.running = Some(("roll/roll".into(), 1));
        s.set_folder(Some(Path::new("other")));
        s.receive(Msg::ScanFrame { index: 0, count: 3 }, &ctx).ok().unwrap();
        s.receive(Msg::Transfer(40.0), &ctx).ok().unwrap();
        assert!(matches!(s.job, Some(Job::Frames { at: 0, percent: 40.0, .. })));
        s.receive(Msg::ScanFrame { index: 1, count: 3 }, &ctx).ok().unwrap();
        let first = s.receive(Msg::FrameScanned("roll/roll-01.tiff".into()), &ctx).ok().unwrap().unwrap();
        assert!(first.first && first.dir == Path::new("roll") && first.slide && first.black == Some([0.001; 3]) && first.frame_size.as_deref() == Some("135"));
        s.receive(Msg::ScanFrame { index: 2, count: 3 }, &ctx).ok().unwrap();
        assert!(!s.receive(Msg::FrameScanned("roll/roll-02.tiff".into()), &ctx).ok().unwrap().unwrap().first);
        s.receive(Msg::ScanDone(Err("the scanner stopped".into())), &ctx).ok().unwrap();
        assert_eq!(s.status, Some(Err("the scanner stopped (2 frames scanned and kept)".into())));
        assert_eq!((s.areas.len(), s.running.is_none(), s.busy()), (1, true, false));
        // Scanned again: the rest, then the next batch starts afresh.
        s.receive(Msg::ScanDone(Ok(())), &ctx).ok().unwrap();
        assert_eq!(s.status, Some(Ok("1 frame scanned".into())));
        assert!(!s.previewed() && s.areas.is_empty());
        s.receive(Msg::HolderPreview(Err("no scanner".into())), &ctx).ok().unwrap();
        assert_eq!(s.status, Some(Err("no scanner".into())));
        assert!(matches!(s.receive(Msg::Transfer(1.0), &ctx), Ok(None)));
        assert!(matches!(s.receive(Msg::Line("x".into()), &ctx), Err(Msg::Line(_))));
    }

    /// What a scanner asks is shown until the work goes on, and its holder
    /// given back.
    #[test]
    fn a_holder_asked_for_and_given_back() {
        let ctx = egui::Context::default();
        let mut s = ScanScreen::new(work::usb_scanner());
        s.job = Some(Job::Preview);
        s.receive(Msg::Ask(plenka_roll::plustek::ASKS[1]), &ctx).ok().unwrap();
        assert_eq!(s.asked, Some(plenka_roll::plustek::ASKS[1]));
        s.receive(Msg::Transfer(1.0), &ctx).ok().unwrap();
        assert!(s.asked.is_none() && s.busy());
        s.job = Some(Job::Eject);
        s.receive(Msg::Ejected(Ok(plenka_roll::plustek::EJECTED[0])), &ctx).ok().unwrap();
        assert_eq!((s.busy(), s.status.clone()), (false, Some(Ok(plenka_roll::plustek::EJECTED[0].into()))));
        s.receive(Msg::Ejected(Err("no scanner".into())), &ctx).ok().unwrap();
        assert_eq!(s.status, Some(Err("no scanner".into())));
    }

    /// The choices kept from the last time, those no longer valid left out.
    #[test]
    fn choices_kept_if_valid() {
        let mut s = ScanScreen::new(work::usb_scanner());
        let mine = Choices { film: Film::Bw, glass: true, frame_size: "6x7".into(), resolution: 3200, preview_resolution: 200, samples: 2, ice: false, margin: 1.0, min_frame: 20.0 };
        s.choose(mine.clone());
        assert_eq!(s.choices(), mine);
        s.choose(Choices { frame_size: "9x9".into(), resolution: 1, preview_resolution: 150, samples: 9, margin: 1e9, min_frame: -1.0, ..Choices::default() });
        let kept = s.choices();
        assert_eq!((kept.frame_size.as_str(), kept.resolution, kept.preview_resolution, kept.samples), ("6x7", 3200, 200, 2));
        assert_eq!((kept.margin, kept.min_frame, kept.film), (1.0, 20.0, Film::Color));
        assert_eq!(s.args("roll/roll").unwrap().detect.frame_size.map(|f| f.along_mm), Some(69.5));
        assert_eq!(Film::ALL.map(Film::name), ["Color negative", "B&W negative", "Slide"]);
    }
}
