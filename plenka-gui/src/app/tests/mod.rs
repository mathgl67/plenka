// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The window driven without a screen (kittest).

mod by_hand;
mod crop;
mod export;
mod frame_view;
mod import;
mod keyboard;
mod keys;
mod presets;
mod print;
mod protection;
mod retouch;
mod reference;
mod renumber;
mod roll;
mod scan;
mod selection;
mod settings;
mod shots;
mod steps;
mod zones;

use super::*;
use crate::app::steps::Step;
use crate::scan::Scanned;
use crate::testroll::{bw_roll, synthetic_roll};
use crate::work::Msg;
use egui::accesskit::Role;
use egui_kittest::kittest::{By, NodeT, Queryable};
use egui_kittest::Harness;
use std::time::Duration;

fn harness(dir: PathBuf, render: bool) -> Harness<'static, App> {
    harness_sized(dir, render, egui::vec2(1400.0, 900.0))
}

fn harness_sized(dir: PathBuf, render: bool, size: egui::Vec2) -> Harness<'static, App> {
    let b = Harness::builder().with_size(size);
    let b = if render { b.wgpu() } else { b };
    b.build_eframe(move |cc| App::new(cc, Some(dir)))
}

/// `path` with the system's separator, as the interface shows paths.
fn sep(path: &str) -> String {
    path.replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// `text` with the system's name of the Ctrl key, as the interface shows it.
fn keys(text: &str) -> String {
    text.replace("Ctrl+", if cfg!(target_os = "macos") { "Cmd+" } else { "Ctrl+" })
}

/// Step until `done`, the work running meanwhile; false after 6000 steps,
/// 2 minutes at least: a real roll (`PLENKA_GUI_ROLL`) takes a while.
/// Steps and not a time limit: on a loaded machine or in an instrumented
/// build the steps slow down with the work.
fn stepped_until(h: &mut Harness<'_, App>, done: impl Fn(&Harness<'_, App>) -> bool) -> bool {
    for _ in 0..6000 {
        h.step();
        if done(h) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// Step until every frame shows the newest render of the roll, and the
/// frame view its frame at full size.
fn settle(h: &mut Harness<'_, App>) {
    let settled = stepped_until(h, |h| {
        let a = h.state();
        let detail = a.view.asked.is_none() && a.view.uploading.is_none() && a.detail_wanted(&h.ctx).is_none();
        !a.frames.is_empty() && a.measuring() == 0 && !a.busy() && a.work.analysis.is_some() && detail
    });
    if settled {
        h.step();
        return;
    }
    let a = h.state();
    let shown: Vec<u64> = a.frames.iter().map(|f| f.shown).collect();
    panic!(
        "the roll's previews did not come: generation {}, stale {:?}, measuring {}, shown {shown:?}, log {:?}",
        a.work.generation.load(Ordering::Relaxed),
        a.work.stale,
        a.measuring(),
        a.log
    );
}

/// A drag of the main button from `from` to `to`, in steps.
fn drag(h: &mut Harness<'_, App>, from: egui::Pos2, to: egui::Pos2) {
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.event(egui::Event::PointerMoved(from));
    h.run_steps(1);
    h.event(button(from, true));
    h.run_steps(1);
    for k in 1..=5 {
        h.event(egui::Event::PointerMoved(from + (to - from) * k as f32 / 5.0));
        h.run_steps(1);
    }
    h.event(button(to, false));
    h.run_steps(2);
}

/// Step until `done`, or fail saying `what` did not come.
fn wait(h: &mut Harness<'_, App>, what: &str, done: impl Fn(&App) -> bool) {
    if stepped_until(h, |h| done(h.state())) {
        return;
    }
    panic!("{what}: {:?} {:?}", h.state().scan.status, h.state().log);
}

/// A notch of the wheel, up (`lines` > 0) or down.
fn wheel(lines: f32, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, lines),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers,
    }
}

/// Step until the ring's variants are rendered.
fn ring_rendered(h: &mut Harness<'_, App>) {
    wait(h, "the ring's variants", |a| a.view.ring.ready(a.ring_mode()));
    h.step();
}

/// Recompute, in the menu of the roll in `d`.
fn recompute(h: &mut Harness<'_, App>, d: &Path) {
    open_roll_menu(h, d);
    h.get_by_label("Recompute").click();
}

/// The menu of the roll in `d`, by its name in the bar.
fn open_roll_menu(h: &mut Harness<'_, App>, d: &Path) {
    let name = super::shortened(&d.file_name().unwrap().to_string_lossy());
    h.get(By::new().role(Role::Button).label(&name)).click();
    h.run_steps(2);
}

/// `item`, in the bar's menu `menu`.
fn in_menu(h: &mut Harness<'_, App>, menu: &str, item: &str) {
    h.get(By::new().role(Role::Button).label(menu)).click();
    h.run_steps(3);
    // Its key may be beside it.
    h.get_by_label_contains(item).click();
    h.run_steps(3);
}

/// Export the whole roll, as the tab's button does.
fn export_roll(h: &mut Harness<'_, App>) {
    let ctx = h.ctx.clone();
    h.state_mut().ask_export(&ctx);
    h.run_steps(1);
}

/// Unfold these groups of the settings.
fn unfold(h: &mut Harness<'_, App>, groups: &[&str]) {
    for g in groups {
        h.get_by_role_and_label(Role::Button, g).scroll_to_me();
        h.run_steps(20);
        h.get_by_role_and_label(Role::Button, g).click();
        h.run_steps(2);
    }
}

/// To the sheet, no frame selected: the roll's settings.
fn to_the_roll(h: &mut Harness<'_, App>) {
    go(h, Step::Sheet);
    h.state_mut().select_none();
    h.run_steps(2);
    assert_eq!(h.state().panel.target, Target::Roll);
}

/// Go to `step`, as its button in the left column does.
fn go(h: &mut Harness<'_, App>, step: Step) {
    let ctx = h.ctx.clone();
    h.state_mut().go(&ctx, step);
    h.run_steps(2);
}
