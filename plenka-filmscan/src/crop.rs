// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Where the picture is in a frame scan.
//!
//! `scan-frames` scans each frame with a margin, so its edges show what
//! surrounds the picture: the holder (opaque, with some stray light) and
//! clear film between frames. A border line is flat, where a picture line
//! has texture, and it is denser than all of the picture's middle (the
//! holder) or clearer (the film between frames): a flat sky at the edge
//! goes on into the picture, at levels the middle has too, and is kept.
//! [`picture_bounds`] trims, from each side, the border lines from the
//! edge, up to [`MAX_TRIM_MM`]; a slightly skewed edge makes a line or two
//! uneven inside the border: short gaps are allowed.
//!
//! Where the picture meets clear film, its own edge is found instead
//! ([`crate::deskew::edges`]): the innermost straight edge with even clear
//! film outside. It places the side even when the picture's shadows are as
//! clear as the film, which the levels cannot tell apart, and the roll's
//! picture size is taken from the frames with both edges found that way.
//!
//! Around a slide's picture the film is unexposed, so opaque: the edge is
//! the innermost one with even dark film outside, and border lines are
//! dark (or open glass, past the end of the film).

use crate::frames::{Film, Rect};
use crate::negative::unblack;
use rayon::prelude::*;

/// Most trimmed from each side, in mm: the scan margin, the frame edge and
/// the rebate between frames.
pub const MAX_TRIM_MM: f64 = 2.5;
/// How much further the picture's own edge is searched where none is nearer: 35 mm film
/// photographed with a camera over its whole width, perforations included, has 5.5 mm there.
pub(crate) const FURTHER_MM: f64 = 3.2;
/// The same on slides: their dark rebate is told from the picture more
/// surely, and an end of film may show the whole of it.
const MAX_TRIM_SLIDE_MM: f64 = 8.0;

pub(crate) fn max_trim_mm(film: Film) -> f64 {
    match film {
        Film::Negative => MAX_TRIM_MM,
        Film::Positive => MAX_TRIM_SLIDE_MM,
    }
}
/// Extra trimmed past the last border line, for the soft edge, in mm.
const SOFT_EDGE_MM: f64 = 0.2;
/// Largest uneven stretch inside a border (a skewed edge), in mm.
const GAP_MM: f64 = 0.3;
/// The same on slides: the end of the film, cut askew over open glass.
const GAP_SLIDE_MM: f64 = 1.5;
/// Largest standard deviation along a border line, as a fraction of the
/// film base: border lines measure under 0.02, picture lines 0.03 to 0.2.
const FLAT: f32 = 0.025;
/// On slides, whose dark borders all vary little: as a fraction of the
/// line's level, above the scanner's noise.
const FLAT_SLIDE: f32 = 0.25;
const NOISE: f32 = 0.001;
/// Share of the picture's middle allowed beyond a border line's level, at
/// each end (noise, a speck).
const OUTSIDE: f64 = 0.002;
/// How far beyond the picture's levels a border line lies: denser than
/// `DENSER` times its densest, or clearer than `CLEARER` times its clearest.
const DENSER: f32 = 0.9;
const CLEARER: f32 = 1.02;
/// Largest difference from the roll's picture size, in mm, for a frame's
/// two edges to be believed.
const SIZE_TOLERANCE_MM: f64 = 0.2;

/// Film base per channel: the brightest film (99.9th percentile of what is
/// not open glass), as [`crate::negative`] measures it.
pub(crate) fn bases(planes: &[&[f32]], black: &[f32], step: usize) -> Vec<f32> {
    planes
        .iter()
        .zip(black)
        .map(|(p, &b)| {
            let mut v: Vec<f32> = p.iter().step_by(step).map(|&t| unblack(t, b)).filter(|&t| t < 0.995).collect();
            if v.is_empty() {
                return 1.0;
            }
            v.sort_by(|a, b| a.total_cmp(b));
            v[((v.len() - 1) as f64 * 0.999) as usize].max(1e-3)
        })
        .collect()
}

/// The borders found around the picture in one frame scan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Borders {
    pub width: usize,
    pub height: usize,
    pub dpi: f64,
    /// Pixels to trim from the left, right, top and bottom; `None` where no
    /// border was found.
    pub sides: [Option<usize>; 4],
    /// Which sides were placed by the picture's own edge against clear
    /// film (see [`crate::deskew::edges`]), rather than by flat lines,
    /// which can leave the film's rebate.
    pub at_edge: [bool; 4],
    /// Pixels trimmed at least, where the holder covers the picture's edge
    /// (see [`crate::deskew::Side::holder`]): the picture is never placed
    /// past it, whatever the roll's picture size.
    pub holder: [Option<usize>; 4],
    /// Negatives or slides.
    pub film: Film,
}

impl Borders {
    /// The picture from this frame alone: the borders found trimmed.
    pub fn rect(&self) -> Rect {
        self.place((None, None))
    }

    /// The picture, `size` (width, height in mm) being the roll's picture
    /// size (see [`picture_size`]). On each axis:
    /// - both edges found and the size right: as found;
    /// - both found but the picture too small (a flat sky taken for a
    ///   border): the smaller trim kept, the other edge at the size;
    /// - both found but the picture too large (the film's rebate left in):
    ///   the picture's own edge kept, the other at the size; with neither
    ///   or both such, the excess shared;
    /// - one edge found: the other at the size from it;
    /// - none: the size centred (`scan-frames` centres its margin).
    ///
    /// A side placed by the size is not trimmed further than the picture's own edge is
    /// searched.
    pub fn place(&self, size: (Option<f64>, Option<f64>)) -> Rect {
        let px = self.dpi / 25.4;
        let max = ((max_trim_mm(self.film) + if self.film == Film::Negative { FURTHER_MM + crate::deskew::MARGIN_MM + SOFT_EDGE_MM } else { 0.0 }) * px) as usize;
        let tol = SIZE_TOLERANCE_MM * px;
        let axis = |n: usize, a: Option<usize>, b: Option<usize>, exact: (bool, bool), size: Option<f64>| -> (usize, usize) {
            let fits = |t: f64| (t >= 0.0 && t <= max as f64).then_some(t.round() as usize);
            let Some(s) = size.map(|s| s * px) else { return (a.unwrap_or(0), b.unwrap_or(0)) };
            let rest = n as f64 - s;
            match (a, b) {
                (Some(a), Some(b)) if (n - a - b) as f64 > s + tol => match exact {
                    (true, false) => (a, fits(rest - a as f64).unwrap_or(b)),
                    (false, true) => (fits(rest - b as f64).unwrap_or(a), b),
                    _ => {
                        let extra = (n - a - b) as f64 - s;
                        match (fits(a as f64 + extra / 2.0), fits(b as f64 + extra / 2.0)) {
                            (Some(a2), Some(b2)) => (a2, b2),
                            _ => (a, b),
                        }
                    }
                },
                (Some(a), Some(b)) if (n - a - b) as f64 >= s - tol => (a, b),
                (Some(a), Some(b)) if a <= b => (a, fits(rest - a as f64).unwrap_or(b)),
                (Some(a), Some(b)) => (fits(rest - b as f64).unwrap_or(a), b),
                (Some(a), None) => (a, fits(rest - a as f64).unwrap_or(0)),
                (None, Some(b)) => (fits(rest - b as f64).unwrap_or(0), b),
                (None, None) => fits(rest / 2.0).map_or((0, 0), |t| (t, (rest - t as f64).round().max(0.0) as usize)),
            }
        };
        let [l, r, t, b] = self.sides;
        let e = self.at_edge;
        let (left, right) = axis(self.width, l, r, (e[0], e[1]), size.0);
        let (top, bottom) = axis(self.height, t, b, (e[2], e[3]), size.1);
        let [hl, hr, ht, hb] = self.holder.map(|v| v.unwrap_or(0));
        let (left, right, top, bottom) = (left.max(hl), right.max(hr), top.max(ht), bottom.max(hb));
        if left + right >= self.width || top + bottom >= self.height {
            return Rect { x: 0, y: 0, width: self.width, height: self.height };
        }
        Rect { x: left, y: top, width: self.width - left - right, height: self.height - top - bottom }
    }
}

/// The picture size of a roll, width and height in mm: the median over the
/// frames where both edges of that axis were found (at least two frames),
/// the frames whose two edges are the picture's own when there are two of
/// them. All frames of a roll come from one camera gate.
pub fn picture_size(frames: &[Borders]) -> (Option<f64>, Option<f64>) {
    let median = |v: &mut Vec<f64>| {
        v.sort_by(|a, b| a.total_cmp(b));
        (v.len() >= 2).then(|| v[v.len() / 2])
    };
    let mm = |b: &Borders, n: usize, i: usize| match (b.sides[i], b.sides[i + 1]) {
        (Some(a), Some(c)) if a + c < n => Some((n - a - c) as f64 * 25.4 / b.dpi),
        _ => None,
    };
    let axis = |n: fn(&Borders) -> usize, i: usize| {
        let exact: Vec<f64> = frames.iter().filter(|b| b.at_edge[i] && b.at_edge[i + 1]).filter_map(|b| mm(b, n(b), i)).collect();
        let mut v = if exact.len() >= 2 { exact } else { frames.iter().filter_map(|b| mm(b, n(b), i)).collect() };
        median(&mut v)
    };
    (axis(|b| b.width, 0), axis(|b| b.height, 2))
}

/// The borders around the picture in a frame scan of `w` x `h` pixels at
/// `dpi`: linear transmission planes (1 or 3) with the scanner's `black`
/// level per channel.
pub fn borders(planes: &[&[f32]], w: usize, h: usize, dpi: f64, black: &[f32], film: Film) -> Borders {
    borders_with(planes, w, h, dpi, black, film, None)
}

/// [`borders`], with the scan's [`crate::deskew::sides`] when already
/// found (on these very planes: a frame not straightened), not searched
/// again.
pub fn borders_with(planes: &[&[f32]], w: usize, h: usize, dpi: f64, black: &[f32], film: Film, found: Option<&[crate::deskew::Side; 4]>) -> Borders {
    let none = Borders { width: w, height: h, dpi, sides: [None; 4], at_edge: [false; 4], holder: [None; 4], film };
    if w < 20 || h < 20 || planes.is_empty() {
        return none;
    }
    let px_per_mm = dpi / 25.4;
    // Lines are measured on every `step`th pixel: about 150 dpi is plenty.
    let step = ((dpi / 150.0).floor() as usize).max(1);
    let bases = if film == Film::Positive { vec![1.0; planes.len()] } else { bases(planes, black, step * step) };
    // A pixel's transmission relative to the film base, channels averaged.
    let at = |x: usize, y: usize| -> f32 {
        let i = y * w + x;
        planes.iter().enumerate().map(|(c, p)| unblack(p[i], black[c]) / bases[c]).sum::<f32>() / planes.len() as f32
    };
    // The levels of the picture's middle 60% x 60%.
    let mut middle: Vec<f32> =
        (h / 5..h * 4 / 5).step_by(step).flat_map(|y| (w / 5..w * 4 / 5).step_by(step).map(move |x| (x, y))).map(|(x, y)| at(x, y)).collect();
    middle.sort_by(|a, b| a.total_cmp(b));
    let q = |f: f64| middle[((middle.len() - 1) as f64 * f) as usize];
    let (lo, hi) = (q(OUTSIDE), q(1.0 - OUTSIDE));
    // A border line varies little along its middle 60%, at a level the
    // picture does not reach.
    let flat = |pixels: &mut dyn Iterator<Item = (usize, usize)>| -> bool {
        let (mut n, mut sum, mut sq) = (0.0f32, 0.0f32, 0.0f32);
        for (x, y) in pixels {
            let v = at(x, y);
            n += 1.0;
            sum += v;
            sq += v * v;
        }
        let mean = sum / n.max(1.0);
        let even = if film == Film::Positive { FLAT_SLIDE * mean + NOISE } else { FLAT };
        (sq / n.max(1.0) - mean * mean).max(0.0).sqrt() < even && (mean < DENSER * lo || mean > CLEARER * hi)
    };
    let col = |x: usize| flat(&mut (h / 5..h * 4 / 5).step_by(step).map(|y| (x, y)));
    let row = |y: usize| flat(&mut (w / 5..w * 4 / 5).step_by(step).map(|x| (x, y)));
    let max = (max_trim_mm(film) * px_per_mm) as usize;
    let soft = (SOFT_EDGE_MM * px_per_mm).ceil() as usize;
    let gap_max = (if film == Film::Positive { GAP_SLIDE_MM } else { GAP_MM } * px_per_mm) as usize;
    // From one side: the last flat line before an uneven stretch longer
    // than a skewed edge (the picture), plus the soft edge.
    let trim = |is_flat: &dyn Fn(usize) -> bool, n: usize, from_end: bool| -> Option<usize> {
        let limit = max.min(n / 4);
        let (mut last, mut gap) = (None, 0);
        let mut k = 0;
        while k < limit {
            if is_flat(if from_end { n - 1 - k } else { k }) {
                last = Some(k);
                gap = 0;
            } else {
                gap += step;
                if gap > gap_max {
                    break;
                }
            }
            k += step;
        }
        last.map(|l| (l + step + soft).min(limit))
    };
    // Where the picture's edge against clear film is found, it places the
    // side; elsewhere (the holder right against the picture), the flat
    // lines do.
    // Where the holder covers the picture's edge, the side is at least
    // past the holder's edge.
    let found = match found {
        Some(f) => *f,
        None => crate::deskew::sides(planes, w, h, dpi, black, film),
    };
    let past = |e: Option<crate::deskew::Edge>, most: usize| e.map(|e| (e.inner().ceil() as usize + soft).min(most));
    let holder: [Option<usize>; 4] = std::array::from_fn(|i| {
        let n = if i < 2 { w } else { h };
        past(found[i].holder, max.min(n / 4))
    });
    // The picture's own edge is searched further than the flat lines: where it is seen, all
    // that is outside goes.
    let side = |i: usize, n: usize, flat: Option<usize>| match past(found[i].clear, n / 4) {
        Some(s) => Some(s),
        None => match (flat, holder[i]) {
            (Some(f), Some(hd)) => Some(f.max(hd)),
            (f, hd) => f.or(hd),
        },
    };
    Borders {
        at_edge: std::array::from_fn(|i| found[i].clear.is_some()),
        sides: [
            side(0, w, trim(&col, w, false)),
            side(1, w, trim(&col, w, true)),
            side(2, h, trim(&row, h, false)),
            side(3, h, trim(&row, h, true)),
        ],
        holder,
        ..none
    }
}

/// `plane` (`w` wide) cut to `r`.
pub fn crop_plane(plane: &[f32], w: usize, r: Rect) -> Vec<f32> {
    let mut out = Vec::with_capacity(r.width * r.height);
    for y in r.y..r.y + r.height {
        out.extend_from_slice(&plane[y * w + r.x..y * w + r.x + r.width]);
    }
    out
}

/// The rectangle `r` of the scan (`w` x `h`) turned by `degrees`
/// (positive: clockwise on screen) about its centre: each pixel sampled
/// back through the rotation from `plane`, bilinear; outside the scan, the
/// nearest edge pixel. At 0°, [`crop_plane`].
pub fn cut_turned(plane: &[f32], w: usize, h: usize, r: Rect, degrees: f64) -> Vec<f32> {
    cut_turned_all(&[plane], w, h, r, degrees).remove(0)
}

/// [`cut_turned`] of a frame's planes, read together.
pub fn cut_turned_all(planes: &[&[f32]], w: usize, h: usize, r: Rect, degrees: f64) -> Vec<Vec<f32>> {
    if degrees == 0.0 {
        return planes.par_iter().map(|p| crop_plane(p, w, r)).collect();
    }
    let (s, c) = degrees.to_radians().sin_cos();
    crate::bilinear::resampled(planes, w, h, r, crate::bilinear::Way::Turn { s, c })
}

/// How much a rectangle of the turned scan, `rect` (left, top, right,
/// bottom), must be scaled about its centre (1 at most) so that it lies
/// within `region` (the same, in the scan before it is turned) turned by
/// `degrees` about `centre`: no corner of it then shows what is outside
/// `region`. 0 when its centre is already outside.
pub fn turned_fit_scale(rect: [f64; 4], region: [f64; 4], centre: (f64, f64), degrees: f64) -> f64 {
    let (s, c) = degrees.to_radians().sin_cos();
    // Back into the scan before it was turned.
    let back = |x: f64, y: f64| {
        let (dx, dy) = (x - centre.0, y - centre.1);
        (centre.0 + c * dx + s * dy, centre.1 - s * dx + c * dy)
    };
    let (mx, my) = ((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0);
    let (hx, hy) = ((rect[2] - rect[0]) / 2.0, (rect[3] - rect[1]) / 2.0);
    let m = back(mx, my);
    let mut k: f64 = 1.0;
    for (ux, uy) in [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)] {
        // A corner at `m + k (ax, ay)`, within the region on each axis.
        let (ax, ay) = (c * ux + s * uy, -s * ux + c * uy);
        for (p, a, lo, hi) in [(m.0, ax, region[0], region[2]), (m.1, ay, region[1], region[3])] {
            if p < lo || p > hi {
                return 0.0;
            }
            if a > 1e-12 {
                k = k.min((hi - p) / a);
            } else if a < -1e-12 {
                k = k.min((lo - p) / a);
            }
        }
    }
    k.clamp(0.0, 1.0)
}

/// `r`, a rectangle of the scan (`w` x `h`) turned by `degrees`, shrunk
/// about its centre, its proportions kept, until it lies within `region`
/// (in the scan before it is turned; see [`turned_fit_scale`]). At 0°,
/// `r` unchanged.
pub fn fit_turned(r: Rect, region: Rect, w: usize, h: usize, degrees: f64) -> Rect {
    if degrees == 0.0 || r.width == 0 || r.height == 0 {
        return r;
    }
    // Pixel centres: the rectangle's run from x to x + width - 1.
    let edges = |q: Rect| [q.x as f64, q.y as f64, (q.x + q.width) as f64 - 1.0, (q.y + q.height) as f64 - 1.0];
    let centre = ((w as f64 - 1.0) / 2.0, (h as f64 - 1.0) / 2.0);
    let k = turned_fit_scale(edges(r), edges(region), centre, degrees);
    if k >= 1.0 {
        return r;
    }
    let width = ((r.width as f64 - 1.0) * k).floor() as usize + 1;
    let height = ((r.height as f64 - 1.0) * k).floor() as usize + 1;
    Rect { x: r.x + (r.width - width) / 2, y: r.y + (r.height - height) / 2, width, height }
}

/// The largest rectangle within `r`, centered in it, whose long side is
/// `long_over_short` times its short one, turned as `r` is (a square `r`
/// gives a landscape one). `r` already at that ratio, to the pixel, is
/// given back unchanged.
pub fn fit_ratio(r: Rect, long_over_short: f64) -> Rect {
    let wide = r.width >= r.height;
    let (long, short) = if wide { (r.width, r.height) } else { (r.height, r.width) };
    let k = long_over_short.max(1.0);
    let (mut l, mut s) = (long, short);
    if (long as f64) > short as f64 * k {
        l = ((short as f64 * k).round() as usize).clamp(1, long);
    } else {
        s = ((long as f64 / k).round() as usize).clamp(1, short);
    }
    let (width, height) = if wide { (l, s) } else { (s, l) };
    Rect { x: r.x + (r.width - width) / 2, y: r.y + (r.height - height) / 2, width, height }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The picture in a frame scan, from that frame alone.
    fn picture_bounds(planes: &[&[f32]], w: usize, h: usize, dpi: f64, black: &[f32], film: Film) -> Rect {
        borders(planes, w, h, dpi, black, film).rect()
    }

    #[test]
    fn a_turned_cut_at_no_angle_is_the_plain_cut() {
        let (w, h) = (40, 30);
        let p: Vec<f32> = (0..w * h).map(|i| (i % 97) as f32).collect();
        let r = Rect { x: 5, y: 7, width: 20, height: 11 };
        assert_eq!(cut_turned(&p, w, h, r, 0.0), crop_plane(&p, w, r));
    }

    #[test]
    fn turned_and_back_is_the_same_in_the_middle() {
        let (w, h) = (120, 90);
        let p: Vec<f32> = (0..w * h).map(|i| ((i % w) as f32 * 0.05).sin() + ((i / w) as f32 * 0.07).cos()).collect();
        let whole = Rect { x: 0, y: 0, width: w, height: h };
        let there = cut_turned(&p, w, h, whole, 3.0);
        let back = cut_turned(&there, w, h, whole, -3.0);
        for y in 30..60 {
            for x in 40..80 {
                assert!((back[y * w + x] - p[y * w + x]).abs() < 0.02, "{x},{y}");
            }
        }
        // Turned clockwise: a point right of the centre goes down.
        let mut dot = vec![0.0f32; w * h];
        dot[45 * w + 100] = 1.0;
        let t = cut_turned(&dot, w, h, whole, 10.0);
        let (at, _) = t.iter().enumerate().fold((0, 0.0), |b, (i, &v)| if v > b.1 { (i, v) } else { b });
        assert!(at / w > 45 && at % w < 100, "{}, {}", at % w, at / w);
    }

    #[test]
    fn a_turned_picture_shrinks_into_the_region() {
        let r = |x, y, width, height| Rect { x, y, width, height };
        let whole = r(0, 0, 101, 101);
        // No angle: unchanged, even past the region.
        assert_eq!(fit_turned(r(0, 0, 101, 101), r(10, 10, 50, 50), 101, 101, 0.0), r(0, 0, 101, 101));
        // A square turned by 45° fits in its own square shrunk by sqrt 2.
        let f = fit_turned(whole, whole, 101, 101, 45.0);
        assert!((f.width as f64 - 1.0 - 100.0 / 2f64.sqrt()).abs() <= 1.0 && f.width == f.height, "{f:?}");
        assert_eq!((f.x + f.width / 2, f.y + f.height / 2), (50, 50));
        // Both ways alike; proportions kept.
        let a = fit_turned(r(0, 20, 101, 61), r(0, 20, 101, 61), 101, 101, 3.0);
        let b = fit_turned(r(0, 20, 101, 61), r(0, 20, 101, 61), 101, 101, -3.0);
        assert_eq!(a, b);
        assert!(a.width < 101 && ((a.width as f64 - 1.0) / (a.height as f64 - 1.0) - 100.0 / 60.0).abs() < 0.05, "{a:?}");
        // Already within the turned region: unchanged.
        assert_eq!(fit_turned(r(40, 40, 21, 21), whole, 101, 101, 10.0), r(40, 40, 21, 21));
    }

    #[test]
    fn a_ratio_is_fitted_centered_and_turned_as_the_rectangle() {
        let r = |x, y, width, height| Rect { x, y, width, height };
        // Landscape 36 x 30 at 3:2: the height gives way.
        assert_eq!(fit_ratio(r(10, 20, 36, 30), 1.5), r(10, 23, 36, 24));
        // Portrait: the same ratio, turned.
        assert_eq!(fit_ratio(r(10, 20, 30, 36), 1.5), r(13, 20, 24, 36));
        // Too long for the ratio: the long side gives way.
        assert_eq!(fit_ratio(r(0, 0, 100, 40), 1.5), r(20, 0, 60, 40));
        // Already at the ratio: unchanged.
        assert_eq!(fit_ratio(r(5, 5, 60, 40), 1.5), r(5, 5, 60, 40));
        // A square at 1:1 stays; a square at 3:2 becomes landscape.
        assert_eq!(fit_ratio(r(0, 0, 50, 50), 1.0), r(0, 0, 50, 50));
        assert_eq!(fit_ratio(r(0, 0, 60, 60), 1.5), r(0, 10, 60, 40));
        // Never empty.
        assert_eq!(fit_ratio(r(0, 0, 1, 1), 10.0).width, 1);
    }

    /// A 300 dpi frame, 120 x 90 px: a textured picture with clear film
    /// (base 0.8) on the left, the holder at the bottom. The sky is flat,
    /// along the top and down into the picture on the left.
    fn frame(sky_top: bool) -> (Vec<f32>, usize, usize) {
        let (w, h) = (120, 90);
        let plane = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let texture = ((x * 7 + y * 13) % 17) as f32 / 17.0;
                if x < 12 {
                    0.8
                } else if y >= h - 10 {
                    0.0008
                } else if sky_top && (y < 15 || (x < 60 && y < 50)) {
                    // A burnt-out sky: dense and flat, but not opaque.
                    0.02
                } else {
                    0.1 + 0.5 * texture
                }
            })
            .collect();
        (plane, w, h)
    }

    /// A slide: dark film around the picture, up to 5 mm of it, open glass
    /// past the film's end; a dark corner of the picture stays.
    #[test]
    fn trims_a_slide_s_dark_rebate() {
        let (w, h, dpi) = (600, 500, 300.0);
        let p: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let grain = 1.0 + 0.1 * ((x * 7 + y * 13) % 5) as f32 / 5.0;
                match (x, y) {
                    (_, y) if y > 488 => 1.0,
                    (x, y) if !(12..576).contains(&x) || !(30..430).contains(&y) => 0.007 * grain,
                    (x, y) if x < 150 && y > 350 => 0.02 * grain,
                    _ => (0.2 + 0.4 * ((x / 9 + y / 7) % 4) as f32 / 4.0) * grain,
                }
            })
            .collect();
        let r = picture_bounds(&[&p], w, h, dpi, &[0.0], Film::Positive);
        let near = |a: usize, b: usize| a.abs_diff(b) <= 4;
        assert!(near(r.x, 12) && near(r.x + r.width, 576) && near(r.y, 30) && near(r.y + r.height, 430), "{r:?}");
    }

    #[test]
    fn trims_film_and_holder() {
        let (p, w, h) = frame(false);
        let r = picture_bounds(&[&p], w, h, 300.0, &[0.0], Film::Negative);
        // 12 px of film and 10 of holder, each plus 3 px of soft edge (0.2 mm).
        assert_eq!(r, Rect { x: 15, y: 0, width: w - 15, height: h - 13 });
        let c = crop_plane(&p, w, r);
        assert_eq!(c.len(), r.width * r.height);
        assert!(c.iter().all(|&v| v > 0.05 && v < 0.7));
    }

    #[test]
    fn keeps_a_burnt_out_sky() {
        let (p, w, h) = frame(true);
        assert_eq!(picture_bounds(&[&p], w, h, 300.0, &[0.0], Film::Negative).y, 0);
    }

    #[test]
    fn the_roll_s_picture_size_places_missing_edges() {
        // 300 dpi: 11.8 px a mm. Three frames 200 x 150 px with a picture
        // of 180 x 130 px (15.2 x 11.0 mm).
        let b = |sides| Borders { width: 200, height: 150, dpi: 300.0, sides, at_edge: [false; 4], holder: [None; 4], film: Film::Negative };
        let roll = [
            b([Some(10), Some(10), Some(10), Some(10)]),
            b([Some(12), Some(8), Some(9), Some(11)]),
            b([Some(10), None, Some(25), Some(10)]),
        ];
        let size = picture_size(&roll);
        assert!((size.0.unwrap() - 180.0 * 25.4 / 300.0).abs() < 1e-9);
        assert!((size.1.unwrap() - 130.0 * 25.4 / 300.0).abs() < 1e-9);
        // The right edge at the size from the left one; the top was a flat
        // sky (picture 115 px): the bottom kept, the top at the size.
        assert_eq!(roll[2].place(size), Rect { x: 10, y: 10, width: 180, height: 130 });
        // Nothing found: centred.
        assert_eq!(b([None; 4]).place(size), Rect { x: 10, y: 10, width: 180, height: 130 });
        // One frame or none with both edges: no size.
        assert_eq!(picture_size(&roll[2..]), (None, None));
        assert_eq!(roll[2].rect(), Rect { x: 10, y: 25, width: 190, height: 115 });
        // Two frames whose edges were found on the picture itself give the
        // size, against more placed by the levels; one alone does not.
        let mut roll = vec![b([Some(20); 4]), b([Some(20); 4]), b([Some(10); 4]), b([Some(10); 4]), b([Some(10); 4])];
        let width = |r: &[Borders]| (picture_size(r).0.unwrap() * 300.0 / 25.4).round();
        roll[0].at_edge = [true; 4];
        assert_eq!(width(&roll), 180.0);
        roll[1].at_edge = [true; 4];
        assert_eq!(width(&roll), 160.0);
    }

    #[test]
    fn the_picture_s_edge_places_a_side_the_levels_cannot() {
        // 1000 dpi: holder 20 px, clear film to 60 px, then a picture whose
        // middle has highlights as clear as the film: the flat lines of
        // clear film are not "clearer than the picture", the edge is seen.
        let (w, h) = (1200, 900);
        let p: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let d = x.min(y).min(w - 1 - x).min(h - 1 - y);
                if d < 20 {
                    0.001
                } else if d < 60 {
                    0.8
                } else if (500..700).contains(&x) && (350..550).contains(&y) {
                    0.85
                } else {
                    0.35 + 0.1 * ((x as f32 * 0.07).sin() * (y as f32 * 0.05).cos())
                }
            })
            .collect();
        let b = borders(&[&p], w, h, 1000.0, &[0.0], Film::Negative);
        for (i, side) in b.sides.iter().enumerate() {
            let t = side.unwrap();
            assert!(b.at_edge[i] && (60..=72).contains(&t), "side {i}: {t}");
        }
    }

    /// Film photographed on a stand: along the bottom, perforations full of bare light, six
    /// times brighter than the film, then clear film up to the picture; on the right, clear
    /// film a little wider than the largest trim.
    #[test]
    fn perforations_do_not_hide_the_picture_s_edge() {
        // 1000 dpi, 39.4 px a mm: holes of 2.8 mm every 4.75, seen 0.6 mm deep.
        let (w, h) = (1400, 1000);
        let p: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let (right, up) = (w - 1 - x, h - 1 - y);
                if up < 8 {
                    0.001
                } else if up < 24 && x % 187 < 110 {
                    1.0
                } else if up < 55 || right < 103 || x < 50 || y < 50 {
                    0.16
                } else {
                    0.06 + 0.02 * ((x as f32 * 0.07).sin() * (y as f32 * 0.05).cos())
                }
            })
            .collect();
        let b = borders(&[&p], w, h, 1000.0, &[0.0], Film::Negative);
        assert_eq!(b.at_edge, [true; 4], "{b:?}");
        let [_, right, _, bottom] = b.sides.map(Option::unwrap);
        assert!((55..=66).contains(&bottom) && (103..=114).contains(&right), "{b:?}");
    }

    /// The whole width of the film in the frame: its edge, the perforations, then the picture
    /// 5.5 mm in. A side whose edge cannot be seen is placed by the picture's size.
    #[test]
    fn film_photographed_over_its_whole_width() {
        // 600 dpi, 23.6 px a mm: 40 x 35 mm.
        let (w, h) = (945, 827);
        let film = |dark: bool| -> Vec<f32> {
            (0..w * h)
                .map(|i| {
                    let (x, y) = (i % w, i / w);
                    let (across, along) = (y.min(h - 1 - y), x.min(w - 1 - x));
                    if (47..94).contains(&across) && x % 112 < 66 {
                        1.0
                    } else if across < 130 || along < 47 || (dark && y > h / 2) {
                        0.16
                    } else {
                        0.06 + 0.02 * ((x as f32 * 0.07).sin() * (y as f32 * 0.05).cos())
                    }
                })
                .collect()
        };
        let p = film(false);
        let b = borders(&[&p], w, h, 600.0, &[0.0], Film::Negative);
        assert_eq!(b.at_edge, [true; 4], "{b:?}");
        let r = b.rect();
        assert!((130..=138).contains(&r.y) && (130..=138).contains(&(h - r.y - r.height)), "{r:?}");
        // The lower half as clear as the film.
        let p = film(true);
        let b = borders(&[&p], w, h, 600.0, &[0.0], Film::Negative);
        assert!(!b.at_edge[3], "{b:?}");
        let placed = b.place((None, Some(r.height as f64 * 25.4 / 600.0)));
        assert!(placed.y.abs_diff(r.y) <= 2 && placed.height.abs_diff(r.height) <= 4, "{placed:?} {r:?}");
    }

    #[test]
    fn the_holder_over_the_picture_is_never_kept() {
        // 1000 dpi, as the V850's 120 holder on the left: black to 30 px,
        // its translucent ridges to 55, its lip's shadow to 90 (dark, uneven
        // down the side), then the picture. Elsewhere clear film.
        let (w, h) = (1200, 900);
        let p: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let d = y.min(w - 1 - x).min(h - 1 - y);
                if x < 30 {
                    0.001
                } else if x < 55 {
                    0.1 + 0.05 * ((x % 6) as f32 / 6.0)
                } else if x < 90 {
                    0.02 + 0.06 * (y as f32 / h as f32)
                } else if d < 20 {
                    0.001
                } else if d < 60 {
                    0.8
                } else {
                    0.35 + 0.1 * ((x as f32 * 0.07).sin() * (y as f32 * 0.05).cos())
                }
            })
            .collect();
        let b = borders(&[&p], w, h, 1000.0, &[0.0], Film::Negative);
        let left = b.sides[0].unwrap();
        assert!(!b.at_edge[0] && (90..=102).contains(&left), "{:?}", b);
        assert_eq!(b.holder[0], Some(left));
        assert!(b.holder[1..].iter().all(Option::is_none) && b.at_edge[1..].iter().all(|&e| e), "{:?}", b);
        // A roll's larger picture does not bring the shadow back.
        let size = Some(b.rect().width as f64 * 25.4 / 1000.0 + 1.0);
        assert_eq!(b.place((size, None)).x, left);
    }

    #[test]
    fn a_frame_without_border_is_kept() {
        let (w, h) = (100, 80);
        let p: Vec<f32> = (0..w * h).map(|i| 0.1 + 0.5 * ((i * 7 % 13) as f32 / 13.0)).collect();
        assert_eq!(picture_bounds(&[&p], w, h, 300.0, &[0.0], Film::Negative), Rect { x: 0, y: 0, width: w, height: h });
        // A blank frame has no picture to tell its border from.
        let clear = vec![0.8f32; w * h];
        assert_eq!(picture_bounds(&[&clear], w, h, 300.0, &[0.0], Film::Negative), Rect { x: 0, y: 0, width: w, height: h });
    }

    /// What is found may not be of the roll's size: which side is believed.
    #[test]
    fn a_picture_of_another_size_than_the_roll_s() {
        let b = |left, right, at_edge: [bool; 2]| Borders { width: 200, height: 150, dpi: 300.0, sides: [left, right, None, None], at_edge: [at_edge[0], at_edge[1], false, false], holder: [None; 4], film: Film::Negative };
        let size = (Some(180.0 * 25.4 / 300.0), None);
        let sides = |b: Borders| (b.place(size).x, 200 - b.place(size).x - b.place(size).width);
        // Too large, a side on the picture's own edge: the other follows it.
        assert_eq!(sides(b(Some(2), Some(6), [true, false])), (2, 18));
        assert_eq!(sides(b(Some(6), Some(2), [false, true])), (18, 2));
        // No side better than the other: what is too much is shared.
        assert_eq!(sides(b(Some(2), Some(6), [false, false])), (8, 12));
        // One side alone.
        assert_eq!(sides(b(Some(5), None, [false, false])), (5, 15));
        assert_eq!(sides(b(None, Some(5), [false, false])), (15, 5));
        // The holder over all of it, or hardly a scan: kept whole.
        let covered = Borders { holder: [Some(100), Some(100), None, None], ..b(Some(5), None, [false, false]) };
        assert_eq!(covered.place(size), Rect { x: 0, y: 0, width: 200, height: 150 });
        assert_eq!(borders(&[&[0.5; 100]], 10, 10, 300.0, &[0.0], Film::Negative).sides, [None; 4]);
    }

    #[test]
    fn a_picture_turned_out_of_the_scan_has_no_scale() {
        assert_eq!(turned_fit_scale([80.0, 80.0, 100.0, 100.0], [0.0, 0.0, 50.0, 50.0], (50.0, 50.0), 10.0), 0.0);
        assert_eq!(turned_fit_scale([20.0, 20.0, 30.0, 30.0], [0.0, 0.0, 50.0, 50.0], (25.0, 25.0), 10.0), 1.0);
    }
}
