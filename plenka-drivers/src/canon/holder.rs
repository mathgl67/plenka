// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Where things are in the holders, of a strip of six and of four slides, and
//! what is scanned of them for an area asked. Lengths are in 1/4000 inch,
//! "units" here.
//!
//! The scanner sees one picture at a time: the carriage goes to a position
//! (1/320 inch), then a window of at most [`LINES`] is scanned from there.
//! plenka's holder is its windows one under the other, the first
//! picture at the top. The scanner's lines run towards the first picture:
//! an image is turned by half a turn ([`super::image`]).

use crate::scanner::{Empty, Pictures};
use crate::{Error, Result};

/// Units per inch, and the best resolution.
pub const DPI: u32 = 4000;
/// The width the sensor sees.
pub const WIDTH: u32 = 4000;
/// The lines of a window.
pub const LINES: u32 = 5904;
/// The sensor's rows of green and of blue see a line this much later than
/// the red one, and twice.
pub const COLOR_LINES: u32 = 8;
/// The lines of a window that the three colors see.
pub const SEEN: u32 = LINES - 2 * COLOR_LINES;

/// A film holder the scanner takes.
#[derive(Debug, PartialEq)]
pub struct Holder {
    /// What the scanner calls it.
    pub kind: u8,
    /// The carriage's positions for its pictures, and those where the focus
    /// is searched on them.
    pub positions: &'static [u16],
    pub focus_at: &'static [u16],
    /// Nothing is between its first and second pictures, and so on: a
    /// panoramic one fits.
    pub paired: bool,
    /// A picture's place without film.
    pub empty: Empty,
}

/// The holder of a strip of six. A place without film is over the scale as
/// color negatives are exposed; not as slides are, where it is scanned.
pub static STRIP: Holder = Holder {
    kind: 1,
    positions: &[604, 1084, 1562, 2042, 2520, 3000],
    focus_at: &[314, 794, 1268, 1748, 2224, 2696],
    paired: true,
    empty: Empty { light: 0.85, part: 0.2 },
};

/// The holder of four slides, longer than wide along it. The second and the
/// third are evenly between the two that VueScan's captures have; an empty
/// holder has its openings there. A place without a slide gives 0.26 with the lamp
/// cold to 0.75: it is told by nothing dark in it, neither a mount nor a shadow.
pub static SLIDES: Holder = Holder {
    kind: 2,
    positions: &[554, 1332, 2110, 2888],
    focus_at: &[220, 1016, 1812, 2608],
    paired: false,
    empty: Empty { light: 0.15, part: 0.02 },
};

/// Those known.
pub static HOLDERS: [&Holder; 2] = [&STRIP, &SLIDES];

/// Units in a step of the carriage's position.
const STEP: f64 = 12.5;
/// Areas start and end on such multiples: whole pixels at every resolution.
const GRID: u32 = 8;
/// How much longer than a window an area may be: its ends are then cut off
/// (the margins around a picture found, over the holder's bars).
const SPARE: u32 = 800;

/// What two pieces of a panoramic picture share at least: 5 mm, to lay one
/// over the other.
const SHARED: u32 = 800;
/// From a piece to the next, a multiple of it: whole steps of the carriage,
/// whole pixels at every resolution.
const PIECE_STEP: u32 = 200;
/// The longest picture scanned in pieces: an opening of the holder, two
/// pictures and what is between them.
const LONGEST: u32 = 6000 + SEEN;

/// What is read across the end of a window and the start of the next: the
/// middle of a window half-way, 6 mm, which has the 0.7 mm that neither sees.
const ACROSS: u32 = 976;

/// Resolutions scanned.
pub const RESOLUTIONS: [u32; 4] = [500, 1000, 2000, 4000];

/// What is read of the opaque holder: the median of a preview's (0.00058).
const BLACK: f32 = 0.0006;

impl Holder {
    /// The one the scanner tells, by its type and its pictures.
    pub fn told(kind: u8, pictures: u8) -> Option<&'static Holder> {
        HOLDERS.into_iter().find(|h| h.kind == kind && h.positions.len() == pictures as usize)
    }

    fn last(&self) -> u16 {
        self.positions[self.positions.len() - 1]
    }

    /// The top in the holder of what is seen at `position`.
    fn top(&self, position: u16) -> f64 {
        (position - self.positions[0]) as f64 * STEP
    }

    /// Its height.
    pub fn height(&self) -> u32 {
        self.top(self.last()).round() as u32 + SEEN
    }

    /// Its pictures, each the whole of what is seen of it.
    pub fn pictures(&self) -> Pictures {
        let inches = |units: f64| units / DPI as f64;
        let area = |p: u16, lines: u32| (0.0, inches(self.top(p)), inches(WIDTH as f64), inches(lines as f64));
        let areas = self.positions.iter().map(|&p| area(p, SEEN)).collect();
        let wide = self.positions.chunks(2).filter(|_| self.paired).map(|p| area(p[0], LONGEST)).collect();
        Pictures { areas, wide, black: [BLACK; 3] }
    }

    /// The whole picture `i`.
    pub fn whole(&self, i: usize) -> Window {
        Window { position: self.positions[i], x: 0, y: 0, width: WIDTH, lines: LINES }
    }

    /// Across the end of the picture `i` and the start of the next, the
    /// carriage between the two: it never goes back for it.
    pub fn after(&self, i: usize) -> Window {
        Window { position: (self.positions[i] + self.positions[i + 1]) / 2, x: 0, y: (SEEN - ACROSS) / 2, width: WIDTH, lines: ACROSS + 2 * COLOR_LINES }
    }

    /// The first line of `w` in the holder's image at `dpi`.
    pub fn first_line(&self, w: &Window, dpi: u32) -> usize {
        ((self.top(w.position) + (SEEN + 2 * COLOR_LINES - w.y - w.lines) as f64) / (DPI / dpi) as f64).round() as usize
    }

    /// Where the focus is searched for `w`.
    pub fn focus_for(&self, w: &Window) -> u16 {
        let i = self.nearest(|p| (p as f64 - w.position as f64).abs());
        (self.focus_at[i] as i32 + w.position as i32 - self.positions[i] as i32) as u16
    }

    /// The picture whose position is the least `far`.
    fn nearest(&self, far: impl Fn(u16) -> f64) -> usize {
        (0..self.positions.len()).min_by(|&a, &b| far(self.positions[a]).total_cmp(&far(self.positions[b]))).unwrap_or(0)
    }

    /// The window that shows `area` of the holder, in inches (left, top,
    /// width, height).
    pub fn window(&self, (left, from, width, height_in): (f64, f64, f64, f64)) -> Result<Window> {
        if ![left, from, width, height_in].iter().all(|v| v.is_finite()) || width <= 0.0 || height_in <= 0.0 {
            return Err(Error::Invalid("scan area is empty".into()));
        }
        let units = |inches: f64, most: u32| (inches * DPI as f64).round().clamp(0.0, most as f64);
        let grid = |v: f64| (v / GRID as f64).round() as u32 * GRID;
        let (x0, x1) = (grid(units(left, WIDTH)), grid(units(left + width, WIDTH)));
        // An even number of pixels at every resolution.
        let w = (x1 - x0) / 16 * 16;
        let (mut y0, y1) = (units(from, self.height()), units(from + height_in, self.height()));
        let mut h = grid(y1 - y0);
        if h > SEEN + SPARE {
            return Err(Error::Invalid(format!("an area {:.1} mm high: this scanner sees {:.1} mm at once, one picture at a time", (y1 - y0) / DPI as f64 * 25.4, SEEN as f64 / DPI as f64 * 25.4)));
        }
        if w == 0 || h == 0 {
            return Err(Error::Invalid("scan area is empty".into()));
        }
        if h > SEEN {
            y0 += (h - SEEN) as f64 / 2.0;
            h = SEEN;
        }
        let centre = y0 + h as f64 / 2.0;
        let i = self.nearest(|p| (self.top(p) + SEEN as f64 / 2.0 - centre).abs());
        // Between two pictures, the carriage goes just as far as needed.
        let (first, last) = ((y0 + h as f64 - SEEN as f64) / STEP, y0 / STEP);
        let step = (self.positions[i] - self.positions[0]) as f64;
        let step = if step > last { last.floor() } else if step < first { first.ceil() } else { step };
        let position = self.positions[0] + step.clamp(0.0, (self.last() - self.positions[0]) as f64) as u16;
        let y = grid((self.top(position) + SEEN as f64 - y0 - h as f64).clamp(0.0, (SEEN - h) as f64));
        Ok(Window { position, x: WIDTH - x0 - w, y: y.min(SEEN - h), width: w, lines: h + 2 * COLOR_LINES })
    }

    /// The pieces of an area in inches; `None` when a window shows it.
    /// Bars are between slides: none there is in pieces.
    pub fn pieces(&self, (_, from, _, height_in): (f64, f64, f64, f64)) -> Result<Option<Pieces>> {
        let units = |inches: f64| (inches * DPI as f64).round().clamp(0.0, self.height() as f64) as u32;
        if !self.paired || !(from.is_finite() && height_in.is_finite()) {
            return Ok(None);
        }
        let (y0, y1) = (units(from), units(from + height_in));
        if y1.saturating_sub(y0) <= SEEN + SPARE {
            return Ok(None);
        }
        // Its margins are cut off, at both ends.
        let over = (y1 - y0).saturating_sub(LONGEST);
        if over > SPARE {
            return Err(Error::Invalid(format!("an area {:.1} mm high: a panoramic picture is {:.1} mm at most", (y1 - y0) as f64 / DPI as f64 * 25.4, LONGEST as f64 / DPI as f64 * 25.4)));
        }
        let (y0, y1) = (y0 + over / 2, y1 - over.div_ceil(2));
        // On a step of the carriage; high enough for the last piece to be too.
        let lowest = self.height() - SEEN;
        let first = (y0 / 25 * 25).min(lowest / 25 * 25);
        let span = (y1 - SEEN - first).div_ceil(PIECE_STEP) * PIECE_STEP;
        let (first, span) = if first + span > lowest { (lowest.saturating_sub(span) / 25 * 25, span) } else { (first, span) };
        let n = span.div_ceil(SEEN - SHARED).max(1);
        let tops = (0..=n).map(|i| first + (span * i / n + PIECE_STEP / 2) / PIECE_STEP * PIECE_STEP).collect();
        let grid = |v: u32| v / GRID * GRID;
        Ok(Some(Pieces { tops, from: first + grid(y0 - first), height: grid(y1 - y0) }))
    }
}

/// A window to scan: the carriage's position, and the place in the picture
/// as the scanner counts, the lines for the later colors included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub position: u16,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub lines: u32,
}

/// The pieces that an area longer than a window is scanned in, along the
/// film, and where it begins in them, all in units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pieces {
    /// The tops of the pieces, each of the whole height seen.
    pub tops: Vec<u32>,
    /// The area's top and height.
    pub from: u32,
    pub height: u32,
}

impl Pieces {
    /// The area of a piece, `area` across, in inches.
    pub fn area(&self, i: usize, area: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
        (area.0, self.tops[i] as f64 / DPI as f64, area.2, SEEN as f64 / DPI as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_for_each_picture() {
        for (i, &p) in STRIP.positions.iter().enumerate() {
            let at = STRIP.top(p) / 4000.0;
            let w = STRIP.window((0.0, at, 1.0, SEEN as f64 / 4000.0)).unwrap();
            assert_eq!(w, STRIP.whole(i));
            assert_eq!(STRIP.focus_for(&w), STRIP.focus_at[i]);
            // A part of it, near the end of the picture: the scanner's start.
            let w = STRIP.window((0.1, at + 1.0, 0.8, 0.4)).unwrap();
            assert_eq!((w.position, w.x, w.width, w.lines), (p, 400, 3200, 1616));
            assert!(w.y.abs_diff(SEEN - 4000 - 1600) <= 4, "{w:?}");
        }
    }

    /// Four slides, opaque between them.
    #[test]
    fn slides() {
        let p = SLIDES.pictures();
        assert_eq!((p.areas.len(), p.wide.len(), SLIDES.height()), (4, 0, 35063));
        for (i, &area) in p.areas.iter().enumerate() {
            let w = SLIDES.window(area).unwrap();
            assert!(w == SLIDES.whole(i) && SLIDES.focus_for(&w) == SLIDES.focus_at[i], "{w:?}");
        }
        let long = (0.0, 0.0, 1.0, 2.6);
        assert_eq!(SLIDES.pieces(long).unwrap(), None);
        assert!(SLIDES.window(long).is_err());
        assert!(Holder::told(2, 4) == Some(&SLIDES) && Holder::told(1, 6) == Some(&STRIP) && Holder::told(2, 6).is_none());
    }

    #[test]
    fn areas_beyond_a_window() {
        // Longer than it by its margins: cut at both ends.
        assert_eq!(STRIP.window((-0.1, 1.4, 2.0, 1.6)).unwrap().lines, LINES);
        assert!(STRIP.window((0.0, 0.0, 1.0, 3.0)).unwrap_err().to_string().contains("one picture at a time"));
        for empty in [(0.0, 0.0, 0.0, 1.0), (2.0, 0.0, 1.0, 1.0), (0.0, 50.0, 1.0, 1.0), (0.0, f64::NAN, 1.0, 1.0)] {
            assert!(STRIP.window(empty).is_err(), "{empty:?}");
        }
    }

    #[test]
    fn a_panoramic_picture_in_pieces() {
        let p = STRIP.pictures();
        assert_eq!(p.wide.len(), 3);
        for (k, area) in p.wide.iter().enumerate() {
            let pieces = STRIP.pieces(*area).unwrap().unwrap();
            let (a, b) = (STRIP.top(STRIP.positions[2 * k]) as u32, STRIP.top(STRIP.positions[2 * k + 1]) as u32);
            assert_eq!((pieces.tops.first(), pieces.tops.last(), pieces.tops.len()), (Some(&a), Some(&b), 3));
            assert_eq!((pieces.from, pieces.height), (a, LONGEST));
        }
        // A window shows an ordinary picture.
        assert_eq!(STRIP.pieces(p.areas[2]).unwrap(), None);
        assert_eq!(STRIP.pieces((0.0, f64::NAN, 1.0, 1.0)).unwrap(), None);
        assert!(STRIP.pieces((0.0, 0.0, 1.0, 3.3)).unwrap_err().to_string().contains("panoramic"));
        // An XPan's takes two; wherever it is, all of it is seen.
        for k in 0..500 {
            let (from, h) = (k as f64 * 0.013, 65.0 / 25.4);
            let area = (0.1, from, 0.8, h);
            let Some(p) = STRIP.pieces(area).unwrap() else { continue };
            assert_eq!(p.tops.len(), 2 + (p.tops[p.tops.len() - 1] - p.tops[0] > SEEN - SHARED) as usize, "{p:?}");
            for t in p.tops.windows(2) {
                assert!(t[0] + SEEN >= t[1] + SHARED - PIECE_STEP && (t[1] - t[0]) % PIECE_STEP == 0, "{p:?}");
            }
            let (end, asked) = (p.tops[p.tops.len() - 1] + SEEN, ((from * 4000.0) as u32).min(STRIP.height()));
            assert!(p.from.abs_diff(asked) <= 32 && p.from + p.height <= end, "{p:?} at {asked}");
            for (i, &t) in p.tops.iter().enumerate() {
                let w = STRIP.window(p.area(i, area)).unwrap();
                assert_eq!((STRIP.top(w.position), w.y, w.lines), (t as f64, 0, LINES), "{p:?}");
            }
        }
    }

    /// Whatever is asked, the carriage stays between the positions known, and
    /// the window in what it can see.
    #[test]
    fn never_out_of_the_holder() {
        for k in 0..2000 {
            let y = k as f64 * 0.005 - 0.3;
            for h in [0.1, 0.7, 1.45, 1.6] {
                let Ok(w) = STRIP.window((0.02, y, 0.95, h)) else { continue };
                assert!((STRIP.positions[0]..=STRIP.last()).contains(&w.position) && w.y + w.lines <= LINES && w.x + w.width <= WIDTH, "{w:?}");
                assert!(STRIP.focus_for(&w) >= STRIP.focus_at[0] && STRIP.focus_for(&w) <= STRIP.last());
                if y >= 0.0 && y + h < STRIP.height() as f64 / 4000.0 && h < 1.47 {
                    let y0 = STRIP.top(w.position) + (SEEN - w.y - (w.lines - 16)) as f64;
                    assert!((y0 - y * 4000.0).abs() < 17.0, "{y} {h}: {w:?} is at {y0}");
                }
            }
        }
    }
}
