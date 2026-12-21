// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Which way up a positive goes (`--rotate auto`).
//!
//! Each frame's four sides are measured on the negative, as scanned:
//! - how bright the positive is there (a denser negative is a brighter
//!   positive): skies, lamps and windows are up;
//! - how smooth it is: sky, ceilings and walls are up, the ground and the
//!   foreground below are busier;
//! - on color film, how blue it is: the sky.
//!
//! Each cue is scaled by how much it varies over the roll, so that a frame
//! with a weak cue counts less than one with a strong cue. A frame takes
//! the side its cues point to, pulled towards the side most frames of the
//! roll point to: a roll shot with the camera held one way follows it,
//! unless a frame clearly says otherwise; a roll with no common side
//! leaves each frame to itself. Measured on the sample rolls (52 frames):
//! 47 right, against 34 when only brightness and left or right counted.

use rayon::prelude::*;

/// A side of the frame, as scanned and mirrored (`--mirror`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    /// The clockwise rotation that brings this side to the top.
    pub fn rotation(self) -> u16 {
        match self {
            Side::Top => 0,
            Side::Left => 90,
            Side::Bottom => 180,
            Side::Right => 270,
        }
    }

    const ALL: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];
}

/// What a frame's sides show, in the order left, right, top, bottom, as
/// scanned (not mirrored): bands from 5% to 35% of the frame inwards from
/// each edge, without their 10% ends.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sides {
    /// Mean density (log10 of 1/transmission, channels averaged).
    pub density: [f64; 4],
    /// Minus the mean density step between neighbouring points of a
    /// coarse grid (the frame's long edge in [`GRID`] points): higher is
    /// smoother.
    pub smooth: [f64; 4],
    /// Color film: mean blue minus red density (a bluer positive).
    pub blue: Option<[f64; 4]>,
}

impl Sides {
    /// The cues of a slide, measured as a negative's: its sky is clear and
    /// its blue passes, where a negative's are dense.
    pub fn of_slide(mut self) -> Sides {
        self.density = self.density.map(|d| -d);
        self.blue = self.blue.map(|b| b.map(|v| -v));
        self
    }

    fn mirrored(mut self) -> Sides {
        self.density.swap(0, 1);
        self.smooth.swap(0, 1);
        if let Some(b) = &mut self.blue {
            b.swap(0, 1);
        }
        self
    }
}

/// Points along the long edge of the grid the sides are measured on.
const GRID: usize = 150;
/// The weight of each cue, in units of its variation over the roll.
const DENSITY: f64 = 1.0;
const SMOOTH: f64 = 0.5;
const BLUE: f64 = 1.5;
/// How strongly a frame is pulled to the roll's sides: the weight of the
/// log of the share of frames pointing to each.
const PULL: f64 = 4.5;

/// The [`Sides`] of a frame `w` x `h` (1 or 3 linear planes).
pub fn side_cues(planes: &[&[f32]], w: usize, h: usize) -> Sides {
    if w < 10 || h < 10 || planes.is_empty() {
        return Sides::default();
    }
    // The grid: mean density of blocks, a few points sampled in each.
    let block = w.max(h).div_ceil(GRID).max(1);
    let (gw, gh) = (w / block, h / block);
    if gw < 4 || gh < 4 {
        return Sides::default();
    }
    let step = (block / 8).max(1);
    // Each block's own sum, blocks in parallel.
    let grid = |p: &[f32]| -> Vec<f64> {
        (0..gw * gh)
            .into_par_iter()
            .map(|i| {
                let (x0, y0) = (i % gw * block, i / gw * block);
                let (mut sum, mut n) = (0.0, 0usize);
                for y in (y0..y0 + block).step_by(step) {
                    for x in (x0..x0 + block).step_by(step) {
                        sum += -(p[y * w + x].max(1e-4) as f64).log10();
                        n += 1;
                    }
                }
                sum / n as f64
            })
            .collect()
    };
    let dens: Vec<Vec<f64>> = planes.par_iter().map(|p| grid(p)).collect();
    let lum: Vec<f64> = (0..gw * gh).map(|i| dens.iter().map(|d| d[i]).sum::<f64>() / dens.len() as f64).collect();
    let in_band = |side: usize, x: usize, y: usize| {
        let (fx, fy) = (x as f64 / gw as f64, y as f64 / gh as f64);
        let (near, far, inner) = (0.05..0.35, 0.65..0.95, 0.1..0.9);
        match side {
            0 => near.contains(&fx) && inner.contains(&fy),
            1 => far.contains(&fx) && inner.contains(&fy),
            2 => near.contains(&fy) && inner.contains(&fx),
            _ => far.contains(&fy) && inner.contains(&fx),
        }
    };
    let mut out = Sides { blue: (dens.len() == 3).then_some([0.0; 4]), ..Sides::default() };
    for side in 0..4 {
        let (mut d, mut step, mut blue, mut n) = (0.0, 0.0, 0.0, 0.0);
        for y in 0..gh - 1 {
            for x in 0..gw - 1 {
                if in_band(side, x, y) {
                    let i = y * gw + x;
                    d += lum[i];
                    step += (lum[i + 1] - lum[i]).abs() + (lum[i + gw] - lum[i]).abs();
                    if dens.len() == 3 {
                        blue += dens[2][i] - dens[0][i];
                    }
                    n += 1.0;
                }
            }
        }
        let n = f64::max(n, 1.0);
        out.density[side] = d / n;
        out.smooth[side] = -step / n;
        if let Some(b) = &mut out.blue {
            b[side] = blue / n;
        }
    }
    out
}

/// The orientation of a roll.
#[derive(Debug, Clone, PartialEq)]
pub struct Orientation {
    /// The side most frames point to.
    pub up: Side,
    /// How many frames point to each side on their own (left, right,
    /// top, bottom; mirrored).
    pub votes: [usize; 4],
    /// Per frame: the side brought to the top.
    pub frames: Vec<Side>,
}

/// The orientation of every frame of a roll, from their [`side_cues`].
/// `mirror`: the positives are mirrored left-right before turning.
pub fn orient(sides: &[Sides], mirror: bool) -> Orientation {
    let sides: Vec<Sides> = sides.iter().map(|&s| if mirror { s.mirrored() } else { s }).collect();
    // Each cue: its deviation from the frame's mean over the four sides,
    // in units of the roll's RMS deviation.
    let deviation = |v: [f64; 4]| {
        let m = v.iter().sum::<f64>() / 4.0;
        v.map(|x| x - m)
    };
    let scaled = |cue: &dyn Fn(&Sides) -> Option<[f64; 4]>| -> Vec<[f64; 4]> {
        let devs: Vec<[f64; 4]> = sides.iter().map(|s| cue(s).map_or([0.0; 4], deviation)).collect();
        let n = devs.len() * 4;
        let rms = (devs.iter().flatten().map(|x| x * x).sum::<f64>() / n.max(1) as f64).sqrt();
        // Below a millionth of a density unit, sides do not differ.
        if rms < 1e-6 {
            return vec![[0.0; 4]; devs.len()];
        }
        devs.into_iter().map(|d| d.map(|x| x / rms)).collect()
    };
    let (density, smooth, blue) = (scaled(&|s| Some(s.density)), scaled(&|s| Some(s.smooth)), scaled(&|s| s.blue));
    let scores: Vec<[f64; 4]> =
        (0..sides.len()).map(|i| [0, 1, 2, 3].map(|k| DENSITY * density[i][k] + SMOOTH * smooth[i][k] + BLUE * blue[i][k])).collect();
    // The best side; on a tie the right, as the contact sheet shows frames.
    let best = |v: [f64; 4]| [3, 2, 0, 1].into_iter().max_by(|&a, &b| v[a].total_cmp(&v[b])).unwrap();
    let mut votes = [0usize; 4];
    for s in &scores {
        votes[best(*s)] += 1;
    }
    // The roll's pull: the log of each side's share of the votes (one
    // more each, so that no side is ruled out).
    let total = (sides.len() + 4) as f64;
    let pull = votes.map(|v| PULL * ((v + 1) as f64 / total).ln());
    let up = Side::ALL[[3, 2, 0, 1].into_iter().max_by_key(|&k| votes[k]).unwrap()];
    let frames = scores.iter().map(|s| Side::ALL[best([0, 1, 2, 3].map(|k| s[k] + pull[k]))]).collect();
    Orientation { up, votes, frames }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame `w` x `h` whose positive is brighter (denser negative)
    /// towards `side`.
    fn frame(w: usize, h: usize, side: Side, strength: f32) -> Vec<f32> {
        (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
                let f = match side {
                    Side::Left => 1.0 - x,
                    Side::Right => x,
                    Side::Top => 1.0 - y,
                    Side::Bottom => y,
                };
                // Density 0.3 to 0.3 + strength.
                10f32.powf(-(0.3 + strength * f))
            })
            .collect()
    }

    fn cues(p: &[f32], w: usize, h: usize) -> Sides {
        side_cues(&[p], w, h)
    }

    #[test]
    fn sides_are_measured_where_they_are() {
        let p = frame(60, 40, Side::Left, 1.0);
        let c = cues(&p, 60, 40);
        let [l, r, t, b] = c.density;
        assert!(l > r + 0.3, "{l} {r}");
        assert!((t - b).abs() < 0.01);
        assert_eq!(c.blue, None);
    }

    #[test]
    fn the_smooth_side_and_the_blue_side_are_up() {
        let (w, h) = (300, 200);
        // Even density; the bottom half busy (a fine checkerboard of
        // density), the top half smooth.
        let p: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let d = if y > h / 2 && (x / 4 + y / 4) % 2 == 0 { 0.8 } else { 0.5 };
                10f32.powf(-d)
            })
            .collect();
        let c = cues(&p, w, h);
        assert!(c.smooth[2] > c.smooth[3] + 0.05, "{:?}", c.smooth);
        // Color: the same density everywhere, the top denser in blue and
        // clearer in red (a blue sky on the positive).
        let plane = |shift: f32| -> Vec<f32> {
            (0..w * h).map(|i| 10f32.powf(-(0.6 + if i / w < h / 2 { shift } else { 0.0 }))).collect()
        };
        let (red, green, blue) = (plane(-0.2), plane(0.0), plane(0.2));
        let c = side_cues(&[&red, &green, &blue], w, h);
        let b = c.blue.unwrap();
        assert!(b[2] > b[3] + 0.3, "{b:?}");
        assert!((c.density[2] - c.density[3]).abs() < 0.01);
        assert_eq!(orient(&[c], false).frames, [Side::Top]);
    }

    #[test]
    fn the_roll_pulls_and_clear_frames_turn() {
        let light = |side, s| cues(&frame(60, 40, side, s), 60, 40);
        // Most frames lighter on the left; one lighter on the right, a
        // little; one much lighter at the top.
        let roll = [light(Side::Left, 0.5), light(Side::Left, 0.4), light(Side::Right, 0.1), light(Side::Top, 1.5)];
        let o = orient(&roll, false);
        assert_eq!(o.up, Side::Left);
        assert_eq!(o.votes, [2, 1, 1, 0]);
        // The weak right frame follows the roll; the strong top one turns.
        assert_eq!(o.frames, [Side::Left, Side::Left, Side::Left, Side::Top]);
        assert_eq!(o.frames.iter().map(|s| s.rotation()).collect::<Vec<_>>(), [90, 90, 90, 0]);
        // In a longer roll held one way, the same frame does not: one frame
        // must say more than the roll's pull.
        let long: Vec<Sides> = [vec![light(Side::Left, 0.5); 8], vec![light(Side::Top, 1.5)]].concat();
        assert_eq!(orient(&long, false).frames[8], Side::Left);
        // Mirrored, left is right.
        assert_eq!(orient(&roll, true).up, Side::Right);
        // No cue at all: as on the contact sheet.
        assert_eq!(orient(&[Sides::default()], false).frames, [Side::Right]);
    }
}
