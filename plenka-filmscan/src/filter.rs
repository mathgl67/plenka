// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Image filters shared by the processing: box means, the guided filter,
//! running min/max, quantiles, and masks (dilation, inpainting).
//! Rows are filtered in parallel, columns down directly, many at a time.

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

/// The lesser of two values, or the greater.
#[inline(always)]
fn pick<const MAX: bool>(a: f32, b: f32) -> f32 {
    if MAX { a.max(b) } else { a.min(b) }
}

/// What changes no min, or no max.
const fn neutral(max: bool) -> f32 {
    if max { f32::NEG_INFINITY } else { f32::INFINITY }
}

/// The min or max of radius `r` along `row`: of 2 values, then of 4, 8…
/// from those before, up to half the window at least; two of these make a
/// window. `ext`, `next`: scratch.
#[inline(always)]
fn along_row<const MAX: bool>(row: &mut [f32], r: usize, ext: &mut Vec<f32>, next: &mut Vec<f32>) {
    let (w, k) = (row.len(), 2 * r + 1);
    ext.clear();
    ext.resize(w + 2 * r, neutral(MAX));
    ext[r..r + w].copy_from_slice(row);
    next.resize(w + 2 * r, 0.0);
    let (mut held, mut n) = (1, w + 2 * r);
    while 2 * held <= k {
        n -= held;
        for ((o, a), b) in next[..n].iter_mut().zip(&ext[..n]).zip(&ext[held..held + n]) {
            *o = pick::<MAX>(*a, *b);
        }
        std::mem::swap(ext, next);
        held *= 2;
    }
    for ((o, a), b) in row.iter_mut().zip(&ext[..w]).zip(&ext[k - held..k - held + w]) {
        *o = pick::<MAX>(*a, *b);
    }
}

versions! {
    fn minmax_row(row: &mut [f32], r: usize, max: bool, ext: &mut Vec<f32>, next: &mut Vec<f32>) {
        if max { along_row::<true>(row, r, ext, next) } else { along_row::<false>(row, r, ext, next) }
    }
}

/// Columns of a min or max taken at a time.
const MINMAX_BLOCK: usize = 1024;

/// The min or max of radius `r` down the columns of `src` (`w` x `h`), into
/// the rows `out` from `ya` on, at most a window's side of them: all their
/// windows hold the row `ya + r`. Each is what lies up to it, gathered going
/// up, and what is past it, gathered going down: three steps a value
/// whatever the radius (van Herk's way).
#[inline(always)]
fn down_rows<const MAX: bool>(out: &mut [f32], src: &[f32], w: usize, h: usize, ya: usize, r: usize) {
    let (n, k) = (out.len() / w, 2 * r + 1);
    let mut acc = [0f32; MINMAX_BLOCK];
    for x0 in (0..w).step_by(MINMAX_BLOCK) {
        let bw = MINMAX_BLOCK.min(w - x0);
        let acc = &mut acc[..bw];
        // Row `y + r` of the scan's rows moved down by `r`: none outside.
        let row = |y: usize| y.checked_sub(r).filter(|&y| y < h).map(|y| &src[y * w + x0..y * w + x0 + bw]);
        acc.fill(neutral(MAX));
        for j in (0..k).rev() {
            if let Some(s) = row(ya + j) {
                acc.iter_mut().zip(s).for_each(|(a, s)| *a = pick::<MAX>(*a, *s));
            }
            if j < n {
                out[j * w + x0..j * w + x0 + bw].copy_from_slice(acc);
            }
        }
        acc.fill(neutral(MAX));
        for j in 1..n {
            if let Some(s) = row(ya + j + 2 * r) {
                acc.iter_mut().zip(s).for_each(|(a, s)| *a = pick::<MAX>(*a, *s));
            }
            out[j * w + x0..j * w + x0 + bw].iter_mut().zip(acc.iter()).for_each(|(o, a)| *o = pick::<MAX>(*o, *a));
        }
    }
}

versions! {
    fn minmax_down(out: &mut [f32], src: &[f32], w: usize, h: usize, ya: usize, r: usize, max: bool) {
        if max { down_rows::<true>(out, src, w, h, ya, r) } else { down_rows::<false>(out, src, w, h, ya, r) }
    }
}

/// Square min (erosion) or max (dilation) filter of radius `r`.
pub(crate) fn minmax2d(data: Vec<f32>, w: usize, h: usize, r: usize, max: bool) -> Vec<f32> {
    if data.is_empty() {
        return data;
    }
    let level = simd::level();
    let mut d = data;
    par_rows(&mut d, w, || (Vec::new(), Vec::new()), |(ext, next), row| minmax_row(level, row, r, max, ext, next));
    let mut out = vec![0.0f32; w * h];
    // A few windows' sides for each piece of work.
    let k = 2 * r + 1;
    let rows = k * 32usize.div_ceil(k);
    out.par_chunks_mut(rows * w).enumerate().for_each(|(i, piece)| {
        piece.chunks_mut(k * w).enumerate().for_each(|(j, o)| minmax_down(level, o, &d, w, h, i * rows + j * k, r, max));
    });
    out
}

/// Rows whose running sums are taken together: each addition waits for the
/// one before it in its row, not for the other rows'.
const SUMMED: usize = 4;

versions! {
    /// The running sums (f64) of [`SUMMED`] rows of `w` values, `w + 1` for
    /// each in `prefix`.
    fn sums(prefix: &mut [f64], rows: &[f32], w: usize) {
        let mut p: [&mut [f64]; SUMMED] = { let mut it = prefix.chunks_exact_mut(w + 1); std::array::from_fn(|_| it.next().expect("a row's sums")) };
        let v: [&[f32]; SUMMED] = std::array::from_fn(|l| &rows[l * w..(l + 1) * w]);
        let mut acc = [0f64; SUMMED];
        for p in &mut p {
            p[0] = 0.0;
        }
        for i in 0..w {
            for l in 0..SUMMED {
                acc[l] += v[l][i] as f64;
                p[l][i + 1] = acc[l];
            }
        }
    }
}

versions! {
    /// The box means of radius `r` along a row whose running sums are
    /// `prefix`: the edges' windows cut, the inside's whole.
    fn box_row(row: &mut [f32], r: usize, prefix: &[f64]) {
        let w = row.len();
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
    par_rows(data, w * SUMMED, || vec![0f64; (w + 1) * SUMMED], |prefix, rows| {
        if rows.len() == w * SUMMED {
            sums(level, prefix, rows, w);
        } else {
            for (row, p) in rows.chunks(w).zip(prefix.chunks_mut(w + 1)) {
                p[0] = 0.0;
                (0..w).for_each(|i| p[i + 1] = p[i] + row[i] as f64);
            }
        }
        rows.chunks_mut(w).zip(prefix.chunks(w + 1)).for_each(|(row, p)| box_row(level, row, r, p));
    });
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
    /// `out` (a row) the mean of the rows from `a` to `b` (excluded), each
    /// column summed down in order (f64). `src` (`w` wide) holds the last
    /// `m` rows, row `y` at `y % m`. [`LANES`] columns at once, their sums
    /// kept in registers.
    fn window_down(out: &mut [f32], src: &[f32], w: usize, m: usize, a: usize, b: usize) {
        let n = (b - a) as f64;
        let out = &mut out[..w];
        let (lanes, rest) = out.as_chunks_mut::<LANES>();
        for (i, o) in lanes.iter_mut().enumerate() {
            let x = i * LANES;
            let mut acc = [-0.0f64; LANES];
            let mut at = (a % m) * w + x;
            for _ in a..b {
                let s: &[f32; LANES] = src[at..at + LANES].try_into().expect("LANES values");
                for l in 0..LANES {
                    acc[l] += s[l] as f64;
                }
                at += w;
                if at >= m * w {
                    at -= m * w;
                }
            }
            for l in 0..LANES {
                o[l] = (acc[l] / n) as f32;
            }
        }
        let x0 = w - w % LANES;
        for (x, o) in (x0..w).zip(rest) {
            *o = ((a..b).map(|y| src[(y % m) * w + x] as f64).sum::<f64>() / n) as f32;
        }
    }
}

/// How strongly a filter acts: the same everywhere, or by pixel (the masks').
#[derive(Clone, Copy, Debug)]
pub enum Strength<'a> {
    Even(f32),
    Each(&'a [f32]),
}

impl<'a> Strength<'a> {
    /// The strength of these pixels.
    pub(crate) fn part(&self, at: std::ops::Range<usize>) -> Strength<'a> {
        match *self {
            Strength::Even(v) => Strength::Even(v),
            Strength::Each(v) => Strength::Each(&v[at]),
        }
    }

    pub(crate) fn at(&self, i: usize) -> f32 {
        match self {
            Strength::Even(v) => *v,
            Strength::Each(v) => v[i],
        }
    }
}

versions! {
    fn product(out: &mut [f32], a: &[f32], b: &[f32]) {
        out.iter_mut().zip(a.iter().zip(b)).for_each(|(o, (a, b))| *o = a * b);
    }
}

versions! {
    /// The guided filter's line in each window: its slope `a` and its value
    /// at 0 `b`, from the means of the guide, of the input, of their product
    /// and of the guide's square.
    fn slopes(a: &mut [f32], b: &mut [f32], mi: &[f32], mp: &[f32], cip: &[f32], cii: &[f32], eps: f32) {
        let n = a.len();
        let (b, mi, mp, cip, cii) = (&mut b[..n], &mi[..n], &mp[..n], &cip[..n], &cii[..n]);
        for i in 0..n {
            a[i] = (cip[i] - mi[i] * mp[i]) / ((cii[i] - mi[i] * mi[i]).max(0.0) + eps);
            b[i] = mp[i] - a[i] * mi[i];
        }
    }
}

versions! {
    fn on_line(out: &mut [f32], a: &[f32], b: &[f32], g: &[f32]) {
        out.iter_mut().zip(a.iter().zip(b).zip(g)).for_each(|(o, ((a, b), g))| *o = a * g + b);
    }
}

/// What [`guided_rows`] keeps of the rows it is at: the last `2r + 1`, their
/// windows along the row already taken.
struct Rings {
    /// The guide, its square, the input, its product by the guide (the last
    /// two only when the input is not the guide).
    inputs: Vec<Vec<f32>>,
    means: Vec<Vec<f32>>,
    /// The slopes and the values at 0.
    lines: [Vec<f32>; 2],
    line: [Vec<f32>; 2],
    row: Vec<f32>,
}

impl Rings {
    fn new(w: usize, m: usize, inputs: usize) -> Rings {
        let zeros = |n: usize| vec![0f32; n];
        Rings {
            inputs: (0..inputs).map(|_| zeros(m * w)).collect(),
            means: (0..inputs).map(|_| zeros(w)).collect(),
            lines: [zeros(m * w), zeros(m * w)],
            line: [zeros(w), zeros(w)],
            row: zeros(w),
        }
    }
}

/// The rows of `out` from `ya` on, of the guided filter ([`guided_until`]):
/// every step a row at a time, from rows still in the cache.
#[allow(clippy::too_many_arguments)]
fn guided_rows(out: &mut [f32], ya: usize, guide: &[f32], p: Option<&[f32]>, w: usize, h: usize, r: usize, eps: f32, k: &mut Rings, stop: Stop) {
    let level = simd::level();
    let (m, yb) = (2 * r + 1, ya + out.len() / w);
    let window = |y: usize| (y.saturating_sub(r), (y + r + 1).min(h));
    let first = ya.saturating_sub(r);
    let (mut read, mut made) = (first.saturating_sub(r), ya);
    for y in first..(yb + r).min(h) {
        if stop.stopped() {
            return;
        }
        let (a, b) = window(y);
        while read < b {
            let (at, to) = (read * w..(read + 1) * w, (read % m) * w..(read % m + 1) * w);
            let g = &guide[at.clone()];
            window_row(level, &mut k.inputs[0][to.clone()], g, r);
            product(level, &mut k.row, g, g);
            window_row(level, &mut k.inputs[1][to.clone()], &k.row, r);
            if let Some(p) = p {
                let p = &p[at];
                window_row(level, &mut k.inputs[2][to.clone()], p, r);
                product(level, &mut k.row, g, p);
                window_row(level, &mut k.inputs[3][to], &k.row, r);
            }
            read += 1;
        }
        for (mean, ring) in k.means.iter_mut().zip(&k.inputs) {
            window_down(level, mean, ring, w, m, a, b);
        }
        // Guided by itself: the input's means are the guide's.
        let (mp, cip) = if p.is_some() { (2, 3) } else { (0, 1) };
        let [la, lb] = &mut k.line;
        slopes(level, la, lb, &k.means[0], &k.means[mp], &k.means[cip], &k.means[1], eps);
        for (ring, line) in k.lines.iter_mut().zip(&k.line) {
            window_row(level, &mut ring[(y % m) * w..(y % m + 1) * w], line, r);
        }
        while made < yb && (made + r).min(h - 1) <= y {
            let (a, b) = window(made);
            for (line, ring) in k.line.iter_mut().zip(&k.lines) {
                window_down(level, line, ring, w, m, a, b);
            }
            on_line(level, &mut out[(made - ya) * w..(made - ya + 1) * w], &k.line[0], &k.line[1], &guide[made * w..(made + 1) * w]);
            made += 1;
        }
    }
}

/// Guided filter of `p` by `guide`, radius `r`, edge threshold `eps`; given
/// up once `stop` says so (between rows). Its means are each window's, edges
/// averaged over what is inside, whose sums depend on the window alone: a
/// part of a frame with `2r` more pixels around gives the frame's values, and
/// so does each piece of rows a thread takes.
pub(crate) fn guided_until(guide: &[f32], p: &[f32], w: usize, h: usize, r: usize, eps: f32, stop: Stop) -> Result<Vec<f32>, Stopped> {
    if let Some(out) = stop.accel(w * h).and_then(|g| g.guided(guide, p, w, h, r, eps)) {
        stop.check()?;
        return Ok(out);
    }
    stop.check()?;
    let mut out = vec![0f32; w * h];
    if out.is_empty() {
        return Ok(out);
    }
    let p = (!std::ptr::eq(guide, p)).then_some(p);
    // Long enough for the `4r` rows read around a piece to be few.
    let rows = (16 * r).max(64);
    out.par_chunks_mut(rows * w)
        .enumerate()
        .for_each_init(|| Rings::new(w, 2 * r + 1, if p.is_some() { 4 } else { 2 }), |k, (i, o)| guided_rows(o, i * rows, guide, p, w, h, r, eps, k, stop));
    stop.check()?;
    Ok(out)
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
    let mut out = vec![0u8; w * h];
    if out.is_empty() {
        return out;
    }
    let level = simd::level();
    // Each row takes those within `r` of it, then spreads along itself.
    out.par_chunks_mut(w).enumerate().for_each_init(|| vec![0u8; w], |tmp, (y, row)| {
        for from in mask[y.saturating_sub(r) * w..(y + r + 1).min(h) * w].chunks(w) {
            or_row(level, row, from);
        }
        // The window doubled while it can be, then made whole: any way they
        // overlap, the union is the same.
        let r = r.min(w - 1);
        let mut have = 0;
        while have < r {
            let by = (have + 1).min(r - have);
            tmp.copy_from_slice(row);
            or_row(level, &mut row[..w - by], &tmp[by..]);
            or_row(level, &mut row[by..], &tmp[..w - by]);
            have += by;
        }
        whole_row(level, row);
    });
    out
}

versions! {
    /// The bits of `from` added to those of `row`.
    fn or_row(row: &mut [u8], from: &[u8]) {
        row.iter_mut().zip(from).for_each(|(o, v)| *o |= v);
    }
}

versions! {
    /// 255 where a byte is not 0.
    fn whole_row(row: &mut [u8]) {
        row.iter_mut().for_each(|v| *v = if *v != 0 { 255 } else { 0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(i: usize) -> f32 {
        ((i * 2654435761) % 1000) as f32 / 1000.0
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

    /// Against each pixel's square looked through.
    #[test]
    fn a_mask_grows_by_its_square() {
        for (w, h) in SIZES {
            let mask: Vec<u8> = (0..w * h).map(|i| if noise(i * 31 + 7) < 0.02 { (i % 255) as u8 + 1 } else { 0 }).collect();
            for r in [0, 1, 2, 3, 6, 9, 40, 200] {
                let near = |i: usize| {
                    let (x, y) = (i % w, i / w);
                    (y.saturating_sub(r)..(y + r + 1).min(h)).any(|y| mask[y * w + x.saturating_sub(r)..y * w + (x + r + 1).min(w)].iter().any(|&v| v != 0))
                };
                let want: Vec<u8> = (0..w * h).map(|i| if near(i) { 255 } else { 0 }).collect();
                assert_eq!(dilate_mask(&mask, w, h, r), want, "{w} x {h}, r {r}");
            }
        }
        assert!(dilate_mask(&[], 0, 0, 2).is_empty());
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
                assert_eq!(bits(&box_mean(&v, w, h, r)), bits(&box_mean_before(&v, w, h, r)), "box {w} x {h}, r {r}");
            }
        }
    }

    /// The guided filter as it was taken before: each step over the whole
    /// picture.
    fn guided_before(guide: &[f32], p: &[f32], w: usize, h: usize, r: usize, eps: f32) -> Vec<f32> {
        let mean = |v: Vec<f32>| window_mean_before(&v, w, h, r);
        let (mi, mp) = (mean(guide.to_vec()), mean(p.to_vec()));
        let cip = mean(guide.iter().zip(p).map(|(i, p)| i * p).collect());
        let cii = mean(guide.iter().map(|i| i * i).collect());
        let a: Vec<f32> = (0..w * h).map(|i| (cip[i] - mi[i] * mp[i]) / ((cii[i] - mi[i] * mi[i]).max(0.0) + eps)).collect();
        let b: Vec<f32> = (0..w * h).map(|i| mp[i] - a[i] * mi[i]).collect();
        let (a, b) = (mean(a), mean(b));
        (0..w * h).map(|i| a[i] * guide[i] + b[i]).collect()
    }

    #[test]
    fn the_guided_filter_is_the_one_taken_before() {
        for (w, h) in SIZES.into_iter().chain([(9, 200)]) {
            let g: Vec<f32> = (0..w * h).map(|i| noise(i * 31 + 7)).collect();
            let p: Vec<f32> = (0..w * h).map(|i| noise(i * 17 + 5) * 2.0 - 1.0).collect();
            for r in [0, 1, 2, 6, 40] {
                assert_eq!(bits(&guided_until(&g, &p, w, h, r, 0.01, Stop::NEVER).unwrap()), bits(&guided_before(&g, &p, w, h, r, 0.01)), "{w} x {h}, r {r}");
                assert_eq!(bits(&guided_until(&g, &g, w, h, r, 0.01, Stop::NEVER).unwrap()), bits(&guided_before(&g, &g, w, h, r, 0.01)), "alone, {w} x {h}, r {r}");
            }
        }
        let halt = std::sync::atomic::AtomicBool::new(true);
        assert_eq!(guided_until(&[0.5; 100], &[0.5; 100], 10, 10, 2, 0.01, Stop::by(&halt)), Err(Stopped));
    }

    #[test]
    fn every_level_takes_the_same_means() {
        let (w, h) = (75, 9);
        let v: Vec<f32> = (0..w * h).map(|i| noise(i * 17 + 3)).collect();
        for r in [0, 2, 6, 40] {
            let (mut row0, mut down0, mut box0) = (vec![0.0; w], vec![0.0; w], vec![0.0; w * h]);
            window_row(simd::Level::SCALAR, &mut row0, &v[..w], r);
            window_down(simd::Level::SCALAR, &mut down0, &v, w, h, 1, (2 + r).min(h));
            box_block(simd::Level::SCALAR, &Columns(box0.as_mut_ptr()), &v, w, h, r, 3, 32, &mut Vec::new());
            for l in simd::available() {
                let (mut row, mut down, mut bx) = (vec![0.0; w], vec![0.0; w], vec![0.0; w * h]);
                window_row(l, &mut row, &v[..w], r);
                window_down(l, &mut down, &v, w, h, 1, (2 + r).min(h));
                box_block(l, &Columns(bx.as_mut_ptr()), &v, w, h, r, 3, 32, &mut Vec::new());
                assert_eq!((bits(&row), bits(&down), bits(&bx)), (bits(&row0), bits(&down0), bits(&box0)), "{l}, r {r}");
            }
        }
    }

    #[test]
    fn min_and_max_are_those_taken_before() {
        for (w, h) in SIZES {
            let v: Vec<f32> = (0..w * h).map(|i| noise(i * 13 + 1)).collect();
            for r in [0, 1, 2, 3, 8, 9, 30] {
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
        let v: Vec<f32> = (0..90 * 12).map(|i| noise(i * 5)).collect();
        for max in [false, true] {
            let run = |l| {
                let (mut row, mut down) = (v[..90].to_vec(), vec![0.0; 90 * 5]);
                minmax_row(l, &mut row, 11, max, &mut Vec::new(), &mut Vec::new());
                minmax_down(l, &mut down, &v, 90, 12, 5, 2, max);
                (row, down)
            };
            for l in simd::available() {
                assert_eq!(run(l), run(simd::Level::SCALAR), "{l}");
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
