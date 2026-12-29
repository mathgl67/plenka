// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Every key of the interface, in one table: what it does ([`Act`]), where
//! ([`place`]), its text. The keys pressed ([`count`]), the help (F1), the
//! hover texts ([`hint`]) and the test against two actions on one key all
//! read it: a new key is a row here, and its action in `app/keys.rs`.
//!
//! Letters are what the key bears; digits are the key's place, so that
//! AZERTY needs no Shift for them.

use crate::i18n::{t, tr};
use eframe::egui;
use egui::Key;

/// What a key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Help,
    FrameStep,
    InformationStep,
    ExportStep,
    Export,
    OpenRoll,
    Save,
    Undo,
    Redo,
    LightTable,
    Performance,
    FullScreen,
    InterfaceLarger,
    InterfaceSmaller,
    InterfaceNormal,
    SidePanel,
    Histogram,
    Background,
    Previous,
    Next,
    First,
    Last,
    TurnRight,
    TurnLeft,
    Mirror,
    Reject,
    ResetFrames,
    DeleteFrames,
    RowUp,
    RowDown,
    OpenFrame,
    Larger,
    Smaller,
    SelectAll,
    ExtendLeft,
    ExtendRight,
    ExtendUp,
    ExtendDown,
    ExtendFirst,
    ExtendLast,
    /// The setting of this digit active: [`CHOSEN`].
    Choose(usize),
    SettingUp,
    SettingDown,
    SettingUpFine,
    SettingDownFine,
    SettingBefore,
    SettingAfter,
    SettingDefault,
    Pipette,
    Crop,
    Masks,
    Retouch,
    Print,
    Ring,
    Negative,
    Compare,
    Clipping,
    Defects,
    ZoomToggle,
    ZoomWhole,
    ZoomIn,
    ZoomOut,
    Filmstrip,
    Done,
    Guide,
    Spiral,
    MaskTint,
    Outlines,
    /// The lines that put the perspective right.
    Lines,
    OtherSource,
    BrushSmaller,
    BrushLarger,
    DeletePart,
    /// The print a step darker, lighter; half a grade harder, softer.
    Darker,
    Lighter,
    Harder,
    Softer,
    OpenScan,
    Preview,
    Scan,
    RemoveArea,
}

impl Act {
    /// Whether the key held does it again and again: what moves by steps,
    /// not what switches.
    fn repeats(self) -> bool {
        use Act::*;
        matches!(
            self,
            Previous | Next | RowUp | RowDown | Larger | Smaller | ExtendLeft | ExtendRight | ExtendUp | ExtendDown | SettingUp | SettingDown | SettingUpFine | SettingDownFine | SettingBefore | SettingAfter | ZoomIn | ZoomOut | BrushSmaller | BrushLarger | Darker | Lighter | Harder | Softer | Undo | Redo
        )
    }
}

/// Where a key acts: what is on the screen, one of these at a time.
pub mod place {
    pub const TABLE: u8 = 1;
    /// The frame view, no tool in hand.
    pub const VIEW: u8 = 2;
    /// Cropping.
    pub const CROP: u8 = 4;
    pub const MASKS: u8 = 8;
    pub const RETOUCH: u8 = 16;
    pub const SCAN: u8 = 32;
    /// Cropping, the perspective's lines in hand.
    pub const LINES: u8 = 64;
    /// The Print tool.
    pub const PRINT: u8 = 128;
    pub const FRAME: u8 = VIEW | CROP | MASKS | RETOUCH | LINES | PRINT;
    pub const ROLL: u8 = TABLE | FRAME;
    /// Where the side panel shows the settings, not a tool's.
    pub const SETTINGS: u8 = TABLE | VIEW | CROP;
    pub const ANY: u8 = ROLL | SCAN;
}
use place::*;

/// The settings the digits make active, from 1.
pub const CHOSEN: [&str; 5] = ["exposure", "contrast", "black-point", "white-point", "saturation"];

/// The digit that makes setting `key` active, if one does.
pub fn digit(key: &str) -> Option<&'static str> {
    CHOSEN.iter().position(|k| *k == key).map(|i| ["1", "2", "3", "4", "5"][i])
}

/// A key and those held with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    key: Key,
    ctrl: bool,
    shift: bool,
    alt: bool,
}

const fn key(key: Key) -> Press {
    Press { key, ctrl: false, shift: false, alt: false }
}
const fn ctrl(key: Key) -> Press {
    Press { key, ctrl: true, shift: false, alt: false }
}
const fn shift(key: Key) -> Press {
    Press { key, ctrl: false, shift: true, alt: false }
}
const fn alt(key: Key) -> Press {
    Press { key, ctrl: false, shift: false, alt: true }
}
const fn ctrl_shift(key: Key) -> Press {
    Press { key, ctrl: true, shift: true, alt: false }
}
const fn alt_shift(key: Key) -> Press {
    Press { key, ctrl: false, shift: true, alt: true }
}

impl Press {
    fn is_digit(self) -> bool {
        matches!(self.key, Key::Num0 | Key::Num1 | Key::Num2 | Key::Num3 | Key::Num4 | Key::Num5 | Key::Num6 | Key::Num7 | Key::Num8 | Key::Num9)
    }

    /// Whether this is the key pressed: a digit by its place, the others by
    /// what they bear; a sign or a digit whether it takes Shift (or AltGr)
    /// or not.
    fn is(self, pressed: Key, physical: Option<Key>, m: egui::Modifiers) -> bool {
        let digit = self.is_digit();
        let sign = matches!(self.key, Key::Plus | Key::Equals | Key::Minus | Key::OpenBracket | Key::CloseBracket | Key::Questionmark);
        let (mut command, mut with_alt) = (m.command, m.alt);
        // AltGr on Windows.
        if sign && m.ctrl && m.alt {
            (command, with_alt) = (false, false);
        } else if m.ctrl && !m.command {
            return false;
        }
        let key = if digit { physical.unwrap_or(pressed) } else { pressed };
        key == self.key && command == self.ctrl && with_alt == self.alt && (digit || sign || m.shift == self.shift)
    }

    /// The keys, as shown.
    pub fn text(self) -> String {
        let mut out = String::new();
        if self.ctrl {
            out += if cfg!(target_os = "macos") { "Cmd+" } else { "Ctrl+" };
        }
        if self.alt {
            out += "Alt+";
        }
        if self.shift {
            out += tr!("Shift");
            out.push('+');
        }
        out += match self.key {
            Key::ArrowLeft => tr!("Left arrow"),
            Key::ArrowRight => tr!("Right arrow"),
            Key::ArrowUp => tr!("Up arrow"),
            Key::ArrowDown => tr!("Down arrow"),
            Key::Home => tr!("Home"),
            Key::End => tr!("End"),
            Key::PageUp => tr!("Page Up"),
            Key::PageDown => tr!("Page Down"),
            Key::Enter => tr!("Enter"),
            Key::Delete => tr!("Delete"),
            Key::Backspace => tr!("Backspace"),
            Key::Plus => "+",
            Key::Minus => "-",
            Key::OpenBracket => "[",
            Key::CloseBracket => "]",
            k => k.name(),
        };
        out
    }
}

/// A row of the help: keys and what they do, or what the mouse does.
pub struct Row {
    at: u8,
    /// Each action, its keys (the first is the one shown).
    acts: &'static [(Act, &'static [Press])],
    /// The keys as shown, when not made from `acts`.
    keys: &'static str,
    what: &'static str,
}

const fn row(at: u8, acts: &'static [(Act, &'static [Press])], what: &'static str) -> Row {
    Row { at, acts, keys: "", what }
}
const fn named(at: u8, acts: &'static [(Act, &'static [Press])], keys: &'static str, what: &'static str) -> Row {
    Row { at, acts, keys, what }
}
const fn note(at: u8, keys: &'static str, what: &'static str) -> Row {
    Row { at, acts: &[], keys, what }
}

impl Row {
    pub fn keys(&self) -> String {
        if !self.keys.is_empty() {
            return t(self.keys).to_string();
        }
        self.acts.iter().map(|(_, p)| p[0].text()).collect::<Vec<_>>().join(", ")
    }

    pub fn what(&self) -> &'static str {
        t(self.what)
    }
}

/// A part of the help, and where its keys act.
pub struct Section {
    pub title: &'static str,
    at: u8,
    pub rows: &'static [Row],
}

/// Every key, and the mouse.
const SECTIONS: &[Section] = &[
    Section {
        title: "Frame view",
        at: VIEW,
        rows: &[
            row(ROLL, &[(Act::Crop, &[key(Key::C)])], "crop: the picture's outline to drag, held to a ratio"),
            row(ROLL, &[(Act::Masks, &[key(Key::M)])], "the masks: a circle, a gradient or brush strokes, lighter or darker"),
            row(ROLL, &[(Act::Retouch, &[key(Key::S)])], "retouch (stamp): dust, a hair or a scratch covered with a clean place"),
            row(ROLL, &[(Act::Print, &[key(Key::T)])], "print: the exposure in stops, the paper's grade, test strips"),
            row(ROLL, &[(Act::Ring, &[key(Key::G)])], "variants: the frame among others of its color or tone, to click the right one"),
            row(FRAME, &[(Act::Negative, &[key(Key::N)])], "the negative and the picture's place"),
            row(FRAME, &[(Act::Compare, &[key(Key::A)])], "before and after side by side; held: the picture before the changes"),
            row(FRAME, &[(Act::Clipping, &[key(Key::J)])], "where the picture is clipped: white in red, black in blue"),
            row(FRAME, &[(Act::Defects, &[key(Key::D)])], "what the infrared cleaning repairs, in magenta"),
            row(FRAME | SCAN, &[(Act::ZoomToggle, &[key(Key::Z)])], "100 %, or the whole image (or double-click)"),
            row(FRAME | SCAN, &[(Act::ZoomWhole, &[key(Key::F)])], "the whole image"),
            row(FRAME | SCAN, &[(Act::ZoomIn, &[key(Key::Plus), key(Key::Equals)]), (Act::ZoomOut, &[key(Key::Minus)])], "zoom in, out (or the wheel)"),
            note(FRAME | SCAN, "drag, Space+drag", "move the image (right or middle button on the scan's frames)"),
            row(FRAME, &[(Act::Filmstrip, &[key(Key::F6)])], "show or hide the filmstrip under the frame"),
            row(FRAME, &[(Act::Done, &[key(Key::Enter)])], "done with the tool in hand, then back to the sheet (or Escape)"),
        ],
    },
    Section {
        title: "Crop",
        at: CROP,
        rows: &[
            row(CROP | LINES, &[(Act::Lines, &[key(Key::P)])], "the perspective's lines: drawn along what should be upright or level"),
            row(CROP | LINES, &[(Act::Guide, &[key(Key::O)]), (Act::Spiral, &[shift(Key::O)])], "the guide: thirds, golden ratio, spiral, diagonals, grid, none; turn the spiral"),
            note(CROP, "drag", "outside the outline: turn the picture; with Shift, by half degrees"),
            note(CROP, "Ctrl+drag", "draw a line that should be level or upright: the picture is turned to make it so"),
        ],
    },
    Section {
        title: "Perspective lines",
        at: LINES,
        rows: &[
            note(LINES, "drag", "draw a line, or move the end of one"),
            note(LINES, "Delete", "delete the chosen line"),
        ],
    },
    Section {
        title: "Masks",
        at: MASKS,
        rows: &[
            row(MASKS, &[(Act::MaskTint, &[key(Key::O)])], "always show the chosen mask in red"),
            row(MASKS | RETOUCH, &[(Act::BrushSmaller, &[key(Key::OpenBracket)]), (Act::BrushLarger, &[key(Key::CloseBracket)])], "a smaller, a larger brush (or Shift+wheel)"),
            note(MASKS, "Ctrl", "held while painting: erase"),
            row(MASKS | RETOUCH | LINES, &[(Act::DeletePart, &[key(Key::Delete), key(Key::Backspace)])], "delete the chosen mask, stroke or line"),
            note(MASKS, "Ctrl+C, Ctrl+V", "copy the masks, paste them on the selected frames"),
        ],
    },
    Section {
        title: "Retouching",
        at: RETOUCH,
        rows: &[
            row(RETOUCH, &[(Act::OtherSource, &[key(Key::X)])], "another source for the chosen stroke"),
            row(RETOUCH, &[(Act::Outlines, &[key(Key::O)])], "show or hide the strokes' outlines"),
            note(RETOUCH, "[ ], Delete", "the width; delete the chosen stroke"),
        ],
    },
    Section {
        title: "Print",
        at: PRINT,
        rows: &[
            named(PRINT, &[(Act::Darker, &[key(Key::ArrowUp)]), (Act::Lighter, &[key(Key::ArrowDown)])], "Up, Down", "a step more exposure, darker; a step less"),
            row(PRINT, &[(Act::Harder, &[key(Key::PageUp)]), (Act::Softer, &[key(Key::PageDown)])], "half a grade harder, softer (black and white)"),
        ],
    },
    Section {
        title: "Sheet",
        at: TABLE,
        rows: &[
            named(TABLE, &[(Act::RowUp, &[key(Key::ArrowUp)]), (Act::RowDown, &[key(Key::ArrowDown)])], "Up, Down", "the frame above, below"),
            row(TABLE, &[(Act::OpenFrame, &[key(Key::Enter)])], "the frame large"),
            row(TABLE, &[(Act::Larger, &[key(Key::Plus), key(Key::Equals)]), (Act::Smaller, &[key(Key::Minus)])], "larger or smaller frames (or Ctrl+wheel)"),
            row(ROLL, &[(Act::SelectAll, &[ctrl(Key::A)])], "select all the frames; Escape: only one, then none"),
            note(TABLE, "Ctrl+click, Shift+click", "add or remove a frame; all those up to it"),
            named(
                ROLL,
                &[(Act::ExtendLeft, &[shift(Key::ArrowLeft)]), (Act::ExtendRight, &[shift(Key::ArrowRight)]), (Act::ExtendFirst, &[shift(Key::Home)]), (Act::ExtendLast, &[shift(Key::End)])],
                "Shift+arrows",
                "extend the selection (also Home, End)",
            ),
            named(TABLE, &[(Act::ExtendUp, &[shift(Key::ArrowUp)]), (Act::ExtendDown, &[shift(Key::ArrowDown)])], "Shift+Up, Down", "extend the selection by a row"),
            note(TABLE, "Escape", "stop the work under way, else only one frame selected, then none"),
        ],
    },
    Section {
        title: "Scan screen",
        at: SCAN,
        rows: &[
            row(ROLL, &[(Act::OpenScan, &[ctrl(Key::P)])], "from the roll: Scan"),
            row(SCAN, &[(Act::Preview, &[ctrl(Key::P)])], "on it: preview the holder"),
            row(SCAN, &[(Act::Scan, &[ctrl(Key::Enter)])], "scan the frames of the preview; the roll comes back with the first one"),
            row(SCAN, &[(Act::RemoveArea, &[key(Key::Delete), key(Key::Backspace)])], "remove the selected frame of the holder"),
            row(SCAN, &[(Act::TurnRight, &[key(Key::R)]), (Act::TurnLeft, &[shift(Key::R)])], "turn the preview right, left, on the screen only"),
            note(SCAN, "arrows", "move the selected frame of the holder (Shift: 1 mm)"),
        ],
    },
    Section {
        title: "Frames",
        at: ROLL,
        rows: &[
            named(ROLL, &[(Act::Previous, &[key(Key::ArrowLeft)]), (Act::Next, &[key(Key::ArrowRight)])], "Left, Right", "previous, next frame"),
            row(ROLL, &[(Act::First, &[key(Key::Home)]), (Act::Last, &[key(Key::End)])], "first, last frame"),
            row(ROLL, &[(Act::TurnRight, &[key(Key::R)]), (Act::TurnLeft, &[shift(Key::R)])], "turn the selected frames right, left"),
            row(ROLL, &[(Act::Mirror, &[key(Key::H)])], "mirror the selected frames, or back"),
            row(TABLE | VIEW, &[(Act::Reject, &[key(Key::X)])], "reject the selected frames (dimmed, left out of the export), or take them back"),
            note(SETTINGS, "Ctrl+C, Ctrl+V", "copy the frame's own settings, paste them on the selected frames"),
            row(ROLL, &[(Act::ResetFrames, &[ctrl_shift(Key::R)])], "the selected frames back to the roll's settings"),
            row(SETTINGS, &[(Act::DeleteFrames, &[key(Key::Delete)])], "delete the selected frames: their scans to the trash, after asking"),
            note(ROLL, "right click", "the same on a frame of the sheet"),
        ],
    },
    Section {
        title: "Settings",
        at: SETTINGS,
        rows: &[
            named(
                SETTINGS,
                &[(Act::Choose(0), &[key(Key::Num1)]), (Act::Choose(1), &[key(Key::Num2)]), (Act::Choose(2), &[key(Key::Num3)]), (Act::Choose(3), &[key(Key::Num4)]), (Act::Choose(4), &[key(Key::Num5)])],
                "1 2 3 4 5",
                "exposure, contrast, black point, white point, saturation active (or click a setting's name)",
            ),
            named(
                VIEW | CROP,
                &[(Act::SettingUp, &[key(Key::ArrowUp)]), (Act::SettingDown, &[key(Key::ArrowDown)]), (Act::SettingUpFine, &[shift(Key::ArrowUp)]), (Act::SettingDownFine, &[shift(Key::ArrowDown)])],
                "Up, Down",
                "move the active setting a step, in the frame view; with Shift, a fine step",
            ),
            named(
                SETTINGS,
                &[
                    (Act::SettingUp, &[alt(Key::ArrowUp), key(Key::PageUp)]),
                    (Act::SettingDown, &[alt(Key::ArrowDown), key(Key::PageDown)]),
                    (Act::SettingUpFine, &[alt_shift(Key::ArrowUp), shift(Key::PageUp)]),
                    (Act::SettingDownFine, &[alt_shift(Key::ArrowDown), shift(Key::PageDown)]),
                ],
                "Alt+Up, Down",
                "the same, on the sheet too (or Page Up, Page Down)",
            ),
            named(SETTINGS, &[(Act::SettingBefore, &[alt(Key::ArrowLeft)]), (Act::SettingAfter, &[alt(Key::ArrowRight)])], "Alt+Left, Right", "the previous, the next setting active"),
            row(SETTINGS, &[(Act::SettingDefault, &[key(Key::Backspace)])], "the active setting back to its default (a frame's: to the roll's)"),
            row(SETTINGS, &[(Act::Pipette, &[key(Key::I)])], "the pipette in the frame view: what should be black; again: white, then gray"),
            note(SETTINGS, "wheel", "on the active setting: move it a step (Shift: a fine step); with Ctrl, on any setting; elsewhere: scroll"),
            note(SETTINGS, "double-click", "on a setting's name or slider: back to its default"),
        ],
    },
    Section {
        title: "Everywhere",
        at: ANY,
        rows: &[
            row(ANY, &[(Act::OpenRoll, &[ctrl(Key::O)])], "open a roll"),
            row(ANY, &[(Act::Save, &[ctrl(Key::S)])], "save now (it also is by itself, after each change)"),
            row(ANY, &[(Act::Undo, &[ctrl(Key::Z)]), (Act::Redo, &[ctrl_shift(Key::Z), ctrl(Key::Y)])], "undo, redo"),
            named(
                ANY,
                &[(Act::OpenScan, &[ctrl(Key::Num1)]), (Act::LightTable, &[ctrl(Key::Num2)]), (Act::FrameStep, &[ctrl(Key::Num3)]), (Act::InformationStep, &[ctrl(Key::Num4)]), (Act::ExportStep, &[ctrl(Key::Num5)])],
                "Ctrl+1, 2, 3, 4, 5",
                "in the left column: Scan, Sheet, Frame, Info, Export; even while typing",
            ),
            row(ANY, &[(Act::Export, &[ctrl(Key::E)])], "Export; again: export"),
            row(ANY, &[(Act::LightTable, &[ctrl(Key::L)])], "the sheet too"),
            row(ROLL, &[(Act::SidePanel, &[key(Key::F7)]), (Act::Histogram, &[key(Key::F8)])], "show or hide the side panel, the histogram"),
            row(ROLL, &[(Act::Background, &[key(Key::F9)])], "the pictures' background: middle gray, black, white"),
            row(ANY, &[(Act::FullScreen, &[key(Key::F11)])], "the window full screen, or back"),
            row(ANY, &[(Act::InterfaceLarger, &[ctrl(Key::Plus), ctrl(Key::Equals)]), (Act::InterfaceSmaller, &[ctrl(Key::Minus)]), (Act::InterfaceNormal, &[ctrl(Key::Num0)])], "a larger, a smaller interface; back to 100 %"),
            note(ANY, "Tab, Shift+Tab", "the next, the previous control (Space: click it); Escape: the keyboard back to these keys"),
            row(ANY, &[(Act::Performance, &[ctrl_shift(Key::P)])], "the Performance window: how long the work takes"),
            row(ANY, &[(Act::Help, &[key(Key::F1), key(Key::Questionmark)])], "this help"),
        ],
    },
];

fn rows() -> impl Iterator<Item = &'static Row> {
    SECTIONS.iter().flat_map(|s| s.rows)
}

/// The presses of `act` at `at`.
fn presses(act: Act, at: u8) -> impl Iterator<Item = Press> {
    rows().filter(move |r| r.at & at != 0).flat_map(|r| r.acts).filter(move |a| a.0 == act).flat_map(|a| a.1).copied()
}

/// How many times the keys of `act` were pressed this frame, at `at`; taken
/// from the events, so that nothing else sees them.
///
/// A widget that has the keyboard (Tab goes from one to the next) takes the
/// keys it is used with: Enter and Space click it, the arrows move it.
pub fn count(ctx: &egui::Context, act: Act, at: u8) -> usize {
    let mut n = 0;
    let focused = ctx.memory(|m| m.focused().is_some());
    let its = |k: Key, m: &egui::Modifiers| focused && !m.command && !m.alt && matches!(k, Key::Enter | Key::Space | Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight);
    ctx.input_mut(|i| {
        i.events.retain(|e| match e {
            egui::Event::Key { key, physical_key, pressed: true, repeat, modifiers } if !its(*key, modifiers) && presses(act, at).any(|p| p.is(*key, *physical_key, *modifiers)) => {
                n += usize::from(!repeat || act.repeats());
                false
            }
            _ => true,
        })
    });
    n
}

/// Whether a key of `act` was pressed this frame, at `at`; see [`count`].
pub fn pressed(ctx: &egui::Context, act: Act, at: u8) -> bool {
    count(ctx, act, at) > 0
}

/// The key of `act` to show.
pub fn keys_of(act: Act) -> String {
    keys_at(act, ANY)
}

/// The key of `act` to show, at `at`.
pub fn keys_at(act: Act, at: u8) -> String {
    presses(act, at).next().map(Press::text).unwrap_or_default()
}

/// A hover text with the key of `act` after it.
pub fn hint(text: impl std::fmt::Display, act: Act) -> String {
    format!("{text} ({})", keys_of(act))
}

/// The help, what acts at `now` first: its own keys, those it shares, then
/// the other screens'.
pub fn help(now: u8) -> Vec<&'static Section> {
    let mut all: Vec<&Section> = SECTIONS.iter().collect();
    all.sort_by_key(|s| if s.at == now { 0 } else if s.at & now != 0 { 1 } else { 2 });
    all
}

/// The table's texts, to translate.
#[cfg(test)]
pub fn texts() -> Vec<&'static str> {
    SECTIONS.iter().map(|s| s.title).chain(rows().flat_map(|r| [r.keys, r.what])).filter(|t| !t.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;

    /// On each screen, a key does one thing.
    #[test]
    fn no_key_does_two_things() {
        for at in (0..8).map(|b| 1 << b) {
            let all: Vec<(Act, Press)> = rows().filter(|r| r.at & at != 0).flat_map(|r| r.acts).flat_map(|(a, p)| p.iter().map(|p| (*a, *p))).collect();
            for (k, (a, p)) in all.iter().enumerate() {
                for (b, q) in &all[k + 1..] {
                    let m = Modifiers { alt: q.alt, ctrl: q.ctrl, shift: q.shift, mac_cmd: false, command: q.ctrl };
                    assert!(a == b || !p.is(q.key, Some(q.key), m), "{a:?} and {b:?}: {} at {at}", p.text());
                }
            }
        }
    }

    /// A section's rows act where it says, and a tool's come first in it.
    #[test]
    fn the_help_starts_with_the_screen() {
        for (now, title) in [(TABLE, "Sheet"), (VIEW, "Frame view"), (CROP, "Crop"), (LINES, "Perspective lines"), (MASKS, "Masks"), (RETOUCH, "Retouching"), (PRINT, "Print"), (SCAN, "Scan screen")] {
            let all = help(now);
            assert_eq!((all[0].title, all.len()), (title, SECTIONS.len()));
        }
    }

    /// As egui gives the keys of each keyboard: (what it bears, its place,
    /// Shift).
    #[test]
    fn digits_and_signs_on_qwerty_and_azerty() {
        let act = |key, physical, shift, at| {
            let m = Modifiers { shift, ..Modifiers::NONE };
            rows().filter(|r| r.at & at != 0).flat_map(|r| r.acts).find(|a| a.1.iter().any(|p| p.is(key, physical, m))).map(|a| a.0)
        };
        // QWERTY.
        assert_eq!(act(Key::Num4, Some(Key::Num4), false, VIEW), Some(Act::Choose(3)));
        assert_eq!(act(Key::Minus, Some(Key::Minus), false, VIEW), Some(Act::ZoomOut));
        assert_eq!(act(Key::Plus, Some(Key::Equals), true, VIEW), Some(Act::ZoomIn));
        assert_eq!(act(Key::OpenBracket, Some(Key::OpenBracket), false, MASKS), Some(Act::BrushSmaller));
        // AZERTY: & é " ' ( without Shift, 1 to 5 with it.
        for (i, (bears, place)) in [(Key::Num1, Key::Num1), (Key::Num2, Key::Num2), (Key::Num3, Key::Num3), (Key::Quote, Key::Num4), (Key::Num5, Key::Num5)].into_iter().enumerate() {
            assert_eq!(act(bears, Some(place), false, VIEW), Some(Act::Choose(i)));
        }
        assert_eq!(act(Key::Num4, Some(Key::Num4), true, VIEW), Some(Act::Choose(3)));
        // Its - is on the 6, its M where QWERTY has the semicolon, its A
        // and Z where QWERTY has Q and W.
        assert_eq!(act(Key::Minus, Some(Key::Num6), false, VIEW), Some(Act::ZoomOut));
        assert_eq!(act(Key::M, Some(Key::Semicolon), false, VIEW), Some(Act::Masks));
        assert_eq!(act(Key::A, Some(Key::Q), false, VIEW), Some(Act::Compare));
        assert_eq!(act(Key::Z, Some(Key::W), false, VIEW), Some(Act::ZoomToggle));
        // ^ and $ of AZERTY, at the brackets' place.
        assert_eq!(act(Key::CloseBracket, Some(Key::CloseBracket), false, RETOUCH), Some(Act::BrushLarger));
        // AltGr on Windows is Ctrl and Alt.
        let altgr = Modifiers { alt: true, ctrl: true, command: true, ..Modifiers::NONE };
        assert!(key(Key::OpenBracket).is(Key::OpenBracket, Some(Key::Num5), altgr));
        assert!(!key(Key::E).is(Key::E, Some(Key::E), altgr));
    }
}
