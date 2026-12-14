//! The window: a roll's light table, its settings and the selected frame's.

use crate::rects::{canvas, zoom_label, Editor, Placed, Zoom};
use escil_roll::settings::AreaMm;
use crate::scan::{ScanScreen, Scanned};
use crate::work::{self, Item, Msg, ToApp};
use eframe::egui;
use escil_roll::convert::{self, Measured, Proxy, RollAnalysis, RollFrame};
use escil_roll::progress::Pass;
use escil_roll::roll::{Lang, RollFile};
use escil_roll::settings::{ColorSpaceArg, ConvertArgs, OutFormat};
use escil_roll::settings_file::{Layer, Resolved, SettingsFile, FILE_NAME};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// A slider setting: its option, its label and range, how to read it.
struct Control {
    key: &'static str,
    label: &'static str,
    range: std::ops::RangeInclusive<f32>,
    get: fn(&ConvertArgs) -> f32,
    /// Shown for the selected frame too.
    per_frame: bool,
}

const CONTROLS: &[Control] = &[
    Control { key: "contrast", label: "Contrast", range: -1.0..=1.0, get: |a| a.contrast, per_frame: true },
    Control { key: "saturation", label: "Saturation", range: -1.0..=1.0, get: |a| a.saturation, per_frame: true },
    Control { key: "local", label: "Local tone", range: 0.0..=1.0, get: |a| a.local, per_frame: true },
    Control { key: "shoulder", label: "Shoulder", range: 0.0..=1.0, get: |a| a.shoulder, per_frame: true },
    Control { key: "grain", label: "Grain", range: 0.0..=1.0, get: |a| a.grain, per_frame: true },
    Control { key: "color-noise", label: "Color noise", range: 0.0..=1.0, get: |a| a.color_noise, per_frame: true },
    Control { key: "sharpen", label: "Sharpen", range: 0.0..=2.0, get: |a| a.sharpen, per_frame: true },
    Control { key: "adapt", label: "Adapt frames", range: 0.0..=1.0, get: |a| a.adapt, per_frame: false },
];

const ROTATIONS: &[&str] = &["auto", "0", "90", "180", "270"];

/// A frame of the roll as the window knows it.
struct Frame {
    number: u32,
    path: PathBuf,
    measured: Option<Arc<Measured>>,
    proxy: Option<Arc<Proxy>>,
    texture: Option<egui::TextureHandle>,
    /// The generation of the preview shown.
    shown: u64,
    error: Option<String>,
}

/// A frame at full size in the frame view, as textures.
struct DetailView {
    index: usize,
    generation: u64,
    width: usize,
    height: usize,
    /// Level `k`, the frame halved `k` times: its tiles, placed in that
    /// level's pixels.
    levels: Vec<Vec<(egui::Rect, egui::TextureHandle)>>,
}

/// Where the frame view looks.
#[derive(Default)]
struct View {
    zoom: Zoom,
    /// The scan (the negative, uncropped) instead of the positive.
    scan: bool,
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
    /// What is known about the roll (`roll.toml`), and as last saved.
    info: RollFile,
    info_saved: String,
    /// The text of the information field being typed in, by (frame, key):
    /// what is stored is trimmed, the field shows what was typed.
    typing: Option<(Option<u32>, &'static str, String)>,
    tab: Tab,
    /// The reduced copies' text while it is typed.
    extra_text: Option<String>,
    screen: Screen,
    scan: ScanScreen,
    analysis: Option<Arc<RollAnalysis>>,
    /// The generation of the last render that finished (its analysis came).
    rendered: u64,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    generation: Arc<AtomicU64>,
    measure_cancel: Arc<AtomicBool>,
    /// Previews to render again: all of them, or one frame's.
    stale: Option<Option<usize>>,
    selected: Option<usize>,
    /// The frame view instead of the light table.
    zoom: bool,
    view: View,
    detail: Option<DetailView>,
    /// The full-size render under way: (frame, generation).
    detail_job: Option<(usize, u64)>,
    /// The full-size render that failed: (frame, generation).
    detail_failed: Option<(usize, u64)>,
    /// The selected frame's scan, from its reduced copy.
    scan_texture: Option<(usize, egui::TextureHandle)>,
    /// The picture of a frame being dragged in the Negative view.
    crop_editor: Editor,
    crop_edit: Option<(usize, AreaMm)>,
    /// Where the Negative view drew the picture.
    picture_on_screen: Option<egui::Rect>,
    thumb: f32,
    log: Vec<String>,
    /// The rolls opened, the latest first.
    recent: Vec<PathBuf>,
    export: Option<Export>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, dir: Option<PathBuf>) -> App {
        let (tx, rx) = channel();
        let kept: Remembered = cc.storage.and_then(|s| eframe::get_value(s, eframe::APP_KEY)).unwrap_or_default();
        let mut app = App {
            dir: None,
            path_input: String::new(),
            recent: kept.recent,
            frames: Vec::new(),
            settings: SettingsFile::default(),
            resolved: Err("no roll".into()),
            saved: String::new(),
            info: RollFile::open(Path::new("")).expect("an empty roll file"),
            info_saved: String::new(),
            typing: None,
            tab: Tab::default(),
            extra_text: None,
            screen: Screen::default(),
            scan: ScanScreen::new(work::usb_scanner()),
            analysis: None,
            rendered: 0,
            tx,
            rx,
            generation: Arc::new(AtomicU64::new(0)),
            measure_cancel: Arc::new(AtomicBool::new(false)),
            stale: None,
            selected: None,
            zoom: false,
            view: View::default(),
            detail: None,
            detail_job: None,
            detail_failed: None,
            scan_texture: None,
            crop_editor: Editor::new(false, MIN_PICTURE_MM),
            crop_edit: None,
            picture_on_screen: None,
            thumb: 220.0,
            log: Vec::new(),
            export: None,
        };
        app.scan.choose(kept.scan);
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
        self.measure_cancel.store(true, Ordering::Relaxed);
        // Older renders stop; nothing is being rendered for this roll yet.
        self.rendered = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let scans = escil_roll::files::roll_scans(dir);
        self.log.push(format!("{}: {} frames", dir.display(), scans.len()));
        self.settings = match SettingsFile::find(None, &dir.join("x")) {
            Ok(file) => file.unwrap_or_default(),
            Err(e) => {
                self.log.push(format!("{e:#}; the settings start from the defaults and saving replaces the file"));
                SettingsFile::default()
            }
        };
        self.saved = self.settings.to_toml();
        let info_path = dir.join(escil_roll::roll::FILE_NAME);
        self.info = RollFile::open(&info_path).unwrap_or_else(|e| {
            self.log.push(format!("{e:#}; the information starts empty and saving replaces the file"));
            RollFile::open(Path::new("")).expect("an empty roll file")
        });
        self.info_saved = self.info.to_string();
        self.typing = None;
        self.frames = scans
            .into_iter()
            .map(|(number, path)| Frame { number, path, measured: None, proxy: None, texture: None, shown: 0, error: None })
            .collect();
        self.dir = Some(dir.to_path_buf());
        remember(&mut self.recent, dir);
        self.analysis = None;
        self.selected = None;
        self.zoom = false;
        self.view = View::default();
        self.detail = None;
        self.detail_failed = None;
        self.scan_texture = None;
        self.stale = None;
        self.resolve();
        let Ok(res) = &self.resolved else { return };
        self.measure_cancel = Arc::new(AtomicBool::new(false));
        work::measure(self.roll_frames(), res.roll.clone(), self.to_app(ctx, self.measure_cancel.clone()));
    }

    /// The settings of the roll and its frames, from the file's tables.
    fn resolve(&mut self) {
        self.resolved = self.settings.resolve(&Layer::default(), FILE_NAME).map_err(|e| format!("{e:#}"));
    }

    /// The frames as the conversion takes them.
    fn roll_frames(&self) -> Vec<RollFrame> {
        let Ok(res) = &self.resolved else { return Vec::new() };
        let ext = res.roll.format.unwrap_or(OutFormat::Tiff).ext();
        let dir = self.dir.clone().unwrap_or_default().join("positives");
        self.frames
            .iter()
            .map(|f| {
                let stem = f.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let ir = escil_roll::files::ir_path(&f.path);
                RollFrame {
                    input: f.path.clone(),
                    ir: ir.exists().then_some(ir),
                    output: dir.join(format!("{stem}-positive.{ext}")),
                    mask: None,
                    args: res.frames.get(&f.number).cloned(),
                }
            })
            .collect()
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
        self.resolve();
        self.stale = match (self.stale, frame) {
            (None, Some(i)) => Some(Some(i)),
            (Some(Some(j)), Some(i)) if i == j => Some(Some(i)),
            _ => Some(None),
        };
    }

    fn receive(&mut self, ctx: &egui::Context) {
        let mut scanned = None;
        while let Ok(m) = self.rx.try_recv() {
            let m = match self.scan.receive(m, ctx) {
                Ok(done) => {
                    scanned = done.or(scanned);
                    continue;
                }
                Err(m) => m,
            };
            match m {
                Msg::Line(s) => self.log.push(s),
                Msg::Measured { index, measured, proxy } => {
                    if let Some(f) = self.frames.get_mut(index) {
                        (f.measured, f.proxy) = (Some(measured), Some(proxy));
                    }
                    if self.measuring() == 0 {
                        self.stale = Some(None);
                    }
                }
                Msg::Failed { index, error } => {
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
                        self.rendered = generation;
                    }
                }
                Msg::Preview { index, generation, image } => {
                    if let Some(f) = self.frames.get_mut(index).filter(|f| generation >= f.shown) {
                        f.texture = Some(ctx.load_texture(format!("frame-{index}"), image, egui::TextureOptions::LINEAR));
                        f.shown = generation;
                    }
                }
                Msg::Detail { index, generation, result } => {
                    self.detail_job = None;
                    match result {
                        Ok(d) => {
                            let options = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, ..egui::TextureOptions::LINEAR };
                            let levels = d
                                .levels
                                .into_iter()
                                .enumerate()
                                .map(|(k, tiles)| {
                                    tiles
                                        .into_iter()
                                        .map(|([x, y], image)| {
                                            let [w, h] = image.resolution();
                                            let at = egui::Rect::from_min_size(egui::pos2(x as f32, y as f32), egui::vec2(w as f32, h as f32));
                                            (at, ctx.load_texture(format!("detail-{k}-{x}-{y}"), image, options))
                                        })
                                        .collect()
                                })
                                .collect();
                            self.detail = Some(DetailView { index, generation, width: d.width, height: d.height, levels });
                        }
                        Err(e) => {
                            self.log.push(format!("frame {}: {e}", index + 1));
                            self.detail_failed = Some((index, generation));
                        }
                    }
                }
                Msg::ExportFrame { pass, index, count } => {
                    if let Some(e) = &mut self.export {
                        (e.pass, e.at, e.count) = (pass, index + 1, count);
                    }
                }
                Msg::ExportDone(r) => {
                    if let Err(e) = &r {
                        self.log.push(format!("export: {e}"));
                    }
                    if let Some(e) = &mut self.export {
                        e.done = Some(r);
                    }
                }
                // The scan's, taken above.
                Msg::HolderPreview(_) | Msg::ScanFrame { .. } | Msg::Transfer(_) | Msg::ScanDone(_) => {}
            }
        }
        if let Some(s) = scanned {
            self.scanned(ctx, s);
        }
        if self.log.len() > 500 {
            self.log.drain(..self.log.len() - 500);
        }
    }

    /// A roll was scanned: record its holder's black level in its settings
    /// (unless they set one), and open it.
    fn scanned(&mut self, ctx: &egui::Context, s: Scanned) {
        if self.dir.as_deref() == Some(s.dir.as_path()) {
            // Reopened below: what was changed is kept.
            self.save();
        }
        if let Some(b) = s.black {
            let path = s.dir.join(FILE_NAME);
            let result = (|| {
                let mut f = if path.exists() { SettingsFile::load(&path)? } else { SettingsFile::default() };
                if !f.roll.contains_key("black") {
                    f.roll.insert("black".into(), toml::Value::String(format!("{:.5},{:.5},{:.5}", b[0], b[1], b[2])));
                    f.save(&path)?;
                    self.log.push(format!("{}: the holder's black level", path.display()));
                }
                anyhow::Ok(())
            })();
            if let Err(e) = result {
                self.log.push(format!("{e:#}"));
            }
        }
        self.screen = Screen::Roll;
        self.path_input = s.dir.display().to_string();
        self.open(ctx, &s.dir);
    }

    /// Render the stale previews, once every frame is measured.
    fn render_stale(&mut self, ctx: &egui::Context) {
        let (Some(only), 0, Ok(res)) = (self.stale, self.measuring(), &self.resolved) else { return };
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
        work::render(items, res.roll.clone(), generation, self.generation.clone(), only, self.to_app(ctx, Arc::new(AtomicBool::new(false))));
    }

    /// The frame the frame view needs rendered at full size, if any: the
    /// selected one, once the roll's previews are done.
    fn detail_wanted(&self) -> Option<usize> {
        let i = self.selected.filter(|_| self.zoom && !self.busy() && self.analysis.is_some())?;
        self.frames.get(i)?.measured.as_ref()?;
        let key = (i, self.rendered);
        let have = self.detail.as_ref().is_some_and(|d| (d.index, d.generation) == key);
        (!have && self.detail_failed != Some(key)).then_some(i)
    }

    /// Start the full-size render the frame view needs, one at a time.
    fn request_detail(&mut self, ctx: &egui::Context) {
        if self.detail_job.is_some() {
            return;
        }
        let (Some(i), Some(roll), Ok(res)) = (self.detail_wanted(), &self.analysis, &self.resolved) else { return };
        let f = &self.frames[i];
        let (Some(measured), Some(proxy)) = (f.measured.clone(), f.proxy.clone()) else { return };
        let frame = self.roll_frames().swap_remove(i);
        let item = Item { index: i, frame, measured, proxy };
        work::detail(item, self.item_of(i), roll.clone(), res.roll.clone(), self.rendered, self.to_app(ctx, Arc::new(AtomicBool::new(false))));
        self.detail_job = Some((i, self.rendered));
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let before = self.screen;
            ui.selectable_value(&mut self.screen, Screen::Roll, "Roll");
            ui.selectable_value(&mut self.screen, Screen::Scan, "Scan").on_hover_text("Scan a roll in the holder");
            if self.screen == Screen::Scan && before != Screen::Scan && self.scan.folder.is_empty() {
                self.scan.folder = self.path_input.clone();
            }
            ui.separator();
            let field = ui.add(egui::TextEdit::singleline(&mut self.path_input).desired_width(360.0).hint_text("folder of the scans"));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button("Browse…").on_hover_text("Choose the folder of a scanned roll").clicked()
                && let Some(d) = crate::scan::pick_folder(&self.path_input)
            {
                self.path_input = d.display().to_string();
                self.open(ui.ctx(), &d);
            }
            let recent: Vec<PathBuf> = self.recent.iter().filter(|d| d.is_dir()).cloned().collect();
            ui.add_enabled_ui(!recent.is_empty(), |ui| {
                ui.menu_button("Recent", |ui| {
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
                .on_hover_text("Open a roll opened before");
            });
            if ui.button("Open").clicked() || enter {
                let d = PathBuf::from(self.path_input.trim());
                if d.is_dir() {
                    self.open(ui.ctx(), &d);
                } else {
                    self.log.push(format!("{}: not a folder", d.display()));
                }
            }
            ui.separator();
            let left = self.measuring();
            if self.dir.is_some() && left > 0 {
                ui.spinner();
                ui.label(format!("measuring: {} of {} frames", self.frames.len() - left, self.frames.len()));
            } else if self.busy() {
                ui.spinner();
                ui.label("rendering");
            }
            ui.separator();
            let unsaved = self.settings.to_toml() != self.saved || self.info.to_string() != self.info_saved;
            if ui.add_enabled(self.dir.is_some() && unsaved, egui::Button::new("Save")).on_hover_text("The settings in escil.toml, the information in roll.toml").clicked() {
                self.save();
            }
            self.export_controls(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let size = ui.add(egui::Slider::new(&mut self.thumb, 100.0..=480.0).show_value(false));
                let label = ui.label("Size");
                size.labelled_by(label.id);
            });
        });
    }

    /// Save what changed: the settings, the information.
    fn save(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        if self.settings.to_toml() != self.saved {
            let path = dir.join(FILE_NAME);
            match self.settings.save(&path) {
                Ok(()) => {
                    self.saved = self.settings.to_toml();
                    self.log.push(format!("saved {}", path.display()));
                }
                Err(e) => self.log.push(format!("{e:#}")),
            }
        }
        self.save_info(&dir);
    }

    /// Save the information if it changed (the export reads it from the
    /// file).
    fn save_info(&mut self, dir: &Path) {
        let text = self.info.to_string();
        if text == self.info_saved {
            return;
        }
        let path = dir.join(escil_roll::roll::FILE_NAME);
        match self.info.save(&path) {
            Ok(()) => {
                self.info_saved = text;
                self.log.push(format!("saved {}", path.display()));
            }
            Err(e) => self.log.push(format!("{e:#}")),
        }
    }

    fn export_controls(&mut self, ui: &mut egui::Ui) {
        match &self.export {
            Some(e) if e.done.is_none() => {
                let what = if e.pass == Pass::Analysis { "measuring" } else { "writing" };
                ui.add(egui::ProgressBar::new(e.at as f32 / e.count.max(1) as f32).desired_width(160.0).text(format!("{what} {} / {}", e.at, e.count)));
                if ui.button("Stop").clicked() {
                    e.cancel.store(true, Ordering::Relaxed);
                }
            }
            _ => {
                let ready = self.dir.is_some() && self.resolved.is_ok() && !self.frames.is_empty();
                if ui
                    .add_enabled(ready, egui::Button::new("Export positives"))
                    .on_hover_text("Write the positives in positives/ (the settings' format), with the roll's information (saved first)")
                    .clicked()
                {
                    if let Some(dir) = self.dir.clone() {
                        self.save_info(&dir);
                    }
                    let cancel = Arc::new(AtomicBool::new(false));
                    let roll = self.resolved.as_ref().map(|r| r.roll.clone()).expect("resolved");
                    self.export = Some(Export { cancel: cancel.clone(), pass: Pass::Analysis, at: 0, count: self.frames.len(), done: None });
                    work::export(self.roll_frames(), roll, self.to_app(ui.ctx(), cancel));
                }
                match self.export.as_ref().and_then(|e| e.done.as_ref()) {
                    Some(Ok(())) => {
                        ui.label("exported");
                    }
                    Some(Err(_)) => {
                        ui.colored_label(ui.visuals().error_fg_color, "export failed (see the log)");
                    }
                    None => {}
                }
            }
        }
    }

    /// Set `key` in a settings table: the roll's, or frame `n`'s.
    fn set(&mut self, frame: Option<u32>, key: &str, value: Option<toml::Value>) {
        let table = match frame {
            None => &mut self.settings.roll,
            Some(n) => self.settings.frames.entry(n).or_default(),
        };
        match value {
            Some(v) => {
                table.insert(key.to_string(), v);
            }
            None => {
                table.remove(key);
            }
        }
        if let Some(n) = frame
            && self.settings.frames.get(&n).is_some_and(|t| t.is_empty())
        {
            self.settings.frames.remove(&n);
        }
    }

    fn settings_panel(&mut self, ui: &mut egui::Ui) {
        let Ok(res) = &self.resolved else {
            let e = self.resolved.as_ref().err().cloned().unwrap_or_default();
            ui.colored_label(ui.visuals().error_fg_color, e);
            return;
        };
        let roll = res.roll.clone();
        ui.heading("Roll");
        if let Some(an) = &self.analysis {
            ui.label(format!("exposure {:+.2} stops{}", an.analysis.exposure, if roll.exposure.0.is_none() { " (auto)" } else { "" }));
            if let (Some(w), Some(h)) = an.size {
                ui.label(format!("picture {w:.1} x {h:.1} mm"));
            }
        }
        let auto_exposure = self.analysis.as_ref().map_or(0.0, |a| a.analysis.exposure);
        let mut changed = false;
        egui::Grid::new("roll").num_columns(3).show(ui, |ui| {
            // Exposure: auto, or stops.
            let exposure = ui.label("Exposure");
            let mut auto = roll.exposure.0.is_none();
            let mut stops = roll.exposure.0.unwrap_or(auto_exposure);
            ui.horizontal(|ui| {
                if ui.checkbox(&mut auto, "auto").changed() {
                    let v = if auto { None } else { Some(toml::Value::Float(round(stops))) };
                    self.set(None, "exposure", v);
                    changed = true;
                }
                if ui.add_enabled(!auto, slider(&mut stops, -2.0..=5.0).step_by(0.05).fixed_decimals(2)).labelled_by(exposure.id).changed() {
                    self.set(None, "exposure", Some(toml::Value::Float(round(stops))));
                    changed = true;
                }
            });
            ui.end_row();
            for c in CONTROLS {
                let mut v = (c.get)(&roll);
                let label = ui.label(c.label);
                if ui.add(slider(&mut v, c.range.clone())).labelled_by(label.id).changed() {
                    self.set(None, c.key, Some(toml::Value::Float(round(v))));
                    changed = true;
                }
                if self.settings.roll.contains_key(c.key) && ui.small_button("↺").on_hover_text("Default").clicked() {
                    self.set(None, c.key, None);
                    changed = true;
                }
                ui.end_row();
            }
            let combo_label = ui.label("Rotate");
            let current = self.settings.roll.get("rotate").map_or("0".to_string(), value_text);
            egui::ComboBox::from_id_salt("rotate").selected_text(&current).show_ui(ui, |ui| {
                for r in ROTATIONS {
                    if ui.selectable_label(current == *r, *r).clicked() {
                        self.set(None, "rotate", (*r != "0").then(|| toml::Value::String(r.to_string())));
                        changed = true;
                    }
                }
            }).response.labelled_by(combo_label.id);
            ui.end_row();
        });
        if changed {
            self.changed(None);
        }
        ui.separator();
        self.frame_panel(ui, auto_exposure);
        ui.separator();
        egui::CollapsingHeader::new("Export").default_open(true).show(ui, |ui| self.export_panel(ui));
    }

    /// The positives' format and the contact sheet: the roll's settings
    /// (saved in escil.toml), which change no preview.
    fn export_panel(&mut self, ui: &mut egui::Ui) {
        let Ok(res) = &self.resolved else { return };
        let roll = res.roll.clone();
        let format = roll.format.unwrap_or(OutFormat::Tiff);
        let mut set = None;
        egui::Grid::new("export").num_columns(2).min_col_width(84.0).show(ui, |ui| {
            let combo_label = ui.label("Format");
            let names = [(OutFormat::Tiff, "TIFF"), (OutFormat::Jpeg, "JPEG"), (OutFormat::Dng, "DNG")];
            let name = |f: OutFormat| names.iter().find(|n| n.0 == f).map_or("", |n| n.1);
            egui::ComboBox::from_id_salt("out-format")
                .selected_text(name(format))
                .show_ui(ui, |ui| {
                    for (f, n) in names {
                        if ui.selectable_label(f == format, n).clicked() {
                            set = Some(("format", (f != OutFormat::Tiff).then(|| toml::Value::String(n.to_lowercase()))));
                        }
                    }
                })
                .response
                .labelled_by(combo_label.id)
                .on_hover_text("DNG: linear, before the tone curve, for raw converters");
            ui.end_row();
            if format != OutFormat::Dng {
                let combo_label = ui.label("Color space");
                let spaces = [(ColorSpaceArg::Srgb, "sRGB", "srgb"), (ColorSpaceArg::AdobeRgb, "Adobe RGB", "adobe-rgb"), (ColorSpaceArg::Prophoto, "ProPhoto", "prophoto")];
                let now = spaces.iter().find(|s| s.0 == roll.color_space).map_or("", |s| s.1);
                egui::ComboBox::from_id_salt("color-space")
                    .selected_text(now)
                    .show_ui(ui, |ui| {
                        for (c, n, key) in spaces {
                            if ui.selectable_label(c == roll.color_space, n).clicked() {
                                set = Some(("color-space", (c != ColorSpaceArg::Srgb).then(|| toml::Value::String(key.into()))));
                            }
                        }
                    })
                    .response
                    .labelled_by(combo_label.id)
                    .on_hover_text("Wider spaces keep saturated colors sRGB clips: for 16-bit TIFF and editing");
                ui.end_row();
            }
            match format {
                OutFormat::Tiff => {
                    let combo_label = ui.label("Bits");
                    egui::ComboBox::from_id_salt("output-depth")
                        .selected_text(roll.output_depth.to_string())
                        .show_ui(ui, |ui| {
                            for d in [8u8, 16] {
                                if ui.selectable_label(roll.output_depth == d, d.to_string()).clicked() {
                                    set = Some(("output-depth", (d != 16).then_some(toml::Value::Integer(d as i64))));
                                }
                            }
                        })
                        .response
                        .labelled_by(combo_label.id);
                    ui.end_row();
                }
                OutFormat::Jpeg => {
                    let label = ui.label("Quality");
                    let mut q = roll.jpeg_quality as f32;
                    if ui.add(slider(&mut q, 50.0..=100.0).step_by(1.0).fixed_decimals(0)).labelled_by(label.id).changed() {
                        set = Some(("jpeg-quality", Some(toml::Value::Integer(q.round() as i64))));
                    }
                    ui.end_row();
                }
                OutFormat::Dng => {}
            }
            if format != OutFormat::Dng {
                let mut on = roll.resize.is_some();
                let check = ui.checkbox(&mut on, "Reduce to");
                if check.changed() {
                    set = Some(("resize", on.then_some(toml::Value::Integer(3000))));
                }
                ui.horizontal(|ui| {
                    let mut px = roll.resize.unwrap_or(3000);
                    if ui.add_enabled(on, egui::DragValue::new(&mut px).range(16..=20000).speed(10).suffix(" px")).labelled_by(check.id).changed() {
                        set = Some(("resize", Some(toml::Value::Integer(px as i64))));
                    }
                    ui.label("long edge");
                });
                ui.end_row();
            }
            let label = ui.label("Copies");
            let mut text = self.extra_text.clone().unwrap_or_else(|| {
                self.settings.roll.get("extra").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default()
            });
            let r = ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(150.0).hint_text("jpeg:2048"))
                .labelled_by(label.id)
                .on_hover_text("Reduced copies next to each positive, FORMAT:PX (jpeg or tiff, long edge), comma-separated");
            if r.changed() {
                let items: Vec<&str> = text.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
                if items.iter().all(|i| escil_roll::settings::parse_extra(i).is_ok()) {
                    let v = (!items.is_empty()).then(|| toml::Value::Array(items.iter().map(|s| toml::Value::String(s.to_string())).collect()));
                    set = Some(("extra", v));
                }
                self.extra_text = Some(text);
            } else if r.lost_focus() {
                self.extra_text = None;
            }
            ui.end_row();
            ui.label("");
            let mut contact = roll.contact_sheet;
            let check = ui.checkbox(&mut contact, "Contact sheet").on_hover_text("A one-page PDF of the roll, frames as on the film, with the roll's information");
            if check.changed() {
                set = Some(("contact-sheet", contact.then_some(toml::Value::Boolean(true))));
            }
            ui.end_row();
        });
        if let Some((key, v)) = set {
            self.set(None, key, v);
            self.resolve();
        }
        if let Some(dir) = &self.dir {
            let f = &self.roll_frames();
            let mut lines = vec![format!("Into {}/", dir.join("positives").display())];
            if let Some(first) = f.first().and_then(|f| f.output.file_name()) {
                lines.push(format!("as {}…", first.to_string_lossy()));
            }
            let roll = &self.resolved.as_ref().expect("resolved").roll;
            if let Some(c) = convert::contact_path(f, roll).and_then(|c| c.file_name().map(|n| n.to_string_lossy().into_owned())) {
                lines.push(format!("and {c}"));
            }
            ui.label(egui::RichText::new(lines.join("\n")).weak());
        }
    }

    /// The selected frame's own settings: each one on or off.
    fn frame_panel(&mut self, ui: &mut egui::Ui, roll_exposure: f32) {
        let Some(i) = self.selected else {
            ui.label("Select a frame for its own settings.");
            return;
        };
        let Ok(res) = &self.resolved else { return };
        let n = self.frames[i].number;
        let fa = res.frames.get(&n).cloned().unwrap_or_else(|| res.roll.clone());
        let own = self.settings.frames.get(&n).cloned().unwrap_or_default();
        ui.heading(format!("Frame {n}"));
        if let Some(e) = &self.frames[i].error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        if let Some(s) = self.frames[i].measured.as_ref().and_then(|m| m.skew) {
            ui.label(format!("straightened {:+.2}° / {:+.2}°", -s.horizontal, -s.vertical));
        }
        if let Some((l, t, w, h)) = fa.picture {
            ui.horizontal(|ui| {
                ui.label(format!("picture by hand {w:.1} x {h:.1} mm"))
                    .on_hover_text(format!("at {l:.1}, {t:.1} mm in the straightened scan; drawn in the Negative view"));
                if ui.button("Reset crop").clicked() {
                    self.set(Some(n), "picture", None);
                    self.changed(Some(i));
                }
            });
        }
        let frame_exposure = self.analysis.as_ref().map_or(roll_exposure, |a| a.of_frame(self.item_of(i)).exposure);
        let mut changed = false;
        egui::Grid::new("frame").num_columns(2).show(ui, |ui| {
            let mut on = own.contains_key("exposure");
            let mut stops = fa.exposure.0.filter(|_| on).unwrap_or(frame_exposure);
            let check = ui.checkbox(&mut on, "Exposure");
            if check.changed() {
                self.set(Some(n), "exposure", on.then(|| toml::Value::Float(round(stops))));
                changed = true;
            }
            if ui.add_enabled(on, slider(&mut stops, -2.0..=5.0).step_by(0.05).fixed_decimals(2)).labelled_by(check.id).changed() {
                self.set(Some(n), "exposure", Some(toml::Value::Float(round(stops))));
                changed = true;
            }
            ui.end_row();
            for c in CONTROLS.iter().filter(|c| c.per_frame) {
                let mut on = own.contains_key(c.key);
                let mut v = (c.get)(&fa);
                let check = ui.checkbox(&mut on, c.label);
                if check.changed() {
                    self.set(Some(n), c.key, on.then(|| toml::Value::Float(round(v))));
                    changed = true;
                }
                if ui.add_enabled(on, slider(&mut v, c.range.clone())).labelled_by(check.id).changed() {
                    self.set(Some(n), c.key, Some(toml::Value::Float(round(v))));
                    changed = true;
                }
                ui.end_row();
            }
            let mut on = own.contains_key("rotate");
            let current = own.get("rotate").map_or("0".to_string(), value_text);
            let check = ui.checkbox(&mut on, "Rotate");
            if check.changed() {
                self.set(Some(n), "rotate", on.then(|| toml::Value::String(current.clone())));
                changed = true;
            }
            ui.add_enabled_ui(on, |ui| {
                egui::ComboBox::from_id_salt("frame-rotate").selected_text(&current).show_ui(ui, |ui| {
                    for r in &ROTATIONS[1..] {
                        if ui.selectable_label(current == *r, *r).clicked() {
                            self.set(Some(n), "rotate", Some(toml::Value::String(r.to_string())));
                            changed = true;
                        }
                    }
                }).response.labelled_by(check.id);
            });
            ui.end_row();
        });
        if changed {
            // Only this frame's preview changes (the roll's analysis runs
            // again anyway: it places the frame's own rotation).
            self.changed(Some(i));
        }
    }

    /// What is known about the roll and the selected frame: `roll.toml`.
    fn information_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Printed on the contact sheet, and written in each positive (XMP).").weak());
        ui.horizontal(|ui| {
            let combo_label = ui.label("Labels");
            let mut lang = self.info.lang();
            egui::ComboBox::from_id_salt("lang").selected_text(if lang == Lang::Fr { "Français" } else { "English" }).show_ui(ui, |ui| {
                ui.selectable_value(&mut lang, Lang::En, "English");
                ui.selectable_value(&mut lang, Lang::Fr, "Français");
            }).response.labelled_by(combo_label.id);
            if lang != self.info.lang() {
                self.info.set_lang(lang);
            }
        });
        ui.heading("Roll");
        self.info_fields(ui, None);
        ui.separator();
        match self.selected.and_then(|i| self.frames.get(i)) {
            Some(f) => {
                let n = f.number;
                ui.heading(format!("Frame {n}"));
                self.info_fields(ui, Some(n));
            }
            None => {
                ui.label("Select a frame for what is known about it.");
            }
        }
        if let Err(e) = self.info.roll() {
            ui.colored_label(ui.visuals().error_fg_color, format!("{e:#}"));
        }
    }

    /// The information fields of the roll, or of frame `n` (the roll's
    /// value shown faintly where the frame sets none).
    fn info_fields(&mut self, ui: &mut egui::Ui, frame: Option<u32>) {
        egui::Grid::new(("info", frame)).num_columns(2).min_col_width(84.0).show(ui, |ui| {
            for field in RollFile::fields(frame) {
                let label = ui.label(field.title());
                let mut text = match &self.typing {
                    Some((f, k, t)) if *f == frame && *k == field.key => t.clone(),
                    _ => self.info.text(frame, field.key),
                };
                let inherited = match (frame, field.key) {
                    (None, _) => String::new(),
                    (Some(_), "lens") => Some(self.info.text(None, "lenses")).filter(|l| !l.contains(',')).unwrap_or_default(),
                    (Some(_), k) => self.info.text(None, k),
                };
                let edit = if matches!(field.key, "description" | "note") {
                    egui::TextEdit::multiline(&mut text).desired_rows(2)
                } else {
                    egui::TextEdit::singleline(&mut text)
                };
                let hint = if field.list { "comma-separated" } else { "" };
                let r = ui.add(edit.desired_width(190.0).hint_text(if inherited.is_empty() { hint } else { &inherited })).labelled_by(label.id);
                if r.changed() {
                    self.info.set(frame, field.key, &text);
                    self.typing = Some((frame, field.key, text));
                } else if r.lost_focus() && self.typing.as_ref().is_some_and(|(f, k, _)| *f == frame && *k == field.key) {
                    self.typing = None;
                }
                ui.end_row();
            }
        });
    }

    /// The place of frame `i` among the measured frames (the analysis').
    fn item_of(&self, i: usize) -> usize {
        self.frames[..i].iter().filter(|f| f.measured.is_some()).count()
    }

    fn light_table(&mut self, ui: &mut egui::Ui) {
        if self.dir.is_none() {
            ui.centered_and_justified(|ui| ui.label("Open the folder of a scanned roll (escil-gui <folder>, or the field above)."));
            return;
        }
        let size = egui::vec2(self.thumb, self.thumb);
        let mut clicked = None;
        let mut zoom = false;
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
            ui.horizontal_wrapped(|ui| {
                for (i, f) in self.frames.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                    let painter = ui.painter().clone();
                    let selected = self.selected == Some(i);
                    painter.rect_filled(rect, 4.0, if selected { egui::Color32::from_gray(58) } else { egui::Color32::from_gray(36) });
                    if let Some(t) = &f.texture {
                        let room = rect.shrink(10.0);
                        let img = t.resolution_vec2() * (room.size() / t.resolution_vec2()).min_elem();
                        let at = egui::Rect::from_center_size(room.center(), img);
                        egui::Image::new(t).paint_at(ui, at);
                        if f.shown == 0 {
                            // On its own analysis until the roll's is ready.
                            painter.rect_filled(at, 0.0, egui::Color32::from_black_alpha(90));
                        }
                    } else if f.error.is_some() {
                        painter.text(rect.center(), egui::Align2::CENTER_CENTER, "failed", egui::FontId::proportional(14.0), ui.visuals().error_fg_color);
                    } else {
                        egui::Spinner::new().paint_at(ui, egui::Rect::from_center_size(rect.center(), egui::vec2(24.0, 24.0)));
                    }
                    if selected {
                        painter.rect_stroke(rect, 4.0, egui::Stroke::new(2.0, ui.visuals().selection.stroke.color), egui::StrokeKind::Inside);
                    }
                    // The frame's number, and a dot when it has settings of its own.
                    let own = self.settings.frames.contains_key(&f.number);
                    let label = if own { format!("{} •", f.number) } else { f.number.to_string() };
                    let galley = painter.layout_no_wrap(label, egui::FontId::proportional(13.0), egui::Color32::from_gray(220));
                    let at = rect.left_top() + egui::vec2(6.0, 4.0);
                    painter.rect_filled(egui::Rect::from_min_size(at - egui::vec2(3.0, 1.0), galley.size() + egui::vec2(6.0, 2.0)), 3.0, egui::Color32::from_black_alpha(150));
                    painter.galley(at, galley, egui::Color32::from_gray(220));
                    let resp = resp.on_hover_text(f.path.display().to_string());
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                    if resp.double_clicked() {
                        zoom = true;
                    }
                }
            });
        });
        if let Some(i) = clicked {
            self.select(i);
        }
        if zoom {
            self.zoom = true;
            self.view = View::default();
        }
    }

    fn select(&mut self, i: usize) {
        if self.selected != Some(i) {
            self.selected = Some(i);
            self.view = View { scan: self.view.scan, ..View::default() };
        }
    }

    /// One frame, large: the positive at full size (the preview until it
    /// is rendered) or the scan with the picture's place.
    fn frame_view(&mut self, ui: &mut egui::Ui) {
        let Some(i) = self.selected.filter(|&i| i < self.frames.len()) else {
            self.zoom = false;
            return;
        };
        let ctx = ui.ctx().clone();
        let ppp = ctx.pixels_per_point();
        let keys = !ctx.egui_wants_keyboard_input();
        let key = |k: egui::Key| keys && ctx.input(|inp| inp.key_pressed(k));
        let mut go = None;
        let mut scale_to = None;
        ui.horizontal(|ui| {
            if ui.button("Light table").on_hover_text("Back to the light table (Escape)").clicked() || key(egui::Key::Escape) {
                self.zoom = false;
            }
            ui.separator();
            if ui.add_enabled(i > 0, egui::Button::new("‹")).on_hover_text("Previous frame (←)").clicked() || (key(egui::Key::ArrowLeft) && i > 0) {
                go = Some(i - 1);
            }
            ui.label(format!("Frame {}", self.frames[i].number));
            let last = i + 1 >= self.frames.len();
            if ui.add_enabled(!last, egui::Button::new("›")).on_hover_text("Next frame (→)").clicked() || (key(egui::Key::ArrowRight) && !last) {
                go = Some(i + 1);
            }
            ui.separator();
            let mut scan = self.view.scan;
            ui.selectable_value(&mut scan, false, "Positive");
            ui.selectable_value(&mut scan, true, "Negative").on_hover_text("The negative as scanned, straightened, and the picture's place (N)");
            if key(egui::Key::N) {
                scan = !scan;
            }
            if scan != self.view.scan {
                self.view = View { scan, ..View::default() };
            }
            ui.separator();
            if ui.button("Fit").on_hover_text("F").clicked() || key(egui::Key::F) {
                scale_to = Some(None);
            }
            if ui.button("100%").on_hover_text("One pixel of the image per pixel of the screen (1)").clicked() || key(egui::Key::Num1) {
                scale_to = Some(Some(1.0 / ppp));
            }
            if self.detail_job.is_some_and(|(j, _)| j == i) || self.detail_wanted().is_some() && !self.view.scan {
                ui.spinner();
                ui.label("rendering at full size");
            }
        });
        if let Some(j) = go {
            self.select(j);
            return;
        }
        let f = &self.frames[i];
        if self.view.scan {
            self.scan_view(ui, i, scale_to);
            return;
        }
        let detail = self.detail.as_ref().filter(|d| d.index == i);
        let size = match (detail, &f.texture, &f.proxy) {
            (Some(d), ..) => egui::vec2(d.width as f32, d.height as f32),
            (None, Some(t), Some(p)) => {
                // The preview, at the size of the frame.
                let whole = p.whole();
                t.resolution_vec2() * (whole.scan.0 as f32 / whole.width as f32)
            }
            _ => {
                ui.centered_and_justified(|ui| ui.spinner());
                return;
            }
        };
        let (area, img, scale, _) = canvas(ui, &mut self.view.zoom, size, scale_to, &|_, _, _| false);
        let painter = ui.painter_at(area);
        match detail {
            Some(d) => {
                // The smallest level still as fine as the screen.
                let mut k = 0;
                while k + 1 < d.levels.len() && 0.5f32.powi(k as i32 + 1) >= scale * ppp {
                    k += 1;
                }
                let s = scale * (1u32 << k) as f32;
                for (at, t) in &d.levels[k] {
                    let r = egui::Rect::from_min_size(img.min + at.min.to_vec2() * s, at.size() * s);
                    if painter.clip_rect().intersects(r) {
                        painter.image(t.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                    }
                }
            }
            None => {
                if let Some(t) = &f.texture {
                    painter.image(t.id(), img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                }
            }
        }
        zoom_label(&painter, area, scale);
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
        if self.scan_texture.as_ref().is_none_or(|(j, _)| *j != i) {
            let image = scan_image(whole.planes, whole.width, whole.height);
            self.scan_texture = Some((i, ui.ctx().load_texture("scan", image, egui::TextureOptions::LINEAR)));
        }
        let size = egui::vec2(whole.scan.0 as f32, whole.scan.1 as f32);
        let mm = |px: usize| px as f64 / whole.resolution as f64 * 25.4;
        let size_mm = (mm(whole.scan.0), mm(whole.scan.1));
        // The picture: as dragged, else as set by hand or placed on the roll.
        let Ok(res) = &self.resolved else { return };
        let fa = res.frames.get(&f.number).unwrap_or(&res.roll);
        let by_hand = fa.picture.is_some();
        let n = f.number;
        let mut rects: Vec<AreaMm> = match (self.crop_edit, &self.analysis, &f.measured) {
            (Some((j, r)), _, _) if j == i => vec![r],
            // Uncropped: the whole scan, to drag inwards.
            (_, Some(an), Some(m)) => vec![proxy.picture(fa, an, m).map_or((0.0, 0.0, size_mm.0, size_mm.1), |r| (mm(r.x), mm(r.y), mm(r.width), mm(r.height)))],
            _ => Vec::new(),
        };
        let (area, img, scale, resp) = {
            let grabs = |p, img, _| Placed { img, size_mm }.hit(p, &rects).is_some();
            canvas(ui, &mut self.view.zoom, size, scale_to, &grabs)
        };
        let at = Placed { img, size_mm };
        if let Some(0) = self.crop_editor.edit(ui, &resp, &at, &mut rects, &mut None) {
            let r = rects[0];
            self.crop_edit = None;
            self.set(Some(n), "picture", Some(toml::Value::String(format!("{:.2},{:.2},{:.2},{:.2}", r.0, r.1, r.2, r.3))));
            self.changed(Some(i));
        } else if self.crop_editor.dragging() {
            self.crop_edit = rects.first().map(|r| (i, *r));
        }
        let painter = ui.painter_at(area);
        let texture = &self.scan_texture.as_ref().expect("made above").1;
        painter.image(texture.id(), img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        self.picture_on_screen = rects.first().map(|r| at.on_screen(r));
        if let Some(r) = rects.first() {
            let p = at.on_screen(r);
            let shade = egui::Color32::from_black_alpha(140);
            painter.rect_filled(egui::Rect::from_min_max(img.min, egui::pos2(img.max.x, p.min.y)), 0.0, shade);
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(img.min.x, p.max.y), img.max), 0.0, shade);
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(img.min.x, p.min.y), egui::pos2(p.min.x, p.max.y)), 0.0, shade);
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(p.max.x, p.min.y), egui::pos2(img.max.x, p.max.y)), 0.0, shade);
            painter.rect_stroke(p, 0.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(255, 200, 40)), egui::StrokeKind::Outside);
            let how = if by_hand || self.crop_editor.dragging() { "set by hand" } else { "drag its edges to set it by hand" };
            let text = format!("picture {:.1} x {:.1} mm: {how}", r.2, r.3);
            painter.text(p.left_bottom() + egui::vec2(4.0, 4.0), egui::Align2::LEFT_TOP, text, egui::FontId::proportional(13.0), egui::Color32::from_rgb(255, 200, 40));
        }
        zoom_label(&painter, area, scale);
    }

    fn log_panel(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(format!("Report ({} lines)", self.log.len())).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(160.0).stick_to_bottom(true).show(ui, |ui| {
                for l in &self.log {
                    ui.monospace(l);
                }
            });
        });
    }
}

/// What the interface keeps between runs.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Remembered {
    /// The rolls opened, the latest first.
    recent: Vec<PathBuf>,
    scan: crate::scan::Choices,
}

/// How many rolls [`Remembered::recent`] keeps.
const RECENT: usize = 10;

/// `dir` first in `recent`, once.
fn remember(recent: &mut Vec<PathBuf>, dir: &Path) {
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    recent.retain(|d| *d != dir);
    recent.insert(0, dir);
    recent.truncate(RECENT);
}

/// The smallest picture set by hand, mm.
const MIN_PICTURE_MM: f64 = 5.0;

/// A slider that changes its value only when the user moves it: egui's
/// default also rounds it to the step and the range when drawn, which
/// would write a setting nobody set.
fn slider(v: &mut f32, range: std::ops::RangeInclusive<f32>) -> egui::Slider<'_> {
    egui::Slider::new(v, range).clamping(egui::SliderClamping::Edits)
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
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &Remembered { recent: self.recent.clone(), scan: self.scan.choices() });
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive(&ctx);
        self.render_stale(&ctx);
        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("log").show(ui, |ui| self.log_panel(ui));
        if self.screen == Screen::Scan {
            egui::Panel::right("scan").default_size(320.0).show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.scan.controls(ui, &self.tx));
            });
            egui::CentralPanel::default().show(ui, |ui| self.scan.preview_ui(ui));
            return;
        }
        egui::Panel::right("settings").default_size(320.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Settings, "Settings");
                ui.selectable_value(&mut self.tab, Tab::Information, "Information");
            });
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                Tab::Settings => self.settings_panel(ui),
                Tab::Information => self.information_panel(ui),
            });
        });
        self.request_detail(&ctx);
        egui::CentralPanel::default().show(ui, |ui| if self.zoom { self.frame_view(ui) } else { self.light_table(ui) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testroll::synthetic_roll;
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;
    use std::time::Duration;

    fn harness(dir: PathBuf, render: bool) -> Harness<'static, App> {
        let b = Harness::builder().with_size(egui::vec2(1400.0, 900.0));
        let b = if render { b.wgpu() } else { b };
        b.build_eframe(move |cc| App::new(cc, Some(dir)))
    }

    /// Step until every frame shows the newest render of the roll, and the
    /// frame view its frame at full size.
    fn settle(h: &mut Harness<'_, App>) {
        for _ in 0..1000 {
            h.step();
            let a = h.state();
            let detail = a.detail_job.is_none() && a.detail_wanted().is_none();
            if !a.frames.is_empty() && a.measuring() == 0 && !a.busy() && a.analysis.is_some() && detail {
                h.step();
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let a = h.state();
        let shown: Vec<u64> = a.frames.iter().map(|f| f.shown).collect();
        panic!(
            "the roll's previews did not come: generation {}, stale {:?}, measuring {}, shown {shown:?}, log {:?}",
            a.generation.load(Ordering::Relaxed),
            a.stale,
            a.measuring(),
            a.log
        );
    }

    #[test]
    fn a_frame_gets_its_own_exposure() {
        let d = synthetic_roll("app", 3);
        let mut h = harness(d.clone(), false);
        settle(&mut h);
        assert!(h.state().frames.iter().all(|f| f.texture.is_some()));
        // Showing the settings sets none.
        assert!(!h.state().settings.roll.contains_key("exposure"), "{:?}", h.state().settings.roll);
        assert!(h.state().analysis.is_some());
        // Frame 2 selected: its exposure ticked, then moved.
        h.state_mut().selected = Some(1);
        h.run_steps(2);
        h.get_by_role_and_label(Role::CheckBox, "Exposure").click();
        h.run_steps(2);
        let roll = h.state().analysis.as_ref().unwrap().analysis.exposure;
        let own = h.state().settings.frames[&2]["exposure"].as_float().unwrap();
        assert!((own - roll as f64).abs() < 0.01, "{own} {roll}");
        settle(&mut h);
        // Saved as escil convert reads it.
        h.state_mut().save();
        let file = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
        assert_eq!(file.roll.get("crop").and_then(|v| v.as_str()), Some("none"));
        assert!(file.frames[&2].contains_key("exposure"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_frame_view() {
        let d = synthetic_roll("view", 3);
        let mut h = harness(d.clone(), false);
        settle(&mut h);
        h.state_mut().select(1);
        h.state_mut().zoom = true;
        settle(&mut h);
        let detail = h.state().detail.as_ref().expect("rendered at full size");
        assert_eq!((detail.index, detail.width, detail.height, detail.levels.len()), (1, 300, 200, 1));
        h.get_by_label("100%").click();
        h.run_steps(2);
        assert_eq!(h.state().view.zoom.scale, Some(1.0));
        // The next frame, whole, then its scan.
        h.get_by_label("›").click();
        h.run_steps(2);
        assert_eq!((h.state().selected, h.state().view.zoom.scale), (Some(2), None));
        settle(&mut h);
        assert_eq!(h.state().detail.as_ref().map(|d| d.index), Some(2));
        h.get_by_label("Negative").click();
        h.run_steps(2);
        assert!(h.state().view.scan);
        assert_eq!(h.state().scan_texture.as_ref().map(|t| t.0), Some(2));
        h.get_by_label("Light table").click();
        h.run_steps(2);
        assert!(!h.state().zoom);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_picture_drawn_by_hand() {
        let d = synthetic_roll("picture", 2);
        let mut h = harness(d.clone(), false);
        settle(&mut h);
        h.state_mut().select(0);
        h.state_mut().zoom = true;
        settle(&mut h);
        h.get_by_label("Negative").click();
        h.run_steps(2);
        // Uncropped (crop = "none"): the whole scan, its right edge dragged
        // to the middle.
        let r = h.state().picture_on_screen.expect("drawn");
        let (from, to) = (egui::pos2(r.right() - 1.0, r.center().y), egui::pos2(r.center().x, r.center().y));
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        h.event(egui::Event::PointerMoved(from));
        h.run_steps(1);
        h.event(button(from, true));
        h.run_steps(1);
        for k in 1..=5 {
            h.event(egui::Event::PointerMoved(from + (to - from) * k as f32 / 5.0));
            h.run_steps(1);
        }
        h.event(button(to, false));
        h.run_steps(2);
        let picture = h.state().resolved.as_ref().unwrap().frames.get(&1).and_then(|a| a.picture).expect("set");
        let whole = 300.0 / 2400.0 * 25.4;
        assert!(picture.0 == 0.0 && (picture.2 - whole / 2.0).abs() < 0.05 && (picture.3 - 200.0 / 2400.0 * 25.4).abs() < 0.01, "{picture:?}");
        // The preview follows: half as wide.
        settle(&mut h);
        let [w, ht] = h.state().frames[0].texture.as_ref().unwrap().resolution();
        assert!((w as f32 / ht as f32 - 0.75).abs() < 0.05, "{w} x {ht}");
        h.get_by_label("Reset crop").click();
        h.run_steps(2);
        assert!(h.state().settings.frames.get(&1).is_none_or(|t| !t.contains_key("picture")));
        settle(&mut h);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn without_a_roll_a_new_one_is_scanned() {
        let h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| App::new(cc, None));
        assert_eq!((h.state().screen, h.state().dir.is_none()), (Screen::Scan, true));
    }

    #[test]
    fn recent_rolls() {
        let mut recent = Vec::new();
        for n in 0..12 {
            remember(&mut recent, Path::new(&format!("/nowhere/{n}")));
        }
        remember(&mut recent, Path::new("/nowhere/5"));
        let names: Vec<_> = recent.iter().map(|d| d.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["5", "11", "10", "9", "8", "7", "6", "4", "3", "2"]);
    }

    #[test]
    fn the_roll_s_information() {
        let d = synthetic_roll("info", 3);
        std::fs::write(d.join("roll.toml"), "# kept\nfilm = \"Portra 400\"   # box speed\n").unwrap();
        let mut h = harness(d.clone(), false);
        settle(&mut h);
        h.get_by_label("Information").click();
        h.run_steps(2);
        assert_eq!(h.state().tab, Tab::Information);
        // The field's last of that name: the frame's under the roll's.
        let type_in = |h: &mut Harness<'_, App>, field: &str, text: &str| {
            h.get_all_by_label(field).last().unwrap().click();
            h.run_steps(2);
            h.get_all_by_label(field).last().unwrap().type_text(text);
            h.run_steps(2);
        };
        type_in(&mut h, "Camera", "Pentax 645 ");
        // What was typed stays as typed while typing; it is stored trimmed.
        assert_eq!(h.state().typing.as_ref().map(|t| t.2.as_str()), Some("Pentax 645 "));
        type_in(&mut h, "Lenses", "75 mm, 45 mm");
        h.state_mut().select(1);
        h.run_steps(2);
        type_in(&mut h, "Note", "The river");
        h.state_mut().save();
        let text = std::fs::read_to_string(d.join("roll.toml")).unwrap();
        assert!(text.starts_with("# kept\nfilm = \"Portra 400\"   # box speed\ncamera = \"Pentax 645\"\nlenses = [\"75 mm\", \"45 mm\"]\n"), "{text}");
        assert!(text.contains("[frames.2]\nnote = \"The river\""), "{text}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Step until `done`, the work running meanwhile.
    fn wait(h: &mut Harness<'_, App>, what: &str, done: impl Fn(&App) -> bool) {
        for _ in 0..1000 {
            h.step();
            if done(h.state()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("{what}: {:?} {:?}", h.state().scan.status, h.state().log);
    }

    #[test]
    fn a_roll_scanned_from_the_interface() {
        use escil::transport::mock::{scan_image_script, v850_identity, MockTransport};
        use escil_roll::files::roll_prefix;
        use escil_roll::scanning::{frame_request, frames_in, preview_request};
        use std::sync::Mutex;
        let d = std::env::temp_dir().join(format!("escil-gui-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut h = harness(std::env::temp_dir().join("escil-gui-no-roll"), false);
        h.get_by_label("Scan").click();
        h.run_steps(2);
        assert_eq!(h.state().screen, Screen::Scan);
        {
            let s = &mut h.state_mut().scan;
            (s.folder, s.resolution, s.ice) = (d.display().to_string(), 100, false);
            s.preview_resolution = 200;
        }
        h.run_steps(2);
        // What the scripted scanner sends: the preview (200 dpi), then the
        // frames found, the second one's top moved down 1 mm by hand.
        let prefix = roll_prefix(&format!("{}/", d.display())).unwrap();
        let a = h.state().scan.args(&prefix).unwrap();
        let req = preview_request(&a);
        let p = req.to_parameters(&v850_identity()).unwrap();
        let mut areas: Vec<_> = {
            let det = frames_in(&crate::testroll::holder_image(0, 0, p.width / 2, p.height / 2), &a.detect);
            det.frames.iter().map(|f| f.to_mm(100.0)).collect()
        };
        assert_eq!(areas.len(), 2);
        areas[1].1 += 1.0;
        let mut frames = Vec::new();
        for &area in &areas {
            let req = frame_request(&a, area);
            let fp = req.to_parameters(&v850_identity()).unwrap();
            frames.extend(scan_image_script(&req, &crate::testroll::holder_image(fp.x_offset, fp.y_offset, fp.width, fp.height).data, 1 << 16));
        }
        let scripts = Mutex::new(vec![frames, scan_image_script(&req, &crate::testroll::holder_preview(2, p.width, p.height).data, 1 << 16)]);
        h.state_mut().scan.opener = Arc::new(move |_, _| {
            let script = scripts.lock().unwrap().pop().expect("opened twice only");
            Ok((escil::esci::Esci::new(Box::new(MockTransport::new(script)) as Box<dyn escil::transport::Transport>), Some("Perfection V850".into())))
        });

        h.get_by_label("Preview").click();
        wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
        assert_eq!(h.state().scan.areas.len(), 2, "{:?}", h.state().scan.status);
        h.state_mut().scan.areas[1].1 += 1.0;
        h.run_steps(2);
        h.get_by_label("Scan 2 frames").click();
        // Scanned, then opened on the light table.
        wait(&mut h, "the scan", |a| a.screen == Screen::Roll && a.frames.len() == 2);
        let name = d.file_name().unwrap().to_string_lossy().into_owned();
        assert!(d.join(format!("{name}-01.tiff")).exists() && d.join(format!("{name}-preview-frames.tiff")).exists());
        let meta = escil_roll::tiff::read_meta(&d.join(format!("{name}-02.tiff"))).unwrap();
        assert!((meta.position_mm.unwrap().1 - areas[1].1).abs() < 1e-6);
        let settings = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
        assert!(settings.roll.get("black").and_then(|v| v.as_str()).is_some_and(|b| b.starts_with("0.0010")), "{:?}", settings.roll);
        settle(&mut h);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn export_as_jpeg_with_a_contact_sheet() {
        let d = synthetic_roll("export", 3);
        let mut h = harness(d.clone(), false);
        settle(&mut h);
        h.get_by_label("Format").click();
        h.run_steps(2);
        h.get_by_label("JPEG").click();
        h.run_steps(2);
        assert_eq!(h.state().resolved.as_ref().unwrap().roll.format, Some(OutFormat::Jpeg));
        // Not a rendering setting: no preview drawn again.
        assert!(!h.state().busy());
        h.get_by_label("Contact sheet").click();
        h.run_steps(2);
        h.get_by_label("Export positives").click();
        wait(&mut h, "the export", |a| a.export.as_ref().is_some_and(|e| e.done.is_some()));
        assert_eq!(h.state().export.as_ref().unwrap().done, Some(Ok(())));
        let name = d.file_name().unwrap().to_string_lossy().into_owned();
        assert!(d.join("positives/r-01-positive.jpg").exists() && d.join(format!("positives/{name}-contact.pdf")).exists());
        h.state_mut().save();
        let file = SettingsFile::load(&d.join(FILE_NAME)).unwrap();
        assert_eq!(file.roll.get("format").and_then(|v| v.as_str()), Some("jpeg"));
        assert_eq!(file.roll.get("contact-sheet").and_then(|v| v.as_bool()), Some(true));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Pictures of the window, to look at: the roll in `ESCIL_GUI_ROLL`
    /// (else a synthetic one), written to `target/escil-gui-shots/`.
    /// `cargo test --release -p escil-gui shots -- --ignored`
    #[test]
    #[ignore]
    fn shots() {
        let dir = std::env::var_os("ESCIL_GUI_ROLL").map(PathBuf::from).unwrap_or_else(|| synthetic_roll("shots", 6));
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/escil-gui-shots");
        std::fs::create_dir_all(&out).unwrap();
        let mut h = harness(dir, true);
        let shot = |h: &mut Harness<'_, App>, name: &str| {
            let img = h.render().expect("rendered");
            img.save(out.join(format!("{name}.png"))).unwrap();
        };
        h.run_steps(3);
        shot(&mut h, "1-measuring");
        settle(&mut h);
        shot(&mut h, "2-light-table");
        h.state_mut().selected = Some(1);
        h.run_steps(2);
        h.get_by_role_and_label(Role::CheckBox, "Exposure").click();
        h.run_steps(2);
        settle(&mut h);
        shot(&mut h, "3-frame-settings");
        h.state_mut().zoom = true;
        h.run_steps(2);
        shot(&mut h, "4-frame-preview");
        settle(&mut h);
        shot(&mut h, "5-frame");
        h.get_by_label("100%").click();
        h.run_steps(2);
        shot(&mut h, "6-frame-100");
        h.get_by_label("Negative").click();
        h.run_steps(2);
        shot(&mut h, "7-negative");
        h.get_by_label("Information").click();
        h.run_steps(2);
        shot(&mut h, "8-information");
        // Scanning, on a scripted scanner: the holder's preview.
        use escil::transport::mock::{scan_image_script, v850_identity, MockTransport};
        let d = std::env::temp_dir().join(format!("escil-gui-shots-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        h.get_by_label("Scan").click();
        h.run_steps(2);
        h.state_mut().scan.folder = d.display().to_string();
        let a = h.state().scan.args(&d.join("x").display().to_string()).unwrap();
        let req = escil_roll::scanning::preview_request(&a);
        let p = req.to_parameters(&v850_identity()).unwrap();
        let script = std::sync::Mutex::new(Some(scan_image_script(&req, &crate::testroll::holder_image(0, 0, p.width, p.height).data, 1 << 16)));
        h.state_mut().scan.opener = Arc::new(move |_, _| {
            let script = script.lock().unwrap().take().expect("one preview");
            Ok((escil::esci::Esci::new(Box::new(MockTransport::new(script)) as Box<dyn escil::transport::Transport>), None))
        });
        // The window laid out for the new folder before the click.
        h.run_steps(2);
        h.get_by_label("Preview").click();
        wait(&mut h, "the preview", |a| !a.scan.busy() && (a.scan.previewed() || a.scan.status.is_some()));
        h.state_mut().scan.selected = Some(1);
        h.run_steps(2);
        shot(&mut h, "9-scan");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
