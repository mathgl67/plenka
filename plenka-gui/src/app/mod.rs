// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The window: a roll's light table, its settings and the selected frame's.
//!
//! - this module: the state, the work's messages, the top bar, saving
//!   (automatic, a second after the last change);
//! - [`history`]: undo, redo, and the History menu (the versions kept in
//!   `.plenka/history`);
//! - [`settings_panel`]: the Settings tab;
//! - [`information`]: the Information tab (`roll.toml`);
//! - [`views`]: the light table and the frame view.

mod history;
mod information;
mod keys;
mod recipes;
mod settings_panel;
#[cfg(test)]
mod tests;
mod views;

use crate::i18n::{self, tr};
use crate::scan::{ScanScreen, Scanned};
use crate::work::{self, Item, Msg, ToApp};
use eframe::egui;
use plenka_roll::convert::{AnalysisCache, Dirt, Measured, Proxy, RollAnalysis, RollFrame};
use plenka_roll::progress::Pass;
use plenka_roll::recipes::Recipes;
use plenka_roll::roll::RollFile;
use plenka_roll::settings_file::{Layer, Resolved, SettingsFile, FILE_NAME};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use information::Info;
use views::{DetailView, FrameView, Uploading, UPLOAD_PER_FRAME};

/// A frame of the roll as the window knows it.
struct Frame {
    number: u32,
    path: PathBuf,
    measured: Option<Arc<Measured>>,
    proxy: Option<Arc<Proxy>>,
    texture: Option<egui::TextureHandle>,
    /// The generation of the preview shown.
    shown: u64,
    /// How the preview is turned and mirrored.
    orient: work::Orient,
    error: Option<String>,
    /// How dusty it is: its infrared pass measured, or specks removed by
    /// the last export.
    dirt: Option<Dirt>,
}

/// The roll's light table, or scanning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Screen {
    #[default]
    Roll,
    Scan,
}

/// What the right panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Settings,
    Information,
}

/// Whose settings the Settings tab shows, and the keys and the wheel
/// change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Target {
    #[default]
    Roll,
    /// The selected frame's own.
    Frame,
}

/// An export under way or finished.
struct Export {
    cancel: Arc<AtomicBool>,
    pass: Pass,
    at: usize,
    count: usize,
    done: Option<Result<(), String>>,
}

pub struct App {
    dir: Option<PathBuf>,
    path_input: String,
    frames: Vec<Frame>,
    settings: SettingsFile,
    resolved: Result<Resolved, String>,
    /// The settings as last saved.
    saved: String,
    /// Since when the settings or the information differ from the files:
    /// saved once `autosave_delay` passed with the pointer released.
    dirty_since: Option<Instant>,
    autosave_delay: Duration,
    /// The texts (settings, information) a save failed to write: not tried
    /// again until they change.
    failed: Option<(String, String)>,
    /// The texts saved before each save, for undo; and those undone.
    undo: Vec<(String, String)>,
    redo: Vec<(String, String)>,
    /// The name typed for a snapshot.
    snapshot_name: String,
    info: Info,
    /// The user's export recipes, and where they are saved (none in the
    /// tests, or when the file did not read: it is left as it is).
    recipes: Recipes,
    recipes_path: Option<PathBuf>,
    /// The recipes' window: open, the recipe shown, what does not do.
    recipes_open: bool,
    recipe_shown: usize,
    recipe_error: Option<String>,
    tab: Tab,
    /// Text settings while they are typed (not valid yet), by
    /// [`settings_panel::text_key`].
    texts: std::collections::BTreeMap<String, String>,
    screen: Screen,
    scan: ScanScreen,
    analysis: Option<Arc<RollAnalysis>>,
    /// The generation of `analysis`.
    analysed: u64,
    /// The slow part of the roll's analysis, kept while the measurements
    /// stay the same.
    analysis_cache: Arc<AnalysisCache>,
    /// The generation of the last render that finished.
    rendered: u64,
    /// The frame view's renders.
    viewer: work::Viewer,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    generation: Arc<AtomicU64>,
    measure_cancel: Arc<AtomicBool>,
    /// The measuring under way: older results are dropped.
    measure_round: u64,
    /// Frames to measure again once the pointer is released (a setting the
    /// measurement depends on changed): all of them, or one frame's.
    remeasure: Option<Option<usize>>,
    /// Whether some frame has an infrared pass.
    infrared: bool,
    /// Previews to render again: all of them, or one frame's.
    stale: Option<Option<usize>>,
    /// The other frames' previews, left while the frame view is open.
    deferred: bool,
    /// The frames the light table showed last, rendered first.
    visible: Vec<usize>,
    selected: Option<usize>,
    view: FrameView,
    thumb: f32,
    /// The frames in a row of the light table, as last laid out: how far
    /// Up and Down move.
    columns: usize,
    log: Vec<String>,
    /// The rolls opened, the latest first.
    recent: Vec<PathBuf>,
    export: Option<Export>,
    /// Whose settings are edited: the roll's or the selected frame's.
    target: Target,
    /// The setting ↑/↓ move (a number, or "exposure").
    active: &'static str,
    /// The wheel's turn over a setting not yet a whole step.
    wheel: f32,
    /// When the settings panel last scrolled, and where it was.
    panel_scrolled: Option<Instant>,
    panel_offset: f32,
    /// The keyboard and mouse help shown.
    help: bool,
    /// What a key just did, shown a moment over the view.
    toast: Option<(String, Instant)>,
    /// The light table scrolls to the selected frame (moved by the keys).
    reveal: bool,
    /// The interface's language, if chosen (else the system's).
    lang: Option<i18n::Lang>,
    /// Light, dark, or the system's.
    theme: egui::ThemePreference,
    /// The Information tab's first field takes the keyboard when next drawn.
    focus_info: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, dir: Option<PathBuf>) -> App {
        let (tx, rx) = channel();
        let kept: Remembered = cc.storage.and_then(|s| eframe::get_value(s, eframe::APP_KEY)).unwrap_or_default();
        i18n::set(kept.lang.unwrap_or_else(i18n::system));
        style(&cc.egui_ctx);
        cc.egui_ctx.set_theme(kept.theme);
        let (recipes, recipes_path, recipes_log) = user_recipes();
        let mut app = App {
            recipes,
            recipes_path,
            recipes_open: false,
            recipe_shown: 0,
            recipe_error: None,
            dir: None,
            path_input: String::new(),
            recent: kept.recent,
            frames: Vec::new(),
            settings: SettingsFile::default(),
            resolved: Err(tr!("no roll").into()),
            saved: String::new(),
            dirty_since: None,
            autosave_delay: Duration::from_secs(1),
            failed: None,
            undo: Vec::new(),
            redo: Vec::new(),
            snapshot_name: String::new(),
            info: Info::new(RollFile::open(Path::new("")).expect("an empty roll file")),
            tab: Tab::default(),
            texts: Default::default(),
            screen: Screen::default(),
            scan: ScanScreen::new(work::usb_scanner()),
            analysis: None,
            analysed: 0,
            analysis_cache: Default::default(),
            rendered: 0,
            viewer: work::Viewer::new(ToApp { tx: tx.clone(), ctx: cc.egui_ctx.clone(), cancel: Arc::new(AtomicBool::new(false)) }),
            tx,
            rx,
            generation: Arc::new(AtomicU64::new(0)),
            measure_cancel: Arc::new(AtomicBool::new(false)),
            measure_round: 0,
            remeasure: None,
            infrared: false,
            stale: None,
            deferred: false,
            visible: Vec::new(),
            selected: None,
            view: FrameView::default(),
            thumb: 220.0,
            columns: 1,
            log: Vec::new(),
            export: None,
            target: Target::default(),
            active: "exposure",
            wheel: 0.0,
            panel_scrolled: None,
            panel_offset: 0.0,
            help: false,
            toast: None,
            reveal: false,
            lang: kept.lang,
            theme: kept.theme,
            focus_info: false,
        };
        app.scan.choose(kept.scan);
        app.log.extend(recipes_log);
        // Without a roll to open, a new one is to be scanned.
        match dir {
            Some(d) => {
                app.path_input = d.display().to_string();
                app.open(&cc.egui_ctx, &d);
            }
            None => app.screen = Screen::Scan,
        }
        app
    }

    fn to_app(&self, ctx: &egui::Context, cancel: Arc<AtomicBool>) -> ToApp {
        ToApp { tx: self.tx.clone(), ctx: ctx.clone(), cancel }
    }

    /// Open the roll in `dir`: its scans, its settings, and start measuring.
    fn open(&mut self, ctx: &egui::Context, dir: &Path) {
        // The roll open keeps its changes.
        self.save();
        self.measure_cancel.store(true, Ordering::Relaxed);
        // Older renders stop; nothing is being rendered for this roll yet.
        self.rendered = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let scans = plenka_roll::files::roll_scans(dir);
        self.log.push(format!("{}: {} frames", dir.display(), scans.len()));
        self.settings = match SettingsFile::find(None, &dir.join("x")) {
            Ok(file) => file.unwrap_or_default(),
            Err(e) => {
                self.log.push(format!("{e:#}; the settings start from the defaults and saving replaces the file"));
                SettingsFile::default()
            }
        };
        self.saved = self.settings.to_toml();
        let info_path = dir.join(plenka_roll::roll::FILE_NAME);
        let file = RollFile::open(&info_path).unwrap_or_else(|e| {
            self.log.push(format!("{e:#}; the information starts empty and saving replaces the file"));
            RollFile::open(Path::new("")).expect("an empty roll file")
        });
        self.info = Info::new(file);
        (self.dirty_since, self.failed) = (None, None);
        self.undo.clear();
        self.redo.clear();
        self.snapshot(dir, false, "opened");
        self.frames = scans
            .into_iter()
            .map(|(number, path)| Frame { number, path, measured: None, proxy: None, texture: None, shown: 0, orient: work::Orient::default(), error: None, dirt: None })
            .collect();
        self.infrared = self.frames.iter().any(|f| plenka_roll::files::ir_path(&f.path).exists());
        self.remeasure = None;
        self.dir = Some(dir.to_path_buf());
        self.scan.set_folder(Some(dir));
        remember(&mut self.recent, dir);
        self.analysis = None;
        self.analysis_cache = Default::default();
        self.selected = None;
        self.view = FrameView::default();
        self.viewer.forget();
        self.stale = None;
        self.deferred = false;
        self.texts.clear();
        self.resolve();
        self.measure(ctx, None);
    }

    /// Measure the frames again (`only`: that one, besides those still to
    /// measure), for settings the measurement depends on (crop, deskew,
    /// infrared cleaning, black level). Their previews stay until the new
    /// ones come.
    fn measure(&mut self, ctx: &egui::Context, only: Option<usize>) {
        let Ok(res) = &self.resolved else { return };
        let roll = res.roll.clone();
        self.measure_cancel.store(true, Ordering::Relaxed);
        self.measure_cancel = Arc::new(AtomicBool::new(false));
        self.measure_round += 1;
        let mut todo: Vec<(usize, RollFrame)> = self
            .roll_frames()
            .into_iter()
            .enumerate()
            .filter(|(i, _)| only.is_none_or(|j| j == *i) || (self.frames[*i].measured.is_none() && self.frames[*i].error.is_none()))
            .collect();
        for (i, _) in &todo {
            let f = &mut self.frames[*i];
            (f.measured, f.proxy, f.error, f.dirt) = (None, None, None, None);
        }
        // The selected frame and those in view first.
        let first: Vec<usize> = self.selected.into_iter().chain(self.visible.iter().copied()).collect();
        todo.sort_by_key(|(i, _)| first.iter().position(|j| j == i).unwrap_or(usize::MAX));
        self.analysis_cache = Default::default();
        work::measure(todo, roll, self.measure_round, self.to_app(ctx, self.measure_cancel.clone()));
    }

    /// The settings of the roll and its frames, from the file's tables.
    fn resolve(&mut self) {
        self.resolved = self.settings.resolve(&Layer::default(), FILE_NAME).map_err(|e| format!("{e:#}"));
    }

    /// The frames as the conversion takes them, with the files the
    /// roll's recipes write (none when they will not do: `export_outputs`
    /// tells why).
    fn roll_frames(&self) -> Vec<RollFrame> {
        let Ok(res) = &self.resolved else { return Vec::new() };
        let mut outputs = self.export_outputs().unwrap_or_default().into_iter();
        self.frames
            .iter()
            .map(|f| {
                let ir = plenka_roll::files::ir_path(&f.path);
                RollFrame { input: f.path.clone(), ir: ir.exists().then_some(ir), outputs: outputs.next().unwrap_or_default(), mask: None, args: res.frames.get(&f.number).cloned() }
            })
            .collect()
    }

    /// The files of each frame by the roll's recipes, each in its folder
    /// of the roll, named by the roll's `name` and the number in the
    /// information as edited.
    fn export_outputs(&self) -> Result<Vec<Vec<plenka_roll::convert::Output>>, String> {
        let res = self.resolved.as_ref().map_err(Clone::clone)?;
        let dir = self.dir.as_deref().ok_or_else(|| tr!("no roll").to_string())?;
        let roll = self.info.file.roll().map_err(|e| format!("{e:#}"))?;
        let chosen = self.recipes.chosen(&res.roll.export).map_err(|e| format!("{e:#}"))?;
        let scans: Vec<(u32, &Path)> = self.frames.iter().map(|f| (f.number, f.path.as_path())).collect();
        plenka_roll::convert::recipe_outputs(&scans, dir, &chosen, &res.roll, &roll).map_err(|e| format!("{e:#}"))
    }

    /// The roll's settings for the export: the contact sheet (asked) at
    /// the roll's root, named after its number.
    fn export_args(&self) -> Option<plenka_roll::settings::ConvertArgs> {
        let mut a = self.resolved.as_ref().ok()?.roll.clone();
        if a.contact_sheet && a.contact.is_none() {
            let (dir, first) = (self.dir.as_ref()?, self.frames.first()?);
            let roll = self.info.file.roll().unwrap_or_default();
            a.contact = Some(dir.join(plenka_roll::convert::contact_name(&roll, &first.path)));
        }
        Some(a)
    }

    /// Whether previews are being rendered, or wait to be.
    fn busy(&self) -> bool {
        self.stale.is_some() || self.rendered != self.generation.load(Ordering::Relaxed)
    }

    fn measuring(&self) -> usize {
        self.frames.iter().filter(|f| f.measured.is_none() && f.error.is_none()).count()
    }

    /// The settings changed: resolve them and render again (`frame`: only
    /// that frame's preview changed).
    fn changed(&mut self, frame: Option<usize>) {
        self.keep_before();
        self.resolve();
        self.stale = match (self.stale, frame) {
            (None, Some(i)) => Some(Some(i)),
            (Some(Some(j)), Some(i)) if i == j => Some(Some(i)),
            _ => Some(None),
        };
    }

    /// Send the next tiles of the render being uploaded to the graphics
    /// card, and show it once they are all there.
    fn upload(&mut self, ctx: &egui::Context) {
        let Some(u) = &mut self.view.uploading else { return };
        let options = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, ..egui::TextureOptions::LINEAR };
        let mut sent = 0;
        while sent < UPLOAD_PER_FRAME {
            let Some((k, at, image)) = u.tiles.pop_front() else { break };
            sent += image.width() * image.height() * 4;
            let name = format!("detail-{k}-{}-{}", at.min.x, at.min.y);
            u.view.levels[k].push((at, ctx.load_texture(name, image, options)));
        }
        if u.tiles.is_empty() {
            self.view.detail = self.view.uploading.take().map(|u| u.view);
        }
        ctx.request_repaint();
    }

    fn receive(&mut self, ctx: &egui::Context) {
        let mut scanned = Vec::new();
        while let Ok(m) = self.rx.try_recv() {
            let m = match self.scan.receive(m, ctx) {
                Ok(done) => {
                    scanned.extend(done);
                    continue;
                }
                Err(m) => m,
            };
            match m {
                Msg::Line(s) => self.log.push(s),
                Msg::Measured { round, .. } | Msg::Failed { round, .. } if round != self.measure_round => {}
                Msg::Measured { index, measured, proxy, .. } => {
                    if let Some(f) = self.frames.get_mut(index) {
                        f.dirt = measured.dirt;
                        (f.measured, f.proxy) = (Some(measured), Some(proxy));
                    }
                    self.analysis_cache = Default::default();
                    if self.measuring() == 0 {
                        self.stale = Some(None);
                    }
                }
                Msg::Failed { index, error, .. } => {
                    self.log.push(format!("frame {}: {error}", index + 1));
                    if let Some(f) = self.frames.get_mut(index) {
                        f.error = Some(error);
                    }
                    if self.measuring() == 0 {
                        self.stale = Some(None);
                    }
                }
                Msg::Analysis { generation, analysis } => {
                    if generation == self.generation.load(Ordering::Relaxed) {
                        self.analysis = Some(analysis);
                        self.analysed = generation;
                    }
                }
                Msg::Rendered { generation } => {
                    if generation == self.generation.load(Ordering::Relaxed) {
                        self.rendered = generation;
                    }
                }
                Msg::Preview { index, generation, image, orient } => {
                    if let Some(f) = self.frames.get_mut(index).filter(|f| generation >= f.shown) {
                        f.texture = Some(ctx.load_texture(format!("frame-{index}"), image, egui::TextureOptions::LINEAR));
                        (f.shown, f.orient) = (generation, orient);
                    }
                }
                Msg::Detail { index, generation, edge, result } => {
                    if self.view.asked == Some((index, generation, edge)) {
                        self.view.asked = None;
                    }
                    // Its pixels per pixel of the scan at full size.
                    let full = self.frames.get(index).and_then(|f| f.proxy.as_ref()).map(|p| p.whole().scan);
                    let per_full = match (edge, full) {
                        (Some(e), Some((w, h))) => e as f32 / w.max(h) as f32,
                        _ => 1.0,
                    };
                    match result {
                        Ok(d) => {
                            // Coarsest level first: the tiles go up a few at a time.
                            let n = d.levels.len();
                            let tiles = d
                                .levels
                                .into_iter()
                                .enumerate()
                                .rev()
                                .flat_map(|(k, tiles)| {
                                    tiles.into_iter().map(move |([x, y], image)| {
                                        let [w, h] = image.resolution();
                                        (k, egui::Rect::from_min_size(egui::pos2(x as f32, y as f32), egui::vec2(w as f32, h as f32)), image)
                                    })
                                })
                                .collect();
                            let view = DetailView { index, generation, edge, per_full, width: d.width, height: d.height, orient: d.orient, levels: vec![Vec::new(); n] };
                            self.view.uploading = Some(Uploading { view, tiles });
                        }
                        Err(e) => {
                            self.log.push(format!("frame {}: {e}", index + 1));
                            self.view.failed = Some((index, generation, edge));
                        }
                    }
                }
                Msg::ExportFrame { pass, index, count } => {
                    if let Some(e) = &mut self.export {
                        (e.pass, e.at, e.count) = (pass, index + 1, count);
                    }
                }
                Msg::ExportDone(r) => {
                    match &r {
                        Ok(dirt) => self.exported(dirt),
                        Err(e) => self.log.push(format!("export: {e}")),
                    }
                    if let Some(e) = &mut self.export {
                        e.done = Some(r.map(|_| ()));
                    }
                }
                // The scan's, taken above.
                Msg::HolderPreview(_) | Msg::ScanFrame { .. } | Msg::Transfer(_) | Msg::FrameScanned(_) | Msg::ScanDone(_) => {}
            }
        }
        for s in scanned {
            self.scanned(ctx, s);
        }
        self.upload(ctx);
        if self.log.len() > 500 {
            self.log.drain(..self.log.len() - 500);
        }
    }

    /// The export is done: each frame's dirt, the dusty ones reported.
    fn exported(&mut self, dirt: &[Option<Dirt>]) {
        for (f, d) in self.frames.iter_mut().zip(dirt) {
            f.dirt = d.or(f.dirt);
        }
        let Ok(res) = &self.resolved else { return };
        let named: Vec<(usize, String, Dirt)> = self
            .frames
            .iter()
            .enumerate()
            .filter_map(|(i, f)| Some((i, f.path.file_name()?.to_string_lossy().into_owned(), f.dirt?)))
            .collect();
        let lines = Lines::default();
        plenka_roll::convert::report_dirt(&named, &res.roll, &|_| None, &lines);
        self.log.extend(lines.0.into_inner().into_iter().map(|l| l.trim_start_matches('\n').to_string()));
    }

    /// A frame was scanned. The first of a batch records the holder's black
    /// level and the frame format in the roll's settings (unless they set
    /// them) and opens the roll, unless it is open; each frame then joins
    /// it, if it is still the roll open, measured as it comes.
    fn scanned(&mut self, ctx: &egui::Context, s: Scanned) {
        let open = self.dir.as_deref() == Some(s.dir.as_path());
        if !s.first {
            // Another roll opened meanwhile is left alone.
            if open {
                self.add_frame(ctx, &s.path);
            }
            return;
        }
        let mut add = Vec::new();
        if let Some(b) = s.black {
            add.push(("black", "the holder's black level", toml::Value::String(format!("{:.5},{:.5},{:.5}", b[0], b[1], b[2]))));
        }
        if let Some(f) = &s.frame_size {
            add.push((plenka_roll::settings_file::FRAME_SIZE, "the frame format", toml::Value::String(f.clone())));
        }
        if s.slide {
            add.push((plenka_roll::settings_file::FILM, "slides", toml::Value::String("slide".into())));
        }
        self.screen = Screen::Roll;
        if open {
            // Its settings as edited, with what the scan adds: the frames
            // measured again if it adds any (both change the crop).
            let mut what = Vec::new();
            for (key, text, v) in add {
                if !self.settings.roll.contains_key(key) {
                    self.settings.roll.insert(key.into(), v);
                    what.push(text);
                }
            }
            if !what.is_empty() {
                self.log.push(format!("{}: {}", s.dir.join(FILE_NAME).display(), what.join(", ")));
                self.save();
                self.resolve();
                self.remeasure = Some(None);
            }
            self.add_frame(ctx, &s.path);
            return;
        }
        if !add.is_empty() {
            let path = s.dir.join(FILE_NAME);
            let result = (|| {
                let mut f = if path.exists() { SettingsFile::load(&path)? } else { SettingsFile::default() };
                let mut what = Vec::new();
                for (key, text, v) in add {
                    if !f.roll.contains_key(key) {
                        f.roll.insert(key.into(), v);
                        what.push(text);
                    }
                }
                if !what.is_empty() {
                    f.save(&path)?;
                    self.log.push(format!("{}: {}", path.display(), what.join(", ")));
                }
                anyhow::Ok(())
            })();
            if let Err(e) = result {
                self.log.push(format!("{e:#}"));
            }
        }
        self.path_input = s.dir.display().to_string();
        self.open(ctx, &s.dir);
    }

    /// A frame scanned into the roll open: shown and measured, without
    /// stopping the measuring of the others.
    fn add_frame(&mut self, ctx: &egui::Context, path: &Path) {
        if self.frames.iter().any(|f| f.path == path) {
            return;
        }
        let number = plenka_roll::files::frame_number(path, self.frames.len());
        self.frames.push(Frame { number, path: path.to_path_buf(), measured: None, proxy: None, texture: None, shown: 0, orient: work::Orient::default(), error: None, dirt: None });
        self.infrared |= plenka_roll::files::ir_path(path).exists();
        self.log.push(format!("{}: scanned", path.display()));
        // A measuring of every frame waits for the pointer: it takes this one.
        if self.remeasure.is_some() {
            return;
        }
        let Ok(res) = &self.resolved else { return };
        let i = self.frames.len() - 1;
        let frame = self.roll_frames().swap_remove(i);
        work::measure(vec![(i, frame)], res.roll.clone(), self.measure_round, self.to_app(ctx, self.measure_cancel.clone()));
    }

    /// Render the stale previews, once every frame is measured: while the
    /// frame view is open, the selected frame's alone (the others when
    /// the light table is back).
    fn render_stale(&mut self, ctx: &egui::Context) {
        if !self.view.open && std::mem::take(&mut self.deferred) {
            self.stale = Some(None);
        }
        let (Some(mut only), 0, Ok(res)) = (self.stale, self.measuring(), &self.resolved) else { return };
        if self.view.open
            && let Some(i) = self.selected
            && only != Some(i)
        {
            self.deferred = true;
            only = Some(i);
        }
        self.stale = None;
        let frames = self.roll_frames();
        let items: Vec<Item> = self
            .frames
            .iter()
            .zip(frames)
            .enumerate()
            .filter_map(|(index, (f, frame))| Some(Item { index, frame, measured: f.measured.clone()?, proxy: f.proxy.clone()? }))
            .collect();
        if items.is_empty() {
            return;
        }
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let first: Vec<usize> = self.selected.into_iter().chain(self.visible.iter().copied()).collect();
        let cache = self.analysis_cache.clone();
        let job = work::RenderJob { items, args: res.roll.clone(), generation, only, first };
        work::render(job, self.generation.clone(), cache, self.to_app(ctx, Arc::new(AtomicBool::new(false))));
    }

    /// Measure every frame again from the files (the scans that came in the
    /// folder since added), then the roll's analysis and its previews.
    fn recompute(&mut self, ctx: &egui::Context) {
        let Some(dir) = self.dir.clone() else { return };
        let mut added = 0;
        for (number, path) in plenka_roll::files::roll_scans(&dir) {
            if !self.frames.iter().any(|f| f.path == path) {
                self.frames.push(Frame { number, path, measured: None, proxy: None, texture: None, shown: 0, orient: work::Orient::default(), error: None, dirt: None });
                added += 1;
            }
        }
        if added > 0 {
            // In the roll's order: the indices change.
            self.frames.sort_by(|a, b| (a.number, &a.path).cmp(&(b.number, &b.path)));
            self.selected = None;
            self.view = FrameView::default();
            self.visible.clear();
            self.log.push(format!("{}: {added} new frames", dir.display()));
        }
        self.infrared = self.frames.iter().any(|f| plenka_roll::files::ir_path(&f.path).exists());
        self.viewer.forget();
        self.remeasure = None;
        self.measure(ctx, None);
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.screen, Screen::Roll, tr!("Roll"));
            ui.selectable_value(&mut self.screen, Screen::Scan, tr!("Scan")).on_hover_text(tr!("Scan into the roll open"));
            ui.separator();
            let field = ui.add(egui::TextEdit::singleline(&mut self.path_input).desired_width(300.0).hint_text(tr!("the roll's folder")));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button(tr!("Browse…")).on_hover_text(tr!("Open a roll's folder, or create one for a new roll")).clicked()
                && let Some(d) = crate::scan::pick_folder(&self.path_input)
            {
                self.path_input = d.display().to_string();
                self.open(ui.ctx(), &d);
            }
            let recent: Vec<PathBuf> = self.recent.iter().filter(|d| d.is_dir()).cloned().collect();
            ui.add_enabled_ui(!recent.is_empty(), |ui| {
                ui.menu_button(tr!("Recent"), |ui| {
                    for d in recent {
                        if ui.button(d.display().to_string()).clicked() {
                            self.path_input = d.display().to_string();
                            self.screen = Screen::Roll;
                            self.open(ui.ctx(), &d);
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text(tr!("Open a roll opened before"));
            });
            if ui.button(tr!("Open")).clicked() || enter {
                let d = PathBuf::from(self.path_input.trim());
                if d.is_dir() {
                    self.open(ui.ctx(), &d);
                } else {
                    self.log.push(format!("{}: not a folder", d.display()));
                }
            }
            ui.separator();
            let left = self.measuring();
            let idle = self.dir.is_some() && left == 0 && self.export.as_ref().is_none_or(|e| e.done.is_some());
            if ui
                .add_enabled(idle, egui::Button::new(tr!("Recompute")))
                .on_hover_text(tr!("Measure every frame again from the scans on disk (new ones included) and render the roll again"))
                .clicked()
            {
                self.recompute(ui.ctx());
            }
            self.history_menu(ui);
            self.help_menu(ui);
            self.save_state(ui);
            ui.separator();
            self.export_controls(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.theme_toggle(ui);
                let size = ui.add(egui::Slider::new(&mut self.thumb, views::THUMBS.0..=views::THUMBS.1).show_value(false)).on_hover_text(tr!("The frames' size on the light table (+ -, Ctrl+wheel)"));
                let label = ui.label(tr!("Size"));
                size.labelled_by(label.id);
                // What comes and goes, on the right: the buttons and menus
                // on the left stay where they are (an open menu with them).
                ui.separator();
                if self.dir.is_some() && left > 0 {
                    ui.label(tr!("measuring: {} of {} frames", self.frames.len() - left, self.frames.len()));
                    ui.spinner();
                } else if self.busy() {
                    ui.label(tr!("rendering"));
                    ui.spinner();
                }
                if self.screen == Screen::Roll && self.scan.busy() {
                    ui.separator();
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| self.scan.progress(ui));
                }
            });
        });
    }

    /// The "?" menu: the keys and the mouse (F1), the interface's
    /// language.
    fn help_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("?", |ui| {
            if ui.add(egui::Button::new(tr!("Keyboard and mouse")).shortcut_text("F1")).clicked() {
                self.help = !self.help;
                ui.close();
            }
            ui.separator();
            ui.label(tr!("Theme"));
            for (t, name) in [(egui::ThemePreference::System, tr!("As the system")), (egui::ThemePreference::Light, tr!("Light")), (egui::ThemePreference::Dark, tr!("Dark"))] {
                if ui.radio(self.theme == t, name).clicked() {
                    self.set_theme(ui.ctx(), t);
                    ui.close();
                }
            }
            ui.separator();
            ui.label(tr!("The interface's language"));
            let now = i18n::lang();
            for &(l, name) in i18n::LANGS {
                if ui.radio(now == l, name).clicked() {
                    i18n::set(l);
                    self.lang = Some(l);
                    ui.close();
                }
            }
            ui.separator();
            ui.weak(format!("plenka {}", plenka_roll::VERSION));
        })
        .response
        .on_hover_text(tr!("Keyboard and mouse (F1), theme, language"));
    }

    /// The top bar's button between the light and the dark theme (the
    /// "?" menu also has the system's): a sun or a moon, painted (egui's
    /// fonts have neither).
    fn theme_toggle(&mut self, ui: &mut egui::Ui) {
        let dark = ui.ctx().theme() == egui::Theme::Dark;
        let (hover, other) = if dark { (tr!("Light theme"), egui::ThemePreference::Light) } else { (tr!("Dark theme"), egui::ThemePreference::Dark) };
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, hover));
        let color = ui.style().interact(&resp).fg_stroke.color;
        let (c, painter) = (rect.center(), ui.painter());
        if dark {
            painter.circle_filled(c, 4.0, color);
            for i in 0..8 {
                let d = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                painter.line_segment([c + d * 6.5, c + d * 9.0], egui::Stroke::new(1.5, color));
            }
        } else {
            painter.circle_filled(c, 7.0, color);
            painter.circle_filled(c + egui::vec2(3.5, -3.0), 6.0, ui.visuals().panel_fill);
        }
        if resp.on_hover_text(hover).clicked() {
            self.set_theme(ui.ctx(), other);
        }
    }

    fn set_theme(&mut self, ctx: &egui::Context, theme: egui::ThemePreference) {
        self.theme = theme;
        ctx.set_theme(theme);
    }

    /// The texts of the settings and the information as edited.
    fn texts_now(&self) -> (String, String) {
        (self.settings.to_toml(), self.info.file.to_string())
    }

    /// The texts as last saved.
    fn texts_saved(&self) -> (String, String) {
        (self.saved.clone(), self.info.saved.clone())
    }

    /// Save what changed (the settings, the information), a step for undo.
    fn save(&mut self) {
        self.write(true);
    }

    /// Save what changed; `record`: the texts saved before are a step for
    /// undo (not when undoing).
    fn write(&mut self, record: bool) {
        let Some(dir) = self.dir.clone() else { return };
        let before = self.texts_saved();
        let mut ok = true;
        if self.settings.to_toml() != self.saved {
            let path = dir.join(FILE_NAME);
            match self.settings.save(&path) {
                Ok(()) => {
                    self.saved = self.settings.to_toml();
                    self.log.push(format!("saved {}", path.display()));
                }
                Err(e) => {
                    self.log.push(format!("{e:#}"));
                    ok = false;
                }
            }
        }
        ok &= self.save_info(&dir);
        self.dirty_since = None;
        self.failed = (!ok).then(|| self.texts_now());
        if record && before != self.texts_saved() {
            self.undo.push(before);
            self.redo.clear();
            if self.undo.len() > UNDO {
                self.undo.remove(0);
            }
        }
    }

    /// Save a second after the last change, once the pointer is released
    /// (not at each step of a drag, nor at each key typed).
    fn autosave(&mut self, ctx: &egui::Context) {
        let now = self.texts_now();
        if self.dir.is_none() || now == self.texts_saved() || self.failed.as_ref() == Some(&now) {
            self.dirty_since = None;
            return;
        }
        let since = *self.dirty_since.get_or_insert_with(Instant::now);
        let left = self.autosave_delay.saturating_sub(since.elapsed());
        if !left.is_zero() || ctx.input(|i| i.pointer.any_down()) {
            ctx.request_repaint_after(left.max(Duration::from_millis(100)));
            return;
        }
        self.save();
    }

    /// Keep the roll's files as a version in its history.
    fn snapshot(&mut self, dir: &Path, named: bool, label: &str) {
        match plenka_roll::history::snapshot(dir, named, label) {
            Ok(Some(v)) if named => self.log.push(format!("snapshot {}", v.path.display())),
            Ok(_) => {}
            Err(e) => self.log.push(format!("history: {e:#}")),
        }
    }

    /// Save the information if it changed (the export reads it from the
    /// file). False if it could not be written.
    fn save_info(&mut self, dir: &Path) -> bool {
        let text = self.info.file.to_string();
        if text == self.info.saved {
            return true;
        }
        let path = dir.join(plenka_roll::roll::FILE_NAME);
        match self.info.file.save(&path) {
            Ok(()) => {
                self.info.saved = text;
                self.log.push(format!("saved {}", path.display()));
                true
            }
            Err(e) => {
                self.log.push(format!("{e:#}"));
                false
            }
        }
    }

    fn export_controls(&mut self, ui: &mut egui::Ui) {
        match &self.export {
            Some(e) if e.done.is_none() => {
                let text = if e.pass == Pass::Analysis { tr!("measuring {} / {}", e.at, e.count) } else { tr!("writing {} / {}", e.at, e.count) };
                ui.add(egui::ProgressBar::new(e.at as f32 / e.count.max(1) as f32).desired_width(160.0).text(text));
                if ui.button(tr!("Stop")).clicked() {
                    e.cancel.store(true, Ordering::Relaxed);
                }
            }
            _ => {
                let ready = self.dir.is_some() && self.resolved.is_ok() && !self.frames.is_empty() && self.export_outputs().is_ok();
                if ui
                    .add_enabled(ready, egui::Button::new(tr!("Export positives")))
                    .on_hover_text(tr!("Write the positives by the roll's recipes, each into its folder, with the roll's information"))
                    .clicked()
                {
                    // The settings and information exported, kept.
                    self.save();
                    if let Some(dir) = self.dir.clone() {
                        self.snapshot(&dir, false, "export");
                    }
                    let cancel = Arc::new(AtomicBool::new(false));
                    let roll = self.export_args().expect("resolved");
                    self.export = Some(Export { cancel: cancel.clone(), pass: Pass::Analysis, at: 0, count: self.frames.len(), done: None });
                    work::export(self.roll_frames(), roll, self.to_app(ui.ctx(), cancel));
                }
                match self.export.as_ref().and_then(|e| e.done.as_ref()) {
                    Some(Ok(())) => {
                        ui.label(tr!("exported"));
                    }
                    Some(Err(_)) => {
                        ui.colored_label(ui.visuals().error_fg_color, tr!("export failed (see the report)"));
                    }
                    None => {}
                }
            }
        }
    }

    /// The place of frame `i` among the measured frames (the analysis').
    fn item_of(&self, i: usize) -> usize {
        self.frames[..i].iter().filter(|f| f.measured.is_some()).count()
    }

    fn log_panel(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(tr!("Report ({} lines)", self.log.len())).id_salt("report").show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(160.0).stick_to_bottom(true).show(ui, |ui| {
                for l in &self.log {
                    ui.monospace(l);
                }
            });
        });
    }
}

/// The texts of the interface's tables (not `tr!` literals), to translate.
#[cfg(test)]
pub(crate) fn texts() -> Vec<&'static str> {
    let mut v = settings_panel::texts();
    v.extend(keys::texts());
    v.extend(plenka_roll::roll::FIELDS.iter().map(|f| f.title()));
    v
}

/// How dusty a frame is, in words.
fn dust(d: Dirt) -> String {
    match d {
        Dirt::Infrared(p) => tr!("{}% of the frame defective in infrared", format!("{p:.2}")),
        Dirt::Specks(n) => tr!("{} dust specks per cm²", format!("{n:.1}")),
    }
}

/// A report kept as lines, for the log.
#[derive(Default)]
struct Lines(std::cell::RefCell<Vec<String>>);

impl plenka_roll::progress::Report for Lines {
    fn event(&self, e: plenka_roll::progress::Event<'_>) {
        self.0.borrow_mut().push(e.to_string());
    }
}

/// The user's export recipes and their file; the tests have the ones
/// plenka comes with, and save none. A line for the report if the file
/// does not read.
fn user_recipes() -> (Recipes, Option<PathBuf>, Option<String>) {
    if cfg!(test) {
        return (Recipes::default(), None, None);
    }
    match plenka_roll::recipes::user_path().and_then(|p| Recipes::load(&p).map(|r| (r, p))) {
        Ok((r, p)) => (r, Some(p), None),
        Err(e) => (Recipes::default(), None, Some(format!("{e:#}; the recipes plenka comes with are used, and the file is left as it is"))),
    }
}

/// What the interface keeps between runs.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Remembered {
    /// The rolls opened, the latest first.
    recent: Vec<PathBuf>,
    scan: crate::scan::Choices,
    /// The interface's language, if chosen.
    lang: Option<i18n::Lang>,
    theme: egui::ThemePreference,
}

/// plenka's accent in both themes: the safelight amber of its logo.
fn style(ctx: &egui::Context) {
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        s.visuals.selection.bg_fill = egui::Color32::from_rgb(138, 84, 22);
        s.visuals.selection.stroke.color = egui::Color32::from_rgb(255, 214, 160);
        s.visuals.hyperlink_color = egui::Color32::from_rgb(240, 162, 58);
    });
    ctx.style_mut_of(egui::Theme::Light, |s| {
        s.visuals.selection.bg_fill = egui::Color32::from_rgb(246, 200, 130);
        s.visuals.selection.stroke.color = egui::Color32::from_rgb(110, 58, 0);
        s.visuals.hyperlink_color = egui::Color32::from_rgb(168, 92, 0);
    });
}

/// How many steps undo keeps.
const UNDO: usize = 200;

/// How many rolls [`Remembered::recent`] keeps.
const RECENT: usize = 10;

/// `dir` first in `recent`, once.
fn remember(recent: &mut Vec<PathBuf>, dir: &Path) {
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    recent.retain(|d| *d != dir);
    recent.insert(0, dir);
    recent.truncate(RECENT);
}

/// A slider that changes its value only when the user moves it: egui's
/// default also rounds it to the step and the range when drawn, which
/// would write a setting nobody set.
fn slider(v: &mut f32, range: std::ops::RangeInclusive<f32>) -> egui::Slider<'_> {
    egui::Slider::new(v, range).clamping(egui::SliderClamping::Edits)
}

/// `v` to 3 decimals, for a tidy file.
fn round(v: f32) -> f64 {
    (v as f64 * 1000.0).round() / 1000.0
}

/// A TOML value as the option's text.
fn value_text(v: &toml::Value) -> String {
    match v {
        toml::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

impl eframe::App for App {
    /// Also called when the window closes: the roll's files are saved.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        App::save(self);
        eframe::set_value(storage, eframe::APP_KEY, &Remembered { recent: self.recent.clone(), scan: self.scan.choices(), lang: self.lang, theme: self.theme });
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive(&ctx);
        if let Some(only) = self.remeasure
            && !ctx.input(|i| i.pointer.any_down())
        {
            self.remeasure = None;
            self.measure(&ctx, only);
        }
        self.autosave(&ctx);
        self.undo_keys(&ctx);
        self.shortcuts(&ctx);
        self.render_stale(&ctx);
        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("log").show(ui, |ui| self.log_panel(ui));
        self.help_window(&ctx);
        self.recipes_window(&ctx);
        if self.screen == Screen::Scan {
            egui::Panel::right("scan").default_size(320.0).show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.scan.controls(ui, &self.tx));
            });
            egui::CentralPanel::default().show(ui, |ui| self.scan.preview_ui(ui));
            return;
        }
        egui::Panel::right("settings").default_size(320.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Settings, tr!("Settings"));
                ui.selectable_value(&mut self.tab, Tab::Information, tr!("Information"));
            });
            ui.separator();
            let out = egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                Tab::Settings => self.settings_panel(ui),
                Tab::Information => self.information_panel(ui),
            });
            if out.state.clamped_offset().y != self.panel_offset {
                (self.panel_offset, self.panel_scrolled) = (out.state.clamped_offset().y, Some(Instant::now()));
            }
        });
        self.request_detail(&ctx);
        egui::CentralPanel::default().show(ui, |ui| {
            if self.view.open {
                self.frame_view(ui)
            } else {
                self.light_table(ui)
            }
            self.show_toast(ui);
        });
    }
}
