// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Masks (`--zone`): a part of the picture made lighter, darker, livelier
//! than the rest, as a printer dodges and burns by hand.
//!
//! A mask is a shape (an ellipse, a gradient, or nothing but what the brush
//! paints), brush strokes that add to it or erase it, and settings. The
//! shape gives each pixel a weight, 0 to 1; the settings act by that weight.
//! Several masks add up, in stops.
//!
//! Places are in mm of the scan, straightened but neither turned, cropped
//! nor mirrored: a mask stays on what it was drawn on whatever the crop,
//! and at any size of render ([`Place`]).
//!
//! A mask may follow the picture's edges ([`Fit`]): its weights are then
//! made from the scan itself, at one size whatever the render's. So are
//! those of a mask that keeps to some tones ([`Tones`]).
//!
//! The shapes and their fall-off are adapted from LightCraft
//! (`crates/pipeline/src/masks.rs`), under its MIT license:
//!
//! > MIT License
//! >
//! > Copyright (c) 2026 ArtCraft Team and the LightCraft contributors
//! >
//! > Permission is hereby granted, free of charge, to any person obtaining a copy
//! > of this software and associated documentation files (the "Software"), to deal
//! > in the Software without restriction, including without limitation the rights
//! > to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! > copies of the Software, and to permit persons to whom the Software is
//! > furnished to do so, subject to the following conditions:
//! >
//! > The above copyright notice and this permission notice shall be included in all
//! > copies or substantial portions of the Software.
//! >
//! > THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! > IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! > FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! > AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! > LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! > OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! > SOFTWARE.

use crate::frames::Rect;
use crate::perspective::{Homography, Warp};
use crate::simd::{self, versions, Level};
use crate::stop::{Stop, Stopped};
use crate::tone::{exp2, linear_srgb, luminance, oklab_with, ClarityMap};
use rayon::prelude::*;

/// Most masks on a frame.
pub const MAX_ZONES: usize = 32;
/// Most points in the brush strokes of a mask.
pub const MAX_POINTS: usize = 20_000;
/// A mask's exposure and balance, at most, in stops either way.
pub const MAX_STOPS: f32 = 3.0;
/// What masks laid over one another change, at most, in stops.
const MAX_SUM: f32 = 6.0;
/// The furthest place, mm (a holder is 300 mm long).
const FAR_MM: f64 = 1000.0;
/// The smallest gradient, radius or brush, mm.
pub(crate) const SMALL_MM: f64 = 0.01;
/// The sharpest edge, as a share of the radius.
const MIN_FEATHER: f64 = 0.01;
/// Rows worked out together: the strokes far from them are left out once.
const BAND: usize = 32;
/// A mask that follows the edges is worked out on the picture reduced by a
/// whole number, as the whole scan would be to this long edge at most: a preview and the full size see
/// the same edges, the grain averaged out.
const FIT_EDGE: usize = 2048;
/// How far it looks for an edge, as a share of the scan's long edge.
const FIT_REACH: f64 = 1.0 / 60.0;
/// The densities taken as one surface (their standard deviation, squared).
const FIT_EPS: f32 = 0.06 * 0.06;

/// How far around a pixel its tone is read, as a share of the scan's long
/// edge: a grain does not make holes in a mask held to some tones.
const TONE_REACH: f64 = 1.0 / 400.0;
/// The tones taken as one surface (their standard deviation, squared).
const TONE_EPS: f32 = 0.04 * 0.04;

/// The tones of the picture a mask keeps to, 0 (the film's black point) to 1
/// (its white point), as the eye sees them; whole from `from` to `to`,
/// falling to nothing over `soft` beyond.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tones {
    pub from: f32,
    pub to: f32,
    pub soft: f32,
}

impl Tones {
    /// Every tone.
    pub const ALL: Tones = Tones { from: 0.0, to: 1.0, soft: 0.3 };

    /// Whether some tones are left out.
    pub fn limits(&self) -> bool {
        self.from > 0.0 || self.to < 1.0
    }

    /// The share, 0 to 1, of the tone `v`.
    pub fn weight(&self, v: f32) -> f32 {
        let soft = self.soft.max(0.01);
        let t = (1.0 - (self.from - v).max(v - self.to) / soft).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

/// The tone, 0 to 1, of a pixel from its samples in the scan's planes.
pub type ToneOf<'a> = &'a (dyn Fn(&[f32]) -> f32 + Sync);

/// Where a mask acts, before its strokes. Lengths in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// Nothing: what the brush paints.
    Brush,
    /// Whole at `from` and before it, nothing at `to` and beyond.
    Gradient { from: (f64, f64), to: (f64, f64) },
    /// An ellipse turned by `angle` degrees (clockwise on the scan), its edge
    /// soft over `feather` (0..1) of its radii.
    Circle { center: (f64, f64), radii: (f64, f64), angle: f64, feather: f64 },
}

/// A brush stroke: a path, whose effect falls off with the distance to it
/// (going over it twice changes nothing).
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    /// Takes away instead of adding.
    pub erase: bool,
    /// The brush's diameter, mm.
    pub size: f64,
    /// 0..1: the share of its radius over which its edge falls off.
    pub feather: f64,
    /// 0..1.
    pub opacity: f32,
    /// mm; one point is a dot.
    pub points: Vec<(f64, f64)>,
}

/// A mask and what it changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub shape: Shape,
    /// The shape's inside out; the strokes still add and erase
    /// ([`Zone::turned_over`] for the whole mask).
    pub invert: bool,
    pub strokes: Vec<Stroke>,
    /// Its weights drawn to the picture's edges ([`Fit`]).
    pub follow: bool,
    /// Only these tones of the picture ([`Fit`] too).
    pub tones: Tones,
    /// Kept, not applied.
    pub off: bool,
    /// 0..1, of all that follows.
    pub amount: f32,
    /// Stops.
    pub exposure: f32,
    /// -1..1, as `--contrast`.
    pub contrast: f32,
    /// -1..1: texture brought out as by `--clarity`, or smoothed.
    pub clarity: f32,
    /// -1..1, color only.
    pub saturation: f32,
    /// Stops for r, g, b, color only.
    pub balance: [f32; 3],
    /// -1..1, added to `--grain`: the grain softened, or left.
    pub grain: f32,
    /// -1..1, added to `--sharpen`.
    pub sharpen: f32,
}

impl Zone {
    /// A mask of this shape that changes nothing yet.
    pub fn new(shape: Shape) -> Zone {
        Zone { shape, invert: false, strokes: Vec::new(), follow: false, tones: Tones::ALL, off: false, amount: 1.0, exposure: 0.0, contrast: 0.0, clarity: 0.0, saturation: 0.0, balance: [0.0; 3], grain: 0.0, sharpen: 0.0 }
    }

    /// Whether its weights are made from the scan ([`Fit`]).
    pub fn fitted(&self) -> bool {
        self.follow || self.tones.limits()
    }

    /// Whether it has settings: it would change the picture if on.
    pub fn is_set(&self) -> bool {
        [self.exposure, self.contrast, self.clarity, self.saturation, self.grain, self.sharpen].iter().chain(&self.balance).any(|&v| v != 0.0)
    }

    /// Whether it changes a picture, in color or not.
    pub fn acts(&self, color: bool) -> bool {
        let gray = Zone { saturation: 0.0, balance: [0.0; 3], ..self.settings() };
        !self.off && self.amount > 0.0 && if color { self.is_set() } else { gray.is_set() }
    }

    /// Its settings alone, on no shape.
    fn settings(&self) -> Zone {
        let Zone { off, amount, exposure, contrast, clarity, saturation, balance, grain, sharpen, .. } = *self;
        Zone { off, amount, exposure, contrast, clarity, saturation, balance, grain, sharpen, ..Zone::new(Shape::Brush) }
    }

    /// Where it acts alone, without its settings.
    pub fn area(&self) -> Zone {
        Zone { invert: self.invert, follow: self.follow, tones: self.tones, strokes: self.strokes.clone(), ..Zone::new(self.shape) }
    }

    /// The mask without what comes after the tone (grain, sharpening).
    pub fn tone(&self) -> Zone {
        Zone { grain: 0.0, sharpen: 0.0, ..self.clone() }
    }

    /// The mask with its grain and sharpening alone.
    pub fn detail(&self) -> Zone {
        Zone { off: self.off, amount: self.amount, grain: self.grain, sharpen: self.sharpen, ..self.area() }
    }

    /// The mask that acts where this one does not: its shape inside out,
    /// what was painted erased and the other way round; its tones stay.
    pub fn turned_over(&self) -> Zone {
        let mut z = self.clone();
        z.invert = !z.invert;
        z.strokes.iter_mut().for_each(|s| s.erase = !s.erase);
        z
    }

    /// The mask with its shape `d` mm further; its strokes stay on what they
    /// were painted on, unless they are all there is.
    pub fn moved(&self, d: (f64, f64)) -> Zone {
        if self.shape == Shape::Brush {
            return self.moved_whole(d);
        }
        Zone { strokes: self.strokes.clone(), ..Zone { strokes: Vec::new(), ..self.clone() }.moved_whole(d) }
    }

    /// The mask `d` mm further, its strokes with it.
    pub fn moved_whole(&self, d: (f64, f64)) -> Zone {
        let by = |p: &mut (f64, f64)| *p = ((p.0 + d.0).clamp(-FAR_MM, FAR_MM), (p.1 + d.1).clamp(-FAR_MM, FAR_MM));
        let mut z = self.clone();
        match &mut z.shape {
            Shape::Brush => {}
            Shape::Gradient { from, to } => {
                by(from);
                by(to);
            }
            Shape::Circle { center, .. } => by(center),
        }
        z.strokes.iter_mut().flat_map(|s| &mut s.points).for_each(by);
        z
    }

    /// The mask with its places, strokes included, carried by `to`: a way
    /// from one picture to another that keeps lengths (moved, turned,
    /// mirrored).
    pub fn carried(&self, to: impl Fn((f64, f64)) -> (f64, f64)) -> Zone {
        let mut z = self.clone();
        match &mut z.shape {
            Shape::Brush => {}
            Shape::Gradient { from, to: end } => (*from, *end) = (to(*from), to(*end)),
            Shape::Circle { center, angle, .. } => {
                let (s, c) = angle.to_radians().sin_cos();
                let (at, along) = (to(*center), to((center.0 + c, center.1 + s)));
                *center = at;
                // Half a turn on, an ellipse is the same.
                let turned = (along.1 - at.1).atan2(along.0 - at.0).to_degrees().rem_euclid(180.0);
                *angle = if turned > 90.0 { turned - 180.0 } else { turned };
            }
        }
        z.strokes.iter_mut().flat_map(|s| &mut s.points).for_each(|p| *p = to(*p));
        // Within what a text may say.
        z.moved_whole((0.0, 0.0))
    }

    /// Parse `SHAPE;SETTING=VALUE;…` ([`Zone::text`] writes it back):
    ///
    /// - `gradient:x0,y0,x1,y1`, `circle:x,y,rx,ry[,angle]` or `brush`, mm;
    /// - `exposure`, `contrast`, `clarity`, `saturation`, `balance=r,g,b`,
    ///   `grain`, `sharpen`, `amount`, `feather` (a circle's), `invert`,
    ///   `follow`, `off`; `tones=FROM,TO[,SOFT]`, those it keeps to;
    /// - `paint=SIZE,FEATHER,OPACITY:x,y x,y …` or `erase=…`, strokes in
    ///   their order.
    pub fn parse(s: &str) -> Result<Zone, String> {
        let mut parts = s.split(';').map(str::trim);
        let shape = parts.next().unwrap_or_default();
        let (kind, at) = shape.split_once(':').unwrap_or((shape, ""));
        let mut z = Zone::new(match (kind.trim(), &places(at)?[..]) {
            ("brush", []) => Shape::Brush,
            ("gradient", &[x0, y0, x1, y1]) => {
                if (x1 - x0).hypot(y1 - y0) < SMALL_MM {
                    return Err("a gradient goes from one place to another".into());
                }
                Shape::Gradient { from: (x0, y0), to: (x1, y1) }
            }
            ("circle", &[x, y, rx, ry, ref angle @ ..]) if angle.len() <= 1 => {
                if rx < SMALL_MM || ry < SMALL_MM {
                    return Err("a circle's radii must be more than 0".into());
                }
                Shape::Circle { center: (x, y), radii: (rx, ry), angle: angle.first().copied().unwrap_or(0.0), feather: 0.5 }
            }
            _ => return Err("expected gradient:x0,y0,x1,y1, circle:x,y,rx,ry[,angle] or brush (mm), then ;setting=value".into()),
        });
        let mut seen: Vec<&str> = Vec::new();
        let mut points = 0;
        for part in parts.filter(|p| !p.is_empty()) {
            let (name, value) = part.split_once('=').map_or((part, None), |(n, v)| (n.trim(), Some(v.trim())));
            let within = |min: f32, max: f32| -> Result<f32, String> { value.and_then(|v| v.parse().ok()).filter(|v| (min..=max).contains(v)).ok_or(format!("{name}: expected a number from {min} to {max}")) };
            if name != "paint" && name != "erase" {
                if seen.contains(&name) {
                    return Err(format!("{name}: given twice"));
                }
                seen.push(name);
            }
            match (name, value) {
                ("exposure", _) => z.exposure = within(-MAX_STOPS, MAX_STOPS)?,
                ("contrast", _) => z.contrast = within(-1.0, 1.0)?,
                ("clarity", _) => z.clarity = within(-1.0, 1.0)?,
                ("saturation", _) => z.saturation = within(-1.0, 1.0)?,
                ("grain", _) => z.grain = within(-1.0, 1.0)?,
                ("sharpen", _) => z.sharpen = within(-1.0, 1.0)?,
                ("amount", _) => z.amount = within(0.0, 1.0)?,
                ("feather", _) => match &mut z.shape {
                    Shape::Circle { feather, .. } => *feather = value.and_then(|v| v.parse().ok()).filter(|v| (0.0..=1.0).contains(v)).ok_or("feather: expected a number from 0 to 1")?,
                    _ => return Err("feather: only a circle has one (a brush stroke has its own)".into()),
                },
                ("balance", Some(v)) => {
                    let b: Vec<f32> = v.split(',').filter_map(|v| v.trim().parse().ok()).filter(|v: &f32| v.abs() <= MAX_STOPS).collect();
                    z.balance = b.try_into().ok().filter(|_| v.split(',').count() == 3).ok_or(format!("balance: expected r,g,b in stops, at most {MAX_STOPS}"))?;
                }
                ("tones", Some(v)) => {
                    let t: Vec<f32> = v.split(',').filter_map(|v| v.trim().parse().ok()).filter(|v| (0.0..=1.0).contains(v)).collect();
                    z.tones = match t[..] {
                        [from, to, ref soft @ ..] if from <= to && soft.len() <= 1 && v.split(',').count() == t.len() => Tones { from, to, soft: soft.first().copied().unwrap_or(Tones::ALL.soft) },
                        _ => return Err("tones: expected from,to[,softness], each from 0 (black) to 1 (white)".into()),
                    };
                }
                ("invert", None) => z.invert = true,
                ("follow", None) => z.follow = true,
                ("off", None) => z.off = true,
                ("paint" | "erase", Some(v)) => {
                    let stroke = stroke(name == "erase", v, MAX_POINTS - points)?;
                    points += stroke.points.len();
                    z.strokes.push(stroke);
                }
                _ => return Err(format!("{}: not a mask's setting (exposure, contrast, clarity, saturation, balance, grain, sharpen, amount, feather, invert, follow, tones, off, paint, erase)", name.chars().take(40).collect::<String>())),
            }
        }
        Ok(z)
    }

    /// As [`Zone::parse`] reads it, places to 0.01 mm; what is at its
    /// default is left out.
    pub fn text(&self) -> String {
        let mut s = match self.shape {
            Shape::Brush => "brush".to_string(),
            Shape::Gradient { from, to } => format!("gradient:{},{},{},{}", mm(from.0), mm(from.1), mm(to.0), mm(to.1)),
            Shape::Circle { center, radii, angle, .. } => {
                let turned = if mm(angle) == 0.0 { String::new() } else { format!(",{}", mm(angle)) };
                format!("circle:{},{},{},{}{turned}", mm(center.0), mm(center.1), mm(radii.0), mm(radii.1))
            }
        };
        if let Shape::Circle { feather, .. } = self.shape
            && feather != 0.5
        {
            s += &format!(";feather={feather}");
        }
        for (name, on) in [("invert", self.invert), ("follow", self.follow), ("off", self.off)] {
            if on {
                s += &format!(";{name}");
            }
        }
        if self.tones != Tones::ALL {
            let Tones { from, to, soft } = self.tones;
            s += &format!(";tones={from},{to}");
            if soft != Tones::ALL.soft {
                s += &format!(",{soft}");
            }
        }
        for (name, v, default) in [("amount", self.amount, 1.0), ("exposure", self.exposure, 0.0), ("contrast", self.contrast, 0.0), ("clarity", self.clarity, 0.0), ("saturation", self.saturation, 0.0), ("grain", self.grain, 0.0), ("sharpen", self.sharpen, 0.0)] {
            if v != default {
                s += &format!(";{name}={v}");
            }
        }
        if self.balance != [0.0; 3] {
            let [r, g, b] = self.balance;
            s += &format!(";balance={r},{g},{b}");
        }
        for t in &self.strokes {
            let points: Vec<String> = t.points.iter().map(|p| format!("{},{}", mm(p.0), mm(p.1))).collect();
            s += &format!(";{}={},{},{}:{}", if t.erase { "erase" } else { "paint" }, mm(t.size), t.feather, t.opacity, points.join(" "));
        }
        s
    }

    /// Its weights (its amount left out) in the part `r` of a picture at
    /// `place`: what the whole picture's are there, exactly. As drawn: not
    /// what they are once it follows the edges or keeps to some tones
    /// ([`Laid::weights`]).
    pub fn weights(&self, place: &Place, r: Rect) -> Vec<f32> {
        Laid::from(self).weights(place, r)
    }

    /// [`Zone::weights`] in several parts, each a few rows high.
    pub(crate) fn weights_in(&self, place: &Place, parts: &[Rect]) -> Vec<Vec<f32>> {
        let drawn = Drawn::new(self.into(), place);
        parts.par_iter().map(|r| {
            let mut out = vec![0f32; r.width * r.height];
            drawn.rows(*r, &mut out);
            out
        }).collect()
    }
}

/// The weights of a mask made from the picture: those drawn, passed through a
/// guided filter by the scan's densities when it follows the edges, then
/// kept to its tones. Of a whole
/// picture, at a reduced size ([`FIT_EDGE`]), read between its samples: a
/// part has the whole picture's.
pub struct Fit {
    w: usize,
    h: usize,
    /// Pixels of the picture per sample.
    by: usize,
    /// Of the reduced picture.
    place: Place,
    weights: Vec<f32>,
}

impl Fit {
    /// Of `zone` on a scan's linear `planes` (`w` x `h`), at `place`. The
    /// scan, not the positive: no setting moves the mask. `film`, the whole
    /// scan's long edge in mm: a crop does not move it either. `tone`, for a
    /// mask kept to some.
    #[allow(clippy::too_many_arguments)]
    pub fn until(zone: &Zone, planes: &[Vec<f32>], w: usize, h: usize, place: &Place, film: f64, tone: ToneOf, stop: Stop) -> Result<Fit, Stopped> {
        let long = film / place.pixel_mm(w as f64 / 2.0, h as f64 / 2.0).0;
        let by = ((long / FIT_EDGE as f64).ceil() as usize).max(1);
        let small: Vec<(Vec<f32>, usize, usize)> = planes.iter().map(|p| crate::tone::reduce(p, w, h, by)).collect();
        stop.check()?;
        let (rw, rh) = (w.div_ceil(by), h.div_ceil(by));
        let k = by as f64;
        let by_k = |v: (f64, f64)| (v.0 * k, v.1 * k);
        let place = Place { origin: place.origin, dx: by_k(place.dx), dy: by_k(place.dy), tilt: by_k(place.tilt) };
        let reach = |share: f64| ((long / k * share).round() as usize).max(1);
        let mut weights = zone.weights(&place, Rect { x: 0, y: 0, width: rw, height: rh });
        if zone.follow {
            // The layers' densities, one like the other.
            let n = small.len().max(1) as f32;
            let guide: Vec<f32> = (0..rw * rh).into_par_iter().map(|i| small.iter().map(|p| p.0[i].max(1e-4).log10()).sum::<f32>() / n).collect();
            weights = crate::filter::guided_until(&guide, &weights, rw, rh, reach(FIT_REACH), FIT_EPS, stop)?;
            weights.par_iter_mut().for_each(|v| *v = v.clamp(0.0, 1.0));
        }
        if zone.tones.limits() {
            let tones: Vec<f32> = (0..rw * rh).into_par_iter().map_init(Vec::new, |t, i| {
                t.clear();
                t.extend(small.iter().map(|p| p.0[i]));
                tone(t).clamp(0.0, 1.0)
            }).collect();
            let even = crate::filter::guided_until(&tones, &tones, rw, rh, reach(TONE_REACH), TONE_EPS, stop)?;
            weights.par_iter_mut().zip(&even).for_each(|(w, v)| *w *= zone.tones.weight(*v));
        }
        Ok(Fit { w: rw, h: rh, by, place, weights })
    }

    /// The weights of the picture's row `y` from column `x0` on; returns the
    /// columns of `out` outside of which they are all 0.
    fn row(&self, level: Level, x0: usize, y: usize, out: &mut [f32]) -> (usize, usize) {
        let (a, b, t) = crate::tone::place(y, self.h, self.by);
        let (a, b) = (&self.weights[a * self.w..][..self.w], &self.weights[b * self.w..][..self.w]);
        let line: Vec<f32> = a.iter().zip(b).map(|(a, b)| a + t * (b - a)).collect();
        let (Some(l), Some(h)) = (line.iter().position(|v| *v != 0.0), line.iter().rposition(|v| *v != 0.0)) else {
            out.fill(0.0);
            return (0, 0);
        };
        if self.by == 1 {
            out.copy_from_slice(&line[x0..][..out.len()]);
        } else {
            // In runs of pixels between the same two samples.
            let mut i = 0;
            while i < out.len() {
                let (p, q, _) = crate::tone::place(x0 + i, self.w, self.by);
                let next = ((p + 1) * self.by + self.by / 2).saturating_sub(x0).clamp(i + 1, out.len());
                between_row(level, &mut out[i..next], x0 + i, self.by as f32, p as f32, line[p], line[q] - line[p]);
                i = next;
            }
        }
        // A sample reaches less than `by` pixels past its own.
        let clip = |v: usize| v.saturating_sub(x0).min(out.len());
        (clip((l * self.by).saturating_sub(self.by)), clip((h + 2) * self.by))
    }

    /// The weights of a picture of `w` x `h` pixels at `place`, however
    /// turned (for the screen).
    pub fn seen(&self, place: &Place, w: usize, h: usize) -> Vec<f32> {
        (0..w * h)
            .into_par_iter()
            .map(|i| {
                let (x, y) = self.place.pixel(place.at((i % w) as f64 + 0.5, (i / w) as f64 + 0.5));
                let at = |v: f64, n: usize| {
                    let v = (v - 0.5).clamp(0.0, (n - 1) as f64);
                    (v as usize, (v as usize + 1).min(n - 1), v.fract() as f32)
                };
                let ((l, r, s), (a, b, t)) = (at(x, self.w), at(y, self.h));
                let v = |x: usize, y: usize| self.weights[y * self.w + x];
                let (p, q) = (v(l, a) + t * (v(l, b) - v(l, a)), v(r, a) + t * (v(r, b) - v(r, a)));
                p + s * (q - p)
            })
            .collect()
    }
}

/// A mask to apply, with its weights when they are made from the picture
/// ([`Zone::fitted`]).
#[derive(Clone, Copy)]
pub struct Laid<'a> {
    pub zone: &'a Zone,
    pub fit: Option<&'a Fit>,
}

impl<'a> From<&'a Zone> for Laid<'a> {
    fn from(zone: &'a Zone) -> Laid<'a> {
        Laid { zone, fit: None }
    }
}

/// `base` and what the masks add to it (`of` each, by its weights) in the
/// part `r` of a picture at `place`.
pub fn strengths(zones: &[Laid], place: &Place, r: Rect, base: f32, of: impl Fn(&Zone) -> f32) -> Vec<f32> {
    let level = simd::level();
    let drawn: Vec<(Drawn, f32)> = zones.iter().filter(|z| of(z.zone) != 0.0).map(|z| (Drawn::new(*z, place), z.zone.amount * of(z.zone))).collect();
    let mut out = vec![0f32; r.width * r.height];
    out.par_chunks_mut((r.width * BAND).max(1)).enumerate().for_each_init(|| (vec![0f32; r.width], vec![0f32; r.width]), |(weights, d2), (i, band)| {
        band.fill(base);
        let y0 = r.y + i * BAND;
        for (d, k) in &drawn {
            let near = d.near(y0, y0 + BAND);
            for (j, row) in band.chunks_mut(r.width).enumerate() {
                let (l, h) = d.row(level, &near, r.x, y0 + j, weights, d2);
                if l < h {
                    add_row(level, &mut row[l..h], &weights[l..h], *k);
                }
            }
        }
    });
    out
}

/// The most [`strengths`] may give.
pub fn strongest(zones: &[Laid], base: f32, of: impl Fn(&Zone) -> f32) -> f32 {
    base + zones.iter().map(|z| (z.zone.amount * of(z.zone)).max(0.0)).sum::<f32>()
}

impl Laid<'_> {
    /// Its weights (its amount left out) in the part `r` of a picture at
    /// `place`: what the whole picture's are there, exactly.
    pub fn weights(&self, place: &Place, r: Rect) -> Vec<f32> {
        let mut out = vec![0f32; r.width * r.height];
        if out.is_empty() {
            return out;
        }
        let drawn = Drawn::new(*self, place);
        out.par_chunks_mut(r.width * BAND).enumerate().for_each(|(i, band)| {
            drawn.rows(Rect { y: r.y + i * BAND, height: band.len() / r.width, ..r }, band);
        });
        out
    }
}

/// `v` to 0.01, never -0.
pub(crate) fn mm(v: f64) -> f64 {
    (v * 100.0).round() / 100.0 + 0.0
}

/// Numbers with commas between, each a place a scan may have.
pub(crate) fn places(s: &str) -> Result<Vec<f64>, String> {
    if s.trim().is_empty() {
        return Ok(Vec::new());
    }
    s.splitn(8, ',').map(place_of).collect()
}

pub(crate) fn place_of(s: &str) -> Result<f64, String> {
    let short: String = s.trim().chars().take(20).collect();
    s.trim().parse().ok().filter(|v: &f64| v.abs() <= FAR_MM).ok_or(format!("{short}: not a place in mm"))
}

/// `SIZE,FEATHER,OPACITY:x,y x,y …`, at most `room` points.
fn stroke(erase: bool, s: &str, room: usize) -> Result<Stroke, String> {
    let wrong = "a stroke is SIZE,FEATHER,OPACITY:x,y x,y … (mm; feather and opacity from 0 to 1)";
    let (brush, path) = s.split_once(':').ok_or(wrong)?;
    let [size, feather, opacity] = places(brush)?[..] else { return Err(wrong.into()) };
    if size < SMALL_MM || !(0.0..=1.0).contains(&feather) || !(0.0..=1.0).contains(&opacity) {
        return Err(wrong.into());
    }
    let mut points = Vec::new();
    for p in path.split_whitespace() {
        if points.len() >= room {
            return Err(format!("more than {MAX_POINTS} points in a mask's strokes"));
        }
        let (x, y) = p.split_once(',').ok_or(wrong)?;
        points.push((place_of(x)?, place_of(y)?));
    }
    if points.is_empty() {
        return Err(wrong.into());
    }
    Ok(Stroke { erase, size, feather, opacity: opacity as f32, points })
}

/// The path `points` without those within `within` mm of the line that
/// would replace them (Douglas and Peucker): its ends kept, never further
/// than that from the path drawn.
pub fn simplified(points: &[(f64, f64)], within: f64) -> Vec<(f64, f64)> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    (keep[0], keep[points.len() - 1]) = (true, true);
    let mut spans = vec![(0, points.len() - 1)];
    while let Some((a, b)) = spans.pop() {
        let (p, q) = (points[a], points[b]);
        let way = (q.0 - p.0, q.1 - p.1);
        let len2 = way.0 * way.0 + way.1 * way.1;
        let off = |r: (f64, f64)| {
            let (u, v) = (r.0 - p.0, r.1 - p.1);
            let t = if len2 > 0.0 { ((u * way.0 + v * way.1) / len2).clamp(0.0, 1.0) } else { 0.0 };
            (u - t * way.0).hypot(v - t * way.1)
        };
        if let Some((k, d)) = (a + 1..b).map(|k| (k, off(points[k]))).max_by(|x, y| x.1.total_cmp(&y.1))
            && d > within
        {
            keep[k] = true;
            spans.extend([(a, k), (k, b)]);
        }
    }
    points.iter().zip(keep).filter(|p| p.1).map(|p| *p.0).collect()
}

/// Where the pixels of a picture are on the scan, in mm: the center of
/// pixel (x, y) is at `origin` + (x + 0.5) `dx` + (y + 0.5) `dy`, divided by
/// 1 + (x + 0.5) `tilt.0` + (y + 0.5) `tilt.1`: 0 but on a picture whose
/// perspective was corrected ([`crate::perspective`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub origin: (f64, f64),
    pub dx: (f64, f64),
    pub dy: (f64, f64),
    pub tilt: (f64, f64),
}

impl Place {
    /// A whole scan of `full` pixels at `dpi`, reduced to `size` pixels.
    pub fn of_scan(full: (usize, usize), dpi: f64, size: (usize, usize)) -> Place {
        let step = |full: usize, n: usize| full as f64 / n.max(1) as f64 * 25.4 / dpi.max(1.0);
        Place { dx: (step(full.0, size.0), 0.0), dy: (0.0, step(full.1, size.1)), ..Place::default() }
    }

    /// The rectangle at (`x`, `y`) of this picture, `size` pixels,
    /// straightened by `warp` about its center, as [`crate::perspective::cut`]
    /// cuts it.
    pub fn cut(&self, size: (usize, usize), (x, y): (usize, usize), warp: impl Into<Warp>) -> Place {
        let warp = warp.into();
        if !warp.is_turn() {
            let back = warp.back((size.0 as f64, size.1 as f64));
            let (x, y) = (x as f64, y as f64);
            return self.through(&back.after(&Homography([1.0, 0.0, x, 0.0, 1.0, y, 0.0, 0.0, 1.0])));
        }
        let (s, c) = warp.degrees.to_radians().sin_cos();
        let (mx, my) = (size.0 as f64 / 2.0, size.1 as f64 / 2.0);
        // From pixels cut to pixels of this picture, then to mm.
        let from = |px: f64, py: f64| self.at(mx + c * (px - mx) + s * (py - my), my - s * (px - mx) + c * (py - my));
        let (x, y) = (x as f64, y as f64);
        let (o, a, b) = (from(x, y), from(x + 1.0, y), from(x, y + 1.0));
        Place { origin: o, dx: (a.0 - o.0, a.1 - o.1), dy: (b.0 - o.0, b.1 - o.1), tilt: (0.0, 0.0) }
    }

    /// The place in mm of a point in pixels (a pixel's center at + 0.5).
    pub fn at(&self, x: f64, y: f64) -> (f64, f64) {
        let d = 1.0 + x * self.tilt.0 + y * self.tilt.1;
        ((self.origin.0 + x * self.dx.0 + y * self.dy.0) / d, (self.origin.1 + x * self.dx.1 + y * self.dy.1) / d)
    }

    /// The place of a picture whose pixels are, by `to`, those of this one
    /// (its first corner in front of the camera).
    pub fn through(&self, to: &Homography) -> Place {
        let m = Homography([self.dx.0, self.dy.0, self.origin.0, self.dx.1, self.dy.1, self.origin.1, self.tilt.0, self.tilt.1, 1.0]).after(to).0;
        let m = m.map(|v| v / m[8]);
        Place { origin: (m[2], m[5]), dx: (m[0], m[3]), dy: (m[1], m[4]), tilt: (m[6], m[7]) }
    }

    /// How long a pixel is there, mm: across and down.
    pub fn pixel_mm(&self, x: f64, y: f64) -> (f64, f64) {
        let p = self.at(x, y);
        let d = 1.0 + x * self.tilt.0 + y * self.tilt.1;
        let long = |v: (f64, f64), g: f64| (v.0 - p.0 * g).hypot(v.1 - p.1 * g) / d;
        (long(self.dx, self.tilt.0), long(self.dy, self.tilt.1))
    }

    fn is_tilted(&self) -> bool {
        self.tilt != (0.0, 0.0)
    }

    /// The point in pixels of a place in mm.
    pub fn pixel(&self, (x, y): (f64, f64)) -> (f64, f64) {
        // (origin + px dx + py dy) = (x, y) (1 + px tilt.0 + py tilt.1)
        let ([a, b], [c, d]) = Place { dx: (self.dx.0 - x * self.tilt.0, self.dx.1 - y * self.tilt.0), dy: (self.dy.0 - x * self.tilt.1, self.dy.1 - y * self.tilt.1), ..*self }.back();
        let (x, y) = (x - self.origin.0, y - self.origin.1);
        (a * x + b * y, c * x + d * y)
    }

    /// A piece's reach, `r` mm around it, on a tilted picture: the box of its
    /// pixels, and how far from its ends' line it goes. Both without bounds
    /// where it passes behind the camera.
    fn reach(&self, a: (f64, f64), b: (f64, f64), r: f64) -> ((f64, f64), (f64, f64), f64) {
        let (mut x, mut y, mut far) = ((f64::MAX, f64::MIN), (f64::MAX, f64::MIN), 0f64);
        for end in [a, b] {
            let at = self.pixel(end);
            // The square around the end: straight lines stay straight, so the
            // piece is within what holds the corners of both.
            for (u, v) in [(-r, -r), (r, -r), (r, r), (-r, r)] {
                let c = self.pixel((end.0 + u, end.1 + v));
                if 1.0 + c.0 * self.tilt.0 + c.1 * self.tilt.1 <= 0.0 || !(c.0.is_finite() && c.1.is_finite()) {
                    let all = (f64::MIN, f64::MAX);
                    return (all, all, f64::INFINITY);
                }
                (x, y) = ((x.0.min(c.0), x.1.max(c.0)), (y.0.min(c.1), y.1.max(c.1)));
                far = far.max((c.0 - at.0).hypot(c.1 - at.1));
            }
        }
        ((x.0 - 1.0, x.1 + 1.0), (y.0 - 1.0, y.1 + 1.0), far + 1.0)
    }

    /// From mm to pixels, not tilted: the rows of the inverse matrix.
    fn back(&self) -> ([f64; 2], [f64; 2]) {
        let det = self.dx.0 * self.dy.1 - self.dy.0 * self.dx.1;
        ([self.dy.1 / det, -self.dy.0 / det], [-self.dx.1 / det, self.dx.0 / det])
    }
}

/// A piece of a stroke's path, in mm, and the pixels it may reach.
struct Segment {
    from: (f64, f64),
    /// To its other end, divided by its squared length (0 for a dot).
    along: (f64, f64),
    way: (f64, f64),
    x: (f64, f64),
    y: (f64, f64),
    /// Its ends in pixels, and how far it reaches around them.
    ends: ((f64, f64), (f64, f64)),
    reach: f64,
}

impl Segment {
    /// The columns it may reach in row `y`: where it is slanted, only those
    /// near its line.
    fn columns(&self, y: usize) -> (f64, f64) {
        let (a, b) = self.ends;
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        if dy.abs() < 1e-6 || self.reach == f64::INFINITY {
            return self.x;
        }
        let at = a.0 + (y as f64 + 0.5 - a.1) * dx / dy;
        let wide = self.reach * dx.hypot(dy) / dy.abs() + 1.0;
        (self.x.0.max(at - wide), self.x.1.min(at + wide))
    }
}

/// A mask on a picture, ready to be drawn row by row.
struct Drawn<'a> {
    zone: &'a Zone,
    fit: Option<&'a Fit>,
    place: Place,
    strokes: Vec<Vec<Segment>>,
}

impl<'a> Drawn<'a> {
    fn new(Laid { zone, fit }: Laid<'a>, place: &Place) -> Drawn<'a> {
        if fit.is_some() {
            // Its strokes are in its weights.
            return Drawn { zone, fit, place: *place, strokes: Vec::new() };
        }
        let (bx, by) = place.back();
        let strokes = zone
            .strokes
            .iter()
            .map(|s| {
                let r = s.size / 2.0;
                let (rx, ry) = (r * bx[0].hypot(bx[1]) + 1.0, r * by[0].hypot(by[1]) + 1.0);
                let piece = |a: (f64, f64), b: (f64, f64)| {
                    let way = (b.0 - a.0, b.1 - a.1);
                    let len2 = way.0 * way.0 + way.1 * way.1;
                    let k = if len2 > 0.0 { 1.0 / len2 } else { 0.0 };
                    let (p, q) = (place.pixel(a), place.pixel(b));
                    if place.is_tilted() {
                        let (x, y, reach) = place.reach(a, b, r);
                        return Segment { from: a, along: (way.0 * k, way.1 * k), way, x, y, ends: (p, q), reach };
                    }
                    Segment { from: a, along: (way.0 * k, way.1 * k), way, x: (p.0.min(q.0) - rx, p.0.max(q.0) + rx), y: (p.1.min(q.1) - ry, p.1.max(q.1) + ry), ends: (p, q), reach: rx.max(ry) }
                };
                match s.points[..] {
                    [p] => vec![piece(p, p)],
                    _ => s.points.windows(2).map(|p| piece(p[0], p[1])).collect(),
                }
            })
            .collect();
        Drawn { zone, fit, place: *place, strokes }
    }

    /// The pieces of each stroke that reach rows `y0` to `y1`.
    fn near(&self, y0: usize, y1: usize) -> Vec<Vec<&Segment>> {
        self.strokes.iter().map(|s| s.iter().filter(|g| g.y.1 >= y0 as f64 && g.y.0 <= y1 as f64).collect()).collect()
    }

    /// The weights in `r`, a few rows high, in `out`.
    fn rows(&self, r: Rect, out: &mut [f32]) {
        let near = self.near(r.y, r.y + r.height);
        let mut d2 = vec![0f32; r.width];
        for (j, row) in out.chunks_mut(r.width.max(1)).enumerate() {
            self.row(simd::level(), &near, r.x, r.y + j, row, &mut d2);
        }
    }

    /// The weights of row `y` from column `x0` on; `d2` is as long as `out`.
    /// Returns the columns of `out` outside of which they are all 0.
    fn row(&self, level: Level, near: &[Vec<&Segment>], x0: usize, y: usize, out: &mut [f32], d2: &mut [f32]) -> (usize, usize) {
        if let Some(fit) = self.fit {
            return fit.row(level, x0, y, out);
        }
        let len = out.len();
        let clip = |v: f64| (v - x0 as f64).clamp(0.0, len as f64) as usize;
        let mut touched = if self.zone.invert || matches!(self.zone.shape, Shape::Gradient { .. }) { (0, len) } else { (len, 0) };
        // Worked out from the picture's first column whatever `x0`: a part
        // has the whole picture's weights.
        let start = self.place.at(0.5, y as f64 + 0.5);
        let step = self.place.dx;
        // Tilted: the places of the row's pixels, one by one.
        let mut on = (Vec::new(), Vec::new());
        if self.place.is_tilted() {
            on = (vec![0f32; len], vec![0f32; len]);
            let (p, y) = (&self.place, y as f64 + 0.5);
            let at = [p.origin.0 + 0.5 * p.dx.0 + y * p.dy.0, p.origin.1 + 0.5 * p.dx.1 + y * p.dy.1, 1.0 + 0.5 * p.tilt.0 + y * p.tilt.1];
            places_row(level, &mut on.0, &mut on.1, x0, at, [p.dx.0, p.dx.1, p.tilt.0]);
        }
        match self.zone.shape {
            Shape::Brush => out.fill(0.0),
            Shape::Gradient { from, to } if self.place.is_tilted() => gradient_at(level, out, &on.0, &on.1, from, to),
            Shape::Circle { center, radii, angle, feather } if self.place.is_tilted() => {
                let (s, c) = angle.to_radians().sin_cos();
                circle_at(level, out, &on.0, &on.1, center, [c / radii.0, s / radii.0, -s / radii.1, c / radii.1], feather.max(MIN_FEATHER));
                touched = (0, len);
            }
            Shape::Gradient { from, to } => {
                let d = (to.0 - from.0, to.1 - from.1);
                let len2 = d.0 * d.0 + d.1 * d.1;
                let t0 = ((start.0 - from.0) * d.0 + (start.1 - from.1) * d.1) / len2;
                gradient_row(level, out, x0, t0, (step.0 * d.0 + step.1 * d.1) / len2);
            }
            Shape::Circle { center, radii, angle, feather } => {
                let (s, c) = angle.to_radians().sin_cos();
                let turned = |v: (f64, f64)| ((v.0 * c + v.1 * s) / radii.0, (v.1 * c - v.0 * s) / radii.1);
                let (at, by) = (turned((start.0 - center.0, start.1 - center.1)), turned(step));
                // Where the row crosses the ellipse: |at + x by| < 1.
                let (a, b, c) = (by.0 * by.0 + by.1 * by.1, at.0 * by.0 + at.1 * by.1, at.0 * at.0 + at.1 * at.1 - 1.0);
                let d = b * b - a * c;
                let (l, h) = if d > 0.0 { (clip((-b - d.sqrt()) / a - 1.0), clip((-b + d.sqrt()) / a + 2.0)) } else { (0, 0) };
                out[..l].fill(0.0);
                out[h..].fill(0.0);
                if l < h {
                    circle_row(level, &mut out[l..h], x0 + l, at, by, feather.max(MIN_FEATHER));
                    touched = (touched.0.min(l), touched.1.max(h));
                }
            }
        }
        if self.zone.invert {
            out.iter_mut().for_each(|v| *v = 1.0 - *v);
        }
        let mut spans = Vec::new();
        for (stroke, near) in self.zone.strokes.iter().zip(near) {
            let r = stroke.size / 2.0;
            // The pixels each piece reaches in this row.
            let (mut first, mut last) = (len, 0);
            spans.clear();
            for g in near.iter().filter(|g| g.y.0 <= y as f64 + 1.0 && g.y.1 >= y as f64) {
                let (l, h) = g.columns(y);
                let (l, h) = (clip(l), clip(h + 1.0));
                if l < h {
                    (first, last) = (first.min(l), last.max(h));
                    spans.push((l, h, *g));
                }
            }
            if first >= last {
                continue;
            }
            touched = (touched.0.min(first), touched.1.max(last));
            d2[first..last].fill(f32::INFINITY);
            let single = |v: (f64, f64)| (v.0 as f32, v.1 as f32);
            for &(l, h, g) in &spans {
                if self.place.is_tilted() {
                    nearer_at(level, &mut d2[l..h], &on.0[l..h], &on.1[l..h], single(g.from), single(g.along), single(g.way));
                    continue;
                }
                nearer_row(level, &mut d2[l..h], x0 + l, single((start.0 - g.from.0, start.1 - g.from.1)), single(step), single(g.along), single(g.way));
            }
            stroke_row(level, &mut out[first..last], &d2[first..last], r as f32, stroke.feather.max(MIN_FEATHER) as f32, stroke.opacity, stroke.erase);
        }
        if touched == (0, len) {
            // A row a gradient leaves alone, or its empty ends.
            let Some(l) = out.iter().position(|v| *v != 0.0) else { return (0, 0) };
            touched = (l, out.iter().rposition(|v| *v != 0.0).unwrap_or(l) + 1);
        }
        touched
    }
}

versions! {
    /// A gradient's weights: `t` (0 whole, 1 nothing) is `t0` at the first
    /// column and grows by `dt`.
    fn gradient_row(out: &mut [f32], x0: usize, t0: f64, dt: f64) {
        for (i, o) in out.iter_mut().enumerate() {
            let t = (t0 + (x0 + i) as u32 as f64 * dt).clamp(0.0, 1.0) as f32;
            *o = 1.0 - t * t * (3.0 - 2.0 * t);
        }
    }
}

versions! {
    /// The places, mm, of a tilted picture's row from column `x0` on: `at`
    /// its first pixel's, `step` from one to the next, the third dividing.
    fn places_row(xs: &mut [f32], ys: &mut [f32], x0: usize, at: [f64; 3], step: [f64; 3]) {
        for (i, (x, y)) in xs.iter_mut().zip(ys).enumerate() {
            let c = (x0 + i) as u32 as f64;
            let d = 1.0 / (at[2] + c * step[2]);
            *x = ((at[0] + c * step[0]) * d) as f32;
            *y = ((at[1] + c * step[1]) * d) as f32;
        }
    }
}

versions! {
    /// [`gradient_row`] at the places `xs`, `ys`.
    fn gradient_at(out: &mut [f32], xs: &[f32], ys: &[f32], from: (f64, f64), to: (f64, f64)) {
        let d = (to.0 - from.0, to.1 - from.1);
        let k = 1.0 / (d.0 * d.0 + d.1 * d.1);
        let (fx, fy, dx, dy) = (from.0 as f32, from.1 as f32, (d.0 * k) as f32, (d.1 * k) as f32);
        for ((o, x), y) in out.iter_mut().zip(xs).zip(ys) {
            let t = ((x - fx) * dx + (y - fy) * dy).clamp(0.0, 1.0);
            *o = 1.0 - t * t * (3.0 - 2.0 * t);
        }
    }
}

versions! {
    /// [`circle_row`] at the places `xs`, `ys`: `to` its axes, by rows.
    fn circle_at(out: &mut [f32], xs: &[f32], ys: &[f32], center: (f64, f64), to: [f64; 4], feather: f64) {
        let (cx, cy, to) = (center.0 as f32, center.1 as f32, to.map(|v| v as f32));
        let (k, hard) = ((1.0 / feather) as f32, (1.0 - feather) as f32);
        for ((o, x), y) in out.iter_mut().zip(xs).zip(ys) {
            let (x, y) = (x - cx, y - cy);
            let (u, v) = (x * to[0] + y * to[1], x * to[2] + y * to[3]);
            let t = (((u * u + v * v).sqrt() - hard) * k).clamp(0.0, 1.0);
            *o = 1.0 - t * t * (3.0 - 2.0 * t);
        }
    }
}

versions! {
    /// [`nearer_row`] at the places `xs`, `ys`: `from`, the piece's start.
    fn nearer_at(d2: &mut [f32], xs: &[f32], ys: &[f32], from: (f32, f32), along: (f32, f32), way: (f32, f32)) {
        for ((o, x), y) in d2.iter_mut().zip(xs).zip(ys) {
            let (u, v) = (x - from.0, y - from.1);
            let t = (u * along.0 + v * along.1).clamp(0.0, 1.0);
            let (u, v) = (u - t * way.0, v - t * way.1);
            let d = u * u + v * v;
            *o = if d < *o { d } else { *o };
        }
    }
}

versions! {
    /// An ellipse's weights: `at`, the first column's place in its axes,
    /// their ends at 1.
    fn circle_row(out: &mut [f32], x0: usize, at: (f64, f64), step: (f64, f64), feather: f64) {
        let k = 1.0 / feather;
        for (i, o) in out.iter_mut().enumerate() {
            let x = (x0 + i) as u32 as f64;
            let (u, v) = (at.0 + x * step.0, at.1 + x * step.1);
            let t = (((u * u + v * v).sqrt() - (1.0 - feather)) * k).clamp(0.0, 1.0) as f32;
            *o = 1.0 - t * t * (3.0 - 2.0 * t);
        }
    }
}

versions! {
    /// The squared distances (mm²) to a piece of a path, where nearer than
    /// `d2`: `at`, the first column from the piece's start.
    fn nearer_row(d2: &mut [f32], x0: usize, at: (f32, f32), step: (f32, f32), along: (f32, f32), way: (f32, f32)) {
        for (i, o) in d2.iter_mut().enumerate() {
            let x = (x0 + i) as i32 as f32;
            let (u, v) = (at.0 + x * step.0, at.1 + x * step.1);
            let t = (u * along.0 + v * along.1).clamp(0.0, 1.0);
            let (u, v) = (u - t * way.0, v - t * way.1);
            let d = u * u + v * v;
            *o = if d < *o { d } else { *o };
        }
    }
}

versions! {
    /// A stroke of radius `r` laid on the weights `out`.
    fn stroke_row(out: &mut [f32], d2: &[f32], r: f32, feather: f32, opacity: f32, erase: bool) {
        let k = 1.0 / (r * feather);
        let hard = r * (1.0 - feather);
        if erase {
            for (o, d2) in out.iter_mut().zip(d2) {
                let t = ((d2.sqrt() - hard) * k).clamp(0.0, 1.0);
                // The mirror of painting: once or twice, the same.
                let a = 1.0 - opacity * (1.0 - t * t * (3.0 - 2.0 * t));
                *o = if a < *o { a } else { *o };
            }
        } else {
            for (o, d2) in out.iter_mut().zip(d2) {
                let t = ((d2.sqrt() - hard) * k).clamp(0.0, 1.0);
                let a = opacity * (1.0 - t * t * (3.0 - 2.0 * t));
                *o = if a > *o { a } else { *o };
            }
        }
    }
}

versions! {
    /// Between the sample `v` at `p` and the next, `d` more: the pixels from
    /// column `x0` on, `by` to a sample (as [`crate::tone::place`]).
    fn between_row(out: &mut [f32], x0: usize, by: f32, p: f32, v: f32, d: f32) {
        for (i, o) in out.iter_mut().enumerate() {
            let x = ((x0 + i) as i32 as f32 + 0.5) / by - 0.5;
            *o = v + (x.max(p).min(p + 1.0) - p) * d;
        }
    }
}

versions! {
    fn add_row(out: &mut [f32], weights: &[f32], k: f32) {
        for (o, w) in out.iter_mut().zip(weights) {
            *o += w * k;
        }
    }
}

versions! {
    fn add_product_row(out: &mut [f32], weights: &[f32], stops: &[f32], k: f32) {
        for ((o, w), s) in out.iter_mut().zip(weights).zip(stops) {
            *o += w * s * k;
        }
    }
}

versions! {
    /// `row` exposed by `stops`.
    fn expose_row(row: &mut [f32], stops: &[f32]) {
        for (v, s) in row.iter_mut().zip(stops) {
            // `exp2` is for half this range.
            let g = exp2(s.clamp(-MAX_SUM, MAX_SUM) * 0.5);
            *v *= g * g;
        }
    }
}

/// What the masks make of a row, summed.
struct Sums {
    weights: Vec<f32>,
    d2: Vec<f32>,
    texture: Vec<f32>,
    /// Stops: one for gray, or r, g, b.
    stops: Vec<Vec<f32>>,
    contrast: Vec<f32>,
    saturation: Vec<f32>,
}

/// The masks `zones` applied to scene-linear planes (1 or 3, `w` pixels
/// wide) at `place`: exposure, balance and clarity (from `texture`, the
/// picture's [`ClarityMap`]) in stops, then the contrast about `key` on the
/// luminance, then the saturation. Where no mask reaches, the values stay
/// to the last bit. Their grain and sharpening are for the steps that
/// follow ([`strengths`]). Given up once `stop` says so, the planes then half done.
pub fn apply_until(planes: &mut [Vec<f32>], w: usize, place: &Place, zones: &[Laid], texture: Option<&ClarityMap>, key: f32, stop: Stop) -> Result<(), Stopped> {
    apply_at(simd::level(), planes, w, place, zones, texture, key, stop)
}

#[allow(clippy::too_many_arguments)]
fn apply_at(level: Level, planes: &mut [Vec<f32>], w: usize, place: &Place, zones: &[Laid], texture: Option<&ClarityMap>, key: f32, stop: Stop) -> Result<(), Stopped> {
    let color = planes.len() == 3;
    let zones: Vec<Laid> = zones.iter().filter(|z| z.zone.acts(color)).copied().collect();
    if zones.is_empty() || w == 0 {
        return Ok(());
    }
    let channels = planes.len();
    let drawn: Vec<Drawn> = zones.iter().map(|z| Drawn::new(*z, place)).collect();
    let zones: Vec<&Zone> = zones.iter().map(|z| z.zone).collect();
    let (contrasts, saturates) = (zones.iter().any(|z| z.contrast != 0.0), color && zones.iter().any(|z| z.saturation != 0.0));
    let exposes = zones.iter().any(|z| z.exposure != 0.0 || z.clarity != 0.0 || (color && z.balance != [0.0; 3]));
    let texture = texture.filter(|_| zones.iter().any(|z| z.clarity != 0.0));
    let zero = || vec![0f32; w];
    let sums = || Sums { weights: zero(), d2: zero(), texture: zero(), stops: (0..channels).map(|_| zero()).collect(), contrast: zero(), saturation: zero() };
    let band = |s: &mut Sums, i: usize, rows: &mut [&mut [f32]]| {
        if stop.stopped() {
            return;
        }
        let y0 = i * BAND;
        let near: Vec<_> = drawn.iter().map(|d| d.near(y0, y0 + BAND)).collect();
        for j in 0..rows[0].len() / w {
            let y = y0 + j;
            let mut reached = (w, 0);
            s.stops.iter_mut().chain([&mut s.contrast, &mut s.saturation]).for_each(|v| v.fill(0.0));
            if let Some(t) = texture {
                t.row(y, &mut s.texture);
            }
            for (d, near) in drawn.iter().zip(&near) {
                let (l, h) = d.row(level, near, 0, y, &mut s.weights, &mut s.d2);
                if l >= h {
                    continue;
                }
                reached = (reached.0.min(l), reached.1.max(h));
                let z = d.zone;
                let weights = &s.weights[l..h];
                for (c, stops) in s.stops.iter_mut().enumerate() {
                    let k = z.exposure + if color { z.balance[c] } else { 0.0 };
                    if k != 0.0 {
                        add_row(level, &mut stops[l..h], weights, z.amount * k);
                    }
                    if texture.is_some() && z.clarity != 0.0 {
                        add_product_row(level, &mut stops[l..h], weights, &s.texture[l..h], z.amount * z.clarity);
                    }
                }
                if z.contrast != 0.0 {
                    add_row(level, &mut s.contrast[l..h], weights, z.amount * z.contrast);
                }
                if z.saturation != 0.0 {
                    add_row(level, &mut s.saturation[l..h], weights, z.amount * z.saturation);
                }
            }
            let (l, h) = reached;
            if l >= h {
                continue;
            }
            let mut row: Vec<&mut [f32]> = rows.iter_mut().map(|r| &mut r[j * w + l..j * w + h]).collect();
            if exposes {
                for (v, stops) in row.iter_mut().zip(&s.stops) {
                    expose_row(level, v, &stops[l..h]);
                }
            }
            let by = 1.0 / key.max(1e-4);
            match &mut row[..] {
                [r, g, b] => {
                    if contrasts {
                        contrast_color(level, r, g, b, &s.contrast[l..h], by);
                    }
                    if saturates {
                        saturate_row(level, r, g, b, &s.saturation[l..h]);
                    }
                }
                [p] if contrasts => contrast_gray(level, p, &s.contrast[l..h], by),
                _ => {}
            }
        }
    };
    let size = w * BAND;
    match planes {
        [r, g, b] => (r.par_chunks_mut(size), g.par_chunks_mut(size), b.par_chunks_mut(size)).into_par_iter().enumerate().for_each_init(sums, |s, (i, (r, g, b))| band(s, i, &mut [r, g, b])),
        [p] => p.par_chunks_mut(size).enumerate().for_each_init(sums, |s, (i, p)| band(s, i, &mut [p])),
        _ => {}
    }
    stop.check()
}

/// The base 2 logarithm of a normal, positive `v`, to about 1e-6: a call per
/// pixel to the system's is what kept the contrast from being vectorized.
#[inline(always)]
fn log2(v: f32) -> f32 {
    // v = m 2^e, m within a factor of √2 of 1; then the series of atanh.
    let bits = v.to_bits() as i32;
    let e = (bits - std::f32::consts::FRAC_1_SQRT_2.to_bits() as i32) >> 23;
    let m = f32::from_bits((bits - (e << 23)) as u32);
    let s = (m - 1.0) / (m + 1.0);
    let q = s * s;
    e as f32 + s * (2.885_39 + q * (0.961_796_7 + q * (0.577_078 + q * (0.412_198_6 + q * 0.320_598_9))))
}

/// The cube root, to about 1e-6 of it: a first guess from the exponent, then
/// two of Halley's steps.
#[inline(always)]
fn cbrt(v: f32) -> f32 {
    let a = v.abs();
    let mut t = f32::from_bits(a.to_bits() / 3 + 709_921_077);
    for _ in 0..2 {
        let c = t * t * t;
        // The least of numbers: 0 is not divided by 0.
        t = t * (c + 2.0 * a) / (2.0 * c + a + f32::MIN_POSITIVE);
    }
    t.copysign(v)
}

/// The gain of a contrast `c` on the luminance `y`, `by` one over the
/// luminance that stays: their ratio to the power c/2.
#[inline(always)]
fn contrast_gain(y: f32, c: f32, by: f32) -> f32 {
    let g = exp2(0.125 * c.clamp(-1.0, 1.0) * log2(y.max(1e-6) * by));
    let g = g * g;
    if c != 0.0 && y > 1e-6 { g * g } else { 1.0 }
}

versions! {
    fn contrast_gray(p: &mut [f32], c: &[f32], by: f32) {
        for (v, c) in p.iter_mut().zip(c) {
            *v *= contrast_gain(*v, *c, by);
        }
    }
}

versions! {
    fn contrast_color(r: &mut [f32], g: &mut [f32], b: &mut [f32], c: &[f32], by: f32) {
        for (((r, g), b), c) in r.iter_mut().zip(g.iter_mut()).zip(b.iter_mut()).zip(c) {
            let k = contrast_gain(luminance([*r, *g, *b]), *c, by);
            *r *= k;
            *g *= k;
            *b *= k;
        }
    }
}

versions! {
    /// Each pixel's chroma scaled by `1 + s`, as [`crate::tone::saturate`]
    /// does; no branch, so that it is vectorized.
    fn saturate_row(r: &mut [f32], g: &mut [f32], b: &mut [f32], s: &[f32]) {
        for (((r, g), b), s) in r.iter_mut().zip(g.iter_mut()).zip(b.iter_mut()).zip(s) {
            let was = [*r, *g, *b];
            let y = luminance(was);
            let k = 1.0 + s.clamp(-1.0, 1.0);
            let [light, a, c] = oklab_with(was, cbrt);
            let out = linear_srgb([light, a * k, c * k]);
            let y1 = luminance(out);
            let (same, gray, by) = (*s == 0.0 || y <= 0.0, y1 <= 1e-9, y / y1);
            let one = |was: f32, out: f32| {
                let v = if gray { y } else { out * by };
                if same { was } else { v }
            };
            (*r, *g, *b) = (one(was[0], out[0]), one(was[1], out[1]), one(was[2], out[2]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &str = "circle:12.5,8,4,2.5,30;feather=0.3;invert;off;tones=0.4,0.9,0.1;amount=0.8;exposure=-0.7;contrast=0.2;clarity=-0.4;saturation=0.1;grain=0.6;sharpen=-0.3;balance=0.1,0,-0.1;paint=2,0.5,1:1,1 2.25,3.1;erase=0.5,0,0.4:7,7";

    fn whole(w: usize, h: usize) -> Rect {
        Rect { x: 0, y: 0, width: w, height: h }
    }

    #[test]
    fn a_path_simplified_stays_near() {
        // A wavy line, closely sampled: far fewer points, none further.
        let path: Vec<(f64, f64)> = (0..2000).map(|i| i as f64 / 100.0).map(|x| (x, (x * 1.3).sin() * 2.0)).collect();
        let short = simplified(&path, 0.05);
        assert!(short.len() < 60 && short[0] == path[0] && short.last() == path.last(), "{}", short.len());
        let near = |p: (f64, f64)| {
            short.windows(2).map(|s| {
                let (w, u) = ((s[1].0 - s[0].0, s[1].1 - s[0].1), (p.0 - s[0].0, p.1 - s[0].1));
                let t = ((u.0 * w.0 + u.1 * w.1) / (w.0 * w.0 + w.1 * w.1)).clamp(0.0, 1.0);
                (u.0 - t * w.0).hypot(u.1 - t * w.1)
            }).fold(f64::INFINITY, f64::min)
        };
        assert!(path.iter().all(|&p| near(p) <= 0.05 + 1e-9));
        // There and back: the far end stays. Short ones as they are.
        assert_eq!(simplified(&[(0.0, 0.0), (5.0, 0.0), (0.0, 0.0)], 0.05).len(), 3);
        assert_eq!(simplified(&[(1.0, 1.0)], 0.05), [(1.0, 1.0)]);
        assert!(simplified(&[], 0.05).is_empty());
    }

    #[test]
    fn a_text_read_and_written_back() {
        for s in [ALL, "brush", "gradient:3,2,3,14;exposure=-0.8", "circle:1,2,3,3", "brush;follow;paint=3,0.5,1:4,5"] {
            let z = Zone::parse(s).unwrap();
            assert_eq!(z.text(), s);
            assert_eq!(Zone::parse(&z.text()).unwrap(), z);
        }
        let z = Zone::parse(" circle: 1, 2,3 ,3 ; exposure = 1 ;; invert ").unwrap();
        assert_eq!(z.text(), "circle:1,2,3,3;invert;exposure=1");
        assert_eq!(z.turned_over().turned_over(), z);
    }

    #[test]
    fn wrong_texts_are_refused() {
        let far = format!("brush;paint=1,0,1:{}", "1,1 ".repeat(MAX_POINTS + 1));
        for s in [
            "", "square:1,2,3,4", "brush:1", "gradient:1,2,3", "gradient:1,2,1,2", "gradient:1,2,nan,4", "gradient:1,2,inf,4", "gradient:1,2,1e9,4", "circle:1,2,0,3", "circle:1,2,-3,3", "circle:1,2,3,3,4,5",
            "brush;exposure", "brush;tones", "brush;tones=0.5", "brush;tones=0.8,0.2", "brush;tones=0,2", "brush;tones=0,x,1", "brush;tones=0,1,0.1,0.1", "brush;exposure=9", "brush;exposure=nan", "brush;contrast=2", "brush;amount=-1", "brush;feather=0.5", "circle:1,2,3,3;feather=2", "brush;balance=1,2", "brush;balance=1,x,2,3", "brush;invert=1",
            "brush;exposure=1;exposure=1", "brush;grow=1", "brush;follow=1", "brush;grain=2", "brush;sharpen=x", "brush;paint=1,0,1", "brush;paint=1,0,1:", "brush;paint=0,0,1:1,1", "brush;paint=1,2,1:1,1", "brush;paint=1,0,1:1", "brush;paint=1,0:1,1", &far,
        ] {
            assert!(Zone::parse(s).is_err(), "{:.40}", s);
        }
    }

    /// A text damaged anywhere is read or refused, never a panic; what is
    /// read can be drawn.
    #[test]
    fn damaged_texts() {
        let mut seed = 7u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize
        };
        for _ in 0..3000 {
            let mut b = ALL.as_bytes().to_vec();
            for _ in 0..1 + next() % 3 {
                let i = next() % b.len();
                b[i] = b" ,:;=.-0189eabinfpt"[next() % 19];
            }
            if let Ok(z) = Zone::parse(std::str::from_utf8(&b).unwrap()) {
                let v = z.weights(&Place::of_scan((40, 30), 50.0, (40, 30)), whole(40, 30));
                assert!(v.iter().all(|v| (0.0..=1.0).contains(v)), "{}", z.text());
            }
        }
    }

    #[test]
    fn the_shapes_weigh_what_they_should() {
        // 10 pixels per mm.
        let (w, h) = (200, 120);
        let place = Place::of_scan((w, h), 254.0, (w, h));
        let of = |s: &str| Zone::parse(s).unwrap().weights(&place, whole(w, h));
        let at = |v: &[f32], x: f64, y: f64| v[(y * 10.0) as usize * w + (x * 10.0) as usize];
        let g = of("gradient:0,3,0,9");
        assert_eq!((at(&g, 5.0, 2.0), at(&g, 5.0, 10.0)), (1.0, 0.0));
        assert!((at(&g, 1.0, 6.0) - 0.5).abs() < 0.02 && at(&g, 1.0, 6.0) == at(&g, 19.0, 6.0));
        let c = of("circle:10,6,6,2;feather=0.5");
        assert_eq!((at(&c, 10.0, 6.0), at(&c, 12.5, 6.0), at(&c, 10.0, 8.5), at(&c, 17.0, 6.0)), (1.0, 1.0, 0.0, 0.0));
        assert!((at(&c, 14.5, 6.0) - 0.5).abs() < 0.03, "{}", at(&c, 14.5, 6.0));
        // Turned a quarter: its long axis upright.
        let c = of("circle:10,6,5,1,90");
        assert!(at(&c, 10.0, 8.0) > 0.9 && at(&c, 12.0, 6.0) == 0.0);
        // Clockwise on the scan, y down.
        let c = of("circle:10,6,5,1,45");
        assert!(at(&c, 12.0, 8.0) > 0.9 && at(&c, 12.0, 4.0) == 0.0);
        let i = of("circle:10,6,6,2;invert");
        assert_eq!((at(&i, 10.0, 6.0), at(&i, 1.0, 1.0)), (0.0, 1.0));
        // A path, a dot, and the same path twice: no more than once.
        let b = of("brush;paint=2,0,1:3,3 9,3 9,9;paint=2,0,0.5:16,6");
        assert_eq!((at(&b, 6.0, 3.0), at(&b, 9.0, 7.0), at(&b, 6.0, 5.0), at(&b, 16.0, 6.0)), (1.0, 1.0, 0.0, 0.5));
        assert_eq!(b, of("brush;paint=2,0,1:3,3 9,3 9,9;paint=2,0,1:3,3 9,3 9,9;paint=2,0,0.5:16,6"));
        // Nor erased twice.
        let e = of("circle:10,6,6,4;erase=2,0,0.6:10,6;erase=2,0,0.6:10,6");
        assert_eq!(e, of("circle:10,6,6,4;erase=2,0,0.6:10,6"));
        assert!((at(&e, 10.0, 6.0) - 0.4).abs() < 1e-6);
        // Turned over, the exact opposite, where soft edges cross too.
        let z = Zone::parse("brush;paint=4,1,0.8:3,3 9,3;paint=4,1,1:6,1 6,9;erase=3,1,0.7:6,5").unwrap();
        let (v, o) = (z.weights(&place, whole(w, h)), z.turned_over().weights(&place, whole(w, h)));
        assert!(v.iter().zip(&o).all(|(a, b)| (a + b - 1.0).abs() < 1e-6));
        // Erased from a gradient, inverted or not.
        for (s, elsewhere) in [("gradient:0,20,0,30;erase=2,0,1:5,5", 1.0), ("gradient:0,-9,0,-8;invert;erase=2,0,1:5,5", 1.0)] {
            assert_eq!((at(&of(s), 5.0, 5.0), at(&of(s), 9.0, 5.0)), (0.0, elsewhere), "{s}");
        }
    }

    /// A part has the whole picture's weights, turned or not; reduced, a
    /// mask stays where it is.
    #[test]
    fn parts_and_sizes_agree() {
        let zones = [ALL, "gradient:3,2,9,14", "brush;paint=3,0.7,0.8:2,2 14,3 5,11"];
        let (w, h) = (330, 250);
        let scan = Place::of_scan((w, h), 400.0, (w, h));
        for place in [scan, scan.cut((w, h), (31, 17), 0.0), scan.cut((w, h), (31, 17), -12.5)] {
            for s in zones {
                let z = Zone::parse(s).unwrap();
                let (pw, ph) = (260, 200);
                let all = z.weights(&place, whole(pw, ph));
                for r in [Rect { x: 0, y: 0, width: 9, height: 40 }, Rect { x: 101, y: 45, width: 77, height: 70 }, Rect { x: 259, y: 199, width: 1, height: 1 }] {
                    assert!(z.weights(&place, r) == crate::crop::crop_plane(&all, pw, r), "{s} {r:?}");
                }
            }
        }
        for s in zones {
            let z = Zone::parse(s).unwrap();
            let full = z.weights(&scan, whole(w, h));
            let small = z.weights(&Place::of_scan((w, h), 400.0, (110, 83)), whole(110, 83));
            for (x, y) in [(20, 20), (55, 40), (90, 70), (40, 60)] {
                let (a, b) = (small[y * 110 + x], full[(y * 3 + 1) * w + x * 3 + 1]);
                assert!((a - b).abs() < 0.06, "{s} at {x},{y}: {a} {b}");
            }
        }
    }

    /// The place of a picture cut and turned is that of the pixels
    /// `cut_turned` takes.
    #[test]
    fn a_place_follows_the_cut() {
        let (w, h) = (160, 120);
        let scan = Place::of_scan((w, h), 254.0, (w, h));
        // Each pixel's value: its place.
        let xs: Vec<f32> = (0..w * h).map(|i| scan.at((i % w) as f64 + 0.5, 0.5).0 as f32).collect();
        let ys: Vec<f32> = (0..w * h).map(|i| scan.at(0.5, (i / w) as f64 + 0.5).1 as f32).collect();
        let r = Rect { x: 40, y: 30, width: 70, height: 50 };
        let tilt = Some(crate::perspective::Tilt { vertical: 12.0, horizontal: -8.0, focal: 27.0 });
        for warp in [0.0.into(), 7.0.into(), (-20.0).into(), Warp { degrees: 5.0, tilt, stretch: 15.0 }] {
            let degrees = warp;
            let [x, y] = &crate::perspective::cut(&[xs.clone(), ys.clone()], w, h, r, &warp)[..] else { unreachable!() };
            let place = scan.cut((w, h), (r.x, r.y), warp);
            for (px, py) in [(0, 0), (69, 0), (35, 25), (69, 49)] {
                let want = place.at(px as f64 + 0.5, py as f64 + 0.5);
                let i = py * r.width + px;
                assert!((x[i] as f64 - want.0).abs() < 1e-3 && (y[i] as f64 - want.1).abs() < 1e-3, "{degrees:?} {px},{py}: {},{} for {want:?}", x[i], y[i]);
                let back = place.pixel(want);
                assert!((back.0 - px as f64 - 0.5).abs() < 1e-6 && (back.1 - py as f64 - 0.5).abs() < 1e-6);
            }
        }
    }

    /// On a picture whose perspective was corrected, a mask covers what it did
    /// of the scan, whatever its shape.
    #[test]
    fn masks_stay_on_a_corrected_picture() {
        let (w, h) = (200, 150);
        let scan = Place::of_scan((w, h), 127.0, (w, h));
        let r = Rect { x: 30, y: 25, width: 130, height: 100 };
        for (vertical, horizontal) in [(18.0, -11.0), (0.0, 30.0)] {
            let warp = Warp { degrees: 4.0, tilt: Some(crate::perspective::Tilt { vertical, horizontal, focal: 27.0 }), stretch: 10.0 };
            let place = scan.cut((w, h), (r.x, r.y), warp);
            for s in ["gradient:12,8,25,20", "circle:20,15,9,5,30", "brush;paint=4,0.7,0.8:9,9 25,12 30,22", "circle:20,15,6,6;invert;erase=3,0.5,1:5,20 35,8", "brush;paint=3,1,1:23,14"] {
                let z = Zone::parse(s).unwrap();
                let got = z.weights(&place, Rect { x: 0, y: 0, ..r });
                let mut most = 0f32;
                for y in 0..r.height {
                    for x in 0..r.width {
                        // The weight of that one place, on a scan not tilted.
                        let at = place.at(x as f64 + 0.5, y as f64 + 0.5);
                        let one = Place { origin: at, dx: (1e-6, 0.0), dy: (0.0, 1e-6), ..Place::default() };
                        let want = z.weights(&one, Rect { x: 0, y: 0, width: 1, height: 1 })[0];
                        let v = got[y * r.width + x];
                        assert!((v - want).abs() < 2e-3, "{s} at {x},{y}: {v} for {want}");
                        most = most.max(v);
                    }
                }
                assert!(most > 0.5, "{s}: nothing");
                // A part, the same bits.
                let part = Rect { x: 21, y: 13, width: 60, height: 40 };
                assert!(z.weights(&place, part) == crate::crop::crop_plane(&got, r.width, part), "{s}");
            }
        }
        // A stroke behind the camera: nothing of it, and no panic.
        let place = Place { tilt: (0.02, 0.0), ..scan };
        let z = Zone::parse("brush;paint=4,0.7,0.8:49,9 60,12").unwrap();
        assert!(z.weights(&place, whole(w, h)).iter().all(|v| v.is_finite()));
    }

    /// The length of a pixel, corrected or not.
    #[test]
    fn a_pixel_s_length() {
        let scan = Place::of_scan((200, 100), 254.0, (200, 100));
        let p = scan.pixel_mm(50.0, 20.0);
        assert!((p.0 - 0.1).abs() < 1e-12 && (p.1 - 0.1).abs() < 1e-12);
        let warp = Warp { tilt: Some(crate::perspective::Tilt { vertical: 20.0, horizontal: 0.0, focal: 27.0 }), ..Warp::default() };
        let p = scan.cut((200, 100), (0, 0), warp);
        let (a, b, c) = (p.at(100.0, 30.0), p.at(100.5, 30.0), p.at(99.5, 30.0));
        assert!((p.pixel_mm(100.0, 30.0).0 - (b.0 - c.0).hypot(b.1 - c.1)).abs() < 1e-6);
        // Wider above, so shorter on the scan.
        assert!(p.pixel_mm(100.0, 10.0).0 < p.pixel_mm(100.0, 90.0).0 && a.0 > 0.0);
    }

    fn picture(channels: usize, w: usize, h: usize) -> Vec<Vec<f32>> {
        (0..channels).map(|c| (0..w * h).map(|i| 0.02 + ((i * 37 + c * 11) % 101) as f32 / 120.0).collect()).collect()
    }

    /// Every level of instructions gives the same bits.
    #[test]
    fn every_level_masks_the_same() {
        let (w, h) = (143, 90);
        let scan = Place::of_scan((w, h), 150.0, (w, h));
        let tilt = Some(crate::perspective::Tilt { vertical: 10.0, horizontal: 6.0, focal: 27.0 });
        for warp in [4.0.into(), Warp { degrees: 4.0, tilt, stretch: 0.0 }] {
            levels_agree(w, h, scan.cut((w, h), (3, 2), warp));
        }
    }

    fn levels_agree(w: usize, h: usize, place: Place) {
        let zones: Vec<Zone> = [ALL, "gradient:3,2,9,14;exposure=1.3;clarity=0.5", "brush;paint=3,0.7,0.8:2,2 14,3 5,11;contrast=0.5;saturation=-0.5"].iter().map(|s| Zone { off: false, ..Zone::parse(s).unwrap() }).collect();
        for channels in [1, 3] {
            let map = crate::tone::clarity_map_until(&picture(1, w, h)[0], w, h, 0.18, Stop::NEVER).unwrap();
            let run = |level| {
                let mut p = picture(channels, w, h);
                apply_at(level, &mut p, w, &place, &zones.iter().map(Laid::from).collect::<Vec<_>>(), map.as_ref(), 0.18, Stop::NEVER).unwrap();
                p
            };
            let want = run(Level::SCALAR);
            assert_ne!(want, picture(channels, w, h));
            for level in simd::available() {
                assert!(run(level) == want, "{level}, {channels} channels");
            }
        }
    }

    /// The roots, logarithms and saturation of the vectorized loops against
    /// the system's.
    #[test]
    fn the_quick_functions_are_close() {
        for i in -260..200 {
            let v = 2f32.powf(i as f32 / 10.0) * 1.01;
            assert!((log2(v) - v.log2()).abs() <= 2e-6 * v.log2().abs().max(1.0), "log2 {v}");
            for v in [v, -v] {
                assert!((cbrt(v) / v.cbrt() - 1.0).abs() < 1e-6, "cbrt {v}");
            }
        }
        assert_eq!(cbrt(0.0), 0.0);
        let colors = [[0.5, 0.3, 0.1], [0.0, 0.0, 0.0], [1.4, 0.01, 0.6], [0.2, 0.2, 0.2], [-0.1, 0.02, 0.0], [1e-5, 3e-5, 2e-5], [0.0, 0.0, 0.9]];
        for s in [-1.0, -0.4, 0.0, 0.3, 1.0, 2.0] {
            let [mut r, mut g, mut b] = [0, 1, 2].map(|c| colors.map(|v| v[c]));
            saturate_row(simd::level(), &mut r, &mut g, &mut b, &[s; 7]);
            for (i, &v) in colors.iter().enumerate() {
                let want = if s == 0.0 { v } else { crate::tone::saturate(v, f32::min(s, 1.0), 0.0) };
                for (got, want) in [r[i], g[i], b[i]].into_iter().zip(want) {
                    assert!((got - want).abs() <= 1e-5, "{v:?} by {s}: {got}, not {want}");
                }
            }
        }
    }

    /// A row says which columns it reaches: nothing is left outside, and the
    /// strokes weigh what every pixel's distance to them says.
    #[test]
    fn a_row_reaches_what_it_says() {
        let (w, h) = (160, 110);
        let place = Place::of_scan((w, h), 127.0, (w, h)).cut((w, h), (4, 3), 7.0);
        let texts = [
            "gradient:12,4,20,9",
            "circle:14,9,6,2,35;feather=0.4",
            "circle:14,9,6,2,35;invert",
            "circle:-30,-30,2,2",
            "brush;paint=3,0.6,1:4,3 25,8 6,17",
            "brush;paint=1,0,0.7:2,10 30,10;erase=4,0.5,1:15,2 15,20",
            "brush;paint=2,0.3,1:9,9",
        ];
        for text in texts {
            let zone = Zone::parse(text).unwrap();
            let d = Drawn::new((&zone).into(), &place);
            let near = d.near(0, h);
            for y in 0..h {
                let (mut out, mut d2) = (vec![9.0; w], vec![0.0; w]);
                let (l, r) = d.row(simd::level(), &near, 0, y, &mut out, &mut d2);
                for (x, &v) in out.iter().enumerate() {
                    assert!((l..r).contains(&x) || v == 0.0, "{text}: {v} at {x}, {y}, out of {l}..{r}");
                    if !matches!(zone.shape, Shape::Brush) {
                        continue;
                    }
                    let at = place.at(x as f64 + 0.5, y as f64 + 0.5);
                    let want = zone.strokes.iter().fold(0f32, |o, s| {
                        let ends = if s.points.len() == 1 { vec![(s.points[0], s.points[0])] } else { s.points.windows(2).map(|p| (p[0], p[1])).collect() };
                        let far = ends.iter().map(|(a, b)| {
                            let (way, u) = ((b.0 - a.0, b.1 - a.1), (at.0 - a.0, at.1 - a.1));
                            let len2 = way.0 * way.0 + way.1 * way.1;
                            let t = if len2 > 0.0 { ((u.0 * way.0 + u.1 * way.1) / len2).clamp(0.0, 1.0) } else { 0.0 };
                            (u.0 - t * way.0).hypot(u.1 - t * way.1)
                        });
                        let far = (far.fold(f64::INFINITY, f64::min) as f32).powi(2);
                        let mut one = [o];
                        stroke_row(Level::SCALAR, &mut one, &[far], (s.size / 2.0) as f32, s.feather.max(MIN_FEATHER) as f32, s.opacity, s.erase);
                        one[0]
                    });
                    assert!((v - want).abs() < 2e-3, "{text}: {v} at {x}, {y}, not {want}");
                }
                // A part of the row has the same weights.
                let (mut part, mut d2) = (vec![9.0; 50], vec![0.0; 50]);
                d.row(simd::level(), &near, 61, y, &mut part, &mut d2);
                assert_eq!(part, out[61..111], "{text}, row {y}");
            }
        }
    }

    /// The weights that follow the edges, brought to the picture's size as
    /// [`crate::tone::place`] says, whatever the part and the level.
    #[test]
    fn a_followed_row_is_between_its_samples() {
        for by in [1, 2, 3, 8] {
            let (w, h) = (23, 5);
            let weights: Vec<f32> = (0..w * h).map(|i| if i % w < 6 || i % w > 17 { 0.0 } else { (i * 7 % 11) as f32 / 11.0 }).collect();
            let fit = Fit { weights, w, h, by, place: Place::of_scan((w, h), 100.0, (w, h)) };
            let (pw, ph) = (w * by - by / 2, h * by);
            for y in 0..ph {
                let (a, b, t) = crate::tone::place(y, h, by);
                let line = |i: usize| fit.weights[a * w + i] + t * (fit.weights[b * w + i] - fit.weights[a * w + i]);
                let want: Vec<f32> = (0..pw).map(|x| crate::tone::place(x, w, by)).map(|(l, r, s)| line(l) + s * (line(r) - line(l))).collect();
                for level in simd::available() {
                    for x0 in [0, 1, pw / 3, pw / 2] {
                        let mut out = vec![9.0; pw - x0];
                        let (l, r) = fit.row(level, x0, y, &mut out);
                        assert_eq!(out, want[x0..], "{level}, by {by}, row {y} from {x0}");
                        assert!(out.iter().enumerate().all(|(x, v)| (l..r).contains(&x) || *v == 0.0));
                    }
                }
            }
        }
    }

    #[test]
    fn the_settings_do_what_they_say() {
        let (w, h) = (60, 40);
        let place = Place::of_scan((w, h), 25.4, (w, h));
        let on = |channels: usize, zones: &[&str]| {
            let zones: Vec<Zone> = zones.iter().map(|s| Zone::parse(s).unwrap()).collect();
            let mut p = picture(channels, w, h);
            let map = crate::tone::clarity_map_until(&p[0], w, h, 0.18, Stop::NEVER).unwrap();
            apply_until(&mut p, w, &place, &zones.iter().map(Laid::from).collect::<Vec<_>>(), map.as_ref(), 0.18, Stop::NEVER).unwrap();
            p
        };
        let (inside, outside) = (20 * w + 30, 2 * w + 2);
        let zone = |set: &str| format!("circle:30,20,10,10;feather=0.2;{set}");
        for channels in [1, 3] {
            let was = picture(channels, w, h);
            let burnt = on(channels, &[&zone("exposure=-1")]);
            for c in 0..channels {
                assert!((burnt[c][inside] / was[c][inside] - 0.5).abs() < 1e-5);
                assert_eq!(burnt[c][outside], was[c][outside], "outside, to the last bit");
            }
            // Two masks add up, in stops; the amount is a share of them.
            let twice = on(channels, &[&zone("exposure=-1"), &zone("exposure=-2;amount=0.5")]);
            assert!((twice[0][inside] / was[0][inside] - 0.25).abs() < 1e-5);
            // Nothing from a mask off, without amount or settings.
            assert_eq!(on(channels, &[&zone("exposure=-1;off"), &zone("exposure=1;amount=0"), &zone("")]), was);
            // Many masks: held, never infinite.
            let most = on(channels, &[&zone("exposure=3")[..]; 32]);
            assert!((most[0][inside] / was[0][inside] - 64.0).abs() < 1e-2);
        }
        // Gray has no color to change.
        assert_eq!(on(1, &[&zone("saturation=1;balance=1,0,0")]), picture(1, w, h));
        let (was, gray) = (picture(3, w, h), on(3, &[&zone("saturation=-1")]));
        let pixel = |p: &[Vec<f32>], i: usize| [p[0][i], p[1][i], p[2][i]];
        let [r, g, b] = pixel(&gray, inside);
        assert!((r - g).abs() < 1e-3 && (g - b).abs() < 1e-3);
        assert!((luminance([r, g, b]) - luminance(pixel(&was, inside))).abs() < 1e-4);
        let warm = on(3, &[&zone("balance=0.5,0,-0.5")]);
        assert!(warm[0][inside] > was[0][inside] && warm[1][inside] == was[1][inside] && warm[2][inside] < was[2][inside]);
        // More contrast: what is under middle gray darker, over it lighter.
        let hard = on(1, &[&zone("contrast=1")]);
        for i in (0..w * h).filter(|i| hard[0][*i] != was[0][*i]) {
            assert_eq!(hard[0][i] > was[0][i], was[0][i] > 0.18);
        }
    }

    /// Following the edges, a mask drawn over a limit of the picture stops
    /// there; far from it nothing changes; a part, a preview and the screen
    /// have the whole's weights.
    #[test]
    fn a_mask_follows_the_edges() {
        // 36 x 24 mm: dense left of a slanted limit, clear right of it, with grain.
        let of = |w: usize, h: usize| {
            let place = Place::of_scan((w, h), w as f64 * 25.4 / 36.0, (w, h));
            let p: Vec<f32> = (0..w * h).map(|i| {
                let (x, y) = place.at((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
                (if x < 15.0 + 0.2 * y { 0.05 } else { 0.4 }) * (1.0 + 0.1 * (((i * 7919) % 97) as f32 / 48.0 - 1.0))
            }).collect();
            (place, p)
        };
        // Brushed along the limit, a millimetre over it.
        let z = Zone::parse("brush;follow;paint=7,0.3,1:12.6,1 17,23").unwrap();
        let (w, h) = (3600, 2400);
        let (place, p) = of(w, h);
        let fit = Fit::until(&z, std::slice::from_ref(&p), w, h, &place, 36.0, &|t| t[0], Stop::NEVER).unwrap();
        let laid = Laid { zone: &z, fit: Some(&fit) };
        let all = laid.weights(&place, whole(w, h));
        let drawn = z.weights(&place, whole(w, h));
        let at = |v: &[f32], x: f64, y: f64| v[(y * 100.0) as usize * w + (x * 100.0) as usize];
        // The limit is at 17.4 mm in the middle.
        assert!(at(&drawn, 17.1, 12.0) > 0.4 && at(&drawn, 17.7, 12.0) > 0.1, "{} {}", at(&drawn, 17.1, 12.0), at(&drawn, 17.7, 12.0));
        let step = |v: &[f32]| at(v, 17.2, 12.0) - at(v, 17.6, 12.0);
        assert!(step(&all) > 1.8 * step(&drawn), "{} then {}", step(&drawn), step(&all));
        assert_eq!((at(&all, 30.0, 12.0), at(&all, 3.0, 12.0)), (0.0, 0.0));
        assert!(at(&all, 14.5, 12.0) > 0.95);
        let r = Rect { x: 1501, y: 803, width: 333, height: 71 };
        assert!(laid.weights(&place, r) == crate::crop::crop_plane(&all, w, r));
        // A preview's.
        let (sw, sh) = (900, 600);
        let (sp, small) = of(sw, sh);
        let preview = Fit::until(&z, &[small], sw, sh, &sp, 36.0, &|t| t[0], Stop::NEVER).unwrap();
        let got = Laid { zone: &z, fit: Some(&preview) }.weights(&sp, whole(sw, sh));
        let off = (0..sw * sh).map(|i| (got[i] - all[(i / sw * 4 + 2) * w + i % sw * 4 + 2]).abs()).collect::<Vec<_>>();
        assert!(off.iter().sum::<f32>() / (off.len() as f32) < 0.005 && crate::filter::percentile(&off, 0.99) < 0.12, "{} {}", off.iter().sum::<f32>() / off.len() as f32, crate::filter::percentile(&off, 0.99));
        // Cut to a part of the film, the mask is the same there.
        let cut = Rect { x: 1000, y: 300, width: 1500, height: 1700 };
        let fit = Fit::until(&z, &[crate::crop::crop_plane(&p, w, cut)], 1500, 1700, &place.cut((w, h), (1000, 300), 0.0), 36.0, &|t| t[0], Stop::NEVER).unwrap();
        let inner = Rect { x: 200, y: 200, width: 1100, height: 1300 };
        let got_cut = Laid { zone: &z, fit: Some(&fit) }.weights(&place, inner);
        let want = crate::crop::crop_plane(&all, w, Rect { x: 1200, y: 500, width: 1100, height: 1300 });
        let most = got_cut.iter().zip(&want).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(most < 0.03, "{most}");
        // On the screen, turned half around.
        let turned = Place { origin: sp.at(sw as f64, sh as f64), dx: (-sp.dx.0, 0.0), dy: (0.0, -sp.dy.1), ..sp };
        let seen = preview.seen(&turned, sw, sh);
        assert!(seen.iter().rev().zip(&got).all(|(a, b)| (a - b).abs() < 1e-4));
    }

    /// Kept to the light tones, a mask leaves the dark ones alone, grain or
    /// not; its softness is a slope; a preview's is the same.
    #[test]
    fn a_mask_keeps_to_its_tones() {
        let tones = |s: &str| Zone::parse(&format!("brush;invert;tones={s}")).unwrap();
        let t = tones("0.5,0.8,0.2").tones;
        for (v, want) in [(0.0, 0.0), (0.3, 0.0), (0.5, 1.0), (0.7, 1.0), (0.8, 1.0), (1.0, 0.0)] {
            assert!((t.weight(v) - want).abs() < 1e-6, "{v}");
        }
        assert!((t.weight(0.4) - 0.5).abs() < 1e-5 && (t.weight(0.9) - 0.5).abs() < 1e-5);
        // From no limit to a slight one, nothing jumps.
        assert!(tones("0.01,1").tones.weight(0.0) > 0.98 && !tones("0,1,0.7").fitted());
        // Dark left, light right, a grain of 10 %.
        let of = |w: usize, h: usize| {
            let p: Vec<f32> = (0..w * h).map(|i| (if i % w < w / 2 { 0.3 } else { 0.7 }) * (1.0 + 0.1 * (((i * 7919) % 97) as f32 / 48.0 - 1.0))).collect();
            (Place::of_scan((w, h), w as f64 * 25.4 / 36.0, (w, h)), p)
        };
        let z = tones("0.6,1,0.2");
        for (w, h) in [(1800, 1200), (900, 600)] {
            let (place, p) = of(w, h);
            let fit = Fit::until(&z, std::slice::from_ref(&p), w, h, &place, 36.0, &|t| t[0], Stop::NEVER).unwrap();
            let all = Laid { zone: &z, fit: Some(&fit) }.weights(&place, whole(w, h));
            let (row, far) = (&all[h / 2 * w..][..w], w / 50);
            assert!(row[..w / 2 - far].iter().all(|v| *v < 0.01), "{w}");
            assert!(row[w / 2 + far..].iter().all(|v| *v > 0.99), "{w}");
        }
        // With no limit and no edge followed, the weights drawn.
        let (place, p) = of(300, 200);
        let z = Zone::parse("circle:18,12,9,6").unwrap();
        let fit = Fit::until(&z, &[p], 300, 200, &place, 36.0, &|t| t[0], Stop::NEVER).unwrap();
        assert!(Laid { zone: &z, fit: Some(&fit) }.weights(&place, whole(300, 200)) == z.weights(&place, whole(300, 200)));
    }

    /// Turned a quarter and mirrored, a mask covers what it covered.
    #[test]
    fn a_mask_carried() {
        let place = Place::of_scan((200, 200), 254.0, (200, 200));
        for s in ["circle:8,6,5,2,30;feather=0.4", "gradient:3,4,9,12", "brush;paint=2,0.5,1:2,3 12,5 9,15"] {
            let z = Zone::parse(s).unwrap();
            let was = z.weights(&place, whole(200, 200));
            // (x, y) to (20 - y, x), then mirrored too.
            for (mirror, there) in [(false, z.carried(|p| (20.0 - p.1, p.0))), (true, z.carried(|p| (p.1, p.0)))] {
                let now = there.weights(&place, whole(200, 200));
                for (i, was) in was.iter().enumerate() {
                    let (x, y) = (i % 200, i / 200);
                    let to = x * 200 + if mirror { y } else { 199 - y };
                    assert!((was - now[to]).abs() < 1e-3, "{s} at {x},{y}");
                }
            }
        }
        // Not carried, the same text.
        let z = Zone::parse("circle:8,6,5,2,30").unwrap();
        assert_eq!(z.carried(|p| p).text(), z.text());
    }

    /// The grain and the sharpening of the masks, over the frame's.
    #[test]
    fn strengths_add_up() {
        let (w, h) = (60, 40);
        let place = Place::of_scan((w, h), 25.4, (w, h));
        let zones = [Zone::parse("circle:30,20,10,10;feather=0.2;grain=0.6;amount=0.5").unwrap(), Zone::parse("circle:30,20,10,10;feather=0.2;grain=-0.1;sharpen=1").unwrap()];
        let laid: Vec<Laid> = zones.iter().map(Laid::from).collect();
        let v = strengths(&laid, &place, whole(w, h), 0.2, |z| z.grain);
        assert!((v[20 * w + 30] - 0.4).abs() < 1e-6 && v[2 * w + 2] == 0.2);
        assert!((strongest(&laid, 0.2, |z| z.grain) - 0.5).abs() < 1e-6);
        assert!(zones[1].acts(false) && !zones[1].tone().acts(true) && zones[1].detail().acts(false));
    }

    /// Clarity brings a texture out as `--clarity` does, and smooths it
    /// below 0.
    #[test]
    fn clarity_both_ways() {
        let (w, h) = (400, 300);
        let place = Place::of_scan((w, h), 254.0, (w, h));
        // A texture of ± 10 %, 16 pixels wide.
        let p: Vec<f32> = (0..w * h).map(|i| 0.3 * (1.0 + 0.1 * ((i % w) as f32 * std::f32::consts::TAU / 16.0).sin())).collect();
        let map = crate::tone::clarity_map_until(&p, w, h, 0.18, Stop::NEVER).unwrap();
        let spread = |clarity: f32| {
            let mut z = Zone::parse("circle:20,15,8,8").unwrap();
            z.clarity = clarity;
            let mut q = [p.clone()];
            apply_until(&mut q, w, &place, &[(&z).into()], map.as_ref(), 0.18, Stop::NEVER).unwrap();
            let row = &q[0][150 * w + 184..150 * w + 216];
            row.iter().copied().fold(0.0, f32::max) - row.iter().copied().fold(1.0, f32::min)
        };
        let (soft, was, clear) = (spread(-1.0), spread(0.0), spread(1.0));
        assert!(soft < 0.7 * was && clear > 1.3 * was, "{soft} {was} {clear}");
        let whole = crate::tone::clarity_gain(&p, w, h, 0.18, 1.0);
        let mut q = [p.clone()];
        apply_until(&mut q, w, &place, &[(&Zone { clarity: 1.0, ..Zone::parse("brush;invert").unwrap() }).into()], map.as_ref(), 0.18, Stop::NEVER).unwrap();
        assert!(q[0].iter().zip(p.iter().zip(&whole)).all(|(a, (v, g))| (a / (v * g) - 1.0).abs() < 1e-4));
    }

    /// `cargo test --release -p plenka-filmscan zones_speed -- --ignored --nocapture`:
    /// a large scan with a mask of each kind, then many strokes.
    #[test]
    #[ignore]
    fn zones_speed() {
        let (w, h) = (9000, 6000);
        let place = Place::of_scan((w, h), 6400.0, (w, h));
        let mut many = Zone::parse("brush;exposure=-0.5").unwrap();
        for i in 0..200 {
            let points = (0..40).map(|k| (k as f64 * 0.9, i as f64 * 0.12 + (k as f64 * 0.7).sin())).collect();
            many.strokes.push(Stroke { erase: i % 5 == 0, size: 1.5, feather: 0.5, opacity: 1.0, points });
        }
        let gradient = Zone::parse("gradient:3,2,3,14;exposure=-0.8").unwrap();
        let all = Zone { off: false, ..Zone::parse(ALL).unwrap() };
        for (name, z) in [("gradient", &gradient), ("everything", &all), ("200 strokes", &many)] {
            let mut p = picture(3, w, h);
            let t = std::time::Instant::now();
            apply_until(&mut p, w, &place, &[z.into()], None, 0.18, Stop::NEVER).unwrap();
            println!("{name}: {} ms", t.elapsed().as_millis());
        }
    }
}
