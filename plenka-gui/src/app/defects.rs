// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What the infrared cleaning found, over the frame view (D): it helps to
//! set its threshold. Drawn off the interface's thread, by the way the
//! picture itself is straightened and cut, and as a render is (`DetailView`).

use super::views::{DetailView, Tool};
use super::App;
use crate::i18n::tr;
use crate::work;
use eframe::egui;
use plenka_roll::convert::Measured;
use std::path::PathBuf;
use std::sync::Arc;

/// What a drawing is of.
#[derive(Clone)]
struct Of {
    scan: PathBuf,
    measured: Arc<Measured>,
    /// The picture's place, in words.
    cut: String,
}

/// The defects shown, and the drawing under way.
#[derive(Default)]
pub(super) struct Defects {
    pub(super) on: bool,
    /// The number of the latest drawing asked, and what it is of.
    key: u64,
    asked: Option<Of>,
    pub(super) shown: Option<DetailView>,
    /// What `shown` is of.
    of: Option<Of>,
}

impl App {
    /// Whether the infrared pass of frame `i` was looked for defects.
    pub(super) fn has_defects(&self, i: usize) -> bool {
        self.frames.get(i).and_then(|f| f.measured.as_ref()).is_some_and(|m| m.mask.is_some())
    }

    pub(super) fn show_defects(&mut self, on: bool) {
        self.view.defects = Defects { on, key: self.view.defects.key, ..Default::default() };
        self.say(if on { tr!("what the infrared cleaning repairs, in magenta") } else { tr!("the infrared cleaning's marks hidden") }.to_string());
    }

    /// The defects of frame `i` to draw over it, asked again when they, or
    /// the place of the picture, have changed (not at each step of a drag).
    /// Those found before are shown until the new ones come, those of
    /// another place are not.
    pub(super) fn defects_shown(&mut self, ctx: &egui::Context, i: usize) -> Option<DetailView> {
        if !self.view.defects.on || self.view.has(Tool::Crop) {
            return None;
        }
        let f = self.frames.get(i)?;
        let (proxy, measured, roll, res) = (f.proxy.clone()?, f.measured.clone()?, self.work.analysis.as_ref()?, self.resolved.as_ref().ok()?);
        measured.mask.as_ref()?;
        let fa = res.frames.get(&f.number).unwrap_or(&res.roll);
        let (picture, warp) = (proxy.picture(fa, roll, &measured), plenka_roll::convert::warp_of(fa, measured.upright));
        let want = Of { scan: f.path.clone(), measured: measured.clone(), cut: format!("{picture:?} {warp:?}") };
        let same = |a: &Of| a.scan == want.scan && a.cut == want.cut && Arc::ptr_eq(&a.measured, &want.measured);
        let d = &mut self.view.defects;
        if !d.asked.as_ref().is_some_and(same) && !ctx.input(|i| i.pointer.any_down()) {
            d.key += 1;
            d.asked = Some(want.clone());
            let to = work::ToApp { tx: self.work.tx.clone(), ctx: ctx.clone(), cancel: Default::default() };
            work::defects(d.key, (proxy, measured), picture, warp, to);
        }
        d.shown.clone().filter(|_| d.of.as_ref().is_some_and(|a| a.scan == want.scan && a.cut == want.cut))
    }

    /// The defects asked as `key` are drawn, or not.
    pub(super) fn defects_drawn(&mut self, ctx: &egui::Context, key: u64, result: Result<work::Detail, String>) {
        let d = &mut self.view.defects;
        if key != d.key || !d.on {
            return;
        }
        match result {
            Ok(drawn) => {
                let options = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, ..egui::TextureOptions::LINEAR };
                let tile = |k: usize, ([x, y], image): ([usize; 2], egui::ColorImage)| {
                    let [w, h] = image.resolution();
                    let at = egui::Rect::from_min_size(egui::pos2(x as f32, y as f32), egui::vec2(w as f32, h as f32));
                    (at, ctx.load_texture(format!("defects-{k}-{x}-{y}"), image, options))
                };
                let levels = drawn.levels.into_iter().enumerate().map(|(k, tiles)| tiles.into_iter().map(|t| tile(k, t)).collect()).collect();
                d.shown = Some(DetailView { index: 0, generation: key, edge: None, whole: false, span: drawn.span, width: drawn.width, height: drawn.height, orient: drawn.orient, levels, clips: None, have: None, under: None });
                d.of = d.asked.clone();
            }
            Err(e) => self.fail(e),
        }
    }
}
