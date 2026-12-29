// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What a roll photographed with a camera has in common, the film and the camera staying in
//! place: one resolution, measured on the pictures' own edges, and one exposure, to
//! which the frames taken at others are brought.

use super::picture::{channels, decode, read, reduced};
use super::Found;
use crate::tiff::Exposure;
use anyhow::Result;
use plenka_filmscan::deskew::sides;
use plenka_filmscan::frames::{Film, FrameSize};

/// The most an exposure may differ from the roll's, times.
pub const FAR: f64 = 64.0;

/// The real value of `v` stops: what is shown is rounded (1/60 for 1/64, f/11 for f/11.3),
/// from thirds of a stop, or halves.
fn real(v: f64) -> f64 {
    let near = |n: f64| Some((v * n).round() / n).filter(|r| (r - v).abs() < 0.1);
    near(3.0).or_else(|| near(2.0)).unwrap_or(v)
}

impl Exposure {
    /// How much light it gives, in stops; what a file does not say is as in the others.
    fn stops(&self) -> f64 {
        let of = |(n, d): (u32, u32)| f64::from(n) / f64::from(d);
        let aperture = if self.aperture.0 == 0 || self.aperture.1 == 0 { 0.0 } else { real(2.0 * of(self.aperture).log2()) };
        let iso = if self.iso == 0 { 0.0 } else { real((f64::from(self.iso) / 100.0).log2()) };
        real(of(self.time).log2()) - aperture + iso
    }

    /// What brings a picture taken so to what it would be `at` another exposure.
    pub fn gain(&self, at: &Exposure) -> f64 {
        (at.stops() - self.stops()).exp2()
    }
}

/// The exposure of `all` that gives the least light: at it, no other is clipped.
pub fn shortest<'a>(all: impl Iterator<Item = &'a Exposure>) -> Option<Exposure> {
    all.min_by(|a, b| a.stops().total_cmp(&b.stops())).copied()
}

/// Two stops under `e`, for a roll whose next frames, exposed less, are to hold too: the 14 bits
/// of a sensor are still whole in the 16 of a scan.
pub fn with_room(e: Exposure) -> Exposure {
    e.time.1.checked_mul(4).map(|d| Exposure { time: (e.time.0, d), ..e }).filter(Exposure::is_real).unwrap_or(e)
}

/// The pictures looked at, at most; their long side, pixels.
const LOOKED_AT: usize = 9;
const EDGE: u32 = 1600;
/// How near one another the resolutions measured are, and the part of the picture's size
/// the film's is at least.
const ALIKE: f64 = 0.03;
const LEAST: f64 = 0.7;

/// The resolution of frames of `format`, dpi, by the edges of the pictures on the clear
/// film around them; none where too few are seen. `stop`: give up.
pub fn measured(found: &[&Found], format: FrameSize, film: Film, stop: &dyn Fn() -> bool) -> Result<Option<f64>> {
    let mut all = Vec::new();
    for k in 0..found.len().min(LOOKED_AT) {
        if stop() {
            return Ok(None);
        }
        all.extend(of_one(found[k * found.len() / found.len().min(LOOKED_AT)], format, film)?);
    }
    all.sort_by(f64::total_cmp);
    let Some(&middle) = all.get(all.len() / 2) else { return Ok(None) };
    let near = all.iter().filter(|v| (*v / middle - 1.0).abs() < ALIKE).count();
    Ok((near >= 2 && near * 2 > all.len()).then_some(middle))
}

/// The resolution by the width, and by the height, of the picture in `f`: each where both
/// its edges are seen.
fn of_one(f: &Found, format: FrameSize, film: Film) -> Result<Vec<f64>> {
    let (img, _) = decode(&read(&f.source.path)?, &f.source.head)?;
    let small = channels(reduced(&img, EDGE), true, true)?;
    // Reduced by a whole number, the last pixels left out.
    let step = f64::from(img.width.max(img.height).div_ceil(EDGE));
    let v: Vec<f32> = small.data.as_chunks::<2>().0.iter().map(|b| f32::from(u16::from_le_bytes(*b)) / 65535.0).collect();
    let (w, h) = (small.width as usize, small.height as usize);
    let (long, short) = (format.along_mm.max(format.across_mm), format.along_mm.min(format.across_mm));
    let by_size = w.max(h) as f64 * 25.4 / long;
    // Not the crop's borders, which leave a margin within the edges.
    let edges = sides(&[&v], w, h, by_size, &[0.0], film).map(|s| s.clear.map(|e| e.start + e.slope * e.len / 2.0));
    let (wide, high) = if w >= h { (long, short) } else { (short, long) };
    let along = |n: usize, i: usize, mm: f64| {
        let (a, c) = edges[i].zip(edges[i + 1])?;
        Some((n as f64 - a - c) * 25.4 / mm).filter(|d| (LEAST..=1.0).contains(&(d / by_size))).map(|d| d * step)
    };
    Ok([along(w, 0, wide), along(h, 2, high)].into_iter().flatten().collect())
}
