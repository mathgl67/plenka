// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A camera's raw files. `rawler` (DNGLab) reads the sensor's values and what the
//! file says of them; the black and white levels and the colors
//! ([`plenka_filmscan::demosaic`]) are made here, the same bits on every processor.
//! The channels are kept as the sensor saw them: a negative's are inverted apart, a
//! slide's are balanced and brought to sRGB by [`super::color`].

use super::picture::{Head, Tags};
use crate::camera::{Levels, PARTS, STOPS};
use crate::tiff::Exposure;
use anyhow::{bail, ensure, Context, Result};
use plenka_drivers::esci::job::{ColorFormat, Image};
use plenka_filmscan::color::{camera_to_srgb, Matrix};
use plenka_filmscan::demosaic::{bayer, is_bayer, is_xtrans, xtrans, Filters, Pattern, LEAST, LEAST_XTRANS};
use rawler::decoders::{Decoder, RawDecodeParams};
use rawler::imgop::xyz::Illuminant;
use rawler::rawimage::{RawImage, RawImageData, RawPhotometricInterpretation};
use rawler::rawsource::RawSource;
use rayon::prelude::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// The names raw files end with; the content decides.
pub const EXTENSIONS: [&str; 18] = ["3fr", "arw", "cr2", "cr3", "crw", "dng", "erf", "fff", "iiq", "mef", "mos", "nef", "nrw", "orf", "pef", "raf", "rw2", "srw"];

/// Whether `p` has a raw file's name.
pub fn named(p: &Path) -> bool {
    p.extension().is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// What a raw file says besides its size.
#[derive(Clone, Debug)]
pub struct Raw {
    /// The camera, its maker first.
    pub camera: Option<String>,
    /// When the picture was taken, `YYYY:MM:DD HH:MM:SS`.
    pub date: Option<String>,
    /// What balances the channels, by the camera; green's is 1.
    pub balance: [f32; 3],
    /// The balanced channels to linear sRGB.
    pub matrix: Option<Matrix>,
    /// How it was exposed. None in a DNG made of several pictures, or developed: its values
    /// are no longer the sensor's.
    pub exposure: Option<Exposure>,
    /// Its picture on the sensor, the holder around the film cut off ([`window`]).
    part: Part,
}

/// Left, top, width, height, pixels of the sensor.
type Part = (usize, usize, usize, usize);

/// Its pixels.
pub struct Decoded {
    pub image: Image,
    /// The share of the picture, of 1, where film saturates the sensor ([`burnt`]).
    pub burnt: f64,
    /// The share that went past white by the gain asked.
    pub clipped: f64,
}

/// Whether `d` is a camera's raw file: by its first bytes, or a TIFF whose first
/// picture is a thumbnail or a mosaic. (A TIFF or a linear DNG of a scanning program has
/// its picture first.)
pub fn is_raw(d: &[u8]) -> bool {
    let at = |i: usize, s: &[u8]| d.get(i..).is_some_and(|d| d.starts_with(s));
    let own = at(0, b"FUJIFILMCCD-RAW") || at(4, b"ftypcrx") || at(0, b"IIU\0") || at(0, b"IIRO") || at(0, b"IIRS") || at(0, b"MMOR") || at(6, b"HEAPCCDR");
    let Some(t) = Tags::of(d) else { return own };
    own || at(8, b"CR\x02\0") || t.first(254).is_some_and(|v| v & 1 != 0) || t.first(262) == Some(CFA)
}

/// The photometric interpretation of a mosaic.
const CFA: u32 = 32803;

/// The most pixels a byte of the file gives, even of a blank picture.
const MOST_EXPANDED: usize = 64;
/// The memory making a picture takes, bytes a pixel.
const ROOM: u64 = 24;

/// Refuse a picture of `px` pixels a file of `len` bytes cannot hold, or the memory.
fn check_size(px: u64, len: usize) -> Result<()> {
    ensure!(px / MOST_EXPANDED as u64 <= len as u64, "damaged raw file: a picture larger than the file can hold");
    ensure!(crate::perf::available_mb().is_none_or(|mb| px.saturating_mul(ROOM) < mb << 20), "not enough memory for a picture of {} million pixels", px / 1_000_000);
    Ok(())
}

/// `f`, given the file `d` opened by `rawler`, whose panics (a camera or a value it does
/// not expect) are errors.
fn opened<T>(d: &[u8], f: impl FnOnce(&RawSource, &dyn Decoder) -> Result<T>) -> Result<T> {
    // Before it allocates by them: a header alone asks for nothing.
    if let Some(t) = Tags::of(d) {
        check_size(t.largest().context("damaged raw file: more values than it can hold")?, d.len())?;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let source = RawSource::new_from_slice(d);
        let decoder = rawler::get_decoder(&source).map_err(|e| refused(&e))?;
        f(&source, decoder.as_ref())
    }))
    .unwrap_or_else(|_| bail!("a raw file that cannot be read: damaged, or of a kind not known"))
}

fn is_dng(d: &[u8]) -> bool {
    Tags::of(d).is_some_and(|t| t.first(50706).is_some())
}

/// The sensor's values and its filters.
fn sensor(source: &RawSource, decoder: &dyn Decoder, dng: bool) -> Result<RawImage> {
    let mut r = decoder.raw_image(source, &RawDecodeParams::default(), false).map_err(|e| refused(&e))?;
    // rawler 0.8 moves a DNG's filters by its active area the wrong way: nothing for the 2
    // pixels of Bayer's, another place for the 6 of an X-Trans (`a_raw_of_an_x_trans`).
    let at = r.active_area.map(|a| a.p);
    if let (true, RawPhotometricInterpretation::Cfa(c), Some(at)) = (dng, &mut r.photometric, at) {
        let back = |v: usize, n: usize| if n == 0 { 0 } else { (n - 2 * v % n) % n };
        c.cfa = c.cfa.shift(back(at.x, c.cfa.width), back(at.y, c.cfa.height));
    }
    Ok(r)
}

fn refused(e: &rawler::RawlerError) -> anyhow::Error {
    // It repeats what the file says.
    let why: String = e.to_string().chars().map(|c| if c.is_control() { ' ' } else { c }).take(200).collect();
    anyhow::anyhow!("a raw file that cannot be read: {why}")
}

/// A name or a date of the file, that a terminal may show.
fn clean(s: &str) -> Option<String> {
    let s: String = s.trim().chars().filter(|c| !c.is_control()).take(60).collect();
    (!s.is_empty()).then_some(s)
}

fn is_date(s: &str) -> bool {
    s.len() == 19 && s.bytes().zip(b"0000:00:00 00:00:00").all(|(a, b)| if *b == b'0' { a.is_ascii_digit() } else { a == *b })
}

/// The part of the sensor that is the picture: left, top, width, height.
fn part(r: &RawImage) -> Result<Part> {
    let whole = (0, 0, r.width, r.height);
    let (x, y, w, h) = r.crop_area.or(r.active_area).map_or(whole, |a| (a.p.x, a.p.y, a.d.w, a.d.h));
    let inside = x.checked_add(w).is_some_and(|e| e <= r.width) && y.checked_add(h).is_some_and(|e| e <= r.height);
    ensure!(inside && w >= LEAST && h >= LEAST, "damaged raw file: its picture is not on its sensor");
    Ok((x, y, w, h))
}

/// How the pixels are laid.
enum Kind {
    Gray,
    Mosaic(Mosaic),
    /// The three colors at each pixel (a linear DNG).
    Whole,
}

/// A sensor's filters.
struct Mosaic {
    colors: Filters,
    /// The side of the blocks that have every color: 2, Bayer's; 3, Fujifilm's X-Trans.
    side: usize,
}

impl Mosaic {
    fn bayer(&self) -> Pattern {
        std::array::from_fn(|j| std::array::from_fn(|i| self.colors[j][i]))
    }

    fn color(&self, x: usize, y: usize) -> usize {
        usize::from(self.colors[y % 6][x % 6])
    }

    /// Each block of the rows `rows` (as many as its side, `w` wide), from row `y`: `f`
    /// given its pixels, value and color.
    fn blocks(&self, rows: &[f32], w: usize, y: usize, mut f: impl FnMut(&[(f32, usize)])) {
        let n = self.side;
        let mut block = [(0f32, 0usize); 9];
        for x in (0..w / n).map(|k| k * n) {
            for (k, b) in block[..n * n].iter_mut().enumerate() {
                let (i, j) = (x + k % n, k / n);
                *b = (rows[j * w + i], self.color(i, y + j));
            }
            f(&block[..n * n]);
        }
    }
}

/// The most of each color in a block.
fn most(block: &[(f32, usize)]) -> [f32; 3] {
    let mut most = [0f32; 3];
    block.iter().for_each(|&(v, c)| most[c] = most[c].max(v));
    most
}

fn kind(r: &RawImage, x: usize, y: usize) -> Result<Kind> {
    match &r.photometric {
        RawPhotometricInterpretation::BlackIsZero if r.cpp == 1 => Ok(Kind::Gray),
        RawPhotometricInterpretation::LinearRaw if r.cpp == 1 => Ok(Kind::Gray),
        RawPhotometricInterpretation::LinearRaw if r.cpp == 3 => Ok(Kind::Whole),
        RawPhotometricInterpretation::Cfa(c) if r.cpp == 1 => {
            let colors: Filters = std::array::from_fn(|j| std::array::from_fn(|i| c.cfa.color_at(y + j, x + i) as u8));
            let mosaic = match (c.cfa.width, c.cfa.height) {
                (2, 2) => Mosaic { colors, side: 2 },
                _ => Mosaic { colors, side: 3 },
            };
            let known = match mosaic.side {
                2 => is_bayer(&mosaic.bayer()),
                _ => (c.cfa.width, c.cfa.height) == (6, 6) && is_xtrans(&colors) && r.width.min(r.height) >= 2 * LEAST_XTRANS,
            };
            ensure!(known && r.fuji_rotation_width.is_none(), "a sensor whose filters are neither Bayer's nor X-Trans, not read: save it as a TIFF first");
            Ok(Kind::Mosaic(mosaic))
        }
        _ => bail!("a raw file of {} values a pixel, not read", r.cpp),
    }
}

/// The values of `part` of the sensor, from its black, 0, to its white, 1, not held
/// between them.
fn scaled(r: &RawImage, (x, y, w, h): Part) -> Result<Vec<f32>> {
    let (cpp, row) = (r.cpp, r.width * r.cpp);
    let len = match &r.data {
        RawImageData::Integer(v) => v.len(),
        RawImageData::Float(v) => v.len(),
    };
    ensure!(x + w <= r.width && y + h <= r.height && len >= row * r.height, "damaged raw file: values are missing");
    // From black to white, by the place on the sensor and in the pixel.
    let b = &r.blacklevel;
    let (bw, bh) = (b.width.max(1), b.height.max(1));
    let black = |i: usize, j: usize, c: usize| b.levels.get(((j % bh) * bw + i % bw) * b.cpp.max(1) + c.min(b.cpp.max(1) - 1)).or(b.levels.first()).map_or(0.0, |v| v.as_f32());
    let white = |c: usize| r.whitelevel.0.get(c).or(r.whitelevel.0.first()).map_or(65535.0, |&v| v as f32);
    ensure!((0..bh).all(|j| (0..bw).all(|i| (0..cpp).all(|c| white(c) - black(i, j, c) >= 1.0))), "damaged raw file: its white is under its black");
    // The levels repeat along a row: as many as a vector takes, and more.
    let period = bw * cpp;
    let along: Vec<(Vec<f32>, Vec<f32>)> = (0..bh).map(|j| (0..period * 64usize.div_ceil(period)).map(|k| {
        let (i, c) = (x + k / cpp, k % cpp);
        (black(i, j, c), white(c) - black(i, j, c))
    }).unzip()).collect();
    let mut v = vec![0f32; w * h * cpp];
    v.par_chunks_mut(w * cpp).enumerate().for_each(|(j, out)| {
        let j = j + y;
        let (black, range) = &along[j % bh];
        let from = j * row + x * cpp..;
        match &r.data {
            RawImageData::Integer(v) => fill(out, &v[from], black, range, f32::from),
            RawImageData::Float(v) => fill(out, &v[from], black, range, |v| if v.is_finite() { v } else { 0.0 }),
        }
    });
    Ok(v)
}

/// A row of `scaled`, its levels repeating.
#[inline(always)]
fn fill<T: Copy>(out: &mut [f32], v: &[T], black: &[f32], range: &[f32], value: impl Fn(T) -> f32) {
    for (out, v) in out.chunks_mut(black.len()).zip(v.chunks(black.len())) {
        let n = out.len();
        let (v, black, range) = (&v[..n], &black[..n], &range[..n]);
        for k in 0..n {
            out[k] = (value(v[k]) - black[k]) / range[k];
        }
    }
}

/// Pixels between the points of the sensor [`window`] looks at.
const STEP: usize = 12;
/// How bright the holder is at most, of the film's clearest parts; and how many times
/// brighter the film is at its edge.
const HOLDER: f32 = 0.08;
const EDGE: f32 = 3.0;

/// `whole` without the dark holder a camera sees around the film: opaque bands along the
/// sides, that end at once. Kept, they would be the picture's brightest tones, and the
/// resolution would be worked out from them.
fn window(r: &RawImage, whole: Part) -> Result<Part> {
    let (x, y, w, h) = whole;
    let (gw, gh) = (w / STEP, h / STEP);
    if gw < 40 || gh < 40 {
        return Ok(whole);
    }
    // Four rows of four pixels at each point: every color of a mosaic.
    let grid: Vec<f32> = (0..gh).into_par_iter().map(|j| {
        let rows = scaled(r, (x, y + j * STEP + STEP / 2 - 2, w, 4))?;
        let at = |i: usize, k: usize| rows[(k * w + i * STEP + STEP / 2 - 2) * r.cpp..][..4 * r.cpp].iter().sum::<f32>();
        Ok((0..gw).map(|i| (0..4).map(|k| at(i, k)).sum::<f32>() / (16 * r.cpp) as f32).collect::<Vec<f32>>())
    }).collect::<Result<Vec<_>>>()?.concat();
    let high = |v: &mut Vec<f32>| {
        let k = v.len() * 9 / 10;
        *v.select_nth_unstable_by(k, f32::total_cmp).1
    };
    let clear = high(&mut grid.clone());
    let columns: Vec<f32> = (0..gw).map(|i| high(&mut (0..gh).map(|j| grid[j * gw + i]).collect())).collect();
    let rows: Vec<f32> = (0..gh).map(|j| high(&mut grid[j * gw..][..gw].to_vec())).collect();
    // The points of a band from the first of `v`.
    let band = |v: &mut dyn ExactSizeIterator<Item = f32>| {
        let v: Vec<f32> = v.collect();
        let n = v.iter().position(|&v| v > HOLDER * clear).unwrap_or(0);
        let (out, inside) = (n.saturating_sub(3), v[(n + 3).min(v.len() - 1)]);
        if n > 0 && n < v.len() * 2 / 5 && inside > EDGE * v[out] { n } else { 0 }
    };
    let (left, right) = (band(&mut columns.iter().copied()), band(&mut columns.iter().rev().copied()));
    let (top, bottom) = (band(&mut rows.iter().copied()), band(&mut rows.iter().rev().copied()));
    // What is past the last point is the last's.
    let far = |n: usize, side: usize, points: usize| if n == 0 { 0 } else { n * STEP + side - points * STEP };
    Ok((x + left * STEP, y + top * STEP, w - left * STEP - far(right, w, gw), h - top * STEP - far(bottom, h, gh)))
}

/// What the raw file `d` says.
pub fn head(d: &[u8]) -> Result<Head> {
    Ok(looked_at(d)?.0)
}

/// [`head`], and the sensor's values.
fn looked_at(d: &[u8]) -> Result<(Head, RawImage)> {
    let dng = is_dng(d);
    opened(d, |source, decoder| {
        let params = RawDecodeParams::default();
        // Its size first, for the memory.
        let r = decoder.raw_image(source, &params, true).map_err(|e| refused(&e))?;
        check_size(r.width as u64 * r.height as u64, d.len())?;
        let r = sensor(source, decoder, dng)?;
        let whole = part(&r)?;
        let kind = kind(&r, whole.0, whole.1)?;
        let gray = matches!(kind, Kind::Gray);
        let part = window(&r, whole)?;
        let (w, h) = (part.2, part.3);
        let exif = decoder.raw_metadata(source, &params).ok().map(|m| m.exif);
        let date = exif.as_ref().and_then(|e| e.date_time_original.clone()).filter(|s| is_date(s));
        let exposure = exif.as_ref().filter(|_| !matches!(kind, Kind::Whole)).and_then(|e| {
            let time = e.exposure_time.as_ref().map(|t| (t.n, t.d))?;
            let aperture = e.fnumber.as_ref().map(|f| (f.n, f.d)).filter(|f| f.0 > 0 && f.1 > 0).unwrap_or((0, 0));
            // 65535: more than its tag holds, said in another.
            let iso = e.iso_speed_ratings.filter(|&v| v < u16::MAX).map(u32::from).or(e.iso_speed).unwrap_or(0);
            Some(Exposure { time, aperture, iso }).filter(Exposure::is_real)
        });
        let make = if r.clean_make.is_empty() { &r.make } else { &r.clean_make };
        let model = if r.clean_model.is_empty() { &r.model } else { &r.clean_model };
        let camera = clean(&if model.starts_with(make.as_str()) { model.clone() } else { format!("{make} {model}") });
        let g = r.wb_coeffs[1];
        let balance = [r.wb_coeffs[0] / g, 1.0, r.wb_coeffs[2] / g].map(|v| if v.is_finite() && (0.05..20.0).contains(&v) { v } else { 1.0 });
        let raw = Raw { camera, date, balance, matrix: matrix(&r), exposure, part };
        Ok((Head { size: (u32::try_from(w)?, u32::try_from(h)?), gray, jpeg: false, bits: 16, dpi: 0, orientation: 1, profile: None, fourth: None, raw: Some(Arc::new(raw)) }, r))
    })
}

fn matrix(r: &RawImage) -> Option<Matrix> {
    let near_day = [Illuminant::D65, Illuminant::D55, Illuminant::D50, Illuminant::D75, Illuminant::Daylight, Illuminant::Flash, Illuminant::A];
    let m = near_day.iter().find_map(|i| r.color_matrix.get(i)).filter(|m| m.len() == 9)?;
    camera_to_srgb(&std::array::from_fn(|i| std::array::from_fn(|j| f64::from(m[3 * i + j]))))
}

/// The pixels of the raw file `d`: 16 bits, linear, the channels the sensor's, from its
/// black to its white, brought to the roll's exposure where it is a `negative`.
pub fn decode(d: &[u8], head: &Head, negative: Option<Negative>) -> Result<Decoded> {
    let r = opened(d, |source, decoder| sensor(source, decoder, is_dng(d)))?;
    let part = head.raw.as_ref().context("not a raw file")?.part;
    let (x, y, w, h) = part;
    let kind = kind(&r, x, y)?;
    let mut v = scaled(&r, part)?;
    drop(r);
    let gain = negative.map_or(1.0, |n| n.gain);
    let word = |v: f32| ((v.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16).to_le_bytes();
    let bytes = |v: f32| word(if v >= FULL && negative.is_some() { 1.0 } else { v * gain });
    let clipped = if gain > 1.0 { v.par_iter().filter(|&&v| v < FULL && v * gain > 1.0).count() as f64 / v.len() as f64 } else { 0.0 };
    let (color, data, burnt) = match kind {
        Kind::Gray => (ColorFormat::Gray16, v.par_iter().map(|&v| bytes(v)).collect::<Vec<_>>().into_flattened(), 0.0),
        Kind::Whole => (ColorFormat::Rgb48, v.par_iter().map(|&v| bytes(v)).collect::<Vec<_>>().into_flattened(), 0.0),
        Kind::Mosaic(p) => {
            let full = full(&v, w, &p);
            // A gray subject alike in the three, for the demosaicing alone.
            let means = means(&v, w, &p);
            let even = means.map(|m| if m > 0.0 && means[1] > 0.0 { ((means[1] / m) as f32).clamp(1.0 / 16.0, 16.0) } else { 1.0 });
            v.par_chunks_mut(w).enumerate().for_each(|(j, row)| {
                let gains = p.colors[j % 6].map(|c| even[usize::from(c)]);
                row.iter_mut().enumerate().for_each(|(i, v)| *v *= gains[i % 6]);
            });
            let make = |rgb: [f32; 3]| {
                let seen: [f32; 3] = std::array::from_fn(|c| rgb[c] / even[c]);
                let [r, g, b] = match negative {
                    Some(n) => full.held(seen, n).map(word),
                    None => seen.map(word),
                };
                [r[0], r[1], g[0], g[1], b[0], b[1]]
            };
            let made = if p.side == 2 { bayer(&v, w, h, p.bayer(), make) } else { xtrans(&v, w, h, &p.colors, make) };
            (ColorFormat::Rgb48, made.into_flattened(), full.film)
        }
    };
    Ok(Decoded { image: Image { width: w as u32, height: h as u32, color, resolution: 0, data }, burnt, clipped })
}

/// The mean of each color of a mosaic.
fn means(v: &[f32], w: usize, p: &Mosaic) -> [f64; 3] {
    // Added row by row, in order: the same whatever the threads.
    let rows: Vec<[f64; 3]> = v.par_chunks(w).enumerate().map(|(j, row)| {
        let colors = p.colors[j % 6].map(usize::from);
        row.iter().enumerate().fold([0.0; 3], |mut s, (i, &v)| {
            s[colors[i % 6]] += f64::from(v);
            s
        })
    }).collect();
    let mut sum = [0.0; 3];
    rows.iter().for_each(|row| (0..3).for_each(|c| sum[c] += row[c]));
    // Greens to a red: 2, or 20 to 8.
    [sum[0], sum[1] / if p.side == 2 { 2.0 } else { 2.5 }, sum[2]]
}

/// The level from which a value is the sensor's most.
const FULL: f32 = 0.995;
/// The part of the bare light the clearest film lets through, at most.
const CLEAREST: f32 = 0.85;

/// How a negative's values are written.
#[derive(Clone, Copy)]
pub struct Negative {
    /// What brings them to the roll's exposure.
    pub gain: f32,
    /// Black and white: its channels are alike, one tells the others.
    pub gray: bool,
}

/// Where a color saturates the sensor.
struct Full {
    /// The share of the picture where it does through film, not in the bare light around
    /// it and in the perforations, which may.
    film: f64,
    /// The channel that gets the least light tells them apart: the bare light is its
    /// highest level, from this one.
    least: usize,
    light: f32,
    /// What each channel is of that one, through black and white film.
    ratios: [f32; 3],
}

impl Full {
    /// The values `v` of a pixel at the roll's exposure. The bare light is white, at any:
    /// the film's base is not to be looked for there. Film past what the sensor holds, in black
    /// and white, is what its least channel says.
    fn held(&self, v: [f32; 3], n: Negative) -> [f32; 3] {
        if v.iter().all(|&v| v < FULL) {
            return v.map(|v| v * n.gain);
        }
        if v[self.least] >= self.light {
            return [1.0; 3];
        }
        std::array::from_fn(|c| n.gain * if n.gray && v[c] >= FULL { v[c].max(v[self.least] * self.ratios[c]) } else { v[c] })
    }
}

/// How the light of the raw file `d` is spread, to judge its exposure.
pub fn levels(d: &[u8]) -> Result<Levels> {
    const BINS: usize = STOPS * PARTS;
    /// The share of the film over its clearest level: dust, hot pixels, the edges of the bare light.
    const OVER: f64 = 0.005;
    let (head, r) = looked_at(d)?;
    let raw = head.raw.context("not a raw file")?;
    let Kind::Mosaic(p) = kind(&r, raw.part.0, raw.part.1)? else { bail!("not a sensor's values") };
    let v = scaled(&r, raw.part)?;
    drop(r);
    let w = raw.part.2;
    let full = full(&v, w, &p);
    let bin = |v: f32| ((v.max(1e-6).log2() + STOPS as f32) * PARTS as f32).clamp(0.0, (BINS - 1) as f32) as usize;
    // One row of blocks in four is enough.
    let counts: Vec<[[u32; BINS]; 3]> = v.par_chunks_exact(4 * p.side * w).enumerate().map(|(k, rows)| {
        let mut n = [[0; BINS]; 3];
        p.blocks(&rows[..p.side * w], w, 4 * p.side * k, |block| {
            let most = most(block);
            let bare = most[full.least] >= full.light && most.iter().any(|&v| v >= FULL);
            if !bare {
                (0..3).for_each(|c| n[c][bin(most[c])] += 1);
            }
        });
        n
    }).collect();
    let n: [Vec<u32>; 3] = std::array::from_fn(|c| (0..BINS).map(|k| counts.iter().map(|n| n[c][k]).sum()).collect());
    let film: u32 = n[0].iter().sum();
    let blocks = counts.len() * (w / p.side);
    // Nothing but light past the sensor's most: the film is there too.
    let white = f64::from(film) < 0.05 * blocks as f64;
    let light = (blocks as f64 - f64::from(film)) > OVER * blocks as f64;
    let top = n.iter().filter_map(|n| {
        let mut over = 0;
        (0..BINS).rev().find(|&k| {
            over += n[k];
            f64::from(over) > OVER * f64::from(film)
        })
    }).max().unwrap_or(BINS - 1);
    let clear = (top + 1) as f32 / PARTS as f32 - STOPS as f32;
    let most = n.iter().flatten().copied().max().unwrap_or(0).max(1) as f32;
    Ok(Levels { exposure: raw.exposure, spread: n.map(|n| n.iter().map(|&n| n as f32 / most).collect()), clear, burnt: white || clear >= 0.0 || full.film >= super::BURNT, light })
}

fn full(v: &[f32], w: usize, p: &Mosaic) -> Full {
    let blocks = |f: &(dyn Fn([f32; 3]) -> usize + Sync)| -> usize {
        v.par_chunks_exact(p.side * w).enumerate().map(|(k, rows)| {
            let mut n = 0;
            p.blocks(rows, w, p.side * k, |block| n += f(most(block)));
            n
        }).sum()
    };
    let n = (v.len() / (p.side * p.side)).max(1);
    let m = means(v, w, p);
    let least = (0..3).min_by(|&a, &b| m[a].total_cmp(&m[b])).unwrap_or(0);
    // Its highest level, dust and hot pixels aside: a thousandth of the picture is over it.
    const STEPS: usize = 256;
    let counts: [AtomicUsize; STEPS] = std::array::from_fn(|_| AtomicUsize::new(0));
    // Only where a color is full: few pixels, or none.
    let full = blocks(&|c| {
        let full = c.iter().any(|&v| v >= FULL);
        if full {
            counts[((c[least] * STEPS as f32) as usize).min(STEPS - 1)].fetch_add(1, Ordering::Relaxed);
        }
        usize::from(full)
    });
    if full * 1000 < n {
        return Full { film: 0.0, least, light: FULL, ratios: [0.0; 3] };
    }
    let counts = counts.map(AtomicUsize::into_inner);
    let mut over = 0;
    let top = (0..STEPS).rev().find(|&k| {
        over += counts[k];
        over * 1000 >= n
    }).unwrap_or(0);
    let light = (CLEAREST * top as f32) as usize;
    let film: usize = counts[..light].iter().sum();
    // By the clear film the sensor holds: near what it does not.
    let sums: Vec<[f64; 3]> = v.par_chunks_exact(p.side * w).enumerate().map(|(k, rows)| {
        let mut s = [0.0; 3];
        p.blocks(rows, w, p.side * k, |block| {
            if block.iter().all(|&(v, _)| v < 0.9) && block.iter().any(|&(v, _)| v > 0.4) {
                let of: [usize; 3] = std::array::from_fn(|c| block.iter().filter(|b| b.1 == c).count());
                block.iter().for_each(|&(v, c)| s[c] += f64::from(v) / of[c] as f64);
            }
        });
        s
    }).collect();
    let sum = sums.iter().fold([0.0; 3], |s, v| std::array::from_fn(|c| s[c] + v[c]));
    let ratios = sum.map(|v| if sum[least] > 0.0 { (v / sum[least]) as f32 } else { 0.0 });
    Full { film: film as f64 / n as f64, least, light: light as f32 / STEPS as f32, ratios }
}

/// Keep the raw file `d` at `path` as a DNG, its mosaic unchanged, compressed without
/// loss.
pub fn keep(d: &[u8], name: &str, path: &Path) -> Result<()> {
    use rawler::dng::{convert::{convert_raw_source, ConvertParams}, CropMode, DngCompression, DngPhotometricConversion};
    // Read by rawler, an X-Trans' filters would be written at another place ([`sensor`]).
    let as_it_is = is_dng(d) && opened(d, |source, decoder| {
        let r = decoder.raw_image(source, &RawDecodeParams::default(), true).map_err(|e| refused(&e))?;
        Ok(matches!(&r.photometric, RawPhotometricInterpretation::Cfa(c) if c.cfa.width > 2))
    })?;
    if as_it_is {
        return crate::atomic::write_in_roll(path, d).with_context(|| format!("write {}", path.display()));
    }
    let params = ConvertParams {
        embedded: false,
        compression: DngCompression::Lossless,
        photometric_conversion: DngPhotometricConversion::Original,
        crop: CropMode::Best,
        preview: true,
        thumbnail: true,
        software: format!("plenka {}", crate::VERSION),
        ..ConvertParams::default()
    };
    let mut made = std::io::Cursor::new(Vec::new());
    opened(d, |source, _| convert_raw_source(source, &mut made, name, &params).map_err(|e| anyhow::anyhow!("the DNG was not made: {e}")).map(|_| ()))?;
    crate::atomic::write_in_roll(path, made.into_inner()).with_context(|| format!("write {}", path.display()))
}
