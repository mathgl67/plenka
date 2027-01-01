// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The work off the interface thread, seen from the window: measuring
//! and rendering started, their messages received.

use super::away::Over;
use super::{App, Frame, Screen};
use crate::i18n::tr;
use crate::scan::Scanned;
use crate::work::{self, Item, Msg, ToApp, Which};
use eframe::egui;
use plenka_roll::convert::{AnalysisCache, Dirt, Known, Measured, Proxy, RollAnalysis, RollFrame};
use plenka_roll::import::ImportArgs;
use plenka_roll::settings::RollFilm;
use plenka_roll::settings_file::{SettingsFile, FILE_NAME};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;
use super::views::{DetailView, FrameView, Uploading, UPLOAD_PER_FRAME};

/// The measuring and rendering under way, and their results.
pub(super) struct Work {
    pub(super) analysis: Option<Arc<RollAnalysis>>,
    /// The frames `analysis` was made of, in its order.
    pub(super) analysis_of: Vec<usize>,
    /// The generation of `analysis`.
    pub(super) analysed: u64,
    /// The slow part of the roll's analysis, kept while the measurements
    /// stay the same.
    pub(super) analysis_cache: Arc<AnalysisCache>,
    /// The frames kept as they were set that the roll has left behind.
    pub(super) apart: std::collections::BTreeMap<usize, plenka_roll::convert::Apart>,
    /// The frames (their scans) set before the roll was analysed: they keep
    /// the analysis to come.
    pub(super) to_keep: std::collections::BTreeSet<PathBuf>,
    /// The frames of the batch under way, seen on its preview.
    pub(super) foreseen: Option<super::reference::Foreseen>,
    /// The generation of the last render that finished.
    pub(super) rendered: u64,
    /// The frame view's renders.
    pub(super) viewer: work::Viewer,
    pub(super) tx: Sender<Msg>,
    pub(super) rx: Receiver<Msg>,
    pub(super) generation: Arc<AtomicU64>,
    pub(super) measure_cancel: Arc<AtomicBool>,
    /// The generation since which the frames are at their places: what an
    /// older one sends knew them by others, and is dropped.
    pub(super) placed: u64,
    /// The measuring under way: older results are dropped.
    pub(super) measure_round: u64,
    /// The generation whose first failure was told ([`Msg::Unrendered`]).
    pub(super) told: Option<u64>,
    /// Frames to measure again once the pointer is released (a setting the
    /// measurement depends on changed).
    pub(super) remeasure: Option<Which>,
    /// The measuring waiting is for a crop alone: what the frames' lean
    /// and borders were stays (`Measured::known`).
    pub(super) recrop: bool,
    /// Previews to render again.
    pub(super) stale: Option<Which>,
    /// Those of the render under way (the deferred one too): rendered by the
    /// next one, which stops it.
    pub(super) launched: Option<Which>,
    /// The other frames' previews, left while the frame view is open.
    pub(super) deferred: bool,
    /// The last change (or the frame view opened), until what shows it is
    /// on the screen: timed as a `latency` job.
    pub(super) waiting: Option<Waiting>,
}

/// A change waiting to be shown: when it came, the generation that renders
/// it (once launched), and what of it was timed already.
#[derive(Clone, Copy, Debug)]
pub(super) struct Waiting {
    pub(super) at: std::time::Instant,
    pub(super) generation: Option<u64>,
    pub(super) previews: bool,
    pub(super) view: bool,
    pub(super) full: bool,
}

impl Waiting {
    pub(super) fn now(generation: Option<u64>) -> Waiting {
        Waiting { at: std::time::Instant::now(), generation, previews: false, view: false, full: false }
    }
}

impl Work {
    pub(super) fn new(ctx: &egui::Context) -> Work {
        let (tx, rx) = channel();
        Work {
            analysis: None,
            analysis_of: Vec::new(),
            analysed: 0,
            analysis_cache: Default::default(),
            apart: Default::default(),
            to_keep: Default::default(),
            foreseen: None,
            rendered: 0,
            viewer: work::Viewer::new(ToApp { tx: tx.clone(), ctx: ctx.clone(), cancel: Arc::new(AtomicBool::new(false)) }),
            tx,
            rx,
            generation: Arc::new(AtomicU64::new(0)),
            placed: 0,
            measure_cancel: Arc::new(AtomicBool::new(false)),
            measure_round: 0,
            told: None,
            remeasure: None,
            recrop: false,
            stale: None,
            launched: None,
            deferred: false,
            waiting: None,
        }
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

impl App {
    pub(super) fn to_app(&self, ctx: &egui::Context, cancel: Arc<AtomicBool>) -> ToApp {
        ToApp { tx: self.work.tx.clone(), ctx: ctx.clone(), cancel }
    }

    /// The frames changed places (some gone, some between the others, or
    /// another roll's): the work under way knew them by their index, what it
    /// still sends is dropped, and what was made from it forgotten. The
    /// caller has them measured, or rendered, again.
    pub(super) fn places_changed(&mut self) {
        let generation = self.work.generation.fetch_add(1, Ordering::Relaxed) + 1;
        // Nothing is being rendered for these places yet.
        (self.work.placed, self.work.rendered) = (generation, generation);
        self.work.measure_round += 1;
        self.work.launched = None;
        self.work.viewer.forget();
        (self.work.analysis, self.work.analysis_of) = (None, Vec::new());
        self.work.apart.clear();
        self.forget_analyses();
        self.delete.clear();
        self.renumbering = None;
        self.others = None;
        self.visible.clear();
        self.reach = None;
        let guide = (self.view.crop.overlay, self.view.crop.spiral);
        self.view = FrameView::default();
        (self.view.crop.overlay, self.view.crop.spiral) = guide;
    }

    /// Measure the frames again (`only`: those, besides those still to
    /// measure), for settings the measurement depends on (crop, deskew,
    /// infrared cleaning, black level). Their previews stay until the new
    /// ones come.
    pub(super) fn measure(&mut self, ctx: &egui::Context, only: Which) {
        self.measure_again(ctx, only, false);
    }

    /// [`App::measure`]; `recrop`: only the crop changed, the frames'
    /// lean and borders are given back as they were found.
    pub(super) fn measure_again(&mut self, ctx: &egui::Context, only: Which, recrop: bool) {
        let Ok(res) = &self.resolved else { return };
        let roll = res.roll.clone();
        self.work.measure_cancel.store(true, Ordering::Relaxed);
        self.work.measure_cancel = Arc::new(AtomicBool::new(false));
        self.work.measure_round += 1;
        let mut todo: Vec<(usize, RollFrame, Option<Known>)> = self
            .roll_frames()
            .into_iter()
            .enumerate()
            .filter(|(i, _)| only.has(*i) || (self.frames[*i].measured.is_none() && self.frames[*i].error.is_none()) || self.frames[*i].remeasuring || self.frames[*i].stopped)
            .map(|(i, f)| (i, f, self.frames[i].measured.as_ref().filter(|_| recrop).map(|m| m.known())))
            .collect();
        // A crop changed: the frames stay shown, and their tools usable,
        // until measured again (a few tenths of a second each).
        for (i, _, known) in &todo {
            let f = &mut self.frames[*i];
            f.stopped = false;
            f.remeasuring = known.is_some();
            if known.is_none() {
                (f.measured, f.proxy, f.error, f.dirt) = (None, None, None, None);
            }
        }
        // The selected frame and those in view first.
        let first: Vec<usize> = self.selected.into_iter().chain(self.visible.iter().copied()).collect();
        todo.sort_by_key(|(i, ..)| first.iter().position(|j| j == i).unwrap_or(usize::MAX));
        self.forget_analyses();
        work::measure(todo, roll, self.work.measure_round, self.to_app(ctx, self.work.measure_cancel.clone()));
    }

    /// Whether previews are being rendered, or wait to be.
    pub(super) fn busy(&self) -> bool {
        self.work.stale.is_some() || self.work.rendered != self.work.generation.load(Ordering::Relaxed)
    }

    pub(super) fn measuring(&self) -> usize {
        self.frames.iter().filter(|f| (f.measured.is_none() && f.error.is_none() && !f.stopped) || f.remeasuring).count()
    }

    /// Whether frames are being measured, previews or the frame view
    /// rendered: what Stop stops.
    pub(super) fn working(&self) -> bool {
        self.dir.is_some() && (self.measuring() > 0 || self.busy() || self.view.asked.is_some())
    }

    /// Stop what is measured and rendered (Stop, Escape): see
    /// [`App::stop_measuring`], [`App::stop_previews`], [`App::stop_view`].
    pub(super) fn stop_work(&mut self) {
        self.stop_measuring();
        self.stop_previews();
        self.stop_view();
    }

    /// Stop the measuring: the frames it had not done are left (not
    /// measured, or measured for the settings before: `Frame::stopped`)
    /// until the next measuring, Recompute's or a setting's.
    pub(super) fn stop_measuring(&mut self) {
        self.work.measure_cancel.store(true, Ordering::Relaxed);
        // Another for what comes next: a frame scanned after is measured.
        self.work.measure_cancel = Arc::new(AtomicBool::new(false));
        self.work.measure_round += 1;
        // Those waiting for the pointer's release are out of date too.
        let waiting = self.work.remeasure.take();
        self.work.recrop = false;
        let mut left = 0;
        for (i, f) in self.frames.iter_mut().enumerate() {
            let waited = f.error.is_none() && !f.stopped && waiting.as_ref().is_some_and(|w| w.has(i));
            if waited || (f.measured.is_none() && f.error.is_none() && !f.stopped) || f.remeasuring {
                (f.stopped, f.remeasuring) = (true, false);
                left += 1;
            }
        }
        if left > 0 {
            self.log.push(format!("Measuring stopped: {left} frames left"));
        }
    }

    /// Stop the previews' render: those shown stay, the others wait for
    /// the next change.
    pub(super) fn stop_previews(&mut self) {
        if !self.busy() {
            return;
        }
        (self.work.stale, self.work.launched, self.work.deferred) = (None, None, false);
        let current = self.work.generation.load(Ordering::Relaxed);
        // The renders under way stop: a newer generation, counted as done,
        // on the same analysis when it was there.
        let next = self.work.generation.fetch_add(1, Ordering::Relaxed) + 1;
        if self.work.analysed == current {
            self.work.analysed = next;
        }
        self.work.rendered = next;
        self.log.push("Previews stopped".to_string());
    }

    /// Stop the frame view's render; it is not asked again until something
    /// changes (the zoom, a setting, the frame).
    pub(super) fn stop_view(&mut self) {
        if let Some(asked) = self.view.asked.take() {
            self.work.viewer.stop();
            self.view.failed = Some(asked);
        }
    }

    /// Send the next tiles of the render being uploaded to the graphics
    /// card, and show it once they are all there.
    pub(super) fn upload(&mut self, ctx: &egui::Context) {
        let Some(u) = &mut self.view.uploading else { return };
        let options = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, ..egui::TextureOptions::LINEAR };
        let mut sent = 0;
        let _t = plenka_roll::perf::stage("upload", 0);
        while sent < UPLOAD_PER_FRAME {
            let Some((k, at, image)) = u.tiles.pop_front() else { break };
            sent += image.width() * image.height() * 4;
            let name = format!("detail-{k}-{}-{}", at.min.x, at.min.y);
            if let Some(clips) = &mut u.view.clips
                && let Some(marks) = super::gauges::clips(&image)
            {
                clips[k].push((at, ctx.load_texture(format!("clips-{name}"), marks, options)));
            }
            u.view.levels[k].push((at, ctx.load_texture(name, image, options)));
        }
        if u.tiles.is_empty() {
            self.view.detail = self.view.uploading.take().map(|u| u.view);
            self.view_shown();
        }
        ctx.request_repaint();
    }

    pub(super) fn receive(&mut self, ctx: &egui::Context) {
        let mut scanned = Vec::new();
        let (mut failed, mut over) = (None, Vec::new());
        self.away.scanning = self.scan.busy().then(|| self.away.scanning.unwrap_or_else(Instant::now));
        let long = self.exporting() || self.scan.busy() || self.protection.busy() || self.import_busy();
        while let Ok(m) = self.work.rx.try_recv() {
            let fails = matches!(&m, Msg::ScanDone(Err(e)) | Msg::HolderPreview(Err(e)) | Msg::Ejected(Err(e)) if *e != plenka_roll::progress::Cancelled.to_string());
            // Not what the user stopped.
            let stopped = |e: &String| *e == plenka_roll::progress::Cancelled.to_string();
            over.extend(match &m {
                Msg::ScanDone(r) if !r.as_ref().is_err_and(stopped) => Some(Over::Scan),
                Msg::HolderPreview(r) if !r.as_ref().is_err_and(|e| stopped(e)) => Some(Over::Preview),
                Msg::ExportDone(r) if !r.as_ref().is_err_and(stopped) => Some(Over::Export),
                _ => None,
            });
            let m = match self.scan.receive(m, ctx) {
                Ok(done) => {
                    scanned.extend(done);
                    if fails {
                        failed = self.scan.status.clone().and_then(Result::err);
                    }
                    continue;
                }
                Err(m) => m,
            };
            match m {
                Msg::Line(s) => self.log.push(s),
                Msg::Measured { round, .. } | Msg::Failed { round, .. } if round != self.work.measure_round => {}
                Msg::Measured { index, measured, proxy, .. } => self.frame_measured(index, Ok((measured, proxy))),
                Msg::Failed { index, error, .. } => self.frame_measured(index, Err(error)),
                Msg::Analysis { generation, analysis, frames } => {
                    if generation == self.work.generation.load(Ordering::Relaxed) {
                        (self.work.analysis, self.work.analysis_of) = (Some(analysis), frames);
                        self.work.analysed = generation;
                        self.analysis_came();
                    }
                }
                Msg::Foreseen { dir, of, frames } => self.foreseen(dir, of, frames),
                Msg::Rendered { generation } => {
                    if generation == self.work.generation.load(Ordering::Relaxed) {
                        self.work.rendered = generation;
                        self.work.launched = None;
                        self.previews_shown(generation);
                    }
                }
                Msg::Unrendered { generation, .. } if generation < self.work.placed => {}
                // Once for each change, and not again while the banner has it.
                Msg::Unrendered { generation, error } => {
                    let told = self.work.told.replace(generation) == Some(generation) || self.errors.contains(&error);
                    if told { self.log.push(error) } else { self.fail(error) }
                }
                Msg::Preview { round: Some(round), .. } if round != self.work.measure_round => {}
                Msg::Preview { round: None, generation, .. } | Msg::Detail { generation, .. } if generation < self.work.placed => {}
                Msg::Preview { index, generation, image, orient, span, .. } => {
                    self.cover_seen(index, generation, &image);
                    if let Some(f) = self.frames.get_mut(index).filter(|f| generation >= f.shown) {
                        f.histogram = Some(super::histogram::Histogram::of(&image));
                        f.texture = Some(ctx.load_texture(format!("frame-{index}"), image.clone(), egui::TextureOptions::LINEAR));
                        (f.image, f.clips) = (Some(image), None);
                        (f.shown, f.orient, f.span) = (generation, orient, span);
                    }
                }
                Msg::Detail { index, generation, edge, whole, result } => self.detail_rendered(index, generation, edge, whole, result),
                Msg::Defects { key, result } => self.defects_drawn(ctx, key, result),
                Msg::RingTile { tiles, key, slot, result } => match tiles {
                    work::Tiles::Ring => self.ring_tile(ctx, key, slot, result),
                    work::Tiles::Strip => self.strip_tile(ctx, key, slot, result),
                },
                Msg::ExportFrame { pass, index, count } => {
                    if let Some(e) = &mut self.export {
                        (e.pass, e.at, e.count) = (pass, index + 1, count);
                    }
                }
                Msg::ExportDone(r) => self.export_done(r),
                m @ (Msg::ParityStep { .. } | Msg::Parity { .. } | Msg::ParityDone { .. } | Msg::Standing { .. }) => self.protection_told(ctx, m),
                m @ (Msg::Picture { .. } | Msg::ImportAt { .. } | Msg::Imported { .. }) => self.import_told(ctx, m),
                Msg::SupportWritten(r) => self.support_written(r),
                // The scan's, taken above.
                Msg::Ask(_) | Msg::Ejected(_) | Msg::Scanners(_) | Msg::HolderPreview(_) | Msg::ScanFrame { .. } | Msg::Transfer(_) | Msg::Warming | Msg::FrameScanned(_) | Msg::ScanDone(_) | Msg::WatchBegins(_) | Msg::Watched { .. } | Msg::WatchDone(_) | Msg::Camera(_) => {}
            }
        }
        let new = !scanned.is_empty();
        for s in scanned {
            self.scanned(ctx, s);
        }
        if !self.scan.busy() {
            self.batch_over();
        }
        if new {
            self.look_at_protection();
        }
        if !ctx.input(|i| i.focused) {
            over.into_iter().for_each(|o| self.tell_away(o));
        }
        // An export or a scan over while the user is elsewhere: the system
        // marks the window.
        if long && !self.exporting() && !self.scan.busy() && !self.protection.busy() && !self.import_busy() && !ctx.input(|i| i.focused) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
        }
        // The Scan screen shows it; the sheet, where the batch's first
        // frame leads, would not: the batch would look complete.
        if let Some(e) = failed {
            if self.screen == Screen::Scan { self.log.push(format!("scan: {e}")) } else { self.fail(format!("scan: {e}")) }
        }
        self.upload(ctx);
        if self.log.len() > 500 {
            self.log.drain(..self.log.len() - 500);
        }
    }

    /// Frame `index` measured (its measurements and its preview's proxy),
    /// or not; once every frame is, the previews are rendered.
    fn frame_measured(&mut self, index: usize, result: Result<(Arc<Measured>, Arc<Proxy>), String>) {
        if let Some(f) = self.frames.get_mut(index) {
            f.remeasuring = false;
        }
        match result {
            Ok((measured, proxy)) => {
                if let Some(f) = self.frames.get_mut(index) {
                    f.dirt = measured.dirt;
                    (f.measured, f.proxy) = (Some(measured), Some(proxy));
                }
                self.forget_analyses();
            }
            Err(error) => {
                self.fail(format!("frame {}: {error}", self.number_of(index)));
                if let Some(f) = self.frames.get_mut(index) {
                    (f.measured, f.proxy, f.error) = (None, None, Some(error));
                }
            }
        }
        if self.measuring() == 0 {
            self.work.stale = Some(Which::All);
        }
    }

    /// The frame view's render of frame `index` (for the analysis of
    /// `generation`, at a long edge of `edge` pixels or full size): its
    /// tiles to upload, coarsest first.
    fn detail_rendered(&mut self, index: usize, generation: u64, edge: Option<usize>, whole: bool, result: Result<work::Detail, String>) {
        if self.view.asked == Some((index, generation, edge, whole)) {
            self.view.asked = None;
        }
        match result {
            Ok(d) if d.partial => {
                // Tiles of the full size: added to those there, drawn over
                // what was shown before them.
                let key = (index, generation, edge, whole);
                let base = self.view.detail.clone().filter(|v| (v.index, v.generation, v.edge, v.whole) == key && v.have.is_some() && (v.clips.is_some() || !self.view.clipping));
                let mut view = match base {
                    Some(v) => v,
                    None => {
                        let under = self.on_screen(index).map(|mut v| v.under.take().map_or(v, |u| *u)).filter(|v| v.have.is_none());
                        DetailView { index, generation, edge, whole, span: d.span, width: d.width, height: d.height, orient: d.orient, levels: vec![Vec::new()], clips: self.view.clipping.then(|| vec![Vec::new()]), have: Some(Vec::new()), under: under.map(Box::new) }
                    }
                };
                let tiles: std::collections::VecDeque<_> = d.levels.into_iter().next().unwrap_or_default().into_iter().map(|([x, y], image)| {
                    let [w, h] = image.resolution();
                    (0, egui::Rect::from_min_size(egui::pos2(x as f32, y as f32), egui::vec2(w as f32, h as f32)), image)
                }).collect();
                view.have.get_or_insert_default().extend(tiles.iter().map(|(_, at, _)| [at.min.x as usize, at.min.y as usize]));
                self.view.uploading = Some(Uploading { view, tiles });
            }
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
                let view = DetailView { index, generation, edge, whole, span: d.span, width: d.width, height: d.height, orient: d.orient, levels: vec![Vec::new(); n], clips: self.view.clipping.then(|| vec![Vec::new(); n]), have: None, under: None };
                self.view.uploading = Some(Uploading { view, tiles });
            }
            Err(e) => {
                self.fail(format!("frame {}: {e}", self.number_of(index)));
                self.view.failed = Some((index, generation, edge, whole));
            }
        }
    }

    /// The number of frame `index`, as the sheet shows it.
    fn number_of(&self, index: usize) -> u32 {
        self.frames.get(index).map_or(index as u32 + 1, |f| f.number)
    }

    /// The export finished: the frames' dirt, or why it failed.
    fn export_done(&mut self, r: Result<Vec<Option<Dirt>>, String>) {
        match &r {
            Ok(dirt) => self.exported(dirt),
            // Stopped by its Stop button: no error.
            Err(e) if *e == plenka_roll::progress::Cancelled.to_string() => self.log.push(format!("export: {e}")),
            Err(e) => self.fail(format!("export: {e}")),
        }
        if let Some(e) = &mut self.export {
            e.done = Some(r.map(|_| ()));
            e.made.took = e.made.began.map_or(e.made.took, |t| t.elapsed());
        }
        self.others_seen = None;
    }

    /// The export is done: each frame's dirt, the dusty ones reported. The
    /// frames are found by their scans: some may have come or gone since it
    /// started, or another roll been opened (then nothing is to be told).
    pub(super) fn exported(&mut self, dirt: &[Option<Dirt>]) {
        let Some(e) = &self.export else { return };
        let dirt: std::collections::BTreeMap<&Path, Option<Dirt>> = e.scans.iter().map(PathBuf::as_path).zip(dirt.iter().copied()).collect();
        let mut ours = false;
        for f in &mut self.frames {
            if let Some(d) = dirt.get(f.path.as_path()) {
                f.dirt = d.or(f.dirt);
                ours = true;
            }
        }
        if !ours {
            return;
        }
        let Ok(res) = &self.resolved else { return };
        let named: Vec<(usize, String, Dirt)> = self
            .frames
            .iter()
            .filter_map(|f| Some((f.number as usize, f.path.file_name()?.to_string_lossy().into_owned(), f.dirt?)))
            .collect();
        let lines = Lines::default();
        plenka_roll::convert::report_dirt(&named, &res.roll, &|_| None, &lines);
        self.log.extend(lines.0.into_inner().into_iter().map(|l| l.trim_start_matches('\n').to_string()));
    }

    /// A frame was scanned. The first of a batch records the holder's black
    /// level and the frame format in the roll's settings (unless they set
    /// them) and opens the roll, unless it is open; each frame then joins
    /// it, if it is still the roll open, measured as it comes.
    pub(super) fn scanned(&mut self, ctx: &egui::Context, mut s: Scanned) {
        if let Some(a) = s.imported.take() {
            self.photographed(ctx, &s, &a);
            return;
        }
        let (batch, dir) = (s.batch.take(), s.dir.clone());
        self.join(ctx, s);
        if let Some(batch) = batch
            && self.dir.as_deref() == Some(dir.as_path())
        {
            self.foresee(ctx, batch);
        }
    }

    /// A camera's picture joined the roll in `s.dir`, imported as `a` says: the settings it
    /// needs are written here, those of the roll open being the interface's.
    fn photographed(&mut self, ctx: &egui::Context, s: &Scanned, a: &ImportArgs) {
        let number = plenka_roll::files::frame_number(&s.path, 0);
        if self.dir.as_deref() != Some(s.dir.as_path()) {
            // Another roll was opened meanwhile.
            let path = s.dir.join(FILE_NAME);
            let result = (|| {
                let mut f = if path.exists() { SettingsFile::load(&path)? } else { SettingsFile::default() };
                plenka_roll::import::settle(&mut f, number, s.first && plenka_roll::files::roll_scans(&s.dir).len() == 1, a);
                f.save(&path)
            })();
            if let Err(e) = result {
                self.fail(format!("{e:#}"));
            }
            return;
        }
        let before = self.settings.to_toml();
        plenka_roll::import::settle(&mut self.settings, number, self.frames.is_empty(), a);
        if self.settings.to_toml() != before {
            self.save();
            self.resolve();
        }
        // The live view stays in front of the next frame to take.
        if s.first && !self.scan.driving() {
            self.screen = Screen::Roll;
        }
        self.add_frame(ctx, &s.path);
        if let Some(w) = &s.warning {
            self.say(w.clone());
        }
    }

    /// Watch the camera's folder for the roll open.
    pub(super) fn start_watch(&mut self, ctx: &egui::Context) {
        if self.save_fails() {
            return;
        }
        let slides = self.resolved.as_ref().is_ok_and(|r| r.roll.film == RollFilm::Slide);
        let slide = self.scan.film == crate::scan::Film::Slide;
        if (!self.frames.is_empty() || self.settings.roll.contains_key(plenka_roll::settings_file::FILM)) && slides != slide {
            self.scan.status = Some(Err(if slides { tr!("This roll is one of positives: import negatives into a new one") } else { tr!("This roll is one of negatives: import positives into a new one") }.into()));
            return;
        }
        self.scan.watch(&self.work.tx, ctx);
    }

    fn join(&mut self, ctx: &egui::Context, s: Scanned) {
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
                self.work.remeasure = Some(Which::All);
                self.work.recrop = false;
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
                self.fail(format!("{e:#}"));
            }
        }
        self.path_input = s.dir.display().to_string();
        self.open(ctx, &s.dir);
    }

    /// A frame scanned into the roll open: shown and measured, without
    /// stopping the measuring of the others.
    pub(super) fn add_frame(&mut self, ctx: &egui::Context, path: &Path) {
        if self.frames.iter().any(|f| f.path == path) {
            return;
        }
        // The roll is about to move.
        self.keep_all();
        let number = plenka_roll::files::frame_number(path, self.frames.len());
        self.frames.push(Frame::new(number, path.to_path_buf()));
        self.infrared |= plenka_roll::files::ir_path(path).exists();
        self.log.push(format!("{}: scanned", path.display()));
        // A measuring of every frame waits for the pointer: it takes this one.
        if self.work.remeasure.is_some() {
            return;
        }
        let Ok(res) = &self.resolved else { return };
        let i = self.frames.len() - 1;
        let frame = self.roll_frames().swap_remove(i);
        work::measure(vec![(i, frame, None)], res.roll.clone(), self.work.measure_round, self.to_app(ctx, self.work.measure_cancel.clone()));
    }

    /// Render the stale previews, once every frame is measured: while the
    /// frame view is open, the selected frame's first, the others (the
    /// filmstrip's) once the frame view has its render.
    pub(super) fn render_stale(&mut self, ctx: &egui::Context) {
        if !self.view.open && std::mem::take(&mut self.work.deferred) {
            self.work.stale = Some(Which::All);
        }
        if self.work.deferred && self.view_idle(ctx) {
            // On the same analysis: the frame view's render stays good.
            self.work.deferred = false;
            let generation = self.work.generation.load(Ordering::Relaxed);
            self.launch_render(ctx, Which::All, generation);
            return;
        }
        if self.measuring() > 0 || self.resolved.is_err() {
            return;
        }
        let Some(mut only) = self.work.stale.take() else { return };
        // A render still under way is stopped by this one, which does its
        // frames too.
        if let Some(launched) = self.work.launched.take() {
            only = only.and(launched);
        }
        if self.view.open
            && let Some(i) = self.selected
            && only != Which::from(Some(i))
        {
            self.work.deferred = true;
            only = Which::from(Some(i));
        }
        let generation = self.work.generation.fetch_add(1, Ordering::Relaxed) + 1;
        if let Some(w) = self.work.waiting.as_mut().filter(|w| w.generation.is_none()) {
            w.generation = Some(generation);
        }
        self.launch_render(ctx, only, generation);
    }

    /// The previews of `generation` are all shown (the filmstrip's too,
    /// while the frame view is open): the change's `latency`, once.
    fn previews_shown(&mut self, generation: u64) {
        if self.work.deferred {
            return;
        }
        if let Some(w) = self.work.waiting.as_mut().filter(|w| w.generation == Some(generation) && !w.previews) {
            w.previews = true;
            plenka_roll::perf::lapse("latency", "previews", None, w.at.elapsed());
        }
    }

    /// The frame view's render is on the screen: the change's (or the
    /// view's opening) `latency`, first reduced (`view`), then full size
    /// (`view-full`).
    fn view_shown(&mut self) {
        let Some(d) = &self.view.detail else { return };
        let (index, generation, full) = (d.index, d.generation, d.edge.is_none());
        let Some(w) = self.work.waiting.as_mut().filter(|w| w.generation == Some(generation)) else { return };
        if !w.view {
            w.view = true;
            plenka_roll::perf::lapse("latency", "view", Some(index), w.at.elapsed());
        }
        if full && !w.full {
            w.full = true;
            plenka_roll::perf::lapse("latency", "view-full", Some(index), w.at.elapsed());
        }
    }

    /// Whether the frame view has all it needs, on the newest analysis,
    /// with nothing else waiting to be rendered.
    fn view_idle(&self, ctx: &egui::Context) -> bool {
        let current = self.work.generation.load(Ordering::Relaxed);
        self.work.stale.is_none()
            && self.measuring() == 0
            && self.work.rendered == current
            && self.work.analysed == current
            && self.view.asked.is_none()
            && self.view.uploading.is_none()
            && self.detail_wanted(ctx).is_none()
    }

    /// Render the previews of the frames `only`, of `generation`.
    fn launch_render(&mut self, ctx: &egui::Context, only: Which, generation: u64) {
        self.work.launched = Some(only.clone());
        let Ok(res) = &self.resolved else { return };
        let frames = self.roll_frames();
        let items: Vec<Item> = self
            .frames
            .iter()
            .zip(frames)
            .enumerate()
            .filter_map(|(index, (f, frame))| Some(Item { index, frame, measured: f.measured.clone()?, proxy: f.proxy.clone()? }))
            .collect();
        if items.is_empty() {
            // Nothing to render: done.
            (self.work.rendered, self.work.launched) = (generation, None);
            return;
        }
        let first: Vec<usize> = self.selected.into_iter().chain(self.visible.iter().copied()).collect();
        let cache = self.work.analysis_cache.clone();
        let job = work::RenderJob { items, args: res.roll.clone(), generation, only, first };
        work::render(job, self.work.generation.clone(), cache, self.to_app(ctx, Arc::new(AtomicBool::new(false))));
    }

    /// Measure every frame again from the files (the scans that came in the
    /// folder since added), then the roll's analysis and its previews.
    pub(super) fn recompute(&mut self, ctx: &egui::Context) {
        let Some(dir) = self.dir.clone() else { return };
        let mut added = 0;
        self.keep_all();
        for (number, path) in plenka_roll::files::roll_scans(&dir) {
            if !self.frames.iter().any(|f| f.path == path) {
                self.frames.push(Frame::new(number, path));
                added += 1;
            }
        }
        if added > 0 {
            // In the roll's order: the indices change.
            self.frames.sort_by(|a, b| (a.number, &a.path).cmp(&(b.number, &b.path)));
            self.selected = None;
            self.also.clear();
            self.places_changed();
            self.log.push(format!("{}: {added} new frames", dir.display()));
        }
        self.infrared = self.frames.iter().any(|f| plenka_roll::files::ir_path(&f.path).exists());
        self.work.viewer.forget();
        self.work.remeasure = None;
        self.work.recrop = false;
        self.measure(ctx, Which::All);
    }
}
