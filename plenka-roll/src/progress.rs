// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What scanning and conversion report while they work, and how they are
//! stopped.
//!
//! Work functions take a [`Report`] and send it [`Event`]s instead of
//! printing. The command line prints them ([`Stderr`]: each event's
//! `Display` is the line `plenka` has always printed); the interface turns
//! them into progress and badges. [`Report::cancelled`] is asked between
//! frames and during transfers: the work then stops with [`Cancelled`].

pub use plenka_filmscan::stop::{Accel, Halt, Stop, Stopped};
use crate::settings::OutFormat;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// The pass of a roll conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    /// Measuring every frame for the roll's analysis.
    Analysis,
    /// Rendering the positives.
    Render,
}

/// Something that happened.
#[derive(Debug)]
pub enum Event<'a> {
    /// A line of the report (a measurement, a note, a warning).
    Line(String),
    /// A conversion pass reaches frame `index` (from 0) of `count`.
    Frame { pass: Pass, index: usize, count: usize, input: &'a Path },
    /// A positive was written.
    Positive { index: usize, output: &'a Path, width: usize, height: usize, format: OutFormat, seconds: f64 },
    /// Something the person at the scanner has to do, one of
    /// [`crate::plustek::ASKS`].
    Ask(&'static str),
    /// The scanner's lamp is waited for; a transfer ends it.
    Warming,
    /// An import reaches picture `index` (from 0) of `count`.
    Import { index: usize, count: usize },
    /// Work on a roll's parity reaches this step; its transfers follow.
    Parity(crate::parity::Step),
    /// A scan transfer, or a parity's: `got` of `total` bytes.
    Transfer { got: u64, total: u64 },
}

impl fmt::Display for Event<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Event::Line(s) => f.write_str(s),
            Event::Ask(s) => f.write_str(s),
            Event::Warming => f.write_str("  warming the lamp up, until its light is steady..."),
            Event::Parity(s) => write!(f, "{s}"),
            Event::Frame { input, .. } => write!(f, "{}:", input.display()),
            Event::Positive { output, width, height, format, seconds, .. } => {
                write!(f, "  positive {width} x {height} px ({format:?}) in {seconds:.1} s -> {}", output.display())
            }
            // Told by its lines.
            Event::Import { .. } => Ok(()),
            Event::Transfer { got, total } => {
                const MIB: f64 = 1048576.0;
                write!(f, "{:>5.1}%  {:.1} / {:.1} MiB", percent(*got, *total), *got as f64 / MIB, *total as f64 / MIB)
            }
        }
    }
}

/// `got` as a percentage of `total`.
pub fn percent(got: u64, total: u64) -> f64 {
    got as f64 * 100.0 / total.max(1) as f64
}

/// Where the events go.
pub trait Report {
    fn event(&self, e: Event<'_>);

    /// Whether the work should stop.
    fn cancelled(&self) -> bool {
        false
    }

    /// What the slow operations ask whether to stop, from any thread,
    /// within a step: a report that may be asked from other threads gives
    /// itself (its `cancelled`). None: they only stop between steps.
    fn halt(&self) -> Option<&dyn Halt> {
        None
    }

    /// The graphics card the slow filters may run on (the screen's renders:
    /// within a small tolerance of the processor's values). None: the
    /// processor (the export, the command line), as always.
    fn accel(&self) -> Option<&dyn Accel> {
        None
    }

    /// A line of the report.
    fn line(&self, s: String) {
        self.event(Event::Line(s));
    }
}

/// `text` for a terminal: the control characters (a terminal obeys them) of
/// a file's name, a roll's information or a scanner's answer are shown as
/// U+FFFD; line breaks and tabs stay.
pub fn printable(text: &str) -> String {
    text.chars().map(|c| if c.is_control() && !matches!(c, '\n' | '\t') { '\u{fffd}' } else { c }).collect()
}

/// Write `text` on stderr. Whoever read it may be gone (`2>&1 | tee`, ended by the same
/// Ctrl+C): `eprintln!` would then panic, a scan left in the middle of a transfer.
pub fn tell(text: &str) {
    use std::io::Write;
    let _ = std::io::stderr().write_all(text.as_bytes());
}

/// The command line's report: every event printed on stderr, a transfer
/// as one line rewritten in place; stopped by Ctrl+C where [`crate::interrupt`] listens.
pub struct Stderr;

/// A transfer's line is on the terminal, unfinished.
static TRANSFER_SHOWN: AtomicBool = AtomicBool::new(false);

impl Report for Stderr {
    fn event(&self, e: Event<'_>) {
        if let Event::Transfer { .. } = e {
            TRANSFER_SHOWN.store(true, Ordering::Relaxed);
            tell(&format!("\r  {}", printable(&e.to_string())));
            return;
        }
        if TRANSFER_SHOWN.swap(false, Ordering::Relaxed) {
            tell("\n");
        }
        tell(&format!("{}\n", printable(&e.to_string())));
    }

    fn cancelled(&self) -> bool {
        crate::interrupt::came().is_some()
    }

    fn halt(&self) -> Option<&dyn Halt> {
        Some(self)
    }
}

impl Halt for Stderr {
    fn halted(&self) -> bool {
        self.cancelled()
    }
}

/// The work was stopped by [`Report::cancelled`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

impl fmt::Display for Cancelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("cancelled")
    }
}

impl std::error::Error for Cancelled {}

/// What the slow operations of `plenka-filmscan` ask, for `r`.
pub fn stop_of(r: &dyn Report) -> Stop<'_> {
    r.halt().map_or(Stop::NEVER, Stop::by).with(r.accel())
}

/// Where the slow filters on `pixels` pixels run for `r`: "gpu" or "cpu".
pub fn engine_of(r: &dyn Report, pixels: usize) -> &'static str {
    if stop_of(r).accel(pixels).is_some() { "gpu" } else { "cpu" }
}

/// An operation stopped midway: [`Cancelled`].
pub fn unless_stopped<T>(res: Result<T, Stopped>) -> anyhow::Result<T> {
    res.map_err(|_| Cancelled.into())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn a_terminal_is_given_no_commands() {
        assert_eq!(printable("a\u{1b}[2J\u{9b}K\rb\n\tété"), "a\u{fffd}[2J\u{fffd}K\u{fffd}b\n\tété");
    }

    /// Keeps the events as text, and cancels after `stop_after` frames.
    #[derive(Default)]
    pub struct Recorder {
        pub lines: RefCell<Vec<String>>,
        pub frames: RefCell<Vec<(Pass, usize)>>,
        pub stop_after: Option<usize>,
    }

    impl Report for Recorder {
        fn event(&self, e: Event<'_>) {
            if let Event::Frame { pass, index, .. } = e {
                self.frames.borrow_mut().push((pass, index));
            }
            self.lines.borrow_mut().push(e.to_string());
        }

        fn cancelled(&self) -> bool {
            self.stop_after.is_some_and(|n| self.frames.borrow().len() >= n)
        }
    }
}
