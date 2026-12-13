//! Which way up a positive goes (`--rotate auto`).
//!
//! On the film, with the strip across the picture's width, a frame is the
//! way the camera is normally held: landscape on 24 x 36 and 6 x 7,
//! portrait on half frame and 6 x 4.5. The scanner sees the strips
//! running down the holder, so the picture's top is its left or right side:
//! a roll vote decides which, from where the frames are brighter (the sky,
//! the light). A frame taken with the camera turned is turned on its own,
//! only when its top or bottom is much brighter than its sides.
//!
//! The measures are on the negative (or its infrared-cleaned planes): a
//! denser negative is a brighter positive.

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
}

/// Density difference (log10) between the left and right halves for a
/// frame to vote.
const VOTE: f64 = 0.05;
/// A frame is turned on its own when its top and bottom differ by this
/// much density, and by `TURN_RATIO` times more than its left and right.
const TURN: f64 = 0.3;
const TURN_RATIO: f64 = 2.5;

/// How bright the positive is on each side: mean density (log10 of
/// 1/transmission, channels averaged) of the band from 10% to 40% of the
/// frame inwards from the left, right, top and bottom edges, as scanned
/// (not mirrored).
pub fn side_light(planes: &[&[f32]], w: usize, h: usize) -> [f64; 4] {
    if w < 10 || h < 10 || planes.is_empty() {
        return [0.0; 4];
    }
    let step = (((w * h) as f64 / 200_000.0).sqrt().ceil() as usize).max(1);
    let density = |x: usize, y: usize| -> f64 {
        planes.iter().map(|p| -(p[y * w + x].max(1e-4) as f64).log10()).sum::<f64>() / planes.len() as f64
    };
    let mean = |xs: std::ops::Range<usize>, ys: std::ops::Range<usize>| -> f64 {
        let (mut sum, mut n) = (0.0, 0usize);
        for y in ys.step_by(step) {
            for x in xs.clone().step_by(step) {
                sum += density(x, y);
                n += 1;
            }
        }
        sum / n.max(1) as f64
    };
    let (xi, yi) = (w / 10..w - w / 10, h / 10..h - h / 10);
    [
        mean(w / 10..w * 4 / 10, yi.clone()),
        mean(w * 6 / 10..w - w / 10, yi),
        mean(xi.clone(), h / 10..h * 4 / 10),
        mean(xi, h * 6 / 10..h - h / 10),
    ]
}

/// The orientation of a roll.
#[derive(Debug, Clone, PartialEq)]
pub struct Orientation {
    /// The side that is up on most frames.
    pub up: Side,
    /// Frames brighter on the left and on the right (mirrored).
    pub votes: (usize, usize),
    /// Per frame: the side brought to the top.
    pub frames: Vec<Side>,
}

/// The orientation of every frame of a roll, from their [`side_light`].
/// `mirror`: the positives are mirrored left-right before turning.
pub fn orient(lights: &[[f64; 4]], mirror: bool) -> Orientation {
    let lights: Vec<[f64; 4]> = lights.iter().map(|&[l, r, t, b]| if mirror { [r, l, t, b] } else { [l, r, t, b] }).collect();
    let left = lights.iter().filter(|s| s[0] - s[1] > VOTE).count();
    let right = lights.iter().filter(|s| s[1] - s[0] > VOTE).count();
    // A tie keeps the frames as the contact sheet shows them.
    let up = if left > right { Side::Left } else { Side::Right };
    let frames = lights
        .iter()
        .map(|&[l, r, t, b]| {
            let (across, along) = (t - b, l - r);
            if across.abs() > TURN && across.abs() > TURN_RATIO * along.abs() {
                if across > 0.0 { Side::Top } else { Side::Bottom }
            } else {
                up
            }
        })
        .collect();
    Orientation { up, votes: (left, right), frames }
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

    #[test]
    fn sides_are_measured_where_they_are() {
        let p = frame(60, 40, Side::Left, 1.0);
        let [l, r, t, b] = side_light(&[&p], 60, 40);
        assert!(l > r + 0.3, "{l} {r}");
        assert!((t - b).abs() < 0.01);
    }

    #[test]
    fn the_roll_votes_and_turned_frames_turn() {
        let light = |side, s| side_light(&[&frame(60, 40, side, s)], 60, 40);
        let roll = [light(Side::Left, 0.5), light(Side::Left, 0.4), light(Side::Right, 0.2), light(Side::Top, 1.0)];
        let o = orient(&roll, false);
        assert_eq!(o.up, Side::Left);
        assert_eq!(o.votes, (2, 1));
        // The right frame is outvoted; the strong top one turns.
        assert_eq!(o.frames, [Side::Left, Side::Left, Side::Left, Side::Top]);
        assert_eq!(o.frames.iter().map(|s| s.rotation()).collect::<Vec<_>>(), [90, 90, 90, 0]);
        // Mirrored, left is right.
        assert_eq!(orient(&roll, true).up, Side::Right);
        // No vote: as on the contact sheet.
        assert_eq!(orient(&[[0.5; 4]], false).frames, [Side::Right]);
    }
}
