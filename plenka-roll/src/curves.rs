// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The user's own point curves (`curves.toml` of their configuration
//! folder), for the interface's list next to the classic ones
//! ([`plenka_filmscan::curve::PRESETS`]). Choosing one writes its points to
//! the roll's settings, never its name: a roll renders the same on another
//! computer.

use anyhow::{bail, Context, Result};
use plenka_filmscan::curve::{Curve, PRESETS};
use std::path::{Path, PathBuf};

/// The file of the curves in the configuration folder.
pub const FILE_NAME: &str = "curves.toml";

/// The user's curves, in their order, and the file's text they come from
/// (its comments kept when one is added or removed).
#[derive(Clone, Debug, Default)]
pub struct CurvePresets {
    pub list: Vec<(String, Curve)>,
    doc: toml_edit::DocumentMut,
}

impl PartialEq for CurvePresets {
    fn eq(&self, other: &CurvePresets) -> bool {
        self.list == other.list
    }
}

/// Why `name` cannot be a curve of the user's, if it cannot.
pub fn check_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        bail!("a curve needs a name");
    }
    if PRESETS.iter().any(|p| p.0 == name) || name == "none" {
        bail!("{name:?} is the name of a curve plenka comes with");
    }
    Ok(())
}

impl CurvePresets {
    pub fn get(&self, name: &str) -> Option<&Curve> {
        self.list.iter().find(|c| c.0 == name).map(|c| &c.1)
    }

    /// The name of the user's curve with these points, if one has.
    pub fn name_of(&self, curve: &Curve) -> Option<&str> {
        self.list.iter().find(|c| c.1 == *curve).map(|c| c.0.as_str())
    }

    /// The curves of a curves.toml (`place`: its name, for the errors).
    pub fn parse(text: &str, place: &str) -> Result<CurvePresets> {
        let doc: toml_edit::DocumentMut = text.parse().with_context(|| format!("{place}: not TOML"))?;
        let mut list = Vec::new();
        for (key, item) in doc.iter() {
            if key != "curves" {
                bail!("{place}: {key}: the curves go in a [curves] table, name = \"x:y,x:y\"");
            }
            let table = item.as_table_like().with_context(|| format!("{place}: curves is a table: [curves]"))?;
            for (name, v) in table.iter() {
                check_name(name).with_context(|| place.to_string())?;
                let text = v.as_str().with_context(|| format!("{place}: {name} is a text of points, \"x:y,x:y\""))?;
                let curve = Curve::parse(text).map_err(|e| anyhow::anyhow!("{place}: {name}: {e}"))?;
                list.push((name.to_string(), curve));
            }
        }
        Ok(CurvePresets { list, doc })
    }

    /// `curve` kept as `name`: added last, or in place of the one of that
    /// name.
    pub fn set(&mut self, name: &str, curve: &Curve) -> Result<()> {
        check_name(name)?;
        match self.list.iter_mut().find(|c| c.0 == name) {
            Some(c) => c.1 = curve.clone(),
            None => self.list.push((name.to_string(), curve.clone())),
        }
        if !self.doc.contains_key("curves") {
            self.doc["curves"] = toml_edit::table();
        }
        self.doc["curves"][name] = toml_edit::value(curve.text());
        Ok(())
    }

    /// The curve `name` removed, if there is one.
    pub fn remove(&mut self, name: &str) {
        self.list.retain(|c| c.0 != name);
        if let Some(t) = self.doc.get_mut("curves").and_then(|t| t.as_table_like_mut()) {
            t.remove(name);
        }
    }

    /// The curves as curves.toml holds them.
    pub fn to_toml(&self) -> String {
        self.doc.to_string()
    }

    /// The curves of `path`; without the file, none.
    pub fn load(path: &Path) -> Result<CurvePresets> {
        match std::fs::read_to_string(path) {
            Ok(text) => CurvePresets::parse(&text, &path.display().to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(CurvePresets::default()),
            Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        }
        std::fs::write(path, self.to_toml()).with_context(|| format!("write {}", path.display()))
    }
}

/// The user's curves file.
pub fn user_path() -> Result<PathBuf> {
    Ok(crate::recipes::config_dir()?.join(FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_are_kept_with_the_file_s_comments() {
        let d = crate::testutil::tmp_dir("curves");
        let path = d.join("conf").join(FILE_NAME);
        let mut c = CurvePresets::load(&path).unwrap();
        assert!(c.list.is_empty());
        c.set("soft S", &Curve::parse("0.2:0.16,0.8:0.86").unwrap()).unwrap();
        c.save(&path).unwrap();
        // A comment written by hand stays through a change.
        let text = format!("# mine\n{}", std::fs::read_to_string(&path).unwrap());
        std::fs::write(&path, text).unwrap();
        let mut c = CurvePresets::load(&path).unwrap();
        assert_eq!(c.get("soft S").map(Curve::text), Some("0:0,0.2:0.16,0.8:0.86,1:1".to_string()));
        assert_eq!(c.name_of(&Curve::parse("0.2:0.16,0.8:0.86").unwrap()), Some("soft S"));
        c.set("flat", &Curve::parse("0.5:0.55").unwrap()).unwrap();
        c.set("soft S", &Curve::parse("0.3:0.2").unwrap()).unwrap();
        c.remove("flat");
        c.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine\n") && !text.contains("flat"), "{text}");
        assert_eq!(CurvePresets::load(&path).unwrap().list, vec![("soft S".to_string(), Curve::parse("0.3:0.2").unwrap())]);
    }

    #[test]
    fn names_and_curves_are_checked() {
        let mut c = CurvePresets::default();
        assert!(c.set("matte", &Curve::default()).is_err());
        assert!(c.set(" ", &Curve::default()).is_err());
        let err = CurvePresets::parse("[curves]\nmine = \"0.5\"\n", "curves.toml").unwrap_err();
        assert!(format!("{err:#}").starts_with("curves.toml: mine:"), "{err:#}");
        assert!(CurvePresets::parse("mine = \"0.5:0.6\"\n", "curves.toml").is_err());
        assert_eq!(CurvePresets::parse("[curves]\nmine = \"0.5:0.6\"\n", "t").unwrap().list.len(), 1);
        let err = |text: &str| format!("{:#}", CurvePresets::parse(text, "c").unwrap_err());
        assert!(err("[curves").contains("not TOML"));
        assert!(err("curves = 1\n").contains("[curves]"));
        assert!(err("[curves]\nmine = 0.5\n").contains("a text of points"));
        assert!(err("[curves]\nnone = \"0.5:0.6\"\n").contains("comes with"));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_told() {
        let d = crate::testutil::tmp_dir("curves-unreadable");
        // A folder in place of the file.
        let path = d.join(FILE_NAME);
        std::fs::create_dir(&path).unwrap();
        assert!(CurvePresets::load(&path).is_err());
        assert!(CurvePresets::default().save(&path).is_err());
        // Removing a curve that is not there, from a file without curves.
        let mut c = CurvePresets::parse("", "c").unwrap();
        c.remove("mine");
        assert!(c.list.is_empty() && c.to_toml().is_empty());
        assert!(user_path().map_or(true, |p| p.ends_with(FILE_NAME)));
    }
}
