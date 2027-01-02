// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The errors often met, in the interface's language.

use crate::i18n::tr;

/// The ends of an error's line, as the other crates and the system write them, and what is
/// said instead.
fn causes() -> Vec<(&'static str, &'static str)> {
    vec![
        ("not saved: the file was changed since plenka read it", tr!("not saved: the file was changed since plenka read it")),
        ("not a little-endian TIFF", tr!("not a TIFF file plenka reads")),
        ("truncated pixel data", tr!("the file is cut short")),
        ("truncated", tr!("the file is cut short")),
        ("not a folder", tr!("not a folder")),
        ("neither a JPEG, a TIFF nor a camera's raw file that is known", tr!("neither a JPEG, a TIFF nor a camera's raw file that is known")),
        ("a JPEG cut short", tr!("the file is cut short")),
        ("a CMYK JPEG, for a press: save it as RGB first", tr!("a CMYK JPEG, for a press: save it as RGB first")),
        ("a big-endian TIFF: save it again as an ordinary (Intel) one", tr!("a big-endian TIFF: save it again as an ordinary (Intel) one")),
        ("a raw file that cannot be read: damaged, or of a kind not known", tr!("a raw file that cannot be read: damaged, or of a kind not known")),
        ("its name makes it a scan of this roll already; put the originals in a folder of their own", tr!("its name makes it a scan of this roll already; put the originals in a folder of their own")),
        ("a color picture, and the roll's scans are gray: import it into another folder", tr!("a color picture, and the roll's scans are gray: import it into another roll")),
        ("no matching scanner found (try `plenka list`)", tr!("no scanner found: is it on, and its USB cable in?")),
        ("cannot open the scanner (permissions? see udev/60-plenka.rules)", tr!("the scanner cannot be opened: the system does not allow it (see Installing in the guide)")),
        ("the scanner did not answer in time", tr!("the scanner did not answer in time")),
        ("scanner is in use by another program", tr!("the scanner is in use by another program")),
        ("another film holder is in the scanner: make a preview of it", tr!("another film holder is in the scanner: make a preview of it")),
        ("the scanner lost the film holder, which slipped as it moved: push it in again", tr!("the scanner lost the film holder, which slipped as it moved: push it in again")),
        ("the scanner stopped sending the image", tr!("the scanner stopped sending the image")),
        ("no camera found: is it on, its USB cable in, and its USB mode not that of a card reader?", tr!("no camera found: is it on, its USB cable in, and its USB mode not that of a card reader?")),
        ("plenka does not drive this camera by USB: import its pictures, or watch the folder its own program saves them in", tr!("plenka does not drive this camera by USB: import its pictures, or watch the folder its own program saves them in")),
        ("it takes no order from the computer: set its USB connection to PC Remote or, if it has no such choice, import its pictures", tr!("it takes no order from the computer: set its USB connection to PC Remote or, if it has no such choice, import its pictures")),
        ("several cameras are connected: leave one", tr!("several cameras are connected: leave one")),
        ("this camera cannot be driven: its model has not what plenka needs, or its USB mode is another (a Fujifilm: USB tether shooting; a Sony: PC Remote)", tr!("this camera cannot be driven: its model has not what plenka needs, or its USB mode is another (a Fujifilm: USB tether shooting; a Sony: PC Remote)")),
        ("the camera did not answer in time", tr!("the camera did not answer in time")),
        ("the camera is in use by another program (gphoto2, or the desktop's file manager: eject it there)", tr!("the camera is in use by another program (gphoto2, or the desktop's file manager: eject it there)")),
        ("the camera released, but no picture came", tr!("the camera released, but no picture came")),
        ("No such file or directory (os error 2)", tr!("no such file or folder")),
        ("Permission denied (os error 13)", tr!("no right to read or write there")),
        ("No space left on device (os error 28)", tr!("the disk is full")),
    ]
}

/// What a camera was asked, then why it refused.
fn refusals() -> Vec<(&'static str, &'static str)> {
    vec![
        ("releasing the shutter", tr!("releasing the shutter")),
        ("focusing", tr!("focusing")),
        ("moving the focus", tr!("moving the focus")),
        ("live view", tr!("live view")),
        ("magnifying the live view", tr!("magnifying the live view")),
        ("sending the picture", tr!("sending the picture")),
        ("setting the aperture", tr!("setting the aperture")),
        ("setting the shutter speed", tr!("setting the shutter speed")),
        ("setting the ISO", tr!("setting the ISO")),
        ("being driven from here", tr!("being driven from here")),
        ("reading a setting", tr!("reading a setting")),
        ("describing a setting", tr!("describing a setting")),
        ("reading its settings", tr!("reading its settings")),
        ("asking what is new", tr!("asking what is new")),
        ("describing the picture", tr!("describing the picture")),
        ("sending the pictures to the computer", tr!("sending the pictures to the computer")),
        ("sending the pictures to its memory", tr!("sending the pictures to its memory")),
        ("asking where the pictures go", tr!("asking where the pictures go")),
        ("asking for raw files", tr!("asking for raw files")),
        ("giving its settings to the computer", tr!("giving its settings to the computer")),
        ("focusing by hand", tr!("focusing by hand")),
        ("putting its settings back", tr!("putting its settings back")),
        ("giving its settings back", tr!("giving its settings back")),
        ("ending the session", tr!("ending the session")),
        ("opening a session", tr!("opening a session")),
        ("it does not know this operation", tr!("it does not know this operation")),
        ("its card is full", tr!("its card is full")),
        ("its card is protected", tr!("its card is protected")),
        ("it has no card", tr!("it has no card")),
        ("it is busy", tr!("it is busy")),
        ("it could not focus", tr!("it could not focus")),
        ("wrong setting for this mode", tr!("wrong setting for this mode")),
        ("it is not ready", tr!("it is not ready")),
        ("its battery is low", tr!("its battery is low")),
        ("put its lens on MF: this model focuses before it releases", tr!("put its lens on MF: this model focuses before it releases")),
        ("live view is off", tr!("live view is off")),
        ("too small a move for this lens", tr!("too small a move for this lens")),
        ("not in its present state (a menu open, live view, no lens?)", tr!("not in its present state (a menu open, live view, no lens?)")),
    ]
}

/// A camera's refusal: `focusing: the camera refused, it is busy (0x2019)`.
fn refusal(line: &str) -> Option<String> {
    let (what, why) = line.split_once(": the camera refused, ")?;
    let why = why.rsplit_once(" (0x").map_or(why, |w| w.0);
    let all = refusals();
    let said = |t: &str| all.iter().find(|r| r.0 == t).map_or(t.to_string(), |r| r.1.to_string());
    Some(tr!("{}: the camera refused, {}", said(what), said(why)))
}

/// An error's line in the interface's language, where it is one of those
/// often met: what it is about, then why. The report keeps the line as it is.
pub(crate) fn in_words(line: &str) -> String {
    if let Some((n, why)) = line.strip_prefix("frame ").and_then(|l| l.split_once(": ")).filter(|(n, _)| n.parse::<u32>().is_ok()) {
        return format!("{}: {}", tr!("frame {}", n), in_words(why));
    }
    for (what, said) in [("export: ", tr!("export")), ("scan: ", tr!("scan")), ("history: ", tr!("history"))] {
        if let Some(why) = line.strip_prefix(what) {
            return format!("{said}: {}", in_words(why));
        }
    }
    if let Some(why) = line.strip_prefix("not saved: the file there does not read, it is left as it is: ") {
        return tr!("not saved: the file there does not read, it is left as it is: {}", why);
    }
    if let Some(why) = line.strip_prefix("the picture cannot be measured: ") {
        return tr!("the picture cannot be measured: {}", in_words(why));
    }
    if let Some((need, free, folder)) = line.strip_prefix("not enough room on the disk: about ").and_then(|l| l.split_once(" needed, ")).and_then(|(need, l)| l.split_once(" free in ").map(|(free, folder)| (need, free, folder))) {
        return tr!("not enough room on the disk: about {} needed, {} free in {}", need, free, folder);
    }
    if let Some(said) = refusal(line) {
        return said;
    }
    for (cause, said) in causes() {
        if let Some(what) = line.strip_suffix(cause) {
            return format!("{}{said}", what.trim_end_matches("protocol error: "));
        }
    }
    line.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is looked for is still what the other crates say: a message changed there would
    /// be shown in English.
    #[test]
    fn the_errors_known_are_those_written() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut stack: Vec<_> = ["plenka-roll/src", "plenka-drivers/src"].map(|d| crates.join(d)).into();
        // The crate alone, as published.
        if !stack[0].is_dir() {
            return;
        }
        let mut sources = String::new();
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    sources += &std::fs::read_to_string(&p).unwrap();
                }
            }
        }
        let gone: Vec<_> = causes().into_iter().chain(refusals()).map(|c| c.0).filter(|c| !c.contains("(os error") && !sources.contains(&format!("{c}\""))).collect();
        assert!(gone.is_empty(), "no longer written: {gone:#?}");
    }

    #[test]
    fn a_device_s_refusals() {
        use plenka_drivers::{ptp, Error};
        let camera = |what, code| in_words(&ptp::Error::Refused { what, code }.to_string());
        assert_eq!(camera("focusing", 0xA002), "focusing: the camera refused, it could not focus");
        assert_eq!(camera("something new", 0x1234), "something new: the camera refused, code 0x1234");
        let lost = "the scanner lost the film holder, which slipped as it moved: push it in again";
        assert_eq!(in_words(&format!("frame 3: {}", Error::Protocol(lost.into()))), format!("frame 3: {lost}"));
        assert_eq!(in_words("no matching scanner found (try `plenka list`)"), "no scanner found: is it on, and its USB cable in?");
    }
}
