// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Negative to positive conversion of a roll, or slides to pictures.

use crate::contact;
use crate::files::{self, frame_number, ir_path};
use crate::imageops::{plane, rotate_plane, mirror_plane, run_dust, to_gray};
use crate::output::{write_linear_dng, write_planes, write_tiff};
use crate::recipes::{Recipe, Recipes};
use crate::settings::{ColorSpaceArg, ConvertArgs, CropArg, Extra, OutFormat, RollFilm, Rotate};
use crate::progress::{Cancelled, Event, Pass, Report};
use crate::settings_file::{Layer, SettingsFile, FILM};
use crate::tiff;
use anyhow::{bail, Context, Result};
use plenka_epson::esci::job::{ColorFormat, Image};
use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub fn bw_params(a: &ConvertArgs) -> filmscan::negative::BwParams {
    filmscan::negative::BwParams {
        film_gamma: a.film_gamma,
        black_clip: a.black_clip / 100.0,
        white_clip: a.white_clip / 100.0,
        neutral_mids: a.neutral_mids,
        positive: a.film == RollFilm::Slide,
        tone: filmscan::negative::Tone { exposure: a.exposure.0, shoulder: a.shoulder, balance: a.balance.unwrap_or([0.0; 3]), ..Default::default() },
        ..Default::default()
    }
}

pub fn report_analysis(an: &filmscan::negative::Analysis, a: &ConvertArgs, r: &dyn Report) {
    let names: &[&str] = if an.bases.len() == 3 { &["R: ", "G: ", "B: "] } else { &[""] };
    if an.positive {
        r.line("  slides: exposed, not inverted".to_string());
    }
    for (c, name) in names.iter().enumerate().filter(|_| !an.positive) {
        let (d_black, d_white) = an.ends[c];
        r.line(format!(
            "  {name}film base {:.3} (D {:.3}), density above base: black {:.3}, white {:.3} (range {:.2}, {:.1} stops at gamma {:.2})",
            an.bases[c],
            -an.bases[c].log10(),
            d_black,
            d_white,
            d_white - d_black,
            (d_white - d_black) / an.gammas[c] / 2f32.log10(),
            an.gammas[c]
        ));
    }
    if let Some(m) = &an.mid_gammas {
        r.line(format!("  contrast for neutral midtones: R {:.2}, G {:.2}, B {:.2} ({:.0}% of pixels near gray)", m[0], m[1], m[2], an.neutral_share * 100.0));
    }
    let how = if a.exposure.0.is_none() { "auto" } else { "set" };
    let knee = if a.shoulder >= 1.0 { "no shoulder".to_string() } else { format!("shoulder at {}", a.shoulder) };
    r.line(format!("  exposure {:+.2} stops ({how}), {knee}", an.exposure));
}

/// Stop here if the work is cancelled (between the steps of a frame: a
/// newer render asked, in the interface).
fn check(r: &dyn Report) -> Result<()> {
    if r.cancelled() {
        return Err(Cancelled.into());
    }
    Ok(())
}

/// A conversion pass reaches a frame; the work stops here if cancelled.
fn frame_event(r: &dyn Report, pass: Pass, index: usize, count: usize, f: &RollFrame) -> Result<()> {
    check(r)?;
    r.event(Event::Frame { pass, index, count, input: &f.input });
    Ok(())
}

/// One negative to convert: a linear scan, its infrared pass if any, and
/// the files its positive goes to.
#[derive(Clone)]
pub struct RollFrame {
    pub input: PathBuf,
    pub ir: Option<PathBuf>,
    pub outputs: Vec<Output>,
    /// The infrared defects, when already found (by `scan-frames`).
    pub mask: Option<Vec<u8>>,
    /// The frame's own settings, when it has some (`[frames.N]` of the
    /// settings file): the roll's with the frame's differences.
    pub args: Option<ConvertArgs>,
}

/// A file a positive is written to.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub path: PathBuf,
    pub format: OutFormat,
    /// The long edge, pixels; none: the scan's full size.
    pub size: Option<u32>,
    pub quality: u8,
    /// Bits per sample of a TIFF.
    pub bits: u8,
    pub space: ColorSpaceArg,
}

impl Output {
    /// The positive at `path` as the conversion options say (`--format`,
    /// else from the name; `--resize`…), then its reduced copies
    /// (`--extra`).
    pub fn of_args(path: &Path, a: &ConvertArgs) -> Vec<Output> {
        let main = Output { path: path.to_path_buf(), format: a.format.unwrap_or_else(|| OutFormat::of_path(path)), size: a.resize, quality: a.jpeg_quality, bits: a.output_depth, space: a.color_space };
        let extras = a.extra.iter().map(|e| Output { path: extra_path(path, e), format: e.format, size: Some(e.long_edge), ..main.clone() });
        std::iter::once(main.clone()).chain(extras).collect()
    }

    /// The positive at `path` as `recipe` makes it.
    pub fn of_recipe(path: PathBuf, recipe: &Recipe) -> Output {
        Output { path, format: recipe.format, size: recipe.size, quality: recipe.quality, bits: recipe.bits, space: recipe.color_space }
    }
}

/// What a render is for: the encoded positive (`display`: TIFF, JPEG, the
/// screen), the linear values of a DNG (`linear`), or both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Need {
    pub display: bool,
    pub linear: bool,
}

impl Need {
    pub const DISPLAY: Need = Need { display: true, linear: false };

    fn of(outputs: &[&Output]) -> Need {
        Need { display: outputs.iter().any(|o| o.format != OutFormat::Dng), linear: outputs.iter().any(|o| o.format == OutFormat::Dng) }
    }
}

/// The outputs by the color space they are rendered in, in their order; a
/// DNG (linear, its own colors) goes with the first.
fn by_space(outputs: &[Output]) -> Vec<(ColorSpaceArg, Vec<&Output>)> {
    let mut groups: Vec<(ColorSpaceArg, Vec<&Output>)> = Vec::new();
    for o in outputs.iter().filter(|o| o.format != OutFormat::Dng) {
        match groups.iter_mut().find(|g| g.0 == o.space) {
            Some(g) => g.1.push(o),
            None => groups.push((o.space, vec![o])),
        }
    }
    let dng: Vec<&Output> = outputs.iter().filter(|o| o.format == OutFormat::Dng).collect();
    if !dng.is_empty() {
        match groups.first_mut() {
            Some(g) => g.1.extend(dng),
            None => groups.push((ColorSpaceArg::Srgb, dng)),
        }
    }
    groups
}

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
    /// How dusty the frame is, when the infrared pass was measured here.
    pub dirt: Option<Dirt>,
    /// The borders found around the picture (`--crop auto`).
    pub borders: Option<filmscan::crop::Borders>,
    /// The lean corrected (`--deskew auto`).
    pub skew: Option<filmscan::deskew::Skew>,
}

/// How dusty a frame is, as measured by the cleaning.
#[derive(Clone, Copy, Debug)]
pub enum Dirt {
    /// Percent of the frame's pixels found defective in the infrared pass.
    Infrared(f64),
    /// Specks removed per cm² of film by `--dust` (B&W).
    Specks(f64),
}

impl Dirt {
    /// Over the `--dust-warn` thresholds.
    pub fn too_much(self, a: &ConvertArgs) -> bool {
        match self {
            Dirt::Infrared(p) => a.dust_warn > 0.0 && p > a.dust_warn,
            Dirt::Specks(n) => a.dust_warn_specks > 0.0 && n > a.dust_warn_specks,
        }
    }

    pub fn describe(self) -> String {
        match self {
            Dirt::Infrared(p) => format!("{p:.2}% of the frame defective in infrared"),
            Dirt::Specks(n) => format!("{n:.1} dust specks per cm²"),
        }
    }
}

/// Infrared cleaning settings.
fn ice_params(a: &ConvertArgs) -> filmscan::ice::IceParams {
    filmscan::ice::IceParams { max_width_mm: a.ice_width, threshold: a.ice_threshold, ..Default::default() }
}

/// Defects found in the infrared pass `ir` of a color scan whose linear
/// planes are `planes`.
pub fn infrared_defects(img: &Image, planes: &[Vec<f32>], ir: &Image, a: &ConvertArgs) -> Result<filmscan::ice::IceReport> {
    let (w, h) = (img.width as usize, img.height as usize);
    if (ir.width, ir.height) != (img.width, img.height) {
        bail!("infrared is {}x{}, image {}x{}", ir.width, ir.height, img.width, img.height);
    }
    let p = ice_params(a);
    let vis: Vec<f32> = (0..w * h).map(|i| (planes[0][i] + planes[1][i] + planes[2][i]) / 3.0).collect();
    Ok(filmscan::ice::defect_mask(&plane(ir, 0), &vis, w, h, img.resolution as f64, &p))
}

/// Print the frames over the dust thresholds; `rescan(i)` gives the command
/// to scan frame `i` again, when known.
pub fn report_dirt(dirt: &[(usize, String, Dirt)], a: &ConvertArgs, rescan: &dyn Fn(usize) -> Option<String>, r: &dyn Report) {
    let dusty: Vec<_> = dirt.iter().filter(|(_, _, d)| d.too_much(a)).collect();
    if dusty.is_empty() {
        return;
    }
    r.line("\nDusty frames: clean the film (blower, antistatic brush; the holder too) and scan them again:".to_string());
    for (i, name, d) in dusty {
        r.line(format!("  frame {} ({name}): {}", i + 1, d.describe()));
        if let Some(cmd) = rescan(*i) {
            r.line(format!("    {cmd}"));
        }
    }
}

/// A frame's linear planes (1 or 3), after infrared cleaning when the frame
/// has an infrared pass. `mask`: the defects found, so that a second load
/// can repair them without detecting again.
/// With `--crop auto`, the frame is cut to `picture` (the roll's
/// placement), or else to the borders found on it alone.
pub fn load_frame(f: &RollFrame, a: &ConvertArgs, mask: Option<&[u8]>, picture: Option<filmscan::frames::Rect>, r: &dyn Report) -> Result<Loaded> {
    Ok(crop_loaded(load_straight(f, a, mask, r)?, a, picture))
}

/// [`load_frame`] before the crop: cleaned, straightened, its borders
/// measured.
fn load_straight(f: &RollFrame, a: &ConvertArgs, mask: Option<&[u8]>, r: &dyn Report) -> Result<Loaded> {
    let mut frame = load_whole(f, a, mask, r)?;
    check(r)?;
    frame.img.data = Vec::new();
    let (w, h) = (frame.img.width as usize, frame.img.height as usize);
    let black = a.black.unwrap_or([0.0; 3]);
    let black = if frame.planes.len() == 1 { &[0.0f32][..] } else { &black[..] };
    let film = match a.film {
        RollFilm::Negative => filmscan::frames::Film::Negative,
        RollFilm::Slide => filmscan::frames::Film::Positive,
    };
    if a.deskew == CropArg::Auto {
        let dpi = frame.img.resolution as f64;
        let skew = filmscan::deskew::measure(&refs(&frame.planes), w, h, dpi, black, film);
        if !skew.is_straight() {
            frame.planes = frame.planes.par_iter().map(|p| filmscan::deskew::straighten(p, w, h, skew)).collect();
            frame.skew = Some(skew);
        }
        check(r)?;
    }
    if a.crop == CropArg::Auto {
        frame.borders = Some(filmscan::crop::borders(&refs(&frame.planes), w, h, frame.img.resolution as f64, black, film));
    }
    Ok(frame)
}

/// `frame` cut to the picture set by hand (`--picture`), else to `picture`
/// (`--crop auto`), or to the borders found on it alone.
fn crop_loaded(mut frame: Loaded, a: &ConvertArgs, picture: Option<filmscan::frames::Rect>) -> Loaded {
    let (w, h) = (frame.img.width as usize, frame.img.height as usize);
    let r = match (manual_picture(a, (w, h), frame.img.resolution as f64), a.crop, frame.borders) {
        (Some(r), _, _) => r,
        (None, CropArg::Auto, Some(b)) => picture.unwrap_or_else(|| b.place(picture_size(&[], a))),
        _ => return frame,
    };
    if (r.width, r.height) != (w, h) {
        frame.planes = frame.planes.par_iter().map(|p| filmscan::crop::crop_plane(p, w, r)).collect();
        (frame.img.width, frame.img.height) = (r.width as u32, r.height as u32);
    }
    frame
}

/// The picture set by hand (`--picture`, mm), in the pixels of a scan of
/// `size` at `dpi`, within it.
pub fn manual_picture(a: &ConvertArgs, (w, h): (usize, usize), dpi: f64) -> Option<filmscan::frames::Rect> {
    let (l, t, pw, ph) = a.picture?;
    let px = |mm: f64| (mm / 25.4 * dpi).round().max(0.0) as usize;
    let (x, y) = (px(l).min(w.saturating_sub(1)), px(t).min(h.saturating_sub(1)));
    Some(filmscan::frames::Rect { x, y, width: px(pw).clamp(1, w - x), height: px(ph).clamp(1, h - y) })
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
    /// `frame` (straightened, uncropped) reduced to a long edge of
    /// `long_edge` pixels.
    fn new(frame: &Loaded, long_edge: usize) -> Proxy {
        let (w, h) = (frame.img.width as usize, frame.img.height as usize);
        let (nw, nh) = filmscan::resize::fit(w, h, long_edge);
        let planes = frame.planes.iter().map(|p| if (nw, nh) == (w, h) { p.clone() } else { filmscan::resize::resample(p, w, h, nw, nh) }).collect();
        Proxy { planes, width: nw, height: nh, full: (w, h), resolution: frame.img.resolution }
    }

    /// A copy reduced to a long edge of `long_edge` pixels (from this
    /// one's; itself if it is no larger).
    pub fn reduced(&self, long_edge: usize) -> Proxy {
        let (nw, nh) = filmscan::resize::fit(self.width, self.height, long_edge);
        if (nw, nh) == (self.width, self.height) {
            return self.clone();
        }
        let planes = self.planes.iter().map(|p| filmscan::resize::resample(p, self.width, self.height, nw, nh)).collect();
        Proxy { planes, width: nw, height: nh, ..*self }
    }

    /// Its long edge, pixels.
    pub fn long_edge(&self) -> usize {
        self.width.max(self.height)
    }

    /// Where the picture lies in the scan's pixels: set by hand in `a`
    /// (`--picture`), else the roll's placement.
    pub fn picture(&self, a: &ConvertArgs, roll: &RollAnalysis, m: &Measured) -> Option<filmscan::frames::Rect> {
        manual_picture(a, self.full, self.resolution as f64).or_else(|| roll.picture(m))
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
    pub fn frame(&self, picture: Option<filmscan::frames::Rect>) -> Loaded {
        let s = self.width as f64 / self.full.0 as f64;
        let (mut planes, mut w, mut h) = (self.planes.clone(), self.width, self.height);
        if let Some(r) = picture {
            let at = |v: usize, max: usize| ((v as f64 * s).round() as usize).min(max);
            // At least one reduced pixel, within the frame, even for a
            // picture against its far edge.
            let (x0, y0) = (at(r.x, w - 1), at(r.y, h - 1));
            let (x1, y1) = (at(r.x + r.width, w).max(x0 + 1), at(r.y + r.height, h).max(y0 + 1));
            let cut = filmscan::frames::Rect { x: x0, y: y0, width: x1.min(w) - x0, height: y1.min(h) - y0 };
            planes = planes.iter().map(|p| filmscan::crop::crop_plane(p, w, cut)).collect();
            (w, h) = (cut.width, cut.height);
        }
        let resolution = ((self.resolution as f64 * s).round() as u32).max(1);
        let color = if planes.len() == 3 { ColorFormat::Rgb48 } else { ColorFormat::Gray16 };
        Loaded {
            img: Image { width: w as u32, height: h as u32, color, resolution, data: Vec::new() },
            planes,
            mask: None,
            dirt: None,
            borders: None,
            skew: None,
        }
    }
}

/// [`load_frame`] kept uncropped, for rendering again and again without
/// reading the scan: cleaned and straightened, at full size (`long_edge`
/// None) or reduced. Through [`Proxy::frame`] at full size, it is what
/// [`load_frame`] gives.
pub fn load_proxy(f: &RollFrame, a: &ConvertArgs, mask: Option<&[u8]>, long_edge: Option<usize>, r: &dyn Report) -> Result<Proxy> {
    let frame = load_straight(f, a, mask, r)?;
    Ok(match long_edge {
        Some(e) => Proxy::new(&frame, e),
        None => {
            let (w, h) = (frame.img.width as usize, frame.img.height as usize);
            Proxy { planes: frame.planes, width: w, height: h, full: (w, h), resolution: frame.img.resolution }
        }
    })
}

/// [`load_frame`] before the crop. `mask` is the whole scan's.
fn load_whole(f: &RollFrame, a: &ConvertArgs, mask: Option<&[u8]>, r: &dyn Report) -> Result<Loaded> {
    let img = tiff::read(&f.input).with_context(|| format!("read {}", f.input.display()))?;
    let (w, h) = (img.width as usize, img.height as usize);
    if img.color.samples_per_pixel() == 1 {
        if f.ir.is_some() {
            r.line("  note: infrared cleaning does not work on silver B&W film; ignoring it (try --dust)".to_string());
        }
        let planes = vec![to_gray(&img).data];
        return Ok(Loaded { img, planes, mask: None, dirt: None, borders: None, skew: None });
    }
    let mut planes: Vec<Vec<f32>> = (0..3).into_par_iter().map(|c| plane(&img, c)).collect();
    let Some(ir_path) = &f.ir else {
        if a.dust {
            r.line("  note: --dust works on gray scans; for color use the infrared pass".to_string());
        }
        return Ok(Loaded { img, planes, mask: None, dirt: None, borders: None, skew: None });
    };
    let (mask, dirt) = match mask {
        Some(m) => (m.to_vec(), None),
        None => {
            let ir = tiff::read(ir_path).with_context(|| format!("read {}", ir_path.display()))?;
            let t = Instant::now();
            let rep = infrared_defects(&img, &planes, &ir, a)?;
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
    filmscan::ice::repair(&mut [r, g, b], w, h, &mask);
    Ok(Loaded { img, planes, mask: Some(mask), dirt, borders: None, skew: None })
}

pub fn refs(planes: &[Vec<f32>]) -> Vec<&[f32]> {
    planes.iter().map(|p| &p[..]).collect()
}

/// What the analysis pass measures on a frame: all the roll's analysis
/// needs from it, small enough to keep for every frame of a roll.
#[derive(Debug, Clone)]
pub struct Measured {
    /// The frame's samples for the roll's analysis (one frame).
    pub samples: filmscan::negative::Collector,
    /// The infrared defects, found once, repaired again for the render.
    pub mask: Option<Vec<u8>>,
    /// The borders found around the picture (`--crop auto`).
    pub borders: Option<filmscan::crop::Borders>,
    /// The lean corrected (`--deskew auto`).
    pub skew: Option<filmscan::deskew::Skew>,
    /// What each side shows, for `--rotate auto`.
    pub sides: filmscan::orient::Sides,
    /// How dusty the frame is, when its infrared pass was measured.
    pub dirt: Option<Dirt>,
}

/// An empty collector for frames with `planes`' channels.
fn collector(planes: &[Vec<f32>], a: &ConvertArgs) -> filmscan::negative::Collector {
    let black = if planes.len() == 3 { a.black.unwrap_or([0.0; 3]).to_vec() } else { vec![0.0] };
    filmscan::negative::Collector::new(&black, bw_params(a).inset)
}

/// `--base` must give one value per channel; `--black` is for color.
fn check_base(channels: usize, a: &ConvertArgs, r: &dyn Report) -> Result<()> {
    if channels == 1 && a.black.is_some() {
        r.line("  note: --black is for color scans; ignored on this gray scan".to_string());
    }
    match &a.base {
        Some(b) if b.0.len() != channels => {
            bail!("--base needs {} for {} scans", if channels == 3 { "r,g,b" } else { "one value" }, if channels == 3 { "color" } else { "gray" })
        }
        _ => Ok(()),
    }
}

/// The analysis pass on one frame of a roll: load it (infrared cleaning,
/// deskew, borders) and keep what the roll's analysis needs.
pub fn measure_frame(f: &RollFrame, a: &ConvertArgs, r: &dyn Report) -> Result<Measured> {
    Ok(measure(f, a, None, r)?.0)
}

/// [`measure_frame`], and the frame reduced to a long edge of
/// `long_edge` pixels for previews: the frame is read once.
pub fn measure_with_proxy(f: &RollFrame, a: &ConvertArgs, long_edge: usize, r: &dyn Report) -> Result<(Measured, Proxy)> {
    let (m, p) = measure(f, a, Some(long_edge), r)?;
    Ok((m, p.expect("asked")))
}

fn measure(f: &RollFrame, a: &ConvertArgs, proxy: Option<usize>, r: &dyn Report) -> Result<(Measured, Option<Proxy>)> {
    let a = f.args.as_ref().unwrap_or(a);
    let straight = load_straight(f, a, f.mask.as_deref(), r)?;
    let proxy = proxy.map(|long_edge| Proxy::new(&straight, long_edge));
    let frame = crop_loaded(straight, a, None);
    check_base(frame.planes.len(), a, r)?;
    let mut samples = collector(&frame.planes, a);
    samples.add(&refs(&frame.planes), frame.img.width as usize, frame.img.height as usize);
    if let Some(s) = frame.skew {
        let axes: Vec<String> = [("horizontal edges", s.horizontal), ("vertical edges", s.vertical)]
            .iter()
            .filter(|(_, a)| a.abs() >= filmscan::deskew::MIN_DEGREES)
            .map(|(n, a)| format!("{n} {:+.2}°", -a))
            .collect();
        r.line(format!("  straightened: {}", axes.join(", ")));
    }
    let m = Measured { sides: side_cues(&frame, a), samples, mask: frame.mask, borders: frame.borders, skew: frame.skew, dirt: frame.dirt };
    Ok((m, proxy))
}

/// The roll's rendering, from its frames' measurements: one analysis
/// (or one per frame around it, `--adapt`; or each frame's alone,
/// `--per-frame`), one picture size, the rotations.
#[derive(Debug, Clone)]
pub struct RollAnalysis {
    pub analysis: filmscan::negative::Analysis,
    /// `--adapt`: each frame's own, around the roll's; `--per-frame`:
    /// each frame's alone.
    pub adapted: Option<Vec<filmscan::negative::Analysis>>,
    /// The size (mm) of the frames' pictures, where known.
    pub size: (Option<f64>, Option<f64>),
    /// Each frame's rotation, degrees.
    pub rotations: Vec<u16>,
}

impl RollAnalysis {
    /// The analysis frame `i` is rendered with.
    pub fn of_frame(&self, i: usize) -> &filmscan::negative::Analysis {
        self.adapted.as_ref().map_or(&self.analysis, |f| &f[i])
    }

    /// Where the picture of a frame lies in its scan (`--crop auto`).
    pub fn picture(&self, m: &Measured) -> Option<filmscan::frames::Rect> {
        m.borders.map(|b| b.place(self.size))
    }
}

/// The analysis `f` is rendered with: `an`, with the frame's own exposure
/// when it sets one.
pub fn with_own_exposure<'a>(an: &'a filmscan::negative::Analysis, f: &RollFrame) -> std::borrow::Cow<'a, filmscan::negative::Analysis> {
    match f.args.as_ref().and_then(|fa| fa.exposure.0) {
        Some(x) => std::borrow::Cow::Owned(filmscan::negative::Analysis { exposure: x, ..an.clone() }),
        None => std::borrow::Cow::Borrowed(an),
    }
}

/// The slow part of [`analyse_roll`], kept between calls on the same
/// measurements: the frames' samples merged, and their analysis for the
/// settings it depends on (a roll of 18 frames takes about 2 s). Use one
/// cache per set of measurements: a new one when a frame is measured again
/// or added.
#[derive(Default)]
pub struct AnalysisCache {
    merged: std::sync::OnceLock<filmscan::negative::Collector>,
    analysis: std::sync::Mutex<Option<(AnalysisKey, filmscan::negative::Analysis)>>,
}

/// What the roll's analysis depends on besides its samples (its exposure,
/// when given, only replaces the automatic one).
#[derive(Clone, PartialEq)]
struct AnalysisKey {
    film_gamma: f32,
    black_clip: f64,
    white_clip: f64,
    neutral_mids: f32,
    base: Option<Vec<f32>>,
    film: RollFilm,
}

impl AnalysisCache {
    /// The analysis of the roll's samples (`measured`, the same each
    /// call) with the settings `a`.
    fn analysis(&self, measured: &[&Measured], a: &ConvertArgs) -> filmscan::negative::Analysis {
        let col = self.merged.get_or_init(|| {
            let mut col = measured[0].samples.clone();
            for m in &measured[1..] {
                col.merge(&m.samples);
            }
            col
        });
        let base = a.base.as_ref().map(|b| b.0.clone());
        let key = AnalysisKey { film_gamma: a.film_gamma, black_clip: a.black_clip, white_clip: a.white_clip, neutral_mids: a.neutral_mids, base, film: a.film };
        let mut kept = self.analysis.lock().unwrap_or_else(|e| e.into_inner());
        let mut an = match &*kept {
            Some((k, an)) if *k == key => an.clone(),
            _ => {
                // With the automatic exposure: a given one replaces it below.
                let mut params = bw_params(a);
                params.tone.exposure = None;
                let an = col.analyze(&params, key.base.as_deref());
                *kept = Some((key, an.clone()));
                an
            }
        };
        if let Some(x) = a.exposure.0 {
            an.exposure = x;
        }
        an
    }
}

/// Analyse a roll from its frames' measurements (`measured[i]` is
/// `frames[i]`'s), and report it.
pub fn analyse_roll<M: std::borrow::Borrow<Measured>>(frames: &[RollFrame], measured: &[M], a: &ConvertArgs, r: &dyn Report) -> Result<RollAnalysis> {
    analyse_roll_cached(frames, measured, a, &AnalysisCache::default(), r)
}

/// [`analyse_roll`], the slow part kept in `cache` for the next call on
/// the same measurements.
pub fn analyse_roll_cached<M: std::borrow::Borrow<Measured>>(frames: &[RollFrame], measured: &[M], a: &ConvertArgs, cache: &AnalysisCache, r: &dyn Report) -> Result<RollAnalysis> {
    let params = bw_params(a);
    let measured: Vec<&Measured> = measured.iter().map(|m| m.borrow()).collect();
    if measured.is_empty() {
        bail!("nothing to convert");
    }
    let analysis = cache.analysis(&measured, a);
    let col = cache.merged.get().expect("merged by the analysis");
    r.line("Roll:".to_string());
    report_analysis(&analysis, a, r);
    // One camera gate: the frames' pictures have one size, which places
    // the edges a frame could not find.
    let sides: Vec<filmscan::orient::Sides> = measured.iter().map(|m| m.sides).collect();
    if a.per_frame {
        // As `convert_roll` renders with --per-frame: each frame analysed
        // alone with its own settings, its picture on its own borders, its
        // own orientation.
        let alone = frames
            .iter()
            .zip(&measured)
            .map(|(f, m)| {
                let fa = f.args.as_ref().unwrap_or(a);
                m.samples.analyze(&bw_params(fa), fa.base.as_ref().map(|b| &b.0[..]))
            })
            .collect();
        let rotations = (0..frames.len()).map(|i| rotations(a, &sides[i..=i], frames, i, r)[0]).collect();
        return Ok(RollAnalysis { analysis, adapted: Some(alone), size: picture_size(&[], a), rotations });
    }
    let found: Vec<_> = measured.iter().filter_map(|m| m.borders).collect();
    let size = picture_size(&found, a);
    if let (Some(w), Some(h)) = size {
        r.line(format!("  picture {w:.1} x {h:.1} mm"));
    }
    let rotations = rotations(a, &sides, frames, 0, r);
    let adapted = (a.adapt > 0.0).then(|| col.adapt(&analysis, &params, a.adapt));
    Ok(RollAnalysis { analysis, adapted, size, rotations })
}

/// Negatives (linear scans) to positives (TIFF, JPEG or DNG): gray for gray scans,
/// RGB for color ones.
///
/// The frames are analysed together (film base, end points, per-channel
/// contrast, exposure: see [`filmscan::negative::Collector`]) so the whole
/// roll gets one rendering, like prints made at one enlarger setting; with
/// `--per-frame`, each frame gets its own. A roll is read twice: once to
/// measure ([`measure_frame`], then [`analyse_roll`]), once to render
/// ([`load_frame`], [`render`], [`write_outputs`]).
///
/// Returns how dusty each frame is, when the cleaning measured it
/// (infrared pass, or `--dust` on B&W).
pub fn convert_roll(frames: &[RollFrame], a: &ConvertArgs, r: &dyn Report) -> Result<Vec<Option<Dirt>>> {
    if frames.is_empty() {
        bail!("nothing to convert");
    }
    if frames.iter().flat_map(|f| &f.outputs).any(|o| o.format == OutFormat::Dng && o.size.is_some()) {
        bail!("--resize does not apply to DNG (a raw file is kept at full size); use --extra for a reduced copy");
    }
    // What the photographer wrote about the roll, for the positives'
    // metadata and the contact sheet. Read first: a mistake in it should
    // stop before the long work.
    let roll = crate::roll::Roll::find(a.roll.as_deref(), &frames[0].input)?;
    roll.notes.iter().for_each(|n| r.line(n.clone()));
    older_positives(frames, r);
    let mut tiles: Vec<contact::Tile> = Vec::new();
    // Render frame `i` (once for each color space its outputs use) and
    // write its outputs; the dust `--dust` found.
    let mut finish = |i: usize, frame: Loaded, an: &filmscan::negative::Analysis, rotation: u16| -> Result<Option<Dirt>> {
        let start = Instant::now();
        let f = &frames[i];
        let number = frame_number(&f.input, i);
        let an = with_own_exposure(an, f);
        let fa = f.args.as_ref().unwrap_or(a);
        let groups = by_space(&f.outputs);
        let (mut frame, mut dirt) = (Some(frame), None);
        for (k, (space, outputs)) in groups.iter().enumerate() {
            let this = if k + 1 < groups.len() { frame.clone() } else { frame.take() }.expect("a frame for each render");
            let sa = ConvertArgs { color_space: *space, ..fa.clone() };
            let mut done = render(this, &an, rotation, Need::of(outputs), &sa, number, r)?;
            write_outputs(&done, outputs, &roll, number, i, start, r)?;
            if k == 0 {
                tiles.extend(done.tile.take());
                dirt = done.dirt;
            }
        }
        Ok(dirt)
    };

    let mut dirt = Vec::with_capacity(frames.len());
    if a.per_frame || frames.len() == 1 {
        // Each frame alone, read once.
        for (i, f) in frames.iter().enumerate() {
            frame_event(r, Pass::Render, i, frames.len(), f)?;
            let fa = f.args.as_ref().unwrap_or(a);
            let frame = load_frame(f, fa, f.mask.as_deref(), None, r)?;
            check_base(frame.planes.len(), fa, r)?;
            let mut col = collector(&frame.planes, fa);
            col.add(&refs(&frame.planes), frame.img.width as usize, frame.img.height as usize);
            let an = col.analyze(&bw_params(fa), fa.base.as_ref().map(|b| &b.0[..]));
            report_analysis(&an, fa, r);
            let rotation = rotations(a, &[side_cues(&frame, fa)], frames, i, r)[0];
            let ice_dirt = frame.dirt;
            dirt.push(finish(i, frame, &an, rotation)?.or(ice_dirt));
        }
        write_contact(frames, tiles, &roll, a, r)?;
        return Ok(dirt);
    }

    r.line(format!("Analysing {} frames as one roll...", frames.len()));
    let mut measured: Vec<Measured> = Vec::with_capacity(frames.len());
    for (i, f) in frames.iter().enumerate() {
        frame_event(r, Pass::Analysis, i, frames.len(), f)?;
        let m = measure_frame(f, a, r)?;
        if measured.first().is_some_and(|first| first.samples.channels() != m.samples.channels()) {
            bail!("{}: a roll is all gray or all color", f.input.display());
        }
        measured.push(m);
    }
    let roll_an = analyse_roll(frames, &measured, a, r)?;
    for (i, f) in frames.iter().enumerate() {
        frame_event(r, Pass::Render, i, frames.len(), f)?;
        let m = &measured[i];
        let frame = load_frame(f, f.args.as_ref().unwrap_or(a), m.mask.as_deref(), roll_an.picture(m), r)?;
        if let Some(adapted) = &roll_an.adapted {
            report_adapted(&roll_an.analysis, &adapted[i], r);
        }
        let d = finish(i, frame, roll_an.of_frame(i), roll_an.rotations[i])?;
        dirt.push(d.or(m.dirt));
    }
    write_contact(frames, tiles, &roll, a, r)?;
    Ok(dirt)
}

/// The contact sheet of a converted roll, when asked (`--contact`): what
/// each raw scan records (place in the holder, scanner, date; the file's
/// date otherwise) goes with its frame.
fn write_contact(frames: &[RollFrame], mut tiles: Vec<contact::Tile>, roll: &crate::roll::Roll, a: &ConvertArgs, r: &dyn Report) -> Result<()> {
    let Some(path) = &contact_path(frames, a) else { return Ok(()) };
    for (t, f) in tiles.iter_mut().zip(frames) {
        let meta = tiff::read_meta(&f.input).unwrap_or_default();
        t.position_mm = meta.position_mm;
        t.scanner = meta.scanner;
        t.scanned = meta.date.or_else(|| std::fs::metadata(&f.input).and_then(|m| m.modified()).ok().map(tiff::exif_date));
    }
    // The command as typed, the program as `plenka`.
    let command = std::iter::once("plenka".to_string())
        .chain(std::env::args().skip(1).map(|s| if s.contains(' ') { format!("'{s}'") } else { s }))
        .collect::<Vec<_>>()
        .join(" ");
    contact::write(path, tiles, roll, a.contact_row.map(usize::from), a.contact_turn, &command, r)
}

/// Tell of the positives an earlier export left under their former names
/// (`<scan>-positive`) beside the new ones: they are not replaced.
fn older_positives(frames: &[RollFrame], r: &dyn Report) {
    let positive = |p: &Path| p.file_stem().is_some_and(|s| s.to_string_lossy().ends_with("-positive"));
    let Some(first) = frames.first().and_then(|f| f.outputs.first()).filter(|o| !positive(&o.path)) else { return };
    let Some(dir) = first.path.parent().filter(|d| !d.as_os_str().is_empty()) else { return };
    let older = std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| positive(&e.path())).count();
    if older > 0 {
        let name = first.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        r.line(format!("note: {} holds {older} positives under their former names (…-positive); these are named {name}…, the older ones are left as they are", dir.display()));
    }
}

/// The outputs of `scans` (each with its frame number) by `recipes`, each
/// into its folder of `base`, the files named by the recipe's name, else
/// `--name`. Refused when two recipes would write one file.
pub fn recipe_outputs(scans: &[(u32, &Path)], base: &Path, recipes: &[&Recipe], a: &ConvertArgs, roll: &crate::roll::Roll) -> Result<Vec<Vec<Output>>> {
    let mut out: Vec<Vec<Output>> = vec![Vec::new(); scans.len()];
    for recipe in recipes {
        let template = recipe.file_name.as_deref().or(a.name.as_deref()).unwrap_or(files::NAME);
        let paths = positive_paths(scans, &base.join(&recipe.folder), template, recipe.format.ext(), roll).with_context(|| format!("recipe {}", recipe.name))?;
        for (k, p) in paths.into_iter().enumerate() {
            if out.iter().flatten().any(|o| o.path == p) {
                bail!("{}: two recipes write this file; give recipe {} another folder", p.display(), recipe.name);
            }
            out[k].push(Output::of_recipe(p, recipe));
        }
    }
    Ok(out)
}

/// The contact sheet's file name: `<number>-contact.pdf`, the roll's
/// number as the positives' names have it.
pub fn contact_name(roll: &crate::roll::Roll, scan: &Path) -> String {
    let number = roll.get("number").map(|v| v.display());
    let folder = scan.canonicalize().unwrap_or_else(|_| scan.to_path_buf()).parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "roll".into());
    format!("{}-contact.pdf", files::positive_name("{number}", &files::NameFields { number: number.as_deref(), roll: &folder, frame: 0, scan: "" }))
}

/// The positives of `scans` (each with its frame number) in the folder
/// `dir`, named by `template` (`--name`'s fields) with the roll's number
/// from `roll`, with the extension `ext`. Refused when two frames would get
/// one name, or a name would be read back as a scan of the roll.
pub fn positive_paths(scans: &[(u32, &Path)], dir: &Path, template: &str, ext: &str, roll: &crate::roll::Roll) -> Result<Vec<PathBuf>> {
    let number = roll.get("number").map(|v| v.display());
    let canonical = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let mut out: Vec<PathBuf> = Vec::new();
    for &(frame, scan) in scans {
        let folder = canonical(scan).parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "roll".into());
        let stem = scan.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let fields = files::NameFields { number: number.as_deref(), roll: &folder, frame, scan: &stem };
        let p = dir.join(format!("{}.{ext}", files::positive_name(template, &fields)));
        if out.contains(&p) {
            bail!("two frames would be written to {}: give each its own name (--name with {{frame}} or {{scan}})", p.display());
        }
        let scans_dir = scan.parent().map(canonical);
        if scans.iter().any(|(_, s)| *s == p) || (files::read_as_scan(&p) && dir.exists() && scans_dir == Some(canonical(dir))) {
            bail!("{} would be taken for a scan of the roll: write the positives to another folder (positives/), or name them otherwise (--name)", p.display());
        }
        out.push(p);
    }
    Ok(out)
}

/// Where the contact sheet of `frames` goes, when one is asked for:
/// `--contact`, else with `--contact-sheet` `<roll>-contact.pdf` next to
/// the first positive, `<roll>` being the scans' folder.
pub fn contact_path(frames: &[RollFrame], a: &ConvertArgs) -> Option<PathBuf> {
    if a.contact.is_some() {
        return a.contact.clone();
    }
    let first = frames.first().filter(|_| a.contact_sheet)?;
    let name = first.input.canonicalize().ok().as_deref().and_then(Path::parent).and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
    let dir = first.outputs.first().and_then(|o| o.path.parent()).unwrap_or(Path::new(""));
    Some(dir.join(format!("{}-contact.pdf", name.as_deref().unwrap_or("roll"))))
}

/// The picture size (width, height in mm) of the frames of a roll: as
/// measured on them, else from `--frame-size` (strips run down the
/// holder: the width is across the film). Sheets can lie either way.
fn picture_size(found: &[filmscan::crop::Borders], a: &ConvertArgs) -> (Option<f64>, Option<f64>) {
    let (w, h) = filmscan::crop::picture_size(found);
    match a.frame_size {
        Some(f) if !f.sheet => (w.or(Some(f.across_mm)), h.or(Some(f.along_mm))),
        _ => (w, h),
    }
}

/// What `--adapt` changed for a frame.
fn report_adapted(roll: &filmscan::negative::Analysis, frame: &filmscan::negative::Analysis, r: &dyn Report) {
    let mean = |a: &filmscan::negative::Analysis, f: fn(&(f32, f32)) -> f32| a.ends.iter().map(f).sum::<f32>() / a.ends.len() as f32;
    r.line(format!(
        "  adapted: exposure {:+.2} stops, black {:+.3}, white {:+.3} density",
        frame.exposure - roll.exposure,
        mean(frame, |e| e.0) - mean(roll, |e| e.0),
        mean(frame, |e| e.1) - mean(roll, |e| e.1)
    ));
}

/// What each side of `frame` shows, for `--rotate auto`.
fn side_cues(frame: &Loaded, a: &ConvertArgs) -> filmscan::orient::Sides {
    let sides = filmscan::orient::side_cues(&refs(&frame.planes), frame.img.width as usize, frame.img.height as usize);
    if a.film == RollFilm::Slide { sides.of_slide() } else { sides }
}

/// The rotation of each frame whose sides are in `sides`, the first being
/// `frames[first]`: `--rotate`'s angles, and for `auto` the roll's
/// orientation (reported).
fn rotations(a: &ConvertArgs, sides: &[filmscan::orient::Sides], frames: &[RollFrame], first: usize, r: &dyn Report) -> Vec<u16> {
    let o = filmscan::orient::orient(sides, a.mirror);
    let number = |i: usize| frame_number(&frames[first + i].input, first + i);
    let rotation = |i: usize| frames[first + i].args.as_ref().unwrap_or(a).rotation(first + i, number(i));
    let auto: Vec<usize> = (0..sides.len()).filter(|&i| rotation(i) == Rotate::Auto).collect();
    if !auto.is_empty() {
        let [left, right, top, bottom] = o.votes;
        r.line(format!(
            "  orientation: {} up, rotate {} (frames pointing up on their own: {left} left, {right} right, {top} top, {bottom} bottom)",
            side_name(o.up),
            o.up.rotation()
        ));
        for &i in auto.iter().filter(|&&i| o.frames[i] != o.up) {
            r.line(format!("  frame {}: turned on its own, {} up ({})", number(i), side_name(o.frames[i]), o.frames[i].rotation()));
        }
    }
    (0..sides.len())
        .map(|i| match rotation(i) {
            Rotate::Angle(r) => r,
            Rotate::Auto => o.frames[i].rotation(),
        })
        .collect()
}

fn side_name(s: filmscan::orient::Side) -> &'static str {
    use filmscan::orient::Side;
    match s {
        Side::Left => "left side",
        Side::Right => "right side",
        Side::Top => "top",
        Side::Bottom => "bottom",
    }
}

/// A frame rendered in memory, ready to be written or shown.
pub struct Rendered {
    /// The positive: values in the color space's encoding, 0..1, after
    /// grain reduction and sharpening, turned and mirrored; `width` x
    /// `height`. `None` for a DNG without reduced copies.
    pub planes: Option<Vec<Vec<f32>>>,
    /// For a DNG: scene-linear values, turned and mirrored.
    pub linear: Option<Vec<Vec<f32>>>,
    pub width: usize,
    pub height: usize,
    /// The scan's resolution.
    pub dpi: u32,
    pub space: filmscan::color::Space,
    /// The exposure rendered (stops), for the DNG.
    pub exposure: f32,
    /// The dust `--dust` removed (B&W).
    pub dirt: Option<Dirt>,
    /// The frame for the contact sheet (`--contact`), as on the film.
    pub tile: Option<contact::Tile>,
}

/// Render a loaded frame with analysis `an`, turned by `rotation`, for a
/// positive in `format`; `number` is its number on the roll.
pub fn render(frame: Loaded, an: &filmscan::negative::Analysis, rotation: u16, need: Need, a: &ConvertArgs, number: u32, r: &dyn Report) -> Result<Rendered> {
    let Loaded { img, planes, .. } = frame;
    let tone = bw_params(a).tone;
    let (w, h) = (img.width as usize, img.height as usize);
    let black = a.black.unwrap_or([0.0; 3]);
    let black_of = |c: usize| if planes.len() == 3 { black[c] } else { 0.0 };
    let space = a.color_space.space();
    let wide = planes.len() == 3 && space != filmscan::color::Space::Srgb;
    let adjust = a.contrast != 0.0 || (a.saturation != 0.0 && planes.len() == 3);
    check(r)?;
    let mut out: Vec<Vec<f32>> = if a.local > 0.0 || a.clarity > 0.0 || wide || adjust {
        // Local tone works on the luminance of all channels at once, and a
        // wide color space on all three: on scene-linear values.
        let mut scene: Vec<Vec<f32>> = planes.par_iter().enumerate().map(|(c, p)| an.render_scene(c, p, black_of(c), &tone)).collect();
        let lum = |scene: &[Vec<f32>]| -> Vec<f32> {
            match scene {
                [r, g, b] => (r, g, b).into_par_iter().map(|(r, g, b)| 0.2126 * r + 0.7152 * g + 0.0722 * b).collect(),
                _ => scene[0].clone(),
            }
        };
        // Local tone, then clarity on what local tone gave.
        for (strength, gain_of) in [(a.local, filmscan::tone::local_gain as fn(&[f32], usize, usize, f32, f32) -> Vec<f32>), (a.clarity, filmscan::tone::clarity_gain)] {
            if strength > 0.0 {
                check(r)?;
                let gain = gain_of(&lum(&scene), w, h, tone.key, strength);
                for p in &mut scene {
                    p.par_iter_mut().zip(&gain).for_each(|(v, g)| *v *= g);
                }
            }
        }
        filmscan::tone::contrast_saturation(&mut scene, tone.key, a.contrast, a.saturation);
        if wide {
            filmscan::color::transform(&mut scene, &space.from_srgb());
        }
        for p in &mut scene {
            p.par_iter_mut().for_each(|v| {
                *v = if wide { space.encode(filmscan::negative::shoulder(*v, tone.shoulder)) } else { filmscan::negative::finish(*v, &tone) }
            });
        }
        scene
    } else {
        planes.par_iter().enumerate().map(|(c, p)| an.render(c, p, black_of(c), &tone)).collect()
    };
    let mut linear: Option<Vec<Vec<f32>>> =
        need.linear.then(|| planes.par_iter().enumerate().map(|(c, p)| an.render_linear(c, p, black_of(c), &tone)).collect());
    drop(planes);
    let mut dirt = None;
    // Dust is a bright speck on a negative's positive; on a slide, dark.
    if out.len() == 1 && a.dust && a.film == RollFilm::Negative {
        let mut positive = filmscan::frames::Gray { width: w, height: h, dpi: img.resolution as f64, data: std::mem::take(&mut out[0]) };
        let rep = run_dust(&mut positive, &a.dust_args, r);
        out[0] = positive.data;
        let cm2 = (w * h) as f64 * (2.54 / img.resolution.max(1) as f64).powi(2);
        dirt = Some(Dirt::Specks(rep.removed as f64 / cm2));
        if let Some(lin) = linear.as_mut() {
            filmscan::filter::fill(&mut lin[0], w, h, &rep.mask);
        }
    }
    // The encoded positive, when an output or the screen takes it.
    let display = need.display || linear.is_none();
    if display {
        check(r)?;
        filmscan::grain::reduce(&mut out, w, h, img.resolution as f64, a.grain, a.color_noise);
        check(r)?;
        filmscan::sharpen::unsharp(&mut out, w, h, img.resolution as f64, a.sharpen, a.sharpen_radius, a.sharpen_threshold);
    }
    check(r)?;
    // The contact sheet shows the frame as on the film: before rotation.
    // The sheet's images are sRGB.
    let tile = (a.contact.is_some() || a.contact_sheet).then(|| contact::tile(&filmscan::color::to_srgb(&out, space), w, h, img.resolution, a.mirror, number, a.crop == CropArg::None && a.picture.is_none()));
    let (ow, oh) = if rotation % 180 == 90 { (h, w) } else { (w, h) };
    let orient = |planes: Vec<Vec<f32>>| -> Vec<Vec<f32>> {
        planes.into_par_iter().map(|d| rotate_plane(w, h, mirror_plane(w, d, a.mirror), rotation).2).collect()
    };
    Ok(Rendered {
        planes: display.then(|| orient(out)),
        linear: linear.map(orient),
        width: ow,
        height: oh,
        dpi: img.resolution,
        space,
        exposure: an.exposure,
        dirt,
        tile,
    })
}

/// Write the outputs of frame `number` (`index` in the roll) from its
/// render; `start`: when its work began, for the report.
pub fn write_outputs(p: &Rendered, outputs: &[&Output], roll: &crate::roll::Roll, number: u32, index: usize, start: Instant, r: &dyn Report) -> Result<()> {
    let (ow, oh, space) = (p.width, p.height, p.space);
    let xmp = crate::xmp::packet(roll, number);
    // A reduced size keeps the print size: the resolution scales with it.
    let dpi_at = |nw: usize| ((p.dpi as f64 * nw as f64 / ow as f64).round() as u32).max(1);
    for o in outputs {
        if let Some(dir) = o.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        }
        let (pw, ph) = match (o.format, &p.linear, &p.planes) {
            (OutFormat::Dng, Some(lin), _) => {
                write_linear_dng(lin, ow, oh, p.dpi, p.exposure, xmp.as_deref(), &o.path)?;
                (ow, oh)
            }
            (_, _, Some(full)) if o.format != OutFormat::Dng => {
                let reduced = o.size.map(|px| filmscan::resize::reduce(full, ow, oh, px as usize, space));
                let (planes, pw, ph) = match &reduced {
                    Some((p, w, h)) => (p, *w, *h),
                    None => (full, ow, oh),
                };
                write_planes(planes, pw, ph, dpi_at(pw), o.format, o.bits, o.quality, space, xmp.as_deref(), &o.path)?;
                (pw, ph)
            }
            _ => bail!("{}: not rendered for this output", o.path.display()),
        };
        r.event(Event::Positive { index, output: &o.path, width: pw, height: ph, format: o.format, seconds: start.elapsed().as_secs_f64() });
    }
    Ok(())
}

/// Where a reduced copy of `positive` goes: `<positive>-<PX>.<ext>`.
pub fn extra_path(positive: &Path, e: &Extra) -> PathBuf {
    let stem = positive.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    positive.with_file_name(format!("{stem}-{}.{}", e.long_edge, e.format.ext()))
}

/// `plenka convert`: the scans (a folder: its frame scans; skipping
/// previews, `*-ir` and `*-positive` files) as one roll, each with the infrared pass found next to it unless `no_ice`.
/// `film`: negatives or slides, over the file's. `given`: the options given on the command line, over the roll's
/// settings file if there is one.
#[allow(clippy::too_many_arguments)]
pub fn convert_files(inputs: Vec<PathBuf>, output: Option<PathBuf>, no_ice: bool, film: Option<RollFilm>, args: &ConvertArgs, given: &Layer, recipes: &Recipes, r: &dyn Report) -> Result<()> {
    let inputs: Vec<PathBuf> = inputs
        .into_iter()
        .flat_map(|p| if p.is_dir() { files::roll_scans(&p).into_iter().map(|(_, s)| s).collect() } else { vec![p] })
        .filter(|p| files::is_scan(p))
        .collect();
    // The roll's settings file, under the command line's options.
    let file = match inputs.first() {
        Some(first) => SettingsFile::find(args.settings.as_deref(), first)?,
        None => None,
    };
    // The command line's film, else the file's.
    let file = match (file, film) {
        (None, Some(RollFilm::Slide)) => Some(SettingsFile::default()),
        (file, _) => file,
    };
    let (args, mut own) = match file {
        Some(mut file) => {
            if let Some(film) = film {
                let name = if film == RollFilm::Slide { "slide" } else { "negative" };
                file.roll.insert(FILM.into(), toml::Value::String(name.into()));
            }
            let name = file.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            if file.path.is_some() {
                r.line(format!("Settings: {name}"));
            }
            for (n, t) in &file.frames {
                let own: Vec<String> = t.iter().map(|(k, v)| format!("{k} = {v}")).collect();
                r.line(format!("  frame {n}: {}", own.join(", ")));
            }
            let mut res = file.resolve(given, &name)?;
            // The command line's frame size, else the file's.
            let size = args.frame_size.or(res.roll.frame_size);
            res.roll.frame_size = size;
            res.frames.values_mut().for_each(|f| f.frame_size = size);
            (res.roll, res.frames)
        }
        None => (args.clone(), Default::default()),
    };
    let mut args = args;
    let Some(first) = inputs.first() else { bail!("nothing to convert") };
    let roll = crate::roll::Roll::find(args.roll.as_deref(), first)?;
    let numbered: Vec<(u32, &Path)> = inputs.iter().enumerate().map(|(i, p)| (frame_number(p, i), p.as_path())).collect();
    // The roll's recipes (or --export's), into the roll's folder (or -o's);
    // else -o as the options say.
    let outputs: Vec<Vec<Output>> = match &output {
        Some(o) if !given.has("export") => {
            if inputs.len() > 1 && !o.is_dir() {
                bail!("with several inputs, -o must be an existing directory (or a recipe's base folder, with --export)");
            }
            if o.is_dir() {
                let ext = args.format.unwrap_or(OutFormat::Tiff).ext();
                let paths = positive_paths(&numbered, o, args.name.as_deref().unwrap_or(files::NAME), ext, &roll)?;
                paths.iter().map(|p| Output::of_args(p, &args)).collect()
            } else {
                vec![Output::of_args(o, &args)]
            }
        }
        _ => {
            let base = output.clone().unwrap_or_else(|| first.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf());
            let chosen = recipes.chosen(&args.export)?;
            r.line(format!("Export: {}", chosen.iter().map(|c| format!("{} ({}/: {})", c.name, c.folder, c.summary())).collect::<Vec<_>>().join(", ")));
            if args.contact_sheet && args.contact.is_none() {
                args.contact = Some(base.join(contact_name(&roll, first)));
            }
            recipe_outputs(&numbered, &base, &chosen, &args, &roll)?
        }
    };
    let args = &args;
    let frames: Vec<RollFrame> = inputs
        .iter()
        .zip(outputs)
        .enumerate()
        .map(|(i, (input, outputs))| RollFrame {
            input: input.clone(),
            ir: Some(ir_path(input)).filter(|p| !no_ice && p.exists()),
            outputs,
            mask: None,
            args: own.remove(&frame_number(input, i)),
        })
        .collect();
    for f in &frames {
        if let Some(ir) = &f.ir {
            r.line(format!("{}: infrared pass {}", f.input.display(), ir.display()));
        }
    }
    let dirt = convert_roll(&frames, args, r)?;
    let named: Vec<(usize, String, Dirt)> = dirt
        .iter()
        .enumerate()
        .filter_map(|(i, d)| d.map(|d| (i, frames[i].input.display().to_string(), d)))
        .collect();
    report_dirt(&named, args, &|_| None, r);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::Stderr;
    use crate::testutil::tmp_dir;

    /// Conversion settings as the command line gives them.
    /// The positive of frame `n` of the scans in `d` by the default name
    /// (no roll number: the folder's name), in `out`.
    fn positive(d: &Path, out: &Path, n: u32) -> PathBuf {
        out.join(format!("{}-{n:02}.tiff", d.canonicalize().unwrap().file_name().unwrap().to_string_lossy()))
    }

    fn args(extra: &[&str]) -> ConvertArgs {
        use clap::Parser;
        // The synthetic frames have no film border and no up; --crop and
        // --rotate have their own tests.
        let mut a = vec!["plenka", "in.tiff", "-o", "out.tiff", "--crop", "none"];
        if !extra.contains(&"--rotate") {
            a.extend_from_slice(&["--rotate", "0"]);
        }
        a.extend_from_slice(extra);
        crate::testcli::Convert::try_parse_from(a).unwrap().convert
    }


    fn save(img: &Image, path: &Path) {
        tiff::write(std::fs::File::create(path).unwrap(), img).unwrap();
    }

    fn image16(w: u32, h: u32, spp: usize, f: impl Fn(u32, u32, usize) -> f32) -> Image {
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                for c in 0..spp {
                    data.extend_from_slice(&((f(x, y, c).clamp(0.0, 1.0) * 65535.0).round() as u16).to_le_bytes());
                }
            }
        }
        let color = if spp == 3 { ColorFormat::Rgb48 } else { ColorFormat::Gray16 };
        Image { width: w, height: h, color, resolution: 2400, data }
    }

    /// Transmission of a negative of a gray scene whose luminance rises
    /// from 0.01 (left) to 1 (right), with a little texture; `base` per
    /// channel, the layers' contrasts differ.
    fn negative(x: u32, y: u32, c: usize, w: u32, exposure: f32) -> f32 {
        let base = [0.34, 0.23, 0.17][c];
        let gamma = [0.52, 0.6, 0.78][c];
        let tex = ((x * 7 + y * 13) % 11) as f32 / 11.0 * 0.05;
        let log_l = -2.0 + 2.0 * x as f32 / (w - 1) as f32 + tex + exposure;
        base * 10f32.powf(-(0.05 + gamma * (log_l + 2.0)))
    }

    fn luma(img: &Image, x: u32, y: u32) -> f32 {
        crate::imageops::to_gray(img).at(x as usize, y as usize)
    }

    #[test]
    fn color_roll_with_infrared() {
        let d = tmp_dir("color");
        let (w, h) = (160, 100);
        // Frame 1 has a speck: opaque in every channel and in the infrared.
        let speck = |x: u32, y: u32| (40..44).contains(&x) && (50..54).contains(&y);
        let f1 = image16(w, h, 3, |x, y, c| if speck(x, y) { 0.0 } else { negative(x, y, c, w, 0.0) });
        let ir = image16(w, h, 1, |x, y, _| if speck(x, y) { 0.2 } else { 0.9 });
        let f2 = image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.3));
        save(&f1, &d.join("a.tiff"));
        save(&ir, &d.join("a-ir.tiff"));
        save(&f2, &d.join("b.tiff"));
        let frames = [
            RollFrame { input: d.join("a.tiff"), ir: Some(d.join("a-ir.tiff")), outputs: Output::of_args(&d.join("a-positive.tiff"), &ConvertArgs::default()), mask: None, args: None },
            RollFrame { input: d.join("b.tiff"), ir: None, outputs: Output::of_args(&d.join("b-positive.jpg"), &ConvertArgs::default()), mask: None, args: None },
        ];
        let dirt = convert_roll(&frames, &args(&["--rotate", "0,90"]), &crate::progress::Stderr).unwrap();
        assert!(matches!(dirt[0], Some(Dirt::Infrared(p)) if (p - 100.0 * 16.0 / (w * h) as f64).abs() < 1e-9), "{dirt:?}");
        assert!(dirt[1].is_none());

        let a = tiff::read(&d.join("a-positive.tiff")).unwrap();
        assert_eq!((a.width, a.height, a.color), (w, h, ColorFormat::Rgb48));
        // A positive: brighter scene, brighter output; the speck is gone.
        assert!(luma(&a, 150, 20) > luma(&a, 80, 20) && luma(&a, 80, 20) > luma(&a, 10, 20));
        let around = (luma(&a, 38, 52) + luma(&a, 46, 52)) / 2.0;
        assert!((luma(&a, 42, 52) - around).abs() < 0.05, "{} vs {around}", luma(&a, 42, 52));
        // Near-gray scene, gray positive.
        let p = crate::imageops::plane(&a, 0);
        let g = crate::imageops::plane(&a, 1);
        assert!((p[20 * w as usize + 80] - g[20 * w as usize + 80]).abs() < 0.05);

        let b = std::fs::read(d.join("b-positive.jpg")).unwrap();
        assert_eq!(&b[..2], &[0xFF, 0xD8], "JPEG from the file name");

        // A mask already found (scan-frames) is used as is: the infrared
        // pass is not read again, and nothing is measured.
        let mut known = vec![0u8; (w * h) as usize];
        known[52 * w as usize + 42] = 255;
        let again = [RollFrame { input: d.join("a.tiff"), ir: Some(d.join("missing-ir.tiff")), outputs: Output::of_args(&d.join("c.tiff"), &ConvertArgs::default()), mask: Some(known), args: None }];
        assert!(convert_roll(&again, &args(&[]), &crate::progress::Stderr).unwrap()[0].is_none());

        // A color film base is one transmission per channel.
        let err = convert_roll(&frames, &args(&["--base", "0.3"]), &crate::progress::Stderr).unwrap_err();
        assert!(err.to_string().contains("r,g,b"), "{err}");
        convert_roll(&frames[1..], &args(&["--base", "0.34,0.23,0.17"]), &crate::progress::Stderr).unwrap();
    }

    /// FNV-1a 64, written out here so the hashes below never depend on
    /// Rust's own hashers.
    fn fnv1a(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
    }

    /// Golden test: the pixels of a synthetic roll's positives. A refactor
    /// must leave these hashes alone. Update them only for an intended
    /// rendering change, after checking it on the rolls in `captures/`
    /// (see CLAUDE.md). Linux only: the system's maths library (`powf`,
    /// `exp`…) differs in the last bit elsewhere, which moves a few
    /// encoded values; the conversion still runs everywhere.
    #[test]
    fn rendering_is_unchanged() {
        let d = tmp_dir("golden");
        let (w, h) = (160, 100);
        let speck = |x: u32, y: u32| (40..44).contains(&x) && (50..54).contains(&y);
        save(&image16(w, h, 3, |x, y, c| if speck(x, y) { 0.0 } else { negative(x, y, c, w, 0.0) }), &d.join("a.tiff"));
        save(&image16(w, h, 1, |x, y, _| if speck(x, y) { 0.2 } else { 0.9 }), &d.join("a-ir.tiff"));
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.3)), &d.join("b.tiff"));
        let bw_speck = |x: u32, y: u32| (60..63).contains(&x) && (40..43).contains(&y);
        save(&image16(w, h, 1, |x, y, _| if bw_speck(x, y) { 0.0005 } else { negative(x, y, 1, w, 0.0) }), &d.join("bw.tiff"));

        let frame = |name: &str, ir: bool, out: &str| RollFrame {
            input: d.join(name),
            ir: ir.then(|| d.join("a-ir.tiff")),
            outputs: Output::of_args(&d.join(out), &ConvertArgs::default()),
            mask: None,
            args: None,
        };
        // Positives under their own names: the negatives stay for the DNGs.
        let color = |ext: &str| [frame("a.tiff", true, &format!("a-pos.{ext}")), frame("b.tiff", false, &format!("b-pos.{ext}"))];
        convert_roll(&color("tiff"), &args(&["--rotate", "0,90", "--black", "0.0002,0.0003,0.0004"]), &crate::progress::Stderr).unwrap();
        convert_roll(&color("dng"), &args(&[]), &crate::progress::Stderr).unwrap();
        convert_roll(&[frame("bw.tiff", false, "bw-pos.tiff")], &args(&["--dust", "--mirror", "--exposure", "0.5"]), &crate::progress::Stderr).unwrap();

        let hashes: Vec<(&str, u64)> = ["a-pos.tiff", "b-pos.tiff", "a-pos.dng", "b-pos.dng", "bw-pos.tiff"]
            .into_iter()
            .map(|n| (n, fnv1a(&tiff::read(&d.join(n)).unwrap().data)))
            .collect();
        if cfg!(target_os = "linux") {
            assert_eq!(hashes, GOLDEN, "the rendering changed");
        }
    }

    const GOLDEN: [(&str, u64); 5] = [
        ("a-pos.tiff", 0xaf9c1885a6f7a923),
        ("b-pos.tiff", 0x4eb6dcd32bf90804),
        ("a-pos.dng", 0xfe22f0d5434b7c13),
        ("b-pos.dng", 0x5d0edbbf32b44529),
        ("bw-pos.tiff", 0x59bc622527bca99a),
    ];

    /// The roll exported by its recipes, each into its folder of the roll:
    /// sizes, formats and color spaces of their own, the contact sheet at
    /// the roll's root; recipes that would write one file refused.
    #[test]
    fn a_roll_exported_by_its_recipes() {
        use crate::recipes::Recipe;
        let d = tmp_dir("recipes-export");
        let (w, h) = (240, 160);
        for n in ["01", "02"] {
            save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join(format!("{n}.tiff")));
        }
        std::fs::write(d.join(crate::roll::FILE_NAME), "number = \"2026-06\"\n").unwrap();
        std::fs::write(d.join("plenka.toml"), "crop = \"none\"\nrotate = \"0\"\nexport = [\"web\", \"tirages\", \"raw\"]\ncontact-sheet = true\n").unwrap();
        let recipes = Recipes {
            list: vec![
                Recipe { folder: "jpeg-120".into(), size: Some(120), ..Recipe::new("web", OutFormat::Jpeg) },
                Recipe { color_space: ColorSpaceArg::AdobeRgb, bits: 8, ..Recipe::new("tirages", OutFormat::Tiff) },
                Recipe { file_name: Some("{number}-{frame}-raw".into()), ..Recipe::new("raw", OutFormat::Dng) },
            ],
            default: vec!["web".into()],
        };
        convert_files(vec![d.to_path_buf()], None, true, None, &args(&[]), &Layer::default(), &recipes, &Stderr).unwrap();
        // The JPEG's size, from its frame header (SOF0).
        let jpeg = std::fs::read(d.join("jpeg-120/2026-06-01.jpg")).unwrap();
        let sof = jpeg.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap();
        let be = |i: usize| u16::from_be_bytes([jpeg[sof + i], jpeg[sof + i + 1]]);
        assert_eq!((be(7), be(5)), (120, 80));
        let print = tiff::read(&d.join("tirages/2026-06-02.tiff")).unwrap();
        assert_eq!((print.width, print.color), (w, ColorFormat::Rgb24));
        assert!(d.join("raw/2026-06-01-raw.dng").exists() && d.join("2026-06-contact.pdf").exists());
        // Its own space: the Adobe RGB print differs from an sRGB one.
        let srgb = Recipes { list: vec![Recipe { folder: "srgb".into(), ..recipes.list[1].clone() }], default: vec!["tirages".into()] };
        let mut srgb = srgb;
        srgb.list[0].color_space = ColorSpaceArg::Srgb;
        let given = Layer::given(&<crate::testcli::Convert as clap::CommandFactory>::command().try_get_matches_from(["plenka", "x", "-o", "y", "--export", "tirages"]).unwrap());
        convert_files(vec![d.to_path_buf()], None, true, None, &args(&[]), &given, &srgb, &Stderr).unwrap();
        assert_ne!(tiff::read(&d.join("srgb/2026-06-02.tiff")).unwrap().data, print.data);
        // --export with -o: into -o's folder.
        let out = d.join("out");
        std::fs::create_dir(&out).unwrap();
        convert_files(vec![d.to_path_buf()], Some(out.clone()), true, None, &args(&[]), &given, &recipes, &Stderr).unwrap();
        assert!(out.join("tirages/2026-06-01.tiff").exists());
        // Two recipes into one file; an unknown recipe.
        let twice = Recipes { list: vec![Recipe::new("a", OutFormat::Tiff), Recipe { folder: "a".into(), ..Recipe::new("b", OutFormat::Tiff) }], default: vec!["a".into(), "b".into()] };
        std::fs::write(d.join("plenka.toml"), "crop = \"none\"\nrotate = \"0\"\n").unwrap();
        let err = format!("{:#}", convert_files(vec![d.to_path_buf()], None, true, None, &args(&[]), &Layer::default(), &twice, &Stderr).unwrap_err());
        assert!(err.contains("two recipes write this file"), "{err}");
        let err = format!("{:#}", convert_files(vec![d.to_path_buf()], None, true, None, &args(&[]), &given, &twice, &Stderr).unwrap_err());
        assert!(err.contains("no export recipe named \"tirages\""), "{err}");
    }

    #[test]
    fn convert_files_names_and_skips() {
        let d = tmp_dir("files");
        let (w, h) = (120, 80);
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
        save(&image16(w, h, 1, |_, _, _| 0.9), &d.join("a-ir.tiff"));
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.2)), &d.join("b.tiff"));
        save(&image16(w, h, 3, |_, _, _| 0.5), &d.join("b-positive.tiff"));
        let out = d.join("out");
        std::fs::create_dir(&out).unwrap();
        let inputs: Vec<PathBuf> = ["a.tiff", "a-ir.tiff", "b.tiff", "b-positive.tiff"].iter().map(|n| d.join(n)).collect();
        // Several inputs need a directory.
        let err = convert_files(inputs.clone(), Some(d.join("one.tiff")), false, None, &args(&[]), &Layer::default(), &Recipes::default(), &crate::progress::Stderr).unwrap_err();
        assert!(err.to_string().contains("directory"), "{err}");
        // The infrared pass and an earlier positive are not inputs; the
        // positives are named after the roll's number.
        std::fs::write(d.join(crate::roll::FILE_NAME), "number = \"2026-06\"\n").unwrap();
        convert_files(inputs.clone(), Some(out.clone()), false, None, &args(&["--format", "jpeg"]), &Layer::default(), &Recipes::default(), &crate::progress::Stderr).unwrap();
        let names = || {
            let mut names: Vec<String> = std::fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            names
        };
        assert_eq!(names(), ["2026-06-01.jpg", "2026-06-02.jpg"]);
        // Named otherwise; the former names told of.
        #[derive(Default)]
        struct Lines(std::sync::Mutex<Vec<String>>);
        impl Report for Lines {
            fn event(&self, e: Event<'_>) {
                self.0.lock().unwrap().push(e.to_string());
            }
        }
        let lines = Lines::default();
        convert_files(inputs.clone(), Some(out.clone()), true, None, &args(&["--name", "{scan}-positive"]), &Layer::default(), &Recipes::default(), &lines).unwrap();
        let older = |r: &Lines| r.0.lock().unwrap().iter().any(|l| l.contains("under their former names"));
        assert!(names().contains(&"a-positive.tiff".to_string()) && !older(&lines));
        let lines = Lines::default();
        convert_files(inputs.clone(), Some(out.clone()), true, None, &args(&[]), &Layer::default(), &Recipes::default(), &lines).unwrap();
        assert!(older(&lines));
        // Refused: names that the roll would read as its scans, one name for all.
        let err = convert_files(inputs.clone(), Some(d.to_path_buf()), true, None, &args(&[]), &Layer::default(), &Recipes::default(), &Stderr).unwrap_err().to_string();
        assert!(err.contains("taken for a scan"), "{err}");
        let one = ConvertArgs { name: Some("{number}".into()), ..args(&[]) };
        let err = convert_files(vec![d.join("a.tiff"), d.join("b.tiff")], Some(out.clone()), true, None, &one, &Layer::default(), &Recipes::default(), &Stderr).unwrap_err().to_string();
        assert!(err.contains("two frames would be written"), "{err}");
        // One input: -o is the file.
        convert_files(vec![d.join("b.tiff")], Some(d.join("single.tiff")), true, None, &args(&[]), &Layer::default(), &Recipes::default(), &crate::progress::Stderr).unwrap();
        assert_eq!(tiff::read(&d.join("single.tiff")).unwrap().width, w);
    }

    #[test]
    fn events_and_cancelling() {
        use crate::progress::{tests::Recorder, Cancelled, Pass};
        let d = tmp_dir("events");
        let (w, h) = (120, 80);
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.2)), &d.join("b.tiff"));
        let frames = |out: &str| -> Vec<RollFrame> {
            ["a", "b"].iter().map(|n| RollFrame { input: d.join(format!("{n}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}-{out}.tiff")), &ConvertArgs::default()), mask: None, args: None }).collect()
        };
        // Both passes go through the frames in order; each positive is
        // reported as the command line prints it.
        let rec = Recorder::default();
        convert_roll(&frames("all"), &args(&[]), &rec).unwrap();
        assert_eq!(*rec.frames.borrow(), [(Pass::Analysis, 0), (Pass::Analysis, 1), (Pass::Render, 0), (Pass::Render, 1)]);
        assert_eq!(rec.lines.borrow().iter().filter(|l| l.starts_with("  positive 120 x 80 px (Tiff)")).count(), 2);
        // Cancelled after the first frame: nothing is written.
        let rec = Recorder { stop_after: Some(1), ..Default::default() };
        let err = convert_roll(&frames("stopped"), &args(&[]), &rec).unwrap_err();
        assert!(err.downcast_ref::<Cancelled>().is_some(), "{err}");
        assert_eq!(*rec.frames.borrow(), [(Pass::Analysis, 0)]);
        assert!(!d.join("a-stopped.tiff").exists());
    }

    /// Slides, by the option or the roll's file: bright stays bright, and
    /// the steps the interface takes give what is written.
    #[test]
    fn slides_are_not_inverted() {
        let d = tmp_dir("slides");
        let (w, h) = (120, 80);
        for (n, k) in [("r-01.tiff", 0.5), ("r-02.tiff", 0.4)] {
            save(&image16(w, h, 3, |x, _, c| 0.01 + k * x as f32 / w as f32 / (1 + c) as f32), &d.join(n));
        }
        let scans = || vec![d.join("r-01.tiff"), d.join("r-02.tiff")];
        let rises = |p: &Path| {
            let img = tiff::read(p).unwrap();
            let (r, w) = (plane(&img, 0), img.width as usize);
            r[w / 5] < r[w / 2] && r[w / 2] < r[w * 4 / 5]
        };
        let out = d.join("out");
        std::fs::create_dir(&out).unwrap();
        // The roll's file, read over the defaults: frames without an up.
        std::fs::write(d.join("plenka.toml"), "rotate = \"0\"\n").unwrap();
        let a = args(&[]);
        let given = Layer::default();
        convert_files(scans(), Some(out.clone()), true, None, &a, &given, &Recipes::default(), &Stderr).unwrap();
        assert!(!rises(&positive(&d, &out, 1)), "a negative");
        convert_files(scans(), Some(out.clone()), true, Some(RollFilm::Slide), &a, &given, &Recipes::default(), &Stderr).unwrap();
        assert!(rises(&positive(&d, &out, 1)));
        let by_option = tiff::read(&positive(&d, &out, 2)).unwrap().data;
        std::fs::write(d.join("plenka.toml"), "film = \"slide\"\nrotate = \"0\"\n").unwrap();
        // The roll's folder for its scans.
        std::fs::remove_file(positive(&d, &out, 2)).unwrap();
        convert_files(vec![d.to_path_buf()], Some(out.clone()), true, None, &a, &given, &Recipes::default(), &Stderr).unwrap();
        assert_eq!(tiff::read(&positive(&d, &out, 2)).unwrap().data, by_option);
        // The option over the file.
        convert_files(scans(), Some(out.clone()), true, Some(RollFilm::Negative), &a, &given, &Recipes::default(), &Stderr).unwrap();
        assert!(!rises(&positive(&d, &out, 1)));
    }

    #[test]
    fn a_picture_set_by_hand() {
        let d = tmp_dir("picture");
        let (w, h) = (120, 80);
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("r-01.tiff"));
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.4)), &d.join("r-02.tiff"));
        // Frame 2's picture in plenka.toml, in mm (2400 dpi: 94.5 px a mm),
        // even where the roll is not cropped.
        std::fs::write(d.join("plenka.toml"), "crop = \"none\"\nrotate = \"0\"\n[frames.2]\npicture = \"0.1,0.1,0.5,0.4\"\n").unwrap();
        let out = d.join("out");
        std::fs::create_dir(&out).unwrap();
        convert_files(vec![d.join("r-01.tiff"), d.join("r-02.tiff")], Some(out.clone()), true, None, &args(&[]), &Layer::default(), &Recipes::default(), &Stderr).unwrap();
        let size = |n: u32| tiff::read(&positive(&d, &out, n)).map(|i| (i.width, i.height)).unwrap();
        assert_eq!((size(1), size(2)), ((120, 80), (47, 38)));
        // Within the scan.
        let rect = |x, y, width, height| Some(filmscan::frames::Rect { x, y, width, height });
        assert_eq!(manual_picture(&args(&["--picture", "0.1,0.1,0.5,0.4"]), (120, 80), 2400.0), rect(9, 9, 47, 38));
        assert_eq!(manual_picture(&args(&["--picture", "1,0.5,5,5"]), (120, 80), 2400.0), rect(94, 47, 26, 33));
        assert_eq!(manual_picture(&args(&[]), (120, 80), 2400.0), None);
    }

    /// The analysis kept between settings gives what a fresh one does.
    #[test]
    fn a_kept_analysis_is_a_fresh_one() {
        let d = tmp_dir("cache");
        let (w, h) = (120, 80);
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.4)), &d.join("b.tiff"));
        let frames: Vec<RollFrame> =
            ["a", "b"].iter().map(|n| RollFrame { input: d.join(format!("{n}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}-pos.tiff")), &ConvertArgs::default()), mask: None, args: None }).collect();
        let measured: Vec<Measured> = frames.iter().map(|f| measure_frame(f, &args(&[]), &Stderr).unwrap()).collect();
        let cache = AnalysisCache::default();
        let shown = |r: &RollAnalysis| format!("{:?} {:?} {:?}", r.analysis, r.adapted, r.rotations);
        for flags in [&[][..], &["--exposure", "1.5"], &["--white-clip", "0.5"], &["--exposure", "-1", "--white-clip", "0.5", "--adapt", "0.5"], &["--neutral-mids", "0"], &[]] {
            let a = args(flags);
            let kept = analyse_roll_cached(&frames, &measured, &a, &cache, &Stderr).unwrap();
            let fresh = analyse_roll(&frames, &measured, &a, &Stderr).unwrap();
            assert_eq!(shown(&kept), shown(&fresh), "{flags:?}");
        }
    }

    #[test]
    fn the_steps_render_in_memory_what_the_roll_writes() {
        let d = tmp_dir("steps");
        let (w, h) = (120, 80);
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, -0.4)), &d.join("b.tiff"));
        // The roll's analysis around it, then each frame's alone (frame 2
        // with its own contrast).
        for (flags, own) in [(&["--adapt", "0.5", "--rotate", "90"][..], None), (&["--per-frame", "--rotate", "auto"][..], Some(&["--film-gamma", "0.7"][..]))] {
            let a = args(flags);
            let mut frames: Vec<RollFrame> =
                ["a", "b"].iter().map(|n| RollFrame { input: d.join(format!("{n}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}-pos.tiff")), &ConvertArgs::default()), mask: None, args: None }).collect();
            frames[1].args = own.map(|o| args(&[flags, o].concat()));
            convert_roll(&frames, &a, &Stderr).unwrap();
            // The interface's way: measure each frame (kept), analyse the
            // roll, render a frame in memory.
            let measured: Vec<Measured> = frames.iter().map(|f| measure_frame(f, &a, &Stderr).unwrap()).collect();
            let roll = analyse_roll(&frames, &measured, &a, &Stderr).unwrap();
            // Alone, frame 2 is analysed otherwise than the roll.
            if own.is_some() {
                assert_ne!(format!("{:?}", roll.of_frame(1)), format!("{:?}", roll.analysis));
            }
            let fa = frames[1].args.as_ref().unwrap_or(&a);
            let frame = load_frame(&frames[1], fa, measured[1].mask.as_deref(), roll.picture(&measured[1]), &Stderr).unwrap();
            let shown = render(frame, roll.of_frame(1), roll.rotations[1], Need::DISPLAY, fa, 2, &Stderr).unwrap();
            let planes = shown.planes.unwrap();
            // The same pixels as the positive written.
            let written = tiff::read(&d.join("b-pos.tiff")).unwrap();
            assert_eq!((shown.width, shown.height), (written.width as usize, written.height as usize), "{flags:?}");
            if own.is_none() {
                assert_eq!((shown.width, shown.height), (h as usize, w as usize), "turned");
            }
            for (c, mem) in planes.iter().enumerate() {
                let file = plane(&written, c);
                assert!(mem.iter().zip(&file).all(|(m, f)| (m.clamp(0.0, 1.0) - f).abs() <= 1.0 / 65535.0), "{flags:?}");
            }
        }
    }

    #[test]
    fn a_render_stops_when_cancelled() {
        // The interface's renders stop between their steps once a newer one
        // is asked.
        struct Stop;
        impl Report for Stop {
            fn event(&self, _: Event<'_>) {}
            fn cancelled(&self) -> bool {
                true
            }
        }
        let d = tmp_dir("render-cancelled");
        let (w, h) = (120, 80);
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
        let a = args(&[]);
        let f = RollFrame { input: d.join("a.tiff"), ir: None, outputs: Output::of_args(&d.join("a-pos.tiff"), &ConvertArgs::default()), mask: None, args: None };
        let m = measure_frame(&f, &a, &Stderr).unwrap();
        let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
        let cancelled = |e: anyhow::Error| e.downcast_ref::<Cancelled>().is_some();
        assert!(load_proxy(&f, &a, None, None, &Stop).err().is_some_and(cancelled));
        let frame = load_frame(&f, &a, None, roll.picture(&m), &Stderr).unwrap();
        assert!(render(frame, roll.of_frame(0), 0, Need::DISPLAY, &a, 1, &Stop).err().is_some_and(cancelled));
        // Not cancelled: rendered.
        let frame = load_frame(&f, &a, None, roll.picture(&m), &Stderr).unwrap();
        assert!(render(frame, roll.of_frame(0), 0, Need::DISPLAY, &a, 1, &Stderr).is_ok());
    }

    #[test]
    fn the_settings_file_sets_the_roll_and_a_frame() {
        let d = tmp_dir("settings-file");
        let (w, h) = (120, 80);
        for n in ["01", "02"] {
            save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join(format!("r-{n}.tiff")));
        }
        let out = d.join("out");
        std::fs::create_dir(&out).unwrap();
        let inputs = || vec![d.join("r-01.tiff"), d.join("r-02.tiff")];
        let mean = |n: u32| {
            let img = tiff::read(&positive(&d, &out, n)).unwrap();
            let g = crate::imageops::to_gray(&img);
            (img.width, img.height, g.data.iter().sum::<f32>() / g.data.len() as f32)
        };
        convert_files(inputs(), Some(out.clone()), true, None, &args(&[]), &Layer::default(), &Recipes::default(), &Stderr).unwrap();
        let (_, _, plain) = mean(2);
        // The roll turned, frame 2 kept upright and brighter.
        std::fs::write(d.join("plenka.toml"), "crop = \"none\"\nrotate = 90\n[frames.2]\nrotate = 0\nexposure = 1.5\n").unwrap();
        convert_files(inputs(), Some(out.clone()), true, None, &args(&[]), &Layer::default(), &Recipes::default(), &Stderr).unwrap();
        assert_eq!(mean(1).0, h);
        let (bw, _, bright) = mean(2);
        assert!(bw == w && bright > plain + 0.05, "{bw} {bright} {plain}");
        // The command line's options set the roll over the file's.
        let given = Layer::given(&<crate::testcli::Convert as clap::CommandFactory>::command().try_get_matches_from(["plenka", "x", "-o", "y", "--rotate", "180"]).unwrap());
        convert_files(inputs(), Some(out.clone()), true, None, &args(&[]), &given, &Recipes::default(), &Stderr).unwrap();
        assert_eq!(mean(1).0, w);
    }

    #[test]
    fn a_preview_matches_the_full_render_reduced() {
        let d = tmp_dir("proxy");
        let (w, h) = (600, 400);
        // A scene with detail at several scales, so that grain, sharpening
        // and local tone all act.
        let scene = |x: u32, y: u32, c: usize| {
            let fine = ((x * 7 + y * 13) % 11) as f32 / 11.0 * 0.08;
            let shape = if (x / 60 + y / 50).is_multiple_of(2) { 0.4 } else { 0.0 };
            negative(x, y, c, w, shape + fine - 0.2)
        };
        save(&image16(w, h, 3, scene), &d.join("a.tiff"));
        let f = RollFrame { input: d.join("a.tiff"), ir: None, outputs: Output::of_args(&d.join("a-pos.tiff"), &ConvertArgs::default()), mask: None, args: None };
        let a = args(&["--grain", "0.5", "--rotate", "90"]);
        let (m, proxy) = measure_with_proxy(&f, &a, 150, &Stderr).unwrap();
        let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
        let full = render(load_frame(&f, &a, None, roll.picture(&m), &Stderr).unwrap(), roll.of_frame(0), roll.rotations[0], Need::DISPLAY, &a, 1, &Stderr).unwrap();
        let space = filmscan::color::Space::Srgb;
        let (reduced, rw, rh) = filmscan::resize::reduce(full.planes.as_ref().unwrap(), full.width, full.height, 150, space);
        let preview = render(proxy.frame(roll.picture(&m)), roll.of_frame(0), roll.rotations[0], Need::DISPLAY, &a, 1, &Stderr).unwrap();
        assert_eq!((preview.width, preview.height), (rw, rh));
        assert_eq!((rw, rh), (100, 150));
        let planes = preview.planes.unwrap();
        let n = (rw * rh * 3) as f32;
        let diff: f32 = planes.iter().zip(&reduced).flat_map(|(p, q)| p.iter().zip(q).map(|(a, b)| (a - b).abs())).sum::<f32>() / n;
        assert!(diff < 0.01, "mean difference {diff}");
    }

    /// The frame kept at full size renders what the frame loaded does.
    #[test]
    fn a_kept_frame_renders_as_the_loaded_one() {
        let d = tmp_dir("kept");
        let (w, h) = (300, 200);
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, if (x / 40 + y / 30) % 2 == 0 { 0.3 } else { -0.2 })), &d.join("a.tiff"));
        let f = RollFrame { input: d.join("a.tiff"), ir: None, outputs: Output::of_args(&d.join("a-pos.tiff"), &ConvertArgs::default()), mask: None, args: None };
        for flags in [&["--grain", "0.5", "--rotate", "90"][..], &["--picture", "1,1,20,15"], &[]] {
            let mut a = args(flags);
            if flags.is_empty() {
                a.crop = CropArg::Auto;
            }
            let m = measure_frame(&f, &a, &Stderr).unwrap();
            let roll = analyse_roll(std::slice::from_ref(&f), std::slice::from_ref(&m), &a, &Stderr).unwrap();
            let loaded = render(load_frame(&f, &a, None, roll.picture(&m), &Stderr).unwrap(), roll.of_frame(0), roll.rotations[0], Need::DISPLAY, &a, 1, &Stderr).unwrap();
            let kept = load_proxy(&f, &a, None, None, &Stderr).unwrap();
            let again = render(kept.frame(kept.picture(&a, &roll, &m)), roll.of_frame(0), roll.rotations[0], Need::DISPLAY, &a, 1, &Stderr).unwrap();
            assert_eq!((again.width, again.height), (loaded.width, loaded.height), "{flags:?}");
            assert!(again.planes == loaded.planes, "{flags:?}");
            let half = kept.reduced(150);
            assert_eq!((half.long_edge(), half.whole().scan), (150, (300, 200)));
        }
    }

    #[test]
    fn reduced_outputs_instead_and_besides() {
        let d = tmp_dir("reduced");
        let (w, h) = (240, 160);
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("a.tiff"));
        let out = d.join("out");
        std::fs::create_dir(&out).unwrap();
        // Instead: the positive itself at 120 px; besides: a JPEG at 60 px.
        convert_files(vec![d.join("a.tiff")], Some(out.clone()), true, None, &args(&["--resize", "120", "--extra", "jpeg:60", "--name", "{scan}-positive"]), &Layer::default(), &Recipes::default(), &crate::progress::Stderr).unwrap();
        let pos = tiff::read(&out.join("a-positive.tiff")).unwrap();
        assert_eq!((pos.width, pos.height, pos.resolution), (120, 80, 1200));
        assert!(out.join("a-positive-60.jpg").exists());
        // Never enlarged; the reduced copies are not inputs on a second run.
        convert_files(vec![d.join("a.tiff"), out.join("a-positive-60.jpg")], Some(out.clone()), true, None, &args(&["--extra", "tiff:1000", "--format", "tiff", "--name", "{scan}-positive"]), &Layer::default(), &Recipes::default(), &crate::progress::Stderr)
        .unwrap();
        let copy = tiff::read(&out.join("a-positive-1000.tiff")).unwrap();
        assert_eq!((copy.width, copy.height), (w, h));
        // DNG stays full size.
        let err = convert_files(vec![d.join("a.tiff")], Some(out.join("a.dng")), true, None, &args(&["--resize", "100"]), &Layer::default(), &Recipes::default(), &crate::progress::Stderr).unwrap_err();
        assert!(err.to_string().contains("DNG"), "{err}");
    }

    #[test]
    fn contact_sheet_of_a_roll() {
        let d = tmp_dir("contact");
        let (w, h) = (200, 120);
        // Frames 1-2 on one strip, 3 on the next, as scan-frames records them.
        for (n, pos) in [(1, (2.0, 16.5)), (2, (2.0, 54.1)), (3, (62.0, 16.3))] {
            let img = image16(w, h, 1, |x, y, _| negative(x, y, 1, w, 0.0));
            let meta = tiff::ScanMeta { scanner: Some("Perfection V850".into()), date: Some("2026:12:13 15:15:00".into()), position_mm: Some(pos) };
            tiff::write_scan(std::fs::File::create(d.join(format!("roll-{n:02}.tiff"))).unwrap(), &img, &meta).unwrap();
        }
        std::fs::write(d.join("roll.toml"), "lang = \"fr\"\nnumber = \"2026-014\"\n[frames.2]\nnote = \"La vache\"\n").unwrap();
        let frames: Vec<RollFrame> = (1..=3)
            .map(|n| RollFrame { input: d.join(format!("roll-{n:02}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}-pos.tiff")), &ConvertArgs::default()), mask: None, args: None })
            .collect();
        let sheet = d.join("sheet.pdf");
        convert_roll(&frames, &args(&["--contact", sheet.to_str().unwrap()]), &crate::progress::Stderr).unwrap();
        let pdf = std::fs::read(&sheet).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        // roll.toml was found next to the scans; the frames and the scan are
        // described (each word is drawn on its own).
        let text = String::from_utf8_lossy(&pdf);
        for s in ["(2026-014)", "(vache)", "(Perfection)", "(Num\\351ris\\351)", "(2026-12-13)"] {
            assert!(text.contains(s), "{s}");
        }
        assert_eq!(text.matches(" Do Q").count(), 3);
        // Asked in plenka.toml: <the scans' folder>-contact.pdf next to the
        // positives.
        std::fs::write(d.join("plenka.toml"), "contact-sheet = true\n").unwrap();
        let out = d.join("out");
        std::fs::create_dir(&out).unwrap();
        let inputs = frames.iter().map(|f| f.input.clone()).collect();
        convert_files(inputs, Some(out.clone()), true, None, &args(&[]), &Layer::default(), &Recipes::default(), &crate::progress::Stderr).unwrap();
        let name = d.file_name().unwrap().to_string_lossy();
        assert!(out.join(format!("{name}-contact.pdf")).exists());
        std::fs::remove_file(d.join("plenka.toml")).unwrap();
        // A broken roll file stops the conversion before it starts.
        std::fs::write(d.join("roll.toml"), "number = ").unwrap();
        std::fs::remove_file(d.join("1-pos.tiff")).unwrap();
        assert!(convert_roll(&frames, &args(&["--contact", sheet.to_str().unwrap()]), &crate::progress::Stderr).is_err());
        assert!(!d.join("1-pos.tiff").exists());
    }

    #[test]
    fn positives_carry_the_roll_information() {
        let d = tmp_dir("xmp");
        let (w, h) = (60, 40);
        for n in 1..=2 {
            save(&image16(w, h, 1, |x, y, _| negative(x, y, 1, w, 0.0)), &d.join(format!("roll-{n:02}.tiff")));
        }
        let has = |path: &Path, s: &str| std::fs::read(path).unwrap().windows(s.len()).any(|x| x == s.as_bytes());
        let frames = |ext: &str| -> Vec<RollFrame> {
            (1..=2)
                .map(|n| RollFrame { input: d.join(format!("roll-{n:02}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}.{ext}")), &ConvertArgs::default()), mask: None, args: None })
                .collect()
        };
        // No roll file: no XMP.
        convert_roll(&frames("tiff"), &args(&[]), &crate::progress::Stderr).unwrap();
        assert!(!has(&d.join("1.tiff"), "xmpmeta"));
        std::fs::write(d.join("roll.toml"), "camera = \"Pen F\"\n[frames.2]\nnote = \"La vache\"\n").unwrap();
        for ext in ["tiff", "jpg", "dng"] {
            convert_roll(&frames(ext), &args(&[]), &crate::progress::Stderr).unwrap();
            let (one, two) = (d.join(format!("1.{ext}")), d.join(format!("2.{ext}")));
            assert!(has(&one, "<tiff:Model>Pen F</tiff:Model>") && has(&one, "<plenka:Frame>1</plenka:Frame>"), "{ext}");
            assert!(has(&two, "La vache") && !has(&one, "La vache"), "{ext}");
        }
        assert!(has(&d.join("1.jpg"), "http://ns.adobe.com/xap/1.0/\0"));
        // The TIFF positive still reads.
        assert_eq!(tiff::read(&d.join("2.tiff")).unwrap().width, w);
    }

    #[test]
    fn bw_roll_with_dust() {
        let d = tmp_dir("bw-roll");
        let (w, h) = (200, 120);
        // White specks on the positive are dark on the negative.
        let speck = |x: u32, y: u32| (60..63).contains(&x) && (40..43).contains(&y);
        for (name, exposure) in [("1", 0.0), ("2", -0.4)] {
            let img = image16(w, h, 1, |x, y, _| if speck(x, y) { 0.0005 } else { negative(x, y, 1, w, exposure) });
            save(&img, &d.join(format!("{name}.tiff")));
        }
        let a = args(&["--dust", "--output-depth", "8"]);
        let frames: Vec<RollFrame> = ["1", "2"]
            .iter()
            .map(|n| RollFrame { input: d.join(format!("{n}.tiff")), ir: None, outputs: Output::of_args(&d.join(format!("{n}-pos.tiff")), &a), mask: None, args: None })
            .collect();
        let dirt = convert_roll(&frames, &a, &crate::progress::Stderr).unwrap();
        assert!(dirt.iter().all(|d| matches!(d, Some(Dirt::Specks(n)) if *n > 0.0)), "{dirt:?}");
        let pos = tiff::read(&d.join("1-pos.tiff")).unwrap();
        assert_eq!((pos.width, pos.height, pos.color), (w, h, ColorFormat::Gray8));
    }

    #[test]
    fn bw_frame_with_dust_to_dng() {
        let d = tmp_dir("bw");
        let (w, h) = (200, 120);
        let img = image16(w, h, 1, |x, y, _| negative(x, y, 1, w, 0.0));
        save(&img, &d.join("bw.tiff"));
        let frames = [RollFrame { input: d.join("bw.tiff"), ir: None, outputs: Output::of_args(&d.join("bw.dng"), &ConvertArgs::default()), mask: None, args: None }];
        let dirt = convert_roll(&frames, &args(&["--dust", "--rotate", "270"]), &crate::progress::Stderr).unwrap();
        assert!(matches!(dirt[0], Some(Dirt::Specks(_))));
        let dng = std::fs::read(d.join("bw.dng")).unwrap();
        let back = tiff::parse(&dng).unwrap();
        assert_eq!((back.width, back.height, back.color), (h, w, ColorFormat::Gray16));
    }

    #[test]
    fn dust_warning_thresholds() {
        let default = args(&[]);
        assert!(Dirt::Infrared(2.4).too_much(&default) && !Dirt::Infrared(0.9).too_much(&default));
        assert!(Dirt::Specks(20.0).too_much(&default) && !Dirt::Specks(11.0).too_much(&default));
        let off = args(&["--dust-warn", "0", "--dust-warn-specks", "0"]);
        assert!(!Dirt::Infrared(50.0).too_much(&off) && !Dirt::Specks(500.0).too_much(&off));
        assert_eq!(Dirt::Infrared(1.234).describe(), "1.23% of the frame defective in infrared");
    }

    #[test]
    fn dusty_frames_are_told_with_the_command_to_scan_them_again() {
        use crate::progress::tests::Recorder;
        let a = args(&[]);
        let dirt = [(0, "a".to_string(), Dirt::Infrared(5.0)), (1, "b".to_string(), Dirt::Infrared(0.1)), (2, "c".to_string(), Dirt::Specks(40.0))];
        let rec = Recorder::default();
        report_dirt(&dirt, &a, &|i| (i == 0).then(|| "plenka scan-frames --first 1".to_string()), &rec);
        let lines = rec.lines.take();
        assert_eq!(lines[1..], ["  frame 1 (a): 5.00% of the frame defective in infrared", "    plenka scan-frames --first 1", "  frame 3 (c): 40.0 dust specks per cm²"]);
        let clean = Recorder::default();
        report_dirt(&dirt[1..2], &a, &|_| None, &clean);
        assert!(clean.lines.take().is_empty());
    }

    /// What does not apply is told and left out; what cannot be is refused.
    #[test]
    fn options_that_do_not_apply_and_rolls_that_cannot_be() {
        use crate::progress::tests::Recorder;
        let d = tmp_dir("notes");
        let (w, h) = (120, 80);
        save(&image16(w, h, 1, |x, y, _| negative(x, y, 1, w, 0.0)), &d.join("gray.tiff"));
        save(&image16(w, h, 3, |x, y, c| negative(x, y, c, w, 0.0)), &d.join("color.tiff"));
        save(&image16(w / 2, h, 1, |_, _, _| 0.9), &d.join("small-ir.tiff"));
        let frame = |name: &str, ir: Option<&str>| RollFrame { input: d.join(name), ir: ir.map(|i| d.join(i)), outputs: Output::of_args(&d.join(format!("{name}-pos.tiff")), &ConvertArgs::default()), mask: None, args: None };
        let rec = Recorder::default();
        convert_roll(&[frame("gray.tiff", Some("small-ir.tiff"))], &args(&["--black", "0.001,0.001,0.001"]), &rec).unwrap();
        let said = rec.lines.take().join("\n");
        assert!(said.contains("infrared cleaning does not work on silver B&W film") && said.contains("--black is for color scans"), "{said}");
        let rec = Recorder::default();
        convert_roll(&[frame("color.tiff", None)], &args(&["--dust"]), &rec).unwrap();
        assert!(rec.lines.take().join("\n").contains("--dust works on gray scans"));

        let e = convert_roll(&[frame("color.tiff", Some("small-ir.tiff"))], &args(&[]), &Recorder::default()).unwrap_err();
        assert!(format!("{e:#}").contains("infrared is 60x80, image 120x80"), "{e:#}");
        let e = convert_roll(&[frame("color.tiff", None), frame("gray.tiff", None)], &args(&[]), &Recorder::default()).unwrap_err();
        assert!(e.to_string().contains("a roll is all gray or all color"), "{e}");
        assert!(convert_roll(&[], &args(&[]), &Recorder::default()).unwrap_err().to_string().contains("nothing to convert"));
        let none: [Measured; 0] = [];
        assert!(analyse_roll(&[], &none, &args(&[]), &Recorder::default()).is_err());
    }

    #[test]
    fn where_the_contact_sheet_goes() {
        let d = tmp_dir("contact-path");
        let roll = d.join("2026-014");
        std::fs::create_dir_all(&roll).unwrap();
        std::fs::write(roll.join("r-01.tiff"), b"").unwrap();
        let frames = [RollFrame { input: roll.join("r-01.tiff"), ir: None, outputs: Output::of_args(&d.join("out/r-01-positive.tiff"), &ConvertArgs::default()), mask: None, args: None }];
        assert_eq!(contact_path(&frames, &args(&[])), None);
        assert_eq!(contact_path(&frames, &args(&["--contact", "s.pdf"])), Some(PathBuf::from("s.pdf")));
        // Named after the scans' folder, next to the positives.
        assert_eq!(contact_path(&frames, &args(&["--contact-sheet"])), Some(d.join("out/2026-014-contact.pdf")));
        assert_eq!(contact_path(&[], &args(&["--contact-sheet"])), None);
    }

    #[test]
    fn a_preview_cut_to_the_picture() {
        // A 400 x 200 scan at 2400 dpi, kept at 100 x 50.
        let (w, h) = (400usize, 200usize);
        let loaded = Loaded {
            img: Image { width: w as u32, height: h as u32, color: ColorFormat::Gray16, resolution: 2400, data: Vec::new() },
            planes: vec![(0..w * h).map(|i| (i % w) as f32 / w as f32).collect()],
            mask: None,
            dirt: None,
            borders: None,
            skew: None,
        };
        let proxy = Proxy::new(&loaded, 100);
        let whole = proxy.whole();
        assert_eq!((whole.width, whole.height, whole.scan, whole.resolution), (100, 50, (400, 200), 2400));
        let all = proxy.frame(None);
        assert_eq!((all.img.width, all.img.height, all.img.resolution), (100, 50, 600));
        // The picture in the scan's pixels, a quarter of them here.
        let cut = proxy.frame(Some(filmscan::frames::Rect { x: 40, y: 20, width: 200, height: 100 }));
        assert_eq!((cut.img.width, cut.img.height), (50, 25));
        assert!((cut.planes[0][0] - 0.1).abs() < 0.02, "{}", cut.planes[0][0]);
        // A picture smaller than a reduced pixel, or past the edge: never empty.
        let tiny = proxy.frame(Some(filmscan::frames::Rect { x: 399, y: 199, width: 1, height: 1 }));
        assert!(tiny.img.width >= 1 && tiny.img.height >= 1 && tiny.planes[0].len() == (tiny.img.width * tiny.img.height) as usize);
    }

    /// The sample rolls with the rotation each frame needs (as their
    /// READMEs and plenka.toml give it): folder, file prefix, mirrored,
    /// angles.
    const ORIENTED: [(&str, &str, bool, &[u16]); 7] = [
        ("2026-12-12_bw-120-6x7", "roll1", false, &[180, 90]),
        ("2026-12-12_bw-120-6x7", "roll2", false, &[180, 90]),
        ("2026-12-12_ektar-100-645", "ektar", false, &[180, 180, 180, 180]),
        ("2026-12-13_bw-135-half-frame", "roll1", true, &[90; 12]),
        ("2026-12-13_portra-160nc-135", "portra160", false, &[270, 270, 180, 270, 270, 270, 180, 180, 180, 270, 270, 270, 270, 270, 270, 270, 270, 180]),
        ("2026-12-13_portra-400-645", "portra", true, &[0, 0, 270, 270]),
        ("2026-12-14_bw_6x7_hp5", "2026-12-14_bw_6x7_hp5", true, &[180, 270, 180, 90, 180, 270, 90, 180, 90, 0]),
    ];

    /// A sample frame as `--rotate auto` measures it: cleaned of nothing
    /// (dust does not turn a picture), straightened, cropped, reduced to a
    /// long edge of 600 px. Kept in target/orient-cache: reading the scans
    /// takes minutes.
    fn oriented_frame(scan: &std::path::Path, name: &str) -> Option<(Vec<Vec<f32>>, usize, usize)> {
        let cache = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/orient-cache");
        let file = cache.join(format!("{name}.bin"));
        let word = |b: &[u8], i: usize| u32::from_le_bytes(b[4 * i..4 * i + 4].try_into().unwrap()) as usize;
        if let Ok(b) = std::fs::read(&file) {
            let (w, h, n) = (word(&b, 0), word(&b, 1), word(&b, 2));
            let floats: Vec<f32> = b[12..].as_chunks::<4>().0.iter().map(|&c| f32::from_le_bytes(c)).collect();
            return Some((floats.chunks_exact(w * h).take(n).map(|p| p.to_vec()).collect(), w, h));
        }
        if !scan.exists() {
            return None;
        }
        let f = RollFrame { input: scan.to_path_buf(), ir: None, outputs: Output::of_args(&PathBuf::from("out.tiff"), &ConvertArgs::default()), mask: None, args: None };
        use clap::Parser;
        let a = crate::testcli::Convert::try_parse_from(["plenka", "in.tiff", "-o", "out.tiff"]).unwrap().convert;
        let frame = load_frame(&f, &a, None, None, &crate::progress::tests::Recorder::default()).unwrap();
        let p = Proxy::new(&frame, 600);
        let mut b: Vec<u8> = [p.width, p.height, p.planes.len()].iter().flat_map(|&v| (v as u32).to_le_bytes()).collect();
        b.extend(p.planes.iter().flatten().flat_map(|v| v.to_le_bytes()));
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(&file, b).unwrap();
        Some((p.planes, p.width, p.height))
    }

    /// `--rotate auto` on the sample rolls, against the rotations they
    /// need. Slow the first time (the scans are read), then cached:
    /// `cargo test --release -p plenka-roll orientation_on -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn orientation_on_the_sample_rolls() {
        let captures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../captures/film");
        let (mut right, mut total) = (0, 0);
        for (dir, prefix, mirror, truth) in ORIENTED {
            let frames: Option<Vec<_>> = (1..=truth.len())
                .map(|n| oriented_frame(&captures.join(dir).join(format!("{prefix}-{n:02}.tiff")), &format!("{dir}-{prefix}-{n:02}")))
                .collect();
            let Some(frames) = frames else {
                eprintln!("skipped (no sample): {dir}");
                continue;
            };
            let sides: Vec<_> = frames.iter().map(|(p, w, h)| filmscan::orient::side_cues(&p.iter().map(|p| &p[..]).collect::<Vec<_>>(), *w, *h)).collect();
            let o = filmscan::orient::orient(&sides, mirror);
            let got: Vec<u16> = o.frames.iter().map(|s| s.rotation()).collect();
            let ok = got.iter().zip(truth).filter(|(g, t)| g == t).count();
            let wrong: Vec<String> = got.iter().zip(truth).enumerate().filter(|(_, (g, t))| g != t).map(|(i, (g, t))| format!("{}: {g} not {t}", i + 1)).collect();
            eprintln!("{dir} {prefix}: {ok}/{}  {}", truth.len(), wrong.join(", "));
            (right, total) = (right + ok, total + truth.len());
        }
        eprintln!("all: {right}/{total}");
    }
}
