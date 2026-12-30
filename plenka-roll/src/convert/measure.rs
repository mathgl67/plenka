// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The analysis pass: what each frame shows, then the roll's analysis.

use super::{bw_params, crop_loaded, flattened, key_of, load_straight, preview_frame, Reference, refs, report_analysis, Dirt, Known, Loaded, Proxy, RollFrame};
use crate::files::frame_number;
use crate::perf;
use crate::progress::Report;
use crate::settings::{ConvertArgs, RollFilm, Rotate};
use anyhow::{bail, Result};
use std::path::Path;

/// What the analysis pass measures on a frame: all the roll's analysis
/// needs from it, small enough to keep for every frame of a roll.
#[derive(Debug, Clone)]
pub struct Measured {
    /// The frame's samples for the roll's analysis (one frame).
    pub samples: plenka_filmscan::negative::Collector,
    /// The infrared defects, found once, repaired again for the render.
    pub mask: Option<Vec<u8>>,
    /// The borders found around the picture (`--crop auto`).
    pub borders: Option<plenka_filmscan::crop::Borders>,
    /// The lean corrected (`--deskew auto`).
    pub skew: Option<plenka_filmscan::deskew::Skew>,
    /// What each side shows, for `--rotate auto`.
    pub sides: plenka_filmscan::orient::Sides,
    /// How dusty the frame is, when its infrared pass was measured.
    pub dirt: Option<Dirt>,
    /// How sharp it is (`Loaded::focus`).
    pub focus: Option<f32>,
    /// The perspective found, or why none (`--perspective auto`).
    pub upright: Option<plenka_filmscan::upright::Found>,
}

impl Measured {
    /// What a later load of the frame need not search again.
    pub fn known(&self) -> Known {
        Known { skew: self.skew, borders: self.borders, focus: self.focus, upright: self.upright }
    }
}

/// An empty collector for frames with `planes`' channels.
pub(super) fn collector(planes: &[Vec<f32>], a: &ConvertArgs) -> plenka_filmscan::negative::Collector {
    let black = if planes.len() == 3 { a.black.unwrap_or([0.0; 3]).to_vec() } else { vec![0.0] };
    plenka_filmscan::negative::Collector::new(&black, bw_params(a).inset)
}

/// `--base` must give one value per channel; `--black` is for color.
pub(super) fn check_base(frame: &Loaded, a: &ConvertArgs, r: &dyn Report) -> Result<()> {
    let channels = frame.planes.len();
    if channels == 3 && a.film == RollFilm::Slide && a.slide_color > 0.0 && frame.colors.is_none() {
        r.line("  note: the scan names no scanner whose colors are known; --slide-color does nothing".to_string());
    }
    if channels == 1 && a.black.is_some() {
        r.line("  note: --black is for color scans; ignored on this gray scan".to_string());
    }
    for (name, p) in [("--black-point", &a.black_point), ("--white-point", &a.white_point)] {
        if p.0.as_ref().is_some_and(|v| v.len() != channels) {
            bail!("{name} needs {} for {} scans", if channels == 3 { "r,g,b" } else { "one value" }, if channels == 3 { "color" } else { "gray" });
        }
        if p.0.is_some() && a.film == RollFilm::Slide {
            r.line(format!("  note: {name} is for negatives; ignored on slides"));
        }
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
    Ok(measure(f, a, None, None, r)?.0)
}

/// [`measure_frame`], and the frame reduced to a long edge of
/// `long_edge` pixels for previews: the frame is read once. `known`: what
/// an earlier measuring found that still holds (the crop changed, not the
/// deskew, black level or film), not searched again.
pub fn measure_with_proxy(f: &RollFrame, a: &ConvertArgs, long_edge: usize, known: Option<&Known>, r: &dyn Report) -> Result<(Measured, Proxy)> {
    let (m, p) = measure(f, a, Some(long_edge), known, r)?;
    Ok((m, p.expect("asked")))
}

fn measure(f: &RollFrame, a: &ConvertArgs, proxy: Option<usize>, known: Option<&Known>, r: &dyn Report) -> Result<(Measured, Option<Proxy>)> {
    let a = f.args.as_ref().unwrap_or(a);
    let straight = load_straight(f, a, f.mask.as_deref(), known, r)?;
    let proxy = proxy.map(|long_edge| Proxy::new(&straight, long_edge));
    Ok((measure_loaded(straight, a, r)?, proxy))
}

/// The frames a batch is to scan, measured on the holder's preview: `areas`
/// (mm) of `preview`, for [`AnalysisCache::with`]. One that cannot be is left
/// out.
pub fn measure_preview(preview: &plenka_drivers::esci::job::Image, areas: &[crate::settings::AreaMm], a: &ConvertArgs, r: &dyn Report) -> Vec<Option<Measured>> {
    // Where the pictures lie is not drawn on it, nor is its dust cleaned.
    let a = ConvertArgs { picture: None, angle: 0.0, ratio: Default::default(), ..flattened(a) };
    areas.iter().map(|&area| measure_loaded(preview_frame(preview, area, &a, r)?, &a, r).ok()).collect()
}

/// [`measure`] of a frame loaded, straightened.
fn measure_loaded(straight: Loaded, a: &ConvertArgs, r: &dyn Report) -> Result<Measured> {
    let frame = crop_loaded(straight, &flattened(a), None);
    check_base(&frame, a, r)?;
    let px = frame.img.width as usize * frame.img.height as usize;
    let mut samples = collector(&frame.planes, a);
    perf::timed("collect", px, || samples.add(&refs(&frame.planes), frame.img.width as usize, frame.img.height as usize));
    samples.set_colors(frame.colors);
    if let Some(s) = frame.skew {
        let axes: Vec<String> = [("horizontal edges", s.horizontal), ("vertical edges", s.vertical)]
            .iter()
            .filter(|(_, a)| a.abs() >= plenka_filmscan::deskew::MIN_DEGREES)
            .map(|(n, a)| format!("{n} {:+.2}°", -a))
            .collect();
        r.line(format!("  straightened: {}", axes.join(", ")));
    }
    Ok(Measured { sides: perf::timed("sides", px, || side_cues(&frame, a)), samples, mask: frame.mask, borders: frame.borders, skew: frame.skew, dirt: frame.dirt, focus: frame.focus, upright: frame.upright })
}

/// The roll's rendering, from its frames' measurements: one analysis
/// (or one per frame around it, `--frame-exposure`, `--adapt`; or each frame's alone,
/// `--per-frame`), one picture size, the rotations.
#[derive(Debug, Clone)]
pub struct RollAnalysis {
    pub analysis: plenka_filmscan::negative::Analysis,
    /// `--frame-exposure`, `--adapt`: each frame's own, around the roll's; `--per-frame`:
    /// each frame's alone.
    pub adapted: Option<Vec<plenka_filmscan::negative::Analysis>>,
    /// The frames whose own settings make automatic again an exposure or a
    /// point the roll sets: the roll analysed without it, around the frame
    /// with `--frame-exposure` and `--adapt`.
    pub automatic: std::collections::BTreeMap<usize, plenka_filmscan::negative::Analysis>,
    /// The size (mm) of the frames' pictures, where known.
    pub size: (Option<f64>, Option<f64>),
    /// Each frame's rotation, degrees.
    pub rotations: Vec<u16>,
    /// The frames that keep the analysis they were set on ([`Reference`]).
    pub held: std::collections::BTreeMap<usize, plenka_filmscan::negative::Analysis>,
    /// What stands for the settings each frame's analysis was made with
    /// ([`frame_key`]).
    pub keys: Vec<u32>,
}

impl RollAnalysis {
    /// The analysis frame `i` is rendered with.
    pub fn of_frame(&self, i: usize) -> &plenka_filmscan::negative::Analysis {
        self.held.get(&i).unwrap_or_else(|| self.of_roll(i))
    }

    /// The analysis the roll as it is now gives frame `i`, whatever the one
    /// it keeps.
    pub fn of_roll(&self, i: usize) -> &plenka_filmscan::negative::Analysis {
        self.automatic.get(&i).unwrap_or_else(|| self.adapted.as_ref().map_or(&self.analysis, |f| &f[i]))
    }

    /// [`Self::of_roll`] for frame `i` to keep, of a roll analysed with `a`
    /// where the frame has the settings `fa`; none with `--per-frame`, which
    /// no other frame moves.
    pub fn reference(&self, i: usize, a: &ConvertArgs, fa: &ConvertArgs) -> Option<Reference> {
        let exposed = a.exposure.0.is_none() || fa.exposure.0.is_none();
        (!a.per_frame).then(|| Reference::new(self.keys[i], self.of_roll(i), (!exposed).then_some(self.analysis.exposure)))
    }

    /// Where the picture of a frame lies in its scan (`--crop auto`).
    pub fn picture(&self, m: &Measured) -> Option<plenka_filmscan::frames::Rect> {
        m.borders.map(|b| b.place(self.size))
    }
}

/// The analysis `f` is rendered with: `an`, with the frame's own exposure
/// and black and white points when it sets some (its contrasts stay the
/// roll's, as with `--adapt`); a white point set with the automatic
/// exposure makes it 0, as for the roll.
pub fn frame_analysis<'a>(an: &'a plenka_filmscan::negative::Analysis, f: &RollFrame) -> std::borrow::Cow<'a, plenka_filmscan::negative::Analysis> {
    f.args.as_ref().map_or(std::borrow::Cow::Borrowed(an), |fa| own_analysis(an, fa))
}

/// [`frame_analysis`] of a frame that has the settings `fa` of its own.
pub fn own_analysis<'a>(an: &'a plenka_filmscan::negative::Analysis, fa: &ConvertArgs) -> std::borrow::Cow<'a, plenka_filmscan::negative::Analysis> {
    let points = !an.positive && (fa.black_point.0.is_some() || fa.white_point.0.is_some());
    // The roll's is in `an` already, with the frame's part.
    let given = fa.exposure.0.filter(|_| !fa.exposure_of_roll);
    if given.is_none() && !points {
        return std::borrow::Cow::Borrowed(an);
    }
    let mut own = an.clone();
    if points {
        let p = bw_params(fa);
        plenka_filmscan::negative::set_ends(&mut own.ends, &p);
        if fa.white_point.0.is_some() {
            own.exposure = fa.exposure.0.unwrap_or(0.0);
        }
    }
    if let Some(x) = given {
        own.exposure = x;
    }
    std::borrow::Cow::Owned(own)
}

/// How many of the frames whose scans are `inputs` to measure at once, at
/// most `limit`: a frame takes about ten times its scan's size while it is
/// measured (2 GB for a 4x5 sheet in gray at 2800 dpi), within three
/// quarters of the memory free now (6 GiB where it cannot be read), so
/// large scans go fewer at a time.
pub fn frames_at_once<'a>(inputs: impl IntoIterator<Item = &'a Path>, limit: usize) -> usize {
    // Once read: a compressed scan's file says little of it.
    let size = |p: &Path| {
        let file = std::fs::metadata(p).ok()?.len();
        Some(crate::tiff::pixel_bytes(p).map_or(file, |n| n.max(file)))
    };
    let largest = inputs.into_iter().filter_map(size).max().unwrap_or(0);
    let memory = crate::perf::available_mb().map_or(6 << 30, |mb| (mb << 20) / 4 * 3);
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    limit.min(cores).min((memory / largest.saturating_mul(10).max(1)) as usize).max(1)
}

/// The analyses an [`AnalysisCache`] keeps: the roll's, and those of the
/// frames that make a point of the roll's automatic again (black, white or
/// both).
const ANALYSES_KEPT: usize = 4;

/// The slow part of [`analyse_roll`], kept between calls on the same
/// measurements: the frames' samples merged, and their analysis for the
/// settings it depends on (a roll of 18 frames takes about 2 s). Use one
/// cache per set of measurements: a new one when a frame is measured again
/// or added.
#[derive(Default)]
pub struct AnalysisCache {
    /// The samples of the frames that count, and which these are.
    merged: std::sync::Mutex<Option<(Vec<bool>, std::sync::Arc<plenka_filmscan::negative::Collector>)>>,
    /// Frames not scanned yet, as the holder's preview shows them.
    foreseen: Vec<std::sync::Arc<Measured>>,
    /// The latest first, at most [`ANALYSES_KEPT`].
    analyses: std::sync::Mutex<Vec<(AnalysisKey, plenka_filmscan::negative::Analysis)>>,
    /// Each frame's own exposure (`--frame-exposure`) on such an analysis,
    /// adapted by as much (`--adapt`); kept as they are.
    metered: std::sync::Mutex<Vec<Metered>>,
}

type Metered = ((AnalysisKey, f32), std::sync::Arc<Vec<f32>>);

/// What the roll's analysis depends on besides its samples (its exposure,
/// when given, only replaces the automatic one).
#[derive(Clone, PartialEq)]
struct AnalysisKey {
    film_gamma: f32,
    black_clip: f64,
    white_clip: f64,
    neutral_mids: f32,
    restore: f32,
    slide_color: f32,
    base: Option<Vec<f32>>,
    film: RollFilm,
    black_point: Option<Vec<f32>>,
    white_point: Option<Vec<f32>>,
    counted: Vec<bool>,
}

impl AnalysisKey {
    fn of(counted: &[bool], a: &ConvertArgs) -> AnalysisKey {
        let base = a.base.as_ref().map(|b| b.0.clone());
        AnalysisKey { film_gamma: a.film_gamma, black_clip: a.black_clip, white_clip: a.white_clip, neutral_mids: a.neutral_mids, restore: a.restore, slide_color: a.slide_color, base, film: a.film, black_point: a.black_point.0.clone(), white_point: a.white_point.0.clone(), counted: counted.to_vec() }
    }
}

/// Which `frames` count in the roll's analysis: all but those left out of it
/// (`uncounted`), or every one when none would.
fn counted(frames: &[RollFrame]) -> Vec<bool> {
    let counted: Vec<bool> = frames.iter().map(|f| f.args.as_ref().is_none_or(|a| !a.uncounted)).collect();
    if counted.contains(&true) { counted } else { vec![true; frames.len()] }
}

impl AnalysisCache {
    /// A cache of analyses where frames not scanned yet count too, as the
    /// holder's preview shows them ([`super::measure_preview`]), each as much
    /// as a scan, for the tone, the orientation and the pictures' size. For the screen while a batch is scanned.
    pub fn with(foreseen: Vec<std::sync::Arc<Measured>>) -> AnalysisCache {
        AnalysisCache { foreseen, ..Default::default() }
    }

    /// The samples of the `measured` frames that are `counted`, then of those
    /// foreseen.
    fn samples(&self, measured: &[&Measured], counted: &[bool]) -> std::sync::Arc<plenka_filmscan::negative::Collector> {
        let mut merged = self.merged.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((of, col)) = &*merged
            && of == counted
        {
            return col.clone();
        }
        let mut those = measured.iter().zip(counted).filter(|(_, c)| **c).map(|(m, _)| m);
        let mut col = those.next().expect("a frame counts").samples.clone();
        those.for_each(|m| col.merge(&m.samples));
        let each = measured.iter().map(|m| m.samples.len()).max().unwrap_or(0);
        let channels = col.channels();
        for m in self.foreseen.iter().filter(|m| m.samples.channels() == channels) {
            col.merge(&m.samples.repeated(each));
        }
        let col = std::sync::Arc::new(col);
        *merged = Some((counted.to_vec(), col.clone()));
        col
    }

    /// The analysis of the roll's samples (`measured`, the same each
    /// call) with the settings `a`.
    fn analysis(&self, measured: &[&Measured], counted: &[bool], a: &ConvertArgs) -> plenka_filmscan::negative::Analysis {
        let col = self.samples(measured, counted);
        let key = AnalysisKey::of(counted, a);
        let mut kept = self.analyses.lock().unwrap_or_else(|e| e.into_inner());
        let mut an = match kept.iter().position(|(k, _)| *k == key) {
            Some(at) => {
                kept[..=at].rotate_right(1);
                kept[0].1.clone()
            }
            None => {
                // With the automatic exposure: a given one replaces it below.
                let mut params = bw_params(a);
                params.tone.exposure = None;
                let an = col.analyze(&params, key.base.as_deref());
                kept.insert(0, (key, an.clone()));
                kept.truncate(ANALYSES_KEPT);
                an
            }
        };
        if let Some(x) = a.exposure.0 {
            an.exposure = x;
        }
        an
    }

    /// Each of the `measured` frames' own automatic exposure, rendered as
    /// `each` says: the analysis with the settings `a`, adapted.
    fn metered(&self, measured: &[&Measured], counted: &[bool], a: &ConvertArgs, each: &[plenka_filmscan::negative::Analysis]) -> std::sync::Arc<Vec<f32>> {
        let key = (AnalysisKey::of(counted, a), a.adapt);
        let mut kept = self.metered.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = kept.iter().position(|(k, _)| *k == key) {
            kept[..=at].rotate_right(1);
        } else {
            let params = bw_params(a);
            let stops = measured.iter().zip(each).map(|(m, an)| m.samples.exposure_on(an, &params)).collect();
            kept.insert(0, (key, std::sync::Arc::new(stops)));
            kept.truncate(ANALYSES_KEPT);
        }
        kept[0].1.clone()
    }

    /// Each frame's analysis around `an`, the roll's with the settings `a`:
    /// its points (`--adapt`), its exposure (`--frame-exposure`); none when
    /// all have the roll's.
    fn around(&self, measured: &[&Measured], counted: &[bool], a: &ConvertArgs, an: &plenka_filmscan::negative::Analysis) -> Option<Vec<plenka_filmscan::negative::Analysis>> {
        // A white point set by hand is white: no exposure moves it.
        let expose = a.frame_exposure > 0.0 && (an.positive || a.white_point.0.is_none());
        // Restored slides get their own curves each, even without --adapt.
        let adapt = a.adapt > 0.0 || (an.positive && an.curves.is_some());
        if !(expose || adapt) {
            return None;
        }
        let mut each = if adapt {
            // One left out of the analysis has the roll's.
            let mut own = self.samples(measured, counted).adapt(an, &bw_params(a), a.adapt).into_iter();
            counted.iter().map(|&c| if c { own.next().expect("one for each frame counted") } else { an.clone() }).collect()
        } else {
            vec![an.clone(); measured.len()]
        };
        if expose {
            // From the automatic one: an exposure given for the roll moves
            // every frame by as much.
            let auto = ConvertArgs { exposure: crate::settings::ExposureArg(None), ..a.clone() };
            let roll = self.analysis(measured, counted, &auto).exposure;
            let own = self.metered(measured, counted, a, &each);
            each.iter_mut().zip(&*own).for_each(|(e, own)| e.exposure += a.frame_exposure * (own - roll));
        }
        Some(each)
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
    let measured: Vec<&Measured> = measured.iter().map(|m| m.borrow()).collect();
    if measured.is_empty() {
        bail!("nothing to convert");
    }
    let counted = counted(frames);
    let analysis = perf::timed("analysis", 0, || cache.analysis(&measured, &counted, a));
    let keys: Vec<u32> = frames.iter().map(|f| frame_key(a, f)).collect();
    r.line("Roll:".to_string());
    report_analysis(&analysis, a, r);
    // One camera gate: the frames' pictures have one size, which places
    // the edges a frame could not find.
    let sides: Vec<plenka_filmscan::orient::Sides> = measured.iter().map(|m| m.sides).collect();
    let found: Vec<_> = measured.iter().filter_map(|m| m.borders).collect();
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
        return Ok(RollAnalysis { analysis, adapted: Some(alone), automatic: Default::default(), size: format_size(&found, a), rotations, held: Default::default(), keys });
    }
    // Those to come say, with the frames scanned, which side is up and how
    // large the pictures are: a few frames alone are often wrong.
    let ahead = cache.foreseen.iter();
    let sides: Vec<_> = sides.into_iter().chain(ahead.clone().map(|m| m.sides)).collect();
    let found: Vec<_> = found.into_iter().chain(ahead.filter_map(|m| m.borders)).collect();
    let size = picture_size(&found, a);
    if let (Some(w), Some(h)) = size {
        r.line(format!("  picture {w:.1} x {h:.1} mm"));
    }
    let rotations = rotations(a, &sides, frames, 0, r);
    let adapted = cache.around(&measured, &counted, a, &analysis);
    let mut automatic = std::collections::BTreeMap::new();
    for (i, f) in frames.iter().enumerate() {
        let Some(ra) = f.args.as_ref().and_then(|fa| automatic_again(a, fa)) else { continue };
        let an = cache.analysis(&measured, &counted, &ra);
        let own = cache.around(&measured, &counted, &ra, &an).map(|mut each| each.swap_remove(i));
        automatic.insert(i, own.unwrap_or(an));
    }
    let mut roll = RollAnalysis { analysis, adapted, automatic, size, rotations, held: Default::default(), keys };
    roll.held = frames.iter().enumerate().filter_map(|(i, f)| Some((i, held(f, roll.keys[i], &roll.analysis, r)?))).collect();
    Ok(roll)
}

/// [`key_of`] the settings the roll's analysis has for `f`: the roll's `a`,
/// without the points the frame makes automatic again.
pub(super) fn frame_key(a: &ConvertArgs, f: &RollFrame) -> u32 {
    let own = f.args.as_ref().and_then(|fa| automatic_again(a, fa));
    key_of(own.as_ref().unwrap_or(a))
}

/// The analysis `f` keeps, in place of `roll`, the roll's; none without one,
/// or when it was made with other settings than those of `key` (reported).
pub(super) fn held(f: &RollFrame, key: u32, roll: &plenka_filmscan::negative::Analysis, r: &dyn Report) -> Option<plenka_filmscan::negative::Analysis> {
    let kept = f.args.as_ref()?.reference.as_ref()?;
    let held = kept.analysis(roll).filter(|_| kept.key == key);
    let n = frame_number(&f.input, 0);
    r.line(match held {
        Some(_) => format!("  frame {n}: on the analysis it was set on"),
        None => format!("  frame {n}: the roll's analysis is made otherwise than when it was set: it follows the roll"),
    });
    held
}

/// The roll's settings `a` without the exposure and the points a frame's
/// own `fa` make automatic again; none when it makes none so.
fn automatic_again(a: &ConvertArgs, fa: &ConvertArgs) -> Option<ConvertArgs> {
    let exposure = a.exposure.0.is_some() && fa.exposure.0.is_none();
    let black = a.black_point.0.is_some() && fa.black_point.0.is_none();
    let white = a.white_point.0.is_some() && fa.white_point.0.is_none();
    if !(exposure || black || white) {
        return None;
    }
    let mut ra = a.clone();
    if exposure {
        ra.exposure.0 = None;
    }
    if black {
        ra.black_point.0 = None;
    }
    if white {
        ra.white_point.0 = None;
    }
    Some(ra)
}

/// The picture size (width, height in mm) of the frames of a roll: as
/// measured on them, else from `--frame-size`: the width is across the film,
/// or along it where the scans have the shape of frames on a strip across the
/// holder. Sheets can lie either way.
pub(super) fn picture_size(found: &[plenka_filmscan::crop::Borders], a: &ConvertArgs) -> (Option<f64>, Option<f64>) {
    let ((w, h), format) = (plenka_filmscan::crop::picture_size(found), format_size(found, a));
    (w.or(format.0), h.or(format.1))
}

/// The picture size of `--frame-size` alone, the way the scans of `found` lie.
pub(super) fn format_size(found: &[plenka_filmscan::crop::Borders], a: &ConvertArgs) -> (Option<f64>, Option<f64>) {
    match a.frame_size {
        Some(f) if !f.sheet && lies_across(found, f) => (Some(f.along_mm), Some(f.across_mm)),
        Some(f) if !f.sheet => (Some(f.across_mm), Some(f.along_mm)),
        _ => (None, None),
    }
}

/// Whether most scans fit the format `f` better with its length across them.
fn lies_across(found: &[plenka_filmscan::crop::Borders], f: plenka_filmscan::frames::FrameSize) -> bool {
    let across = |b: &&plenka_filmscan::crop::Borders| {
        let (w, h) = (b.width as f64 * 25.4 / b.dpi, b.height as f64 * 25.4 / b.dpi);
        (w - f.along_mm).abs() + (h - f.across_mm).abs() < (w - f.across_mm).abs() + (h - f.along_mm).abs()
    };
    2 * found.iter().filter(across).count() > found.len()
}

/// What each side of `frame` shows, for `--rotate auto`.
pub(super) fn side_cues(frame: &Loaded, a: &ConvertArgs) -> plenka_filmscan::orient::Sides {
    let sides = plenka_filmscan::orient::side_cues(&refs(&frame.planes), frame.img.width as usize, frame.img.height as usize);
    if a.film == RollFilm::Slide { sides.of_slide() } else { sides }
}

/// The rotation of each frame whose sides are in `sides`, the first being
/// `frames[first]`: `--rotate`'s angles, and for `auto` the roll's
/// orientation (reported). The sides past the last of `frames` are those of
/// frames foreseen: they have a vote, no rotation.
pub(super) fn rotations(a: &ConvertArgs, sides: &[plenka_filmscan::orient::Sides], frames: &[RollFrame], first: usize, r: &dyn Report) -> Vec<u16> {
    let o = plenka_filmscan::orient::orient(sides, a.mirror);
    let count = sides.len().min(frames.len() - first);
    let number = |i: usize| frame_number(&frames[first + i].input, first + i);
    let rotation = |i: usize| frames[first + i].args.as_ref().unwrap_or(a).rotation(first + i, number(i));
    let auto: Vec<usize> = (0..count).filter(|&i| rotation(i) == Rotate::Auto).collect();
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
    (0..count)
        .map(|i| match rotation(i) {
            Rotate::Angle(r) => r,
            Rotate::Auto => o.frames[i].rotation(),
        })
        .collect()
}

fn side_name(s: plenka_filmscan::orient::Side) -> &'static str {
    use plenka_filmscan::orient::Side;
    match s {
        Side::Left => "left side",
        Side::Right => "right side",
        Side::Top => "top",
        Side::Bottom => "bottom",
    }
}
