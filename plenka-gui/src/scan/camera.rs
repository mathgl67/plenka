// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Scan screen with a camera in the scanner's place: the folder its maker's program,
//! or gphoto2, puts the pictures in is watched, and each one joins the roll as it comes
//! (`plenka_roll::import::watch`). One driven by USB is `tether.rs`'s: its pictures join
//! the roll in the same way.

use super::tether::Tether;
use super::{pick_folder, step_heading, Job, ScanScreen, Scanned};
use crate::app::{in_words, notice};
use crate::i18n::tr;
use crate::look;
use crate::widgets::{self, segmented, Segment};
use crate::work::{usb_camera, Connect, Slot, ToApp};
use eframe::egui;
use plenka_filmscan::frames::FrameSize;
use plenka_roll::import::{ImportArgs, Imported};
use plenka_roll::settings::FilmArg;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long the count of the pictures there already is good.
const COUNTED: Duration = Duration::from_secs(10);

/// What is asked of the camera's pictures.
pub struct Camera {
    /// The camera is chosen, not the scanner.
    pub chosen: bool,
    /// It is driven by USB, not its folder watched; how it is opened, and the one driven.
    pub driven: bool,
    pub connect: Connect,
    pub(super) tether: Option<Tether>,
    /// The folder watched.
    pub folder: Option<PathBuf>,
    /// The pictures there already are imported too: asked each time.
    pub there: bool,
    pub keep_raw: bool,
    /// How many there are, in which folder, and when they were counted.
    counted: Option<(PathBuf, Instant, usize)>,
    /// **Watch** was pressed: the application, which has the roll, begins.
    pub begin: bool,
}

impl Default for Camera {
    fn default() -> Camera {
        Camera { chosen: false, driven: true, connect: usb_camera(), tether: None, folder: None, there: false, keep_raw: false, counted: None, begin: false }
    }
}

impl ScanScreen {
    /// Whether a folder is watched, or a camera driven.
    pub fn watching(&self) -> bool {
        matches!(self.job, Some(Job::Watch { .. }))
    }

    /// Whether a picture of the camera is being imported just now.
    pub fn taking(&self) -> bool {
        matches!(self.job, Some(Job::Watch { now: Some(_), .. }))
    }

    /// Why the folder cannot be watched now, if it cannot.
    pub fn cannot_watch(&self) -> Option<&'static str> {
        match (&self.folder, &self.camera.folder) {
            _ if self.busy() => Some(""),
            (None, _) => Some(tr!("Create or open a roll first: its folder receives the scans.")),
            _ if self.held => Some(tr!("The roll's scans are being protected or repaired")),
            _ if self.frame_size == "auto" => Some(tr!("Choose the film's format: the resolution is worked out from it")),
            _ if self.camera.driven => None,
            (_, None) => Some(tr!("Choose the folder the camera's pictures arrive in")),
            (_, Some(f)) if !f.is_dir() => Some(tr!("The folder chosen is not there")),
            (Some(roll), Some(f)) if roll == f || plenka_roll::files::same_folder(roll, f) => Some(tr!("This is the roll's own folder: the pictures arrive in another")),
            _ => None,
        }
    }

    /// The pictures of the folder watched, imported into the roll open.
    fn import_args(&self) -> Option<ImportArgs> {
        Some(ImportArgs {
            inputs: if self.camera.driven { Vec::new() } else { vec![self.camera.folder.clone()?] },
            output: self.folder.clone()?,
            film: match self.film {
                super::Film::Color => FilmArg::Color,
                super::Film::Bw => FilmArg::Bw,
                super::Film::Slide => FilmArg::Slide,
            },
            frame_size: FrameSize::parse(&self.frame_size).ok(),
            resolution: None,
            profile: None,
            no_ir: false,
            no_crop: false,
            unsaid: None,
            keep_raw: self.camera.keep_raw,
            again: false,
            watch: true,
            dry_run: false,
            one_by_one: true,
            settled: true,
        })
    }

    /// Watch the folder, or drive the camera.
    pub fn watch(&mut self, tx: &std::sync::mpsc::Sender<crate::work::Msg>, ctx: &egui::Context) {
        if self.cannot_watch().is_some() {
            return;
        }
        let Some(a) = self.import_args() else { return };
        self.job = Some(Job::Watch { args: Box::new(a.clone()), taken: 0, now: None });
        self.status = None;
        let there = std::mem::take(&mut self.camera.there);
        let to: ToApp = self.job_report(tx, ctx);
        if self.camera.driven {
            let ((ask, asked), slot) = (std::sync::mpsc::channel(), Slot::default());
            let positive = self.film != super::Film::Slide;
            self.camera.tether = Some(Tether::new(ask, slot.clone(), positive));
            crate::work::tether(a, self.camera.connect.clone(), asked, positive, slot, to);
            return;
        }
        crate::work::watch(a, there, to);
    }

    /// A picture of the folder came: the frame it made.
    pub(super) fn picture_came(&mut self, path: &Path, result: Result<Box<Imported>, String>) -> Option<Scanned> {
        let Some(Job::Watch { args, taken, now }) = &mut self.job else { return None };
        *now = None;
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let failed = |e: &str| Some(Err(format!("{name}: {}", in_words(e))));
        let done = match result {
            Ok(done) => done,
            Err(e) => {
                self.status = failed(&e);
                return None;
            }
        };
        if let Some((_, why)) = done.failed.first() {
            self.status = failed(why);
        } else if !done.known.is_empty() {
            self.status = Some(Ok(tr!("{}: in the roll already", name)));
        }
        let (n, scan) = done.scans.into_iter().next()?;
        if let Some(t) = &mut self.camera.tether {
            (t.last.frame, t.last.picture) = (Some((n, scan.clone())), None);
        }
        *taken += 1;
        self.status = None;
        let warning = done.saturated.contains(&n).then(|| tr!("Frame {}: the film saturates the camera, expose less", n));
        if let Some(w) = &warning {
            self.status = Some(Err(w.clone()));
        }
        Some(Scanned { path: scan, first: *taken == 1, dir: args.output.clone(), black: None, frame_size: None, slide: false, batch: None, imported: Some(args.clone()), warning })
    }

    /// The watching is over: stopped, or the folder is gone.
    pub(super) fn watched(&mut self, result: Result<(), String>) {
        let taken = match self.job.take() {
            Some(Job::Watch { taken, .. }) => taken,
            _ => 0,
        };
        self.camera.counted = None;
        self.camera.tether = None;
        self.status = Some(match (result, taken) {
            (Err(e), _) => Err(in_words(&e)),
            (_, 1) => Ok(tr!("1 picture added to the roll").into()),
            (_, n) => Ok(tr!("{} pictures added to the roll", n)),
        });
    }

    /// The scanner, or a camera.
    pub(super) fn source_row(&mut self, ui: &mut egui::Ui) {
        let of = [
            Segment::new(false, tr!("Scanner")),
            Segment::new(true, tr!("Camera")).hover(tr!("Film photographed with a digital camera: its pictures join the roll as they arrive in a folder")),
        ];
        let idle = !self.busy();
        if ui.add_enabled_ui(idle, |ui| segmented(ui, &mut self.camera.chosen, &of, true)).inner {
            self.status = None;
        }
        ui.add_space(look::GAP);
    }

    fn camera_step(&self) -> usize {
        match () {
            () if self.folder.is_none() => 1,
            () if self.watching() => 4,
            () if self.frame_size == "auto" => 2,
            () if !self.camera.driven && self.camera.folder.as_ref().is_none_or(|f| !f.is_dir()) => 3,
            () => 4,
        }
    }

    /// The panel with a camera: the steps in their order.
    pub(super) fn camera_controls(&mut self, ui: &mut egui::Ui) {
        if self.driving() {
            self.tether_controls(ui);
            return;
        }
        let of = [
            Segment::new(true, tr!("By USB")).hover(tr!("A Nikon or a Fujifilm driven from here: its live view, its focus, its exposure")),
            Segment::new(false, tr!("By its folder")).hover(tr!("Any camera, driven by its own program")),
        ];
        let still = !self.busy();
        if ui.add_enabled_ui(still, |ui| segmented(ui, &mut self.camera.driven, &of, true)).inner {
            self.status = None;
        }
        ui.label(egui::RichText::new(if self.camera.driven { tr!("The camera on its stand, turned on, its USB cable in and its dial on M.") } else { tr!("The camera on its stand, its program (the maker's, or gphoto2) saving each picture in a folder.") }).weak());
        let (now, idle) = (self.camera_step(), !self.busy());
        step_heading(ui, 1, tr!("Roll"), now);
        let to = self.there().map_or_else(|| tr!("Its folder receives the scans.").to_string(), |t| t.told());
        ui.label(egui::RichText::new(to).weak());
        step_heading(ui, 2, tr!("Film"), now);
        if self.folder.is_some() {
            ui.add_enabled_ui(idle, |ui| self.film_grid(ui));
        }
        step_heading(ui, 3, tr!("Pictures"), now);
        if self.folder.is_some() {
            ui.add_enabled_ui(idle, |ui| self.pictures_from(ui));
        }
        step_heading(ui, 4, if self.camera.driven { tr!("Photograph") } else { tr!("Watch") }, now);
        if self.folder.is_some() {
            self.watch_row(ui);
        }
        self.status_line(ui);
    }

    pub(super) fn status_line(&self, ui: &mut egui::Ui) {
        match &self.status {
            Some(Ok(s)) => {
                ui.label(s);
            }
            Some(Err(e)) => {
                notice::error(ui, e.clone());
            }
            None => {}
        }
    }

    /// The folder watched, and what is done of its pictures.
    fn pictures_from(&mut self, ui: &mut egui::Ui) {
        let c = &mut self.camera;
        if c.driven {
            keep_raw(ui, &mut c.keep_raw);
            return;
        }
        if let Some(f) = &c.folder {
            ui.add(egui::Label::new(f.display().to_string()).truncate()).on_hover_text(f.display().to_string());
        }
        let text = if c.folder.is_none() { tr!("Choose the folder…") } else { tr!("Another folder…") };
        if ui.button(text).on_hover_text(tr!("Where the camera's program saves the pictures")).clicked()
            && let Some(f) = pick_folder(&c.folder.as_ref().map(|f| f.display().to_string()).unwrap_or_default())
        {
            (c.folder, c.there) = (Some(f), false);
        }
        if let Some(f) = c.folder.as_ref().filter(|_| ui.is_enabled()) {
            if c.counted.as_ref().is_none_or(|(of, at, _)| of != f || at.elapsed() > COUNTED) {
                c.counted = Some((f.clone(), Instant::now(), plenka_roll::import::pictures_in(f)));
            }
            let n = c.counted.as_ref().map_or(0, |c| c.2);
            if n > 0 {
                let text = if n == 1 { tr!("Also the picture there already").to_string() } else { tr!("Also the {} pictures there already", n) };
                widgets::checkbox(ui, &mut c.there, text).on_hover_text(tr!("Those the roll has already are left out"));
            }
        }
        keep_raw(ui, &mut c.keep_raw);
    }

    fn watch_row(&mut self, ui: &mut egui::Ui) {
        if let Some(Job::Watch { taken, now, .. }) = &self.job {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(watching(now.as_deref(), *taken));
            });
            if ui.button(tr!("Stop watching")).on_hover_text(tr!("The pictures already imported are kept.")).clicked() {
                self.stop();
            }
            return;
        }
        let why = self.cannot_watch();
        let (text, hover) = if self.camera.driven {
            (tr!("Connect the camera"), tr!("Its live view opens here; its settings are put back at the end"))
        } else {
            (tr!("Watch the folder"), tr!("Each picture that arrives is inverted and shown on the sheet"))
        };
        if widgets::primary_button(ui, why.is_none(), text, true).on_hover_text(hover).on_disabled_hover_text(why.unwrap_or_default()).clicked() {
            self.camera.begin = true;
        }
        if let Some(why) = why {
            ui.label(egui::RichText::new(why).weak());
        }
    }

    /// The middle of the window with a camera.
    pub(super) fn camera_ui(&mut self, ui: &mut egui::Ui) {
        if self.driving() {
            self.tether_ui(ui);
            return;
        }
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.4);
            match &self.job {
                Some(Job::Watch { taken, now, .. }) => {
                    ui.add(egui::Spinner::new().size(32.0));
                    ui.add_space(look::GAP);
                    ui.label(watching(now.as_deref(), *taken));
                }
                _ if self.camera.driven => {
                    ui.label(tr!("Connect the camera to see the film here."));
                }
                _ => {
                    ui.label(tr!("Watch the folder, then photograph the film: each frame joins the roll as it comes."));
                }
            }
        });
    }
}

fn keep_raw(ui: &mut egui::Ui, on: &mut bool) {
    widgets::checkbox(ui, on, tr!("Keep them in the roll, as DNG")).on_hover_text(tr!("Beside the scans, to make them again from: about 25 MB a picture"));
}

/// What the watching is doing, in words.
fn watching(now: Option<&str>, taken: usize) -> String {
    match (now, taken) {
        (Some(name), _) => tr!("importing {}", name),
        (None, 0) => tr!("waiting for the first picture").to_string(),
        (None, 1) => tr!("1 picture taken, waiting for the next").to_string(),
        (None, n) => tr!("{} pictures taken, waiting for the next", n),
    }
}
