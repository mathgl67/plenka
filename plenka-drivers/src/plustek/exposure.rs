// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from OptiScan 135, Copyright (c) 2026 sasha_nordiclab (MIT, see mod.rs).

//! A longer exposure of an 8200i's pass, for the film's dense places (pure
//! computations): as long as the thinnest place of the frame allows, told by
//! the preview, then the pass brought back to the scale of exposure 1.

use super::image::{Pixels, Plane};
use rayon::prelude::*;

/// Open light in a scan, and the part of the converter's range the gains
/// bring it to.
const OPEN: f64 = 0xC000 as f64;
const CONVERTED: f64 = 0.875;
/// Part of the converter's range the thinnest place may reach.
const HEADROOM: f64 = 0.9;
/// A sample grows a little faster than the light: by this much at open
/// light (1.02 x 0.07, measured on owners' scanners between two exposures).
const GROWS: f64 = 0.0714;
/// An exposure less than this is not worth its time.
const WORTH: f64 = 1.3;

/// The light that gives a sample, and back.
fn light(sample: f64) -> f64 {
    ((1.0 + 4.0 * GROWS / OPEN * sample).sqrt() - 1.0) * OPEN / (2.0 * GROWS)
}

fn sample(light: f64) -> f64 {
    light * (1.0 + GROWS / OPEN * light)
}

/// The exposure for the frame at `area` of a preview made at exposure 1, in
/// tenths, `longest` at most.
pub fn of_frame(preview: &Plane, (left, top, width, height): Pixels, longest: f64) -> f64 {
    let mut counts = vec![[0u32; 3]; 1 << 16];
    for row in preview.data.chunks_exact(preview.width * 3).skip(top).take(height) {
        for p in row[left * 3..(left + width) * 3].as_chunks::<3>().0 {
            for (c, &v) in p.iter().enumerate() {
                counts[v as usize][c] += 1;
            }
        }
    }
    // The thinnest place: all but a thousandth, dust holes and the like.
    let most = (width * height / 1000) as u32;
    let peak = (0..3).map(|c| {
        let mut above = 0;
        (0..1 << 16).rev().find(|&v| {
            above += counts[v][c];
            above > most
        }).unwrap_or(0)
    }).max().unwrap_or(0);
    let exposure = light(HEADROOM / CONVERTED * OPEN) / light(peak.max(1) as f64);
    let exposure = (exposure.min(longest) * 10.0 + 1e-6).floor() / 10.0;
    if exposure < WORTH { 1.0 } else { exposure }
}

/// Bring a pass `times` longer back to the scale of exposure 1.
pub fn at_one(pass: &mut Plane, times: f64) {
    if times == 1.0 {
        return;
    }
    let scale: Vec<u16> = (0..=u16::MAX).map(|v| sample(light(v as f64) / times).round() as u16).collect();
    pass.data.par_iter_mut().for_each(|v| *v = scale[*v as usize]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(data: Vec<u16>) -> Plane {
        Plane { width: 100, height: data.len() / 300, resolution: 600, gray: false, data }
    }

    /// Film passing `part` of the light, seen at `exposure`.
    fn seen(part: f64, exposure: f64) -> u16 {
        sample(light(OPEN) * part * exposure).round() as u16
    }

    #[test]
    fn as_long_as_the_thinnest_place_allows() {
        let all = (0, 0, 100, 50);
        // Open light beside the frame, a few specks in it.
        let film = |part: f64| plane((0..50 * 300).map(|i| if i / 300 >= 40 { OPEN as u16 } else if i % 3100 == 0 { 60000 } else { seen(part * (1.0 - (i % 3) as f64 / 4.0), 1.0) }).collect());
        let frame = (0, 0, 100, 40);
        for (part, want) in [(1.0, 1.0), (0.85, 1.0), (0.5, 2.0), (0.25, 4.1), (0.01, 6.8)] {
            let got = of_frame(&film(part), frame, 6.8);
            assert!((got - want).abs() < 0.11, "{part}: {got}");
            // It does not fill the converter, and uses what there is.
            let level = seen(part, got) as f64 * CONVERTED / OPEN;
            assert!(level <= HEADROOM + 1e-3 || got == 1.0, "{part}: {level}");
            assert_eq!(of_frame(&film(part), all, 6.8), 1.0, "open light in the frame");
        }
        assert_eq!(of_frame(&film(0.1), frame, 4.6), 4.6);
        assert_eq!(of_frame(&film(0.1), frame, 1.0), 1.0);
    }

    #[test]
    fn brought_back_to_the_scale_of_exposure_1() {
        for times in [1.0, 1.7, 2.0, 6.8] {
            let parts: Vec<f64> = (0..300).map(|i| i as f64 / 300.0 / times).collect();
            let mut pass = plane(parts.iter().map(|&p| seen(p, times)).collect());
            at_one(&mut pass, times);
            for (v, &p) in pass.data.iter().zip(&parts) {
                assert!(v.abs_diff(seen(p, 1.0)) <= 1, "{times}: {v} for {p}");
            }
        }
    }
}
