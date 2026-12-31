// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Whether the film is well exposed: by a picture's raw values: the live view tells it
//! roughly at best. The film's clearest parts (its base, for a negative) are to be
//! just under what the sensor holds.

use super::{nearest, State};
use crate::tiff::Exposure;
use plenka_drivers::ptp::{Choices, Dial};

/// The stops under the sensor's most that [`Levels::spread`] covers, and its parts a stop.
pub const STOPS: usize = 8;
pub const PARTS: usize = 8;

/// How the light of a picture is spread.
#[derive(Debug, Clone, PartialEq)]
pub struct Levels {
    /// The settings it was taken with.
    pub exposure: Option<Exposure>,
    /// How much of each color is at each level, from `STOPS` under the sensor's most to it;
    /// the highest is 1. The bare light around the film is left out where it saturates.
    pub spread: [Vec<f32>; 3],
    /// The film's clearest parts, stops: 0 is the sensor's most.
    pub clear: f32,
    /// Film saturates the sensor: how much too bright it is cannot be told.
    pub burnt: bool,
    /// Bare light was seen around the film, and left out: `clear` is the film's for sure.
    pub light: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    Right,
    /// By so many stops.
    Under(f32),
    Over(f32),
    /// By more than can be told.
    Burnt,
    /// Burnt, and the settings changed since: only another picture can tell.
    Unknown,
}

/// Where the clearest parts are to be, and between which levels they are well.
pub const AIM: f32 = -0.6;
pub const WELL: [f32; 2] = [-1.25, -0.25];
/// What is tried under a picture burnt, stops.
const LESS: f32 = -2.0;
/// The settings are changed from this.
const CHANGED: f32 = 0.1;

/// The light that `value` of `dial` gives, stops; only its differences mean something.
pub(super) fn light(dial: Dial, value: u32) -> Option<f64> {
    let stops = dial.number(value)?.log2() * if dial == Dial::Aperture { -2.0 } else { 1.0 };
    Some(stops).filter(|s| s.is_finite())
}

/// The value of `c` that gives about `stops` more light than the one it is on (less, if
/// negative): always another one, on that side. None: there is none.
pub fn step(dial: Dial, c: &Choices, stops: f64) -> Option<u32> {
    let now = light(dial, c.now)?;
    // Written rounded, a value is never just where it should be.
    const SAME: f64 = 0.05;
    let more = |v: u32| light(dial, v).map(|l| (l - now) * stops.signum()).filter(|m| *m > SAME);
    let far = |v: u32| more(v).map(|m| (m - stops.abs()).abs());
    c.all.iter().copied().filter(|&v| far(v).is_some()).min_by(|&a, &b| far(a).unwrap_or(0.0).total_cmp(&far(b).unwrap_or(0.0)))
}

impl Levels {
    /// The stops of light that the camera's settings `now` give more than the picture had.
    pub fn shift(&self, now: &State) -> f32 {
        let Some(e) = self.exposure else { return 0.0 };
        let of = |(n, d): (u32, u32)| f64::from(n) / f64::from(d);
        now.dials.iter().map(|(dial, c)| {
            let (was, stops) = match dial {
                Dial::Aperture => (of(e.aperture), -2.0),
                Dial::Shutter => (of(e.time), 1.0),
                Dial::Iso => (e.iso.into(), 1.0),
            };
            // A lens that says nothing of its aperture counts for nothing.
            dial.number(c.now).map(|n| (n / was).log2() * stops).filter(|s| s.is_finite()).unwrap_or(0.0)
        }).sum::<f64>() as f32
    }

    /// What a picture taken `shift` stops brighter would be.
    pub fn verdict(&self, shift: f32) -> Verdict {
        let clear = self.clear + shift;
        match () {
            () if self.burnt && shift < -CHANGED => Verdict::Unknown,
            () if self.burnt => Verdict::Burnt,
            () if clear > WELL[1] => Verdict::Over(clear - AIM),
            () if clear < WELL[0] => Verdict::Under(AIM - clear),
            () => Verdict::Right,
        }
    }

    /// The shutter speed that would expose well, if it is another than the one set.
    pub fn better(&self, now: &State) -> Option<u32> {
        let stops = match self.verdict(self.shift(now)) {
            Verdict::Right | Verdict::Unknown => return None,
            Verdict::Under(by) => by,
            Verdict::Over(by) => -by,
            Verdict::Burnt => LESS,
        };
        let c = &now.dials.iter().find(|(d, _)| *d == Dial::Shutter)?.1;
        let to = Dial::Shutter.number(c.now)? * f64::from(stops).exp2();
        nearest(Dial::Shutter, &c.all, to).filter(|&v| v != c.now && c.free)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(aperture: u32, time: u32, iso: u32) -> State {
        let of = |now, all: &[u32]| Choices { now, free: true, all: all.to_vec() };
        let times: Vec<u32> = [1, 2, 4, 8, 15, 30, 60].map(|d| 1 << 16 | d).to_vec();
        State { dials: vec![(Dial::Aperture, of(aperture, &[])), (Dial::Shutter, of(time, &times)), (Dial::Iso, of(iso, &[]))], ..State::default() }
    }

    /// By a third or a stop, more light being a smaller f-number.
    #[test]
    fn a_step_gives_more_light_or_less() {
        let of = |now, all: &[u32]| Choices { now, free: true, all: all.to_vec() };
        let f = |now| of(now, &[320, 350, 400, 450, 500, 560, 630, 710, 800, 900, 1000, 1100]);
        let third = 1.0 / 3.0;
        assert_eq!([step(Dial::Aperture, &f(800), third), step(Dial::Aperture, &f(800), -third)], [Some(710), Some(900)]);
        assert_eq!([step(Dial::Aperture, &f(800), 1.0), step(Dial::Aperture, &f(800), -1.0)], [Some(560), Some(1100)]);
        // At the end: what is left, then nothing.
        assert_eq!([step(Dial::Aperture, &f(350), 1.0), step(Dial::Aperture, &f(320), 1.0)], [Some(320), None]);
        // A camera in half stops, and a time it does not list; never bulb.
        let t = |now| of(now, &[1 << 16 | 60, 1 << 16 | 45, 1 << 16 | 30, 1 << 16 | 1, 0xFFFF_FFFF]);
        assert_eq!([step(Dial::Shutter, &t(1 << 16 | 60), third), step(Dial::Shutter, &t(1 << 16 | 40), third)], [Some(1 << 16 | 45), Some(1 << 16 | 30)]);
        assert_eq!([step(Dial::Shutter, &t(1 << 16 | 1), 1.0), step(Dial::Shutter, &t(0xFFFF_FFFF), -1.0)], [None, None]);
        assert_eq!(step(Dial::Iso, &of(100, &[50, 64, 80, 100, 125, 160, 200]), 1.0), Some(200));
        assert_eq!(step(Dial::Iso, &of(0, &[100]), 1.0), None);
        // Every value is reached, one after the other, both ways.
        let c = f(0).all;
        let mut at = 1100;
        for v in c.iter().rev().skip(1) {
            at = step(Dial::Aperture, &f(at), third).unwrap();
            assert_eq!(at, *v);
        }
    }

    #[test]
    fn a_picture_judges_the_settings_that_follow() {
        let quarter = 1 << 16 | 4;
        let mut l = Levels { exposure: Some(Exposure { time: (1, 4), aperture: (8, 1), iso: 100 }), spread: Default::default(), clear: -2.6, burnt: false, light: false };
        let now = state(800, quarter, 100);
        assert_eq!(l.shift(&now), 0.0);
        assert!(matches!(l.verdict(0.0), Verdict::Under(by) if (by - 2.0).abs() < 1e-3));
        // Two stops more: one second.
        assert_eq!(l.better(&now), Some(1 << 16 | 1));
        let set = state(800, 1 << 16 | 1, 100);
        assert_eq!((l.verdict(l.shift(&set)), l.better(&set)), (Verdict::Right, None));
        // Each dial counts.
        assert!((l.shift(&state(400, 1 << 16 | 2, 400)) - 5.0).abs() < 1e-3);
        assert!(matches!(l.verdict(3.0), Verdict::Over(by) if (by - 1.0).abs() < 1e-3));
        // Burnt: less is tried, then another picture tells.
        l.burnt = true;
        assert_eq!((l.verdict(0.0), l.better(&now)), (Verdict::Burnt, Some(1 << 16 | 15)));
        assert_eq!((l.verdict(-2.0), l.verdict(1.0)), (Verdict::Unknown, Verdict::Burnt));
        // Settings not known: as it was taken.
        l.exposure = None;
        assert_eq!(l.shift(&set), 0.0);
    }
}
