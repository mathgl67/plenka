// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Image filters shared by the processing: box means, the guided filter,
//! running min/max, quantiles, and masks (dilation, inpainting).
//! Rows are filtered in parallel; columns summed down directly, those of the
//! running min/max by transposing.

use crate::simd::{self, versions};
use crate::stop::{Stop, Stopped};
use rayon::prelude::*;

/// Apply `f(scratch, row)` to every row of `data`, in parallel; each
/// worker makes its scratch space with `init`.
fn par_rows<S, I: Fn() -> S + Sync + Send, F: Fn(&mut S, &mut [f32]) + Sync + Send>(data: &mut [f32], width: usize, init: I, f: F) {
    if width == 0 {
        return;
    }
    data.par_chunks_mut(width).for_each_init(init, |scratch, row| f(scratch, row));
}

/// `src` (`w` x `h`) transposed, by blocks (`h` x `w`), the destination's
/// rows in parallel.
fn transpose(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    const B: usize = 64;
    let mut dst = vec![0.0f32; w * h];
    if w == 0 || h == 0 {
        return dst;
    }
    dst.par_chunks_mut(B * h).enumerate().for_each(|(block, rows)| {
        let bx = block * B;
        let xs = rows.len() / h;
        for by in (0..h).step_by(B) {
            for y in by..(by + B).min(h) {
                for x in 0..xs {
                    rows[x * h + y] = src[y * w + bx + x];
                }
            }
        }
    });
    dst
}

/// Running min or max of radius `r` along a line (van Herk / Gil-Werman),
/// edges padded with the neutral value.
fn minmax_line<const MAX: bool>(line: &mut [f32], r: usize, ext: &mut Vec<f32>, g: &mut Vec<f32>, hh: &mut Vec<f32>) {
    let n = line.len();
    let k = 2 * r + 1;
    let pad = if MAX { f32::NEG_INFINITY } else { f32::INFINITY };
    let op = |a: f32, b: f32| if MAX { a.max(b) } else { a.min(b) };
    let len = (n + 2 * r).div_ceil(k) * k;
    ext.clear();
    ext.resize(len, pad);
    ext[r..r + n].copy_from_slice(line);
    g.resize(len, 0.0);
    hh.resize(len, 0.0);
    for b in (0..len).step_by(k) {
        g[b] = ext[b];
        for i in b + 1..b + k {
            g[i] = op(g[i - 1], ext[i]);
        }
        hh[b + k - 1] = ext[b + k - 1];
        for i in (b..b + k - 1).rev() {
            hh[i] = op(hh[i + 1], ext[i]);
        }
    }
    for (i, v) in line.iter_mut().enumerate() {
        *v = op(hh[i], g[i + k - 1]);
    }
}

/// Below this radius a min or max is taken over the window itself, many
/// pixels at once; above, by [`minmax_line`].
const DIRECT_MINMAX: usize = 8;

versions! {
    /// `out[x]`: the min (or max) of `ext[x..x + k]`.
    fn minmax_direct(out: &mut [f32], ext: &[f32], k: usize, max: bool) {
        out.copy_from_slice(&ext[..out.len()]);
        for j in 1..k {
            let e = &ext[j..j + out.len()];
            if max {
                out.iter_mut().zip(e).for_each(|(o, e)| *o = o.max(*e));
            } else {
                out.iter_mut().zip(e).for_each(|(o, e)| *o = o.min(*e));
            }
        }
    }
}

versions! {
    /// `out` (a row) the min (or max) of the rows of `src` (`w` wide) from
    /// `a` to `b` (excluded).
    fn minmax_down(out: &mut [f32], src: &[f32], w: usize, a: usize, b: usize, max: bool) {
        out.copy_from_slice(&src[a * w..a * w + w]);
        for y in a + 1..b {
            let s = &src[y * w..y * w + w];
            if max {
                out.iter_mut().zip(s).for_each(|(o, s)| *o = o.max(*s));
            } else {
                out.iter_mut().zip(s).for_each(|(o, s)| *o = o.min(*s));
            }
        }
    }
}

fn minmax_rows(data: &mut [f32], w: usize, r: usize, max: bool) {
    let level = simd::level();
    if r <= DIRECT_MINMAX {
        let pad = if max { f32::NEG_INFINITY } else { f32::INFINITY };
        par_rows(data, w, Vec::new, |ext: &mut Vec<f32>, row| {
            ext.clear();
            ext.resize(w + 2 * r, pad);
            ext[r..r + w].copy_from_slice(row);
            minmax_direct(level, row, ext, 2 * r + 1, max);
        });
    } else if max {
        par_rows(data, w, || (Vec::new(), Vec::new(), Vec::new()), |(e, g, h), row| minmax_line::<true>(row, r, e, g, h));
    } else {
        par_rows(data, w, || (Vec::new(), Vec::new(), Vec::new()), |(e, g, h), row| minmax_line::<false>(row, r, e, g, h));
    }
}

/// Square min (erosion) or max (dilation) filter of radius `r`.
pub(crate) fn minmax2d(data: Vec<f32>, w: usize, h: usize, r: usize, max: bool) -> Vec<f32> {
    let mut d = data;
    minmax_rows(&mut d, w, r, max);
    if r > DIRECT_MINMAX || w == 0 {
        let mut t = transpose(&d, w, h);
        minmax_rows(&mut t, h, r, max);
        return transpose(&t, h, w);
    }
    // Down the columns, each output row from the rows around it.
    let level = simd::level();
    let mut out = vec![0.0f32; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| minmax_down(level, row, &d, w, y.saturating_sub(r), (y + r + 1).min(h), max));
    out
}

versions! {
    /// The box means of radius `r` along `row`, from its running sums
    /// (f64, in `prefix`): the edges' windows cut, the inside's whole.
    fn box_row(row: &mut [f32], r: usize, prefix: &mut [f64]) {
        let w = row.len();
        for i in 0..w {
            prefix[i + 1] = prefix[i] + row[i] as f64;
        }
        let edge = |i: usize| -> f32 {
            let (a, b) = (i.saturating_sub(r), (i + r + 1).min(w));
            ((prefix[b] - prefix[a]) / (b - a) as f64) as f32
        };
        if w <= 2 * r {
            row.iter_mut().enumerate().for_each(|(i, v)| *v = edge(i));
            return;
        }
        let n = (2 * r + 1) as f64;
        let (hi, lo) = (&prefix[2 * r + 1..w + 1], &prefix[..w - 2 * r]);
        for ((v, hi), lo) in row[r..w - r].iter_mut().zip(hi).zip(lo) {
            *v = ((hi - lo) / n) as f32;
        }
        for i in (0..r).chain(w - r..w) {
            row[i] = edge(i);
        }
    }
}

fn box_rows(data: &mut [f32], w: usize, r: usize) {
    let level = simd::level();
    par_rows(data, w, || vec![0f64; w + 1], |prefix, row| box_row(level, row, r, prefix));
}

/// Columns of a box mean taken at a time: the rows read are long enough for
/// the memory (narrower blocks, more of them at once, are slower).
const BOX_BLOCK: usize = 512;

/// Where the blocks of columns of [`box_cols`] write: each its own columns.
struct Columns(*mut f32);
// SAFETY: each block writes its own columns of the output, which outlives
// the parallel loop.
unsafe impl Sync for Columns {}

versions! {
    /// The box means down the columns `x0..x0 + bw` of `src` (`w` x `h`),
    /// into `out` (same size): running sums of each column (f64), kept
    /// for the last `2r + 2` rows in `ring`.
    fn box_block(out: &Columns, src: &[f32], w: usize, h: usize, r: usize, x0: usize, bw: usize, ring: &mut Vec<f64>) {
        let m = 2 * r + 2;
        ring.clear();
        ring.resize(m * bw, 0.0);
        let mut have = 0;
        for y in 0..h {
            let (a, b) = (y.saturating_sub(r), (y + r + 1).min(h));
            while have < b {
                let (cur, next) = ((have % m) * bw, ((have + 1) % m) * bw);
                let s = &src[have * w + x0..have * w + x0 + bw];
                for j in 0..bw {
                    ring[next + j] = ring[cur + j] + s[j] as f64;
                }
                have += 1;
            }
            let (pb, pa, n) = ((b % m) * bw, (a % m) * bw, (b - a) as f64);
            // SAFETY: row y, columns x0..x0 + bw: this block's alone.
            let o = unsafe { std::slice::from_raw_parts_mut(out.0.add(y * w + x0), bw) };
            for j in 0..bw {
                o[j] = ((ring[pb + j] - ring[pa + j]) / n) as f32;
            }
        }
    }
}

/// The box means of `src` (`w` x `h`) down its columns: each value's
/// running sums as [`box_rows`] takes them along a row.
fn box_cols(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let level = simd::level();
    let mut out = vec![0.0f32; w * h];
    let cols = Columns(out.as_mut_ptr());
    (0..w.div_ceil(BOX_BLOCK)).into_par_iter().for_each_init(Vec::new, |ring, b| {
        let x0 = b * BOX_BLOCK;
        box_block(level, &cols, src, w, h, r, x0, BOX_BLOCK.min(w - x0), ring);
    });
    out
}

/// Mean over a square of side `2r + 1` around each pixel, edges averaged
/// over what is inside: running sums along rows, then along columns.
pub(crate) fn box_mean_vec(data: Vec<f32>, w: usize, h: usize, r: usize) -> Vec<f32> {
    box_mean_until(data, w, h, r, Stop::NEVER).expect("never stopped")
}

/// [`box_mean_vec`], given up once `stop` says so (between its passes).
fn box_mean_until(data: Vec<f32>, w: usize, h: usize, r: usize, stop: Stop) -> Result<Vec<f32>, Stopped> {
    let mut d = data;
    box_rows(&mut d, w, r);
    stop.check()?;
    let out = box_cols(&d, w, h, r);
    stop.check()?;
    Ok(out)
}

/// Mean over a square of side `2r + 1` around each pixel of `v`, `w` x
/// `h` (see [`box_mean_vec`]).
pub(crate) fn box_mean(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    box_mean_vec(v.to_vec(), w, h, r)
}

/// Windows of a row summed at once by [`window_row`].
const LANES: usize = 16;

versions! {
    /// `out[i]`: the mean of `src`'s window of side `2r + 1` around `i`,
    /// what is inside the row; each window summed in order (f64).
    fn window_row(out: &mut [f32], src: &[f32], r: usize) {
        let w = src.len();
        let edge = |i: usize| -> f32 {
            let (a, b) = (i.saturating_sub(r), (i + r + 1).min(w));
            (src[a..b].iter().map(|&x| x as f64).sum::<f64>() / (b - a) as f64) as f32
        };
        let n = 2 * r + 1;
        if w < n {
            out.iter_mut().enumerate().for_each(|(i, o)| *o = edge(i));
            return;
        }
        // Whole windows (i from r to w - r), LANES at once, each its own
        // sum in the same order as `edge`'s (from -0.0, as `sum` starts).
        let mut i = r;
        while i + LANES <= w - r {
            let mut acc = [-0.0f64; LANES];
            for k in 0..n {
                let s: &[f32; LANES] = src[i - r + k..i - r + k + LANES].try_into().expect("LANES values");
                for l in 0..LANES {
                    acc[l] += s[l] as f64;
                }
            }
            for l in 0..LANES {
                out[i + l] = (acc[l] / n as f64) as f32;
            }
            i += LANES;
        }
        for i in (0..r).chain(i..w) {
            out[i] = edge(i);
        }
    }
}

versions! {
    /// `out` (a row) the mean of the rows of `src` (`w` wide) from `a` to
    /// `b` (excluded), each column summed down in order (f64), in `acc`.
    fn window_down(out: &mut [f32], src: &[f32], w: usize, a: usize, b: usize, acc: &mut Vec<f64>) {
        const BLOCK: usize = 512;
        acc.clear();
        acc.resize(BLOCK, 0.0);
        let n = (b - a) as f64;
        for x0 in (0..w).step_by(BLOCK) {
            let bw = BLOCK.min(w - x0);
            let acc = &mut acc[..bw];
            acc.fill(-0.0);
            for y in a..b {
                let s = &src[y * w + x0..y * w + x0 + bw];
                acc.iter_mut().zip(s).for_each(|(c, s)| *c += *s as f64);
            }
            out[x0..x0 + bw].iter_mut().zip(acc.iter()).for_each(|(o, c)| *o = (c / n) as f32);
        }
    }
}

/// Each value of `data`'s rows (`w` wide) the mean of its window of side
/// `2r + 1`, what is inside the row: summed over the window itself, so a
/// value depends on its window alone, not on where the row starts (a part
/// of a frame, with `r` more pixels around, gives the frame's values).
fn window_rows(data: &mut [f32], w: usize, r: usize) {
    let level = simd::level();
    par_rows(data, w, || vec![0f32; w], |copy, row| {
        copy.copy_from_slice(row);
        window_row(level, row, copy, r);
    });
}

/// The window means of [`window_rows`] down the columns of `src` (`w` x
/// `h`).
fn window_cols(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let level = simd::level();
    let mut out = vec![0.0f32; w * h];
    if w > 0 {
        out.par_chunks_mut(w).enumerate().for_each_init(Vec::new, |acc, (y, row)| window_down(level, row, src, w, y.saturating_sub(r), (y + r + 1).min(h), acc));
    }
    out
}

/// Mean over a square of side `2r + 1` around each pixel, edges averaged
/// over what is inside, each from its own window ([`window_rows`]); given up
/// once `stop` says so (between its passes).
fn window_mean_until(data: Vec<f32>, w: usize, h: usize, r: usize, stop: Stop) -> Result<Vec<f32>, Stopped> {
    let mut d = data;
    window_rows(&mut d, w, r);
    stop.check()?;
    let out = window_cols(&d, w, h, r);
    stop.check()?;
    Ok(out)
}

/// How strongly a filter acts: the same everywhere, or by pixel (the masks').
#[derive(Clone, Copy, Debug)]
pub enum Strength<'a> {
    Even(f32),
    Each(&'a [f32]),
}

impl Strength<'_> {
    pub(crate) fn at(&self, i: usize) -> f32 {
        match self {
            Strength::Even(v) => *v,
            Strength::Each(v) => v[i],
        }
    }
}

/// Guided filter of `p` by `guide`, radius `r`, edge threshold `eps`; given
/// up once `stop` says so (between the passes of its box means). Its box
/// means are each window's ([`window_mean_until`]): a part of a frame with
/// `2r` more pixels around gives the frame's values.
pub(crate) fn guided_until(guide: &[f32], p: &[f32], w: usize, h: usize, r: usize, eps: f32, stop: Stop) -> Result<Vec<f32>, Stopped> {
    if let Some(out) = stop.accel(w * h).and_then(|g| g.guided(guide, p, w, h, r, eps)) {
        stop.check()?;
        return Ok(out);
    }
    // Guided by itself (the grain): the input's means are the guide's.
    let alone = std::ptr::eq(guide, p);
    let ((mean_i, mean_p), (corr_ip, corr_ii)) = rayon::join(
        || rayon::join(|| window_mean_until(guide.to_vec(), w, h, r, stop), || if alone { Ok(Vec::new()) } else { window_mean_until(p.to_vec(), w, h, r, stop) }),
        || {
            rayon::join(
                || if alone { Ok(Vec::new()) } else { window_mean_until(guide.par_iter().zip(p).map(|(i, p)| i * p).collect(), w, h, r, stop) },
                || window_mean_until(guide.par_iter().map(|i| i * i).collect(), w, h, r, stop),
            )
        },
    );
    let (mean_i, mean_p, corr_ip, corr_ii) = (mean_i?, mean_p?, corr_ip?, corr_ii?);
    let (mean_p, corr_ip) = if alone { (&mean_i, &corr_ii) } else { (&mean_p, &corr_ip) };
    let (a, b): (Vec<f32>, Vec<f32>) = (&mean_i, mean_p, corr_ip, &corr_ii)
        .into_par_iter()
        .map(|(mi, mp, cip, cii)| {
            let a = (cip - mi * mp) / ((cii - mi * mi).max(0.0) + eps);
            (a, mp - a * mi)
        })
        .unzip();
    let (a, b) = rayon::join(|| window_mean_until(a, w, h, r, stop), || window_mean_until(b, w, h, r, stop));
    let (a, b) = (a?, b?);
    Ok((a, b, guide).into_par_iter().map(|(a, b, g)| a * g + b).collect())
}

/// The `q` quantile (0..1) of `samples`: the value of that rank in their
/// total order (selected, not sorted: the same value).
pub(crate) fn percentile(samples: &[f32], q: f64) -> f32 {
    let mut v = samples.to_vec();
    if v.is_empty() {
        return 0.0;
    }
    let k = ((v.len() - 1) as f64 * q).round() as usize;
    *v.select_nth_unstable_by(k, |a, b| a.total_cmp(b)).1
}

/// Inpaint masked pixels (mask != 0) from the outside in ("onion
/// peel"): each round, every masked pixel touching known pixels takes the
/// mean of its known 8-neighbours (diagonals weighted 1/sqrt 2) and becomes
/// known for the next round. The fill stays local, so a defect over an
/// edge takes each side's value instead of a blur of both.
pub fn fill(data: &mut [f32], w: usize, h: usize, mask: &[u8]) {
    assert!(data.len() == w * h && mask.len() == w * h, "{} values and a mask of {} for a {w} x {h} frame", data.len(), mask.len());
    let mut todo: Vec<usize> = (0..w * h).filter(|&i| mask[i] != 0).collect();
    let mut known: Vec<bool> = mask.iter().map(|&m| m == 0).collect();
    const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let mut updates: Vec<(usize, f32)> = Vec::new();
    while !todo.is_empty() {
        updates.clear();
        todo.retain(|&i| {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            let (mut sum, mut wsum) = (0f32, 0f32);
            for (dx, dy, wt) in [(-1, 0, 1.0), (1, 0, 1.0), (0, -1, 1.0), (0, 1, 1.0), (-1, -1, D), (1, -1, D), (-1, 1, D), (1, 1, D)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                    let j = ny as usize * w + nx as usize;
                    if known[j] {
                        sum += wt * data[j];
                        wsum += wt;
                    }
                }
            }
            if wsum > 0.0 {
                updates.push((i, sum / wsum));
                false
            } else {
                true
            }
        });
        if updates.is_empty() {
            break; // nothing known anywhere: leave the rest
        }
        for &(i, v) in &updates {
            data[i] = v;
            known[i] = true;
        }
    }
}

/// Dilate a 0/255 mask by a square of radius `r`.
pub fn dilate_mask(mask: &[u8], w: usize, h: usize, r: usize) -> Vec<u8> {
    let m: Vec<f32> = mask.par_iter().map(|&v| v as f32).collect();
    minmax2d(m, w, h, r, true).par_iter().map(|&v| if v > 0.0 { 255 } else { 0 }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(i: usize) -> f32 {
        ((i * 2654435761) % 1000) as f32 / 1000.0
    }

    #[test]
    fn minmax_matches_naive() {
        let line: Vec<f32> = (0..37).map(|i| noise(i * 7)).collect();
        for r in [1, 2, 5] {
            let mut got = line.clone();
            minmax_line::<false>(&mut got, r, &mut Vec::new(), &mut Vec::new(), &mut Vec::new());
            for i in 0..line.len() {
                let want = line[i.saturating_sub(r)..(i + r + 1).min(line.len())].iter().cloned().fold(f32::INFINITY, f32::min);
                assert_eq!(got[i], want);
            }
        }
    }

    #[test]
    fn box_mean_matches_naive() {
        let (w, h) = (23, 17);
        let v: Vec<f32> = (0..w * h).map(|i| noise(i * 13)).collect();
        for r in [1, 3, 30] {
            let got = box_mean(&v, w, h, r);
            for y in 0..h {
                for x in 0..w {
                    let (xs, ys) = (x.saturating_sub(r)..(x + r + 1).min(w), y.saturating_sub(r)..(y + r + 1).min(h));
                    let n = (xs.len() * ys.len()) as f32;
                    let want: f32 = ys.flat_map(|yy| xs.clone().map(move |xx| (xx, yy))).map(|(xx, yy)| v[yy * w + xx]).sum::<f32>() / n;
                    assert!((got[y * w + x] - want).abs() < 1e-5, "r {r} at {x},{y}");
                }
            }
        }
    }

    /// The window means as they were taken before, by transposing:
    /// rows, then columns, each window summed in order (f64).
    fn window_mean_before(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
        let line = |src: &[f32]| -> Vec<f32> {
            let n = src.len();
            (0..n)
                .map(|i| {
                    let (a, b) = (i.saturating_sub(r), (i + r + 1).min(n));
                    (src[a..b].iter().map(|&x| x as f64).sum::<f64>() / (b - a) as f64) as f32
                })
                .collect()
        };
        let rows: Vec<f32> = v.chunks(w).flat_map(line).collect();
        let cols: Vec<Vec<f32>> = (0..w).map(|x| line(&(0..h).map(|y| rows[y * w + x]).collect::<Vec<_>>())).collect();
        (0..w * h).map(|i| cols[i % w][i / w]).collect()
    }

    /// The box means as they were taken before: running sums (f64) along
    /// the rows, then along the columns.
    fn box_mean_before(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
        let line = |src: &[f32]| -> Vec<f32> {
            let n = src.len();
            let mut p = vec![0f64; n + 1];
            for i in 0..n {
                p[i + 1] = p[i] + src[i] as f64;
            }
            (0..n)
                .map(|i| {
                    let (a, b) = (i.saturating_sub(r), (i + r + 1).min(n));
                    ((p[b] - p[a]) / (b - a) as f64) as f32
                })
                .collect()
        };
        let rows: Vec<f32> = v.chunks(w).flat_map(line).collect();
        let cols: Vec<Vec<f32>> = (0..w).map(|x| line(&(0..h).map(|y| rows[y * w + x]).collect::<Vec<_>>())).collect();
        (0..w * h).map(|i| cols[i % w][i / w]).collect()
    }

    fn bits(v: &[f32]) -> Vec<u32> {
        v.iter().map(|x| x.to_bits()).collect()
    }

    /// Sizes around the vector widths and the window sides.
    const SIZES: [(usize, usize); 6] = [(1, 1), (3, 2), (17, 5), (40, 33), (67, 19), (130, 70)];

    #[test]
    fn the_means_are_those_taken_before() {
        for (w, h) in SIZES {
            let v: Vec<f32> = (0..w * h).map(|i| noise(i * 31 + 7) * 3.0 - 1.0).collect();
            for r in [0, 1, 2, 6, 9, 40] {
                assert_eq!(bits(&window_mean_until(v.clone(), w, h, r, Stop::NEVER).unwrap()), bits(&window_mean_before(&v, w, h, r)), "window {w} x {h}, r {r}");
                assert_eq!(bits(&box_mean(&v, w, h, r)), bits(&box_mean_before(&v, w, h, r)), "box {w} x {h}, r {r}");
            }
        }
    }

    #[test]
    fn every_level_takes_the_same_means() {
        let (w, h) = (75, 9);
        let v: Vec<f32> = (0..w * h).map(|i| noise(i * 17 + 3)).collect();
        for r in [0, 2, 6, 40] {
            let (mut row0, mut down0, mut box0) = (vec![0.0; w], vec![0.0; w], vec![0.0; w * h]);
            window_row(simd::Level::SCALAR, &mut row0, &v[..w], r);
            window_down(simd::Level::SCALAR, &mut down0, &v, w, 1, (2 + r).min(h), &mut Vec::new());
            box_block(simd::Level::SCALAR, &Columns(box0.as_mut_ptr()), &v, w, h, r, 3, 32, &mut Vec::new());
            for l in simd::available() {
                let (mut row, mut down, mut bx) = (vec![0.0; w], vec![0.0; w], vec![0.0; w * h]);
                window_row(l, &mut row, &v[..w], r);
                window_down(l, &mut down, &v, w, 1, (2 + r).min(h), &mut Vec::new());
                box_block(l, &Columns(bx.as_mut_ptr()), &v, w, h, r, 3, 32, &mut Vec::new());
                assert_eq!((bits(&row), bits(&down), bits(&bx)), (bits(&row0), bits(&down0), bits(&box0)), "{l}, r {r}");
            }
        }
    }

    #[test]
    fn min_and_max_are_those_taken_before() {
        for (w, h) in SIZES {
            let v: Vec<f32> = (0..w * h).map(|i| noise(i * 13 + 1)).collect();
            for r in [0, 1, 3, DIRECT_MINMAX, DIRECT_MINMAX + 1, 30] {
                for max in [false, true] {
                    let got = minmax2d(v.clone(), w, h, r, max);
                    let want: Vec<f32> = (0..w * h)
                        .map(|i| {
                            let (x, y) = (i % w, i / w);
                            let v = &v;
                            let it = (y.saturating_sub(r)..(y + r + 1).min(h)).flat_map(|yy| (x.saturating_sub(r)..(x + r + 1).min(w)).map(move |xx| v[yy * w + xx]));
                            if max { it.fold(f32::NEG_INFINITY, f32::max) } else { it.fold(f32::INFINITY, f32::min) }
                        })
                        .collect();
                    assert_eq!(got, want, "{w} x {h}, r {r}, max {max}");
                }
            }
        }
        let ext: Vec<f32> = (0..90).map(|i| noise(i * 5)).collect();
        for max in [false, true] {
            let mut want = vec![0.0; 80];
            minmax_direct(simd::Level::SCALAR, &mut want, &ext, 11, max);
            for l in simd::available() {
                let mut got = vec![0.0; 80];
                minmax_direct(l, &mut got, &ext, 11, max);
                assert_eq!(got, want, "{l}");
            }
        }
    }

    #[test]
    fn quantiles() {
        assert_eq!(percentile(&[], 0.5), 0.0);
        let v = [5.0, 1.0, 4.0, 2.0, 3.0];
        assert_eq!((percentile(&v, 0.0), percentile(&v, 0.5), percentile(&v, 1.0)), (1.0, 3.0, 5.0));
    }

    #[test]
    fn a_mask_grows_and_holes_fill() {
        let (w, h) = (9, 7);
        let mut mask = vec![0u8; w * h];
        mask[3 * w + 4] = 255;
        let grown = dilate_mask(&mask, w, h, 1);
        assert_eq!(grown.iter().filter(|&&m| m == 255).count(), 9);
        // A flat field with a hole under the mask: filled with its level.
        let mut data = vec![0.5f32; w * h];
        grown.iter().enumerate().filter(|(_, m)| **m != 0).for_each(|(i, _)| data[i] = 9.0);
        fill(&mut data, w, h, &grown);
        assert!(data.iter().all(|&v| (v - 0.5).abs() < 1e-6));
    }
}
