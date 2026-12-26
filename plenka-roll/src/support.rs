// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The report a user sends to have a scanner supported or a problem
//! understood: one text file with plenka's version, the system, what the
//! scanner says of itself, the latest exchanges with it and what the
//! interface said. Nothing is sent: the user is.

use crate::device;
use crate::progress::Report;
use anyhow::Result;
use plenka_drivers::transport::log::ExchangeLog;
use std::sync::{LazyLock, Mutex, PoisonError};

/// The exchanges of the scanners this program opened ([`device::transport`]).
pub(crate) static EXCHANGES: LazyLock<ExchangeLog> = LazyLock::new(ExchangeLog::default);

/// The report on the scanner plugged in, which is asked what it is;
/// `said`: the interface's lines, `r`: the work's.
pub fn report(said: &[String], r: &dyn Report) -> String {
    // The exchanges so far, before the questions asked now.
    let before = EXCHANGES.text();
    let listed = device::scanner_lines().map(|l| l.join("\n"));
    written(said, &before, listed, r, |r| device::info(None, r), home().as_deref())
}

pub(crate) fn home() -> Option<String> {
    std::env::home_dir().map(|h| h.display().to_string()).filter(|h| h.len() > 1)
}

/// Its notes kept for the report, and passed on.
struct Notes<'a>(&'a dyn Report, Mutex<Vec<String>>);

impl Report for Notes<'_> {
    fn event(&self, e: crate::progress::Event<'_>) {
        self.1.lock().unwrap_or_else(PoisonError::into_inner).push(e.to_string());
        self.0.event(e);
    }
}

fn written(said: &[String], before: &str, listed: Result<String>, r: &dyn Report, ask: impl FnOnce(&dyn Report) -> Result<String>, home: Option<&str>) -> String {
    let notes = Notes(r, Mutex::default());
    let or_error = |t: Result<String>| t.unwrap_or_else(|e| format!("error: {e:#}"));
    let info = or_error(ask(&notes));
    let notes = notes.1.into_inner().unwrap_or_else(PoisonError::into_inner);
    let none = |s: String| if s.trim().is_empty() { "(none)".to_string() } else { s };
    let parts = [
        ("Program", format!("plenka {}\n{}", crate::VERSION, system())),
        ("Scanners", or_error(listed)),
        ("The scanner", [notes, vec![info]].concat().join("\n")),
        ("Exchanges with the scanner, before this report", none(before.to_string())),
        ("What plenka said", none(said.join("\n"))),
    ];
    let text: String = parts.iter().map(|(title, body)| format!("==== {title}\n{}\n\n", body.trim_end())).collect();
    let text = without_serial(text);
    without_name(&text, home)
}

/// `text` with the home folder written `~`, and no path with the user's name:
/// theirs is often the home folder's, and a disk's (`/run/media/<name>/…`).
pub(crate) fn without_name(text: &str, home: Option<&str>) -> String {
    let Some(home) = home else { return text.to_string() };
    let slash = |c: char| matches!(c, '/' | '\\');
    let name = home.trim_end_matches(slash).rsplit(slash).next().unwrap_or_default();
    // Whole names only: `ada` is not in `/home/adam`.
    let replaced = |text: &str, what: &str, by: &str, within: bool| {
        let (mut out, mut rest) = (String::with_capacity(text.len()), text);
        while let Some(i) = rest.find(what).filter(|_| !what.is_empty()) {
            let (before, after) = (&rest[..i], &rest[i + what.len()..]);
            let ends = after.chars().next().is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '-' | '_')));
            let starts = !within || before.ends_with(slash);
            out.push_str(before);
            out.push_str(if starts && ends { by } else { what });
            rest = after;
        }
        out + rest
    };
    replaced(&replaced(text, home, "~", false), name, "(user)", true)
}

/// `text` without the serial number an ESC/I-2 scanner gives (`#S/N` of its
/// INFO), there and in the exchanges: reports are often made public.
fn without_serial(text: String) -> String {
    let serials: Vec<String> = text.lines().filter_map(|l| Some(l.trim().strip_prefix("#S/N")?.trim().trim_matches('"').to_string())).filter(|s| s.len() > 3).collect();
    serials.iter().fold(text, |t, s| {
        let hex: Vec<String> = s.bytes().map(|b| format!("{b:02x}")).collect();
        t.replace(s, "(serial number)").replace(&hex.join(" "), "(serial number)")
    })
}

/// The operating system, with its name on Linux.
fn system() -> String {
    let name = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|n| n.trim_matches('"').to_string())));
    let os = format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH);
    name.map_or(os.clone(), |n| format!("{os}, {n}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::tests::Recorder;

    #[test]
    fn the_report_holds_what_is_needed_and_not_the_home_folder() {
        let said = ["/home/ada/films/12: 3 frames".to_string()];
        let rec = Recorder::default();
        let ask = |r: &dyn Report| {
            r.line("Using a scanner".into());
            anyhow::bail!("the scanner refuses the FS commands")
        };
        let t = written(&said, "> 1c 46 |.F|", Ok("04b8:0110  a scanner".into()), &rec, ask, Some("/home/ada"));
        for part in [
            crate::VERSION,
            std::env::consts::OS,
            "==== Scanners\n04b8:0110  a scanner\n",
            "Using a scanner\nerror: the scanner refuses the FS commands\n",
            "before this report\n> 1c 46 |.F|\n",
            "What plenka said\n~/films/12: 3 frames\n",
        ] {
            assert!(t.contains(part), "{part} in\n{t}");
        }
        assert!(!t.contains("ada"));
        assert_eq!(rec.lines.take(), ["Using a scanner"]);
        let disks = "/run/media/ada/Films/01.tiff, /home/adam/x, C:\\Users\\ada\\y, /films/ada-2, ada";
        assert_eq!(without_name(disks, Some("/home/ada")), "/run/media/(user)/Films/01.tiff, /home/adam/x, C:\\Users\\(user)\\y, /films/ada-2, ada");
        assert_eq!(without_name(r"C:\Users\ada\films", Some(r"C:\Users\ada")), r"~\films");
        let info = |_: &dyn Report| Ok("== INFO\n  #PRD  \"PID 0151\"\n  #S/N  \"X2AB01\"\n".to_string());
        let t = written(&[], "< 58 32 41 42 30 31 |X2AB01|", Ok(String::new()), &rec, info, None);
        assert!(!t.contains("X2AB01") && !t.contains("58 32 41") && t.contains("#S/N  \"(serial number)\"") && t.contains("PID 0151"), "{t}");
        let t = written(&[], "", Err(anyhow::anyhow!("no USB")), &rec, |_| Ok("fine".into()), None);
        assert!(t.contains("Scanners\nerror: no USB\n") && t.contains("==== The scanner\nfine\n") && t.contains("said\n(none)\n"), "{t}");
    }
}
