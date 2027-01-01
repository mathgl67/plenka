// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Toning (`--toning`): a black and white positive colored as a print is in
//! a toner's bath. Selenium takes the shadows first, and turns them to a
//! cold purple brown; sepia the highlights first, to a warm brown; gold
//! cools them towards blue. Selenium, then gold: the shadows of the one, the
//! highlights of the other. Or a tint of one's own for the shadows, and one
//! for the highlights.
//!
//! The gray of each level takes a color in Oklab, at the same luminance: the
//! tones of the picture do not move. It goes from the shadows' tint to the
//! highlights' through the midtones, and fades near black and paper white,
//! which stay neutral.

use crate::color::{into_gamut, transform, Space};
use crate::tone::{linear_srgb, luminance};
use rayon::prelude::*;

/// A color, as toning gives it to one end of the tones.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Tint {
    /// Its hue in Oklab, in degrees: 30 red, 70 orange brown, 110 yellow,
    /// 145 green, 200 cyan, 260 blue, 330 purple.
    pub hue: f32,
    /// How strong, 0..100.
    pub strength: f32,
}

/// The Oklab chroma of a tint of strength 100.
const CHROMA: f32 = 0.12;

impl Tint {
    const fn new(hue: f32, strength: f32) -> Tint {
        Tint { hue, strength }
    }

    /// Its a and b in Oklab.
    fn ab(self) -> [f32; 2] {
        let (sin, cos) = self.hue.to_radians().sin_cos();
        [cos, sin].map(|v| v * CHROMA * self.strength / 100.0)
    }
}

/// The tints of the shadows and of the highlights.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Toning {
    pub shadows: Tint,
    pub highlights: Tint,
}

/// The toners by name.
pub const TONERS: [(&str, Toning); 4] = [
    ("selenium", Toning { shadows: Tint::new(5.0, 12.0), highlights: Tint::new(5.0, 2.0) }),
    ("sepia", Toning { shadows: Tint::new(55.0, 25.0), highlights: Tint::new(75.0, 45.0) }),
    ("gold", Toning { shadows: Tint::new(260.0, 8.0), highlights: Tint::new(255.0, 22.0) }),
    ("selenium-gold", Toning { shadows: Tint::new(5.0, 12.0), highlights: Tint::new(255.0, 22.0) }),
];

/// Steps of the table over 0..1, straight between them.
const TABLE: usize = 4096;

impl Toning {
    /// Whether it leaves the picture gray.
    pub fn is_none(&self) -> bool {
        self.shadows.strength == 0.0 && self.highlights.strength == 0.0
    }

    /// The toner it is, by name.
    pub fn name(&self) -> Option<&'static str> {
        if self.is_none() { Some("none") } else { TONERS.iter().find(|t| t.1 == *self).map(|t| t.0) }
    }

    /// `none`, a toner's name, or `HUE:STRENGTH,HUE:STRENGTH`, the shadows'
    /// then the highlights'; one alone is for both.
    pub fn parse(s: &str) -> Result<Toning, String> {
        let s = s.trim();
        if s.is_empty() || s == "none" {
            return Ok(Toning::default());
        }
        if let Some(t) = TONERS.iter().find(|t| t.0 == s) {
            return Ok(t.1);
        }
        let wrong = || format!("{s:?}: expected none, {}, or HUE:STRENGTH,HUE:STRENGTH (shadows, highlights; 0 to 360 degrees, 0 to 100)", TONERS.map(|t| t.0).join(", "));
        let tint = |t: &str| -> Option<Tint> {
            let (hue, strength) = t.split_once(':')?;
            let (hue, strength) = (hue.trim().parse::<f32>().ok()?, strength.trim().parse::<f32>().ok()?);
            ((0.0..=360.0).contains(&hue) && (0.0..=100.0).contains(&strength)).then_some(Tint { hue, strength })
        };
        let tints: Option<Vec<Tint>> = s.split(',').map(tint).collect();
        match tints.as_deref() {
            Some(&[both]) => Ok(Toning { shadows: both, highlights: both }),
            Some(&[shadows, highlights]) => Ok(Toning { shadows, highlights }),
            _ => Err(wrong()),
        }
    }

    /// As [`Toning::parse`] reads it.
    pub fn text(&self) -> String {
        let of = |t: Tint| format!("{}:{}", t.hue, t.strength);
        self.name().map_or_else(|| format!("{},{}", of(self.shadows), of(self.highlights)), str::to_string)
    }

    /// The linear sRGB color of a gray of luminance `y`, 0..1.
    pub fn of(&self, y: f32) -> [f32; 3] {
        let smooth = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let y = y.clamp(0.0, 1.0);
        let l = y.cbrt();
        let light = smooth((l - 0.35) / 0.5);
        // No color near black, nor on the paper's white.
        let shown = smooth(l / 0.3) * smooth((1.0 - l) / 0.12);
        let (s, h) = (self.shadows.ab(), self.highlights.ab());
        let [a, b] = [0, 1].map(|k| shown * (s[k] + light * (h[k] - s[k])));
        let out = linear_srgb([l, a, b]);
        let now = luminance(out);
        if now <= 1e-9 { [y; 3] } else { out.map(|v| v * y / now) }
    }

    /// The gray positive `gray`, encoded in `space`, toned: R, G, B in it.
    pub fn apply(&self, gray: &[f32], space: Space) -> Vec<Vec<f32>> {
        let mut table: Vec<Vec<f32>> = vec![Vec::new(); 3];
        for k in 0..=TABLE {
            let y = space.decode(k as f32 / TABLE as f32);
            for (t, v) in table.iter_mut().zip(self.of(y)) {
                t.push(v);
            }
        }
        if space != Space::Srgb {
            transform(&mut table, &space.from_srgb());
        }
        into_gamut(&mut table, space);
        table.iter_mut().flatten().for_each(|v| *v = space.encode(*v));
        table
            .par_iter()
            .map(|t| {
                gray.par_iter()
                    .map(|&v| {
                        let x = v.clamp(0.0, 1.0) * TABLE as f32;
                        let i = (x as usize).min(TABLE - 1);
                        t[i] + (x - i as f32) * (t[i + 1] - t[i])
                    })
                    .collect()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_toning_is_written_as_it_is_read() {
        for (name, t) in TONERS {
            assert_eq!((Toning::parse(name), t.text().as_str()), (Ok(t), name));
        }
        assert_eq!(Toning::parse(" none "), Ok(Toning::default()));
        let own = Toning::parse("220:12.5, 70:30").unwrap();
        assert_eq!((own.shadows, own.highlights), (Tint::new(220.0, 12.5), Tint::new(70.0, 30.0)));
        assert_eq!(Toning::parse(&own.text()), Ok(own));
        assert_eq!(Toning::parse("70:30").unwrap().shadows, Tint::new(70.0, 30.0));
        // Strength 0 at both ends is none, whatever the hues.
        assert_eq!(Toning::parse("10:0,20:0").unwrap().text(), "none");
        for wrong in ["sepias", "70", "70:101", "361:5", "-1:5", "70:nan", "inf:5", "1:1,2:2,3:3", "70:30,"] {
            assert!(Toning::parse(wrong).is_err(), "{wrong}");
        }
    }

    /// The luminance stays, in every space; black, white and the order of
    /// the tones too.
    #[test]
    fn toning_moves_no_tone() {
        let gray: Vec<f32> = (0..=1000).map(|k| k as f32 / 1000.0).collect();
        for space in [Space::Srgb, Space::AdobeRgb, Space::ProPhoto] {
            for (name, t) in TONERS {
                let out = t.apply(&gray, space);
                let luma = space.luma();
                let y = |k: usize| (0..3).map(|c| luma[c] * space.decode(out[c][k])).sum::<f32>();
                for (k, &v) in gray.iter().enumerate() {
                    // (The profiles' luminance, for D50, is not quite Oklab's.)
                    assert!((space.encode(y(k)) - v).abs() < 5e-3, "{space:?} {name} {v}: {}", space.encode(y(k)));
                }
                for k in [0, 1000] {
                    assert!(out.iter().all(|p| (p[k] - gray[k]).abs() < 1e-3), "{space:?} {name}: {:?}", out.iter().map(|p| p[k]).collect::<Vec<_>>());
                }
                assert!(out.iter().all(|p| p.windows(2).all(|w| w[1] >= w[0] - 1e-5)), "{space:?} {name}");
            }
        }
    }

    /// Sepia is warm, its light tones more; selenium colors the shadows,
    /// gold is cold; selenium then gold has the shadows of the one and the
    /// highlights of the other.
    #[test]
    fn each_toner_has_its_color() {
        let warm = |t: &Toning, v: f32| {
            let out = t.apply(&[v], Space::Srgb);
            out[0][0] - out[2][0]
        };
        let [(_, selenium), (_, sepia), (_, gold), (_, both)] = TONERS;
        assert_eq!((both.shadows, both.highlights), (selenium.shadows, gold.highlights));
        assert!(warm(&both, 0.2) > 0.0 && warm(&both, 0.7) < -0.03);
        assert!(warm(&sepia, 0.7) > 0.1 && warm(&sepia, 0.7) > warm(&sepia, 0.3) && warm(&sepia, 0.3) > 0.03);
        assert!(warm(&gold, 0.7) < -0.03);
        let red = |v: f32| {
            let out = selenium.apply(&[v], Space::Srgb);
            assert!(out[2][0] > out[1][0], "towards purple: {out:?}");
            out[0][0] - out[1][0]
        };
        assert!(red(0.3) > 0.01 && red(0.3) > 2.0 * red(0.8), "{} {}", red(0.3), red(0.8));
    }
}
