// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Presets: conversion settings kept under a name, for all rolls, in
//! `presets.toml` of the user's configuration folder. One laid on a roll or
//! on frames changes the settings it holds, and leaves the others.
//! `plenka.toml` gets its values, never its name: a roll renders the same on
//! another computer, and a preset edited later changes no roll.

use crate::config::UserFile;
use crate::settings_file::{Layer, SettingsFile};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

/// The file of the presets in the configuration folder.
pub const FILE_NAME: &str = "presets.toml";

/// What a preset may hold: how a picture looks and is cleaned. Not what
/// belongs to one film or one frame (the film, its base, the holder's black
/// level, where the picture is, masks, retouching), nor the files written.
pub const KEYS: &[&str] = &[
    "exposure",
    "contrast",
    "black-point",
    "white-point",
    "black-clip",
    "white-clip",
    "curve",
    "local",
    "highlights",
    "shadows",
    "clarity",
    "vignette",
    "vignette-size",
    "shoulder",
    "preserve-hue",
    "toning",
    "balance",
    "balance-shadows",
    "balance-highlights",
    "saturation",
    "vibrance",
    "neutral-mids",
    "slide-color",
    "restore",
    "film-gamma",
    "frame-exposure",
    "adapt",
    "deblur",
    "sharpen",
    "sharpen-radius",
    "sharpen-threshold",
    "grain",
    "color-noise",
    "ice-width",
    "ice-threshold",
    "dust",
    "dust-size",
    "dust-strength",
    "dust-uniformity",
    "dust-warn",
    "dust-warn-specks",
];

/// Those of [`KEYS`] that seldom suit another film: left out of a preset
/// unless asked for.
pub const OF_ONE_FILM: &[&str] = &["exposure", "black-point", "white-point", "balance", "balance-shadows", "balance-highlights"];

/// The presets plenka comes with, until there is a file. Those of tone hold
/// the same settings, so that one replaces another; the color's and the
/// grain's go with any of them.
pub const BUILT_IN: [(&str, &str); 5] = [
    ("Soft", "contrast = -0.2\nclarity = 0.0"),
    ("Contrasty", "contrast = 0.2\nclarity = 0.15"),
    ("Hard black and white", "contrast = 0.35\nclarity = 0.3"),
    ("Vivid colors", "saturation = 0.05\nvibrance = 0.2"),
    ("Soft grain", "grain = 0.4\nsharpen = 0.3"),
];

/// Settings under a name: keys and values as in `plenka.toml`.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub settings: toml::Table,
}

impl Preset {
    /// What does not do: whatever passes is read back, and renders.
    pub fn check(&self) -> Result<()> {
        let name = &self.name;
        if name.trim().is_empty() {
            bail!("a preset needs a name");
        }
        if name.trim() != name || name.chars().any(char::is_control) {
            bail!("{name:?} cannot name a preset: no space around it, one line");
        }
        if self.settings.is_empty() {
            bail!("{name}: a preset holds one setting at least");
        }
        if let Some(k) = self.settings.keys().find(|k| !KEYS.contains(&k.as_str())) {
            bail!("{name}: `{k}` is not a setting a preset holds");
        }
        // As the roll's file would be read.
        SettingsFile { roll: self.settings.clone(), ..SettingsFile::default() }.check(name)
    }

    /// Its settings in one line: `contrast = 0.2, clarity = 0.15`.
    pub fn summary(&self) -> String {
        self.settings.iter().map(|(k, v)| format!("{k} = {v}")).collect::<Vec<_>>().join(", ")
    }
}

/// The user's presets, in their order.
#[derive(Clone, Debug, PartialEq)]
pub struct Presets {
    pub list: Vec<Preset>,
}

impl Default for Presets {
    /// Without a file: [`BUILT_IN`].
    fn default() -> Presets {
        Presets { list: BUILT_IN.map(|(name, text)| Preset { name: name.into(), settings: text.parse().expect("a built-in preset parses") }).to_vec() }
    }
}

impl Presets {
    pub fn get(&self, name: &str) -> Option<&Preset> {
        self.list.iter().find(|p| p.name == name)
    }

    /// `preset` kept: in the place of the one of its name, else last.
    pub fn set(&mut self, preset: Preset) {
        match self.list.iter_mut().find(|p| p.name == preset.name) {
            Some(p) => *p = preset,
            None => self.list.push(preset),
        }
    }

    /// The settings of the presets `names`, the last one's first; an unknown
    /// name is refused.
    pub fn settings_of(&self, names: &[String]) -> Result<toml::Table> {
        let mut all = toml::Table::new();
        for name in names {
            let p = self.get(name).with_context(|| match self.list.is_empty() {
                true => format!("no preset named {name:?} ({FILE_NAME} has none)"),
                false => format!("no preset named {name:?} (those are: {})", self.list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")),
            })?;
            all.extend(p.settings.clone());
        }
        Ok(all)
    }

    /// The presets of a presets.toml (`place`: its name, for the errors).
    pub fn parse(text: &str, place: &str) -> Result<Presets> {
        // The document for the order, the values from the table.
        let doc: toml_edit::DocumentMut = text.parse().with_context(|| format!("{place}: not TOML"))?;
        let mut tables: toml::Table = text.parse().with_context(|| format!("{place}: not TOML"))?;
        let mut list = Vec::new();
        for (name, _) in doc.iter() {
            let Some(toml::Value::Table(settings)) = tables.remove(name) else { bail!("{place}: {name} is a preset, a table: [{name:?}]") };
            let p = Preset { name: name.into(), settings };
            p.check().with_context(|| place.to_string())?;
            list.push(p);
        }
        Ok(Presets { list })
    }

    fn document(&self) -> Result<toml_edit::DocumentMut> {
        let mut doc = toml_edit::DocumentMut::new();
        doc.decor_mut().set_prefix("# plenka's presets: settings to lay on a roll or on frames, as in plenka.toml.\n");
        for p in &self.list {
            let settings: toml_edit::DocumentMut = p.settings.to_string().parse()?;
            doc.insert(&p.name, toml_edit::Item::Table(settings.as_table().clone()));
        }
        Ok(doc)
    }

    /// The presets of `path`; without the file, those plenka comes with.
    pub fn load(path: &Path) -> Result<Presets> {
        match crate::config::read(path)? {
            Some(text) => Presets::parse(&text, &path.display().to_string()),
            None => Ok(Presets::default()),
        }
    }
}

impl UserFile for Presets {
    fn read(path: &Path) -> Result<Self> {
        Presets::load(path)
    }

    fn parsed(text: &str, place: &str) -> Result<Self> {
        Presets::parse(text, place)
    }

    fn checked(&self) -> Result<toml_edit::DocumentMut> {
        self.list.iter().try_for_each(Preset::check)?;
        self.document()
    }

    fn same(&self, other: &Self) -> bool {
        self == other
    }
}

/// The user's presets file.
pub fn user_path() -> Result<PathBuf> {
    Ok(crate::config::dir()?.join(FILE_NAME))
}

/// The options `given` on the command line over the user's presets `names`
/// (their file is read only when there are some).
pub fn under(given: Layer, names: &[String]) -> Result<Layer> {
    if names.is_empty() {
        return Ok(given);
    }
    Ok(given.over_preset(Presets::load(&user_path()?)?.settings_of(names)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::ConvertArgs;

    fn preset(name: &str, text: &str) -> Preset {
        Preset { name: name.into(), settings: text.parse().unwrap() }
    }

    /// The options a preset refuses.
    const NOT_KEPT: &[&str] = &[
        "base", "black", "per-frame", // the film, the holder, how the roll is read
        "mirror", "crop", "picture", "ratio", "angle", "perspective", "stretch", "deskew", "rotate", // where the picture is
        "zone", "retouch", // drawn on one frame
        "color-space", "output-depth", "compression", "format", "resize", "extra", "border", "border-on", "name", "export", "signature", "signature-on", "jpeg-quality", // the files
        "contact", "contact-sheet", "roll", "settings", "contact-row", "contact-turn", "contact-orientation", // the contact sheet, paths
    ];

    /// A new option has to be put in one list or the other.
    #[test]
    fn every_option_is_kept_or_refused() {
        use clap::Args;
        let cmd = ConvertArgs::augment_args(clap::Command::new("t"));
        let all: Vec<&str> = cmd.get_arguments().filter_map(|a| a.get_long()).collect();
        for o in &all {
            assert!(KEYS.contains(o) != NOT_KEPT.contains(o), "--{o}: in KEYS or in NOT_KEPT");
        }
        for o in KEYS.iter().chain(NOT_KEPT) {
            assert!(all.contains(o), "{o} is no option");
        }
        assert!(OF_ONE_FILM.iter().all(|k| KEYS.contains(k)));
    }

    #[test]
    fn what_a_preset_may_be() {
        for p in Presets::default().list {
            p.check().unwrap();
        }
        preset("Doux, n° 2", "curve = \"0.2:0.16,0.8:0.86\"\ndust = false\nexposure = \"auto\"").check().unwrap();
        for (name, text, why) in [
            ("", "contrast = 0.1", "needs a name"),
            (" a", "contrast = 0.1", "cannot name"),
            ("a\u{1b}[2J", "contrast = 0.1", "cannot name"),
            ("a", "", "one setting at least"),
            ("a", "film = \"slide\"", "`film` is not"),
            ("a", "picture = \"1,1,2,2\"", "`picture` is not"),
            ("a", "settings = \"/etc/passwd\"", "`settings` is not"),
            ("a", "contrast = 5", "contrast"),
            ("a", "contrast = [0.1, 0.2]", "contrast"),
            ("a", "dust = 1", "a switch"),
            ("a", "[contrast]\nx = 1", "a number or text"),
        ] {
            let e = format!("{:#}", preset(name, text).check().unwrap_err());
            assert!(e.contains(why), "{name:?} {text}: {e}");
        }
    }

    #[test]
    fn read_and_written() {
        let d = crate::testutil::tmp_dir("presets");
        let path = d.join("conf").join(FILE_NAME);
        assert_eq!(Presets::load(&path).unwrap(), Presets::default());
        let mut p = Presets::default();
        p.save(&path, None).unwrap();
        assert_eq!(Presets::load(&path).unwrap(), p);
        // By hand: its order and its comments kept.
        std::fs::write(&path, "# mine\n[zinc] # hard\ncontrast = 0.3 # a lot\ngrain = 0.2\n\n[\"À plat\"]\ncontrast = -0.2\n").unwrap();
        p = Presets::load(&path).unwrap();
        assert_eq!(p.list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["zinc", "À plat"]);
        p.set(preset("zinc", "contrast = 0.3\nclarity = 0.5"));
        p.set(preset("new", "dust = true"));
        p.save(&path, None).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for kept in ["# mine\n", "# hard", "contrast = 0.3 # a lot", "clarity = 0.5"] {
            assert!(text.contains(kept), "{kept:?} in\n{text}");
        }
        assert!(!text.contains("grain"), "{text}");
        assert_eq!(Presets::load(&path).unwrap(), p);
        // One that does not do is not written.
        let bad = Presets { list: vec![preset("a", "contrast = 9")] };
        assert!(bad.save(&path, None).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        // Broken by hand meanwhile: left as it is.
        std::fs::write(&path, "[zinc\n").unwrap();
        assert!(format!("{:#}", p.save(&path, None).unwrap_err()).contains("left as it is"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[zinc\n");
        std::fs::write(&path, &text).unwrap();
        // The last ones gone: none, not those plenka comes with.
        Presets { list: Vec::new() }.save(&path, None).unwrap();
        assert!(Presets::load(&path).unwrap().list.is_empty());
        for (text, why) in [("a = 1\n", "a table"), ("[a", "not TOML"), ("[a]\nwidht = 5\n", "`widht` is not"), ("[a]\n[a.frames.1]\ncontrast = 0.1\n", "`frames` is not")] {
            let e = format!("{:#}", Presets::parse(text, "t").unwrap_err());
            assert!(e.starts_with("t: ") && e.contains(why), "{text}: {e}");
        }
        assert!(user_path().map_or(true, |p| p.ends_with(FILE_NAME)));
    }

    #[test]
    fn several_by_name() {
        let p = Presets { list: vec![preset("a", "contrast = 0.1\ngrain = 0.2"), preset("b", "contrast = 0.3")] };
        let of = |names: &[&str]| p.settings_of(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        assert_eq!(of(&["a", "b"]).unwrap(), preset("", "contrast = 0.3\ngrain = 0.2").settings);
        assert_eq!(of(&["b", "a"]).unwrap(), p.list[0].settings);
        assert!(of(&[]).unwrap().is_empty());
        assert!(of(&["c"]).unwrap_err().to_string().contains("(those are: a, b)"));
        assert!(Presets { list: Vec::new() }.settings_of(&["c".into()]).unwrap_err().to_string().contains("has none"));
        assert!(!under(Layer::default(), &[]).unwrap().has_preset());
        assert_eq!(p.list[0].summary(), "contrast = 0.1, grain = 0.2");
    }

    /// Any bytes changed: read or refused, and what is read is written back.
    #[test]
    fn damaged_presets_do_not_panic() {
        const PUT: &[u8] = b"[]\"=.#\n-09aex\0\x1b,'{}";
        let whole = Presets::default().document().unwrap().to_string();
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed as usize
        };
        let mut read = 0;
        for _ in 0..2000 {
            let mut bytes = whole.clone().into_bytes();
            for _ in 0..1 + next() % 3 {
                let at = next() % bytes.len();
                bytes[at] = PUT[next() % PUT.len()];
            }
            if let Ok(p) = Presets::parse(&String::from_utf8_lossy(&bytes), "t") {
                read += 1;
                assert_eq!(Presets::parse(&p.document().unwrap().to_string(), "t").unwrap(), p);
            }
        }
        assert!(read > 100, "{read} read");
    }
}
