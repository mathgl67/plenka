// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The files of a roll, by name: the frame scans (`NN.tiff` in the roll's
//! folder, or `<prefix>-NN.tiff`), their infrared passes (`-ir`), the
//! previews (`preview`), the positives (`-positive`, and reduced copies
//! `-positive-<PX>`).

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// `<dir>/<stem>-ir.tiff` next to `output`.
pub fn ir_path(output: &Path) -> PathBuf {
    let stem = output.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    output.with_file_name(format!("{stem}-ir.tiff"))
}

/// Whether `path` is a scan to convert: not an infrared pass, a preview
/// (`preview`, `<name>-preview`, `-preview-NN`, `-frames`), a positive or a
/// positive's reduced copy (`<name>-positive-<PX>`).
pub fn is_scan(path: &Path) -> bool {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if stem == "preview" || stem.starts_with("preview-") || stem.contains("-preview") {
        return false;
    }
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

/// Whether `prefix` is a folder (it ends with a separator): its files
/// have the generic names, `01.tiff`, `preview.tiff`.
fn generic(prefix: &str) -> bool {
    prefix.ends_with(std::path::is_separator)
}

/// A file of the roll at `prefix`: `<prefix>-<rest>`, or `<folder>/<rest>`
/// for a folder (`roll_file("2026-014/", "01.tiff")` is `2026-014/01.tiff`).
pub fn roll_file(prefix: &str, rest: &str) -> PathBuf {
    PathBuf::from(if generic(prefix) { format!("{prefix}{rest}") } else { format!("{prefix}-{rest}") })
}

/// The folder of the files of `prefix`.
pub fn prefix_dir(prefix: &str) -> PathBuf {
    let path = PathBuf::from(prefix);
    let dir = if generic(prefix) { Some(path.as_path()) } else { path.parent() };
    match dir {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// The frame scans already made under `prefix` (`<prefix>-NN.tiff`, or
/// `NN.tiff` in a folder), by number.
pub fn scanned_frames(prefix: &str) -> Vec<(u32, PathBuf)> {
    let dir = prefix_dir(prefix);
    let stem = if generic(prefix) { String::new() } else { format!("{}-", Path::new(prefix).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()) };
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let digits = name.strip_prefix(&stem)?.strip_suffix(".tiff")?;
            let ok = digits.len() >= 2 && digits.chars().all(|c| c.is_ascii_digit());
            ok.then(|| (digits.parse().ok(), roll_file(prefix, &format!("{digits}.tiff"))))
                .and_then(|(n, p)| Some((n?, p)))
        })
        .collect();
    found.sort();
    found
}

/// The frame scans of a roll's folder, by number: `NN.tiff` or
/// `<name>-NN.tiff` (two digits or more), not previews (`*-preview-NN`).
pub fn roll_scans(dir: &Path) -> Vec<(u32, PathBuf)> {
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_name()?.to_str()?.to_string();
            let stem = name.strip_suffix(".tiff").or_else(|| name.strip_suffix(".tif"))?;
            let (head, digits) = stem.rsplit_once('-').unwrap_or(("", stem));
            let ok = digits.len() >= 2 && digits.chars().all(|c| c.is_ascii_digit()) && !head.ends_with("-preview") && head != "preview";
            ok.then(|| digits.parse().ok().map(|n| (n, path))).flatten()
        })
        .collect();
    found.sort();
    found
}

/// The file prefix for `-o`: as given, or for a directory (an existing
/// one, or a name ending with `/` (or `\` on Windows), created here) the
/// directory with the system's separator at the end, for the generic
/// names (`01.tiff`), unless scans there have a name: `dir/<name>`, so
/// that a roll goes on as it began.
pub fn roll_prefix(output: &str) -> Result<String> {
    if !(generic(output) || Path::new(output).is_dir()) {
        return Ok(output.to_string());
    }
    let path = Path::new(output.trim_end_matches(std::path::is_separator));
    let path = if path.as_os_str().is_empty() { Path::new(std::path::MAIN_SEPARATOR_STR) } else { path };
    std::fs::create_dir_all(path).with_context(|| format!("create {}", path.display()))?;
    Ok(folder_prefix(path))
}

/// The prefix of the next scans in the roll's folder `dir` (which may not
/// exist yet): `dir/`, or `dir/<name>` if the scans there have a name.
pub fn folder_prefix(dir: &Path) -> String {
    let named = roll_scans(dir).last().and_then(|(_, p)| {
        let stem = p.file_stem()?.to_str()?;
        Some(stem.rsplit_once('-')?.0.to_string())
    });
    match named {
        Some(name) => dir.join(name).display().to_string(),
        None => format!("{}{}", dir.display().to_string().trim_end_matches(std::path::is_separator), std::path::MAIN_SEPARATOR),
    }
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
        assert_eq!(prefix, format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR));
        assert_eq!((roll_file(&prefix, "01.tiff"), prefix_dir(&prefix)), (dir.join("01.tiff"), dir.clone()));
        // An existing directory without the slash, and a plain prefix.
        assert_eq!(roll_prefix(&dir.display().to_string()).unwrap(), prefix);
        assert_eq!(roll_prefix("out/roll1").unwrap(), "out/roll1");
        assert_eq!((roll_file("out/roll1", "01.tiff"), prefix_dir("out/roll1"), prefix_dir("roll1")), ("out/roll1-01.tiff".into(), "out".into(), ".".into()));
        // A roll begun with a name goes on with it.
        std::fs::write(dir.join("2026-014-01.tiff"), b"").unwrap();
        assert_eq!(roll_prefix(&dir.display().to_string()).unwrap(), dir.join("2026-014").display().to_string());
    }

    #[test]
    fn the_scans_of_a_roll_s_folder() {
        let d = tmp_dir("roll-scans");
        for name in ["roll-02.tiff", "roll-01.tiff", "roll-01-ir.tiff", "roll-01-positive.tiff", "roll-preview.tiff", "roll-preview-11.tiff", "roll-1.tiff", "notes.txt"] {
            std::fs::write(d.join(name), b"").unwrap();
        }
        let found: Vec<u32> = roll_scans(&d).into_iter().map(|(n, _)| n).collect();
        assert_eq!(found, [1, 2]);
        // The generic names.
        let g = tmp_dir("roll-scans-generic");
        for name in ["02.tiff", "01.tiff", "01-ir.tiff", "1.tiff", "preview.tiff", "preview-frames.tiff", "preview-03.tiff", "preview-03-frames.tiff"] {
            std::fs::write(g.join(name), b"").unwrap();
        }
        assert_eq!(roll_scans(&g), [(1, g.join("01.tiff")), (2, g.join("02.tiff"))]);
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
        for not in ["roll-01-ir.tiff", "roll-01-positive.tiff", "roll-01-positive.jpg", "roll-01-positive-2048.jpg", "preview.tiff", "preview-03-frames.tiff", "roll-preview.tiff", "roll-preview-03.tiff"] {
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
        // In a folder, the generic names: not those of a prefix.
        std::fs::write(d.join("07.tiff"), b"").unwrap();
        let folder = format!("{}{}", d.display(), std::path::MAIN_SEPARATOR);
        assert_eq!(scanned_frames(&folder), [(7, d.join("07.tiff"))]);
    }
}
