// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The time of the slow filters on the processor, at each [`simd`] level
//! (`PLENKA_SIMD` set for the whole run):
//! `cargo test --release -p plenka-filmscan kernel_speed -- --ignored --nocapture`.

use crate::stop::Stop;
use std::time::Instant;

fn noise(n: usize) -> Vec<f32> {
    let mut s = 0x9e37_79b9_7f4a_7c15u64;
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            0.05 + 0.9 * ((s >> 40) as f32 / (1u64 << 24) as f32)
        })
        .collect()
}

/// Median of `runs` runs (after one more), in ms.
fn time(f: &dyn Fn(), runs: usize) -> f64 {
    f();
    let mut t: Vec<f64> = (0..runs.max(1))
        .map(|_| {
            let s = Instant::now();
            f();
            s.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    t.sort_by(|a, b| a.total_cmp(b));
    t[t.len() / 2]
}

#[test]
#[ignore]
fn kernel_speed() {
    for (name, ms) in measure(4000, 3000, 5) {
        println!("{name:<28} {ms:>8.1} ms");
    }
}

/// The measures on a small frame, once: they run (and are counted by the
/// coverage).
#[test]
fn the_measures_run() {
    let rows = measure(96, 64, 1);
    assert_eq!(rows.len(), 21);
    assert!(rows.iter().all(|(_, ms)| ms.is_finite() && *ms >= 0.0));
}

/// The vignette written plainly, a test and a `powf` for each pixel: what
/// `tone::vignette` is measured against.
fn vignette_powf(planes: &mut [Vec<f32>], w: usize, h: usize, stops: f32, start: f32) {
    use rayon::prelude::*;
    let gain = |x: usize, y: usize| {
        let (dx, dy) = ((2.0 * x as f32 + 1.0) / w as f32 - 1.0, (2.0 * y as f32 + 1.0) / h as f32 - 1.0);
        let d = ((dx * dx + dy * dy) / 2.0).sqrt();
        if d <= start {
            return 1.0;
        }
        let t = ((d - start) / (1.0 - start)).min(1.0);
        2f32.powf(stops * t * t * (3.0 - 2.0 * t))
    };
    let [r, g, b] = planes else { return };
    (r.par_chunks_mut(w), g.par_chunks_mut(w), b.par_chunks_mut(w)).into_par_iter().enumerate().for_each(|(y, (r, g, b))| {
        for (x, ((r, g), b)) in r.iter_mut().zip(g).zip(b).enumerate() {
            let k = gain(x, y);
            (*r, *g, *b) = (*r * k, *g * k, *b * k);
        }
    });
}

/// Each filter's time on a `w` x `h` frame of noise, the median of `runs`.
fn measure(w: usize, h: usize, runs: usize) -> Vec<(&'static str, f64)> {
    let a = noise(w * h);
    let b: Vec<f32> = a.iter().rev().copied().collect();
    let planes = vec![a.clone(), b.clone(), a.clone()];
    println!("{} x {} ({:.0} Mpx), level {}, {} threads", w, h, (w * h) as f64 / 1e6, crate::simd::level(), rayon::current_num_threads());
    // Changed in place: a copy would be most of the time.
    let work = std::cell::RefCell::new(planes.clone());
    type Row<'a> = (&'static str, Box<dyn Fn() + 'a>);
    let whole = crate::frames::Rect { x: 0, y: 0, width: w, height: h };
    let tilt = Some(crate::perspective::Tilt { vertical: 10.0, horizontal: 3.0, focal: crate::perspective::FOCAL });
    let warp = |tilt| crate::perspective::Warp { degrees: 2.0, tilt, stretch: 0.0 };
    let raw: Vec<u8> = a.iter().flat_map(|v| crate::samples::to_u16(*v).to_le_bytes()).collect();
    let lean = crate::deskew::Skew { vertical: 0.3, horizontal: -0.2 };
    let refs: Vec<&[f32]> = planes.iter().map(|p| &p[..]).collect();
    let samples = std::cell::RefCell::new(vec![0u16; w * h]);
    let rows: [Row; 21] = [
        ("box mean, r = 2", Box::new(|| drop(crate::filter::box_mean(&a, w, h, 2)))),
        ("box mean, r = 40", Box::new(|| drop(crate::filter::box_mean(&a, w, h, 40)))),
        ("min, r = 2", Box::new(|| drop(crate::filter::minmax2d(a.clone(), w, h, 2, false)))),
        ("max, r = 20", Box::new(|| drop(crate::filter::minmax2d(a.clone(), w, h, 20, true)))),
        ("guided, r = 2", Box::new(|| drop(crate::filter::guided_until(&a, &b, w, h, 2, 0.0004, Stop::NEVER)))),
        ("guided, r = 6", Box::new(|| drop(crate::filter::guided_until(&a, &b, w, h, 6, 0.0004, Stop::NEVER)))),
        ("blur, sigma = 0.6", Box::new(|| drop(crate::sharpen::blur_until(&a, w, h, 0.6, Stop::NEVER)))),
        ("blur, sigma = 2.5", Box::new(|| drop(crate::sharpen::blur_until(&a, w, h, 2.5, Stop::NEVER)))),
        ("deblur 6 um at 2400 dpi", Box::new(|| crate::deblur::deblur(&mut [a.clone()], w, h, 2400.0, 6.0))),
        ("grain + color noise", Box::new(|| crate::grain::reduce(&mut planes.clone(), w, h, 2400.0, 0.5, 0.5))),
        ("resize to 1200", Box::new(|| drop(crate::resize::reduce(&planes, w, h, 1200, crate::color::Space::Srgb)))),
        ("ice defect mask", Box::new(|| drop(crate::ice::defect_mask(&a, &b, w, h, 2400.0, &Default::default())))),
        ("vignette, 3 planes", Box::new(|| crate::tone::vignette(&mut work.borrow_mut(), w, h, -1.0, 0.4))),
        ("vignette, by powf", Box::new(|| vignette_powf(&mut work.borrow_mut(), w, h, -1.0, 0.4))),
        ("turn 2 deg, 3 planes", Box::new(|| drop(crate::perspective::cut(&planes, w, h, whole, &warp(None))))),
        ("straighten, 3 planes", Box::new(|| drop(crate::deskew::straighten_all(&refs, w, h, lean)))),
        ("sharpen, 3 planes", Box::new(|| crate::sharpen::unsharp(&mut work.borrow_mut(), w, h, 2400.0, 0.5, 10.0, 0.01))),
        ("dust, a plane", Box::new(|| drop(crate::dust::remove_dust(&mut crate::frames::Gray { width: w, height: h, dpi: 2400.0, data: a.clone() }, &Default::default())))),
        ("16-bit samples read", Box::new(|| drop(crate::samples::planes_u16(&raw, 1, 0..1)))),
        ("16-bit samples, one thread", Box::new(|| crate::samples::fill_u16(&mut samples.borrow_mut(), &a, 1.0))),
        ("perspective, 3 planes", Box::new(|| drop(crate::perspective::cut(&planes, w, h, whole, &warp(tilt))))),
    ];
    rows.iter().map(|(name, f)| (*name, time(f.as_ref(), runs))).collect()
}
