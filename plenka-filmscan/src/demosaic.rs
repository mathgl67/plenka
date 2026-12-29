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

/// The picture of the mosaic `v`, `w` x `h`, each pixel's three values given to `make`.
/// The channels are to be balanced (a gray subject alike in the three): the method
/// takes a change of one for a change of all.
pub fn bayer<T: Copy + Default + Send>(v: &[f32], w: usize, h: usize, p: Pattern, make: impl Fn([f32; 3]) -> T + Sync) -> Vec<T> {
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
    // The color of a pixel of the padded mosaic: PAD is even.
    let color = |x: usize, y: usize| usize::from(p[y & 1][x & 1]);
    let row = |y: usize| &m[y * pw..][..pw];

    // Green everywhere, one pixel around the picture too.
    let mut green = vec![0f32; m.len()];
    green.par_chunks_mut(pw).enumerate().skip(PAD - 1).take(h + 2).for_each_init(
        || (vec![0f32; pw], vec![0f32; pw]),
        |(across, down), (y, out)| {
            across.fill(0.0);
            down.fill(0.0);
            for y in y - 1..=y + 1 {
                let (c, up, under, up2, under2) = (row(y), row(y - 1), row(y + 1), row(y - 2), row(y + 2));
                for x in 2..pw - 2 {
                    across[x] += (c[x - 1] - c[x + 1]).abs() + (2.0 * c[x] - c[x - 2] - c[x + 2]).abs();
                    down[x] += (up[x] - under[x]).abs() + (2.0 * c[x] - up2[x] - under2[x]).abs();
                }
            }
            let (c, up, under, up2, under2) = (row(y), row(y - 1), row(y + 1), row(y - 2), row(y + 2));
            for x in PAD - 1..PAD + w + 1 {
                out[x] = if color(x, y) == 1 {
                    c[x]
                } else {
                    let a = across[x - 1] + across[x] + across[x + 1];
                    let d = down[x - 1] + down[x] + down[x + 1];
                    let (a, d) = (a * a + STILL, d * d + STILL);
                    let by_row = (c[x - 1] + c[x + 1]) * 0.5 + (2.0 * c[x] - c[x - 2] - c[x + 2]) * 0.25;
                    let by_column = (up[x] + under[x]) * 0.5 + (2.0 * c[x] - up2[x] - under2[x]) * 0.25;
                    (d * by_row + a * by_column) / (a + d)
                };
            }
        },
    );

    let mut out = vec![T::default(); w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, out)| {
        let y = y + PAD;
        let (c, up, under) = (row(y), row(y - 1), row(y + 1));
        let g = |y: usize| &green[y * pw..][..pw];
        let (gc, gup, gunder) = (g(y), g(y - 1), g(y + 1));
        for (x, out) in (PAD..).zip(out) {
            let own = color(x, y);
            let mut rgb = [gc[x]; 3];
            if own == 1 {
                rgb[color(x + 1, y)] += ((c[x - 1] - gc[x - 1]) + (c[x + 1] - gc[x + 1])) * 0.5;
                rgb[color(x, y + 1)] += ((up[x] - gup[x]) + (under[x] - gunder[x])) * 0.5;
            } else {
                rgb[own] = c[x];
                rgb[2 - own] += ((up[x - 1] - gup[x - 1]) + (up[x + 1] - gup[x + 1]) + (under[x - 1] - gunder[x - 1]) + (under[x + 1] - gunder[x + 1])) * 0.25;
            }
            *out = make(rgb);
        }
    });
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
    fn it_does_not_depend_on_the_threads() {
        let f = |x: usize, y: usize| std::array::from_fn(|c| ((x * 7919 + y * 104_729 + c * 31) % 1000) as f32 / 999.0);
        let m = mosaic(97, 61, ALL[0], f);
        let bits = |n: usize| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(|| bayer(&m, 97, 61, ALL[0], |v| v.map(f32::to_bits)));
        assert_eq!(bits(1), bits(5));
    }
}
