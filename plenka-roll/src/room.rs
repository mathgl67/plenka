// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The room on a disk, looked at before a scan: a batch takes long, and
//! would stop at the frame that no longer fits.

use crate::settings::Compression;
use anyhow::{bail, Result};
use plenka_drivers::esci::job::{ColorFormat, ScanRequest};
use std::path::Path;

/// Room left beside the scans: the previews, the settings, the history.
const SPARE: u64 = 256 << 20;

/// What the scan `req` writes, bytes, with its infrared pass (`ir`: its
/// format). Compressed, the grainiest scans measured are 86 % of their size.
/// 0 for the whole source, whose size the scanner alone knows.
pub fn of_scan(req: &ScanRequest, ir: Option<ColorFormat>, c: Compression) -> u64 {
    let Some((_, _, w, h)) = req.area else { return 0 };
    let bytes = |f: ColorFormat| (f.samples_per_pixel() * f.bits_per_sample() / 8) as f64;
    let raw = w * h * (req.resolution as f64).powi(2) * (bytes(req.color) + ir.map_or(0.0, bytes));
    (raw * if c == Compression::None { 1.0 } else { 0.9 }) as u64
}

/// Refuse to begin what writes `need` bytes for `file` when its disk has
/// not the room.
pub fn check(file: &Path, need: u64) -> Result<()> {
    // The folder may not be there yet: the nearest that is.
    let folder = file.ancestors().skip(1).map(|p| if p.as_os_str().is_empty() { Path::new(".") } else { p }).find(|p| p.is_dir());
    // A disk that cannot be asked: the writing itself will tell.
    let Some((folder, free)) = folder.and_then(|p| Some((p, fs4::available_space(p).ok()?))) else { return Ok(()) };
    enough(folder, need, free)
}

fn enough(folder: &Path, need: u64, free: u64) -> Result<()> {
    let need = need.saturating_add(SPARE);
    if free < need {
        let gb = |n: u64| format!("{:.1} GB", n as f64 / 1e9);
        bail!("not enough room on the disk: about {} needed, {} free in {}", gb(need), gb(free), folder.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scan_that_does_not_fit_is_refused() {
        let req = ScanRequest { color: ColorFormat::Rgb48, resolution: 1000, area: Some((0.0, 0.0, 2.0, 1.0)), ..Default::default() };
        assert_eq!(of_scan(&req, None, Compression::None), 12_000_000);
        assert_eq!(of_scan(&req, Some(ColorFormat::Gray8), Compression::None), 14_000_000);
        assert_eq!(of_scan(&req, None, Compression::Lossless), 10_800_000);
        assert_eq!(of_scan(&ScanRequest { area: None, ..req }, None, Compression::None), 0);
        let d = Path::new("roll");
        assert!(enough(d, 1000, SPARE + 1000).is_ok());
        assert_eq!(enough(d, 2_000_000_000, 1_000_000_000).unwrap_err().to_string(), "not enough room on the disk: about 2.3 GB needed, 1.0 GB free in roll");
        // Asked of a real disk, for a folder not made yet.
        let d = crate::testutil::tmp_dir("room");
        assert!(check(&d.join("new/roll/01.tiff"), 0).is_ok());
        assert!(check(&d.join("new/roll/01.tiff"), u64::MAX).is_err());
        assert!(check(Path::new("01.tiff"), u64::MAX).is_err());
    }
}
