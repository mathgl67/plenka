// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The film's focus searched: whether a picture is sharp is only known by moving the lens
//! to both sides of it. On a D750 with a 60 mm at f/4.5, the sharpness rises and falls
//! within some 100 steps of the motor, whose way back has a play of about 200: the end is
//! always reached by the same way, and by what is seen, not by counting steps.

use anyhow::Result;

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

const COARSE: i32 = 40;
const FINE: i32 = 15;
const PLAY: i32 = 200;
/// How far before where it is the search begins, and goes back again.
const BEFORE: i32 = 240;
/// The most coarse steps of a pass.
const MOST: usize = 28;
/// The least the best is over the worst, of it: the noise makes 0.02.
const RISE: f32 = 0.05;

/// Search with `go`, which moves the lens by so many steps, away from the camera if
/// positive, and gives the sharpness there; None: stopped.
pub fn search(go: &mut dyn FnMut(i32) -> Result<Option<f32>>) -> Result<Found> {
    macro_rules! go {
        ($steps:expr) => {
            match go($steps)? {
                Some(v) => v,
                None => return Ok(Found::Stopped),
            }
        };
    }
    go!(-(BEFORE + PLAY));
    for _ in 0..3 {
        // Through it, until well past the best.
        let mut seen: Vec<f32> = Vec::new();
        let (mut best, mut worst) = (0, f32::MAX);
        while seen.len() < MOST {
            let v = go!(COARSE);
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
        let past = COARSE * (seen.len() - best) as i32;
        if best < 2 {
            // It may be before where the pass began.
            go!(-(past + 2 * BEFORE + PLAY));
            continue;
        }
        let mut last = go!(-(past + 3 * COARSE + PLAY));
        let mut near = false;
        for _ in 0..2 * MOST {
            if last >= worst + rise * 0.9 {
                return Ok(Found::Sharp);
            }
            if near && last < worst + rise * 0.3 {
                break;
            }
            near |= last > worst + rise * 0.5;
            last = go!(if last > worst + rise * 0.25 { FINE } else { COARSE });
        }
        go!(-(BEFORE + PLAY));
    }
    Ok(Found::Lost)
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
            assert_eq!(search(&mut |s| Ok(Some(l.go(s)))).unwrap(), Found::Sharp, "{best}");
            assert!((l.at - best).abs() <= 25, "{best}: ended at {}", l.at);
            assert!(l.moves < 80, "{best}: {} moves", l.moves);
        }
    }

    #[test]
    fn nothing_to_see_or_stopped() {
        // Flat, or too far for this search: the camera's own comes first.
        for mut l in [lens(0, 0.0), lens(-1500, 0.065)] {
            assert_eq!(search(&mut |s| Ok(Some(l.go(s)))).unwrap(), Found::Nothing);
        }
        let (mut l, mut left) = (lens(0, 0.065), 9);
        assert_eq!(search(&mut |s| {
            left -= 1;
            Ok((left > 0).then(|| l.go(s)))
        }).unwrap(), Found::Stopped);
    }
}
