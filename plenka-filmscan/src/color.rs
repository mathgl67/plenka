// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Output color spaces (`--color-space`): sRGB, Adobe RGB (1998) and
//! ProPhoto RGB (ROMM).
//!
//! The rendering works in scene-linear values on sRGB primaries. For a
//! wider space they are converted by a 3 x 3 matrix before the shoulder
//! and the encoding, so that saturated colors sRGB would clip (negative
//! components) are kept. The matrix comes from the same D50-adapted
//! colorants the ICC profiles carry, so the files and their profiles agree.
//! The tone curves are the ones the profiles state: sRGB's, and pure gamma
//! 563/256 (Adobe RGB) and 461/256 (ProPhoto, its ICC `curv` value).

use rayon::prelude::*;
/// An output RGB color space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Space {
    Srgb,
    AdobeRgb,
    ProPhoto,
}

/// sRGB colorants, Bradford-adapted to D50 (columns: red, green, blue XYZ).
pub const SRGB_D50: [[f64; 3]; 3] = [[0.436_066_6, 0.385_151_5, 0.143_078_4], [0.222_504_5, 0.716_878_6, 0.060_616_9], [0.013_932_2, 0.097_104_5, 0.714_173_3]];
/// Adobe RGB (1998) colorants, adapted to D50.
pub const ADOBE_D50: [[f64; 3]; 3] = [[0.609_755_9, 0.205_240_1, 0.149_224_0], [0.311_124_2, 0.625_656_0, 0.063_219_7], [0.019_481_1, 0.060_890_2, 0.744_838_7]];
/// ProPhoto RGB colorants (D50 native).
pub const PROPHOTO_D50: [[f64; 3]; 3] = [[0.797_674_9, 0.135_191_7, 0.031_353_4], [0.288_040_2, 0.711_874_1, 0.000_085_7], [0.0, 0.0, 0.825_210_0]];

fn mul(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

fn inverse(m: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let c = |i: usize, j: usize| m[(i + 1) % 3][(j + 1) % 3] * m[(i + 2) % 3][(j + 2) % 3] - m[(i + 1) % 3][(j + 2) % 3] * m[(i + 2) % 3][(j + 1) % 3];
    let det: f64 = (0..3).map(|j| m[0][j] * c(0, j)).sum();
    std::array::from_fn(|i| std::array::from_fn(|j| c(j, i) / det))
}

/// Linear colors of a space of these D50-adapted `colorants` to linear sRGB.
pub fn colorants_to_srgb(colorants: &[[f64; 3]; 3]) -> Matrix {
    mul(&inverse(&SRGB_D50), colorants).map(|row| row.map(|v| v as f32))
}

/// sRGB's colorants under its own white, D65.
const SRGB_D65: [[f64; 3]; 3] = [[0.412_456_4, 0.357_576_1, 0.180_437_5], [0.212_672_9, 0.715_152_2, 0.072_175_0], [0.019_333_9, 0.119_192_0, 0.950_304_1]];

/// The linear colors of a camera, balanced on white, to linear sRGB, by its matrix
/// `from_xyz` (XYZ under D65 to its channels, as DNG has it): each row adds up to 1, so
/// grays stay. None when the matrix tells nothing.
pub fn camera_to_srgb(from_xyz: &[[f64; 3]; 3]) -> Option<Matrix> {
    let mut m = mul(from_xyz, &SRGB_D65);
    for row in &mut m {
        let sum: f64 = row.iter().sum();
        *row = row.map(|v| v / sum);
    }
    let m = inverse(&m).map(|row| row.map(|v| v as f32));
    m.iter().flatten().all(|v| v.is_finite() && v.abs() < 20.0).then_some(m)
}

impl Space {
    /// The colorants of the space, D50-adapted.
    pub fn colorants(self) -> [[f64; 3]; 3] {
        match self {
            Space::Srgb => SRGB_D50,
            Space::AdobeRgb => ADOBE_D50,
            Space::ProPhoto => PROPHOTO_D50,
        }
    }

    /// The luminance of linear values in this space: the Y row of its
    /// colorants, normalized to sum to 1.
    pub fn luma(self) -> [f32; 3] {
        let y = self.colorants()[1];
        let sum: f64 = y.iter().sum();
        y.map(|v| (v / sum) as f32)
    }

    /// The pure gamma of the space's tone curve; `None` for sRGB's curve.
    pub fn gamma(self) -> Option<f64> {
        match self {
            Space::Srgb => None,
            Space::AdobeRgb => Some(563.0 / 256.0),
            Space::ProPhoto => Some(461.0 / 256.0),
        }
    }

    /// Linear sRGB to linear values in this space.
    pub fn from_srgb(self) -> [[f32; 3]; 3] {
        let m = mul(&inverse(&self.colorants()), &SRGB_D50);
        m.map(|row| row.map(|v| v as f32))
    }

    /// Encode a linear value 0..1 with the space's tone curve.
    pub fn encode(self, l: f32) -> f32 {
        let l = l.clamp(0.0, 1.0);
        match self.gamma() {
            None => crate::negative::srgb_encode(l),
            Some(g) => l.powf(1.0 / g as f32),
        }
    }

    /// Decode an encoded value back to linear.
    pub fn decode(self, v: f32) -> f32 {
        let v = v.clamp(0.0, 1.0);
        match self.gamma() {
            None => {
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            }
            Some(g) => v.powf(g as f32),
        }
    }
}

/// A 3 x 3 matrix of linear colors.
pub type Matrix = [[f32; 3]; 3];

/// The matrix that changes nothing.
pub const SAME: Matrix = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// A slide's transmissions as Epson's V700 reads them, to linear sRGB.
/// Measured on eight Velvia slides against VueScan's scans of them on the
/// same scanner, a balance left free for each frame (docs/slide-colors.md);
/// each row adds up to 1, so grays stay.
const V700_SLIDES: Matrix = [[1.33, -0.40, 0.07], [0.07, 0.98, -0.05], [0.03, -0.42, 1.39]];

/// The matrix for slides of `scanner`, as a scan names it: the V700 and V750,
/// and the V800 and V850, their successors (not measured themselves).
pub fn slide_matrix(scanner: &str) -> Option<Matrix> {
    ["V700", "V750", "V800", "V850"].iter().any(|m| scanner.contains(m)).then_some(V700_SLIDES)
}

/// `m` acting by `strength` (0: not at all), on planes whose channels were
/// multiplied by `gains` already: what the gains after the matrix would give.
pub fn partial(m: &Matrix, strength: f32, gains: [f32; 3]) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| {
        let same = if i == j { 1.0 } else { 0.0 };
        (same + strength * (m[i][j] - same)) * gains[i] / gains[j]
    }))
}

/// Apply a 3 x 3 matrix to linear planes in place.
pub fn transform(planes: &mut [Vec<f32>], m: &[[f32; 3]; 3]) {
    let [r, g, b] = planes else { return };
    (r, g, b).into_par_iter().for_each(|(r, g, b)| {
        let (x, y, z) = (*r, *g, *b);
        *r = m[0][0] * x + m[0][1] * y + m[0][2] * z;
        *g = m[1][0] * x + m[1][1] * y + m[1][2] * z;
        *b = m[2][0] * x + m[2][1] * y + m[2][2] * z;
    });
}

/// Bring linear planes in `space` within its gamut at the bottom: a color
/// with a channel below 0 (more saturated than the space's primaries) is
/// moved towards the gray of its luminance until that channel is 0, instead
/// of the channel being clipped, which turns its hue and raises its
/// luminance. Highlights past 1 are the shoulder's.
pub fn into_gamut(planes: &mut [Vec<f32>], space: Space) {
    let [r, g, b] = planes else { return };
    let w = space.colorants()[1];
    let sum: f64 = w.iter().sum();
    let w = w.map(|v| (v / sum) as f32);
    (r, g, b).into_par_iter().for_each(|(r, g, b)| {
        let min = r.min(*g).min(*b);
        if min >= 0.0 {
            return;
        }
        let y = w[0] * *r + w[1] * *g + w[2] * *b;
        if y <= 0.0 {
            (*r, *g, *b) = (0.0, 0.0, 0.0);
            return;
        }
        let t = y / (y - min);
        for v in [r, g, b] {
            *v = y + t * (*v - y);
        }
    });
}

/// Encoded planes in `space` to encoded sRGB (clipped), for previews such
/// as the contact sheet.
pub fn to_srgb(planes: &[Vec<f32>], space: Space) -> Vec<Vec<f32>> {
    if space == Space::Srgb || planes.len() != 3 {
        return planes.to_vec();
    }
    let mut lin: Vec<Vec<f32>> = planes.iter().map(|p| p.par_iter().map(|&v| space.decode(v)).collect()).collect();
    let back = mul(&inverse(&SRGB_D50), &space.colorants()).map(|row| row.map(|v| v as f32));
    transform(&mut lin, &back);
    lin.iter().map(|p| p.par_iter().map(|&v| Space::Srgb.encode(v)).collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_matrix_keeps_grays() {
        // The D750's.
        let m = camera_to_srgb(&[[0.902, -0.289, -0.0715], [-0.4535, 1.2436, 0.2348], [-0.0934, 0.1919, 0.7086]]).unwrap();
        assert!(m.iter().all(|row| (row.iter().sum::<f32>() - 1.0).abs() < 1e-5), "{m:?}");
        assert!((0..3).all(|i| m[i][i] > 1.0), "{m:?}");
        assert_eq!(camera_to_srgb(&[[0.0; 3]; 3]), None);
        assert_eq!(camera_to_srgb(&[[1.0, 0.0, 0.0]; 3]), None);
    }

    #[test]
    fn a_slide_matrix_keeps_grays() {
        let m = slide_matrix("Epson Perfection V800 Photo / V850 Pro").unwrap();
        assert!(m.iter().all(|r| (r.iter().sum::<f32>() - 1.0).abs() < 1e-6));
        assert_eq!(slide_matrix("Epson Perfection V600"), None);
        assert_eq!(partial(&m, 0.0, [1.0; 3]), [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    }

    #[test]
    fn colors_past_the_gamut_keep_their_hue_and_luminance() {
        // A cyan more saturated than sRGB: red below 0.
        let mut p = vec![vec![-0.1f32, 0.3, 0.5], vec![0.4, 0.2, 0.5], vec![0.5, 0.2, 0.5]];
        let w = Space::Srgb.colorants()[1];
        let s: f64 = w.iter().sum();
        let y = |p: &[Vec<f32>], i: usize| (0..3).map(|c| p[c][i] * (w[c] / s) as f32).sum::<f32>();
        let before = p.clone();
        into_gamut(&mut p, Space::Srgb);
        assert!((0..3).all(|i| p[0][i] >= -1e-6 && p[1][i] >= 0.0 && p[2][i] >= 0.0));
        assert!((y(&p, 0) - y(&before, 0)).abs() < 1e-6);
        // Still cyan: green and blue keep their order, red the lowest.
        assert!(p[0][0].abs() < 1e-6 && p[2][0] > p[1][0] && p[1][0] > 0.0);
        // Colors in gamut are untouched.
        assert_eq!([p[0][1], p[0][2], p[1][1], p[2][2]], [before[0][1], before[0][2], before[1][1], before[2][2]]);
        // A luminance of 0 or less has no color to keep: black.
        let mut p = vec![vec![-0.5f32], vec![0.1], vec![0.2]];
        into_gamut(&mut p, Space::Srgb);
        assert_eq!(p, [[0.0], [0.0], [0.0]]);
    }

    #[test]
    fn white_stays_white_and_srgb_is_identity() {
        for s in [Space::Srgb, Space::AdobeRgb, Space::ProPhoto] {
            let m = s.from_srgb();
            for row in m {
                assert!((row.iter().sum::<f32>() - 1.0).abs() < 2e-3, "{s:?} {row:?}");
            }
        }
        let m = Space::Srgb.from_srgb();
        for (i, row) in m.iter().enumerate() {
            for (j, v) in row.iter().enumerate() {
                assert!((v - if i == j { 1.0 } else { 0.0 }).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn wider_spaces_hold_what_srgb_clips() {
        // A saturated green beyond sRGB: negative red and blue in sRGB.
        let mut p = vec![vec![-0.05f32], vec![0.6], vec![-0.03]];
        transform(&mut p, &Space::ProPhoto.from_srgb());
        assert!(p.iter().all(|c| c[0] >= 0.0), "{p:?}");
        // sRGB red is inside Adobe RGB and ProPhoto, with less red there.
        for s in [Space::AdobeRgb, Space::ProPhoto] {
            let mut q = vec![vec![1.0f32], vec![0.0], vec![0.0]];
            transform(&mut q, &s.from_srgb());
            assert!(q[0][0] < 1.0 && q.iter().all(|c| c[0] >= -1e-6), "{s:?} {q:?}");
        }
    }

    #[test]
    fn round_trip_to_srgb_for_previews() {
        let srgb = [vec![0.8f32, 0.2], vec![0.4, 0.5], vec![0.1, 0.9]];
        for s in [Space::AdobeRgb, Space::ProPhoto] {
            let mut lin: Vec<Vec<f32>> = srgb.iter().map(|p| p.iter().map(|&v| Space::Srgb.decode(v)).collect()).collect();
            transform(&mut lin, &s.from_srgb());
            let enc: Vec<Vec<f32>> = lin.iter().map(|p| p.iter().map(|&v| s.encode(v)).collect()).collect();
            let back = to_srgb(&enc, s);
            for c in 0..3 {
                for k in 0..2 {
                    assert!((back[c][k] - srgb[c][k]).abs() < 2e-3, "{s:?} {back:?}");
                }
            }
        }
    }
}
