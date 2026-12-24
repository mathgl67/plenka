// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The window: a roll's light table, its settings and the selected frame's.
//!
//! - this module: the state, opening a roll, the top bar;
//! - [`messages`]: measuring and rendering started, the work's messages
//!   received ([`messages::Work`]);
//! - [`saving`]: saving (automatic, a second after the last change);
//! - [`history`]: undo, redo, and the History menu (the versions kept in
//!   `.plenka/history`);
//! - [`settings_panel`]: the Settings tab ([`settings_panel::Panel`]);
//! - [`recipes`]: the recipes' window; [`signature`]: the signatures' and
//!   their preview;
//! - [`information`]: the Information tab (`roll.toml`);
//! - [`keys`]: the keyboard;
//! - [`views`]: the light table and the frame view; [`zones`]: the masks;
//!   [`retouch`]: the stamp.

mod crop;
mod curve;
mod delete;
mod export;
mod histogram;
mod history;
mod information;
mod keys;
mod messages;
pub(crate) mod notice;
mod perf;
mod quit;
mod recipes;
mod ring;
mod saving;
mod selection;
mod settings_panel;
mod signature;
mod support;
#[cfg(test)]
mod tests;
mod views;
mod retouch;
mod zones;

pub(crate) use delete::discard;
use crate::i18n::{self, tr};
use crate::keymap::{self, Act};
use crate::scan::ScanScreen;
use crate::work::{self, Which};
use crate::widgets;
use eframe::egui;
use plenka_roll::convert::{Dirt, Measured, Proxy, RollFrame};
use plenka_roll::curves::CurvePresets;
use plenka_roll::progress::Pass;
use plenka_roll::recipes::Recipes;
use plenka_roll::roll::RollFile;
use plenka_roll::signatures::Signatures;
use plenka_roll::settings_file::{Layer, Resolved, SettingsFile, FILE_NAME};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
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
    /// Its preview in gray (size, values): a signature's automatic color.
    light: Option<([usize; 2], Vec<f32>)>,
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
        Frame { number, path, measured: None, proxy: None, texture: None, shown: 0, orient: work::Orient::default(), span: work::Span::default(), error: None, dirt: None, histogram: None, light: None, remeasuring: false, stopped: false }
    }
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
    done: Option<Result<(), String>>,
}

/// The errors the banner keeps.
const ERRORS_KEPT: usize = 20;

pub struct App {
    dir: Option<PathBuf>,
    path_input: String,
    frames: Vec<Frame>,
    /// Whether some frame has an infrared pass.
    infrared: bool,
    settings: SettingsFile,
    resolved: Result<Resolved, String>,
    /// What was saved, and when to save next; undo and redo.
    saving: saving::Saving,
    info: Info,
    /// The user's export recipes.
    recipes: Recipes,
    recipes_window: recipes::RecipesWindow,
    /// The user's signatures, their window and their preview.
    signatures: Signatures,
    signing: signature::Signing,
    /// The user's own curves, and their file (none: not saved).
    curves: CurvePresets,
    curves_path: Option<PathBuf>,
    tab: Tab,
    screen: Screen,
    scan: ScanScreen,
    /// The measuring and rendering under way, and their results.
    work: messages::Work,
    /// The frames the light table showed last, rendered first.
    visible: Vec<usize>,
    /// The active frame: shown large, its values in the panel.
    selected: Option<usize>,
    /// The frames selected with it (`selection`), for what is done to
    /// several.
    also: BTreeSet<usize>,
    /// Where Shift and the arrows extended the selection to.
    reach: Option<usize>,
    view: FrameView,
    thumb: f32,
    /// The frames in a row of the light table, as last laid out: how far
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
    /// The frame the filmstrip last showed selected: it scrolls to a new one.
    strip_shown: Option<usize>,
    /// The rolls opened, the latest first.
    recent: Vec<PathBuf>,
    export: Option<Export>,
    /// The export folders that already hold files, asked about before an
    /// export empties them.
    replace: Option<Vec<(PathBuf, usize)>>,
    /// The Export tab exports the selected frames only.
    export_part: bool,
    /// The Settings tab's state: whose settings, the active one, texts
    /// being typed.
    panel: settings_panel::Panel,
    /// The keyboard and mouse help shown.
    help: bool,
    /// What a key just did, shown a moment over the view.
    toast: Option<(String, Instant)>,
    /// The report for support is being written.
    supporting: bool,
    /// The light table scrolls to the selected frame (moved by the keys).
    reveal: bool,
    /// The interface's language, if chosen (else the system's).
    lang: Option<i18n::Lang>,
    /// Light, dark, or the system's.
    theme: egui::ThemePreference,
    /// The histogram hidden (H), kept between runs.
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
    /// A widget had the keyboard when the keys were last read.
    had_focus: bool,
    /// The Information tab's first field takes the keyboard when next drawn.
    focus_info: bool,
    /// The Performance window.
    perf: perf::PerfWindow,
    /// The timing statistics not kept in files (kept between runs).
    perf_stats_off: bool,
    /// The graphics card not used for the screen (kept between runs).
    gpu_off: bool,
    /// What the pictures are seen on (J; kept between runs).
    backdrop: views::Backdrop,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, dir: Option<PathBuf>) -> App {
        let kept: Remembered = cc.storage.and_then(|s| eframe::get_value(s, eframe::APP_KEY)).unwrap_or_default();
        i18n::set(kept.lang.unwrap_or_else(i18n::system));
        style(&cc.egui_ctx);
        cc.egui_ctx.set_theme(kept.theme);
        let (recipes, recipes_path, recipes_log) = user_recipes();
        let (signatures, signatures_path, signatures_log) = user_signatures();
        let (curves, curves_path, curves_log) = user_curves();
        let mut app = App {
            recipes,
            signatures,
            signing: signature::Signing::new(signatures_path),
            curves,
            curves_path,
            recipes_window: recipes::RecipesWindow { path: recipes_path, open: false, shown: 0, error: None, typing: None, fresh: Vec::new(), gone: None },
            dir: None,
            path_input: String::new(),
            recent: kept.recent,
            frames: Vec::new(),
            infrared: false,
            settings: SettingsFile::default(),
            resolved: Err(tr!("no roll").into()),
            saving: saving::Saving::default(),
            info: Info::new(RollFile::open(Path::new("")).expect("an empty roll file")),
            tab: Tab::default(),
            screen: Screen::default(),
            scan: ScanScreen::new(work::usb_scanner()),
            work: messages::Work::new(&cc.egui_ctx),
            visible: Vec::new(),
            selected: None,
            also: BTreeSet::new(),
            reach: None,
            view: FrameView::default(),
            thumb: 220.0,
            columns: 1,
            log: Vec::new(),
            errors: Vec::new(),
            report: false,
            delete: Vec::new(),
            strip_shown: None,
            export: None,
            replace: None,
            export_part: false,
            panel: settings_panel::Panel::default(),
            help: false,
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
        app.log.extend(recipes_log);
        app.log.extend(signatures_log);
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
        // The roll open keeps its changes.
        self.save();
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
        self.export_part = false;
        self.work.stale = None;
        self.work.deferred = false;
        self.panel.texts.clear();
        self.resolve();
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
        let chosen = self.recipes.chosen(&res.roll.export).map_err(|e| format!("{e:#}"))?;
        let scans: Vec<(u32, &Path)> = self.frames.iter().map(|f| (f.number, f.path.as_path())).collect();
        plenka_roll::convert::recipe_outputs(&scans, dir, &chosen, &res.roll, &res.frames, &roll, &self.signatures).map_err(|e| format!("{e:#}"))
    }

    /// The folders of the roll's recipes that already hold files.
    fn export_folders(&self) -> Vec<PathBuf> {
        let (Ok(res), Some(dir)) = (&self.resolved, &self.dir) else { return Vec::new() };
        let chosen = self.recipes.chosen(&res.roll.export).unwrap_or_default();
        plenka_roll::convert::export_folders(dir, &chosen)
    }

    /// Export the roll, after emptying the folders `clear`; `part`: these
    /// frames only, as the whole roll's analysis makes them, the contact
    /// sheet left as it is.
    fn start_export(&mut self, ctx: &egui::Context, clear: Vec<PathBuf>, part: Option<&[usize]>) {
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
        // Every frame measured for the settings as they are: not again.
        let current = self.work.remeasure.is_none() && self.measuring() == 0 && !self.frames.iter().any(|f| f.stopped);
        let measured: Option<Vec<Arc<Measured>>> = current.then(|| self.frames.iter().map(|f| f.measured.clone()).collect::<Option<Vec<_>>>()).flatten();
        let pass = if measured.is_some() { Pass::Render } else { Pass::Analysis };
        let scans = frames.iter().map(|f| f.input.clone()).collect();
        self.export = Some(Export { cancel: cancel.clone(), scans, pass, at: 0, count: part.map_or(frames.len(), <[usize]>::len), done: None });
        work::export(frames, measured, roll, clear, dir, self.to_app(ctx, cancel));
    }

    /// Asks before an export empties folders that hold files.
    fn replace_window(&mut self, ctx: &egui::Context) {
        let Some(folders) = &self.replace else { return };
        let dir = self.dir.clone().unwrap_or_default();
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique("replace-export")).show(ctx, |ui| {
            ui.heading(tr!("Replace the export?"));
            ui.label(tr!("These folders already hold files. They go to the trash, all they hold with them, then the positives are written again:"));
            for (f, n) in folders {
                let name = f.strip_prefix(&dir).unwrap_or(f).display();
                ui.monospace(if *n == 1 { tr!("{}: 1 file", name) } else { tr!("{}: {} files", name, n) });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr!("Move to trash and export")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr!("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
        }
        if let Some(yes) = answer {
            let folders = self.replace.take().unwrap_or_default().into_iter().map(|f| f.0).collect();
            if yes {
                self.start_export(ctx, folders, None);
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
        self.resolve();
        self.work.waiting = Some(messages::Waiting::now(None));
        frames.added_to(&mut self.work.stale);
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let screens = [widgets::Segment::new(Screen::Roll, tr!("Roll")), widgets::Segment::new(Screen::Scan, tr!("Scan")).hover(tr!("Scan into the roll open"))];
            widgets::segmented(ui, &mut self.screen, &screens, false);
            ui.separator();
            self.roll_menu(ui);
            let roll = self.screen == Screen::Roll;
            let left = self.measuring();
            let exporting = self.export.as_ref().is_some_and(|e| e.done.is_none());
            if roll {
                ui.separator();
                let idle = self.dir.is_some() && left == 0 && !exporting;
                if ui
                    .add_enabled(idle, egui::Button::new(tr!("Recompute")))
                    .on_hover_text(tr!("Measure every frame again from the scans on disk (new ones included) and render the roll again"))
                    .clicked()
                {
                    self.recompute(ui.ctx());
                }
                self.history_menu(ui);
            }
            self.help_menu(ui);
            if roll || exporting {
                ui.separator();
                self.export_button(ui, false);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // In a narrow window, what the keys do too gives way to
                // what the work says.
                let status = if self.working() || self.scan.busy() { 330.0 } else { 110.0 };
                let room = ui.available_width() - status;
                self.theme_toggle(ui);
                // What the pictures are seen on.
                if roll && self.dir.is_some() && room > 110.0 {
                    ui.separator();
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        views::backdrop_choice(ui, &mut self.backdrop);
                    });
                }
                // The frames' size: the light table's only.
                if roll && !self.view.open && self.dir.is_some() && room > 280.0 {
                    let size = ui.add(egui::Slider::new(&mut self.thumb, views::THUMBS.0..=views::THUMBS.1).show_value(false)).on_hover_text(tr!("The frames' size on the light table (+ -, Ctrl+wheel)"));
                    let label = ui.label(tr!("Size"));
                    size.labelled_by(label.id);
                }
                // What comes and goes, on the right: the buttons and menus
                // on the left stay where they are (an open menu with them).
                ui.separator();
                self.save_state(ui);
                ui.add_space(8.0);
                if self.working() && ui.button(tr!("Stop")).on_hover_text(tr!("Stop the measuring and the renders under way (Escape)")).clicked() {
                    self.stop_work();
                }
                if self.dir.is_some() && left > 0 {
                    ui.label(tr!("measuring: {} of {} frames", self.frames.len() - left, self.frames.len()));
                    ui.spinner();
                } else if self.busy() {
                    ui.label(tr!("rendering"));
                    ui.spinner();
                }
                if roll && self.scan.busy() {
                    ui.separator();
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let ctx = ui.ctx().clone();
                        self.scan.progress(ui, &self.work.tx, &ctx);
                    });
                }
            });
        });
    }

    /// The roll's menu, named by its folder: the folder typed or chosen
    /// (Browse… also creates one), and the rolls opened before.
    fn roll_menu(&mut self, ui: &mut egui::Ui) {
        let typed = PathBuf::from(self.path_input.trim());
        let name = typed.file_name().map(|n| n.to_string_lossy().into_owned());
        let title = name.clone().unwrap_or_else(|| tr!("Open a roll…").to_string());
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
            if ui.button(tr!("Browse…")).on_hover_text(tr!("Open a roll's folder, or create one for a new roll")).clicked() {
                self.browse(ui.ctx());
                ui.close();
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
            self.path_input = d.display().to_string();
            self.open(ctx, &d);
        }
    }

    /// No roll open: what to do, a button for it, the rolls opened before.
    fn no_roll(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.35).max(20.0));
            ui.heading(tr!("No roll open"));
            ui.label(tr!("A roll is a folder: open one already scanned, or create one to scan into."));
            ui.add_space(8.0);
            let mut chosen = None;
            if widgets::primary_button(ui, true, tr!("Open or create a roll…"), false).clicked() {
                chosen = crate::scan::pick_folder(&self.path_input);
            }
            let recent: Vec<PathBuf> = self.recent.iter().filter(|d| d.is_dir()).take(5).cloned().collect();
            if !recent.is_empty() {
                ui.add_space(12.0);
                ui.weak(tr!("Recent"));
                for d in recent {
                    if ui.button(d.display().to_string()).clicked() {
                        self.screen = Screen::Roll;
                        chosen = Some(d);
                    }
                }
            }
            if let Some(d) = chosen {
                self.path_input = d.display().to_string();
                self.open(ui.ctx(), &d);
            }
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
            let mut report = egui::RichText::new(self.report_title());
            if !self.errors.is_empty() {
                report = report.color(ui.visuals().error_fg_color);
            }
            if ui.button(report).on_hover_text(tr!("Every line of the work: frames measured, dusty frames, files written, errors")).clicked() {
                self.report = true;
                ui.close();
            }
            let idle = !self.supporting && !self.scan.busy();
            let hover = if idle { tr!("One file to send to have your scanner supported, or a problem understood: the version, what the scanner answers, the errors; no picture. Nothing is sent by itself") } else { tr!("The scanner is busy: wait for the end of the work") };
            if ui.add_enabled(idle, egui::Button::new(tr!("Report for support…"))).on_hover_text(hover).on_disabled_hover_text(hover).clicked() {
                ui.close();
                if let Some(path) = support::pick() {
                    self.write_support(ui.ctx(), path, plenka_roll::support::report);
                }
            }
            if ui.add(egui::Button::new(tr!("Performance")).shortcut_text(keymap::keys_of(Act::Performance))).on_hover_text(tr!("How long the work takes: the jobs under way, each stage's times")).clicked() {
                self.perf.open = !self.perf.open;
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
            self.gpu_choice(ui);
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

    /// Graphics acceleration: Auto or Off, and where the work runs.
    fn gpu_choice(&mut self, ui: &mut egui::Ui) {
        use crate::accel::State;
        let state = crate::accel::state();
        ui.label(tr!("Graphics acceleration"));
        let fixed = matches!(state, State::NotBuilt | State::OffByEnvironment);
        for (off, name) in [(false, tr!("Auto")), (true, tr!("Off"))] {
            let hover = if off { tr!("The processor does all the work") } else { tr!("The frame view's slow filters (deblur, grain, sharpening) on the graphics card, if there is one; the export stays on the processor") };
            if ui.add_enabled(!fixed, egui::RadioButton::new(self.gpu_off == off, name)).on_hover_text(hover).clicked() {
                self.gpu_off = off;
                crate::accel::allow(!off);
            }
        }
        ui.weak(gpu_state_text(&state));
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

    /// The place of frame `i` among the measured frames (the analysis').
    fn item_of(&self, i: usize) -> usize {
        self.frames[..i].iter().filter(|f| f.measured.is_some()).count()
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
        let mut text = tr!("Error: {}", last);
        if more == 1 {
            text = format!("{text} ({})", tr!("and 1 more"));
        } else if more > 1 {
            text = format!("{text} ({})", tr!("and {} more", more));
        }
        ui.add_space(4.0);
        egui::Frame::new().fill(color.gamma_multiply(0.14)).stroke(egui::Stroke::new(1.0, color.gamma_multiply(0.7))).corner_radius(4.0).inner_margin(egui::Margin::symmetric(8, 6)).show(ui, |ui| {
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
        ui.add_space(4.0);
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
    v.extend(signature::texts());
    v.extend(crate::scan::texts());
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
    scan: crate::scan::Choices,
    /// The interface's language, if chosen.
    lang: Option<i18n::Lang>,
    theme: egui::ThemePreference,
    /// The histogram hidden (H).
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
}

/// plenka's accent in both themes: the safelight amber of its logo.
fn style(ctx: &egui::Context) {
    // Both themes: a little more air, rounder corners.
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.style_mut_of(theme, |s| {
            s.spacing.item_spacing = egui::vec2(8.0, 5.0);
            s.spacing.button_padding = egui::vec2(7.0, 3.0);
            s.spacing.window_margin = egui::Margin::same(12);
            for w in [&mut s.visuals.widgets.inactive, &mut s.visuals.widgets.hovered, &mut s.visuals.widgets.active, &mut s.visuals.widgets.open, &mut s.visuals.widgets.noninteractive] {
                w.corner_radius = egui::CornerRadius::same(4);
            }
            s.visuals.window_corner_radius = egui::CornerRadius::same(8);
            s.visuals.menu_corner_radius = egui::CornerRadius::same(6);
        });
    }
    ctx.style_mut_of(egui::Theme::Dark, |s| {
        s.visuals.selection.bg_fill = egui::Color32::from_rgb(138, 84, 22);
        s.visuals.selection.stroke.color = egui::Color32::from_rgb(255, 214, 160);
        s.visuals.hyperlink_color = egui::Color32::from_rgb(240, 162, 58);
        s.visuals.error_fg_color = egui::Color32::from_rgb(255, 125, 115);
        // Weak text still read (4.5:1 on the panel and on the fields), the
        // rest lighter to stand apart from it.
        s.visuals.widgets.noninteractive.fg_stroke.color = egui::Color32::from_gray(195);
        s.visuals.widgets.inactive.fg_stroke.color = egui::Color32::from_gray(220);
        s.visuals.weak_text_color = Some(egui::Color32::from_gray(155));
    });
    ctx.style_mut_of(egui::Theme::Light, |s| {
        s.visuals.selection.bg_fill = egui::Color32::from_rgb(246, 200, 130);
        s.visuals.selection.stroke.color = egui::Color32::from_rgb(110, 58, 0);
        s.visuals.hyperlink_color = egui::Color32::from_rgb(168, 92, 0);
        s.visuals.error_fg_color = egui::Color32::from_rgb(176, 0, 0);
        s.visuals.warn_fg_color = egui::Color32::from_rgb(145, 75, 0);
        s.visuals.widgets.noninteractive.fg_stroke.color = egui::Color32::from_gray(60);
        s.visuals.widgets.inactive.fg_stroke.color = egui::Color32::from_gray(40);
        s.visuals.weak_text_color = Some(egui::Color32::from_gray(88));
        // Checkboxes and sliders' rails seen on the light panel.
        s.visuals.widgets.inactive.bg_fill = egui::Color32::from_gray(212);
    });
}

/// How many rolls [`Remembered::recent`] keeps.
const RECENT: usize = 10;

/// `dir` first in `recent`, once.
fn remember(recent: &mut Vec<PathBuf>, dir: &Path) {
    let dir = dir.canonicalize().map(plain).unwrap_or_else(|_| dir.to_path_buf());
    recent.retain(|d| *d != dir);
    recent.insert(0, dir);
    recent.truncate(RECENT);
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
        eframe::set_value(storage, eframe::APP_KEY, &Remembered { recent: self.recent.clone(), scan: self.scan.choices(), lang: self.lang, theme: self.theme, hide_histogram: self.hide_histogram, hide_filmstrip: self.hide_filmstrip, perf_stats_off: self.perf_stats_off, gpu_off: self.gpu_off, backdrop: self.backdrop, overlay: self.view.crop.overlay, spiral: self.view.crop.spiral });
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive(&ctx);
        if !ctx.input(|i| i.pointer.any_down())
            && let Some(only) = self.work.remeasure.take()
        {
            let recrop = std::mem::take(&mut self.work.recrop);
            self.measure_again(&ctx, only, recrop);
        }
        self.autosave(&ctx);
        self.keys_in_front(&ctx);
        self.undo_keys(&ctx);
        self.shortcuts(&ctx);
        self.render_stale(&ctx);
        egui::Panel::top("top").show(ui, |ui| self.top_bar(ui));
        if !self.errors.is_empty() {
            egui::Panel::top("errors").show(ui, |ui| self.error_banner(ui));
        }
        self.help_window(&ctx);
        self.recipes_window(&ctx);
        self.signatures_window(&ctx);
        self.report_window(&ctx);
        self.perf_window(&ctx);
        self.delete_window(&ctx);
        self.replace_window(&ctx);
        self.quit_window(&ctx);
        if self.screen == Screen::Scan {
            egui::Panel::right("scan").default_size(320.0).show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.scan.controls(ui, &self.work.tx));
            });
            egui::CentralPanel::default().show(ui, |ui| if self.dir.is_none() { self.no_roll(ui) } else { self.scan.preview_ui(ui) });
            self.popup_open = ctx.any_popup_open();
            return;
        }
        // A frame's own settings edited: the panel tinted with the accent,
        // seen from the corner of the eye.
        let mut panel = egui::Frame::side_top_panel(&ctx.global_style());
        if self.tab == Tab::Settings && self.panel.target == Target::Frame && self.selected.is_some() {
            panel = panel.fill(widgets::mix(panel.fill, ctx.global_style().visuals.selection.bg_fill, 0.10));
        }
        if !self.hide_panel && self.dir.is_some() {
            egui::Panel::right("settings").default_size(360.0).frame(panel).show(ui, |ui| {
                if !self.hide_histogram && self.dir.is_some() {
                    self.histogram_view(ui);
                    ui.add_space(6.0);
                }
                let of = [keymap::keys_of(Act::SettingsTab), keymap::hint(tr!("The roll's information, written in each positive"), Act::InformationTab), keymap::hint(tr!("The positives' names, the recipes, the contact sheet"), Act::ExportTab)];
                let tabs = [
                    widgets::Segment::new(Tab::Settings, tr!("Settings")).hover(&of[0]),
                    widgets::Segment::new(Tab::Information, tr!("Information")).hover(&of[1]),
                    widgets::Segment::new(Tab::Export, tr!("Export")).hover(&of[2]),
                ];
                widgets::segmented(ui, &mut self.tab, &tabs, true);
                ui.add_space(6.0);
                if self.tab == Tab::Settings && self.resolved.is_ok() && !self.masking() && !self.retouching() {
                    self.target_header(ui);
                    ui.add_space(4.0);
                }
                let out = egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                    // Settings that do not read: said by their panel.
                    Tab::Settings if self.masking() && self.resolved.is_ok() => self.zones_panel(ui),
                    Tab::Settings if self.retouching() && self.resolved.is_ok() => self.retouch_panel(ui),
                    Tab::Settings => self.settings_panel(ui),
                    Tab::Information => self.information_panel(ui),
                    Tab::Export => self.export_panel(ui),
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
        // a mat around each, its cell on the light table and the filmstrip.
        egui::CentralPanel::default().show(ui, |ui| {
            if self.view.open {
                self.frame_view(ui)
            } else {
                self.light_table(ui)
            }
            self.show_toast(ui);
        });
        self.popup_open = ctx.any_popup_open();
    }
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
