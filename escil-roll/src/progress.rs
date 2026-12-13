//! What scanning and conversion report while they work, and how they are
//! stopped.
//!
//! Work functions take a [`Report`] and send it [`Event`]s instead of
//! printing. The command line prints them ([`Stderr`]: each event's
//! `Display` is the line `escil` has always printed); the interface turns
//! them into progress and badges. [`Report::cancelled`] is asked between
//! frames and during transfers: the work then stops with [`Cancelled`].

use crate::settings::OutFormat;
use std::fmt;
use std::path::Path;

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
    /// A scan transfer: `percent` done; `line` rewrites the last one.
    Transfer { percent: f64, line: String },
}

impl fmt::Display for Event<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Event::Line(s) => f.write_str(s),
            Event::Frame { input, .. } => write!(f, "{}:", input.display()),
            Event::Positive { output, width, height, format, seconds, .. } => {
                write!(f, "  positive {width} x {height} px ({format:?}) in {seconds:.1} s -> {}", output.display())
            }
            Event::Transfer { line, .. } => f.write_str(line),
        }
    }
}

/// Where the events go.
pub trait Report {
    fn event(&self, e: Event<'_>);

    /// Whether the work should stop.
    fn cancelled(&self) -> bool {
        false
    }

    /// A line of the report.
    fn line(&self, s: String) {
        self.event(Event::Line(s));
    }
}

/// The command line's report: every event printed on stderr.
pub struct Stderr;

impl Report for Stderr {
    fn event(&self, e: Event<'_>) {
        match e {
            Event::Transfer { .. } => eprint!("{e}"),
            _ => eprintln!("{e}"),
        }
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;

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
