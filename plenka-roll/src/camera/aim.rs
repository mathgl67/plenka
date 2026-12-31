// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The shutter speed that exposes the film well, searched by pictures taken for that alone:
//! what to do after each. The bare light around the film, as long as it does not saturate,
//! cannot be told from the film's clearest parts: it is made to, once, by a picture brighter
//! than what seems right.

use super::exposure::{light, AIM, WELL};
use super::{nearest, Levels};
use plenka_drivers::ptp::{Choices, Dial};

/// The most pictures a search takes.
pub const TESTS: usize = 5;
/// What is tried after a picture burnt, stops.
const LESS: f32 = -3.0;
/// How much brighter the picture that tells the bare light from the film is, and the least of it
/// that tells something.
const BRIGHTER: f32 = 1.25;
const TELLS: f32 = 0.9;
/// Under this, a picture only says that it is too dark: its levels end there.
const DARK: f32 = -6.0;

/// How a search ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Exposed {
    Right,
    /// Too dark by so many stops at the slowest speed; too bright at the fastest, or still.
    Dark(f32),
    Bright,
    /// Given up: the speed is the one of before.
    Stopped,
}

#[derive(Debug, PartialEq)]
pub enum Next {
    /// A picture at this speed.
    Test(u32),
    /// This speed is the one.
    End(u32, Exposed),
}

#[derive(Default)]
pub struct Search {
    taken: usize,
    /// What the film is if nothing brighter was the bare light: the speed, how it exposes, and
    /// the picture that says so.
    seems: Option<(u32, Exposed, Levels)>,
}

fn judged(clear: f32) -> Exposed {
    match () {
        () if clear < WELL[0] => Exposed::Dark(AIM - clear),
        () if clear > WELL[1] => Exposed::Bright,
        () => Exposed::Right,
    }
}

impl Search {
    /// The picture that the end was judged on, when it is not the last.
    pub fn judged_on(self) -> Option<Levels> {
        self.seems.map(|s| s.2)
    }

    /// After a picture `l`, taken at the speed that `c` is on.
    pub fn next(&mut self, l: &Levels, c: &Choices) -> Next {
        self.taken += 1;
        // The speed nearest to `stops` more, and what it does give.
        let at = |stops: f32| {
            let to = Dial::Shutter.number(c.now).map(|n| n * f64::from(stops).exp2());
            let v = to.and_then(|to| nearest(Dial::Shutter, &c.all, to)).unwrap_or(c.now);
            let more = light(Dial::Shutter, v).zip(light(Dial::Shutter, c.now)).map_or(0.0, |(v, now)| v - now);
            (v, more as f32)
        };
        let last = self.taken >= TESTS;
        if l.burnt {
            // The film itself was brighter: what it seemed, it is.
            if let Some((v, how, _)) = &self.seems {
                return Next::End(*v, *how);
            }
            let (v, more) = at(LESS);
            return if last || more > -0.1 { Next::End(c.now, Exposed::Bright) } else { Next::Test(v) };
        }
        let (v, more) = at(AIM - l.clear);
        let how = judged(l.clear + more);
        if l.clear < DARK && !last && more > 0.1 {
            return Next::Test(v);
        }
        if self.seems.is_none() && !l.light {
            let (up, by) = at(AIM - l.clear + BRIGHTER);
            if last || by - more < TELLS {
                // Too bright, it may have been the bare light: seen there.
                return if how == Exposed::Bright && !last && v != c.now { Next::Test(v) } else { Next::End(v, how) };
            }
            self.seems = Some((v, how, l.clone()));
            return Next::Test(up);
        }
        // The film is known now: this picture alone counts.
        let known = judged(l.clear) == Exposed::Right;
        self.seems = None;
        match () {
            () if known => Next::End(c.now, Exposed::Right),
            () if last || v == c.now || how != Exposed::Right => Next::End(v, how),
            () => Next::Test(v),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera's speeds, by thirds of a stop, from 1/8000 s to `slowest` tenths of a second.
    fn speeds(slowest: u32) -> Vec<u32> {
        let mut all: Vec<u32> = [8000, 6400, 5000, 4000, 3200, 2500, 2000, 1600, 1250, 1000, 800, 640, 500, 400, 320, 250, 200, 160, 125, 100, 80, 60, 50, 40, 30, 25, 20, 15, 13, 10, 8, 6, 5, 4, 3].map(|d| 1 << 16 | d).to_vec();
        all.extend([4, 5, 6, 8, 10, 13, 16, 20, 25, 32, 40, 50, 60, 80, 100, 130, 150, 200, 250, 300].map(|n: u32| n << 16 | 10));
        all.retain(|&v| Dial::Shutter.number(v).unwrap() <= f64::from(slowest) / 10.0);
        all
    }

    /// Searched on a film whose clearest parts are at `film` stops at 1 s, the bare light
    /// `bare` over it, if seen: how it ended, the film's level then, the pictures taken.
    fn search(film: f32, bare: Option<f32>, from: u32, slowest: u32) -> (Exposed, f32, usize) {
        let mut c = Choices { now: from, free: true, all: speeds(slowest) };
        let level = |v: u32| film + light(Dial::Shutter, v).unwrap() as f32;
        let mut s = Search::default();
        for n in 1.. {
            assert!(n <= TESTS);
            let f = level(c.now);
            let out = bare.is_some_and(|b| f + b >= 0.0);
            let clear = if out { f } else { f + bare.unwrap_or(0.0) }.max(-7.9);
            let l = Levels { exposure: None, spread: Default::default(), clear, burnt: f >= 0.0, light: out && f < 0.0 };
            match s.next(&l, &c) {
                Next::Test(v) => {
                    assert_ne!(v, c.now, "the same again");
                    c.now = v;
                }
                Next::End(v, how) => return (how, level(v), n),
            }
        }
        unreachable!()
    }

    /// From too bright or too dark, the bare light seen or not: the same film, well exposed.
    #[test]
    fn the_film_ends_well_exposed_wherever_it_begins() {
        for film in [2.0, 3.3, 5.0, 6.5] {
            for bare in [None, Some(0.3), Some(0.7), Some(1.0), Some(1.6), Some(3.0)] {
                for from in speeds(300) {
                    // Further than nine stops over, it takes more pictures than there are.
                    if film + light(Dial::Shutter, from).unwrap() as f32 > 8.5 {
                        continue;
                    }
                    let (how, level, taken) = search(film, bare, from, 300);
                    let told = format!("{film} {bare:?} from {}: {how:?} {level} in {taken}", Dial::Shutter.told(from));
                    assert_eq!(how, Exposed::Right, "{told}");
                    assert!((WELL[0] - 0.2..WELL[1]).contains(&level), "{told}");
                }
            }
        }
    }

    #[test]
    fn at_the_end_of_the_speeds_it_says_so() {
        // 1 s at most, for a film that needs 30.
        let (how, level, _) = search(-5.6, None, 1 << 16 | 60, 10);
        assert!(matches!(how, Exposed::Dark(by) if (by - 5.0).abs() < 0.1) && (level + 5.6).abs() < 0.01, "{how:?} {level}");
        assert_eq!(search(16.0, None, 1 << 16 | 60, 300).0, Exposed::Bright);
        // Well exposed at first: another tells whether it was the film, and it is as it was.
        assert_eq!(search(2.4, None, 1 << 16 | 8, 300), (Exposed::Right, 2.4 - 3.0, 2));
        assert_eq!(search(2.4, Some(2.0), 1 << 16 | 8, 300), (Exposed::Right, 2.4 - 3.0, 1));
    }
}
