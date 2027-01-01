// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The film's focus searched: whether a picture is sharp is only known by moving the lens
//! to both sides of it. On a D750 with a 60 mm at f/4.5, the sharpness rises and falls
//! within some 100 steps of the motor, whose way back has a play of about 200: the end is
//! always reached by the same way, and by what is seen, not by counting steps.

use anyhow::Result;
use plenka_drivers::ptp::Steps;

/// How a search ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// Less sharp on both sides: the lens is at its best.
    Sharp,
    /// Nothing in the middle gets sharper anywhere near.
    Nothing,
    /// The sharpest place was seen, and not found again.
    Lost,
    Stopped,
}

/// How far before where it is the search begins, and goes back again, in coarse steps.
const BEFORE: i32 = 6;
/// The most coarse steps of a pass.
const MOST: usize = 28;
/// The least the best is over the worst, of it: the noise makes 0.02.
const RISE: f32 = 0.05;

/// Search with `go`, which moves the lens by so many steps, away from the camera if
/// positive, and gives the sharpness there; None: stopped.
pub fn search(by: &Steps, go: &mut dyn FnMut(i32) -> Result<Option<f32>>) -> Result<Found> {
    macro_rules! go {
        ($steps:expr) => {
            match go($steps)? {
                Some(v) => v,
                None => return Ok(Found::Stopped),
            }
        };
    }
    let (fine, coarse, play, before) = (by.fine, by.coarse, by.play, BEFORE * by.coarse);
    go!(-(before + play));
    for _ in 0..3 {
        // Through it, until well past the best.
        let mut seen: Vec<f32> = Vec::new();
        let (mut best, mut worst) = (0, f32::MAX);
        while seen.len() < MOST {
            let v = go!(coarse);
            seen.push(v);
            worst = worst.min(v);
            if v > seen[best] {
                best = seen.len() - 1;
            }
            let half = worst + (seen[best] - worst) * 0.5;
            if seen[best] > worst * (1.0 + RISE) && seen.len() > best + 3 && seen[best + 1..].iter().rev().take(3).all(|&v| v < half) {
                break;
            }
        }
        let rise = seen[best] - worst;
        if rise <= worst * RISE {
            return Ok(Found::Nothing);
        }
        let past = coarse * (seen.len() - best) as i32;
        if best < 2 {
            // It may be before where the pass began.
            go!(-(past + 2 * before + play));
            continue;
        }
        let mut last = go!(-(past + 3 * coarse + play));
        let mut near = false;
        for _ in 0..2 * MOST {
            if last >= worst + rise * 0.9 {
                return Ok(Found::Sharp);
            }
            if near && last < worst + rise * 0.3 {
                break;
            }
            near |= last > worst + rise * 0.5;
            last = go!(if last > worst + rise * 0.25 { fine } else { coarse });
        }
        go!(-(before + play));
    }
    Ok(Found::Lost)
}

/// For a camera that cannot focus by itself: the lens at one end of its travel, then all
/// through it, back to its sharpest place, where [`search`] ends the work. `at_the_end`:
/// whether the last move was cut by the end. None: found; else how it ended.
pub fn sweep(by: &Steps, go: &mut dyn FnMut(i32) -> Result<Option<f32>>, at_the_end: &std::cell::Cell<bool>) -> Result<Option<Found>> {
    /// More steps than any travel, and the most moves through it.
    const ALL: i32 = 30_000;
    const MOVES: usize = 200;
    let Some(first) = go(-ALL)? else { return Ok(Some(Found::Stopped)) };
    let mut seen = vec![first];
    while seen.len() < MOVES {
        let Some(v) = go(by.coarse)? else { return Ok(Some(Found::Stopped)) };
        if at_the_end.get() {
            break;
        }
        seen.push(v);
    }
    let best = (0..seen.len()).max_by(|&a, &b| seen[a].total_cmp(&seen[b])).unwrap_or(0);
    let worst = seen.iter().copied().fold(f32::MAX, f32::min);
    if seen[best] - worst <= worst * RISE {
        return Ok(Some(Found::Nothing));
    }
    // Counted from the first end, sure whatever the last move was.
    for steps in [-ALL, by.coarse * best as i32] {
        if go(steps)?.is_none() {
            return Ok(Some(Found::Stopped));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lens with play, its motor's place and its own; sharpest at `best`.
    struct Lens {
        motor: i32,
        at: i32,
        best: i32,
        height: f32,
        moves: usize,
    }

    impl Lens {
        fn go(&mut self, steps: i32) -> f32 {
            self.moves += 1;
            self.motor = (self.motor + steps).clamp(-3000, 3000);
            self.at = self.at.clamp(self.motor - 190, self.motor);
            let far = (self.at - self.best) as f32 / 45.0;
            let noise = [0.002, -0.002, 0.001, 0.0, -0.001][self.moves % 5];
            0.285 + self.height / (1.0 + far * far) + noise
        }
    }

    fn lens(best: i32, height: f32) -> Lens {
        Lens { motor: 0, at: 0, best, height, moves: 0 }
    }

    #[test]
    fn the_sharpest_is_found_and_ended_on() {
        for best in [-240, -100, -20, 0, 35, 110, 300, 500] {
            let mut l = lens(best, 0.065);
            assert_eq!(search(&Steps::SMALL, &mut |s| Ok(Some(l.go(s)))).unwrap(), Found::Sharp, "{best}");
            assert!((l.at - best).abs() <= 25, "{best}: ended at {}", l.at);
            assert!(l.moves < 80, "{best}: {} moves", l.moves);
        }
    }

    #[test]
    fn far_from_it_the_travel_is_swept() {
        for (best, height, ends) in [(-1500, 0.065, None), (2500, 0.065, None), (0, 0.0, Some(Found::Nothing))] {
            let (mut l, end) = (lens(best, height), std::cell::Cell::new(false));
            let mut go = |s: i32| {
                end.set((l.motor + s).abs() > 3000);
                Ok(Some(l.go(s)))
            };
            // The first end is not the last.
            assert_eq!(sweep(&Steps::SMALL, &mut go, &end).unwrap(), ends, "{best}");
            if ends.is_none() {
                assert_eq!(search(&Steps::SMALL, &mut go).unwrap(), Found::Sharp);
                assert!((l.at - best).abs() <= 25, "{best}: {}", l.at);
            }
        }
        assert_eq!(sweep(&Steps::SMALL, &mut |_| Ok(None), &std::cell::Cell::new(false)).unwrap(), Some(Found::Stopped));
    }

    #[test]
    fn nothing_to_see_or_stopped() {
        // Flat, or too far for this search: the camera's own comes first.
        for mut l in [lens(0, 0.0), lens(-1500, 0.065)] {
            assert_eq!(search(&Steps::SMALL, &mut |s| Ok(Some(l.go(s)))).unwrap(), Found::Nothing);
        }
        let (mut l, mut left) = (lens(0, 0.065), 9);
        assert_eq!(search(&Steps::SMALL, &mut |s| {
            left -= 1;
            Ok((left > 0).then(|| l.go(s)))
        }).unwrap(), Found::Stopped);
    }
}
