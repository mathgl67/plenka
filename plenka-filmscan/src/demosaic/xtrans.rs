// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Fujifilm's X-Trans mosaic made a picture.
//!
//! Its colors come back every 6 pixels, too far apart for the plain means of a Bayer
//! mosaic. Each value is estimated from the 7 x 7 pixels around it by the weights that err
//! least for pictures whose values are alike near each other (kriging), the channels moving
//! together but for a part of their own. Green is estimated four times, for pictures that
//! change less along the rows, the columns or either diagonal; how well each foretells the
//! pixels that are known, themselves left out, says how much it counts. Then red and blue
//! by their differences to green. Our own; its constants were chosen on scans of film, a
//! photograph and a chart, made mosaics. Sums, products and quotients alone: the same bits
//! everywhere.

use super::Filters;
use rayon::prelude::*;

/// Around the mosaic: its pixels 6 further, of the same colors.
const PAD: usize = 12;
/// The smallest side.
pub const LEAST: usize = 2 * PAD;
/// Pixels to each side of the one estimated.
const R: usize = 3;
/// The rows made together, and those above and under that they need: the green to 3, its
/// errors to 2 more.
const BAND: usize = 64;
const DIRECTIONS: usize = 4;

/// The weights of the 7 x 7 pixels; the eighth column is 0.
type Weights = [[f32; 8]; 7];
/// By the place in the mosaic, `[y][x]`.
type Table = Vec<[Weights; 6]>;

/// Whether `p` is an X-Trans' : 20 greens, 8 reds, 8 blues, each in any 3 x 3 pixels.
pub fn is_xtrans(p: &Filters) -> bool {
    let count = |c: u8| p.iter().flatten().filter(|&&v| v == c).count();
    let near = |y: usize, x: usize, c: u8| (0..9).any(|k| p[(y + k / 3) % 6][(x + k % 3) % 6] == c);
    [8, 20, 8] == [count(0), count(1), count(2)] && (0..36).all(|k| (0..3).all(|c| near(k / 6, k % 6, c)))
}

/// How alike two pixels are, `x` and `y` apart, in a picture that changes over `long` pixels
/// along `direction` and `short` across it. No exponential: its last bit varies.
fn alike(direction: usize, x: f64, y: f64, long: f64, short: f64) -> f64 {
    let (along, across) = match direction {
        0 => (x * x, y * y),
        1 => (y * y, x * x),
        2 => ((x + y) * (x + y) / 2.0, (x - y) * (x - y) / 2.0),
        _ => ((x - y) * (x - y) / 2.0, (x + y) * (x + y) / 2.0),
    };
    1.0 / (1.0 + along / (long * long) + across / (short * short))
}

/// Solve `a` x = `b`, pivoting by rows.
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for k in 0..n {
        let best = (k..n).max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs())).unwrap();
        a.swap(k, best);
        b.swap(k, best);
        let (done, rest) = a.split_at_mut(k + 1);
        let row = &done[k];
        for (i, other) in rest.iter_mut().enumerate() {
            let f = other[k] / row[k];
            if f != 0.0 {
                (k..n).for_each(|j| other[j] -= f * row[j]);
                b[k + 1 + i] -= f * b[k];
            }
        }
    }
    for k in (0..n).rev() {
        let known: f64 = (k + 1..n).map(|j| a[k][j] * b[j]).sum();
        b[k] = (b[k] - known) / a[k][k];
    }
    b
}

/// The weights of the pixels `of` (x, y, color) for the value in the middle, given how alike
/// two of them are, and each and it. Those of each color add up to `sums`.
fn weights(of: &[(f64, f64, u8)], noise: f64, sums: &[(u8, f64)], pair: impl Fn(&(f64, f64, u8), &(f64, f64, u8)) -> f64, middle: u8) -> Weights {
    let (n, all) = (of.len(), of.len() + sums.len());
    let mut a = vec![vec![0.0; all]; all];
    let mut b = vec![0.0; all];
    for (i, p) in of.iter().enumerate() {
        of.iter().enumerate().for_each(|(j, q)| a[i][j] = pair(p, q));
        a[i][i] += noise;
        b[i] = pair(p, &(0.0, 0.0, middle));
        for (k, (c, _)) in sums.iter().enumerate() {
            let v = f64::from(p.2 == *c);
            (a[i][n + k], a[n + k][i]) = (v, v);
        }
    }
    sums.iter().enumerate().for_each(|(k, s)| b[n + k] = s.1);
    let mut w = [[0.0; 8]; 7];
    for (p, v) in of.iter().zip(solve(a, b)) {
        w[(p.1 + R as f64) as usize][(p.0 + R as f64) as usize] = v as f32;
    }
    w
}

fn table(make: impl Fn(usize, usize) -> Weights + Sync) -> Table {
    (0..6).into_par_iter().map(|y| std::array::from_fn(|x| make(x, y))).collect()
}

/// The 7 x 7 pixels around one at `x`, `y` of the mosaic that `keep` takes.
fn around(p: &Filters, x: usize, y: usize, keep: impl Fn(f64, f64, u8) -> bool) -> Vec<(f64, f64, u8)> {
    (0..49).map(|k| (k % 7, k / 7)).map(|(i, j)| (i as f64 - R as f64, j as f64 - R as f64, p[(y + j + 3) % 6][(x + i + 3) % 6])).filter(|&(i, j, c)| keep(i, j, c)).collect()
}

/// The value in the middle as `wanted`, by the pixels around, itself left out.
fn estimate(p: &Filters, direction: usize, wanted: Option<u8>) -> Table {
    /// The part of its own a channel has, and over how many pixels it changes.
    const OWN: f64 = 0.2;
    const SMOOTH: f64 = 4.0;
    table(|x, y| {
        let c = wanted.unwrap_or(p[y][x]);
        let of = around(p, x, y, |i, j, _| (i, j) != (0.0, 0.0));
        let pair = |a: &(f64, f64, u8), b: &(f64, f64, u8)| {
            let (x, y) = (a.0 - b.0, a.1 - b.1);
            alike(direction, x, y, 3.5, 0.9) + if a.2 == b.2 { OWN * alike(0, x, y, SMOOTH, SMOOTH) } else { 0.0 }
        };
        weights(&of, 0.002, &[0, 1, 2].map(|k| (k, f64::from(k == c))), pair, c)
    })
}

/// The difference of channel `c` to green, by those known around.
fn difference(p: &Filters, c: u8) -> Table {
    table(|x, y| {
        if p[y][x] == c {
            let mut w = [[0.0; 8]; 7];
            w[R][R] = 1.0;
            return w;
        }
        let of = around(p, x, y, |_, _, k| k == c);
        weights(&of, 0.05, &[(c, 1.0)], |a, b| alike(0, a.0 - b.0, a.1 - b.1, 1.6, 1.6), c)
    })
}

/// Rows of `w` values, the first being row `top` of the padded picture.
struct Rows {
    v: Vec<f32>,
    w: usize,
    top: usize,
}

impl Rows {
    fn new(w: usize, top: usize, end: usize) -> Rows {
        Rows { v: vec![0.0; w * (end - top)], w, top }
    }

    fn row(&self, y: usize) -> &[f32] {
        &self.v[(y - self.top) * self.w..][..self.w]
    }

    fn row_mut(&mut self, y: usize) -> &mut [f32] {
        &mut self.v[(y - self.top) * self.w..][..self.w]
    }

    fn seven(&self, y: usize) -> [&[f32]; 7] {
        std::array::from_fn(|k| self.row(y + k - R))
    }
}

/// The pixels around `x` by their weights.
#[inline(always)]
fn sum(rows: &[&[f32]; 7], x: usize, w: &Weights) -> f32 {
    let mut s = [0f32; 8];
    for (row, w) in rows.iter().zip(w) {
        let v: &[f32; 8] = row[x - R..][..8].try_into().unwrap();
        (0..8).for_each(|k| s[k] += v[k] * w[k]);
    }
    ((s[0] + s[4]) + (s[1] + s[5])) + ((s[2] + s[6]) + (s[3] + s[7]))
}

/// The picture of the mosaic `v`, `w` x `h`, each pixel's three values given to `make`.
/// The channels are to be balanced, as for [`super::bayer`].
pub fn xtrans<T: Copy + Default + Send>(v: &[f32], w: usize, h: usize, p: &Filters, make: impl Fn([f32; 3]) -> T + Sync) -> Vec<T> {
    assert!(w >= LEAST && h >= LEAST && v.len() == w * h && is_xtrans(p));
    // PAD is two periods: the colors are at the same places.
    let from = |i: usize, n: usize| match i {
        i if i < PAD => i,
        i if i < PAD + n => i - PAD,
        i => i - PAD - 2 * 6,
    };
    let pw = w + 2 * PAD;
    let mut m = Rows::new(pw, 0, h + 2 * PAD);
    m.v.par_chunks_mut(pw).enumerate().for_each(|(y, row)| {
        let of = &v[from(y, h) * w..][..w];
        row.iter_mut().enumerate().for_each(|(x, o)| *o = of[from(x, w)]);
    });
    let greens: Vec<Table> = (0..DIRECTIONS).map(|d| estimate(p, d, Some(1))).collect();
    let selves: Vec<Table> = (0..DIRECTIONS).map(|d| estimate(p, d, None)).collect();
    let [reds, blues] = [0, 2].map(|c| difference(p, c));

    let mut out = vec![T::default(); w * h];
    out.par_chunks_mut(w * BAND).enumerate().for_each(|(band, out)| {
        let top = PAD + band * BAND;
        let end = top + out.len() / w;
        // How far each direction is from the pixels known, squared.
        let mut errors: [Rows; DIRECTIONS] = std::array::from_fn(|_| Rows::new(pw, top - R - 2, end + R + 2));
        for y in top - R - 2..end + R + 2 {
            let (rows, own) = (m.seven(y), m.row(y));
            for (e, table) in errors.iter_mut().zip(&selves) {
                let (e, table) = (e.row_mut(y), &table[y % 6]);
                for x in PAD - R - 2..PAD + w + R + 2 {
                    let d = sum(&rows, x, &table[x % 6]) - own[x];
                    e[x] = d * d;
                }
            }
        }
        // Green, then what the pixels known differ from it.
        let (mut green, mut apart) = (Rows::new(pw, top - R, end + R), Rows::new(pw, top - R, end + R));
        let mut near = vec![[0f32; DIRECTIONS]; pw];
        for y in top - R..end + R {
            for (d, e) in errors.iter().enumerate() {
                let five: [&[f32]; 5] = std::array::from_fn(|k| e.row(y + k - 2));
                near.iter_mut().enumerate().for_each(|(x, n)| n[d] = five.iter().map(|r| r[x]).sum());
            }
            let (rows, own) = (m.seven(y), m.row(y));
            for x in PAD - R..PAD + w + R {
                let g = if p[y % 6][x % 6] == 1 {
                    own[x]
                } else {
                    let (mut all, mut much) = (0.0, 0.0);
                    for (d, table) in greens.iter().enumerate() {
                        let e = near[x - 2..=x + 2].iter().map(|n| n[d]).sum::<f32>() + 25e-9;
                        let much_of = 1.0 / (e * e);
                        all += much_of * sum(&rows, x, &table[y % 6][x % 6]);
                        much += much_of;
                    }
                    all / much
                };
                green.row_mut(y)[x] = g;
                apart.row_mut(y)[x] = own[x] - g;
            }
        }
        for (y, out) in (top..end).zip(out.chunks_mut(w)) {
            let (rows, g) = (apart.seven(y), green.row(y));
            for (x, out) in (PAD..).zip(out) {
                *out = make([g[x] + sum(&rows, x, &reds[y % 6][x % 6]), g[x], g[x] + sum(&rows, x, &blues[y % 6][x % 6])]);
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An X-T3's, as its sensor begins.
    const P: Filters = [[1, 1, 0, 1, 1, 2], [1, 1, 2, 1, 1, 0], [2, 0, 1, 0, 2, 1], [1, 1, 2, 1, 1, 0], [1, 1, 0, 1, 1, 2], [0, 2, 1, 2, 0, 1]];

    fn moved(x: usize, y: usize) -> Filters {
        std::array::from_fn(|j| std::array::from_fn(|i| P[(j + y) % 6][(i + x) % 6]))
    }

    fn error(w: usize, h: usize, skip: usize, p: &Filters, f: impl Fn(usize, usize) -> [f32; 3]) -> f32 {
        let at = |s: usize| (s..h - s).flat_map(move |y| (s..w - s).map(move |x| (x, y)));
        let mosaic: Vec<f32> = at(0).map(|(x, y)| f(x, y)[usize::from(p[y % 6][x % 6])]).collect();
        let made = xtrans(&mosaic, w, h, p, |v| v);
        at(skip).flat_map(|(x, y)| (0..3).map(move |c| (x, y, c))).map(|(x, y, c)| (made[y * w + x][c] - f(x, y)[c]).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn its_filters_are_known_wherever_they_begin() {
        assert!((0..36).all(|k| is_xtrans(&moved(k % 6, k / 6))));
        assert!(!is_xtrans(&[[0, 1, 0, 1, 0, 1], [1, 2, 1, 2, 1, 2], [0, 1, 0, 1, 0, 1], [1, 2, 1, 2, 1, 2], [0, 1, 0, 1, 0, 1], [1, 2, 1, 2, 1, 2]]));
        assert!(!is_xtrans(&[[1; 6]; 6]) && !is_xtrans(&[[7; 6]; 6]));
    }

    #[test]
    fn flat_colors_and_ramps_come_out_whole() {
        for p in [P, moved(1, 0), moved(2, 5)] {
            assert!(error(24, 25, 0, &p, |_, _| [0.7, 0.4, 0.1]) < 1e-5);
            let e = error(71, 90, 8, &p, |x, y| [0.1 + 0.005 * x as f32, 0.2 + 0.005 * x as f32, 0.9 - 0.005 * y as f32]);
            assert!(e < 0.006, "{e}");
        }
    }

    /// Fine gray lines, whatever their way, keep their contrast and take little color.
    #[test]
    fn gray_lines_stay_gray() {
        let line = |k: usize| if k % 6 < 3 { [0.8; 3] } else { [0.2; 3] };
        for e in [error(60, 60, 8, &P, |x, _| line(x)), error(60, 60, 8, &P, |_, y| line(y)), error(60, 60, 8, &P, |x, y| line(x + y)), error(60, 60, 8, &P, |x, y| line(x + 60 - y))] {
            assert!(e < 0.12, "{e}");
        }
    }

    #[test]
    fn it_does_not_depend_on_the_threads() {
        let m: Vec<f32> = (0..97 * 161).map(|k| (k * 7919 % 1000) as f32 / 999.0).collect();
        let bits = |n: usize| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(|| xtrans(&m, 97, 161, &P, |v| v.map(f32::to_bits)));
        assert_eq!(bits(1), bits(5));
    }

    #[test]
    #[ignore]
    fn speed() {
        let (w, h) = (6240, 4160);
        let m: Vec<f32> = (0..w * h).map(|k| (k * 7919 % 1000) as f32 / 999.0).collect();
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let made = xtrans(&m, w, h, &P, |v| v);
            println!("26 million pixels: {:?} {}", t.elapsed(), made[0][0]);
        }
    }
}
