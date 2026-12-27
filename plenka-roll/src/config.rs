// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The files of the user's configuration folder, for all rolls: recipes,
//! signatures, borders, curves, presets. Where they are, read and written, written
//! over the file there with its comments kept.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// `new`, a document of tables by name (and a `default` value), written
/// over the text `old`: its comments and the values that do not change
/// kept, whatever the tables' order. A table renamed is the one gone that
/// says the same. An `old` that is not TOML gives `new` alone.
pub(crate) fn over(new: toml_edit::DocumentMut, old: &str) -> String {
    let Ok(mut doc) = old.parse::<toml_edit::DocumentMut>() else { return new.to_string() };
    // Without a value's spaces and comments, to tell a change.
    let bare = |i: &toml_edit::Item| {
        i.as_value().map(|v| {
            let mut v = v.clone();
            v.decor_mut().clear();
            v.to_string()
        })
    };
    // A new value in the place of an old one, its comment left after it.
    let put = |old: &mut toml_edit::Item, new: &toml_edit::Item| {
        let decor = old.as_value().map(|v| v.decor().clone());
        *old = new.clone();
        if let (Some(d), Some(v)) = (decor, old.as_value_mut()) {
            *v.decor_mut() = d;
        }
    };
    let same = |a: &toml_edit::Table, b: &toml_edit::Table| a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| bare(v).is_some() && bare(v) == bare(w)));
    let names: Vec<String> = doc.iter().filter(|(_, i)| i.is_table_like()).map(|(k, _)| k.to_string()).collect();
    let mut tables: Vec<(String, Option<toml_edit::Item>)> = names.into_iter().map(|n| { let t = doc.remove(&n); (n, t) }).collect();
    let mut placed = Vec::new();
    for (key, item) in new.iter() {
        let toml_edit::Item::Table(t) = item else {
            match doc.get_mut(key) {
                Some(old) if old.is_value() && bare(old) == bare(item) => {}
                Some(old) if old.is_value() && item.is_value() => put(old, item),
                _ => {
                    doc.insert(key, item.clone());
                }
            }
            continue;
        };
        let was = |(n, i): &(String, Option<toml_edit::Item>)| n == key && i.is_some();
        let renamed = |(n, i): &(String, Option<toml_edit::Item>)| new.get(n).is_none() && i.as_ref().and_then(|i| i.as_table()).is_some_and(|o| same(o, t));
        let from = tables.iter().position(was).or_else(|| tables.iter().position(renamed));
        let table = match from.and_then(|k| tables[k].1.take()) {
            Some(toml_edit::Item::Table(mut old)) => {
                let gone: Vec<String> = old.iter().filter(|(k, _)| !t.contains_key(k)).map(|(k, _)| k.to_string()).collect();
                for k in gone {
                    old.remove(&k);
                }
                for (k, v) in t.iter() {
                    if old.get(k).and_then(bare) != bare(v) {
                        put(&mut old[k], v);
                    }
                }
                old
            }
            _ => t.clone(),
        };
        placed.push((key, table));
    }
    for (n, (key, mut table)) in placed.into_iter().enumerate() {
        table.set_position(Some(n as isize + 1));
        doc.insert(key, toml_edit::Item::Table(table));
    }
    // Never another file than the one asked for.
    let (text, asked) = (doc.to_string(), new.to_string());
    let order = |s: &str| s.parse::<toml_edit::DocumentMut>().map(|d| d.iter().filter(|(_, i)| i.is_table_like()).map(|(k, _)| k.to_string()).collect::<Vec<_>>()).ok();
    if text.parse::<toml::Table>().ok() == asked.parse::<toml::Table>().ok() && order(&text) == order(&asked) { text } else { asked }
}

/// The text of a file of the configuration folder; none without the file.
pub fn read(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
    }
}

/// `text` written to `path`, its folder made if needed.
pub fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    }
    crate::atomic::write(path, text)
}

/// Refuse to write over the file `path` if `load` does not read it: broken
/// by hand since it was loaded, it still holds what the user wrote.
pub(crate) fn readable<T>(path: &Path, load: impl FnOnce(&Path) -> Result<T>) -> Result<()> {
    load(path).map(drop).context("not saved: the file there does not read, it is left as it is")
}

/// `document` written to `path`, over the file there (its comments kept).
pub(crate) fn save(path: &Path, document: toml_edit::DocumentMut) -> Result<()> {
    let text = match read(path) {
        Ok(Some(old)) => over(document, &old),
        _ => document.to_string(),
    };
    write(path, &text)
}

/// The user's configuration folder for plenka: `plenka/` in the system's.
pub fn dir() -> Result<PathBuf> {
    let folder = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let config = if cfg!(windows) {
        folder("APPDATA")
    } else if cfg!(target_os = "macos") {
        folder("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        folder("XDG_CONFIG_HOME").or_else(|| folder("HOME").map(|h| h.join(".config")))
    };
    Ok(config.context("no configuration folder: HOME is not set")?.join("plenka"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{borders::Borders, curves::CurvePresets, presets::Presets, recipes::Recipes, signatures::Signatures};

    /// Not TOML, or TOML with a key misspelt: none of the user's files is
    /// written over, and each is once it reads again.
    #[test]
    fn a_file_broken_by_hand_is_left_as_it_is() {
        let d = crate::testutil::tmp_dir("config-broken");
        type Save = fn(&Path) -> Result<()>;
        let all: [(&str, Save); 5] = [
            ("recipes", |p| Recipes::default().save(p)),
            ("signatures", |p| Signatures::default().save(p)),
            ("borders", |p| Borders::default().save(p)),
            ("curves", |p| CurvePresets::default().save(p)),
            ("presets", |p| Presets::default().save(p)),
        ];
        for (name, save) in all {
            let path = d.join(name);
            for broken in ["# mine\n[a\n", "# mine\n[a]\nwidht = 5\n"] {
                std::fs::write(&path, broken).unwrap();
                let e = format!("{:#}", save(&path).unwrap_err());
                assert!(e.contains("left as it is") && e.contains(name), "{e}");
                assert_eq!(std::fs::read_to_string(&path).unwrap(), broken, "{name}");
            }
            std::fs::write(&path, "# mine\n").unwrap();
            save(&path).unwrap();
        }
    }
}
