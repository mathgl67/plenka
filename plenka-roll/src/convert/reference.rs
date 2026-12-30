// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The analysis a frame was set on, kept with its own settings (`reference`
//! of `[frames.N]`): the roll's analysis moves as frames are scanned, a frame
//! already set by eye does not. It counts while the settings the analysis
//! depends on are those it was made with (its key), else the frame follows
//! the roll again.

use super::bw_params;
use crate::settings::{ConvertArgs, RollFilm, FRAME_EXPOSURE};
use plenka_filmscan::negative::{Analysis, Tone};

/// An analysis kept for one frame. As text, in one line:
/// `key=1a2b3c4d base=0.4,0.3,0.2 black=… white=… contrast=… exposure=…`,
/// `apart=` in place of `exposure=` where the roll's settings give one,
/// `saturation=` and `curves=` for restored film; the numbers read back to
/// the bit.
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    /// [`key_of`] the settings it was made with.
    pub key: u32,
    /// Its exposure is the automatic one, or the roll's own where the
    /// roll's settings give one (`exposed` false): then how far from it the
    /// frame's is (`--frame-exposure`).
    analysis: Analysis,
    exposed: bool,
}

/// What stands for the settings a roll's analysis depends on, but its
/// exposure: those of [`super::AnalysisCache`]'s, and those that change what is measured
/// or how each frame departs from it.
pub fn key_of(a: &ConvertArgs) -> u32 {
    let p = bw_params(a);
    let base = a.base.as_ref().map(|b| &b.0);
    let film = if a.film == RollFilm::Slide { "slide" } else { "negative" };
    let mut text = format!(
        "{film} {:?} {:?} {:?} {:?} {:?} {:?} {base:?} {:?} {:?} {:?} {:?}",
        p.film_gamma, p.black_clip, p.white_clip, p.neutral_mids, p.restore, p.slide_color, p.black_point, p.white_point, a.black, a.adapt
    );
    // Only where it is not the default: the frames held before it was a
    // setting, or on another default, keep what they were set on.
    if a.frame_exposure != if a.film == RollFilm::Slide { 0.0 } else { FRAME_EXPOSURE } {
        text += &format!(" {:?}", a.frame_exposure);
    }
    crc32fast::hash(text.as_bytes())
}

/// The most points a restoration's curve has in the file (it makes 15).
const MOST_KNOTS: usize = 64;

impl Reference {
    /// `analysis`, made with the settings of `key`; `given`: the
    /// exposure the roll's settings give, if any, else it is the automatic one.
    pub fn new(key: u32, analysis: &Analysis, given: Option<f32>) -> Reference {
        // What only the report tells is not kept.
        let analysis = Analysis { mid_gammas: None, neutral_share: 0.0, exposure: analysis.exposure - given.unwrap_or(0.0), ..analysis.clone() };
        Reference { key, analysis, exposed: given.is_none() }
    }

    /// The analysis to render with in place of `roll`, the roll's; none for
    /// a scan of other channels, or another kind of film.
    pub fn analysis(&self, roll: &Analysis) -> Option<Analysis> {
        let fits = self.analysis.bases.len() == roll.bases.len() && self.analysis.positive == roll.positive;
        fits.then(|| Analysis { exposure: self.analysis.exposure + if self.exposed { 0.0 } else { roll.exposure }, ..self.analysis.clone() })
    }

    /// Whether it keeps the automatic exposure.
    pub fn exposed(&self) -> bool {
        self.exposed
    }

    /// As the settings file has it.
    pub fn text(&self) -> String {
        let a = &self.analysis;
        let list = |v: &mut dyn Iterator<Item = f32>| v.map(|x| x.to_string()).collect::<Vec<_>>().join(",");
        let mut t = format!("key={:08x}", self.key);
        if a.positive {
            t += &format!(" slide={}", a.bases.len());
        } else {
            t += &format!(
                " base={} black={} white={} contrast={}",
                list(&mut a.bases.iter().copied()),
                list(&mut a.ends.iter().map(|e| e.0)),
                list(&mut a.ends.iter().map(|e| e.1)),
                list(&mut a.gammas.iter().copied())
            );
        }
        if self.exposed {
            t += &format!(" exposure={}", a.exposure);
        } else if a.exposure != 0.0 {
            t += &format!(" apart={}", a.exposure);
        }
        if let Some(k) = &a.curves {
            let curves: Vec<String> = k.iter().map(|c| c.iter().map(|(x, y)| format!("{x}:{y}")).collect::<Vec<_>>().join(",")).collect();
            t += &format!(" saturation={} curves={}", a.saturation, curves.join(";"));
        }
        t
    }

    /// [`Self::text`] read back, every value checked.
    pub fn parse(text: &str) -> Result<Reference, String> {
        let mut fields = std::collections::BTreeMap::new();
        for f in text.split_whitespace() {
            let (k, v) = f.split_once('=').ok_or_else(|| format!("{f}: expected name=value"))?;
            if fields.insert(k, v).is_some() {
                return Err(format!("{k}: given twice"));
            }
        }
        let mut take = |k: &str| fields.remove(k);
        let number = |s: &str, lo: f32, hi: f32| s.parse::<f32>().ok().filter(|v| (lo..=hi).contains(v)).ok_or_else(|| format!("{s}: expected a number from {lo} to {hi}"));
        let key = take("key").and_then(|k| u32::from_str_radix(k, 16).ok()).ok_or("no key")?;
        let slide = match take("slide") {
            None => None,
            Some("1") => Some(1),
            Some("3") => Some(3),
            Some(n) => return Err(format!("slide={n}: expected 1 or 3")),
        };
        let mut list = |k: &str, lo: f32, hi: f32| -> Result<Vec<f32>, String> {
            let v = take(k).ok_or_else(|| format!("no {k}"))?.split(',').take(4).map(|s| number(s, lo, hi)).collect::<Result<Vec<_>, _>>()?;
            if matches!(v.len(), 1 | 3) { Ok(v) } else { Err(format!("{k}: expected one value or r,g,b")) }
        };
        let (bases, ends, gammas) = match slide {
            Some(n) => (vec![1.0; n], vec![(0.0, 0.0); n], vec![1.0; n]),
            None => {
                // A restored layer's densities go past the film's.
                let (bases, black, white, gammas) = (list("base", 1e-6, 1.0)?, list("black", -8.0, 8.0)?, list("white", -8.0, 8.0)?, list("contrast", 1e-3, 100.0)?);
                if [black.len(), white.len(), gammas.len()] != [bases.len(); 3] {
                    return Err("as many values for each channel are expected".into());
                }
                let ends: Vec<(f32, f32)> = black.into_iter().zip(white).collect();
                if ends.iter().any(|e| e.1 <= e.0) {
                    return Err("the white is above the black".into());
                }
                (bases, ends, gammas)
            }
        };
        let exposure = take("exposure").map(|s| number(s, -20.0, 20.0)).transpose()?;
        let apart = take("apart").map(|s| number(s, -20.0, 20.0)).transpose()?;
        if exposure.is_some() && apart.is_some() {
            return Err("an exposure, or how far from the roll's: not both".into());
        }
        let curves = match take("curves") {
            None => None,
            Some(t) => {
                let curve = |c: &str| -> Result<Vec<(f32, f32)>, String> {
                    if c.is_empty() {
                        return Ok(Vec::new());
                    }
                    let knots = c.split(',').take(MOST_KNOTS + 1).map(|k| {
                        let (x, y) = k.split_once(':').ok_or_else(|| format!("{k}: expected x:y"))?;
                        Ok((number(x, -8.0, 8.0)?, number(y, -8.0, 8.0)?))
                    });
                    let knots = knots.collect::<Result<Vec<_>, String>>()?;
                    if !(2..=MOST_KNOTS).contains(&knots.len()) || knots.windows(2).any(|w| w[1].0 <= w[0].0) {
                        return Err(format!("a curve has 2 to {MOST_KNOTS} points that rise"));
                    }
                    Ok(knots)
                };
                let c = t.split(';').take(4).map(curve).collect::<Result<Vec<_>, _>>()?;
                if c.len() != bases.len() {
                    return Err("a curve for each channel is expected".into());
                }
                Some(c)
            }
        };
        let saturation = take("saturation").map(|s| number(s, -1.0, 1.0)).transpose()?.unwrap_or(0.0);
        if let Some(k) = fields.keys().next() {
            return Err(format!("{k}: not known"));
        }
        let analysis = Analysis { bases, ends, gammas, mid_gammas: None, neutral_share: 0.0, exposure: exposure.or(apart).unwrap_or(0.0), positive: slide.is_some(), curves, saturation };
        Ok(Reference { key, analysis, exposed: exposure.is_some() })
    }
}

/// How the pictures two analyses make of the same film differ, in stops.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Apart {
    /// Per channel (one for gray): how much lighter the first's midtones are.
    pub stops: [f32; 3],
    /// What no exposure nor balance makes up for, for nine tones in ten.
    pub left: f32,
}

impl Apart {
    /// The green's, or gray's: how much lighter.
    pub fn light(&self) -> f32 {
        self.stops[1]
    }

    /// The most any channel differs.
    pub fn most(&self) -> f32 {
        self.stops.iter().fold(0.0f32, |m, s| m.max(s.abs()))
    }
}

/// How many densities of the film, from 0 to 4, [`apart`] compares: a fiftieth
/// apart, under a hundredth of a stop of error. It is asked for every frame set,
/// at each move of a slider.
const TONES: usize = 200;

/// How `a`'s picture differs from `b`'s, over the tones from five stops under
/// white to one over it in `a`'s.
pub fn apart(a: &Analysis, b: &Analysis) -> Apart {
    let ch = a.bases.len().min(b.bases.len());
    let tone = Tone::default();
    let of = |c: usize| -> Vec<f32> {
        let mut d: Vec<f32> = (0..=TONES)
            .filter_map(|i| {
                let t = 10f32.powf(-4.0 * i as f32 / TONES as f32);
                let [x, y] = [a, b].map(|an| (an.scene_of(c, t, 0.0, &tone) * 2f32.powf(an.exposure)).max(1e-4).log2());
                (-5.0..=1.0).contains(&x).then_some(x - y)
            })
            .collect();
        d.sort_by(f32::total_cmp);
        d
    };
    let all: Vec<Vec<f32>> = (0..ch).map(of).collect();
    let middle = |d: &Vec<f32>| d.get(d.len() / 2).copied().unwrap_or(0.0);
    let stops = [0, 1, 2].map(|c| all.get(c).or(all.first()).map_or(0.0, middle));
    let mut left: Vec<f32> = all.iter().flat_map(|d| d.iter().map(|v| (v - middle(d)).abs())).collect();
    left.sort_by(f32::total_cmp);
    Apart { stops, left: left.get(left.len() * 9 / 10).copied().unwrap_or(0.0) }
}

/// The settings that give a frame on the roll's analysis `roll` the look it
/// has on `held`, both as it is rendered (its own settings in them: see
/// [`super::own_analysis`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Converted {
    pub exposure: f32,
    /// Color: stops to add to the balance.
    pub balance: Option<[f32; 3]>,
    /// B&W negatives: the black and the white points, exact.
    pub points: Option<(f32, f32)>,
    /// What still differs, stops, for nine tones in ten.
    pub left: f32,
}

/// See [`Converted`].
pub fn convert(held: &Analysis, roll: &Analysis) -> Converted {
    if held.bases.len() == 1 && !held.positive && held.curves.is_none() && roll.curves.is_none() {
        // The same densities of the film, counted from the other base.
        let shift = (roll.bases[0] / held.bases[0]).log10();
        let at = |d: f32| (d + shift).clamp(0.0, plenka_filmscan::negative::MAX_D);
        let points = (at(held.ends[0].0), at(held.ends[0].1));
        // Both past the densities a point can have: by the exposure alone.
        if points.0 < points.1 {
            let made = Analysis { ends: vec![points], exposure: held.exposure, ..roll.clone() };
            let rest = apart(held, &made);
            return Converted { exposure: held.exposure, balance: None, points: Some(points), left: rest.left.max(rest.most()) };
        }
    }
    let d = apart(held, roll);
    let light = d.light();
    let balance = (held.bases.len() == 3).then(|| d.stops.map(|s| s - light));
    Converted { exposure: roll.exposure + light, balance, points: None, left: d.left }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color() -> Analysis {
        Analysis {
            bases: vec![0.41234567, 0.3, 0.2],
            ends: vec![(0.01, 1.1), (0.002, 1.4), (0.0, 1.7)],
            gammas: vec![0.5, 0.6, 0.75],
            mid_gammas: Some(vec![0.5, 0.6, 0.75]),
            neutral_share: 0.3,
            exposure: 1.2345678,
            positive: false,
            curves: None,
            saturation: 0.0,
        }
    }

    #[test]
    fn a_reference_reads_back_to_the_bit() {
        let faded = Analysis { curves: Some(vec![vec![(0.1, 0.2), (1.0 / 3.0, 0.7)], vec![], vec![(0.0, -0.1), (2.0, 2.5)]]), saturation: 0.123, ..color() };
        let slide = Analysis { bases: vec![1.0; 3], ends: vec![(0.0, 0.0); 3], gammas: vec![1.0; 3], positive: true, ..color() };
        let gray = Analysis { bases: vec![0.5], ends: vec![(0.0002, 1.2)], gammas: vec![0.6], ..color() };
        for an in [color(), faded, slide, gray] {
            for given in [None, Some(an.exposure), Some(0.25)] {
                let r = Reference::new(0x00ab_cdef, &an, given);
                assert_eq!(Reference::parse(&r.text()).unwrap(), r, "{}", r.text());
                let back = r.analysis(&Analysis { exposure: 0.5, ..an.clone() }).unwrap();
                assert_eq!(back.exposure, given.map_or(an.exposure, |x| 0.5 + (an.exposure - x)));
                assert_eq!((back.bases, back.ends, back.gammas, back.curves), (an.bases.clone(), an.ends.clone(), an.gammas.clone(), an.curves.clone()));
            }
        }
        // Another kind of scan.
        assert!(Reference::new(1, &color(), None).analysis(&Analysis { bases: vec![0.5], ..color() }).is_none());
    }

    #[test]
    fn a_damaged_reference_is_refused() {
        let good = "key=1 base=0.5 black=0 white=1 contrast=0.6 exposure=1";
        assert!(Reference::parse(good).is_ok());
        for (from, to) in [
            ("key=1", ""),
            ("key=1", "key=xyz"),
            ("base=0.5", "base=0"),
            ("base=0.5", "base=0.5,0.5"),
            ("base=0.5", "base=0.5,0.4,0.3"),
            ("white=1", "white=0"),
            ("white=1", "white=NaN"),
            ("contrast=0.6", "contrast=-1"),
            ("contrast=0.6", ""),
            ("exposure=1", "exposure=inf"),
            ("exposure=1", "exposure=1 exposure=2"),
            ("exposure=1", "exposure=1 apart=0.1"),
            ("exposure=1", "apart=inf"),
            ("exposure=1", "other=1"),
            ("exposure=1", "curves=0:0"),
            ("exposure=1", "curves=1:0,0:1"),
            ("exposure=1", "curves=;;"),
            ("exposure=1", "slide=2"),
        ] {
            let bad = good.replace(from, to);
            assert!(Reference::parse(&bad).is_err(), "{bad}");
        }
    }

    /// The settings the analysis depends on, and they alone, change the key.
    #[test]
    fn what_the_key_stands_for() {
        let a = ConvertArgs::default();
        for same in [ConvertArgs { contrast: 0.5, ..a.clone() }, ConvertArgs { exposure: crate::settings::ExposureArg(Some(1.0)), ..a.clone() }] {
            assert_eq!(key_of(&same), key_of(&a));
        }
        for other in [
            ConvertArgs { film_gamma: 0.7, ..a.clone() },
            ConvertArgs { white_clip: 0.2, ..a.clone() },
            ConvertArgs { adapt: 0.5, ..a.clone() },
            ConvertArgs { frame_exposure: 0.3, ..a.clone() },
            ConvertArgs { black: Some([0.001; 3]), ..a.clone() },
            ConvertArgs { film: RollFilm::Slide, ..a.clone() },
            ConvertArgs { white_point: crate::settings::PointArg(Some(vec![1.0])), ..a.clone() },
        ] {
            assert_ne!(key_of(&other), key_of(&a));
        }
    }

    #[test]
    fn a_look_is_converted() {
        // Gray: exact, whatever moved.
        let held = Analysis { bases: vec![0.5], ends: vec![(0.05, 1.0)], gammas: vec![0.6], exposure: 0.4, ..color() };
        let roll = Analysis { bases: vec![0.52], ends: vec![(0.01, 1.3)], exposure: 0.9, ..held.clone() };
        assert!(apart(&held, &roll).most() > 0.2);
        let c = convert(&held, &roll);
        assert!(c.left < 1e-3 && c.points.is_some() && c.balance.is_none(), "{c:?}");
        // Nothing a file may hold makes points that cross, nor a value that
        // is not a number.
        for base in ["1e-6", "0.5", "1"] {
            for ends in ["black=-8 white=8", "black=0 white=8", "black=-8 white=0", "black=0 white=0.001"] {
                for contrast in ["1e-3", "100"] {
                    let far = Reference::parse(&format!("key=1 base={base} {ends} contrast={contrast} exposure=20")).unwrap().analysis(&held).unwrap();
                    let c = convert(&far, &held);
                    assert!(c.exposure.is_finite() && c.left.is_finite() && c.points.is_none_or(|p| p.0 < p.1 && p.1 <= plenka_filmscan::negative::MAX_D), "{base} {ends} {contrast}: {c:?}");
                    assert!(far.render(0, &[0.0, 1e-9, 0.5, 1.0], 0.0, &Tone::default()).iter().all(|v| !v.is_nan()));
                }
            }
        }
        // Color: the midtones exact, what is left told.
        let roll = Analysis { ends: vec![(0.01, 1.2), (0.002, 1.5), (0.0, 1.75)], gammas: vec![0.52, 0.6, 0.74], ..color() };
        let c = convert(&color(), &roll);
        let made = Analysis { exposure: c.exposure, ..roll };
        let d = apart(&color(), &made);
        let b = c.balance.unwrap();
        assert!((0..3).all(|k| (d.stops[k] - b[k]).abs() < 1e-3) && c.left > 0.0 && c.left < 0.2, "{c:?} {d:?}");
        assert_eq!(apart(&color(), &color()), Apart::default());
    }
}
