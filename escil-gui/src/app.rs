//! The window: a roll's light table, its settings and the selected frame's.

use crate::work::{self, Item, Msg, ToApp};
use eframe::egui;
use escil_roll::convert::{Measured, Proxy, RollAnalysis, RollFrame};
use escil_roll::progress::Pass;
use escil_roll::settings::{ConvertArgs, OutFormat};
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
    analysis: Option<RollAnalysis>,
    /// The generation of the last render that finished (its analysis came).
    rendered: u64,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    generation: Arc<AtomicU64>,
    measure_cancel: Arc<AtomicBool>,
    /// Previews to render again: all of them, or one frame's.
    stale: Option<Option<usize>>,
    selected: Option<usize>,
    zoom: bool,
    thumb: f32,
    log: Vec<String>,
    export: Option<Export>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, dir: Option<PathBuf>) -> App {
        let (tx, rx) = channel();
        let mut app = App {
            dir: None,
            path_input: dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default(),
            frames: Vec::new(),
            settings: SettingsFile::default(),
            resolved: Err("no roll".into()),
            saved: String::new(),
            analysis: None,
            rendered: 0,
            tx,
            rx,
            generation: Arc::new(AtomicU64::new(0)),
            measure_cancel: Arc::new(AtomicBool::new(false)),
            stale: None,
            selected: None,
            zoom: false,
            thumb: 220.0,
            log: Vec::new(),
            export: None,
        };
        if let Some(d) = dir {
            app.open(&cc.egui_ctx, &d);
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
        let scans = escil_roll::scanning::roll_scans(dir);
        self.log.push(format!("{}: {} frames", dir.display(), scans.len()));
        self.settings = match SettingsFile::find(None, &dir.join("x")) {
            Ok(file) => file.unwrap_or_default(),
            Err(e) => {
                self.log.push(format!("{e:#}; the settings start from the defaults and saving replaces the file"));
                SettingsFile::default()
            }
        };
        self.saved = self.settings.to_toml();
        self.frames = scans
            .into_iter()
            .map(|(number, path)| Frame { number, path, measured: None, proxy: None, texture: None, shown: 0, error: None })
            .collect();
        self.dir = Some(dir.to_path_buf());
        self.analysis = None;
        self.selected = None;
        self.zoom = false;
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
                let ir = escil_roll::scanning::ir_path(&f.path);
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
        while let Ok(m) = self.rx.try_recv() {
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
                        self.analysis = Some(*analysis);
                        self.rendered = generation;
                    }
                }
                Msg::Preview { index, generation, image } => {
                    if let Some(f) = self.frames.get_mut(index).filter(|f| generation >= f.shown) {
                        f.texture = Some(ctx.load_texture(format!("frame-{index}"), image, egui::TextureOptions::LINEAR));
                        f.shown = generation;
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
            }
        }
        if self.log.len() > 500 {
            self.log.drain(..self.log.len() - 500);
        }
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

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Roll");
            let field = ui.add(egui::TextEdit::singleline(&mut self.path_input).desired_width(360.0).hint_text("folder of the scans"));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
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
            let unsaved = self.settings.to_toml() != self.saved;
            if ui.add_enabled(self.dir.is_some() && unsaved, egui::Button::new("Save settings")).clicked() {
                self.save();
            }
            self.export_controls(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add(egui::Slider::new(&mut self.thumb, 100.0..=480.0).show_value(false));
                ui.label("Size");
            });
        });
    }

    fn save(&mut self) {
        let Some(dir) = &self.dir else { return };
        let path = dir.join(FILE_NAME);
        match self.settings.save(&path) {
            Ok(()) => {
                self.saved = self.settings.to_toml();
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
                if ui.add_enabled(ready, egui::Button::new("Export positives")).on_hover_text("Write the positives in positives/ (the settings' format)").clicked() {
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
            ui.label("Exposure");
            let mut auto = roll.exposure.0.is_none();
            let mut stops = roll.exposure.0.unwrap_or(auto_exposure);
            ui.horizontal(|ui| {
                if ui.checkbox(&mut auto, "auto").changed() {
                    let v = if auto { None } else { Some(toml::Value::Float(round(stops))) };
                    self.set(None, "exposure", v);
                    changed = true;
                }
                if ui.add_enabled(!auto, slider(&mut stops, -2.0..=5.0).step_by(0.05).fixed_decimals(2)).changed() {
                    self.set(None, "exposure", Some(toml::Value::Float(round(stops))));
                    changed = true;
                }
            });
            ui.end_row();
            for c in CONTROLS {
                let mut v = (c.get)(&roll);
                ui.label(c.label);
                if ui.add(slider(&mut v, c.range.clone())).changed() {
                    self.set(None, c.key, Some(toml::Value::Float(round(v))));
                    changed = true;
                }
                if self.settings.roll.contains_key(c.key) && ui.small_button("↺").on_hover_text("Default").clicked() {
                    self.set(None, c.key, None);
                    changed = true;
                }
                ui.end_row();
            }
            ui.label("Rotate");
            let current = self.settings.roll.get("rotate").map_or("0".to_string(), value_text);
            egui::ComboBox::from_id_salt("rotate").selected_text(&current).show_ui(ui, |ui| {
                for r in ROTATIONS {
                    if ui.selectable_label(current == *r, *r).clicked() {
                        self.set(None, "rotate", (*r != "0").then(|| toml::Value::String(r.to_string())));
                        changed = true;
                    }
                }
            });
            ui.end_row();
        });
        if changed {
            self.changed(None);
        }
        ui.separator();
        self.frame_panel(ui, auto_exposure);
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
        let frame_exposure = self.analysis.as_ref().map_or(roll_exposure, |a| a.of_frame(self.item_of(i)).exposure);
        let mut changed = false;
        egui::Grid::new("frame").num_columns(2).show(ui, |ui| {
            let mut on = own.contains_key("exposure");
            let mut stops = fa.exposure.0.filter(|_| on).unwrap_or(frame_exposure);
            if ui.checkbox(&mut on, "Exposure").changed() {
                self.set(Some(n), "exposure", on.then(|| toml::Value::Float(round(stops))));
                changed = true;
            }
            if ui.add_enabled(on, slider(&mut stops, -2.0..=5.0).step_by(0.05).fixed_decimals(2)).changed() {
                self.set(Some(n), "exposure", Some(toml::Value::Float(round(stops))));
                changed = true;
            }
            ui.end_row();
            for c in CONTROLS.iter().filter(|c| c.per_frame) {
                let mut on = own.contains_key(c.key);
                let mut v = (c.get)(&fa);
                if ui.checkbox(&mut on, c.label).changed() {
                    self.set(Some(n), c.key, on.then(|| toml::Value::Float(round(v))));
                    changed = true;
                }
                if ui.add_enabled(on, slider(&mut v, c.range.clone())).changed() {
                    self.set(Some(n), c.key, Some(toml::Value::Float(round(v))));
                    changed = true;
                }
                ui.end_row();
            }
            let mut on = own.contains_key("rotate");
            let current = own.get("rotate").map_or("0".to_string(), value_text);
            if ui.checkbox(&mut on, "Rotate").changed() {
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
                });
            });
            ui.end_row();
        });
        if changed {
            // Only this frame's preview changes (the roll's analysis runs
            // again anyway: it places the frame's own rotation).
            self.changed(Some(i));
        }
    }

    /// The place of frame `i` among the measured frames (the analysis').
    fn item_of(&self, i: usize) -> usize {
        self.frames[..i].iter().filter(|f| f.measured.is_some()).count()
    }

    fn light_table(&mut self, ui: &mut egui::Ui) {
        if self.zoom {
            if let Some(t) = self.selected.and_then(|i| self.frames.get(i)).and_then(|f| f.texture.as_ref()) {
                let r = ui.add(egui::Image::new(t).shrink_to_fit().sense(egui::Sense::click()));
                if r.double_clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.zoom = false;
                }
                return;
            }
            self.zoom = false;
        }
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
            self.selected = Some(i);
        }
        if zoom {
            self.zoom = true;
        }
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
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive(&ctx);
        self.render_stale(&ctx);
        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("log").show(ui, |ui| self.log_panel(ui));
        egui::Panel::right("settings").default_size(320.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.settings_panel(ui));
        });
        egui::CentralPanel::default().show(ui, |ui| self.light_table(ui));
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

    /// Step until every frame shows the newest render of the roll.
    fn settle(h: &mut Harness<'_, App>) {
        for _ in 0..1000 {
            h.step();
            let a = h.state();
            if !a.frames.is_empty() && a.measuring() == 0 && !a.busy() && a.analysis.is_some() {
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
        shot(&mut h, "4-zoom");
    }
}
