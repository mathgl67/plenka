// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A frame rendered in memory, and its files written.

use super::{check, run_color_dust, run_dust, Dirt, Loaded, Output};
use crate::contact;
use crate::imageops::{mirror_plane, rotate_plane};
use crate::perf;
use crate::output::{write_linear_dng, write_planes, Encoding, Planes};
use crate::progress::{engine_of, stop_of, unless_stopped, Event, Report, Stop, Stopped};
use crate::settings::{ColorSpaceArg, ConvertArgs, CropArg, OutFormat, RollFilm};
use crate::signatures::{in_band, Signature, Signing};
use anyhow::{bail, Context, Result};
use plenka_filmscan::color::{Matrix, Space};
use plenka_filmscan::curve::Curve;
use plenka_filmscan::negative::{Analysis, Tone};
use plenka_filmscan::tone::ClarityMap;
use plenka_filmscan::filter::Strength;
use plenka_filmscan::frames::Rect;
use plenka_filmscan::zone::{strengths, strongest, Fit, Laid, Place, Zone};
use rayon::prelude::*;
use std::borrow::Cow;
use std::time::Instant;

pub fn bw_params(a: &ConvertArgs) -> plenka_filmscan::negative::BwParams {
    plenka_filmscan::negative::BwParams {
        film_gamma: a.film_gamma,
        black_clip: a.black_clip / 100.0,
        white_clip: a.white_clip / 100.0,
        neutral_mids: a.neutral_mids,
        restore: a.restore,
        black_point: a.black_point.0.clone(),
        white_point: a.white_point.0.clone(),
        positive: a.film == RollFilm::Slide,
        slide_color: a.slide_color,
        tone: plenka_filmscan::negative::Tone { exposure: a.exposure.0, shoulder: a.shoulder, balance: a.balance.unwrap_or([0.0; 3]), shadows: a.balance_shadows.unwrap_or([0.0; 3]), highlights: a.balance_highlights.unwrap_or([0.0; 3]), ..Default::default() },
        ..Default::default()
    }
}

pub fn report_analysis(an: &Analysis, a: &ConvertArgs, r: &dyn Report) {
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
    if let Some(k) = &an.curves {
        let shift = |c: usize| k[c].iter().map(|(x, y)| (y - x).abs()).fold(0.0, f32::max);
        let named = |c: usize| ["R", "G", "B"][c];
        let reference = k.iter().position(|c| c.is_empty()).unwrap_or(1);
        let others: Vec<String> = (0..3).filter(|&c| c != reference).map(|c| format!("{} {:.2}", named(c), shift(c))).collect();
        r.line(format!(
            "  faded colors restored ({}): reference {}, curves move {} density at most, saturation {:+.2}",
            a.restore,
            named(reference),
            others.join(", "),
            an.saturation
        ));
    }
    if !an.positive {
        let set = |p: &crate::settings::PointArg, name: &str| p.0.as_ref().map(|_| name.to_string());
        let points: Vec<String> = [set(&a.black_point, "black"), set(&a.white_point, "white")].into_iter().flatten().collect();
        if !points.is_empty() {
            r.line(format!("  {} point set by hand", points.join(" and ")));
        }
    }
    let how = if a.exposure.0.is_none() { "auto" } else { "set" };
    let knee = if a.shoulder >= 1.0 { "no shoulder".to_string() } else { format!("shoulder at {}", a.shoulder) };
    r.line(format!("  exposure {:+.2} stops ({how}), {knee}", an.exposure));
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

    pub(super) fn of(outputs: &[&Output]) -> Need {
        Need { display: outputs.iter().any(|o| o.format != OutFormat::Dng), linear: outputs.iter().any(|o| o.format == OutFormat::Dng) }
    }
}

/// The outputs by the color space they are rendered in, in their order; a
/// DNG (linear, its own colors) goes with the first, unless it is of a
/// frame `retouched`: it is then rendered alone, last, from the frame before.
pub(super) fn by_space(outputs: &[Output], retouched: bool) -> Vec<(ColorSpaceArg, Vec<&Output>)> {
    let mut groups: Vec<(ColorSpaceArg, Vec<&Output>)> = Vec::new();
    for o in outputs.iter().filter(|o| o.format != OutFormat::Dng) {
        match groups.iter_mut().find(|g| g.0 == o.space) {
            Some(g) => g.1.push(o),
            None => groups.push((o.space, vec![o])),
        }
    }
    let dng: Vec<&Output> = outputs.iter().filter(|o| o.format == OutFormat::Dng).collect();
    if !dng.is_empty() {
        match groups.first_mut().filter(|_| !retouched) {
            Some(g) => g.1.extend(dng),
            None => groups.push((ColorSpaceArg::Srgb, dng)),
        }
    }
    groups
}

/// What `--frame-exposure` and `--adapt` changed for a frame.
pub(super) fn report_adapted(roll: &Analysis, frame: &Analysis, r: &dyn Report) {
    if frame.positive {
        // Slides have no end points; restored, each its own curves.
        let own = if frame.curves.is_some() { format!(", its own faded colors restored (saturation {:+.2})", frame.saturation) } else { String::new() };
        r.line(format!("  adapted: exposure {:+.2} stops{own}", frame.exposure - roll.exposure));
        return;
    }
    if frame.ends == roll.ends {
        r.line(format!("  adapted: exposure {:+.2} stops", frame.exposure - roll.exposure));
        return;
    }
    let mean = |a: &Analysis, f: fn(&(f32, f32)) -> f32| a.ends.iter().map(f).sum::<f32>() / a.ends.len() as f32;
    r.line(format!(
        "  adapted: exposure {:+.2} stops, black {:+.3}, white {:+.3} density",
        frame.exposure - roll.exposure,
        mean(frame, |e| e.0) - mean(roll, |e| e.0),
        mean(frame, |e| e.1) - mean(roll, |e| e.1)
    ));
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
    pub space: Space,
    /// The exposure rendered (stops), for the DNG.
    pub exposure: f32,
    /// The dust `--dust` removed.
    pub dirt: Option<Dirt>,
    /// The frame for the contact sheet (`--contact`), as on the film.
    pub tile: Option<contact::Tile>,
}

/// How a frame is rendered.
#[derive(Clone, Copy)]
pub struct Rendering<'a> {
    /// The roll's analysis, or the frame's own.
    pub an: &'a Analysis,
    /// Clockwise, after the mirroring (`a.mirror`).
    pub rotation: u16,
    pub need: Need,
    /// The frame's settings.
    pub a: &'a ConvertArgs,
    /// Its number on the roll.
    pub number: u32,
}

/// Render a loaded frame.
pub fn render(frame: Loaded, how: &Rendering, r: &dyn Report) -> Result<Rendered> {
    // A cache that holds nothing.
    render_cached(frame, (&mut StageCache::new(0), 0), how, r)
}

/// A key of what a stage's output depends on.
fn key_of(parts: &[&dyn std::fmt::Debug]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in parts {
        format!("{p:?}").hash(&mut h);
    }
    h.finish()
}

/// A step's output kept: its key, its planes, the dust it removed.
type Step = (u64, std::sync::Arc<Vec<Vec<f32>>>, Option<Dirt>);

/// The outputs of a frame's render steps, kept for its next render: one
/// render after another of the same frame (a setting moved in the frame
/// view) starts from the last step whose settings did not change. Each
/// step's output has a key, the hash of all it depends on (the frame's
/// source, then the settings and analysis it reads), so that a render from
/// the cache gives the bytes a render from the start would.
///
/// The steps kept: the deblurred scan, the scene after local tone and
/// clarity, the positive encoded (dust removed), the positive after the
/// grain reduction. Within `budget` bytes; a step that does not fit is not
/// kept.
pub struct StageCache {
    budget: usize,
    steps: [Option<Step>; 4],
    /// The whole frame's grain profile, for the parts ([`render_parts`]),
    /// under the grain step's key.
    profile: Option<(u64, plenka_filmscan::grain::Profile)>,
    /// The texture the masks' clarity acts on, under the scene's key: a
    /// mask moved does not search it again.
    texture: Option<(u64, Option<std::sync::Arc<ClarityMap>>)>,
    /// The weights of the masks that follow the edges, each under the key
    /// of the frame and the mask's area; those of the latest render.
    fits: Vec<(u64, std::sync::Arc<Fit>)>,
    /// The steps taken from the cache, the latest render's: the deepest.
    pub resumed: Option<usize>,
}

/// The steps of [`StageCache`].
pub const DEBLURRED: usize = 0;
pub const LOCAL: usize = 1;
pub const ENCODED: usize = 2;
pub const GRAINED: usize = 3;

impl StageCache {
    /// A cache of `budget` bytes.
    pub fn new(budget: usize) -> StageCache {
        StageCache { budget, steps: Default::default(), profile: None, texture: None, fits: Vec::new(), resumed: None }
    }

    /// The bytes kept.
    pub fn bytes(&self) -> usize {
        self.steps.iter().flatten().map(|(_, p, _)| p.iter().map(|v| v.len() * 4).sum::<usize>()).sum()
    }

    /// Step `step`'s output, if kept for `key`.
    fn get(&mut self, step: usize, key: u64) -> Option<(Vec<Vec<f32>>, Option<Dirt>)> {
        let found = self.steps[step].as_ref().filter(|s| s.0 == key).map(|(_, p, d)| (p.to_vec(), *d));
        if found.is_some() {
            self.resumed = Some(step);
        }
        found
    }

    /// Step `step`'s output, if kept for `key`, shared.
    fn peek(&mut self, step: usize, key: u64) -> Option<std::sync::Arc<Vec<Vec<f32>>>> {
        let found = self.steps[step].as_ref().filter(|s| s.0 == key).map(|(_, p, _)| p.clone());
        if found.is_some() {
            self.resumed = Some(step);
        }
        found
    }

    /// The grain profile kept for `key`, else made by `make` and kept.
    fn profile(&mut self, key: u64, make: impl FnOnce() -> plenka_filmscan::grain::Profile) -> plenka_filmscan::grain::Profile {
        match self.profile {
            Some((k, p)) if k == key => p,
            _ => {
                let p = make();
                self.profile = Some((key, p));
                p
            }
        }
    }

    /// The texture kept for `key`, else made by `make` and kept.
    fn texture(&mut self, key: u64, make: impl FnOnce() -> Result<Option<ClarityMap>>) -> Result<Option<std::sync::Arc<ClarityMap>>> {
        if let Some((k, map)) = &self.texture
            && *k == key
        {
            return Ok(map.clone());
        }
        let map = make()?.map(std::sync::Arc::new);
        self.texture = Some((key, map.clone()));
        Ok(map)
    }

    /// Keep `planes` as step `step`'s output for `key`, the later steps'
    /// dropped (they followed another), if it fits.
    fn put(&mut self, step: usize, key: u64, planes: &[Vec<f32>], dirt: Option<Dirt>) {
        if self.steps[step].as_ref().is_some_and(|s| s.0 == key) {
            return;
        }
        for later in &mut self.steps[step..] {
            *later = None;
        }
        let size: usize = planes.iter().map(|v| v.len() * 4).sum();
        if self.bytes() + size <= self.budget {
            self.steps[step] = Some((key, std::sync::Arc::new(planes.to_vec()), dirt));
        }
    }
}

/// [`render`], with the steps already done for `source` (the frame's scan,
/// its measurement, its size and crop) taken from the cache, and those done
/// kept there. `frame`'s planes are only read when the first step is not
/// kept, or for a mask that follows the edges, not kept either. Not for a DNG (`need.linear`): that render goes from the start.
pub fn render_cached(frame: Loaded, (cache, source): (&mut StageCache, u64), how: &Rendering, r: &dyn Report) -> Result<Rendered> {
    let mut none = StageCache::new(0);
    let cache = if how.need.linear { &mut none } else { cache };
    cache.resumed = None;
    let mut steps = Steps::new(&frame, source, how, r);
    steps.fit(&frame.planes, source, cache)?;
    let Positive { mut planes, linear, dirt } = steps.grained(frame.planes, cache)?;
    let Steps { w, h, dpi, space, a, .. } = steps;
    let display = steps.display();
    if display {
        check(r)?;
        steps.sharpen(&mut planes, Rect { x: 0, y: 0, width: w, height: h })?;
        steps.toned(&mut planes);
    }
    check(r)?;
    // The contact sheet shows the frame as on the film: before rotation.
    // The sheet's images are sRGB.
    let tile = (a.contact.is_some() || a.contact_sheet).then(|| contact::tile(&plenka_filmscan::color::to_srgb(&planes, space), w, h, dpi, a.mirror, how.number, a.crop == CropArg::None && a.picture.is_none()));
    let (width, height) = if how.rotation % 180 == 90 { (h, w) } else { (w, h) };
    let orient = |planes| turned(planes, w, h, a.mirror, how.rotation);
    Ok(Rendered { planes: display.then(|| orient(planes)), linear: linear.map(orient), width, height, dpi, space, exposure: how.an.exposure, dirt, tile })
}

/// [`render`] of the linear values alone, a DNG's: no positive made, so no
/// contact sheet's image nor dust measured.
pub(super) fn render_raw(frame: Loaded, how: &Rendering, r: &dyn Report) -> Result<Rendered> {
    let steps = Steps::new(&frame, 0, how, r);
    let (w, h, a) = (steps.w, steps.h, steps.a);
    let planes = steps.deblurred(frame.planes, &mut StageCache::new(0))?;
    check(r)?;
    let linear = steps.linear(&planes);
    let linear = turned(linear, w, h, a.mirror, how.rotation);
    steps.note_specks();
    let (width, height) = if how.rotation % 180 == 90 { (h, w) } else { (w, h) };
    Ok(Rendered { planes: None, linear: Some(linear), width, height, dpi: steps.dpi, space: steps.space, exposure: how.an.exposure, dirt: None, tile: None })
}

/// Planes mirrored, then turned clockwise.
fn turned(planes: Vec<Vec<f32>>, w: usize, h: usize, mirror: bool, rotation: u16) -> Vec<Vec<f32>> {
    let _t = perf::stage("orient", w * h);
    planes.into_par_iter().map(|d| rotate_plane(w, h, mirror_plane(w, d, mirror), rotation).2).collect()
}

/// A frame on its way through the steps, not turned yet.
struct Positive {
    /// The encoded positive.
    planes: Vec<Vec<f32>>,
    /// For a DNG: its scene-linear values.
    linear: Option<Vec<Vec<f32>>>,
    /// The dust removed.
    dirt: Option<Dirt>,
}

/// A mask on its way through the steps.
struct Mask {
    zone: Zone,
    /// Its weights, when the scan makes them ([`Steps::fit`]).
    fit: Option<std::sync::Arc<Fit>>,
}

fn laid(masks: &[Mask]) -> Vec<Laid<'_>> {
    masks.iter().map(|m| Laid { zone: &m.zone, fit: m.fit.as_deref() }).collect()
}

/// The steps of one frame's render (those of [`StageCache`]), each from the
/// one before, unless the cache has it: what they read, worked out once.
struct Steps<'a> {
    w: usize,
    h: usize,
    dpi: u32,
    /// The scan's: 1 or 3.
    channels: usize,
    an: &'a Analysis,
    a: &'a ConvertArgs,
    need: Need,
    tone: Tone,
    black: [f32; 3],
    space: Space,
    /// A color space wider than sRGB.
    wide: bool,
    /// The settings' and the restoration's.
    saturation: f32,
    /// Saturation or vibrance act, a mask's included.
    colors: bool,
    curve: Option<&'a Curve>,
    /// A slide's scanner colors to linear sRGB (`--slide-color`).
    matrix: Option<Matrix>,
    /// The masks that change this frame's tone, those that change its grain
    /// or sharpening, and where its pixels are for them.
    zones: Vec<Mask>,
    details: Vec<Mask>,
    place: Place,
    film: f64,
    /// Specks are removed.
    dust: bool,
    /// Each step's key: the one before, and what the step reads.
    keys: [u64; 4],
    r: &'a dyn Report,
}

impl<'a> Steps<'a> {
    fn new(frame: &Loaded, source: u64, how: &Rendering<'a>, r: &'a dyn Report) -> Steps<'a> {
        let Rendering { an, need, a, .. } = *how;
        let channels = frame.planes.len();
        let space = a.color_space.space();
        // The restoration of faded colors adds its own saturation.
        let saturation = (a.saturation + an.saturation).clamp(-1.0, 1.0);
        let masks = |part: fn(&Zone) -> Zone| -> Vec<Mask> { a.zone.iter().map(part).filter(|z| z.acts(channels == 3)).map(|zone| Mask { zone, fit: None }).collect() };
        let (zones, details) = (masks(Zone::tone), masks(Zone::detail));
        let tone = bw_params(a).tone;
        let matrix = frame.colors.filter(|_| channels == 3 && a.film == RollFilm::Slide && a.slide_color > 0.0);
        let matrix = matrix.map(|m| plenka_filmscan::color::partial(&m, a.slide_color, tone.balance.map(|b| 2f32.powf(b))));
        let mut steps = Steps {
            w: frame.img.width as usize,
            h: frame.img.height as usize,
            dpi: frame.img.resolution,
            channels,
            an,
            a,
            need,
            tone,
            black: a.black.unwrap_or([0.0; 3]),
            space,
            wide: channels == 3 && space != Space::Srgb,
            saturation,
            colors: channels == 3 && (saturation != 0.0 || a.vibrance != 0.0 || zones.iter().any(|m| m.zone.saturation != 0.0)),
            curve: a.curve.as_ref().filter(|c| !c.is_identity()),
            matrix,
            zones,
            details,
            place: frame.place,
            film: frame.film,
            // Color: where no infrared pass cleaned the scan.
            dust: a.dust && if channels == 1 { a.film == RollFilm::Negative } else { !frame.cleaned },
            keys: [0; 4],
            r,
        };
        steps.keys = steps.keys(source);
        steps
    }

    /// The keys of the steps, for the frame's `source`: a setting that a step
    /// comes to read goes in its key. Every setting is named, so that a new
    /// one does not compile until it has its place.
    #[rustfmt::skip]
    fn keys(&self, source: u64) -> [u64; 4] {
        let ConvertArgs {
            deblur, local, highlights, shadows, clarity, color_space, contrast, vibrance, preserve_hue, vignette, vignette_size, dust_args, grain, color_noise,
            // Worked out in `new`: the tone, the black, the masks, the dust,
            // the curve, the saturation and the slide's colors are in the keys
            // by their fields.
            shoulder: _, balance: _, balance_shadows: _, balance_highlights: _, black: _, zone: _, dust: _, film: _, curve: _, saturation: _, slide_color: _,
            // In the analysis, which is in a key.
            base: _, film_gamma: _, black_clip: _, white_clip: _, black_point: _, white_point: _, exposure: _, exposure_of_roll: _, neutral_mids: _, restore: _, frame_exposure: _, adapt: _, per_frame: _, uncounted: _, reference: _,
            // In the frame loaded: its source, and its size.
            crop: _, picture: _, ratio: _, angle: _, perspective: _, stretch: _, deskew: _, frame_size: _, reject: _, ice_width: _, ice_threshold: _, retouch: _,
            // After the last step kept.
            sharpen: _, sharpen_radius: _, sharpen_threshold: _, toning: _, mirror: _, rotate: _,
            // Of the files, not of the picture.
            output_depth: _, compression: _, format: _, resize: _, extra: _, border: _, border_on: _, name: _, export: _, signature: _, signature_on: _, jpeg_quality: _,
            contact: _, contact_sheet: _, roll: _, settings: _, contact_row: _, contact_turn: _, contact_orientation: _, dust_warn: _, dust_warn_specks: _,
        } = self.a;
        let crate::settings::DustArgs { dust_size, dust_strength, dust_uniformity } = dust_args;
        let deblurred = key_of(&[&source, &self.w, &self.h, &self.dpi, &self.channels, deblur]);
        let scene = key_of(&[&deblurred, self.an, &self.tone, &self.black, &self.matrix, local, highlights, shadows, clarity]);
        let encoded = key_of(&[
            &scene,
            color_space,
            contrast,
            &self.saturation,
            vibrance,
            preserve_hue,
            &self.curve,
            vignette,
            vignette_size,
            &self.zones.iter().map(|m| &m.zone).collect::<Vec<_>>(),
            &(!self.zones.is_empty()).then_some(self.place),
            &self.dust,
            dust_size,
            dust_strength,
            dust_uniformity,
        ]);
        // The masks' sharpening is after the last step kept.
        let grains: Vec<(Zone, f32)> = self.details.iter().filter(|m| m.zone.grain != 0.0).map(|m| (m.zone.area(), m.zone.amount * m.zone.grain)).collect();
        let grained = key_of(&[&encoded, grain, color_noise, &grains, &(!grains.is_empty()).then_some(self.place)]);
        [deblurred, scene, encoded, grained]
    }

    /// The weights of the masks that follow the edges or keep to some tones,
    /// from the scan's `planes` unless the cache has them.
    fn fit(&mut self, planes: &[Vec<f32>], source: u64, cache: &mut StageCache) -> Result<()> {
        let (w, h, place, film, r) = (self.w, self.h, self.place, self.film, self.r);
        let mut used = Vec::new();
        // The exposure does not move the tones, nor makes them again.
        let still = Analysis { exposure: 0.0, ..self.an.clone() };
        let (black, tone) = (self.black, still.tone_fn(self.black));
        for m in self.zones.iter_mut().chain(&mut self.details).filter(|m| m.zone.fitted()) {
            let area = m.zone.area();
            let by_tone = area.tones.limits().then_some((&still, black));
            let key = key_of(&[&source, &w, &h, &place, &film, &area, &by_tone]);
            let kept = used.iter().chain(&cache.fits).find(|f: &&(u64, _)| f.0 == key).map(|f| f.1.clone());
            let fit = match kept {
                Some(f) => f,
                None => {
                    check(r)?;
                    let _t = perf::stage("follow", w * h);
                    std::sync::Arc::new(unless_stopped(Fit::until(&area, planes, w, h, &place, film, &tone, stop_of(r)))?)
                }
            };
            used.push((key, fit.clone()));
            m.fit = Some(fit);
        }
        cache.fits = used;
        Ok(())
    }

    /// The strongest grain reduction and sharpening of the frame, its masks'
    /// included: they say what is measured and read around a part.
    fn strongest(&self) -> (f32, f32) {
        let masks = laid(&self.details);
        (strongest(&masks, self.a.grain, |z| z.grain), strongest(&masks, self.a.sharpen, |z| z.sharpen))
    }

    /// `base` with what the masks add to it (`of` each) in the part `r` of
    /// the frame, given to `then`.
    fn with_strength<T>(&self, base: f32, of: fn(&Zone) -> f32, r: Rect, then: impl FnOnce(Strength) -> T) -> T {
        if self.details.iter().all(|m| of(&m.zone) == 0.0) {
            return then(Strength::Even(base));
        }
        let each = perf::timed("zones", r.width * r.height, || strengths(&laid(&self.details), &self.place, r, base, of));
        then(Strength::Each(&each))
    }

    /// The part `at` of the frame, its `planes`, its grain softened by the
    /// whole frame's `profile`.
    fn soften(&self, planes: &mut [Vec<f32>], at: Rect, profile: &plenka_filmscan::grain::Profile) -> Result<()> {
        let stop = stop_of(self.r);
        unless_stopped(self.with_strength(self.a.grain, |z| z.grain, at, |s| plenka_filmscan::grain::reduce_with(planes, at.width, at.height, self.dpi as f64, s, self.a.color_noise, profile, stop)))
    }

    /// The part `at` of the frame, its `planes`, sharpened.
    fn sharpen(&self, planes: &mut [Vec<f32>], at: Rect) -> Result<()> {
        if self.strongest().1 <= 0.0 {
            return Ok(());
        }
        let (a, px) = (self.a, at.width * at.height);
        let _t = perf::stage("sharpen", px).engine(engine_of(self.r, px));
        // A mask may take away more than the frame has: none, then.
        unless_stopped(self.with_strength(a.sharpen, |z| z.sharpen, at, |s| {
            plenka_filmscan::sharpen::unsharp_until(planes, at.width, at.height, self.dpi as f64, s, a.sharpen_radius, a.sharpen_threshold, stop_of(self.r))
        }))
    }

    /// A black and white positive toned, last: R, G, B then.
    fn toned(&self, planes: &mut Vec<Vec<f32>>) {
        let t = &self.a.toning;
        if let ([gray], false) = (&planes[..], t.is_none()) {
            *planes = perf::timed("toning", gray.len(), || t.apply(gray, self.space));
        }
    }

    /// Whether an output or the screen takes the encoded positive.
    fn display(&self) -> bool {
        self.need.display || !self.need.linear
    }

    /// Whether local tone, the highlights, the shadows or clarity act.
    fn local(&self) -> bool {
        let a = self.a;
        a.local > 0.0 || a.highlights != 0.0 || a.shadows != 0.0 || a.clarity > 0.0
    }

    /// Whether the tone is made in steps on scene-linear values: local tone
    /// works on the luminance of all channels at once, a wide color space and
    /// the colors on all three.
    fn by_scene(&self) -> bool {
        let a = self.a;
        self.matrix.is_some() || self.local() || self.wide || self.colors || self.curve.is_some() || a.contrast != 0.0 || a.vignette != 0.0 || !self.zones.is_empty() || (self.channels == 3 && a.preserve_hue > 0.0)
    }

    /// `render` (one of [`Analysis`]') of every plane, with the holder's
    /// black of its channel.
    fn each(&self, planes: &[Vec<f32>], render: impl Fn(&Analysis, usize, &[f32], f32, &Tone) -> Vec<f32> + Sync) -> Vec<Vec<f32>> {
        let (an, tone, black) = (self.an, &self.tone, if self.channels == 3 { self.black } else { [0.0; 3] });
        planes.par_iter().enumerate().map(|(c, p)| render(an, c, p, black[c], tone)).collect()
    }

    /// The scan `planes`, its blur taken out.
    fn deblurred(&self, mut planes: Vec<Vec<f32>>, cache: &mut StageCache) -> Result<Vec<Vec<f32>>> {
        if self.a.deblur <= 0.0 {
            return Ok(planes);
        }
        if let Some((kept, _)) = cache.get(DEBLURRED, self.keys[DEBLURRED]) {
            return Ok(kept);
        }
        check(self.r)?;
        let (w, h, px) = (self.w, self.h, self.w * self.h);
        let t = perf::stage("deblur", px).engine(engine_of(self.r, px));
        unless_stopped(plenka_filmscan::deblur::deblur_until(&mut planes, w, h, self.dpi as f64, self.a.deblur, stop_of(self.r)))?;
        drop(t);
        cache.put(DEBLURRED, self.keys[DEBLURRED], &planes, None);
        Ok(planes)
    }

    /// The scene of the deblurred `planes`, after local tone and clarity.
    fn scene(&self, planes: &[Vec<f32>], cache: &mut StageCache) -> Result<Vec<Vec<f32>>> {
        let mut scene = perf::timed("scene", self.w * self.h, || self.each(planes, Analysis::render_scene));
        if let Some(m) = &self.matrix {
            plenka_filmscan::color::transform(&mut scene, m);
        }
        if self.local() {
            local_tone(&mut scene, self.w, self.h, self.tone.key, self.a, self.r)?;
            cache.put(LOCAL, self.keys[LOCAL], &scene, None);
        }
        Ok(scene)
    }

    /// The linear values of the deblurred `planes`, a DNG's: linear sRGB.
    fn linear(&self, planes: &[Vec<f32>]) -> Vec<Vec<f32>> {
        perf::timed("linear", self.w * self.h, || {
            let mut out = self.each(planes, Analysis::render_linear);
            if let Some(m) = &self.matrix {
                plenka_filmscan::color::transform(&mut out, m);
                plenka_filmscan::color::into_gamut(&mut out, Space::Srgb);
            }
            out
        })
    }

    /// The encoded positive of the scan `planes`, its dust removed.
    fn encoded(&self, planes: Vec<Vec<f32>>, cache: &mut StageCache) -> Result<Positive> {
        if let Some((planes, dirt)) = cache.get(ENCODED, self.keys[ENCODED]) {
            return Ok(Positive { planes, linear: None, dirt });
        }
        let px = self.w * self.h;
        let local = if self.local() { cache.get(LOCAL, self.keys[LOCAL]) } else { None };
        // The scan is not read again after local tone.
        let planes = if local.is_none() { self.deblurred(planes, cache)? } else { planes };
        check(self.r)?;
        let mut out = if self.by_scene() {
            let mut scene = match local {
                Some((scene, _)) => scene,
                None => self.scene(&planes, cache)?,
            };
            self.finish(&mut scene, cache)?;
            scene
        } else {
            perf::timed("tone", px, || self.each(&planes, Analysis::render))
        };
        let linear = self.need.linear.then(|| self.linear(&planes));
        drop(planes);
        let dirt = self.dust.then(|| self.without_dust(&mut out));
        if linear.is_some() {
            self.note_specks();
        }
        cache.put(ENCODED, self.keys[ENCODED], &out, dirt);
        Ok(Positive { planes: out, linear, dirt })
    }

    /// The positive of the scan `planes` after the grain reduction.
    fn grained(&self, planes: Vec<Vec<f32>>, cache: &mut StageCache) -> Result<Positive> {
        if let Some((planes, dirt)) = cache.get(GRAINED, self.keys[GRAINED]) {
            return Ok(Positive { planes, linear: None, dirt });
        }
        let mut p = self.encoded(planes, cache)?;
        if self.display() {
            check(self.r)?;
            let (w, h, px, color) = (self.w, self.h, self.w * self.h, self.a.color_noise);
            let grain = self.strongest().0;
            if grain > 0.0 || color > 0.0 {
                let t = perf::stage("grain", px).engine(engine_of(self.r, px));
                if plenka_filmscan::grain::acts(self.channels, w, h, grain, color) {
                    let profile = plenka_filmscan::grain::profile_of(&p.planes, w, h, grain);
                    check(self.r)?;
                    self.soften(&mut p.planes, Rect { x: 0, y: 0, width: w, height: h }, &profile)?;
                }
                drop(t);
                cache.put(GRAINED, self.keys[GRAINED], &p.planes, p.dirt);
            }
        }
        Ok(p)
    }

    /// The scene made the encoded positive: contrast and colors, the
    /// vignette, the masks, the color space, the shoulder, the point curve, the space's
    /// curve.
    fn finish(&self, scene: &mut [Vec<f32>], cache: &mut StageCache) -> Result<()> {
        let (a, space, wide) = (self.a, self.space, self.wide);
        let (w, h) = (self.w, self.h);
        // The texture of the scene as local tone left it: the settings that
        // follow do not search it again.
        let texture = if self.zones.iter().any(|m| m.zone.clarity != 0.0) {
            cache.texture(self.keys[LOCAL], || {
                let _t = perf::stage("clarity", w * h);
                unless_stopped(plenka_filmscan::tone::clarity_map_until(&scene_luminance(scene), w, h, self.tone.key, stop_of(self.r)))
            })?
        } else {
            None
        };
        let _t = perf::stage("color", w * h);
        plenka_filmscan::tone::contrast_saturation(scene, self.tone.key, a.contrast, self.saturation, a.vibrance);
        if a.vignette != 0.0 {
            perf::timed("vignette", w * h, || plenka_filmscan::tone::vignette(scene, w, h, a.vignette, a.vignette_size));
        }
        if !self.zones.is_empty() {
            check(self.r)?;
            let _t = perf::stage("zones", w * h);
            unless_stopped(plenka_filmscan::zone::apply_until(scene, w, &self.place, &laid(&self.zones), texture.as_deref(), self.tone.key, stop_of(self.r)))?;
        }
        if wide {
            plenka_filmscan::color::transform(scene, &space.from_srgb());
        }
        // Colors more vivid than the space holds keep their hue.
        if self.colors || self.matrix.is_some() {
            plenka_filmscan::color::into_gamut(scene, space);
        }
        let encode = |v: f32| if wide { space.encode(v) } else { plenka_filmscan::negative::srgb_encode(v) };
        match self.curve {
            None => shoulder(scene, &self.tone, a.preserve_hue, encode),
            // On what the shoulder gives, then the encoding.
            Some(curve) => {
                shoulder(scene, &self.tone, a.preserve_hue, |v| v);
                check(self.r)?;
                plenka_filmscan::curve::apply(scene, curve, space.luma());
                scene.iter_mut().for_each(|p| p.par_iter_mut().for_each(|v| *v = encode(*v)));
            }
        }
        Ok(())
    }

    /// A DNG written with `--dust`: said to keep its specks.
    fn note_specks(&self) {
        if self.dust {
            self.r.line("  note: the DNG keeps its dust specks: a raw is edited again".to_string());
        }
    }

    /// Specks taken out of the positive `planes`, not out of a DNG's
    /// linear values: a raw is edited again; how many per cm².
    fn without_dust(&self, planes: &mut [Vec<f32>]) -> Dirt {
        let (w, h, dpi, args) = (self.w, self.h, self.dpi, &self.a.dust_args);
        // Dust is a bright speck on a negative's positive; on a slide, dark.
        let rep = perf::timed("dust", w * h, || match planes {
            [gray] => {
                let mut positive = plenka_filmscan::frames::Gray { width: w, height: h, dpi: dpi as f64, data: std::mem::take(gray) };
                let rep = run_dust(&mut positive, args, self.r);
                *gray = positive.data;
                rep
            }
            _ => run_color_dust(planes, w, h, dpi as f64, args, self.a.film == RollFilm::Slide, self.r),
        });
        let cm2 = (w * h) as f64 * (2.54 / dpi.max(1) as f64).powi(2);
        Dirt::Specks(rep.removed as f64 / cm2)
    }
}

/// The highlights' shoulder on scene-linear planes, the hue kept by
/// `preserve_hue` (colors), then `then` on each value.
fn shoulder(scene: &mut [Vec<f32>], tone: &Tone, preserve_hue: f32, then: impl Fn(f32) -> f32 + Sync) {
    use plenka_filmscan::negative::{shoulder, shoulder_rgb};
    if let ([r, g, b], true) = (&mut *scene, preserve_hue > 0.0) {
        (r, g, b).into_par_iter().for_each(|(r, g, b)| {
            [*r, *g, *b] = shoulder_rgb([*r, *g, *b], tone.shoulder, preserve_hue).map(&then);
        });
    } else {
        scene.iter_mut().for_each(|p| p.par_iter_mut().for_each(|v| *v = then(shoulder(*v, tone.shoulder))));
    }
}

/// The luminance of a scene-linear picture (gray: itself).
fn scene_luminance(scene: &[Vec<f32>]) -> Vec<f32> {
    match scene {
        [r, g, b] => (r, g, b).into_par_iter().map(|(r, g, b)| 0.2126 * r + 0.7152 * g + 0.0722 * b).collect(),
        _ => scene[0].clone(),
    }
}

/// Local tone, then the light and the dark areas, then clarity, each on what
/// the one before gave: gains of the scene-linear luminance, on every channel.
fn local_tone(scene: &mut [Vec<f32>], w: usize, h: usize, key: f32, a: &ConvertArgs, r: &dyn Report) -> Result<()> {
    use plenka_filmscan::tone::{clarity_gain_until, lights_gain_until, local_gain_until};
    type Gain<'a> = &'a dyn Fn(&[f32], Stop) -> Result<Vec<f32>, Stopped>;
    let steps: [(&str, bool, Gain); 3] = [
        ("local", a.local > 0.0, &|lum, stop| local_gain_until(lum, w, h, key, a.local, stop)),
        ("lights", a.highlights != 0.0 || a.shadows != 0.0, &|lum, stop| lights_gain_until(lum, w, h, key, a.highlights, a.shadows, stop)),
        ("clarity", a.clarity > 0.0, &|lum, stop| clarity_gain_until(lum, w, h, key, a.clarity, stop)),
    ];
    for (name, _, gain_of) in steps.into_iter().filter(|s| s.1) {
        check(r)?;
        let _t = perf::stage(name, w * h);
        let gain = unless_stopped(gain_of(&scene_luminance(scene), stop_of(r)))?;
        for p in scene.iter_mut() {
            p.par_iter_mut().zip(&gain).for_each(|(v, g)| *v *= g);
        }
    }
    Ok(())
}

/// Where pixel (`c`, `r`) of a frame turned as `render` turns it (mirrored,
/// then `rotation` clockwise) is in the frame before (`w` x `h`).
fn unturned(c: usize, r: usize, w: usize, h: usize, mirror: bool, rotation: u16) -> (usize, usize) {
    let (x, y) = match rotation {
        90 => (r, h - 1 - c),
        180 => (w - 1 - c, h - 1 - r),
        270 => (w - 1 - r, c),
        _ => (c, r),
    };
    (if mirror { w - 1 - x } else { x }, y)
}

/// Parts of a frame's render, each as [`render`] would give it cut to
/// `parts` (rectangles of the positive as turned): the steps to the encoded
/// positive over the whole frame (kept in the cache, `source` as for
/// [`render_cached`]), then the grain reduction (with the whole frame's
/// grain profile) and the sharpening on each part alone, with the pixels
/// around it they read. The frame view renders only what it shows, so.
pub fn render_parts(frame: Loaded, (cache, source): (&mut StageCache, u64), how: &Rendering, parts: &[plenka_filmscan::frames::Rect], r: &dyn Report) -> Result<Vec<Vec<Vec<f32>>>> {
    use plenka_filmscan::crop::crop_plane;
    cache.resumed = None;
    let mut steps = Steps::new(&frame, source, &Rendering { need: Need::DISPLAY, ..*how }, r);
    steps.fit(&frame.planes, source, cache)?;
    let planes = match cache.peek(ENCODED, steps.keys[ENCODED]) {
        Some(kept) => kept,
        None => std::sync::Arc::new(steps.encoded(frame.planes, cache)?.planes),
    };
    let Steps { w, h, dpi, channels, a, .. } = steps;
    let rotation = how.rotation;
    let dpi_f = dpi as f64;
    let (strong_grain, strong_sharpen) = steps.strongest();
    let grain = plenka_filmscan::grain::acts(channels, w, h, strong_grain, a.color_noise);
    let profile = if grain { cache.profile(steps.keys[GRAINED], || perf::timed("grain-profile", w * h, || plenka_filmscan::grain::profile_of(&planes, w, h, strong_grain))) } else { Default::default() };
    let margin = if grain { plenka_filmscan::grain::reach(channels, dpi_f, strong_grain, a.color_noise) } else { 0 } + plenka_filmscan::sharpen::reach(dpi_f, strong_sharpen, a.sharpen_radius);
    parts
        .iter()
        .map(|p| {
            check(r)?;
            let _t = perf::stage("part", p.width * p.height).engine(engine_of(r, p.width * p.height));
            // The part in the frame before it is turned, and around it what
            // its pixels read.
            let (ax, ay) = unturned(p.x, p.y, w, h, a.mirror, rotation);
            let (bx, by) = unturned(p.x + p.width - 1, p.y + p.height - 1, w, h, a.mirror, rotation);
            let src = Rect { x: ax.min(bx), y: ay.min(by), width: ax.abs_diff(bx) + 1, height: ay.abs_diff(by) + 1 };
            let (x0, y0) = (src.x.saturating_sub(margin), src.y.saturating_sub(margin));
            let (x1, y1) = ((src.x + src.width + margin).min(w), (src.y + src.height + margin).min(h));
            let around = Rect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 };
            let mut piece: Vec<Vec<f32>> = planes.iter().map(|q| crop_plane(q, w, around)).collect();
            if grain {
                steps.soften(&mut piece, around, &profile)?;
            }
            steps.sharpen(&mut piece, around)?;
            steps.toned(&mut piece);
            let inner = Rect { x: src.x - x0, y: src.y - y0, width: src.width, height: src.height };
            Ok(piece.iter().map(|q| rotate_plane(inner.width, inner.height, mirror_plane(inner.width, crop_plane(q, around.width, inner), a.mirror), rotation).2).collect())
        })
        .collect()
}

/// A positive as its file has it.
struct Finished<'a> {
    planes: Cow<'a, [Vec<f32>]>,
    width: usize,
    height: usize,
    /// The width of the picture in it.
    picture: usize,
}

/// Refuse the `outputs` of a positive of `w` x `h` whose border makes a file
/// too large.
pub(super) fn check_layouts(outputs: &[Output], (w, h): (usize, usize)) -> Result<()> {
    for (o, b) in outputs.iter().filter_map(|o| Some((o, o.border.as_ref()?))) {
        b.layout(w, h, o.size.map(|px| px as usize)).check().map_err(|e| anyhow::anyhow!("{}: {e}", o.path.display()))?;
    }
    Ok(())
}

/// The positive `full`, of `w` x `h`, as `o` asks: reduced, signed, in its
/// border. `value`: what a signature's fields say.
fn finished<'a>(o: &Output, full: &'a [Vec<f32>], (w, h): (usize, usize), space: Space, signing: &Signing, value: &dyn Fn(&str) -> Option<String>) -> Result<Finished<'a>> {
    let size = o.size.map(|px| px as usize);
    let layout = o.border.as_ref().map(|b| (b, b.layout(w, h, size)));
    // The size is the file's: the picture leaves room for its border.
    let size = match &layout {
        Some((_, l)) => Some(l.picture[2].max(l.picture[3])).filter(|&px| px < w.max(h)),
        None => size,
    };
    let (mut planes, w, h) = match size.map(|px| plenka_filmscan::resize::reduce(full, w, h, px, space)) {
        Some((p, w, h)) => (Cow::Owned(p), w, h),
        None => (Cow::Borrowed(full), w, h),
    };
    // In the border, once it is there, or on the picture.
    let below = |s: &Signature| layout.as_ref().is_some_and(|(_, l)| in_band(s, l).is_some());
    let (caption, over) = match &o.signature {
        Some(s) if below(s) => (Some(s), None),
        s => (None, s.as_ref()),
    };
    if let Some(s) = over {
        let _t = perf::stage("signature", w * h);
        if let Some(signed) = signing.sign(s, value, &planes, (w, h), space) {
            planes = Cow::Owned(signed);
        }
    }
    let Some((b, l)) = &layout else { return Ok(Finished { planes, width: w, height: h, picture: w }) };
    let _t = perf::stage("border", l.width * l.height);
    let mut out = l.draw(b, &planes, space);
    if let Some(s) = caption {
        signing.sign_border(s, value, &mut out, (b, l), space);
    }
    Ok(Finished { planes: Cow::Owned(out), width: l.width, height: l.height, picture: w })
}

/// Write the outputs of frame `number` (`index` in the roll) from its
/// render; `start`: when its work began, for the report.
#[allow(clippy::too_many_arguments)]
pub fn write_outputs(p: &Rendered, outputs: &[&Output], signing: &Signing, roll: &crate::roll::Roll, (number, input): (u32, &std::path::Path), index: usize, start: Instant, r: &dyn Report) -> Result<()> {
    let (ow, oh, space) = (p.width, p.height, p.space);
    let info = crate::exif::info(roll, number);
    let value = crate::signatures::values(roll, number, &crate::files::folder_name(input));
    // A reduced size keeps the print size: the resolution scales with it.
    let dpi_at = |nw: usize| ((p.dpi as f64 * nw as f64 / ow as f64).round() as u32).max(1);
    for o in outputs {
        let _t = perf::stage(match o.format { OutFormat::Tiff => "write-tiff", OutFormat::Jpeg => "write-jpeg", OutFormat::Dng => "write-dng" }, ow * oh);
        if let Some(dir) = o.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        }
        let (pw, ph) = match (o.format, &p.linear, &p.planes) {
            (OutFormat::Dng, Some(lin), _) => {
                write_linear_dng(Planes { data: lin, width: ow, height: oh, dpi: p.dpi }, p.exposure, info.as_ref(), o.compression, &o.path)?;
                (ow, oh)
            }
            (_, _, Some(full)) if o.format != OutFormat::Dng => {
                let done = finished(o, full, (ow, oh), space, signing, &value)?;
                // The print's resolution is the picture's, its border around.
                let (pw, ph, dpi) = (done.width, done.height, dpi_at(done.picture));
                let e = Encoding { format: o.format, depth: o.bits, quality: o.quality, space, compression: o.compression };
                write_planes(Planes { data: &done.planes, width: pw, height: ph, dpi }, e, info.as_ref(), &o.path)?;
                (pw, ph)
            }
            _ => bail!("{}: not rendered for this output", o.path.display()),
        };
        drop(_t);
        r.event(Event::Positive { index, output: &o.path, width: pw, height: ph, format: o.format, seconds: start.elapsed().as_secs_f64() });
    }
    Ok(())
}
