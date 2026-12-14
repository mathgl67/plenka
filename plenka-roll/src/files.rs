// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The files of a roll, by name: the frame scans (`<roll>-NN.tiff`),
//! their infrared passes (`-ir`), the previews (`-preview`), the
//! positives (`-positive`, and reduced copies `-positive-<PX>`).

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// `<dir>/<stem>-ir.tiff` next to `output`.
pub fn ir_path(output: &Path) -> PathBuf {
    let stem = output.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    output.with_file_name(format!("{stem}-ir.tiff"))
}

/// Whether `path` is a scan to convert: not an infrared pass, a positive
/// or a positive's reduced copy (`<name>-positive-<PX>`).
pub fn is_scan(path: &Path) -> bool {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let positive = stem.ends_with("-positive")
        || stem.rsplit_once('-').is_some_and(|(head, px)| head.ends_with("-positive") && !px.is_empty() && px.chars().all(|c| c.is_ascii_digit()));
    !stem.ends_with("-ir") && !positive
}

/// The frame number of a scan: the digits at the end of its file name
/// (`roll1-07.tiff` is 7), else `index + 1`.
pub fn frame_number(path: &Path, index: usize) -> u32 {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let digits: String = stem.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse().ok().filter(|&n| n > 0).unwrap_or(index as u32 + 1)
}

/// The frame scans already made under `prefix` (`<prefix>-NN.tiff`), by
/// number.
pub fn scanned_frames(prefix: &str) -> Vec<(u32, PathBuf)> {
    let path = PathBuf::from(prefix);
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let stem = format!("{}-", path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let digits = name.strip_prefix(&stem)?.strip_suffix(".tiff")?;
            let ok = digits.len() >= 2 && digits.chars().all(|c| c.is_ascii_digit());
            ok.then(|| (digits.parse().ok(), PathBuf::from(format!("{prefix}-{digits}.tiff"))))
                .and_then(|(n, p)| Some((n?, p)))
        })
        .collect();
    found.sort();
    found
}

/// The frame scans of a roll's folder, by number: `<name>-NN.tiff` (two
/// digits or more), not previews (`*-preview-NN`).
pub fn roll_scans(dir: &Path) -> Vec<(u32, PathBuf)> {
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_name()?.to_str()?.to_string();
            let stem = name.strip_suffix(".tiff").or_else(|| name.strip_suffix(".tif"))?;
            let (head, digits) = stem.rsplit_once('-')?;
            let ok = digits.len() >= 2 && digits.chars().all(|c| c.is_ascii_digit()) && !head.ends_with("-preview") && head != "preview";
            ok.then(|| digits.parse().ok().map(|n| (n, path))).flatten()
        })
        .collect();
    found.sort();
    found
}

/// The file prefix for `-o`: as given, or for a directory (an existing
/// one, or a name ending with `/` (or `\` on Windows), created here)
/// `dir/<dir name>`.
pub fn roll_prefix(output: &str) -> Result<String> {
    if !(output.ends_with(std::path::is_separator) || Path::new(output).is_dir()) {
        return Ok(output.to_string());
    }
    // Joined with the system's separator, with or without the last one.
    let path = Path::new(output.trim_end_matches(std::path::is_separator));
    std::fs::create_dir_all(path).with_context(|| format!("create {}", path.display()))?;
    let name = path.canonicalize()?.file_name().map(|n| n.to_string_lossy().into_owned()).context("-o: a directory with a name")?;
    Ok(path.join(name).display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::tmp_dir;

    #[test]
    fn a_directory_holds_the_roll() {
        let d = tmp_dir("roll-dir");
        let dir = d.join("2026-014");
        let prefix = roll_prefix(&format!("{}/", dir.display())).unwrap();
        assert!(dir.is_dir());
        assert!(Path::new(&prefix).ends_with(Path::new("2026-014").join("2026-014")), "{prefix}");
        // An existing directory without the slash, and a plain prefix.
        assert_eq!(roll_prefix(&dir.display().to_string()).unwrap(), prefix);
        assert_eq!(roll_prefix("out/roll1").unwrap(), "out/roll1");
    }

    #[test]
    fn the_scans_of_a_roll_s_folder() {
        let d = tmp_dir("roll-scans");
        for name in ["roll-02.tiff", "roll-01.tiff", "roll-01-ir.tiff", "roll-01-positive.tiff", "roll-preview.tiff", "roll-preview-11.tiff", "roll-1.tiff", "notes.txt"] {
            std::fs::write(d.join(name), b"").unwrap();
        }
        let found: Vec<u32> = roll_scans(&d).into_iter().map(|(n, _)| n).collect();
        assert_eq!(found, [1, 2]);
    }

    #[test]
    fn infrared_file_name() {
        assert_eq!(ir_path(Path::new("dir/roll-01.tiff")), PathBuf::from("dir/roll-01-ir.tiff"));
        assert_eq!(ir_path(Path::new("scan")), PathBuf::from("scan-ir.tiff"));
    }

    #[test]
    fn frame_numbers_come_from_file_names() {
        assert_eq!(frame_number(Path::new("dir/roll1-07.tiff"), 0), 7);
        assert_eq!(frame_number(Path::new("portra160-18.tiff"), 0), 18);
        assert_eq!(frame_number(Path::new("scan.tiff"), 4), 5);
        assert_eq!(frame_number(Path::new("x-00.tiff"), 2), 3);
    }

    #[test]
    fn scans_not_their_byproducts() {
        for scan in ["roll-01.tiff", "dir/scan.tif", "positive.tiff", "roll-irish.tiff", "a-positive-x.tiff"] {
            assert!(is_scan(Path::new(scan)), "{scan}");
        }
        for not in ["roll-01-ir.tiff", "roll-01-positive.tiff", "roll-01-positive.jpg", "roll-01-positive-2048.jpg"] {
            assert!(!is_scan(Path::new(not)), "{not}");
        }
    }

    #[test]
    fn earlier_batches_under_a_prefix() {
        let d = tmp_dir("scanned-frames");
        for name in ["roll-03.tiff", "roll-01.tiff", "roll-1.tiff", "roll-01-ir.tiff", "roll-preview.tiff", "other-02.tiff", "roll-12.tif"] {
            std::fs::write(d.join(name), b"").unwrap();
        }
        let prefix = d.join("roll").display().to_string();
        let found = scanned_frames(&prefix);
        assert_eq!(found.iter().map(|f| f.0).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(found[0].1, PathBuf::from(format!("{prefix}-01.tiff")));
        assert!(scanned_frames(&d.join("none").display().to_string()).is_empty());
    }
}
