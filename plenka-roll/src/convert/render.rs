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
use anyhow::{bail, Context, Result};
use rayon::prelude::*;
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
        tone: plenka_filmscan::negative::Tone { exposure: a.exposure.0, shoulder: a.shoulder, balance: a.balance.unwrap_or([0.0; 3]), ..Default::default() },
        ..Default::default()
    }
}

pub fn report_analysis(an: &plenka_filmscan::negative::Analysis, a: &ConvertArgs, r: &dyn Report) {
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
/// DNG (linear, its own colors) goes with the first.
pub(super) fn by_space(outputs: &[Output]) -> Vec<(ColorSpaceArg, Vec<&Output>)> {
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

/// What `--adapt` changed for a frame.
pub(super) fn report_adapted(roll: &plenka_filmscan::negative::Analysis, frame: &plenka_filmscan::negative::Analysis, r: &dyn Report) {
    if frame.positive {
        // Slides have no end points; restored, each its own curves.
        let own = if frame.curves.is_some() { format!(", its own faded colors restored (saturation {:+.2})", frame.saturation) } else { String::new() };
        r.line(format!("  adapted: exposure {:+.2} stops{own}", frame.exposure - roll.exposure));
        return;
    }
    let mean = |a: &plenka_filmscan::negative::Analysis, f: fn(&(f32, f32)) -> f32| a.ends.iter().map(f).sum::<f32>() / a.ends.len() as f32;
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
    pub space: plenka_filmscan::color::Space,
    /// The exposure rendered (stops), for the DNG.
    pub exposure: f32,
    /// The dust `--dust` removed.
    pub dirt: Option<Dirt>,
    /// The frame for the contact sheet (`--contact`), as on the film.
    pub tile: Option<contact::Tile>,
}

/// Render a loaded frame with analysis `an`, turned by `rotation`, for a
/// positive in `format`; `number` is its number on the roll.
pub fn render(frame: Loaded, an: &plenka_filmscan::negative::Analysis, rotation: u16, need: Need, a: &ConvertArgs, number: u32, r: &dyn Report) -> Result<Rendered> {
    render_cached(frame, None, an, rotation, need, a, number, r)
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
/// A step's output kept: its key, its planes, the dust it removed.
type Step = (u64, std::sync::Arc<Vec<Vec<f32>>>, Option<Dirt>);

pub struct StageCache {
    budget: usize,
    steps: [Option<Step>; 4],
    /// The whole frame's grain profile, for the parts ([`render_parts`]),
    /// under the grain step's key.
    profile: Option<(u64, plenka_filmscan::grain::Profile)>,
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
        StageCache { budget, steps: Default::default(), profile: None, resumed: None }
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

/// [`render`], with the steps already done for `cache.1` (the frame's
/// source: its scan, its measurement, its size and crop) taken from
/// `cache.0`, and those done kept there. `frame`'s planes are only read
/// when the first step is not kept. Not for a DNG (`need.linear`): that
/// render goes from the start.
#[allow(clippy::too_many_arguments)]
pub fn render_cached(frame: Loaded, cache: Option<(&mut StageCache, u64)>, an: &plenka_filmscan::negative::Analysis, rotation: u16, need: Need, a: &ConvertArgs, number: u32, r: &dyn Report) -> Result<Rendered> {
    match render_steps(frame, cache, an, rotation, need, a, number, false, r)? {
        Steps::Done(done) => Ok(*done),
        Steps::Encoded { .. } => unreachable!("rendered to the end"),
    }
}

/// What [`render_steps`] went to.
enum Steps {
    Done(Box<Rendered>),
    /// The positive encoded, not turned (`w` x `h`), and the key of the
    /// grain reduction that follows.
    Encoded { planes: std::sync::Arc<Vec<Vec<f32>>>, w: usize, h: usize, dpi: u32, k_grained: u64 },
}

/// [`render_cached`]; `encoded`: only to the encoded positive.
#[allow(clippy::too_many_arguments)]
fn render_steps(frame: Loaded, cache: Option<(&mut StageCache, u64)>, an: &plenka_filmscan::negative::Analysis, rotation: u16, need: Need, a: &ConvertArgs, number: u32, encoded: bool, r: &dyn Report) -> Result<Steps> {
    let Loaded { img, planes, cleaned, .. } = frame;
    let mut cache = cache.filter(|_| !need.linear);
    let px = img.width as usize * img.height as usize;
    let tone = bw_params(a).tone;
    let (w, h) = (img.width as usize, img.height as usize);
    let channels = planes.len();
    let black = a.black.unwrap_or([0.0; 3]);
    let black_of = |c: usize| if channels == 3 { black[c] } else { 0.0 };
    let space = a.color_space.space();
    let wide = channels == 3 && space != plenka_filmscan::color::Space::Srgb;
    // The restoration of faded colors adds its own saturation.
    let saturation = (a.saturation + an.saturation).clamp(-1.0, 1.0);
    let colors = channels == 3 && (saturation != 0.0 || a.vibrance != 0.0);
    let curve = a.curve.as_ref().filter(|c| !c.is_identity());
    let adjust = a.contrast != 0.0 || colors || (channels == 3 && a.preserve_hue > 0.0) || curve.is_some() || a.vignette != 0.0;
    // Color: where no infrared pass cleaned the scan.
    let dust = a.dust && if channels == 1 { a.film == RollFilm::Negative } else { !cleaned };
    // Each step's key: the one before, and what the step reads.
    let source = cache.as_ref().map_or(0, |c| c.1);
    let k_deblur = key_of(&[&source, &w, &h, &img.resolution, &channels, &a.deblur]);
    let k_local = key_of(&[&k_deblur, an, &tone, &black, &a.local, &a.clarity]);
    let k_encoded = key_of(&[
        &k_local,
        &a.color_space,
        &a.contrast,
        &saturation,
        &a.vibrance,
        &a.preserve_hue,
        &curve,
        &a.vignette,
        &a.vignette_size,
        &dust,
        &a.dust_args.dust_size,
        &a.dust_args.dust_strength,
        &a.dust_args.dust_uniformity,
    ]);
    let k_grained = key_of(&[&k_encoded, &a.grain, &a.color_noise]);
    if let Some((c, _)) = cache.as_mut() {
        c.resumed = None;
    }
    let kept = |step: usize, key: u64, cache: &mut Option<(&mut StageCache, u64)>| cache.as_mut().and_then(|c| c.0.get(step, key));
    let mut dirt = None;
    let display = need.display || !need.linear;
    let mut linear: Option<Vec<Vec<f32>>> = None;
    let grained = if encoded { None } else { kept(GRAINED, k_grained, &mut cache) };
    if encoded && let Some(planes) = cache.as_mut().and_then(|c| c.0.peek(ENCODED, k_encoded)) {
        return Ok(Steps::Encoded { planes, w, h, dpi: img.resolution, k_grained });
    }
    let mut out: Vec<Vec<f32>> = if let Some((g, d)) = grained {
        dirt = d;
        g
    } else {
        let mut out = if let Some((e, d)) = kept(ENCODED, k_encoded, &mut cache) {
            dirt = d;
            e
        } else {
            let local = (a.local > 0.0 || a.clarity > 0.0).then(|| kept(LOCAL, k_local, &mut cache)).flatten();
            let mut planes = planes;
            if local.is_none() && a.deblur > 0.0 {
                if let Some((p, _)) = kept(DEBLURRED, k_deblur, &mut cache) {
                    planes = p;
                } else {
                    check(r)?;
                    let _t = perf::stage("deblur", px).engine(engine_of(r, px));
                    unless_stopped(plenka_filmscan::deblur::deblur_until(&mut planes, w, h, img.resolution as f64, a.deblur, stop_of(r)))?;
                    drop(_t);
                    if let Some((c, _)) = cache.as_mut() {
                        c.put(DEBLURRED, k_deblur, &planes, None);
                    }
                }
            }
            check(r)?;
            let mut out: Vec<Vec<f32>> = if a.local > 0.0 || a.clarity > 0.0 || wide || adjust {
                // Local tone works on the luminance of all channels at once, and a
                // wide color space on all three: on scene-linear values.
                let mut scene = match local {
                    Some((s, _)) => s,
                    None => {
                        let mut scene: Vec<Vec<f32>> = perf::timed("scene", px, || planes.par_iter().enumerate().map(|(c, p)| an.render_scene(c, p, black_of(c), &tone)).collect());
                        local_tone(&mut scene, w, h, tone.key, a, r)?;
                        if let (Some((c, _)), true) = (cache.as_mut(), a.local > 0.0 || a.clarity > 0.0) {
                            c.put(LOCAL, k_local, &scene, None);
                        }
                        scene
                    }
                };
                finish_scene(&mut scene, &Look { tone, space, wide, saturation, colors, curve }, w, h, a, r)?;
                scene
            } else {
                perf::timed("tone", px, || planes.par_iter().enumerate().map(|(c, p)| an.render(c, p, black_of(c), &tone)).collect())
            };
            linear = need.linear.then(|| perf::timed("linear", px, || planes.par_iter().enumerate().map(|(c, p)| an.render_linear(c, p, black_of(c), &tone)).collect()));
            drop(planes);
            if dust {
                dirt = Some(dust_step(&mut out, linear.as_deref_mut(), w, h, img.resolution, a, r));
            }
            if let Some((c, _)) = cache.as_mut() {
                c.put(ENCODED, k_encoded, &out, dirt);
            }
            out
        };
        if encoded {
            return Ok(Steps::Encoded { planes: std::sync::Arc::new(out), w, h, dpi: img.resolution, k_grained });
        }
        // The encoded positive, when an output or the screen takes it.
        if display {
            check(r)?;
            if a.grain > 0.0 || a.color_noise > 0.0 {
                let _t = perf::stage("grain", px).engine(engine_of(r, px));
                unless_stopped(plenka_filmscan::grain::reduce_until(&mut out, w, h, img.resolution as f64, a.grain, a.color_noise, stop_of(r)))?;
                drop(_t);
                if let Some((c, _)) = cache.as_mut() {
                    c.put(GRAINED, k_grained, &out, dirt);
                }
            }
        }
        out
    };
    if display {
        check(r)?;
        let _t = (a.sharpen > 0.0).then(|| perf::stage("sharpen", px).engine(engine_of(r, px)));
        unless_stopped(plenka_filmscan::sharpen::unsharp_until(&mut out, w, h, img.resolution as f64, a.sharpen, a.sharpen_radius, a.sharpen_threshold, stop_of(r)))?;
        drop(_t);
    }
    check(r)?;
    // The contact sheet shows the frame as on the film: before rotation.
    // The sheet's images are sRGB.
    let tile = (a.contact.is_some() || a.contact_sheet).then(|| contact::tile(&plenka_filmscan::color::to_srgb(&out, space), w, h, img.resolution, a.mirror, number, a.crop == CropArg::None && a.picture.is_none()));
    let (ow, oh) = if rotation % 180 == 90 { (h, w) } else { (w, h) };
    let orient = |planes: Vec<Vec<f32>>| -> Vec<Vec<f32>> {
        let _t = perf::stage("orient", px);
        planes.into_par_iter().map(|d| rotate_plane(w, h, mirror_plane(w, d, a.mirror), rotation).2).collect()
    };
    Ok(Steps::Done(Box::new(Rendered {
        planes: display.then(|| orient(out)),
        linear: linear.map(orient),
        width: ow,
        height: oh,
        dpi: img.resolution,
        space,
        exposure: an.exposure,
        dirt,
        tile,
    })))
}

/// Local tone, then clarity on what local tone gave: gains of the
/// scene-linear luminance, on every channel.
fn local_tone(scene: &mut [Vec<f32>], w: usize, h: usize, key: f32, a: &ConvertArgs, r: &dyn Report) -> Result<()> {
    let lum = |scene: &[Vec<f32>]| -> Vec<f32> {
        match scene {
            [r, g, b] => (r, g, b).into_par_iter().map(|(r, g, b)| 0.2126 * r + 0.7152 * g + 0.0722 * b).collect(),
            _ => scene[0].clone(),
        }
    };
    type Gain = fn(&[f32], usize, usize, f32, f32, Stop) -> Result<Vec<f32>, Stopped>;
    for (name, strength, gain_of) in [("local", a.local, plenka_filmscan::tone::local_gain_until as Gain), ("clarity", a.clarity, plenka_filmscan::tone::clarity_gain_until)] {
        if strength > 0.0 {
            check(r)?;
            let _t = perf::stage(name, w * h);
            let gain = unless_stopped(gain_of(&lum(scene), w, h, key, strength, stop_of(r)))?;
            for p in scene.iter_mut() {
                p.par_iter_mut().zip(&gain).for_each(|(v, g)| *v *= g);
            }
        }
    }
    Ok(())
}

/// What [`finish_scene`] reads, worked out once from the settings.
struct Look<'a> {
    tone: plenka_filmscan::negative::Tone,
    space: plenka_filmscan::color::Space,
    /// A color space wider than sRGB.
    wide: bool,
    /// The settings' and the restoration's.
    saturation: f32,
    /// Saturation or vibrance act.
    colors: bool,
    curve: Option<&'a plenka_filmscan::curve::Curve>,
}

/// Scene-linear planes (`w` x `h`) made the encoded positive: contrast and
/// colors, the vignette, the color space, the shoulder, the point curve, the space's curve.
fn finish_scene(scene: &mut [Vec<f32>], look: &Look, w: usize, h: usize, a: &ConvertArgs, r: &dyn Report) -> Result<()> {
    let Look { tone, space, wide, saturation, colors, curve } = *look;
    let _t = perf::stage("color", w * h);
    plenka_filmscan::tone::contrast_saturation(scene, tone.key, a.contrast, saturation, a.vibrance);
    if a.vignette != 0.0 {
        perf::timed("vignette", w * h, || plenka_filmscan::tone::vignette(scene, w, h, a.vignette, a.vignette_size));
    }
    if wide {
        plenka_filmscan::color::transform(scene, &space.from_srgb());
    }
    // Colors made more vivid than the space holds keep their hue.
    if colors {
        plenka_filmscan::color::into_gamut(scene, space);
    }
    let encode = |v: f32| if wide { space.encode(v) } else { plenka_filmscan::negative::srgb_encode(v) };
    if let Some(curve) = curve {
        // The point curve, on what the shoulder gives, then the encoding.
        if let ([r, g, b], true) = (&mut scene[..], a.preserve_hue > 0.0) {
            (r, g, b).into_par_iter().for_each(|(r, g, b)| {
                [*r, *g, *b] = plenka_filmscan::negative::shoulder_rgb([*r, *g, *b], tone.shoulder, a.preserve_hue);
            });
        } else {
            scene.iter_mut().for_each(|p| p.par_iter_mut().for_each(|v| *v = plenka_filmscan::negative::shoulder(*v, tone.shoulder)));
        }
        check(r)?;
        plenka_filmscan::curve::apply(scene, curve, space.luma());
        scene.iter_mut().for_each(|p| p.par_iter_mut().for_each(|v| *v = encode(*v)));
    } else if let ([r, g, b], true) = (&mut scene[..], a.preserve_hue > 0.0) {
        (r, g, b).into_par_iter().for_each(|(r, g, b)| {
            let [x, y, z] = plenka_filmscan::negative::shoulder_rgb([*r, *g, *b], tone.shoulder, a.preserve_hue);
            (*r, *g, *b) = (encode(x), encode(y), encode(z));
        });
    } else {
        for p in scene.iter_mut() {
            p.par_iter_mut().for_each(|v| {
                *v = if wide { space.encode(plenka_filmscan::negative::shoulder(*v, tone.shoulder)) } else { plenka_filmscan::negative::finish(*v, &tone) }
            });
        }
    }
    Ok(())
}

/// Specks taken out of a positive (`planes`, 1 or 3, `w` x `h`), and out of
/// its linear values (`linear`, for a DNG) too; how many per cm².
#[allow(clippy::too_many_arguments)]
fn dust_step(planes: &mut [Vec<f32>], linear: Option<&mut [Vec<f32>]>, w: usize, h: usize, dpi: u32, a: &ConvertArgs, r: &dyn Report) -> Dirt {
    // Dust is a bright speck on a negative's positive; on a slide, dark.
    let rep = perf::timed("dust", w * h, || match planes {
        [gray] => {
            let mut positive = plenka_filmscan::frames::Gray { width: w, height: h, dpi: dpi as f64, data: std::mem::take(gray) };
            let rep = run_dust(&mut positive, &a.dust_args, r);
            *gray = positive.data;
            rep
        }
        _ => run_color_dust(planes, w, h, dpi as f64, &a.dust_args, a.film == RollFilm::Slide, r),
    });
    for lin in linear.into_iter().flatten() {
        plenka_filmscan::ice::fill_with_grain(lin, w, h, &rep.mask);
    }
    let cm2 = (w * h) as f64 * (2.54 / dpi.max(1) as f64).powi(2);
    Dirt::Specks(rep.removed as f64 / cm2)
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
/// positive over the whole frame (kept in `cache`, `source` as for
/// [`render_cached`]), then the grain reduction (with the whole frame's
/// grain profile) and the sharpening on each part alone, with the pixels
/// around it they read. The frame view renders only what it shows, so.
#[allow(clippy::too_many_arguments)]
pub fn render_parts(frame: Loaded, cache: (&mut StageCache, u64), an: &plenka_filmscan::negative::Analysis, rotation: u16, a: &ConvertArgs, number: u32, parts: &[plenka_filmscan::frames::Rect], r: &dyn Report) -> Result<Vec<Vec<Vec<f32>>>> {
    use plenka_filmscan::crop::crop_plane;
    use plenka_filmscan::frames::Rect;
    let (stages, source) = cache;
    let Steps::Encoded { planes, w, h, dpi, k_grained } = render_steps(frame, Some((&mut *stages, source)), an, rotation, Need::DISPLAY, a, number, true, r)? else {
        unreachable!("rendered to the encoded positive")
    };
    let dpi_f = dpi as f64;
    let channels = planes.len();
    let grain = plenka_filmscan::grain::acts(channels, w, h, a.grain, a.color_noise);
    let profile = if grain { stages.profile(k_grained, || perf::timed("grain-profile", w * h, || plenka_filmscan::grain::profile_of(&planes, w, h, a.grain))) } else { Default::default() };
    let margin = if grain { plenka_filmscan::grain::reach(channels, dpi_f, a.grain, a.color_noise) } else { 0 } + plenka_filmscan::sharpen::reach(dpi_f, a.sharpen, a.sharpen_radius);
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
                unless_stopped(plenka_filmscan::grain::reduce_with(&mut piece, around.width, around.height, dpi_f, a.grain, a.color_noise, &profile, stop_of(r)))?;
            }
            unless_stopped(plenka_filmscan::sharpen::unsharp_until(&mut piece, around.width, around.height, dpi_f, a.sharpen, a.sharpen_radius, a.sharpen_threshold, stop_of(r)))?;
            let inner = Rect { x: src.x - x0, y: src.y - y0, width: src.width, height: src.height };
            Ok(piece.iter().map(|q| rotate_plane(inner.width, inner.height, mirror_plane(inner.width, crop_plane(q, around.width, inner), a.mirror), rotation).2).collect())
        })
        .collect()
}

/// Write the outputs of frame `number` (`index` in the roll) from its
/// render; `start`: when its work began, for the report.
#[allow(clippy::too_many_arguments)]
pub fn write_outputs(p: &Rendered, outputs: &[&Output], signing: &crate::signatures::Signing, roll: &crate::roll::Roll, (number, input): (u32, &std::path::Path), index: usize, start: Instant, r: &dyn Report) -> Result<()> {
    let (ow, oh, space) = (p.width, p.height, p.space);
    let xmp = crate::xmp::packet(roll, number);
    // A reduced size keeps the print size: the resolution scales with it.
    let dpi_at = |nw: usize| ((p.dpi as f64 * nw as f64 / ow as f64).round() as u32).max(1);
    for o in outputs {
        let _t = perf::stage(match o.format { OutFormat::Tiff => "write-tiff", OutFormat::Jpeg => "write-jpeg", OutFormat::Dng => "write-dng" }, ow * oh);
        if let Some(dir) = o.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        }
        let (pw, ph) = match (o.format, &p.linear, &p.planes) {
            (OutFormat::Dng, Some(lin), _) => {
                write_linear_dng(Planes { data: lin, width: ow, height: oh, dpi: p.dpi }, p.exposure, xmp.as_deref(), o.compression, &o.path)?;
                (ow, oh)
            }
            (_, _, Some(full)) if o.format != OutFormat::Dng => {
                let reduced = o.size.map(|px| plenka_filmscan::resize::reduce(full, ow, oh, px as usize, space));
                let (planes, pw, ph) = match &reduced {
                    Some((p, w, h)) => (p, *w, *h),
                    None => (full, ow, oh),
                };
                let signed = o.signature.as_ref().and_then(|s| {
                    let _t = perf::stage("signature", pw * ph);
                    signing.sign(s, crate::signatures::values(roll, number, &crate::files::folder_name(input)), planes, (pw, ph), space)
                });
                let planes = signed.as_ref().unwrap_or(planes);
                let e = Encoding { format: o.format, depth: o.bits, quality: o.quality, space, compression: o.compression };
                write_planes(Planes { data: planes, width: pw, height: ph, dpi: dpi_at(pw) }, e, xmp.as_deref(), &o.path)?;
                (pw, ph)
            }
            _ => bail!("{}: not rendered for this output", o.path.display()),
        };
        drop(_t);
        r.event(Event::Positive { index, output: &o.path, width: pw, height: ph, format: o.format, seconds: start.elapsed().as_secs_f64() });
    }
    Ok(())
}
