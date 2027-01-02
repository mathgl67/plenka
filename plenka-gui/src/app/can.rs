// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Which actions of `keymap.rs` can be done now, and why the others cannot:
//! what the keys' window shows first, and the palette's reasons. An action said possible is done when it is asked
//! (`what_can_be_done_is_done`); where a key acts (`App::place`) is not
//! enough: nothing sets a setting at the Export step, nor zooms a test strip.

use super::steps::Step;
use super::views::Tool;
use super::{App, Screen, Task};
use crate::i18n::tr;
use crate::keymap::{self, place, Act};
use plenka_filmscan::zone::MAX_ZONES;

/// Where the keys of an action act, in words; none when it is wherever a
/// roll is.
pub(super) fn where_it_acts(at: u8) -> Option<&'static str> {
    use place::*;
    if at & TABLE != 0 && at & VIEW != 0 {
        return (at == SETTINGS).then(|| tr!("with no tool in hand"));
    }
    Some(match at {
        SCAN => tr!("on the Scan screen"),
        TABLE => tr!("on the sheet"),
        MASKS => tr!("with the Masks tool"),
        RETOUCH => tr!("with the Retouch tool"),
        PRINT => tr!("with the Print tool"),
        _ if at & !(CROP | LINES) == 0 => tr!("with the Crop tool"),
        _ if at & VIEW == 0 => tr!("with a tool where something is chosen"),
        _ if at == VIEW => tr!("in the frame view, with no tool in hand"),
        _ => tr!("in the frame view"),
    })
}

impl App {
    /// Whether frame `i`'s image is there, and not being measured again.
    fn zoomable(&self, i: usize) -> bool {
        let measured = self.frames.get(i).is_some_and(|f| f.proxy.is_some());
        (measured || !(self.view.look.scan || self.cropping())) && (self.view.look.scan || self.on_screen(i).is_some())
    }

    /// Whether `act` can be done as things are; else why not.
    pub(super) fn can(&self, act: Act) -> Result<(), &'static str> {
        use Act::*;
        let need = |yes: bool, why: &'static str| if yes { Ok(()) } else { Err(why) };
        let (at, acts) = (self.place(), keymap::places(act));
        // Without a roll, nothing is on the sheet.
        let roll = || need(self.dir.is_some(), tr!("open a roll first"));
        let frames = || roll().and_then(|()| need(!self.frames.is_empty(), tr!("no frame yet")));
        if acts & at == 0 {
            return Err(where_it_acts(acts).unwrap_or(tr!("on the sheet or in the frame view")));
        }
        // What is of the roll's screen, with frames to act on.
        if acts & place::SCAN == 0 {
            frames()?;
        }
        let step = self.step();
        let selected = || need(!self.selection().is_empty(), tr!("select a frame first"));
        let scan = self.screen == Screen::Scan;
        // Tiles in place of the picture.
        let tiles = self.view.open && !self.view.look.scan && (self.view.has(Tool::Ring) || self.strip_shown());
        let positive = || need(!self.view.look.scan, tr!("on the positive")).and_then(|()| need(!tiles, tr!("not among variants")));
        let to = |s: Step| match s {
            Step::Tool(Tool::Print) if self.is_slide() => Err(tr!("A slide is not printed from a negative")),
            s => roll().and_then(|()| need(self.can_go(s), tr!("no frame yet"))),
        };
        match act {
            LightTable => to(Step::Sheet),
            FrameStep => to(Step::Frame),
            InformationStep => to(Step::Information),
            ExportStep => to(Step::Export),
            Crop => to(Step::Tool(Tool::Crop)),
            Masks => to(Step::Tool(Tool::Masks)),
            Retouch => to(Step::Tool(Tool::Retouch)),
            Print => to(Step::Tool(Tool::Print)),
            Ring => to(Step::Tool(Tool::Ring)),
            Save => roll(),
            Undo => roll().and_then(|()| need(!self.saving.undo.is_empty() || self.unsaved(), tr!("nothing to undo"))),
            Redo => roll().and_then(|()| need(!self.saving.redo.is_empty(), tr!("nothing to redo"))),
            Export => need(step == Step::Export, tr!("at the Export step")).and_then(|()| need(self.can_export(), tr!("nothing to export as things are"))),
            // The settings are seen at two steps alone.
            Choose(_) | SettingUp | SettingDown | SettingUpFine | SettingDownFine | SettingBefore | SettingAfter | SettingDefault | Pipette => {
                need(self.task == Task::Settings, tr!("at the Sheet or Frame step"))?;
                match act {
                    Choose(n) => need(self.stepped_keys().contains(&keymap::CHOSEN[n]), tr!("not a setting of this film")),
                    Pipette => need(self.work.analysis.is_some() && self.frames.iter().any(|f| f.proxy.is_some()), tr!("once the frames are measured")),
                    _ => Ok(()),
                }
            }
            Compare => need(self.view.look.scan || !self.view.has(Tool::Ring), tr!("not among variants")),
            Clipping => positive(),
            Defects => positive().and_then(|()| need(self.selected.is_some_and(|i| self.has_defects(i)), tr!("for a scan with an infrared pass"))),
            ZoomToggle | ZoomWhole | ZoomIn | ZoomOut if scan => need(self.scan.previewed(), tr!("once the holder is previewed")),
            ZoomToggle | ZoomWhole | ZoomIn | ZoomOut => need(!tiles, tr!("not among variants")).and_then(|()| need(self.selected.is_some_and(|i| self.zoomable(i)), tr!("once the picture is rendered"))),
            BrushSmaller | BrushLarger => need(at != place::MASKS || self.view.zones.painting.is_some(), tr!("with a brush in hand")),
            TurnRight | TurnLeft if scan => need(self.scan.can_turn(), tr!("once the holder is previewed")),
            TurnRight | TurnLeft => frames().and_then(|()| selected()),
            Mirror | Reject | ResetFrames => selected(),
            DeleteFrames => selected().and_then(|()| need(!self.files_busy(), tr!("not while frames are measured, exported, scanned or protected"))),
            OpenFrame => selected(),
            DeletePart => need(
                match at {
                    place::MASKS => self.view.zones.chosen.is_some(),
                    place::RETOUCH => self.view.retouch.chosen.is_some(),
                    _ => self.view.crop.chosen.is_some(),
                },
                tr!("nothing is chosen"),
            ),
            OtherSource => need(self.view.retouch.chosen.is_some(), tr!("nothing is chosen")),
            Harder | Softer => need(self.is_bw(), tr!("for black and white")),
            Preview => need(scan, tr!("on the Scan screen")).and_then(|()| need(self.scan.can_preview(), tr!("once the scanner is free, a roll open"))),
            Scan => need(self.scan.ready() || self.scan.can_shoot(), tr!("once the holder is previewed")),
            RemoveArea => need(self.scan.area_chosen(), tr!("nothing is chosen")),
            ShowAll | ShowKept | ShowRejected => need(self.any_rejected(), tr!("no frame is rejected")),
            CountFrames => selected(),
            KeepLook | KeepSettings => selected().and_then(|()| need(!self.off_the_roll(&self.selection()).is_empty(), tr!("the frames are on the roll"))),
            TurnOutline | Straighten | Verticals | ResetCrop => self.selected.map_or(Ok(()), |i| self.can_crop(i, act)),
            NewCircle | NewGradient | NewBrush => need(self.selected.is_some_and(|i| self.zones_of(i).len() < MAX_ZONES), tr!("as many masks as a frame can have")),
            StripTime => need(self.selected.and_then(|i| self.easel(i)).is_some(), tr!("once the frames are measured")),
            StripGrade => need(self.selected.and_then(|i| self.easel(i)).is_some_and(|e| e.bw), tr!("for black and white")),
            Eject => need(self.scan.can_eject(), tr!("with a scanner at rest that can")),
            Recompute | Renumber | Import => need(!self.files_busy(), tr!("not while frames are measured, exported, scanned or protected")),
            _ => Ok(()),
        }
    }
}
