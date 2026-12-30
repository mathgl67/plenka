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

/// The file was changed since it was read, by hand or by another plenka:
/// it is not written over unasked.
#[derive(Debug)]
pub struct Changed;

impl std::fmt::Display for Changed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("not saved: the file was changed since plenka read it")
    }
}

impl std::error::Error for Changed {}

/// One of the user's files, whole: recipes, signatures, borders, presets,
/// curves.
pub trait UserFile: Sized {
    /// What `path` holds; without the file, what plenka comes with.
    fn read(path: &Path) -> Result<Self>;

    /// What `text` says, `place` being named in the errors.
    fn parsed(text: &str, place: &str) -> Result<Self>;

    /// The file's document, once everything in it does.
    fn checked(&self) -> Result<toml_edit::DocumentMut>;

    /// Whether both say the same, whatever their comments.
    fn same(&self, other: &Self) -> bool;

    /// Written to `path`, over the file there (its comments kept). `known`:
    /// what that file held when last read or written; if it says something else
    /// now, [`Changed`], and it is left as it is. None: written over all the
    /// same. One that does not read, broken by hand, never is; one that is
    /// gone is made again. Returns what the file now holds, the next `known`.
    fn save(&self, path: &Path, known: Option<&Self>) -> Result<Self> {
        let (document, place) = (self.checked()?, path.display().to_string());
        // Read once: what is compared is what is written over.
        let text = match read(path)? {
            None => document.to_string(),
            Some(old) => {
                let there = Self::parsed(&old, &place).context("not saved: the file there does not read, it is left as it is")?;
                if known.is_some_and(|k| !k.same(&there)) {
                    return Err(Changed.into());
                }
                over(document, &old)
            }
        };
        // Never a file that would not be read again.
        let written = Self::parsed(&text, &place).context("not saved: it would not read again")?;
        write(path, &text)?;
        Ok(written)
    }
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

    /// What is checked of a file: its name, its path, a valid text of its own,
    /// what saves over it.
    type Check<'a> = &'a dyn Fn(&str, &Path, &str, &dyn Fn(Known) -> Result<()>);

    /// `check` on each of the user's files, by its name, in a folder: with a
    /// valid text of its own, and what plenka comes with.
    fn each(check: Check<'_>) {
        fn one<T: UserFile + Default>(d: &Path, name: &str, text: &str, check: Check<'_>) {
            let path = d.join(name);
            check(name, &path, text, &|known| {
                let there = T::read(&path);
                let saved = match known {
                    Known::Default => T::default().save(&path, Some(&T::default())),
                    Known::There => T::default().save(&path, Some(&there?)),
                    Known::Any => T::default().save(&path, None),
                };
                // What it says it holds, it does.
                saved.map(|s| assert!(s.same(&T::read(&path).unwrap()), "{name}"))
            });
        }
        let d = crate::testutil::tmp_dir("config-files");
        one::<Recipes>(&d, "recipes", "[mine]\nfolder = \"x\"\n", check);
        one::<Signatures>(&d, "signatures", "[mine]\ntext = \"x\"\n", check);
        one::<Borders>(&d, "borders", "[mine]\nwidth = 5\n", check);
        one::<CurvePresets>(&d, "curves", "[curves]\nmine = \"0.3:0.2\"\n", check);
        one::<Presets>(&d, "presets", "[mine]\ncontrast = 0.1\n", check);
    }

    /// What the file is known to hold when it is saved.
    enum Known {
        Default,
        There,
        Any,
    }

    /// Not TOML, or TOML with a key misspelt: none of the user's files is
    /// written over, even asked to, and each is once it reads again.
    #[test]
    fn a_file_broken_by_hand_is_left_as_it_is() {
        each(&|name, path, _, save| {
            for broken in ["# mine\n[a\n", "# mine\n[a]\nwidht = 5\n"] {
                std::fs::write(path, broken).unwrap();
                for known in [Known::Default, Known::Any] {
                    let e = format!("{:#}", save(known).unwrap_err());
                    assert!(e.contains("left as it is") && e.contains(name), "{e}");
                }
                assert_eq!(std::fs::read_to_string(path).unwrap(), broken, "{name}");
            }
            std::fs::write(path, "# mine\n").unwrap();
            save(Known::There).unwrap();
        });
    }

    /// One changed by hand, and that reads, is not written over unless told
    /// to; its comments alone are no change, and kept; one gone is made again.
    #[test]
    fn a_file_changed_by_hand_is_not_written_over_unasked() {
        each(&|name, path, text, save| {
            // None yet, then its own twice in a row.
            save(Known::Default).unwrap();
            save(Known::Default).unwrap();
            let mut there = std::fs::read_to_string(path).unwrap();
            there.insert_str(0, "# by hand\n");
            std::fs::write(path, &there).unwrap();
            save(Known::Default).unwrap_or_else(|e| panic!("{name}: {e:#}"));
            assert_eq!(std::fs::read_to_string(path).unwrap(), there, "{name}");
            std::fs::write(path, text).unwrap();
            assert!(save(Known::Default).unwrap_err().is::<Changed>(), "{name}");
            assert_eq!(std::fs::read_to_string(path).unwrap(), text, "{name}");
            save(Known::Any).unwrap();
            assert!(!std::fs::read_to_string(path).unwrap().contains("mine"), "{name}");
            std::fs::remove_file(path).unwrap();
            save(Known::Default).unwrap();
            assert!(path.exists(), "{name}");
        });
    }

    /// The comments stay with what they are about: a value, changed or not, and a table under
    /// another name; one gone takes its own away, whatever comes instead.
    #[test]
    fn comments_stay_with_what_they_are_about() {
        let old = "same = 1 # one\nother = 2 # two\n\n# about a\n[a]\nx = 1 # of x\n";
        let save = |new: &str| over(new.parse().unwrap(), old);
        assert_eq!(save("same = 1\nother = 3\n[a]\nx = 1\n"), old.replace("other = 2", "other = 3"));
        assert_eq!(save("same = 1\nother = 2\n[b]\nx = 1\n"), old.replace("[a]", "[b]"));
        for other in ["[b]\nx = 5\n", "[b]\ny = 1\n", "[b]\nx = 1\ny = 2\n"] {
            let text = save(&format!("same = 1\nother = 2\n{other}"));
            assert!(text.contains("# two") && !text.contains("about a") && !text.contains("of x"), "{text}");
        }
    }
}
