// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! How long work runs: stopped midway, and helped by the graphics card.
//!
//! The slow operations (the deskew's search, the infrared defects, the
//! deblur, the grain, the sharpening…) take a [`Stop`] and ask it between
//! rows, bands or iterations; once it is stopped they give up with
//! [`Stopped`], their output unfinished and to be dropped. [`Stop::NEVER`]
//! never stops: the output is then what the operation always gave.
//!
//! A `Stop` may also carry an [`Accel`] (the graphics card, `gpu`): the
//! filters that can (the guided filter, the blur, the deblur) then run
//! there, within a small tolerance of the processor's values, for the
//! screen; without one (the export, the command line) they run on the
//! processor, as they always did.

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

/// Below this many pixels the processor is faster than sending them to the
/// graphics card and back.
pub const ACCEL_MIN_PIXELS: usize = 1 << 20;

/// Filters run elsewhere than on the processor (the graphics card): each
/// gives None when it cannot (too large, an error), and the processor's
/// filter runs instead.
pub trait Accel: Sync {
    /// The guided filter of `p` by `guide` (`crate::filter`).
    fn guided(&self, guide: &[f32], p: &[f32], w: usize, h: usize, r: usize, eps: f32) -> Option<Vec<f32>>;
    /// The separable convolution by `kernel` (odd length, edges clamped).
    fn blur(&self, v: &[f32], w: usize, h: usize, kernel: &[f32]) -> Option<Vec<f32>>;
    /// Richardson-Lucy (`crate::deblur`): `iterations` from `d`, each value
    /// held within `lo`..`hi`, corrections within 1/`max_ratio`..`max_ratio`.
    #[allow(clippy::too_many_arguments)]
    fn richardson_lucy(&self, d: &[f32], lo: &[f32], hi: &[f32], w: usize, h: usize, kernel: &[f32], iterations: usize, max_ratio: f32, floor: f32) -> Option<Vec<f32>>;
}

/// Asked whether the work should stop; with the graphics card it may use.
#[derive(Clone, Copy)]
pub struct Stop<'a> {
    halt: Option<&'a dyn Halt>,
    accel: Option<&'a dyn Accel>,
}

impl<'a> Stop<'a> {
    /// Never stops.
    pub const NEVER: Stop<'static> = Stop { halt: None, accel: None };

    /// Stops once `halt` says so.
    pub fn by(halt: &'a dyn Halt) -> Stop<'a> {
        Stop { halt: Some(halt), accel: None }
    }

    /// The same, the filters helped by `accel`.
    pub fn with(self, accel: Option<&'a dyn Accel>) -> Stop<'a> {
        Stop { accel, ..self }
    }

    /// The graphics card to use for `pixels`, if any.
    pub fn accel(&self, pixels: usize) -> Option<&'a dyn Accel> {
        self.accel.filter(|_| pixels >= ACCEL_MIN_PIXELS)
    }

    pub fn stopped(&self) -> bool {
        self.halt.is_some_and(|h| h.halted())
    }

    /// `Err(Stopped)` once stopped.
    pub fn check(&self) -> Result<(), Stopped> {
        if self.stopped() { Err(Stopped) } else { Ok(()) }
    }
}

impl std::fmt::Debug for Stop<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Stop({}{})", if self.halt.is_some() { "stoppable" } else { "never" }, if self.accel.is_some() { ", accelerated" } else { "" })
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
        assert_eq!(format!("{:?} {}", Stop::NEVER, Stopped), "Stop(never) stopped");
    }

    /// A graphics card that answers each filter with `answer` (none: it
    /// cannot), and counts what it is asked.
    struct Card {
        answer: Option<f32>,
        asked: AtomicIsize,
    }

    impl Card {
        fn give(&self, len: usize) -> Option<Vec<f32>> {
            self.asked.fetch_add(1, Ordering::Relaxed);
            self.answer.map(|v| vec![v; len])
        }
    }

    impl Accel for Card {
        fn guided(&self, guide: &[f32], _: &[f32], _: usize, _: usize, _: usize, _: f32) -> Option<Vec<f32>> {
            self.give(guide.len())
        }
        fn blur(&self, v: &[f32], _: usize, _: usize, _: &[f32]) -> Option<Vec<f32>> {
            self.give(v.len())
        }
        fn richardson_lucy(&self, d: &[f32], _: &[f32], _: &[f32], _: usize, _: usize, _: &[f32], _: usize, _: f32, _: f32) -> Option<Vec<f32>> {
            self.give(d.len())
        }
    }

    /// The filters a card can run go to it above [`ACCEL_MIN_PIXELS`]; when
    /// it cannot, the processor gives its own values, and nothing changes
    /// without a card. Checked on any machine, card or not.
    #[test]
    fn the_filters_go_to_a_card_and_fall_back_from_it() {
        let (w, h) = (1024, ACCEL_MIN_PIXELS / 1024);
        let plane: Vec<f32> = (0..w * h).map(|i| 0.2 + 0.6 * ((i * 7919) % 1013) as f32 / 1013.0).collect();
        let filters = |stop: Stop| -> [Vec<f32>; 3] {
            [
                crate::filter::guided_until(&plane, &plane, w, h, 4, 1e-3, stop).unwrap(),
                crate::sharpen::blur_until(&plane, w, h, 1.5, stop).unwrap(),
                crate::deblur::richardson_lucy(&plane, w, h, 1.5, 3, stop).unwrap(),
            ]
        };
        let cpu = filters(Stop::NEVER);
        let unable = Card { answer: None, asked: AtomicIsize::new(0) };
        let flag = AtomicBool::new(false);
        assert_eq!(filters(Stop::by(&flag).with(Some(&unable))), cpu);
        assert_eq!(unable.asked.load(Ordering::Relaxed), 3);
        let card = Card { answer: Some(0.5), asked: AtomicIsize::new(0) };
        let stop = Stop::by(&flag).with(Some(&card));
        assert_eq!(format!("{stop:?}"), "Stop(stoppable, accelerated)");
        for out in filters(stop) {
            assert!(out.len() == w * h && out.iter().all(|&v| v == 0.5));
        }
        // Too small for the card: the processor, without asking it.
        assert!(stop.accel(ACCEL_MIN_PIXELS - 1).is_none());
        let small = crate::sharpen::blur_until(&plane[..w * 16], w, 16, 1.5, stop).unwrap();
        assert_eq!(small, crate::sharpen::blur_until(&plane[..w * 16], w, 16, 1.5, Stop::NEVER).unwrap());
        assert_eq!(card.asked.load(Ordering::Relaxed), 3);
        // Stopped while the card worked: its result is dropped.
        flag.store(true, Ordering::Relaxed);
        assert_eq!(crate::sharpen::blur_until(&plane, w, h, 1.5, stop), Err(Stopped));
    }
}
