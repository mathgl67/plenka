// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The exposure and the contrast in a darkroom's terms: stops under the
//! enlarger, and paper grades.
//!
//! A positive is printed here as on a paper whose contrast is the slope of
//! `--contrast` over the film's gamma, exposed by `--exposure`:
//!
//! - **stops:** a stop under the enlarger is 0.3 of the film's density, so
//!   `1 / film_gamma` stops of the scene. Local tone, which comes after the
//!   exposure, takes a part of it back: the exposure gives that part too.
//!   More exposure darkens, as on paper;
//! - **grade:** by the ISO range R of ISO 6846, 100 times the range of
//!   densities of the negative that goes from the paper's first tone (0.04
//!   above its white) to 90% of its deepest black. The black point taken out
//!   of the scene is part of it: the paper is already fitted to the film, and
//!   a contrast is not the same grade on two rolls;
//! - **the light tone held:** the contrast turns around middle gray, so it
//!   moves the highlights. Here the exposure follows it to keep one tone
//!   where it was: a white that begins to hold texture ([`LIGHT`]), as with
//!   filters whose times are calibrated. The exposure finds the highlights,
//!   then the grade the shadows.
//!
//! The figures are those of a paper in general ([`D_MAX`]), without the point
//! curve, the highlights and shadows, nor what local tone does to the range.

use crate::negative::{Analysis, Tone};
use crate::tone::{before_local, slope, CONTRAST};

/// Density above the paper's white of the tone the grades hold: a white that
/// begins to hold texture.
pub const LIGHT: f32 = 0.10;
/// Density of the paper's deepest black, a glossy one's.
pub const D_MAX: f32 = 2.1;
/// The densities ISO 6846 measures the range between: above the white, and
/// as a share of the deepest black.
const FIRST: f32 = 0.04;
const DEEPEST: f32 = 0.9;

/// The grades by halves, and their ISO range R: Ilford's figures for
/// Multigrade IV RC and its filters, the halves between them.
pub const GRADES: [(&str, f32); 12] =
    [("00", 180.0), ("0", 160.0), ("½", 145.0), ("1", 130.0), ("1½", 120.0), ("2", 110.0), ("2½", 100.0), ("3", 90.0), ("3½", 75.0), ("4", 60.0), ("4½", 50.0), ("5", 40.0)];

/// The grade nearest the ISO range `r`, in [`GRADES`].
fn nearest_grade(r: f32) -> usize {
    (0..GRADES.len()).min_by(|&a, &b| (GRADES[a].1 - r).abs().total_cmp(&(GRADES[b].1 - r).abs())).unwrap_or(0)
}

/// How far from a grade's, an ISO range still is that grade: a contrast is
/// written rounded.
const NEAR: f32 = 1.0;

/// The grade nearest the ISO range `r`, and whether it is that grade.
pub fn grade_of(r: f32) -> (usize, bool) {
    let k = nearest_grade(r);
    (k, (GRADES[k].1 - r).abs() < NEAR)
}

/// The grade next to the ISO range `r`, harder or softer; none past the last.
pub fn next_grade(r: f32, harder: bool) -> Option<usize> {
    if harder { GRADES.iter().position(|g| g.1 <= r - NEAR) } else { GRADES.iter().rposition(|g| g.1 >= r + NEAR) }
}

/// An exposure and a contrast, as `--exposure` and `--contrast` take them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub exposure: f32,
    pub contrast: f32,
}

/// How a negative is printed: what turns stops and grades into settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Print {
    /// The exposure of no stop, and the contrast it is for.
    base: Settings,
    /// The film's contrast (green's on color).
    gamma: f32,
    /// The black point as a share of the white.
    black: f32,
    key: f32,
    knee: f32,
    local: f32,
}

impl Print {
    /// For a frame analysed as `an`, rendered with `tone` and `local`
    /// (`--local`); `base`: the settings counted as no stop, the roll's.
    /// `None` on a slide: there is no negative to print.
    pub fn new(an: &Analysis, tone: &Tone, local: f32, base: Settings) -> Option<Print> {
        if an.positive {
            return None;
        }
        let c = if an.ends.len() == 3 { 1 } else { 0 };
        let (gamma, (black, white)) = (an.gammas[c].max(0.05), an.ends[c]);
        let black = 10f32.powf((black - white) / gamma).min(0.999);
        Some(Print { base, gamma, black, key: tone.key.max(1e-4), knee: tone.shoulder, local: local.clamp(0.0, 1.0) })
    }

    /// Stops of `--exposure` that a stop under the enlarger is.
    pub fn stop(&self) -> f32 {
        // Under local tone's limit: where the light tone is.
        before_local(1.0, self.local) / self.gamma
    }

    /// Stops of a mask's `exposure`, which comes after the contrast, that a
    /// stop under the enlarger is with `contrast`.
    pub fn local_stop(&self, contrast: f32) -> f32 {
        slope(contrast) / self.gamma
    }

    /// The exposure that holds the light tone with `contrast`: stops over the
    /// base's.
    pub fn held(&self, contrast: f32) -> f32 {
        let light = (self.scene(LIGHT) / self.key).log2();
        let before = |c: f32| before_local(light / slope(c), self.local);
        before(contrast) - before(self.base.contrast)
    }

    /// The settings of a print exposed `stops` more than the base (darker;
    /// below 0, lighter) with `contrast`.
    pub fn settings(&self, stops: f32, contrast: f32) -> Settings {
        let contrast = contrast.clamp(*CONTRAST.start(), *CONTRAST.end());
        Settings { exposure: self.base.exposure + self.held(contrast) - stops * self.stop(), contrast }
    }

    /// The stops of a print made with `s`: the reverse of [`Self::settings`].
    pub fn stops(&self, s: Settings) -> f32 {
        (self.base.exposure + self.held(s.contrast) - s.exposure) / self.stop()
    }

    /// The ISO range R of `contrast`.
    pub fn range(&self, contrast: f32) -> f32 {
        let before = |d: f32| {
            let v = self.key * (self.scene(d) / self.key).powf(1.0 / slope(contrast));
            v * (1.0 - self.black) + self.black
        };
        100.0 * self.gamma * (before(FIRST) / before(DEEPEST * D_MAX)).log10()
    }

    /// The contrast whose ISO range is `r`, or the nearest there is.
    pub fn contrast(&self, r: f32) -> f32 {
        let (mut lo, mut hi) = (*CONTRAST.start(), *CONTRAST.end());
        // The range narrows as the contrast grows.
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if self.range(mid) > r { lo = mid } else { hi = mid }
        }
        0.5 * (lo + hi)
    }

    /// The scene-linear value printed at density `d`, before the shoulder.
    fn scene(&self, d: f32) -> f32 {
        let v = 10f32.powf(-d);
        if v <= self.knee {
            return v;
        }
        let r = 1.0 - self.knee;
        self.knee - r * (1.0 - (v - self.knee) / r).ln()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::negative::shoulder;
    use crate::tone::{contrast_saturation, local_gain};

    const BASE: Settings = Settings { exposure: 0.4, contrast: 0.0 };

    /// A roll in gray whose densities span `range`.
    fn roll(range: f32) -> Analysis {
        Analysis { bases: vec![0.6], ends: vec![(0.05, 0.05 + range)], gammas: vec![0.6], mid_gammas: None, neutral_share: 0.0, exposure: 0.4, positive: false, curves: None, saturation: 0.0 }
    }

    fn print(range: f32, local: f32, base: Settings) -> Print {
        Print::new(&roll(range), &Tone::default(), local, base).unwrap()
    }

    /// The densities on paper of flat areas of the scene (at no exposure),
    /// through the steps of a render.
    fn printed(scene: f32, local: f32, s: Settings) -> f32 {
        let (w, h) = (16, 16);
        let mut p = vec![vec![scene * 2f32.powf(s.exposure); w * h]];
        let gain = local_gain(&p[0], w, h, 0.18, local);
        p[0].iter_mut().zip(&gain).for_each(|(v, g)| *v *= g);
        contrast_saturation(&mut p, 0.18, s.contrast, 0.0, 0.0);
        -shoulder(p[0][w * h / 2], 0.6).log10()
    }

    #[test]
    fn a_stop_is_a_stop_of_density_on_the_film() {
        assert!((print(1.1, 0.0, BASE).stop() - 1.0 / 0.6).abs() < 1e-4);
        // Half of local tone takes a quarter back.
        assert!((print(1.1, 0.5, BASE).stop() - 1.0 / 0.6 / 0.75).abs() < 1e-4);
        // More exposure darkens; what is set is read again.
        for local in [0.0, 0.5, 1.0] {
            let p = print(1.1, local, BASE);
            assert!(p.settings(1.0 / 3.0, 0.0).exposure < BASE.exposure);
            assert_eq!(p.settings(0.0, 0.0), BASE);
            for (stops, contrast) in [(0.5, 1.6), (-1.0 / 6.0, -0.7), (1.25, 0.0)] {
                assert!((p.stops(p.settings(stops, contrast)) - stops).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn the_grades_are_those_of_the_papers() {
        // A negative goes on the paper of its range, as it is analysed: a
        // short one on a hard paper.
        for (range, iso) in [(0.77, 76.0), (1.08, 97.0), (1.53, 113.0)] {
            assert!((print(range, 0.5, BASE).range(0.0) - iso).abs() < 1.0, "{range}: {}", print(range, 0.5, BASE).range(0.0));
        }
        // Every grade is within reach on films short and long, and read again.
        for range in [0.77, 1.1, 1.53] {
            let p = print(range, 0.5, BASE);
            for (k, &(name, r)) in GRADES.iter().enumerate() {
                let c = p.contrast(r);
                assert!((p.range(c) - r).abs() < 0.1, "grade {name} at {range}: {c}");
                assert_eq!(nearest_grade(p.range(c)), k);
            }
        }
        // Past the last, the hardest contrast.
        assert!((print(1.1, 0.0, BASE).contrast(1.0) - CONTRAST.end()).abs() < 1e-3);
    }

    /// The point of it: the light tone found with the exposure stays with
    /// every grade, whatever the exposure, the local tone and the base; the
    /// shadows move.
    #[test]
    fn a_grade_holds_the_light_tone() {
        for local in [0.0, 0.5, 1.0] {
            for base in [BASE, Settings { exposure: 1.5, contrast: 0.3 }] {
                let p = print(1.1, local, base);
                for stops in [-0.5, 0.0, 1.0] {
                    // The scene's tone printed light with the base's contrast.
                    let at = p.settings(stops, base.contrast).exposure;
                    let light = (p.scene(LIGHT) / 0.18).log2();
                    let scene = 0.18 * 2f32.powf(before_local(light / slope(base.contrast), local) - at);
                    let mut shadow = 0.0;
                    for (name, r) in GRADES {
                        let s = p.settings(stops, p.contrast(r));
                        let d = printed(scene, local, s);
                        assert!((d - LIGHT).abs() < 0.005, "grade {name}, local {local}, {stops} stops: {d}");
                        let deep = printed(scene / 64.0, local, s);
                        assert!(deep > shadow, "grade {name}: {deep} after {shadow}");
                        shadow = deep;
                    }
                }
            }
        }
    }

    #[test]
    fn the_next_grade_from_one_or_from_between() {
        let name = |k: Option<usize>| k.map(|k| GRADES[k].0);
        assert_eq!((name(next_grade(110.0, true)), name(next_grade(110.0, false))), (Some("2½"), Some("1½")));
        assert_eq!((name(next_grade(95.0, true)), name(next_grade(95.0, false))), (Some("3"), Some("2½")));
        assert_eq!((next_grade(40.2, true), next_grade(180.0, false)), (None, None));
        assert_eq!((name(next_grade(300.0, true)), name(next_grade(10.0, false))), (Some("00"), Some("5")));
        assert_eq!((grade_of(90.4), grade_of(95.5), grade_of(86.0)), ((7, true), (6, false), (7, false)));
        // A contrast is written rounded: a little off is still the grade, not more.
        assert_eq!((grade_of(90.9), grade_of(91.1), grade_of(88.9)), ((7, true), (7, false), (7, false)));
    }

    /// A mask of a stop darkens as a stop of the whole print does, without
    /// local tone; with a harder grade it takes more.
    #[test]
    fn a_stop_of_a_mask_is_one_of_the_print() {
        let p = print(1.1, 0.0, BASE);
        for contrast in [-0.7, 0.0, 1.6] {
            let s = p.settings(0.0, contrast);
            let whole = printed(0.05, 0.0, p.settings(1.0, contrast));
            // After the contrast, in the scene's stops.
            let (was, m) = (0.18 * (0.05 * 2f32.powf(s.exposure) / 0.18).powf(slope(contrast)), p.local_stop(contrast));
            let burnt = -shoulder(was * 2f32.powf(-m), 0.6).log10();
            assert!((whole - burnt).abs() < 0.003, "{contrast}: {whole} {burnt}");
        }
    }

    #[test]
    fn no_print_of_a_slide_and_nothing_wild() {
        assert!(Print::new(&Analysis { positive: true, ..roll(1.0) }, &Tone::default(), 0.5, BASE).is_none());
        // Points one on the other, a film gamma that makes no sense, a
        // shoulder from black or none.
        for (range, gamma, knee) in [(0.0, 0.6, 0.6), (1.0, 0.0, 0.0), (3.9, 5.0, 1.0)] {
            let an = Analysis { gammas: vec![gamma], ..roll(range) };
            let p = Print::new(&an, &Tone { shoulder: knee, ..Tone::default() }, 1.0, BASE).unwrap();
            let s = p.settings(1.0, p.contrast(60.0));
            assert!(s.exposure.is_finite() && CONTRAST.contains(&s.contrast) && p.stops(s).is_finite(), "{range} {gamma} {knee}: {s:?}");
        }
    }
}
