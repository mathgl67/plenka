// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Where things are in the holder of a strip of six, and what is scanned of
//! it for an area asked. Lengths are in 1/4000 inch, "units" here.
//!
//! The scanner sees one picture at a time: the carriage goes to a position
//! (1/320 inch), then a window of at most [`LINES`] is scanned from there.
//! plenka's holder is the six windows one under the other, the first
//! picture at the top. The scanner's lines run towards the first picture:
//! an image is turned by half a turn ([`super::image`]).

use crate::scanner::Pictures;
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
/// The carriage's positions for the six pictures, and those where the focus
/// is searched on them.
pub const POSITIONS: [u16; 6] = [604, 1084, 1562, 2042, 2520, 3000];
pub const FOCUS_AT: [u16; 6] = [314, 794, 1268, 1748, 2224, 2696];
/// Units in a step of the carriage's position.
const STEP: f64 = 12.5;
/// Areas start and end on such multiples: whole pixels at every resolution.
const GRID: u32 = 8;
/// How much longer than a window an area may be: its ends are then cut off
/// (the margins around a picture found, over the holder's bars).
const SPARE: u32 = 800;

/// Resolutions scanned.
pub const RESOLUTIONS: [u32; 4] = [500, 1000, 2000, 4000];

/// The top of the picture at `position` in the holder.
fn top(position: u16) -> f64 {
    (position - POSITIONS[0]) as f64 * STEP
}

/// The holder's height.
pub fn height() -> u32 {
    top(POSITIONS[5]).round() as u32 + SEEN
}

/// What is read of the opaque holder: the median of a preview's (0.00058).
const BLACK: f32 = 0.0006;

/// The six pictures, each the whole of what is seen of it.
pub fn pictures() -> Pictures {
    let inches = |units: f64| units / DPI as f64;
    let areas = POSITIONS.iter().map(|&p| (0.0, inches(top(p)), inches(WIDTH as f64), inches(SEEN as f64))).collect();
    Pictures { areas, black: [BLACK; 3] }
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

impl Window {
    /// The whole picture `i`.
    pub fn whole(i: usize) -> Window {
        Window { position: POSITIONS[i], x: 0, y: 0, width: WIDTH, lines: LINES }
    }

    /// Where the focus is searched for it.
    pub fn focus_at(&self) -> u16 {
        let i = nearest(|i| (POSITIONS[i] as f64 - self.position as f64).abs());
        (FOCUS_AT[i] as i32 + self.position as i32 - POSITIONS[i] as i32) as u16
    }

    /// The window that shows `area` of the holder, in inches (left, top,
    /// width, height).
    pub fn of((left, from, width, height_in): (f64, f64, f64, f64)) -> Result<Window> {
        if ![left, from, width, height_in].iter().all(|v| v.is_finite()) || width <= 0.0 || height_in <= 0.0 {
            return Err(Error::Invalid("scan area is empty".into()));
        }
        let units = |inches: f64, most: u32| (inches * DPI as f64).round().clamp(0.0, most as f64);
        let grid = |v: f64| (v / GRID as f64).round() as u32 * GRID;
        let (x0, x1) = (grid(units(left, WIDTH)), grid(units(left + width, WIDTH)));
        // An even number of pixels at every resolution.
        let w = (x1 - x0) / 16 * 16;
        let (mut y0, y1) = (units(from, height()), units(from + height_in, height()));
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
        let i = nearest(|i| (top(POSITIONS[i]) + SEEN as f64 / 2.0 - centre).abs());
        // Between two pictures, the carriage goes just as far as needed.
        let (first, last) = ((y0 + h as f64 - SEEN as f64) / STEP, y0 / STEP);
        let step = (POSITIONS[i] - POSITIONS[0]) as f64;
        let step = if step > last { last.floor() } else if step < first { first.ceil() } else { step };
        let position = POSITIONS[0] + step.clamp(0.0, (POSITIONS[5] - POSITIONS[0]) as f64) as u16;
        let y = grid((top(position) + SEEN as f64 - y0 - h as f64).clamp(0.0, (SEEN - h) as f64));
        Ok(Window { position, x: WIDTH - x0 - w, y: y.min(SEEN - h), width: w, lines: h + 2 * COLOR_LINES })
    }
}

/// The picture `far` is the least for.
fn nearest(far: impl Fn(usize) -> f64) -> usize {
    (0..6).min_by(|&a, &b| far(a).total_cmp(&far(b))).unwrap_or(0)
}

/// The line of the holder's image at `dpi` where the picture `i` begins.
pub fn first_line(i: usize, dpi: u32) -> usize {
    (top(POSITIONS[i]) / (DPI / dpi) as f64).round() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_for_each_picture() {
        for (i, &p) in POSITIONS.iter().enumerate() {
            let at = top(p) / 4000.0;
            let w = Window::of((0.0, at, 1.0, SEEN as f64 / 4000.0)).unwrap();
            assert_eq!(w, Window::whole(i));
            assert_eq!(w.focus_at(), FOCUS_AT[i]);
            // A part of it, near the end of the picture: the scanner's start.
            let w = Window::of((0.1, at + 1.0, 0.8, 0.4)).unwrap();
            assert_eq!((w.position, w.x, w.width, w.lines), (p, 400, 3200, 1616));
            assert!(w.y.abs_diff(SEEN - 4000 - 1600) <= 4, "{w:?}");
        }
    }

    #[test]
    fn areas_beyond_a_window() {
        // Longer than it by its margins: cut at both ends.
        assert_eq!(Window::of((-0.1, 1.4, 2.0, 1.6)).unwrap().lines, LINES);
        assert!(Window::of((0.0, 0.0, 1.0, 3.0)).unwrap_err().to_string().contains("one picture at a time"));
        for empty in [(0.0, 0.0, 0.0, 1.0), (2.0, 0.0, 1.0, 1.0), (0.0, 50.0, 1.0, 1.0), (0.0, f64::NAN, 1.0, 1.0)] {
            assert!(Window::of(empty).is_err(), "{empty:?}");
        }
    }

    /// Whatever is asked, the carriage stays between the positions known, and
    /// the window in what it can see.
    #[test]
    fn never_out_of_the_holder() {
        for k in 0..2000 {
            let y = k as f64 * 0.005 - 0.3;
            for h in [0.1, 0.7, 1.45, 1.6] {
                let Ok(w) = Window::of((0.02, y, 0.95, h)) else { continue };
                assert!((POSITIONS[0]..=POSITIONS[5]).contains(&w.position) && w.y + w.lines <= LINES && w.x + w.width <= WIDTH, "{w:?}");
                assert!(w.focus_at() >= FOCUS_AT[0] && w.focus_at() <= POSITIONS[5]);
                if y >= 0.0 && y + h < height() as f64 / 4000.0 && h < 1.47 {
                    let y0 = top(w.position) + (SEEN - w.y - (w.lines - 16)) as f64;
                    assert!((y0 - y * 4000.0).abs() < 17.0, "{y} {h}: {w:?} is at {y0}");
                }
            }
        }
    }
}
