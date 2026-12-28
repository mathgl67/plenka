// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A frame read for conversion: cleaned, straightened, cut to its
//! picture; and kept reduced for previews ([`Proxy`]).

use super::{check, format_size, infrared_defects, Dirt, Measured, RollAnalysis, RollFrame};
use crate::imageops::to_gray;
use crate::output::write_tiff;
use crate::perf;
use crate::progress::{stop_of, unless_stopped, Report, Stop, Stopped};
use crate::settings::{ConvertArgs, CropArg, Perspective, RollFilm};
use crate::tiff;
use anyhow::{Context, Result};
use plenka_drivers::esci::job::{ColorFormat, Image};
use plenka_filmscan::color::Matrix;
use plenka_filmscan::perspective::Warp;
use plenka_filmscan::upright::Found;
use plenka_filmscan::zone::Place;
use rayon::prelude::*;
use std::time::Instant;

/// A frame read for conversion.
#[derive(Clone)]
pub struct Loaded {
    /// The scan as read: its size after `--crop`; its pixels are in
    /// `planes` (`data` is empty).
    pub img: Image,
    /// Linear planes, 1 or 3, after infrared cleaning.
    pub planes: Vec<Vec<f32>>,
    /// The infrared defects repaired, if any.
    pub mask: Option<Vec<u8>>,
    /// Cleaned by infrared: `--dust` leaves it alone.
    pub cleaned: bool,
    /// How dusty the frame is, when the infrared pass was measured here.
    pub dirt: Option<Dirt>,
    /// The borders found around the picture (`--crop auto`).
    pub borders: Option<plenka_filmscan::crop::Borders>,
    /// The lean corrected (`--deskew auto`).
    pub skew: Option<plenka_filmscan::deskew::Skew>,
    /// How sharp the scan is ([`plenka_filmscan::focus::score`] of its green or
    /// gray plane, its middle half, before it is straightened).
    pub focus: Option<f32>,
    /// The perspective found (`--perspective auto`).
    pub upright: Option<Found>,
    /// Where its pixels are on the scan, for the masks (`--zone`).
    pub place: Place,
    /// The whole scan's long edge, mm, whatever is cut from it.
    pub film: f64,
    /// From its scanner's colors to linear sRGB, for slides
    /// ([`plenka_filmscan::color::slide_matrix`]).
    pub colors: Option<Matrix>,
}

/// What measuring a frame found besides its samples ([`Measured::known`]),
/// given back to a later load of the frame with the same deskew, crop,
/// black level and film settings, so that it is not searched again: the
/// lean (None: straight), the borders, the sharpness, the perspective.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Known {
    pub skew: Option<plenka_filmscan::deskew::Skew>,
    pub borders: Option<plenka_filmscan::crop::Borders>,
    pub focus: Option<f32>,
    pub upright: Option<Found>,
}

/// A frame's linear planes (1 or 3), after infrared cleaning when the frame
/// has an infrared pass. `mask`: the defects found, so that a second load
/// can repair them without detecting again; `known`: the lean and borders
/// found, likewise.
/// With `--crop auto`, the frame is cut to `picture` (the roll's
/// placement), or else to the borders found on it alone.
///
/// Retouched (`--retouch`): not what an analysis is made on.
pub fn load_frame(f: &RollFrame, a: &ConvertArgs, mask: Option<&[u8]>, known: Option<&Known>, picture: Option<plenka_filmscan::frames::Rect>, r: &dyn Report) -> Result<Loaded> {
    Ok(load_pair(f, a, mask, known, picture, (false, false), r)?.frame)
}

/// A frame to render, and what else is read of it.
pub(super) struct Pair {
    pub frame: Loaded,
    /// As before its retouching, for a retouched one: what the analysis is
    /// made on, and the DNG.
    pub plain: Option<Loaded>,
    /// As before its perspective was put right (nor retouched), where it is:
    /// what the analysis is made on then.
    pub flat: Option<Loaded>,
}

/// `a` without what puts the perspective right: the analysis sees the picture
/// so, and neither the tones nor `--rotate auto` depend on it.
pub(super) fn flattened(a: &ConvertArgs) -> ConvertArgs {
    ConvertArgs { perspective: Perspective::None, stretch: 0.0, ..a.clone() }
}

/// [`load_frame`]; and its other forms, when asked and if they differ.
pub(super) fn load_pair(f: &RollFrame, a: &ConvertArgs, mask: Option<&[u8]>, known: Option<&Known>, picture: Option<plenka_filmscan::frames::Rect>, (plain, flat): (bool, bool), r: &dyn Report) -> Result<Pair> {
    let mut frame = load_straight(f, a, mask, known, r)?;
    let flat = flat && (a.perspective != Perspective::None || a.stretch != 0.0);
    let flat = flat.then(|| crop_loaded(frame.clone(), &flattened(a), picture));
    // Nothing but DNGs to write: the frame before is all they need.
    let raw = plain && !f.outputs.is_empty() && f.outputs.iter().all(|o| o.format == crate::settings::OutFormat::Dng);
    if a.retouch.is_empty() || raw {
        return Ok(Pair { frame: crop_loaded(frame, a, picture), plain: None, flat });
    }
    let before = plain.then(|| crop_loaded(frame.clone(), a, picture));
    let (w, h) = (frame.img.width as usize, frame.img.height as usize);
    unless_stopped(retouch(&mut frame.planes, w, h, &frame.place, frame.skew, &a.retouch, stop_of(r)))?;
    Ok(Pair { frame: crop_loaded(frame, a, picture), plain: before, flat })
}

/// The strokes of the stamp laid on a whole scan, straightened.
fn retouch(planes: &mut [Vec<f32>], w: usize, h: usize, place: &Place, skew: Option<plenka_filmscan::deskew::Skew>, stamps: &[plenka_filmscan::retouch::Stamp], stop: Stop) -> std::result::Result<(), Stopped> {
    if stamps.is_empty() {
        return Ok(());
    }
    perf::timed("retouch", w * h, || plenka_filmscan::retouch::apply_until(planes, w, h, place, skew, stamps, stop))
}

/// [`load_frame`] before the crop: cleaned, straightened, its borders
/// measured (or taken from `known`).
pub(super) fn load_straight(f: &RollFrame, a: &ConvertArgs, mask: Option<&[u8]>, known: Option<&Known>, r: &dyn Report) -> Result<Loaded> {
    straightened(load_whole(f, a, mask, r)?, a, known, r)
}

/// The frame at `area` (mm) of the holder's `preview`, as [`load_straight`]
/// gives a scan's; none outside of it.
pub(super) fn preview_frame(preview: &Image, (left, top, width, height): crate::settings::AreaMm, a: &ConvertArgs, r: &dyn Report) -> Option<Loaded> {
    let px = |mm: f64| (mm / 25.4 * preview.resolution as f64).round().max(0.0) as usize;
    let (pw, ph) = (preview.width as usize, preview.height as usize);
    let (x, y) = (px(left).min(pw), px(top).min(ph));
    let (w, h) = (px(width).min(pw - x), px(height).min(ph - y));
    if w == 0 || h == 0 {
        return None;
    }
    let (row, each) = (preview.bytes_per_row(), preview.color.bytes_per_pixel() as usize);
    let data = (y..y + h).flat_map(|l| preview.data[l * row + x * each..l * row + (x + w) * each].iter().copied()).collect();
    let img = Image { width: w as u32, height: h as u32, data, ..*preview };
    let (place, film) = (Place::of_scan((w, h), img.resolution as f64, (w, h)), long_mm((w, h), img.resolution));
    let planes = if img.color.samples_per_pixel() == 1 { vec![to_gray(&img).data] } else { crate::imageops::planes(&img, 0..3) };
    let frame = Loaded { img, planes, mask: None, cleaned: false, dirt: None, borders: None, skew: None, focus: None, upright: None, place, film, colors: None };
    straightened(frame, a, None, r).ok()
}

/// `frame`, whole, straightened and its borders measured (or taken from
/// `known`).
fn straightened(mut frame: Loaded, a: &ConvertArgs, known: Option<&Known>, r: &dyn Report) -> Result<Loaded> {
    check(r)?;
    frame.img.data = Vec::new();
    let (w, h) = (frame.img.width as usize, frame.img.height as usize);
    let black = a.black.unwrap_or([0.0; 3]);
    let black = if frame.planes.len() == 1 { &[0.0f32][..] } else { &black[..] };
    let film = film_of(a);
    // Before the straightening, whose interpolation softens the frames it
    // turns only.
    frame.focus = match known {
        Some(k) => k.focus,
        None => perf::timed("focus", w * h, || plenka_filmscan::focus::score(&frame.planes[frame.planes.len() / 2], w, h, 4).map(|s| s.0 as f32)),
    };
    let dpi = frame.img.resolution as f64;
    // The scan's sides, while they are those of the planes: the deskew
    // searches them, the borders take them unless the frame is turned.
    let mut sides = None;
    if a.deskew == CropArg::Auto {
        let skew = match known {
            Some(k) => k.skew.unwrap_or_default(),
            None => {
                let found = perf::timed("deskew", w * h, || unless_stopped(plenka_filmscan::deskew::sides_until(&refs(&frame.planes), w, h, dpi, black, film, stop_of(r))))?;
                check(r)?;
                sides = Some(found);
                plenka_filmscan::deskew::skew_of(&found)
            }
        };
        if !skew.is_straight() {
            let _t = perf::stage("straighten", w * h);
            frame.planes = plenka_filmscan::deskew::straighten_all(&refs(&frame.planes), w, h, skew);
            frame.skew = Some(skew);
            sides = None;
        }
        check(r)?;
    }
    if a.crop == CropArg::Auto {
        frame.borders = Some(match known.and_then(|k| k.borders) {
            Some(b) => b,
            None => perf::timed("borders", w * h, || plenka_filmscan::crop::borders_with(&refs(&frame.planes), w, h, dpi, black, film, sides.as_ref())),
        });
    }
    frame.upright = known.and_then(|k| k.upright);
    if a.perspective == Perspective::Auto && frame.upright.is_none() {
        // In the picture as this frame alone shows it, whatever is cut from
        // it: the same for every load.
        let b = frame.borders.unwrap_or_else(|| plenka_filmscan::crop::borders_with(&refs(&frame.planes), w, h, dpi, black, film, sides.as_ref()));
        let found = perf::timed("upright", w * h, || upright(&frame.planes, w, h, b.rect(), film));
        r.line(match found {
            Ok(w) => {
                let t = w.tilt.map_or((0.0, 0.0), |t| (t.vertical, t.horizontal));
                format!("  perspective: up {:.1}°, right {:.1}°, turned {:.1}°", t.0 + 0.0, t.1 + 0.0, w.degrees + 0.0)
            }
            Err(why) => format!("  perspective: left as it is, {}", why.text()),
        });
        frame.upright = Some(found);
        check(r)?;
    }
    Ok(frame)
}

/// The perspective of the picture in `region`, by its green (or gray) plane.
fn upright(planes: &[Vec<f32>], w: usize, h: usize, region: plenka_filmscan::frames::Rect, film: plenka_filmscan::frames::Film) -> Found {
    plenka_filmscan::upright::find(&planes[planes.len() / 2], w, h, region, film, plenka_filmscan::upright::Which::Auto)
}

fn film_of(a: &ConvertArgs) -> plenka_filmscan::frames::Film {
    match a.film {
        RollFilm::Negative => plenka_filmscan::frames::Film::Negative,
        RollFilm::Slide => plenka_filmscan::frames::Film::Positive,
    }
}

/// `frame` cut to the picture set by hand (`--picture`), else to `picture`
/// (`--crop auto`), or to the borders found on it alone; from the scan
/// straightened by [`warp_of`] ([`cut_rect`]).
pub(super) fn crop_loaded(mut frame: Loaded, a: &ConvertArgs, picture: Option<plenka_filmscan::frames::Rect>) -> Loaded {
    let (w, h) = (frame.img.width as usize, frame.img.height as usize);
    let auto = match (a.crop, frame.borders) {
        (CropArg::Auto, Some(b)) => Some(picture.unwrap_or_else(|| b.place(format_size(&[b], a)))),
        _ => None,
    };
    let whole = plenka_filmscan::frames::Rect { x: 0, y: 0, width: w, height: h };
    let warp = warp_of(a, frame.upright);
    let r = cut_rect(a, &warp, (w, h), frame.img.resolution as f64, auto).unwrap_or(whole);
    frame.place = frame.place.cut((w, h), (r.x, r.y), warp);
    if !warp.is_none() {
        // A second resampling after the deskew's, when it straightened the
        // frame: the turn is cut from the straightened planes.
        let _t = perf::stage(if warp.is_turn() { "turn" } else { "perspective" }, r.width * r.height);
        frame.planes = plenka_filmscan::perspective::cut(&frame.planes, w, h, r, &warp);
        (frame.img.width, frame.img.height) = (r.width as u32, r.height as u32);
    } else if (r.width, r.height) != (w, h) {
        let _t = perf::stage("crop", r.width * r.height);
        frame.planes = frame.planes.par_iter().map(|p| plenka_filmscan::crop::crop_plane(p, w, r)).collect();
        (frame.img.width, frame.img.height) = (r.width as u32, r.height as u32);
    }
    frame
}

/// `--angle` in the scan: the positive's, the other way when it is
/// mirrored (its quarter turns keep the sense).
pub fn scan_angle(a: &ConvertArgs) -> f64 {
    if a.mirror { -a.angle } else { a.angle }
}

/// What straightens the scan before it is cut: `--perspective`, in the
/// scan's own axes, `--angle` ([`scan_angle`]) and `--stretch`. `found`: what
/// `--perspective auto` found on the frame ([`Measured::upright`]).
pub fn warp_of(a: &ConvertArgs, found: Option<Found>) -> Warp {
    if let (Perspective::Auto, Some(Ok(w))) = (a.perspective, found) {
        return Warp { degrees: scan_angle(a) + w.degrees, tilt: w.tilt, stretch: a.stretch };
    }
    Warp { degrees: scan_angle(a), tilt: a.perspective.tilt(), stretch: a.stretch }
}

/// Where the picture is cut, in the pixels of a scan of `size` at `dpi`
/// straightened by `warp` ([`warp_of`]): set by hand (`--picture`), else
/// `auto` (the roll's placement), else the whole scan; cut to `--ratio`;
/// then, straightened (and moved, unless set by hand), shrunk until no
/// corner shows what is outside of [`cut_region`]. `None`: the whole scan as it is.
pub fn cut_rect(a: &ConvertArgs, warp: &Warp, (w, h): (usize, usize), dpi: f64, auto: Option<plenka_filmscan::frames::Rect>) -> Option<plenka_filmscan::frames::Rect> {
    let manual = manual_picture(a, (w, h), dpi);
    let found = manual.or(auto);
    if found.is_none() && a.ratio == crate::settings::Ratio::Free && warp.is_none() {
        return None;
    }
    let whole = plenka_filmscan::frames::Rect { x: 0, y: 0, width: w, height: h };
    let region = cut_region(a, (w, h), dpi, auto);
    Some(plenka_filmscan::perspective::fit(framed(found.unwrap_or(whole), a), region, w, h, warp, manual.is_none()))
}

/// What a straightened picture may show of the scan as it was: all of it for
/// a picture set by hand or the whole scan, the placed picture for `auto`.
/// With `--perspective auto`, which nobody checked, a picture set by hand
/// shows no more of the film's edge than it did.
pub fn cut_region(a: &ConvertArgs, (w, h): (usize, usize), dpi: f64, auto: Option<plenka_filmscan::frames::Rect>) -> plenka_filmscan::frames::Rect {
    let whole = plenka_filmscan::frames::Rect { x: 0, y: 0, width: w, height: h };
    match (manual_picture(a, (w, h), dpi), auto) {
        (None, auto) => auto.unwrap_or(whole),
        (Some(m), Some(p)) if a.perspective == Perspective::Auto => {
            let (x, y) = (m.x.min(p.x), m.y.min(p.y));
            plenka_filmscan::frames::Rect { x, y, width: (m.x + m.width).max(p.x + p.width) - x, height: (m.y + m.height).max(p.y + p.height) - y }
        }
        _ => whole,
    }
}

/// `r` cut to `--ratio` about its center.
pub fn framed(r: plenka_filmscan::frames::Rect, a: &ConvertArgs) -> plenka_filmscan::frames::Rect {
    a.ratio.value().map_or(r, |k| plenka_filmscan::crop::fit_ratio(r, k))
}

/// The picture set by hand (`--picture`, mm), in the pixels of a scan of
/// `size` at `dpi`, within it.
pub fn manual_picture(a: &ConvertArgs, (w, h): (usize, usize), dpi: f64) -> Option<plenka_filmscan::frames::Rect> {
    let (l, t, pw, ph) = a.picture?;
    let px = |mm: f64| (mm / 25.4 * dpi).round().max(0.0) as usize;
    let (x, y) = (px(l).min(w.saturating_sub(1)), px(t).min(h.saturating_sub(1)));
    Some(plenka_filmscan::frames::Rect { x, y, width: px(pw).clamp(1, w - x), height: px(ph).clamp(1, h - y) })
}

/// A frame reduced for previews: cleaned and straightened, not cropped;
/// what the rendering settings do not change.
#[derive(Clone)]
pub struct Proxy {
    planes: Vec<Vec<f32>>,
    width: usize,
    height: usize,
    /// The scan's size and resolution.
    full: (usize, usize),
    resolution: u32,
    /// [`Loaded::cleaned`].
    cleaned: bool,
    /// [`Loaded::skew`].
    skew: Option<plenka_filmscan::deskew::Skew>,
    /// [`Loaded::colors`].
    colors: Option<Matrix>,
}

/// A [`Proxy`]'s reduced frame, whole.
pub struct Whole<'a> {
    pub planes: &'a [Vec<f32>],
    pub width: usize,
    pub height: usize,
    /// The scan's width and height, and its resolution (dpi).
    pub scan: (usize, usize),
    pub resolution: u32,
}

impl Proxy {
    /// Whether the frame is black and white: its positive has one channel.
    pub fn is_gray(&self) -> bool {
        self.planes.len() == 1
    }

    /// `frame` (straightened, uncropped) reduced to a long edge of
    /// `long_edge` pixels.
    pub(super) fn new(frame: &Loaded, long_edge: usize) -> Proxy {
        let (w, h) = (frame.img.width as usize, frame.img.height as usize);
        let _t = perf::stage("proxy", w * h);
        let (nw, nh) = plenka_filmscan::resize::fit(w, h, long_edge);
        let planes = frame.planes.par_iter().map(|p| if (nw, nh) == (w, h) { p.clone() } else { plenka_filmscan::resize::resample(p, w, h, nw, nh) }).collect();
        Proxy { planes, width: nw, height: nh, full: (w, h), resolution: frame.img.resolution, cleaned: frame.cleaned, skew: frame.skew, colors: frame.colors }
    }

    /// What the infrared pass of this frame found (`m`'s mask), straightened
    /// as the frame is and as large as `long_edge` lets it: one plane, 1 at a
    /// defect and 0 where clean, a pixel being a defect as soon as one it is
    /// made of is. Its [`Proxy::frame_turned`] lies on the frame's. `None`:
    /// no infrared pass.
    pub fn defects(&self, m: &Measured, long_edge: usize) -> Option<Proxy> {
        let (w, h) = self.full;
        let mask = m.mask.as_ref().filter(|m| m.len() == w * h && w * h > 0)?;
        let _t = perf::stage("defects", w * h);
        let (nw, nh) = plenka_filmscan::resize::fit(w, h, long_edge);
        // The scan's pixels each one covers.
        let of = |i: usize, n: usize, full: usize| i * full / n..((i + 1) * full / n).max(i * full / n + 1);
        let mut plane = vec![0.0f32; nw * nh];
        plane.par_chunks_mut(nw).enumerate().for_each(|(y, row)| {
            for line in of(y, nh, h).map(|y| &mask[y * w..(y + 1) * w]) {
                for (x, v) in row.iter_mut().enumerate() {
                    if line[of(x, nw, w)].iter().any(|&m| m != 0) {
                        *v = 1.0;
                    }
                }
            }
        });
        if let Some(skew) = self.skew {
            plane = plenka_filmscan::deskew::straighten(&plane, nw, nh, skew);
        }
        Some(Proxy { planes: vec![plane], width: nw, height: nh, colors: None, ..*self })
    }

    /// A copy reduced to a long edge of `long_edge` pixels (from this
    /// one's; itself if it is no larger).
    pub fn reduced(&self, long_edge: usize) -> Proxy {
        let (nw, nh) = plenka_filmscan::resize::fit(self.width, self.height, long_edge);
        if (nw, nh) == (self.width, self.height) {
            return self.clone();
        }
        let _t = perf::stage("reduce", self.width * self.height);
        let planes = self.planes.par_iter().map(|p| plenka_filmscan::resize::resample(p, self.width, self.height, nw, nh)).collect();
        Proxy { planes, width: nw, height: nh, ..*self }
    }

    /// What puts the frame's perspective right, as `--perspective auto` does
    /// or one way alone, whatever `a` says of it.
    pub fn upright(&self, a: &ConvertArgs, which: plenka_filmscan::upright::Which) -> Found {
        let black = a.black.unwrap_or([0.0; 3]);
        let black = if self.planes.len() == 1 { &[0.0f32][..] } else { &black[..] };
        let dpi = self.resolution as f64 * self.width as f64 / self.full.0.max(1) as f64;
        let b = plenka_filmscan::crop::borders_with(&refs(&self.planes), self.width, self.height, dpi, black, film_of(a), None);
        plenka_filmscan::upright::find(&self.planes[self.planes.len() / 2], self.width, self.height, b.rect(), film_of(a), which)
    }

    /// The scan's size, mm.
    fn film(&self) -> (f64, f64) {
        let mm = |n: usize| n as f64 * 25.4 / self.resolution.max(1) as f64;
        (mm(self.full.0), mm(self.full.1))
    }

    /// Where the place `p` (mm) of the scan as read is once straightened.
    pub fn straightened(&self, p: (f64, f64)) -> (f64, f64) {
        self.skew.map_or(p, |s| s.straightened(p, self.film()))
    }

    /// The place on the scan as read of `p` on the straightened one.
    pub fn read(&self, p: (f64, f64)) -> (f64, f64) {
        self.skew.map_or(p, |s| s.read(p, self.film()))
    }

    /// The clean place to cover `stamp` with, another than `avoid`
    /// ([`plenka_filmscan::retouch::source`]).
    pub fn source(&self, stamp: &plenka_filmscan::retouch::Stamp, avoid: Option<(f64, f64)>) -> Option<(f64, f64)> {
        let place = Place::of_scan(self.full, self.resolution as f64, (self.width, self.height));
        plenka_filmscan::retouch::source(&refs(&self.planes), self.width, self.height, &place, self.skew, stamp, avoid)
    }

    /// The way to `stamp`'s source as it is taken: whole in the scan.
    pub fn from_within(&self, stamp: &plenka_filmscan::retouch::Stamp) -> Option<(f64, f64)> {
        stamp.from_within(self.skew, self.film())
    }

    /// Its long edge, pixels.
    pub fn long_edge(&self) -> usize {
        self.width.max(self.height)
    }

    /// Where the picture lies in the pixels of the scan straightened by
    /// [`warp_of`]: set by hand in `a` (`--picture`), else the roll's
    /// placement; cut to `--ratio`, shrunk to fit once so
    /// ([`cut_rect`]). `None`: the whole scan.
    pub fn picture(&self, a: &ConvertArgs, roll: &RollAnalysis, m: &Measured) -> Option<plenka_filmscan::frames::Rect> {
        cut_rect(a, &warp_of(a, m.upright), self.full, self.resolution as f64, roll.picture(m))
    }

    /// [`cut_region`] of this frame.
    pub fn region(&self, a: &ConvertArgs, roll: &RollAnalysis, m: &Measured) -> plenka_filmscan::frames::Rect {
        cut_region(a, self.full, self.resolution as f64, roll.picture(m))
    }

    /// The frame to render, reduced, as `a` cuts it: [`Proxy::picture`]
    /// from the scan straightened by [`warp_of`], retouched.
    pub fn cut(&self, a: &ConvertArgs, roll: &RollAnalysis, m: &Measured) -> Loaded {
        self.frame_until(self.picture(a, roll, m), warp_of(a, m.upright), &a.retouch, Stop::NEVER).expect("never stopped")
    }

    /// What a pipette reads at `at` (fractions of `picture`'s width and
    /// height in the scan straightened by `warp`, or of the whole scan without
    /// one): each plane's mean over a
    /// square of `mm` a side on the film (one pixel at least), so that a
    /// grain does not decide.
    pub fn sample(&self, picture: Option<plenka_filmscan::frames::Rect>, warp: impl Into<Warp>, at: (f32, f32), mm: f64) -> Vec<f32> {
        let whole = plenka_filmscan::frames::Rect { x: 0, y: 0, width: self.full.0, height: self.full.1 };
        let r = picture.unwrap_or(whole);
        let k = self.width as f64 / self.full.0.max(1) as f64;
        let cx = (r.x as f64 + at.0.clamp(0.0, 1.0) as f64 * r.width as f64) * k;
        let cy = (r.y as f64 + at.1.clamp(0.0, 1.0) as f64 * r.height as f64) * k;
        // Back from the straightened scan.
        let (cx, cy) = warp.into().back((self.width as f64, self.height as f64)).apply(cx, cy);
        let half = (mm / 25.4 * self.resolution as f64 * k / 2.0).max(0.5);
        let span = |c: f64, n: usize| {
            let a = ((c - half).floor().max(0.0) as usize).min(n - 1);
            (a, ((c + half).ceil() as usize).clamp(a + 1, n))
        };
        let ((x0, x1), (y0, y1)) = (span(cx, self.width), span(cy, self.height));
        let n = ((x1 - x0) * (y1 - y0)) as f64;
        self.planes.iter().map(|p| ((y0..y1).flat_map(|y| p[y * self.width + x0..y * self.width + x1].iter()).map(|&v| v as f64).sum::<f64>() / n) as f32).collect()
    }

    /// The scene-linear color of transmissions `t` ([`Proxy::sample`]) as a
    /// render of `a` on the analysis `an` has it before exposure and
    /// balance, a slide's through its scanner's colors. `None`: B&W.
    pub fn scene_of(&self, t: &[f32], an: &plenka_filmscan::negative::Analysis, a: &ConvertArgs) -> Option<[f32; 3]> {
        let t: [f32; 3] = t.try_into().ok()?;
        let black = a.black.unwrap_or([0.0; 3]);
        let tone = super::bw_params(a).tone;
        let s: [f32; 3] = std::array::from_fn(|c| an.scene_of(c, t[c], black[c], &tone));
        let Some(m) = self.colors.filter(|_| a.film == RollFilm::Slide && a.slide_color > 0.0) else { return Some(s) };
        let m = plenka_filmscan::color::partial(&m, a.slide_color, [1.0; 3]);
        Some(m.map(|row| row.iter().zip(s).map(|(m, s)| m * s).sum()))
    }

    /// The reduced frame, straightened and uncropped.
    pub fn whole(&self) -> Whole<'_> {
        Whole { planes: &self.planes, width: self.width, height: self.height, scan: self.full, resolution: self.resolution }
    }

    /// The frame to render, reduced: cut to `picture` (in the scan's
    /// pixels, as [`RollAnalysis::picture`] gives it), whole without one.
    /// Its resolution is the reduced one, so that what is set in
    /// micrometres on the film (grain, sharpening, local tone) looks the
    /// same as on the full render.
    pub fn frame(&self, picture: Option<plenka_filmscan::frames::Rect>) -> Loaded {
        self.frame_turned(picture, 0.0)
    }

    /// `picture` (in the scan's pixels; the whole scan without one) in the
    /// reduced pixels: at least one, within the frame, even for a picture
    /// against its far edge.
    fn cut_of(&self, picture: Option<plenka_filmscan::frames::Rect>) -> plenka_filmscan::frames::Rect {
        let (w, h) = (self.width, self.height);
        let Some(r) = picture else { return plenka_filmscan::frames::Rect { x: 0, y: 0, width: w, height: h } };
        let s = w as f64 / self.full.0 as f64;
        let at = |v: usize, max: usize| ((v as f64 * s).round() as usize).min(max);
        let (x0, y0) = (at(r.x, w - 1), at(r.y, h - 1));
        let (x1, y1) = (at(r.x + r.width, w).max(x0 + 1), at(r.y + r.height, h).max(y0 + 1));
        plenka_filmscan::frames::Rect { x: x0, y: y0, width: x1.min(w) - x0, height: y1.min(h) - y0 }
    }

    /// What the frame cut to `picture` really covers of it, its edges being
    /// on reduced pixels: left, top, right, bottom in the scan's pixels from
    /// the picture's corner (0, 0, its width, its height at full size).
    pub fn covered(&self, picture: Option<plenka_filmscan::frames::Rect>) -> [f64; 4] {
        let c = self.cut_of(picture);
        let (kx, ky) = (self.full.0 as f64 / self.width as f64, self.full.1 as f64 / self.height as f64);
        let (x, y) = picture.map_or((0.0, 0.0), |r| (r.x as f64, r.y as f64));
        [c.x as f64 * kx - x, c.y as f64 * ky - y, (c.x + c.width) as f64 * kx - x, (c.y + c.height) as f64 * ky - y]
    }

    /// [`Proxy::frame`] from the scan straightened by `warp`, degrees or more
    /// (the whole scan so without a picture).
    pub fn frame_turned(&self, picture: Option<plenka_filmscan::frames::Rect>, warp: impl Into<Warp>) -> Loaded {
        self.frame_until(picture, warp.into(), &[], Stop::NEVER).expect("never stopped")
    }

    /// [`Proxy::frame_turned`], `stamps` laid on the scan first: the copy
    /// kept stays as it was read.
    pub fn frame_retouched(&self, picture: Option<plenka_filmscan::frames::Rect>, warp: impl Into<Warp>, stamps: &[plenka_filmscan::retouch::Stamp], r: &dyn Report) -> Result<Loaded> {
        unless_stopped(self.frame_until(picture, warp.into(), stamps, stop_of(r)))
    }

    fn frame_until(&self, picture: Option<plenka_filmscan::frames::Rect>, warp: Warp, stamps: &[plenka_filmscan::retouch::Stamp], stop: Stop) -> std::result::Result<Loaded, Stopped> {
        let s = self.width as f64 / self.full.0 as f64;
        let (mut planes, mut w, mut h) = (self.planes.clone(), self.width, self.height);
        let mut place = Place::of_scan(self.full, self.resolution as f64, (w, h));
        retouch(&mut planes, w, h, &place, self.skew, stamps, stop)?;
        let cut = self.cut_of(picture);
        if !warp.is_none() {
            let _t = (!warp.is_turn()).then(|| perf::stage("perspective", cut.width * cut.height));
            planes = plenka_filmscan::perspective::cut(&planes, w, h, cut, &warp);
        } else if picture.is_some() {
            planes = planes.iter().map(|p| plenka_filmscan::crop::crop_plane(p, w, cut)).collect();
        }
        if !warp.is_none() || picture.is_some() {
            place = place.cut((w, h), (cut.x, cut.y), warp);
            (w, h) = (cut.width, cut.height);
        }
        let resolution = ((self.resolution as f64 * s).round() as u32).max(1);
        let color = if planes.len() == 3 { ColorFormat::Rgb48 } else { ColorFormat::Gray16 };
        Ok(Loaded {
            img: Image { width: w as u32, height: h as u32, color, resolution, data: Vec::new() },
            planes,
            mask: None,
            cleaned: self.cleaned,
            dirt: None,
            borders: None,
            skew: None,
            focus: None,
            upright: None,
            place,
            film: long_mm(self.full, self.resolution),
            colors: self.colors,
        })
    }
}

/// [`load_frame`] kept uncropped, for rendering again and again without
/// reading the scan: cleaned and straightened, at full size (`long_edge`
/// None) or reduced. Through [`Proxy::frame`] at full size, it is what
/// [`load_frame`] gives.
pub fn load_proxy(f: &RollFrame, a: &ConvertArgs, mask: Option<&[u8]>, known: Option<&Known>, long_edge: Option<usize>, r: &dyn Report) -> Result<Proxy> {
    let frame = load_straight(f, a, mask, known, r)?;
    Ok(match long_edge {
        Some(e) => Proxy::new(&frame, e),
        None => {
            let (w, h) = (frame.img.width as usize, frame.img.height as usize);
            Proxy { planes: frame.planes, width: w, height: h, full: (w, h), resolution: frame.img.resolution, cleaned: frame.cleaned, skew: frame.skew, colors: frame.colors }
        }
    })
}

/// The long edge of a scan of `size` pixels at `dpi`, mm.
fn long_mm(size: (usize, usize), dpi: u32) -> f64 {
    size.0.max(size.1) as f64 * 25.4 / dpi.max(1) as f64
}

/// [`load_frame`] before the crop. `mask` is the whole scan's.
fn load_whole(f: &RollFrame, a: &ConvertArgs, mask: Option<&[u8]>, r: &dyn Report) -> Result<Loaded> {
    let img = {
        let _t = perf::stage("read", 0);
        tiff::read(&f.input).with_context(|| format!("read {}", f.input.display()))?
    };
    let (w, h) = (img.width as usize, img.height as usize);
    let (place, film) = (Place::of_scan((w, h), img.resolution as f64, (w, h)), long_mm((w, h), img.resolution));
    if img.color.samples_per_pixel() == 1 {
        if f.ir.is_some() {
            r.line("  note: infrared cleaning does not work on silver B&W film; ignoring it (try --dust)".to_string());
        }
        let planes = vec![perf::timed("planes", w * h, || to_gray(&img).data)];
        return Ok(Loaded { img, planes, mask: None, cleaned: false, dirt: None, borders: None, skew: None, focus: None, upright: None, place, film, colors: None });
    }
    let mut planes: Vec<Vec<f32>> = perf::timed("planes", w * h, || crate::imageops::planes(&img, 0..3));
    let colors = scanner_colors(&f.input);
    let Some(ir_path) = &f.ir else {
        return Ok(Loaded { img, planes, mask: None, cleaned: false, dirt: None, borders: None, skew: None, focus: None, upright: None, place, film, colors });
    };
    if a.dust {
        r.line("  note: the infrared pass finds the dust; ignoring --dust".to_string());
    }
    let (mask, dirt) = match mask {
        Some(m) => (m.to_vec(), None),
        None => {
            let ir = perf::timed("read-ir", 0, || tiff::read(ir_path)).with_context(|| format!("read {}", ir_path.display()))?;
            let t = Instant::now();
            let rep = perf::timed("ice-detect", w * h, || infrared_defects(&img, &planes, &ir, a, r))?;
            if let Ok(path) = std::env::var("PLENKA_ICE_MASK") {
                let m = Image { width: img.width, height: img.height, color: ColorFormat::Gray8, resolution: img.resolution, data: rep.mask.clone() };
                write_tiff(&m, std::path::Path::new(&path))?;
            }
            let share = rep.defect_pixels as f64 * 100.0 / (w * h) as f64;
            r.line(format!(
                "  infrared cleaning: crosstalk {:.3}, noise {:.4}; {} defect px ({:.2}%), {:.1} s",
                rep.crosstalk,
                rep.noise,
                rep.defect_pixels,
                share,
                t.elapsed().as_secs_f64()
            ));
            (rep.mask, Some(Dirt::Infrared(share)))
        }
    };
    let [r, g, b] = &mut planes[..] else { unreachable!() };
    perf::timed("ice-repair", w * h, || plenka_filmscan::ice::repair(&mut [r, g, b], w, h, &mask));
    Ok(Loaded { img, planes, mask: Some(mask), cleaned: true, dirt, borders: None, skew: None, focus: None, upright: None, place, film, colors })
}

/// The matrix of the scanner that made the scan `path`, for slides: none for
/// one not measured, or a file that does not say.
pub(super) fn scanner_colors(path: &std::path::Path) -> Option<Matrix> {
    plenka_filmscan::color::slide_matrix(&tiff::read_meta(path).ok()?.scanner?)
}

pub fn refs(planes: &[Vec<f32>]) -> Vec<&[f32]> {
    planes.iter().map(|p| &p[..]).collect()
}
