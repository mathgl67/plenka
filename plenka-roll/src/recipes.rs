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
use plenka_filmscan::border::{self, Border};
use std::path::{Path, PathBuf};

/// The file of the recipes in the configuration folder.
pub const FILE_NAME: &str = "recipes.toml";

/// The file's key for the recipes used when none is named: no recipe's name.
const DEFAULT: &str = "default";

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
    /// The signature it lays itself, until the roll names one: plenka
    /// 0.4.0's recipes. A roll chooses its own, not its recipes.
    pub signature: Option<String>,
    /// The file's width and height, one to the other, reached by adding
    /// border, the picture never cut; none: what the picture gives.
    pub ratio: Option<(f32, f32)>,
    /// The ratio is turned as the picture is; else it is taken as written.
    pub turn: bool,
}

impl Recipe {
    /// A recipe named `name` in a folder of that name, TIFF 16 bits, sRGB,
    /// full size, compressed.
    pub fn new(name: &str, format: OutFormat) -> Recipe {
        Recipe { name: name.into(), folder: name.into(), format, size: None, quality: 92, bits: 16, color_space: ColorSpaceArg::Srgb, compression: Compression::Lossless, file_name: None, signature: None, ratio: None, turn: true }
    }

    /// Whether its files get the roll's signature, or border: `on`, the
    /// recipes that do, all of them when none is named. Never a DNG, a raw
    /// file.
    pub fn takes(&self, on: &[String]) -> bool {
        self.format != OutFormat::Dng && (on.is_empty() || on.contains(&self.name))
    }

    /// What does not do: told with `place`, where it was read.
    pub fn check(&self) -> Result<()> {
        let name = &self.name;
        if name.trim().is_empty() {
            bail!("a recipe needs a name");
        }
        if name == DEFAULT {
            bail!("{DEFAULT:?} is the list of the recipes used when none is named: give this one another name");
        }
        let folder = Path::new(&self.folder);
        if self.folder.trim().is_empty() || folder.is_absolute() || folder.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
            bail!("{name}: the folder is a name in the roll's folder, such as jpeg-1920 ({:?} will not do)", self.folder);
        }
        if self.format == OutFormat::Dng && self.size.is_some() {
            bail!("{name}: a DNG is kept at full size (a raw file): no size");
        }
        if self.format == OutFormat::Dng && self.signature.is_some() {
            bail!("{name}: a DNG is a raw file: no signature");
        }
        if self.format == OutFormat::Dng && self.ratio.is_some() {
            bail!("{name}: a DNG is a raw file: no ratio");
        }
        Border { ratio: self.ratio, ..Border::default() }.check().map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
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
    /// a TIFF or DNG stored so; its ratio, its own signature.
    pub fn summary(&self) -> String {
        let plain = if self.compression == Compression::None && self.format != OutFormat::Jpeg { ", uncompressed" } else { "" };
        let format = match self.format {
            OutFormat::Tiff => format!("TIFF {} bits", self.bits),
            OutFormat::Jpeg => format!("JPEG {}", self.quality),
            OutFormat::Dng => return format!("DNG{plain}"),
        };
        let size = self.size.map_or_else(|| "full size".to_string(), |s| format!("{s} px"));
        let ratio = self.ratio.map_or_else(String::new, |(w, h)| format!(", {w}:{h}"));
        let signed = self.signature.as_ref().map_or_else(String::new, |s| format!(", signature {s}"));
        format!("{format}, {size}, {}{ratio}{plain}{signed}", space_name(self.color_space))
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

    /// [`Recipes::chosen`] for an export, which needs one.
    pub fn to_export(&self, names: &[String]) -> Result<Vec<&Recipe>> {
        let chosen = self.chosen(names)?;
        if chosen.is_empty() {
            bail!("no export recipe chosen: recipes.toml has no {DEFAULT}; name one (--export, or export in plenka.toml), or write {DEFAULT} = [{:?}] at its top", self.list.first().map_or("tiff", |r| &r.name));
        }
        Ok(chosen)
    }

    pub fn names(&self) -> Vec<String> {
        self.list.iter().map(|r| r.name.clone()).collect()
    }

    /// The recipes of a recipes.toml (`place`: its name, for the errors).
    pub fn parse(text: &str, place: &str) -> Result<Recipes> {
        let doc: toml_edit::DocumentMut = text.parse().with_context(|| format!("{place}: not TOML"))?;
        let mut out = Recipes { list: Vec::new(), default: Vec::new() };
        for (key, item) in doc.iter() {
            if key == DEFAULT {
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
                    "signature" => {
                        r.signature = Some(text(v, field)?).filter(|s| s != crate::signatures::NONE);
                    }
                    "ratio" => r.ratio = border::parse_ratio(&text(v, field)?).map_err(|e| anyhow::anyhow!("{place}: [{key}] {e}"))?,
                    "turn" => r.turn = v.as_bool().with_context(|| format!("{place}: [{key}] turn is true or false"))?,
                    _ => bail!("{place}: [{key}] {field}: not a field of a recipe (folder, format, size, quality, bits, color-space, compression, name, signature, ratio, turn)"),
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
        self.document().to_string()
    }

    /// The recipes written over `old`, the text of a recipes.toml: its
    /// comments and the values that do not change kept. An `old` that is
    /// not TOML gives [`Recipes::to_toml`].
    pub fn to_toml_over(&self, old: &str) -> String {
        toml_over(self.document(), old)
    }

    /// The recipes as a recipes.toml document of their own.
    fn document(&self) -> toml_edit::DocumentMut {
        let mut doc = toml_edit::DocumentMut::new();
        doc.decor_mut().set_prefix("# plenka's export recipes: each writes the positives into its folder of the roll.\n");
        doc[DEFAULT] = toml_edit::value(toml_edit::Array::from_iter(self.default.iter().map(String::as_str)));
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
            if let Some(s) = &r.signature {
                t["signature"] = toml_edit::value(s);
            }
            if let Some((w, h)) = r.ratio {
                t["ratio"] = toml_edit::value(format!("{w}:{h}"));
                if !r.turn {
                    t["turn"] = toml_edit::value(false);
                }
            }
            doc.insert(&r.name, toml_edit::Item::Table(t));
        }
        doc
    }

    /// The recipes of `path`; without the file, the default ones.
    pub fn load(path: &Path) -> Result<Recipes> {
        match read_config(path)? {
            Some(text) => Recipes::parse(&text, &path.display().to_string()),
            None => Ok(Recipes::default()),
        }
    }

    /// The recipes written to `path`, over the file there (its comments
    /// kept, [`Recipes::to_toml_over`]).
    pub fn save(&self, path: &Path) -> Result<()> {
        self.list.iter().try_for_each(Recipe::check)?;
        let text = match read_config(path) {
            Ok(Some(old)) => self.to_toml_over(&old),
            _ => self.to_toml(),
        };
        write_config(path, &text)
    }
}

/// `new`, a document of tables by name (and a `default` value), written
/// over the text `old`: its comments and the values that do not change
/// kept, whatever the tables' order. A table renamed is the one gone that
/// says the same. An `old` that is not TOML gives `new` alone.
pub(crate) fn toml_over(new: toml_edit::DocumentMut, old: &str) -> String {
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
pub fn read_config(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
    }
}

/// `text` written to `path`, its folder made if needed.
pub fn write_config(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    }
    crate::atomic::write(path, text)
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
            ("[a]\nformat = \"dng\"\nratio = \"1:1\"\n", "no ratio"),
            ("[a]\nformat = \"dng\"\nsignature = \"x\"\n", "no signature"),
            ("[a]\nborder = true\n", "not a field"),
            ("[a]\nsignature = 5\n", "is a text"),
            ("[a]\nratio = \"1:11\"\n", "10:1"),
            ("[a]\nturn = 1\n", "true or false"),
            ("[a]\nname = \"{number}\"\n", "its own name"),
            ("default = [\"b\"]\n[a]\n", "not a recipe"),
            ("a = 1\n", "a table"),
        ] {
            let e = format!("{:#}", Recipes::parse(text, "t").unwrap_err());
            assert!(e.contains(why), "{text}: {e}");
        }
    }

    /// A recipe named as the list of the default ones would take its place
    /// in the file, which would not read again.
    #[test]
    fn no_recipe_takes_the_place_of_the_default_list() {
        let d = crate::testutil::tmp_dir("recipe-default");
        let path = d.join("recipes.toml");
        let mut r = Recipes::default();
        r.save(&path).unwrap();
        r.list[0].name = "default".into();
        assert!(r.list[0].check().unwrap_err().to_string().contains("another name"));
        assert!(r.save(&path).is_err());
        assert_eq!(Recipes::load(&path).unwrap(), Recipes::default());
    }

    /// A recipe's ratio, and 0.4.0's signatures by name.
    #[test]
    fn a_recipe_s_ratio_and_signature_read_and_written() {
        let text = "[web]\nformat = \"jpeg\"\nratio = \"4:5\" # upright\nturn = false\n[old]\nsignature = \"small\" # 0.4.0's\n[plain]\n[off]\nsignature = \"none\"\nratio = \"free\"\n";
        let mut r = Recipes::parse(text, "t").unwrap();
        let of = |r: &Recipes, i: usize| { let x = &r.list[i]; (x.signature.clone(), x.ratio, x.turn) };
        assert_eq!(of(&r, 0), (None, Some((4.0, 5.0)), false));
        assert_eq!(of(&r, 1), (Some("small".into()), None, true));
        assert_eq!((of(&r, 2), of(&r, 3)), ((None, None, true), (None, None, true)));
        assert!(r.list[0].summary().ends_with("srgb, 4:5"), "{}", r.list[0].summary());
        assert!(r.list[1].summary().ends_with("srgb, signature small"));
        assert_eq!(Recipes::parse(&r.to_toml(), "again").unwrap(), r);
        assert!(r.to_toml_over(text).contains("signature = \"small\" # 0.4.0's") && r.to_toml_over(text).contains("ratio = \"4:5\" # upright"));
        (r.list[1].signature, r.list[0].ratio) = (None, None);
        let over = r.to_toml_over(text);
        assert!(!over.contains("4:5") && !over.contains("turn") && !over.contains("small"), "{over}");
        r.list[0].turn = true;
        assert_eq!(Recipes::parse(&over, "t").unwrap(), r);
    }

    #[test]
    fn an_export_needs_a_recipe() {
        let r = Recipes::parse("[web]\nformat = \"jpeg\"\n", "t").unwrap();
        let e = r.to_export(&[]).unwrap_err().to_string();
        assert!(e.contains("default = [\"web\"]"), "{e}");
        assert_eq!(r.to_export(&["web".into()]).unwrap().len(), 1);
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

    /// As the windows do: a copy put after the one copied, a new name, the
    /// last one removed put back.
    #[test]
    fn comments_stay_with_a_copy_and_a_new_name() {
        let text = "# mine\ndefault = [\"web\"] # what I export\n\n# for the screen\n[web]\nformat = \"jpeg\"\nsize = 1920 # long edge\n\n# to print\n[print]\nformat = \"tiff\"\n";
        let first = Recipes::parse(text, "t").unwrap();
        // Once saved by plenka: every field is there.
        let text = first.to_toml_over(text);
        let kept = |r: &Recipes, name: &str| {
            let over = r.to_toml_over(&text);
            assert_eq!(Recipes::parse(&over, "t").unwrap(), *r, "{over}");
            for c in ["# mine\n", "# what I export", &format!("# for the screen\n[{name}]"), "size = 1920 # long edge", "# to print\n[print]"] {
                assert!(over.contains(c), "{c:?} in\n{over}");
            }
        };
        let mut r = first.clone();
        r.list.insert(1, Recipe { name: "web-2".into(), folder: "web-2".into(), ..first.list[0].clone() });
        kept(&r, "web");
        let mut r = first.clone();
        (r.list[0].name, r.default) = ("screen".into(), vec!["screen".into()]);
        kept(&r, "screen");
    }

    #[test]
    fn the_file_s_comments_are_kept() {
        let d = crate::testutil::tmp_dir("recipes-comments");
        let path = d.join(FILE_NAME);
        let text = "# mine\ndefault = [\"web\"] # what I export\n\n# for the screen\n[web]\nformat = \"jpeg\"\nsize = 1920 # long edge\nquality = 90\n\n# to print\n[print]\nformat = \"tiff\"\n";
        std::fs::write(&path, text).unwrap();
        let mut r = Recipes::load(&path).unwrap();
        r.list.iter_mut().find(|x| x.name == "web").unwrap().quality = 80;
        r.list.retain(|x| x.name != "print");
        r.list.push(Recipe::new("raw", OutFormat::Dng));
        r.save(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        for kept in ["# mine\n", "# what I export", "# for the screen\n[web]", "size = 1920 # long edge", "quality = 80", "[raw]"] {
            assert!(saved.contains(kept), "{kept:?} in\n{saved}");
        }
        assert!(!saved.contains("print"), "{saved}");
        assert_eq!(Recipes::load(&path).unwrap(), r);
        // In another order: each with its comments.
        r.list.reverse();
        r.save(&path).unwrap();
        assert_eq!(Recipes::load(&path).unwrap(), r);
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("# mine\n") && saved.contains("# for the screen\n[web]") && saved.find("[raw]") < saved.find("[web]"), "{saved}");
        assert_eq!(r.to_toml_over("not = [toml"), r.to_toml());
        // Unchanged: the same text.
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(r.to_toml_over(&text), text);
    }
}
