// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

use super::dng::TILE;
use super::*;

/// The tags of a TIFF in `out`, and where the first IFD is.
fn tags(out: &[u8]) -> (usize, Vec<u16>) {
    assert_eq!(&out[..4], b"II*\0");
    let ifd = u32::from_le_bytes(out[4..8].try_into().unwrap()) as usize;
    let n = u16::from_le_bytes(out[ifd..ifd + 2].try_into().unwrap()) as usize;
    (ifd, (0..n).map(|i| u16::from_le_bytes(out[ifd + 2 + 12 * i..ifd + 4 + 12 * i].try_into().unwrap())).collect())
}

/// The values of LONG tag `tag`.
fn longs(out: &[u8], tag: u16) -> Vec<u32> {
    let (ifd, t) = tags(out);
    let e = ifd + 2 + 12 * t.iter().position(|&x| x == tag).unwrap();
    let count = u32::from_le_bytes(out[e + 4..e + 8].try_into().unwrap()) as usize;
    let at = if count == 1 { e + 8 } else { u32::from_le_bytes(out[e + 8..e + 12].try_into().unwrap()) as usize };
    (0..count).map(|i| u32::from_le_bytes(out[at + 4 * i..at + 4 * i + 4].try_into().unwrap())).collect()
}

#[test]
fn dng_is_a_valid_tiff() {
    let mut out = Vec::new();
    write_dng(&mut out, &Dng { width: 2, height: 1, channels: 3, data: &[1, 2, 3, 4, 5, 6], dpi: 2400 }, 1.5, None, None, Compression::None).unwrap();
    let (_, tags) = tags(&out);
    assert!(tags.windows(2).all(|w| w[0] < w[1]), "tags sorted");
    for t in [262, 50706, 50708, 50721, 50730] {
        assert!(tags.contains(&t), "tag {t}");
    }
    // The strip holds the samples, last in the file.
    let off = longs(&out, 273)[0] as usize;
    assert_eq!(off + 12, out.len());
    assert_eq!(&out[off..off + 4], &[1, 0, 2, 0]);
}

/// Compressed, in lossless JPEG tiles that give the samples back, edge
/// tiles padded.
#[test]
fn dng_tiles() {
    for (w, h, n) in [(300usize, 260usize, 3usize), (256, 10, 1)] {
        let data: Vec<u16> = (0..w * h * n).map(|i| (i as u16).wrapping_mul(31) ^ (i / 7) as u16).collect();
        let mut out = Vec::new();
        write_dng(&mut out, &Dng { width: w as u32, height: h as u32, channels: n as u32, data: &data, dpi: 2400 }, 0.0, None, None, Compression::Lossless).unwrap();
        let (_, t) = tags(&out);
        assert!(t.windows(2).all(|w| w[0] < w[1]) && !t.contains(&273) && !t.contains(&278));
        assert_eq!(longs(&out, 322), [TILE as u32]);
        // Read back whole by the reader.
        let back = parse(&out).unwrap();
        assert_eq!((back.width as usize, back.height as usize), (w, h));
        assert_eq!(back.data, data.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>());
        let (offsets, counts) = (longs(&out, 324), longs(&out, 325));
        let across = w.div_ceil(TILE);
        assert_eq!(offsets.len(), across * h.div_ceil(TILE));
        assert_eq!(*offsets.last().unwrap() as usize + *counts.last().unwrap() as usize, out.len());
        for (k, (&o, &c)) in offsets.iter().zip(&counts).enumerate() {
            let (tw, th, tn, tile) = crate::ljpeg::decode_within(&out[o as usize..(o + c) as usize], usize::MAX).unwrap();
            assert_eq!((tw, th, tn), (TILE, TILE, n));
            let (x0, y0) = (k % across * TILE, k / across * TILE);
            for y in 0..TILE {
                for x in 0..TILE {
                    let (sx, sy) = ((x0 + x).min(w - 1), (y0 + y).min(h - 1));
                    let want = &data[(sy * w + sx) * n..][..n];
                    assert_eq!(&tile[(y * TILE + x) * n..][..n], want, "tile {k} at {x}, {y}");
                }
            }
        }
    }
}
