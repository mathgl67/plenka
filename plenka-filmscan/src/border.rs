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

/// The longest ratio, long side over short.
pub const MOST_RATIO: f32 = 10.0;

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
        Border { width: 0.0, color: [255; 3], bottom: 0.0, line: 0.0, line_color: [0; 3], gap: 0.0, ratio: None, turn: true }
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

fn parse_ratio(s: &str) -> Result<Option<(f32, f32)>, String> {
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
        let mut b = Border::default();
        if s.trim() == NONE {
            return Ok(b);
        }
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
                "ratio" => b.ratio = parse_ratio(v)?,
                "turn" => b.turn = v.parse().map_err(|_| format!("border: turn is true or false, not {v:?}"))?,
                _ => return Err(format!("border: {key:?} is not one of width, color, bottom, line, line-color, gap, ratio, turn")),
            }
        }
        b.check()?;
        if b.is_none() {
            return Err("border: nothing to draw: give it a width, a bottom, a line or a ratio (or none)".into());
        }
        Ok(b)
    }

    /// What does not do: whatever passes is read back by [`Border::parse`].
    pub fn check(&self) -> Result<(), String> {
        for (what, v, range) in [("width", self.width, WIDTH), ("bottom", self.bottom, BOTTOM), ("line", self.line, LINE), ("gap", self.gap, GAP)] {
            if !range.contains(&v) {
                return Err(format!("border: {what} is {} to {} (% of the picture's short edge), not {v}", range.start(), range.end()));
            }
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

    /// The file's planes: `planes`, the picture (encoded in `space`; one
    /// plane: gray) of the size of [`Layout::picture`], with its border.
    pub fn draw(&self, border: &Border, planes: &[Vec<f32>], space: Space) -> Vec<Vec<f32>> {
        let gray = planes.len() == 1;
        let (paper, ink) = (color_in(border.color, space, gray), color_in(border.line_color, space, gray));
        let [x, y, w, _] = self.picture;
        planes
            .iter()
            .enumerate()
            .map(|(c, plane)| {
                let mut out = vec![paper[c]; self.width * self.height];
                out.par_chunks_mut(self.width).enumerate().for_each(|(row, o)| {
                    let mut fill = |r: [usize; 4], v: f32| {
                        if (r[1]..r[1] + r[3]).contains(&row) {
                            o[r[0]..r[0] + r[2]].fill(v);
                        }
                    };
                    if let Some((inner, outer)) = self.line {
                        fill(outer, ink[c]);
                        fill(inner, paper[c]);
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
        for s in ["width=5,color=white", "width=4,color=black,line=0.3,line-color=white,gap=1", "width=5,color=#102030,bottom=12.5", "width=0,color=off-white,ratio=4:5,turn=false"] {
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
