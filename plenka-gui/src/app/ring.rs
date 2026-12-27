// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The ring-around: the selected frame in the middle, variants around it,
//! as a darkroom's ring-around print. In color, six a step of balance away
//! (redder, yellower, greener, more cyan, bluer, more magenta); in tone,
//! eight a step of exposure and of contrast away. A click on the one that
//! looks right makes it the frame's, and the ring goes on around it. Black
//! and white has no balance: its ring is in tone, by steps of EV or, as
//! under an enlarger, of stops and of half grades (`print.rs`).

use crate::i18n::{t, tr};
use super::settings_panel::EXPOSURE;
use super::print::Easel;
use super::App;
use crate::work::{self, Item};
use eframe::egui;
use plenka_filmscan::print::Settings;
use plenka_filmscan::tone::CONTRAST;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// The variants, around the ring from the right, counterclockwise (each
/// opposite its complement): name, and the stops it adds to red, green
/// and blue before the brightness is taken back out.
pub(super) const SECTORS: [(&str, [f32; 3]); 6] = [
    ("Redder", [1.0, 0.0, 0.0]),
    ("Yellower", [0.0, 0.0, -1.0]),
    ("Greener", [0.0, 1.0, 0.0]),
    ("More cyan", [-1.0, 0.0, 0.0]),
    ("Bluer", [0.0, 0.0, 1.0]),
    ("More magenta", [0.0, -1.0, 0.0]),
];

/// The steps offered, in stops.
pub(super) const STEPS: [f32; 3] = [0.05, 0.1, 0.2];

/// The tone variants, by rows from the top, lighter to darker, and from
/// the left, less to more contrast: name, steps of exposure and of
/// contrast.
pub(super) const TONES: [(&str, f32, f32); 8] = [
    ("Lighter, less contrast", 1.0, -1.0),
    ("Lighter", 1.0, 0.0),
    ("Lighter, more contrast", 1.0, 1.0),
    ("Less contrast", 0.0, -1.0),
    ("More contrast", 0.0, 1.0),
    ("Darker, less contrast", -1.0, -1.0),
    ("Darker", -1.0, 0.0),
    ("Darker, more contrast", -1.0, 1.0),
];

/// The tone steps offered: stops of exposure, and as much contrast.
pub(super) const TONE_STEPS: [f32; 3] = [0.1, 0.2, 0.4];

/// What the ring varies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Mode {
    #[default]
    Color,
    Tone,
}

/// What a variant is: the balance, or the exposure and contrast, it gives
/// the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    Balance([f32; 3]),
    Tone { exposure: f32, contrast: f32 },
}

/// Luminance of linear red, green and blue (Rec. 709).
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// The balance `base` moved towards sector `k` by `step` stops, with the
/// brightness kept (the luminance-weighted mean of the change taken off
/// the three), in hundredths of a stop, within the setting's range.
pub(super) fn moved(base: [f32; 3], k: usize, step: f32) -> [f32; 3] {
    let d = SECTORS[k].1.map(|v| v * step);
    let mean: f32 = d.iter().zip(LUMA).map(|(d, l)| d * l).sum();
    std::array::from_fn(|c| ((base[c] + d[c] - mean) * 100.0).round().clamp(-100.0, 100.0) / 100.0 + 0.0)
}

/// The ring's state.
pub(super) struct Ring {
    /// The mode chosen on color; the one shown is [`App::ring_mode`].
    pub(super) mode: Mode,
    /// Stops a click moves the balance.
    pub(super) step: f32,
    /// Stops of exposure, and as much contrast, a click moves.
    pub(super) tone_step: f32,
    /// What the tiles are, or are being rendered, for: (frame, generation
    /// of the analysis, mode, step, whether in stops of the enlarger).
    asked: Option<(usize, u64, Mode, u32, bool)>,
    /// The key of the tiles wanted: a newer one stops the older work.
    key: Arc<AtomicU64>,
    pub(super) tiles: Vec<Option<egui::TextureHandle>>,
    failed: Option<String>,
}

impl Default for Ring {
    fn default() -> Ring {
        Ring { mode: Mode::Color, step: STEPS[1], tone_step: TONE_STEPS[1], asked: None, key: Default::default(), tiles: vec![None; TONES.len()], failed: None }
    }
}

impl Ring {
    /// Whether every variant of `mode` is rendered.
    #[cfg(test)]
    pub(super) fn ready(&self, mode: Mode) -> bool {
        let n = match mode {
            Mode::Color => SECTORS.len(),
            Mode::Tone => TONES.len(),
        };
        self.tiles[..n].iter().all(Option::is_some)
    }

    /// The step of `mode`.
    fn step(&self, mode: Mode) -> f32 {
        match mode {
            Mode::Color => self.step,
            Mode::Tone => self.tone_step,
        }
    }
}

impl App {
    /// What the ring varies: the mode chosen, but the tone on black and
    /// white, where a balance changes nothing.
    pub(super) fn ring_mode(&self) -> Mode {
        if self.is_bw() { Mode::Tone } else { self.view.ring.mode }
    }

    /// The frame whose setting `key` a ring click on frame `i` changes:
    /// the frame's own when the frame's settings are edited or it has its
    /// own, else the roll's (None).
    fn ring_target(&self, i: usize, key: &str) -> Option<u32> {
        let n = self.frames[i].number;
        let own = self.settings.frames.get(&n).is_some_and(|t| t.contains_key(key));
        (own || self.panel.target == super::Target::Frame).then_some(n)
    }

    /// The exposure and contrast frame `i` is rendered with now.
    fn tone_base(&self, i: usize) -> (f32, f32) {
        let v = |key| self.number(Some(i), key).map_or(0.0, |n| n.0);
        (v("exposure"), v("contrast"))
    }

    /// Frame `i` under the enlarger, when its ring in tone goes by stops and
    /// half grades: in black and white, if asked.
    fn ring_easel(&self, i: usize) -> Option<Easel> {
        self.easel(i).filter(|_| self.stops.on && self.is_bw())
    }

    /// Whether a ring in tone can go by stops and grades here.
    pub(super) fn ring_prints(&self) -> bool {
        self.is_bw() && !self.is_slide()
    }

    /// The step of `mode`, in what it goes by.
    fn ring_step(&self, mode: Mode, stops: bool) -> f32 {
        if stops { self.stops.size() } else { self.view.ring.step(mode) }
    }

    /// The variants of frame `i`'s ring, in the mode shown: name, change.
    fn variants(&self, i: usize) -> Vec<(&'static str, Change)> {
        let mode = self.ring_mode();
        let easel = self.ring_easel(i);
        let step = self.ring_step(mode, easel.is_some());
        match mode {
            Mode::Color => {
                let base = self.ring_base(i);
                SECTORS.iter().enumerate().map(|(k, (name, _))| (*name, Change::Balance(moved(base, k, step)))).collect()
            }
            Mode::Tone => {
                let (e, c) = self.tone_base(i);
                let to = |v: f32, lo: f32, hi: f32| super::round(v.clamp(lo, hi)) as f32;
                if let Some(easel) = easel {
                    // Its lighter is less exposure; the grade holds the highlights.
                    let print = |de: f32, dc: f32| {
                        let contrast = if dc == 0.0 { c } else { easel.beside(c, dc > 0.0).unwrap_or(c) };
                        let s = easel.print.settings(easel.now.stops - de * step, contrast);
                        Change::Tone { exposure: to(s.exposure, *EXPOSURE.start(), *EXPOSURE.end()), contrast: to(s.contrast, *CONTRAST.start(), *CONTRAST.end()) }
                    };
                    return TONES.iter().map(|(name, de, dc)| (*name, print(*de, *dc))).collect();
                }
                TONES.iter().map(|(name, de, dc)| (*name, Change::Tone { exposure: to(e + de * step, *EXPOSURE.start(), *EXPOSURE.end()), contrast: to(c + dc * step, *CONTRAST.start(), *CONTRAST.end()) })).collect()
            }
        }
    }

    /// The balance frame `i` is rendered with now.
    fn ring_base(&self, i: usize) -> [f32; 3] {
        let Ok(res) = &self.resolved else { return [0.0; 3] };
        res.frames.get(&self.frames[i].number).unwrap_or(&res.roll).balance.unwrap_or([0.0; 3])
    }

    /// Ask the tiles of frame `i`'s ring, unless they are there or asked.
    fn ask_ring(&mut self, ctx: &egui::Context, i: usize) {
        if self.work.analysis.is_none() || self.work.stale.is_some() || self.work.analysed != self.work.generation.load(Ordering::Relaxed) {
            return;
        }
        let mode = self.ring_mode();
        let stops = self.ring_easel(i).is_some();
        let want = (i, self.work.analysed, mode, self.ring_step(mode, stops).to_bits(), stops);
        if self.view.ring.asked == Some(want) {
            return;
        }
        let (Some(roll), Ok(res)) = (&self.work.analysis, &self.resolved) else { return };
        let f = &self.frames[i];
        let (Some(measured), Some(proxy), Some(k)) = (f.measured.clone(), f.proxy.clone(), self.item_of(i)) else { return };
        let fa = res.frames.get(&f.number).unwrap_or(&res.roll).clone();
        let variants = self
            .variants(i)
            .into_iter()
            .enumerate()
            .map(|(slot, (_, change))| {
                let args = match change {
                    Change::Balance(b) => plenka_roll::settings::ConvertArgs { balance: Some(b), ..fa.clone() },
                    Change::Tone { exposure, contrast } => super::print::with(&fa, Settings { exposure, contrast }),
                };
                work::Variant { slot, args, part: None }
            })
            .collect();
        let frame = self.roll_frames().swap_remove(i);
        let key = self.view.ring.key.fetch_add(1, Ordering::Relaxed) + 1;
        let job = work::RingJob { tiles: work::Tiles::Ring, item: Item { index: i, frame, measured, proxy }, k, roll: roll.clone(), edge: None, variants, key };
        let to = work::ToApp { tx: self.work.tx.clone(), ctx: ctx.clone(), cancel: Default::default() };
        work::ring(job, self.view.ring.key.clone(), to);
        let r = &mut self.view.ring;
        (r.asked, r.failed) = (Some(want), None);
        r.tiles.iter_mut().for_each(|t| *t = None);
    }

    /// A tile rendered (or not) for the ring asked as `key`.
    pub(super) fn ring_tile(&mut self, ctx: &egui::Context, key: u64, slot: usize, result: Result<egui::ColorImage, String>) {
        let r = &mut self.view.ring;
        if key != r.key.load(Ordering::Relaxed) {
            return;
        }
        match result {
            Ok(image) => r.tiles[slot] = Some(ctx.load_texture(format!("ring-{slot}"), image, egui::TextureOptions::LINEAR)),
            Err(e) => r.failed = Some(e),
        }
    }

    /// The ring of frame `i`: the frame as it is in the middle, the
    /// variants around it; a click on one takes its balance.
    pub(super) fn ring_view(&mut self, ui: &mut egui::Ui, i: usize) {
        self.ask_ring(&ui.ctx().clone(), i);
        let room = ui.available_rect_before_wrap();
        ui.allocate_rect(room, egui::Sense::hover());
        let Some(center) = self.frames[i].texture.clone() else {
            ui.put(room, egui::Spinner::new());
            return;
        };
        // Tiles shaped as the frame, three across and three down: the
        // middle one, and the variants on a hexagon (color) or in a grid
        // (tone) around it.
        let mode = self.ring_mode();
        let gap = 12.0;
        let aspect = center.aspect_ratio();
        let tw = ((room.width() - 4.0 * gap) / 3.0).min((room.height() - 4.0 * gap) / 3.0 * aspect).max(16.0);
        let size = egui::vec2(tw, tw / aspect);
        let (dx, dy) = (size.x + gap, size.y + gap);
        let c = room.center();
        let places: Vec<egui::Vec2> = match mode {
            Mode::Color => vec![egui::vec2(dx, 0.0), egui::vec2(dx / 2.0, -dy), egui::vec2(-dx / 2.0, -dy), egui::vec2(-dx, 0.0), egui::vec2(-dx / 2.0, dy), egui::vec2(dx / 2.0, dy)],
            Mode::Tone => TONES.iter().map(|(_, e, c)| egui::vec2(c * dx, -e * dy)).collect(),
        };
        let painter = ui.painter_at(room);
        let cell = egui::Rect::from_center_size(c, size);
        // The pictures' mat under the tiles, with a gap's air around them.
        let all = places.iter().fold(cell, |r, &p| r.union(cell.translate(p)));
        painter.rect_filled(all.expand(gap), 0.0, self.backdrop.color());
        egui::Image::new(&center).paint_at(ui, cell);
        painter.rect_stroke(cell, 0.0, egui::Stroke::new(2.0, ui.visuals().selection.stroke.color), egui::StrokeKind::Outside);
        let now = match mode {
            Mode::Color => Change::Balance(self.ring_base(i)),
            Mode::Tone => {
                let (exposure, contrast) = self.tone_base(i);
                Change::Tone { exposure, contrast }
            }
        };
        super::views::tag(&painter, cell.center_bottom() - egui::vec2(0.0, 6.0), egui::Align2::CENTER_BOTTOM, tr!("Current"));
        ui.interact(cell, ui.scope_id().with("ring-current"), egui::Sense::hover()).on_hover_text(tr!("The frame as it is: {}", self.change_text(i, now)));
        let mut chosen = None;
        for (k, (name, to)) in self.variants(i).into_iter().enumerate() {
            let rect = egui::Rect::from_center_size(c + places[k], size);
            let resp = ui.interact(rect, ui.scope_id().with(("ring", k)), egui::Sense::click());
            let label = t(name);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
            match &self.view.ring.tiles[k] {
                Some(tex) => {
                    egui::Image::new(tex).paint_at(ui, rect);
                }
                None => {
                    painter.rect_filled(rect, 0.0, egui::Color32::from_gray(if ui.visuals().dark_mode { 36 } else { 208 }));
                    egui::Spinner::new().paint_at(ui, egui::Rect::from_center_size(rect.center(), egui::vec2(20.0, 20.0)));
                }
            }
            if resp.hovered() {
                painter.rect_stroke(rect, 0.0, egui::Stroke::new(2.0, ui.visuals().widgets.hovered.fg_stroke.color), egui::StrokeKind::Outside);
            }
            super::views::tag(&painter, rect.center_bottom() - egui::vec2(0.0, 6.0), egui::Align2::CENTER_BOTTOM, label);
            if resp.on_hover_text(tr!("Click to take this: {}", self.change_text(i, to))).clicked() {
                chosen = Some(to);
            }
        }
        if let Some(e) = &self.view.ring.failed {
            super::views::tag(&painter, room.center_top() + egui::vec2(0.0, 8.0), egui::Align2::CENTER_TOP, e);
        }
        if let Some(to) = chosen {
            self.take(i, to);
        }
    }

    /// Frame `i` takes variant `to`: each setting it changes, the frame's
    /// own or the roll's (see [`App::ring_target`]).
    fn take(&mut self, i: usize, to: Change) {
        let mut roll = false;
        // In words before the roll has it: they count from its settings.
        let text = self.change_text(i, to);
        let n = self.frames[i].number;
        let before = self.settings.frames.get(&n).cloned().unwrap_or_default();
        match to {
            Change::Balance(b) => {
                let target = self.ring_target(i, "balance");
                let value = (target.is_some() || b != [0.0; 3]).then(|| toml::Value::String(format!("{},{},{}", b[0], b[1], b[2])));
                self.set(target, "balance", value);
                self.setting_changed("balance", target.map(|_| i));
                roll |= target.is_none();
            }
            Change::Tone { exposure, contrast } => {
                let (e, c) = self.tone_base(i);
                let own = ["exposure", "contrast"].map(|key| self.ring_target(i, key));
                if let Some(easel) = self.ring_easel(i) {
                    // The two together: one alone would move the highlights.
                    // The roll's are those of its own exposure, as many
                    // stops away.
                    let target = own[0].or(own[1]);
                    let s = Settings { exposure, contrast };
                    let s = match (target, self.roll_print()) {
                        (None, Some(whole)) => whole.settings(easel.print.stops(s) - easel.now.stops, contrast),
                        _ => s,
                    };
                    let end = s.exposure.clamp(*EXPOSURE.start(), *EXPOSURE.end());
                    self.set(target, "exposure", Some(toml::Value::Float(super::round(end))));
                    self.set(target, "contrast", Some(toml::Value::Float(super::round(s.contrast))));
                    self.changed(target.map(|_| i));
                    roll = target.is_none();
                } else {
                    self.take_tone(i, [("exposure", e, exposure, own[0]), ("contrast", c, contrast, own[1])]);
                    roll = [(e, exposure, own[0]), (c, contrast, own[1])].iter().any(|(from, to, own)| from != to && own.is_none());
                }
            }
        }
        // The frames selected with it take what became its own.
        let all = self.edited(i);
        if all.len() > 1 {
            let changed = self.spread(i, &before, None);
            self.changed_in(changed);
        }
        self.say(match all.len() {
            _ if roll => tr!("whole roll: {}", text),
            1 => tr!("frame {}: {}", n, text),
            _ => tr!("frames {}: {}", self.numbers_of(&all), text),
        });
    }
}

impl App {
    /// The exposure and the contrast taken each on its own: (key, from, to,
    /// the frame it is for; none, the roll).
    fn take_tone(&mut self, i: usize, all: [(&str, f32, f32, Option<u32>); 2]) {
        for (key, from, to, target) in all {
            if from == to {
                continue;
            }
            // The roll's moves by the same step from its own value.
            let value = match target {
                Some(_) => to,
                None => self.number(None, key).map_or(to, |n| super::round(n.0 + to - from) as f32),
            };
            self.set(target, key, Some(toml::Value::Float(super::round(value))));
            self.setting_changed(key, target.map(|_| i));
        }
    }

    /// A variant of frame `i` in words: its balance, or its exposure and
    /// contrast, in what the ring goes by.
    fn change_text(&self, i: usize, c: Change) -> String {
        match (c, self.ring_easel(i)) {
            (Change::Balance(b), _) => balance_text(b),
            (Change::Tone { exposure, contrast }, Some(easel)) => self.print_text(&easel, Settings { exposure, contrast }),
            (Change::Tone { exposure, contrast }, None) => tr!("exposure {}, contrast {}", format!("{exposure:+.2}"), format!("{contrast:.2}")),
        }
    }
}

/// The names translated, for `every_text_has_its_french`.
#[cfg(test)]
pub(super) fn texts() -> Vec<&'static str> {
    SECTORS.iter().map(|s| s.0).chain(TONES.iter().map(|t| t.0)).collect()
}

/// A balance as the ring writes it: "R +0.1 G 0 B -0.1".
pub(super) fn balance_text(b: [f32; 3]) -> String {
    let one = |v: f32| if v == 0.0 { "0".to_string() } else { format!("{v:+}") };
    format!("R {} G {} B {}", one(b[0]), one(b[1]), one(b[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_keeps_the_brightness() {
        for (k, (name, _)) in SECTORS.iter().enumerate() {
            let b = moved([0.0; 3], k, 0.2);
            let luma: f32 = b.iter().zip(LUMA).map(|(v, l)| v * l).sum();
            assert!(luma.abs() < 0.006, "{name}: {b:?} {luma}");
        }
        // Opposite sectors undo each other.
        assert_eq!(moved(moved([0.1, 0.0, -0.1], 4, 0.1), 1, 0.1), [0.1, 0.0, -0.1]);
        assert_eq!(moved([0.0; 3], 4, 0.1), [-0.01, -0.01, 0.09]);
        // Within the setting's range.
        assert_eq!(moved([1.0, 0.0, 0.0], 0, 0.2)[0], 1.0);
    }

    #[test]
    fn balance_as_text() {
        assert_eq!(balance_text([0.1, 0.0, -0.07]), "R +0.1 G 0 B -0.07");
    }
}
