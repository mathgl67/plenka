// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The actions that come without a key: what was only in a menu or a button.
//! Given one (F1), or asked in the palette, each does what its button does;
//! what cannot be done (`App::can`) says why.

use super::print::Vary;
use super::selection::{Marked, Showing};
use super::{help, App};
use crate::i18n::tr;
use crate::keymap::{Act, ENTRIES};
use crate::{look, widgets};
use eframe::egui;

impl App {
    pub(super) fn more_keys(&mut self, ctx: &egui::Context) {
        for e in ENTRIES.iter().filter(|e| e.more) {
            if self.pressed(ctx, e.act) {
                match self.can(e.act) {
                    Ok(()) => self.do_more(ctx, e.act),
                    Err(why) => self.say(tr!("{}: {}", e.name(), why)),
                }
                return;
            }
        }
    }

    fn do_more(&mut self, ctx: &egui::Context, act: Act) {
        use Act::*;
        let marked = |act| match act {
            SelectOwn => Marked::Own,
            SelectApart => Marked::Apart,
            SelectDusty => Marked::Dusty,
            SelectSoft => Marked::Soft,
            _ => Marked::Rejected,
        };
        let all = self.selection();
        let frame = self.selected.filter(|&i| i < self.frames.len());
        match act {
            InvertSelection => self.invert_selection(),
            SelectOwn | SelectApart | SelectDusty | SelectSoft | SelectRejected => self.select_marked(marked(act)),
            ShowAll => self.showing = Showing::All,
            ShowKept => self.showing = Showing::Kept,
            ShowRejected => self.showing = Showing::Rejected,
            CountFrames => self.count_frames(&all),
            KeepLook => self.bring_to_roll(&all, true),
            KeepSettings => self.bring_to_roll(&all, false),
            LevelLine => self.view.crop.take_level(),
            NewCircle => self.view.zones.take(Some(super::zones::Kind::Circle)),
            NewGradient => self.view.zones.take(Some(super::zones::Kind::Gradient)),
            NewBrush => self.view.zones.take(Some(super::zones::Kind::Brush)),
            StripTime | StripGrade => {
                let vary = if act == StripTime { Vary::Exposure } else { Vary::Grade };
                // Again: the picture.
                let now = self.view.print.testing() == Some(vary);
                self.show_strip((!now).then_some(vary));
            }
            Eject => self.scan.eject(&self.work.tx, ctx),
            Recompute => self.recompute(ctx),
            Renumber => self.ask_renumber(),
            Protect => self.show_protection(),
            KeepVersion => {
                let kept = self.dir.as_deref().map(plenka_roll::history::list).unwrap_or_default();
                self.versioning = Some((tr!("version {}", kept.iter().filter(|v| v.named).count() + 1), true));
            }
            NewRoll => self.ask_new_roll(),
            Import => self.ask_import(ctx, Vec::new()),
            Recipes => self.reciping.window.open = true,
            Signatures => self.signing.window.open = true,
            Borders => self.bordering.open = true,
            Presets => self.presetting.window.open = true,
            SavePreset => self.draft_preset(),
            Report => self.report = true,
            UserGuide => help::open_guide(ctx, "introduction"),
            _ => {
                let Some(i) = frame else { return };
                match act {
                    TurnOutline => self.turn_outline(i),
                    Straighten => self.put_upright(i, false),
                    Verticals => self.put_upright(i, true),
                    ResetCrop => self.reset_crop(i),
                    _ => {}
                }
            }
        }
    }

    /// The name a version is kept under, asked.
    pub(super) fn version_window(&mut self, ctx: &egui::Context) {
        let Some((name, fresh)) = &mut self.versioning else { return };
        let (mut keep, mut close) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("version")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.heading(tr!("Keep a version"));
            ui.label(egui::RichText::new(tr!("The settings and the information as they are, to come back to (the roll's menu, History).")).weak());
            ui.add_space(look::GAP);
            let field = ui
                .horizontal(|ui| {
                    let label = ui.label(tr!("Name"));
                    ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY)).labelled_by(label.id)
                })
                .inner;
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if std::mem::take(fresh) {
                field.request_focus();
            }
            let named = !name.trim().is_empty();
            ui.add_space(look::GAP);
            ui.horizontal(|ui| {
                keep = widgets::primary_button(ui, named, tr!("Keep"), false).clicked() || (enter && named);
                close = ui.button(tr!("Cancel")).clicked();
            });
        });
        if keep {
            let (name, _) = self.versioning.take().unwrap_or_default();
            if let Some(dir) = self.dir.clone() {
                self.save();
                self.snapshot(&dir, true, name.trim());
                self.say(tr!("kept: {}", name.trim()));
            }
        } else if close || modal.should_close() {
            self.versioning = None;
        }
    }
}
