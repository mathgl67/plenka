// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Find film strips and frames in a transmission preview.
//!
//! Works on a linear luminance image of a whole holder area:
//!
//! 1. **Strips**: the holder is opaque, so strips are runs of columns where
//!    a good share of pixels let light through.
//! 2. **Frames**: inside a strip, rows between frames (and unexposed film)
//!    are uniform and sit at the film base level: the brightest uniform level
//!    on a negative, near black on a slide. The other rows are image.
//! 3. **Width**: within a frame's rows, columns that are mostly base level
//!    (the film rebate) are trimmed off.
//!
//! Strips run down the holder in the Epson V-series, which the steps above
//! are written for. Where none is seen that way, those of a holder that lays
//! them across (Expression 1680) are looked for on the preview transposed.

use crate::filter::percentile;
/// A single-channel linear image, values 0.0 (opaque) to 1.0 (full light).
#[derive(Debug, Clone)]
pub struct Gray {
    pub width: usize,
    pub height: usize,
    /// Pixels per inch.
    pub dpi: f64,
    pub data: Vec<f32>,
}

impl Gray {
    pub fn at(&self, x: usize, y: usize) -> f32 {
        self.data[y * self.width + x]
    }

    fn px(&self, mm: f64) -> usize {
        (mm / 25.4 * self.dpi).round().max(0.0) as usize
    }

    /// Rows for columns: what runs across runs down, from the same corner.
    fn transposed(&self) -> Gray {
        let data = (0..self.width).flat_map(|x| (0..self.height).map(move |y| self.at(x, y))).collect();
        Gray { width: self.height, height: self.width, dpi: self.dpi, data }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Film {
    /// Base is bright, gaps between frames are bright.
    Negative,
    /// Slides: gaps between frames are opaque.
    Positive,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub film: Film,
    /// Transmission under which a pixel counts as holder / opaque.
    pub opaque: f32,
    /// Transmission above which a pixel counts as open (no film at all).
    pub open: f32,
    /// In a holder with a window for each picture ([`windows`]), one without
    /// film is open but for this part of it, the darkest.
    pub open_but: f64,
    /// Narrowest strip, in mm.
    pub min_strip_mm: f64,
    /// Shortest frame, in mm.
    pub min_frame_mm: f64,
    /// Separator runs shorter than this inside an image are ignored, in mm.
    pub min_gap_mm: f64,
    /// Added around each frame (negative to crop inside), in mm.
    pub margin_mm: f64,
    /// The film's frame format, when known (`--frame-size`).
    pub frame_size: Option<FrameSize>,
}

/// A frame format: the picture's length along the film and width across
/// it, in mm (nominal: cameras differ by a millimetre or two).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameSize {
    pub along_mm: f64,
    pub across_mm: f64,
    /// Sheet film: one picture per sheet, in either orientation.
    pub sheet: bool,
}

/// Named formats: name, length along the film, width across, sheet film.
pub const FRAME_SIZES: &[(&str, f64, f64, bool)] = &[
    ("135", 36.0, 24.0, false),
    ("half", 18.0, 24.0, false),
    ("xpan", 65.0, 24.0, false),
    ("645", 41.5, 56.0, false),
    ("6x6", 56.0, 56.0, false),
    ("6x7", 69.5, 56.0, false),
    ("6x8", 76.0, 56.0, false),
    ("6x9", 84.0, 56.0, false),
    ("6x12", 112.0, 56.0, false),
    ("6x17", 168.0, 56.0, false),
    ("4x5", 120.0, 95.0, true),
    ("5x7", 170.0, 120.0, true),
    ("8x10", 245.0, 195.0, true),
];

impl FrameSize {
    /// As long as a panoramic picture on 35 mm film.
    pub fn panoramic(&self) -> bool {
        !self.sheet && (PANORAMIC_MM.0..=PANORAMIC_MM.1).contains(&self.along_mm)
    }

    /// Its name in [`FRAME_SIZES`], or `LxW`: what [`FrameSize::parse`] reads.
    pub fn name(&self) -> String {
        let named = FRAME_SIZES.iter().find(|f| FrameSize { along_mm: f.1, across_mm: f.2, sheet: f.3 } == *self);
        named.map_or_else(|| format!("{}x{}", self.along_mm, self.across_mm), |f| f.0.to_string())
    }

    /// A name from [`FRAME_SIZES`], or `LxW` in mm (length along the film
    /// by width across).
    pub fn parse(s: &str) -> Result<FrameSize, String> {
        if let Some(&(_, along_mm, across_mm, sheet)) = FRAME_SIZES.iter().find(|f| f.0.eq_ignore_ascii_case(s)) {
            return Ok(FrameSize { along_mm, across_mm, sheet });
        }
        let names: Vec<&str> = FRAME_SIZES.iter().map(|f| f.0).collect();
        let err = || format!("frame size: one of {}, or LxW in mm (length along the film x width across)", names.join(", "));
        let (l, w) = s.split_once(['x', 'X']).ok_or_else(err)?;
        let (along_mm, across_mm): (f64, f64) = (l.trim().parse().map_err(|_| err())?, w.trim().parse().map_err(|_| err())?);
        if !(along_mm.is_finite() && across_mm.is_finite() && along_mm >= 5.0 && across_mm >= 5.0) {
            return Err(err());
        }
        Ok(FrameSize { along_mm, across_mm, sheet: false })
    }
}

impl Default for Options {
    fn default() -> Self {
        Options {
            film: Film::Negative,
            // The V850 holder reads ~0.001; dense color negative areas ~0.01.
            opaque: 0.005,
            // Open glass reads 0.97 to 1.0 (clipped at 1.0 under gamma
            // tables with some gain, 0.99 under the identity ones plenka
            // sends). Film passes at most ~0.92 of it (two surfaces reflect
            // ~4% each); the lightest base seen reads 0.88.
            open: 0.95,
            open_but: 0.2,
            min_strip_mm: 8.0,
            min_frame_mm: 15.0,
            min_gap_mm: 0.8,
            margin_mm: 1.0,
            frame_size: None,
        }
    }
}

/// Rectangle in pixels of the preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl Rect {
    fn transposed(self) -> Rect {
        Rect { x: self.y, y: self.x, width: self.height, height: self.width }
    }

    /// (left, top, width, height) in mm at `dpi`.
    pub fn to_mm(&self, dpi: f64) -> (f64, f64, f64, f64) {
        let mm = |p: usize| p as f64 * 25.4 / dpi;
        (mm(self.x), mm(self.y), mm(self.width), mm(self.height))
    }
}

/// How a frame came to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// A picture found between separators.
    Found,
    /// Part of a run as long as several frames (touching frames, a dark
    /// night shot), split at the strip's pitch.
    Split,
    /// No picture: a whole frame's space between two pictures (unexposed
    /// film looks like the base), kept so that the numbering follows the
    /// film.
    Blank,
}

#[derive(Debug, Clone)]
pub struct Detection {
    pub strips: Vec<Rect>,
    /// Frames in reading order: strip by strip, top to bottom (left to right
    /// where the strips lie across the holder).
    pub frames: Vec<Rect>,
    /// How each frame came to be, as `frames`.
    pub fits: Vec<Fit>,
    /// Estimated film base level (transmission) per strip.
    pub base_levels: Vec<f32>,
}

/// How many times longer than wide the strips across the holder must all be
/// to be taken for such: a window of two 6x9 frames is 3 times.
const ACROSS_LENGTH: usize = 2;

/// The strips and frames of a preview, down the holder or across it.
pub fn detect(img: &Gray, opt: &Options) -> Detection {
    let down = detect_in(img, find_strips(img, opt), opt);
    // A sheet is found either way.
    if opt.frame_size.is_some_and(|f| f.sheet) {
        return down;
    }
    // Windows across the holder, taken for a strip down it, make one wider
    // than long. Not those of slides, whose dark film looks like the holder:
    // frames above each other look like a strip, but are further apart than
    // those of one. Down the holder unless the other way is plain.
    let wide = down.strips.iter().all(|s| s.width > s.height);
    if !wide && opt.film != Film::Positive {
        return down;
    }
    let turned = img.transposed();
    let strips = find_strips(&turned, opt);
    if strips.is_empty() || strips.iter().any(|s| s.height < ACROSS_LENGTH * s.width) {
        return down;
    }
    let mut across = detect_in(&turned, strips, opt);
    if across.frames.is_empty() || !wide && frame_gap(&across) >= frame_gap(&down) {
        return down;
    }
    across.strips.iter_mut().chain(&mut across.frames).for_each(|r| *r = r.transposed());
    across
}

/// The usual space between two frames of a strip, pixels; the most there is
/// when no strip has two.
fn frame_gap(det: &Detection) -> usize {
    let gaps: Vec<usize> = det.frames.windows(2).filter_map(|w| w[1].y.checked_sub(w[0].y + w[0].height)).collect();
    if gaps.is_empty() { usize::MAX } else { median(gaps) }
}

/// The frames of `strips`, which run down `img`.
fn detect_in(img: &Gray, strips: Vec<Rect>, opt: &Options) -> Detection {
    let mut det = Detection { strips: Vec::new(), frames: Vec::new(), fits: Vec::new(), base_levels: Vec::new() };
    for strip in strips {
        let (frames, base) = find_frames(img, strip, opt);
        det.strips.push(strip);
        det.base_levels.push(base);
        for (f, fit) in frames {
            det.frames.push(f);
            det.fits.push(fit);
        }
    }
    det
}

/// Frames in a holder with a window for each picture, opaque bars between
/// them (Plustek's OpticFilm): one per window that has film in it, down the
/// strip. The bars hide the film base that [`detect`] looks for. A window
/// that holds several pictures of `frame_size` (half frames) is split.
pub fn windows(img: &Gray, opt: &Options) -> Detection {
    let mut det = Detection { strips: Vec::new(), frames: Vec::new(), fits: Vec::new(), base_levels: Vec::new() };
    let lit = |x: usize, y: usize| img.at(x, y) > opt.opaque;
    // A picture may be dark up to an edge of its window: a few lit pixels
    // are enough for a line of it.
    let rows: Vec<bool> = (0..img.height).map(|y| 20 * (0..img.width).filter(|&x| lit(x, y)).count() > img.width).collect();
    let mut y = 0;
    while y < img.height {
        let end = (y..img.height).find(|&e| rows[e] != rows[y]).unwrap_or(img.height);
        let (top, height) = (y, end - y);
        y = end;
        if !rows[top] || height < img.px(opt.min_frame_mm) {
            continue;
        }
        let column = |x: &usize| 20 * (top..end).filter(|&y| lit(*x, y)).count() > height;
        let (Some(left), Some(right)) = ((0..img.width).find(column), (0..img.width).rev().find(column)) else { continue };
        let width = right + 1 - left;
        if width < img.px(opt.min_strip_mm) {
            continue;
        }
        // No film: open light nearly everywhere.
        let levels: Vec<f32> = (top..end).flat_map(|y| (left..=right).map(move |x| (x, y))).map(|(x, y)| img.at(x, y)).collect();
        if percentile(&levels, opt.open_but) > opt.open {
            continue;
        }
        det.strips.push(Rect { x: left, y: top, width, height });
        det.base_levels.push(percentile(&levels, 0.98));
        let along = opt.frame_size.filter(|f| !f.sheet).map_or(0, |f| img.px(f.along_mm));
        let n = if along > 0 { ((height as f64 / along as f64).round() as usize).max(1) } else { 1 };
        let margin = opt.margin_mm / 25.4 * img.dpi;
        let span = |from: f64, to: f64, most: usize| {
            let from = (from - margin).round().max(0.0) as usize;
            (from, ((to + margin).round() as usize).min(most).saturating_sub(from))
        };
        for i in 0..n {
            let part = |i: usize| top as f64 + (i * height) as f64 / n as f64;
            let ((x, width), (y, height)) = (span(left as f64, (right + 1) as f64, img.width), span(part(i), part(i + 1), img.height));
            det.frames.push(Rect { x, y, width, height });
            det.fits.push(if n > 1 { Fit::Split } else { Fit::Found });
        }
    }
    det
}

/// Two windows of a holder with nothing between them, rows of its preview:
/// those between `unseen.0` and `unseen.1` were not scanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opening {
    pub top: usize,
    pub unseen: (usize, usize),
    pub bottom: usize,
}

/// A panoramic picture's length, mm: 65 for an XPan, 58 for a turning lens.
/// Two ordinary ones that touch are 72 long. How alike the lines on both
/// sides of what was not scanned are does not tell: as much from a picture to
/// another as within one.
const PANORAMIC_MM: (f64, f64) = (55.0, 69.0);

/// `det`, from [`windows`], with one frame where a panoramic picture goes over
/// the two windows of an opening: no film base (or no opaque gap, slides)
/// between them, as far as its length. Given `frame_size` as long, every
/// opening with film in it has one.
pub fn panoramic(img: &Gray, mut det: Detection, openings: &[Opening], opt: &Options) -> Detection {
    let long = |mm: f64| (PANORAMIC_MM.0..=PANORAMIC_MM.1).contains(&mm);
    let asked = opt.frame_size.map(|f| f.panoramic());
    if asked == Some(false) {
        return det;
    }
    for o in openings {
        let within = |r: &Rect| (o.top..o.bottom).contains(&(r.y + r.height / 2));
        let strips: Vec<Rect> = det.strips.iter().copied().filter(within).collect();
        let (Some(left), Some(right)) = (strips.iter().map(|s| s.x).min(), strips.iter().map(|s| s.x + s.width).max()) else { continue };
        if asked.is_none() && strips.len() < 2 || o.bottom > img.height || !(o.top < o.unseen.0 && o.unseen.0 <= o.unseen.1 && o.unseen.1 < o.bottom) {
            continue;
        }
        let found = picture_across(img, o, (left, right), opt).filter(|(from, to)| long((to - from) as f64 / img.dpi * 25.4));
        let (from, to) = match (found, asked) {
            (Some(f), _) => f,
            // Its ends not seen: all of the opening.
            (None, Some(_)) => (o.top, o.bottom),
            _ => continue,
        };
        let margin = img.px(opt.margin_mm.max(0.0));
        let (x, y) = (left.saturating_sub(margin), from.saturating_sub(margin).max(o.top));
        let frame = Rect { x, y, width: (right + margin).min(img.width) - x, height: (to + margin).min(o.bottom) - y };
        let kept: Vec<(Rect, Fit)> = det.frames.iter().copied().zip(det.fits.iter().copied()).filter(|(f, _)| !within(f)).collect();
        let at = kept.iter().filter(|(f, _)| f.y < y).count();
        (det.frames, det.fits) = kept.into_iter().unzip();
        det.frames.insert(at, frame);
        det.fits.insert(at, Fit::Found);
    }
    det
}

/// The rows of the picture that is at the middle of `o`, up to what
/// separates it from the next ones on each side.
fn picture_across(img: &Gray, o: &Opening, (left, right): (usize, usize), opt: &Options) -> Option<(usize, usize)> {
    // The perforated edges and the holder's sides left out.
    let edge = (right - left) / 7;
    let rows = row_stats(img, Rect { x: left, y: o.top, width: right - left, height: o.bottom - o.top }, (left + edge, right - edge));
    let mut levels: Vec<f32> = rows.iter().map(|r| r.0).filter(|&m| m > opt.opaque).collect();
    if levels.is_empty() {
        return None;
    }
    levels.sort_by(f32::total_cmp);
    let usual = levels[levels.len() / 2];
    // The light without film is one too.
    let apart = |y: usize| {
        let r = rows[y - o.top];
        uniform(r) && if opt.film == Film::Positive { r.0 < 0.3 * usual } else { r.0 > 1.3 * usual }
    };
    let up = (o.top..o.unseen.0).rev().find(|&y| apart(y)).map_or(o.top, |y| y + 1);
    let down = (o.unseen.1..o.bottom).find(|&y| apart(y)).unwrap_or(o.bottom);
    Some((up, down))
}

/// Frames (row ranges in a strip) fitted to a pitch: frames `along` long
/// with `gap` between them, in pixels.
/// - a run about k frames long (touching frames, a dark night shot) is
///   split in k;
/// - a gap between two frames that holds whole frames gets blank ones
///   (unexposed: they look like film base), so that the numbering follows
///   the film.
fn fit_pitch(found: Vec<(usize, usize, Fit)>, along: f64, gap: f64) -> Vec<(usize, usize, Fit)> {
    if found.is_empty() {
        return found;
    }
    let mut split = Vec::new();
    for (a, b, fit) in found {
        let len = (b - a) as f64;
        let k = ((len + gap) / (along + gap)).round().max(1.0) as usize;
        if k >= 2 && len > 1.5 * along {
            let piece = (len - (k - 1) as f64 * gap) / k as f64;
            for i in 0..k {
                let start = a as f64 + i as f64 * (piece + gap);
                split.push((start.round() as usize, (start + piece).round() as usize, Fit::Split));
            }
        } else {
            split.push((a, b, fit));
        }
    }
    let mut out = vec![split[0]];
    for &next in &split[1..] {
        let prev = *out.last().unwrap();
        let space = (next.0 - prev.1) as f64;
        if space > 0.8 * along + 2.0 * gap {
            let k = ((space - gap) / (along + gap)).round().max(1.0) as usize;
            for i in 0..k {
                let centre = prev.1 as f64 + space * (2 * i + 1) as f64 / (2 * k) as f64;
                out.push(((centre - along / 2.0).round() as usize, (centre + along / 2.0).round() as usize, Fit::Blank));
            }
        }
        out.push(next);
    }
    out
}

/// The strip's own pitch, without a format: the frame length and the gap
/// between frames (pixels), when at least [`PITCH_FRAMES`] pictures are
/// within 5% of their median length. Gaps are those between two such
/// frames that follow each other closely; 2 mm when there are none.
fn measured_pitch(found: &[(usize, usize, Fit)], img: &Gray) -> Option<(f64, f64)> {
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    if found.len() < PITCH_FRAMES {
        return None;
    }
    let len = |r: &(usize, usize, Fit)| (r.1 - r.0) as f64;
    let m = median(found.iter().map(len).collect());
    let regular = |r: &(usize, usize, Fit)| (len(r) - m).abs() <= 0.05 * m;
    let along = found.iter().filter(|r| regular(r)).map(len).collect::<Vec<_>>();
    if along.len() < PITCH_FRAMES {
        return None;
    }
    let gaps: Vec<f64> =
        found.windows(2).filter(|w| regular(&w[0]) && regular(&w[1])).map(|w| (w[1].0 - w[0].1) as f64).filter(|&g| g < 0.5 * m).collect();
    let gap = if gaps.is_empty() { img.px(2.0) as f64 } else { median(gaps) };
    Some((median(along), gap))
}

/// The widest rebate trimmed off a sheet's edge, in mm (a 4x5 sheet's is
/// about 3 mm).
const SHEET_REBATE_MM: f64 = 6.0;

/// Each row's mean and standard deviation over the columns `c0..c1` of
/// the strip `s`.
fn row_stats(img: &Gray, s: Rect, (c0, c1): (usize, usize)) -> Vec<(f32, f32)> {
    let n = (c1 - c0) as f32;
    (s.y..s.y + s.height)
        .map(|y| {
            let mean = (c0..c1).map(|x| img.at(x, y)).sum::<f32>() / n;
            let var = (c0..c1).map(|x| (img.at(x, y) - mean).powi(2)).sum::<f32>() / n;
            (mean, var.sqrt())
        })
        .collect()
}

/// Whether a row of this mean and standard deviation is even.
fn uniform((m, sd): (f32, f32)) -> bool {
    sd <= 0.06 * m.max(0.01) + 0.004
}

/// The film base of a negative strip whose rows are `rows` (their means:
/// `means`): the brightest uniform level that is not an open area (holder
/// window past the end of the film). 0 for slides.
fn film_base(img: &Gray, rows: &[(f32, f32)], means: &[f32], opt: &Options) -> f32 {
    if opt.film == Film::Positive {
        return 0.0;
    }
    // Only rows on a plateau: uniform, not open, and with neighbours
    // within 0.5 mm at the same level. Transitions next to the open
    // window are excluded that way.
    let k = img.px(0.5).max(1);
    let plateau = |i: usize| {
        let r = rows[i];
        uniform(r)
            && r.0 < opt.open
            && i >= k
            && i + k < rows.len()
            && (i - k..=i + k).all(|j| uniform(rows[j]) && (rows[j].0 - r.0).abs() <= 0.02)
    };
    let b = (0..rows.len()).filter(|&i| plateau(i)).map(|i| rows[i].0).fold(0.0, f32::max);
    if b > 0.0 { b } else { percentile(&means.iter().copied().filter(|&m| m < opt.open).collect::<Vec<_>>(), 0.99) }
}

/// The frames of the strip `s`: rows `ranges` (from the strip's top) and
/// columns `cols` (from its left; none: skipped), with `--margin` around,
/// within the strip.
fn frame_rects(s: Rect, ranges: &[(usize, usize, Fit)], cols: &[Option<(usize, usize)>], img: &Gray, opt: &Options) -> Vec<(Rect, Fit)> {
    let mut frames = Vec::new();
    for (&(r0, r1, fit), c) in ranges.iter().zip(cols) {
        let Some((a, b)) = *c else { continue };
        let (y0, y1) = (s.y + r0, s.y + r1);
        let m = img.px(opt.margin_mm.abs()) as isize * opt.margin_mm.signum() as isize;
        let clamp = |v: isize, lo: usize, hi: usize| v.clamp(lo as isize, hi as isize) as usize;
        let x0 = clamp((s.x + a) as isize - m, s.x, s.x + s.width);
        let x1 = clamp((s.x + b) as isize + m, s.x, s.x + s.width);
        let fy0 = clamp(y0 as isize - m, s.y, s.y + s.height);
        let fy1 = clamp(y1 as isize + m, s.y, s.y + s.height);
        if x1 > x0 && fy1 > fy0 {
            frames.push((Rect { x: x0, y: fy0, width: x1 - x0, height: fy1 - fy0 }, fit));
        }
    }
    frames
}

/// One camera made the strip: its frames share the extent across it. A
/// frame whose edge is as light as the base gets trimmed too far above,
/// so with enough frames to outvote it, use the strip's median edges.
fn share_extent(frames: &mut [(Rect, Fit)]) {
    if frames.len() >= 3 {
        let x0 = median(frames.iter().map(|f| f.0.x).collect());
        let x1 = median(frames.iter().map(|f| f.0.x + f.0.width).collect());
        for (f, _) in frames.iter_mut() {
            f.x = x0;
            f.width = x1 - x0;
        }
    }
}

/// The middle value of `v` (the upper one of an even count).
fn median(mut v: Vec<usize>) -> usize {
    v.sort_unstable();
    v[v.len() / 2]
}

/// Lines to trim off each end of `n` where `rebate` holds from the edge
/// inwards: none at an end where it holds over more than `max` (that is
/// picture, not rebate).
fn edge_trim(n: usize, rebate: impl Fn(usize) -> bool, max: usize) -> (usize, usize) {
    let from = |line: &dyn Fn(usize) -> usize| {
        let k = (0..n).take_while(|&i| rebate(line(i))).count();
        if k <= max { k } else { 0 }
    };
    (from(&|i| i), from(&|i| n - 1 - i))
}

/// Pictures of the same length a strip needs for its pitch to be trusted.
const PITCH_FRAMES: usize = 3;

/// Runs of `true` as (start, end exclusive), merging gaps shorter than `bridge`.
fn runs(flags: &[bool], bridge: usize) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < flags.len() {
        if flags[i] {
            let start = i;
            while i < flags.len() && flags[i] {
                i += 1;
            }
            match out.last_mut() {
                Some(last) if start - last.1 <= bridge => last.1 = i,
                _ => out.push((start, i)),
            }
        } else {
            i += 1;
        }
    }
    out
}

/// The shortest run of rows taken for a frame, pixels.
fn min_frame(img: &Gray, opt: &Options) -> usize {
    match opt.frame_size {
        Some(f) if !f.sheet => img.px(0.6 * f.along_mm),
        _ => img.px(opt.min_frame_mm),
    }
}

fn find_strips(img: &Gray, opt: &Options) -> Vec<Rect> {
    let lit_cols: Vec<bool> = (0..img.width)
        .map(|x| {
            let lit = (0..img.height).filter(|&y| img.at(x, y) > opt.opaque).count();
            lit as f64 > 0.3 * img.height as f64
        })
        .collect();
    let min_w = img.px(opt.min_strip_mm);
    runs(&lit_cols, 1)
        .into_iter()
        .filter(|(a, b)| b - a >= min_w)
        .filter_map(|(x0, x1)| {
            // Vertical extent: rows lit over most of the strip's middle half.
            let (c0, c1) = (x0 + (x1 - x0) / 4, x1 - (x1 - x0) / 4);
            let lit_rows: Vec<bool> = (0..img.height)
                .map(|y| {
                    let lit = (c0..c1).filter(|&x| img.at(x, y) > opt.opaque).count();
                    lit * 2 > c1 - c0
                })
                .collect();
            // Slides have opaque gaps: bridge them to get the whole strip.
            let bridge = if opt.film == Film::Positive { img.px(10.0) } else { 2 };
            let r = runs(&lit_rows, bridge).into_iter().max_by_key(|(a, b)| b - a)?;
            // Glass outside the holder is not film: mostly open.
            let n = (r.1 - r.0) * (c1 - c0);
            let open = (r.0..r.1).flat_map(|y| (c0..c1).map(move |x| (x, y))).filter(|&(x, y)| img.at(x, y) >= opt.open).count();
            if open * 10 > n * 6 {
                // Or a holder's window with a short piece of film in it: it
                // has a frame's length of rows that are film.
                let film: Vec<bool> = (r.0..r.1)
                    .map(|y| {
                        let film = (c0..c1).filter(|&x| (opt.opaque..opt.open).contains(&img.at(x, y))).count();
                        film * 2 > c1 - c0
                    })
                    .collect();
                let longest = runs(&film, bridge).into_iter().map(|(a, b)| b - a).max().unwrap_or(0);
                if longest < min_frame(img, opt) {
                    return None;
                }
            }
            Some(Rect { x: x0, y: r.0, width: x1 - x0, height: r.1 - r.0 })
        })
        .collect()
}

fn find_frames(img: &Gray, s: Rect, opt: &Options) -> (Vec<(Rect, Fit)>, f32) {
    // Row statistics over the strip's inner 80%, away from the edges.
    let inset = s.width / 10;
    let (c0, c1) = (s.x + inset, s.x + s.width - inset);
    let rows = row_stats(img, s, (c0, c1));
    let means: Vec<f32> = rows.iter().map(|r| r.0).collect();
    let low = percentile(&means, 0.05);
    let base = film_base(img, &rows, &means, opt);
    // Open areas count as separators too.
    let is_base_level = |v: f32| {
        v >= opt.open
            || match opt.film {
                Film::Negative => v >= base - 0.15 * (base - low).max(0.0),
                Film::Positive => v <= opt.opaque * 2.0,
            }
    };
    let separator: Vec<bool> = rows.iter().map(|&r| is_base_level(r.0) && (uniform(r) || opt.film == Film::Positive)).collect();
    let image: Vec<bool> = separator.iter().map(|s| !s).collect();

    // A sheet is one frame: all the film its window shows, lit (not the
    // holder) and not open glass, from the first such row or column to the
    // last. A holder may hide the rebate (the V850's 4x5 does): the "base"
    // found is then an even part of the picture. So a rebate is trimmed
    // off only where the base is the film's lightest level (as on a
    // negative), and only along the film's edges, up to `SHEET_REBATE_MM`.
    // `--crop auto` finds the picture inside.
    let sheet = opt.frame_size.is_some_and(|f| f.sheet);
    let film_px = |v: f32| v > opt.opaque && v < opt.open;
    let min_frame = min_frame(img, opt);
    let mut rebate = false;
    let found: Vec<(usize, usize, Fit)> = if sheet {
        let film: Vec<bool> = (s.y..s.y + s.height).map(|y| (c0..c1).filter(|&x| film_px(img.at(x, y))).count() * 2 > c1 - c0).collect();
        let film = runs(&film, 0);
        match (film.first(), film.last()) {
            (Some(first), Some(last)) if last.1 - first.0 >= min_frame => {
                let (r0, r1) = (first.0, last.1);
                let px: Vec<f32> = (s.y + r0..s.y + r1).flat_map(|y| (c0..c1).map(move |x| img.at(x, y))).filter(|&v| film_px(v)).collect();
                rebate = opt.film == Film::Negative && !px.is_empty() && percentile(&px, 0.99) <= base + 0.1 * base + 0.01;
                let (t0, t1) = if rebate { edge_trim(r1 - r0, |i| separator[r0 + i], img.px(SHEET_REBATE_MM)) } else { (0, 0) };
                vec![(r0 + t0, r1 - t1, Fit::Found)]
            }
            _ => Vec::new(),
        }
    } else {
        runs(&image, img.px(opt.min_gap_mm)).into_iter().filter(|(r0, r1)| r1 - r0 >= min_frame).map(|(a, b)| (a, b, Fit::Found)).collect()
    };
    let ranges = match opt.frame_size {
        Some(f) if f.sheet => found,
        Some(f) => fit_pitch(found, img.px(f.along_mm) as f64, img.px(2.0) as f64),
        None => match measured_pitch(&found, img) {
            Some((along, gap)) => fit_pitch(found, along, gap),
            None => found,
        },
    };
    // A blank frame is film: where the window is mostly open, the strip
    // stops, and another begins further on.
    let glass = |a: usize, b: usize| means.get(a..b.min(means.len())).is_some_and(|m| m.iter().filter(|&&v| v >= opt.open).count() * 2 > b - a);
    let ranges: Vec<_> = ranges.into_iter().filter(|&(a, b, fit)| fit != Fit::Blank || !glass(a, b)).collect();
    // Across the strip: trim the rebate, keeping the columns where most
    // pixels are image. A blank frame takes its neighbours' columns.
    let mut cols: Vec<Option<(usize, usize)>> = ranges
        .iter()
        .map(|&(r0, r1, fit)| {
            if fit == Fit::Blank {
                return None;
            }
            let (y0, y1) = (s.y + r0, s.y + r1);
            let cols: Vec<bool> = (s.x..s.x + s.width)
                .map(|x| {
                    let img_px = (y0..y1).filter(|&y| !is_base_level(img.at(x, y)) && img.at(x, y) > opt.opaque).count();
                    img_px * 2 > y1 - y0
                })
                .collect();
            let (a, b) = if sheet {
                let film: Vec<bool> = (s.x..s.x + s.width).map(|x| (y0..y1).filter(|&y| film_px(img.at(x, y))).count() * 2 > y1 - y0).collect();
                let film = runs(&film, 0);
                let (a, b) = (film.first()?.0, film.last()?.1);
                let (t0, t1) = if rebate { edge_trim(b - a, |i| !cols[a + i], img.px(SHEET_REBATE_MM)) } else { (0, 0) };
                (a + t0, b - t1)
            } else {
                runs(&cols, img.px(1.0)).into_iter().max_by_key(|(a, b)| b - a)?
            };
            // The format's width (1 mm more: cameras differ), when the trim
            // is far from it.
            match opt.frame_size {
                Some(f) if !f.sheet && (b - a).abs_diff(img.px(f.across_mm)) > img.px(3.0) => {
                    let w = img.px(f.across_mm + 1.0).min(s.width);
                    let a = ((a + b) / 2).saturating_sub(w / 2).min(s.width - w);
                    Some((a, a + w))
                }
                _ => Some((a, b)),
            }
        })
        .collect();
    let known: Vec<(usize, usize)> = cols.iter().flatten().copied().collect();
    if !known.is_empty() {
        let typical = (median(known.iter().map(|c| c.0).collect()), median(known.iter().map(|c| c.1).collect()));
        for (c, r) in cols.iter_mut().zip(&ranges) {
            if r.2 == Fit::Blank {
                *c = Some(typical);
            }
        }
    }
    let mut frames = frame_rects(s, &ranges, &cols, img, opt);
    share_extent(&mut frames);
    (frames, base)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 100 dpi 35 mm strip (columns 100..238) of five frames 36 x 24 mm
    /// on a 38 mm pitch from row 60; `blank` frames are left at base,
    /// `touching` makes frame 2 run into frame 3.
    fn strip_135(blank: &[usize], touching: bool) -> Gray {
        let (w, h) = (340, 900);
        let mut data = vec![0.002f32; w * h];
        for y in 40..860 {
            for x in 100..238 {
                data[y * w + x] = 0.85;
            }
        }
        for i in 0..5 {
            if blank.contains(&i) {
                continue;
            }
            let y0 = 60 + i * 150;
            let y1 = if touching && i == 1 { y0 + 150 } else { y0 + 142 };
            for y in y0..y1 {
                for x in 122..217 {
                    data[y * w + x] = 0.1 + 0.4 * ((x * 7 + y * 13) % 17) as f32 / 17.0;
                }
            }
        }
        Gray { width: w, height: h, dpi: 100.0, data }
    }

    fn rows(det: &Detection) -> Vec<(usize, usize)> {
        det.frames.iter().map(|f| (f.y, f.y + f.height)).collect()
    }

    #[test]
    fn the_format_keeps_blank_frames_and_splits_touching_ones() {
        let size = FrameSize::parse("135").unwrap();
        let plain = Options { margin_mm: 0.0, ..Default::default() };
        let hinted = Options { frame_size: Some(size), ..plain.clone() };
        // A blank frame: kept with the format.
        let img = strip_135(&[2], false);
        let det = detect(&img, &hinted);
        assert_eq!(rows(&det)[2], (360, 502));
        assert_eq!(det.frames[2].x, det.frames[1].x);
        assert_eq!(det.frames.len(), 5);
        assert_eq!(det.fits, [Fit::Found, Fit::Found, Fit::Blank, Fit::Found, Fit::Found]);
        // Without it too: four frames of the same length give the pitch.
        let det = detect(&img, &plain);
        assert_eq!(rows(&det)[2], (360, 502));
        assert_eq!(det.fits[2], Fit::Blank);
        // Open glass there: two pieces of film, no frame between them.
        let mut cut = strip_135(&[2], false);
        for y in 356..506 {
            cut.data[y * cut.width + 100..y * cut.width + 238].fill(1.0);
        }
        for opt in [&hinted, &plain] {
            assert_eq!(detect(&cut, opt).fits, [Fit::Found; 4]);
        }
        // Touching frames: split in two.
        let img = strip_135(&[], true);
        for opt in [&hinted, &plain] {
            let det = detect(&img, opt);
            let r = rows(&det);
            assert_eq!(r.len(), 5);
            assert!(r[1].0 == 210 && r[2].1 == 502 && r[2].0 > r[1].1, "{r:?}");
            assert_eq!(det.fits, [Fit::Found, Fit::Split, Fit::Split, Fit::Found, Fit::Found]);
        }
        // Widths close to the format's are kept as found.
        assert!(det.frames.iter().all(|f| f.width == 95), "{:?}", det.frames);
        // A strip without a visible rebate: the width comes from the format
        // (24 mm and 1 mm of tolerance), centred.
        let mut img = strip_135(&[], false);
        for y in 0..img.height {
            for x in 100..238 {
                if img.data[y * img.width + 150] < 0.6 {
                    img.data[y * img.width + x] = 0.1 + 0.4 * ((x * 7 + y * 13) % 17) as f32 / 17.0;
                }
            }
        }
        assert!(detect(&img, &plain).frames.iter().all(|f| f.width == 138));
        assert!(detect(&img, &hinted).frames.iter().all(|f| f.width == 98 && f.x == 120), "{:?}", detect(&img, &hinted).frames);
    }

    /// The Expression 1680's 120 holder: three windows across it, two 6x9
    /// frames in each, open glass below the holder and beside it.
    fn across_120(empty: &[usize]) -> Gray {
        let (w, h) = (850, 1170);
        let mut data = vec![0.002f32; w * h];
        for y in 0..h {
            for x in 0..w {
                if y >= 1080 || x < 30 {
                    data[y * w + x] = glass(false, x, y);
                }
            }
        }
        for i in 0..3 {
            let top = 60 + i * 340;
            for y in top..top + 224 {
                for x in 90..790 {
                    let picture = (100..430).contains(&x) || (440..770).contains(&x);
                    data[y * w + x] = if empty.contains(&i) {
                        glass(false, x, y)
                    } else if picture && (top + 4..top + 220).contains(&y) {
                        0.1 + 0.4 * ((x * 7 + y * 13) % 17) as f32 / 17.0
                    } else {
                        0.85
                    };
                }
            }
        }
        Gray { width: w, height: h, dpi: 100.0, data }
    }

    #[test]
    fn strips_across_the_holder() {
        let at = |i: usize, x| Rect { x, y: 64 + i * 340, width: 330, height: 216 };
        for size in [None, Some("6x9")] {
            let opt = Options { margin_mm: 0.0, frame_size: size.map(|s| FrameSize::parse(s).unwrap()), ..Default::default() };
            // Row by row, from the left.
            let det = detect(&across_120(&[]), &opt);
            assert_eq!(det.frames, [at(0, 100), at(0, 440), at(1, 100), at(1, 440), at(2, 100), at(2, 440)], "{size:?}");
            assert_eq!(det.strips[1], Rect { x: 90, y: 400, width: 700, height: 224 });
            // Windows left empty.
            assert_eq!(detect(&across_120(&[1]), &opt).frames, [at(0, 100), at(0, 440), at(2, 100), at(2, 440)]);
            assert_eq!(detect(&across_120(&[0, 2]), &opt).frames, [at(1, 100), at(1, 440)]);
            assert!(detect(&across_120(&[0, 1, 2]), &opt).frames.is_empty());
            // The holder turned: the same frames, down it.
            let down = detect(&across_120(&[]).transposed(), &opt);
            assert_eq!(down.frames.iter().map(|f| f.transposed()).collect::<Vec<_>>(), det.frames);
        }
    }

    /// Strips of slides across, in windows close to each other or not: row by
    /// row; the holder turned, strip by strip too.
    #[test]
    fn slides_across_the_holder() {
        let opt = Options { film: Film::Positive, margin_mm: 0.0, ..Default::default() };
        for bar in [20, 60] {
            let (w, h) = (850, 1170);
            let mut data = vec![0.002f32; w * h];
            let at: Vec<Rect> = (0..4).flat_map(|i| (0..5).map(move |j| Rect { x: 40 + j * 150, y: 60 + i * (95 + bar), width: 142, height: 95 })).collect();
            for r in &at {
                for y in r.y..r.y + r.height {
                    for x in r.x..r.x + r.width {
                        data[y * w + x] = 0.15 + 0.4 * ((x * 7 + y * 13) % 17) as f32 / 17.0;
                    }
                }
            }
            let img = Gray { width: w, height: h, dpi: 100.0, data };
            assert_eq!(detect(&img, &opt).frames, at, "{bar}");
            let down = detect(&img.transposed(), &opt).frames;
            assert_eq!(down.into_iter().map(Rect::transposed).collect::<Vec<_>>(), at, "{bar}");
        }
    }

    /// A strip across of blank film: nothing found, either way.
    #[test]
    fn a_strip_across_without_a_picture() {
        let (w, h) = (850, 600);
        let mut data = vec![0.002f32; w * h];
        for y in 100..324 {
            data[y * w + 90..y * w + 790].fill(0.85);
        }
        let img = Gray { width: w, height: h, dpi: 100.0, data };
        assert!(detect(&img, &Options::default()).frames.is_empty());
    }

    #[test]
    fn a_pitch_needs_three_frames_of_one_length() {
        let plain = Options { margin_mm: 0.0, ..Default::default() };
        // Two frames and a gap: too few to know the pitch.
        let img = strip_135(&[1, 2, 4], false);
        assert_eq!(rows(&detect(&img, &plain)), [(60, 202), (510, 652)]);
        // Frames of different lengths, a frame's space empty: nothing is
        // inserted.
        let mut img = strip_135(&[0, 1, 2, 3, 4], false);
        for (y0, y1) in [(60, 202), (220, 330), (520, 690), (700, 842)] {
            for y in y0..y1 {
                for x in 122..217 {
                    img.data[y * img.width + x] = 0.1 + 0.4 * ((x * 7 + y * 13) % 17) as f32 / 17.0;
                }
            }
        }
        let det = detect(&img, &plain);
        assert_eq!(rows(&det), [(60, 202), (220, 330), (520, 690), (700, 842)]);
        assert!(det.fits.iter().all(|&f| f == Fit::Found), "{:?}", det.fits);
    }

    /// A 100 dpi 4x5 sheet with its rebate showing (base 0.85, 3 mm), the
    /// picture 96 x 120 mm with an even band at base level across it:
    /// two picture-like runs.
    fn sheet_with_rebate() -> Gray {
        let (w, h) = (590, 970);
        let mut data = vec![0.002f32; w * h];
        for y in 100..596 {
            for x in 100..490 {
                let t = ((x * 7 + y * 13) % 17) as f32 / 17.0;
                let picture = (112..584).contains(&y) && (112..478).contains(&x) && !(300..330).contains(&y);
                data[y * w + x] = if picture { 0.1 + 0.4 * t } else { 0.85 };
            }
        }
        Gray { width: w, height: h, dpi: 100.0, data }
    }

    #[test]
    fn a_sheet_is_one_frame() {
        // The rebate showing: trimmed, and one frame over both runs.
        let sheet = Options { margin_mm: 0.0, frame_size: Some(FrameSize::parse("4x5").unwrap()), ..Default::default() };
        let det = detect(&sheet_with_rebate(), &sheet);
        assert_eq!(det.frames, [Rect { x: 112, y: 112, width: 366, height: 472 }]);
        // Picture as light as the base, along an edge and wider than a
        // rebate: kept.
        let mut img = sheet_with_rebate();
        for y in 112..584 {
            for x in 112..150 {
                img.data[y * img.width + x] = 0.85;
            }
        }
        assert_eq!(detect(&img, &sheet).frames, [Rect { x: 100, y: 112, width: 378, height: 472 }]);
    }

    /// The 4x5 holder hides the sheet's rebate: the picture fills the
    /// window, and no film base shows. Even, light parts of the picture (a
    /// band across, rows along its top edge: what a base-level search
    /// would take for the base) do not cut the sheet; open glass past its
    /// end is not film.
    #[test]
    fn a_sheet_filling_the_window_keeps_its_size() {
        let (w, h) = (590, 970);
        let mut data = vec![0.002f32; w * h];
        for y in 137..700 {
            for x in 14..390 {
                let t = ((x * 7 + y * 13) % 17) as f32 / 17.0;
                data[y * w + x] = if y >= 610 {
                    1.0
                } else if (140..210).contains(&x) || y < 180 {
                    0.33
                } else if x < 140 {
                    0.06 + 0.04 * t
                } else {
                    0.15 + 0.1 * t
                };
            }
        }
        let img = Gray { width: w, height: h, dpi: 100.0, data };
        let sheet = Options { margin_mm: 0.0, frame_size: Some(FrameSize::parse("4x5").unwrap()), ..Default::default() };
        let det = detect(&img, &sheet);
        assert_eq!(det.frames, [Rect { x: 14, y: 137, width: 376, height: 473 }]);
    }

    #[test]
    fn frame_sizes_parse() {
        assert_eq!(FrameSize::parse("645").unwrap(), FrameSize { along_mm: 41.5, across_mm: 56.0, sheet: false });
        assert!(FrameSize::parse("8X10").unwrap().sheet);
        assert_eq!(FrameSize::parse("40x56").unwrap(), FrameSize { along_mm: 40.0, across_mm: 56.0, sheet: false });
        assert!(FrameSize::parse("6x").is_err() && FrameSize::parse("big").is_err() && FrameSize::parse("1x2").is_err());
    }

    /// A 100 dpi holder: opaque, one strip at x 100..330 (58 mm) with film
    /// base 0.9, two textured frames, a blank tail.
    fn synthetic() -> Gray {
        let (w, h) = (590, 970);
        let mut data = vec![0.005f32; w * h];
        for y in 60..920 {
            for x in 100..330 {
                data[y * w + x] = 0.9;
            }
        }
        // Frames: rows 80..360 and 390..670, columns 110..320.
        for (fy0, fy1) in [(80, 360), (390, 670)] {
            for y in fy0..fy1 {
                for x in 110..320 {
                    let t = ((x * 7 + y * 13) % 17) as f32 / 17.0;
                    data[y * w + x] = 0.15 + 0.4 * t;
                }
            }
        }
        Gray { width: w, height: h, dpi: 100.0, data }
    }

    #[test]
    fn finds_strip_and_frames() {
        let img = synthetic();
        let det = detect(&img, &Options { margin_mm: 0.0, ..Default::default() });
        assert_eq!(det.strips, vec![Rect { x: 100, y: 60, width: 230, height: 860 }]);
        assert_eq!(
            det.frames,
            vec![
                Rect { x: 110, y: 80, width: 210, height: 280 },
                Rect { x: 110, y: 390, width: 210, height: 280 },
            ]
        );
        assert!((det.base_levels[0] - 0.9).abs() < 1e-6);
    }

    /// Half frames on 35 mm: one frame's left side is as light as the base
    /// (overexposed sky in a negative). It keeps the strip's extent.
    #[test]
    fn frame_with_a_light_edge_keeps_the_strip_width() {
        let (w, h) = (590, 970);
        let mut data = vec![0.005f32; w * h];
        for y in 60..920 {
            for x in 100..210 {
                data[y * w + x] = 0.9;
            }
        }
        for (i, fy0) in [80, 160, 240, 320].into_iter().enumerate() {
            for y in fy0..fy0 + 72 {
                for x in 108..202 {
                    let t = ((x * 7 + y * 13) % 17) as f32 / 17.0;
                    // Frame 2: its left 30 columns are bare base level.
                    data[y * w + x] = if i == 1 && x < 138 { 0.9 } else { 0.15 + 0.4 * t };
                }
            }
        }
        let img = Gray { width: w, height: h, dpi: 100.0, data };
        let det = detect(&img, &Options { margin_mm: 0.0, ..Default::default() });
        assert_eq!(det.frames.len(), 4);
        for f in &det.frames {
            assert_eq!((f.x, f.width), (108, 94), "{f:?}");
        }
    }

    #[test]
    fn margin_and_mm() {
        let img = synthetic();
        let det = detect(&img, &Options { margin_mm: 1.0, ..Default::default() });
        // 1 mm at 100 dpi = 4 px.
        assert_eq!(det.frames[0], Rect { x: 106, y: 76, width: 218, height: 288 });
        let (l, t, w, h) = det.frames[0].to_mm(100.0);
        assert!((l - 26.924).abs() < 1e-3 && (t - 19.304).abs() < 1e-3);
        assert!((w - 55.372).abs() < 1e-3 && (h - 73.152).abs() < 1e-3);
    }

    /// Open glass: clipped at 1.0 (gamma tables with some gain), or as
    /// the identity tables give it, 0.97 to 1.0 (the 6x6 sample preview).
    fn glass(clipped: bool, x: usize, y: usize) -> f32 {
        if clipped { 1.0 } else { 0.97 + 0.03 * ((x * 7 + y * 13) % 17) as f32 / 17.0 }
    }

    #[test]
    fn open_glass_beside_the_holder_is_not_a_strip() {
        for clipped in [true, false] {
            let mut img = synthetic();
            for y in 0..img.height {
                for x in 450..img.width {
                    img.data[y * img.width + x] = glass(clipped, x, y);
                }
            }
            let det = detect(&img, &Options { margin_mm: 0.0, ..Default::default() });
            assert_eq!(det.strips.len(), 1);
            assert_eq!(det.frames.len(), 2);
        }
    }

    /// The end of a roll: one or two frames on a short piece of film, the
    /// rest of the holder's window open glass; negatives and slides, the
    /// format known or not.
    #[test]
    fn a_short_piece_of_film_in_a_window() {
        for (clipped, film, size, count) in [true, false].into_iter().flat_map(|c| {
            [Film::Negative, Film::Positive].into_iter().flat_map(move |f| [None, Some("135")].into_iter().flat_map(move |s| [1, 2].map(|n| (c, f, s, n))))
        }) {
            // A window 24 mm wide and 230 mm long, 35 mm frames 38 mm apart.
            let (w, h) = (300, 970);
            let mut data = vec![0.002f32; w * h];
            let end = 40 + count * 150;
            let edge = if film == Film::Negative { 0.8 } else { 0.003 };
            for y in 30..935 {
                for x in 100..196 {
                    let picture = (40..end).contains(&y) && (y - 40) % 150 < 142;
                    data[y * w + x] = if picture { 0.15 + 0.4 * ((x * 7 + y * 13) % 17) as f32 / 17.0 } else if y < end + 10 { edge } else { glass(clipped, x, y) };
                }
            }
            let img = Gray { width: w, height: h, dpi: 100.0, data };
            let det = detect(&img, &Options { film, margin_mm: 0.0, frame_size: size.map(|s| FrameSize::parse(s).unwrap()), ..Default::default() });
            let rows: Vec<(usize, usize)> = det.frames.iter().map(|f| (f.y, f.height)).collect();
            assert_eq!(rows, [(40, 142), (190, 142)][..count], "{film:?}, {size:?}, clipped {clipped}");
        }
    }

    #[test]
    fn open_holder_window_is_not_the_base() {
        for clipped in [true, false] {
            let mut img = synthetic();
            // The film starts at row 75 and ends at row 740: the holder
            // window is open past both ends.
            for y in (60..75).chain(740..920) {
                for x in 100..330 {
                    img.data[y * img.width + x] = glass(clipped, x, y);
                }
            }
            let det = detect(&img, &Options { margin_mm: 0.0, ..Default::default() });
            assert!((det.base_levels[0] - 0.9).abs() < 1e-6, "{:?}", det.base_levels);
            assert_eq!(det.frames.len(), 2);
        }
    }

    #[test]
    fn slides_have_opaque_gaps() {
        // A strip of slide film: opaque (0.003) around and between two
        // frames 30 px (7.6 mm) apart, which do not split the strip.
        let mut img = synthetic();
        for v in img.data.iter_mut() {
            if *v == 0.9 {
                *v = 0.003;
            }
        }
        let det = detect(&img, &Options { film: Film::Positive, margin_mm: 0.0, ..Default::default() });
        assert_eq!(det.strips, vec![Rect { x: 110, y: 80, width: 210, height: 590 }]);
        assert_eq!(
            det.frames,
            vec![Rect { x: 110, y: 80, width: 210, height: 280 }, Rect { x: 110, y: 390, width: 210, height: 280 }]
        );
        assert_eq!(det.base_levels, vec![0.0]);
        // Read as negatives, the dark gaps are image: one long frame.
        let det = detect(&img, &Options { margin_mm: 0.0, ..Default::default() });
        assert_eq!(det.frames.len(), 1);
    }

    #[test]
    fn uniform_sky_inside_a_frame_is_not_a_gap() {
        let mut img = synthetic();
        // A uniform, darker band (dense sky on a negative) inside frame 1.
        for y in 200..300 {
            for x in 110..320 {
                img.data[y * img.width + x] = 0.3;
            }
        }
        let det = detect(&img, &Options { margin_mm: 0.0, ..Default::default() });
        assert_eq!(det.frames.len(), 2);
        assert_eq!(det.frames[0].height, 280);
    }

    /// A holder of two openings of two windows at 100 dpi, 3 rows unseen in
    /// the middle of each: `level` by opening and row, over a texture.
    fn openings(level: impl Fn(usize, usize) -> Option<f32>) -> (Gray, [Opening; 2]) {
        let (w, h) = (100, 620);
        let mut img = Gray { width: w, height: h, dpi: 100.0, data: vec![0.0006; w * h] };
        for y in 0..h {
            let (k, r) = (y / 310, y % 310);
            if !(3..294).contains(&r) || (147..150).contains(&r) {
                continue;
            }
            for x in 4..96 {
                // Pictures change along the film, slowly; the rest is even.
                img.data[y * w + x] = level(k, r).unwrap_or(0.08 + 0.05 * (x as f32 / 6.0 + r as f32 / 40.0).sin());
            }
        }
        (img, [0, 310].map(|t| Opening { top: t, unseen: (t + 147, t + 150), bottom: t + 297 }))
    }

    #[test]
    fn a_panoramic_picture_over_two_windows() {
        let opt = Options { margin_mm: 0.0, ..Default::default() };
        // One 65 mm long after 7 mm without film, then two ordinary ones.
        let (img, o) = openings(|k, r| match (k, r) {
            (0, 0..30) => Some(0.75),
            (0, 30..35 | 291..) => Some(0.26),
            (1, 150..156) => Some(0.26),
            (1, 156..) => Some(0.05 + 0.0002 * r as f32),
            _ => None,
        });
        let det = windows(&img, &opt);
        assert_eq!(det.frames.len(), 4);
        let one = panoramic(&img, det.clone(), &o, &opt);
        assert_eq!((one.frames.len(), one.fits.len()), (3, 3));
        assert_eq!((one.frames[0].y, one.frames[0].height), (35, 256));
        assert_eq!(one.frames[1..], det.frames[2..]);
        // The format decides: none in a roll of ordinary ones, one in each opening of an XPan's.
        let of = |name: &str| panoramic(&img, det.clone(), &o, &Options { frame_size: Some(FrameSize::parse(name).unwrap()), ..opt.clone() }).frames;
        assert_eq!(of("135"), det.frames);
        let all = of("xpan");
        assert_eq!((all.len(), all[0].height, all[1].y, all[1].height), (2, 256, 310, 297));
        // Slides: black between the pictures.
        let (img, o) = openings(|k, r| match (k, r) {
            (0, 0..30 | 288..) | (1, 144..156) => Some(0.006),
            _ => None,
        });
        let opt = Options { film: Film::Positive, ..opt };
        let one = panoramic(&img, windows(&img, &opt), &o, &opt);
        assert_eq!((one.frames.len(), one.frames[0].y, one.frames[0].height), (3, 30, 258));
    }

    #[test]
    fn two_pictures_that_touch_are_not_a_panoramic_one() {
        // Nothing between them, but they are longer.
        let (img, o) = openings(|_, r| if r < 10 { Some(0.26) } else { None });
        let opt = Options::default();
        let det = windows(&img, &opt);
        let same = panoramic(&img, det.clone(), &o[..1], &opt);
        assert_eq!(same.frames, det.frames);
        // An empty opening, and one out of the image.
        let dark = Gray { data: vec![0.0006; img.data.len()], ..img.clone() };
        assert!(panoramic(&dark, windows(&dark, &opt), &o, &opt).frames.is_empty());
        let out = Opening { bottom: 5000, ..o[0] };
        assert_eq!(panoramic(&img, det.clone(), &[out], &opt).frames, det.frames);
    }

    #[test]
    fn windows_of_a_holder_with_bars() {
        let (w, h) = (144, 700);
        let mut img = Gray { width: w, height: h, dpi: 100.0, data: vec![0.001; w * h] };
        // A picture with a black top, no film, a picture; then a scratch of light.
        for (top, height, level) in [(20, 142, 0.3), (175, 142, 0.75), (330, 142, 0.05), (600, 20, 0.5)] {
            for y in top..top + height {
                for x in 20..117 {
                    img.data[y * w + x] = if level == 0.3 && y < 60 && x > 30 { 0.002 } else { level + 0.01 * (x % 3) as f32 };
                }
            }
        }
        let opt = Options { open: 0.72, margin_mm: 0.0, ..Default::default() };
        let det = windows(&img, &opt);
        let at = |y| Rect { x: 20, y, width: 97, height: 142 };
        assert_eq!((det.frames.clone(), det.strips), (vec![at(20), at(330)], vec![at(20), at(330)]));
        // Half frames, two in each window; the margin stays in the image.
        let det = windows(&img, &Options { margin_mm: 6.0, frame_size: Some(FrameSize::parse("half").unwrap()), ..opt });
        assert_eq!((det.frames.len(), det.fits[0]), (4, Fit::Split));
        assert_eq!(det.frames[0], Rect { x: 0, y: 0, width: 141, height: 115 });
    }
}
