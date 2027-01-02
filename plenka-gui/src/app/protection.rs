// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The raw scans protected from a disk's decay (`plenka_roll::parity`): the
//! window that makes their parity, checks them and repairs them, and what
//! is said of it elsewhere (the roll's menu, the top bar).

use super::{help, notice, App, Screen};
use crate::i18n::tr;
use crate::look;
use crate::question::{self, danger, safe};
use crate::widgets::{self, segmented, Segment};
use crate::scan::size;
use crate::work::{self, Msg, ParityJob, ToApp};
use eframe::egui;
use plenka_roll::parity::{self, Check, Checked, Cost, Outcome, Standing, State, Step};
use plenka_roll::progress::Cancelled;
use plenka_roll::renumber::Ranges;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The window's width, points.
const WIDTH: f32 = 470.0;

/// The work under way.
struct Running {
    /// The step it is at, and the percentage of it done.
    step: Step,
    done: f64,
    cancel: Arc<AtomicBool>,
}

/// The state of the roll's protection.
#[derive(Default)]
pub(super) struct Protection {
    pub open: bool,
    /// Enough for a whole frame alone, not 10% (kept between runs).
    pub whole_frame: bool,
    /// How the parity stands, by its index alone.
    pub standing: Option<Standing>,
    /// What each of [`work::AMOUNTS`] costs for this roll.
    costs: [Option<Cost>; 2],
    /// When the scans were last found intact, seconds since 1970.
    intact: Option<u64>,
    /// How many times it was looked at: an earlier look, slower, is dropped.
    look: u64,
    look_again: bool,
    #[cfg(test)]
    looked: u64,
    running: Option<Running>,
    /// The work's number: what one stopped sends is dropped.
    round: u64,
    /// What came of the last work on this roll; an error in words.
    pub outcome: Option<Result<Outcome, String>>,
    /// Asked whether the scans are to be protected as they are.
    pub accepting: bool,
}

impl Protection {
    pub fn new(whole_frame: bool) -> Protection {
        Protection { whole_frame, ..Default::default() }
    }

    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// Whether the last look asked for is done.
    #[cfg(test)]
    pub fn looked(&self) -> bool {
        !self.look_again && self.looked == self.look
    }

    pub fn stop(&self) {
        if let Some(r) = &self.running {
            r.cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl App {
    /// How the roll's parity stands, looked at again: the scans changed.
    pub(super) fn look_at_protection(&mut self) {
        self.protection.look_again = true;
    }

    fn look_if_asked(&mut self, ctx: &egui::Context) {
        if !std::mem::take(&mut self.protection.look_again) {
            return;
        }
        let Some(dir) = self.dir.clone() else { return };
        self.protection.look += 1;
        let to = ToApp { tx: self.work.tx.clone(), ctx: ctx.clone(), cancel: Arc::default() };
        work::standing(dir, self.protection.look, to);
    }

    /// Another roll is open: what was said was of the former one, whose work
    /// stops.
    pub(super) fn other_protection(&mut self) {
        self.protection.stop();
        let p = std::mem::take(&mut self.protection);
        self.protection = Protection { open: p.open, whole_frame: p.whole_frame, round: p.round + 1, look: p.look, ..Default::default() };
        self.look_at_protection();
    }

    /// Whether `job` can begin: not over a scan, and a repair not while
    /// anything reads the scans.
    fn can_protect(&self, repair: bool) -> bool {
        !self.frames.is_empty() && !self.protection.busy() && !self.scan.busy() && !(repair && self.files_busy())
    }

    pub(super) fn start_protection(&mut self, ctx: &egui::Context, job: ParityJob) {
        let Some(dir) = self.dir.clone().filter(|_| self.can_protect(job == ParityJob::Repair)) else { return };
        let cancel = Arc::new(AtomicBool::new(false));
        self.protection.round += 1;
        self.protection.outcome = None;
        let to = ToApp { tx: self.work.tx.clone(), ctx: ctx.clone(), cancel: cancel.clone() };
        let step = if matches!(job, ParityJob::Protect(..)) && self.protection.standing == Some(Standing::Unprotected) { Step::Protect } else { Step::Check };
        work::protection(dir, job, self.protection.round, to);
        self.protection.running = Some(Running { step, done: 0.0, cancel });
    }

    /// What the work sends.
    pub(super) fn protection_told(&mut self, ctx: &egui::Context, m: Msg) {
        match m {
            Msg::Standing { look, standing, costs, intact } if look == self.protection.look => {
                (self.protection.standing, self.protection.costs, self.protection.intact) = (Some(standing), costs, intact);
                #[cfg(test)]
                (self.protection.looked = look);
            }
            Msg::ParityStep { round, step } if round == self.protection.round => {
                if let Some(r) = &mut self.protection.running {
                    (r.step, r.done) = (step, 0.0);
                }
            }
            Msg::Parity { round, percent } if round == self.protection.round => {
                if let Some(r) = &mut self.protection.running {
                    r.done = percent;
                }
            }
            Msg::ParityDone { round, result } if round == self.protection.round => {
                self.protection.running = None;
                self.look_at_protection();
                match result {
                    Err(e) if e == Cancelled.to_string() => self.say(tr!("stopped").into()),
                    Err(e) => {
                        // The window shows it; closed, the banner.
                        if self.protection.open { self.log.push(e.clone()) } else { self.fail(e.clone()) }
                        self.protection.outcome = Some(Err(e));
                    }
                    Ok(o) => {
                        let repaired = matches!(o, Outcome::Repaired { .. });
                        if !self.protection.open {
                            // Bad news brings the window back.
                            if told(&o).0 { self.protection.open = true } else { self.say(told(&o).1) }
                        }
                        self.protection.outcome = Some(Ok(o));
                        if repaired {
                            self.recompute(ctx);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// In the roll's menu: the window, and how the protection stands;
    /// whether it was opened.
    pub(super) fn protection_item(&mut self, ui: &mut egui::Ui) -> bool {
        let mut clicked = false;
        ui.horizontal(|ui| {
            let about = tr!("Write parity beside the raw scans, check them, repair those a disk damaged");
            clicked = ui.add_enabled(!self.frames.is_empty(), egui::Button::new(tr!("Protect the scans…"))).on_hover_text(about).clicked();
            if let Some(s) = self.protection.standing.filter(|_| !self.frames.is_empty()) {
                ui.weak(standing_text(s));
            }
        });
        if clicked {
            self.show_protection();
        }
        clicked
    }

    pub(super) fn show_protection(&mut self) {
        self.protection.open = true;
        self.look_at_protection();
    }

    /// In the top bar: the work under way while its window is closed, or
    /// that the parity is out of date, where there is room.
    pub(super) fn protection_mark(&mut self, ui: &mut egui::Ui) {
        if self.protection.open || self.screen != Screen::Roll {
            return;
        }
        if let Some(r) = &self.protection.running {
            let clicked = ui.button(work_text(r.step, r.done)).on_hover_text(tr!("Show the protection of the scans")).clicked();
            ui.spinner();
            if clicked {
                self.show_protection();
            }
        } else if matches!(self.protection.standing, Some(Standing::Stale { .. })) && !self.scan.busy() && !self.working() && ui.available_width() > 240.0 {
            let color = ui.visuals().warn_fg_color;
            let text = egui::RichText::new(tr!("Protection out of date")).color(color);
            if ui.button(text).on_hover_text(tr!("The scans changed since they were protected: protect them again")).clicked() {
                self.show_protection();
            }
        }
    }

    pub(super) fn protection_window(&mut self, ctx: &egui::Context) {
        self.look_if_asked(ctx);
        self.scan.held = self.protection.busy();
        if self.dir.is_none() {
            self.protection.open = false;
        }
        if !self.protection.open {
            return;
        }
        let mut open = true;
        let mut job = None;
        egui::Window::new(tr!("Protection of the raw scans")).id(egui::Id::unique("protection")).open(&mut open).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).resizable(false).collapsible(false).show(ctx, |ui| {
            ui.set_width(WIDTH);
            job = self.protection_ui(ui);
        });
        self.protection.open &= open;
        if let Some(job) = job {
            self.start_protection(ctx, job);
        }
        self.accept_window(ctx);
    }

    /// The window's content; the work asked for.
    fn protection_ui(&mut self, ui: &mut egui::Ui) -> Option<ParityJob> {
        let mut job = None;
        ui.label(egui::RichText::new(tr!("Parity is written beside the scans: what a disk damages over the years is made again from it, exactly. It does not replace a backup.")).weak());
        ui.add_space(look::GAP);
        // The disk may be slow to say.
        let known = self.protection.standing;
        let standing = known.unwrap_or(Standing::Unprotected);
        // By the index alone: not over what a check has just found.
        if !matches!(&self.protection.outcome, Some(Ok(o)) if told(o).0) {
            match known {
                Some(s) => ui.label(egui::RichText::new(standing_text(s)).strong()),
                None => ui.weak(tr!("Looking at the scans…")),
            };
        }
        if let Some(t) = self.protection.intact.filter(|_| standing != Standing::Unprotected) {
            ui.label(tr!("Last found intact: {} ({})", parity::day(t), super::history::age(t)));
        }
        ui.add_space(look::GAP);
        let busy = self.protection.busy();
        let costs = self.protection.costs;
        ui.add_enabled_ui(!busy, |ui| {
            // On a roll of few frames, both are the same.
            if costs[0] != costs[1] {
                ui.horizontal(|ui| {
                    ui.label(tr!("Parity:"));
                    let of = [
                        Segment::new(false, tr!("10%, a frame at least")).hover(tr!("Repairs many small damages, or frames lost whole")),
                        Segment::new(true, tr!("A whole frame")).hover(tr!("Only enough to make the largest frame again: smaller files")),
                    ];
                    segmented(ui, &mut self.protection.whole_frame, &of, false);
                });
            }
            // What is chosen is worth, on this roll.
            if let Some(c) = costs[usize::from(self.protection.whole_frame)] {
                ui.weak(cost_text(c));
            }
        });
        ui.add_space(look::GAP);
        if let Some(r) = &self.protection.running {
            ui.horizontal(|ui| {
                let stopping = r.cancel.load(Ordering::Relaxed);
                let text = if stopping { tr!("stopping…").to_string() } else { work_text(r.step, r.done) };
                let bar = ui.add(egui::ProgressBar::new((r.done / 100.0) as f32).desired_width(WIDTH - 90.0).text(text.clone()));
                bar.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, &text));
                if ui.add_enabled(!stopping, egui::Button::new(tr!("Stop"))).clicked() {
                    r.cancel.store(true, Ordering::Relaxed);
                }
            });
        } else {
            let found = match &self.protection.outcome {
                Some(Ok(Outcome::Checked(c) | Outcome::Refused(c))) if c.wrong().next().is_some() => Some(c),
                _ => None,
            };
            ui.horizontal(|ui| {
                let ready = known.is_some() && self.can_protect(false);
                let wait = if known.is_none() { tr!("Looking at the scans…") } else { tr!("Once the scanning is over") };
                let protect = if standing == Standing::Current { tr!("Protect again") } else { tr!("Protect") };
                let first = found.is_none() && standing != Standing::Current;
                let button = if first { widgets::primary_button(ui, ready, protect, false) } else { ui.add_enabled(ready, egui::Button::new(protect)) };
                if button.on_hover_text(tr!("Checks the scans against the parity there is, then writes new parity if it is needed")).on_disabled_hover_text(wait).clicked() {
                    job = Some(self.protect_job(None));
                }
                let there = standing != Standing::Unprotected;
                let why = if there || known.is_none() { wait } else { tr!("Protect the scans first: there is nothing to check them against") };
                if ui.add_enabled(ready && there, egui::Button::new(tr!("Check"))).on_hover_text(tr!("Reads all the scans, changes none")).on_disabled_hover_text(why).clicked() {
                    job = Some(ParityJob::Check);
                }
                if found.is_some_and(|c| c.repairable()) {
                    let about = tr!("Makes the damaged and missing scans again; the damaged ones are kept beside them");
                    if widgets::primary_button(ui, self.can_protect(true), tr!("Repair"), false).on_hover_text(about).on_disabled_hover_text(tr!("not while frames are measured, exported, scanned or protected")).clicked() {
                        job = Some(ParityJob::Repair);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.link(tr!("In the guide")).on_hover_text(tr!("Its page of the user guide, in your browser")).clicked() {
                        help::open_guide(ui.ctx(), "protecting");
                    }
                });
            });
        }
        let mut accept = false;
        if let Some(outcome) = &self.protection.outcome {
            ui.add_space(look::GAP);
            match outcome {
                Err(e) => {
                    notice::error(ui, super::in_words(e));
                }
                Ok(o) => accept = outcome_ui(ui, o),
            }
        }
        self.protection.accepting |= accept;
        job
    }

    fn protect_job(&self, accept: Option<Ranges>) -> ParityJob {
        ParityJob::Protect(work::AMOUNTS[usize::from(self.protection.whole_frame)], accept)
    }

    /// Asks before scans that changed are taken for what they are to be.
    fn accept_window(&mut self, ctx: &egui::Context) {
        let Some(Ok(Outcome::Refused(c))) = self.protection.outcome.as_ref().filter(|_| self.protection.accepting) else {
            self.protection.accepting = false;
            return;
        };
        let names: Vec<String> = c.wrong().map(line_of).collect();
        let frames = Ranges::these(c.wrong().filter_map(Checked::frame));
        let body = |ui: &mut egui::Ui| {
            ui.label(tr!("Only if you scanned these frames again or deleted them yourself. If a disk damaged them, the damage can no longer be repaired afterwards."));
            egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| names.iter().for_each(|n| drop(ui.label(n))));
        };
        let answers = [safe(false, tr!("Cancel")), danger(true, tr!("Protect them as they are"))];
        if let Some(yes) = question::ask(ctx, "accept-scans", tr!("Protect these scans as they are?"), body, &answers, false) {
            self.protection.accepting = false;
            if yes {
                let job = self.protect_job(Some(frames));
                self.start_protection(ctx, job);
            }
        }
    }
}

/// Files, counted.
fn files(n: usize) -> String {
    if n == 1 { tr!("1 file").to_string() } else { tr!("{} files", n) }
}

fn standing_text(s: Standing) -> String {
    match s {
        Standing::Unprotected => tr!("Not protected").to_string(),
        Standing::Current => tr!("Protected").to_string(),
        Standing::Stale { new, gone: 0 } if new > 0 => tr!("Protection out of date: new, {}", files(new)),
        Standing::Stale { new: 0, gone } if gone > 0 => tr!("Protection out of date: changed or gone, {}", files(gone)),
        Standing::Stale { new: 0, .. } => tr!("Protection damaged").to_string(),
        Standing::Stale { new, gone } => tr!("Protection out of date: new, {}; changed or gone, {}", files(new), files(gone)),
    }
}

/// What parity costs, and what it is worth.
fn cost_text(c: Cost) -> String {
    let size = size(c.bytes);
    match c.frames {
        1 => tr!("Protecting writes {} of parity: enough for 1 frame lost whole", size),
        n => tr!("Protecting writes {} of parity: enough for {} frames lost whole", size, n),
    }
}

fn work_text(step: Step, done: f64) -> String {
    let done = format!("{done:.0}");
    match step {
        Step::Check => tr!("checking: {}%", done),
        Step::Protect => tr!("protecting: {}%", done),
        Step::Repair => tr!("repairing: {}%", done),
        Step::Recheck => tr!("checking what was repaired: {}%", done),
    }
}

/// How a file is, in words.
fn line_of(f: &Checked) -> String {
    let name = match &f.now {
        Some(now) => tr!("{} (now {})", f.name, now),
        None => f.name.clone(),
    };
    let how = match f.state {
        State::Intact => tr!("intact").to_string(),
        State::Damaged(0) => tr!("damaged, bytes added at its end").to_string(),
        State::Damaged(n) if n == f.blocks => tr!("damaged whole, or replaced").to_string(),
        State::Damaged(n) => tr!("damaged, about {}% of it", (n * 100 / f.blocks.max(1)).max(1)),
        State::Missing => tr!("missing").to_string(),
    };
    tr!("{}: {}", name, how)
}

/// What came of the work, in words; whether it is bad news.
fn told(o: &Outcome) -> (bool, String) {
    let wrong = |c: &Check| files(c.wrong().count());
    match o {
        Outcome::Checked(c) | Outcome::Refused(c) if c.wrong().next().is_some() => {
            let end = if c.repairable() { tr!("they can be repaired") } else { tr!("too much is lost to repair them: look for a backup") };
            (true, tr!("Damaged or missing: {}; {}", wrong(c), end))
        }
        Outcome::Checked(c) if c.recovery < c.recovery_made => (true, tr!("The scans are intact, their parity is damaged: protect them again").to_string()),
        Outcome::Checked(c) | Outcome::Refused(c) => (false, tr!("All intact: {}", files(c.files.len()))),
        Outcome::Already(n) => (false, tr!("Protected already, and intact: {}", files(*n))),
        Outcome::Protected { files: n, unchecked: true } => (true, tr!("Protected as they are: {}. The former parity was too damaged to check them: look at the frames for damage.", files(*n))),
        Outcome::Protected { files: n, .. } => (false, tr!("Protected: {}", files(*n))),
        Outcome::Whole(n) => (false, tr!("Nothing to repair: {} intact", files(*n))),
        Outcome::Repaired { files: f, .. } => (false, tr!("Repaired: {}", files(f.len()))),
        Outcome::TooMuch(c) => (true, tr!("Not repaired, nothing was changed: {} damaged or missing, more than the parity can make again. Look for a backup.", wrong(c))),
    }
}

/// What came of the work; whether the scans are asked to be protected as
/// they are.
fn outcome_ui(ui: &mut egui::Ui, o: &Outcome) -> bool {
    let (bad, text) = told(o);
    if bad {
        notice::error(ui, text);
    } else {
        ui.label(egui::RichText::new(text).strong());
    }
    let mut lines = Vec::new();
    let mut accept = false;
    match o {
        Outcome::Checked(c) | Outcome::Refused(c) | Outcome::TooMuch(c) => {
            lines.extend(c.wrong().map(line_of));
            lines.extend(c.files.iter().filter(|f| f.state == State::Intact && f.now.is_some()).map(line_of));
            lines.extend(c.unprotected.iter().map(|n| tr!("{}: not protected yet", n)));
        }
        Outcome::Repaired { files, kept, stale } => {
            lines.extend(files.iter().cloned());
            if !kept.is_empty() {
                ui.label(tr!("The damaged scans are kept beside them (.damaged): remove them when all is well."));
            }
            ui.label(tr!("A disk that damages files will do it again: copy the roll to another one."));
            if *stale {
                ui.label(tr!("The parity is no longer that of the whole roll: protect it again."));
            }
        }
        _ => {}
    }
    if !lines.is_empty() {
        ui.add_space(look::TIGHT);
        egui::ScrollArea::vertical().max_height(180.0).auto_shrink([false, true]).show(ui, |ui| lines.iter().for_each(|l| drop(ui.label(l))));
    }
    if matches!(o, Outcome::Refused(_)) {
        ui.add_space(look::GAP);
        ui.label(tr!("They were not protected again: the damage would be too."));
        accept = ui.button(tr!("I changed them myself…")).on_hover_text(tr!("Protect them as they are, scanned again or deleted by you")).clicked();
    }
    accept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(name: &str, state: State) -> Checked {
        Checked { name: name.into(), now: None, state, blocks: 50 }
    }

    fn check(files: Vec<Checked>, recovery: usize) -> Check {
        Check { files, unprotected: Vec::new(), recovery, recovery_made: 10 }
    }

    #[test]
    fn how_a_file_is() {
        let says = |state| line_of(&checked("01.tiff", state));
        assert_eq!(says(State::Damaged(0)), "01.tiff: damaged, bytes added at its end");
        assert_eq!(says(State::Damaged(50)), "01.tiff: damaged whole, or replaced");
        assert_eq!(says(State::Damaged(5)), "01.tiff: damaged, about 10% of it");
        assert_eq!(says(State::Missing), "01.tiff: missing");
        let renamed = Checked { now: Some("04.tiff".into()), ..checked("01.tiff", State::Intact) };
        assert_eq!(line_of(&renamed), "01.tiff (now 04.tiff): intact");
    }

    /// Never good news of a scan damaged, nor of one no one checked.
    #[test]
    fn bad_news_is_told_as_such() {
        let bad = |o| told(&o).0;
        let damaged = || check(vec![checked("01.tiff", State::Damaged(3))], 10);
        let whole = |recovery| check(vec![checked("01.tiff", State::Intact)], recovery);
        assert!(bad(Outcome::Checked(damaged())) && bad(Outcome::Refused(damaged())) && bad(Outcome::TooMuch(damaged())));
        assert!(bad(Outcome::Checked(whole(9))) && !bad(Outcome::Checked(whole(10))));
        assert!(bad(Outcome::Protected { files: 3, unchecked: true }) && !bad(Outcome::Protected { files: 3, unchecked: false }));
        assert!(!bad(Outcome::Already(3)) && !bad(Outcome::Whole(1)));
        assert!(told(&Outcome::Checked(check(vec![checked("01.tiff", State::Missing)], 10))).1.contains("look for a backup"));
    }

    #[test]
    fn what_parity_is_worth() {
        let says = |mb: u64, frames| cost_text(Cost { bytes: mb * 1_000_000, frames });
        assert_eq!(says(55, 1), "Protecting writes 55 MB of parity: enough for 1 frame lost whole");
        assert_eq!(says(131, 3), "Protecting writes 131 MB of parity: enough for 3 frames lost whole");
    }

    #[test]
    fn how_the_parity_stands() {
        let says = |new, gone| standing_text(Standing::Stale { new, gone });
        assert_eq!(says(2, 0), "Protection out of date: new, 2 files");
        assert_eq!(says(0, 1), "Protection out of date: changed or gone, 1 file");
        assert_eq!(says(2, 1), "Protection out of date: new, 2 files; changed or gone, 1 file");
        assert_eq!(says(0, 0), "Protection damaged");
    }
}
