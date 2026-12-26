// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A border around a finished positive: a margin of one color, wider at
//! the bottom if asked, a thin line around the picture, and the whole
//! brought to a ratio (a square, 4:5…) without cutting the picture.
//!
//! Lengths are percentages of the picture's short edge: the same look at
//! every size. [`Border::layout`] gives the pixels, [`Layout::draw`] the
//! file's planes.

use crate::color::Space;
use crate::overlay::to_space;
use rayon::prelude::*;
use std::ops::RangeInclusive;

/// The ranges of a border's lengths, % of the picture's short edge.
pub const WIDTH: RangeInclusive<f32> = 0.0..=50.0;
pub const BOTTOM: RangeInclusive<f32> = 0.0..=100.0;
pub const LINE: RangeInclusive<f32> = 0.0..=10.0;
pub const GAP: RangeInclusive<f32> = 0.0..=50.0;
/// That of how uneven the line is, %.
pub const ROUGH: RangeInclusive<f32> = 0.0..=100.0;

/// The longest ratio, long side over short.
pub const MOST_RATIO: f32 = 10.0;

/// The most pixels a border makes of a file, unless it is no larger than
/// [`MOST_GROWTH`] times its picture.
pub const MOST_PIXELS: usize = 250_000_000;
pub const MOST_GROWTH: usize = 4;

/// A mat's paper.
pub const OFF_WHITE: [u8; 3] = [245, 241, 230];

/// The colors that have a name (sRGB); the gray is the middle one.
pub const COLORS: [(&str, [u8; 3]); 4] = [("white", [255; 3]), ("black", [0; 3]), ("gray", [119; 3]), ("off-white", OFF_WHITE)];

/// The border's text for none.
pub const NONE: &str = "none";

/// A border and its line.
#[derive(Clone, Debug, PartialEq)]
pub struct Border {
    /// On every side.
    pub width: f32,
    pub color: [u8; 3],
    /// Added at the bottom.
    pub bottom: f32,
    /// The line's thickness; 0: no line.
    pub line: f32,
    pub line_color: [u8; 3],
    /// Between the picture and the line.
    pub gap: f32,
    /// How uneven the line's outer edge is, %, as that of a negative carrier
    /// filed by hand; 0: straight.
    pub rough: f32,
    /// The file's width and height, one to the other; none: what the
    /// border gives.
    pub ratio: Option<(f32, f32)>,
    /// The ratio is turned as the picture is (3:2 is 2:3 around an upright
    /// one); else it is taken as written.
    pub turn: bool,
}

impl Default for Border {
    /// No border: white, once it has a width; a black line.
    fn default() -> Border {
        Border { width: 0.0, color: [255; 3], bottom: 0.0, line: 0.0, line_color: [0; 3], gap: 0.0, rough: 0.0, ratio: None, turn: true }
    }
}

/// What a field holds, as a file writes it.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f32),
    Text(String),
    Switch(bool),
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Number(v) => write!(f, "{v}"),
            Value::Text(t) => f.write_str(t),
            Value::Switch(b) => write!(f, "{b}"),
        }
    }
}

/// A color's name, else `#rrggbb`.
pub fn color_text(c: [u8; 3]) -> String {
    COLORS.iter().find(|n| n.1 == c).map_or_else(|| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]), |n| n.0.to_string())
}

fn parse_color(s: &str) -> Result<[u8; 3], String> {
    if let Some(n) = COLORS.iter().find(|n| n.0.eq_ignore_ascii_case(s)) {
        return Ok(n.1);
    }
    s.strip_prefix('#')
        .filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .map(|n| [(n >> 16) as u8, (n >> 8) as u8, n as u8])
        .ok_or_else(|| format!("border: {s:?}: a color is {} or #rrggbb", COLORS.map(|c| c.0).join(", ")))
}

/// Whether a file may be of this ratio; a hair past the longest is the
/// rounding's.
fn ratio_does((w, h): (f32, f32)) -> bool {
    w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 && w.max(h) / w.min(h) <= MOST_RATIO * 1.0001
}

fn ratio_refused(s: &str) -> String {
    format!("border: ratio is free, or the file's W:H such as 4:5 ({MOST_RATIO}:1 at most), not {s:?}")
}

/// `free`, or a file's `W:H`.
pub fn parse_ratio(s: &str) -> Result<Option<(f32, f32)>, String> {
    if s.eq_ignore_ascii_case("free") {
        return Ok(None);
    }
    let sides = s.split_once(':').and_then(|(w, h)| Some((w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?)));
    sides.filter(|&r| ratio_does(r)).map(Some).ok_or_else(|| ratio_refused(s))
}

impl Border {
    /// `width=5,color=white,bottom=3,line=0.3,line-color=black,gap=1,ratio=4:5,turn=false`,
    /// in any order, those not given left as in [`Border::default`]; a
    /// number alone is the width; `none`.
    pub fn parse(s: &str) -> Result<Border, String> {
        if s.trim() == NONE {
            return Ok(Border::default());
        }
        let b = Border::parse_fields(s)?;
        if b.is_none() {
            return Err("border: nothing to draw: give it a width, a bottom, a line or a ratio (or none)".into());
        }
        Ok(b)
    }

    /// As [`Border::parse`], for a border that may draw nothing.
    pub fn parse_fields(s: &str) -> Result<Border, String> {
        let mut b = Border::default();
        for part in s.split(',') {
            let part = part.trim();
            let (key, v) = part.split_once('=').map_or(("width", part), |(k, v)| (k.trim(), v.trim()));
            let number = || v.parse::<f32>().map_err(|_| format!("border: {key} is a number, % of the picture's short edge, not {v:?}"));
            match key {
                "width" => b.width = number()?,
                "color" => b.color = parse_color(v)?,
                "bottom" => b.bottom = number()?,
                "line" => b.line = number()?,
                "line-color" => b.line_color = parse_color(v)?,
                "gap" => b.gap = number()?,
                "rough" => b.rough = v.parse().map_err(|_| format!("border: rough is a number, %, not {v:?}"))?,
                "ratio" => b.ratio = parse_ratio(v)?,
                "turn" => b.turn = v.parse().map_err(|_| format!("border: turn is true or false, not {v:?}"))?,
                _ => return Err(format!("border: {key:?} is not one of width, color, bottom, line, line-color, gap, rough, ratio, turn")),
            }
        }
        b.check()?;
        Ok(b)
    }

    /// What does not do: whatever passes is read back by [`Border::parse`].
    pub fn check(&self) -> Result<(), String> {
        for (what, v, range) in [("width", self.width, WIDTH), ("bottom", self.bottom, BOTTOM), ("line", self.line, LINE), ("gap", self.gap, GAP)] {
            if !range.contains(&v) {
                return Err(format!("border: {what} is {} to {} (% of the picture's short edge), not {v}", range.start(), range.end()));
            }
        }
        if !ROUGH.contains(&self.rough) {
            return Err(format!("border: rough is {} to {} (%), not {}", ROUGH.start(), ROUGH.end(), self.rough));
        }
        if self.line > 0.0 && self.width > 0.0 && self.gap + self.line > self.width + 1e-4 {
            return Err(format!("border: the line ({} from the picture, {} thick) goes past the border, {} wide", self.gap, self.line, self.width));
        }
        if let Some((w, h)) = self.ratio.filter(|&r| !ratio_does(r)) {
            return Err(ratio_refused(&format!("{w}:{h}")));
        }
        Ok(())
    }

    /// Whether it draws nothing.
    pub fn is_none(&self) -> bool {
        self.width == 0.0 && self.bottom == 0.0 && self.line == 0.0 && self.ratio.is_none()
    }

    /// The fields that say something, by the names [`Border::parse`] reads.
    pub fn fields(&self) -> Vec<(&'static str, Value)> {
        let mut out = vec![("width", Value::Number(self.width)), ("color", Value::Text(color_text(self.color)))];
        if self.bottom > 0.0 {
            out.push(("bottom", Value::Number(self.bottom)));
        }
        if self.line > 0.0 {
            out.push(("line", Value::Number(self.line)));
            out.push(("line-color", Value::Text(color_text(self.line_color))));
            out.push(("gap", Value::Number(self.gap)));
            if self.rough > 0.0 {
                out.push(("rough", Value::Number(self.rough)));
            }
        }
        if let Some((w, h)) = self.ratio {
            out.push(("ratio", Value::Text(format!("{w}:{h}"))));
            out.push(("turn", Value::Switch(self.turn)));
        }
        out
    }

    /// As [`Border::parse`] reads it.
    pub fn text(&self) -> String {
        if self.is_none() {
            return NONE.into();
        }
        self.fields().iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(",")
    }

    /// The file for a picture of `w` x `h`, its long edge at most `size`
    /// with the border: exactly `size` when the picture has to be reduced
    /// (never enlarged), the border taking what the rounding leaves. A few
    /// pixels asked for with a very wide border: a picture of one pixel, the
    /// file larger than `size`.
    pub fn layout(&self, w: usize, h: usize, size: Option<usize>) -> Layout {
        let whole = self.around(w, h);
        let Some(size) = size.filter(|s| whole.width.max(whole.height) > *s) else { return whole };
        // All is in proportion but the rounding: a little above, then down.
        let long = w.max(h);
        let near = (long as f64 * size as f64 / whole.width.max(whole.height) as f64).ceil() as usize + 2;
        let mut l = whole;
        for edge in (1..=near.min(long)).rev() {
            let (pw, ph) = crate::resize::fit(w, h, edge);
            l = self.around(pw, ph);
            if l.width.max(l.height) <= size {
                break;
            }
        }
        // What is left, to the long edge, and the other as the ratio says.
        let (mut fw, mut fh) = (l.width, l.height);
        let wide = fw >= fh;
        if wide { fw = fw.max(size) } else { fh = fh.max(size) }
        if let Some(r) = self.ratio_around(l.picture[2], l.picture[3]) {
            if wide { fh = fh.max((fw as f64 / r).round() as usize) } else { fw = fw.max((fh as f64 * r).round() as usize) }
        }
        self.placed(l.picture[2], l.picture[3], fw, fh)
    }

    /// The file's width over its height around a picture of `w` x `h`.
    fn ratio_around(&self, w: usize, h: usize) -> Option<f64> {
        let (a, b) = self.ratio.map(|(a, b)| (a as f64, b as f64))?;
        Some(match w.cmp(&h) {
            std::cmp::Ordering::Greater if self.turn => a.max(b) / a.min(b),
            std::cmp::Ordering::Less if self.turn => a.min(b) / a.max(b),
            _ => a / b,
        })
    }

    /// A length in pixels, around a picture of `w` x `h`.
    fn px(v: f32, w: usize, h: usize) -> usize {
        (v as f64 / 100.0 * w.min(h) as f64).round() as usize
    }

    /// The line's gap and thickness in pixels: seen at any size.
    fn line_px(&self, w: usize, h: usize) -> (usize, usize) {
        if self.line > 0.0 { (Self::px(self.gap, w, h), Self::px(self.line, w, h).max(1)) } else { (0, 0) }
    }

    /// The file for a picture of `w` x `h`, not reduced.
    fn around(&self, w: usize, h: usize) -> Layout {
        let (gap, line) = self.line_px(w, h);
        let side = Self::px(self.width, w, h).max(gap + line);
        let (mut fw, mut fh) = (w + 2 * side, h + 2 * side + Self::px(self.bottom, w, h));
        if let Some(r) = self.ratio_around(w, h) {
            (fw, fh) = (fw.max((fh as f64 * r).round() as usize), fh.max((fw as f64 / r).round() as usize));
        }
        self.placed(w, h, fw, fh)
    }

    /// A picture of `w` x `h` in a file of `fw` x `fh`: in the middle, but
    /// for the bottom's.
    fn placed(&self, w: usize, h: usize, fw: usize, fh: usize) -> Layout {
        let bottom = Self::px(self.bottom, w, h);
        let (x, y) = ((fw - w) / 2, (fh - h - bottom) / 2);
        let (gap, line) = self.line_px(w, h);
        let line = (line > 0).then(|| {
            let out = |by: usize| [x - by, y - by, w + 2 * by, h + 2 * by];
            // A line and nothing else goes to the file's edges, a pixel
            // left by the rounding too.
            let alone = self.width == 0.0 && bottom == 0 && self.ratio.is_none();
            (out(gap), if alone { [0, 0, fw, fh] } else { out(gap + line) })
        });
        Layout { width: fw, height: fh, picture: [x, y, w, h], line }
    }
}

/// Where all goes in the file, in pixels; a rectangle is left, top, width,
/// height.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub width: usize,
    pub height: usize,
    /// The picture, at the size it is to be reduced to.
    pub picture: [usize; 4],
    /// The line is between these two rectangles, the inner one first.
    pub line: Option<([usize; 4], [usize; 4])>,
}

/// The least a band is worth writing in, % of the picture's short edge.
const BAND: f32 = 1.5;

impl Layout {
    /// Refuses a file far larger than its picture, before it is allocated: a
    /// long ratio around a large scan.
    pub fn check(&self) -> Result<(), String> {
        let [_, _, w, h] = self.picture;
        if self.width.saturating_mul(self.height) > MOST_PIXELS.max(w.saturating_mul(h).saturating_mul(MOST_GROWTH)) {
            return Err(format!("the border would make a file of {} x {} pixels of a picture of {w} x {h}: too large; give it another ratio, or the file a size", self.width, self.height));
        }
        Ok(())
    }

    /// The border's band under the picture (over it, `top`), as wide as the
    /// picture, a tenth of it left free above and below, past the line; none
    /// where it is too thin to write in.
    pub fn band(&self, top: bool) -> Option<[usize; 4]> {
        let [x, y, w, h] = self.picture;
        let [_, ly, _, lh] = self.line.map_or(self.picture, |l| l.1);
        let (from, to) = if top { (0, ly) } else { (ly + lh, self.height) };
        let high = to.checked_sub(from).filter(|&v| v as f32 * 100.0 >= BAND * w.min(h) as f32 && v > 2)?;
        debug_assert!(top || from >= y + h);
        let free = high / 10;
        Some([x, from + free, w, high - 2 * free])
    }

    /// The line's outer edge, when `border` has it uneven.
    pub fn edge(&self, border: &Border) -> Option<Edge> {
        let (inner, outer) = self.line.filter(|_| border.rough > 0.0)?;
        let [_, _, w, h] = self.picture;
        Some(Edge { inner: inner.map(|v| v as f32), outer: outer.map(|v| v as f32), short: w.min(h).max(1) as f32, rough: border.rough / 100.0 })
    }

    /// The file's planes: `planes`, the picture (encoded in `space`; one
    /// plane: gray) of the size of [`Layout::picture`], with its border.
    pub fn draw(&self, border: &Border, planes: &[Vec<f32>], space: Space) -> Vec<Vec<f32>> {
        let gray = planes.len() == 1;
        let (paper, ink) = (color_in(border.color, space, gray), color_in(border.line_color, space, gray));
        let [x, y, w, _] = self.picture;
        let edge = self.edge(border).map(|e| e.cover());
        planes
            .iter()
            .enumerate()
            .map(|(c, plane)| {
                let mut out = vec![paper[c]; self.width * self.height];
                out.par_chunks_mut(self.width).enumerate().for_each(|(row, o)| {
                    let fill = |o: &mut [f32], r: [usize; 4], v: f32| {
                        if (r[1]..r[1] + r[3]).contains(&row) {
                            o[r[0]..r[0] + r[2]].fill(v);
                        }
                    };
                    if let Some((inner, outer)) = self.line {
                        match &edge {
                            Some(e) => e.fill(row, o, paper[c], ink[c]),
                            None => fill(o, outer, ink[c]),
                        }
                        fill(o, inner, paper[c]);
                    }
                    if let Some(from) = row.checked_sub(y).and_then(|r| plane.get(r * w..(r + 1) * w)) {
                        o[x..x + w].copy_from_slice(from);
                    }
                });
                out
            })
            .collect()
    }
}

/// The most of its thickness a line loses to an uneven edge.
const MOST_CUT: f32 = 0.75;
/// The strokes of the file: how many to the picture's short edge, and how
/// deep. The longest are the side that is not quite parallel.
const STROKES: [(f32, f32); 4] = [(4.0, 0.45), (15.0, 0.3), (60.0, 0.17), (200.0, 0.08)];

/// A side of the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

/// The outer edge of a line as a negative carrier filed by hand prints it:
/// it only takes from the line, whose inner edge stays straight. It is the
/// same on every file, as a roll is printed through one carrier, and at
/// every size.
#[derive(Clone, Debug)]
pub struct Edge {
    inner: [f32; 4],
    outer: [f32; 4],
    short: f32,
    rough: f32,
}

/// How deep the file went at `t` (in short edges) along `side`: 0 to 1.
fn filed(side: Side, t: f32) -> f32 {
    let at = |stroke: usize, i: i32| {
        // A number of their own for each: any hash does (splitmix's).
        let mut v = (side as u64) << 40 | (stroke as u64) << 32 | i as u32 as u64;
        v = (v.wrapping_add(0x9e37_79b9_7f4a_7c15) ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((v ^ (v >> 31)) & 0xffff) as f32 / 65535.0
    };
    let sum: f32 = STROKES
        .iter()
        .enumerate()
        .map(|(k, (many, deep))| {
            let p = t * many;
            let (i, f) = (p.floor(), p - p.floor());
            let (a, b) = (at(k, i as i32), at(k, i as i32 + 1));
            deep * (a + (b - a) * f * f * (3.0 - 2.0 * f))
        })
        .sum();
    // A sum of strokes stays near its middle: spread.
    ((sum - 0.5) * 1.8 + 0.5).clamp(0.0, 1.0)
}

impl Edge {
    fn thick(&self, side: Side) -> f32 {
        let ([ix, iy, iw, ih], [ox, oy, ow, oh]) = (self.inner, self.outer);
        match side {
            Side::Top => iy - oy,
            Side::Left => ix - ox,
            Side::Bottom => oy + oh - iy - ih,
            Side::Right => ox + ow - ix - iw,
        }
    }

    /// The pixels missing from the line on `side`, `at` pixels from the
    /// line's left or top end; in the corners, as where they begin. A pixel
    /// of the line is left at least.
    fn cut(&self, side: Side, at: f32) -> f32 {
        let (from, to) = match side {
            Side::Top | Side::Bottom => (self.thick(Side::Left), self.outer[2] - self.thick(Side::Right)),
            Side::Left | Side::Right => (self.thick(Side::Top), self.outer[3] - self.thick(Side::Bottom)),
        };
        let thick = self.thick(side);
        (thick * MOST_CUT * self.rough * filed(side, at.max(from).min(to) / self.short)).min((thick - 1.0).max(0.0))
    }

    /// The left and right ends of the line's top or bottom `side`, in pixels
    /// of the file.
    pub fn ends(&self, side: Side) -> (f32, f32) {
        let at = if side == Side::Top { 0.0 } else { self.outer[3] };
        (self.outer[0] + self.cut(Side::Left, at), self.outer[0] + self.outer[2] - self.cut(Side::Right, at))
    }

    /// The pixels missing at `at` (of the file: x along the top and the
    /// bottom, whose corners are rounded; y along the sides).
    pub fn missing(&self, side: Side, at: f32) -> f32 {
        if matches!(side, Side::Left | Side::Right) {
            return self.cut(side, at - self.outer[1]);
        }
        let cut = self.cut(side, at - self.outer[0]);
        let (from, to) = self.ends(side);
        let (near, across) = if at - from < to - at { (at - from, self.inner[0] - from) } else { (to - at, to - self.inner[0] - self.inner[2]) };
        let round = across.min(self.thick(side) - cut).max(0.0) * self.rough;
        let near = near.clamp(0.0, round);
        cut + round - (round * round - (round - near) * (round - near)).max(0.0).sqrt()
    }

    /// What it covers, worked out once for the planes.
    fn cover(&self) -> Cover {
        let [x, y, w, h] = self.outer.map(|v| v as usize);
        let along = |side: Side, from: usize, n: usize| (from..from + n).map(|i| self.missing(side, i as f32 + 0.5)).collect::<Vec<f32>>();
        let across = |side: Side| {
            let (from, to) = self.ends(side);
            (x..x + w).map(|i| (i as f32 + 1.0 - from).clamp(0.0, 1.0) * (to - i as f32).clamp(0.0, 1.0)).collect::<Vec<f32>>()
        };
        Cover {
            inner: self.inner.map(|v| v as usize),
            outer: [x, y, w, h],
            level: [Side::Top, Side::Bottom].map(|s| (along(s, x, w), across(s))),
            upright: [Side::Left, Side::Right].map(|s| along(s, y, h)),
        }
    }
}

/// An [`Edge`] by pixels.
struct Cover {
    inner: [usize; 4],
    outer: [usize; 4],
    /// The top and the bottom: what is missing by column, and how much of
    /// the column is between the ends.
    level: [(Vec<f32>, Vec<f32>); 2],
    /// The left and the right: what is missing by row.
    upright: [Vec<f32>; 2],
}

impl Cover {
    /// The line on `row` of the file, `o`; what is inside it is painted
    /// after.
    fn fill(&self, row: usize, o: &mut [f32], paper: f32, ink: f32) {
        let ([ix, iy, iw, ih], [x, y, w, h]) = (self.inner, self.outer);
        let Some(from_top) = row.checked_sub(y).filter(|&r| r < h) else { return };
        // `deep`: the pixels from the line's outer edge to this one's far
        // side.
        let mix = |deep: f32, missing: f32, share: f32| match (deep - missing).clamp(0.0, 1.0) * share {
            a if a >= 1.0 => ink,
            a => paper + (ink - paper) * a,
        };
        if row < iy || row >= iy + ih {
            let ((missing, share), deep) = if row < iy { (&self.level[0], from_top + 1) } else { (&self.level[1], h - from_top) };
            for ((v, m), s) in o[x..x + w].iter_mut().zip(missing).zip(share) {
                *v = mix(deep as f32, *m, *s);
            }
        } else {
            for (i, v) in o[x..ix].iter_mut().enumerate() {
                *v = mix((i + 1) as f32, self.upright[0][from_top], 1.0);
            }
            for (i, v) in o[ix + iw..x + w].iter_mut().rev().enumerate() {
                *v = mix((i + 1) as f32, self.upright[1][from_top], 1.0);
            }
        }
    }
}

/// An sRGB color as the screen shows it, around a picture in color or in
/// `gray`.
pub fn on_screen(c: [u8; 3], gray: bool) -> [u8; 3] {
    let v = color_in(c, Space::Srgb, gray);
    [v[0], if gray { v[0] } else { v[1] }, if gray { v[0] } else { v[2] }].map(|v| (v * 255.0).round() as u8)
}

/// An sRGB color as the file has it. A neutral one goes by the curves
/// alone: white and black stay exact in every space.
fn color_in(c: [u8; 3], space: Space, gray: bool) -> [f32; 3] {
    let v = c.map(|v| v as f32 / 255.0);
    if c[0] == c[1] && c[1] == c[2] {
        return if gray || space == Space::Srgb { v } else { v.map(|v| space.encode(Space::Srgb.decode(v))) };
    }
    to_space(v, space, gray)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn border(s: &str) -> Border {
        Border::parse(s).unwrap()
    }

    #[test]
    fn read_and_written() {
        assert_eq!(border("5"), Border { width: 5.0, ..Border::default() });
        for s in ["width=5,color=white", "width=4,color=black,line=0.3,line-color=white,gap=1", "width=5,color=#102030,bottom=12.5", "width=8,color=white,line=1,line-color=black,gap=0,rough=60", "width=0,color=off-white,ratio=4:5,turn=false"] {
            assert_eq!(border(s).text(), s);
        }
        assert_eq!(border(" line = 1 , color = #FFFFFF "), Border { line: 1.0, ..Border::default() });
        assert_eq!((border("none"), border("none").text()), (Border::default(), "none".to_string()));
        for (s, why) in [
            ("", "a number"),
            ("wide", "a number"),
            ("width=nan", "0 to 50"),
            ("width=51", "0 to 50"),
            ("width=-1", "0 to 50"),
            ("bottom=101", "0 to 100"),
            ("line=11", "0 to 10"),
            ("line=1,rough=101", "0 to 100"),
            ("line=1,rough=much", "a number"),
            ("5,color=puce", "#rrggbb"),
            ("5,color=#12345é", "#rrggbb"),
            ("ratio=4", "W:H"),
            ("ratio=1:11", "10:1"),
            ("ratio=0:1", "W:H"),
            ("ratio=inf:1", "W:H"),
            ("5,turn=yes", "true or false"),
            ("5,colour=white", "not one of"),
            ("5,line=1,gap=4.5", "past the border"),
            ("color=black", "nothing to draw"),
        ] {
            let e = Border::parse(s).unwrap_err();
            assert!(e.contains(why), "{s}: {e}");
        }
        assert_eq!(border("5,ratio=free").ratio, None);
        // Set otherwise than from a text: held to the same.
        for (ratio, does) in [((1.0, 10.0), true), ((11.3, 1.13), true), ((1.0, 16.0), false), ((0.0, 1.0), false), ((f32::NAN, 1.0), false)] {
            let b = Border { width: 5.0, ratio: Some(ratio), ..Border::default() };
            assert_eq!((b.check().is_ok(), Border::parse(&b.text()).is_ok()), (does, does), "{ratio:?}");
        }
    }

    #[test]
    fn around_a_picture() {
        let l = |s: &str, w, h| border(s).layout(w, h, None);
        assert_eq!(l("5", 300, 200), Layout { width: 320, height: 220, picture: [10, 10, 300, 200], line: None });
        // Wider at the bottom only.
        assert_eq!(l("5,bottom=10", 300, 200), Layout { width: 320, height: 240, picture: [10, 10, 300, 200], line: None });
        // A line in the border, against the picture, and without a border.
        assert_eq!(l("5,line=1,gap=2", 300, 200).line, Some(([6, 6, 308, 208], [4, 4, 312, 212])));
        assert_eq!(l("5,line=1", 300, 200).line, Some(([10, 10, 300, 200], [8, 8, 304, 204])));
        assert_eq!(l("line=1", 300, 200), Layout { width: 304, height: 204, picture: [2, 2, 300, 200], line: Some(([2, 2, 300, 200], [0, 0, 304, 204])) });
        // Seen on a small picture too.
        assert_eq!(l("line=0.1", 30, 20).width, 32);
        // A ratio adds, never cuts; turned with the picture, or not.
        let size = |s: &str, w, h| (l(s, w, h).width, l(s, w, h).height);
        assert_eq!(size("5,ratio=1:1", 300, 200), (320, 320));
        assert_eq!(size("ratio=4:5", 300, 200), (300, 240));
        assert_eq!(size("ratio=4:5", 200, 300), (240, 300));
        assert_eq!(size("ratio=4:5,turn=false", 300, 200), (300, 375));
        assert_eq!(size("ratio=4:5", 200, 200), (200, 250));
        assert_eq!(l("ratio=1:1", 300, 200).picture, [0, 50, 300, 200]);
        assert_eq!(border("none").layout(300, 200, None), Layout { width: 300, height: 200, picture: [0, 0, 300, 200], line: None });
    }

    /// A file is not made far larger than its picture.
    #[test]
    fn a_file_too_large() {
        let l = |s: &str, w, h, size| border(s).layout(w, h, size).check();
        assert!(l("1,ratio=1:10,turn=false", 9000, 6000, None).unwrap_err().contains("9120 x 91200"));
        for (s, w, h, size) in [("1,ratio=1:10,turn=false", 9000, 6000, Some(4000)), ("1,ratio=1:10,turn=false", 3000, 2000, None), ("14,bottom=4,ratio=1:1", 32000, 25600, None)] {
            l(s, w, h, size).unwrap();
        }
    }

    /// The long edge asked for is the file's, to the pixel, the picture as
    /// large as it can be, the line whole around it.
    #[test]
    fn reduced_to_the_size_asked() {
        for s in ["5", "7.3,bottom=11", "5,line=0.3,gap=1", "line=0.4", "3,ratio=1:1", "2,ratio=4:5,turn=false", "50,bottom=100,ratio=3:1"] {
            let b = border(s);
            for (w, h) in [(6011, 4007), (4007, 6011), (5000, 5000), (9000, 1500)] {
                for size in [16, 333, 1080, 1920, 2047] {
                    let l = b.layout(w, h, Some(size));
                    assert_eq!(l.width.max(l.height), size, "{s} {w}x{h}: {l:?}");
                    let [x, y, pw, ph] = l.picture;
                    assert_eq!((pw, ph), crate::resize::fit(w, h, pw.max(ph)), "{s}");
                    assert!(x + pw <= l.width && y + ph <= l.height);
                    if let Some(r) = b.ratio_around(pw, ph) {
                        let off = if r >= 1.0 { l.height as f64 - size as f64 / r } else { l.width as f64 - size as f64 * r };
                        assert!(off.abs() <= 1.0, "{s} {w}x{h} at {size}: {l:?}");
                    } else {
                        // The sides alike, to a pixel or two.
                        assert!((l.width - pw - x).abs_diff(x) <= 1, "{l:?}");
                    }
                    if let Some((inner, outer)) = l.line {
                        assert!(outer[0] < inner[0] && inner[0] <= x && outer[0] + outer[2] <= l.width && outer[1] + outer[3] <= l.height);
                    }
                }
            }
        }
        // Never enlarged.
        assert_eq!(border("5").layout(300, 200, Some(4000)), border("5").layout(300, 200, None));
        assert_eq!(border("5").layout(300, 200, Some(320)).picture, [10, 10, 300, 200]);
    }

    #[test]
    fn drawn_around_the_picture() {
        let b = border("20,color=black,line=10,line-color=white,gap=10");
        let l = b.layout(10, 10, None);
        let out = l.draw(&b, &[vec![0.5; 100]], Space::Srgb);
        // Border, line, border again, then the picture.
        assert_eq!((l.width, l.height), (14, 14));
        assert_eq!(out[0][7 * 14..][..14], [1.0, 0.0, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.0, 1.0]);
        assert!(out[0][..14].iter().all(|&v| v == 1.0));
        // Nothing drawn: the picture itself.
        let p = vec![(0..6).map(|v| v as f32 / 6.0).collect::<Vec<_>>(); 3];
        let none = Border::default();
        assert_eq!(none.layout(3, 2, None).draw(&none, &p, Space::ProPhoto), p);
    }

    /// An uneven line only loses from its outer edge: straight against the
    /// picture, on the paper past it, the same at every size.
    #[test]
    fn an_uneven_line() {
        let drawn = |s: &str, w: usize, h: usize| {
            let b = border(s);
            let l = b.layout(w, h, None);
            let p = l.draw(&b, &[vec![0.5; w * h]], Space::Srgb).swap_remove(0);
            (l, p)
        };
        let (l, straight) = drawn("8,line=2", 1500, 1000);
        let (same, rough) = drawn("8,line=2,rough=100", 1500, 1000);
        assert_eq!(l, same);
        // Paper where there was no line, and never past black nor white.
        assert!(straight.iter().zip(&rough).all(|(s, r)| if *s == 0.0 { (0.0..=1.0).contains(r) } else { r == s }));
        let (_, [ox, oy, ow, oh]) = l.line.unwrap();
        // Each side, from its middle: black against the picture, then
        // thinner by places, 1 to 20 pixels thick.
        let ink = |p: &[f32], l: &Layout, side: Side, at: usize| -> f32 {
            let [x, y, w, h] = l.picture;
            let t = x - l.line.unwrap().1[0];
            (1..=t)
                .map(|d| match side {
                    Side::Top => (x + at, y - d),
                    Side::Bottom => (x + at, y + h - 1 + d),
                    Side::Left => (x - d, y + at),
                    Side::Right => (x + w - 1 + d, y + at),
                })
                .map(|(i, j)| 1.0 - p[j * l.width + i])
                .sum()
        };
        for side in [Side::Top, Side::Right, Side::Bottom, Side::Left] {
            let thick: Vec<f32> = (0..1000).map(|i| ink(&rough, &l, side, i)).collect();
            let (least, most) = thick.iter().fold((f32::MAX, 0.0f32), |(a, b), &v| (a.min(v), b.max(v)));
            assert!(least >= 4.9 && most <= 20.0 && most - least > 5.0, "{side:?}: {least} {most}");
            // By small steps: filed, not torn.
            assert!(thick.windows(2).all(|p| (p[0] - p[1]).abs() < 1.5), "{side:?}");
            // Three times as large, three times as thick at the same place.
            let (large, p) = drawn("8,line=2,rough=100", 4500, 3000);
            assert!((0..1000).step_by(50).all(|i| (ink(&p, &large, side, 3 * i + 1) - 3.0 * thick[i]).abs() < 1.5), "{side:?}");
        }
        // The corners are gone.
        for (i, j) in [(ox, oy), (ox + ow - 1, oy), (ox, oy + oh - 1), (ox + ow - 1, oy + oh - 1)] {
            assert_eq!(rough[j * l.width + i], 1.0);
        }
        // A line of a pixel stays one; without a border, on the file's edge.
        let (l, p) = drawn("line=0.1,rough=100", 60, 40);
        assert!(p[..l.width].iter().skip(1).take(60).all(|&v| v == 0.0));
        drawn("line=10,rough=100,ratio=1:1", 3, 2);
    }

    #[test]
    fn the_band_to_write_in() {
        let l = |s: &str| border(s).layout(300, 200, None);
        assert_eq!(l("5,bottom=15").band(false), Some([10, 214, 300, 32]));
        assert_eq!(l("5,bottom=15").band(true), Some([10, 1, 300, 8]));
        // Past the line.
        assert_eq!(l("10,line=1,gap=2").band(false), Some([20, 227, 300, 12]));
        for s in ["none", "1", "line=2", "3,line=1,gap=2"] {
            assert_eq!((l(s).band(false), l(s).band(true)), (None, None), "{s}");
        }
    }

    #[test]
    fn colors_in_every_space() {
        assert_eq!((on_screen([200, 30, 10], false), on_screen([119; 3], true)), ([200, 30, 10], [119; 3]));
        assert_eq!(on_screen([245, 241, 230], true).map(|v| v == on_screen([245, 241, 230], true)[0]), [true; 3]);
        for space in [Space::Srgb, Space::AdobeRgb, Space::ProPhoto] {
            assert_eq!(color_in([255; 3], space, false), [1.0; 3]);
            assert_eq!(color_in([0; 3], space, false), [0.0; 3]);
            let [r, g, b] = color_in([119; 3], space, false);
            assert!(r == g && g == b);
        }
        // sRGB's red is 219, 0, 0 in Adobe RGB; a tint is a gray on B&W.
        assert!((color_in([255, 0, 0], Space::AdobeRgb, false)[0] - 0.8586).abs() < 0.01);
        assert_eq!(color_in([119; 3], Space::Srgb, true)[0], 119.0 / 255.0);
        let cream = color_in([245, 241, 230], Space::Srgb, true)[0];
        assert!((0.93..0.96).contains(&cream), "{cream}");
    }
}
