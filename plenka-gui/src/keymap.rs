// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Every action of the interface that a key can have, in one table
//! ([`ENTRIES`]): what it does ([`Act`]), what it is about ([`Cat`], for the
//! eye alone), where its keys act ([`place`]), its own keys, its name. The keys pressed
//! ([`count`]), the keys' window (F1), the hover texts ([`hint`]) and the
//! test against two actions on one key all read it: a new action is a row
//! here, what it does in `app/keys.rs` and when it can in `app/can.rs`.
//!
//! The keys in force are the table's, changed by the user's ([`set`]): one of
//! theirs wins over the table's, which yields it until it is given back.
//!
//! Letters are what the key bears; digits are the key's place, so that
//! AZERTY needs no Shift for them.

use crate::i18n::{t, tr};
use eframe::egui;
use egui::Key;
use plenka_roll::keys::Keys;
use std::cell::RefCell;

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
    /// Those below come without a key (`app/more_keys.rs`), but the palette.
    InvertSelection,
    SelectOwn,
    SelectApart,
    SelectDusty,
    SelectSoft,
    SelectRejected,
    ShowAll,
    ShowKept,
    ShowRejected,
    CountFrames,
    /// The frames off the roll brought to it, their look kept or their settings.
    KeepLook,
    KeepSettings,
    TurnOutline,
    LevelLine,
    Straighten,
    Verticals,
    ResetCrop,
    NewCircle,
    NewGradient,
    NewBrush,
    StripTime,
    StripGrade,
    Eject,
    Recompute,
    Renumber,
    Protect,
    KeepVersion,
    NewRoll,
    Import,
    Recipes,
    Signatures,
    Borders,
    Presets,
    SavePreset,
    Report,
    UserGuide,
    Palette,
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
    pub const SETTINGS: u8 = TABLE | VIEW;
    pub const ANY: u8 = ROLL | SCAN;
}
use place::*;

/// The settings the digits make active, from 1.
pub const CHOSEN: [&str; 5] = ["exposure", "contrast", "black-point", "white-point", "saturation"];

/// The key that makes setting `key` active, if one does and it is short
/// enough to stand after its name.
pub fn digit(key: &str) -> Option<String> {
    CHOSEN.iter().position(|k| *k == key).and_then(|i| short_key(Act::Choose(i)))
}

/// The key of `act`, if it is a letter, a digit or as short.
pub fn short_key(act: Act) -> Option<String> {
    Some(keys_of(act)).filter(|k| (1..=3).contains(&k.chars().count()))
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

/// Why a key cannot be chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Escape, Tab and Space have their own work everywhere.
    Own,
    /// The system copies, cuts or pastes with it.
    Clipboard,
    /// The arrows move the frame of the holder on the Scan screen.
    Arrows,
    /// Ctrl of a Mac, where Cmd is the key for it.
    MacControl,
}

impl Refused {
    pub fn text(self) -> &'static str {
        match self {
            Refused::Own => tr!("Escape, Tab and Space keep their own work"),
            Refused::Clipboard => tr!("the system copies, cuts or pastes with it"),
            Refused::Arrows => tr!("the arrows move the selected frame of the holder"),
            Refused::MacControl => tr!("Cmd, not Ctrl, on a Mac"),
        }
    }
}

const fn digit_key(key: Key) -> bool {
    matches!(key, Key::Num0 | Key::Num1 | Key::Num2 | Key::Num3 | Key::Num4 | Key::Num5 | Key::Num6 | Key::Num7 | Key::Num8 | Key::Num9)
}

const fn sign_key(key: Key) -> bool {
    matches!(key, Key::Plus | Key::Equals | Key::Minus | Key::OpenBracket | Key::CloseBracket | Key::Questionmark)
}

const fn arrow_key(key: Key) -> bool {
    matches!(key, Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown)
}

/// F1 to F35.
pub fn function_key(key: Key) -> bool {
    key.name().strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok())
}

/// A key held with others, alone it is nothing.
pub fn held_key(key: Key) -> bool {
    use Key::*;
    matches!(key, ShiftLeft | ShiftRight | ControlLeft | ControlRight | AltLeft | AltRight | SuperLeft | SuperRight | CapsLock | NumLock | ScrollLock | Fn)
}

impl Press {
    /// The key just pressed, to be given to an action: as [`Press::is`] will
    /// know it again.
    pub fn of(pressed: Key, physical: Option<Key>, m: egui::Modifiers) -> Press {
        let digit = physical.filter(|p| digit_key(*p) && !sign_key(pressed));
        let key = digit.unwrap_or(pressed);
        let sign = sign_key(key);
        // AltGr on Windows is Ctrl and Alt: it makes the sign.
        let altgr = sign && m.ctrl && m.alt;
        Press { key, ctrl: m.command && !altgr, shift: m.shift && !sign && !digit_key(key), alt: m.alt && !altgr }
    }

    /// Why it cannot be given to what acts at `at`, if it cannot.
    fn refused(self, at: u8) -> Option<Refused> {
        let Press { key, ctrl, shift, alt } = self;
        let clipboard = matches!(key, Key::Copy | Key::Cut | Key::Paste) || (ctrl && !shift && !alt && matches!(key, Key::C | Key::X | Key::V)) || ((shift || ctrl) && key == Key::Insert) || (shift && key == Key::Delete);
        if matches!(key, Key::Escape | Key::Tab | Key::Space) {
            Some(Refused::Own)
        } else if clipboard {
            Some(Refused::Clipboard)
        } else if at & SCAN != 0 && arrow_key(key) && !ctrl && !alt {
            Some(Refused::Arrows)
        } else {
            None
        }
    }

    /// Whether it is this key pressed: a digit by its place, the others by
    /// what they bear; a sign or a digit whether it takes Shift (or AltGr)
    /// or not.
    fn is(self, pressed: Key, physical: Option<Key>, m: egui::Modifiers) -> bool {
        let (digit, sign) = (digit_key(self.key), sign_key(self.key));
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

    /// Whether one key pressed would be both.
    fn same(self, other: Press) -> bool {
        let is = |a: Press, b: Press| a.is(b.key, Some(b.key), egui::Modifiers { alt: b.alt, ctrl: b.ctrl, shift: b.shift, mac_cmd: false, command: b.ctrl });
        is(self, other) || is(other, self)
    }

    /// Whether it acts while a text is typed, which needs the others.
    fn while_typing(self) -> bool {
        let edits = arrow_key(self.key) || matches!(self.key, Key::A | Key::C | Key::V | Key::X | Key::Y | Key::Z | Key::Home | Key::End | Key::Delete | Key::Backspace);
        function_key(self.key) || (self.ctrl && !self.alt && !edits)
    }

    /// As `keys.toml` has it: "Ctrl+Shift+R", Ctrl being Cmd on a Mac.
    pub fn written(self) -> String {
        let held = [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+")];
        held.iter().filter(|h| h.0).map(|h| h.1).chain([self.key.name()]).collect()
    }

    /// What [`Press::written`] wrote, or a person.
    pub fn parse(text: &str) -> Option<Press> {
        let mut out = key(Key::Escape);
        let mut rest = text.trim();
        // The last is the key, be it "+" itself.
        while let Some((held, after)) = rest.split_once('+').filter(|(h, a)| !h.is_empty() && !a.is_empty()) {
            match held.trim().to_ascii_lowercase().as_str() {
                "ctrl" | "cmd" | "control" => out.ctrl = true,
                "alt" => out.alt = true,
                "shift" => out.shift = true,
                _ => return None,
            }
            rest = after.trim();
        }
        out.key = Key::from_name(rest).or_else(|| Key::from_name(&rest.to_uppercase()))?;
        // Neither needs it said.
        out.shift &= !sign_key(out.key) && !digit_key(out.key);
        (!held_key(out.key)).then_some(out)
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
            Key::Equals => "=",
            Key::Questionmark => "?",
            Key::Exclamationmark => "!",
            Key::Comma => ",",
            Key::Period => ".",
            Key::Colon => ":",
            Key::Semicolon => ";",
            Key::Slash => "/",
            Key::Backslash => "\\",
            Key::Quote => "'",
            Key::Backtick => "`",
            k => k.name(),
        };
        out
    }
}

/// What an action is about: how the keys' window and the palette sort them.
/// Nothing else depends on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cat {
    Go,
    Tools,
    Display,
    Frames,
    Selection,
    Settings,
    Crop,
    Masks,
    Retouch,
    Print,
    Scan,
    Roll,
    Libraries,
    App,
}

impl Cat {
    pub const ALL: [Cat; 14] = [Cat::Go, Cat::Tools, Cat::Display, Cat::Frames, Cat::Selection, Cat::Settings, Cat::Crop, Cat::Masks, Cat::Retouch, Cat::Print, Cat::Scan, Cat::Roll, Cat::Libraries, Cat::App];

    pub fn name(self) -> &'static str {
        match self {
            Cat::Go => tr!("Go to"),
            Cat::Tools => tr!("Tools"),
            Cat::Display => tr!("Display"),
            Cat::Frames => tr!("Frames"),
            Cat::Selection => tr!("Selection"),
            Cat::Settings => tr!("Settings"),
            Cat::Crop => tr!("Crop"),
            Cat::Masks => tr!("Masks"),
            Cat::Retouch => tr!("Retouch"),
            Cat::Print => tr!("Print"),
            Cat::Scan => tr!("Scan"),
            Cat::Roll => tr!("Roll"),
            Cat::Libraries => tr!("Libraries"),
            Cat::App => tr!("Application"),
        }
    }
}

/// An action that a key can have.
pub struct Entry {
    /// Its name in `keys.toml`: never changed.
    pub id: &'static str,
    pub act: Act,
    /// The first is its own; the others show it too.
    pub cats: &'static [Cat],
    pub at: u8,
    /// Its keys, the first being the one shown.
    keys: &'static [Press],
    name: &'static str,
    what: &'static str,
    /// Only worth a key: a step at a time, or what a click does as well.
    pub in_hand: bool,
    /// Done by `App::more_keys`.
    pub more: bool,
}

const fn entry(id: &'static str, act: Act, cats: &'static [Cat], at: u8, keys: &'static [Press], name: &'static str, what: &'static str) -> Entry {
    Entry { id, act, cats, at, keys, name, what, in_hand: false, more: false }
}

/// An action without a key of its own.
const fn more(id: &'static str, act: Act, cats: &'static [Cat], at: u8, name: &'static str, what: &'static str) -> Entry {
    Entry { more: true, ..entry(id, act, cats, at, &[], name, what) }
}

impl Entry {
    const fn in_hand(self) -> Entry {
        Entry { in_hand: true, ..self }
    }

    /// What it does, said by itself: a verb, and on what.
    pub fn name(&self) -> &'static str {
        t(self.name)
    }

    /// The same in English, whatever the language: what it is looked for by.
    pub fn english(&self) -> &'static str {
        self.name
    }

    pub fn what(&self) -> &'static str {
        t(self.what)
    }
}

/// What the mouse does, or a key that is not to be changed.
pub struct Note {
    pub cats: &'static [Cat],
    keys: &'static str,
    what: &'static str,
}

impl Note {
    pub fn keys(&self) -> &'static str {
        t(self.keys)
    }

    pub fn what(&self) -> &'static str {
        t(self.what)
    }
}

const fn note(cats: &'static [Cat], keys: &'static str, what: &'static str) -> Note {
    Note { cats, keys, what }
}

/// Every action, by what it is about.
pub static ENTRIES: &[Entry] = &[
    // Go to.
    entry("scan-screen", Act::OpenScan, &[Cat::Go], ANY, &[ctrl(Key::Num1)], "Go to the Scan screen", "scan into the roll open; even while typing"),
    entry("sheet", Act::LightTable, &[Cat::Go], ANY, &[ctrl(Key::Num2), ctrl(Key::L)], "Go to the sheet", "every frame of the roll, and the settings they share; even while typing"),
    entry("frame", Act::FrameStep, &[Cat::Go], ANY, &[ctrl(Key::Num3)], "Go to the frame view", "one frame large, and its own settings; even while typing"),
    entry("information", Act::InformationStep, &[Cat::Go], ANY, &[ctrl(Key::Num4)], "Go to the information", "what is known about the roll, its first field ready to type in"),
    entry("export-step", Act::ExportStep, &[Cat::Go], ANY, &[ctrl(Key::Num5)], "Go to the export", "what the export writes; even while typing"),
    entry("open-frame", Act::OpenFrame, &[Cat::Go], TABLE, &[key(Key::Enter)], "Open the frame", "the active frame, large").in_hand(),
    entry("done", Act::Done, &[Cat::Go], FRAME, &[key(Key::Enter)], "Finish with the tool", "done with the tool in hand, then back to the sheet (or Escape)").in_hand(),
    // Tools.
    entry("crop", Act::Crop, &[Cat::Tools], ROLL, &[key(Key::C)], "Crop", "the picture's outline to drag, held to a ratio"),
    entry("masks", Act::Masks, &[Cat::Tools], ROLL, &[key(Key::M)], "Draw masks", "a circle, a gradient or brush strokes, lighter or darker"),
    entry("retouch", Act::Retouch, &[Cat::Tools], ROLL, &[key(Key::S)], "Retouch", "the stamp: dust, a hair or a scratch covered with a clean place"),
    entry("print", Act::Print, &[Cat::Tools], ROLL, &[key(Key::T)], "Print", "the exposure in stops, the paper's grade, test strips"),
    entry("variants", Act::Ring, &[Cat::Tools], ROLL, &[key(Key::G)], "Show variants", "the frame among others of its color or tone, to click the right one"),
    entry("pipette", Act::Pipette, &[Cat::Tools, Cat::Settings], SETTINGS, &[key(Key::I)], "Pick with the pipette", "click what should be black in the frame view; again: white, then gray"),
    // Display.
    entry("negative", Act::Negative, &[Cat::Display], FRAME, &[key(Key::N)], "Show the negative", "as it was scanned, and the picture's place; again: the positive"),
    entry("compare", Act::Compare, &[Cat::Display], FRAME, &[key(Key::A)], "Compare before and after", "side by side; held: the picture before the changes"),
    entry("clipping", Act::Clipping, &[Cat::Display], FRAME, &[key(Key::J)], "Show what is clipped", "white in red, black in blue"),
    entry("defects", Act::Defects, &[Cat::Display], FRAME, &[key(Key::D)], "Show the dust found", "what the infrared cleaning repairs, in magenta"),
    entry("zoom", Act::ZoomToggle, &[Cat::Display], FRAME | SCAN, &[key(Key::Z)], "Zoom to 100 %", "again: the whole image (or double-click)"),
    entry("zoom-whole", Act::ZoomWhole, &[Cat::Display], FRAME | SCAN, &[key(Key::F)], "Show the whole image", "as large as its place lets it"),
    entry("zoom-in", Act::ZoomIn, &[Cat::Display], FRAME | SCAN, &[key(Key::Plus), key(Key::Equals)], "Zoom in", "or the wheel").in_hand(),
    entry("zoom-out", Act::ZoomOut, &[Cat::Display], FRAME | SCAN, &[key(Key::Minus)], "Zoom out", "or the wheel").in_hand(),
    entry("larger", Act::Larger, &[Cat::Display], TABLE, &[key(Key::Plus), key(Key::Equals)], "Make the sheet's frames larger", "or Ctrl+wheel").in_hand(),
    entry("smaller", Act::Smaller, &[Cat::Display], TABLE, &[key(Key::Minus)], "Make the sheet's frames smaller", "or Ctrl+wheel").in_hand(),
    entry("filmstrip", Act::Filmstrip, &[Cat::Display], FRAME, &[key(Key::F6)], "Show or hide the filmstrip", "the roll's frames under the one shown"),
    entry("side-panel", Act::SidePanel, &[Cat::Display], ROLL, &[key(Key::F7)], "Show or hide the side panel", "the settings, at the right"),
    entry("histogram", Act::Histogram, &[Cat::Display], ROLL, &[key(Key::F8)], "Show or hide the histogram", "at the top of the side panel"),
    entry("background", Act::Background, &[Cat::Display], ROLL, &[key(Key::F9)], "Change the pictures' background", "middle gray, black, white"),
    entry("full-screen", Act::FullScreen, &[Cat::Display], ANY, &[key(Key::F11), ctrl_shift(Key::F)], "Show the window full screen", "or back"),
    more("show-all", Act::ShowAll, &[Cat::Display], TABLE, "Show all the frames", "the rejected ones dimmed"),
    more("show-kept", Act::ShowKept, &[Cat::Display], TABLE, "Show the frames kept", "the rejected ones hidden"),
    more("show-rejected", Act::ShowRejected, &[Cat::Display], TABLE, "Show the rejected frames", "alone, to take some back"),
    // Frames.
    entry("previous", Act::Previous, &[Cat::Frames], ROLL, &[key(Key::ArrowLeft)], "Previous frame", "the one before, in the roll").in_hand(),
    entry("next", Act::Next, &[Cat::Frames], ROLL, &[key(Key::ArrowRight)], "Next frame", "the one after, in the roll").in_hand(),
    entry("row-up", Act::RowUp, &[Cat::Frames], TABLE, &[key(Key::ArrowUp)], "Frame above", "a row up").in_hand(),
    entry("row-down", Act::RowDown, &[Cat::Frames], TABLE, &[key(Key::ArrowDown)], "Frame below", "a row down").in_hand(),
    entry("first", Act::First, &[Cat::Frames], ROLL, &[key(Key::Home)], "First frame", "of the roll"),
    entry("last", Act::Last, &[Cat::Frames], ROLL, &[key(Key::End)], "Last frame", "of the roll"),
    entry("turn-right", Act::TurnRight, &[Cat::Frames, Cat::Scan], ANY, &[key(Key::R)], "Turn right", "the selected frames, a quarter turn; on the Scan screen, the preview as it is seen"),
    entry("turn-left", Act::TurnLeft, &[Cat::Frames, Cat::Scan], ANY, &[shift(Key::R)], "Turn left", "the selected frames, a quarter turn; on the Scan screen, the preview as it is seen"),
    entry("mirror", Act::Mirror, &[Cat::Frames], ROLL, &[key(Key::H)], "Mirror the frames", "those selected, or back"),
    entry("reject", Act::Reject, &[Cat::Frames], SETTINGS, &[key(Key::X)], "Reject the frames", "those selected: dimmed, left out of the export; or take them back"),
    entry("reset-frames", Act::ResetFrames, &[Cat::Frames], ROLL, &[ctrl_shift(Key::R)], "Reset the frames' settings", "those selected, back to the roll's settings"),
    entry("delete-frames", Act::DeleteFrames, &[Cat::Frames], SETTINGS, &[key(Key::Delete), ctrl(Key::Backspace)], "Delete the frames…", "those selected: their scans to the trash, after asking"),
    more("count-frames", Act::CountFrames, &[Cat::Frames], SETTINGS, "Leave the frames out of the analysis", "the roll's; again: those selected count in it"),
    more("keep-look", Act::KeepLook, &[Cat::Frames], SETTINGS, "Bring the frames to the roll, their look kept", "those selected that are off it: analysed with it again"),
    more("keep-settings", Act::KeepSettings, &[Cat::Frames], SETTINGS, "Bring the frames to the roll, their settings kept", "those selected that are off it: their look may change"),
    // Selection.
    entry("select-all", Act::SelectAll, &[Cat::Selection], ROLL, &[ctrl(Key::A)], "Select all the frames", "Escape: only one, then none"),
    entry("extend-left", Act::ExtendLeft, &[Cat::Selection], ROLL, &[shift(Key::ArrowLeft)], "Extend the selection left", "by a frame").in_hand(),
    entry("extend-right", Act::ExtendRight, &[Cat::Selection], ROLL, &[shift(Key::ArrowRight)], "Extend the selection right", "by a frame").in_hand(),
    entry("extend-up", Act::ExtendUp, &[Cat::Selection], TABLE, &[shift(Key::ArrowUp)], "Extend the selection up", "by a row").in_hand(),
    entry("extend-down", Act::ExtendDown, &[Cat::Selection], TABLE, &[shift(Key::ArrowDown)], "Extend the selection down", "by a row").in_hand(),
    entry("extend-first", Act::ExtendFirst, &[Cat::Selection], ROLL, &[shift(Key::Home)], "Extend the selection to the first frame", "from the active one").in_hand(),
    entry("extend-last", Act::ExtendLast, &[Cat::Selection], ROLL, &[shift(Key::End)], "Extend the selection to the last frame", "from the active one").in_hand(),
    more("invert-selection", Act::InvertSelection, &[Cat::Selection], TABLE, "Invert the selection", "the others, in place of those selected"),
    more("select-own", Act::SelectOwn, &[Cat::Selection], TABLE, "Select the frames with their own settings", "set apart from the roll"),
    more("select-apart", Act::SelectApart, &[Cat::Selection], TABLE, "Select the frames off the roll", "kept as they were set, the roll having changed since"),
    more("select-dusty", Act::SelectDusty, &[Cat::Selection], TABLE, "Select the dusty frames", "to clean and scan again"),
    more("select-soft", Act::SelectSoft, &[Cat::Selection], TABLE, "Select the soft frames", "less sharp than the others"),
    more("select-rejected", Act::SelectRejected, &[Cat::Selection], TABLE, "Select the rejected frames", "left out of the export"),
    // Settings.
    entry("choose-exposure", Act::Choose(0), &[Cat::Settings], SETTINGS, &[key(Key::Num1)], "Adjust the exposure", "the setting made active (or click its name)"),
    entry("choose-contrast", Act::Choose(1), &[Cat::Settings], SETTINGS, &[key(Key::Num2)], "Adjust the contrast", "the setting made active (or click its name)"),
    entry("choose-black-point", Act::Choose(2), &[Cat::Settings], SETTINGS, &[key(Key::Num3)], "Adjust the black point", "the setting made active (or click its name)"),
    entry("choose-white-point", Act::Choose(3), &[Cat::Settings], SETTINGS, &[key(Key::Num4)], "Adjust the white point", "the setting made active (or click its name)"),
    entry("choose-saturation", Act::Choose(4), &[Cat::Settings], SETTINGS, &[key(Key::Num5)], "Adjust the saturation", "the setting made active (or click its name)"),
    entry("setting-up-in-view", Act::SettingUp, &[Cat::Settings], VIEW, &[key(Key::ArrowUp)], "Raise the active setting, in the frame view", "a step").in_hand(),
    entry("setting-down-in-view", Act::SettingDown, &[Cat::Settings], VIEW, &[key(Key::ArrowDown)], "Lower the active setting, in the frame view", "a step").in_hand(),
    entry("setting-up-fine-in-view", Act::SettingUpFine, &[Cat::Settings], VIEW, &[shift(Key::ArrowUp)], "Raise the active setting a little, in the frame view", "a fine step").in_hand(),
    entry("setting-down-fine-in-view", Act::SettingDownFine, &[Cat::Settings], VIEW, &[shift(Key::ArrowDown)], "Lower the active setting a little, in the frame view", "a fine step").in_hand(),
    entry("setting-up", Act::SettingUp, &[Cat::Settings], SETTINGS, &[alt(Key::ArrowUp), key(Key::PageUp)], "Raise the active setting", "a step, on the sheet too").in_hand(),
    entry("setting-down", Act::SettingDown, &[Cat::Settings], SETTINGS, &[alt(Key::ArrowDown), key(Key::PageDown)], "Lower the active setting", "a step, on the sheet too").in_hand(),
    entry("setting-up-fine", Act::SettingUpFine, &[Cat::Settings], SETTINGS, &[alt_shift(Key::ArrowUp), shift(Key::PageUp)], "Raise the active setting a little", "a fine step, on the sheet too").in_hand(),
    entry("setting-down-fine", Act::SettingDownFine, &[Cat::Settings], SETTINGS, &[alt_shift(Key::ArrowDown), shift(Key::PageDown)], "Lower the active setting a little", "a fine step, on the sheet too").in_hand(),
    entry("setting-before", Act::SettingBefore, &[Cat::Settings], SETTINGS, &[alt(Key::ArrowLeft)], "Previous setting", "made active, in the panel's order").in_hand(),
    entry("setting-after", Act::SettingAfter, &[Cat::Settings], SETTINGS, &[alt(Key::ArrowRight)], "Next setting", "made active, in the panel's order").in_hand(),
    entry("setting-default", Act::SettingDefault, &[Cat::Settings], SETTINGS, &[key(Key::Backspace)], "Reset the active setting", "back to its default (a frame's: to the roll's)"),
    // Crop.
    entry("perspective-lines", Act::Lines, &[Cat::Crop], CROP | LINES, &[key(Key::P)], "Draw the perspective's lines", "along what should be upright or level"),
    entry("guide", Act::Guide, &[Cat::Crop], CROP | LINES, &[key(Key::O)], "Change the crop's guide", "thirds, golden ratio, spiral, diagonals, grid, none"),
    entry("spiral", Act::Spiral, &[Cat::Crop], CROP | LINES, &[shift(Key::O)], "Turn the spiral", "the guide's, a quarter turn"),
    more("turn-outline", Act::TurnOutline, &[Cat::Crop], CROP | LINES, "Turn the outline", "portrait for landscape; the picture stays as it is"),
    more("level-line", Act::LevelLine, &[Cat::Crop], CROP | LINES, "Draw a level line", "along a horizon or a wall: the picture is turned to make it straight"),
    more("straighten", Act::Straighten, &[Cat::Crop], CROP | LINES, "Straighten the perspective by itself", "by the straight lines of the picture, upright and level"),
    more("verticals", Act::Verticals, &[Cat::Crop], CROP | LINES, "Straighten the verticals only", "by the upright lines of the picture"),
    more("reset-crop", Act::ResetCrop, &[Cat::Crop], CROP | LINES, "Reset the crop", "the picture found again, not turned"),
    // Masks, retouching.
    more("new-circle", Act::NewCircle, &[Cat::Masks], MASKS, "Draw a circle", "then drag on the picture from the middle"),
    more("new-gradient", Act::NewGradient, &[Cat::Masks], MASKS, "Draw a gradient", "then drag on the picture from where it is whole"),
    more("new-brush", Act::NewBrush, &[Cat::Masks], MASKS, "Paint a mask", "then paint on the picture; Ctrl erases"),
    entry("mask-tint", Act::MaskTint, &[Cat::Masks], MASKS, &[key(Key::O)], "Show the mask in red", "the chosen one, always"),
    entry("brush-smaller", Act::BrushSmaller, &[Cat::Masks, Cat::Retouch], MASKS | RETOUCH, &[key(Key::OpenBracket)], "Smaller brush", "or stroke (or Shift+wheel)").in_hand(),
    entry("brush-larger", Act::BrushLarger, &[Cat::Masks, Cat::Retouch], MASKS | RETOUCH, &[key(Key::CloseBracket)], "Larger brush", "or stroke (or Shift+wheel)").in_hand(),
    entry("delete-part", Act::DeletePart, &[Cat::Masks, Cat::Retouch, Cat::Crop], MASKS | RETOUCH | LINES, &[key(Key::Delete), key(Key::Backspace)], "Delete what is chosen", "the chosen mask, stroke or line"),
    entry("other-source", Act::OtherSource, &[Cat::Retouch], RETOUCH, &[key(Key::X)], "Take another source", "for the chosen stroke"),
    entry("outlines", Act::Outlines, &[Cat::Retouch], RETOUCH, &[key(Key::O)], "Show or hide the strokes' outlines", "the picture alone, to judge"),
    // Print.
    entry("lighter", Act::Lighter, &[Cat::Print], PRINT, &[key(Key::ArrowUp)], "Lighter print", "a step less exposure").in_hand(),
    entry("darker", Act::Darker, &[Cat::Print], PRINT, &[key(Key::ArrowDown)], "Darker print", "a step more exposure").in_hand(),
    entry("harder", Act::Harder, &[Cat::Print], PRINT, &[key(Key::PageUp)], "Harder print", "half a grade (black and white)").in_hand(),
    entry("softer", Act::Softer, &[Cat::Print], PRINT, &[key(Key::PageDown)], "Softer print", "half a grade (black and white)").in_hand(),
    more("strip-time", Act::StripTime, &[Cat::Print], PRINT, "Test strip of the exposure", "seven times side by side; again: the picture"),
    more("strip-grade", Act::StripGrade, &[Cat::Print], PRINT, "Test strip of the grade", "seven papers side by side (black and white); again: the picture"),
    // Scan.
    entry("preview", Act::Preview, &[Cat::Scan], ANY, &[ctrl(Key::P)], "Preview the holder", "from the roll, it first goes to the Scan screen"),
    entry("scan", Act::Scan, &[Cat::Scan], SCAN, &[ctrl(Key::Enter)], "Scan the frames", "those of the preview; the roll comes back with the first one"),
    entry("remove-area", Act::RemoveArea, &[Cat::Scan], SCAN, &[key(Key::Delete), key(Key::Backspace)], "Remove the frame of the holder", "the selected one: it is not scanned"),
    more("eject", Act::Eject, &[Cat::Scan], SCAN, "Eject the holder", "the scanner gives it back"),
    // Roll.
    more("new-roll", Act::NewRoll, &[Cat::Roll], ANY, "New roll…", "a folder named, to scan into"),
    more("import", Act::Import, &[Cat::Roll], ANY, "Import pictures…", "a lab's, or a camera's, brought into a roll"),
    entry("open-roll", Act::OpenRoll, &[Cat::Roll], ANY, &[ctrl(Key::O)], "Open a roll…", "a folder of scans"),
    entry("save", Act::Save, &[Cat::Roll], ANY, &[ctrl(Key::S)], "Save now", "it also is by itself, after each change"),
    entry("undo", Act::Undo, &[Cat::Roll], ANY, &[ctrl(Key::Z)], "Undo", "the last change of the settings or the information"),
    entry("redo", Act::Redo, &[Cat::Roll], ANY, &[ctrl_shift(Key::Z), ctrl(Key::Y)], "Redo", "what was undone"),
    entry("export", Act::Export, &[Cat::Roll], ANY, &[ctrl(Key::E)], "Export", "from elsewhere, it first goes to the export"),
    more("recompute", Act::Recompute, &[Cat::Roll], ROLL, "Recompute the roll", "every frame measured again from the scans on disk"),
    more("renumber", Act::Renumber, &[Cat::Roll], ROLL, "Renumber the frames…", "as the negative does"),
    more("protect", Act::Protect, &[Cat::Roll], ROLL, "Protect the scans…", "parity beside them, to repair what a disk damages"),
    more("keep-version", Act::KeepVersion, &[Cat::Roll], ROLL, "Keep a version…", "the settings and the information under a name, to come back to"),
    // Libraries.
    more("recipes", Act::Recipes, &[Cat::Libraries], ROLL, "Edit the recipes…", "the files an export writes"),
    more("signatures", Act::Signatures, &[Cat::Libraries], ROLL, "Edit the signatures…", "a text or a picture on the positives"),
    more("borders", Act::Borders, &[Cat::Libraries], ROLL, "Edit the borders…", "around the positives"),
    more("presets", Act::Presets, &[Cat::Libraries], ROLL, "Manage the presets…", "settings kept under a name"),
    more("save-preset", Act::SavePreset, &[Cat::Libraries], ROLL, "Save these settings as a preset…", "those changed here, for any roll"),
    // Application.
    entry("palette", Act::Palette, &[Cat::App], ANY, &[ctrl_shift(Key::P)], "Find an action…", "typed by its name, done by Enter"),
    entry("help", Act::Help, &[Cat::App], ANY, &[key(Key::F1), key(Key::Questionmark)], "Keyboard and mouse", "this window: what the keys do, and to change them"),
    entry("performance", Act::Performance, &[Cat::App], ANY, &[], "Show the performance", "how long the work takes"),
    more("report", Act::Report, &[Cat::App], ANY, "Show the report", "every line of the work, the errors too"),
    more("user-guide", Act::UserGuide, &[Cat::App], ANY, "Open the user guide", "in the browser"),
    entry("interface-larger", Act::InterfaceLarger, &[Cat::App], ANY, &[ctrl(Key::Plus), ctrl(Key::Equals)], "Larger interface", "its texts and its buttons"),
    entry("interface-smaller", Act::InterfaceSmaller, &[Cat::App], ANY, &[ctrl(Key::Minus)], "Smaller interface", "its texts and its buttons"),
    entry("interface-normal", Act::InterfaceNormal, &[Cat::App], ANY, &[ctrl(Key::Num0)], "Interface at 100 %", "neither larger nor smaller"),
];

/// What goes with them and is not to be changed.
pub static NOTES: &[Note] = &[
    note(&[Cat::Display], "drag, Space+drag", "move the image (right or middle button on the scan's frames)"),
    note(&[Cat::Frames, Cat::Settings], "Ctrl+C, Ctrl+V", "copy the frame's own settings, paste them on the selected frames"),
    note(&[Cat::Frames], "right click", "the same on a frame of the sheet"),
    note(&[Cat::Selection], "Ctrl+click, Shift+click", "add or remove a frame; all those up to it"),
    note(&[Cat::Selection], "Escape", "stop the work under way, else only one frame selected, then none"),
    note(&[Cat::Settings], "wheel", "scroll; with Ctrl, over a setting: move it a step (also with Shift: a fine step)"),
    note(&[Cat::Settings], "double-click", "on a setting's name or slider: back to its default"),
    note(&[Cat::Crop], "drag", "outside the outline: turn the picture; with Shift, by half degrees"),
    note(&[Cat::Crop], "Ctrl+drag", "draw a line that should be level or upright: the picture is turned to make it so"),
    note(&[Cat::Masks], "Ctrl", "held while painting: erase"),
    note(&[Cat::Masks], "Ctrl+C, Ctrl+V", "copy the masks, paste them on the selected frames"),
    note(&[Cat::Scan], "arrows", "move the selected frame of the holder (Shift: 1 mm)"),
    note(&[Cat::App], "Tab, Shift+Tab", "the next, the previous control (Space: click it); Escape: the keyboard back to these keys"),
];

/// The keys in force, and what is asked without one.
struct Used {
    /// Of each of [`ENTRIES`].
    keys: Vec<Vec<Press>>,
    /// The action asked by [`run`], for the next frame; that of this one.
    next: Option<Act>,
    now: Option<Act>,
    /// The last key that did something, and what.
    last: Option<(Act, Key)>,
}

// The interface is drawn by one thread; in the tests, each has its window.
thread_local! {
    static USED: RefCell<Used> = RefCell::new(Used { keys: in_force(&Keys::default()).0, next: None, now: None, last: None });
}

/// The keys of each of [`ENTRIES`] with the user's `theirs`; and what of
/// these does not do, for the report.
fn in_force(theirs: &Keys) -> (Vec<Vec<Press>>, Vec<String>) {
    let mut wrong: Vec<String> = theirs.actions().filter(|a| !ENTRIES.iter().any(|e| e.id == *a)).map(|a| format!("{a}: no such action, left as it is")).collect();
    let mut out: Vec<Option<Vec<Press>>> = ENTRIES.iter().map(|_| None).collect();
    for (i, e) in ENTRIES.iter().enumerate() {
        let Some(texts) = theirs.get(e.id) else { continue };
        let mut keys = Vec::new();
        for text in texts {
            match Press::parse(text) {
                None => wrong.push(format!("{}: {text:?} is no key", e.id)),
                Some(p) if p.refused(e.at).is_some() => wrong.push(format!("{}: {text} cannot be given", e.id)),
                Some(p) => match out.iter().zip(ENTRIES).find(|(k, o)| clash(e, o) && k.iter().flatten().any(|q| q.same(p))) {
                    Some((_, o)) => wrong.push(format!("{}: {text} is already {}'s", e.id, o.id)),
                    None if !keys.contains(&p) => keys.push(p),
                    None => {}
                },
            }
        }
        out[i] = Some(keys);
    }
    // Theirs win: the table's give way.
    let keys = ENTRIES.iter().zip(&out).map(|(e, k)| k.clone().unwrap_or_else(|| e.keys.iter().copied().filter(|p| !out.iter().zip(ENTRIES).any(|(k, o)| clash(e, o) && k.iter().flatten().any(|q| q.same(*p)))).collect()));
    (keys.collect(), wrong)
}

/// Whether one key cannot be both's: two actions, somewhere together.
fn clash(a: &Entry, b: &Entry) -> bool {
    a.act != b.act && a.at & b.at != 0
}

/// The user's keys `theirs` in force from now on; what does not do in them,
/// for the report.
pub fn set(theirs: &Keys) -> Vec<String> {
    let (keys, wrong) = in_force(theirs);
    USED.with_borrow_mut(|u| u.keys = keys);
    wrong
}

/// The keys of `ENTRIES[i]` now.
pub fn keys(i: usize) -> Vec<Press> {
    USED.with_borrow(|u| u.keys[i].clone())
}

/// Whether the keys of `ENTRIES[i]` are not its own.
pub fn changed(i: usize) -> bool {
    USED.with_borrow(|u| u.keys[i] != ENTRIES[i].keys)
}

/// The keys `ENTRIES[i]` has when nothing is changed.
pub fn own(i: usize) -> &'static [Press] {
    ENTRIES[i].keys
}

/// Why `press` cannot be given to `ENTRIES[i]`, if it cannot.
pub fn refused(i: usize, press: Press) -> Option<Refused> {
    press.refused(ENTRIES[i].at)
}

/// What has `press` now, where `ENTRIES[i]` acts too.
pub fn taken_by(i: usize, press: Press) -> Option<usize> {
    USED.with_borrow(|u| (0..ENTRIES.len()).find(|&k| clash(&ENTRIES[i], &ENTRIES[k]) && u.keys[k].iter().any(|q| q.same(press))))
}

/// `presses` taken from those of the user's keys that would keep them from
/// `ENTRIES[i]`; the table's give way by themselves.
fn free(theirs: &mut Keys, i: usize, presses: &[Press]) {
    for (k, e) in ENTRIES.iter().enumerate() {
        if clash(&ENTRIES[i], e) && theirs.get(e.id).is_some() {
            let left: Vec<Press> = keys(k).into_iter().filter(|q| !presses.iter().any(|p| q.same(*p))).collect();
            if left != keys(k) {
                write(theirs, k, &left);
            }
        }
    }
}

/// `ENTRIES[i]` has `keys` in the user's: nothing is written of its own.
fn write(theirs: &mut Keys, i: usize, keys: &[Press]) {
    let e = &ENTRIES[i];
    if keys == e.keys {
        theirs.remove(e.id);
    } else {
        theirs.set(e.id, keys.iter().map(|p| p.written()).collect());
    }
}

/// `ENTRIES[i]` given `press` in the user's keys, in place of `old` or one
/// more; whatever had it has it no more.
pub fn give(theirs: &mut Keys, i: usize, old: Option<Press>, press: Press) {
    let mut now = keys(i);
    match old.and_then(|o| now.iter().position(|p| *p == o)) {
        Some(k) => now[k] = press,
        None => now.push(press),
    }
    // Once: another that is the same key goes.
    let at = now.iter().position(|p| *p == press);
    let mut n = 0;
    now.retain(|p| {
        n += 1;
        Some(n - 1) == at || !p.same(press)
    });
    free(theirs, i, &[press]);
    write(theirs, i, &now);
}

/// `ENTRIES[i]` without `press` in the user's keys.
pub fn take_away(theirs: &mut Keys, i: usize, press: Press) {
    let left: Vec<Press> = keys(i).into_iter().filter(|p| *p != press).collect();
    write(theirs, i, &left);
}

/// `ENTRIES[i]` with its own keys again, taken back from whatever has them.
pub fn give_back(theirs: &mut Keys, i: usize) {
    free(theirs, i, ENTRIES[i].keys);
    theirs.remove(ENTRIES[i].id);
}

/// The keys of `act` at `at`, the one shown first.
fn presses(act: Act, at: u8) -> Vec<Press> {
    USED.with_borrow(|u| ENTRIES.iter().zip(&u.keys).filter(|(e, _)| e.act == act && e.at & at != 0).flat_map(|(_, k)| k).copied().collect())
}

/// `act` done in the next frame, as if its key were pressed: whatever asks
/// for it ([`count`]) has it, once. Nothing does: it is forgotten.
pub fn run(act: Act) {
    USED.with_borrow_mut(|u| u.next = Some(act));
}

/// A frame begins: what [`run`] asked is for it, and for it alone.
pub fn begin_frame() {
    USED.with_borrow_mut(|u| u.now = u.next.take());
}

/// What [`run`] asked that nothing took, in this frame.
#[cfg(test)]
pub fn left() -> Option<Act> {
    USED.with_borrow(|u| u.now)
}

/// How many times the keys of `act` were pressed this frame, at `at`; taken
/// from the events, so that nothing else sees them.
///
/// A widget that has the keyboard (Tab goes from one to the next) takes the
/// keys it is used with: Enter and Space click it, the arrows move it. A text
/// being typed leaves those with Ctrl that it does not use, and F1 to F35.
pub fn count(ctx: &egui::Context, act: Act, at: u8) -> usize {
    if USED.with_borrow_mut(|u| u.now.take_if(|a| *a == act)).is_some() {
        USED.with_borrow_mut(|u| u.last = None);
        return 1;
    }
    if !ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))) {
        return 0;
    }
    let (focused, typing) = (ctx.memory(|m| m.focused().is_some()), ctx.text_edit_focused());
    let its = |k: Key, m: &egui::Modifiers| focused && !m.command && !m.alt && (matches!(k, Key::Enter | Key::Space) || arrow_key(k));
    let presses: Vec<Press> = presses(act, at).into_iter().filter(|p| !typing || p.while_typing()).collect();
    let (mut n, mut last) = (0, None);
    ctx.input_mut(|i| {
        i.events.retain(|e| match e {
            egui::Event::Key { key, physical_key, pressed: true, repeat, modifiers } if !its(*key, modifiers) && presses.iter().any(|p| p.is(*key, *physical_key, *modifiers)) => {
                n += usize::from(!repeat || act.repeats());
                last = Some((act, *key));
                false
            }
            _ => true,
        })
    });
    if last.is_some() {
        USED.with_borrow_mut(|u| u.last = last);
    }
    n
}

/// Whether a key of `act` was pressed this frame, at `at`; see [`count`].
pub fn pressed(ctx: &egui::Context, act: Act, at: u8) -> bool {
    count(ctx, act, at) > 0
}

/// Whether the key that did `act` last is still held.
pub fn held(ctx: &egui::Context, act: Act) -> bool {
    let last = USED.with_borrow(|u| u.last).filter(|l| l.0 == act);
    last.is_some_and(|(_, key)| ctx.input(|i| i.focused && i.key_down(key)))
}

/// Whether the key event is `act`'s, wherever it acts.
pub fn is(act: Act, key: Key, physical: Option<Key>, m: egui::Modifiers) -> bool {
    presses(act, ANY).iter().any(|p| p.is(key, physical, m))
}

/// The key of `act` to show; empty: it has none.
pub fn keys_of(act: Act) -> String {
    keys_at(act, ANY)
}

/// The key of `act` to show, at `at`.
pub fn keys_at(act: Act, at: u8) -> String {
    presses(act, at).first().map(|p| p.text()).unwrap_or_default()
}

/// A text with the keys of `acts` after it, those that have one.
pub fn hints(text: impl std::fmt::Display, acts: &[Act]) -> String {
    let keys: Vec<String> = acts.iter().map(|a| keys_of(*a)).filter(|k| !k.is_empty()).collect();
    if keys.is_empty() { text.to_string() } else { format!("{text} ({})", keys.join(", ")) }
}

/// A hover text with the key of `act` after it.
pub fn hint(text: impl std::fmt::Display, act: Act) -> String {
    hints(text, &[act])
}

/// Where `act` does something: every place of its rows.
pub fn places(act: Act) -> u8 {
    ENTRIES.iter().filter(|e| e.act == act).fold(0, |at, e| at | e.at)
}

/// The table's texts, to translate.
#[cfg(test)]
pub fn texts() -> Vec<&'static str> {
    ENTRIES.iter().flat_map(|e| [e.name, e.what]).chain(NOTES.iter().flat_map(|n| [n.keys, n.what])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;

    fn index(id: &str) -> usize {
        ENTRIES.iter().position(|e| e.id == id).unwrap()
    }

    fn texts_of(id: &str) -> Vec<String> {
        keys(index(id)).into_iter().map(Press::text).collect()
    }

    /// On each screen, a key does one thing.
    #[test]
    fn no_key_does_two_things() {
        for (i, a) in ENTRIES.iter().enumerate() {
            for b in &ENTRIES[i + 1..] {
                let both = a.keys.iter().find(|p| b.keys.iter().any(|q| q.same(**p)));
                assert!(!clash(a, b) || both.is_none(), "{} and {}: {}", a.id, b.id, both.unwrap().text());
            }
            assert!(a.keys.iter().all(|p| p.refused(a.at).is_none()), "{}", a.id);
        }
    }

    /// The guide's page has every key plenka comes with, and every action
    /// without one (the sources of a crate have no guide).
    #[test]
    fn the_guide_has_the_keys() {
        use crate::i18n::{set, Lang};
        let fr = [("Shift", "Maj"), ("Left", "Gauche"), ("Right", "Droite"), ("Up", "Haut"), ("Down", "Bas"), ("Home", "Début"), ("End", "Fin"), ("PageUp", "Page préc."), ("PageDown", "Page suiv."), ("Enter", "Entrée"), ("Delete", "Suppr"), ("Backspace", "Retour arrière")];
        let en = [("PageUp", "Page Up"), ("PageDown", "Page Down")];
        for (lang, folder, names) in [(Lang::En, "en", &en[..]), (Lang::Fr, "fr", &fr[..])] {
            let Ok(page) = std::fs::read_to_string(format!("{}/../book/{folder}/src/keyboard.md", env!("CARGO_MANIFEST_DIR"))) else { return };
            set(lang);
            for e in ENTRIES {
                for p in e.keys.iter().filter(|p| p.key != Key::Equals) {
                    let sign = |k: Key| match k {
                        Key::Plus => "+",
                        Key::Minus => "-",
                        Key::OpenBracket => "[",
                        Key::CloseBracket => "]",
                        Key::Questionmark => "?",
                        k => k.name(),
                    };
                    let held = [(p.ctrl, "Ctrl"), (p.alt, "Alt"), (p.shift, "Shift")];
                    let all = held.iter().filter(|h| h.0).map(|h| h.1).chain([sign(p.key)]);
                    let keys: Vec<String> = all.map(|k| format!("<kbd>{}</kbd>", names.iter().find(|n| n.0 == k).map_or(k, |n| n.1))).collect();
                    assert!(page.contains(&keys.join("+")), "{folder}: {} of {}", keys.join("+"), e.id);
                }
                assert!(!e.keys.is_empty() || page.contains(e.name()), "{folder}: {}", e.name());
            }
        }
        set(Lang::En);
    }

    /// Each has a name of its own, in both files and on the screen; two rows of
    /// one action act at different keys.
    #[test]
    fn every_action_is_named() {
        for (i, a) in ENTRIES.iter().enumerate() {
            assert!(!a.cats.is_empty() && a.at != 0, "{}", a.id);
            assert!(a.id.chars().all(|c| c.is_ascii_lowercase() || c == '-'), "{}", a.id);
            for b in &ENTRIES[i + 1..] {
                assert!(a.id != b.id && a.name != b.name, "{}", b.id);
            }
        }
        for cat in Cat::ALL {
            assert!(ENTRIES.iter().any(|e| e.cats[0] == cat) && !cat.name().is_empty(), "{cat:?}");
        }
    }

    /// Written and read again, every key is the same.
    #[test]
    fn keys_as_the_file_has_them() {
        for p in ENTRIES.iter().flat_map(|e| e.keys) {
            assert_eq!(Press::parse(&p.written()), Some(*p), "{}", p.written());
        }
        assert_eq!(Press::parse("ctrl + shift+r"), Some(ctrl_shift(Key::R)));
        assert_eq!(Press::parse("Cmd++"), Some(ctrl(Key::Plus)));
        assert_eq!(Press::parse("Shift+1"), Some(key(Key::Num1)));
        for bad in ["", "Ctrl+", "Hyper+K", "Ctrl+ShiftLeft", "nothing"] {
            assert_eq!(Press::parse(bad), None, "{bad}");
        }
    }

    /// The user's key wins over the table's, which comes back with it.
    #[test]
    fn a_key_changed_and_given_back() {
        let mut k = Keys::default();
        assert!(set(&k).is_empty());
        let (crop, masks, reject) = (index("crop"), index("masks"), index("reject"));
        assert_eq!(taken_by(crop, key(Key::M)), Some(masks));
        assert_eq!(taken_by(crop, key(Key::X)), Some(reject));
        // On screens apart, nothing is.
        assert_eq!(taken_by(index("guide"), key(Key::Backtick)), None);
        give(&mut k, crop, Some(key(Key::C)), key(Key::M));
        assert!(set(&k).is_empty());
        assert_eq!((texts_of("crop"), texts_of("masks").len()), (vec!["M".to_string()], 0));
        assert!(changed(crop) && changed(masks) && k.get("masks").is_none());
        assert_eq!(hint("x", Act::Masks), "x");
        // The masks given another, then M back: taken from the crop.
        give(&mut k, masks, None, key(Key::K));
        set(&k);
        give_back(&mut k, masks);
        set(&k);
        assert_eq!((texts_of("masks"), texts_of("crop").len()), (vec!["M".to_string()], 0));
        assert!(!changed(masks) && k.get("crop") == Some(&[][..]));
        give_back(&mut k, crop);
        set(&k);
        assert!((0..ENTRIES.len()).all(|i| !changed(i)) && k.actions().next().is_none());
        // One more, then only it; its own put back by hand is nothing changed.
        let undo = index("undo");
        give(&mut k, undo, None, key(Key::F2));
        set(&k);
        take_away(&mut k, undo, ctrl(Key::Z));
        set(&k);
        assert_eq!(texts_of("undo"), ["F2"]);
        give(&mut k, undo, Some(key(Key::F2)), ctrl(Key::Z));
        set(&k);
        assert!(!changed(undo) && k.get("undo").is_none());
    }

    /// Two keys of an action taken by another one: both come back.
    #[test]
    fn every_key_is_given_back() {
        let mut k = Keys::default();
        set(&k);
        let (redo, crop) = (index("redo"), index("crop"));
        for p in own(redo) {
            give(&mut k, crop, None, *p);
            set(&k);
        }
        assert!(texts_of("redo").is_empty() && texts_of("crop").len() == 3);
        give_back(&mut k, redo);
        assert!(set(&k).is_empty());
        assert_eq!((texts_of("redo").len(), texts_of("crop")), (2, vec!["C".to_string()]));
        assert!(k.actions().next().is_none(), "nothing is changed any more");
    }

    /// The keys are shown by what they bear, those held before.
    #[test]
    fn keys_as_shown() {
        let held = if cfg!(target_os = "macos") { "Cmd+" } else { "Ctrl+" };
        for (p, text) in [
            (key(Key::Exclamationmark), "!"),
            (key(Key::Comma), ","),
            (key(Key::Period), "."),
            (key(Key::Colon), ":"),
            (key(Key::Semicolon), ";"),
            (key(Key::Slash), "/"),
            (key(Key::Backslash), "\\"),
            (key(Key::Quote), "'"),
            (key(Key::Backtick), "`"),
            (key(Key::Equals), "="),
            (shift(Key::ArrowUp), "Shift+Up arrow"),
            (alt(Key::PageDown), "Alt+Page Down"),
            (alt_shift(Key::K), "Alt+Shift+K"),
            (ctrl(Key::F2), "{}F2"),
            (ctrl_shift(Key::K), "{}Shift+K"),
        ] {
            assert_eq!(p.text(), text.replace("{}", held));
            assert_eq!(Press::parse(&p.written()), Some(p), "{text}");
        }
        assert!(function_key(Key::F1) && function_key(Key::F35) && !function_key(Key::F));
    }

    /// Two actions on one key are in each other's way where both act, unless
    /// they are the same one.
    #[test]
    fn what_clashes() {
        let a = entry("a", Act::Crop, &[Cat::Tools], TABLE | VIEW, &[], "A", "");
        let b = more("b", Act::Masks, &[Cat::Tools], VIEW, "B", "").in_hand();
        assert!(b.more && b.in_hand && !a.more && !a.in_hand);
        assert!(clash(&a, &b));
        assert!(!clash(&a, &more("c", Act::Eject, &[Cat::Scan], SCAN, "C", "")));
        assert!(!clash(&a, &more("d", Act::Crop, &[Cat::Tools], VIEW, "D", "")));
    }

    /// What a file written by hand has wrong is told, the rest is used.
    #[test]
    fn a_file_with_mistakes() {
        let k = Keys::parse("[keys]\ncrop = \"K\"\nmasks = [\"K\", \"B\", \"B\"]\nundo = [\"Tab\", \"Q?\"]\nlater = \"J\"\n", "k").unwrap();
        let wrong = set(&k);
        assert_eq!(wrong.len(), 4, "{wrong:?}");
        assert_eq!((texts_of("crop"), texts_of("masks"), texts_of("undo").len()), (vec!["K".into()], vec!["B".into()], 0));
        set(&Keys::default());
    }

    /// As egui gives the keys of each keyboard: (what it bears, its place,
    /// Shift).
    #[test]
    fn digits_and_signs_on_qwerty_and_azerty() {
        let act = |key, physical, shift, at| {
            let m = Modifiers { shift, ..Modifiers::NONE };
            ENTRIES.iter().filter(|e| e.at & at != 0).find(|e| e.keys.iter().any(|p| p.is(key, physical, m))).map(|e| e.act)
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

    /// A key given is known again when pressed, on both keyboards.
    #[test]
    fn a_key_pressed_to_be_given() {
        let altgr = Modifiers { alt: true, ctrl: true, command: true, ..Modifiers::NONE };
        for (pressed, physical, m, text) in [
            (Key::K, Some(Key::K), Modifiers::NONE, "K"),
            (Key::R, Some(Key::R), Modifiers::SHIFT, "Shift+R"),
            // AZERTY: ' and 4 are one key; - is the sign, wherever it is.
            (Key::Quote, Some(Key::Num4), Modifiers::NONE, "4"),
            (Key::Num4, Some(Key::Num4), Modifiers::SHIFT, "4"),
            (Key::Minus, Some(Key::Num6), Modifiers::NONE, "-"),
            (Key::CloseBracket, Some(Key::Minus), altgr, "]"),
            (Key::Plus, Some(Key::Equals), Modifiers::SHIFT, "+"),
            (Key::F5, None, Modifiers::NONE, "F5"),
        ] {
            let p = Press::of(pressed, physical, m);
            assert_eq!(p.text(), text);
            assert!(p.is(pressed, physical, m), "{text}");
        }
        assert!(held_key(Key::ShiftLeft) && !held_key(Key::S));
    }

    #[test]
    fn keys_that_cannot_be_given() {
        for (text, at, why) in [("Escape", VIEW, Some(Refused::Own)), ("Ctrl+C", VIEW, Some(Refused::Clipboard)), ("Shift+Delete", VIEW, Some(Refused::Clipboard)), ("Shift+Up", SCAN, Some(Refused::Arrows)), ("Shift+Up", VIEW, None), ("Alt+Up", ANY, None), ("Ctrl+Shift+C", ANY, None)] {
            assert_eq!(Press::parse(text).unwrap().refused(at), why, "{text}");
        }
        assert!([Refused::Own, Refused::Clipboard, Refused::Arrows, Refused::MacControl].iter().all(|r| !r.text().is_empty()));
        // While a text is typed: not what types, nor what edits.
        for (text, acts) in [("L", false), ("Shift+L", false), ("Ctrl+L", true), ("F7", true), ("F", false), ("Ctrl+A", false), ("Ctrl+Left", false), ("Alt+L", false)] {
            assert_eq!(Press::parse(text).unwrap().while_typing(), acts, "{text}");
        }
    }
}
