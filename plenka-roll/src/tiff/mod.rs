// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Minimal TIFF reader and writer, little-endian, 8/16-bit gray and RGB:
//! uncompressed in one strip, or Deflate with the horizontal predictor in
//! strips of about 1 MiB compressed in parallel. A file over 4 GiB is a
//! BigTIFF, the same with 64-bit places (not a DNG: it stops there).
//!
//! - [`write`](mod@write): strips and tags; [`dng`]: linear DNG.
//! - [`read`](mod@read): the tags, then the pixels.

mod dng;
mod read;
mod write;

pub use crate::settings::Compression;
pub use dng::{write_dng, Dng, Preview};
pub use read::{parse, parse_picture, picture_head, pixel_bytes, read, read_meta, read_place, samples, Fourth, PictureHead};
pub use write::{write, write_scan, write_with_extras};
pub(crate) use write::{tags_alone, Val};

const SHORT: u16 = 3;
const LONG: u16 = 4;
/// Of BigTIFF only.
const LONG8: u16 = 16;

/// What a raw scan records besides its pixels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScanMeta {
    /// Scanner (Model tag).
    pub scanner: Option<String>,
    /// When it was scanned, `YYYY:MM:DD HH:MM:SS` (DateTime tag, UTC).
    pub date: Option<String>,
    /// Top-left corner of the scanned area in the scanner's area, in mm
    /// (XPosition, YPosition tags).
    pub position_mm: Option<(f64, f64)>,
    /// An imported picture: the file it was, and its checksum (DocumentName
    /// tag; `import.rs`).
    pub original: Option<String>,
}

/// The maker of `scanner`, a model's name, which begins with it (a camera's too); Epson
/// for the older scans, whose names went without.
fn maker(scanner: &str) -> &str {
    let first = scanner.split(' ').next().unwrap_or_default();
    if matches!(first, "" | "Perfection" | "Expression") || first.starts_with("GT-") { "Epson" } else { first }
}

/// `scanner` with its maker, once.
pub fn with_maker(scanner: &str) -> String {
    let maker = maker(scanner);
    if scanner.starts_with(maker) { scanner.to_string() } else { format!("{maker} {scanner}") }
}

/// `t` as a TIFF/EXIF date, `YYYY:MM:DD HH:MM:SS`, in UTC.
pub fn exif_date(t: std::time::SystemTime) -> String {
    let secs = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}:{m:02}:{d:02} {:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod dng_tests;
#[cfg(test)]
pub(crate) mod tests;
