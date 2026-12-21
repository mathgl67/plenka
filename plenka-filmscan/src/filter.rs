// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Image filters shared by the processing: box means, the guided filter,
//! running min/max, quantiles, and masks (dilation, inpainting).
//! Rows are filtered in parallel; columns by transposing.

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
fn minmax_line(line: &mut [f32], r: usize, max: bool, ext: &mut Vec<f32>, g: &mut Vec<f32>, hh: &mut Vec<f32>) {
    let n = line.len();
    let k = 2 * r + 1;
    let pad = if max { f32::NEG_INFINITY } else { f32::INFINITY };
    let op = |a: f32, b: f32| if max { a.max(b) } else { a.min(b) };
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

fn minmax_rows(data: &mut [f32], w: usize, r: usize, max: bool) {
    par_rows(data, w, || (Vec::new(), Vec::new(), Vec::new()), |(e, g, h), row| minmax_line(row, r, max, e, g, h));
}

/// Square min (erosion) or max (dilation) filter of radius `r`.
pub(crate) fn minmax2d(data: Vec<f32>, w: usize, h: usize, r: usize, max: bool) -> Vec<f32> {
    let mut d = data;
    minmax_rows(&mut d, w, r, max);
    let mut t = transpose(&d, w, h);
    minmax_rows(&mut t, h, r, max);
    transpose(&t, h, w)
}

fn box_rows(data: &mut [f32], w: usize, r: usize) {
    par_rows(data, w, || vec![0f64; w + 1], |prefix, row| {
        for i in 0..w {
            prefix[i + 1] = prefix[i] + row[i] as f64;
        }
        for (i, v) in row.iter_mut().enumerate() {
            let (a, b) = (i.saturating_sub(r), (i + r + 1).min(w));
            *v = ((prefix[b] - prefix[a]) / (b - a) as f64) as f32;
        }
    });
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
    let mut t = transpose(&d, w, h);
    drop(d);
    box_rows(&mut t, h, r);
    stop.check()?;
    Ok(transpose(&t, h, w))
}

/// Mean over a square of side `2r + 1` around each pixel of `v`, `w` x
/// `h` (see [`box_mean_vec`]).
pub(crate) fn box_mean(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    box_mean_vec(v.to_vec(), w, h, r)
}

/// Each value of `data`'s rows (`w` wide) the mean of its window of side
/// `2r + 1`, what is inside the row: summed over the window itself, so a
/// value depends on its window alone, not on where the row starts (a part
/// of a frame, with `r` more pixels around, gives the frame's values).
fn window_rows(data: &mut [f32], w: usize, r: usize) {
    par_rows(data, w, || vec![0f32; w], |copy, row| {
        copy.copy_from_slice(row);
        for (i, v) in row.iter_mut().enumerate() {
            let (a, b) = (i.saturating_sub(r), (i + r + 1).min(w));
            *v = (copy[a..b].iter().map(|&x| x as f64).sum::<f64>() / (b - a) as f64) as f32;
        }
    });
}

/// Mean over a square of side `2r + 1` around each pixel, edges averaged
/// over what is inside, each from its own window ([`window_rows`]); given up
/// once `stop` says so (between its passes).
fn window_mean_until(data: Vec<f32>, w: usize, h: usize, r: usize, stop: Stop) -> Result<Vec<f32>, Stopped> {
    let mut d = data;
    window_rows(&mut d, w, r);
    stop.check()?;
    let mut t = transpose(&d, w, h);
    drop(d);
    window_rows(&mut t, h, r);
    stop.check()?;
    Ok(transpose(&t, h, w))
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
    let ((mean_i, mean_p), (corr_ip, corr_ii)) = rayon::join(
        || rayon::join(|| window_mean_until(guide.to_vec(), w, h, r, stop), || window_mean_until(p.to_vec(), w, h, r, stop)),
        || {
            rayon::join(
                || window_mean_until(guide.par_iter().zip(p).map(|(i, p)| i * p).collect(), w, h, r, stop),
                || window_mean_until(guide.par_iter().map(|i| i * i).collect(), w, h, r, stop),
            )
        },
    );
    let (mean_i, mean_p, corr_ip, corr_ii) = (mean_i?, mean_p?, corr_ip?, corr_ii?);
    let (a, b): (Vec<f32>, Vec<f32>) = (mean_i, mean_p, corr_ip, corr_ii)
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

/// The `q` quantile (0..1) of `samples`.
pub(crate) fn percentile(samples: &[f32], q: f64) -> f32 {
    let mut v = samples.to_vec();
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * q).round() as usize]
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
            minmax_line(&mut got, r, false, &mut Vec::new(), &mut Vec::new(), &mut Vec::new());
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
