// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A roll's settings history: copies of `plenka.toml` and `roll.toml` kept
//! in `.plenka/history/` in the roll's folder, one folder per version.
//!
//! Versions are automatic (taken when the interface opens the roll, before
//! it restores one, when it exports; only the newest [`KEEP`] are kept) or
//! named (a snapshot asked for, never removed). An automatic version is not
//! taken when the files are those of the newest version.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The history's folder, in the roll's.
pub const DIR: &str = ".plenka/history";
/// How many automatic versions are kept.
pub const KEEP: usize = 50;
/// The description of a version, in its folder.
const VERSION: &str = "version.toml";

/// A version: its folder, when it was taken, and what it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    pub path: PathBuf,
    /// Seconds since 1970.
    pub time: u64,
    /// Nanoseconds since 1970: the order versions were taken in.
    order: i64,
    /// A snapshot asked for, by name (never removed).
    pub named: bool,
    /// Its name, or why it was taken.
    pub label: String,
    /// How many times the frames had been renumbered ([`crate::renumber`]).
    renumbered: usize,
}

/// The texts of a roll's two files, `None` for one that does not exist.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Files {
    pub settings: Option<String>,
    pub info: Option<String>,
}

impl Files {
    /// The files in folder `dir`.
    pub fn read(dir: &Path) -> Result<Files> {
        let read = |name: &str| -> Result<Option<String>> {
            let p = dir.join(name);
            if !p.exists() {
                return Ok(None);
            }
            std::fs::read_to_string(&p).map(Some).with_context(|| format!("read {}", p.display()))
        };
        Ok(Files { settings: read(crate::settings_file::FILE_NAME)?, info: read(crate::roll::FILE_NAME)? })
    }

    fn is_empty(&self) -> bool {
        self.settings.is_none() && self.info.is_none()
    }
}

/// The versions of the roll in `dir`, the newest first.
pub fn list(dir: &Path) -> Vec<Version> {
    let mut found: Vec<Version> = std::fs::read_dir(dir.join(DIR)).into_iter().flatten().flatten().filter_map(|e| read_version(&e.path())).collect();
    found.sort_by(|a, b| (b.order, b.path.file_name()).cmp(&(a.order, a.path.file_name())));
    found
}

fn read_version(path: &Path) -> Option<Version> {
    let t: toml::Table = std::fs::read_to_string(path.join(VERSION)).ok()?.parse().ok()?;
    Some(Version {
        path: path.to_path_buf(),
        time: t.get("time")?.as_integer()? as u64,
        order: t.get("order").and_then(|v| v.as_integer()).unwrap_or(0),
        named: t.get("named").and_then(|v| v.as_bool()).unwrap_or(false),
        label: t.get("label").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        renumbered: t.get("renumbered").and_then(|v| v.as_integer()).and_then(|n| usize::try_from(n).ok()).unwrap_or(0),
    })
}

/// The files of version `v`, for the frames as they are numbered now.
pub fn load(v: &Version) -> Result<Files> {
    let mut files = Files::read(&v.path)?;
    // `<roll>/.plenka/history/<version>`.
    let Some(dir) = v.path.ancestors().nth(3) else { return Ok(files) };
    for how in crate::renumber::done(dir)?.iter().skip(v.renumbered) {
        files.settings = files.settings.map(|t| how.settings(&t)).transpose()?;
        files.info = files.info.map(|t| how.info(&t)).transpose()?;
    }
    Ok(files)
}

/// Keep the roll's files in `dir` as a version: named (`named`, `label` its
/// name) or automatic (`label` why). Nothing is taken when there are no
/// files, nor, for an automatic one, when they are the newest version's.
pub fn snapshot(dir: &Path, named: bool, label: &str) -> Result<Option<Version>> {
    let files = Files::read(dir)?;
    if files.is_empty() {
        return Ok(None);
    }
    let versions = list(dir);
    if !named && let Some(newest) = versions.first() && load(newest).ok().as_ref() == Some(&files) {
        return Ok(None);
    }
    let renumbered = crate::renumber::done(dir)?.len();
    let now = SystemTime::now();
    let since = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let time = since.as_secs();
    // Later than the newest version, even within its nanosecond.
    let order = (since.as_nanos() as i64).max(versions.first().map_or(0, |v| v.order.saturating_add(1)));
    // `YYYY:MM:DD HH:MM:SS` (UTC) as `YYYY-MM-DD_HH-MM-SS`.
    let stamp = crate::tiff::exif_date(now).replace(' ', "_").replace(':', "-");
    let name = if named { format!("{stamp} {}", file_safe(label)) } else { stamp };
    let root = dir.join(DIR);
    crate::files::inside(dir, &root)?;
    let mut path = root.join(&name);
    let mut n = 2;
    while path.exists() {
        path = root.join(format!("{name}-{n}"));
        n += 1;
    }
    std::fs::create_dir_all(&path).with_context(|| format!("create {}", path.display()))?;
    let write = |file: &str, text: &str| crate::atomic::write(&path.join(file), text);
    if let Some(s) = &files.settings {
        write(crate::settings_file::FILE_NAME, s)?;
    }
    if let Some(s) = &files.info {
        write(crate::roll::FILE_NAME, s)?;
    }
    let mut t = toml::Table::new();
    t.insert("time".into(), toml::Value::Integer(time as i64));
    t.insert("order".into(), toml::Value::Integer(order));
    t.insert("named".into(), toml::Value::Boolean(named));
    t.insert("label".into(), toml::Value::String(label.to_string()));
    if renumbered > 0 {
        t.insert("renumbered".into(), toml::Value::Integer(renumbered as i64));
    }
    write(VERSION, &t.to_string())?;
    if !named {
        prune(dir, KEEP)?;
    }
    Ok(Some(Version { path, time, order, named, label: label.to_string(), renumbered }))
}

/// Remove the automatic versions past the newest `keep`.
pub fn prune(dir: &Path, keep: usize) -> Result<()> {
    for v in list(dir).into_iter().filter(|v| !v.named).skip(keep) {
        std::fs::remove_dir_all(&v.path).with_context(|| format!("remove {}", v.path.display()))?;
    }
    Ok(())
}

/// `name` fit for a folder's name: one line, no separators, not too long.
fn file_safe(name: &str) -> String {
    let s: String = name.trim().chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c }).take(60).collect();
    if s.is_empty() { "snapshot".into() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::tmp_dir;

    fn put(dir: &Path, settings: &str) {
        std::fs::write(dir.join(crate::settings_file::FILE_NAME), settings).unwrap();
    }

    #[test]
    fn history_keeps_versions_without_repeating_one() {
        let d = tmp_dir("history");
        // No files, no version.
        assert_eq!(snapshot(&d, false, "opened").unwrap(), None);
        put(&d, "exposure = 0.5\n");
        let first = snapshot(&d, false, "opened").unwrap().unwrap();
        // The same files: not taken again, unless named.
        assert_eq!(snapshot(&d, false, "export").unwrap(), None);
        let named = snapshot(&d, true, "before / the print").unwrap().unwrap();
        assert!(named.path.file_name().unwrap().to_str().unwrap().ends_with("before _ the print"));
        put(&d, "exposure = 1.0\n");
        std::fs::write(d.join(crate::roll::FILE_NAME), "title = \"x\"\n").unwrap();
        snapshot(&d, false, "export").unwrap().unwrap();
        let all = list(&d);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].label, "export");
        assert_eq!(all[2], first);
        assert_eq!(load(&all[2]).unwrap(), Files { settings: Some("exposure = 0.5\n".into()), info: None });
        assert_eq!(load(&all[0]).unwrap().info.as_deref(), Some("title = \"x\"\n"));
        // The folder holds no scans.
        assert!(crate::files::roll_scans(&d).is_empty());
    }

    #[test]
    fn history_prunes_automatic_versions_only() {
        let d = tmp_dir("prune");
        put(&d, "exposure = 0\n");
        snapshot(&d, true, "kept").unwrap();
        for k in 1..=4 {
            put(&d, &format!("exposure = {k}\n"));
            snapshot(&d, false, "auto").unwrap().unwrap();
        }
        prune(&d, 2).unwrap();
        let all = list(&d);
        assert_eq!(all.iter().filter(|v| !v.named).count(), 2);
        assert!(all.iter().any(|v| v.named && v.label == "kept"));
        assert_eq!(load(&all[0]).unwrap().settings.as_deref(), Some("exposure = 4\n"));
    }

    /// A history from elsewhere, its last version numbered as far as can be.
    #[test]
    fn a_wild_order_does_not_stop_the_history() {
        let d = tmp_dir("history-order");
        std::fs::write(d.join(crate::settings_file::FILE_NAME), "exposure = 1.0\n").unwrap();
        let old = d.join(DIR).join("old");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join(VERSION), format!("time = 1\norder = {}\n", i64::MAX)).unwrap();
        assert!(snapshot(&d, false, "opened").unwrap().is_some());
        assert_eq!(list(&d).len(), 2);
    }
}
