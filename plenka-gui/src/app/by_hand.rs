// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The user's files (recipes, signatures, borders, presets, curves, keys) changed
//! outside plenka while it is open, by hand or by another plenka: read again
//! when its window is come back to, or asked about before one is written over.
//! Each is saved here ([`App::store`]).

use super::{in_words, App};
use crate::i18n::tr;
use crate::question::{self, danger, safe};
use eframe::egui;
use plenka_roll::config::{Changed, UserFile};
use plenka_roll::{borders::Borders, curves::CurvePresets, keys::Keys, presets::Presets, recipes::Recipes, signatures::Signatures};
use std::path::Path;

/// One of the user's files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum File {
    Recipes,
    Signatures,
    Borders,
    Presets,
    Curves,
    Keys,
}

const ALL: [File; 6] = [File::Recipes, File::Signatures, File::Borders, File::Presets, File::Curves, File::Keys];

/// What the files said when last read or written.
pub(super) struct Known {
    pub(super) recipes: Recipes,
    pub(super) signatures: Signatures,
    pub(super) borders: Borders,
    pub(super) presets: Presets,
    pub(super) curves: CurvePresets,
    pub(super) keys: Keys,
}

pub(super) struct ByHand {
    known: Known,
    /// Those not saved because they were changed: asked about, one at a time.
    pub(super) asked: Vec<File>,
    /// The question is on the screen.
    pub(super) asking: bool,
    /// Those whose last change here is not saved: not read again over it.
    waiting: Vec<File>,
    /// Those found not to read, told once.
    unread: Vec<File>,
    /// Whether the window had the focus.
    focused: bool,
}

impl ByHand {
    pub(super) fn new(known: Known) -> ByHand {
        ByHand { known, asked: Vec::new(), asking: false, waiting: Vec::new(), unread: Vec::new(), focused: true }
    }
}

/// `$body` on the file `$file`: what is in use, what is known of the file, its
/// path (none: not saved).
macro_rules! on {
    ($app:expr, $file:expr, |$live:ident, $known:ident, $path:ident| $body:expr) => {{
        let known = &mut $app.by_hand.known;
        match $file {
            File::Recipes => on!(@ &mut $app.library.recipes, &mut known.recipes, $app.reciping.window.path, |$live, $known, $path| $body),
            File::Signatures => on!(@ &mut $app.library.signatures, &mut known.signatures, $app.signing.window.path, |$live, $known, $path| $body),
            File::Borders => on!(@ &mut $app.library.borders, &mut known.borders, $app.bordering.path, |$live, $known, $path| $body),
            File::Presets => on!(@ &mut $app.presets, &mut known.presets, $app.presetting.window.path, |$live, $known, $path| $body),
            File::Curves => on!(@ &mut $app.curves, &mut known.curves, $app.curves_path, |$live, $known, $path| $body),
            File::Keys => on!(@ &mut $app.user_keys, &mut known.keys, $app.keys_path, |$live, $known, $path| $body),
        }
    }};
    (@ $of:expr, $was:expr, $at:expr, |$live:ident, $known:ident, $path:ident| $body:expr) => {{
        let ($live, $known, $path) = ($of, $was, $at.as_deref());
        $body
    }};
}

/// `live` written to `path`, `over` whatever is there or not.
fn write<T: UserFile>(live: &T, known: &mut T, path: &Path, over: bool) -> anyhow::Result<()> {
    *known = live.save(path, (!over).then_some(&*known))?;
    Ok(())
}

/// The file at `path` taken if it says something else than `known`; whether
/// it was.
fn refresh<T: UserFile + Clone>(live: &mut T, known: &mut T, path: &Path) -> anyhow::Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let there = T::read(path)?;
    let taken = !there.same(known);
    if taken {
        (*live, *known) = (there.clone(), there);
    }
    Ok(taken)
}

/// The file at `path` taken, whatever is in use; one gone since is made of it.
fn take<T: UserFile + Clone>(live: &mut T, known: &mut T, path: &Path) -> anyhow::Result<()> {
    if !path.exists() {
        return write(live, known, path, true);
    }
    let there = T::read(path)?;
    (*live, *known) = (there.clone(), there);
    Ok(())
}

impl App {
    /// The library of `file` changed: `problem`, what does not do in it, else
    /// saved. What fails is told in its window, else over the view; a file
    /// changed meanwhile is asked about.
    pub(super) fn store(&mut self, file: File, problem: Option<String>) {
        let failed = match problem {
            Some(_) => None,
            None => on!(self, file, |live, known, path| path.and_then(|p| write(live, known, p, false).err())),
        };
        self.not_stored(file, problem, failed);
    }

    /// What does not do in the library of `file`, or why it is not saved.
    fn not_stored(&mut self, file: File, problem: Option<String>, failed: Option<anyhow::Error>) {
        self.by_hand.waiting.retain(|f| *f != file);
        if problem.is_some() || failed.is_some() {
            self.by_hand.waiting.push(file);
        }
        let asked = failed.as_ref().is_some_and(|e| self.ask_about(file, e));
        let line = failed.map(|e| format!("{e:#}"));
        let told = match self.window_of(file) {
            Some((error, open)) => {
                *error = problem.or(line.as_deref().map(in_words));
                open
            }
            None => false,
        };
        if let Some(line) = line.filter(|_| !told && !asked) {
            self.fail(line);
        }
    }

    /// Whether `e` is that `file` was changed meanwhile: it is asked about.
    pub(super) fn ask_about(&mut self, file: File, e: &anyhow::Error) -> bool {
        let changed = e.is::<Changed>();
        if changed && !self.by_hand.asked.contains(&file) {
            self.by_hand.asked.push(file);
        }
        changed
    }

    /// The error of the window of `file`, and whether it is open; the curves
    /// have none.
    fn window_of(&mut self, file: File) -> Option<(&mut Option<String>, bool)> {
        Some(match file {
            File::Recipes => (&mut self.reciping.window.error, self.reciping.window.open),
            File::Signatures => (&mut self.signing.window.error, self.signing.window.open),
            File::Borders => (&mut self.bordering.error, self.bordering.open),
            File::Presets => (&mut self.presetting.window.error, self.presetting.window.open),
            File::Keys => (&mut self.keys.error, self.help),
            File::Curves => return None,
        })
    }

    /// Write `presets`, the user's with one more: theirs once written.
    pub(super) fn store_presets(&mut self, presets: Presets) -> anyhow::Result<()> {
        if let Some(path) = &self.presetting.window.path {
            write(&presets, &mut self.by_hand.known.presets, path, false)?;
        }
        self.presets = presets;
        self.not_stored(File::Presets, None, None);
        Ok(())
    }

    /// `file` read again if it was changed and nothing waits to be saved in
    /// it: before one more is added, both are kept. Whether it was.
    pub(super) fn catch_up(&mut self, file: File) -> bool {
        // A name being typed is of a thing as it is.
        let typing = match file {
            File::Recipes => self.reciping.window.typing.is_some(),
            File::Signatures => self.signing.window.typing.is_some(),
            File::Borders => self.bordering.typing.is_some(),
            File::Presets => self.presetting.window.typing.is_some(),
            File::Curves | File::Keys => false,
        };
        if typing || self.by_hand.waiting.contains(&file) {
            return false;
        }
        match on!(self, file, |live, known, path| path.map_or(Ok(false), |p| refresh(live, known, p))) {
            Ok(taken) => {
                self.by_hand.unread.retain(|f| *f != file);
                if taken {
                    self.taken(file);
                }
                taken
            }
            Err(e) => {
                if !self.by_hand.unread.contains(&file) {
                    self.by_hand.unread.push(file);
                    self.log.push(format!("{e:#}; what was read before stays in use, and the file is left as it is"));
                }
                false
            }
        }
    }

    /// `file` was read again: its window starts afresh.
    fn taken(&mut self, file: File) {
        self.by_hand.waiting.retain(|f| *f != file);
        match file {
            File::Recipes => {
                self.reciping.window.afresh(self.library.recipes.list.len());
                (self.reciping.fresh, self.reciping.gone) = (Vec::new(), None);
            }
            File::Signatures => self.signing.window.afresh(self.library.signatures.list.len()),
            File::Borders => self.bordering.afresh(self.library.borders.list.len()),
            File::Presets => {
                self.presetting.window.afresh(self.presets.list.len());
                // The one being saved can be, now.
                self.presetting.draft.iter_mut().for_each(|d| d.error = None);
            }
            File::Keys => {
                self.keys.forget();
                self.use_keys();
            }
            File::Curves => {}
        }
        let name = self.name_of(file);
        self.log.push(format!("{name}: changed outside plenka, read again"));
    }

    /// The name of `file` on the disk.
    fn name_of(&self, file: File) -> String {
        let path = match file {
            File::Recipes => &self.reciping.window.path,
            File::Signatures => &self.signing.window.path,
            File::Borders => &self.bordering.path,
            File::Presets => &self.presetting.window.path,
            File::Curves => &self.curves_path,
            File::Keys => &self.keys_path,
        };
        path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// The window come back to: the files changed meanwhile are read again.
    pub(super) fn come_back(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.focused);
        if !std::mem::replace(&mut self.by_hand.focused, focused) && focused && self.by_hand.asked.is_empty() {
            let (mut names, unread) = (Vec::new(), self.by_hand.unread.clone());
            for file in ALL {
                if self.catch_up(file) {
                    names.push(self.name_of(file));
                }
            }
            let broken: Vec<String> = self.by_hand.unread.iter().filter(|f| !unread.contains(f)).map(|f| self.name_of(*f)).collect();
            let mut said = Vec::new();
            if !names.is_empty() {
                said.push(tr!("changed outside plenka, read again: {}", names.join(", ")));
            }
            if !broken.is_empty() {
                said.push(tr!("does not read, not taken (see the report): {}", broken.join(", ")));
            }
            if !said.is_empty() {
                self.say(said.join("; "));
            }
        }
    }

    /// Asks what to do of a file changed meanwhile, not saved.
    pub(super) fn by_hand_window(&mut self, ctx: &egui::Context) {
        let Some(&file) = self.by_hand.asked.first() else { return };
        // Not in the middle of a text typed or of a slider dragged: the keys
        // that follow would answer it. Its window says meanwhile it is not saved.
        if !self.by_hand.asking && (ctx.text_edit_focused() || ctx.input(|i| i.pointer.any_down())) {
            return;
        }
        self.by_hand.asking = true;
        #[derive(Clone, Copy)]
        enum Do {
            Read,
            Leave,
            Replace,
        }
        let title = tr!("{} was changed outside plenka", self.name_of(file));
        let body = |ui: &mut egui::Ui| {
            ui.label(tr!("What was changed here is not saved. Read the file again, and it is to be done again; replace the file, and what was changed in it is lost."));
        };
        // Enter is Cancel: both others lose something.
        let answers = [safe(Do::Leave, tr!("Cancel")), safe(Do::Read, tr!("Read the file again")), danger(Do::Replace, tr!("Replace the file"))];
        let Some(answer) = question::ask(ctx, "by-hand", &title, body, &answers, Do::Leave) else { return };
        self.by_hand.asked.remove(0);
        self.by_hand.asking = false;
        match answer {
            Do::Leave => {}
            Do::Read => match on!(self, file, |live, known, path| path.map_or(Ok(()), |p| take(live, known, p))) {
                Ok(()) => self.taken(file),
                Err(e) => self.not_stored(file, None, Some(e)),
            },
            Do::Replace => {
                let failed = on!(self, file, |live, known, path| path.and_then(|p| write(live, known, p, true).err()));
                self.not_stored(file, None, failed);
            }
        }
    }
}
