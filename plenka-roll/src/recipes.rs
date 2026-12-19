// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Export recipes: what an export writes, each recipe into its own folder
//! of the roll (format, size, color space…), set once by the user in
//! `recipes.toml` of their configuration folder. A roll names the recipes
//! it is exported by (`export` in plenka.toml, `--export`); without them,
//! the user's `default` ones.

use crate::settings::{ColorSpaceArg, Compression, OutFormat};
use anyhow::{bail, Context, Result};
use clap::ValueEnum;
use std::path::{Path, PathBuf};

/// The file of the recipes in the configuration folder.
pub const FILE_NAME: &str = "recipes.toml";

/// What one recipe writes.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    /// Its name, as rolls give it.
    pub name: String,
    /// Where its files go, in the roll's folder.
    pub folder: String,
    pub format: OutFormat,
    /// The long edge, pixels; none: the scan's full size (always for DNG).
    pub size: Option<u32>,
    /// JPEG quality.
    pub quality: u8,
    /// Bits per sample of a TIFF.
    pub bits: u8,
    pub color_space: ColorSpaceArg,
    /// Of a TIFF or DNG: lossless by default.
    pub compression: Compression,
    /// Its own file names (`--name`'s fields), else the roll's.
    pub file_name: Option<String>,
}

impl Recipe {
    /// A recipe named `name` in a folder of that name, TIFF 16 bits, sRGB,
    /// full size, compressed.
    pub fn new(name: &str, format: OutFormat) -> Recipe {
        Recipe { name: name.into(), folder: name.into(), format, size: None, quality: 92, bits: 16, color_space: ColorSpaceArg::Srgb, compression: Compression::Lossless, file_name: None }
    }

    /// What does not do: told with `place`, where it was read.
    pub fn check(&self) -> Result<()> {
        let name = &self.name;
        if name.trim().is_empty() {
            bail!("a recipe needs a name");
        }
        let folder = Path::new(&self.folder);
        if self.folder.trim().is_empty() || folder.is_absolute() || folder.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
            bail!("{name}: the folder is a name in the roll's folder, such as jpeg-1920 ({:?} will not do)", self.folder);
        }
        if self.format == OutFormat::Dng && self.size.is_some() {
            bail!("{name}: a DNG is kept at full size (a raw file): no size");
        }
        if self.size.is_some_and(|s| s < 16) {
            bail!("{name}: a size of at least 16 px");
        }
        if !(1..=100).contains(&self.quality) {
            bail!("{name}: the JPEG quality is 1 to 100");
        }
        if !matches!(self.bits, 8 | 16) {
            bail!("{name}: a TIFF has 8 or 16 bits");
        }
        if let Some(n) = &self.file_name {
            crate::files::parse_name(n).map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
        }
        Ok(())
    }

    /// What it writes, in words: "JPEG 1920 px, sRGB"; "uncompressed" for
    /// a TIFF or DNG stored so.
    pub fn summary(&self) -> String {
        let plain = if self.compression == Compression::None && self.format != OutFormat::Jpeg { ", uncompressed" } else { "" };
        let format = match self.format {
            OutFormat::Tiff => format!("TIFF {} bits", self.bits),
            OutFormat::Jpeg => format!("JPEG {}", self.quality),
            OutFormat::Dng => return format!("DNG{plain}"),
        };
        let size = self.size.map_or_else(|| "full size".to_string(), |s| format!("{s} px"));
        format!("{format}, {size}, {}{plain}", space_name(self.color_space))
    }
}

/// A color space as recipes.toml writes it.
pub fn space_name(c: ColorSpaceArg) -> String {
    c.to_possible_value().map(|v| v.get_name().to_string()).unwrap_or_default()
}

fn format_name(f: OutFormat) -> String {
    f.to_possible_value().map(|v| v.get_name().to_string()).unwrap_or_default()
}

/// The user's recipes, in their order, and those a roll is exported by
/// when it names none.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipes {
    pub list: Vec<Recipe>,
    pub default: Vec<String>,
}

impl Default for Recipes {
    /// Without a file: TIFF, JPEG and DNG, the TIFF exported.
    fn default() -> Recipes {
        Recipes { list: vec![Recipe::new("tiff", OutFormat::Tiff), Recipe::new("jpeg", OutFormat::Jpeg), Recipe::new("dng", OutFormat::Dng)], default: vec!["tiff".into()] }
    }
}

impl Recipes {
    pub fn get(&self, name: &str) -> Option<&Recipe> {
        self.list.iter().find(|r| r.name == name)
    }

    /// The recipes of `names`, else the default ones; an unknown name is
    /// refused.
    pub fn chosen(&self, names: &[String]) -> Result<Vec<&Recipe>> {
        let names = if names.is_empty() { &self.default } else { names };
        names.iter().map(|n| self.get(n).with_context(|| format!("no export recipe named {n:?} (those are: {})", self.names().join(", ")))).collect()
    }

    pub fn names(&self) -> Vec<String> {
        self.list.iter().map(|r| r.name.clone()).collect()
    }

    /// The recipes of a recipes.toml (`place`: its name, for the errors).
    pub fn parse(text: &str, place: &str) -> Result<Recipes> {
        let doc: toml_edit::DocumentMut = text.parse().with_context(|| format!("{place}: not TOML"))?;
        let mut out = Recipes { list: Vec::new(), default: Vec::new() };
        for (key, item) in doc.iter() {
            if key == "default" {
                let list = item.as_array().with_context(|| format!("{place}: default is a list of recipes, such as [\"tiff\", \"web\"]"))?;
                out.default = list.iter().map(|v| v.as_str().map(str::to_string).with_context(|| format!("{place}: default: names of recipes"))).collect::<Result<_>>()?;
                continue;
            }
            let table = item.as_table_like().with_context(|| format!("{place}: {key} is a recipe, a table: [{key}]"))?;
            let mut r = Recipe::new(key, OutFormat::Tiff);
            let text = |v: &toml_edit::Item, what: &str| v.as_str().map(str::to_string).with_context(|| format!("{place}: [{key}] {what} is a text"));
            let number = |v: &toml_edit::Item, what: &str| v.as_integer().filter(|n| (0..=1 << 20).contains(n)).with_context(|| format!("{place}: [{key}] {what} is a number"));
            for (field, v) in table.iter() {
                match field {
                    "folder" => r.folder = text(v, field)?,
                    "format" => r.format = OutFormat::from_str(&text(v, field)?, true).map_err(|_| anyhow::anyhow!("{place}: [{key}] format is tiff, jpeg or dng"))?,
                    "size" => r.size = Some(number(v, field)? as u32),
                    "quality" => r.quality = number(v, field)?.min(255) as u8,
                    "bits" => r.bits = number(v, field)?.min(255) as u8,
                    "color-space" => r.color_space = ColorSpaceArg::from_str(&text(v, field)?, true).map_err(|_| anyhow::anyhow!("{place}: [{key}] color-space is srgb, adobe-rgb or prophoto"))?,
                    "compression" => r.compression = Compression::from_str(&text(v, field)?, true).map_err(|_| anyhow::anyhow!("{place}: [{key}] compression is lossless or none"))?,
                    "name" => r.file_name = Some(text(v, field)?),
                    _ => bail!("{place}: [{key}] {field}: not a field of a recipe (folder, format, size, quality, bits, color-space, compression, name)"),
                }
            }
            r.check().with_context(|| place.to_string())?;
            out.list.push(r);
        }
        for d in &out.default {
            if out.get(d).is_none() {
                bail!("{place}: default names {d:?}, which is not a recipe");
            }
        }
        Ok(out)
    }

    /// The recipes as recipes.toml holds them.
    pub fn to_toml(&self) -> String {
        let mut doc = toml_edit::DocumentMut::new();
        doc.decor_mut().set_prefix("# plenka's export recipes: each writes the positives into its folder of the roll.\n");
        doc["default"] = toml_edit::value(toml_edit::Array::from_iter(self.default.iter().map(String::as_str)));
        for r in &self.list {
            let mut t = toml_edit::Table::new();
            t["folder"] = toml_edit::value(&r.folder);
            t["format"] = toml_edit::value(format_name(r.format));
            if let Some(s) = r.size {
                t["size"] = toml_edit::value(s as i64);
            }
            match r.format {
                OutFormat::Jpeg => t["quality"] = toml_edit::value(r.quality as i64),
                OutFormat::Tiff => t["bits"] = toml_edit::value(r.bits as i64),
                OutFormat::Dng => {}
            }
            if r.format != OutFormat::Dng {
                t["color-space"] = toml_edit::value(space_name(r.color_space));
            }
            if r.compression != Compression::default() && r.format != OutFormat::Jpeg {
                t["compression"] = toml_edit::value(r.compression.name());
            }
            if let Some(n) = &r.file_name {
                t["name"] = toml_edit::value(n);
            }
            doc.insert(&r.name, toml_edit::Item::Table(t));
        }
        doc.to_string()
    }

    /// The recipes of `path`; without the file, the default ones.
    pub fn load(path: &Path) -> Result<Recipes> {
        match std::fs::read_to_string(path) {
            Ok(text) => Recipes::parse(&text, &path.display().to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Recipes::default()),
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

/// The user's configuration folder for plenka: `plenka/` in the system's.
pub fn config_dir() -> Result<PathBuf> {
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

/// The user's recipes file.
pub fn user_path() -> Result<PathBuf> {
    Ok(config_dir()?.join(FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipes_read_and_written() {
        let text = "default = [\"web\", \"raw\"]\n\n[web]\nfolder = \"jpeg-1920\"\nformat = \"jpeg\"\nsize = 1920\nquality = 90\n\n[tirages]\nformat = \"tiff\"\nbits = 8\ncolor-space = \"adobe-rgb\"\ncompression = \"none\"\n\n[raw]\nfolder = \"dng\"\nformat = \"dng\"\nname = \"{number}-{frame}-raw\"\n";
        let r = Recipes::parse(text, "t").unwrap();
        assert_eq!(r.names(), ["web", "tirages", "raw"]);
        assert_eq!(r.default, ["web", "raw"]);
        let web = r.get("web").unwrap();
        assert_eq!((web.folder.as_str(), web.format, web.size, web.quality, web.color_space), ("jpeg-1920", OutFormat::Jpeg, Some(1920), 90, ColorSpaceArg::Srgb));
        let t = r.get("tirages").unwrap();
        assert_eq!((t.folder.as_str(), t.bits, t.color_space, t.summary().as_str()), ("tirages", 8, ColorSpaceArg::AdobeRgb, "TIFF 8 bits, full size, adobe-rgb, uncompressed"));
        assert_eq!((t.compression, r.get("raw").unwrap().compression), (Compression::None, Compression::Lossless));
        assert_eq!(r.get("raw").unwrap().file_name.as_deref(), Some("{number}-{frame}-raw"));
        assert_eq!(web.summary(), "JPEG 90, 1920 px, srgb");
        // Written and read back the same.
        assert_eq!(Recipes::parse(&r.to_toml(), "again").unwrap(), r);
        assert_eq!(Recipes::parse(&Recipes::default().to_toml(), "d").unwrap(), Recipes::default());
        // Chosen by name, else the default ones.
        assert_eq!(r.chosen(&[]).unwrap().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["web", "raw"]);
        assert_eq!(r.chosen(&["tirages".into()]).unwrap()[0].name, "tirages");
        assert!(r.chosen(&["x".into()]).unwrap_err().to_string().contains("no export recipe named \"x\""));
    }

    #[test]
    fn recipes_that_will_not_do() {
        for (text, why) in [
            ("[a]\nformat = \"png\"\n", "tiff, jpeg or dng"),
            ("[a]\nformat = \"dng\"\nsize = 1000\n", "full size"),
            ("[a]\nfolder = \"../x\"\n", "the folder is a name"),
            ("[a]\nfolder = \"/x\"\n", "the folder is a name"),
            ("[a]\nbits = 12\n", "8 or 16"),
            ("[a]\nquality = 0\n", "1 to 100"),
            ("[a]\nsize = 4\n", "16 px"),
            ("[a]\ncompression = \"lzw\"\n", "lossless or none"),
            ("[a]\ncolour = 1\n", "not a field"),
            ("[a]\nname = \"{number}\"\n", "its own name"),
            ("default = [\"b\"]\n[a]\n", "not a recipe"),
            ("a = 1\n", "a table"),
        ] {
            let e = format!("{:#}", Recipes::parse(text, "t").unwrap_err());
            assert!(e.contains(why), "{text}: {e}");
        }
    }

    #[test]
    fn recipes_on_disk() {
        let d = crate::testutil::tmp_dir("recipes");
        let path = d.join("conf").join(FILE_NAME);
        assert_eq!(Recipes::load(&path).unwrap(), Recipes::default());
        let mut r = Recipes::default();
        r.list.push(Recipe { size: Some(2048), ..Recipe::new("web", OutFormat::Jpeg) });
        r.save(&path).unwrap();
        assert_eq!(Recipes::load(&path).unwrap(), r);
        assert!(user_path().unwrap().ends_with(Path::new("plenka").join(FILE_NAME)));
    }
}
