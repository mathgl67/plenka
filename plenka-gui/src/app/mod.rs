// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The window: a roll's sheet, its settings and the selected frame's.
//!
//! - this module: the state, opening a roll, the top bar;
//! - [`messages`]: measuring and rendering started, the work's messages
//!   received ([`messages::Work`]);
//! - [`saving`]: saving (automatic, a second after the last change);
//! - [`history`]: undo, redo, and the History menu (the versions kept in
//!   `.plenka/history`);
//! - [`settings_panel`]: the settings ([`settings_panel::Panel`]);
//! - [`recipes`]: the recipes' window; [`signature`]: the signatures' and
//!   their preview;
//! - [`import`]: pictures of other programs brought into a roll;
//! - [`start`], [`new_roll`]: without a roll, the ones opened before; a new
//!   one, a folder dropped on the window;
//! - [`information`]: the Information step (`roll.toml`);
//! - [`keys`]: the keyboard; [`help`]: the "?" menu, the keys' window, the
//!   guide; [`preferences`]: the gear's menu;
//! - [`views`]: the sheet and the frame view; [`zones`]: the masks;
//!   [`retouch`]: the stamp.

mod crop;
mod curve;
mod defects;
mod delete;
mod export;
mod gauges;
mod help;
mod histogram;
mod history;
mod information;
mod keys;
mod known;
mod library;
mod messages;
mod import;
mod new_roll;
pub(crate) mod notice;
mod perf;
mod print;
pub(crate) mod preferences;
mod quit;
mod recipes;
mod reference;
mod protection;
mod renumber;
mod ring;
mod saving;
mod selection;
mod settings_panel;
mod border;
mod borders;
mod by_hand;
mod signature;
mod steps;
mod start;
mod support;
#[cfg(test)]
mod tests;
mod views;
mod retouch;
mod zones;

pub(crate) use delete::discard;
use crate::look;
use crate::i18n::{self, tr};
use crate::keymap;
use crate::question;
use crate::scan::ScanScreen;
use crate::work::{self, Which};
use crate::widgets;
use eframe::egui;
use plenka_roll::convert::{Dirt, Measured, Proxy, RollFrame};
use plenka_roll::curves::CurvePresets;
use plenka_roll::presets::Presets;
use plenka_roll::library::Library;
use plenka_roll::progress::Pass;
use plenka_roll::recipes::Recipes;
use plenka_roll::roll::RollFile;
use plenka_roll::borders::Borders;
use plenka_roll::signatures::Signatures;
use plenka_roll::settings_file::{Layer, Resolved, SettingsFile, FILE_NAME};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use information::Info;
use settings_panel::Target;
use views::FrameView;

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
    /// What the preview covers of the picture.
    span: work::Span,
    error: Option<String>,
    /// How dusty it is: its infrared pass measured, or specks removed by
    /// the last export.
    dirt: Option<Dirt>,
    /// The histogram of its preview (the curve's editor draws its
    /// luminance).
    histogram: Option<histogram::Histogram>,
    /// Its preview's pixels: the values under the pointer, a signature's
    /// automatic color.
    image: Option<egui::ColorImage>,
    /// Where the preview is clipped, once looked for (none: nowhere).
    clips: Option<Option<egui::TextureHandle>>,
    /// Being measured again for a crop, its former measurements kept
    /// meanwhile.
    remeasuring: bool,
    /// Its measuring was stopped: not measured, or measured for older
    /// settings. The next measuring takes it again.
    stopped: bool,
}

impl Frame {
    /// A scan of the roll, not measured yet.
    fn new(number: u32, path: PathBuf) -> Frame {
        Frame { number, path, measured: None, proxy: None, texture: None, shown: 0, orient: work::Orient::default(), span: work::Span::default(), error: None, dirt: None, histogram: None, image: None, clips: None, remeasuring: false, stopped: false }
    }
}

/// The roll's sheet, or scanning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Screen {
    #[default]
    Roll,
    Scan,
}

/// What the roll's screen is for: with the frame view open or not and the tool
/// in hand, the step (`steps::Step`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Task {
    #[default]
    Settings,
    Information,
    Export,
}

/// An export under way or finished.
struct Export {
    cancel: Arc<AtomicBool>,
    /// The scans it was started with, in their order then.
    scans: Vec<PathBuf>,
    pass: Pass,
    at: usize,
    count: usize,
    made: Made,
    done: Option<Result<(), String>>,
}

/// What an export writes: told once it is done.
#[derive(Clone, Debug, Default)]
struct Made {
    files: usize,
    folders: BTreeSet<PathBuf>,
    began: Option<Instant>,
    took: Duration,
}

/// The errors the banner keeps.
const ERRORS_KEPT: usize = 20;

pub struct App {
    dir: Option<PathBuf>,
    path_input: String,
    /// How the variants and the masks count the exposure.
    stops: print::Stops,
    frames: Vec<Frame>,
    /// Whether some frame has an infrared pass.
    infrared: bool,
    settings: SettingsFile,
    resolved: Result<Resolved, String>,
    /// What was saved, and when to save next; undo and redo.
    saving: saving::Saving,
    info: Info,
    /// The user's export recipes, signatures and borders.
    library: Library,
    /// The recipes' window.
    reciping: recipes::Reciping,
    /// The signatures' window and their preview.
    signing: signature::Signing,
    /// The borders' window.
    bordering: borders::Bordering,
    /// The user's presets, and their windows.
    presets: Presets,
    presetting: settings_panel::Presetting,
    /// The user's own curves, and their file (none: not saved).
    curves: CurvePresets,
    curves_path: Option<PathBuf>,
    /// The user's files changed outside plenka.
    by_hand: by_hand::ByHand,
    task: Task,
    screen: Screen,
    scan: ScanScreen,
    /// The measuring and rendering under way, and their results.
    work: messages::Work,
    /// The frames the sheet showed last, rendered first.
    visible: Vec<usize>,
    /// The active frame: shown large, its values in the panel.
    selected: Option<usize>,
    /// The frames selected with it (`selection`), for what is done to
    /// several.
    also: BTreeSet<usize>,
    /// Where Shift and the arrows extended the selection to.
    reach: Option<usize>,
    /// The analysis (`reference`) last copied with a frame's settings, and its
    /// roll: pasted there alone.
    copied_reference: Option<(PathBuf, toml::Value)>,
    /// The frames on the sheet and the filmstrip: all, or not.
    showing: selection::Showing,
    view: FrameView,
    thumb: f32,
    /// The frames in a row of the sheet, as last laid out: how far
    /// Up and Down move.
    columns: usize,
    log: Vec<String>,
    /// The errors not yet dismissed, the latest last: the banner over the
    /// view (also in the report).
    errors: Vec<String>,
    /// The report's window is open: every line of the work.
    report: bool,
    /// The frames asked to be deleted, awaiting the confirmation.
    delete: Vec<usize>,
    /// How the frames are to be renumbered, asked.
    renumbering: Option<renumber::Asking>,
    /// The raw scans' protection, and its window.
    protection: protection::Protection,
    /// The frame the filmstrip last showed selected: it scrolls to a new one.
    strip_shown: Option<usize>,
    /// The rolls opened, the latest first.
    recent: Vec<PathBuf>,
    /// What those rolls said, for the Information step.
    known: known::Known,
    covers: start::Covers,
    /// The new roll asked about; the folder the last one was put in.
    new_roll: Option<new_roll::NewRoll>,
    /// The pictures to import, their window open.
    importing: Option<import::Importing>,
    /// How many times that window was opened: what is sent for an earlier one is
    /// dropped.
    imports: u64,
    rolls_in: Option<PathBuf>,
    export: Option<Export>,
    /// Files beside the export's, asked about before they go to the trash;
    /// and those last seen: when, beside which outputs.
    others: Option<Vec<PathBuf>>,
    others_seen: Option<(Instant, Vec<PathBuf>, Vec<PathBuf>)>,
    /// The settings' state: whose settings, the active one, texts
    /// being typed.
    panel: settings_panel::Panel,
    /// The keyboard and mouse help shown.
    help: bool,
    keys: help::Keys,
    /// The interface's size, percent (kept between runs), and the one the
    /// window's smallest size is for.
    size: u16,
    window_for: u16,
    /// What a key just did, shown a moment over the view.
    toast: Option<(String, Instant)>,
    /// The report for support is being written.
    supporting: bool,
    /// The sheet scrolls to the selected frame (moved by the keys).
    reveal: bool,
    /// The interface's language, if chosen (else the system's).
    lang: Option<i18n::Lang>,
    /// Light, dark, or the system's.
    theme: egui::ThemePreference,
    /// The histogram hidden (F8), kept between runs.
    hide_histogram: bool,
    /// The filmstrip under the frame view hidden (F6), kept between runs.
    hide_filmstrip: bool,
    /// The side panel hidden (F7).
    hide_panel: bool,
    /// A menu or a list was open when the window was last drawn: the keys
    /// are its own (egui knows of those drawn in this pass only, and the
    /// keys are read before).
    popup_open: bool,
    /// A list, a question or a window of its own is in front of the roll:
    /// the keys are not the roll's (`App::keys_in_front`).
    front: bool,
    /// Closing the window, asked while a scan or an export is under way.
    quit: quit::Quit,
    /// What waits for an answer: the changes could not be saved.
    leaving: Option<quit::Leaving>,
    /// A widget had the keyboard when the keys were last read.
    had_focus: bool,
    /// The Information step's first field takes the keyboard when next drawn.
    focus_info: bool,
    /// The Performance window.
    perf: perf::PerfWindow,
    /// The timing statistics not kept in files (kept between runs).
    perf_stats_off: bool,
    /// The graphics card not used for the screen (kept between runs).
    gpu_off: bool,
    /// What the pictures are seen on (F9; kept between runs).
    backdrop: views::Backdrop,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, dir: Option<PathBuf>) -> App {
        let kept: Remembered = cc.storage.and_then(|s| eframe::get_value(s, eframe::APP_KEY)).unwrap_or_default();
        i18n::set(kept.lang.unwrap_or_else(i18n::system));
        look::set(&cc.egui_ctx);
        // Its keys are ours (`Act::InterfaceLarger`), its sizes too.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        cc.egui_ctx.set_theme(kept.theme);
        let (recipes, recipes_path, recipes_log) = user_recipes();
        let (signatures, signatures_path, signatures_log) = user_signatures();
        let (borders, borders_path, borders_log) = user_borders();
        let (presets, presets_path, presets_log) = user_presets();
        let (curves, curves_path, curves_log) = user_curves();
        let mut known = kept.known;
        known.catch_up(&kept.recent);
        let on_disk = by_hand::Known { recipes: recipes.clone(), signatures: signatures.clone(), borders: borders.clone(), presets: presets.clone(), curves: curves.clone() };
        let mut app = App {
            by_hand: by_hand::ByHand::new(on_disk),
            library: Library { recipes, signatures, borders },
            signing: signature::Signing::new(signatures_path),
            bordering: borders::Bordering::new(borders_path),
            presets,
            presetting: settings_panel::Presetting { window: library::Window::new(presets_path), ..Default::default() },
            curves,
            curves_path,
            reciping: recipes::Reciping { window: library::Window::new(recipes_path), ..Default::default() },
            dir: None,
            path_input: String::new(),
            stops: print::Stops::new(kept.stops, kept.stop_step),
            known,
            recent: kept.recent,
            covers: start::Covers::default(),
            new_roll: None,
            importing: None,
            imports: 0,
            rolls_in: kept.rolls_in,
            frames: Vec::new(),
            infrared: false,
            settings: SettingsFile::default(),
            resolved: Err(tr!("no roll").into()),
            saving: saving::Saving::default(),
            info: Info::new(RollFile::open(Path::new("")).expect("an empty roll file")),
            task: Task::default(),
            screen: Screen::default(),
            scan: ScanScreen::new(work::usb_scanner()),
            work: messages::Work::new(&cc.egui_ctx),
            visible: Vec::new(),
            selected: None,
            also: BTreeSet::new(),
            reach: None,
            copied_reference: None,
            showing: Default::default(),
            view: FrameView::default(),
            thumb: kept.thumb.map_or(220.0, |t| t.clamp(views::THUMBS.0, views::THUMBS.1)),
            columns: 1,
            log: Vec::new(),
            errors: Vec::new(),
            report: false,
            delete: Vec::new(),
            renumbering: None,
            protection: protection::Protection::new(kept.whole_frame),
            strip_shown: None,
            export: None,
            others: None,
            others_seen: None,
            panel: settings_panel::Panel::default(),
            help: false,
            keys: help::Keys::default(),
            size: kept.size.filter(|s| preferences::SIZES.contains(s)).unwrap_or(100),
            window_for: 100,
            toast: None,
            supporting: false,
            reveal: false,
            lang: kept.lang,
            theme: kept.theme,
            hide_histogram: kept.hide_histogram,
            hide_filmstrip: kept.hide_filmstrip,
            hide_panel: false,
            popup_open: false,
            front: false,
            quit: quit::Quit::default(),
            leaving: None,
            had_focus: false,
            focus_info: false,
            perf: perf::PerfWindow::default(),
            perf_stats_off: kept.perf_stats_off,
            gpu_off: kept.gpu_off,
            backdrop: kept.backdrop,
        };
        (app.view.crop.overlay, app.view.crop.spiral) = (kept.overlay, kept.spiral % 4);
        perf::start_statistics(!kept.perf_stats_off);
        crate::accel::allow(!kept.gpu_off);
        app.scan.choose(kept.scan);
        app.scan.paces = kept.paces;
        app.log.extend(recipes_log);
        app.log.extend(signatures_log);
        app.log.extend(borders_log);
        app.log.extend(presets_log);
        app.log.extend(curves_log);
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

    /// Open the roll in `dir`: its scans, its settings, and start measuring.
    fn open(&mut self, ctx: &egui::Context, dir: &Path) {
        // The roll open keeps its changes: asked first if it cannot.
        if self.save_fails() {
            self.leaving = Some(quit::Leaving::Open(dir.to_path_buf()));
            return;
        }
        self.open_now(ctx, dir);
    }

    /// [`App::open`], the changes of the roll open saved or given up.
    fn open_now(&mut self, ctx: &egui::Context, dir: &Path) {
        self.save_cover();
        self.resume_renumbering(dir);
        self.work.measure_cancel.store(true, Ordering::Relaxed);
        let scans = plenka_roll::files::roll_scans(dir);
        self.log.push(format!("{}: {} frames", dir.display(), scans.len()));
        self.settings = match SettingsFile::find(None, &dir.join("x")) {
            Ok(file) => file.unwrap_or_default(),
            Err(e) => {
                self.fail(format!("{e:#}; the settings start from the defaults and saving replaces the file"));
                SettingsFile::default()
            }
        };
        self.saving.saved = self.settings.to_toml();
        let info_path = dir.join(plenka_roll::roll::FILE_NAME);
        let file = RollFile::open(&info_path).unwrap_or_else(|e| {
            self.fail(format!("{e:#}; the information starts empty and saving replaces the file"));
            RollFile::open(Path::new("")).expect("an empty roll file")
        });
        self.known.learn(&canonical(dir), &file);
        self.info = Info::new(file);
        (self.saving.dirty_since, self.saving.failed) = (None, None);
        self.saving.undo.clear();
        self.saving.redo.clear();
        self.snapshot(dir, false, "opened");
        self.frames = scans
            .into_iter()
            .map(|(number, path)| Frame::new(number, path))
            .collect();
        self.infrared = self.frames.iter().any(|f| plenka_roll::files::ir_path(&f.path).exists());
        self.work.remeasure = None;
        self.work.recrop = false;
        self.dir = Some(dir.to_path_buf());
        self.scan.set_folder(Some(dir));
        remember(&mut self.recent, dir);
        self.places_changed();
        self.selected = None;
        self.also.clear();
        self.showing = Default::default();
        self.work.stale = None;
        self.work.deferred = false;
        self.panel.texts.clear();
        self.resolve();
        self.other_protection();
        self.measure(ctx, Which::All);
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
        let scans: Vec<(u32, &Path)> = self.frames.iter().map(|f| (f.number, f.path.as_path())).collect();
        plenka_roll::convert::recipe_outputs(&scans, dir, &res.roll, &res.frames, &roll, &self.library).map_err(|e| format!("{e:#}"))
    }

    /// Export the roll, the files it replaces sent to the trash; `part`:
    /// these frames only, as the whole roll's analysis makes them, written over
    /// theirs, the contact sheet left as it is.
    fn start_export(&mut self, ctx: &egui::Context, part: Option<&[usize]>) {
        // The settings and information exported, kept.
        self.save();
        let Some(dir) = self.dir.clone() else { return };
        self.snapshot(&dir, false, "export");
        let cancel = Arc::new(AtomicBool::new(false));
        let mut roll = self.export_args().expect("resolved");
        let mut frames = self.roll_frames();
        if let Some(part) = part {
            (roll.contact_sheet, roll.contact) = (false, None);
            for (i, f) in frames.iter_mut().enumerate() {
                if !part.contains(&i) {
                    f.outputs.clear();
                }
                if let Some(a) = &mut f.args {
                    (a.contact_sheet, a.contact) = (false, None);
                }
            }
        }
        for (i, f) in frames.iter_mut().enumerate() {
            if self.rejected(i) {
                f.outputs.clear();
            }
        }
        let written = frames.iter().filter(|f| !f.outputs.is_empty()).count();
        let paths = || frames.iter().flat_map(|f| &f.outputs).map(|o| &o.path);
        let made = Made {
            files: paths().count() + usize::from(roll.contact_sheet && roll.contact.is_some()),
            folders: paths().filter_map(|p| p.parent()).map(Path::to_path_buf).collect(),
            began: Some(Instant::now()),
            took: Duration::ZERO,
        };
        // Every frame measured for the settings as they are: not again.
        let current = self.work.remeasure.is_none() && self.measuring() == 0 && !self.frames.iter().any(|f| f.stopped);
        let measured: Option<Vec<Arc<Measured>>> = current.then(|| self.frames.iter().map(|f| f.measured.clone()).collect::<Option<Vec<_>>>()).flatten();
        let pass = if measured.is_some() { Pass::Render } else { Pass::Analysis };
        let scans = frames.iter().map(|f| f.input.clone()).collect();
        self.export = Some(Export { cancel: cancel.clone(), scans, pass, at: 0, count: if pass == Pass::Render || part.is_some() { written } else { frames.len() }, made, done: None });
        work::export(frames, measured, roll, part.is_none(), self.to_app(ctx, cancel));
    }

    /// Asks before the files beside the export's go to the trash.
    fn others_window(&mut self, ctx: &egui::Context) {
        let Some(files) = &self.others else { return };
        let dir = self.dir.clone().unwrap_or_default();
        let (title, trash) = match files.len() {
            1 => (tr!("Move 1 file to the trash?").to_string(), tr!("Move it to the trash").to_string()),
            n => (tr!("Move {} files to the trash?", n), tr!("Move the {} files to the trash", n)),
        };
        let body = |ui: &mut egui::Ui| {
            ui.label(tr!("The next export does not write them: they are of an earlier one, or yours."));
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for f in files {
                    ui.monospace(f.strip_prefix(&dir).unwrap_or(f).display().to_string());
                }
            });
        };
        let answer = question::ask(ctx, "other-files", &title, body, &[question::safe(false, tr!("Cancel")), question::danger(true, &trash)], false);
        if let Some(yes) = answer {
            let files = self.others.take().unwrap_or_default();
            if yes {
                match delete::discard(&files) {
                    Ok(()) => self.log.extend(files.iter().map(|f| format!("{}: moved to the trash", f.display()))),
                    Err(e) => self.fail(format!("{}: {e}", files[0].display())),
                }
                self.others_seen = None;
            }
        }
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

    /// The settings changed: resolve them and render again (`frame`: only
    /// that frame's preview changed).
    fn changed(&mut self, frame: Option<usize>) {
        self.changed_in(frame.into());
    }

    /// [`App::changed`], for these frames' previews.
    fn changed_in(&mut self, frames: Which) {
        self.keep_before();
        self.keep_references(&frames);
        self.resolve();
        self.work.waiting = Some(messages::Waiting::now(None));
        frames.added_to(&mut self.work.stale);
    }

    /// The one bar: the roll, undo, what the step's middle needs, and at the
    /// right what the work says.
    fn top_bar(&mut self, ui: &mut egui::Ui) {
        // A room of its own, whatever it says: the picture under the bar does
        // not move with the renders.
        let wide = ui.available_width() >= WIDE_BAR;
        let state = if wide { 330.0 } else { 120.0 };
        let height = selection::bar_height(ui);
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), height), egui::Layout::right_to_left(egui::Align::Min), |ui| {
            ui.allocate_ui_with_layout(egui::vec2(state, height), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.set_min_width(state);
                ui.set_max_width(state);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                self.work_state(ui, wide);
            });
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true), |ui| {
                ui.set_min_height(height);
                self.roll_menu(ui);
                if self.dir.is_none() || self.screen == Screen::Scan {
                    return;
                }
                self.undo_buttons(ui);
                ui.separator();
                match self.selected.filter(|&i| self.view.open && i < self.frames.len()) {
                    Some(i) => self.frame_view_bar(ui, i),
                    None => self.selection_bar(ui),
                }
            });
        });
    }

    /// What the work says, from the right: saved, exported, the measuring and
    /// the renders under way and their Stop; in few words unless `wide`.
    fn work_state(&mut self, ui: &mut egui::Ui, wide: bool) {
        let left = self.measuring();
        let working = self.working();
        if wide || !working {
            self.protection_mark(ui);
            self.save_state(ui);
            self.export_outcome(ui, false);
            ui.add_space(look::GAP);
        }
        if working && ui.button(tr!("Stop")).on_hover_text(tr!("Stop the measuring and the renders under way (Escape)")).clicked() {
            self.stop_work();
        }
        let done = self.frames.len() - left;
        if self.dir.is_some() && left > 0 {
            let long = tr!("measuring: {} of {} frames", done, self.frames.len());
            let text = if wide { long.clone() } else { format!("{done}/{}", self.frames.len()) };
            ui.label(text).on_hover_text(long);
            ui.spinner();
        } else if working {
            if wide {
                ui.label(tr!("rendering"));
            }
            ui.spinner().on_hover_text(tr!("rendering"));
        }
    }

    /// The roll's menu, named by its folder: the folder typed or chosen
    /// (Browse… also creates one), and the rolls opened before.
    fn roll_menu(&mut self, ui: &mut egui::Ui) {
        let typed = PathBuf::from(self.path_input.trim());
        let name = typed.file_name().map(|n| n.to_string_lossy().into_owned());
        let title = name.clone().map_or_else(|| tr!("Open a roll…").to_string(), |n| shortened(&n));
        // Open through clicks inside: the folder is typed in it.
        let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        let hover = if name.is_some() { typed.display().to_string() } else { tr!("Open a roll's folder, or create one for a new roll").to_string() };
        let (resp, _) = egui::containers::menu::MenuButton::new(title).config(config).ui(ui, |ui| {
            ui.set_min_width(420.0);
            ui.horizontal(|ui| {
                let field = ui.add(egui::TextEdit::singleline(&mut self.path_input).desired_width(320.0).hint_text(tr!("the roll's folder")));
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                // A new roll's folder, in one there: the scan creates it.
                let d = PathBuf::from(self.path_input.trim());
                let new = !d.exists() && d.file_name().is_some() && d.parent().is_some_and(|p| p.is_dir());
                let button = ui.button(if new { tr!("New roll") } else { tr!("Open") });
                if button.clicked() || enter {
                    if d.is_dir() || new {
                        self.open(ui.ctx(), &d);
                        if new {
                            self.screen = Screen::Scan;
                        }
                        ui.close();
                    } else {
                        self.fail(format!("{}: not a folder", d.display()));
                    }
                }
            });
            ui.horizontal(|ui| {
                if self.roll_buttons(ui, false) {
                    ui.close();
                }
            });
            if self.dir.is_some() && self.screen == Screen::Roll {
                ui.separator();
                let idle = self.measuring() == 0 && self.export.as_ref().is_none_or(|e| e.done.is_some());
                let recompute = ui.add_enabled(idle, egui::Button::new(tr!("Recompute"))).on_hover_text(tr!("Measure every frame again from the scans on disk (new ones included) and render the roll again"));
                if recompute.clicked() {
                    self.recompute(ui.ctx());
                    ui.close();
                }
                if self.renumber_item(ui) {
                    ui.close();
                }
                if self.protection_item(ui) {
                    ui.close();
                }
                self.history_menu(ui);
            }
            let recent: Vec<PathBuf> = self.recent.iter().filter(|d| d.is_dir()).cloned().collect();
            if !recent.is_empty() {
                ui.separator();
                ui.weak(tr!("Recent"));
                for d in recent {
                    if ui.button(d.display().to_string()).clicked() {
                        self.path_input = d.display().to_string();
                        self.screen = Screen::Roll;
                        self.open(ui.ctx(), &d);
                        ui.close();
                    }
                }
            }
        });
        resp.on_hover_text(hover);
    }

    /// A roll's folder chosen in the system's dialog, and opened.
    pub(super) fn browse(&mut self, ctx: &egui::Context) {
        if let Some(d) = crate::scan::pick_folder(&self.path_input) {
            self.open_folder(ctx, &d);
        }
    }

    /// The place of frame `i` in the roll's analysis; none for a frame that
    /// it was made without (just scanned, or not measured then).
    fn item_of(&self, i: usize) -> Option<usize> {
        self.work.analysis_of.iter().position(|&f| f == i)
    }

    /// An error: in the report, and in the banner until dismissed.
    pub(super) fn fail(&mut self, text: String) {
        self.log.push(text.clone());
        self.errors.push(text);
        if self.errors.len() > ERRORS_KEPT {
            self.errors.remove(0);
        }
    }

    /// The errors not dismissed, over the view: the latest, how many more,
    /// the report, Dismiss.
    fn error_banner(&mut self, ui: &mut egui::Ui) {
        let Some(last) = self.errors.last() else { return };
        let more = self.errors.len() - 1;
        let color = ui.visuals().error_fg_color;
        let mut text = tr!("Error: {}", in_words(last));
        if more == 1 {
            text = format!("{text} ({})", tr!("and 1 more"));
        } else if more > 1 {
            text = format!("{text} ({})", tr!("and {} more", more));
        }
        ui.add_space(look::TIGHT);
        egui::Frame::new().fill(color.gamma_multiply(look::TINT)).stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.7))).corner_radius(look::CORNER).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                notice::mark(ui, color);
                // The buttons at the right, the text wrapped in what is left.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    if ui.button(tr!("Dismiss")).clicked() {
                        self.errors.clear();
                    }
                    if ui.button(tr!("Report")).on_hover_text(tr!("Open the report: every line of the work, the errors among them")).clicked() {
                        self.report = true;
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(text).color(color).strong()).wrap());
                    });
                });
            });
        });
        ui.add_space(look::TIGHT);
    }

    /// The report's title: its lines, and its errors while shown.
    fn report_title(&self) -> String {
        let n = self.log.len();
        match (n, self.errors.len()) {
            (_, 0) if n == 1 => tr!("Report (1 line)").to_string(),
            (_, 0) => tr!("Report ({} lines)", n),
            (1, _) => tr!("Report (1 line, 1 error)").to_string(),
            (_, 1) => tr!("Report ({} lines, 1 error)", n),
            (_, e) => tr!("Report ({} lines, {} errors)", n, e),
        }
    }

    /// The report: every line of the work (frames measured, files
    /// written, errors), in a window opened from the "?" menu or the
    /// error banner.
    fn report_window(&mut self, ctx: &egui::Context) {
        let mut open = self.report;
        egui::Window::new(self.report_title()).id(egui::Id::unique("report")).open(&mut open).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).default_size([640.0, 320.0]).resizable(true).show(ctx, |ui| {
            egui::ScrollArea::both().stick_to_bottom(true).auto_shrink(false).show(ui, |ui| {
                for l in &self.log {
                    ui.monospace(l);
                }
            });
        });
        self.report &= open;
    }
}

/// The texts of the interface's tables (not `tr!` literals), to translate.
#[cfg(test)]
pub(crate) fn texts() -> Vec<&'static str> {
    let mut v = settings_panel::texts();
    v.extend(crate::keymap::texts());
    v.extend(ring::texts());
    v.extend(information::texts());
    v.extend(border::texts());
    v.extend(signature::texts());
    v.extend(crate::scan::texts());
    v.extend(plenka_filmscan::upright::Refused::ALL.map(|r| r.text()));
    v.extend(plenka_roll::roll::FIELDS.iter().map(|f| f.title()));
    v
}

/// Frames whose focus score is under this share of the roll's median are
/// marked soft.
const SOFT: f32 = 0.7;

impl App {
    /// The median of the frames' focus scores, from 3 frames measured.
    fn focus_median(&self) -> Option<f32> {
        let mut all: Vec<f32> = self.frames.iter().filter_map(|f| f.measured.as_ref()?.focus).collect();
        if all.len() < 3 {
            return None;
        }
        all.sort_by(f32::total_cmp);
        Some(all[all.len() / 2]).filter(|m| *m > 0.0)
    }

    /// Frame `i`'s focus score and its share of `median`.
    fn focus_of(&self, i: usize, median: Option<f32>) -> Option<(f32, f32)> {
        let own = self.frames[i].measured.as_ref()?.focus?;
        Some((own, own / median?))
    }
}

/// A focus score and its share of the roll's median, in words.
fn focus_text((score, share): (f32, f32)) -> String {
    tr!("focus {}: {}% of the roll's median", format!("{score:.4}"), format!("{:.0}", share * 100.0))
}

/// How dusty a frame is, in words.
fn dust(d: Dirt) -> String {
    match d {
        Dirt::Infrared(p) => tr!("{}% of the frame defective in infrared", format!("{p:.2}")),
        Dirt::Specks(n) => tr!("{} dust specks per cm²", format!("{n:.1}")),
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

/// The user's signatures and their file; the tests have none, and save
/// none. A line for the report if the file does not read.
fn user_signatures() -> (Signatures, Option<PathBuf>, Option<String>) {
    if cfg!(test) {
        return (Signatures::default(), None, None);
    }
    match plenka_roll::signatures::user_path().and_then(|p| Signatures::load(&p).map(|s| (s, p))) {
        Ok((s, p)) => (s, Some(p), None),
        Err(e) => (Signatures::default(), None, Some(format!("{e:#}; your signatures are not used, and the file is left as it is"))),
    }
}

/// The user's borders and their file; the tests have those plenka comes
/// with, and save none. A line for the report if the file does not read.
fn user_borders() -> (Borders, Option<PathBuf>, Option<String>) {
    if cfg!(test) {
        return (Borders::default(), None, None);
    }
    match plenka_roll::borders::user_path().and_then(|p| Borders::load(&p).map(|b| (b, p))) {
        Ok((b, p)) => (b, Some(p), None),
        Err(e) => (Borders::default(), None, Some(format!("{e:#}; the borders plenka comes with are used, and the file is left as it is"))),
    }
}

/// The user's presets and their file; the tests have those plenka comes
/// with, and save none. A line for the report if the file does not read.
fn user_presets() -> (Presets, Option<PathBuf>, Option<String>) {
    if cfg!(test) {
        return (Presets::default(), None, None);
    }
    match plenka_roll::presets::user_path().and_then(|p| Presets::load(&p).map(|b| (b, p))) {
        Ok((b, p)) => (b, Some(p), None),
        Err(e) => (Presets::default(), None, Some(format!("{e:#}; the presets plenka comes with are used, and the file is left as it is"))),
    }
}

/// The user's own curves and their file; the tests have none, and save
/// none. A line for the report if the file does not read.
fn user_curves() -> (CurvePresets, Option<PathBuf>, Option<String>) {
    if cfg!(test) {
        return (CurvePresets::default(), None, None);
    }
    match plenka_roll::curves::user_path().and_then(|p| CurvePresets::load(&p).map(|c| (c, p))) {
        Ok((c, p)) => (c, Some(p), None),
        Err(e) => (CurvePresets::default(), None, Some(format!("{e:#}; your curves are not shown, and the file is left as it is"))),
    }
}

/// What the interface keeps between runs.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Remembered {
    /// The rolls opened, the latest first.
    recent: Vec<PathBuf>,
    /// The folder the last new roll was put in.
    rolls_in: Option<PathBuf>,
    /// How long the scans took.
    paces: crate::scan::Paces,
    /// The cameras, lenses, films… of the rolls opened.
    known: known::Known,
    scan: crate::scan::Choices,
    /// The interface's language, if chosen.
    lang: Option<i18n::Lang>,
    theme: egui::ThemePreference,
    /// The histogram hidden (F8).
    hide_histogram: bool,
    /// The filmstrip hidden (F6).
    hide_filmstrip: bool,
    /// The timing statistics not kept in files.
    perf_stats_off: bool,
    /// The graphics card not used.
    gpu_off: bool,
    /// What the pictures are seen on.
    backdrop: views::Backdrop,
    /// The crop's guide, and how its spiral is turned.
    overlay: crop::Overlay,
    spiral: u8,
    /// The interface's size, percent.
    size: Option<u16>,
    /// The sheet's frames, points. (The side panel's width and
    /// the groups folded are kept by egui, with its windows.)
    thumb: Option<f32>,
    /// The scans protected with enough parity for a whole frame.
    whole_frame: bool,
    /// The variants and the masks count in stops under the enlarger; the
    /// step, in twelfths.
    stops: bool,
    stop_step: Option<u8>,
}

/// The window's width from which the work says all it has to in the bar,
/// points.
const WIDE_BAR: f32 = 1250.0;

/// The side panel's width, narrowest and widest, points.
const PANEL: std::ops::RangeInclusive<f32> = 300.0..=420.0;

/// How many rolls [`Remembered::recent`] keeps.
const RECENT: usize = 10;

/// A roll's name for the bar: its beginning and its end, if it is long.
fn shortened(name: &str) -> String {
    let all: Vec<char> = name.chars().collect();
    if all.len() <= NAME {
        return name.to_string();
    }
    let end = NAME / 3;
    all[..NAME - end - 1].iter().chain(&['…']).chain(&all[all.len() - end..]).collect()
}

/// How many letters of a roll's name the bar shows.
const NAME: usize = 24;

/// `dir` first in `recent`, once.
fn remember(recent: &mut Vec<PathBuf>, dir: &Path) {
    let dir = canonical(dir);
    recent.retain(|d| *d != dir);
    recent.insert(0, dir);
    recent.truncate(RECENT);
}

/// `dir`, one path for each folder.
fn canonical(dir: &Path) -> PathBuf {
    dir.canonicalize().map(plain).unwrap_or_else(|_| dir.to_path_buf())
}

/// A canonical path as people write it: on Windows, without the `\\?\`
/// that `canonicalize` puts before a drive (a network path keeps it).
fn plain(path: PathBuf) -> PathBuf {
    let drive = path.to_str().and_then(|t| t.strip_prefix(r"\\?\")).filter(|rest| cfg!(windows) && rest.as_bytes().get(1) == Some(&b':')).map(PathBuf::from);
    drive.unwrap_or(path)
}

/// A slider that changes its value only when the user moves it: egui's
/// default also rounds it to the step and the range when drawn, which
/// would write a setting nobody set.
fn slider(v: &mut f32, range: std::ops::RangeInclusive<f32>) -> egui::Slider<'_> {
    egui::Slider::new(v, range).clamping(egui::SliderClamping::Edits)
}

/// `v` to 3 decimals, for a tidy file.
fn round(v: f32) -> f64 {
    round_to(v, 3)
}

/// `v` to `places` decimals.
fn round_to(v: f32, places: usize) -> f64 {
    let k = 10f64.powi(places as i32);
    (v as f64 * k).round() / k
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
        self.save_cover();
        eframe::set_value(storage, eframe::APP_KEY, &Remembered { recent: self.recent.clone(), rolls_in: self.rolls_in.clone(), paces: self.scan.paces.clone(), known: self.known.clone(), scan: self.scan.choices(), lang: self.lang, theme: self.theme, hide_histogram: self.hide_histogram, hide_filmstrip: self.hide_filmstrip, perf_stats_off: self.perf_stats_off, gpu_off: self.gpu_off, backdrop: self.backdrop, overlay: self.view.crop.overlay, spiral: self.view.crop.spiral, size: Some(self.size), thumb: Some(self.thumb), whole_frame: self.protection.whole_frame, stops: self.stops.on, stop_step: Some(self.stops.step) });
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.follow_size(&ctx);
        self.receive(&ctx);
        if !ctx.input(|i| i.pointer.any_down())
            && let Some(only) = self.work.remeasure.take()
        {
            let recrop = std::mem::take(&mut self.work.recrop);
            self.measure_again(&ctx, only, recrop);
        }
        self.autosave(&ctx);
        self.come_back(&ctx);
        self.keys_in_front(&ctx);
        self.undo_keys(&ctx);
        self.follow_target();
        // A roll left without a recipe ticked: only while it is seen.
        self.panel.no_recipe &= self.task == Task::Export && !self.hide_panel && self.screen == Screen::Roll;
        self.shortcuts(&ctx);
        self.follow_showing();
        self.follow_target();
        self.render_stale(&ctx);
        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        if !self.errors.is_empty() {
            egui::Panel::top("errors").show(ui, |ui| self.error_banner(ui));
        }
        self.help_window(&ctx);
        self.recipes_window(&ctx);
        self.signatures_window(&ctx);
        self.borders_window(&ctx);
        self.presets_window(&ctx);
        self.preset_draft_window(&ctx);
        self.report_window(&ctx);
        self.perf_window(&ctx);
        self.delete_window(&ctx);
        self.renumber_window(&ctx);
        self.protection_window(&ctx);
        self.others_window(&ctx);
        self.by_hand_window(&ctx);
        self.quit_window(&ctx);
        self.leaving_window(&ctx);
        self.new_roll_window(&ctx);
        self.import_window(&ctx);
        self.dropped(&ctx);
        egui::Panel::left("column").resizable(false).exact_size(steps::COLUMN).frame(egui::Frame::side_top_panel(&ctx.global_style()).inner_margin(4)).show(ui, |ui| self.column(ui));
        let foot = egui::Frame::new().inner_margin(egui::Margin { top: 6, bottom: 6, ..Default::default() });
        if self.screen == Screen::Scan {
            if let Some(p) = self.scan.last_taken().and_then(|p| self.frames.iter().find(|f| f.path == p)).and_then(|f| f.texture.clone()) {
                self.scan.show_taken(p);
            }
            egui::Panel::right("scan").default_size(320.0).show(ui, |ui| {
                self.step_header(ui);
                if self.scan.has_foot() {
                    egui::Panel::bottom("scan-foot").resizable(false).frame(foot).show(ui, |ui| self.scan.foot(ui, &self.work.tx));
                }
                egui::ScrollArea::vertical().show(ui, |ui| self.scan.controls(ui, &self.work.tx));
            });
            if std::mem::take(&mut self.scan.camera.begin) {
                self.start_watch(&ctx);
            }
            egui::CentralPanel::default().show(ui, |ui| {
                if self.dir.is_none() { self.no_roll(ui) } else { self.scan.preview_ui(ui) }
                self.show_toast(ui);
            });
            self.popup_open = ctx.any_popup_open();
            widgets::focus_ring(&ctx);
            return;
        }
        // About frames, not the roll: the panel tinted with the accent, seen
        // from the corner of the eye.
        let mut panel = egui::Frame::side_top_panel(&ctx.global_style());
        if self.about_frames() {
            panel = panel.fill(look::tinted(&ctx.global_style().visuals));
        }
        if !self.hide_panel && self.dir.is_some() {
            egui::Panel::right("settings").default_size(376.0).size_range(PANEL).frame(panel).show(ui, |ui| {
                self.step_header(ui);
                ui.add_space(look::TIGHT);
                let settings = self.task == Task::Settings;
                if settings && !self.hide_histogram {
                    self.histogram_view(ui);
                    ui.add_space(look::GAP);
                }
                let cropping = self.cropping() && self.resolved.is_ok();
                if settings && self.resolved.is_ok() && !self.on_frame_alone() {
                    egui::Panel::bottom("setting-help").resizable(false).frame(foot).show(ui, |ui| self.setting_help(ui));
                } else if self.task == Task::Export {
                    // Always in sight, however long what is over it.
                    egui::Panel::bottom("export-foot").resizable(false).frame(foot).show(ui, |ui| self.export_button(ui));
                }
                let out = egui::ScrollArea::vertical().show(ui, |ui| match self.task {
                    // Settings that do not read: said by their panel.
                    Task::Settings if self.masking() && self.resolved.is_ok() => self.zones_panel(ui),
                    Task::Settings if self.retouching() && self.resolved.is_ok() => self.retouch_panel(ui),
                    Task::Settings if self.printing() && self.resolved.is_ok() => self.print_panel(ui),
                    Task::Settings => match self.selected.filter(|_| cropping) {
                        Some(i) => self.crop_panel(ui, i),
                        None => self.settings_panel(ui),
                    },
                    Task::Information => self.information_panel(ui),
                    Task::Export => self.export_panel(ui),
                });
                if out.state.clamped_offset().y != self.panel.offset {
                    (self.panel.offset, self.panel.scrolled) = (out.state.clamped_offset().y, Some(Instant::now()));
                }
            });
        }
        self.request_detail(&ctx);
        if self.view.open && self.selected.is_some() && !self.hide_filmstrip {
            egui::Panel::bottom("filmstrip").resizable(false).show(ui, |ui| self.filmstrip(ui));
        }
        // The theme's background: the pictures' own (`Backdrop`) is only
        // a mat around each, its cell on the sheet and the filmstrip.
        egui::CentralPanel::default().show(ui, |ui| {
            if self.view.open {
                self.frame_view(ui)
            } else {
                self.light_table(ui)
            }
            self.show_toast(ui);
        });
        self.popup_open = ctx.any_popup_open();
        widgets::focus_ring(&ctx);
    }
}

/// An error's line in the interface's language, where it is one of those
/// often met: what it is about, then why. The report keeps the line as it is.
pub(crate) fn in_words(line: &str) -> String {
    if let Some((n, why)) = line.strip_prefix("frame ").and_then(|l| l.split_once(": ")).filter(|(n, _)| n.parse::<u32>().is_ok()) {
        return format!("{}: {}", tr!("frame {}", n), in_words(why));
    }
    for (what, said) in [("export: ", tr!("export")), ("scan: ", tr!("scan")), ("history: ", tr!("history"))] {
        if let Some(why) = line.strip_prefix(what) {
            return format!("{said}: {}", in_words(why));
        }
    }
    if let Some(why) = line.strip_prefix("not saved: the file there does not read, it is left as it is: ") {
        return tr!("not saved: the file there does not read, it is left as it is: {}", why);
    }
    if let Some((need, free, folder)) = line.strip_prefix("not enough room on the disk: about ").and_then(|l| l.split_once(" needed, ")).and_then(|(need, l)| l.split_once(" free in ").map(|(free, folder)| (need, free, folder))) {
        return tr!("not enough room on the disk: about {} needed, {} free in {}", need, free, folder);
    }
    let causes = [
        ("not saved: the file was changed since plenka read it", tr!("not saved: the file was changed since plenka read it")),
        ("not a little-endian TIFF", tr!("not a TIFF file plenka reads")),
        ("truncated pixel data", tr!("the file is cut short")),
        ("truncated", tr!("the file is cut short")),
        ("not a folder", tr!("not a folder")),
        ("neither a JPEG nor a TIFF", tr!("neither a JPEG nor a TIFF")),
        ("a JPEG cut short", tr!("the file is cut short")),
        ("a CMYK JPEG, for a press: save it as RGB first", tr!("a CMYK JPEG, for a press: save it as RGB first")),
        ("a big-endian TIFF: save it again as an ordinary (Intel) one", tr!("a big-endian TIFF: save it again as an ordinary (Intel) one")),
        ("its name makes it a scan of this roll already; put the originals in a folder of their own", tr!("its name makes it a scan of this roll already; put the originals in a folder of their own")),
        ("a color picture, and the roll's scans are gray: import it into another folder", tr!("a color picture, and the roll's scans are gray: import it into another roll")),
        ("No such file or directory (os error 2)", tr!("no such file or folder")),
        ("Permission denied (os error 13)", tr!("no right to read or write there")),
        ("No space left on device (os error 28)", tr!("the disk is full")),
    ];
    for (cause, said) in causes {
        if let Some(what) = line.strip_suffix(cause) {
            return format!("{what}{said}");
        }
    }
    line.to_string()
}

/// Where the screen's slow filters run, in words.
pub(crate) fn gpu_state_text(state: &crate::accel::State) -> String {
    use crate::accel::State;
    match state {
        State::NotBuilt => tr!("Built without graphics acceleration: the processor works").to_string(),
        State::OffByEnvironment => tr!("Turned off by PLENKA_GPU: the processor works").to_string(),
        State::Off => tr!("The processor works").to_string(),
        State::Looking => tr!("Looking for a graphics card…").to_string(),
        State::NoneFound => tr!("No usable graphics card: the processor works").to_string(),
        State::On(name, runs) if runs.is_empty() => tr!("{}: not faster than the processor here, which works", name),
        State::On(name, runs) => {
            let filters: Vec<String> = runs
                .iter()
                .map(|f| match *f {
                    "guided" => tr!("grain").to_string(),
                    "blur" => tr!("sharpening").to_string(),
                    _ => tr!("deblur").to_string(),
                })
                .collect();
            tr!("In use: {} ({})", name, filters.join(", "))
        }
    }
}
