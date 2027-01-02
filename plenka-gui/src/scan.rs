// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Scanning a roll: the holder's preview, the frames found on it (moved,
//! resized, added or removed by hand), then each frame scanned into the
//! folder of the roll open, numbered on after the scans already there.

mod camera;
mod preview;
mod tether;

use crate::i18n::{self, tr};
use crate::keymap::{self, Act};
use crate::rects::{shown_size, Editor, Zoom};
use preview::{drawing, previewing};
use crate::work::{self, HolderPreview, Lister, Msg, Opener, Orient, ToApp};
use eframe::egui;
use plenka_drivers::canon::holder;
use plenka_filmscan::frames::Fit;
use plenka_roll::device::{Can, Connected};
use plenka_roll::import::ImportArgs;
use plenka_roll::scanning;
use plenka_roll::settings::ScanFramesArgs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use plenka_roll::settings::AreaMm;

/// Why a frame found is to be looked at before the scan.
const DOUBTS: [&str; 3] = ["smaller than the others, cut at the edge?", "no picture seen there", "cut from a longer run, its edges are a guess"];
/// A frame under this share of the usual one's area is short. The last of a
/// strip, at the end of the holder's window, is 91 % of it on the sample rolls.
const SHORT: f64 = 0.88;

/// The smallest frame, mm.
const MIN_MM: f64 = 5.0;

/// The usual ones; any other in `RESOLUTION_DPI` can be typed.
pub const RESOLUTIONS: &[u32] = &[800, 1200, 1600, 2400, 3200, 4800, 6400];
pub const RESOLUTION_DPI: std::ops::RangeInclusive<u32> = 100..=7200;
/// The finest a scanner is asked for: its own, the finest of the usual ones
/// where it takes any.
fn finest(can: Can) -> u32 {
    resolutions(can).into_iter().max().unwrap_or(*RESOLUTION_DPI.end())
}
/// Those offered for a scanner: its own, the usual ones where it takes any.
fn resolutions(can: Can) -> Vec<u32> {
    let own = if can.resolutions.is_empty() { RESOLUTIONS } else { can.resolutions };
    own.iter().copied().filter(|r| RESOLUTION_DPI.contains(r)).collect()
}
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
    /// Since when; percent sent, once the scanner sends.
    Preview { since: Instant, percent: Option<f64> },
    /// The holder is being given back.
    Eject,
    /// `at`: the frame being scanned; `written`: the frames whose files
    /// are, the one before `at` often still being written.
    Frames { at: usize, count: usize, percent: f64, written: usize },
    /// A camera's folder watched, its pictures imported so: how many are, and the one
    /// being.
    Watch { args: Box<ImportArgs>, taken: usize, now: Option<String> },
}

/// The preview shown, and what it was scanned for.
struct Shown {
    texture: egui::TextureHandle,
    /// Its size, mm.
    size_mm: (f64, f64),
    /// The film, the place and the format it was detected for.
    key: Key,
    /// The scanner chosen then (`ScanScreen::on`: the one it was made on).
    chosen: Option<String>,
    /// Its file; None: a drawing of the holder's pictures, no preview made.
    path: Option<PathBuf>,
}

/// What the scans took, for the time the next ones will: by scanner and
/// settings (`ScanScreen::pace_of`), seconds per mm the carriage goes, the
/// latest first.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Paces(Vec<(String, f64)>);

impl Paces {
    /// How many are kept.
    const KEPT: usize = 50;

    fn learn(&mut self, of: String, pace: f64) {
        if pace.is_finite() && pace > 0.0 {
            self.0.retain(|p| p.0 != of);
            self.0.insert(0, (of, pace));
            self.0.truncate(Self::KEPT);
        }
    }

    fn get(&self, of: &str) -> Option<f64> {
        self.0.iter().find(|p| p.0 == of).map(|p| p.1).filter(|p| p.is_finite() && *p > 0.0)
    }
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
    /// With the first frame: the batch it is of.
    pub batch: Option<Batch>,
    /// A camera's picture, imported so: the settings it needs are the application's to
    /// write.
    pub imported: Option<Box<ImportArgs>>,
    /// What to tell of it.
    pub warning: Option<String>,
}

/// The frames a batch scans, and the holder's preview they were found on.
#[derive(Clone, Debug)]
pub struct Batch {
    pub preview: PathBuf,
    pub frames: Vec<(PathBuf, AreaMm)>,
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
    /// The preview shown turned: quarters, clockwise.
    pub turned: u8,
    /// The scanner chosen among several, as `--device` takes it.
    pub device: Option<String>,
    /// A camera instead of a scanner, driven or its folder watched, that folder, its raw files
    /// kept.
    pub camera: bool,
    pub driven: bool,
    pub watched: Option<PathBuf>,
    pub keep_raw: bool,
}

impl Default for Choices {
    fn default() -> Choices {
        Choices { film: Film::Color, glass: false, frame_size: "auto".into(), resolution: 2400, preview_resolution: 100, samples: 1, ice: true, margin: 1.0, min_frame: 15.0, turned: 0, device: None, camera: false, driven: true, watched: None, keep_raw: false }
    }
}

pub struct ScanScreen {
    /// The roll open, where the scans go (`App::open` sets it).
    folder: Option<PathBuf>,
    /// What was in it a moment ago ([`ScanScreen::there`]).
    listed: std::cell::RefCell<Option<There>>,
    /// The roll's scans are being protected or repaired: none is added
    /// meanwhile.
    pub held: bool,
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
    /// How detection found the frames, by their place: one moved since has
    /// been looked at.
    fits: Vec<(AreaMm, Fit)>,
    /// The scanner chosen (`Choices::device`); None: the first one.
    pub device: Option<String>,
    /// The scanners plugged in, once listed.
    connected: Option<Vec<Connected>>,
    /// The pass the panel was last shown at: listed again when it comes back.
    shown_at: Option<u64>,
    /// The scanner of the last preview: its model, and what `--device` calls
    /// it, for the frames to be scanned on the same.
    scanner: Option<String>,
    on: Option<String>,
    pub paces: Paces,
    /// When the batch under way began its first frame.
    began: Option<Instant>,
    /// What the scan makes, in words, and what for (`takes`).
    made: Option<(Choices, Can, Vec<AreaMm>, i18n::Lang, String)>,
    /// The batch under way: `<folder>/<name>`, and its first frame's
    /// number (its own, should another roll be opened meanwhile).
    running: Option<(String, u32)>,
    editor: Editor,
    /// Where the holder's preview was drawn.
    #[cfg(test)]
    pub on_screen: Option<egui::Rect>,
    zoom: Zoom,
    /// How the preview is shown, never mirrored; the frames (`areas`) stay in
    /// the scanner's axes.
    turned: Orient,
    job: Option<Job>,
    /// What the person has to do for the work to go on.
    asked: Option<&'static str>,
    /// The holder the frames are placed on, if it is one of those known.
    placed_on: Option<plenka_drivers::scanner::Pictures>,
    /// The scanner's lamp is waited for.
    warming: bool,
    cancel: Arc<AtomicBool>,
    pub status: Option<Result<String, String>>,
    pub opener: Opener,
    pub lister: Lister,
    /// A camera in the scanner's place.
    pub camera: camera::Camera,
}

/// The texts of the scanner's requests, for the translation.
#[cfg(test)]
pub(crate) fn texts() -> Vec<&'static str> {
    [&plenka_roll::plustek::ASKS[..], &plenka_roll::plustek::EJECTED, &DOUBTS].concat()
}

impl ScanScreen {
    pub fn new(opener: Opener) -> ScanScreen {
        let c = Choices::default();
        ScanScreen {
            folder: None,
            listed: Default::default(),
            held: false,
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
            fits: Vec::new(),
            device: c.device,
            connected: None,
            shown_at: None,
            scanner: None,
            on: None,
            paces: Paces::default(),
            began: None,
            made: None,
            running: None,
            editor: Editor::new(true, MIN_MM),
            #[cfg(test)]
            on_screen: None,
            zoom: Zoom::default(),
            turned: Orient::default(),
            job: None,
            asked: None,
            warming: false,
            placed_on: None,
            cancel: Arc::new(AtomicBool::new(false)),
            status: None,
            opener,
            lister: work::usb_scanners(),
            camera: camera::Camera::default(),
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// As while frames are scanned, or at rest again.
    #[cfg(test)]
    pub fn pretend_busy(&mut self, busy: bool) {
        self.job = busy.then_some(Job::Frames { at: 1, count: 4, percent: 0.0, written: 1 });
    }

    /// What the work says from another screen: the frame being scanned, or
    /// that the scanner asks for something.
    pub fn badge(&self) -> Option<String> {
        if self.asked.is_some() {
            return Some("!".into());
        }
        match &self.job {
            Some(Job::Frames { at, count, .. }) => Some(format!("{}/{count}", at + 1)),
            Some(Job::Preview { .. } | Job::Eject) => Some("…".into()),
            Some(Job::Watch { taken, .. }) => Some(if *taken == 0 { "…".into() } else { taken.to_string() }),
            None => None,
        }
    }

    /// The roll open: the next batch goes there (a batch under way goes
    /// on into its own; a folder is watched for the roll open alone).
    pub fn set_folder(&mut self, dir: Option<&Path>) {
        if self.watching() && self.folder.as_deref() != dir {
            self.stop();
        }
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
        self.there().map(|t| (t.prefix, t.last + 1))
    }

    /// What is in the roll's folder, for the panel: listed again after a while or a
    /// message, not for each picture drawn, which a disk on the network would hold.
    fn there(&self) -> Option<There> {
        const GOOD: Duration = Duration::from_secs(1);
        let folder = self.folder.as_deref()?;
        let mut listed = self.listed.borrow_mut();
        if listed.as_ref().is_none_or(|t| t.folder != folder || t.at.elapsed() > GOOD) {
            *listed = Some(There::of(folder));
        }
        listed.clone()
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
            turned: self.turned.quarters,
            device: self.device.clone(),
            camera: self.camera.chosen,
            driven: self.camera.driven,
            watched: self.camera.folder.clone(),
            keep_raw: self.camera.keep_raw,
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
        self.turned.quarters = c.turned % 4;
        self.device = c.device;
        (self.camera.chosen, self.camera.driven, self.camera.folder, self.camera.keep_raw) = (c.camera, c.driven, c.watched, c.keep_raw);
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

    /// Whether the preview can be seen turned.
    pub fn can_turn(&self) -> bool {
        !self.camera.chosen && self.previewed()
    }

    /// Whether the holder can be previewed now.
    pub fn can_preview(&self) -> bool {
        !self.camera.chosen && !self.busy() && self.folder.is_some()
    }

    /// Whether a picture can be taken, or the folder of a camera watched.
    pub fn can_shoot(&self) -> bool {
        self.camera.chosen && if self.driving() { !self.shooting() } else { self.cannot_watch().is_none() }
    }

    /// Whether the scanner can give its holder back now.
    pub fn can_eject(&self) -> bool {
        !self.camera.chosen && !self.busy() && self.ejector().is_some()
    }

    pub fn eject(&mut self, tx: &std::sync::mpsc::Sender<Msg>, ctx: &egui::Context) {
        let Some(ejector) = self.ejector().filter(|_| !self.busy()) else { return };
        self.job = Some(Job::Eject);
        self.status = None;
        let to = self.job_report(tx, ctx);
        work::eject(Some(ejector), to);
    }

    /// Whether a frame of the holder is chosen, and can be removed.
    pub fn area_chosen(&self) -> bool {
        !self.camera.chosen && self.previewed() && !self.busy() && self.selected.is_some_and(|i| i < self.areas.len())
    }

    /// The scan's settings, as `plenka scan-frames` takes them.
    pub(crate) fn args(&self, prefix: &str) -> anyhow::Result<ScanFramesArgs> {
        let resolution = self.resolution_read().to_string();
        let samples = self.samples_read().to_string();
        let preview = self.preview_resolution.to_string();
        let (margin, min_frame) = (format!("--margin={}", self.margin), self.min_frame.to_string());
        let mut o = vec!["--min-frame", &min_frame, &margin, "-r", &resolution, "--preview-resolution", &preview, "--samples", &samples, "-o", prefix];
        o.extend(self.film.options());
        if self.on_glass() {
            o.push("--source");
            o.push("glass");
        }
        if self.ice && self.can_infrared() {
            o.push("--ice");
        }
        if self.frame_size != "auto" {
            o.push("--frame-size");
            o.push(&self.frame_size);
        }
        let mut a = plenka_roll::scanning::scan_frames_args(&o)?;
        // Not parsed: one kept from another time may be anything.
        a.device.device = self.device.clone();
        Ok(a)
    }

    /// What the scanner to be used can do: the one chosen, else the first
    /// found. The choices it does not have are kept for another.
    fn can(&self) -> Can {
        self.used(self.connected.as_deref().unwrap_or_default()).map_or(Can::ALL, |c| c.can)
    }

    fn used<'a>(&self, all: &'a [Connected]) -> Option<&'a Connected> {
        all.iter().find(|c| Some(&c.id) == self.device.as_ref()).or(all.first())
    }

    /// The scanner to be used, if it can give its holder back.
    fn ejector(&self) -> Option<String> {
        self.used(self.connected.as_deref()?).filter(|c| c.can.ejects).map(|c| c.id.clone())
    }

    fn on_glass(&self) -> bool {
        self.glass && self.can().glass
    }

    fn can_infrared(&self) -> bool {
        self.film != Film::Bw && !self.on_glass() && self.can().infrared && !self.too_fine_for_infrared()
    }

    /// Whether the scanner has infrared, but not at this resolution.
    fn too_fine_for_infrared(&self) -> bool {
        self.can().infrared && self.resolution_read() > self.can().infrared_to
    }

    /// The resolution scanned at: a usual one the scanner does not have is
    /// its nearest; one typed is kept, up to the scanner's finest.
    fn resolution_read(&self) -> u32 {
        let offered = resolutions(self.can());
        if self.custom_resolution || offered.contains(&self.resolution) || !RESOLUTIONS.contains(&self.resolution) {
            return self.resolution.min(finest(self.can()));
        }
        offered.into_iter().min_by_key(|r| r.abs_diff(self.resolution)).unwrap_or(self.resolution)
    }

    fn samples_read(&self) -> u32 {
        if self.can().samples { self.samples } else { 1 }
    }

    fn key(&self) -> Key {
        (self.film, self.on_glass(), self.frame_size.clone())
    }

    /// Take a message of the scan's; give back the others.
    pub fn receive(&mut self, m: Msg, ctx: &egui::Context) -> Result<Option<Scanned>, Msg> {
        // A scan may have joined the folder.
        self.listed.take();
        // Whatever comes next, it is done (or given up).
        if matches!(m, Msg::Transfer(_) | Msg::HolderPreview(_) | Msg::ScanDone(_)) {
            self.asked = None;
            self.warming = false;
        }
        match m {
            Msg::Warming => self.warming = true,
            Msg::Ask(what) => self.asked = Some(what),
            Msg::Ejected(r) => {
                self.job = None;
                self.status = Some(r.map(|s| i18n::t(s).to_string()).or_else(|e| ended(&e, "")));
            }
            // Not listed: those of the last time stay, the preview says why.
            Msg::Scanners(r) => self.connected = r.ok().or(self.connected.take()),
            Msg::HolderPreview(r) => {
                self.job = None;
                match r {
                    Ok(p) => {
                        let HolderPreview { image, dpi, areas, black, fits, pictures, scanner, device, path } = *p;
                        self.placed_on = pictures;
                        (self.scanner, self.on) = (scanner, Some(device));
                        self.fits = areas.iter().copied().zip(fits).collect();
                        let [w, h] = image.resolution();
                        let size_mm = (w as f64 / dpi * 25.4, h as f64 / dpi * 25.4);
                        let texture = ctx.load_texture("holder-preview", image, egui::TextureOptions::LINEAR);
                        self.shown = Some(Shown { texture, size_mm, key: self.key(), chosen: self.device.clone(), path: Some(path) });
                        self.status = areas.is_empty().then(|| Ok(tr!("no frames found: draw them on the preview").to_string()));
                        (self.areas, self.black, self.selected, self.zoom) = (areas, black, None, Zoom::default());
                    }
                    Err(e) => self.status = Some(ended(&e, "")),
                }
            }
            Msg::ScanFrame { index, count } => {
                let written = match self.job {
                    Some(Job::Frames { written, .. }) if index > 0 => written,
                    _ => 0,
                };
                self.job = Some(Job::Frames { at: index, count, percent: 0.0, written });
                match index {
                    0 => self.began = Some(Instant::now()),
                    _ => self.learn_pace(index),
                }
            }
            Msg::Transfer(p) => match &mut self.job {
                Some(Job::Frames { percent, .. }) => *percent = p,
                Some(Job::Preview { percent, .. }) => *percent = Some(p),
                _ => {}
            },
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
                return Ok(Some(Scanned { path, first, dir, black: self.black, frame_size, slide: self.film == Film::Slide, batch: self.batch_seen().filter(|_| first), imported: None, warning: None }));
            }
            Msg::WatchBegins(path) => {
                if let Some(Job::Watch { now, .. }) = &mut self.job {
                    *now = Some(path.file_name().unwrap_or_default().to_string_lossy().into_owned());
                }
            }
            Msg::Watched { path, result } => return Ok(self.picture_came(&path, result)),
            Msg::WatchDone(r) => self.watched(r),
            Msg::Camera(t) => self.camera_told(*t),
            Msg::ScanDone(r) => {
                self.running = None;
                let written = match self.job.take() {
                    Some(Job::Frames { written, .. }) => written,
                    _ => 0,
                };
                match r {
                    Ok(()) => {
                        self.learn_pace(self.areas.len());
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
                        self.status = Some(ended(&e, &kept));
                    }
                }
            }
            other => return Err(other),
        }
        Ok(None)
    }

    /// The batch under way, as its preview shows it; None without a preview.
    pub(crate) fn batch_seen(&self) -> Option<Batch> {
        let ((prefix, first), shown) = (self.running.as_ref()?, self.shown.as_ref()?);
        let frames = self.areas.iter().zip(*first..).map(|(&area, n)| (plenka_roll::files::roll_file(prefix, &format!("{n:02}.tiff")), area)).collect();
        Some(Batch { preview: shown.path.clone()?, frames })
    }

    fn job_report(&mut self, tx: &std::sync::mpsc::Sender<Msg>, ctx: &egui::Context) -> ToApp {
        self.cancel = Arc::new(AtomicBool::new(false));
        ToApp { tx: tx.clone(), ctx: ctx.clone(), cancel: self.cancel.clone() }
    }

    /// Scan the holder's preview into the roll's folder (created if it is
    /// missing).
    pub fn preview(&mut self, tx: &std::sync::mpsc::Sender<Msg>, ctx: &egui::Context) {
        let Some(folder) = self.folder.clone() else {
            self.status = Some(Err(tr!("Create or open a roll first: its folder receives the scans.").into()));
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
                self.job = Some(Job::Preview { since: Instant::now(), percent: None });
                self.status = None;
                let to = self.job_report(tx, ctx);
                work::scan_preview(self.opener.clone(), self.lister.clone(), a, prefix, batch, to);
            }
            Err(e) => self.status = Some(Err(format!("{e:#}"))),
        }
    }

    /// Whether the holder's pictures are drawn, not previewed.
    fn drawn(&self) -> bool {
        self.shown.as_ref().is_some_and(|s| s.path.is_none())
    }

    /// Take the holder's pictures where they always are, without a preview.
    fn without_preview(&mut self, ctx: &egui::Context) {
        let all = self.connected.as_deref().unwrap_or_default();
        let Some(one) = self.used(all).filter(|c| c.can.pictures).cloned() else { return };
        self.areas = self.usual_pictures();
        self.placed_on = Some(self.holder().pictures());
        let size_mm = (holder::WIDTH as f64 / holder::DPI as f64 * 25.4, self.holder().height() as f64 / holder::DPI as f64 * 25.4);
        let texture = ctx.load_texture("holder-preview", drawing(&self.areas, size_mm), egui::TextureOptions::LINEAR);
        self.shown = Some(Shown { texture, size_mm, key: self.key(), chosen: self.device.clone(), path: None });
        (self.scanner, self.on) = (Some(one.name), Some(one.id));
        (self.fits, self.black, self.selected, self.zoom, self.status) = (Vec::new(), None, None, Zoom::default(), None);
    }

    /// The holder drawn: slides are in theirs. An uncut strip of them takes a
    /// preview.
    fn holder(&self) -> &'static holder::Holder {
        if self.film == Film::Slide { &holder::SLIDES } else { &holder::STRIP }
    }

    /// The holder's pictures for the format chosen.
    fn usual_pictures(&self) -> Vec<AreaMm> {
        let p = self.holder().pictures();
        scanning::in_mm(if self.frame_size == "xpan" && !p.wide.is_empty() { &p.wide } else { &p.areas })
    }

    /// Which of the holder's pictures are scanned, ticked.
    fn pictures_row(&mut self, ui: &mut egui::Ui, idle: bool) {
        let p = self.holder().pictures();
        ui.label(tr!("Pictures of the holder"));
        ui.add_enabled_ui(idle, |ui| ui.horizontal_wrapped(|ui| {
            for (i, area) in scanning::in_mm(&p.areas).into_iter().enumerate() {
                self.picture_tick(ui, area, (i + 1).to_string());
            }
        }));
        if p.wide.is_empty() {
            return;
        }
        let hint = tr!("A picture as long as two, such as an XPan's: scanned in three pieces, put together");
        ui.label(tr!("Panoramic, over two")).on_hover_text(hint);
        ui.add_enabled_ui(idle, |ui| ui.horizontal_wrapped(|ui| {
            for (i, area) in scanning::in_mm(&p.wide).into_iter().enumerate() {
                self.picture_tick(ui, area, format!("{}+{}", 2 * i + 1, 2 * i + 2)).on_hover_text(hint);
            }
        }));
    }

    /// Whether the picture at `area` is scanned; ticked, it takes the place of
    /// those it covers.
    fn picture_tick(&mut self, ui: &mut egui::Ui, area: AreaMm, label: String) -> egui::Response {
        let mut on = self.areas.contains(&area);
        let r = crate::widgets::checkbox(ui, &mut on, label);
        if r.changed() {
            // Two neighbours are less than a millimetre apart.
            let apart = |a: &AreaMm| a.1 + a.3 <= area.1 || area.1 + area.3 <= a.1;
            self.areas.retain(apart);
            if on {
                self.areas.push(area);
            }
            // The holder never moves back.
            self.areas.sort_by(|a, b| a.1.total_cmp(&b.1));
            self.selected = None;
        }
        r
    }

    /// Scan the frames.
    pub fn scan(&mut self, tx: &std::sync::mpsc::Sender<Msg>, ctx: &egui::Context) {
        // As it is now.
        self.listed.take();
        let Some((prefix, first)) = self.batch() else { return };
        match self.args(&prefix) {
            Ok(mut a) => {
                // The preview's, or none: the frames are placed on that one.
                a.device.device = self.on.clone();
                if self.drawn() {
                    self.black = (self.film != Film::Bw).then(|| self.holder().pictures().black);
                }
                self.running = Some((prefix.clone(), first));
                self.job = Some(Job::Frames { at: 0, count: self.areas.len(), percent: 0.0, written: 0 });
                self.status = None;
                let to = self.job_report(tx, ctx);
                work::scan_frames(self.opener.clone(), a, self.areas.clone(), self.placed_on.clone(), first, prefix, to);
            }
            Err(e) => self.status = Some(Err(format!("{e:#}"))),
        }
    }

    /// Whether the frames of the preview can be scanned now.
    pub fn ready(&self) -> bool {
        !self.camera.chosen && !self.busy() && self.folder.is_some() && self.previewed() && self.not_ready().is_none()
    }

    /// Whether the preview was made for another film, place or format, or on
    /// another scanner.
    fn stale(&self) -> bool {
        // Nothing was detected on a drawing.
        self.other_scanner() || self.shown.as_ref().is_some_and(|s| s.path.is_some() && s.key != self.key())
    }

    /// Whether another scanner was chosen since the preview.
    fn other_scanner(&self) -> bool {
        self.shown.as_ref().is_some_and(|s| s.chosen != self.device) && (self.device.is_none() || self.device != self.on)
    }

    /// The scanner and the settings the time of a scan depends on.
    fn pace_of(&self) -> Option<String> {
        let ice = self.ice && self.can_infrared();
        Some(format!("{}, {} dpi, {}, {}x{}", self.scanner.as_ref()?, self.resolution_read(), if self.film == Film::Bw { "gray" } else { "color" }, self.samples_read(), if ice { ", infrared" } else { "" }))
    }

    /// The batch's first `done` frames are scanned: how long they took.
    fn learn_pace(&mut self, done: usize) {
        let mm: f64 = self.areas.iter().take(done).map(|a| a.3).sum();
        if let (Some(began), Some(of), true) = (self.began, self.pace_of(), mm > 0.0) {
            self.paces.learn(of, began.elapsed().as_secs_f64() / mm);
        }
    }

    /// What the scan makes and how long it takes, in words: of the frames
    /// found, else of one of the format chosen. None when neither says.
    fn takes(&mut self) -> Option<String> {
        let found = self.previewed() && !self.stale() && !self.areas.is_empty();
        let areas = if found {
            self.areas.clone()
        } else {
            let f = plenka_filmscan::frames::FRAME_SIZES.iter().find(|f| f.0 == self.frame_size)?;
            vec![(0.0, 0.0, f.2, f.1)]
        };
        // Reading the options as the command line does is not for every frame drawn.
        let choices = self.choices();
        if !self.made.as_ref().is_some_and(|(c, can, a, l, _)| *c == choices && *can == self.can() && *a == areas && *l == i18n::lang()) {
            let args = self.args("x").ok()?;
            let all: Vec<_> = areas.iter().map(|&a| plenka_roll::scanning::frame_makes(&args, a)).collect();
            let (w, h, bytes) = all.iter().copied().max_by_key(|m| m.2)?;
            let (w, h, each) = (about(w), about(h), size(bytes));
            let text = match all.len() {
                1 => tr!("About {} x {} px a frame, {}", w, h, each),
                _ => tr!("About {} x {} px a frame, {}; {} in all", w, h, each, size(all.iter().map(|m| m.2).sum())),
            };
            self.made = Some((choices, self.can(), areas, i18n::lang(), text));
        }
        let (_, _, areas, _, text) = self.made.as_ref()?;
        let pace = self.pace_of().and_then(|of| self.paces.get(&of)).filter(|_| found);
        Some(match pace {
            Some(p) => format!("{text}\n{}", tr!("Time, by the last scans like this one: {}", lasting(p * areas.iter().map(|a| a.3).sum::<f64>()))),
            None => text.clone(),
        })
    }

    /// The frames to look at before the scan, by their place, and why.
    fn doubts(&self) -> Vec<(usize, &'static str)> {
        let mut sizes: Vec<f64> = self.areas.iter().map(|a| a.2 * a.3).collect();
        sizes.sort_by(f64::total_cmp);
        let usual = sizes.get(sizes.len() / 2).copied().unwrap_or_default();
        let of = |a: &AreaMm| match self.fits.iter().find(|f| f.0 == *a).map(|f| f.1) {
            _ if a.2 * a.3 < SHORT * usual => Some(DOUBTS[0]),
            Some(Fit::Blank) => Some(DOUBTS[1]),
            Some(Fit::Split) => Some(DOUBTS[2]),
            _ => None,
        };
        self.areas.iter().enumerate().filter_map(|(i, a)| Some((i, of(a)?))).collect()
    }

    /// Why the frames cannot be scanned now, if they cannot.
    fn not_ready(&self) -> Option<&'static str> {
        self.shown.as_ref()?;
        if self.held {
            Some(tr!("The roll's scans are being protected or repaired"))
        } else if self.other_scanner() {
            Some(tr!("Another scanner was chosen: preview again"))
        } else if self.stale() {
            Some(tr!("The film, its place or the format changed: preview again"))
        } else if self.areas.is_empty() {
            Some(if self.drawn() { tr!("No picture ticked") } else { tr!("No frames: draw them on the preview") })
        } else {
            None
        }
    }

    /// Which scanner, when there are several (or the one chosen is not there).
    fn scanner_row(&mut self, ui: &mut egui::Ui, tx: &std::sync::mpsc::Sender<Msg>, idle: bool) {
        let now = ui.ctx().cumulative_pass_nr();
        if self.shown_at.replace(now).is_none_or(|at| at + 1 < now) {
            self.list_scanners(tx, ui.ctx());
        }
        let Some(all) = self.connected.as_deref().filter(|all| !all.is_empty()) else { return };
        let gone = self.device.as_ref().is_some_and(|d| !all.iter().any(|c| c.id == *d));
        if all.len() < 2 && !gone {
            return;
        }
        // Two of a model: their ports tell them apart.
        let name = |c: &Connected| match all.iter().filter(|o| o.name == c.name).count() {
            1 => c.name.clone(),
            _ => c.id.split_once('@').map_or(format!("{} ({})", c.name, c.id), |(_, port)| tr!("{}, port {}", c.name, port)),
        };
        let mut again = false;
        // The button under the list where the panel is too narrow for both.
        ui.horizontal_wrapped(|ui| {
            let label = ui.label(tr!("Scanner"));
            ui.add_enabled_ui(idle, |ui| {
                let shown = match (&self.device, all.iter().find(|c| Some(&c.id) == self.device.as_ref())) {
                    (None, _) => tr!("The first found").to_string(),
                    (_, Some(c)) => name(c),
                    (Some(_), None) => tr!("Not connected").to_string(),
                };
                egui::ComboBox::from_id_salt("scanner").selected_text(shown).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.device, None, format!("{} ({})", tr!("The first found"), name(&all[0])));
                    for c in all {
                        ui.selectable_value(&mut self.device, Some(c.id.clone()), name(c)).on_hover_text(&c.id);
                    }
                }).response.labelled_by(label.id);
            });
            again = ui.add_enabled(idle, egui::Button::new(tr!("Refresh"))).on_hover_text(tr!("Look again for the scanners plugged in")).clicked();
        });
        if gone {
            ui.label(egui::RichText::new(tr!("The scanner chosen is not connected: the preview uses the first found.")).weak());
        }
        if again {
            self.list_scanners(tx, ui.ctx());
        }
    }

    fn list_scanners(&self, tx: &std::sync::mpsc::Sender<Msg>, ctx: &egui::Context) {
        // Nothing to stop: not the work's `cancel`.
        let to = ToApp { tx: tx.clone(), ctx: ctx.clone(), cancel: Arc::default() };
        work::list_scanners(self.lister.clone(), to);
    }

    /// The film, its place and its format.
    fn film_grid(&mut self, ui: &mut egui::Ui) {
        let holder = self.holder();
        egui::Grid::new("scan-film").num_columns(2).min_col_width(84.0).show(ui, |ui| {
            let combo_label = ui.label(tr!("Film"));
            egui::ComboBox::from_id_salt("film").selected_text(self.film.name()).show_ui(ui, |ui| {
                for f in Film::ALL {
                    ui.selectable_value(&mut self.film, f, f.name());
                }
            }).response.labelled_by(combo_label.id);
            ui.end_row();
            if !self.camera.chosen && self.can().glass {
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
            }
            let combo_label = ui.label(tr!("Format"));
            let before = self.frame_size.clone();
            egui::ComboBox::from_id_salt("format").selected_text(if self.frame_size == "auto" { tr!("auto").to_string() } else { self.frame_size.clone() }).show_ui(ui, |ui| {
                for name in std::iter::once("auto").chain(plenka_filmscan::frames::FRAME_SIZES.iter().map(|f| f.0)) {
                    ui.selectable_value(&mut self.frame_size, name.to_string(), if name == "auto" { tr!("auto") } else { name });
                }
            }).response.labelled_by(combo_label.id);
            // The drawing's ticks follow, from or to panoramic pictures.
            if self.drawn() && before != self.frame_size && [&before, &self.frame_size].iter().any(|f| *f == "xpan") {
                (self.areas, self.selected) = (self.usual_pictures(), None);
            }
            ui.end_row();
        });
        if self.drawn() && holder != self.holder() {
            self.without_preview(ui.ctx());
        }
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
                let offered = resolutions(self.can());
                let most = finest(self.can());
                let now = self.resolution_read();
                let custom = self.custom_resolution || !offered.contains(&now);
                let shown = if custom { tr!("Custom…").to_string() } else { format!("{now} dpi") };
                egui::ComboBox::from_id_salt("resolution").selected_text(shown).show_ui(ui, |ui| {
                    for r in offered {
                        if ui.selectable_label(!custom && now == r, format!("{r} dpi")).clicked() {
                            (self.resolution, self.custom_resolution) = (r, false);
                        }
                    }
                    if ui.selectable_label(custom, tr!("Custom…")).clicked() {
                        (self.resolution, self.custom_resolution) = (now, true);
                    }
                }).response.labelled_by(combo_label.id);
                if custom {
                    // Not while typing: "3" on the way to 3000 is no choice.
                    ui.add(egui::DragValue::new(&mut self.resolution).custom_parser(crate::app::typed_number).range(*RESOLUTION_DPI.start()..=most).speed(10).suffix(" dpi").update_while_editing(false))
                        .labelled_by(combo_label.id)
                        .on_hover_text(tr!("Any other resolution: type it here"));
                }
            });
            ui.end_row();
            if self.can().samples {
                let combo_label = ui.label(tr!("Multisampling"));
                egui::ComboBox::from_id_salt("samples")
                    .selected_text(format!("{}x", self.samples))
                    .show_ui(ui, |ui| {
                        for n in 1..=4u32 {
                            ui.selectable_value(&mut self.samples, n, format!("{n}x"));
                        }
                    })
                    .response
                    .labelled_by(combo_label.id)
                    .on_hover_text(tr!("Each line read several times and averaged: less noise in the shadows, as many times slower"));
                ui.end_row();
            }
            ui.label("");
            // Off where it cannot be, the choice kept for the next color film.
            let can = self.can_infrared();
            let mut ice = self.ice && can;
            let check = ui.add_enabled_ui(can, |ui| crate::widgets::checkbox(ui, &mut ice, tr!("Infrared cleaning"))).inner;
            if check.changed() {
                self.ice = ice;
            }
            let about = if self.too_fine_for_infrared() {
                tr!("This scanner has no infrared above {} dpi", self.can().infrared_to)
            } else {
                tr!("Digital ICE: an infrared pass finds the dust (not for silver B&W film, which blocks infrared, nor on the glass)").into()
            };
            check.on_hover_text(about.clone()).on_disabled_hover_text(about);
            ui.end_row();
        });
    }

    /// The detection's settings, folded.
    fn detection(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(tr!("Detection")).id_salt("detection").show(ui, |ui| {
            egui::Grid::new("scan-detection").num_columns(2).min_col_width(84.0).show(ui, |ui| {
                let label = ui.label(tr!("Margin"));
                ui.add(egui::DragValue::new(&mut self.margin).custom_parser(crate::app::typed_number).range(MARGIN_MM).speed(0.1).fixed_decimals(1).suffix(" mm"))
                    .labelled_by(label.id)
                    .on_hover_text(tr!("Film kept around each frame found (negative: inside it); at the next preview"));
                ui.end_row();
                let label = ui.label(tr!("Shortest frame"));
                ui.add(egui::DragValue::new(&mut self.min_frame).custom_parser(crate::app::typed_number).range(MIN_FRAME_MM).speed(0.5).fixed_decimals(0).suffix(" mm"))
                    .labelled_by(label.id)
                    .on_hover_text(tr!("Shorter pieces of film are not frames; at the next preview"));
                ui.end_row();
            });
        });
    }

    /// The step to do now, of those the panel shows.
    fn step(&self) -> usize {
        if self.folder.is_none() {
            return 1;
        }
        match (self.previewed(), self.not_ready()) {
            (false, _) => 3,
            (true, None) => 5,
            // Another film, or none found: previewed again, or drawn.
            (true, Some(_)) if !self.stale() => 4,
            (true, Some(_)) => 3,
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
        if self.drawn() {
            self.pictures_row(ui, idle);
            if let Some(why) = self.not_ready() {
                ui.label(why);
            }
            return;
        }
        egui::CollapsingHeader::new(tr!("Editing the frames")).id_salt("scan-editing").show(ui, |ui| {
            ui.label(egui::RichText::new(tr!("Drag a frame to move it, its edges to resize it; drag on the holder to add one. The arrows move the selected one (Shift: 1 mm). The wheel zooms; drag with Space held or the right button to move the view.")).weak());
            for (act, text) in [(Act::RemoveArea, tr!("Remove the selected frame: {}", keymap::keys_of(Act::RemoveArea))), (Act::ZoomIn, tr!("Zoom: {}, {}", keymap::keys_of(Act::ZoomIn), keymap::keys_of(Act::ZoomOut)))] {
                if !keymap::keys_of(act).is_empty() {
                    ui.weak(text);
                }
            }
        });
        if let Some(i) = self.selected.filter(|&i| i < self.areas.len()) {
            let (_, _, w, h) = self.areas[i];
            // As it is seen on the preview.
            let (w, h) = shown_size(self.turned, (w, h));
            ui.horizontal(|ui| {
                ui.label(tr!("Frame {}: {} mm", first as usize + i, format!("{w:.1} x {h:.1}")));
                if ui.add_enabled(idle, egui::Button::new(tr!("Remove"))).clicked() {
                    self.remove(i);
                }
            });
        }
        if let Some(why) = self.not_ready() {
            if self.stale() {
                crate::app::notice::warning(ui, why);
            } else {
                ui.label(why);
            }
            return;
        }
        let doubts = self.doubts();
        for why in DOUBTS {
            let numbers: Vec<String> = doubts.iter().filter(|d| d.1 == why).map(|d| (first as usize + d.0).to_string()).collect();
            if !numbers.is_empty() {
                let which = if numbers.len() == 1 { tr!("Frame {}: {}", numbers[0], i18n::t(why)) } else { tr!("Frames {}: {}", numbers.join(", "), i18n::t(why)) };
                crate::app::notice::warning(ui, which).on_hover_text(tr!("Look at it on the preview before the scan"));
            }
        }
    }

    /// The scan's settings and actions, for the side panel: the steps in
    /// their order, the one to do now marked.
    pub fn controls(&mut self, ui: &mut egui::Ui, tx: &std::sync::mpsc::Sender<Msg>) {
        let ctx = ui.ctx().clone();
        // The panel keeps its width, however little is in it.
        ui.take_available_width();
        self.source_row(ui);
        if self.camera.chosen {
            self.camera_controls(ui);
            return;
        }
        let ready = if self.can().glass { tr!("Film in the holder or on the glass, the scanner plugged in and free.") } else { tr!("Film in the holder, the scanner plugged in and free.") };
        ui.label(egui::RichText::new(ready).weak());
        let idle = !self.busy();
        self.scanner_row(ui, tx, idle);
        let now = self.step();
        step_heading(ui, 1, tr!("Roll"), now);
        let Some(there) = self.there() else {
            // The buttons are in the middle of the window; the next steps come
            // with the roll.
            ui.label(egui::RichText::new(tr!("Its folder receives the scans.")).weak());
            if let Some(Err(e)) = &self.status {
                ui.add_space(crate::look::GAP);
                crate::app::notice::error(ui, e.clone());
            }
            return;
        };
        ui.label(egui::RichText::new(there.told()).weak());
        step_heading(ui, 2, tr!("Film"), now);
        ui.add_enabled_ui(idle, |ui| self.film_grid(ui));
        step_heading(ui, 3, tr!("Preview"), now);
        ui.add_enabled_ui(idle, |ui| {
            self.preview_grid(ui);
            self.detection(ui);
        });
        let what = if self.on_glass() { tr!("Scan the glass at {} dpi and find the frames", self.preview_resolution) } else { tr!("Scan the holder at {} dpi and find the frames", self.preview_resolution) };
        let hover = keymap::hint(what, Act::Preview);
        // In the accent while it is what to do.
        let preview = if now == 3 {
            crate::widgets::primary_button(ui, idle, tr!("Preview"), true)
        } else {
            ui.add_enabled_ui(idle, |ui| ui.add_sized(action_size(ui), egui::Button::new(tr!("Preview")))).inner
        };
        if preview.on_hover_text(hover).clicked() {
            self.preview(tx, &ctx);
        }
        if self.can().pictures {
            let hover = tr!("The holder's pictures are always at the same places: scan them at once, whole. The film holder never moves back, which can make it slip");
            if ui.add_enabled(idle, egui::Button::new(tr!("Without a preview"))).on_hover_text(hover).clicked() {
                self.without_preview(&ctx);
            }
        }
        if self.previewed() && !self.drawn() {
            self.turn_row(ui);
        }
        step_heading(ui, 4, tr!("Frames"), now);
        self.frames_found(ui, idle);
        step_heading(ui, 5, tr!("Scan"), now);
        ui.add_enabled_ui(idle, |ui| self.quality_grid(ui));
        if let Some(takes) = self.takes() {
            ui.label(takes).on_hover_text(tr!("The size on the disk, the infrared pass with it"));
        }
    }

    /// Whether the panel has a [`ScanScreen::foot`]: a scanner, and a roll; or a camera driven.
    pub fn has_foot(&self) -> bool {
        if self.camera.chosen { self.driving() } else { self.folder.is_some() }
    }

    /// Under the panel, always in sight however long it is: the Scan button, what
    /// the scan is doing and how it ended.
    pub fn foot(&mut self, ui: &mut egui::Ui, tx: &std::sync::mpsc::Sender<Msg>) {
        if self.camera.chosen {
            self.tether_foot(ui);
            return;
        }
        let ctx = ui.ctx().clone();
        let text = match self.areas.len() {
            0 => tr!("Scan the frames").to_string(),
            1 => tr!("Scan 1 frame").to_string(),
            n => tr!("Scan {} frames", n),
        };
        let ready = self.ready();
        let hover = keymap::hint(tr!("Each frame at the resolution set, into the roll's folder"), Act::Scan);
        let scan = if self.step() == 5 {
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
            Some(Job::Preview { since, percent }) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(previewing(*since, *percent));
                });
            }
            Some(Job::Frames { at, count, percent, .. }) => {
                let done = (*at as f64 + percent / 100.0) / (*count).max(1) as f64;
                let text = if self.warming { tr!("frame {} of {}: the lamp warms up", at + 1, count) } else { tr!("scanning frame {} of {}, {} %", at + 1, count, format!("{percent:.0}")) };
                let bar = ui.add(egui::ProgressBar::new(done as f32).desired_width(200.0).text(text));
                if self.warming {
                    bar.on_hover_text(tr!("Its light must be steady: two to three minutes from cold, less than one after an infrared pass"));
                }
            }
            Some(Job::Eject) => {
                ui.spinner();
            }
            Some(Job::Watch { .. }) | None => {}
        }
        if let Some(what) = self.asked {
            ui.strong(i18n::t(what));
        }
        // Whatever became of the preview: one stopped leaves the holder in.
        if self.can_eject() && ui.button(tr!("Eject the holder")).on_hover_text(tr!("The scanner gives the film holder back")).clicked() {
            self.eject(tx, ctx);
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
}

/// How work that did not go to its end did: `e`, in words; stopped, as asked, is no error.
fn ended(e: &str, kept: &str) -> Result<String, String> {
    if e == plenka_roll::progress::Cancelled.to_string() {
        return Ok(format!("{}{kept}", tr!("Scan stopped")));
    }
    Err(format!("{}{kept}", crate::app::in_words(e)))
}

/// A frame's side in pixels, as one says it: 5613 is 5600.
fn about(px: f64) -> u32 {
    let to = if px < 1000.0 { 10.0 } else { 100.0 };
    ((px / to).round() * to) as u32
}

/// A size on the disk.
pub(crate) fn size(bytes: u64) -> String {
    let mb = bytes as f64 / 1e6;
    if mb < 1000.0 { tr!("{} MB", format!("{:.0}", mb.max(1.0))) } else { tr!("{} GB", format!("{:.1}", mb / 1000.0)) }
}

/// A time to wait, to the minute.
fn lasting(seconds: f64) -> String {
    let min = (seconds / 60.0).ceil() as u64;
    match (min / 60, min % 60) {
        (0, 0 | 1) => tr!("less than a minute").to_string(),
        (0, m) => tr!("{} min", m),
        (h, m) => tr!("{} h {} min", h, format!("{m:02}")),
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

/// Pictures chosen in the system's dialog.
pub fn pick_pictures() -> Vec<PathBuf> {
    if cfg!(test) {
        return Vec::new();
    }
    let names: Vec<String> = plenka_roll::import::extensions().flat_map(|e| [e.to_string(), e.to_uppercase()]).collect();
    rfd::FileDialog::new().add_filter("JPEG, TIFF, RAW", &names).pick_files().unwrap_or_default()
}

/// The roll's folder, when it was last listed.
#[derive(Clone)]
struct There {
    folder: PathBuf,
    at: Instant,
    /// The next scans' (`files::folder_prefix`).
    prefix: String,
    exists: bool,
    /// How many scans it has, and the last one's number.
    scans: usize,
    last: u32,
}

impl There {
    fn of(folder: &Path) -> There {
        let prefix = plenka_roll::files::folder_prefix(folder);
        let scans = plenka_roll::files::scanned_frames(&prefix);
        There { folder: folder.to_path_buf(), at: Instant::now(), exists: folder.exists(), scans: scans.len(), last: scans.last().map_or(0, |s| s.0), prefix }
    }

    /// Where the scans will go, in words.
    fn told(&self) -> String {
        let dir = std::path::absolute(&self.folder).unwrap_or_else(|_| self.folder.clone());
        let name = |n: &str| plenka_roll::files::roll_file(&self.prefix, n).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let mut lines = vec![tr!("Scans: {0}, {1}… in {2}", name("01.tiff"), name("02.tiff"), dir.display())];
        if !self.exists {
            lines.push(tr!("The folder is created.").into());
        } else if self.scans > 0 {
            lines.push(tr!("{} scans there already: this batch starts at frame {}.", self.scans, self.last + 1));
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plenka_roll::settings::{FilmArg, FilmSourceArg, ModeArg};

    fn waiting() -> Job {
        Job::Preview { since: Instant::now(), percent: None }
    }

    /// The size told of the frames found, else of the format; the time once
    /// a scan like it was timed.
    #[test]
    fn what_a_scan_takes() {
        let ctx = egui::Context::default();
        let mut s = ScanScreen::new(work::usb_scanner());
        s.film = Film::Bw;
        assert_eq!(s.takes(), None);
        s.frame_size = "6x6".into();
        let one = s.takes().unwrap();
        assert!(one.starts_with("About 5300 x 5300 px a frame, 5"), "{one}");
        // In color, three times the size, and more with the infrared.
        let bytes = |s: &ScanScreen| plenka_roll::scanning::frame_makes(&s.args("x").unwrap(), (0.0, 0.0, 56.0, 56.0)).2;
        let gray = bytes(&s);
        (s.film, s.ice) = (Film::Color, false);
        assert!((bytes(&s) as f64 / gray as f64 - 3.0).abs() < 1e-3);
        s.ice = true;
        assert!(bytes(&s) > 3 * gray + gray / 3 && s.takes().unwrap() != one);
        s.film = Film::Bw;

        s.set_folder(Some(Path::new("roll")));
        let areas = vec![(1.0, 1.0, 56.0, 56.0), (1.0, 60.0, 56.0, 56.0), (1.0, 120.0, 56.0, 30.0)];
        let image = egui::ColorImage::new([10, 10], vec![egui::Color32::GRAY; 100]);
        let fits = vec![Fit::Found, Fit::Blank, Fit::Found];
        s.receive(Msg::HolderPreview(Ok(Box::new(HolderPreview { image, dpi: 1.0, areas: areas.clone(), black: None, fits, pictures: None, scanner: Some("V850".into()), device: "04b8:0151@1".into(), path: PathBuf::new() }))), &ctx).ok().unwrap();
        assert!(s.takes().unwrap().contains(" in all") && !s.takes().unwrap().contains("Time"));
        // The last one short, the second blank; one moved was looked at.
        assert_eq!(s.doubts(), [(1, DOUBTS[1]), (2, DOUBTS[0])]);
        s.areas[1].0 += 0.5;
        assert_eq!(s.doubts(), [(2, DOUBTS[0])]);
        // 116 mm in 116 s: 146 mm take 3 min; not known at another resolution.
        s.began = Instant::now().checked_sub(std::time::Duration::from_secs(112));
        s.learn_pace(2);
        assert!(s.takes().unwrap().ends_with(": 3 min"), "{:?}", s.takes());
        s.resolution = 4800;
        assert!(!s.takes().unwrap().contains("Time"));
        s.resolution = 2400;
        assert_eq!((s.stale(), s.step()), (false, 5));
        s.film = Film::Color;
        assert_eq!((s.stale(), s.step(), s.ready()), (true, 3, false));
        assert_eq!((lasting(5.0), lasting(3700.0)), ("less than a minute".into(), "1 h 02 min".into()));
        assert_eq!((size(2_340_000_000), about(412.0), about(5613.0)), ("2.3 GB".into(), 410, 5600));
        let mut p = Paces::default();
        (0..60).for_each(|i| p.learn(i.to_string(), 1.0));
        p.learn("x".into(), f64::NAN);
        assert_eq!((p.0.len(), p.get("59"), p.get("0"), p.get("x")), (50, Some(1.0), None, None));
    }

    /// What the preview says while the scanner works.
    #[test]
    fn a_preview_says_what_it_does() {
        let ctx = egui::Context::default();
        let mut s = ScanScreen::new(work::usb_scanner());
        s.job = Some(waiting());
        let said = |s: &ScanScreen| match s.job {
            Some(Job::Preview { since, percent }) => previewing(since, percent),
            _ => String::new(),
        };
        assert!(said(&s).starts_with("the scanner gets ready (0:0"));
        s.receive(Msg::Transfer(40.0), &ctx).ok().unwrap();
        assert!(said(&s).starts_with("scanning the holder, 40 % (0:0"));
        s.receive(Msg::Transfer(100.0), &ctx).ok().unwrap();
        assert!(said(&s).starts_with("finding the frames"));
    }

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
        let preview = |areas: Vec<AreaMm>| Msg::HolderPreview(Ok(Box::new(HolderPreview { image: image.clone(), dpi: 100.0, areas, black: Some([0.001; 3]), fits: Vec::new(), pictures: None, scanner: Some("V850".into()), device: "04b8:0151@1".into(), path: PathBuf::new() })));
        s.job = Some(waiting());
        assert!(s.receive(preview(Vec::new()), &ctx).ok().unwrap().is_none());
        assert_eq!(s.status, Some(Ok("no frames found: draw them on the preview".into())));
        assert_eq!(s.not_ready(), Some("No frames: draw them on the preview"));
        s.receive(preview(areas.clone()), &ctx).ok().unwrap();
        assert!(s.previewed() && s.ready() && s.status.is_none());
        assert!((s.shown.as_ref().unwrap().size_mm.0 - 25.4).abs() < 1e-9);

        // The first frame, written while the second is scanned, then the
        // third, which fails half way; the
        // frames go to the batch's folder whatever roll is opened meanwhile.
        s.running = Some(("roll/roll".into(), 1));
        s.set_folder(Some(Path::new("other")));
        s.receive(Msg::ScanFrame { index: 0, count: 3 }, &ctx).ok().unwrap();
        s.receive(Msg::Warming, &ctx).ok().unwrap();
        assert!(s.warming);
        s.receive(Msg::Transfer(40.0), &ctx).ok().unwrap();
        assert!(!s.warming);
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
        s.job = Some(waiting());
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
        let mine = Choices { film: Film::Bw, glass: true, frame_size: "6x7".into(), resolution: 3200, preview_resolution: 200, samples: 2, ice: false, margin: 1.0, min_frame: 20.0, turned: 3, device: Some("04b8:0151@1.4".into()), camera: true, driven: false, watched: Some("cards".into()), keep_raw: true };
        s.choose(mine.clone());
        assert_eq!(s.choices(), mine);
        s.choose(Choices { frame_size: "9x9".into(), resolution: 1, preview_resolution: 150, samples: 9, margin: 1e9, min_frame: -1.0, ..Choices::default() });
        let kept = s.choices();
        assert_eq!((kept.frame_size.as_str(), kept.resolution, kept.preview_resolution, kept.samples), ("6x7", 3200, 200, 2));
        assert_eq!((kept.margin, kept.min_frame, kept.film), (1.0, 20.0, Film::Color));
        assert_eq!(s.args("roll/roll").unwrap().detect.frame_size.map(|f| f.along_mm), Some(69.5));
        assert_eq!(Film::ALL.map(Film::name), ["Color negative", "B&W negative", "Slide"]);
    }

    fn two() -> Vec<Connected> {
        ["04b8:0151@1.4", "04b8:0151@2"].map(|id| Connected { id: id.into(), name: "V850".into(), can: Can::ALL }).to_vec()
    }

    /// The frames are scanned on the preview's scanner, whatever is found
    /// first by then; another one chosen puts the preview out of date.
    #[test]
    fn the_frames_go_to_the_preview_s_scanner() {
        let ctx = egui::Context::default();
        let (tx, rx) = std::sync::mpsc::channel();
        let d = plenka_roll::testutil::tmp_dir("gui-two-scanners");
        let asked: Arc<std::sync::Mutex<Vec<Option<String>>>> = Arc::default();
        let seen = asked.clone();
        let mut s = ScanScreen::new(Arc::new(move |a, _| {
            seen.lock().unwrap().push(a.device.device.clone());
            anyhow::bail!("the scanner is not connected")
        }));
        s.lister = Arc::new(|| Ok(two()));
        s.set_folder(Some(&d));
        let done = |s: &mut ScanScreen| {
            while s.busy() {
                s.receive(rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap(), &ctx).ok();
            }
        };
        let previewed = |s: &mut ScanScreen| {
            let image = egui::ColorImage::new([10, 10], vec![egui::Color32::GRAY; 100]);
            let p = HolderPreview { image, dpi: 1.0, areas: vec![(1.0, 1.0, 24.0, 36.0)], black: None, fits: vec![Fit::Found], pictures: None, scanner: Some("V850".into()), device: "04b8:0151@2".into(), path: PathBuf::new() };
            s.receive(Msg::HolderPreview(Ok(Box::new(p))), &egui::Context::default()).ok().unwrap();
        };
        // The first found, which was the second one: kept for the frames,
        // and its absence an error.
        previewed(&mut s);
        assert!(s.ready());
        s.scan(&tx, &ctx);
        done(&mut s);
        assert_eq!(asked.lock().unwrap().pop().unwrap().as_deref(), Some("04b8:0151@2"));
        assert!(matches!(&s.status, Some(Err(e)) if e.contains("not connected")), "{:?}", s.status);
        // The same one named: still good. The other: out of date.
        s.device = Some("04b8:0151@2".into());
        assert!(s.ready());
        s.device = Some("04b8:0151@1.4".into());
        assert_eq!((s.ready(), s.stale(), s.not_ready()), (false, true, Some("Another scanner was chosen: preview again")));
        s.preview(&tx, &ctx);
        done(&mut s);
        assert_eq!(asked.lock().unwrap().pop().unwrap().as_deref(), Some("04b8:0151@1.4"));
        // One no longer there, or nonsense: the first found, the choice kept.
        s.device = Some("--nonsense".into());
        s.preview(&tx, &ctx);
        done(&mut s);
        assert_eq!(asked.lock().unwrap().pop().unwrap(), None);
        assert_eq!((s.connected.as_deref(), s.device.as_deref()), (Some(&two()[..]), Some("--nonsense")));
        previewed(&mut s);
        assert!(s.ready());
        // None at all: the one chosen is asked for, the error names it.
        s.lister = Arc::new(|| Ok(Vec::new()));
        s.preview(&tx, &ctx);
        done(&mut s);
        assert_eq!(asked.lock().unwrap().pop().unwrap().as_deref(), Some("--nonsense"));
        // Not chosen: listed all the same, one may have been switched on.
        (s.device, s.lister) = (None, Arc::new(|| Ok(two())));
        s.preview(&tx, &ctx);
        done(&mut s);
        assert_eq!(s.connected.as_deref(), Some(&two()[..]));
        // A list that fails leaves the last one.
        s.receive(Msg::Scanners(Err("no USB".into())), &ctx).ok().unwrap();
        assert_eq!(s.connected.as_deref(), Some(&two()[..]));
    }

    /// The finest scan of an OpticFilm is offered, without infrared there, and
    /// never asked of a scanner that does not have it.
    #[test]
    fn the_finest_scan_has_no_infrared() {
        use egui_kittest::{kittest::{NodeT, Queryable}, Harness};
        let can = Can { glass: false, infrared_to: 3600, samples: false, resolutions: &[600, 1200, 3600, 7200], ejects: true, ..Can::ALL };
        let mut s = ScanScreen::new(work::usb_scanner());
        s.connected = Some([two(), vec![Connected { id: "07b3:1436@3".into(), name: "OpticFilm 135i".into(), can }]].concat());
        let chosen = Choices { resolution: 7200, film: Film::Color, ice: true, device: Some("07b3:1436@3".into()), ..s.choices() };
        s.choose(chosen);
        assert_eq!(resolutions(can), [600, 1200, 3600, 7200]);
        let a = s.args("x").unwrap();
        assert!(a.resolution == 7200 && !a.ice);
        assert!(s.choices().ice, "kept for another resolution");
        let mut h = Harness::new_ui_state(|ui, s: &mut ScanScreen| s.quality_grid(ui), s);
        for (resolution, offered) in [(7200, false), (3600, true)] {
            h.state_mut().resolution = resolution;
            h.run_steps(3);
            assert_eq!(!h.get_by_label("Infrared cleaning").accesskit_node().is_disabled(), offered, "{resolution}");
        }
        let s = h.state_mut();
        assert!(s.args("x").unwrap().ice);
        (s.resolution, s.device) = (7200, None);
        let a = s.args("x").unwrap();
        assert!(a.resolution == 6400 && a.ice, "{}", a.resolution);
    }

    /// Nothing is offered that the scanner refuses; what was chosen stays for
    /// another scanner.
    #[test]
    fn only_what_the_scanner_can_do() {
        use egui_kittest::{kittest::{By, Queryable}, Harness};
        use egui::accesskit::Role;
        let can = Can { glass: false, infrared: false, infrared_to: u32::MAX, samples: false, resolutions: &[500, 1000, 2000, 4000], pictures: true, ejects: true };
        assert_eq!(resolutions(can), [500, 1000, 2000, 4000]);
        assert_eq!(resolutions(Can::ALL), RESOLUTIONS);
        let mut s = ScanScreen::new(work::usb_scanner());
        (s.glass, s.samples, s.ice) = (true, 3, true);
        s.connected = Some([two(), vec![Connected { id: "04a9:3042@3".into(), name: "FS4000US".into(), can }]].concat());
        let a = s.args("x").unwrap();
        assert!(a.source == FilmSourceArg::Glass && a.samples == 3);
        s.device = Some("04a9:3042@3".into());
        let a = s.args("x").unwrap();
        assert!(a.source == FilmSourceArg::Holder && a.samples == 1 && !a.ice);
        assert_eq!((s.resolution, s.resolution_read()), (2400, 2000));
        s.custom_resolution = true;
        assert_eq!(s.resolution_read(), 2400, "one typed is kept");
        s.custom_resolution = false;
        assert!(s.choices().glass && s.choices().samples == 3 && s.choices().ice);
        let mut h = Harness::new_ui_state(|ui, s: &mut ScanScreen| {
            s.film_grid(ui);
            s.quality_grid(ui);
        }, s);
        for (device, shown) in [(Some("04a9:3042@3"), false), (None, true)] {
            h.state_mut().device = device.map(str::to_string);
            h.run_steps(3);
            assert_eq!(h.query_by_label("Film on").is_some(), shown);
            assert_eq!(h.query_by_label("Multisampling").is_some(), shown);
        }
        h.state_mut().device = Some("04a9:3042@3".into());
        h.run_steps(3);
        h.get(By::new().role(Role::ComboBox).label("Resolution")).click();
        h.run_steps(3);
        assert!(h.query_by_label("1000 dpi").is_some() && h.query_by_label("1200 dpi").is_none());
        h.get_by_label("4000 dpi").click();
        h.run_steps(3);
        assert_eq!(h.state().args("x").unwrap().resolution, 4000);
    }

    /// Slides are in a holder of four, without panoramic pictures; one holder
    /// put in for another is told before anything is scanned.
    #[test]
    fn slides_not_previewed() {
        use egui_kittest::{kittest::Queryable, Harness};
        let mut s = ScanScreen::new(work::usb_scanner());
        s.set_folder(Some(Path::new("roll")));
        s.lister = Arc::new(|| anyhow::bail!("not asked"));
        let can = Can { pictures: true, ..Can::ALL };
        s.connected = Some(vec![Connected { id: "04a9:3042@3".into(), name: "FS4000US".into(), can }]);
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Harness::builder().with_size(egui::vec2(420.0, 1400.0)).build_ui_state(move |ui, s: &mut ScanScreen| s.controls(ui, &tx), s);
        h.run_steps(3);
        h.get_by_label("Without a preview").click();
        h.run_steps(3);
        assert_eq!((h.state().areas.len(), h.query_by_label("1+2").is_some()), (6, true));
        // Another film: another holder drawn.
        h.get(egui_kittest::kittest::By::new().role(egui::accesskit::Role::ComboBox).label("Film")).click();
        h.run_steps(3);
        h.get_by_label(Film::Slide.name()).click();
        h.run_steps(3);
        assert_eq!((h.state().areas.len(), h.query_by_label("1+2").is_some(), h.state().ready()), (4, false, true));
        assert_eq!(h.state().placed_on, Some(holder::SLIDES.pictures()));
        // The format of panoramic pictures changes nothing there.
        h.state_mut().frame_size = "xpan".into();
        assert_eq!(h.state().usual_pictures().len(), 4);
        // The scanner of the tests has no such holder.
        let other = scanning::check_holder(&NoHolder, h.state().placed_on.as_ref());
        assert!(other.unwrap_err().to_string().contains("another film holder"));
        scanning::check_holder(&NoHolder, None).unwrap();
    }

    struct NoHolder;
    impl plenka_drivers::Scanner for NoHolder {
        fn scan_image(&mut self, _: &plenka_drivers::esci::job::ScanRequest, _: plenka_drivers::esci::job::Progress<'_>) -> plenka_drivers::Result<Option<plenka_drivers::esci::job::Image>> {
            Ok(None)
        }
        fn scan_ice(&mut self, _: &plenka_drivers::esci::job::ScanRequest, _: plenka_drivers::esci::job::ColorFormat, _: bool, _: plenka_drivers::esci::job::Progress<'_>) -> plenka_drivers::Result<Option<(plenka_drivers::esci::job::Image, plenka_drivers::esci::job::Image)>> {
            Ok(None)
        }
    }

    /// The holder is given back before any preview, and after one stopped, not
    /// while the scanner works nor by one that has none to give.
    #[test]
    fn a_holder_given_back_without_a_preview() {
        use egui_kittest::{kittest::Queryable, Harness};
        let mut s = ScanScreen::new(work::usb_scanner());
        s.set_folder(Some(Path::new("roll")));
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Harness::new_ui_state(move |ui, s: &mut ScanScreen| s.foot(ui, &tx), s);
        let offered = |h: &mut Harness<ScanScreen>| {
            h.run_steps(3);
            h.query_by_label("Eject the holder").is_some()
        };
        assert!(!offered(&mut h), "no scanner known");
        let can = Can { ejects: true, ..Can::ALL };
        h.state_mut().connected = Some([vec![Connected { id: "04a9:3042@3".into(), name: "FS4000US".into(), can }], two()].concat());
        assert!(offered(&mut h));
        h.state_mut().job = Some(waiting());
        assert!(!offered(&mut h));
        let stopped = Msg::HolderPreview(Err(plenka_roll::progress::Cancelled.to_string()));
        h.state_mut().receive(stopped, &egui::Context::default()).ok().unwrap();
        assert!(offered(&mut h));
        assert_eq!(h.state().status, Some(Ok("Scan stopped".into())), "asked for: no error");
        h.state_mut().device = Some(two()[0].id.clone());
        assert!(!offered(&mut h), "a flatbed has none to give back");
    }

    /// The six pictures at once, one left out by its tick; a preview made on
    /// another scanner is asked there.
    #[test]
    fn a_holder_not_previewed() {
        use egui_kittest::{kittest::{By, Queryable}, Harness};
        use egui::accesskit::Role;
        let can = Can { pictures: true, ejects: true, ..Can::ALL };
        let mut s = ScanScreen::new(work::usb_scanner());
        s.set_folder(Some(Path::new("roll")));
        s.lister = Arc::new(|| anyhow::bail!("not asked"));
        s.connected = Some([vec![Connected { id: "04a9:3042@3".into(), name: "FS4000US".into(), can }], two()].concat());
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Harness::builder().with_size(egui::vec2(420.0, 1400.0)).build_ui_state(move |ui, s: &mut ScanScreen| s.controls(ui, &tx), s);
        h.run_steps(3);
        assert!(!h.state().ready());
        h.get_by_label("Without a preview").click();
        h.run_steps(3);
        assert!(h.state().ready() && h.state().step() == 5);
        assert_eq!((h.state().areas.len(), h.state().on.as_deref()), (6, Some("04a9:3042@3")));
        let tick = |h: &mut Harness<ScanScreen>, n: &str| {
            h.get(By::new().role(Role::CheckBox).label(n)).click();
            h.run_steps(3);
        };
        let all = h.state().areas.clone();
        tick(&mut h, "2");
        assert_eq!(h.state().areas, [&all[..1], &all[2..]].concat());
        tick(&mut h, "2");
        assert_eq!(h.state().areas, all, "in the holder's order");
        // A panoramic picture takes the place of the two it covers, and gives it back.
        tick(&mut h, "3+4");
        assert_eq!(h.state().areas.len(), 5);
        assert!((h.state().areas[2].1 - all[2].1).abs() < 1e-9 && h.state().areas[2].3 > 75.0);
        tick(&mut h, "4");
        assert_eq!(h.state().areas, [&all[..2], &all[3..]].concat());
        tick(&mut h, "3");
        assert_eq!(h.state().areas, all);
        // An XPan's film: three panoramic ones at once.
        let format = |h: &mut Harness<ScanScreen>, name: &str| {
            h.get(By::new().role(Role::ComboBox).label("Format")).click();
            h.run_steps(3);
            h.get(By::new().role(Role::Button).label(name)).click();
            h.run_steps(3);
        };
        format(&mut h, "xpan");
        assert!(h.state().areas.len() == 3 && h.state().areas.iter().all(|a| a.3 > 75.0) && h.state().ready());
        format(&mut h, "135");
        assert_eq!(h.state().areas, all);
        // Another film changes nothing to where they are.
        h.state_mut().film = Film::Bw;
        assert!(h.state().ready() && h.state().batch_seen().is_none());
        for n in ["1", "2", "3", "4", "5", "6"] {
            tick(&mut h, n);
        }
        assert_eq!(h.state().not_ready(), Some(tr!("No picture ticked")));
        h.state_mut().device = Some("04b8:0151@2".into());
        h.run_steps(3);
        assert!(!h.state().ready() && h.query_by_label("Without a preview").is_none());
    }

    /// The scanner is asked only when there is a choice.
    #[test]
    fn the_scanner_s_row() {
        use egui_kittest::{kittest::{By, Queryable}, Harness};
        use egui::accesskit::Role;
        let row = |all: Vec<Connected>, device: Option<&str>| {
            let (tx, rx) = std::sync::mpsc::channel();
            let mut s = ScanScreen::new(work::usb_scanner());
            s.device = device.map(str::to_string);
            s.lister = Arc::new(move || Ok(all.clone()));
            let mut h = Harness::new_ui_state(move |ui, s: &mut ScanScreen| s.controls(ui, &tx), s);
            let m = rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
            let ctx = h.ctx.clone();
            h.state_mut().receive(m, &ctx).ok().unwrap();
            h.run_steps(3);
            // Listed once, not at each pass.
            assert!(rx.recv_timeout(std::time::Duration::from_millis(100)).is_err());
            let shown = h.query_by_label("Refresh").is_some();
            if shown {
                h.get_by_label("Refresh").click();
                h.run_steps(2);
                assert!(matches!(rx.recv_timeout(std::time::Duration::from_secs(20)), Ok(Msg::Scanners(Ok(_)))));
            }
            (shown, h.query_by_label_contains("not connected").is_some())
        };
        // One taken in the list, with its port when another is of its model.
        let mut s = ScanScreen::new(work::usb_scanner());
        s.connected = Some([two(), vec![Connected { id: "04b8:013a@3".into(), name: "V600".into(), can: Can::ALL }]].concat());
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Harness::new_ui_state(move |ui, s: &mut ScanScreen| s.controls(ui, &tx), s);
        for (name, id) in [("V850, port 2", Some("04b8:0151@2")), ("V600", Some("04b8:013a@3")), ("The first found (V850, port 1.4)", None)] {
            h.get(By::new().role(Role::ComboBox).label("Scanner")).click();
            h.run_steps(3);
            h.get_by_label(name).click();
            h.run_steps(3);
            assert_eq!(h.state().device.as_deref(), id);
        }
        assert_eq!(row(Vec::new(), Some("04b8:0151@2")), (false, false));
        assert_eq!(row(two()[..1].to_vec(), None), (false, false));
        assert_eq!(row(two(), None), (true, false));
        assert_eq!(row(two(), Some("04b8:0151@2")), (true, false));
        assert_eq!(row(two()[..1].to_vec(), Some("04b8:0151@2")), (true, true));
    }

    /// The frames to look at, and why they cannot be scanned now.
    #[test]
    fn what_holds_the_frames_back() {
        let ctx = egui::Context::default();
        let mut s = ScanScreen::new(work::usb_scanner());
        s.set_folder(Some(Path::new("roll")));
        let image = egui::ColorImage::new([10, 10], vec![egui::Color32::GRAY; 100]);
        let areas = vec![(1.0, 1.0, 24.0, 36.0), (1.0, 40.0, 24.0, 36.0)];
        let preview = HolderPreview { image, dpi: 1.0, areas, black: None, fits: vec![Fit::Found, Fit::Split], pictures: None, scanner: None, device: "04b8:0151@1".into(), path: PathBuf::new() };
        s.receive(Msg::HolderPreview(Ok(Box::new(preview))), &ctx).ok().unwrap();
        assert_eq!(s.doubts(), [(1, DOUBTS[2])]);
        assert!(s.ready());
        s.held = true;
        assert_eq!((s.ready(), s.not_ready()), (false, Some("The roll's scans are being protected or repaired")));
    }

    /// The pictures of a camera's folder, as each comes: those that do not join the roll say why.
    #[test]
    fn the_pictures_of_a_camera_s_folder() {
        use plenka_roll::import::Imported;
        let ctx = egui::Context::default();
        let mut s = ScanScreen::new(work::usb_scanner());
        s.set_folder(Some(Path::new("roll")));
        (s.camera.folder, s.film) = (Some("card".into()), Film::Bw);
        let args = s.import_args().unwrap();
        assert!(args.film == FilmArg::Bw);
        s.job = Some(Job::Watch { args: Box::new(args), taken: 0, now: None });
        assert_eq!(s.badge().as_deref(), Some("…"));
        let mut came = |result: Result<Imported, String>| {
            let took = s.receive(Msg::Watched { path: "card/DSC_1.NEF".into(), result: result.map(Box::new) }, &ctx).ok().unwrap();
            (took, s.status.clone(), s.badge())
        };
        let none = Imported::default;
        let (took, status, _) = came(Err("damaged raw file".into()));
        assert!(took.is_none() && matches!(status, Some(Err(e)) if e.starts_with("DSC_1.NEF: ")));
        let (took, status, _) = came(Ok(Imported { failed: vec![("card/DSC_1.NEF".into(), "the file changed meanwhile".into())], ..none() }));
        assert!(took.is_none() && matches!(status, Some(Err(e)) if e.contains("the file changed meanwhile")));
        let (took, status, badge) = came(Ok(Imported { known: vec!["card/DSC_1.NEF".into()], ..none() }));
        assert_eq!((took.is_none(), status, badge.as_deref()), (true, Some(Ok("DSC_1.NEF: in the roll already".into())), Some("…")));
        let (took, status, badge) = came(Ok(Imported { scans: vec![(3, "roll/03.tiff".into())], saturated: vec![3], ..none() }));
        let (took, warning) = (took.unwrap(), "Frame 3: the film saturates the camera, expose less".to_string());
        assert!(took.first && took.path == Path::new("roll/03.tiff") && took.warning.as_ref() == Some(&warning));
        assert_eq!((status, badge.as_deref()), (Some(Err(warning)), Some("1")));
        let (took, status, _) = came(Ok(Imported { scans: vec![(4, "roll/04.tiff".into())], ..none() }));
        assert!(!took.unwrap().first && status.is_none());
        // Once it is over, one that still comes is for nobody.
        s.receive(Msg::WatchDone(Ok(())), &ctx).ok().unwrap();
        assert!(!s.busy() && s.badge().is_none());
        assert!(s.receive(Msg::Watched { path: "card/DSC_2.NEF".into(), result: Err("x".into()) }, &ctx).ok().unwrap().is_none());
    }

    /// The holder given back from its button, what the scanner asks and its lamp told beside it.
    #[test]
    fn the_holder_ejected_by_its_button() {
        use egui_kittest::kittest::Queryable;
        let (tx, rx) = std::sync::mpsc::channel();
        let mut s = ScanScreen::new(work::usb_scanner());
        s.pretend_busy(true);
        (s.warming, s.asked) = (true, Some(plenka_roll::plustek::ASKS[0]));
        assert_eq!(s.badge().as_deref(), Some("!"));
        // One that is not there: nothing is opened.
        s.connected = Some(vec![Connected { id: "0000:0000@9".into(), name: "none".into(), can: Can { ejects: true, ..Can::ALL } }]);
        let mut h = egui_kittest::Harness::new_ui_state(move |ui, s: &mut ScanScreen| s.progress(ui, &tx, &ui.ctx().clone()), s);
        h.run_steps(2);
        h.get_by_label(plenka_roll::plustek::ASKS[0]);
        assert!(h.query_by_label("Eject the holder").is_none(), "not during a scan");
        h.get_by_label("Stop scan").click();
        h.run_steps(2);
        assert!(h.state().cancel.load(Ordering::Relaxed));
        h.state_mut().pretend_busy(false);
        h.state_mut().asked = None;
        h.run_steps(2);
        h.get_by_label("Eject the holder").click();
        h.run_steps(2);
        assert!(matches!(h.state().job, Some(Job::Eject)) && h.state().badge().as_deref() == Some("…"));
        assert!(h.query_by_label("Stop scan").is_none(), "it is not stopped half way");
        let ctx = h.ctx.clone();
        while h.state().busy() {
            let m = rx.recv_timeout(std::time::Duration::from_secs(20)).expect("an answer");
            h.state_mut().receive(m, &ctx).ok();
        }
        assert!(matches!(h.state().status, Some(Err(_))), "{:?}", h.state().status);
    }

    /// Any resolution typed, the infrared pass left out.
    #[test]
    fn a_resolution_of_one_s_own() {
        use egui::accesskit::Role;
        use egui_kittest::kittest::{By, Queryable};
        let mut s = ScanScreen::new(work::usb_scanner());
        (s.film, s.ice, s.resolution) = (Film::Color, true, 2400);
        let mut h = egui_kittest::Harness::new_ui_state(|ui, s: &mut ScanScreen| s.quality_grid(ui), s);
        h.run_steps(2);
        h.get(By::new().role(Role::ComboBox).label("Resolution")).click();
        h.run_steps(3);
        h.get_by_label("Custom…").click();
        h.run_steps(3);
        assert_eq!((h.state().resolution, h.state().custom_resolution), (2400, true));
        h.get(By::new().role(Role::SpinButton).label("Resolution")).set_value_accesskit(2750.0);
        h.run_steps(3);
        assert_eq!(h.state().resolution, 2750);
        h.get(By::new().role(Role::CheckBox).label("Infrared cleaning").include_labels()).click();
        h.run_steps(3);
        assert!(!h.state().ice);
    }
}
