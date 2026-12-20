// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A frame rendered in memory, and its files written.

use super::{check, run_dust, Dirt, Loaded, Output};
use crate::contact;
use crate::imageops::{mirror_plane, rotate_plane};
use crate::perf;
use crate::output::{write_linear_dng, write_planes, Encoding, Planes};
use crate::progress::{stop_of, unless_stopped, Event, Report, Stop, Stopped};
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
    /// The dust `--dust` removed (B&W).
    pub dirt: Option<Dirt>,
    /// The frame for the contact sheet (`--contact`), as on the film.
    pub tile: Option<contact::Tile>,
}

/// Render a loaded frame with analysis `an`, turned by `rotation`, for a
/// positive in `format`; `number` is its number on the roll.
pub fn render(frame: Loaded, an: &plenka_filmscan::negative::Analysis, rotation: u16, need: Need, a: &ConvertArgs, number: u32, r: &dyn Report) -> Result<Rendered> {
    let Loaded { img, mut planes, .. } = frame;
    let px = img.width as usize * img.height as usize;
    if a.deblur > 0.0 {
        check(r)?;
        let _t = perf::stage("deblur", px);
        unless_stopped(plenka_filmscan::deblur::deblur_until(&mut planes, img.width as usize, img.height as usize, img.resolution as f64, a.deblur, stop_of(r)))?;
    }
    let tone = bw_params(a).tone;
    let (w, h) = (img.width as usize, img.height as usize);
    let black = a.black.unwrap_or([0.0; 3]);
    let black_of = |c: usize| if planes.len() == 3 { black[c] } else { 0.0 };
    let space = a.color_space.space();
    let wide = planes.len() == 3 && space != plenka_filmscan::color::Space::Srgb;
    // The restoration of faded colors adds its own saturation.
    let saturation = (a.saturation + an.saturation).clamp(-1.0, 1.0);
    let colors = planes.len() == 3 && (saturation != 0.0 || a.vibrance != 0.0);
    let curve = a.curve.as_ref().filter(|c| !c.is_identity());
    let adjust = a.contrast != 0.0 || colors || (planes.len() == 3 && a.preserve_hue > 0.0) || curve.is_some();
    check(r)?;
    let mut out: Vec<Vec<f32>> = if a.local > 0.0 || a.clarity > 0.0 || wide || adjust {
        // Local tone works on the luminance of all channels at once, and a
        // wide color space on all three: on scene-linear values.
        let mut scene: Vec<Vec<f32>> = perf::timed("scene", px, || planes.par_iter().enumerate().map(|(c, p)| an.render_scene(c, p, black_of(c), &tone)).collect());
        let lum = |scene: &[Vec<f32>]| -> Vec<f32> {
            match scene {
                [r, g, b] => (r, g, b).into_par_iter().map(|(r, g, b)| 0.2126 * r + 0.7152 * g + 0.0722 * b).collect(),
                _ => scene[0].clone(),
            }
        };
        // Local tone, then clarity on what local tone gave.
        type Gain = fn(&[f32], usize, usize, f32, f32, Stop) -> Result<Vec<f32>, Stopped>;
        for (name, strength, gain_of) in [("local", a.local, plenka_filmscan::tone::local_gain_until as Gain), ("clarity", a.clarity, plenka_filmscan::tone::clarity_gain_until)] {
            if strength > 0.0 {
                check(r)?;
                let _t = perf::stage(name, px);
                let gain = unless_stopped(gain_of(&lum(&scene), w, h, tone.key, strength, stop_of(r)))?;
                for p in &mut scene {
                    p.par_iter_mut().zip(&gain).for_each(|(v, g)| *v *= g);
                }
            }
        }
        let _t = perf::stage("color", px);
        plenka_filmscan::tone::contrast_saturation(&mut scene, tone.key, a.contrast, saturation, a.vibrance);
        if wide {
            plenka_filmscan::color::transform(&mut scene, &space.from_srgb());
        }
        // Colors made more vivid than the space holds keep their hue.
        if colors {
            plenka_filmscan::color::into_gamut(&mut scene, space);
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
            plenka_filmscan::curve::apply(&mut scene, curve, space.luma());
            scene.iter_mut().for_each(|p| p.par_iter_mut().for_each(|v| *v = encode(*v)));
        } else if let ([r, g, b], true) = (&mut scene[..], a.preserve_hue > 0.0) {
            (r, g, b).into_par_iter().for_each(|(r, g, b)| {
                let [x, y, z] = plenka_filmscan::negative::shoulder_rgb([*r, *g, *b], tone.shoulder, a.preserve_hue);
                (*r, *g, *b) = (encode(x), encode(y), encode(z));
            });
        } else {
            for p in &mut scene {
                p.par_iter_mut().for_each(|v| {
                    *v = if wide { space.encode(plenka_filmscan::negative::shoulder(*v, tone.shoulder)) } else { plenka_filmscan::negative::finish(*v, &tone) }
                });
            }
        }
        scene
    } else {
        perf::timed("tone", px, || planes.par_iter().enumerate().map(|(c, p)| an.render(c, p, black_of(c), &tone)).collect())
    };
    let mut linear: Option<Vec<Vec<f32>>> =
        need.linear.then(|| perf::timed("linear", px, || planes.par_iter().enumerate().map(|(c, p)| an.render_linear(c, p, black_of(c), &tone)).collect()));
    drop(planes);
    let mut dirt = None;
    // Dust is a bright speck on a negative's positive; on a slide, dark.
    if out.len() == 1 && a.dust && a.film == RollFilm::Negative {
        let mut positive = plenka_filmscan::frames::Gray { width: w, height: h, dpi: img.resolution as f64, data: std::mem::take(&mut out[0]) };
        let rep = perf::timed("dust", px, || run_dust(&mut positive, &a.dust_args, r));
        out[0] = positive.data;
        let cm2 = (w * h) as f64 * (2.54 / img.resolution.max(1) as f64).powi(2);
        dirt = Some(Dirt::Specks(rep.removed as f64 / cm2));
        if let Some(lin) = linear.as_mut() {
            plenka_filmscan::ice::fill_with_grain(&mut lin[0], w, h, &rep.mask);
        }
    }
    // The encoded positive, when an output or the screen takes it.
    let display = need.display || linear.is_none();
    if display {
        check(r)?;
        if a.grain > 0.0 || a.color_noise > 0.0 {
            let _t = perf::stage("grain", px);
            unless_stopped(plenka_filmscan::grain::reduce_until(&mut out, w, h, img.resolution as f64, a.grain, a.color_noise, stop_of(r)))?;
        }
        check(r)?;
        let _t = (a.sharpen > 0.0).then(|| perf::stage("sharpen", px));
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
