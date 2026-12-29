// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The files of a roll, by name: the frame scans (`NN.tiff` in the roll's
//! folder, or `<prefix>-NN.tiff`), their infrared passes (`-ir`), the
//! previews (`preview`), the positives (`-positive`, and reduced copies
//! `-positive-<PX>`).

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

/// `<dir>/<stem>-ir.tiff` next to `output`.
pub fn ir_path(output: &Path) -> PathBuf {
    let stem = output.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    output.with_file_name(format!("{stem}-ir.tiff"))
}

/// `<dir>/<stem>-raw.dng` next to `output`: the camera's raw file the scan was made from.
pub fn raw_path(output: &Path) -> PathBuf {
    let stem = output.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    output.with_file_name(format!("{stem}-raw.dng"))
}

/// The files of the frame scanned as `scan`: the scan, its infrared pass and the
/// camera's raw file, when there are (what deleting the frame removes).
pub fn frame_files(scan: &Path) -> Vec<PathBuf> {
    std::iter::once(scan.to_path_buf()).chain([ir_path(scan), raw_path(scan)].into_iter().filter(|p| p.exists())).collect()
}

/// Whether `path` is a scan to convert: not an infrared pass, a preview
/// (`preview`, `<name>-preview`, `-preview-NN`, `-frames`), a positive or a
/// positive's reduced copy (`<name>-positive-<PX>`).
pub fn is_scan(path: &Path) -> bool {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if stem == "preview" || stem.starts_with("preview-") || stem.contains("-preview") {
        return false;
    }
    !stem.ends_with("-ir") && !is_positive(&stem)
}

/// Whether a file of this name is a positive or a reduced copy of one.
fn is_positive(stem: &str) -> bool {
    stem.ends_with("-positive")
        || stem.rsplit_once('-').is_some_and(|(head, px)| head.ends_with("-positive") && !px.is_empty() && px.chars().all(|c| c.is_ascii_digit()))
}

/// The highest frame number: a batch scanned after it still has its own
/// (a scan named by a time in seconds is under it).
pub const LAST_NUMBER: u32 = 4_294_000_000;

/// The number `digits` write, up to [`LAST_NUMBER`].
fn number(digits: &str) -> Option<u32> {
    digits.parse().ok().filter(|&n| n <= LAST_NUMBER)
}

/// The frame number of a scan: the digits at the end of its file name
/// (`roll1-07.tiff` is 7), else `index + 1`.
pub fn frame_number(path: &Path, index: usize) -> u32 {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let digits: String = stem.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
    number(&digits).filter(|&n| n > 0).unwrap_or(index as u32 + 1)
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
            ok.then(|| (number(digits), roll_file(prefix, &format!("{digits}.tiff"))))
                .and_then(|(n, p)| Some((n?, p)))
        })
        .collect();
    found.sort();
    found
}

/// The frame scans of a roll's folder, by number: `NN.tiff` or
/// `<name>-NN.tiff` (two digits or more), not previews (`*-preview-NN`).
pub fn roll_scans(dir: &Path) -> Vec<(u32, PathBuf)> {
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| Some((scan_number(&e.path())?, e.path()))).collect();
    found.sort();
    found
}

/// The frame number of a file `roll_scans` takes for a scan: `NN.tiff` or
/// `<name>-NN.tiff`, not a preview nor a positive's reduced copy.
pub(crate) fn scan_number(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(".tiff").or_else(|| name.strip_suffix(".tif"))?;
    let (head, digits) = stem.rsplit_once('-').unwrap_or(("", stem));
    let ok = digits.len() >= 2 && digits.chars().all(|c| c.is_ascii_digit()) && !head.ends_with("-preview") && head != "preview" && !is_positive(stem);
    ok.then(|| number(digits)).flatten()
}

/// The positives' names when none is set (`--name`): the roll's number
/// and the frame's, `2026-06-01`.
pub const NAME: &str = "{number}-{frame}";

/// The fields of a name: the roll's number (roll.toml, else the folder's
/// name), the frame's (two digits), the scans' folder, the scan's file; the
/// roll file's film, the frame's camera and date, the recipe.
const NAME_FIELDS: &[&str] = &["number", "frame", "roll", "scan", "film", "camera", "date", "recipe"];

/// `--name`: a name for each positive, its fields known, each frame's apart
/// ({frame} or {scan} in it), not a path.
pub fn parse_name(s: &str) -> std::result::Result<String, String> {
    let fields = name_fields(s)?;
    if s.contains(['/', '\\']) {
        return Err("a name, not a path: the positives go to the output folder".into());
    }
    if !fields.iter().any(|f| *f == "frame" || *f == "scan") {
        return Err("each frame needs its own name: put {frame} (or {scan}) in it".into());
    }
    Ok(s.to_string())
}

/// The fields of `template`, checked.
fn name_fields(template: &str) -> std::result::Result<Vec<&str>, String> {
    let mut fields = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find(['{', '}']) {
        if rest[open..].starts_with('}') {
            return Err(format!("{template}: a }} without its {{"));
        }
        let close = rest[open..].find('}').ok_or_else(|| format!("{template}: a {{ without its }}"))? + open;
        let field = &rest[open + 1..close];
        if !NAME_FIELDS.contains(&field) {
            return Err(format!("{{{field}}}: not a field of the name (those are {})", NAME_FIELDS.iter().map(|f| format!("{{{f}}}")).collect::<Vec<_>>().join(", ")));
        }
        fields.push(field);
        rest = &rest[close + 1..];
    }
    Ok(fields)
}

/// The name of the folder `scan` is in: the roll's. The scan may be still to
/// make (`scan-frames --convert` names the positives first).
pub fn folder_name(scan: &Path) -> String {
    let not_there = || Some(prefix_dir(scan.to_str()?).canonicalize().ok()?.join(scan.file_name()?));
    scan.canonicalize().ok().or_else(not_there).unwrap_or_else(|| scan.to_path_buf()).parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "roll".into())
}

/// What the fields of a name stand for, for one frame.
#[derive(Clone, Copy, Default)]
pub struct NameFields<'a> {
    /// The roll's number, from roll.toml.
    pub number: Option<&'a str>,
    /// The name of the scans' folder.
    pub roll: &'a str,
    pub frame: u32,
    /// The scan's file name, without its extension.
    pub scan: &'a str,
    /// The film and the frame's camera, from roll.toml.
    pub film: Option<&'a str>,
    pub camera: Option<&'a str>,
    /// When it was shot, as roll.toml has it.
    pub date: Option<&'a str>,
    /// The recipe that writes it; none for `-o`.
    pub recipe: Option<&'a str>,
}

/// The positive's name (without its extension) by `template` (checked by
/// [`parse_name`]); what would not do in a file name (`/`, `:`…) is a `-`. A
/// field without a value goes with what separates it from the one before (from
/// the next one, for the first), as in a signature.
pub fn positive_name(template: &str, f: &NameFields) -> String {
    let clean = |v: &str| v.trim().chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c }).collect::<String>();
    let given = |v: Option<&str>| v.map(clean).filter(|v| !v.is_empty());
    let mut out = String::new();
    let mut rest = template;
    // Whether a field was written, and the text before the first one.
    let mut some = false;
    let mut first = true;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}').map(|c| c + open) else { break };
        let value = match &rest[open + 1..close] {
            "number" => Some(given(f.number).unwrap_or_else(|| clean(f.roll))),
            "roll" => Some(clean(f.roll)),
            "frame" => Some(format!("{:02}", f.frame)),
            "scan" => Some(f.scan.to_string()),
            "film" => given(f.film),
            "camera" => given(f.camera),
            "date" => given(f.date),
            "recipe" => given(f.recipe),
            other => Some(format!("{{{other}}}")),
        };
        if first || (some && value.is_some()) {
            out.push_str(&rest[..open]);
        }
        first = false;
        some |= value.is_some();
        out.push_str(&value.unwrap_or_default());
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}

/// Whether a file written at `path` would be read as one of the roll's
/// scans in its folder.
pub fn read_as_scan(path: &Path) -> bool {
    scan_number(path).is_some() && is_scan(path)
}

/// Whether both are one folder, by links too.
pub fn same_folder(a: &Path, b: &Path) -> bool {
    a.canonicalize().is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
}

/// Refuse `path`, a file or folder of the roll in `dir`, when a link leads
/// it outside: a roll received from someone may hold links.
pub fn inside(dir: &Path, path: &Path) -> Result<()> {
    // What there is of it: the rest will be made there. A link to nothing
    // yet is refused too.
    let there = path.ancestors().find(|p| p.symlink_metadata().is_ok());
    let (Some(there), Ok(root)) = (there, dir.canonicalize()) else { return Ok(()) };
    if path.starts_with(dir) && there.starts_with(dir) && !there.canonicalize().is_ok_and(|p| p.starts_with(&root)) {
        bail!("{}: a link leads outside the roll's folder; nothing is written there", there.display());
    }
    Ok(())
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
    fn a_frame_s_files() {
        let d = tmp_dir("frame-files");
        for name in ["01.tiff", "01-ir.tiff", "02.tiff"] {
            std::fs::write(d.join(name), b"").unwrap();
        }
        assert_eq!(frame_files(&d.join("01.tiff")), [d.join("01.tiff"), d.join("01-ir.tiff")]);
        assert_eq!(frame_files(&d.join("02.tiff")), [d.join("02.tiff")]);
    }

    #[test]
    fn the_scans_of_a_roll_s_folder() {
        let d = tmp_dir("roll-scans");
        for name in ["roll-02.tiff", "roll-01.tiff", "roll-01-ir.tiff", "roll-01-positive.tiff", "roll-preview.tiff", "roll-preview-11.tiff", "roll-1.tiff", "notes.txt", "roll-01-positive-2048.tiff"] {
            std::fs::write(d.join(name), b"").unwrap();
        }
        let found: Vec<u32> = roll_scans(&d).into_iter().map(|(n, _)| n).collect();
        assert_eq!(found, [1, 2]);
        assert_eq!(folder_prefix(&d), d.join("roll").display().to_string());
        // The generic names.
        let g = tmp_dir("roll-scans-generic");
        for name in ["02.tiff", "01.tiff", "01-ir.tiff", "1.tiff", "preview.tiff", "preview-frames.tiff", "preview-03.tiff", "preview-03-frames.tiff"] {
            std::fs::write(g.join(name), b"").unwrap();
        }
        assert_eq!(roll_scans(&g), [(1, g.join("01.tiff")), (2, g.join("02.tiff"))]);
    }

    #[test]
    fn names_of_the_positives() {
        let f = NameFields { number: Some("2026-06"), roll: "film", frame: 1, scan: "01", ..Default::default() };
        assert_eq!(positive_name(NAME, &f), "2026-06-01");
        assert_eq!(positive_name("{roll}_{frame}-{scan}", &f), "film_01-01");
        // Without a number, the folder's; what a file name cannot hold.
        assert_eq!(positive_name(NAME, &NameFields { number: Some(" "), ..f }), "film-01");
        assert_eq!(positive_name("{number} {frame}", &NameFields { number: Some("12/06: x"), frame: 7, ..f }), "12-06- x 07");
        // The roll file's, those not known gone with their separators.
        let known = NameFields { film: Some("Portra 400"), camera: Some("Pen F/T"), date: Some("2026-07-20"), recipe: Some("web"), ..f };
        let every = "{date}_{film}_{camera}-{frame} ({recipe})";
        assert_eq!(positive_name(every, &known), "2026-07-20_Portra 400_Pen F-T-01 (web)");
        assert_eq!(positive_name(every, &NameFields { film: None, ..known }), "2026-07-20_Pen F-T-01 (web)");
        assert_eq!(positive_name(every, &NameFields { date: None, camera: Some(" "), ..known }), "Portra 400-01 (web)");
        assert_eq!(positive_name("x-{film}-{frame}", &f), "x-01");
        assert!(parse_name(every).is_ok());
        assert_eq!(parse_name("{number}-{frame}").as_deref(), Ok("{number}-{frame}"));
        for (bad, why) in [("{number}", "its own name"), ("{lens}-{frame}", "not a field"), ("{frame", "without its }"), ("frame}", "without its {"), ("a/{frame}", "not a path")] {
            assert!(parse_name(bad).is_err_and(|e| e.contains(why)), "{bad}: {:?}", parse_name(bad));
        }
        assert!(read_as_scan(Path::new("r/2026-06-01.tiff")) && read_as_scan(Path::new("01.tif")));
        assert!(!read_as_scan(Path::new("2026-06-01.jpg")) && !read_as_scan(Path::new("01-positive.tiff")) && !read_as_scan(Path::new("x.tiff")));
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
    fn a_number_with_none_after_it_is_no_scan() {
        let d = tmp_dir("last-frames");
        for name in ["07.tiff", "4294967295.tiff", "4294000001.tiff", "1766530000.tiff"] {
            std::fs::write(d.join(name), b"").unwrap();
        }
        let folder = format!("{}{}", d.display(), std::path::MAIN_SEPARATOR);
        let scans = [(7, d.join("07.tiff")), (1766530000, d.join("1766530000.tiff"))];
        assert_eq!(scanned_frames(&folder), scans);
        assert_eq!(roll_scans(&d), scans);
        assert_eq!(frame_number(Path::new("4294967295.tiff"), 1), 2);
        assert!(crate::settings::parse_first("4294967295").is_err());
        assert!(crate::settings::parse_first("1766530000").is_ok());
    }

    #[test]
    fn the_roll_s_name_before_its_scans_are_made() {
        // In the current folder (the crate's, under cargo test).
        let here = std::env::current_dir().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        for scan in ["not-made-01.tiff", "./not-made-01.tiff"] {
            assert_eq!(folder_name(Path::new(scan)), here, "{scan}");
        }
        let d = tmp_dir("not-made");
        let name = d.canonicalize().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(folder_name(&d.join("01.tiff")), name);
        assert_eq!(folder_name(&d.join("none/01.tiff")), "none");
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
