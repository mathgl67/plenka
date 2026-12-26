// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The files a positive goes to, and their names.

use super::RollFrame;
use crate::files;
use crate::library::Library;
use crate::recipes::Recipe;
use crate::signatures::Signature;
use crate::settings::{ColorSpaceArg, Compression, ConvertArgs, Extra, OutFormat};
use anyhow::{bail, Context, Result};
use plenka_filmscan::border::Border;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A file a positive is written to.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub path: PathBuf,
    pub format: OutFormat,
    /// The long edge, pixels; none: the scan's full size.
    pub size: Option<u32>,
    pub quality: u8,
    /// Bits per sample of a TIFF.
    pub bits: u8,
    pub space: ColorSpaceArg,
    /// Of a TIFF or DNG.
    pub compression: Compression,
    /// Laid over the positive (never over a DNG).
    pub signature: Option<Signature>,
    /// Around the positive (never a DNG), within `size`.
    pub border: Option<Border>,
}

impl Output {
    /// The positive at `path` as the conversion options say (`--format`,
    /// else from the name; `--resize`…), then its reduced copies
    /// (`--extra`), without a signature nor a border.
    pub fn of_args(path: &Path, a: &ConvertArgs) -> Vec<Output> {
        let main = Output { path: path.to_path_buf(), format: a.format.unwrap_or_else(|| OutFormat::of_path(path)), size: a.resize, quality: a.jpeg_quality, bits: a.output_depth, space: a.color_space, compression: a.compression, signature: None, border: None };
        let extras = a.extra.iter().map(|e| Output { path: extra_path(path, e), format: e.format, size: Some(e.long_edge), ..main.clone() });
        std::iter::once(main.clone()).chain(extras).collect()
    }

    /// It, signed by `signature`, in `border`.
    pub fn dressed(self, signature: Option<Signature>, border: Option<Border>) -> Output {
        Output { signature, border, ..self }
    }

    /// The positive at `path` as `recipe` makes it, without a signature nor
    /// a border.
    pub fn of_recipe(path: PathBuf, recipe: &Recipe) -> Output {
        Output { path, format: recipe.format, size: recipe.size, quality: recipe.quality, bits: recipe.bits, space: recipe.color_space, compression: recipe.compression, signature: None, border: None }
    }
}

/// The outputs of `scans` (each with its frame number) by the recipes of
/// `library` the roll's settings `a` name, each
/// into its folder of `base`, the files named by the recipe's name, else
/// `--name`. Refused when two recipes would write one file. Each frame has
/// the signature and the border that its settings (`own`, by number), else
/// the roll's, name, on the recipes `signature-on` and `border-on` tell.
pub fn recipe_outputs(scans: &[(u32, &Path)], base: &Path, a: &ConvertArgs, own: &BTreeMap<u32, ConvertArgs>, roll: &crate::roll::Roll, library: &Library) -> Result<Vec<Vec<Output>>> {
    let mut out: Vec<Vec<Output>> = vec![Vec::new(); scans.len()];
    for (key, on) in [("signature-on", &a.signature_on), ("border-on", &a.border_on)] {
        library.recipes.chosen(on).with_context(|| key)?;
    }
    for recipe in library.recipes.to_export(&a.export)? {
        let template = recipe.file_name.as_deref().or(a.name.as_deref()).unwrap_or(files::NAME);
        files::inside(base, &base.join(&recipe.folder)).with_context(|| format!("recipe {}", recipe.name))?;
        let paths = positive_paths(scans, &base.join(&recipe.folder), template, (recipe.format.ext(), Some(&recipe.name)), roll).with_context(|| format!("recipe {}", recipe.name))?;
        for (k, p) in paths.into_iter().enumerate() {
            if out.iter().flatten().any(|o| o.path == p) {
                bail!("{}: two recipes write this file; give recipe {} another folder", p.display(), recipe.name);
            }
            let a = own.get(&scans[k].0).unwrap_or(a);
            out[k].push(Output::of_recipe(p, recipe).dressed(library.signatures.of_recipe(recipe, a)?, library.borders.of_recipe(recipe, a)?));
        }
    }
    Ok(out)
}

/// The contact sheet's file name: `<number>-contact.pdf`, the roll's
/// number as the positives' names have it.
pub fn contact_name(roll: &crate::roll::Roll, scan: &Path) -> String {
    let number = roll.get("number").map(|v| v.display());
    let folder = files::folder_name(scan);
    format!("{}-contact.pdf", files::positive_name("{number}", &files::NameFields { number: number.as_deref(), roll: &folder, ..Default::default() }))
}

/// The positives of `scans` (each with its frame number) in the folder
/// `dir`, named by `template` (`--name`'s fields) with what `roll` says, for
/// `recipe` if one writes them, with the extension `ext`. Refused when two frames would get
/// one name, or a name would be read back as a scan of the roll.
pub fn positive_paths(scans: &[(u32, &Path)], dir: &Path, template: &str, (ext, recipe): (&str, Option<&str>), roll: &crate::roll::Roll) -> Result<Vec<PathBuf>> {
    let mut out: Vec<PathBuf> = Vec::new();
    for &(frame, scan) in scans {
        let folder = files::folder_name(scan);
        let stem = scan.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let known = roll.resolved(frame);
        let get = |key: &str| known.iter().find(|(k, _)| *k == key).map(|(_, v)| v.display());
        let (number, film, camera, date) = (get("number"), get("film"), get("camera"), get("shot"));
        let fields = files::NameFields { number: number.as_deref(), roll: &folder, frame, scan: &stem, film: film.as_deref(), camera: camera.as_deref(), date: date.as_deref(), recipe };
        let p = dir.join(format!("{}.{ext}", files::positive_name(template, &fields)));
        if out.contains(&p) {
            bail!("two frames would be written to {}: give each its own name (--name with {{frame}} or {{scan}})", p.display());
        }
        if scans.iter().any(|(_, s)| *s == p) || taken_for_a_scan(&p, scan) {
            bail!("{} would be taken for a scan of the roll: write the positives to another folder (positives/), or name them otherwise (--name)", p.display());
        }
        out.push(p);
    }
    Ok(out)
}

/// Whether a file at `path` would be read as a scan, or an infrared pass,
/// of the roll `scan` is of: in its folder, under such a name.
pub(super) fn taken_for_a_scan(path: &Path, scan: &Path) -> bool {
    let dir = |p: &Path| p.parent().map(|d| if d.as_os_str().is_empty() { Path::new(".") } else { d }).and_then(|d| d.canonicalize().ok());
    let infrared = path.file_stem().is_some_and(|s| s.to_string_lossy().ends_with("-ir"));
    (files::read_as_scan(path) || infrared) && dir(path).is_some_and(|d| dir(scan) == Some(d))
}

/// Where the contact sheet of `frames` goes, when one is asked for:
/// `--contact`, else with `--contact-sheet` `<roll>-contact.pdf` next to
/// the first positive, `<roll>` being the scans' folder.
pub fn contact_path(frames: &[RollFrame], a: &ConvertArgs) -> Option<PathBuf> {
    if a.contact.is_some() {
        return a.contact.clone();
    }
    let first = frames.first().filter(|_| a.contact_sheet)?;
    let name = first.input.canonicalize().ok().as_deref().and_then(Path::parent).and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
    let dir = first.outputs.first().and_then(|o| o.path.parent()).unwrap_or(Path::new(""));
    Some(dir.join(format!("{}-contact.pdf", name.as_deref().unwrap_or("roll"))))
}

/// Where a reduced copy of `positive` goes: `<positive>-<PX>.<ext>`.
pub fn extra_path(positive: &Path, e: &Extra) -> PathBuf {
    let stem = positive.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    positive.with_file_name(format!("{stem}-{}.{}", e.long_edge, e.format.ext()))
}

/// The folders of `recipes` in the roll's folder `dir` that already hold
/// something: an export by them would mix its files with the earlier ones.
pub fn export_folders(dir: &Path, recipes: &[&Recipe]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for r in recipes {
        let f = dir.join(&r.folder);
        let used = std::fs::read_dir(&f).is_ok_and(|mut e| e.next().is_some());
        if used && !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

/// Files of the roll an export folder must not hold: they are not the
/// export's.
const ROLL_FILES: [&str; 3] = [crate::settings_file::FILE_NAME, crate::roll::FILE_NAME, ".plenka"];

/// How many files `folder` holds, those of its folders too.
pub fn files_in(folder: &Path) -> usize {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|e| if e.file_type().is_ok_and(|t| t.is_dir()) { files_in(&e.path()) } else { 1 }).sum()
}

/// What takes a folder and all it holds away: to the system's trash, in
/// the interface.
pub type Discard<'a> = &'a dyn Fn(&Path) -> std::result::Result<(), String>;

/// Empty `folders`, export folders of the roll in `dir`, before an export
/// writes into them again: each one given to `discard` and made anew, with
/// the number of files it held (one inside another goes with it). Each is
/// checked first ([`to_clear`]): when one is refused, nothing is removed.
pub fn clear_folders(dir: &Path, folders: &[PathBuf], scans: &[PathBuf], discard: Discard<'_>) -> Result<Vec<(PathBuf, usize)>> {
    let checked = check_clear(dir, folders, scans)?;
    let mut emptied = Vec::new();
    for (i, (folder, (target, files))) in folders.iter().zip(&checked).enumerate() {
        // Inside another one, or the same by another name.
        if checked.iter().enumerate().any(|(k, (t, _))| target.starts_with(t) && (t != target || k < i)) {
            continue;
        }
        discard(target).map_err(|e| anyhow::anyhow!("{}: not moved to the trash ({e}); empty it yourself to export again", folder.display()))?;
        std::fs::create_dir_all(target).with_context(|| folder.display().to_string())?;
        emptied.push((folder.clone(), *files));
    }
    Ok(emptied)
}

/// [`to_clear`] of each of `folders`.
pub(super) fn check_clear(dir: &Path, folders: &[PathBuf], scans: &[PathBuf]) -> Result<Vec<(PathBuf, usize)>> {
    folders.iter().map(|f| to_clear(dir, f, scans)).collect()
}

/// Where `folder`, an export folder of the roll in `dir`, really is, and
/// how many files it holds. Refused unless it lies inside the roll's folder
/// (links followed), is not that folder, and holds none of `scans` nor the
/// roll's settings, information or history. Nothing is removed.
fn to_clear(dir: &Path, folder: &Path, scans: &[PathBuf]) -> Result<(PathBuf, usize)> {
    let refuse = |why: &str| anyhow::anyhow!("{}: not emptied, {why}", folder.display());
    let root = dir.canonicalize().with_context(|| dir.display().to_string())?;
    let target = folder.canonicalize().with_context(|| folder.display().to_string())?;
    if target == root || !target.starts_with(&root) {
        return Err(refuse("it is not a folder inside the roll's"));
    }
    if scans.iter().filter_map(|s| s.canonicalize().ok()).any(|s| s.starts_with(&target)) {
        return Err(refuse("it holds scans of the roll"));
    }
    let mut files = 0;
    let mut todo = vec![target.clone()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).with_context(|| d.display().to_string())? {
            let e = e?;
            if ROLL_FILES.iter().any(|n| e.file_name() == *n) {
                return Err(refuse(&format!("it holds {}", e.path().display())));
            }
            // A link is removed, not followed.
            if e.file_type()?.is_dir() {
                todo.push(e.path());
            } else {
                files += 1;
            }
        }
    }
    Ok((target, files))
}
