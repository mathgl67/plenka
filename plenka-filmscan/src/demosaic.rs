// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A camera's mosaic, one color a pixel, made a picture: Bayer's filters here,
//! Fujifilm's X-Trans in `xtrans.rs`.
//!
//! Green first, along the rows and the columns by the gradient-corrected means of
//! Hamilton and Adams, both weighted by how little each direction changes around the
//! pixel: a hard choice of one draws mazes in the film's grain. Then red and blue by
//! their differences to green. Written from the published method. Plain sums and
//! products of `f32`: the same bits everywhere.

use crate::simd::{self, versions, Level};
use rayon::prelude::*;

mod xtrans;
pub use xtrans::{is_xtrans, xtrans, LEAST as LEAST_XTRANS};

/// The colors of a mosaic over 6 x 6 pixels, `[row][column]`: an X-Trans' whole, a Bayer's three
/// times each way.
pub type Filters = [[u8; 6]; 6];

/// The colors of a mosaic's four pixels, `[row][column]`: 0 red, 1 green, 2 blue.
pub type Pattern = [[u8; 2]; 2];

/// The smallest side of a mosaic, pixels.
pub const LEAST: usize = 8;

/// What is added around the mosaic: its pixels mirrored, which keeps the colors' places.
const PAD: usize = 4;

/// The smallest change between neighbors that counts, squared.
const STILL: f32 = 1e-10;

/// Whether `p` is one of Bayer's: two greens on a diagonal, a red and a blue.
pub fn is_bayer(p: &Pattern) -> bool {
    let greens = |a: u8, b: u8, c: u8, d: u8| a == 1 && b == 1 && c + d == 2 && c != 1;
    greens(p[0][0], p[1][1], p[0][1], p[1][0]) || greens(p[0][1], p[1][0], p[0][0], p[1][1])
}

/// A row and those around it, one and two above and under.
#[derive(Clone, Copy)]
struct Five<'a> {
    up2: &'a [f32],
    up: &'a [f32],
    row: &'a [f32],
    under: &'a [f32],
    under2: &'a [f32],
}

versions! {
    /// Add how much each pixel changes along the row and the column.
    fn changes(across: &mut [f32], down: &mut [f32], r: Five<'_>) {
        let n = across.len() - 4;
        let (before2, before, c, after, after2) = (&r.row[..n], &r.row[1..][..n], &r.row[2..][..n], &r.row[3..][..n], &r.row[4..][..n]);
        let (up2, up, under, under2) = (&r.up2[2..][..n], &r.up[2..][..n], &r.under[2..][..n], &r.under2[2..][..n]);
        let (across, down) = (&mut across[2..][..n], &mut down[2..][..n]);
        for i in 0..n {
            across[i] += (before[i] - after[i]).abs() + (2.0 * c[i] - before2[i] - after2[i]).abs();
            down[i] += (up[i] - under[i]).abs() + (2.0 * c[i] - up2[i] - under2[i]).abs();
        }
    }
}

versions! {
    /// Green along a row, known where `x` has the parity `known`.
    fn greens(out: &mut [f32], across: &[f32], down: &[f32], r: Five<'_>, known: usize) {
        // From the third pixel on: two are read to each side.
        let n = out.len() - 4;
        let out = &mut out[2..][..n];
        let (before2, before, c, after, after2) = (&r.row[..n], &r.row[1..][..n], &r.row[2..][..n], &r.row[3..][..n], &r.row[4..][..n]);
        let (up2, up, under, under2) = (&r.up2[2..][..n], &r.up[2..][..n], &r.under[2..][..n], &r.under2[2..][..n]);
        let (a0, a1, a2) = (&across[1..][..n], &across[2..][..n], &across[3..][..n]);
        let (d0, d1, d2) = (&down[1..][..n], &down[2..][..n], &down[3..][..n]);
        for i in 0..n {
            let a = a0[i] + a1[i] + a2[i];
            let d = d0[i] + d1[i] + d2[i];
            let (a, d) = (a * a + STILL, d * d + STILL);
            let by_row = (before[i] + after[i]) * 0.5 + (2.0 * c[i] - before2[i] - after2[i]) * 0.25;
            let by_column = (up[i] + under[i]) * 0.5 + (2.0 * c[i] - up2[i] - under2[i]) * 0.25;
            let g = (d * by_row + a * by_column) / (a + d);
            out[i] = if (i as u32 ^ known as u32) & 1 == 0 { c[i] } else { g };
        }
    }
}

versions! {
    /// The two other colors along a row, `own` the one it has and `other`, by their differences
    /// to green (`g`, of the same three rows as `v`); green is known where `x` has the
    /// parity `known`. The first pixel of the rows is the one before the first of `own`.
    fn others(own: &mut [f32], other: &mut [f32], v: [&[f32]; 3], g: [&[f32]; 3], known: usize) {
        let n = own.len();
        let other = &mut other[..n];
        let ([up, c, under], [gup, gc, gunder]) = (v.map(|r| &r[..n + 2]), g.map(|r| &r[..n + 2]));
        for i in 0..n {
            let x = i + 1;
            let beside = gc[x] + ((c[x - 1] - gc[x - 1]) + (c[x + 1] - gc[x + 1])) * 0.5;
            let over = gc[x] + ((up[x] - gup[x]) + (under[x] - gunder[x])) * 0.5;
            let corners = gc[x] + ((up[x - 1] - gup[x - 1]) + (up[x + 1] - gup[x + 1]) + (under[x - 1] - gunder[x - 1]) + (under[x + 1] - gunder[x + 1])) * 0.25;
            let green = (i as u32 ^ known as u32) & 1 == 0;
            own[i] = if green { beside } else { c[x] };
            other[i] = if green { over } else { corners };
        }
    }
}

/// The picture of the mosaic `v`, `w` x `h`, each pixel's three values given to `make`.
/// The channels are to be balanced (a gray subject alike in the three): the method
/// takes a change of one for a change of all.
pub fn bayer<T: Copy + Default + Send>(v: &[f32], w: usize, h: usize, p: Pattern, make: impl Fn([f32; 3]) -> T + Sync) -> Vec<T> {
    bayer_at(simd::level(), v, w, h, p, make)
}

fn bayer_at<T: Copy + Default + Send>(l: Level, v: &[f32], w: usize, h: usize, p: Pattern, make: impl Fn([f32; 3]) -> T + Sync) -> Vec<T> {
    assert!(w >= LEAST && h >= LEAST && v.len() == w * h && is_bayer(&p));
    let mirrored = |i: usize, n: usize| {
        let i = i.abs_diff(PAD);
        if i < n { i } else { 2 * (n - 1) - i }
    };
    let pw = w + 2 * PAD;
    let mut m = vec![0f32; pw * (h + 2 * PAD)];
    m.par_chunks_mut(pw).enumerate().for_each(|(y, row)| {
        let from = &v[mirrored(y, h) * w..][..w];
        row[PAD..PAD + w].copy_from_slice(from);
        for x in (0..PAD).chain(PAD + w..pw) {
            row[x] = from[mirrored(x, w)];
        }
    });
    let row = |y: usize| &m[y * pw..][..pw];
    let five = |y: usize| Five { up2: row(y - 2), up: row(y - 1), row: row(y), under: row(y + 1), under2: row(y + 2) };
    // The parity of the greens' columns, in the padded mosaic too: PAD is even.
    let known = |y: usize| usize::from(p[y & 1][0] != 1);

    // Green everywhere, one pixel around the picture too.
    let mut green = vec![0f32; m.len()];
    green.par_chunks_mut(pw).enumerate().skip(PAD - 1).take(h + 2).for_each_init(
        || (vec![0f32; pw], vec![0f32; pw]),
        |(across, down), (y, out)| {
            across.fill(0.0);
            down.fill(0.0);
            (y - 1..=y + 1).for_each(|y| changes(l, across, down, five(y)));
            greens(l, out, across, down, five(y), known(y));
        },
    );

    let mut out = vec![T::default(); w * h];
    out.par_chunks_mut(w).enumerate().for_each_init(
        || (vec![0f32; w], vec![0f32; w]),
        |(own, other), (y, out)| {
            let y = y + PAD;
            let g = |y: usize| &green[y * pw..][..pw];
            others(l, own, other, [y - 1, y, y + 1].map(|y| &row(y)[PAD - 1..]), [y - 1, y, y + 1].map(|y| &g(y)[PAD - 1..]), known(y));
            // The row's color besides green.
            let red = p[y & 1].contains(&0);
            let (r, b): (&[f32], &[f32]) = if red { (own, other) } else { (other, own) };
            for (((out, r), g), b) in out.iter_mut().zip(r).zip(&g(y)[PAD..]).zip(b) {
                *out = make([*r, *g, *b]);
            }
        },
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Pattern; 4] = [[[0, 1], [1, 2]], [[2, 1], [1, 0]], [[1, 0], [2, 1]], [[1, 2], [0, 1]]];

    fn mosaic(w: usize, h: usize, p: Pattern, f: impl Fn(usize, usize) -> [f32; 3]) -> Vec<f32> {
        (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| f(x, y)[usize::from(p[y % 2][x % 2])]).collect()
    }

    /// The largest error, the border of `skip` pixels left out.
    fn error(w: usize, h: usize, skip: usize, p: Pattern, f: impl Fn(usize, usize) -> [f32; 3]) -> f32 {
        let made = bayer(&mosaic(w, h, p, &f), w, h, p, |v| v);
        let at = (skip..h - skip).flat_map(|y| (skip..w - skip).map(move |x| (x, y)));
        at.flat_map(|(x, y)| (0..3).map(move |c| (x, y, c))).map(|(x, y, c)| (made[y * w + x][c] - f(x, y)[c]).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn flat_colors_and_ramps_come_out_whole() {
        for p in ALL {
            assert!(is_bayer(&p));
            assert!(error(9, 8, 0, p, |_, _| [0.7, 0.4, 0.1]) < 1e-5);
            assert!(error(31, 22, 3, p, |x, y| [0.1 + 0.01 * x as f32, 0.2 + 0.01 * x as f32, 0.9 - 0.02 * y as f32]) < 0.012);
        }
        assert!(![[[1, 1], [0, 2]], [[0, 2], [2, 0]], [[1, 0], [0, 1]], [[0, 1], [1, 6]]].iter().any(is_bayer));
    }

    /// Lines of the smallest width, along the rows or the columns, keep their
    /// contrast and take no color.
    #[test]
    fn fine_gray_lines_stay_gray() {
        for p in ALL {
            let lines = |k: usize| if k % 4 < 2 { [0.8; 3] } else { [0.2; 3] };
            for e in [error(40, 40, 4, p, |x, _| lines(x)), error(40, 40, 4, p, |_, y| lines(y))] {
                assert!(e < 0.02, "{e}");
            }
        }
    }

    #[test]
    fn it_does_not_depend_on_the_threads_nor_the_instructions() {
        let f = |x: usize, y: usize| std::array::from_fn(|c| ((x * 7919 + y * 104_729 + c * 31) % 1000) as f32 / 999.0);
        let m = mosaic(97, 61, ALL[0], f);
        let bits = |n: usize| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(|| bayer(&m, 97, 61, ALL[0], |v| v.map(f32::to_bits)));
        let one = bits(1);
        assert_eq!(one, bits(5));
        for p in ALL {
            let at = |l: Level| bayer_at(l, &m, 97, 61, p, |v| v.map(f32::to_bits));
            let plain = at(Level::SCALAR);
            assert!(simd::available().into_iter().all(|l| at(l) == plain));
        }
    }

    #[test]
    #[ignore]
    fn speed() {
        let (w, h) = (6016, 4016);
        let m: Vec<f32> = (0..w * h).map(|k| (k * 7919 % 1000) as f32 / 999.0).collect();
        for _ in 0..5 {
            let t = std::time::Instant::now();
            let made = bayer(&m, w, h, ALL[0], |v| v);
            println!("24 million pixels: {:?} {}", t.elapsed(), made[0][0]);
        }
    }
}
