// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The interface's keys changed by the user (`keys.toml` of their
//! configuration folder): an action's name, the keys it has in place of its
//! own. What the names and the keys mean is the interface's: one it does
//! not know (of a later plenka) is kept as it is.

use crate::config::UserFile;
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The file of the keys in the configuration folder.
pub const FILE_NAME: &str = "keys.toml";

/// The table they are in.
const TABLE: &str = "keys";

/// The keys changed, and the file's text they come from (its comments kept).
#[derive(Clone, Debug, Default)]
pub struct Keys {
    list: BTreeMap<String, Vec<String>>,
    doc: toml_edit::DocumentMut,
}

impl PartialEq for Keys {
    fn eq(&self, other: &Keys) -> bool {
        self.list == other.list
    }
}

impl Keys {
    /// The keys `action` is given, none to leave it without; `None`: its own.
    pub fn get(&self, action: &str) -> Option<&[String]> {
        self.list.get(action).map(Vec::as_slice)
    }

    /// The actions changed, by name.
    pub fn actions(&self) -> impl Iterator<Item = &str> {
        self.list.keys().map(String::as_str)
    }

    /// `action` given `keys`, in place of those it has.
    pub fn set(&mut self, action: &str, keys: Vec<String>) {
        if !self.doc.contains_key(TABLE) {
            self.doc[TABLE] = toml_edit::table();
        }
        self.doc[TABLE][action] = toml_edit::value(keys.iter().map(String::as_str).collect::<toml_edit::Array>());
        self.list.insert(action.to_string(), keys);
    }

    /// `action` has its own keys again.
    pub fn remove(&mut self, action: &str) {
        self.list.remove(action);
        if let Some(t) = self.doc.get_mut(TABLE).and_then(|t| t.as_table_like_mut()) {
            t.remove(action);
        }
    }

    /// The keys of a keys.toml (`place`: its name, for the errors).
    pub fn parse(text: &str, place: &str) -> Result<Keys> {
        let doc: toml_edit::DocumentMut = text.parse().with_context(|| format!("{place}: not TOML"))?;
        let mut list = BTreeMap::new();
        for (key, item) in doc.iter() {
            if key != TABLE {
                bail!("{place}: {key}: the keys go in a [keys] table, action = [\"Ctrl+K\"]");
            }
            let table = item.as_table_like().with_context(|| format!("{place}: keys is a table: [keys]"))?;
            for (action, v) in table.iter() {
                let what = || format!("{place}: {action} is a list of keys, [\"Ctrl+K\"], or [] for none");
                let keys = match (v.as_str(), v.as_array()) {
                    (Some(one), _) => vec![one.to_string()],
                    (_, Some(all)) => all.iter().map(|k| k.as_str().map(String::from)).collect::<Option<_>>().with_context(what)?,
                    _ => bail!(what()),
                };
                list.insert(action.to_string(), keys);
            }
        }
        Ok(Keys { list, doc })
    }
}

impl UserFile for Keys {
    fn read(path: &Path) -> Result<Self> {
        match crate::config::read(path)? {
            Some(text) => Keys::parse(&text, &path.display().to_string()),
            None => Ok(Keys::default()),
        }
    }

    fn parsed(text: &str, place: &str) -> Result<Self> {
        Keys::parse(text, place)
    }

    fn checked(&self) -> Result<toml_edit::DocumentMut> {
        Ok(self.doc.clone())
    }

    fn same(&self, other: &Self) -> bool {
        self == other
    }
}

/// The user's keys file.
pub fn user_path() -> Result<PathBuf> {
    Ok(crate::config::dir()?.join(FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_kept_with_the_file_s_comments() {
        let d = crate::testutil::tmp_dir("keys");
        let path = d.join("conf").join(FILE_NAME);
        let mut k = Keys::read(&path).unwrap();
        assert!(k.actions().next().is_none());
        k.set("crop", vec!["K".into()]);
        k.save(&path, None).unwrap();
        let text = format!("# mine\n{}from-later = \"Ctrl+J\" # not known here\n", std::fs::read_to_string(&path).unwrap());
        std::fs::write(&path, text).unwrap();
        let mut k = Keys::read(&path).unwrap();
        assert_eq!(k.get("crop"), Some(&["K".to_string()][..]));
        k.set("masks", Vec::new());
        k.set("undo", vec!["Ctrl+Z".into(), "F2".into()]);
        k.remove("crop");
        k.save(&path, None).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(["# mine\n", "# not known here", "masks = []", "undo = [\"Ctrl+Z\", \"F2\"]"].iter().all(|t| text.contains(t)) && !text.contains("crop"), "{text}");
        let k = Keys::read(&path).unwrap();
        assert_eq!(k.actions().collect::<Vec<_>>(), ["from-later", "masks", "undo"]);
        assert_eq!(k.get("masks"), Some(&[][..]));
        assert_eq!(k.get("crop"), None);
    }

    #[test]
    fn what_is_no_list_of_keys_is_told() {
        let err = |text: &str| format!("{:#}", Keys::parse(text, "k").unwrap_err());
        assert!(err("[keys").contains("not TOML"));
        assert!(err("crop = \"K\"\n").contains("[keys] table"));
        assert!(err("keys = 1\n").contains("is a table"));
        assert!(err("[keys]\ncrop = 1\n").contains("crop is a list"));
        assert!(err("[keys]\ncrop = [1]\n").contains("crop is a list"));
        // Broken by hand, it is never written over.
        let path = crate::testutil::tmp_dir("keys-broken").join(FILE_NAME);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "[keys").unwrap();
        assert!(Keys::read(&path).is_err() && Keys::default().save(&path, None).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[keys");
        assert!(user_path().map_or(true, |p| p.ends_with(FILE_NAME)));
    }
}
