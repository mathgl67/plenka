// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Scan screen with a camera driven by USB (`plenka_roll::camera::drive`): its live
//! view, its exposure and its focus, each picture taken joining the roll. What is done once
//! for the roll (focus, exposure) is in two parts that fold once they are right; what is done
//! for each frame is under the panel, always at the same place.

use super::{Job, ScanScreen};
use crate::app::in_words;
use crate::i18n::tr;
use crate::look;
use crate::widgets::{self, segmented, Segment};
use crate::work::Slot;
use eframe::egui;
use plenka_drivers::ptp::{Abilities, Choices, Dial};
use plenka_roll::camera::{step, Compared, Do, Exposed, Found, Levels, State, Tilt, Told, Verdict, STOPS, WELL};
use std::path::PathBuf;
use std::sync::mpsc::Sender;

/// The part magnified for a click on the live view: a pixel of the picture is one there.
const ONE_TO_ONE: u32 = 640;
/// What a press of a dial's buttons changes, stops.
const THIRD: f64 = 1.0 / 3.0;
const STOP: f64 = 1.0;

/// A camera being driven.
pub struct Tether {
    ask: Sender<Do>,
    /// Where its live view arrives.
    slot: Slot,
    state: Option<State>,
    /// The values asked for that the camera does not tell yet: shown, and stepped from.
    wanted: Vec<(Dial, u32)>,
    by: f64,
    /// Whether the focus' part, then the exposure's, is unfolded.
    open: [bool; 2],
    texture: Option<egui::TextureHandle>,
    /// How sharp the live view is, evened out, and at best since it was last begun again.
    sharp: f32,
    best: f32,
    focus: Focus,
    /// The film's sides are being compared; how they were, until the focus is searched again.
    comparing: bool,
    compared: Option<Compared>,
    /// How the last picture was exposed.
    levels: Option<Levels>,
    /// The exposure being searched: the pictures it took.
    aiming: Option<usize>,
    /// How that search ended, until something is changed.
    aimed: Option<Exposed>,
    magnify: Option<u32>,
    pub positive: bool,
    pub shooting: bool,
    /// What the camera said last that is not usual.
    note: Option<String>,
    pub last: Last,
}

/// The last picture that joined the roll.
#[derive(Default)]
pub struct Last {
    /// Its number and its scan.
    pub frame: Option<(u32, PathBuf)>,
    /// How the last one taken is exposed.
    verdict: Option<Verdict>,
    /// Its positive, once there is one.
    pub picture: Option<egui::TextureHandle>,
}

/// What is known of the focus.
#[derive(Clone, Copy, PartialEq)]
enum Focus {
    /// Never searched, or the lens moved since.
    Unknown,
    Searching,
    /// Searched, the lens left at its best; the sharpness then, once it is seen, with how many views.
    Sharp(f32, u32),
    /// The picture is no longer the one it was searched on.
    Changed,
    Nothing,
    Lost,
}

/// The live view's sharpness is even after so many views; it has changed from this share.
const EVEN: u32 = 15;
const CHANGED: f32 = 0.08;

impl Tether {
    pub fn new(ask: Sender<Do>, slot: Slot, positive: bool) -> Tether {
        Tether { ask, slot, state: None, wanted: Vec::new(), by: THIRD, open: [true; 2], texture: None, sharp: 0.0, best: 0.0, focus: Focus::Unknown, comparing: false, compared: None, levels: None, aiming: None, aimed: None, magnify: None, positive, shooting: false, note: None, last: Last::default() }
    }

    fn ask(&mut self, what: Do) {
        self.note = None;
        // Its end is told by itself.
        let _ = self.ask.send(what);
    }

    fn set(&mut self, dial: Dial, to: u32) {
        self.wanted.retain(|w| w.0 != dial);
        self.wanted.push((dial, to));
        self.aimed = None;
        self.ask(Do::Set(dial, to));
    }

    /// The camera's state, on the values asked for.
    fn now(&self) -> Option<State> {
        let mut s = self.state.clone()?;
        for (dial, c) in &mut s.dials {
            if let Some(w) = self.wanted.iter().find(|w| w.0 == *dial) {
                c.now = w.1;
            }
        }
        Some(s)
    }

    /// Whether the camera has nothing else under way.
    fn free(&self) -> bool {
        self.state.is_some() && !self.shooting && self.focus != Focus::Searching && self.aiming.is_none()
    }

    /// What the camera lets do from here.
    fn can(&self) -> Abilities {
        self.state.as_ref().map(|s| s.can).unwrap_or_default()
    }

    fn magnify(&mut self, wide: Option<u32>) {
        (self.magnify, self.sharp, self.best) = (wide, 0.0, 0.0);
        if let Focus::Sharp(..) = self.focus {
            self.focus = Focus::Sharp(0.0, 0);
        }
        self.ask(Do::Magnify(wide));
    }

    /// The latest live view, if one came since the last time.
    fn follow(&mut self, ctx: &egui::Context) {
        let Some(s) = self.slot.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
        // One of before the magnifier changed says nothing of the sharpness now.
        if self.magnify.is_none() == (s.shown == s.whole) {
            self.sharp = if self.sharp == 0.0 { s.sharpness } else { self.sharp * 0.7 + s.sharpness * 0.3 };
            self.best = self.best.max(self.sharp);
            self.focus = match self.focus {
                Focus::Sharp(_, n) if n < EVEN => Focus::Sharp(self.sharp, n + 1),
                Focus::Sharp(then, _) if (self.sharp / then.max(1e-6) - 1.0).abs() > CHANGED => Focus::Changed,
                same => same,
            };
        }
        let image = egui::ColorImage::from_rgb([s.width, s.height], &s.rgb);
        match &mut self.texture {
            Some(t) => t.set(image, egui::TextureOptions::LINEAR),
            None => self.texture = Some(ctx.load_texture("live-view", image, egui::TextureOptions::LINEAR)),
        }
    }
}

/// A dial's name.
fn name(dial: Dial) -> &'static str {
    match dial {
        Dial::Aperture => tr!("Aperture"),
        Dial::Shutter => tr!("Shutter"),
        Dial::Iso => tr!("ISO"),
    }
}

impl ScanScreen {
    /// Whether a camera is driven.
    pub fn driving(&self) -> bool {
        self.camera.tether.is_some()
    }

    /// What the camera driven has `dial` on, for the tests.
    #[cfg(test)]
    pub fn dial(&self, dial: Dial) -> Option<u32> {
        self.camera.tether.as_ref()?.state.as_ref()?.dials.iter().find(|(d, _)| *d == dial).map(|(_, c)| c.now)
    }

    /// Whether a picture asked of the camera has not come yet, for the tests.
    #[cfg(test)]
    pub fn shooting(&self) -> bool {
        self.camera.tether.as_ref().is_some_and(|t| t.shooting)
    }

    /// Release the camera driven.
    pub fn shoot(&mut self) {
        self.release(Do::Shoot);
    }

    fn release(&mut self, what: Do) {
        if let Some(t) = self.camera.tether.as_mut().filter(|t| t.free()) {
            t.shooting = true;
            if what != Do::Shoot {
                t.aimed = None;
            }
            t.aiming = (what == Do::Expose).then_some(1);
            t.ask(what);
        }
    }

    pub fn camera_told(&mut self, told: Told) {
        let Some(t) = &mut self.camera.tether else { return };
        match told {
            Told::State(s) => {
                t.wanted.retain(|w| s.dials.iter().any(|(d, c)| *d == w.0 && c.now != w.1));
                t.state = Some(s);
            }
            Told::Shooting(on) => t.shooting = on,
            Told::Exposed(how) => {
                (t.aiming, t.aimed) = (None, Some(how));
                t.open[1] = how != Exposed::Right;
            }
            Told::Levels { levels, test } => {
                let verdict = levels.verdict(0.0);
                if !test {
                    t.last.verdict = Some(verdict);
                    // A picture since: how the search ended is no longer how things are.
                    t.aimed = None;
                }
                // Never folded by a dial: its buttons would go away under the pointer.
                match &mut t.aiming {
                    // Its end says it.
                    Some(n) if test => *n += 1,
                    _ => t.open[1] = verdict != Verdict::Right,
                }
                t.levels = Some(levels);
            }
            Told::Searching => t.focus = Focus::Searching,
            Told::Searched(found) => {
                (t.sharp, t.best) = (0.0, 0.0);
                t.focus = match found {
                    Found::Sharp => Focus::Sharp(0.0, 0),
                    Found::Nothing => Focus::Nothing,
                    Found::Lost => Focus::Lost,
                    Found::Stopped => Focus::Unknown,
                };
                t.comparing = false;
                // What the comparison says is to be read.
                t.open[0] = found != Found::Sharp || t.compared.is_some();
            }
            Told::Compared(c) => (t.comparing, t.compared) = (false, Some(c)),
            Told::AtTheEnd => t.note = Some(tr!("The lens is at the end of its travel").into()),
            Told::Trouble(e) => {
                t.wanted.clear();
                t.note = Some(in_words(&e));
            }
            Told::Seen(_) | Told::Taken(_) => {}
        }
    }

    /// The camera's focus and its exposure, set once for the roll.
    pub(super) fn tether_controls(&mut self, ui: &mut egui::Ui) {
        let Some(t) = &mut self.camera.tether else { return };
        t.follow(ui.ctx());
        let Some(state) = t.now() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr!("connecting to the camera"));
            });
            return;
        };
        let mut stop = false;
        ui.horizontal(|ui| {
            // Some do not tell it.
            let told = if state.battery.is_empty() { state.model.clone() } else { tr!("{}, battery {}", state.model, state.battery).to_string() };
            ui.label(told);
            stop = widgets::at_the_end(ui, tr!("Disconnect"), tr!("The camera gets its own settings back; the pictures taken are kept"));
        });
        match (state.mode.as_str(), state.was.as_str()) {
            ("", _) => {}
            ("M", "M" | "") => drop(ui.label(egui::RichText::new(tr!("Mode M")).weak())),
            ("M", was) => drop(ui.label(egui::RichText::new(tr!("Mode M, set by plenka (the camera is on {})", was)).weak())),
            (mode, _) => drop(crate::app::notice::warning(ui, tr!("The camera is on {}, not on M: it changes the exposure by itself. Turn its dial to M", mode))),
        }
        if state.auto_iso {
            crate::app::notice::warning(ui, tr!("Its automatic ISO is on: turn it off on the camera, or each frame is exposed differently"));
        }
        let (told, mark) = focused(t);
        // Without live view nothing is known of it here: the exposure is the only part.
        let first = usize::from(state.can.live_view);
        if state.can.live_view && part(ui, 1, tr!("Focus"), told, mark, &mut t.open[0]) {
            focus(ui, t);
        }
        let (told, mark) = exposed(t, &state);
        if part(ui, first + 1, tr!("Exposure"), &told, mark, &mut t.open[1]) {
            if let Some(what) = exposure(ui, t, &state) {
                self.release(what);
            }
        } else {
            let all: Vec<String> = state.dials.iter().map(|(d, c)| if *d == Dial::Iso { format!("ISO {}", d.told(c.now)) } else { d.told(c.now) }).collect();
            ui.label(egui::RichText::new(all.join(", ")).weak());
        }
        if stop {
            self.stop();
        }
    }

    /// The scan of the last picture taken, until its positive is shown.
    pub fn last_taken(&self) -> Option<&std::path::Path> {
        let last = &self.camera.tether.as_ref()?.last;
        last.frame.as_ref().filter(|_| last.picture.is_none()).map(|f| &*f.1)
    }

    pub fn show_taken(&mut self, picture: egui::TextureHandle) {
        if let Some(t) = &mut self.camera.tether {
            t.last.picture = Some(picture);
        }
    }

    /// Under the panel: the last frame, then the release, the lowest so that nothing moves it.
    pub(super) fn tether_foot(&mut self, ui: &mut egui::Ui) {
        const PICTURE: egui::Vec2 = egui::vec2(66.0, 44.0);
        let (taken, importing) = if let Some(Job::Watch { taken, now, .. }) = &self.job { (*taken, now.is_some()) } else { (0, false) };
        let there = self.there().map_or(0, |t| t.last);
        let Some(t) = &self.camera.tether else { return };
        if let Some(note) = &t.note {
            crate::app::notice::warning(ui, note.clone());
        }
        self.status_line(ui);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(PICTURE, egui::Sense::hover());
            ui.painter().rect_filled(rect, look::CORNER, ui.visuals().extreme_bg_color);
            if let Some(p) = &t.last.picture {
                let size = p.resolution_vec2();
                let size = size * (rect.width() / size.x).min(rect.height() / size.y);
                egui::Image::new((p.id(), size)).paint_at(ui, egui::Rect::from_center_size(rect.center(), size));
            }
            ui.vertical(|ui| {
                match &t.last.frame {
                    _ if importing => drop(ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr!("the picture joins the roll"));
                    })),
                    None => drop(ui.label(egui::RichText::new(tr!("no picture taken yet")).weak())),
                    Some((n, _)) => {
                        ui.label(tr!("Frame {} taken", n));
                        if let Some(v) = t.last.verdict {
                            let (told, mark) = in_short(v);
                            ui.label(egui::RichText::new(told).color(if mark == Mark::Wrong { ui.visuals().warn_fg_color } else { ui.visuals().weak_text_color() }));
                        }
                    }
                }
                if taken > 1 {
                    ui.label(egui::RichText::new(tr!("{} pictures taken", taken)).weak().small());
                }
            });
        });
        let next = there.max(t.last.frame.as_ref().map_or(0, |f| f.0)) + 1;
        let text = match () {
            () if t.shooting => tr!("Taking the picture…").to_string(),
            // Its number is not known yet.
            () if importing => tr!("Take the picture").to_string(),
            () => tr!("Take frame {}", next),
        };
        let hover = crate::keymap::hint(tr!("The frame joins the roll, inverted; the camera's own button does the same"), crate::keymap::Act::Scan);
        if widgets::primary_button(ui, t.free(), &text, true).on_hover_text(hover).clicked() {
            self.shoot();
        }
    }

    /// The live view, in the middle of the window.
    pub(super) fn tether_ui(&mut self, ui: &mut egui::Ui) {
        let Some(t) = &mut self.camera.tether else { return };
        t.follow(ui.ctx());
        if t.can().live_view {
            view_bar(ui, t);
            ui.add_space(look::TIGHT);
        }
        let can = t.can();
        if t.state.is_some() && !can.live_view {
            ui.centered_and_justified(|ui| ui.label(tr!("This camera shows no live view here: frame and focus on its own screen.")));
            return;
        }
        let Some(texture) = &t.texture else {
            ui.centered_and_justified(|ui| ui.spinner());
            return;
        };
        let (room, size) = (ui.available_rect_before_wrap(), texture.resolution_vec2());
        let scale = (room.width() / size.x).min(room.height() / size.y);
        let at = egui::Rect::from_center_size(room.center(), size * scale);
        let shown = ui.put(at, egui::Image::new((texture.id(), at.size())).sense(if can.magnifier { egui::Sense::click() } else { egui::Sense::hover() }));
        let shown = if can.magnifier { shown.on_hover_text(tr!("Click: its middle magnified, or the whole picture")) } else { shown };
        if t.shooting {
            ui.put(egui::Rect::from_center_size(at.center(), egui::Vec2::splat(48.0)), egui::Spinner::new().size(48.0));
        }
        if shown.clicked() {
            t.magnify(if t.magnify.is_none() { Some(ONE_TO_ONE) } else { None });
        }
    }
}

/// How the live view is shown, over it.
fn view_bar(ui: &mut egui::Ui, t: &mut Tether) {
    ui.horizontal(|ui| {
        let mut wide = t.magnify;
        let of = [
            Segment::new(None, tr!("Whole")),
            Segment::new(Some(1920), "3x"),
            Segment::new(Some(960), "6x"),
            Segment::new(Some(ONE_TO_ONE), "1:1").hover(tr!("A pixel of the picture is one of the live view: focus on the film's grain")),
        ];
        if t.can().magnifier {
            if segmented(ui, &mut wide, &of, false) {
                t.magnify(wide);
            }
            ui.add_space(look::GAP);
        }
        widgets::checkbox(ui, &mut t.positive, tr!("As a positive")).on_hover_text(tr!("The film's picture inverted, to frame it: its colors are not those of the scan"))
            .changed().then(|| t.ask(Do::Positive(t.positive)));
    });
}

/// How a part of the panel stands.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    ToDo,
    Right,
    Wrong,
}

/// The title of the panel's part `n`, how it stands at the right; the whole of it folds and
/// unfolds the part. Whether it is open.
fn part(ui: &mut egui::Ui, n: usize, title: &str, told: &str, mark: Mark, open: &mut bool) -> bool {
    ui.add_space(look::GAP);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{title}: {told}")));
    let v = ui.visuals();
    let (painter, strong) = (ui.painter(), v.strong_text_color());
    if resp.hovered() {
        painter.rect_filled(rect, look::CORNER, v.widgets.hovered.weak_bg_fill);
    }
    let at = egui::pos2(rect.left() + 10.0, rect.center().y);
    let (fill, color) = if mark == Mark::ToDo { (v.selection.bg_fill, v.selection.stroke.color) } else { (v.widgets.inactive.weak_bg_fill, v.text_color()) };
    painter.circle_filled(at, 9.0, fill);
    match mark {
        // Drawn: no font to have it.
        Mark::Right => drop(painter.line([(-4.0, 0.0), (-1.0, 3.5), (4.5, -3.5)].map(|(x, y)| at + egui::vec2(x, y)).to_vec(), egui::Stroke::new(1.8, color))),
        Mark::ToDo => drop(painter.text(at, egui::Align2::CENTER_CENTER, n, egui::FontId::proportional(look::SMALL), color)),
        Mark::Wrong => drop(painter.text(at, egui::Align2::CENTER_CENTER, "!", egui::FontId::proportional(look::TEXT), v.warn_fg_color)),
    }
    let font = egui::FontId::proportional(look::TEXT);
    painter.text(egui::pos2(rect.left() + 26.0, at.y), egui::Align2::LEFT_CENTER, title, font.clone(), strong);
    // Pointing right (folded) or down.
    let c = egui::pos2(rect.right() - 8.0, at.y);
    let arrow = if *open { [(-4.0, -2.5), (4.0, -2.5), (0.0, 3.0)] } else { [(-2.5, -4.0), (3.0, 0.0), (-2.5, 4.0)] };
    painter.add(egui::Shape::convex_polygon(arrow.map(|(x, y)| c + egui::vec2(x, y)).to_vec(), v.text_color(), egui::Stroke::NONE));
    let color = match mark {
        Mark::ToDo => v.weak_text_color(),
        Mark::Right => strong,
        Mark::Wrong => v.warn_fg_color,
    };
    painter.text(egui::pos2(rect.right() - 20.0, at.y), egui::Align2::RIGHT_CENTER, told, font, color);
    if resp.clicked() {
        *open = !*open;
    }
    ui.add_space(look::TIGHT);
    *open
}

/// Whether the film is sharp, in short.
fn focused(t: &Tether) -> (&'static str, Mark) {
    match t.focus {
        _ if t.can().focus.is_none() => (tr!("By the lens' ring"), Mark::ToDo),
        Focus::Sharp(..) | Focus::Changed if matches!(t.compared, Some(Compared::Sides(s)) if leans(s)) => (tr!("Film not parallel"), Mark::Wrong),
        Focus::Searching => (tr!("focusing"), Mark::ToDo),
        Focus::Sharp(..) => (tr!("Sharp"), Mark::Right),
        Focus::Unknown => (tr!("Not checked"), Mark::ToDo),
        Focus::Changed => (tr!("Sharp, then the picture changed"), Mark::Right),
        Focus::Nothing | Focus::Lost => (tr!("Not sharp"), Mark::Wrong),
    }
}

fn focus(ui: &mut egui::Ui, t: &mut Tether) {
    match t.focus {
        Focus::Searching => drop(ui.horizontal(|ui| {
            ui.spinner();
            ui.label(if t.comparing { tr!("comparing the sides: do not touch the stand") } else { tr!("focusing: do not touch the stand") });
        })),
        Focus::Nothing => drop(crate::app::notice::warning(ui, tr!("Nothing to focus on in the middle: put a detail of the film there, or bring the focus near it by hand"))),
        Focus::Lost => drop(crate::app::notice::warning(ui, tr!("Not sharp: the search failed, try again"))),
        Focus::Changed => drop(ui.label(egui::RichText::new(tr!("As after another frame is put in place. If the stand moved, focus again")).weak())),
        Focus::Unknown | Focus::Sharp(..) => {}
    }
    if t.focus == Focus::Searching && wide(ui, true, tr!("Stop")).on_hover_text(tr!("The lens stays where it is: focus again")).clicked() {
        t.ask(Do::Enough);
    }
    let free = t.free();
    let Some(steps) = t.can().focus else {
        ui.label(egui::RichText::new(tr!("The focus of this camera is not set from here: turn the lens' ring.")).weak());
        sharpness(ui, t);
        return;
    };
    if wide(ui, free, tr!("Focus")).on_hover_text(tr!("The lens is moved to both sides of the sharpest place, then left there: on the film's grain, in the middle of the picture. About 20 seconds")).clicked() {
        (t.focus, t.compared) = (Focus::Searching, None);
        t.ask(Do::Search);
    }
    let sharp = matches!(t.focus, Focus::Sharp(..) | Focus::Changed);
    let hover = tr!("Whether the film is parallel to the sensor, to set the stand up: the lens goes through the focus, and where each side is sharpest is compared. Put a frame with detail up to its edges. About 40 seconds");
    if wide(ui, free && sharp, tr!("Check the parallelism")).on_hover_text(hover).on_disabled_hover_text(tr!("Focus first")).clicked() {
        (t.focus, t.comparing, t.compared) = (Focus::Searching, true, None);
        t.ask(Do::Compare);
    }
    sides(ui, t.compared);
    egui::CollapsingHeader::new(tr!("By hand")).id_salt("camera-by-hand").show(ui, |ui| {
        ui.add_enabled_ui(free, |ui| ui.horizontal(|ui| {
            ui.label(tr!("Nearer"));
            let nearer = steps.by_hand.iter().map(|s| -s).zip(["<<<", "<<", "<"]);
            for (steps, text) in nearer.chain(steps.by_hand.iter().rev().copied().zip([">", ">>", ">>>"])) {
                let hover = if steps < 0 { tr!("Nearer, by {} steps of the lens' motor", -steps) } else { tr!("Further, by {} steps of the lens' motor", steps) };
                if ui.button(text).on_hover_text(hover).clicked() {
                    t.focus = Focus::Unknown;
                    t.ask(Do::Focus(steps));
                }
            }
            ui.label(tr!("Further"));
        }));
        sharpness(ui, t);
    });
}

/// How sharp the live view is, to focus by hand.
fn sharpness(ui: &mut egui::Ui, t: &mut Tether) {
    let share = if t.best > 0.0 { t.sharp / t.best } else { 0.0 };
    let bar = ui.add(egui::ProgressBar::new(share).text(tr!("sharpness: {} % of the best seen", (share * 100.0).round())));
    if bar.interact(egui::Sense::click()).on_hover_text(tr!("To focus by hand, with the arrows or the lens' ring: go past the highest, then come back to it. Click: begin again")).clicked() {
        (t.sharp, t.best) = (0.0, 0.0);
    }
}

/// Whether a side is further than allowed.
fn leans(t: Tilt) -> bool {
    [t.across, t.down].iter().flatten().any(|v| v.abs() > 1.0)
}

/// How the film's sides compare, a line each way: what is to be moved on the stand.
fn sides(ui: &mut egui::Ui, compared: Option<Compared>) {
    let t = match compared {
        Some(Compared::Sides(t)) => t,
        Some(Compared::Nothing) => return drop(crate::app::notice::warning(ui, tr!("Too little detail on the sides to compare them: put another frame there"))),
        Some(Compared::Stopped) | None => return,
    };
    let times = |v: f32| format!("{:.1}", v.abs());
    let across = t.across.map(|v| match v {
        v if v > 1.0 => (tr!("The right is further from the camera than the left: {} times what is allowed", times(v)), true),
        v if v < -1.0 => (tr!("The left is further from the camera than the right: {} times what is allowed", times(v)), true),
        _ => (tr!("Left and right: parallel").into(), false),
    });
    let down = t.down.map(|v| match v {
        v if v > 1.0 => (tr!("The bottom is further from the camera than the top: {} times what is allowed", times(v)), true),
        v if v < -1.0 => (tr!("The top is further from the camera than the bottom: {} times what is allowed", times(v)), true),
        _ => (tr!("Top and bottom: parallel").into(), false),
    });
    for line in [across.unwrap_or_else(|| (tr!("Left and right: too little detail to tell").into(), false)), down.unwrap_or_else(|| (tr!("Top and bottom: too little detail to tell").into(), false))] {
        match line {
            (told, true) => drop(crate::app::notice::warning(ui, told)),
            (told, false) => drop(ui.label(told)),
        }
    }
    if leans(t) {
        ui.label(egui::RichText::new(tr!("The sides are those of the live view. Move the film or the camera, then check again")).weak());
    }
}

/// A button across the panel, beside the screen's main one.
fn wide(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    let size = egui::vec2(ui.available_width(), 26.0);
    ui.add_enabled_ui(enabled, |ui| ui.add_sized(size, egui::Button::new(text))).inner
}

fn in_short(v: Verdict) -> (String, Mark) {
    match v {
        Verdict::Right => (tr!("Well exposed").into(), Mark::Right),
        Verdict::Under(by) => (tr!("Underexposed by {} EV", format!("{by:.1}")), Mark::Wrong),
        Verdict::Over(by) => (tr!("Overexposed by {} EV", format!("{by:.1}")), Mark::Wrong),
        Verdict::Burnt => (tr!("Overexposed").into(), Mark::Wrong),
        Verdict::Unknown => (tr!("To test again").into(), Mark::ToDo),
    }
}

/// How the last picture was exposed, or would be with the settings changed since, in short.
fn exposed(t: &Tether, state: &State) -> (String, Mark) {
    if t.aiming.is_some() {
        return (tr!("being set").into(), Mark::ToDo);
    }
    t.levels.as_ref().map_or_else(|| (tr!("Not measured yet").into(), Mark::ToDo), |l| in_short(l.verdict(l.shift(state))))
}

/// The exposure's part; the pictures it asks for.
fn exposure(ui: &mut egui::Ui, t: &mut Tether, state: &State) -> Option<Do> {
    let free = t.free();
    let mut better = None;
    if let Some(l) = &t.levels {
        let shift = l.shift(state);
        spread(ui, l, shift);
        match l.verdict(shift) {
            _ if t.aiming.is_some() => {}
            Verdict::Burnt => drop(crate::app::notice::warning(ui, tr!("Overexposed: the film's clearest parts are lost"))),
            Verdict::Unknown => drop(ui.label(egui::RichText::new(tr!("It was overexposed: test the new settings")).weak())),
            _ => {}
        }
        better = l.better(state);
    } else {
        ui.label(egui::RichText::new(tr!("Put a part of the film with its clear edge under the lens, then set the exposure: it is then kept for the whole roll")).weak());
    }
    match t.aimed {
        Some(Exposed::Dark(by)) => drop(crate::app::notice::warning(ui, tr!("Too dark by {} EV at the slowest speed: open the aperture, raise the ISO or the light, then set it again", format!("{by:.1}")))),
        Some(Exposed::Bright) => drop(crate::app::notice::warning(ui, tr!("Still too bright: close the aperture, lower the ISO or the light, then set it again"))),
        _ => {}
    }
    let mut what = None;
    if let Some(n) = t.aiming {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(tr!("setting the exposure: picture {}", n));
            if widgets::at_the_end(ui, tr!("Stop"), tr!("The shutter speed is put back")) {
                t.ask(Do::Enough);
            }
        });
    } else {
        let can = free && state.dials.iter().any(|(d, c)| *d == Dial::Shutter && c.free);
        if wide(ui, can, tr!("Set the exposure")).on_hover_text(tr!("The shutter speed that suits the film is searched by a few pictures, 5 at most, which do not join the roll. Aperture and ISO are not changed")).clicked() {
            what = Some(Do::Expose);
        }
    }
    if let Some(v) = better.filter(|_| t.aiming.is_none() && t.aimed.is_none())
        && wide(ui, free, &tr!("Set the shutter to {}", Dial::Shutter.told(v))).clicked()
    {
        t.set(Dial::Shutter, v);
    }
    if t.aiming.is_none() && wide(ui, free, tr!("Test without changing anything")).on_hover_text(tr!("A picture is taken and measured, then dropped: it does not join the roll")).clicked() {
        what = Some(Do::Test);
    }
    ui.add_space(look::GAP);
    ui.horizontal(|ui| {
        name_cell(ui, tr!("Step"));
        segmented(ui, &mut t.by, &[Segment::new(THIRD, tr!("1/3 stop")), Segment::new(STOP, tr!("1 stop"))], true);
    });
    for (dial, c) in &state.dials {
        dial_row(ui, t, *dial, c);
    }
    what
}

/// The names of the rows, all as wide.
fn name_cell(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.allocate_ui_with_layout(egui::vec2(70.0, ui.spacing().interact_size.y), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(70.0);
        ui.label(text)
    }).inner
}

/// The light of the last picture, `shift` stops brighter, up to the sensor's most on the
/// right; where the clearest parts are to be is lit.
fn spread(ui: &mut egui::Ui, l: &Levels, shift: f32) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 56.0), egui::Sense::hover());
    let (v, painter) = (ui.visuals(), ui.painter_at(rect));
    painter.rect_filled(rect, look::CORNER, v.extreme_bg_color);
    let at = |stops: f32| rect.right() + rect.width() * stops / STOPS as f32;
    painter.rect_filled(egui::Rect::from_x_y_ranges(at(WELL[0])..=at(WELL[1]), rect.y_range()), 0.0, look::accent(v.dark_mode).0.gamma_multiply(0.35));
    painter.text(egui::pos2((at(WELL[0]) + at(WELL[1])) / 2.0, rect.top() + 2.0), egui::Align2::CENTER_TOP, tr!("target"), egui::FontId::proportional(look::SMALL), v.text_color());
    for s in 1..STOPS {
        painter.vline(at(-(s as f32)), rect.y_range(), egui::Stroke::new(1.0, v.weak_text_color().gamma_multiply(0.2)));
    }
    for (n, color) in l.spread.iter().zip(look::channels(v.dark_mode)) {
        let part = STOPS as f32 / n.len().max(1) as f32;
        // The square root: the little there is of the clearest is seen too. Past the most, it is lost.
        let line = n.iter().enumerate().map(|(k, y)| egui::pos2(at(((k as f32 + 0.5) * part - STOPS as f32 + shift).min(0.0)), rect.bottom() - 1.0 - y.sqrt() * (rect.height() - 6.0))).collect();
        painter.add(egui::Shape::line(line, egui::Stroke::new(1.5, color)));
    }
    resp.on_hover_text(tr!("The raw values of the last picture, a line each stop, up to the sensor's most on the right. The film's clearest parts are to end in the lit band. It moves with the settings: what a picture would give now"));
}

/// A dial: less light, its values, more light.
fn dial_row(ui: &mut egui::Ui, t: &mut Tether, dial: Dial, c: &Choices) {
    const BUTTON: egui::Vec2 = egui::vec2(28.0, 0.0);
    ui.horizontal(|ui| {
        let label = name_cell(ui, name(dial));
        // Searching the focus, the camera sets what is asked only after.
        let enabled = c.free && t.free();
        let mut to = None;
        let mut press = |ui: &mut egui::Ui, text: &str, name: String, stops: f64| {
            let v = step(dial, c, stops);
            let r = ui.add_enabled(enabled && v.is_some(), egui::Button::new(text).min_size(BUTTON));
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled && v.is_some(), &name));
            let r = if let Some(v) = v { r.on_hover_text(format!("{name}: {}", dial.told(v))) } else { r };
            if r.clicked() {
                to = v;
            }
        };
        press(ui, "-", tr!("{}, less light", name(dial)), -t.by);
        let middle = ui.available_width() - BUTTON.x - ui.spacing().item_spacing.x;
        let mut chosen = None;
        ui.add_enabled_ui(enabled, |ui| {
            egui::ComboBox::from_id_salt(name(dial)).width(middle).selected_text(dial.told(c.now)).show_ui(ui, |ui| {
                // Bulb would never end.
                for &v in c.all.iter().filter(|&&v| dial.number(v).is_some()) {
                    if ui.selectable_label(v == c.now, dial.told(v)).clicked() && v != c.now {
                        chosen = Some(v);
                    }
                }
            }).response.labelled_by(label.id);
        });
        press(ui, "+", tr!("{}, more light", name(dial)), t.by);
        if let Some(v) = to.or(chosen) {
            t.set(dial, v);
        }
    });
}
