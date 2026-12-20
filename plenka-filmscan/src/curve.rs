// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The point curve (`--curve`): a tone curve through points placed by hand,
//! on the positive's gray levels as displayed, applied to the luminance so
//! that hues stay.
//!
//! The curve goes through its points smoothly and never overshoots them
//! (monotone cubic Hermite, Fritsch and Carlson's slopes): between two
//! points it stays between their levels.

use rayon::prelude::*;

/// Most points a curve has, its two ends included.
pub const MAX_POINTS: usize = 16;

/// The classic curves, by name (what `--curve` takes besides points).
pub const PRESETS: &[(&str, &str)] = &[
    ("linear", "0:0,1:1"),
    ("low-contrast", "0.25:0.3,0.75:0.7"),
    ("medium-contrast", "0.25:0.2,0.75:0.8"),
    ("strong-contrast", "0.25:0.15,0.75:0.86"),
    ("matte", "0:0.08,0.25:0.27,0.75:0.76,1:0.96"),
    ("brighter", "0.5:0.6"),
    ("darker", "0.5:0.4"),
    ("open-shadows", "0.15:0.22,0.5:0.53"),
];

/// Points (x, y) in 0..1, x strictly rising, the first at x = 0 and the
/// last at x = 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    points: Vec<(f32, f32)>,
}

impl Default for Curve {
    fn default() -> Curve {
        Curve { points: vec![(0.0, 0.0), (1.0, 1.0)] }
    }
}

impl Curve {
    /// A curve through `points`, in any order: values held to 0..1, the
    /// ends added (0:0, 1:1) where missing, points closer than 0.01 in x
    /// to one before them dropped.
    pub fn new(points: &[(f32, f32)]) -> Curve {
        let mut p: Vec<(f32, f32)> = points.iter().map(|&(x, y)| (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))).collect();
        p.sort_by(|a, b| a.0.total_cmp(&b.0));
        if p.first().is_none_or(|f| f.0 > 0.0) {
            p.insert(0, (0.0, 0.0));
        }
        if p.last().is_none_or(|l| l.0 < 1.0) {
            p.push((1.0, 1.0));
        }
        let mut kept: Vec<(f32, f32)> = Vec::with_capacity(p.len());
        for (i, q) in p.iter().enumerate() {
            match kept.last_mut() {
                // The last end replaces a point too close before it.
                Some(l) if q.0 - l.0 < 0.01 && i + 1 == p.len() => *l = *q,
                Some(l) if q.0 - l.0 < 0.01 => {}
                _ => kept.push(*q),
            }
        }
        if kept.len() > MAX_POINTS {
            let last = kept[kept.len() - 1];
            kept.truncate(MAX_POINTS - 1);
            kept.push(last);
        }
        Curve { points: kept }
    }

    /// Parse `x:y,x:y,…` (`none` or nothing: the identity).
    pub fn parse(s: &str) -> Result<Curve, String> {
        let s = s.trim();
        if s.is_empty() || s == "none" {
            return Ok(Curve::default());
        }
        if let Some(c) = Curve::preset(s) {
            return Ok(c);
        }
        if !s.contains(':') {
            let names: Vec<&str> = PRESETS.iter().map(|p| p.0).collect();
            return Err(format!("{s:?}: expected x:y points or one of {}", names.join(", ")));
        }
        let mut points = Vec::new();
        for part in s.split(',') {
            let (x, y) = part.split_once(':').ok_or_else(|| format!("{part:?}: expected x:y"))?;
            let num = |v: &str| -> Result<f32, String> {
                let n: f32 = v.trim().parse().map_err(|_| format!("{v:?} is not a number"))?;
                if (0.0..=1.0).contains(&n) { Ok(n) } else { Err(format!("{n} is not between 0 and 1")) }
            };
            points.push((num(x)?, num(y)?));
        }
        if points.len() > MAX_POINTS {
            return Err(format!("at most {MAX_POINTS} points"));
        }
        let mut xs: Vec<f32> = points.iter().map(|p| p.0).collect();
        xs.sort_by(f32::total_cmp);
        if xs.windows(2).any(|w| w[1] - w[0] < 0.01 - 1e-6) {
            return Err("points closer than 0.01 apart".into());
        }
        Ok(Curve::new(&points))
    }

    /// The built-in curve called `name` ([`PRESETS`]).
    pub fn preset(name: &str) -> Option<Curve> {
        PRESETS.iter().find(|p| p.0 == name).and_then(|p| Curve::parse(p.1).ok())
    }

    /// The name of the built-in curve with these points, if one has.
    pub fn name_of(&self) -> Option<&'static str> {
        PRESETS.iter().find(|p| Curve::parse(p.1).as_ref() == Ok(self)).map(|p| p.0)
    }

    pub fn points(&self) -> &[(f32, f32)] {
        &self.points
    }

    /// No change: the diagonal.
    pub fn is_identity(&self) -> bool {
        self.points.iter().all(|&(x, y)| (x - y).abs() < 1e-6)
    }

    /// The points, as `parse` reads them.
    pub fn text(&self) -> String {
        let f = |v: f32| {
            let s = format!("{v:.3}");
            let s = s.trim_end_matches('0').trim_end_matches('.');
            if s.is_empty() { "0".to_string() } else { s.to_string() }
        };
        self.points.iter().map(|&(x, y)| format!("{}:{}", f(x), f(y))).collect::<Vec<_>>().join(",")
    }

    /// The slopes at the points (Fritsch-Carlson: monotone where the points
    /// are).
    fn slopes(&self) -> Vec<f32> {
        let p = &self.points;
        let n = p.len();
        let d: Vec<f32> = p.windows(2).map(|w| (w[1].1 - w[0].1) / (w[1].0 - w[0].0)).collect();
        let mut m = vec![0f32; n];
        m[0] = d[0];
        m[n - 1] = d[n - 2];
        for i in 1..n - 1 {
            m[i] = if d[i - 1] * d[i] <= 0.0 { 0.0 } else { (d[i - 1] + d[i]) / 2.0 };
        }
        for i in 0..n - 1 {
            if d[i] == 0.0 {
                m[i] = 0.0;
                m[i + 1] = 0.0;
                continue;
            }
            let (a, b) = (m[i] / d[i], m[i + 1] / d[i]);
            let s = a * a + b * b;
            if s > 9.0 {
                let t = 3.0 / s.sqrt();
                m[i] = t * a * d[i];
                m[i + 1] = t * b * d[i];
            }
        }
        m
    }

    /// The curve at `x` (held to 0..1).
    pub fn eval(&self, x: f32) -> f32 {
        self.evaluator()(x)
    }

    /// [`Self::eval`] with the slopes computed once.
    pub fn evaluator(&self) -> impl Fn(f32) -> f32 + '_ {
        let m = self.slopes();
        move |x| {
            let p = &self.points;
            let x = x.clamp(0.0, 1.0);
            let i = p[1..p.len() - 1].iter().take_while(|q| q.0 < x).count();
            let ((x0, y0), (x1, y1)) = (p[i], p[i + 1]);
            let h = x1 - x0;
            let t = (x - x0) / h;
            let (t2, t3) = (t * t, t * t * t);
            let y = (2.0 * t3 - 3.0 * t2 + 1.0) * y0 + (t3 - 2.0 * t2 + t) * h * m[i] + (-2.0 * t3 + 3.0 * t2) * y1 + (t3 - t2) * h * m[i + 1];
            y.clamp(0.0, 1.0)
        }
    }

    /// The curve sampled at `n` evenly spaced levels from 0 to 1.
    pub fn lut(&self, n: usize) -> Vec<f32> {
        let f = self.evaluator();
        (0..n).map(|i| f(i as f32 / (n - 1) as f32)).collect()
    }
}

/// Levels of the table [`apply`] looks the curve up in.
const LUT: usize = 4096;

/// The curve on planes of linear values 0..1 (1 or 3, after the shoulder),
/// in a space whose luminance is `luma` (its Y row): each pixel's
/// luminance, as a gray level encoded with the sRGB curve, goes through the
/// curve, and every channel takes the same gain, so the hue stays. Where a
/// channel would pass 1, the pixel is drawn towards its luminance just
/// enough (its luminance and hue kept).
pub fn apply(planes: &mut [Vec<f32>], curve: &Curve, luma: [f32; 3]) {
    if curve.is_identity() {
        return;
    }
    let lut = curve.lut(LUT);
    let look = |l: f32| {
        let f = l.clamp(0.0, 1.0) * (LUT - 1) as f32;
        let i = (f as usize).min(LUT - 2);
        let t = f - i as f32;
        lut[i] + t * (lut[i + 1] - lut[i])
    };
    let through = |y: f32| decode(look(crate::negative::srgb_encode(y)));
    match planes {
        [r, g, b] => (r, g, b).into_par_iter().for_each(|(r, g, b)| {
            let v = [*r, *g, *b];
            let y = luma[0] * v[0] + luma[1] * v[1] + luma[2] * v[2];
            let out = if y <= 1e-7 {
                [through(0.0); 3]
            } else {
                let y1 = through(y);
                let k = y1 / y;
                let mut o = v.map(|c| c * k);
                let max = o[0].max(o[1]).max(o[2]);
                if max > 1.0 {
                    // Towards gray: y1 + s (o - y1), the largest at 1.
                    let s = ((1.0 - y1) / (max - y1)).clamp(0.0, 1.0);
                    o = o.map(|c| y1 + s * (c - y1));
                }
                o
            };
            (*r, *g, *b) = (out[0], out[1], out[2]);
        }),
        [p] => p.par_iter_mut().for_each(|v| *v = through(*v)),
        _ => {}
    }
}

/// The sRGB curve undone.
fn decode(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_diagonal_changes_nothing() {
        let c = Curve::default();
        assert!(c.is_identity());
        let mut p = vec![vec![0.1, 0.5], vec![0.2, 0.4], vec![0.3, 0.9]];
        let before = p.clone();
        apply(&mut p, &c, [0.2126, 0.7152, 0.0722]);
        assert_eq!(p, before);
        assert!((c.eval(0.37) - 0.37).abs() < 1e-6);
    }

    #[test]
    fn parsed_points_get_their_ends_and_read_back() {
        let c = Curve::parse("0.25:0.2, 0.75:0.8").unwrap();
        assert_eq!(c.points(), &[(0.0, 0.0), (0.25, 0.2), (0.75, 0.8), (1.0, 1.0)]);
        assert_eq!(Curve::parse(&c.text()).unwrap(), c);
        assert_eq!(c.text(), "0:0,0.25:0.2,0.75:0.8,1:1");
        let lifted = Curve::parse("0:0.1,1:0.9").unwrap();
        assert_eq!(lifted.points(), &[(0.0, 0.1), (1.0, 0.9)]);
        assert!(Curve::parse("none").unwrap().is_identity());
        assert!(Curve::parse("0.5").is_err());
        assert!(Curve::parse("0.5:1.2").is_err());
        assert!(Curve::parse("0.5:0.4,0.505:0.5").is_err());
    }

    #[test]
    fn presets_are_named_and_never_go_down() {
        for &(name, _) in PRESETS {
            let c = Curve::parse(name).unwrap();
            assert_eq!(c.name_of(), Some(name));
            assert!(c.lut(257).windows(2).all(|w| w[1] >= w[0] - 1e-6), "{name}");
        }
        assert!(Curve::parse("linear").unwrap().is_identity());
        assert!(Curve::parse("strong").unwrap_err().contains("strong-contrast"));
        assert_eq!(Curve::parse("0.3:0.4").unwrap().name_of(), None);
    }

    #[test]
    fn the_curve_goes_through_its_points_without_overshoot() {
        let c = Curve::parse("0.2:0.1,0.4:0.6,0.6:0.6,0.8:0.95").unwrap();
        for &(x, y) in c.points() {
            assert!((c.eval(x) - y).abs() < 1e-5, "{x}");
        }
        let lut = c.lut(1001);
        // Rising points: the curve never goes down, and stays flat where
        // two points are level.
        assert!(lut.windows(2).all(|w| w[1] >= w[0] - 1e-6));
        for (i, v) in lut.iter().enumerate().take(601).skip(400) {
            assert!((v - 0.6).abs() < 1e-5, "{i}: {v}");
        }
    }

    #[test]
    fn the_gain_keeps_the_hue_and_no_channel_passes_white() {
        let luma = [0.2126, 0.7152, 0.0722];
        let c = Curve::parse("0.5:0.7").unwrap();
        let mut p = vec![vec![0.3, 0.9, 0.05], vec![0.15, 0.6, 0.05], vec![0.05, 0.2, 0.05]];
        apply(&mut p, &c, luma);
        // A midtone: brighter, the channels in the same ratios.
        let (r, g, b) = (p[0][0], p[1][0], p[2][0]);
        assert!(r > 0.3 && (r / g - 2.0).abs() < 1e-4 && (g / b - 3.0).abs() < 1e-4, "{r} {g} {b}");
        // A bright red pushed past 1: held at 1, its luminance the curve's.
        let v = [p[0][1], p[1][1], p[2][1]];
        assert!(v.iter().all(|&c| c <= 1.0 + 1e-6), "{v:?}");
        let y = luma[0] * v[0] + luma[1] * v[1] + luma[2] * v[2];
        let want = decode(c.eval(crate::negative::srgb_encode(luma[0] * 0.9 + luma[1] * 0.6 + luma[2] * 0.2)));
        assert!((y - want).abs() < 1e-3, "{y} {want}");
        // Gray: the curve itself.
        let mut g = vec![vec![decode(0.5)]];
        apply(&mut g, &c, luma);
        assert!((crate::negative::srgb_encode(g[0][0]) - 0.7).abs() < 1e-3);
    }
}
