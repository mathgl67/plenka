// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Rolls for the tests.

use plenka_drivers::esci::job::{ColorFormat, Image};
use plenka_roll::testutil::TmpDir;

/// A color negative of a gray ramp with texture, `exposure` stops off.
pub fn negative(w: u32, h: u32, exposure: f32) -> Image {
    let mut data = Vec::new();
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                let base = [0.34f32, 0.23, 0.17][c];
                let gamma = [0.52f32, 0.6, 0.78][c];
                let tex = ((x * 7 + y * 13) % 11) as f32 / 11.0 * 0.05;
                let shape = if (x / 40 + y / 30).is_multiple_of(2) { 0.3 } else { 0.0 };
                let log_l = -2.0 + 2.0 * x as f32 / (w - 1) as f32 + tex + shape + exposure;
                let t = base * 10f32.powf(-(0.05 + gamma * (log_l + 2.0)));
                data.extend_from_slice(&((t.clamp(0.0, 1.0) * 65535.0).round() as u16).to_le_bytes());
            }
        }
    }
    Image { width: w, height: h, color: ColorFormat::Rgb48, resolution: 2400, data }
}

/// A fresh folder of `n` frames, `r-01.tiff`…, 300 x 200 px, with an
/// `plenka.toml` that turns off the crop (they have no film border) and
/// keeps the frames as scanned (their texture has no up).
/// Removed when dropped.
pub fn synthetic_roll(name: &str, n: u32) -> TmpDir {
    roll_of(name, n, |i| i)
}

/// The same in black and white: scans of one channel, 16 bits.
pub fn bw_roll(name: &str, n: u32) -> TmpDir {
    // The green of each pixel.
    roll_of(name, n, |i| Image { color: ColorFormat::Gray16, data: i.data.as_chunks::<6>().0.iter().flat_map(|p| [p[2], p[3]]).collect(), ..i })
}

fn roll_of(name: &str, n: u32, scan: fn(Image) -> Image) -> TmpDir {
    let d = plenka_roll::testutil::tmp_dir(&format!("gui-{name}"));
    for k in 1..=n {
        let path = d.join(format!("r-{k:02}.tiff"));
        plenka_roll::tiff::write(std::fs::File::create(&path).unwrap(), &scan(negative(300, 200, -0.2 * k as f32))).unwrap();
    }
    std::fs::write(d.join("plenka.toml"), "crop = \"none\"\nrotate = \"0\"\n").unwrap();
    d
}

/// What the opaque holder reads.
const HOLDER: f32 = 0.001;

/// The holder's transmission at (x, y), 100 dpi pixels: one strip of color
/// negative at x 100..330, y 60..920, with two textured frames (rows
/// 80..360 and 390..670, columns 110..320).
fn holder(x: u32, y: u32, c: usize) -> f32 {
    const BASE: [f32; 3] = [0.38, 0.26, 0.19];
    if !(100..330).contains(&x) || !(60..920).contains(&y) {
        return HOLDER;
    }
    let in_frame = (110..320).contains(&x) && ((80..360).contains(&y) || (390..670).contains(&y));
    if !in_frame {
        return BASE[c];
    }
    let t = ((x * 7 + y * 13) % 17) as f32 / 17.0;
    BASE[c] * 10f32.powf(-(0.2 + 0.8 * t))
}

/// The holder's preview `w` x `h` at `k` times 100 dpi, each pixel of the
/// 100 dpi holder as `k` x `k`.
pub fn holder_preview(k: u32, w: u32, h: u32) -> Image {
    let mut data = Vec::new();
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                data.extend_from_slice(&((holder(x / k, y / k, c) * 65535.0).round() as u16).to_le_bytes());
            }
        }
    }
    Image { width: w, height: h, color: ColorFormat::Rgb48, resolution: 100 * k, data }
}

/// An RGB 16-bit image of the holder at pixels `x0.., y0..`, 100 dpi.
pub fn holder_image(x0: u32, y0: u32, w: u32, h: u32) -> Image {
    let mut data = Vec::new();
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            for c in 0..3 {
                data.extend_from_slice(&((holder(x, y, c) * 65535.0).round() as u16).to_le_bytes());
            }
        }
    }
    Image { width: w, height: h, color: ColorFormat::Rgb48, resolution: 100, data }
}
