// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from OptiScan 135, Copyright (c) 2026 sasha_nordiclab (MIT, see mod.rs).

//! The infrared image laid on the color one (pure computations). In the one
//! pass of a 135i they differ across only, by the lens: the two edges of the
//! holder's window, in both, tell by how much. The infrared of an 8200i is a
//! pass of its own, a line or two and a pixel or two aside: the dust tells,
//! dark in both. Where nothing sure is found the infrared stays as it is.

use super::image::Plane;
use rayon::prelude::*;

/// Below this resolution the shifts are less than a pixel.
const LEAST_DPI: u32 = 1200;
/// Lines compared together, at 3600 dpi.
const BLOCK: usize = 400;
/// An edge farther than this from itself in the other image is not believed
/// (pixels at 3600 dpi).
const REACH: f64 = 5.0;
/// Blocks that must show both edges.
const LEAST_BLOCKS: usize = 3;

/// The value a part `at` (0 to 1) of `v` lies under.
fn percentile(v: &[f64], at: f64) -> f64 {
    let mut v = v.to_vec();
    v.sort_unstable_by(f64::total_cmp);
    v[(at * (v.len() - 1) as f64).round() as usize]
}

/// Where the holder's window begins and ends in the brightness across `p`,
/// to a part of a pixel: half way between the holder beside each edge and the
/// film inside it. `s`: pixels for one at 3600 dpi.
fn window_edges(p: &[f64], s: f64) -> Option<[f64; 2]> {
    let n = |v: f64| (v * s).round() as i64;
    let (near, far, around) = (n(20.0), n(60.0), n(15.0));
    let film = (percentile(p, 0.9) + percentile(p, 0.02)) / 2.0;
    let first = p.iter().position(|&v| v > film)? as i64;
    let last = p.iter().rposition(|&v| v > film)? as i64;
    if first <= far || last + far + 1 >= p.len() as i64 {
        return None;
    }
    let edge = |edge: i64, way: i64| {
        let at = |i: i64| p.get(usize::try_from(edge + way * i).ok()?).copied();
        let mean = |from: i64, to: i64| Some((from..to).map(at).sum::<Option<f64>>()? / (to - from) as f64);
        let half = (mean(near, far)? + mean(-far, -near)?) / 2.0;
        // From the holder into the film.
        let i = (-around..around).find(|&i| at(i).is_some_and(|v| v > half))?;
        let (a, b) = (at(i - 1)?, at(i)?);
        (i > -around && b > a).then(|| (edge + way * (i - 1)) as f64 + way as f64 * (half - a) / (b - a))
    };
    Some([edge(first, 1)?, edge(last, -1)?])
}

/// How the infrared lies across: at two places, the pixels by which the color
/// lies after it.
fn across(ir: &Plane, color: &Plane) -> Option<[(f64, f64); 2]> {
    let (w, s) = (ir.width, ir.resolution as f64 / 3600.0);
    let block = (BLOCK as f64 * s) as usize;
    let found: Vec<[f64; 4]> = (ir.data.par_chunks_exact(block * w).zip(color.data.par_chunks_exact(block * w * 3)))
        .filter_map(|(ir, color)| {
            let (least, most) = ir.iter().fold((u16::MAX, 0), |(a, b), &v| (a.min(v), b.max(v)));
            let lit = (least as f64 + most as f64) / 2.0;
            // The lines with film, not a bar of the holder.
            let rows: Vec<usize> = (0..block).filter(|y| ir[y * w..][..w].iter().map(|&v| v as u64).sum::<u64>() as f64 > lit * w as f64).collect();
            if rows.len() < block / 2 {
                return None;
            }
            // `n` samples a pixel, the first of each: red, the lightest through
            // a negative.
            let profile = |lines: &[u16], n: usize| {
                let mut sums = vec![0u64; w];
                for y in &rows {
                    let line = lines[y * w * n..][..w * n].iter().step_by(n);
                    sums.iter_mut().zip(line).for_each(|(s, &v)| *s += v as u64);
                }
                sums.into_iter().map(|s| s as f64).collect::<Vec<_>>()
            };
            let (i, c) = (window_edges(&profile(ir, 1), s)?, window_edges(&profile(color, 3), s)?);
            let d = [c[0] - i[0], c[1] - i[1]];
            d.iter().all(|d| d.abs() <= REACH * s).then_some([i[0], d[0], i[1], d[1]])
        })
        .collect();
    if found.len() < LEAST_BLOCKS {
        return None;
    }
    let middle = |i: usize| percentile(&found.iter().map(|f| f[i]).collect::<Vec<_>>(), 0.5);
    Some([(middle(0), middle(1)), (middle(2), middle(3))])
}

/// Lay the infrared of a 135i's pass on its color by the window's edges;
/// whether it was moved.
pub fn by_the_window(ir: &mut Plane, color: &Plane) -> bool {
    if ir.resolution < LEAST_DPI || (ir.width, ir.height) != (color.width, color.height) || ir.width < 2 {
        return false;
    }
    let Some([(x0, d0), (x1, d1)]) = across(ir, color) else { return false };
    let last = (ir.width - 1) as f64;
    let from: Vec<(usize, f32)> = (0..ir.width)
        .map(|x| {
            let at = (x as f64 - (d0 + (d1 - d0) * (x as f64 - x0) / (x1 - x0))).clamp(0.0, last);
            let first = (at as usize).min(ir.width - 2);
            (first, (at - first as f64) as f32)
        })
        .collect();
    ir.data.par_chunks_exact_mut(ir.width).for_each_init(Vec::new, |line: &mut Vec<u16>, out| {
        line.clear();
        line.extend_from_slice(out);
        for (v, &(x, part)) in out.iter_mut().zip(&from) {
            *v = (line[x] as f32 * (1.0 - part) + line[x + 1] as f32 * part).round() as u16;
        }
    });
    true
}

/// Lines and pixels the dust is looked for around its place.
const AROUND: (i64, i64) = (12, 6);
/// Half the box a speck is held against.
const BOX: i64 = 7;
/// The edge of the film left out, in pixels: the box and the search.
const RIM: i64 = BOX + AROUND.1 + 2;
/// Dark places a block needs, and the most compared.
const PLACES: (usize, usize) = (20, 3000);
/// The least light, for the logarithm.
const FLOOR: f32 = 32.0;

/// How much darker than its surroundings every pixel of `v` is (logarithms, 0
/// or less), the lines `w` long.
fn dark(v: &[f32], w: usize) -> Vec<f32> {
    let h = v.len() / w;
    // The mean over a box, its edges repeated: across, then along.
    let box_of = |n: usize, at: &dyn Fn(usize) -> f32, out: &mut dyn FnMut(usize, f32)| {
        let value = |i: i64| at(i.clamp(0, n as i64 - 1) as usize) as f64;
        let mut sum: f64 = (-BOX..=BOX).map(value).sum();
        for i in 0..n as i64 {
            out(i as usize, (sum / (2 * BOX + 1) as f64) as f32);
            sum += value(i + BOX + 1) - value(i - BOX);
        }
    };
    let mut across = vec![0.0; v.len()];
    for y in 0..h {
        box_of(w, &|x| v[y * w + x], &mut |x, m| across[y * w + x] = m);
    }
    let mut out = vec![0.0; v.len()];
    for x in 0..w {
        box_of(h, &|y| across[y * w + x], &mut |y, m| out[y * w + x] = (v[y * w + x] - m).min(0.0));
    }
    out
}

/// Where the infrared has the dust of the lines `from..to` of the color:
/// lines and pixels aside; `None` when it is not sure.
fn dust_of(ir: &Plane, color: &Plane, from: usize, to: usize) -> Option<(i64, i64)> {
    let (w, (ry, rx)) = (ir.width, AROUND);
    let (lo, hi) = (from.saturating_sub(ry as usize), (to + ry as usize).min(ir.height));
    let log = |v: u16| (v as f32).max(FLOOR).ln();
    let visible: Vec<f32> = color.data[lo * w * 3..hi * w * 3].as_chunks::<3>().0.iter().map(|p| p.iter().map(|&v| log(v)).sum::<f32>() / 3.0).collect();
    let visible = dark(&visible, w);
    let infrared = dark(&ir.data[lo * w..hi * w].iter().map(|&v| log(v)).collect::<Vec<_>>(), w);
    let inside = &visible[(from - lo) * w..(to - lo) * w];
    let mut depths: Vec<f32> = inside.iter().filter(|&&v| v < 0.0).map(|v| -v).collect();
    if depths.is_empty() {
        return None;
    }
    let middle = depths.len() / 2;
    let cut = 4.0 * 1.4826 * *depths.select_nth_unstable_by(middle, f32::total_cmp).1;
    // The rim of the window is darker than any dust, in both, and says
    // nothing of the place along it: only film all around counts.
    let lines = &ir.data[lo * w..hi * w];
    let mut light: Vec<u16> = lines.iter().step_by(7).copied().collect();
    let clear = light.len() * 9 / 10;
    let lit = *light.select_nth_unstable(clear).1 / 2;
    let on_film = |i: usize| {
        let (x, y) = ((i % w) as i64, (i / w + from - lo) as i64);
        [(-RIM, 0), (RIM, 0), (0, -RIM), (0, RIM)].iter().all(|(dx, dy)| {
            lines[(y + dy).clamp(0, (hi - lo) as i64 - 1) as usize * w + (x + dx).clamp(0, w as i64 - 1) as usize] > lit
        })
    };
    let mut places: Vec<(f32, usize)> = inside.iter().enumerate().filter(|&(i, v)| *v < -cut && on_film(i)).map(|(i, &v)| (v.max(-1.5), i)).collect();
    if places.len() < PLACES.0 {
        return None;
    }
    if places.len() > PLACES.1 {
        places.select_nth_unstable_by(PLACES.1, |a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        places.truncate(PLACES.1);
        places.sort_unstable_by_key(|p| p.1);
    }
    let score = |dy: i64, dx: i64| -> f64 {
        places.iter().map(|&(v, i)| {
            let y = ((i / w + from - lo) as i64 + dy).clamp(0, (hi - lo) as i64 - 1) as usize;
            let x = ((i % w) as i64 + dx).clamp(0, w as i64 - 1) as usize;
            v as f64 * infrared[y * w + x].max(-1.5) as f64
        }).sum()
    };
    let scores: Vec<(f64, i64, i64)> = (-ry..=ry).flat_map(|dy| (-rx..=rx).map(move |dx| (dy, dx))).map(|(dy, dx)| (score(dy, dx), dy, dx)).collect();
    let &(top, y, x) = scores.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    let mut all: Vec<f64> = scores.iter().map(|s| s.0).collect();
    all.sort_unstable_by(f64::total_cmp);
    // An edge of the picture is as dark all along it: a match has to fall off
    // both ways, and not to lie at the end of the search.
    let beside = |far: &dyn Fn(i64, i64) -> bool| scores.iter().filter(|s| far(s.1, s.2)).fold(0.0, |m: f64, s| m.max(s.0));
    let sure = top > 2.0 * all[all.len() / 2].max(1e-9)
        && y.abs() < ry && x.abs() < rx
        && beside(&|dy, _| (dy - y).abs() > 3) < 0.8 * top
        && beside(&|_, dx| (dx - x).abs() > 3) < 0.8 * top;
    sure.then_some((y, x))
}

/// Lay the infrared pass of an 8200i on its color pass by the dust in both;
/// the lines and pixels it lay aside.
pub fn by_the_dust(ir: &mut Plane, color: &Plane) -> (i64, i64) {
    if ir.resolution < LEAST_DPI || (ir.width, ir.height) != (color.width, color.height) || ir.width == 0 {
        return (0, 0);
    }
    let block = BLOCK * ir.resolution as usize / 3600;
    let found: Vec<(i64, i64)> = (0..ir.height / block).into_par_iter().filter_map(|b| dust_of(ir, color, b * block, (b + 1) * block)).collect();
    let middle = |of: fn(&(i64, i64)) -> i64| {
        let mut v: Vec<i64> = found.iter().map(of).collect();
        v.sort_unstable();
        v.get(v.len() / 2).copied().unwrap_or(0)
    };
    let (dy, dx) = (middle(|f| f.0), middle(|f| f.1));
    // One film under one sensor: the blocks have to agree.
    let agree = found.iter().filter(|f| (f.0 - dy).abs() <= 1 && (f.1 - dx).abs() <= 1).count();
    if (dy, dx) == (0, 0) || agree < 2 || 2 * agree <= found.len() {
        return (0, 0);
    }
    let (w, h, before) = (ir.width, ir.height as i64, std::mem::take(&mut ir.data));
    ir.data = vec![0; before.len()];
    ir.data.par_chunks_exact_mut(w).enumerate().for_each(|(y, out)| {
        let line = &before[(y as i64 + dy).clamp(0, h - 1) as usize * w..][..w];
        for (x, v) in out.iter_mut().enumerate() {
            *v = line[(x as i64 + dx).clamp(0, w as i64 - 1) as usize];
        }
    });
    (dy, dx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(width: usize, height: usize, resolution: u32, gray: bool, at: impl Fn(f64, f64) -> f64) -> Plane {
        let samples = if gray { 1 } else { 3 };
        let data = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| std::iter::repeat_n((at(x as f64, y as f64) * 40000.0).round() as u16, samples)).collect();
        Plane { width, height, resolution, gray, data }
    }

    /// A grain that is the same each time, -1 to 1.
    fn grain(x: f64, y: f64) -> f64 {
        let n = (x as u64).wrapping_mul(0x9E37_79B9).wrapping_add((y as u64).wrapping_mul(0x85EB_CA6B)).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        (n >> 40) as f64 / (1u64 << 23) as f64 - 1.0
    }

    /// A window of film from 100 to 500, its edges three pixels soft.
    fn window(x: f64) -> f64 {
        ((x - 98.5) / 3.0).clamp(0.02, 1.0).min(((501.5 - x) / 3.0).clamp(0.02, 1.0))
    }

    #[test]
    fn laid_across_by_the_edges_of_the_window() {
        // The infrared a little smaller: 1.6 pixels before, 0.6 after.
        let seen = |x: f64| x + 1.6 - 2.2 * (x - 100.0) / 400.0;
        let scratch = |x: f64| if (299.0..=302.0).contains(&x) { 0.5 } else { 1.0 };
        for resolution in [3600, 1200] {
            let lines = BLOCK * resolution as usize / 3600 * 4;
            let color = plane(600, lines, resolution, false, |x, _| window(x) * 0.4);
            let truth = plane(600, lines, resolution, true, |x, _| window(x) * 0.9 * scratch(x));
            let mut ir = plane(600, lines, resolution, true, |x, _| window(seen(x)) * 0.9 * scratch(seen(x)));
            let off = |ir: &Plane| ir.data[..600].iter().zip(&truth.data).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>();
            let before = off(&ir);
            assert!(by_the_window(&mut ir, &color), "{resolution}");
            assert!(off(&ir) * 3 < before, "{resolution}: {} of {before}", off(&ir));
        }
    }

    #[test]
    fn without_edges_it_stays() {
        let lines = 4 * BLOCK;
        let edges = |lines: usize, resolution: u32, color: fn(f64) -> f64, ir: fn(f64) -> f64| {
            let (color, mut ir) = (plane(600, lines, resolution, false, |x, _| color(x)), plane(600, lines, resolution, true, |x, _| ir(x)));
            let before = ir.data.clone();
            let moved = by_the_window(&mut ir, &color);
            assert!(!moved && ir.data == before);
        };
        // Film up to the line's ends, edges too far apart, two blocks only,
        // a preview, no film.
        edges(lines, 3600, |_| 0.5, |_| 0.9);
        edges(lines, 3600, window, |x| window(x + 9.0));
        edges(2 * BLOCK, 3600, window, window);
        edges(lines, 600, window, window);
        edges(lines, 3600, |_| 0.0, |_| 0.0);
    }

    /// Specks of dust, as they lie on the color.
    fn specks(x: f64, y: f64) -> f64 {
        let (i, j) = ((x / 61.0).floor(), (y / 53.0).floor());
        let (cx, cy) = (61.0 * i + 30.0 + 20.0 * grain(i, j), 53.0 * j + 26.0 + 17.0 * grain(j, i + 7.0));
        if (x - cx).powi(2) + (y - cy).powi(2) < 12.0 { 0.45 } else { 1.0 }
    }

    /// The rim of the window, as dark in both.
    fn rim(x: f64) -> f64 {
        if x < 12.0 { 0.03 } else { 1.0 }
    }

    #[test]
    fn laid_by_the_dust() {
        let picture = |x: f64, y: f64| 0.3 + 0.1 * (x / 40.0).sin() * (y / 55.0).cos() + 0.01 * grain(x, y);
        let (w, h) = (700, 3 * BLOCK + 50);
        let color = plane(w, h, 3600, false, |x, y| picture(x, y) * specks(x, y) * rim(x));
        for (dy, dx) in [(2.0, -1.0), (-3.0, 2.0), (0.0, 0.0)] {
            let mut ir = plane(w, h, 3600, true, |x, y| (0.9 + 0.005 * grain(y, x)) * specks(x - dx, y - dy) * rim(x - dx));
            assert_eq!(by_the_dust(&mut ir, &color), (dy as i64, dx as i64));
            // A speck is where the color has it.
            let dust = (0..w * h).filter(|i| i % w > 20 && i % w < w - 20 && i / w > 20 && i / w < h - 20 && specks((i % w) as f64, (i / w) as f64) < 1.0);
            assert!(dust.clone().count() > 1000 && dust.clone().all(|i| ir.data[i] < 20000));
        }
        // Clean film: the rim and the grain say nothing of the place.
        let color = plane(w, h, 3600, false, |x, y| picture(x, y) * rim(x));
        let mut ir = plane(w, h, 3600, true, |x, y| (0.9 + 0.005 * grain(y, x)) * rim(x - 2.0));
        let before = ir.data.clone();
        assert_eq!(by_the_dust(&mut ir, &color), (0, 0));
        assert_eq!(ir.data, before);
        // Nothing at all in the color.
        let empty = plane(w, h, 3600, false, |_, _| 0.5);
        assert_eq!(by_the_dust(&mut ir, &empty), (0, 0));
        // Images of two sizes, or too coarse.
        let small = plane(40, 40, 600, true, |_, _| 1.0);
        assert_eq!(by_the_dust(&mut ir, &small), (0, 0));
        let mut coarse = plane(40, 40, 600, true, |_, _| 1.0);
        assert_eq!(by_the_dust(&mut coarse, &small), (0, 0));
    }

    /// Times on a whole holder of a 135i, and on a frame of an 8200i.
    #[test]
    #[ignore = "times, to run in release"]
    fn speed() {
        let time = |what: &str, f: &mut dyn FnMut()| {
            let began = std::time::Instant::now();
            f();
            println!("{what}: {:.2?}", began.elapsed());
        };
        // The same edges, farther apart.
        let holder = |x: f64| ((x - 980.0) / 3.0).min((4400.0 - x) / 3.0).clamp(0.02, 1.0);
        let (color, mut ir) = (plane(5256, 36175, 3600, false, |x, _| holder(x) * 0.4), plane(5256, 36175, 3600, true, |x, _| holder(x + 1.0) * 0.9));
        time("by the window", &mut || assert!(by_the_window(&mut ir, &color)));
        let (color, mut ir) = (plane(4980, 3415, 3600, false, |x, y| (0.3 + 0.01 * grain(x, y)) * specks(x, y)), plane(4980, 3415, 3600, true, |x, y| (0.9 + 0.005 * grain(y, x)) * specks(x, y - 1.0)));
        time("by the dust", &mut || assert_eq!(by_the_dust(&mut ir, &color), (1, 0)));
    }
}
