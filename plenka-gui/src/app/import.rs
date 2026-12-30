// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Pictures made by a lab or another program brought into a roll
//! (`plenka_roll::import`): the window that lists them, asks what they are and
//! where they go. Each is looked at off the interface thread as it is added.

use super::new_roll::NewRoll;
use super::{help, in_words, notice, App};
use crate::i18n::{tr, Lang};
use crate::icons::{self, Icon};
use crate::widgets::{self, segmented, Segment};
use crate::work::{self, Msg, Seen, ToApp};
use crate::look;
use eframe::egui;
use plenka_filmscan::frames::{FrameSize, FRAME_SIZES};
use plenka_roll::import::{ImportArgs, Imported, ProfileArg, Reading, Source};
use plenka_roll::settings::{FilmArg, RollFilm};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The window's width, and the list's height, points.
const WIDTH: f32 = 600.0;
const LIST: f32 = 280.0;
/// The room of a picture in the list.
const ROOM: egui::Vec2 = egui::vec2(60.0, 44.0);

/// A picture of the list.
struct Row {
    path: PathBuf,
    /// None: not looked at yet.
    seen: Option<Result<(Source, egui::TextureHandle, FilmArg), String>>,
    /// What will come of it as asked now, or why it cannot be imported.
    verdict: Option<Result<String, String>>,
}

struct Running {
    index: usize,
    count: usize,
}

/// The pictures to import, and what is asked of them.
pub(super) struct Importing {
    round: u64,
    rows: Vec<Row>,
    /// Into the roll open, not into `new`.
    here: bool,
    here_chosen: bool,
    new: NewRoll,
    film: FilmArg,
    /// Chosen by hand: no longer proposed by what the pictures seem to be.
    film_chosen: bool,
    /// A name of `FRAME_SIZES`; empty: the resolution the files say.
    format: &'static str,
    /// How the values no file says how to read are.
    unsaid: Option<ProfileArg>,
    cut: bool,
    /// Keep the camera's raw files in the roll.
    keep_raw: bool,
    running: Option<Running>,
    /// Stops the looking and the import.
    cancel: Arc<AtomicBool>,
    /// Why the last import did not begin or end.
    failed: Option<String>,
    /// What the verdicts were given on.
    judged: Option<Asked>,
}

/// All that what will come of the pictures depends on, and is said in.
type Asked = (PathBuf, FilmArg, &'static str, Option<ProfileArg>, usize, Lang);

impl Drop for Importing {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Importing {
    pub(super) fn looking(&self) -> bool {
        self.rows.iter().any(|r| r.seen.is_none())
    }

    /// The pictures that can be imported as asked.
    fn ready(&self) -> Vec<PathBuf> {
        self.rows.iter().filter(|r| matches!(r.verdict, Some(Ok(_)))).map(|r| r.path.clone()).collect()
    }

    /// The format chosen, and the new roll's name.
    #[cfg(test)]
    pub(super) fn choose(&mut self, format: &'static str, name: &str) {
        self.format = format;
        self.new.name = name.into();
    }

    /// The roll open chosen, by the user.
    #[cfg(test)]
    pub(super) fn choose_here(&mut self) {
        (self.here, self.here_chosen) = (true, true);
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }

    #[cfg(test)]
    pub(super) fn film(&self) -> FilmArg {
        self.film
    }

    fn sources(&self) -> impl Iterator<Item = &Source> {
        self.rows.iter().filter_map(|r| Some(&r.seen.as_ref()?.as_ref().ok()?.0))
    }

    /// Propose the film, and how raw values are read, by what was seen.
    fn propose(&mut self) {
        if self.unsaid.is_none() && self.sources().any(Source::raw) {
            self.unsaid = Some(ProfileArg::Linear);
        }
        if !self.film_chosen {
            let films: Vec<FilmArg> = self.rows.iter().filter_map(|r| Some(r.seen.as_ref()?.as_ref().ok()?.2)).collect();
            let most = |film: FilmArg| 2 * films.iter().filter(|&&f| f == film).count() > films.len();
            self.film = [FilmArg::Color, FilmArg::Bw].into_iter().find(|&f| most(f)).unwrap_or(FilmArg::Slide);
        }
    }

    fn args(&self, output: &Path) -> ImportArgs {
        ImportArgs {
            inputs: self.ready(),
            output: output.to_path_buf(),
            film: self.film,
            frame_size: FrameSize::parse(self.format).ok(),
            resolution: None,
            profile: None,
            no_ir: false,
            no_crop: self.cut,
            unsaid: self.unsaid,
            keep_raw: self.keep_raw,
            again: false,
            dry_run: false,
            watch: false,
            one_by_one: false,
            settled: false,
        }
    }

    /// Say again what will come of each picture: what is asked changed.
    fn judge(&mut self, output: &Path) {
        let a = self.args(output);
        for r in &mut self.rows {
            r.verdict = r.seen.as_ref().map(|s| match s {
                Ok((source, ..)) => verdict(source, output, &a),
                Err(e) => Err(in_words(e)),
            });
        }
    }
}

/// What will come of `source`, in words, or why it cannot be imported.
fn verdict(source: &Source, output: &Path, a: &ImportArgs) -> Result<String, String> {
    if source.dpi(a.frame_size, a.resolution).is_err() {
        return Err(if a.frame_size.is_none() { tr!("It does not say its resolution on the film: choose the film's format") } else { tr!("Too small or too large for this format") }.into());
    }
    if source.unread() && a.unsaid.is_none() {
        return Err(tr!("Nothing says how its values are read: choose below").into());
    }
    let f = source.asked(output, a).map_err(|e| in_words(&format!("{e:#}")))?;
    let mut text = match a.resolution {
        // Measured on the pictures, all together, once imported.
        None if source.camera() => tr!("{} x {} px, {}", f.size.0, f.size.1, reading_text(&f.reading)),
        _ => tr!("{} x {} px, {} dpi, {}", f.size.0, f.size.1, f.dpi, reading_text(&f.reading)),
    };
    if f.infrared {
        text = format!("{text}, {}", tr!("infrared"));
    }
    Ok(text)
}

fn reading_text(r: &Reading) -> String {
    match r {
        Reading::Srgb => "sRGB".into(),
        Reading::Linear => tr!("linear").into(),
        Reading::Profile(name) => tr!("{} (colors past sRGB's are lost)", name),
        Reading::Curve(name) => name.clone(),
        Reading::Camera(..) => tr!("the camera's colors").into(),
    }
}

/// A number of pictures.
fn pictures(n: usize) -> String {
    if n == 1 { tr!("1 picture").to_string() } else { tr!("{} pictures", n) }
}

impl App {
    /// Whether pictures are being imported.
    pub(super) fn import_busy(&self) -> bool {
        self.importing.as_ref().is_some_and(|i| i.running.is_some())
    }

    pub(super) fn stop_import(&self) {
        if let Some(i) = self.importing.as_ref().filter(|i| i.running.is_some()) {
            i.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Open the window that imports pictures, with `paths` in its list.
    pub(super) fn ask_import(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        self.imports += 1;
        self.importing = Some(Importing {
            round: self.imports,
            rows: Vec::new(),
            here: self.dir.is_some(),
            here_chosen: false,
            new: self.unnamed_roll(),
            film: FilmArg::Slide,
            film_chosen: false,
            format: "",
            unsaid: None,
            cut: false,
            keep_raw: false,
            running: None,
            cancel: Arc::default(),
            failed: None,
            judged: None,
        });
        self.add_pictures(ctx, &paths);
    }

    /// Add to the list the pictures `paths`, or those of these folders.
    pub(super) fn add_pictures(&mut self, ctx: &egui::Context, paths: &[PathBuf]) {
        let Some(i) = self.importing.as_mut().filter(|i| i.running.is_none()) else { return };
        i.failed = None;
        let mut new = Vec::new();
        for p in paths {
            match plenka_roll::import::pictures(std::slice::from_ref(p)) {
                Ok(all) => new.extend(all),
                Err(e) => i.failed = Some(format!("{e:#}")),
            }
        }
        new.retain(|p| !i.rows.iter().any(|r| r.path == *p));
        i.rows.extend(new.iter().map(|p| Row { path: p.clone(), seen: None, verdict: None }));
        if !new.is_empty() {
            work::see_pictures(new, i.round, ToApp { tx: self.work.tx.clone(), ctx: ctx.clone(), cancel: i.cancel.clone() });
        }
    }

    /// The folder the pictures go in, as asked.
    fn import_into(&self) -> PathBuf {
        let Some(i) = &self.importing else { return PathBuf::new() };
        self.dir.clone().filter(|_| i.here).unwrap_or_else(|| i.new.dir())
    }

    /// Why pictures of `film` do not go into the roll open.
    fn film_refused(&self) -> Option<&'static str> {
        let i = self.importing.as_ref()?;
        if !i.here || self.frames.is_empty() {
            return None;
        }
        let slides = self.resolved.as_ref().is_ok_and(|r| r.roll.film == RollFilm::Slide);
        match (slides, i.film == FilmArg::Slide) {
            (true, false) => Some(tr!("This roll is one of positives: import negatives into a new one")),
            (false, true) => Some(tr!("This roll is one of negatives: import positives into a new one")),
            _ => None,
        }
    }

    pub(super) fn import_told(&mut self, ctx: &egui::Context, m: Msg) {
        let output = self.import_into();
        let Some(i) = &mut self.importing else { return };
        match m {
            Msg::Picture { round, path, result } if round == i.round => {
                if let Some(r) = i.rows.iter_mut().find(|r| r.path == path) {
                    r.seen = Some(result.map(|s| {
                        let Seen { source, image, film } = *s;
                        (source, ctx.load_texture("import", image, egui::TextureOptions::LINEAR), film)
                    }));
                }
                i.propose();
                i.judged = None;
                // They do not go into the roll open: a new one is proposed.
                if !i.here_chosen {
                    i.here = self.dir.is_some();
                    let refused = self.film_refused().is_some();
                    self.importing.as_mut().expect("open").here &= !refused;
                }
            }
            Msg::ImportAt { round, index, count } if round == i.round => i.running = Some(Running { index, count }),
            Msg::Imported { round, result } if round == i.round => {
                i.running = None;
                i.cancel = Arc::default();
                match result {
                    Ok(done) => self.imported(ctx, &output, &done),
                    Err(e) => {
                        self.log.push(e.clone());
                        i.failed = Some(e);
                    }
                }
            }
            _ => {}
        }
    }

    /// The import is over: the roll is opened with its new frames, the window
    /// left with the pictures that could not be imported.
    fn imported(&mut self, ctx: &egui::Context, dir: &Path, done: &Imported) {
        let mut text = tr!("Imported: {}", pictures(done.scans.len()));
        if !done.known.is_empty() {
            text = format!("{text}; {}", tr!("in the roll already: {}", pictures(done.known.len())));
        }
        if done.stopped {
            text = format!("{text}; {}", tr!("stopped"));
        }
        if !done.scans.is_empty() {
            if self.importing.as_ref().is_some_and(|i| !i.here) {
                self.rolls_in = dir.parent().map(Path::to_path_buf);
            }
            self.open_folder(ctx, dir);
        }
        self.say(text);
        if done.failed.is_empty() {
            self.importing = None;
        } else if let Some(i) = &mut self.importing {
            i.rows.retain_mut(|r| {
                let why = done.failed.iter().find(|f| f.0 == r.path);
                if let Some((_, why)) = why {
                    r.seen = Some(Err(why.clone()));
                    r.verdict = Some(Err(in_words(why)));
                }
                why.is_some()
            });
            i.here = self.dir.is_some();
            i.failed = Some(tr!("Not imported: {}", pictures(done.failed.len())));
        }
    }

    fn start_import(&mut self, ctx: &egui::Context) {
        // What is changed goes to the file first: the import writes in it.
        if self.dir.is_some() && self.save_fails() {
            return;
        }
        self.judge_pictures();
        let output = self.import_into();
        let Some(i) = &mut self.importing else { return };
        i.failed = None;
        i.running = Some(Running { index: 0, count: i.ready().len() });
        i.cancel = Arc::default();
        work::import(i.args(&output), i.round, ToApp { tx: self.work.tx.clone(), ctx: ctx.clone(), cancel: i.cancel.clone() });
    }

    pub(super) fn import_window(&mut self, ctx: &egui::Context) {
        if self.importing.is_none() {
            return;
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            self.add_pictures(ctx, &dropped);
        }
        let (mut start, mut close, mut add) = (false, false, Vec::new());
        let busy = self.import_busy();
        let modal = egui::Modal::new(egui::Id::unique("import")).show(ctx, |ui| {
            ui.set_width(WIDTH);
            ui.horizontal(|ui| {
                ui.heading(tr!("Import pictures"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.link(tr!("In the guide")).on_hover_text(tr!("Its page of the user guide, in your browser")).clicked() {
                        help::open_guide(ui.ctx(), "importing");
                    }
                });
            });
            ui.label(egui::RichText::new(tr!("JPEGs or TIFFs of a lab or another program, or a camera's raw files of the film, become scans of the roll. The originals are only read.")).weak());
            ui.add_space(look::GAP);
            ui.add_enabled_ui(!busy, |ui| {
                add = self.import_list(ui);
                ui.add_space(look::GAP);
                self.import_choices(ui);
            });
            self.judge_pictures();
            ui.add_space(look::GAP);
            (start, close) = self.import_foot(ui);
        });
        if !add.is_empty() {
            self.add_pictures(ctx, &add);
        }
        if start {
            self.start_import(ctx);
        } else if !busy && (close || modal.should_close()) {
            self.importing = None;
        }
    }

    /// Say again what will come of the pictures, when what is asked changed.
    fn judge_pictures(&mut self) {
        let output = self.import_into();
        let Some(i) = &mut self.importing else { return };
        let asked = Some((output.clone(), i.film, i.format, i.unsaid, i.rows.len(), crate::i18n::lang()));
        if i.judged != asked {
            i.judged = asked;
            i.judge(&output);
        }
    }

    /// The pictures; those chosen to be added.
    fn import_list(&mut self, ui: &mut egui::Ui) -> Vec<PathBuf> {
        let i = self.importing.as_mut().expect("open");
        let mut add = Vec::new();
        ui.horizontal(|ui| {
            if ui.button(tr!("Add pictures…")).clicked() {
                add = crate::scan::pick_pictures();
            }
            if ui.button(tr!("Add a folder…")).clicked() {
                add.extend(crate::scan::pick_folder(""));
            }
            if i.looking() {
                ui.spinner();
                ui.weak(tr!("looking at the pictures"));
            } else if !i.rows.is_empty() {
                ui.weak(pictures(i.rows.len()));
                // Those out of sight in the list too, and why the button counts fewer.
                let left = i.rows.iter().filter(|r| matches!(r.verdict, Some(Err(_)))).count();
                if left > 0 {
                    let text = if left == 1 { tr!("1 left out").to_string() } else { tr!("{} left out", left) };
                    ui.colored_label(ui.visuals().warn_fg_color, text);
                }
            }
        });
        ui.add_space(look::TIGHT);
        let mut gone = None;
        // The choices and the buttons are under it, whatever the window's height.
        let high = LIST.min(ui.ctx().content_rect().height() - 420.0).max(2.0 * ROOM.y);
        egui::Frame::new().fill(ui.visuals().extreme_bg_color).corner_radius(look::CORNER).inner_margin(look::GAP).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(high).min_scrolled_height(high).auto_shrink([false, false]).show_rows(ui, ROOM.y, i.rows.len().max(1), |ui, seen| {
                if i.rows.is_empty() {
                    ui.weak(tr!("Pictures or a folder dropped here are added too."));
                }
                for (k, r) in i.rows.iter().enumerate().take(seen.end).skip(seen.start) {
                    if row(ui, r) {
                        gone = Some(k);
                    }
                }
            });
        });
        if let Some(k) = gone {
            i.rows.remove(k);
        }
        add
    }

    fn import_choices(&mut self, ui: &mut egui::Ui) {
        let open = self.dir.as_ref().map(|d| d.file_name().unwrap_or(d.as_os_str()).to_string_lossy().into_owned());
        let i = self.importing.as_mut().expect("open");
        let mut here_chosen = false;
        egui::Grid::new("import-choices").num_columns(2).min_col_width(84.0).show(ui, |ui| {
            ui.label(tr!("These are"));
            let films = [
                Segment::new(FilmArg::Slide, tr!("Positives")).hover(tr!("Slides, or a lab's scans of negatives: shown as they are")),
                Segment::new(FilmArg::Color, tr!("Color negatives")).hover(tr!("Scans still to be inverted, orange")),
                Segment::new(FilmArg::Bw, tr!("Black and white negatives")).hover(tr!("Scans still to be inverted")),
            ];
            i.film_chosen |= segmented(ui, &mut i.film, &films, false);
            ui.end_row();
            let label = ui.label(tr!("Film format"));
            ui.horizontal(|ui| {
                let text = |f: &'static str| if f.is_empty() { tr!("The resolution of the files") } else { f };
                egui::ComboBox::from_id_salt("import-format").selected_text(text(i.format)).show_ui(ui, |ui| {
                    for f in std::iter::once("").chain(FRAME_SIZES.iter().map(|f| f.0)) {
                        ui.selectable_value(&mut i.format, f, text(f));
                    }
                }).response.labelled_by(label.id);
                if i.film != FilmArg::Slide {
                    widgets::checkbox(ui, &mut i.cut, tr!("Already cut to the picture")).on_hover_text(tr!("Neither cropped nor straightened"));
                }
            });
            ui.end_row();
            if i.sources().any(Source::unread) {
                ui.label(tr!("16 bits without a profile")).on_hover_text(tr!("Nothing in these files says how their values are read"));
                let of = [
                    Segment::new(Some(ProfileArg::Linear), tr!("Raw scans")).hover(tr!("Values proportional to the light: dark on the screen")),
                    Segment::new(Some(ProfileArg::Srgb), tr!("Finished pictures")).hover(tr!("sRGB values, as most programs write")),
                ];
                segmented(ui, &mut i.unsaid, &of, false);
                ui.end_row();
            }
            if i.sources().any(Source::camera) {
                ui.label(tr!("Camera raw files"));
                widgets::checkbox(ui, &mut i.keep_raw, tr!("Keep them in the roll, as DNG")).on_hover_text(tr!("Beside the scans, to make them again from: about 25 MB a picture"));
                ui.end_row();
            }
            ui.label(tr!("Into"));
            let of = [
                Segment::new(true, open.as_deref().map(super::shortened).unwrap_or_else(|| tr!("The roll open").to_string())).enabled(open.is_some()).hover(tr!("The roll open, after its last frame")),
                Segment::new(false, tr!("A new roll")),
            ];
            here_chosen = segmented(ui, &mut i.here, &of, false);
            ui.end_row();
        });
        i.here_chosen |= here_chosen;
        if !i.here {
            i.new.rows(ui);
        }
    }

    /// What is wrong, the progress, and the buttons: import, close.
    fn import_foot(&mut self, ui: &mut egui::Ui) -> (bool, bool) {
        let refused = self.film_refused();
        let i = self.importing.as_ref().expect("open");
        if let Some(e) = &i.failed {
            notice::error(ui, in_words(e));
        }
        if let Some(why) = refused {
            notice::warning(ui, why);
        } else if i.film != FilmArg::Slide && !i.rows.is_empty() && i.here && !self.frames.is_empty() {
            ui.weak(tr!("A roll's colors are worked out from all its frames: scans made otherwise may not agree with them."));
        }
        if let Some(r) = &i.running {
            ui.horizontal(|ui| {
                let stopping = i.cancel.load(Ordering::Relaxed);
                let text = if stopping { tr!("stopping…").to_string() } else { tr!("importing: {} of {}", r.index + 1, r.count) };
                let bar = ui.add(egui::ProgressBar::new(r.index as f32 / r.count.max(1) as f32).desired_width(WIDTH - 90.0).text(text.clone()));
                bar.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, &text));
                if ui.add_enabled(!stopping, egui::Button::new(tr!("Stop"))).clicked() {
                    i.cancel.store(true, Ordering::Relaxed);
                }
            });
            return (false, false);
        }
        let n = i.ready().len();
        let why = if i.looking() {
            tr!("Looking at the pictures")
        } else if n == 0 {
            tr!("No picture that can be imported")
        } else if refused.is_some() {
            refused.unwrap_or_default()
        } else if !i.here && i.new.refused().is_some() {
            tr!("Name the new roll")
        } else if self.files_busy() {
            tr!("Not while frames are measured, exported, scanned or protected")
        } else {
            ""
        };
        ui.horizontal(|ui| {
            let text = if n == 0 { tr!("Import").to_string() } else { tr!("Import {}", pictures(n)) };
            let start = widgets::primary_button(ui, why.is_empty(), &text, false).on_disabled_hover_text(why).clicked();
            (start, ui.button(tr!("Cancel")).clicked())
        })
        .inner
    }
}

/// A picture of the list; whether it is taken off it.
fn row(ui: &mut egui::Ui, r: &Row) -> bool {
    let name = r.path.file_name().unwrap_or_default().to_string_lossy();
    ui.horizontal(|ui| {
        ui.set_height(ROOM.y);
        let (room, _) = ui.allocate_exact_size(ROOM, egui::Sense::hover());
        if let Some(Ok((_, t, _))) = &r.seen {
            let size = t.resolution_vec2() * (ROOM / t.resolution_vec2()).min_elem();
            egui::Image::new(t).paint_at(ui, egui::Rect::from_center_size(room.center(), size));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let gone = icons::button(ui, Icon::Cross, &tr!("Take {} off the list", name), tr!("Take it off the list")).clicked();
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.add(egui::Label::new(name.as_ref()).truncate()).on_hover_text(r.path.display().to_string());
                match &r.verdict {
                    None => ui.weak("…"),
                    Some(Ok(text)) => ui.add(egui::Label::new(egui::RichText::new(text).weak()).truncate()),
                    Some(Err(why)) => ui.add(egui::Label::new(egui::RichText::new(why).color(ui.visuals().warn_fg_color)).truncate()),
                };
            });
            gone
        })
        .inner
    })
    .inner
}
