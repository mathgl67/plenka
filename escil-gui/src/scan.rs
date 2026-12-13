//! Scanning a roll: the holder's preview, the frames found on it (moved,
//! resized, added or removed by hand), then each frame scanned into the
//! roll's folder, numbered on after the scans already there.

use crate::work::{self, HolderPreview, Msg, Opener, ToApp};
use eframe::egui;
use escil_roll::settings::ScanFramesArgs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A frame's place in the holder, mm: left, top, width, height.
pub type Area = (f64, f64, f64, f64);

/// The smallest frame, mm.
const MIN_MM: f64 = 5.0;

pub const RESOLUTIONS: &[u32] = &[1200, 2400, 3200, 4800, 6400];

/// What is under way.
enum Job {
    Preview,
    Frames { at: usize, count: usize, percent: f64 },
}

/// A frame being dragged: moved, some of its edges (left, right, top,
/// bottom) moved, or drawn from a corner.
#[derive(Clone, Copy)]
enum Drag {
    Move(usize),
    Edges(usize, [bool; 4]),
    New(usize, (f64, f64)),
}

/// The preview shown, and what it was scanned for.
struct Shown {
    texture: egui::TextureHandle,
    /// Its size, mm.
    size_mm: (f64, f64),
    /// The film and format it was detected for.
    key: (bool, String),
}

/// The roll scanned: its folder, and the black level of its holder.
pub struct Scanned {
    pub dir: PathBuf,
    pub black: Option<[f32; 3]>,
}

pub struct ScanScreen {
    pub folder: String,
    /// Color negative, else black and white.
    pub color: bool,
    /// A name of `FRAME_SIZES`, or "auto".
    pub frame_size: String,
    pub resolution: u32,
    pub ice: bool,
    /// Multisampling: each line read this many times and averaged.
    pub samples: u32,
    pub areas: Vec<Area>,
    pub selected: Option<usize>,
    shown: Option<Shown>,
    black: Option<[f32; 3]>,
    /// `<folder>/<name>`, and the number of the first frame of this batch.
    prefix: Option<(String, u32)>,
    drag: Option<Drag>,
    job: Option<Job>,
    cancel: Arc<AtomicBool>,
    pub status: Option<Result<String, String>>,
    pub opener: Opener,
}

impl ScanScreen {
    pub fn new(opener: Opener) -> ScanScreen {
        ScanScreen {
            folder: String::new(),
            color: true,
            frame_size: "auto".into(),
            resolution: 2400,
            ice: true,
            samples: 1,
            areas: Vec::new(),
            selected: None,
            shown: None,
            black: None,
            prefix: None,
            drag: None,
            job: None,
            cancel: Arc::new(AtomicBool::new(false)),
            status: None,
            opener,
        }
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Whether a preview is shown.
    pub fn previewed(&self) -> bool {
        self.shown.is_some()
    }

    /// The scan's settings, as `escil scan-frames` takes them.
    pub(crate) fn args(&self, prefix: &str) -> anyhow::Result<ScanFramesArgs> {
        let resolution = self.resolution.to_string();
        let samples = self.samples.to_string();
        let mut o = vec!["--film", if self.color { "color" } else { "bw" }, "-r", &resolution, "--samples", &samples, "-o", prefix];
        if self.color {
            o.push("--mode");
            o.push("color");
        } else {
            o.push("--mode");
            o.push("gray");
        }
        if self.ice && self.color {
            o.push("--ice");
        }
        if self.frame_size != "auto" {
            o.push("--frame-size");
            o.push(&self.frame_size);
        }
        escil_roll::scanning::scan_frames_args(&o)
    }

    fn key(&self) -> (bool, String) {
        (self.color, self.frame_size.clone())
    }

    /// Take a message of the scan's; give back the others.
    pub fn receive(&mut self, m: Msg, ctx: &egui::Context) -> Result<Option<Scanned>, Msg> {
        match m {
            Msg::HolderPreview(r) => {
                self.job = None;
                match r {
                    Ok(HolderPreview { image, dpi, areas, black }) => {
                        let [w, h] = image.resolution();
                        let size_mm = (w as f64 / dpi * 25.4, h as f64 / dpi * 25.4);
                        let texture = ctx.load_texture("holder-preview", image, egui::TextureOptions::LINEAR);
                        self.shown = Some(Shown { texture, size_mm, key: self.key() });
                        self.status = areas.is_empty().then(|| Ok("no frames found".to_string()));
                        (self.areas, self.black, self.selected) = (areas, black, None);
                    }
                    Err(e) => self.status = Some(Err(e)),
                }
            }
            Msg::ScanFrame { index, count } => self.job = Some(Job::Frames { at: index, count, percent: 0.0 }),
            Msg::Transfer(p) => {
                if let Some(Job::Frames { percent, .. }) = &mut self.job {
                    *percent = p;
                }
            }
            Msg::ScanDone(r) => {
                let started = match self.job.take() {
                    Some(Job::Frames { at, .. }) => at,
                    _ => 0,
                };
                match r {
                    Ok(()) => {
                        self.status = Some(Ok(format!("{} frames scanned", self.areas.len())));
                        let dir = PathBuf::from(self.folder.trim());
                        // The next batch goes on after these.
                        (self.shown, self.areas, self.prefix) = (None, Vec::new(), None);
                        return Ok(Some(Scanned { dir, black: self.black }));
                    }
                    Err(e) => {
                        // The frames scanned are kept: Scan goes on with the rest.
                        let done = started.min(self.areas.len());
                        self.areas.drain(..done);
                        if let Some(p) = &mut self.prefix {
                            p.1 += done as u32;
                        }
                        self.selected = None;
                        let kept = if done > 0 { format!(" ({done} frames scanned and kept)") } else { String::new() };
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

    /// Scan the holder's preview into the folder.
    pub fn preview(&mut self, tx: &std::sync::mpsc::Sender<Msg>, ctx: &egui::Context) {
        let folder = self.folder.trim().to_string();
        let result = (|| {
            let prefix = escil_roll::scanning::roll_prefix(&format!("{}/", folder.trim_end_matches('/')))?;
            let first = escil_roll::scanning::scanned_frames(&prefix).last().map_or(1, |(n, _)| n + 1);
            let a = self.args(&prefix)?;
            Ok::<_, anyhow::Error>((prefix, first, a))
        })();
        match result {
            Ok((prefix, first, a)) => {
                let batch = if first > 1 { format!("-{first:02}") } else { String::new() };
                self.prefix = Some((prefix.clone(), first));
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
        let Some((prefix, first)) = self.prefix.clone() else { return };
        match self.args(&prefix) {
            Ok(a) => {
                self.job = Some(Job::Frames { at: 0, count: self.areas.len(), percent: 0.0 });
                self.status = None;
                let to = self.job_report(tx, ctx);
                work::scan_frames(self.opener.clone(), a, self.areas.clone(), first, prefix, to);
            }
            Err(e) => self.status = Some(Err(format!("{e:#}"))),
        }
    }

    /// Why the frames cannot be scanned now, if they cannot.
    fn not_ready(&self) -> Option<&'static str> {
        let shown = self.shown.as_ref()?;
        if shown.key != self.key() {
            Some("the film or the format changed: preview again")
        } else if self.areas.is_empty() {
            Some("no frames: draw them on the preview")
        } else {
            None
        }
    }

    /// The scan's settings and actions, for the side panel.
    pub fn controls(&mut self, ui: &mut egui::Ui, tx: &std::sync::mpsc::Sender<Msg>) {
        let ctx = ui.ctx().clone();
        ui.heading("Scan a roll");
        ui.label(egui::RichText::new("Film in the holder, the scanner plugged in and free.").weak());
        let idle = !self.busy();
        ui.add_enabled_ui(idle, |ui| {
            egui::Grid::new("scan").num_columns(2).min_col_width(84.0).show(ui, |ui| {
                let label = ui.label("Folder");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.folder).desired_width(150.0).hint_text("the roll's folder")).labelled_by(label.id);
                    if ui.button("Browse…").on_hover_text("Choose or create the roll's folder").clicked()
                        && let Some(d) = pick_folder(&self.folder)
                    {
                        self.folder = d.display().to_string();
                    }
                });
                ui.end_row();
                let combo_label = ui.label("Film");
                egui::ComboBox::from_id_salt("film").selected_text(if self.color { "Color negative" } else { "B&W negative" }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.color, true, "Color negative");
                    ui.selectable_value(&mut self.color, false, "B&W negative");
                }).response.labelled_by(combo_label.id);
                ui.end_row();
                let combo_label = ui.label("Format");
                egui::ComboBox::from_id_salt("format").selected_text(&self.frame_size).show_ui(ui, |ui| {
                    for name in std::iter::once("auto").chain(filmscan::frames::FRAME_SIZES.iter().map(|f| f.0)) {
                        ui.selectable_value(&mut self.frame_size, name.to_string(), name);
                    }
                }).response.labelled_by(combo_label.id);
                ui.end_row();
                let combo_label = ui.label("Resolution");
                egui::ComboBox::from_id_salt("resolution").selected_text(format!("{} dpi", self.resolution)).show_ui(ui, |ui| {
                    for &r in RESOLUTIONS {
                        ui.selectable_value(&mut self.resolution, r, format!("{r} dpi"));
                    }
                }).response.labelled_by(combo_label.id);
                ui.end_row();
                let combo_label = ui.label("Multisampling");
                egui::ComboBox::from_id_salt("samples")
                    .selected_text(if self.samples == 1 { "off".to_string() } else { format!("{}x", self.samples) })
                    .show_ui(ui, |ui| {
                        for n in 1..=4u32 {
                            ui.selectable_value(&mut self.samples, n, if n == 1 { "off".to_string() } else { format!("{n}x") });
                        }
                    })
                    .response
                    .labelled_by(combo_label.id)
                    .on_hover_text("Each line read several times and averaged: less noise in the shadows, as many times slower");
                ui.end_row();
                ui.label("");
                ui.add_enabled(self.color, egui::Checkbox::new(&mut self.ice, "Infrared cleaning"))
                    .on_hover_text("Digital ICE: an infrared pass finds the dust (not for silver B&W film, which blocks infrared)");
                ui.end_row();
            });
            if let Some(d) = destination(&self.folder) {
                ui.label(egui::RichText::new(d).weak());
            }
            if ui.add_enabled(!self.folder.trim().is_empty(), egui::Button::new("Preview")).on_hover_text("Scan the holder at 100 dpi and find the frames").clicked() {
                self.preview(tx, &ctx);
            }
        });
        if let Some(first) = self.prefix.as_ref().map(|p| p.1)
            && self.previewed()
        {
            ui.separator();
            let n = self.areas.len() as u32;
            if n > 0 {
                ui.label(if first > 1 { format!("Frames {first} to {} of the roll", first + n - 1) } else { format!("{n} frames") });
            }
            ui.label(egui::RichText::new("Drag a frame to move it, its edges to resize it; drag on the holder to add one; Delete removes the selected one.").weak());
            if let Some(i) = self.selected.filter(|&i| i < self.areas.len()) {
                let (_, _, w, h) = self.areas[i];
                ui.horizontal(|ui| {
                    ui.label(format!("Frame {}: {w:.1} x {h:.1} mm", first as usize + i));
                    if ui.add_enabled(idle, egui::Button::new("Remove")).clicked() {
                        self.remove(i);
                    }
                });
            }
            let why = self.not_ready();
            if let Some(w) = why {
                ui.label(w);
            }
            let scan = ui.add_enabled(idle && why.is_none(), egui::Button::new(format!("Scan {n} frames")));
            if scan.on_hover_text("Each frame at the resolution set, into the folder").clicked() {
                self.scan(tx, &ctx);
            }
        }
        match &self.job {
            Some(Job::Preview) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("preview");
                });
            }
            Some(Job::Frames { at, count, percent }) => {
                let done = (*at as f64 + percent / 100.0) / (*count).max(1) as f64;
                ui.add(egui::ProgressBar::new(done as f32).text(format!("frame {} of {count}, {percent:.0} %", at + 1)));
            }
            None => {}
        }
        if self.busy() && ui.button("Stop").clicked() {
            self.cancel.store(true, Ordering::Relaxed);
        }
        match &self.status {
            Some(Ok(s)) => {
                ui.label(s);
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            None => {}
        }
    }

    fn remove(&mut self, i: usize) {
        self.areas.remove(i);
        self.selected = None;
    }

    /// The holder's preview with the frames on it, to edit.
    pub fn preview_ui(&mut self, ui: &mut egui::Ui) {
        let Some(shown) = &self.shown else {
            ui.centered_and_justified(|ui| {
                if matches!(self.job, Some(Job::Preview)) {
                    ui.spinner();
                } else {
                    ui.label("Preview the holder to find the frames.");
                }
            });
            return;
        };
        let (area, resp) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        let (wmm, hmm) = shown.size_mm;
        let scale = ((area.width() as f64 / wmm).min(area.height() as f64 / hmm)) as f32; // points per mm
        let img = egui::Rect::from_center_size(area.center(), egui::vec2(wmm as f32, hmm as f32) * scale);
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, egui::Color32::from_gray(16));
        painter.image(shown.texture.id(), img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        let to_screen = |a: &Area| egui::Rect::from_min_size(img.min + egui::vec2(a.0 as f32, a.1 as f32) * scale, egui::vec2(a.2 as f32, a.3 as f32) * scale);
        let to_mm = |p: egui::Pos2| (((p.x - img.min.x) / scale) as f64, ((p.y - img.min.y) / scale) as f64);
        let tol = 6.0;
        // What is under the pointer: a frame's edges, or the frame.
        let hit = |p: egui::Pos2, areas: &[Area]| -> Option<Drag> {
            for (i, a) in areas.iter().enumerate().rev() {
                let r = to_screen(a);
                if !r.expand(tol).contains(p) {
                    continue;
                }
                let e = [(p.x - r.left()).abs() < tol, (p.x - r.right()).abs() < tol, (p.y - r.top()).abs() < tol, (p.y - r.bottom()).abs() < tol];
                return Some(if e.iter().any(|&b| b) { Drag::Edges(i, e) } else { Drag::Move(i) });
            }
            None
        };
        let idle = !self.busy();
        if idle && let Some(p) = resp.hover_pos() {
            match hit(p, &self.areas) {
                Some(Drag::Edges(_, e)) if (e[0] || e[1]) && (e[2] || e[3]) => ui.ctx().set_cursor_icon(egui::CursorIcon::Move),
                Some(Drag::Edges(_, e)) if e[0] || e[1] => ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal),
                Some(Drag::Edges(..)) => ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical),
                Some(Drag::Move(_)) => ui.ctx().set_cursor_icon(egui::CursorIcon::Grab),
                _ => {}
            }
        }
        if idle && resp.drag_started()
            && let Some(p) = resp.interact_pointer_pos()
        {
            self.drag = Some(match hit(p, &self.areas) {
                Some(d) => d,
                None => {
                    let start = to_mm(p);
                    self.areas.push((start.0, start.1, 0.0, 0.0));
                    Drag::New(self.areas.len() - 1, start)
                }
            });
            self.selected = match self.drag {
                Some(Drag::Move(i) | Drag::Edges(i, _) | Drag::New(i, _)) => Some(i),
                None => None,
            };
        }
        if let Some(d) = self.drag
            && resp.dragged()
        {
            let delta = resp.drag_delta() / scale;
            let (dx, dy) = (delta.x as f64, delta.y as f64);
            match d {
                Drag::Move(i) => {
                    let a = &mut self.areas[i];
                    a.0 = (a.0 + dx).clamp(0.0, (wmm - a.2).max(0.0));
                    a.1 = (a.1 + dy).clamp(0.0, (hmm - a.3).max(0.0));
                }
                Drag::Edges(i, [l, r, t, b]) => {
                    let a = &mut self.areas[i];
                    if l {
                        let x = (a.0 + dx).clamp(0.0, a.0 + a.2 - MIN_MM);
                        a.2 += a.0 - x;
                        a.0 = x;
                    }
                    if r {
                        a.2 = (a.2 + dx).clamp(MIN_MM, wmm - a.0);
                    }
                    if t {
                        let y = (a.1 + dy).clamp(0.0, a.1 + a.3 - MIN_MM);
                        a.3 += a.1 - y;
                        a.1 = y;
                    }
                    if b {
                        a.3 = (a.3 + dy).clamp(MIN_MM, hmm - a.1);
                    }
                }
                Drag::New(i, start) => {
                    if let Some(p) = resp.interact_pointer_pos() {
                        let (x, y) = to_mm(p);
                        let (x, y) = (x.clamp(0.0, wmm), y.clamp(0.0, hmm));
                        self.areas[i] = (start.0.min(x), start.1.min(y), (x - start.0).abs(), (y - start.1).abs());
                    }
                }
            }
        }
        if resp.drag_stopped() {
            // A frame drawn too small is a slip of the hand.
            if let Some(Drag::New(i, _)) = self.drag
                && (self.areas[i].2 < MIN_MM || self.areas[i].3 < MIN_MM)
            {
                self.remove(i);
            }
            self.drag = None;
        }
        if idle && resp.clicked() {
            self.selected = resp.interact_pointer_pos().and_then(|p| match hit(p, &self.areas) {
                Some(Drag::Move(i) | Drag::Edges(i, _)) => Some(i),
                _ => None,
            });
        }
        if idle
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
            && let Some(i) = self.selected
        {
            self.remove(i);
        }
        let first = self.prefix.as_ref().map_or(1, |p| p.1);
        let scanning = match self.job {
            Some(Job::Frames { at, .. }) => Some(at),
            _ => None,
        };
        for (i, a) in self.areas.iter().enumerate() {
            let r = to_screen(a);
            let (color, width) = if self.selected == Some(i) || scanning == Some(i) {
                (egui::Color32::from_rgb(80, 200, 255), 2.5)
            } else {
                (egui::Color32::from_rgb(255, 200, 40), 1.5)
            };
            painter.rect_stroke(r, 0.0, egui::Stroke::new(width, color), egui::StrokeKind::Middle);
            let galley = painter.layout_no_wrap(format!("{}", first as usize + i), egui::FontId::proportional(14.0), egui::Color32::BLACK);
            let at = r.left_top() + egui::vec2(3.0, 3.0);
            painter.rect_filled(egui::Rect::from_min_size(at - egui::vec2(2.0, 1.0), galley.size() + egui::vec2(4.0, 2.0)), 2.0, color);
            painter.galley(at, galley, egui::Color32::BLACK);
        }
    }
}

/// Ask for a folder (the system's dialog, where one can be created too),
/// starting at `from` or its nearest existing parent.
pub fn pick_folder(from: &str) -> Option<PathBuf> {
    let mut start = PathBuf::from(from.trim());
    while !start.as_os_str().is_empty() && !start.is_dir() {
        start = start.parent().map(PathBuf::from).unwrap_or_default();
    }
    let dialog = rfd::FileDialog::new();
    let dialog = if start.as_os_str().is_empty() { dialog } else { dialog.set_directory(&start) };
    dialog.pick_folder()
}

/// Where the scans of `folder` go, in words: the files' names, the folder
/// (created when missing), and the frame this batch starts at.
fn destination(folder: &str) -> Option<String> {
    let folder = folder.trim().trim_end_matches('/');
    if folder.is_empty() {
        return None;
    }
    let dir = std::path::Path::new(folder);
    let dir = if dir.is_absolute() { dir.to_path_buf() } else { std::env::current_dir().ok()?.join(dir) };
    let name = dir.file_name()?.to_string_lossy().into_owned();
    let mut lines = vec![format!("Scans: {name}-01.tiff, {name}-02.tiff… in {}", dir.display())];
    if !dir.exists() {
        lines.push("The folder is created.".into());
    } else {
        let earlier = escil_roll::scanning::scanned_frames(&dir.join(&name).display().to_string());
        if let Some((last, _)) = earlier.last() {
            lines.push(format!("{} scans there already: this batch starts at frame {}.", earlier.len(), last + 1));
        }
    }
    Some(lines.join("\n"))
}
