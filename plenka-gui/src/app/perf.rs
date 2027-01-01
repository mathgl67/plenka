// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Performance window (Ctrl+Shift+P, the "?" menu): the work under way,
//! the latest jobs as bars of their stages, each stage's times; the
//! statistics kept in files (`plenka_roll::perf`), on by default.

use crate::look;
use super::App;
use crate::i18n::tr;
use eframe::egui;
use plenka_roll::perf::{self, Record, Status, TOTAL};

/// How many of the latest jobs the window draws as bars.
const BARS: usize = 24;

/// The window's state.
#[derive(Default)]
pub(super) struct PerfWindow {
    pub(super) open: bool,
    /// The records as last read, and the change they were read at.
    records: Vec<Record>,
    read_at: u64,
    /// Only the jobs of this kind in the bars and the table (None: all).
    pub(super) kind: Option<String>,
}

/// The stages in the order of the work, in groups (reading and measuring;
/// rendering; writing and showing; a change shown): within a group, each
/// has its own color of [`PALETTE`], the same from one bar to the next.
const STAGES: &[&[&str]] = &[
    &["read", "read-ir", "planes", "ice-detect", "ice-repair", "focus", "deskew", "straighten", "borders", "crop", "collect", "sides", "proxy", "reduce", "analysis"],
    &["retouch", "deblur", "tone", "scene", "local", "lights", "clarity", "color", "vignette", "follow", "zones", "linear", "dust", "grain", "sharpen", "toning", "orient", "rgb", "levels"],
    &["upload", "write-tiff", "write-jpeg", "write-dng"],
    // A change's latency, until on the screen.
    &["previews", "view", "view-full"],
];

/// Colors told apart on both themes (Tableau's 20, the strong ones first).
const PALETTE: [[u8; 3]; 16] = [
    [78, 121, 167],
    [242, 142, 43],
    [225, 87, 89],
    [118, 183, 178],
    [89, 161, 79],
    [237, 201, 72],
    [176, 122, 161],
    [255, 157, 167],
    [156, 117, 95],
    [160, 203, 232],
    [255, 190, 125],
    [140, 209, 125],
    [212, 166, 200],
    [182, 153, 45],
    [134, 188, 182],
    [211, 114, 149],
];

/// A stage's place in the work, for sorting.
fn stage_order(stage: &str) -> usize {
    STAGES.iter().flat_map(|g| g.iter()).position(|s| *s == stage).unwrap_or(usize::MAX)
}

/// A stage's color (another stage: gray).
fn stage_color(stage: &str) -> egui::Color32 {
    STAGES
        .iter()
        .find_map(|g| g.iter().position(|s| *s == stage))
        .map_or(egui::Color32::from_gray(140), |i| {
            let [r, g, b] = PALETTE[i % PALETTE.len()];
            egui::Color32::from_rgb(r, g, b)
        })
}

/// The jobs of `records` (their total), newest last, with their stages.
fn jobs(records: &[Record]) -> Vec<(&Record, Vec<&Record>)> {
    records.iter().filter(|r| r.stage == TOTAL).map(|t| (t, records.iter().filter(|r| r.job == t.job && r.stage != TOTAL).collect())).collect()
}

/// A job's kind, for a person.
fn kind_name(kind: &str) -> String {
    match kind {
        "measure" => tr!("measure").to_string(),
        "preview" => tr!("preview").to_string(),
        "view" => tr!("frame view").to_string(),
        "ring" => tr!("ring-around").to_string(),
        "export" => tr!("export").to_string(),
        "scan" => tr!("scan").to_string(),
        "scan-write" => tr!("scan written").to_string(),
        "" => "-".to_string(),
        other => other.to_string(),
    }
}

/// `ms` for a person: milliseconds, or seconds past 10 s.
fn duration(ms: f64) -> String {
    if ms >= 10_000.0 { format!("{:.1} s", ms / 1e3) } else { format!("{ms:.0} ms") }
}

impl App {
    /// Whether the work of `kind` can be stopped from here.
    pub(super) fn stoppable(&self, kind: &str) -> bool {
        match kind {
            "measure" => self.measuring() > 0,
            "preview" => self.busy(),
            "view" => self.view.asked.is_some(),
            "export" => self.export.as_ref().is_some_and(|e| e.done.is_none()),
            _ => false,
        }
    }

    /// Stop the work of `kind`.
    pub(super) fn stop_kind(&mut self, kind: &str) {
        match kind {
            "measure" => self.stop_measuring(),
            "preview" => self.stop_previews(),
            "view" => self.stop_view(),
            "export" => {
                if let Some(e) = &self.export {
                    e.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            _ => {}
        }
    }

    pub(super) fn perf_window(&mut self, ctx: &egui::Context) {
        if !self.perf.open {
            return;
        }
        if perf::changes() != self.perf.read_at {
            self.perf.read_at = perf::changes();
            self.perf.records = perf::recent();
        }
        let running = perf::running();
        if !running.is_empty() {
            // The elapsed times move.
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let mut open = self.perf.open;
        let window = egui::Window::new(tr!("Performance")).id(egui::Id::unique("perf")).open(&mut open).default_size([720.0, 520.0]).resizable(true);
        window.show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr!("Graphics acceleration:"));
                ui.weak(super::gpu_state_text(&crate::accel::state()));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(tr!("Vector instructions:"));
                ui.weak(plenka_filmscan::simd::level().name());
            });
            self.perf_statistics(ui);
            ui.separator();
            ui.strong(tr!("Under way"));
            if running.is_empty() {
                ui.weak(tr!("Nothing"));
            }
            let mut stop = None;
            for (n, r) in running.iter().enumerate() {
                let frame = r.frame.map_or(String::new(), |f| format!(" {}", tr!("frame {}", f + 1)));
                ui.horizontal(|ui| {
                    let label = ui.label(format!("{}{frame}: {}", kind_name(r.kind), duration(r.started.elapsed().as_secs_f64() * 1e3)));
                    // One Stop for each kind of work, on its first job.
                    if self.stoppable(r.kind) && running[..n].iter().all(|o| o.kind != r.kind) {
                        let b = ui.small_button(tr!("Stop")).on_hover_text(tr!("Stop this work: every job of its kind"));
                        if b.labelled_by(label.id).clicked() {
                            stop = Some(r.kind);
                        }
                    }
                });
            }
            if let Some(kind) = stop {
                self.stop_kind(kind);
            }
            ui.separator();
            let mut kinds: Vec<String> = Vec::new();
            for r in self.perf.records.iter().filter(|r| r.stage == TOTAL) {
                if !kinds.contains(&r.kind) {
                    kinds.push(r.kind.clone());
                }
            }
            ui.horizontal(|ui| {
                ui.label(tr!("Jobs"));
                if ui.selectable_label(self.perf.kind.is_none(), tr!("All")).clicked() {
                    self.perf.kind = None;
                }
                for k in &kinds {
                    if ui.selectable_label(self.perf.kind.as_ref() == Some(k), kind_name(k)).clicked() {
                        self.perf.kind = Some(k.clone());
                    }
                }
            });
            let shown: Vec<Record> = self.perf.records.iter().filter(|r| self.perf.kind.as_ref().is_none_or(|k| *k == r.kind)).cloned().collect();
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                bars(ui, &shown);
                ui.add_space(look::GAP);
                ui.strong(tr!("By stage"));
                table(ui, &shown);
            });
        });
        self.perf.open &= open;
    }

    /// The box that keeps the statistics, or not.
    pub(super) fn keep_statistics(&mut self, ui: &mut egui::Ui) {
        let mut keep = perf::writing().is_some();
        if crate::widgets::checkbox(ui, &mut keep, tr!("Keep statistics")).on_hover_text(tr!("Each stage's time is added to a file a day, kept 14 days, for comparing versions and machines")).changed() {
            self.perf_stats_off = !keep;
            start_statistics(keep);
        }
    }

    /// Where the statistics go, and what to do with them.
    fn perf_statistics(&mut self, ui: &mut egui::Ui) {
        let writing = perf::writing();
        ui.horizontal_wrapped(|ui| {
            self.keep_statistics(ui);
            if ui.button(tr!("Copy the summary")).on_hover_text(tr!("Each stage's times as a table of text")).clicked() {
                let text = perf::summary_text(&perf::summary(&self.perf.records));
                ui.ctx().copy_text(text);
            }
            if ui.button(tr!("Clear")).on_hover_text(tr!("Forget the times shown (the files keep theirs)")).clicked() {
                perf::clear();
            }
            if let Some(dir) = &writing
                && ui.button(tr!("Open the folder")).on_hover_text(dir.display().to_string()).clicked()
                && let Err(e) = open_folder(dir)
            {
                self.fail(format!("{}: {e}", dir.display()));
            }
        });
    }
}

/// Keep statistics in their usual folder, or stop (never in the tests).
pub(super) fn start_statistics(keep: bool) {
    if cfg!(test) {
        return;
    }
    match (keep, perf::default_dir()) {
        (true, Ok(dir)) => perf::write_to(Some(&dir)),
        _ => perf::write_to(None),
    }
}

/// Show `dir` in the system's file manager.
pub(super) fn open_folder(dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    open_path(dir)
}

/// Open `path`, which is there, with the system's program for it.
pub(super) fn open_path(path: &std::path::Path) -> std::io::Result<()> {
    std::fs::metadata(path)?;
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program).arg(path).spawn().map(|_| ())
}

/// The latest jobs, newest first: a bar each, as long as the job took on
/// the scale of the longest, cut in its stages (the rest of the job,
/// stages not timed, in gray). A stopped job's bar is faded.
fn bars(ui: &mut egui::Ui, records: &[Record]) {
    let all = jobs(records);
    let latest: Vec<_> = all.iter().rev().take(BARS).collect();
    if latest.is_empty() {
        ui.weak(tr!("No job timed yet"));
        return;
    }
    // The stages drawn, in the work's order, with their colors.
    let mut present: Vec<&str> = latest.iter().flat_map(|(_, st)| st.iter().map(|s| s.stage.as_str())).collect();
    present.sort_by_key(|s| stage_order(s));
    present.dedup();
    ui.horizontal_wrapped(|ui| {
        for s in present {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 2.0, stage_color(s));
            ui.label(egui::RichText::new(s).small());
        }
    });
    let longest = latest.iter().map(|(t, _)| t.ms).fold(1.0, f64::max);
    let label_width = 170.0;
    // What each took, and how it ended: room for the longest.
    let said = |total: &Record| {
        let status = match total.status {
            Status::Done => String::new(),
            Status::Stopped => format!(" ({})", tr!("stopped")),
            Status::Failed => format!(" ({})", tr!("failed")),
        };
        format!("{}{status}", duration(total.ms))
    };
    let wide = |text: String| egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x;
    let took = latest.iter().map(|(t, _)| wide(said(t))).fold(0.0, f32::max);
    for (total, stages) in latest {
        ui.horizontal(|ui| {
            let frame = total.frame.map_or(String::new(), |f| format!(" {}", f + 1));
            let (rect, _) = ui.allocate_exact_size(egui::vec2(label_width, 16.0), egui::Sense::hover());
            ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, format!("{}{frame}", kind_name(&total.kind)), egui::FontId::proportional(12.0), ui.visuals().text_color());
            let width = (ui.available_width() - took - 2.0 * look::GAP).max(60.0);
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 14.0), egui::Sense::hover());
            let scale = width as f64 / longest;
            let fade = if total.status == Status::Done { 1.0 } else { 0.35 };
            let painter = ui.painter();
            painter.rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2((total.ms * scale) as f32, rect.height())), 2.0, egui::Color32::from_gray(120).gamma_multiply(fade));
            // Stages one after the other (those run side by side are drawn
            // end to end: the bar may then pass the job's length).
            let mut x = rect.min.x;
            let mut hovered = None;
            for s in stages {
                let w = (s.ms * scale) as f32;
                let r = egui::Rect::from_min_size(egui::pos2(x, rect.min.y), egui::vec2(w.max(1.0), rect.height()));
                painter.rect_filled(r, 0.0, stage_color(&s.stage).gamma_multiply(fade));
                if resp.hover_pos().is_some_and(|p| r.contains(p)) {
                    hovered = Some(*s);
                }
                x += w;
            }
            ui.label(said(total));
            if let Some(s) = hovered {
                let px = if s.pixels > 0 { format!(", {:.1} Mpx", s.pixels as f64 / 1e6) } else { String::new() };
                resp.on_hover_text(format!("{}: {}{px}", s.stage, duration(s.ms)));
            }
        });
    }
}

/// Each stage of each kind of job: how many, the median and slowest tenth,
/// per million pixels.
fn table(ui: &mut egui::Ui, records: &[Record]) {
    let rows = perf::summary(records);
    egui::Grid::new("perf-table").striped(true).num_columns(7).spacing([14.0, 3.0]).show(ui, |ui| {
        for h in [tr!("Job"), tr!("Stage"), tr!("Count"), tr!("Median"), tr!("Slowest tenth"), tr!("Per Mpx"), tr!("Stopped")] {
            ui.strong(h);
        }
        ui.end_row();
        for r in rows {
            ui.label(kind_name(&r.kind));
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 2.0, if r.stage == TOTAL { egui::Color32::from_gray(120) } else { stage_color(&r.stage) });
                ui.label(if r.stage == TOTAL { tr!("whole job").to_string() } else { r.stage.clone() });
            });
            ui.label(r.count.to_string());
            ui.label(duration(r.median));
            ui.label(duration(r.p90));
            ui.label(r.per_mpx.map_or("-".to_string(), |p| format!("{p:.1} ms")));
            ui.label(r.stopped.to_string());
            ui.end_row();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_durations_for_a_person() {
        let names: Vec<String> = ["measure", "preview", "view", "ring", "export", "scan", "scan-write", "", "other"].iter().map(|k| kind_name(k)).collect();
        assert_eq!(names, ["measure", "preview", "frame view", "ring-around", "export", "scan", "scan written", "-", "other"]);
        assert_eq!((duration(42.4), duration(12_345.0)), ("42 ms".to_string(), "12.3 s".to_string()));
    }
}
