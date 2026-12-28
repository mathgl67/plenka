// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A frame set by eye stays as it was set while the roll grows: with its
//! first setting of tone or color ([`TONE`]) it keeps the analysis it is shown
//! on (its `reference`), the frames not set following the roll. The reference
//! goes with the last of these settings; it is made again when the roll's
//! analysis is asked otherwise. On request, a frame is brought to the roll as
//! it is now, its look kept (its settings converted) or its settings.
//!
//! Also what counts in the roll's analysis: the frames left out of it by
//! hand, and those of the batch being scanned, foreseen on its preview.

use super::saving::Step;
use super::App;
use crate::i18n::tr;
use crate::scan::Batch;
use crate::work::{self, Which};
use eframe::egui;
use plenka_roll::convert::{apart, own_analysis, AnalysisCache, Apart, Measured};
use plenka_roll::settings::{ConvertArgs, RollFilm};
use plenka_roll::settings_file::{SettingsFile, FILE_NAME, REFERENCE, TONE, UNCOUNTED};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

/// From how many stops apart a frame is told to be off the roll: what is seen
/// on two pictures side by side.
const SEEN: f32 = 0.05;

/// The frames of the batch under way, measured on its preview.
pub(super) struct Foreseen {
    dir: PathBuf,
    /// What they were measured for.
    pub(super) of: (Option<[f32; 3]>, RollFilm),
    pub(super) frames: Vec<(PathBuf, Arc<Measured>)>,
}

/// Whether a frame's own settings `t` say how light or what color it is.
fn is_toned(t: &toml::Table) -> bool {
    t.keys().any(|k| TONE.contains(&k.as_str()))
}

/// `t` without its reference.
fn bare(t: &toml::Table) -> toml::Table {
    t.iter().filter(|(k, _)| *k != REFERENCE).map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// Whether two settings files differ by their references alone.
pub(super) fn alike(a: &str, b: &str) -> bool {
    let read = |t: &str| SettingsFile::read(t, FILE_NAME).ok().map(|f| (f.roll, f.frames.iter().map(|(n, t)| (*n, bare(t))).filter(|(_, t)| !t.is_empty()).collect::<BTreeMap<_, _>>()));
    a == b || read(a).is_some_and(|x| Some(x) == read(b))
}

impl App {
    /// The analysis frame `i` is to keep, as the settings have it: the
    /// roll's on the screen. None while there is none, or with each frame
    /// analysed alone.
    pub(super) fn reference_now(&self, i: usize) -> Option<toml::Value> {
        let (an, k, res) = (self.work.analysis.as_ref()?, self.item_of(i)?, self.resolved.as_ref().ok()?);
        let fa = res.frames.get(&self.frames[i].number).unwrap_or(&res.roll);
        Some(toml::Value::String(an.reference(k, &res.roll, fa)?.text()))
    }

    /// The settings of `frames` were edited: those that now have a tone or a
    /// color of their own keep the analysis they are shown on, those that no
    /// longer have one follow the roll. Nothing for a change of the roll.
    pub(super) fn keep_references(&mut self, frames: &Which) {
        let Which::Frames(of) = frames else { return };
        for &i in of {
            let Some(n) = self.frames.get(i).map(|f| f.number) else { continue };
            let Some(t) = self.settings.frames.get(&n) else { continue };
            match (is_toned(t), t.contains_key(REFERENCE)) {
                (true, false) => match self.reference_now(i) {
                    Some(v) => self.set(Some(n), REFERENCE, Some(v)),
                    // Shown on the analysis to come.
                    None => {
                        self.work.to_keep.insert(self.frames[i].path.clone());
                    }
                },
                (false, true) => self.set(Some(n), REFERENCE, None),
                _ => {}
            }
        }
    }

    /// Frames come or go: those set before references were kept (by an
    /// earlier plenka) keep theirs from now on, the steps back too.
    pub(super) fn keep_all(&mut self) {
        let of: Vec<usize> = (0..self.frames.len()).filter(|&i| self.settings.frames.get(&self.frames[i].number).is_some_and(|t| is_toned(t) && !t.contains_key(REFERENCE))).collect();
        let kept: Vec<(u32, toml::Value)> = of.into_iter().filter_map(|i| Some((self.frames[i].number, self.reference_now(i)?))).collect();
        if kept.is_empty() {
            return;
        }
        // What is being edited is a step of its own.
        self.save();
        let set: Vec<(u32, toml::Table, toml::Value)> = kept.into_iter().map(|(n, v)| (n, self.settings.frames[&n].clone(), v)).collect();
        for steps in [&mut self.saving.undo, &mut self.saving.redo] {
            // Before the frames were renumbered, a number is another's.
            for step in steps.iter_mut().rev() {
                let Step::Texts((text, _)) = step else { break };
                let Ok(mut file) = SettingsFile::read(text, FILE_NAME) else { continue };
                let mut any = false;
                for (n, t, v) in &set {
                    if let Some(own) = file.frames.get_mut(n).filter(|own| *own == t) {
                        own.insert(REFERENCE.into(), v.clone());
                        any = true;
                    }
                }
                if any {
                    *text = file.to_toml();
                }
            }
        }
        for (n, _, v) in set {
            self.set(Some(n), REFERENCE, Some(v));
        }
        self.write(false);
        self.resolve();
    }

    /// A new analysis of the roll is here: the frames that waited for it keep
    /// it, and those whose reference was made with other settings of the roll;
    /// the frames are compared with it. The pictures do not change.
    pub(super) fn analysis_came(&mut self) {
        let Some(an) = self.work.analysis.clone() else { return };
        let Ok(res) = &self.resolved else { return };
        let mut renewed = Vec::new();
        for (k, &i) in self.work.analysis_of.iter().enumerate() {
            let Some(f) = self.frames.get(i) else { continue };
            let Some(t) = self.settings.frames.get(&f.number).filter(|t| is_toned(t)) else { continue };
            let stale = match res.frames.get(&f.number).and_then(|fa| fa.reference.as_ref()) {
                // Without the exposure, which is automatic now.
                Some(r) => r.key != an.keys[k] || (!r.exposed() && res.frames[&f.number].exposure.0.is_none()),
                None => !t.contains_key(REFERENCE) && self.work.to_keep.contains(&f.path),
            };
            if stale {
                renewed.push((f.number, self.reference_now(i)));
            }
        }
        // Those not in it yet still wait.
        let there: Vec<&PathBuf> = self.work.analysis_of.iter().filter_map(|&i| Some(&self.frames.get(i)?.path)).collect();
        self.work.to_keep.retain(|p| !there.contains(&p));
        let any = renewed.iter().any(|(_, v)| v.is_some());
        for (n, v) in renewed {
            if v.is_some() {
                self.set(Some(n), REFERENCE, v);
            }
        }
        if any {
            // Not the user's change: no step of its own for undo.
            self.saving.renewed = true;
            self.resolve();
        }
        let of = |i: usize| -> Option<(usize, Apart)> { Some((i, self.apart_from_roll(i)?)) };
        self.work.apart = self.work.analysis_of.iter().filter_map(|&i| of(i)).collect();
    }

    /// How frame `i`, kept as it was set, differs from what the roll as it is
    /// now would make of it, with its own settings; none if it is not seen.
    fn apart_from_roll(&self, i: usize) -> Option<Apart> {
        let (an, k, res) = (self.work.analysis.as_ref()?, self.item_of(i)?, self.resolved.as_ref().ok()?);
        let held = an.held.get(&k)?;
        let fa = res.frames.get(&self.frames.get(i)?.number)?;
        Some(apart(&own_analysis(held, fa), &own_analysis(an.of_roll(k), fa))).filter(|a| a.most() >= SEEN)
    }

    /// Those of `of` that differ from the roll as it is now.
    pub(super) fn off_the_roll(&self, of: &[usize]) -> Vec<usize> {
        of.iter().copied().filter(|i| self.work.apart.contains_key(i)).collect()
    }

    /// How far frame `i` is from the roll, in words; none when it is on it.
    pub(super) fn apart_words(&self, i: usize) -> Option<String> {
        let a = self.work.apart.get(&i)?;
        // The color alone moved.
        Some(if a.light().abs() >= SEEN { tr!("{} stops off the roll", format!("{:+.2}", a.light())) } else { tr!("its color off the roll").to_string() })
    }

    /// The two ways to bring a frame to the roll, as buttons: `true`, its
    /// look kept; `false`, its settings. What was chosen.
    pub(super) fn to_roll_menu(ui: &mut egui::Ui) -> Option<bool> {
        let mut chosen = None;
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        for (look, text, hover) in [
            (true, tr!("Keep its look"), tr!("Its settings are converted for the roll as it is now: exact in black and white, very near in color")),
            (false, tr!("Keep its settings"), tr!("Its settings stay as they are; the picture changes as the roll did")),
        ] {
            if ui.button(text).on_hover_text(hover).clicked() {
                chosen = Some(look);
                ui.close();
            }
        }
        chosen
    }

    /// The frames `of` brought to the roll as it is now: their `look` kept, or
    /// their settings.
    pub(super) fn bring_to_roll(&mut self, of: &[usize], look: bool) {
        let of = self.off_the_roll(of);
        let current = self.work.stale.is_none() && self.work.analysed == self.work.generation.load(std::sync::atomic::Ordering::Relaxed);
        let (Some(an), true) = (self.work.analysis.clone(), current) else { return self.say(tr!("not while the roll is analysed").into()) };
        if of.is_empty() {
            return;
        }
        self.save();
        let mut left = 0.0f32;
        for &i in &of {
            let Some(k) = self.item_of(i) else { continue };
            let n = self.frames[i].number;
            let Some(fa) = self.resolved.as_ref().ok().and_then(|r| r.frames.get(&n)).cloned() else { continue };
            if let (true, Some(held)) = (look, an.held.get(&k)) {
                let c = plenka_roll::convert::convert(&own_analysis(held, &fa), &own_analysis(an.of_roll(k), &fa));
                left = left.max(c.left);
                self.convert_to(n, &fa, &c);
            }
            let v = self.reference_now(i);
            self.set(Some(n), REFERENCE, v);
            self.panel.texts.retain(|k, _| !k.starts_with(&format!("{n}:")));
        }
        self.changed_in(Which::Frames(of.iter().copied().collect()));
        self.save();
        let who = self.frames_words(&of);
        self.say(match (look, left >= SEEN) {
            (true, true) => tr!("{}: on the roll as it is now, the look kept but for {} stops", who, format!("{left:.2}")),
            (true, false) => tr!("{}: on the roll as it is now, the look kept", who),
            (false, _) => tr!("{}: on the roll as it is now, the settings kept", who),
        });
    }

    /// Frame `n`, set as `fa`, given the settings `c`.
    fn convert_to(&mut self, n: u32, fa: &ConvertArgs, c: &plenka_roll::convert::Converted) {
        self.set(Some(n), "exposure", Some(toml::Value::Float(super::round(c.exposure))));
        if let Some(add) = c.balance {
            let old = fa.balance.unwrap_or([0.0; 3]);
            let new: Vec<f64> = (0..3).map(|k| super::round(old[k] + add[k])).collect();
            self.set(Some(n), "balance", Some(toml::Value::String(format!("{},{},{}", new[0], new[1], new[2]))));
        }
        if let Some((black, white)) = c.points {
            for (key, v) in [("black-point", black), ("white-point", white)] {
                self.set(Some(n), key, Some(toml::Value::String(format!("{v:.4}"))));
            }
        }
    }

    /// "frame 3", "frames 1-3, 5".
    fn frames_words(&self, of: &[usize]) -> String {
        let who = self.numbers_of(of);
        if of.len() == 1 { tr!("frame {}", who) } else { tr!("frames {}", who) }
    }

    /// Whether frame `i` is left out of the roll's analysis.
    pub(super) fn uncounted(&self, i: usize) -> bool {
        self.settings.frames.get(&self.frames[i].number).and_then(|t| t.get(UNCOUNTED)).and_then(toml::Value::as_bool).unwrap_or(false)
    }

    /// The frames `of` left out of the roll's analysis, or, when they all
    /// are, counted again.
    pub(super) fn count_frames(&mut self, of: &[usize]) {
        let back = of.iter().all(|&i| self.uncounted(i));
        self.keep_all();
        for &i in of {
            self.set(Some(self.frames[i].number), UNCOUNTED, (!back).then_some(toml::Value::Boolean(true)));
        }
        self.changed(None);
        let who = self.frames_words(of);
        self.say(if back { tr!("{}: counted in the roll again", who) } else { tr!("{}: left out of the roll's analysis", who) });
    }

    /// The measurements changed: nothing kept of the analyses made of the
    /// former ones. The frames foreseen and not measured yet count in the next.
    pub(super) fn forget_analyses(&mut self) {
        let res = self.resolved.as_ref().ok().map(|r| (r.roll.black, r.roll.film));
        let foreseen = self.work.foreseen.as_ref().filter(|f| Some(f.dir.as_path()) == self.dir.as_deref() && res == Some(f.of));
        let left = foreseen.map_or(Vec::new(), |f| f.frames.iter().filter(|(p, _)| !self.frames.iter().any(|s| s.path == *p && s.measured.is_some())).map(|(_, m)| m.clone()).collect());
        self.work.analysis_cache = Arc::new(AnalysisCache::with(left));
    }

    /// The first frame of `batch` is here: the others measured on the preview,
    /// off the interface thread.
    pub(super) fn foresee(&mut self, ctx: &egui::Context, batch: Batch) {
        let (Some(dir), Ok(res)) = (self.dir.clone(), &self.resolved) else { return };
        if batch.frames.len() < 2 || res.roll.per_frame {
            return;
        }
        work::foresee(dir, batch, res.roll.clone(), self.to_app(ctx, Default::default()));
    }

    /// The batch's frames, as its preview shows them.
    pub(super) fn foreseen(&mut self, dir: PathBuf, of: (Option<[f32; 3]>, RollFilm), frames: Vec<(PathBuf, Arc<Measured>)>) {
        // Too late: scanned, or stopped.
        if !self.scan.busy() || self.dir.as_ref() != Some(&dir) {
            return;
        }
        self.log.push(format!("{} frames foreseen on the preview", frames.len()));
        self.work.foreseen = Some(Foreseen { dir, of, frames });
        self.analyse_again();
    }

    /// The batch is over: the frames it did not scan no longer count.
    pub(super) fn batch_over(&mut self) {
        if self.work.foreseen.take().is_some() {
            self.analyse_again();
        }
    }

    fn analyse_again(&mut self) {
        self.forget_analyses();
        if self.measuring() == 0 && !self.frames.is_empty() {
            self.work.stale = Some(Which::All);
        }
    }
}
