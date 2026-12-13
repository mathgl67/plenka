//! Local tone (`--local`): large bright and dark areas brought towards
//! middle grey, as a printer dodges and burns. A white interior keeps its
//! texture, a room seen against a window opens up, and the window keeps
//! some of its view.
//!
//! The picture's log luminance is split into a base (its large areas, from
//! an edge-preserving guided filter, so that a window frame does not halo)
//! and detail (everything finer). The base's distance from middle grey is
//! reduced; the detail is kept. The gain is the same on every channel, so
//! colors keep their hue.
//!
//! The filter runs on a reduced picture (about 1000 px on its long side);
//! its coefficients are interpolated back to full size, which keeps the
//! base's edges where the picture's are (the "fast guided filter").

/// How much of the base's distance from grey is removed at strength 1.
const COMPRESSION: f32 = 0.5;
/// Largest change, in stops, at strength 1.
const MAX_STOPS: f32 = 2.0;
/// Long side of the reduced picture the filter runs on, in pixels.
const WORK_SIZE: usize = 1000;
/// Filter radius: the size of an "area", as a share of the long side.
const RADIUS: f32 = 1.0 / 40.0;
/// Edge threshold of the guided filter, in stops squared: edges of more
/// than about a stop are kept in the base.
const EPS: f32 = 0.25;

/// Mean over a square of side `2r + 1` around each pixel (clamped at the
/// borders), by running sums: rows, then columns.
pub(crate) fn box_mean(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let pass = |src: &[f32], len: usize, count: usize, at: &dyn Fn(usize, usize) -> usize| -> Vec<f32> {
        let mut out = vec![0f32; src.len()];
        let mut sums = vec![0f64; len + 1];
        for line in 0..count {
            for i in 0..len {
                sums[i + 1] = sums[i] + src[at(line, i)] as f64;
            }
            for i in 0..len {
                let (a, b) = (i.saturating_sub(r), (i + r + 1).min(len));
                out[at(line, i)] = ((sums[b] - sums[a]) / (b - a) as f64) as f32;
            }
        }
        out
    };
    let rows = pass(v, w, h, &|y, x| y * w + x);
    pass(&rows, h, w, &|x, y| y * w + x)
}

/// `v` (`w` x `h`) reduced by `f` in each direction, block means.
fn reduce(v: &[f32], w: usize, h: usize, f: usize) -> (Vec<f32>, usize, usize) {
    let (rw, rh) = (w.div_ceil(f), h.div_ceil(f));
    let mut sum = vec![0f32; rw * rh];
    let mut n = vec![0u32; rw * rh];
    for y in 0..h {
        for x in 0..w {
            let i = (y / f) * rw + x / f;
            sum[i] += v[y * w + x];
            n[i] += 1;
        }
    }
    (sum.iter().zip(&n).map(|(s, &n)| s / n.max(1) as f32).collect(), rw, rh)
}

/// Bilinear sample of the reduced `v` (`rw` x `rh`, factor `f`) at full
/// resolution pixel (x, y).
fn sample(v: &[f32], rw: usize, rh: usize, f: usize, x: usize, y: usize) -> f32 {
    let fx = ((x as f32 + 0.5) / f as f32 - 0.5).clamp(0.0, (rw - 1) as f32);
    let fy = ((y as f32 + 0.5) / f as f32 - 0.5).clamp(0.0, (rh - 1) as f32);
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = ((x0 + 1).min(rw - 1), (y0 + 1).min(rh - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let top = v[y0 * rw + x0] * (1.0 - tx) + v[y0 * rw + x1] * tx;
    let bottom = v[y1 * rw + x0] * (1.0 - tx) + v[y1 * rw + x1] * tx;
    top * (1.0 - ty) + bottom * ty
}

/// The gain for each pixel of a picture whose scene-linear luminance
/// (exposure applied, white about 1) is `lum`, `w` x `h`: large areas move
/// towards `key` by `strength` 0..1.
pub fn local_gain(lum: &[f32], w: usize, h: usize, key: f32, strength: f32) -> Vec<f32> {
    let s = strength.clamp(0.0, 1.0);
    if s == 0.0 || w < 4 || h < 4 {
        return vec![1.0; lum.len()];
    }
    let log: Vec<f32> = lum.iter().map(|&l| l.max(1e-4).log2()).collect();
    let f = w.max(h).div_ceil(WORK_SIZE).max(1);
    let (small, rw, rh) = reduce(&log, w, h, f);
    let r = ((rw.max(rh) as f32 * RADIUS).round() as usize).max(1);
    // Guided filter of the log luminance by itself: per window, a linear
    // fit a * I + b that follows edges stronger than EPS.
    let mean = box_mean(&small, rw, rh, r);
    let sq: Vec<f32> = small.iter().map(|v| v * v).collect();
    let mean_sq = box_mean(&sq, rw, rh, r);
    let a: Vec<f32> = mean.iter().zip(&mean_sq).map(|(m, m2)| (m2 - m * m).max(0.0)).map(|var| var / (var + EPS)).collect();
    let b: Vec<f32> = mean.iter().zip(&a).map(|(m, a)| m - a * m).collect();
    let (a, b) = (box_mean(&a, rw, rh, r), box_mean(&b, rw, rh, r));
    let key = key.max(1e-4).log2();
    let limit = MAX_STOPS * s;
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            let base = sample(&a, rw, rh, f, x, y) * log[y * w + x] + sample(&b, rw, rh, f, x, y);
            2f32.powf((-COMPRESSION * s * (base - key)).clamp(-limit, limit))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A dark room (0.03) with a bright window (2.0) in its top half; fine
    /// texture everywhere.
    fn room(w: usize, h: usize) -> Vec<f32> {
        (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let texture = 1.0 + 0.2 * (((x * 7 + y * 13) % 5) as f32 / 4.0 - 0.5);
                let window = x > w / 4 && x < w * 3 / 4 && y < h / 2;
                (if window { 2.0 } else { 0.03 }) * texture
            })
            .collect()
    }

    #[test]
    fn large_areas_move_towards_grey_and_edges_stay() {
        let (w, h) = (300, 200);
        let lum = room(w, h);
        assert!(local_gain(&lum, w, h, 0.18, 0.0).iter().all(|&g| g == 1.0));
        let g = local_gain(&lum, w, h, 0.18, 1.0);
        let at = |x: usize, y: usize| g[y * w + x];
        // The room opens up, the window comes down, within the limit.
        assert!(at(20, 150) > 2.0 && at(20, 150) <= 4.0 + 1e-4, "{}", at(20, 150));
        assert!(at(150, 50) < 0.6 && at(150, 50) >= 0.25 - 1e-4, "{}", at(150, 50));
        // No halo: right next to the window's edge, the room gets the room's
        // gain and the window the window's.
        assert!((at(72, 50) / at(20, 150) - 1.0).abs() < 0.15, "{} {}", at(72, 50), at(20, 150));
        assert!((at(78, 50) / at(150, 50) - 1.0).abs() < 0.15, "{} {}", at(78, 50), at(150, 50));
        // Fine texture is kept: neighbours in the room share their gain.
        assert!((at(20, 150) / at(21, 150) - 1.0).abs() < 0.05);
    }

    #[test]
    fn a_picture_at_grey_is_left_alone() {
        let lum = vec![0.18f32; 64 * 48];
        assert!(local_gain(&lum, 64, 48, 0.18, 1.0).iter().all(|&g| (g - 1.0).abs() < 1e-3));
    }
}
