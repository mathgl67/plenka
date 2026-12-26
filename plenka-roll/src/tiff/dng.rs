// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Linear DNG, a TIFF with a few more tags.

use super::write::{write_ifd, Kind, Val};
use super::Compression;
use rayon::prelude::*;
use std::io::{self, Write};

/// The side of a DNG's tiles.
pub(super) const TILE: usize = 256;

/// A DNG's preview, for the programs that show a file without developing it:
/// a baseline JPEG in sRGB (gray, or YCbCr without subsampling).
pub struct Preview {
    pub width: u32,
    pub height: u32,
    pub channels: u32,
    pub jpeg: Vec<u8>,
}

impl Preview {
    /// Its directory, besides the place and length of its strip.
    fn tags(&self) -> Vec<(u16, Val)> {
        let color = self.channels == 3;
        let mut tags = vec![
            (254, Val::Long(vec![1])), // a reduced picture
            (256, Val::Long(vec![self.width])),
            (257, Val::Long(vec![self.height])),
            (258, Val::Short(vec![8; self.channels as usize])),
            (259, Val::Short(vec![7])),
            (262, Val::Short(vec![if color { 6 } else { 1 }])),
            (277, Val::Short(vec![self.channels as u16])),
            (278, Val::Long(vec![self.height])),
            (284, Val::Short(vec![1])),
            (50970, Val::Long(vec![if color { 2 } else { 1 }])), // PreviewColorSpace: sRGB, gray
        ];
        if color {
            tags.push((530, Val::Short(vec![1, 1]))); // YCbCrSubSampling
            tags.push((532, Val::Rational([0, 255, 128, 255, 128, 255].map(|v| (v, 1)).to_vec()))); // ReferenceBlackWhite
        }
        tags
    }
}

/// A linear image for [`write_dng`]: `channels` (1 or 3) 16-bit samples
/// per pixel, interleaved.
pub struct Dng<'a> {
    pub width: u32,
    pub height: u32,
    pub channels: u32,
    pub data: &'a [u16],
    pub dpi: u32,
}

/// Linear DNG (LinearRaw, 16 bits): gray (1 channel) or RGB in linear sRGB
/// primaries, D65. `baseline_exposure`: stops the raw converter adds by
/// default (DNG BaselineExposure). Compressed: lossless JPEG in tiles of
/// [`TILE`] pixels, edge tiles padded with their last row and column. The raw
/// picture is the first, `preview` in a SubIFD.
pub fn write_dng(w: impl Write, img: &Dng<'_>, baseline_exposure: f32, preview: Option<Preview>, info: Option<&crate::exif::Info>, c: Compression) -> io::Result<()> {
    let &Dng { width, height, channels, data, dpi } = img;
    let srat = |v: f32| ((v * 10000.0).round() as i32, 10000);
    let mut tags = vec![
        (254, Val::Long(vec![0])),
        (256, Val::Long(vec![width])),
        (257, Val::Long(vec![height])),
        (258, Val::Short(vec![16; channels as usize])),
        (262, Val::Short(vec![34892])), // LinearRaw
        (271, Val::Ascii("plenka".into())),
        (272, Val::Ascii("film scan".into())),
        (274, Val::Short(vec![1])),
        (277, Val::Short(vec![channels as u16])),
        (282, Val::Rational(vec![(dpi, 1)])),
        (283, Val::Rational(vec![(dpi, 1)])),
        (284, Val::Short(vec![1])),
        (296, Val::Short(vec![2])),
        (305, Val::Ascii(format!("plenka {}", crate::VERSION))),
        (50706, Val::Byte(vec![1, 4, 0, 0])), // DNGVersion
        (50707, Val::Byte(vec![1, 1, 0, 0])), // DNGBackwardVersion
        (50708, Val::Ascii("plenka film scan".into())), // UniqueCameraModel
        (50714, Val::Long(vec![0; channels as usize])), // BlackLevel
        (50717, Val::Long(vec![65535; channels as usize])), // WhiteLevel
        (50730, Val::SRational(vec![srat(baseline_exposure)])), // BaselineExposure
    ];
    if channels == 3 {
        // XYZ (D65) to linear sRGB: the "camera" is linear sRGB.
        let m = [3.2406f32, -1.5372, -0.4986, -0.9689, 1.8758, 0.0415, 0.0557, -0.2040, 1.0570];
        tags.push((50721, Val::SRational(m.iter().map(|&v| srat(v)).collect()))); // ColorMatrix1
        tags.push((50778, Val::Short(vec![21]))); // CalibrationIlluminant1: D65
        tags.push((50728, Val::Rational(vec![(1, 1); 3]))); // AsShotNeutral
    }
    if let Some(p) = preview {
        tags.push((330, Val::Picture(p.tags(), p.jpeg)));
    }
    if let Some(i) = info {
        tags.push((700, Val::Byte(i.xmp.clone())));
        tags.extend(i.exif.tags(false));
    }
    match c {
        Compression::None => {
            tags.extend([(259, Val::Short(vec![1])), (278, Val::Long(vec![height]))]);
            let pixels: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
            write_ifd(w, tags, &[pixels], false, Kind::Classic)
        }
        Compression::Lossless => {
            tags.extend([(259, Val::Short(vec![7])), (322, Val::Long(vec![TILE as u32])), (323, Val::Long(vec![TILE as u32]))]);
            let (w_px, h_px, n) = (width as usize, height as usize, channels as usize);
            let across = w_px.div_ceil(TILE);
            let tiles: Vec<Vec<u8>> = (0..across * h_px.div_ceil(TILE))
                .into_par_iter()
                .map(|t| {
                    let (x0, y0) = (t % across * TILE, t / across * TILE);
                    let mut tile = Vec::with_capacity(TILE * TILE * n);
                    for y in 0..TILE {
                        let row = (y0 + y).min(h_px - 1) * w_px;
                        for x in 0..TILE {
                            let p = (row + (x0 + x).min(w_px - 1)) * n;
                            tile.extend_from_slice(&data[p..p + n]);
                        }
                    }
                    crate::ljpeg::encode(&tile, TILE, TILE, n)
                })
                .collect();
            write_ifd(w, tags, &tiles, true, Kind::Classic)
        }
    }
}
