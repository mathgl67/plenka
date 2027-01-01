// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from OptiScan 135, Copyright (c) 2026 sasha_nordiclab (MIT, see mod.rs).

//! What an OpticFilm 8200i and an 8300i have of their own, two scanners of
//! one build with other motors and clocks, and what a pass asks of them.

use super::shape::LINE_PERIOD;
use super::tables::{curve, steps};
use crate::{Error, Result};

/// Steps of the carriage in an inch, and pixels of the sensor.
pub const STEPS_PER_INCH: u32 = 14400;
pub const SENSOR_DPI: u32 = 7200;
const FIRST_PIXEL: u32 = 242;
const LAST_PIXEL: u32 = 10610;

/// The part of the film a scan takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub dpi: u32,
    /// Pixels of the sensor, the last left out.
    pub first: u32,
    pub last: u32,
    /// The carriage's steps from the reference to the first line.
    pub feed: u32,
    pub lines: usize,
}

impl Window {
    pub fn pixels(&self) -> usize {
        ((self.last - self.first) * self.dpi / SENSOR_DPI) as usize
    }

    pub fn line_bytes(&self) -> usize {
        self.pixels() * 6
    }
}

type Curve = (u32, u32, u32);

#[derive(Debug)]
pub struct Machine {
    /// The windows scanned on owners' scanners, one for each resolution; the
    /// first is the preview's, the widest.
    pub windows: &'static [Window],
    /// Ticks of a line, and what a longer one is a multiple of.
    period: u32,
    period_step: u32,
    /// The clock of a scan (request 8c).
    pub clock: u8,
    tick_ns: u32,
    scan: Curve,
    fast: (u32, Curve),
    reference: (u32, Curve),
    /// Bytes of a line that a pass sends in one line period.
    most_bytes: usize,
    /// Reg 0x0b once started, and after a scan.
    pub started: &'static [u8],
    /// The carriage's steps known.
    first_feed: u32,
    last_step: u32,
    /// The longest exposure that ran.
    longest: f64,
    /// An 8300i's order of a scan: the whole start-up block before each, no
    /// step of the motor before its white lines, the pass read a few lines a
    /// request; its answers after a transfer say nothing known.
    pub anew: bool,
}

pub static OF8200I: Machine = Machine {
    windows: &[
        Window { dpi: 600, first: 242, last: 10610, feed: 13124, lines: 605 },
        Window { dpi: 1200, first: 410, last: 10370, feed: 13524, lines: 1147 },
        Window { dpi: 2400, first: 410, last: 10370, feed: 13524, lines: 2293 },
        Window { dpi: 3600, first: 410, last: 10370, feed: 13524, lines: 3439 },
        Window { dpi: 7200, first: 410, last: 10370, feed: 13524, lines: 6881 },
    ],
    period: LINE_PERIOD,
    period_step: 16,
    clock: 0x0C,
    tick_ns: 400,
    scan: (30, 20000, 260),
    fast: (400, (30, 12000, 260)),
    reference: (400, (60, 2400, 360)),
    most_bytes: 29880,
    started: &[0x4C],
    first_feed: 13124,
    last_step: 28292,
    longest: 6.8,
    anew: false,
};

pub static OF8300I: Machine = Machine {
    // The feed is that of the first line: the pass sets off earlier by its
    // ramp (`Take::feed`).
    windows: &[
        Window { dpi: 1200, first: 242, last: 10610, feed: 13128, lines: 1209 },
        Window { dpi: 3600, first: 242, last: 10610, feed: 13128, lines: 3625 },
    ],
    period: 15000,
    period_step: 8,
    clock: 0x0D,
    tick_ns: 250,
    scan: (10, 10000, 240),
    fast: (500, (10, 6000, 240)),
    reference: (250, (60, 2400, 360)),
    most_bytes: 31104,
    started: &[0x8C, 0x6C],
    first_feed: 13040,
    last_step: 27636,
    // 4 is on record, and not used yet.
    longest: 1.0,
    anew: true,
};

impl Machine {
    /// What a preview shows, width and height in inches.
    pub fn field(&self) -> (f64, f64) {
        let w = &self.windows[0];
        ((w.last - w.first) as f64 / SENSOR_DPI as f64, w.lines as f64 / w.dpi as f64)
    }

    pub fn fast_table(&self) -> Vec<u16> {
        curve(self.fast.0, self.fast.1, None)
    }

    pub fn reference_table(&self) -> Vec<u16> {
        curve(self.reference.0, self.reference.1, None)
    }

    /// The motor's table held at `period`.
    pub fn table(&self, period: u32) -> Vec<u16> {
        curve(self.tick_ns, self.scan, Some(period))
    }

    /// Ticks of a line at exposure 1.
    pub fn line_period(&self) -> u32 {
        self.period
    }

    /// The longest exposure at `dpi`: a step of the carriage has to fit in
    /// the motor's table, and a line at 7200 dpi lasts two line periods.
    pub fn longest(&self, dpi: u32) -> f64 {
        let turns = if dpi > 3600 { 2 } else { 1 };
        self.longest.min((10 * 0xFFFF * STEPS_PER_INCH as u64 / (self.period * dpi * turns) as u64) as f64 / 10.0)
    }
}

/// One pass over a window.
#[derive(Debug, Clone, Copy)]
pub struct Take<'a> {
    pub of: &'static Machine,
    pub window: &'a Window,
    pub infrared: bool,
    /// How many times longer a line of the pass lasts.
    pub exposure: f64,
}

impl Take<'_> {
    /// Ticks of a line of the pass.
    pub fn period(&self) -> u32 {
        (self.of.period as f64 * self.exposure / self.of.period_step as f64).round() as u32 * self.of.period_step
    }

    /// Line periods of a line, less one: a long line is not sent in one.
    pub fn turns(&self, still: bool) -> u32 {
        let bytes = self.window.line_bytes();
        if still { (bytes.div_ceil(19920) - 1) as u32 } else { (bytes > self.of.most_bytes) as u32 }
    }

    /// The motor's table of the pass: a line in a line's time.
    pub fn table(&self) -> Vec<u16> {
        self.of.table(self.period() * self.window.dpi * (self.turns(false) + 1) / STEPS_PER_INCH)
    }

    /// The carriage's steps to where the pass sets off.
    pub fn feed(&self) -> u32 {
        let ramp = if self.of.anew { (steps(&self.table()) as u32 - 1) / 2 * 2 } else { 0 };
        self.window.feed - ramp
    }

    /// Whether it lies where the recordings have been.
    pub fn check(&self) -> Result<()> {
        let (w, feed) = (self.window, self.feed());
        let end = feed + (w.lines as u32 * STEPS_PER_INCH).div_ceil(w.dpi);
        if w.first < FIRST_PIXEL || w.last > LAST_PIXEL || w.first >= w.last || feed < self.of.first_feed || end > self.of.last_step {
            return Err(Error::Invalid("the window lies outside the carriage's known travel".into()));
        }
        if !(1.0..=self.of.longest(w.dpi)).contains(&self.exposure) || self.infrared && self.exposure != 1.0 {
            return Err(Error::Invalid(format!("an exposure of {} is not known to this scanner", self.exposure)));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_and_exposures_known() {
        let take = |of, window, exposure, infrared| Take { of, window, infrared, exposure };
        for of in [&OF8200I, &OF8300I] {
            for w in of.windows {
                for infrared in [false, true] {
                    take(of, w, 1.0, infrared).check().unwrap();
                }
                take(of, w, of.longest(w.dpi), false).check().unwrap();
                assert!(take(of, w, of.longest(w.dpi) + 0.1, false).check().is_err());
                assert!(take(of, w, 0.9, false).check().is_err());
            }
            assert_eq!(take(of, &of.windows[0], 1.0, false).period(), of.line_period());
        }
        let w = OF8200I.windows;
        assert!(take(&OF8200I, &w[1], 2.0, true).check().is_err(), "the infrared's stays 1");
        for wrong in [Window { feed: 20000, ..w[4] }, Window { last: 10611, ..w[0] }] {
            assert!(Take { of: &OF8200I, window: &wrong, infrared: false, exposure: 1.0 }.check().is_err());
        }
        assert_eq!([600, 3600, 7200].map(|dpi| OF8200I.longest(dpi)), [6.8, 6.8, 4.6]);
        // As in the logs of an 8300i's owner.
        assert_eq!([0, 1].map(|i| take(&OF8300I, &OF8300I.windows[i], 1.0, false).feed()), [13112, 13126]);
    }
}
