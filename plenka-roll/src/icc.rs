// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Minimal ICC v2 display profiles for the sRGB-encoded positives: sRGB
//! (primaries Bradford-adapted to D50, as ICC profiles require) and a gray
//! profile with the same tone curve, so viewers and editors read the files
//! the same way.

fn s15f16(v: f64) -> [u8; 4] {
    ((v * 65536.0).round() as i32).to_be_bytes()
}

fn xyz(x: f64, y: f64, z: f64) -> Vec<u8> {
    let mut t = b"XYZ \0\0\0\0".to_vec();
    for v in [x, y, z] {
        t.extend_from_slice(&s15f16(v));
    }
    t
}

/// The sRGB tone curve (decoding), as a 1024-entry table.
fn srgb_curve() -> Vec<u8> {
    const N: u32 = 1024;
    let mut t = b"curv\0\0\0\0".to_vec();
    t.extend_from_slice(&N.to_be_bytes());
    for i in 0..N {
        let v = i as f64 / (N - 1) as f64;
        let l = if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        t.extend_from_slice(&((l * 65535.0).round() as u16).to_be_bytes());
    }
    t
}

fn desc(text: &str) -> Vec<u8> {
    let mut t = b"desc\0\0\0\0".to_vec();
    t.extend_from_slice(&(text.len() as u32 + 1).to_be_bytes());
    t.extend_from_slice(text.as_bytes());
    t.push(0);
    t.extend_from_slice(&[0; 4]); // Unicode language
    t.extend_from_slice(&[0; 4]); // Unicode count
    t.extend_from_slice(&[0; 2]); // ScriptCode code
    t.push(0); // ScriptCode count
    t.extend_from_slice(&[0; 67]);
    t
}

fn text(s: &str) -> Vec<u8> {
    let mut t = b"text\0\0\0\0".to_vec();
    t.extend_from_slice(s.as_bytes());
    t.push(0);
    t
}

/// D50, the profile connection space white.
const D50: (f64, f64, f64) = (0.9642, 1.0, 0.8249);

fn profile(color_space: &[u8; 4], tags: Vec<(&[u8; 4], Vec<u8>)>) -> Vec<u8> {
    let table_len = 4 + 12 * tags.len();
    let mut body = Vec::new();
    let mut table = (tags.len() as u32).to_be_bytes().to_vec();
    let mut shared: Vec<(Vec<u8>, u32)> = Vec::new();
    for (sig, data) in &tags {
        // Identical tag data (the three TRCs) is stored once.
        let offset = match shared.iter().find(|(d, _)| d == data) {
            Some((_, o)) => *o,
            None => {
                while body.len() % 4 != 0 {
                    body.push(0);
                }
                let o = (128 + table_len + body.len()) as u32;
                body.extend_from_slice(data);
                shared.push((data.clone(), o));
                o
            }
        };
        table.extend_from_slice(*sig);
        table.extend_from_slice(&offset.to_be_bytes());
        table.extend_from_slice(&(data.len() as u32).to_be_bytes());
    }
    while body.len() % 4 != 0 {
        body.push(0);
    }
    let size = (128 + table_len + body.len()) as u32;
    let mut h = Vec::with_capacity(size as usize);
    h.extend_from_slice(&size.to_be_bytes());
    h.extend_from_slice(&[0; 4]); // CMM
    h.extend_from_slice(&[0x02, 0x10, 0, 0]); // version 2.1
    h.extend_from_slice(b"mntr");
    h.extend_from_slice(color_space);
    h.extend_from_slice(b"XYZ ");
    h.extend_from_slice(&[0; 12]); // date
    h.extend_from_slice(b"acsp");
    h.extend_from_slice(&[0; 4]); // platform
    h.extend_from_slice(&[0; 4]); // flags
    h.extend_from_slice(&[0; 8]); // manufacturer, model
    h.extend_from_slice(&[0; 8]); // attributes
    h.extend_from_slice(&[0; 4]); // perceptual
    for v in [D50.0, D50.1, D50.2] {
        h.extend_from_slice(&s15f16(v));
    }
    h.extend_from_slice(&[0; 4]); // creator
    h.extend_from_slice(&[0; 44]); // id + reserved
    debug_assert_eq!(h.len(), 128);
    h.extend_from_slice(&table);
    h.extend_from_slice(&body);
    h
}

/// sRGB IEC 61966-2.1, D50-adapted colorants.
pub fn srgb() -> Vec<u8> {
    let trc = srgb_curve();
    profile(
        b"RGB ",
        vec![
            (b"desc", desc("sRGB (plenka)")),
            (b"cprt", text("No copyright, use freely")),
            (b"wtpt", xyz(D50.0, D50.1, D50.2)),
            (b"rXYZ", xyz(0.436_066_6, 0.222_504_5, 0.013_932_2)),
            (b"gXYZ", xyz(0.385_151_5, 0.716_878_6, 0.097_104_5)),
            (b"bXYZ", xyz(0.143_078_4, 0.060_616_9, 0.714_173_3)),
            (b"rTRC", trc.clone()),
            (b"gTRC", trc.clone()),
            (b"bTRC", trc),
        ],
    )
}

/// A pure-gamma tone curve, as ICC stores it (u8Fixed8: 563/256 for
/// Adobe RGB, 461/256 for ProPhoto).
fn gamma_curve(gamma: f64) -> Vec<u8> {
    let mut t = b"curv\0\0\0\0".to_vec();
    t.extend_from_slice(&1u32.to_be_bytes());
    t.extend_from_slice(&((gamma * 256.0).round() as u16).to_be_bytes());
    t
}

/// The RGB profile of an output color space.
pub fn rgb(space: plenka_filmscan::color::Space) -> Vec<u8> {
    use plenka_filmscan::color::Space;
    let name = match space {
        Space::Srgb => return srgb(),
        Space::AdobeRgb => "Adobe RGB (1998) compatible (plenka)",
        Space::ProPhoto => "ProPhoto RGB compatible (plenka)",
    };
    let trc = gamma_curve(space.gamma().unwrap_or(2.2));
    let m = space.colorants();
    profile(
        b"RGB ",
        vec![
            (b"desc", desc(name)),
            (b"cprt", text("No copyright, use freely")),
            (b"wtpt", xyz(D50.0, D50.1, D50.2)),
            (b"rXYZ", xyz(m[0][0], m[1][0], m[2][0])),
            (b"gXYZ", xyz(m[0][1], m[1][1], m[2][1])),
            (b"bXYZ", xyz(m[0][2], m[1][2], m[2][2])),
            (b"rTRC", trc.clone()),
            (b"gTRC", trc.clone()),
            (b"bTRC", trc),
        ],
    )
}

/// Gray with the sRGB tone curve (what the B&W positives are encoded in).
pub fn gray_srgb() -> Vec<u8> {
    profile(
        b"GRAY",
        vec![
            (b"desc", desc("Gray, sRGB curve (plenka)")),
            (b"cprt", text("No copyright, use freely")),
            (b"wtpt", xyz(D50.0, D50.1, D50.2)),
            (b"kTRC", srgb_curve()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_formed() {
        use plenka_filmscan::color::Space;
        for p in [srgb(), gray_srgb(), rgb(Space::AdobeRgb), rgb(Space::ProPhoto)] {
            assert_eq!(u32::from_be_bytes(p[0..4].try_into().unwrap()) as usize, p.len());
            assert_eq!(&p[36..40], b"acsp");
            let n = u32::from_be_bytes(p[128..132].try_into().unwrap()) as usize;
            for i in 0..n {
                let e = 132 + 12 * i;
                let off = u32::from_be_bytes(p[e + 4..e + 8].try_into().unwrap()) as usize;
                let len = u32::from_be_bytes(p[e + 8..e + 12].try_into().unwrap()) as usize;
                assert!(off.is_multiple_of(4) && off + len <= p.len());
            }
        }
        // The colorants stored in the profile add up to its white point.
        let p = srgb();
        let tag = |sig: &[u8; 4]| -> [f64; 3] {
            let n = u32::from_be_bytes(p[128..132].try_into().unwrap()) as usize;
            let e = (0..n).map(|i| 132 + 12 * i).find(|&e| &p[e..e + 4] == sig).unwrap();
            let off = u32::from_be_bytes(p[e + 4..e + 8].try_into().unwrap()) as usize;
            assert_eq!(&p[off..off + 4], b"XYZ ");
            std::array::from_fn(|k| i32::from_be_bytes(p[off + 8 + 4 * k..off + 12 + 4 * k].try_into().unwrap()) as f64 / 65536.0)
        };
        let (r, g, b, w) = (tag(b"rXYZ"), tag(b"gXYZ"), tag(b"bXYZ"), tag(b"wtpt"));
        for k in 0..3 {
            assert!((r[k] + g[k] + b[k] - w[k]).abs() < 1e-3, "{k}: {} vs {}", r[k] + g[k] + b[k], w[k]);
        }
    }
}
