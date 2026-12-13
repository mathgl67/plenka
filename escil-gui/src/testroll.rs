//! Rolls for the tests.

use escil::esci::job::{ColorFormat, Image};
use std::path::PathBuf;

/// A color negative of a gray ramp with texture, `exposure` stops off.
fn negative(w: u32, h: u32, exposure: f32) -> Image {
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
/// `escil.toml` that turns off the crop (they have no film border).
pub fn synthetic_roll(name: &str, n: u32) -> PathBuf {
    let d = std::env::temp_dir().join(format!("escil-gui-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for k in 1..=n {
        let path = d.join(format!("r-{k:02}.tiff"));
        escil_roll::tiff::write(std::fs::File::create(&path).unwrap(), &negative(300, 200, -0.2 * k as f32)).unwrap();
    }
    std::fs::write(d.join("escil.toml"), "crop = \"none\"\n").unwrap();
    d
}
