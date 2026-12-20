// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Stopping long work midway.
//!
//! The slow operations (the deskew's search, the infrared defects, the
//! deblur, the grain, the sharpening…) take a [`Stop`] and ask it between
//! rows, bands or iterations; once it is stopped they give up with
//! [`Stopped`], their output unfinished and to be dropped. [`Stop::NEVER`]
//! never stops: the output is then what the operation always gave.

use std::sync::atomic::{AtomicBool, Ordering};

/// What tells a [`Stop`] to stop; asked from any thread.
pub trait Halt: Sync {
    fn halted(&self) -> bool;
}

impl Halt for AtomicBool {
    fn halted(&self) -> bool {
        self.load(Ordering::Relaxed)
    }
}

/// Asked whether the work should stop.
#[derive(Clone, Copy)]
pub struct Stop<'a>(Option<&'a dyn Halt>);

impl<'a> Stop<'a> {
    /// Never stops.
    pub const NEVER: Stop<'static> = Stop(None);

    /// Stops once `halt` says so.
    pub fn by(halt: &'a dyn Halt) -> Stop<'a> {
        Stop(Some(halt))
    }

    pub fn stopped(&self) -> bool {
        self.0.is_some_and(|h| h.halted())
    }

    /// `Err(Stopped)` once stopped.
    pub fn check(&self) -> Result<(), Stopped> {
        if self.stopped() { Err(Stopped) } else { Ok(()) }
    }
}

impl std::fmt::Debug for Stop<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Stop({})", if self.0.is_some() { "stoppable" } else { "never" })
    }
}

/// The work was stopped before its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped;

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("stopped")
    }
}

impl std::error::Error for Stopped {}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::atomic::AtomicIsize;

    /// Stops once asked more than `n` times.
    pub struct After(pub AtomicIsize);

    impl Halt for After {
        fn halted(&self) -> bool {
            self.0.fetch_sub(1, Ordering::Relaxed) <= 0
        }
    }

    #[test]
    fn a_stop_stops_once_told() {
        let flag = AtomicBool::new(false);
        let s = Stop::by(&flag);
        assert_eq!(s.check(), Ok(()));
        flag.store(true, Ordering::Relaxed);
        assert_eq!(s.check(), Err(Stopped));
        assert!(!Stop::NEVER.stopped());
    }
}
