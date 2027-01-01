// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The work done off the interface thread: measuring the frames of a roll
//! (with their reduced copies), rendering previews, exporting. Results come
//! back as [`Msg`]s; each job is stopped by its own flag or generation.

use crate::i18n::tr;
use eframe::egui;
use eframe::egui::Color32;
use plenka_drivers::scanner::Pictures;
use plenka_roll::convert::{self, AnalysisCache, Measured, Proxy, RollAnalysis, RollFrame};
use plenka_roll::device::Connected;
use plenka_roll::perf;
use plenka_roll::progress::{Cancelled, Event, Halt, Pass, Report};
use plenka_roll::camera::{self, Do, Told};
use plenka_roll::import::{ImportArgs, Imported, Source, Watched};
use plenka_roll::settings::FilmArg;
use plenka_roll::parity::{self, Amount, Cost, Outcome, Standing, Step};
use plenka_roll::renumber::Ranges;
use plenka_roll::scanning::{self, BatchStep, Session};
use plenka_roll::settings::{AreaMm, ColorSpaceArg, ConvertArgs, OutFormat, RollFilm, ScanFramesArgs};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};

/// Long edge of the reduced frames kept for previews, in pixels.
pub const PROXY_EDGE: usize = 800;

/// What the work sends back.
pub enum Msg {
    /// A line of the report.
    Line(String),
    /// Frame `index` measured, by the measuring started as `round`.
    Measured { round: u64, index: usize, measured: Arc<Measured>, proxy: Arc<Proxy> },
    Failed { round: u64, index: usize, error: String },
    /// The roll's analysis behind the previews of `generation`, before
    /// they are rendered.
    Analysis {
        generation: u64,
        analysis: Arc<RollAnalysis>,
        /// The indexes of the frames it was made of, in its order.
        frames: Vec<usize>,
    },
    /// The analysis or a preview of `generation` failed.
    Unrendered { generation: u64, error: String },
    /// The previews of `generation` are rendered (or a newer one stopped
    /// them).
    Rendered { generation: u64 },
    /// A frame rendered for the frame view, for the analysis of
    /// `generation`: reduced to a long edge of `edge` pixels, or at full
    /// size (None).
    Detail { index: usize, generation: u64, edge: Option<usize>, whole: bool, result: Result<Detail, String> },
    /// A frame's preview; generation 0 is the frame alone, before the roll,
    /// by the measuring started as `round`.
    Preview { index: usize, generation: u64, round: Option<u64>, image: egui::ColorImage, orient: Orient, span: Span },
    /// What the infrared cleaning found, drawn as [`defects`] was asked.
    Defects { key: u64, result: Result<Detail, String> },
    /// Variant `slot` of the ring-around or of the test strip (`tiles`)
    /// asked as `key`.
    RingTile { tiles: Tiles, key: u64, slot: usize, result: Result<egui::ColorImage, String> },
    /// The export reached frame `index` of `count` in `pass`.
    ExportFrame { pass: Pass, index: usize, count: usize },
    /// The export finished: how dusty each frame is, where measured.
    ExportDone(Result<Vec<Option<convert::Dirt>>, String>),
    /// What the person at the scanner has to do (`plustek::ASKS`).
    Ask(&'static str),
    /// The film holder given back, in words (or not).
    Ejected(Result<&'static str, String>),
    /// The scanners plugged in.
    Scanners(Result<Vec<Connected>, String>),
    /// The holder's preview, and the frames found on it.
    HolderPreview(Result<Box<HolderPreview>, String>),
    /// The scan reached frame `index` of `count` (the one before may still
    /// be being written).
    ScanFrame { index: usize, count: usize },
    /// A transfer from the scanner, percent done.
    Transfer(f64),
    /// The scanner's lamp warms up, until the next transfer.
    Warming,
    /// A frame's scan is written (with its infrared pass): the roll can
    /// show it while the next ones are scanned.
    FrameScanned(std::path::PathBuf),
    /// The frames of the batch under way for the roll in `dir`, measured on the
    /// holder's preview with the black level and the film `of`.
    Foreseen { dir: PathBuf, of: (Option<[f32; 3]>, RollFilm), frames: Vec<(PathBuf, Arc<Measured>)> },
    /// The report for support is written, there (or not).
    SupportWritten(Result<PathBuf, String>),
    /// The work on the roll's parity numbered `round`: at this step, then
    /// percent of it done.
    ParityStep { round: u64, step: Step },
    Parity { round: u64, percent: f64 },
    /// It is over.
    ParityDone { round: u64, result: Result<Outcome, String> },
    /// How the roll's parity stands, looked at for the `look`th time, and
    /// what each of [`AMOUNTS`] costs; when the scans were last found intact.
    Standing { look: u64, standing: Standing, costs: [Option<Cost>; 2], intact: Option<u64> },
    /// A picture to import, looked at for the window opened as `round`: its
    /// file, a small copy and the film it seems to be.
    Picture { round: u64, path: PathBuf, result: Result<Box<Seen>, String> },
    /// The import reached picture `index` of `count`; it is over.
    ImportAt { round: u64, index: usize, count: usize },
    Imported { round: u64, result: Result<Box<Imported>, String> },
    /// A picture that arrived in the folder watched is being imported; it is, or not;
    /// the folder is no longer watched.
    WatchBegins(PathBuf),
    Watched { path: PathBuf, result: Result<Box<Imported>, String> },
    WatchDone(Result<(), String>),
    /// A camera driven, but its live view (`Slot`).
    Camera(Box<Told>),
    /// The frames are scanned (or the scan failed, or was stopped).
    ScanDone(Result<(), String>),
}

/// A report that sends to the interface, and wakes it.
#[derive(Clone)]
pub struct ToApp {
    pub tx: Sender<Msg>,
    pub ctx: egui::Context,
    pub cancel: Arc<AtomicBool>,
}

impl ToApp {
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }
}

impl Report for ToApp {
    fn event(&self, e: Event<'_>) {
        match e {
            Event::Frame { pass, index, count, .. } => {
                self.send(Msg::Line(e.to_string()));
                self.send(Msg::ExportFrame { pass, index, count });
            }
            Event::Ask(what) => {
                self.send(Msg::Line(what.to_string()));
                self.send(Msg::Ask(what));
            }
            Event::Warming => {
                self.send(Msg::Line(e.to_string()));
                self.send(Msg::Warming);
            }
            Event::Transfer { got, total } => self.send(Msg::Transfer(plenka_roll::progress::percent(got, total))),
            _ => self.send(Msg::Line(e.to_string())),
        }
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn halt(&self) -> Option<&dyn Halt> {
        Some(self)
    }
}

impl Halt for ToApp {
    fn halted(&self) -> bool {
        self.cancelled()
    }
}

/// Do `work` on its thread: a panic there (a mistake of plenka's) is an error
/// like another, so that what waits for the work hears of its end.
fn guarded<T>(work: impl FnOnce() -> anyhow::Result<T>) -> anyhow::Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|p| {
        let what = p.downcast_ref::<String>().map(String::as_str).or(p.downcast_ref::<&str>().copied()).unwrap_or("?");
        Err(anyhow::anyhow!(tr!("a mistake in plenka stopped this work, please report it ({})", what)))
    })
}

/// A report that keeps nothing (provisional analyses).
struct Quiet;

impl Report for Quiet {
    fn event(&self, _: Event<'_>) {}
}

/// The previews rendered at once after the first: more share the
/// processor for little (24 previews of 800 px: the first alone then 4 at
/// once, the first shown in 50 ms, the eighth in 260, the last in 670;
/// 8 at once from the start: 150, 300 and 610 ms).
const PREVIEWS_AT_ONCE: usize = 4;

/// How many frames to work on at once (each one's work is parallel
/// within).
fn workers(limit: usize) -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, limit)
}

/// How many of `frames` to measure at once: at most three (the
/// interface keeps a core), fewer for large scans or little memory free
/// ([`convert::frames_at_once`]).
fn measure_workers(frames: &[(usize, RollFrame, Option<convert::Known>)]) -> usize {
    convert::frames_at_once(frames.iter().map(|(_, f, _)| f.input.as_path()), 3)
}

/// The settings a preview is rendered with: the frame's, drawn in sRGB on
/// the screen, nothing written.
fn preview_args(a: &ConvertArgs) -> ConvertArgs {
    let mut p = a.clone();
    p.color_space = ColorSpaceArg::Srgb;
    p.contact = None;
    p.contact_sheet = false;
    p.extra.clear();
    p.resize = None;
    p.format = Some(OutFormat::Tiff);
    p
}

/// The previews of a generation stop once a newer one starts.
struct Stale<'a> {
    current: &'a AtomicU64,
    generation: u64,
}

impl Report for Stale<'_> {
    fn event(&self, _: Event<'_>) {}

    fn cancelled(&self) -> bool {
        self.current.load(Ordering::Relaxed) != self.generation
    }

    fn halt(&self) -> Option<&dyn Halt> {
        Some(self)
    }

    fn accel(&self) -> Option<&dyn plenka_roll::progress::Accel> {
        crate::accel::accel()
    }
}

impl Halt for Stale<'_> {
    fn halted(&self) -> bool {
        self.cancelled()
    }
}

/// How a positive is turned: mirrored left-right, then turned clockwise a
/// number of quarter turns, as `convert::render` does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Orient {
    pub mirror: bool,
    pub quarters: u8,
}

impl Orient {
    pub fn new(mirror: bool, degrees: u16) -> Orient {
        Orient { mirror, quarters: (degrees / 90 % 4) as u8 }
    }

    /// As a matrix on coordinates from the picture's center, y down.
    pub fn matrix(self) -> [[i32; 2]; 2] {
        let mut m = if self.mirror { [[-1, 0], [0, 1]] } else { [[1, 0], [0, 1]] };
        for _ in 0..self.quarters {
            // A quarter turn clockwise: (x, y) to (-y, x).
            m = [[-m[1][0], -m[1][1]], [m[0][0], m[0][1]]];
        }
        m
    }

    /// What turns a picture oriented as `self` into one oriented as `to`
    /// (the same render, mirrored or turned since), as a matrix on
    /// coordinates from the picture's center, y down.
    pub fn towards(self, to: Orient) -> [[i32; 2]; 2] {
        let (a, b) = (to.matrix(), self.matrix());
        // `to` times `self` inverted (transposed: these are orthogonal).
        let mut t = [[0; 2]; 2];
        for (r, row) in t.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v = a[r][0] * b[c][0] + a[r][1] * b[c][1];
            }
        }
        t
    }
}

/// What a render covers of its picture, as shown (turned, mirrored), in
/// pixels of the full size: a reduced one's edges are on reduced pixels, a
/// little off. Drawn there, a preview and the full size cover each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    /// The picture's size.
    pub full: egui::Vec2,
    pub at: egui::Rect,
}

impl Default for Span {
    fn default() -> Span {
        Span { full: egui::Vec2::ZERO, at: egui::Rect::ZERO }
    }
}

impl Span {
    /// Of `proxy` cut to `picture` (whole without one).
    fn new(proxy: &Proxy, picture: Option<plenka_filmscan::frames::Rect>, orient: Orient) -> Span {
        let size = picture.map_or(proxy.whole().scan, |r| (r.width, r.height));
        let half = egui::vec2(size.0 as f32, size.1 as f32) / 2.0;
        let m = orient.matrix();
        let turned = |p: egui::Vec2| egui::vec2(m[0][0] as f32 * p.x + m[0][1] as f32 * p.y, m[1][0] as f32 * p.x + m[1][1] as f32 * p.y);
        let shown = turned(half).abs();
        let [l, t, r, b] = proxy.covered(picture).map(|v| v as f32);
        let corner = |x: f32, y: f32| (turned(egui::vec2(x, y) - half) + shown).to_pos2();
        Span { full: shown * 2.0, at: egui::Rect::from_two_pos(corner(l, t), corner(r, b)) }
    }
}

/// Render the preview of `frame` (index `i` in `roll`'s frames).
fn preview(frame: &RollFrame, i: usize, m: &Measured, proxy: &Proxy, roll: &RollAnalysis, a: &ConvertArgs, r: &dyn Report) -> anyhow::Result<(egui::ColorImage, Orient, Span)> {
    let fa = preview_args(frame.args.as_ref().unwrap_or(a));
    let an = convert::frame_analysis(roll.of_frame(i), frame);
    let number = plenka_roll::files::frame_number(&frame.input, i);
    let out = convert::render(proxy.cut(&fa, roll, m), &convert::Rendering { an: &an, rotation: roll.rotations[i], need: convert::Need::DISPLAY, a: &fa, number }, r)?;
    let (w, h) = (out.width, out.height);
    let orient = Orient::new(fa.mirror, roll.rotations[i]);
    Ok((egui::ColorImage::new([w, h], rgb(out)?), orient, Span::new(proxy, proxy.picture(&fa, roll, m), orient)))
}

/// A rendered frame's pixels.
fn rgb(out: convert::Rendered) -> anyhow::Result<Vec<Color32>> {
    let _t = perf::stage("rgb", out.width * out.height);
    rgb_of(&out.planes.expect("rendered for the screen"))
}

/// Pixels converted at once, a piece of the work for one thread.
const CHUNK: usize = 1 << 14;

/// Encoded planes (gray or color) as opaque pixels.
fn rgb_of(planes: &[Vec<f32>]) -> anyhow::Result<Vec<Color32>> {
    use rayon::prelude::*;
    use plenka_filmscan::samples::fill_u8;
    let n = match planes {
        [g] | [g, _, _] => g.len(),
        _ => anyhow::bail!("{} planes", planes.len()),
    };
    let mut out = vec![Color32::BLACK; n];
    out.par_chunks_mut(CHUNK).enumerate().for_each_init(
        || vec![[0u8; CHUNK]; planes.len()],
        |bytes, (k, px)| {
            let at = k * CHUNK;
            bytes.iter_mut().zip(planes).for_each(|(o, p)| fill_u8(&mut o[..px.len()], &p[at..]));
            match &bytes[..] {
                [g] => px.iter_mut().zip(g).for_each(|(p, &v)| *p = Color32::from_gray(v)),
                [r, g, b] => px.iter_mut().zip(r).zip(g).zip(b).for_each(|(((p, &r), &g), &b)| *p = Color32::from_rgb(r, g, b)),
                _ => unreachable!("checked above"),
            }
        },
    );
    Ok(out)
}

/// Side of the tiles a full-size frame is cut into (textures have a
/// largest size).
const TILE: usize = 2048;

/// A frame at full size, for the frame view: the image, and copies
/// halved down to about the preview's size (the screen's textures have no
/// mipmaps: drawing a large image small would alias).
pub struct Detail {
    pub width: usize,
    pub height: usize,
    pub orient: Orient,
    pub span: Span,
    /// Level `k` is the frame halved `k` times, cut in tiles: each tile's
    /// place (pixels of that level) and its image.
    pub levels: Vec<Vec<([usize; 2], egui::ColorImage)>>,
    /// Only some tiles of the full size (those seen), no halved levels.
    pub partial: bool,
}

/// Opaque pixels `px` (`w` x `h`) halved, by 2 x 2 averages, rows in
/// parallel.
fn halve(px: &[Color32], w: usize, h: usize) -> (Vec<Color32>, usize, usize) {
    use rayon::prelude::*;
    let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = vec![Color32::BLACK; nw * nh];
    out.par_chunks_mut(nw).enumerate().for_each(|(y, row)| {
        let (a, b) = (&px[2 * y * w..][..w], &px[(2 * y + 1).min(h - 1) * w..][..w]);
        for (x, o) in row.iter_mut().enumerate() {
            let (x0, x1) = (2 * x, (2 * x + 1).min(w - 1));
            let mean = |c: fn(&Color32) -> u8| ((c(&a[x0]) as u32 + c(&a[x1]) as u32 + c(&b[x0]) as u32 + c(&b[x1]) as u32 + 2) / 4) as u8;
            *o = Color32::from_rgb(mean(Color32::r), mean(Color32::g), mean(Color32::b));
        }
    });
    (out, nw, nh)
}

/// Pixels `px` (`w` x `h`) cut in tiles of [`TILE`] pixels, in parallel.
fn tiles(px: &[Color32], w: usize, h: usize) -> Vec<([usize; 2], egui::ColorImage)> {
    use rayon::prelude::*;
    let places: Vec<[usize; 2]> = (0..h).step_by(TILE).flat_map(|y0| (0..w).step_by(TILE).map(move |x0| [x0, y0])).collect();
    places
        .into_par_iter()
        .map(|[x0, y0]| {
            let (tw, th) = (TILE.min(w - x0), TILE.min(h - y0));
            let mut t = Vec::with_capacity(tw * th);
            for y in y0..y0 + th {
                t.extend_from_slice(&px[y * w + x0..y * w + x0 + tw]);
            }
            ([x0, y0], egui::ColorImage::new([tw, th], t))
        })
        .collect()
}

impl Detail {
    fn new(rgb: Vec<Color32>, width: usize, height: usize, (orient, span): (Orient, Span), smallest: usize) -> Detail {
        let _t = perf::stage("levels", width * height);
        let mut levels = vec![tiles(&rgb, width, height)];
        let (mut img, mut w, mut h) = (rgb, width, height);
        while w.max(h) / 2 >= smallest {
            (img, w, h) = halve(&img, w, h);
            levels.push(tiles(&img, w, h));
        }
        Detail { width, height, orient, span, levels, partial: false }
    }
}

/// What the frame view asks to be rendered: frame `item` (index `k` in
/// `roll`'s frames) with the settings `args` of `generation`, reduced to a
/// long edge of `edge` pixels, or at full size (None); `whole`: the whole
/// scan, not cut to the picture (to crop it on the positive).
pub struct ViewRequest {
    pub item: Item,
    pub k: usize,
    pub roll: Arc<RollAnalysis>,
    pub args: ConvertArgs,
    pub generation: u64,
    pub edge: Option<usize>,
    pub whole: bool,
    /// At full size: the part of the positive seen (pixels: left, top,
    /// right, bottom), to render only the tiles around it, and the tiles
    /// already there (their places). None: every tile and level.
    pub seen: Option<[f32; 4]>,
    pub have: Vec<[usize; 2]>,
}

/// The frame view's frame, loaded once (cleaned and straightened, at full
/// size) for the renders that follow: the measurement it was loaded for,
/// and its copy reduced for the screen.
struct Kept {
    input: PathBuf,
    measured: Arc<Measured>,
    full: Arc<Proxy>,
    screen: Option<Proxy>,
    /// Its render's steps, for the next render (the frame in front only).
    stages: convert::StageCache,
}

impl Kept {
    /// Whether it is `item`'s frame as `item` loads it: the same scan,
    /// cleaned of the same defects, turned by the same lean (what the
    /// loading does; the crop, black level and film only measure).
    fn holds(&self, item: &Item) -> bool {
        self.input == item.frame.input && (Arc::ptr_eq(&self.measured, &item.measured) || (self.measured.skew == item.measured.skew && self.measured.mask == item.measured.mask))
    }

    /// Its size in memory, bytes.
    fn bytes(&self) -> usize {
        let size = |p: &Proxy| {
            let w = p.whole();
            w.width * w.height * w.planes.len() * 4
        };
        size(&self.full) + self.screen.as_ref().map_or(0, size)
    }
}

/// The frames the viewer keeps loaded, the latest first: going back to the
/// previous frame does not read it again. As many as fit in a quarter of
/// the memory free when the viewer started (one at least); the frame in
/// front keeps its render's steps in as much again.
struct KeptFrames {
    frames: Vec<Kept>,
    budget: usize,
}

impl KeptFrames {
    fn new() -> KeptFrames {
        let free = plenka_roll::perf::available_mb().unwrap_or(4096) as usize;
        KeptFrames { frames: Vec::new(), budget: free / 4 * (1 << 20) }
    }

    /// The frames behind the first keep no render steps.
    fn behind(&mut self) {
        for k in &mut self.frames[1..] {
            k.stages = convert::StageCache::new(0);
        }
    }

    /// `item`'s frame put first, if kept.
    fn take(&mut self, item: &Item) -> bool {
        match self.frames.iter().position(|k| k.holds(item)) {
            Some(i) => {
                let k = self.frames.remove(i);
                self.frames.insert(0, k);
                self.behind();
                true
            }
            None => false,
        }
    }

    /// Keep `k` first, the oldest dropped past the budget.
    fn keep(&mut self, k: Kept) {
        self.frames.insert(0, k);
        self.behind();
        let mut total = 0;
        let budget = self.budget;
        let mut n = 0;
        self.frames.retain(|k| {
            total += k.bytes();
            n += 1;
            n == 1 || total <= budget
        });
    }
}

/// What the viewer's thread is asked.
#[derive(Default)]
struct Asked {
    request: Option<ViewRequest>,
    /// Drop the frame kept (the frame view closed).
    forget: bool,
    /// Stop the render under way (Stop pressed).
    stop: bool,
}

/// Renders the frame view's frame on a thread of its own, one request at
/// a time, the latest asked replacing one still waiting. The frame is read
/// and cleaned once, then each request only renders it.
pub struct Viewer {
    asked: Arc<(Mutex<Asked>, Condvar)>,
    front: Front,
}

/// The scan the viewer has in front, as long as it keeps it.
type Front = Arc<Mutex<Option<(PathBuf, std::sync::Weak<Proxy>)>>>;

impl Viewer {
    pub fn new(to: ToApp) -> Viewer {
        let asked: Arc<(Mutex<Asked>, Condvar)> = Default::default();
        let mine = asked.clone();
        let front = Front::default();
        let shown = front.clone();
        std::thread::spawn(move || {
            let mut kept = KeptFrames::new();
            loop {
                let request = {
                    let (lock, ready) = &*mine;
                    let mut a = lock.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if std::mem::take(&mut a.forget) {
                            kept.frames.clear();
                        }
                        if let Some(r) = a.request.take() {
                            a.stop = false;
                            break r;
                        }
                        a = ready.wait(a).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let (index, generation, edge, whole) = (request.item.index, request.generation, request.edge, request.whole);
                let job = perf::job("view", Some(index));
                // None from the render (superseded) as an answer: Ok(None).
                let result = guarded(|| view_render(request, &mut kept, &mine.0, &shown).transpose()).transpose();
                if matches!(result, Some(Err(_))) {
                    // Whatever state they were left in: loaded again.
                    kept.frames.clear();
                }
                match &result {
                    None => job.stopped(),
                    Some(Ok(d)) => job.pixels(d.width * d.height),
                    Some(Err(e)) => job.outcome::<()>(&Err(anyhow::anyhow!("{e:#}"))),
                }
                drop(job);
                if let Some(result) = result {
                    to.send(Msg::Detail { index, generation, edge, whole, result: result.map_err(|e: anyhow::Error| format!("{e:#}")) });
                }
            }
        });
        Viewer { asked, front }
    }

    /// The scan `input` at full size, if it is the one loaded.
    pub fn loaded(&self, input: &std::path::Path) -> Option<Arc<Proxy>> {
        let front = self.front.lock().unwrap_or_else(|e| e.into_inner());
        front.as_ref().filter(|f| f.0 == input)?.1.upgrade()
    }

    /// Render `r` once the work under way is done, instead of a request
    /// still waiting.
    pub fn ask(&self, r: ViewRequest) {
        let (lock, ready) = &*self.asked;
        lock.lock().unwrap_or_else(|e| e.into_inner()).request = Some(r);
        ready.notify_one();
    }

    /// Stop the render under way, and drop what waits: nothing is sent.
    pub fn stop(&self) {
        let (lock, ready) = &*self.asked;
        let mut a = lock.lock().unwrap_or_else(|e| e.into_inner());
        (a.request, a.stop) = (None, true);
        ready.notify_one();
    }

    /// Drop the frame kept, and what waits.
    pub fn forget(&self) {
        let (lock, ready) = &*self.asked;
        let mut a = lock.lock().unwrap_or_else(|e| e.into_inner());
        (a.request, a.forget) = (None, true);
        ready.notify_one();
    }
}

/// The viewer's work is cancelled as soon as a newer request waits: a
/// slider moved, the zoom changed, another frame chosen.
struct Superseded<'a>(&'a Mutex<Asked>);

impl Report for Superseded<'_> {
    fn event(&self, _: Event<'_>) {}

    fn cancelled(&self) -> bool {
        let a = self.0.lock().unwrap_or_else(|e| e.into_inner());
        a.request.is_some() || a.stop
    }

    fn halt(&self) -> Option<&dyn Halt> {
        Some(self)
    }

    /// The frame view's renders: on the graphics card if allowed.
    fn accel(&self) -> Option<&dyn plenka_roll::progress::Accel> {
        crate::accel::accel()
    }
}

impl Halt for Superseded<'_> {
    fn halted(&self) -> bool {
        self.cancelled()
    }
}

/// Render `r` from the frame kept (loaded first if it is another one).
/// None: a newer request came meanwhile, which goes first.
fn view_render(r: ViewRequest, kept: &mut KeptFrames, asked: &Mutex<Asked>, front: &Front) -> Option<anyhow::Result<Detail>> {
    let mut fa = preview_args(r.item.frame.args.as_ref().unwrap_or(&r.args));
    if r.whole {
        // Cropping: the vignette is the picture's, not the scan's.
        fa.vignette = 0.0;
    }
    let report = Superseded(asked);
    let superseded = |e: &anyhow::Error| e.downcast_ref::<Cancelled>().is_some();
    if !kept.take(&r.item) {
        match convert::load_proxy(&r.item.frame, &fa, r.item.measured.mask.as_deref(), Some(&r.item.measured.known()), None, &report) {
            Ok(full) => {
                let stages = convert::StageCache::new(kept.budget);
                kept.keep(Kept { input: r.item.frame.input.clone(), measured: r.item.measured.clone(), full: Arc::new(full), screen: None, stages })
            }
            Err(e) if superseded(&e) => return None,
            Err(e) => return Some(Err(e)),
        }
        if report.cancelled() {
            return None;
        }
    }
    let budget = kept.budget;
    let k = &mut kept.frames[0];
    *front.lock().unwrap_or_else(|e| e.into_inner()) = Some((k.input.clone(), Arc::downgrade(&k.full)));
    if k.stages.bytes() == 0 {
        k.stages = convert::StageCache::new(budget);
    }
    let proxy = match r.edge {
        Some(e) if e < k.full.long_edge() => {
            if k.screen.as_ref().is_none_or(|s| s.long_edge() != e) {
                k.screen = Some(k.full.reduced(e));
            }
            k.screen.as_ref().expect("reduced")
        }
        _ => &k.full,
    };
    let stages = &mut k.stages;
    let result = (|| {
        let an = convert::frame_analysis(r.roll.of_frame(r.k), &r.item.frame);
        let number = plenka_roll::files::frame_number(&r.item.frame.input, r.k);
        let picture = if r.whole { None } else { proxy.picture(&fa, &r.roll, &r.item.measured) };
        // The whole scan (cropping) unturned: the view turns it as it is
        // dragged, at once.
        let warp = if r.whole { Default::default() } else { convert::warp_of(&fa, r.item.measured.upright) };
        let rotation = r.roll.rotations[r.k];
        // The steps' source: the size rendered, the picture cut, the
        // strokes laid.
        let source = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (proxy.long_edge(), format!("{picture:?} {:?} {warp:?}", fa.retouch)).hash(&mut h);
            h.finish()
        };
        let orient = Orient::new(fa.mirror, rotation);
        let span = Span::new(proxy, picture, orient);
        if let (None, false, Some(seen)) = (r.edge, r.whole, r.seen) {
            // Full size: only the tiles around what is seen.
            let frame = proxy.frame_retouched(picture, warp, &fa.retouch, &report)?;
            let (fw, fh) = (frame.img.width as usize, frame.img.height as usize);
            let (ow, oh) = if rotation % 180 == 90 { (fh, fw) } else { (fw, fh) };
            let parts = tiles_seen(ow, oh, seen, &r.have);
            let rendered = convert::render_parts(frame, (stages, source), &convert::Rendering { an: &an, rotation, need: convert::Need::DISPLAY, a: &fa, number }, &parts, &report)?;
            let _t = perf::stage("rgb", parts.iter().map(|p| p.width * p.height).sum());
            let tiles = parts.iter().zip(&rendered).map(|(p, planes)| Ok(([p.x, p.y], egui::ColorImage::new([p.width, p.height], rgb_of(planes)?)))).collect::<anyhow::Result<_>>()?;
            return Ok(Detail { width: ow, height: oh, orient, span, levels: vec![tiles], partial: true });
        }
        let out = convert::render_cached(proxy.frame_retouched(picture, warp, &fa.retouch, &report)?, (stages, source), &convert::Rendering { an: &an, rotation, need: convert::Need::DISPLAY, a: &fa, number }, &report)?;
        let (w, h) = (out.width, out.height);
        Ok(Detail::new(rgb(out)?, w, h, (orient, span), PROXY_EDGE))
    })();
    match result {
        Err(e) if superseded(&e) => None,
        r => Some(r),
    }
}

/// The tiles of a positive `w` x `h` around `seen` (left, top, right,
/// bottom; half a tile more on each side, for a little panning) but those
/// in `have`, the nearest the middle of `seen` first.
pub fn tiles_seen(w: usize, h: usize, seen: [f32; 4], have: &[[usize; 2]]) -> Vec<plenka_filmscan::frames::Rect> {
    let ring = TILE as f32 / 2.0;
    let mut out = Vec::new();
    for y in (0..h).step_by(TILE) {
        for x in (0..w).step_by(TILE) {
            let (tw, th) = (TILE.min(w - x), TILE.min(h - y));
            let hit = (x as f32) < seen[2] + ring && ((x + tw) as f32) > seen[0] - ring && (y as f32) < seen[3] + ring && ((y + th) as f32) > seen[1] - ring;
            if hit && !have.contains(&[x, y]) {
                out.push(plenka_filmscan::frames::Rect { x, y, width: tw, height: th });
            }
        }
    }
    let (cx, cy) = ((seen[0] + seen[2]) / 2.0, (seen[1] + seen[3]) / 2.0);
    let far = |r: &plenka_filmscan::frames::Rect| ((r.x as f32 + r.width as f32 / 2.0 - cx).powi(2) + (r.y as f32 + r.height as f32 / 2.0 - cy).powi(2)) as i64;
    out.sort_by_key(far);
    out
}

/// Whose variants of a frame are rendered: the ring-around's, or the Print
/// tool's test strip's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tiles {
    Ring,
    Strip,
}

/// A frame with other settings: its place among the tiles, the settings, the
/// part of the picture wanted (left, top, right, bottom, 0 to 1; none: all).
pub struct Variant {
    pub slot: usize,
    pub args: ConvertArgs,
    pub part: Option<[f32; 4]>,
}

/// Variants of a frame: `item` (index `k` in `roll`'s frames) rendered from
/// its `proxy`, reduced to `edge` if given, asked as `key`.
pub struct RingJob {
    pub tiles: Tiles,
    pub item: Item,
    pub k: usize,
    pub roll: Arc<RollAnalysis>,
    pub edge: Option<usize>,
    pub variants: Vec<Variant>,
    pub key: u64,
}

/// A key for a new [`RingJob`], kept in `current`: the work asked before stops.
/// Never one given already, even to another roll's view, whose tiles may
/// still come.
pub fn tiles_key(current: &AtomicU64) -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    let key = LAST.fetch_add(1, Ordering::Relaxed) + 1;
    current.store(key, Ordering::Relaxed);
    key
}

/// The `part` of `image` (see [`Variant`]), a pixel at least.
fn part_of(image: egui::ColorImage, part: Option<[f32; 4]>) -> egui::ColorImage {
    let Some([x0, y0, x1, y1]) = part else { return image };
    let [w, h] = image.resolution();
    if w == 0 || h == 0 {
        return image;
    }
    let side = |a: f32, b: f32, n: usize| {
        let at = |v: f32| (v * n as f32).round() as usize;
        let from = at(a).min(n - 1);
        (from, at(b).clamp(from + 1, n))
    };
    let ((left, right), (top, bottom)) = (side(x0, x1, w), side(y0, y1, h));
    let pixels = (top..bottom).flat_map(|y| &image.pixels()[y * w + left..y * w + right]).copied().collect();
    egui::ColorImage::new([right - left, bottom - top], pixels)
}

/// Render the variants of `job`, sent one by one; stopped once `current`
/// is another key.
pub fn ring(job: RingJob, current: Arc<AtomicU64>, to: ToApp) {
    std::thread::spawn(move || {
        let report = Stale { current: &current, generation: job.key };
        let proxy = match job.edge {
            Some(e) if e < job.item.proxy.long_edge() => Arc::new(job.item.proxy.reduced(e)),
            _ => job.item.proxy.clone(),
        };
        use rayon::prelude::*;
        job.variants.par_iter().for_each(|Variant { slot, args: v, part }| {
            if report.cancelled() {
                return;
            }
            let timed = perf::job("ring", Some(job.item.index));
            let frame = RollFrame { args: Some(v.clone()), ..job.item.frame.clone() };
            let result = guarded(|| preview(&frame, job.k, &job.item.measured, &proxy, &job.roll, v, &report));
            timed.outcome(&result);
            drop(timed);
            match result {
                Err(e) if e.downcast_ref::<Cancelled>().is_some() => {}
                result => to.send(Msg::RingTile { tiles: job.tiles, key: job.key, slot: *slot, result: result.map(|(image, ..)| part_of(image, *part)).map_err(|e| format!("{e:#}")) }),
            }
        });
    });
}

/// The long edge the defects are drawn at: most frames of 35 mm whole.
const DEFECTS_EDGE: usize = 4096;

/// How much of a pixel is a defect's, straightened, for it to be marked.
const DEFECT_SHARE: f32 = 0.25;

/// Draw what the infrared pass of a frame found, on the part `picture` of
/// its scan straightened by `warp`; sent as [`Msg::Defects`], unturned.
pub fn defects(key: u64, (proxy, m): (Arc<Proxy>, Arc<Measured>), picture: Option<plenka_filmscan::frames::Rect>, warp: plenka_filmscan::perspective::Warp, to: ToApp) {
    std::thread::spawn(move || {
        let result = guarded(|| {
            let found = proxy.defects(&m, DEFECTS_EDGE).ok_or_else(|| anyhow::anyhow!("no infrared pass"))?;
            let orient = Orient::default();
            let span = Span::new(&found, picture, orient);
            let cut = found.frame_turned(picture, warp);
            let (width, height) = (cut.img.width as usize, cut.img.height as usize);
            let color = |on: bool| if on { crate::look::over::DEFECT } else { Color32::TRANSPARENT };
            let (mut on, mut w, mut h): (Vec<bool>, _, _) = (cut.planes[0].iter().map(|&v| v >= DEFECT_SHARE).collect(), width, height);
            let mut levels = Vec::new();
            loop {
                let mut level = tiles(&on.iter().map(|&v| color(v)).collect::<Vec<_>>(), w, h);
                level.retain(|(_, image)| image.pixels().contains(&crate::look::over::DEFECT));
                levels.push(level);
                if w.max(h) <= 256 {
                    break;
                }
                // Halved, a speck stays one: a mean would fade it away.
                let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
                let any = |x: usize, y: usize| (y..(y + 2).min(h)).any(|y| (x..(x + 2).min(w)).any(|x| on[y * w + x]));
                on = (0..nw * nh).map(|k| any(k % nw * 2, k / nw * 2)).collect();
                (w, h) = (nw, nh);
            }
            Ok(Detail { width, height, orient, span, levels, partial: false })
        });
        to.send(Msg::Defects { key, result: result.map_err(|e| format!("{e:#}")) });
    });
}

/// Measure the frames (each with its index in the roll), a few at a time,
/// each with its reduced copy, and show it at once on its own analysis (the
/// roll's comes when all are measured). `round` tells this measuring's
/// results from an older one's.
/// `Known`: what the frame's earlier measuring found that still holds.
pub fn measure(frames: Vec<(usize, RollFrame, Option<convert::Known>)>, a: ConvertArgs, round: u64, to: ToApp) {
    std::thread::spawn(move || {
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..measure_workers(&frames) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= frames.len() || to.cancelled() {
                            break;
                        }
                        let (index, f, known) = (frames[i].0, &frames[i].1, frames[i].2.as_ref());
                        let job = perf::job("measure", Some(index));
                        let result = guarded(|| convert::measure_with_proxy(f, &a, PROXY_EDGE, known, &to));
                        if let Ok((_, p)) = &result {
                            let (w, h) = p.whole().scan;
                            job.pixels(w * h);
                        }
                        job.outcome(&result);
                        drop(job);
                        match result {
                            Ok((m, proxy)) => {
                                let job = perf::job("preview", Some(index));
                                let alone = guarded(|| {
                                    let roll = convert::analyse_roll(std::slice::from_ref(f), std::slice::from_ref(&m), &a, &Quiet)?;
                                    preview(f, 0, &m, &proxy, &roll, &a, &Quiet)
                                });
                                job.outcome(&alone);
                                drop(job);
                                to.send(Msg::Measured { round, index, measured: Arc::new(m), proxy: Arc::new(proxy) });
                                // Provisional: the roll's render comes after, and
                                // tells of what still fails.
                                match alone {
                                    Ok((image, orient, span)) => to.send(Msg::Preview { index, generation: 0, round: Some(round), image, orient, span }),
                                    Err(e) => to.send(Msg::Line(format!("{}: {e:#}", f.input.display()))),
                                }
                            }
                            Err(e) => to.send(Msg::Failed { round, index, error: format!("{e:#}") }),
                        }
                    }
                });
            }
        });
    });
}

/// A measured frame for the roll's render: its index in the interface.
#[derive(Clone)]
pub struct Item {
    pub index: usize,
    pub frame: RollFrame,
    pub measured: Arc<Measured>,
    pub proxy: Arc<Proxy>,
}

/// Which frames (by their index) are to be measured or rendered again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Which {
    All,
    Frames(BTreeSet<usize>),
}

impl Which {
    pub fn has(&self, i: usize) -> bool {
        match self {
            Which::All => true,
            Which::Frames(f) => f.contains(&i),
        }
    }

    /// These and `other`'s.
    pub fn and(self, other: Which) -> Which {
        match (self, other) {
            (Which::Frames(mut a), Which::Frames(b)) => {
                a.extend(b);
                Which::Frames(a)
            }
            _ => Which::All,
        }
    }

    /// `now` (none yet, or those waiting) and these.
    pub fn added_to(self, now: &mut Option<Which>) {
        *now = Some(match now.take() {
            Some(w) => w.and(self),
            None => self,
        });
    }
}

/// One frame, or without it the whole roll.
impl From<Option<usize>> for Which {
    fn from(frame: Option<usize>) -> Which {
        frame.map_or(Which::All, |i| Which::Frames([i].into()))
    }
}

/// A render of the roll's previews: its frames, settings and generation.
pub struct RenderJob {
    pub items: Vec<Item>,
    pub args: ConvertArgs,
    pub generation: u64,
    /// The frames to render.
    pub only: Which,
    /// The frames rendered first, in this order.
    pub first: Vec<usize>,
}

/// Analyse the roll (its slow part kept in `cache`, for these
/// measurements) and send it, then render the job's previews, unless a
/// newer generation than its own is in `current`.
pub fn render(job: RenderJob, current: Arc<AtomicU64>, cache: Arc<AnalysisCache>, to: ToApp) {
    std::thread::spawn(move || {
        let RenderJob { items, args: a, generation, only, first } = job;
        let frames: Vec<RollFrame> = items.iter().map(|it| it.frame.clone()).collect();
        let measured: Vec<&Measured> = items.iter().map(|it| &*it.measured).collect();
        let roll = match guarded(|| convert::analyse_roll_cached(&frames, &measured, &a, &cache, &Quiet)) {
            Ok(r) => Arc::new(r),
            Err(e) => {
                to.send(Msg::Unrendered { generation, error: format!("analysis: {e:#}") });
                return to.send(Msg::Rendered { generation });
            }
        };
        to.send(Msg::Analysis { generation, analysis: roll.clone(), frames: items.iter().map(|it| it.index).collect() });
        let mut todo: Vec<usize> = (0..items.len()).filter(|&k| only.has(items[k].index)).collect();
        todo.sort_by_key(|&k| first.iter().position(|&i| i == items[k].index).unwrap_or(usize::MAX));
        // Preview `n` of `todo`; false once stopped.
        let render = |n: usize| -> bool {
            if current.load(Ordering::Relaxed) != generation {
                return false;
            }
            let k = todo[n];
            let it = &items[k];
            let job = perf::job("preview", Some(it.index));
            let result = guarded(|| preview(&it.frame, k, &it.measured, &it.proxy, &roll, &a, &Stale { current: &current, generation }));
            job.outcome(&result);
            drop(job);
            match result {
                Ok((image, orient, span)) => to.send(Msg::Preview { index: it.index, generation, round: None, image, orient, span }),
                Err(e) if e.downcast_ref::<Cancelled>().is_some() => return false,
                Err(e) => to.send(Msg::Unrendered { generation, error: format!("{}: {e:#}", it.frame.input.display()) }),
            }
            true
        };
        // The first (the frame selected, else the first seen) alone, with
        // every core: shown three times sooner than among others; then
        // PREVIEWS_AT_ONCE at a time (`preview_speed` in plenka-roll).
        if !todo.is_empty() && render(0) {
            let next = AtomicUsize::new(1);
            std::thread::scope(|s| {
                for _ in 0..workers(PREVIEWS_AT_ONCE) {
                    s.spawn(|| {
                        loop {
                            let n = next.fetch_add(1, Ordering::Relaxed);
                            if n >= todo.len() || !render(n) {
                                break;
                            }
                        }
                    });
                }
            });
        }
        to.send(Msg::Rendered { generation });
    });
}

/// Convert the roll to its positives, as `plenka convert` does, after
/// emptying the export folders `clear` of the roll in `dir`; `measured`:
/// every frame's measurements, when current (the analysis pass is then
/// skipped).
pub fn export(frames: Vec<RollFrame>, measured: Option<Vec<Arc<Measured>>>, a: ConvertArgs, trash: bool, to: ToApp) {
    std::thread::spawn(move || {
        let result = guarded(|| match trash {
            true => convert::export_roll(&frames, measured.as_deref(), &crate::app::discard, &a, &to),
            false => convert::convert_roll_measured(&frames, measured.as_deref(), &a, &to),
        });
        to.send(Msg::ExportDone(result.map_err(|e| format!("{e:#}"))));
    });
}

/// A picture to import, as the window shows it.
pub struct Seen {
    pub source: Source,
    pub image: egui::ColorImage,
    pub film: FilmArg,
}

/// The long side of the pictures to import as they are shown, pixels.
const SEEN: u32 = 160;

/// Look at the pictures `paths`, to be imported, one after the other.
pub fn see_pictures(paths: Vec<PathBuf>, round: u64, to: ToApp) {
    std::thread::spawn(move || {
        for path in paths {
            if to.cancelled() {
                return;
            }
            let result = guarded(|| {
                let source = Source::open(&path)?;
                let (img, film) = source.preview(SEEN)?;
                let image = egui::ColorImage::from_rgb([img.width as usize, img.height as usize], &img.data);
                Ok(Box::new(Seen { source, image, film }))
            });
            to.send(Msg::Picture { round, path, result: result.map_err(|e| format!("{e:#}")) });
        }
    });
}

/// An import's report: its progress, its lines in the interface's.
struct ImportReport {
    to: ToApp,
    round: u64,
}

impl Report for ImportReport {
    fn event(&self, e: Event<'_>) {
        match e {
            Event::Import { index, count } => self.to.send(Msg::ImportAt { round: self.round, index, count }),
            e => self.to.event(e),
        }
    }

    fn cancelled(&self) -> bool {
        self.to.cancelled()
    }
}

/// Import pictures into a roll.
pub fn import(args: ImportArgs, round: u64, to: ToApp) {
    std::thread::spawn(move || {
        let r = ImportReport { to, round };
        let result = guarded(|| plenka_roll::import::import(&args, &r));
        r.to.send(Msg::Imported { round, result: result.map(Box::new).map_err(|e| format!("{e:#}")) });
    });
}

/// Import the pictures that arrive in the folder `args` names, and those `there` already if
/// asked, until stopped.
pub fn watch(args: ImportArgs, there: bool, to: ToApp) {
    std::thread::spawn(move || {
        let told = |e: anyhow::Error| format!("{e:#}");
        let result = guarded(|| {
            plenka_roll::import::watch(&args, there, &to, &mut |w| to.send(match w {
                Watched::Begins(path) => Msg::WatchBegins(path),
                Watched::Done(path, result) => Msg::Watched { path, result: result.map(Box::new).map_err(told) },
            }))
        });
        to.send(Msg::WatchDone(result.map_err(told)));
    });
}

/// Opens the camera to drive.
pub type Connect = Arc<dyn Fn() -> anyhow::Result<Box<dyn plenka_drivers::ptp::Bus + Send>> + Send + Sync>;

/// The camera on the USB; none in the tests, whatever is plugged in.
pub fn usb_camera() -> Connect {
    Arc::new(|| if cfg!(test) { anyhow::bail!("no camera in the tests") } else { camera::connect() })
}

/// The latest picture of the live view: one not shown in time is replaced, never queued.
pub type Slot = Arc<Mutex<Option<camera::Seen>>>;

/// A report that does not stop: the pictures taken are imported to the last.
struct ToTheEnd(ToApp);

impl Report for ToTheEnd {
    fn event(&self, e: Event<'_>) {
        self.0.event(e);
    }
}

/// Drive the camera `connect` opens, until stopped or `asked` ends; its pictures, and those a
/// session cut short left, are imported as `args` says, each on its thread while the live
/// view goes on.
pub fn tether(args: ImportArgs, connect: Connect, asked: std::sync::mpsc::Receiver<Do>, positive: bool, slot: Slot, to: ToApp) {
    std::thread::spawn(move || {
        let told = |e: anyhow::Error| format!("{e:#}");
        let (taken, pictures) = std::sync::mpsc::channel::<PathBuf>();
        let (sender, kept) = (to.clone(), ToTheEnd(to.clone()));
        let roll = args.output.clone();
        let importing = std::thread::spawn(move || {
            for path in pictures {
                sender.send(Msg::WatchBegins(path.clone()));
                let one = ImportArgs { inputs: vec![path.clone()], watch: false, ..args.clone() };
                let result = guarded(|| plenka_roll::import::import(&one, &kept));
                // A scan now, or one already: its file has done its time. Any other stays.
                if result.as_ref().is_ok_and(|d| d.failed.is_empty() && !d.stopped) {
                    let _ = std::fs::remove_file(&path);
                }
                sender.send(Msg::Watched { path, result: result.map(Box::new).map_err(told) });
            }
        });
        let result = guarded(|| {
            let room = camera::waiting_room(&roll)?;
            camera::left_there(&room).into_iter().for_each(|p| drop(taken.send(p)));
            camera::drive(connect()?, &room, &asked, positive, &to, &mut |t| match t {
                Told::Taken(path) => drop(taken.send(path)),
                Told::Seen(s) => {
                    *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
                    to.ctx.request_repaint();
                }
                t => to.send(Msg::Camera(Box::new(t))),
            })
        });
        drop(taken);
        let _ = importing.join();
        to.send(Msg::WatchDone(result.map_err(told)));
    });
}

/// What is asked of a roll's parity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParityJob {
    /// The scans protected, so much; as they are, for these frames.
    Protect(Amount, Option<Ranges>),
    Check,
    Repair,
}

/// The parity's report: its progress is its own, not a scanner's.
struct ParityReport {
    to: ToApp,
    round: u64,
}

impl Report for ParityReport {
    fn event(&self, e: Event<'_>) {
        match e {
            Event::Parity(step) => self.to.send(Msg::ParityStep { round: self.round, step }),
            Event::Transfer { got, total } => self.to.send(Msg::Parity { round: self.round, percent: plenka_roll::progress::percent(got, total) }),
            e => self.to.event(e),
        }
    }

    fn cancelled(&self) -> bool {
        self.to.cancelled()
    }
}

/// Do `job` on the raw scans of the roll in `dir`.
pub fn protection(dir: PathBuf, job: ParityJob, round: u64, to: ToApp) {
    std::thread::spawn(move || {
        let r = ParityReport { to, round };
        let result = guarded(|| match &job {
            ParityJob::Protect(amount, accept) => parity::protect_roll(&dir, *amount, accept.as_ref(), &r),
            ParityJob::Check => parity::verify_roll(&dir, &r),
            ParityJob::Repair => parity::repair_roll(&dir, &r),
        });
        r.to.send(Msg::ParityDone { round, result: result.map_err(|e| format!("{e:#}")) });
    });
}

/// What [`parity`] is asked for by default, and what makes a whole frame again.
pub const AMOUNTS: [Amount; 2] = [Amount::Usual, Amount::Frame];

/// Look at the parity of the roll in `dir`: the disk may be slow.
pub fn standing(dir: PathBuf, look: u64, to: ToApp) {
    std::thread::spawn(move || to.send(Msg::Standing { look, standing: parity::standing(&dir), costs: AMOUNTS.map(|a| parity::cost(&dir, a)), intact: parity::last_intact(&dir) }));
}

/// Opens the scanner for what `scan-frames` is asked, its notes to
/// the report. Tests give a scripted scanner.
pub type Opener = Arc<dyn Fn(&ScanFramesArgs, &dyn Report) -> anyhow::Result<Session> + Send + Sync>;

/// Lists the scanners plugged in.
pub type Lister = Arc<dyn Fn() -> anyhow::Result<Vec<Connected>> + Send + Sync>;

/// The scanner plugged in.
pub fn usb_scanner() -> Opener {
    Arc::new(scanning::open_for)
}

/// The scanners on the USB; none in the tests, whatever is plugged in.
pub fn usb_scanners() -> Lister {
    Arc::new(|| if cfg!(test) { Ok(Vec::new()) } else { plenka_roll::device::connected() })
}

/// List the scanners plugged in.
pub fn list_scanners(list: Lister, to: ToApp) {
    std::thread::spawn(move || {
        let found = guarded(|| list()).map_err(|e| format!("{e:#}"));
        to.send(Msg::Scanners(found));
    });
}

/// The holder's preview for the interface.
pub struct HolderPreview {
    pub image: egui::ColorImage,
    /// Its resolution (dpi).
    pub dpi: f64,
    /// The frames found, mm (left, top, width, height) in the holder.
    pub areas: Vec<AreaMm>,
    /// How each was found.
    pub fits: Vec<plenka_filmscan::frames::Fit>,
    /// The holder's pictures, when they are always at the same places.
    pub pictures: Option<Pictures>,
    /// The scanner's model.
    pub scanner: Option<String>,
    /// What `--device` calls it: the frames are scanned on this one.
    pub device: String,
    /// The holder's black level (color film).
    pub black: Option<[f32; 3]>,
    /// Its file.
    pub path: PathBuf,
}

/// Measure the frames of `batch` on its preview, for the analysis of the roll
/// in `dir` while they are scanned. Without it, the roll is analysed on the
/// frames scanned alone.
pub fn foresee(dir: PathBuf, batch: crate::scan::Batch, a: ConvertArgs, to: ToApp) {
    std::thread::spawn(move || {
        let result = guarded(|| {
            let preview = plenka_roll::tiff::read(&batch.preview)?;
            let areas: Vec<AreaMm> = batch.frames.iter().map(|f| f.1).collect();
            let measured = convert::measure_preview(&preview, &areas, &a, &Quiet);
            Ok(batch.frames.into_iter().zip(measured).filter_map(|((p, _), m)| Some((p, Arc::new(m?)))).collect())
        });
        match result {
            Ok(frames) => to.send(Msg::Foreseen { dir, of: (a.black, a.film), frames }),
            Err(e) => to.send(Msg::Line(format!("{}: {e:#}", batch.preview.display()))),
        }
    });
}

/// A linear scan for the screen, brightest at white, as on a light table.
pub fn linear_image(img: &plenka_drivers::esci::job::Image) -> egui::ColorImage {
    let planes: Vec<Vec<f32>> = (0..img.color.samples_per_pixel() as usize).map(|c| plenka_roll::imageops::plane(img, c)).collect();
    let top = planes.iter().flat_map(|p| p.iter()).fold(1e-6f32, |m, &v| m.max(v));
    let byte = |v: f32| ((v / top).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    let rgb: Vec<u8> = match &planes[..] {
        [r, g, b] => r.iter().zip(g).zip(b).flat_map(|((&r, &g), &b)| [byte(r), byte(g), byte(b)]).collect(),
        _ => planes[0].iter().flat_map(|&v| [byte(v); 3]).collect(),
    };
    egui::ColorImage::from_rgb([img.width as usize, img.height as usize], &rgb)
}

/// `plenka_roll::support::report`, or the tests' own.
pub type Asker = fn(&[String], &dyn Report) -> String;

/// Ask the scanner what it is and write the report for support to `path`,
/// with `said`, the interface's lines.
pub fn support(path: PathBuf, said: Vec<String>, ask: Asker, to: ToApp) {
    std::thread::spawn(move || {
        let result = guarded(|| Ok(std::fs::write(&path, ask(&said, &to))?));
        to.send(Msg::SupportWritten(result.map_err(|e| format!("{}: {e:#}", path.display())).map(|()| path)));
    });
}

/// Scan the holder's preview (written as `preview<batch>.tiff` under `prefix`
/// with its annotated copy) and find the frames.
///
/// The scanner chosen, if it is not among those `list` finds now, is left for
/// the one taken by default.
pub fn scan_preview(open: Opener, list: Lister, mut a: ScanFramesArgs, prefix: String, batch: String, to: ToApp) {
    std::thread::spawn(move || {
        let result = guarded(|| {
            if let Ok(found) = list() {
                // With none, the opening's error names the one chosen.
                let gone = |d: &mut String| !found.is_empty() && found.iter().all(|c| c.id != *d);
                if let Some(d) = a.device.device.take_if(gone) {
                    to.send(Msg::Line(format!("the scanner {d} is not connected: the first found is used")));
                }
                to.send(Msg::Scanners(Ok(found)));
            }
            let Session { scanner: mut s, model, id } = open(&a, &to)?;
            let p = scanning::preview(s.as_mut(), &a, &prefix, &batch, &to)?;
            Ok(Box::new(HolderPreview { image: linear_image(&p.image), dpi: p.image.resolution as f64, areas: p.areas_mm(), black: p.black, fits: p.detection.fits, pictures: s.pictures(), scanner: model.map(str::to_string), device: id, path: p.path }))
        });
        to.send(Msg::HolderPreview(result.map_err(|e| format!("{e:#}"))));
    });
}

/// Give back the film holder the scanner `device` drew in.
pub fn eject(device: Option<String>, to: ToApp) {
    std::thread::spawn(move || {
        let result = guarded(|| plenka_roll::device::eject(device.as_deref(), &to)).map_err(|e| format!("{e:#}"));
        to.send(Msg::Ejected(result));
    });
}

/// Scan `areas` (mm in the holder) as frames `first`, `first + 1`… of the
/// roll at `prefix` (`files::roll_file`), never over an earlier scan.
pub fn scan_frames(open: Opener, a: ScanFramesArgs, areas: Vec<AreaMm>, placed_on: Option<Pictures>, first: u32, prefix: String, to: ToApp) {
    std::thread::spawn(move || {
        let result = guarded(|| {
            let path = |i: usize| plenka_roll::files::roll_file(&prefix, &format!("{:02}.tiff", first + i as u32));
            let frames: Vec<(AreaMm, PathBuf)> = areas.iter().enumerate().map(|(i, &area)| (area, path(i))).collect();
            if let Some(p) = frames.iter().find_map(|(_, p)| scanning::earlier_file(p)) {
                anyhow::bail!("{} already exists", p.display());
            }
            let Session { scanner: mut s, model, .. } = open(&a, &to)?;
            scanning::check_holder(s.as_ref(), placed_on.as_ref())?;
            scanning::check_areas(s.as_ref(), &a, &areas)?;
            scanning::scan_batch(s.as_mut(), &a, &frames, model, &a.convert_args, &to, &mut |step| match step {
                BatchStep::Begins(i) => {
                    let (area, n) = (areas[i], first + i as u32);
                    to.send(Msg::ScanFrame { index: i, count: areas.len() });
                    to.send(Msg::Line(format!("Frame {n} ({} of {}): {:.1} x {:.1} mm at {} dpi", i + 1, areas.len(), area.2, area.3, a.resolution)));
                }
                BatchStep::Written(_, frame) => to.send(Msg::FrameScanned(frame.path)),
            })?;
            Ok(())
        });
        to.send(Msg::ScanDone(result.map_err(|e| format!("{e:#}"))));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testroll::synthetic_roll;
    use plenka_roll::settings::CropArg;
    use std::sync::mpsc::{channel, Receiver};
    use std::time::Duration;

    /// The pixels for the screen as the serial code made them (8-bit RGB
    /// converted, halved, cut in tiles), across chunks, odd sizes and both
    /// plane counts.
    #[test]
    fn the_part_of_a_picture() {
        let image = || egui::ColorImage::new([6, 4], (0..24).map(Color32::from_gray).collect());
        let part = |p| {
            let i = part_of(image(), p);
            (i.resolution(), i.pixels().iter().map(|c| c.r()).collect::<Vec<_>>())
        };
        assert_eq!(part(None).0, [6, 4]);
        assert_eq!(part(Some([0.5, 0.25, 1.0, 0.75])), ([3, 2], vec![9, 10, 11, 15, 16, 17]));
        // Never empty, nor outside.
        assert_eq!(part(Some([1.0, 1.0, 1.0, 1.0])), ([1, 1], vec![23]));
        assert_eq!(part(Some([0.0, 0.0, 0.01, 9.0])).0, [1, 4]);
        assert_eq!(part_of(egui::ColorImage::new([0, 0], Vec::new()), Some([0.0; 4])).resolution(), [0, 0]);
    }

    #[test]
    fn pixels_halved_and_tiled_as_before() {
        let (w, h) = (2 * TILE + 37, TILE + 5);
        let plane = |k: usize| -> Vec<f32> { (0..w * h).map(|i| ((i * (7 + k) % 1013) as f32 / 900.0) - 0.05).collect() };
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        for planes in [vec![plane(0)], vec![plane(0), plane(1), plane(2)]] {
            let old: Vec<u8> = match &planes[..] {
                [g] => g.iter().flat_map(|&v| [byte(v); 3]).collect(),
                [r, g, b] => r.iter().zip(g).zip(b).flat_map(|((&r, &g), &b)| [byte(r), byte(g), byte(b)]).collect(),
                _ => unreachable!(),
            };
            let px = rgb_of(&planes).unwrap();
            assert_eq!(egui::ColorImage::new([w, h], px.clone()), egui::ColorImage::from_rgb([w, h], &old));
            // Halved as the old 2 x 2 means, on bytes.
            let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
            let mut halved = Vec::new();
            for y in 0..nh {
                let (y0, y1) = (2 * y, (2 * y + 1).min(h - 1));
                for x in 0..nw {
                    let (x0, x1) = (2 * x, (2 * x + 1).min(w - 1));
                    for c in 0..3 {
                        let at = |x: usize, y: usize| old[(y * w + x) * 3 + c] as u32;
                        halved.push(((at(x0, y0) + at(x1, y0) + at(x0, y1) + at(x1, y1) + 2) / 4) as u8);
                    }
                }
            }
            let (half, hw, hh) = halve(&px, w, h);
            assert_eq!((hw, hh), (nw, nh));
            assert_eq!(egui::ColorImage::new([hw, hh], half), egui::ColorImage::from_rgb([nw, nh], &halved));
            // Tiles: in order, each the rows of its place.
            let t = tiles(&px, w, h);
            assert_eq!(t.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [[0, 0], [TILE, 0], [2 * TILE, 0], [0, TILE], [TILE, TILE], [2 * TILE, TILE]]);
            let (at, last) = t.last().unwrap();
            assert_eq!(last.resolution(), [37, 5]);
            assert_eq!(last.pixels()[36 + 4 * 37], px[(at[1] + 4) * w + at[0] + 36]);
        }
    }

    /// `towards` takes a picture rendered one way to the same picture
    /// rendered another, as `convert::render` turns and mirrors: checked
    /// on a 3 x 2 plane, every pixel moved through the matrix.
    #[test]
    fn orientations_compose_as_the_render_does() {
        use plenka_roll::imageops::{mirror_plane, rotate_plane};
        let (w, h) = (3usize, 2usize);
        let raw: Vec<f32> = (0..w * h).map(|v| v as f32).collect();
        let render = |o: Orient| rotate_plane(w, h, mirror_plane(w, raw.clone(), o.mirror), o.quarters as u16 * 90);
        let all: Vec<Orient> = (0..8).map(|k| Orient::new(k >= 4, (k % 4) as u16 * 90)).collect();
        for &from in &all {
            for &to in &all {
                let (fw, fh, a) = render(from);
                let (tw, th, b) = render(to);
                let t = from.towards(to);
                for y in 0..fh {
                    for x in 0..fw {
                        // Pixel centers from the picture's center, doubled to stay whole.
                        let (px, py) = (2 * x as i32 + 1 - fw as i32, 2 * y as i32 + 1 - fh as i32);
                        let (qx, qy) = (t[0][0] * px + t[0][1] * py, t[1][0] * px + t[1][1] * py);
                        let (x2, y2) = ((qx + tw as i32 - 1) / 2, (qy + th as i32 - 1) / 2);
                        assert_eq!(a[y * fw + x], b[y2 as usize * tw + x2 as usize], "{from:?} to {to:?} at {x},{y}");
                    }
                }
            }
        }
    }

    fn next(rx: &Receiver<Msg>) -> Msg {
        rx.recv_timeout(Duration::from_secs(120)).expect("the work answers")
    }

    /// What stops a job before it starts: no frame to analyse, a scan
    /// that would overwrite an earlier one (refused before the scanner
    /// is opened).
    #[test]
    fn refused_before_any_work() {
        let (tx, rx) = channel();
        let to = ToApp { tx, ctx: egui::Context::default(), cancel: Arc::new(AtomicBool::new(false)) };
        render(RenderJob { items: Vec::new(), args: ConvertArgs::default(), generation: 4, only: Which::All, first: Vec::new() }, Arc::new(AtomicU64::new(4)), Default::default(), to.clone());
        let Msg::Unrendered { generation: 4, error } = next(&rx) else { panic!("the error first") };
        assert!(error.starts_with("analysis: "), "{error}");
        assert!(matches!(next(&rx), Msg::Rendered { generation: 4 }));

        let d = plenka_roll::testutil::tmp_dir("gui-work-refused");
        std::fs::write(d.join("r-02.tiff"), b"").unwrap();
        let prefix = d.join("r").display().to_string();
        let open: Opener = Arc::new(|_, _| panic!("not opened"));
        let a = crate::scan::ScanScreen::new(open.clone()).args(&prefix).unwrap();
        scan_frames(open, a, vec![(0.0, 0.0, 10.0, 10.0); 2], None, 1, prefix, to);
        let Msg::ScanDone(Err(e)) = next(&rx) else { panic!("refused") };
        assert!(e.ends_with("r-02.tiff already exists"), "{e}");
    }

    /// A panic in the work ends it with an error, told as such: nothing
    /// is left waiting.
    #[test]
    fn a_panic_is_an_error() {
        let (tx, rx) = channel();
        let to = ToApp { tx, ctx: egui::Context::default(), cancel: Arc::new(AtomicBool::new(false)) };
        let told = |e: &str| assert!(e.contains("a mistake in plenka") && e.contains("scanner on fire"), "{e}");
        let open: Opener = Arc::new(|_, _| panic!("scanner {}", "on fire"));
        let d = plenka_roll::testutil::tmp_dir("gui-work-panics");
        let prefix = d.join("r").display().to_string();
        let args = || crate::scan::ScanScreen::new(open.clone()).args(&prefix).unwrap();
        scan_frames(open.clone(), args(), vec![(0.0, 0.0, 10.0, 10.0)], None, 1, prefix.clone(), to.clone());
        let Msg::ScanDone(Err(e)) = next(&rx) else { panic!("a scan failed") };
        told(&e);
        scan_preview(open.clone(), usb_scanners(), args(), prefix.clone(), String::new(), to.clone());
        assert!(matches!(next(&rx), Msg::Scanners(Ok(_))), "the scanners first");
        let Msg::HolderPreview(Err(e)) = next(&rx) else { panic!("a preview failed") };
        told(&e);
        support(d.join("report.txt"), Vec::new(), |_, _| panic!("scanner on fire"), to);
        let Msg::SupportWritten(Err(e)) = next(&rx) else { panic!("a report failed") };
        told(&e);
    }

    #[test]
    fn measure_then_render_then_export() {
        let d = synthetic_roll("work", 3);
        let frames: Vec<RollFrame> = plenka_roll::files::roll_scans(&d)
            .into_iter()
            .map(|(n, input)| RollFrame { outputs: convert::Output::of_args(&d.join("positives").join(format!("r-{n:02}-positive.tiff")), &ConvertArgs::default()), input, ir: None, mask: None, args: None })
            .collect();
        assert_eq!(plenka_roll::files::roll_scans(&d).len(), 3);
        let a = ConvertArgs {
            crop: CropArg::None,
            rotate: vec![plenka_roll::settings::RotateEntry::At(plenka_roll::settings::Rotate::Angle(90))],
            ..Default::default()
        };
        let (tx, rx) = channel();
        let to = ToApp { tx, ctx: egui::Context::default(), cancel: Arc::new(AtomicBool::new(false)) };

        // Each frame measured, then shown on its own analysis.
        measure(frames.iter().cloned().enumerate().map(|(i, f)| (i, f, None)).collect(), a.clone(), 1, to.clone());
        let (mut measured, mut provisional) = (vec![None; 3], 0);
        while measured.iter().any(Option::is_none) || provisional < 3 {
            match next(&rx) {
                Msg::Measured { index, measured: m, proxy, .. } => measured[index] = Some((m, proxy)),
                Msg::Preview { generation: 0, image, .. } => {
                    assert_eq!(image.resolution(), [200, 300], "turned a quarter");
                    provisional += 1;
                }
                Msg::Failed { error, .. } => panic!("{error}"),
                _ => {}
            }
        }
        // The roll's previews, newest generation.
        let items: Vec<Item> = frames
            .iter()
            .zip(measured)
            .enumerate()
            .map(|(index, (f, m))| {
                let (measured, proxy) = m.unwrap();
                Item { index, frame: f.clone(), measured, proxy }
            })
            .collect();
        render(RenderJob { items: items.clone(), args: a.clone(), generation: 1, only: Which::All, first: vec![2] }, Arc::new(AtomicU64::new(1)), Default::default(), to.clone());
        let (mut shown, mut analysed, mut done) = (Vec::new(), None, false);
        while !done {
            match next(&rx) {
                Msg::Preview { generation: 1, index, .. } => shown.push(index),
                Msg::Analysis { generation: 1, analysis, .. } => {
                    assert!(shown.is_empty(), "the analysis first");
                    assert_eq!(analysis.rotations, [90, 90, 90]);
                    analysed = Some(analysis);
                }
                Msg::Rendered { generation: 1 } => done = true,
                _ => {}
            }
        }
        assert_eq!(shown.len(), 3);
        let roll = analysed.unwrap();
        // A frame for the frame view: at full size, turned, in tiles of
        // each level; then reduced.
        let viewer = Viewer::new(to.clone());
        for edge in [None, Some(150)] {
            viewer.ask(ViewRequest { item: items[1].clone(), k: 1, roll: roll.clone(), args: a.clone(), generation: 1, edge, whole: false, seen: None, have: Vec::new() });
            loop {
                if let Msg::Detail { index, generation, edge: e, result, .. } = next(&rx) {
                    let d = result.unwrap();
                    assert_eq!((index, generation, e), (1, 1, edge));
                    let (w, h) = if edge.is_none() { (200, 300) } else { (100, 150) };
                    assert_eq!((d.width, d.height), (w, h));
                    assert_eq!(d.levels.len(), 1);
                    assert_eq!(d.levels[0][0].1.resolution(), [w, h]);
                    break;
                }
            }
        }
        // A frame the roll has not makes the render panic: told, and the
        // viewer goes on with the next request (below).
        viewer.ask(ViewRequest { item: items[1].clone(), k: 99, roll: roll.clone(), args: a.clone(), generation: 1, edge: None, whole: false, seen: None, have: Vec::new() });
        loop {
            if let Msg::Detail { result, .. } = next(&rx) {
                assert!(result.is_err_and(|e| e.contains("a mistake in plenka")));
                break;
            }
        }
        // At full size, the tiles seen only: the same pixels.
        let full = |seen: Option<[f32; 4]>, have: Vec<[usize; 2]>| {
            viewer.ask(ViewRequest { item: items[1].clone(), k: 1, roll: roll.clone(), args: a.clone(), generation: 1, edge: None, whole: false, seen, have });
            loop {
                if let Msg::Detail { result, .. } = next(&rx) {
                    break result.unwrap();
                }
            }
        };
        let (whole, part) = (full(None, Vec::new()), full(Some([10.0, 10.0, 50.0, 60.0]), Vec::new()));
        assert!(part.partial && !whole.partial);
        assert_eq!(part.levels[0].len(), 1);
        assert!(part.levels[0][0].1 == whole.levels[0][0].1);
        assert!(full(Some([10.0, 10.0, 50.0, 60.0]), vec![[0, 0]]).levels[0].is_empty());
        assert_eq!(tiles_seen(5000, 3000, [100.0, 100.0, 900.0, 700.0], &[]).len(), 1);
        assert_eq!(tiles_seen(5000, 3000, [1900.0, 100.0, 2100.0, 700.0], &[]).len(), 2);
        // A vignette shows on the picture, not on the whole scan shown to
        // crop it.
        let corner = |vignette: f32, whole: bool| {
            let args = ConvertArgs { vignette, ..a.clone() };
            viewer.ask(ViewRequest { item: items[1].clone(), k: 1, roll: roll.clone(), args, generation: 1, edge: Some(150), whole, seen: None, have: Vec::new() });
            loop {
                if let Msg::Detail { result, .. } = next(&rx) {
                    break result.unwrap().levels[0][0].1.clone();
                }
            }
        };
        assert!(corner(-3.0, false) != corner(0.0, false));
        assert!(corner(-3.0, true) == corner(0.0, true));
        // Asked in a burst (a slider dragged): the last is answered; the
        // others are answered before it or stopped, never failed.
        let burst = [Some(120), Some(130), None];
        for edge in burst {
            viewer.ask(ViewRequest { item: items[1].clone(), k: 1, roll: roll.clone(), args: a.clone(), generation: 1, edge, whole: false, seen: None, have: Vec::new() });
        }
        loop {
            if let Msg::Detail { edge, result, .. } = next(&rx) {
                assert!(result.is_ok() && burst.contains(&edge), "{edge:?}");
                if edge.is_none() {
                    break;
                }
            }
        }
        let big = Detail::new(vec![Color32::from_gray(7); 5000 * 3000], 5000, 3000, (Orient::default(), Span::default()), 800);
        let sizes: Vec<_> = big.levels.iter().map(|l| (l.len(), l.last().unwrap().0)).collect();
        assert_eq!(sizes, [(6, [4096, 2048]), (2, [2048, 0]), (1, [0, 0])]);
        assert_eq!(big.levels[2][0].1.resolution(), [1250, 750]);
        // The positives, as `plenka convert` writes them.
        export(frames.clone(), None, a, false, to);
        loop {
            if let Msg::ExportDone(r) = next(&rx) {
                r.unwrap();
                break;
            }
        }
        assert!(frames.iter().all(|f| f.outputs[0].path.exists()));
    }

    /// What the scanner asks and its lamp's warming up are told to the screen, and in the report.
    #[test]
    fn what_the_scanner_waits_for_is_told() {
        let (tx, rx) = channel();
        let to = ToApp { tx, ctx: egui::Context::default(), cancel: Arc::default() };
        let ask = plenka_roll::plustek::ASKS[0];
        to.event(Event::Ask(ask));
        to.event(Event::Warming);
        to.event(Event::Transfer { got: 1, total: 4 });
        assert!(matches!(next(&rx), Msg::Line(l) if l == ask));
        assert!(matches!(next(&rx), Msg::Ask(a) if a == ask));
        assert!(matches!(next(&rx), Msg::Line(l) if l.contains("warming the lamp up")));
        assert!(matches!(next(&rx), Msg::Warming));
        assert!(matches!(next(&rx), Msg::Transfer(p) if p == 25.0));
        assert!(!to.halted());
        to.cancel.store(true, Ordering::Relaxed);
        assert!(to.cancelled() && to.halted());
    }

    /// A preview of black and white film: gray, its lightest part white.
    #[test]
    fn a_gray_preview() {
        use plenka_drivers::esci::job::{ColorFormat, Image};
        let data = [0u16, 1000, 4000].iter().flat_map(|v| v.to_le_bytes()).collect();
        let shown = linear_image(&Image { width: 3, height: 1, color: ColorFormat::Gray16, resolution: 100, data });
        assert_eq!(shown.resolution(), [3, 1]);
        let middle = (0.25f32.powf(1.0 / 2.2) * 255.0).round() as u8;
        assert_eq!(shown.pixels(), [0, middle, 255].map(Color32::from_gray));
        assert!(rgb_of(&[vec![0.0], vec![0.0]]).unwrap_err().to_string().contains("2 planes"));
    }
}
