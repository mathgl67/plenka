// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! How the values of the pictures imported are read: into linear light, their
//! colors sRGB's.
//!
//! A profile that is three tone curves and a matrix (nearly all) is applied here:
//! exact, and the same bits on every processor. One that is a table goes through
//! `moxcms`.

use anyhow::{ensure, Context, Result};
use moxcms::{ColorProfile, DataColorSpace, Layout, ProfileText, ToneCurveEvaluator, TransformF32Executor, TransformOptions};
use plenka_drivers::esci::job::{ColorFormat, Image};
use plenka_filmscan::color::{colorants_to_srgb, Matrix, Space};
use rayon::prelude::*;
use std::sync::Arc;

/// How a picture's values are read.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    Srgb,
    Linear,
    /// By its own profile, into sRGB: its name.
    Profile(String),
    /// By the tone curve of its profile alone (a negative's): its name.
    Curve(String),
    /// A camera's colors, balanced as it says, into sRGB.
    Camera([f32; 3], Matrix),
}

impl std::fmt::Display for Reading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reading::Srgb => f.write_str("sRGB"),
            Reading::Linear => f.write_str("linear"),
            Reading::Profile(name) => write!(f, "{name}: colors past sRGB's are lost"),
            Reading::Curve(name) => write!(f, "tones of {name}"),
            Reading::Camera(..) => f.write_str("the camera's colors"),
        }
    }
}

type Curve = Box<dyn ToneCurveEvaluator + Send + Sync>;

/// A picture's color profile.
pub struct Profile {
    /// Its name, for the report.
    pub name: String,
    /// It is sRGB's, whatever its name.
    pub srgb: bool,
    /// Its tone curves, one or three; none when a table mixes the channels.
    curves: Vec<Curve>,
    into: ToSrgb,
}

/// From a profile's colors to sRGB's.
enum ToSrgb {
    /// Gray: the curve is enough.
    Same,
    /// Linear values, after the curves.
    Matrix(Matrix),
    /// Encoded values, to encoded ones: linear, they would lose the shadows in the
    /// 14 bits it works with.
    Table(Arc<TransformF32Executor>),
}

/// What to do about a profile that does not serve.
const HINT: &str = "give --profile srgb or linear";

impl Profile {
    pub fn read(icc: &[u8], gray: bool) -> Result<Profile> {
        let from = ColorProfile::new_from_slice(icc).map_err(|e| anyhow::anyhow!("its color profile cannot be read ({e}): {HINT}"))?;
        let space = if gray { DataColorSpace::Gray } else { DataColorSpace::Rgb };
        ensure!(from.color_space == space, "its color profile is not for {} values: {HINT}", if gray { "gray" } else { "RGB" });
        let table = from.lut_a_to_b_perceptual.is_some() || from.lut_a_to_b_colorimetric.is_some() || from.lut_a_to_b_saturation.is_some();
        let trc = if gray { vec![&from.gray_trc] } else { vec![&from.red_trc, &from.green_trc, &from.blue_trc] };
        let curves = trc.into_iter().map(|c| c.as_ref()?.make_linear_evaluator().ok()).collect::<Option<Vec<Curve>>>().filter(|_| !table).unwrap_or_default();
        let m = from.colorant_matrix().v;
        // Its colorants add up to the white of profiles, D50. Curves said by a code
        // (CICP) instead are left to the library.
        let white = [0.9642, 1.0, 0.8249];
        let usual = from.cicp.is_none() && m.iter().zip(white).all(|(row, w)| (row.iter().sum::<f64>() - w).abs() < 0.01);
        let into = match (gray, usual && !curves.is_empty()) {
            (true, _) if !curves.is_empty() => ToSrgb::Same,
            (false, true) => ToSrgb::Matrix(colorants_to_srgb(&m)),
            _ => ToSrgb::Table(by_table(&from, gray)?),
        };
        let name = match &from.description {
            Some(ProfileText::PlainString(s)) => s.clone(),
            Some(ProfileText::Localizable(all)) => all.first().map(|s| s.value.clone()).unwrap_or_default(),
            Some(ProfileText::Description(d)) => d.ascii_string.clone(),
            None => String::new(),
        };
        // It is the file's: nothing in it reaches a terminal as it is.
        let name: String = name.trim_matches(['\0', ' ']).chars().filter(|c| !c.is_control()).take(60).collect();
        let mut p = Profile { name: if name.is_empty() { "its own profile".into() } else { name }, srgb: false, curves, into };
        p.srgb = p.changes_nothing(if gray { 1 } else { 3 })?;
        Ok(p)
    }

    /// Whether a negative can be read by it: its channels are apart.
    pub fn apart(&self) -> bool {
        !self.curves.is_empty()
    }

    /// Whether it moves no color by as much as one of 255 from sRGB's.
    fn changes_nothing(&self, channels: u32) -> Result<bool> {
        let at = |i: u32| (i as f32 / 8.0 * 65535.0).round() as u16;
        let n = 9u32.pow(channels);
        let probe: Vec<u8> = (0..n).flat_map(|k| (0..channels).flat_map(move |c| at(k / 9u32.pow(c) % 9).to_le_bytes())).collect();
        let img = Image { width: n, height: 1, color: if channels == 1 { ColorFormat::Gray16 } else { ColorFormat::Rgb48 }, resolution: 0, data: probe.clone() };
        let light = self.linear(&img)?;
        let v = |b: &[u8; 2]| f32::from(u16::from_le_bytes(*b)) / 65535.0;
        Ok(light.as_chunks::<2>().0.iter().zip(probe.as_chunks::<2>().0).all(|(a, b)| (Space::Srgb.encode(v(a)) - v(b)).abs() < 1.0 / 255.0))
    }

    /// `img`'s values, 16 bits, linear, its colors sRGB's.
    fn linear(&self, img: &Image) -> Result<Vec<u8>> {
        match &self.into {
            ToSrgb::Same => Ok(tones(img, &self.curves())),
            ToSrgb::Matrix(m) => Ok(mixed(img, &self.curves(), m)),
            ToSrgb::Table(t) => tabled(img, t.as_ref()),
        }
    }

    fn curves(&self) -> Vec<Box<dyn Fn(f32) -> f32 + Sync + '_>> {
        self.curves.iter().map(|c| Box::new(|v| c.evaluate_value(v)) as Box<dyn Fn(f32) -> f32 + Sync>).collect()
    }
}

/// The transform of a profile the curves and a matrix do not tell, to sRGB.
fn by_table(from: &ColorProfile, gray: bool) -> Result<Arc<TransformF32Executor>> {
    let mut to = ColorProfile::new_srgb();
    if gray {
        let curve = to.green_trc.take();
        to = ColorProfile::new_gray_with_gamma(1.0);
        to.gray_trc = curve;
    }
    let layout = if gray { Layout::Gray } else { Layout::Rgb };
    from.create_transform_f32(layout, &to, layout, TransformOptions::default()).map_err(|e| anyhow::anyhow!("its color profile cannot be used ({e}): {HINT}"))
}

/// `img` in 16 bits, linear, read as `reading` says, by its `profile`.
pub fn linear(img: Image, reading: &Reading, profile: Option<&Profile>) -> Result<Image> {
    let own = || profile.context("a profile is missing");
    let data = match reading {
        // It is that already.
        Reading::Linear if img.color.bits_per_sample() == 16 => return Ok(img),
        Reading::Linear => tones(&img, &[Box::new(|v| v)]),
        Reading::Srgb => tones(&img, &[Box::new(|v| Space::Srgb.decode(v))]),
        Reading::Camera(..) if img.color.samples_per_pixel() == 1 => return Ok(img),
        Reading::Camera(balance, m) => {
            // Held under white first: a light too strong for one color stays white.
            let curves = balance.map(|b| Box::new(move |v: f32| (v * b).min(1.0)) as Box<dyn Fn(f32) -> f32 + Sync>);
            mixed(&img, &curves, m)
        }
        Reading::Curve(_) => tones(&img, &own()?.curves()),
        Reading::Profile(_) => own()?.linear(&img)?,
    };
    let color = if img.color.samples_per_pixel() == 1 { ColorFormat::Gray16 } else { ColorFormat::Rgb48 };
    Ok(Image { color, data, ..img })
}

/// Values a thread takes at once: whole pixels, of one channel or three.
const BLOCK: usize = 3 << 12;

/// A curve at every value of `img`'s depth.
fn table<T: Send>(img: &Image, f: impl Fn(f32) -> T + Sync) -> Vec<T> {
    let top = if img.color.bits_per_sample() == 16 { 65535u32 } else { 255 };
    (0..=top).into_par_iter().map(|v| f(v as f32 / top as f32)).collect()
}

fn rounded(v: f32) -> u16 {
    // No `round`: a call where the processor has no instruction for it.
    (v.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16
}

/// `f` on each block of `img`'s values, as indices of a [`table`], with its place in
/// the 16-bit values made.
fn blocks(img: &Image, f: impl Fn(&mut [[u8; 2]], &[usize]) -> Result<()> + Sync) -> Result<Vec<u8>> {
    let bytes = img.color.bits_per_sample() as usize / 8;
    let mut out = vec![0u8; img.data.len() / bytes * 2];
    out.par_chunks_mut(BLOCK * 2).zip(img.data.par_chunks(BLOCK * bytes)).try_for_each_init(
        || Vec::with_capacity(BLOCK),
        |at, (out, from)| {
            at.clear();
            if bytes == 2 {
                at.extend(from.as_chunks::<2>().0.iter().map(|b| usize::from(u16::from_le_bytes(*b))));
            } else {
                at.extend(from.iter().map(|&b| usize::from(b)));
            }
            f(out.as_chunks_mut::<2>().0, at)
        },
    )?;
    Ok(out)
}

/// The values through a curve, or each channel through its own.
fn tones(img: &Image, curves: &[Box<dyn Fn(f32) -> f32 + Sync + '_>]) -> Vec<u8> {
    let tables: Vec<Vec<[u8; 2]>> = curves.iter().map(|c| table(img, |v| rounded(c(v)).to_le_bytes())).collect();
    blocks(img, |out, at| {
        if let [r, g, b] = &tables[..] {
            for (o, at) in out.as_chunks_mut::<3>().0.iter_mut().zip(at.as_chunks::<3>().0) {
                *o = [r[at[0]], g[at[1]], b[at[2]]];
            }
        } else {
            out.iter_mut().zip(at).for_each(|(o, &at)| *o = tables[0][at]);
        }
        Ok(())
    })
    .expect("nothing fails")
}

/// The values through the curves, then the matrix. Channel by channel in a block, so
/// that the compiler vectorizes the products.
fn mixed(img: &Image, curves: &[Box<dyn Fn(f32) -> f32 + Sync + '_>], m: &Matrix) -> Vec<u8> {
    const N: usize = BLOCK / 3;
    let tables: Vec<Vec<f32>> = curves.iter().map(|c| table(img, c)).collect();
    // Nearly always the same for the three: one stays in the cache.
    let of = |c: usize| if tables[c] == tables[0] { &tables[0] } else { &tables[c] };
    let tables = [of(0), of(1), of(2)];
    blocks(img, |out, at| {
        let mut v = [[0f32; N]; 3];
        for (i, at) in at.as_chunks::<3>().0.iter().enumerate() {
            for c in 0..3 {
                v[c][i] = tables[c][at[c]];
            }
        }
        let mut made = [[0u16; N]; 3];
        for (made, m) in made.iter_mut().zip(m) {
            for i in 0..N {
                made[i] = rounded(m[0] * v[0][i] + m[1] * v[1][i] + m[2] * v[2][i]);
            }
        }
        for (i, o) in out.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            *o = [made[0][i].to_le_bytes(), made[1][i].to_le_bytes(), made[2][i].to_le_bytes()];
        }
        Ok(())
    })
    .expect("nothing fails")
}

/// The values through a table of `moxcms`, into sRGB, then its curve taken off.
fn tabled(img: &Image, by: &TransformF32Executor) -> Result<Vec<u8>> {
    let part = table(img, |v| v);
    let light: Vec<[u8; 2]> = (0..=65535u32).into_par_iter().map(|v| rounded(Space::Srgb.decode(v as f32 / 65535.0)).to_le_bytes()).collect();
    blocks(img, |out, at| {
        let v: Vec<f32> = at.iter().map(|&at| part[at]).collect();
        let mut seen = vec![0.0; v.len()];
        by.transform(&v, &mut seen).map_err(|e| anyhow::anyhow!("its color profile cannot be used: {e}"))?;
        out.iter_mut().zip(seen).for_each(|(o, v)| *o = light[usize::from(rounded(v))]);
        Ok(())
    })
}
