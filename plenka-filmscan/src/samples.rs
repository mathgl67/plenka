// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Samples of files and of the screen to planes of `f32`, and back.
//!
//! `f32::round` is a call for each value on the baseline x86-64, which has
//! no instruction for it: here a value is cut to its whole part and one
//! added from a half on, the same result, many at a time.

use crate::simd::{self, versions};
use rayon::prelude::*;

/// `v` (0..1, held there; NaN: 0) over `most`, rounded, halves up: what
/// `(v.clamp(0.0, 1.0) * most).round()` gives.
#[inline(always)]
fn rounded(v: f32, most: f32) -> i32 {
    let v = if v > 0.0 { v } else { 0.0 };
    let x = if v < 1.0 { v } else { 1.0 } * most;
    // SAFETY: 0 to `most`, 65535 at the largest; no NaN after the first
    // test.
    let whole = unsafe { x.to_int_unchecked::<i32>() };
    whole + (x - whole as f32 >= 0.5) as i32
}

/// A 0..1 value as an 8-bit sample.
pub fn to_u8(v: f32) -> u8 {
    rounded(v, 255.0) as u8
}

/// A 0..1 value as a 16-bit sample.
pub fn to_u16(v: f32) -> u16 {
    rounded(v, 65535.0) as u16
}

versions! {
    fn row_u8(out: &mut [u8], v: &[f32]) {
        out.iter_mut().zip(v).for_each(|(o, &v)| *o = to_u8(v));
    }
}

versions! {
    fn row_u16(out: &mut [u16], v: &[f32], k: f32) {
        out.iter_mut().zip(v).for_each(|(o, &v)| *o = to_u16(v * k));
    }
}

/// 0..1 values as 8-bit samples ([`to_u8`]), as many as `out` holds.
pub fn fill_u8(out: &mut [u8], v: &[f32]) {
    row_u8(simd::level(), out, v);
}

/// 0..1 values, times `k`, as 16-bit samples ([`to_u16`]).
pub fn fill_u16(out: &mut [u16], v: &[f32], k: f32) {
    row_u16(simd::level(), out, v, k);
}

/// Channel `c` of pixels of `N` 16-bit samples (little-endian), 0..1.
#[inline(always)]
fn channel_of<const N: usize>(out: &mut [f32], px: &[[u8; 2]], c: usize) {
    for (o, p) in out.iter_mut().zip(px.as_chunks::<N>().0) {
        *o = u16::from_le_bytes(p[c]) as f32 / 65535.0;
    }
}

versions! {
    /// [`channel_of`] pixels of `spp` samples: the usual ones compiled for
    /// themselves.
    fn channel_u16(out: &mut [f32], px: &[[u8; 2]], spp: usize, c: usize) {
        match spp {
            1 => channel_of::<1>(out, px, c),
            3 => channel_of::<3>(out, px, c),
            _ => out.iter_mut().zip(px.chunks_exact(spp)).for_each(|(o, p)| *o = u16::from_le_bytes(p[c]) as f32 / 65535.0),
        }
    }
}

/// Pixels read at once by a thread, for every channel.
const CHUNK: usize = 1 << 13;

/// The planes `channels` of an image of 16-bit samples (little-endian),
/// `spp` per pixel, 0..1.
pub fn planes_u16(bytes: &[u8], spp: usize, channels: std::ops::Range<usize>) -> Vec<Vec<f32>> {
    let samples = bytes.as_chunks::<2>().0;
    let n = samples.len() / spp.max(1);
    let mut out: Vec<Vec<f32>> = channels.clone().map(|_| vec![0f32; n]).collect();
    let mut pieces: Vec<Vec<&mut [f32]>> = (0..n.div_ceil(CHUNK)).map(|_| Vec::with_capacity(out.len())).collect();
    for p in &mut out {
        pieces.iter_mut().zip(p.chunks_mut(CHUNK)).for_each(|(piece, c)| piece.push(c));
    }
    let level = simd::level();
    pieces.par_iter_mut().zip(samples.par_chunks(CHUNK * spp.max(1))).for_each(|(piece, px)| {
        for (o, c) in piece.iter_mut().zip(channels.clone()) {
            channel_u16(level, o, px, spp, c);
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As it was before: `f32::round`.
    fn round(v: f32, most: f32) -> f32 {
        (v.clamp(0.0, 1.0) * most).round()
    }

    #[test]
    fn rounds_as_round_does() {
        // Around every half and whole of 16 bits, and what is no sample.
        let near = |most: u32| {
            (0..=2 * most).flat_map(move |i| {
                let v = i as f32 / 2.0 / most as f32;
                [v.next_down(), v, v.next_up()]
            })
        };
        let odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.0, -1.0, 2.0, 1e-40, f32::MAX];
        let v: Vec<f32> = near(65535).chain(near(255)).chain(odd).collect();
        for l in simd::available() {
            let (mut a, mut b, mut half) = (vec![0u8; v.len()], vec![0u16; v.len()], vec![0u16; v.len()]);
            row_u8(l, &mut a, &v);
            row_u16(l, &mut b, &v, 1.0);
            row_u16(l, &mut half, &v, 0.5);
            for (i, &v) in v.iter().enumerate() {
                assert_eq!((a[i], b[i], half[i]), (round(v, 255.0) as u8, round(v, 65535.0) as u16, round(v / 2.0, 65535.0) as u16), "{v} at {l}");
            }
        }
    }

    #[test]
    fn planes_are_read_sample_by_sample() {
        for spp in [1, 3, 4] {
            let samples: Vec<u16> = (0..(CHUNK + 77) * spp).map(|i| (i * 40503) as u16).collect();
            let bytes: Vec<u8> = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
            let got = planes_u16(&bytes, spp, 0..spp);
            assert_eq!(got.len(), spp);
            for (c, p) in got.iter().enumerate() {
                assert!(p.len() == CHUNK + 77 && p.iter().enumerate().all(|(i, &v)| v == samples[i * spp + c] as f32 / 65535.0), "{spp}, {c}");
            }
        }
        assert_eq!(planes_u16(&[0, 0, 255, 255, 1, 0], 3, 1..2), [[1.0]]);
        assert!(planes_u16(&[], 3, 0..1)[0].is_empty());
    }
}
