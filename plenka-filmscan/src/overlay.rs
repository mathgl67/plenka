// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A mark laid over a finished positive: a signature, a logo, a watermark.
//!
//! A [`Mark`] is a mask, with colors of its own or drawn in one ink. A
//! [`Stamp`] places it on a picture of a given size: against an edge or a
//! corner, turned, with a soft shadow, or repeated over the whole picture.
//! It is blended on the encoded values, as image editors do, either into
//! the picture's planes ([`Stamp::draw`]) or as a layer for the screen
//! ([`Stamp::layer`]), by the same computation.
//!
//! The options (nine places, margins relative to the short edge, a shadow
//! falling down and to the right) follow LightCraft's export watermark
//! (MIT/Apache-2.0); the code is plenka's.

use crate::color::Space;
use rayon::prelude::*;

/// The shadow's strength under a fully opaque mark.
const SHADOW: f32 = 0.45;

/// A mean level (encoded) above which a picture is light: dark ink on it.
const LIGHT: f32 = 0.55;

/// The inks of an automatic color: on a dark picture, on a light one.
const INKS: [[u8; 3]; 2] = [[255; 3], [24; 3]];

/// The ink that shows on a ground of this level (encoded): white, or dark
/// on a light one.
pub fn ink_on(level: f32) -> [u8; 3] {
    INKS[usize::from(level > LIGHT)]
}

/// What is laid over the picture.
#[derive(Clone, Debug)]
pub struct Mark {
    pub width: usize,
    pub height: usize,
    /// How much each pixel covers, 0..1.
    pub alpha: Vec<f32>,
    /// Its own colors: sRGB, encoded, multiplied by `alpha`; none: drawn
    /// in one ink.
    pub color: Option<[Vec<f32>; 3]>,
}

impl Mark {
    /// The mark resampled to `w` x `h`.
    pub fn resized(&self, w: usize, h: usize) -> Mark {
        let to = |p: &Vec<f32>| scaled(p, self.width, self.height, w, h);
        Mark { width: w, height: h, alpha: to(&self.alpha), color: self.color.as_ref().map(|c| [to(&c[0]), to(&c[1]), to(&c[2])]) }
    }

    /// The mark with `pad` empty pixels all around.
    fn padded(&self, pad: usize) -> Mark {
        let (w, h) = (self.width + 2 * pad, self.height + 2 * pad);
        let to = |p: &Vec<f32>| {
            let mut out = vec![0.0; w * h];
            for (y, row) in p.chunks_exact(self.width.max(1)).enumerate() {
                out[(y + pad) * w + pad..][..self.width].copy_from_slice(row);
            }
            out
        };
        Mark { width: w, height: h, alpha: to(&self.alpha), color: self.color.as_ref().map(|c| [to(&c[0]), to(&c[1]), to(&c[2])]) }
    }
}

/// `plane` (`w` x `h`) at `nw` x `nh`: averaged when smaller, linear
/// between pixels when larger.
fn scaled(plane: &[f32], w: usize, h: usize, nw: usize, nh: usize) -> Vec<f32> {
    let weights = |n: usize, new: usize| -> Vec<Vec<(usize, f32)>> {
        let ratio = n as f32 / new as f32;
        let reach = ratio.max(1.0);
        (0..new)
            .map(|i| {
                let c = (i as f32 + 0.5) * ratio - 0.5;
                let (a, b) = ((c - reach).ceil().max(0.0) as usize, ((c + reach).floor().max(0.0) as usize).min(n - 1));
                let mut row: Vec<(usize, f32)> = (a..=b).map(|j| (j, 1.0 - (j as f32 - c).abs() / reach)).filter(|x| x.1 > 0.0).collect();
                let sum: f32 = row.iter().map(|x| x.1).sum();
                row.iter_mut().for_each(|x| x.1 /= sum);
                row
            })
            .collect()
    };
    if (w, h) == (nw, nh) || w * h * nw * nh == 0 {
        return if (w, h) == (nw, nh) { plane.to_vec() } else { vec![0.0; nw * nh] };
    }
    let (across, down) = (weights(w, nw), weights(h, nh));
    let mut wide = vec![0.0; nw * h];
    wide.par_chunks_mut(nw).zip(plane.par_chunks(w)).for_each(|(out, row)| {
        out.iter_mut().zip(&across).for_each(|(o, t)| *o = t.iter().map(|&(j, k)| row[j] * k).sum());
    });
    let mut out = vec![0.0; nw * nh];
    out.par_chunks_mut(nw).zip(&down).for_each(|(out, t)| {
        for &(j, k) in t {
            out.iter_mut().zip(&wide[j * nw..]).for_each(|(o, v)| *o += v * k);
        }
    });
    out
}

/// Where a mark goes on a picture; lengths in the picture's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Across and down: -1 against the left or top edge, 0 centered, 1
    /// against the right or bottom edge.
    pub anchor: (i8, i8),
    /// From those edges (unused where it is centered).
    pub margin: (f32, f32),
    /// Degrees, clockwise.
    pub angle: f32,
    /// 0..1.
    pub opacity: f32,
    /// How far down and to the right the shadow falls; none: no shadow.
    pub shadow: Option<f32>,
    /// Repeated over the whole picture, this far apart; the anchor and
    /// margins are then unused.
    pub tile: Option<f32>,
}

/// The size of the upright box around a `w` x `h` one turned by `angle`.
fn turned_box(w: f32, h: f32, angle: f32) -> (f32, f32) {
    let (s, c) = angle.to_radians().sin_cos();
    (w * c.abs() + h * s.abs(), w * s.abs() + h * c.abs())
}

impl Place {
    /// By how much a `w` x `h` mark must be reduced (1 at most) to stay
    /// inside a `pw` x `ph` picture.
    pub fn fit(&self, (w, h): (f32, f32), (pw, ph): (usize, usize)) -> f32 {
        if self.tile.is_some() || w <= 0.0 || h <= 0.0 {
            return 1.0;
        }
        let (bw, bh) = turned_box(w, h, self.angle);
        let room = |size: usize, side: i8, margin: f32| (size as f32 - if side == 0 { 0.0 } else { margin }).max(1.0);
        (room(pw, self.anchor.0, self.margin.0) / bw).min(room(ph, self.anchor.1, self.margin.1) / bh).min(1.0)
    }
}

/// A mark placed on a picture of one size.
pub struct Stamp {
    size: (usize, usize),
    mark: Mark,
    /// The shadow's mask, of the mark's size, and how far it falls.
    shadow: Option<(Vec<f32>, f32)>,
    /// The mark's center on the picture.
    center: (f32, f32),
    sin: f32,
    cos: f32,
    opacity: f32,
    /// The repeated mark's cell.
    cell: Option<(f32, f32)>,
    /// The part of the picture it touches: left, top, right, bottom.
    bounds: [usize; 4],
}

impl Stamp {
    /// `mark` placed by `place` on a picture of `size`.
    pub fn new(mark: &Mark, place: &Place, size: (usize, usize)) -> Stamp {
        let (sin, cos) = place.angle.to_radians().sin_cos();
        let fall = place.shadow.unwrap_or(0.0).max(0.0);
        let pad = if place.shadow.is_some() { (fall * 2.0).ceil() as usize + 1 } else { 1 };
        let (mw, mh) = (mark.width as f32, mark.height as f32);
        let (bw, bh) = turned_box(mw, mh, place.angle);
        // On whole pixels: a mark not turned keeps its own.
        let at = |size: usize, side: i8, margin: f32, b: f32| {
            let left = match side {
                -1 => margin,
                0 => (size as f32 - b) / 2.0,
                _ => size as f32 - margin - b,
            };
            left.round() + b / 2.0
        };
        let (w, h) = size;
        let (center, cell) = match place.tile {
            Some(gap) => {
                let gap = gap.max(2.0 * pad as f32);
                ((w as f32 / 2.0, h as f32 / 2.0), Some((mw + gap, mh + gap)))
            }
            None => ((at(w, place.anchor.0, place.margin.0, bw), at(h, place.anchor.1, place.margin.1, bh)), None),
        };
        let padded = mark.padded(pad);
        let shadow = place.shadow.map(|_| {
            let r = (fall / 2.0).round() as usize;
            (soft(&soft(&padded.alpha, padded.width, padded.height, r), padded.width, padded.height, r), fall)
        });
        let bounds = if cell.is_some() {
            [0, 0, w, h]
        } else {
            let (pw, ph) = turned_box(padded.width as f32, padded.height as f32, place.angle);
            let side = |c: f32, b: f32, max: usize| [(c - b / 2.0).floor().clamp(0.0, max as f32) as usize, (c + b / 2.0 + fall).ceil().clamp(0.0, max as f32) as usize];
            let ([l, r], [t, b]) = (side(center.0, pw, w), side(center.1, ph, h));
            [l, t, r, b]
        };
        Stamp { size, mark: padded, shadow, center, sin, cos, opacity: place.opacity.clamp(0.0, 1.0), cell, bounds }
    }

    /// The part of the picture it touches: left, top, right, bottom.
    pub fn bounds(&self) -> [usize; 4] {
        self.bounds
    }

    /// The place on the mark of the picture's point (`x`, `y`), in the
    /// mark's pixels.
    fn on_mark(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = (x - self.center.0, y - self.center.1);
        let (mut u, mut v) = (self.cos * dx + self.sin * dy, self.cos * dy - self.sin * dx);
        if let Some((cw, ch)) = self.cell {
            let row = (v / ch).round();
            v -= row * ch;
            // Every other row half a cell along: no columns.
            u += (row.rem_euclid(2.0)) * cw / 2.0;
            u -= (u / cw).round() * cw;
        }
        (u + self.mark.width as f32 / 2.0 - 0.5, v + self.mark.height as f32 / 2.0 - 0.5)
    }

    /// `plane` of the mark at (`u`, `v`), linear between its pixels.
    fn sample(&self, plane: &[f32], (u, v): (f32, f32)) -> f32 {
        let (w, h) = (self.mark.width, self.mark.height);
        let (x, y) = (u.floor(), v.floor());
        if x < -1.0 || y < -1.0 || x >= w as f32 || y >= h as f32 {
            return 0.0;
        }
        let at = |x: f32, y: f32| if x < 0.0 || y < 0.0 || x >= w as f32 || y >= h as f32 { 0.0 } else { plane[y as usize * w + x as usize] };
        let (fx, fy) = (u - x, v - y);
        let top = at(x, y) + (at(x + 1.0, y) - at(x, y)) * fx;
        let bottom = at(x, y + 1.0) + (at(x + 1.0, y + 1.0) - at(x, y + 1.0)) * fx;
        top + (bottom - top) * fy
    }

    /// How much the mark, then its shadow, covers the pixel (`x`, `y`).
    fn cover(&self, x: usize, y: usize) -> (f32, f32) {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let a = self.sample(&self.mark.alpha, self.on_mark(x, y)) * self.opacity;
        let s = self.shadow.as_ref().map_or(0.0, |(mask, fall)| self.sample(mask, self.on_mark(x - fall, y - fall)) * SHADOW * self.opacity);
        (a, s)
    }

    /// The ink that shows on the picture `planes` (encoded, gray or color;
    /// of the stamp's size): white, or dark where it is light under the
    /// mark.
    pub fn ink_for(&self, planes: &[Vec<f32>]) -> [u8; 3] {
        let [l, t, r, b] = self.bounds;
        let step = ((r - l).max(b - t) / 256).max(1);
        let (mut sum, mut weight) = (0.0f64, 0.0f64);
        for y in (t..b).step_by(step) {
            for x in (l..r).step_by(step) {
                let a = self.cover(x, y).0 as f64;
                if a > 0.0 {
                    let i = y * self.size.0 + x;
                    let v = match planes {
                        [r, g, b] => 0.2126 * r[i] + 0.7152 * g[i] + 0.0722 * b[i],
                        _ => planes[0][i],
                    };
                    sum += v as f64 * a;
                    weight += a;
                }
            }
        }
        ink_on(if weight > 0.0 { (sum / weight) as f32 } else { 0.0 })
    }

    /// The shadow's level: dark, or a light glow around a dark ink.
    fn shade(&self, ink: [u8; 3]) -> f32 {
        let [r, g, b] = ink.map(|v| v as f32 / 255.0);
        if self.mark.color.is_none() && 0.2126 * r + 0.7152 * g + 0.0722 * b < 0.4 { 1.0 } else { 0.0 }
    }

    /// Draw it into the picture `planes` (encoded in `space`; one gray
    /// plane: the sRGB curve), in `ink` (sRGB) unless it has colors.
    pub fn draw(&self, planes: &mut [Vec<f32>], space: Space, ink: [u8; 3]) {
        let gray = planes.len() == 1;
        let shade = self.shade(ink);
        let ink = to_space(ink.map(|v| v as f32 / 255.0), space, gray);
        // The mark's own colors, in the picture's space.
        let own: Option<Vec<[f32; 3]>> = self.mark.color.as_ref().map(|c| {
            self.mark
                .alpha
                .par_iter()
                .enumerate()
                .map(|(i, &a)| if a <= 0.0 { [0.0; 3] } else { to_space([0, 1, 2].map(|k| c[k][i] / a), space, gray).map(|v| v * a) })
                .collect()
        });
        let [l, t, r, b] = self.bounds;
        if l >= r || t >= b {
            return;
        }
        let w = self.size.0;
        planes.par_iter_mut().enumerate().for_each(|(k, plane)| {
            let own: Option<Vec<f32>> = own.as_ref().map(|o| o.iter().map(|p| p[k]).collect());
            plane[t * w..b * w].par_chunks_mut(w).enumerate().for_each(|(j, row)| {
                for (i, p) in row[l..r].iter_mut().enumerate() {
                    let (x, y) = (l + i, t + j);
                    let (a, s) = self.cover(x, y);
                    if a <= 0.0 && s <= 0.0 {
                        continue;
                    }
                    let color = match &own {
                        Some(o) => self.sample(o, self.on_mark(x as f32 + 0.5, y as f32 + 0.5)) * self.opacity,
                        None => ink[k] * a,
                    };
                    let under = *p + (shade - *p) * s;
                    *p = under * (1.0 - a) + color;
                }
            });
        });
    }

    /// It alone, for the screen: the pixels of [`Stamp::bounds`], sRGB
    /// multiplied by their alpha.
    pub fn layer(&self, ink: [u8; 3]) -> Vec<[u8; 4]> {
        let [l, t, r, b] = self.bounds;
        if l >= r || t >= b {
            return Vec::new();
        }
        let shade = self.shade(ink);
        let ink = ink.map(|v| v as f32 / 255.0);
        let mut out = vec![[0u8; 4]; (r - l) * (b - t)];
        out.par_chunks_mut(r - l).enumerate().for_each(|(j, row)| {
            for (i, p) in row.iter_mut().enumerate() {
                let (x, y) = (l + i, t + j);
                let (a, s) = self.cover(x, y);
                let color = |k: usize| match &self.mark.color {
                    Some(c) => self.sample(&c[k], self.on_mark(x as f32 + 0.5, y as f32 + 0.5)) * self.opacity,
                    None => ink[k] * a,
                };
                let under = shade * s * (1.0 - a);
                let v = [under + color(0), under + color(1), under + color(2), 1.0 - (1.0 - a) * (1.0 - s)];
                *p = v.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        });
        out
    }
}

/// An sRGB color (encoded) as the picture has it: encoded in `space`, or
/// its luminance on the sRGB curve in the first value, `gray`.
pub(crate) fn to_space(c: [f32; 3], space: Space, gray: bool) -> [f32; 3] {
    if !gray && space == Space::Srgb {
        return c;
    }
    let lin = c.map(|v| Space::Srgb.decode(v));
    let by = |row: [f32; 3]| row[0] * lin[0] + row[1] * lin[1] + row[2] * lin[2];
    if gray { [Space::Srgb.encode(by(Space::Srgb.luma())); 3] } else { space.from_srgb().map(|row| space.encode(by(row))) }
}

/// A box mean of radius `r` of `plane`, empty outside.
fn soft(plane: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    if r == 0 || w * h == 0 {
        return plane.to_vec();
    }
    let n = (2 * r + 1) as f32;
    let run = |get: &dyn Fn(usize) -> f32, len: usize, put: &mut dyn FnMut(usize, f32)| {
        let mut sum: f32 = (0..r.min(len)).map(get).sum();
        for i in 0..len {
            if i + r < len {
                sum += get(i + r);
            }
            if i > r {
                sum -= get(i - r - 1);
            }
            put(i, (sum / n).max(0.0));
        }
    };
    let mut across = vec![0.0; w * h];
    for (out, row) in across.chunks_exact_mut(w).zip(plane.chunks_exact(w)) {
        run(&|i| row[i], w, &mut |i, v| out[i] = v);
    }
    let mut out = vec![0.0; w * h];
    for x in 0..w {
        run(&|i| across[i * w + x], h, &mut |i, v| out[i * w + x] = v);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 60;
    const H: usize = 40;

    fn block(w: usize, h: usize) -> Mark {
        Mark { width: w, height: h, alpha: vec![1.0; w * h], color: None }
    }

    fn place() -> Place {
        Place { anchor: (1, 1), margin: (3.0, 2.0), angle: 0.0, opacity: 1.0, shadow: None, tile: None }
    }

    /// Where a white mark lands on a black gray picture: its box (left,
    /// top, right, bottom) and how much it covers.
    fn drawn(mark: &Mark, p: &Place) -> ([usize; 4], f32) {
        let mut planes = vec![vec![0.0f32; W * H]];
        Stamp::new(mark, p, (W, H)).draw(&mut planes, Space::Srgb, [255; 3]);
        let on: Vec<(usize, usize)> = (0..W * H).filter(|&i| planes[0][i] > 0.5).map(|i| (i % W, i / W)).collect();
        let span = |f: fn(&(usize, usize)) -> usize| (on.iter().map(f).min().unwrap(), on.iter().map(f).max().unwrap() + 1);
        let ((l, r), (t, b)) = (span(|p| p.0), span(|p| p.1));
        ([l, t, r, b], (planes[0].iter().sum::<f32>() * 1000.0).round() / 1000.0)
    }

    #[test]
    fn it_goes_against_the_edges_or_in_the_middle() {
        let m = block(10, 4);
        let at = |x, y| drawn(&m, &Place { anchor: (x, y), ..place() });
        assert_eq!(at(1, 1), ([47, 34, 57, 38], 40.0));
        assert_eq!(at(-1, -1), ([3, 2, 13, 6], 40.0));
        assert_eq!(at(0, 0), ([25, 18, 35, 22], 40.0));
        assert_eq!(at(0, 1), ([25, 34, 35, 38], 40.0));
    }

    #[test]
    fn a_turned_mark_keeps_its_margins() {
        let m = block(10, 4);
        // A quarter turn: exactly its pixels, upright.
        let (b, sum) = drawn(&m, &Place { angle: 90.0, ..place() });
        assert_eq!(b, [53, 28, 57, 38]);
        assert!((sum - 40.0).abs() < 1e-2, "{sum}");
        // Any angle: the same area, inside the margins.
        let (b, sum) = drawn(&m, &Place { angle: 30.0, ..place() });
        assert!(b[2] <= 57 && b[3] <= 38, "{b:?}");
        assert!((sum - 40.0).abs() < 1.0, "{sum}");
        // Clockwise: a mark whose left half alone is drawn has it at the top.
        let half = Mark { alpha: (0..40).map(|i| f32::from(i % 10 < 5)).collect(), ..m };
        let (b, _) = drawn(&half, &Place { angle: 90.0, ..place() });
        assert_eq!(b, [53, 28, 57, 33]);
    }

    #[test]
    fn a_mark_too_large_is_reduced() {
        let p = place();
        assert_eq!(p.fit((10.0, 4.0), (W, H)), 1.0);
        assert!((p.fit((114.0, 4.0), (W, H)) - 0.5).abs() < 1e-6);
        assert!((Place { angle: 90.0, ..p }.fit((76.0, 4.0), (W, H)) - 0.5).abs() < 1e-5);
        assert_eq!(Place { tile: Some(1.0), ..p }.fit((500.0, 4.0), (W, H)), 1.0);
        // Off the picture altogether: nothing drawn, no panic.
        let mut planes = vec![vec![0.0f32; 16]];
        Stamp::new(&block(9, 9), &Place { margin: (90.0, 90.0), ..p }, (4, 4)).draw(&mut planes, Space::Srgb, [255; 3]);
    }

    #[test]
    fn repeated_over_the_whole_picture() {
        let p = Place { tile: Some(6.0), angle: -30.0, opacity: 0.5, ..place() };
        let mut planes = vec![vec![0.0f32; W * H]];
        Stamp::new(&block(10, 4), &p, (W, H)).draw(&mut planes, Space::Srgb, [255; 3]);
        // Every quarter of the picture has some; about 40 of 160 pixels
        // of each cell, at half opacity.
        for (x0, y0) in [(0, 0), (W / 2, 0), (0, H / 2), (W / 2, H / 2)] {
            let sum: f32 = (0..H / 2).flat_map(|y| (0..W / 2).map(move |x| (y0 + y) * W + x0 + x)).map(|i| planes[0][i]).sum();
            assert!(sum > 30.0, "{sum}");
        }
        let mean = planes[0].iter().sum::<f32>() / (W * H) as f32;
        assert!((mean - 0.125).abs() < 0.02, "{mean}");
        assert!(planes[0].iter().all(|v| *v <= 0.5 + 1e-6));
    }

    #[test]
    fn the_ink_shows_on_the_picture() {
        let s = Stamp::new(&block(10, 4), &place(), (W, H));
        assert_eq!(s.ink_for(&[vec![0.2; W * H]]), [255; 3]);
        assert_eq!(s.ink_for(&vec![vec![0.9; W * H]; 3]), [24; 3]);
        // Light elsewhere, dark under the mark.
        let corner: Vec<f32> = (0..W * H).map(|i| if i % W > 40 && i / W > 30 { 0.1 } else { 1.0 }).collect();
        assert_eq!(s.ink_for(&[corner]), [255; 3]);
    }

    #[test]
    fn a_shadow_falls_down_and_right() {
        let p = Place { anchor: (0, 0), shadow: Some(2.0), ..place() };
        let mut planes = vec![vec![0.5f32; W * H]];
        Stamp::new(&block(10, 6), &p, (W, H)).draw(&mut planes, Space::Srgb, [255; 3]);
        let at = |x: usize, y: usize| planes[0][y * W + x];
        // The mark is at 25..35 x 17..23.
        assert!(at(35, 24) < 0.45 && at(24, 15) > 0.49, "{} {}", at(35, 24), at(24, 15));
        assert!((at(30, 20) - 1.0).abs() < 1e-6);
        // A light glow around a dark ink.
        let mut planes = vec![vec![0.5f32; W * H]];
        Stamp::new(&block(10, 6), &p, (W, H)).draw(&mut planes, Space::Srgb, [0; 3]);
        assert!(planes[0][24 * W + 35] > 0.55);
    }

    #[test]
    fn colors_follow_the_picture_s_space() {
        let red = Mark { color: Some([vec![1.0; 40], vec![0.0; 40], vec![0.0; 40]]), ..block(10, 4) };
        let middle = 20 * W + 30;
        let on = |mark: &Mark, channels: usize, space: Space, ink: [u8; 3]| {
            let mut planes = vec![vec![0.0f32; W * H]; channels];
            Stamp::new(mark, &Place { anchor: (0, 0), ..place() }, (W, H)).draw(&mut planes, space, ink);
            planes.iter().map(|p| p[middle]).collect::<Vec<_>>()
        };
        let near = |a: &[f32], b: &[f32]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
        assert!(near(&on(&red, 3, Space::Srgb, [9; 3]), &[1.0, 0.0, 0.0]));
        // sRGB's red in Adobe RGB is 219, 0, 0; in gray, its luminance.
        for (mark, ink) in [(&red, [9; 3]), (&block(10, 4), [255, 0, 0])] {
            let adobe = on(mark, 3, Space::AdobeRgb, ink);
            assert!(near(&adobe, &[0.8586, 0.0, 0.0]), "{adobe:?}");
            let gray = on(mark, 1, Space::Srgb, ink);
            assert!(near(&gray, &[Space::Srgb.encode(0.2225)]), "{gray:?}");
        }
        assert!(near(&on(&block(10, 4), 3, Space::ProPhoto, [255; 3]), &[1.0; 3]));
    }

    /// The screen's layer over a picture gives what is drawn into it.
    #[test]
    fn the_layer_shows_what_is_drawn() {
        let p = Place { angle: 20.0, opacity: 0.7, shadow: Some(2.0), ..place() };
        for color in [None, Some([vec![0.8; 40], vec![0.3; 40], vec![0.1; 40]])] {
            let s = Stamp::new(&Mark { color, ..block(10, 4) }, &p, (W, H));
            let ink = [250, 200, 20];
            let mut planes = vec![vec![0.4f32; W * H]; 3];
            s.draw(&mut planes, Space::Srgb, ink);
            let layer = s.layer(ink);
            let [l, t, r, b] = s.bounds();
            for (i, px) in layer.iter().enumerate() {
                let (x, y) = (l + i % (r - l), t + i / (r - l));
                for k in 0..3 {
                    let over = px[k] as f32 / 255.0 + 0.4 * (1.0 - px[3] as f32 / 255.0);
                    assert!((over - planes[k][y * W + x]).abs() < 0.006, "{x} {y} {k}: {over} {}", planes[k][y * W + x]);
                }
            }
            // Nothing outside its bounds.
            assert!((0..W * H).filter(|i| !((l..r).contains(&(i % W)) && (t..b).contains(&(i / W)))).all(|i| planes[0][i] == 0.4));
        }
    }

    #[test]
    fn resized_keeps_its_cover() {
        let m = Mark { width: 8, height: 8, alpha: (0..64).map(|i| f32::from(i % 8 < 4)).collect(), color: None };
        let small = m.resized(4, 4);
        assert_eq!((small.width, small.alpha.len()), (4, 16));
        assert!((small.alpha.iter().sum::<f32>() - 8.0).abs() < 0.5);
        assert!((m.resized(20, 20).alpha.iter().sum::<f32>() - 200.0).abs() < 5.0);
    }
}
