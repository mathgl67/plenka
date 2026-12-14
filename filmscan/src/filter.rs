//! Image filters shared by the processing: box means, the guided filter,
//! running min/max, quantiles, and masks (dilation, inpainting).
//! Rows are filtered in parallel; columns by transposing.

use std::thread;

fn threads() -> usize {
    thread::available_parallelism().map(|n| n.get()).unwrap_or(4)
}

/// Apply `f(scratch, row)` to every row of `data`, in parallel; each
/// thread makes its scratch space once with `init`.
fn par_rows<S, I: Fn() -> S + Sync, F: Fn(&mut S, &mut [f32]) + Sync>(data: &mut [f32], width: usize, init: I, f: F) {
    if width == 0 {
        return;
    }
    let rows = data.len() / width;
    let per = rows.div_ceil(threads()).max(1);
    thread::scope(|s| {
        for chunk in data.chunks_mut(per * width) {
            let (f, init) = (&f, &init);
            s.spawn(move || {
                let mut scratch = init();
                for row in chunk.chunks_mut(width) {
                    f(&mut scratch, row);
                }
            });
        }
    });
}

fn transpose(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    const B: usize = 64;
    let mut dst = vec![0.0f32; w * h];
    for by in (0..h).step_by(B) {
        for bx in (0..w).step_by(B) {
            for y in by..(by + B).min(h) {
                for x in bx..(bx + B).min(w) {
                    dst[x * h + y] = src[y * w + x];
                }
            }
        }
    }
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
    let mut d = data;
    box_rows(&mut d, w, r);
    let mut t = transpose(&d, w, h);
    box_rows(&mut t, h, r);
    transpose(&t, h, w)
}

/// Mean over a square of side `2r + 1` around each pixel of `v`, `w` x
/// `h` (see [`box_mean_vec`]).
pub(crate) fn box_mean(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    box_mean_vec(v.to_vec(), w, h, r)
}

/// Guided filter of `p` by `guide`, radius `r`, edge threshold `eps`.
pub(crate) fn guided(guide: &[f32], p: &[f32], w: usize, h: usize, r: usize, eps: f32) -> Vec<f32> {
    let mean_i = box_mean(guide, w, h, r);
    let mean_p = box_mean(p, w, h, r);
    let ip: Vec<f32> = guide.iter().zip(p).map(|(i, p)| i * p).collect();
    let ii: Vec<f32> = guide.iter().map(|i| i * i).collect();
    let (corr_ip, corr_ii) = (box_mean(&ip, w, h, r), box_mean(&ii, w, h, r));
    let a: Vec<f32> = (0..p.len()).map(|k| (corr_ip[k] - mean_i[k] * mean_p[k]) / ((corr_ii[k] - mean_i[k] * mean_i[k]).max(0.0) + eps)).collect();
    let b: Vec<f32> = (0..p.len()).map(|k| mean_p[k] - a[k] * mean_i[k]).collect();
    let (a, b) = (box_mean(&a, w, h, r), box_mean(&b, w, h, r));
    (0..p.len()).map(|k| a[k] * guide[k] + b[k]).collect()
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
    let m: Vec<f32> = mask.iter().map(|&v| v as f32).collect();
    minmax2d(m, w, h, r, true).iter().map(|&v| if v > 0.0 { 255 } else { 0 }).collect()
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
