// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Whether the film is parallel to the sensor. How sharp a side is says nothing alone: it
//! depends on what is photographed there. Where the lens has to be for it to be at its
//! sharpest does not: the lens goes through the focus, the whole picture seen, and the
//! places where its sides are sharpest are compared.

use anyhow::Result;
use plenka_drivers::ptp::Steps;

/// How sharp each part of the picture is: three rows of three, from the top left.
pub type Parts = [f32; 9];
/// Where they are, shares of the width and of the height.
pub(super) const BANDS: [[f32; 2]; 3] = [[0.06, 0.3], [0.38, 0.62], [0.7, 0.94]];

/// How far the film is from parallel, in times what is allowed: right within 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tilt {
    /// Positive: the right is further from the camera than the left. None: too little to see there.
    pub across: Option<f32>,
    /// Positive: the bottom is further than the top.
    pub down: Option<f32>,
}

impl Tilt {
    /// Whether both ways are known and right.
    pub fn parallel(&self) -> bool {
        [self.across, self.down].iter().all(|v| v.is_some_and(|v| v.abs() <= 1.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Compared {
    Sides(Tilt),
    /// Too little detail on the sides.
    Nothing,
    Stopped,
}

/// The moves of a pass, and the most passes.
const MOVES: usize = 20;
const PASSES: usize = 3;
/// The least a part's best is over its worst, of it.
const RISE: f32 = 0.1;
/// What is allowed from an edge to the other, of the width at half height of the sharpness'
/// curve. The live view's pixel is some nine of the picture's: it sees a blur nine times larger.
const ALLOWED: f32 = 0.1;

/// Where a part is sharpest in a pass, counted in moves.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Peak {
    /// Nothing there gets sharper.
    Flat,
    /// Cut by an end of the pass.
    Cut,
    /// Between too few moves.
    Narrow,
    At { place: f32, wide: f32 },
}

fn peak(seen: &[f32]) -> Peak {
    let best = (0..seen.len()).max_by(|&a, &b| seen[a].total_cmp(&seen[b])).unwrap_or(0);
    let worst = seen.iter().copied().fold(f32::MAX, f32::min);
    if seen.is_empty() || seen[best] - worst <= worst * RISE {
        return Peak::Flat;
    }
    let half = (seen[best] + worst) / 2.0;
    let (Some(before), Some(after)) = (seen[..best].iter().rposition(|&v| v <= half), seen[best..].iter().position(|&v| v <= half).map(|k| k + best)) else { return Peak::Cut };
    if after - before < 4 {
        return Peak::Narrow;
    }
    // The middle of what is over half: steadier than the highest alone.
    let (mut sum, mut at) = (0.0, 0.0);
    for (k, v) in seen.iter().enumerate().take(after).skip(before + 1) {
        sum += v - half;
        at += (v - half) * k as f32;
    }
    let crossed = |a: usize, b: usize| a as f32 + (seen[a] - half) / (seen[a] - seen[b]);
    Peak::At { place: at / sum, wide: crossed(after - 1, after) - crossed(before, before + 1) }
}

/// Compare the sides with `go`, which moves the lens by so many steps, away from the camera if
/// positive, and gives how sharp each part is there and whether the lens was stopped by the
/// end of its travel; None: stopped. The lens is left near where the picture is sharpest.
pub fn compare(by: &Steps, go: &mut dyn FnMut(i32) -> Result<Option<(Parts, bool)>>) -> Result<Compared> {
    macro_rules! go {
        ($steps:expr) => {
            match go($steps)? {
                Some(v) => v,
                None => return Ok(Compared::Stopped),
            }
        };
    }
    let (mut step, mut back) = (by.pass, by.pass * MOVES as i32 / 2);
    let mut pass = 1;
    loop {
        // Its motor's play taken up: each move then counts.
        go!(-(back + by.play));
        let mut seen = vec![go!(by.play).0];
        while seen.len() <= MOVES {
            let (parts, end) = go!(step);
            if end {
                break;
            }
            seen.push(parts);
        }
        let peaks: [Peak; 9] = std::array::from_fn(|p| peak(&seen.iter().map(|s| s[p]).collect::<Vec<_>>()));
        let all: Vec<f32> = seen.iter().map(|s| s.iter().sum()).collect();
        let best = (0..all.len()).max_by(|&a, &b| all[a].total_cmp(&all[b])).unwrap_or(0);
        // From the last move back to the sharpest.
        back = step * (seen.len() - 1 - best) as i32;
        let wider = peaks.contains(&Peak::Cut) || peaks.iter().all(|p| *p == Peak::Flat);
        if pass == PASSES || !wider && !peaks.contains(&Peak::Narrow) {
            go!(-(back + by.play));
            go!(by.play);
            return Ok(sides(&peaks));
        }
        step = if wider { step * 2 } else { (step / 2).max(1) };
        back += step * MOVES as i32 / 2;
        pass += 1;
    }
}

/// Each side against the one facing it, at the same distance from the middle: a lens whose
/// corners focus elsewhere, or film that bulges, changes both alike.
fn sides(peaks: &[Peak; 9]) -> Compared {
    let at = |p: usize| if let Peak::At { place, .. } = peaks[p] { Some(place) } else { None };
    let wide: Vec<f32> = peaks.iter().filter_map(|p| if let Peak::At { wide, .. } = p { Some(*wide) } else { None }).collect();
    let allowed = ALLOWED * wide.iter().sum::<f32>() / wide.len().max(1) as f32;
    // From the middle of a band to the other's; what is allowed is from edge to edge.
    let apart = (BANDS[2][0] + BANDS[2][1] - BANDS[0][0] - BANDS[0][1]) / 2.0;
    let mean = |pairs: [(usize, usize); 3]| {
        let all: Vec<f32> = pairs.iter().filter_map(|&(a, b)| Some(at(b)? - at(a)?)).collect();
        (!all.is_empty()).then(|| all.iter().sum::<f32>() / all.len() as f32 / apart / allowed)
    };
    let tilt = Tilt { across: mean([(0, 2), (3, 5), (6, 8)]), down: mean([(0, 6), (1, 7), (2, 8)]) };
    if tilt.across.is_none() && tilt.down.is_none() { Compared::Nothing } else { Compared::Sides(tilt) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lens with play before a film whose parts are sharpest at `best`, as high as `height`.
    struct Lens {
        motor: i32,
        at: i32,
        best: [i32; 9],
        height: [f32; 9],
        half: f32,
        moves: usize,
    }

    impl Lens {
        fn go(&mut self, steps: i32) -> (Parts, bool) {
            self.moves += 1;
            let asked = self.motor + steps;
            self.motor = asked.clamp(-6000, 6000);
            self.at = self.at.clamp(self.motor - 190, self.motor);
            (std::array::from_fn(|p| {
                let far = (self.at - self.best[p]) as f32 / self.half;
                let noise = [0.001, -0.001, 0.0005, 0.0, -0.0005][(self.moves * 3 + p) % 5];
                0.1 + self.height[p] / (1.0 + far * far) + noise
            }), asked != self.motor)
        }
    }

    /// Further by so many steps from the first band to the last, and the corners by `corners`.
    fn film(across: i32, down: i32, corners: i32, half: f32) -> Lens {
        let best = std::array::from_fn(|p| {
            let (x, y) = (p as i32 % 3 - 1, p as i32 / 3 - 1);
            (across * x + down * y) / 2 + corners * (x * x + y * y) / 2
        });
        Lens { motor: 0, at: 0, best, height: [0.1; 9], half, moves: 0 }
    }

    fn tilt(l: &mut Lens) -> Tilt {
        match compare(&Steps::SMALL, &mut |s| Ok(Some(l.go(s)))).unwrap() {
            Compared::Sides(t) => t,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_further_side_is_told() {
        // As a 60 mm at f/4.5 may be; stopped down; wide open.
        for half in [420.0, 800.0, 150.0, 60.0] {
            let one = (ALLOWED * 2.0 * half * 0.64) as i32;
            for (across, down) in [(0, 0), (3, 0), (-3, 2), (0, -4)] {
                let mut l = film(across * one, down * one, one, half);
                let t = tilt(&mut l);
                for (told, true_) in [(t.across, across), (t.down, down)] {
                    let told = told.unwrap();
                    assert!((told - true_ as f32).abs() < 0.5 + 0.2 * true_.abs() as f32, "{half}: {told} for {true_}");
                }
                assert_eq!(t.parallel(), (across, down) == (0, 0), "{half}: {t:?}");
                assert!(l.moves < 80 && l.at.abs() < half as i32, "{half}: {} moves, ended at {}", l.moves, l.at);
            }
        }
    }

    /// What is photographed does not matter, as long as there is something.
    #[test]
    fn a_side_with_less_detail_is_not_further() {
        let mut l = film(0, 0, 0, 420.0);
        l.height = [0.3, 0.1, 0.04, 0.2, 0.1, 0.05, 0.1, 0.1, 0.0];
        assert!(tilt(&mut l).parallel());
        // Nothing on the right: only the other way is known, which is not enough.
        l.height = [0.1, 0.1, 0.0, 0.1, 0.1, 0.0, 0.1, 0.1, 0.0];
        let t = tilt(&mut l);
        assert!(t.across.is_none() && t.down.unwrap().abs() < 0.5 && !t.parallel());
        l.height = [0.0; 9];
        assert_eq!(compare(&Steps::SMALL, &mut |s| Ok(Some(l.go(s)))).unwrap(), Compared::Nothing);
    }

    #[test]
    fn stopped_or_at_the_end_of_the_travel() {
        assert_eq!(compare(&Steps::SMALL, &mut |_| Ok(None)).unwrap(), Compared::Stopped);
        // Its sharpest place just before the end: never beyond it, nor a side made up.
        let mut l = film(0, 0, 0, 420.0);
        l.best = [5900; 9];
        (l.motor, l.at) = (5900, 5710);
        assert_eq!(compare(&Steps::SMALL, &mut |s| Ok(Some(l.go(s)))).unwrap(), Compared::Nothing);
    }
}
