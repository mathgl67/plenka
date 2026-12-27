// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Borders: the user's, by name, set once in `borders.toml` of their
//! configuration folder, for all rolls. A roll names the one its positives
//! get (`border` in plenka.toml, `--border`), a frame another one, or
//! `none`; the export recipes that take a border put it on
//! ([`crate::recipes::Recipe::border`]). How it is drawn is
//! [`plenka_filmscan::border`]'s.

use crate::config::UserFile;
use crate::recipes::Recipe;
use crate::settings::ConvertArgs;
use anyhow::{bail, Context, Result};
use plenka_filmscan::border::{self, Border, Value};
use std::path::{Path, PathBuf};

/// The file of the borders in the configuration folder.
pub const FILE_NAME: &str = "borders.toml";

/// The name that stands for no border.
pub const NONE: &str = border::NONE;

const WHITE: [u8; 3] = [255; 3];
const BLACK: [u8; 3] = [0; 3];
const PLAIN: Border = Border { width: 3.0, color: WHITE, bottom: 0.0, line: 0.0, line_color: BLACK, gap: 0.0, rough: 0.0, ratio: None, turn: true };

/// One wide enough below for a caption.
pub const INSTANT: Border = Border { width: 6.0, bottom: 14.0, ..PLAIN };

/// The borders plenka comes with, until there is a file.
pub const BUILT_IN: [(&str, Border); 6] = [
    ("Thin white", PLAIN),
    ("White line on black", Border { width: 8.0, color: BLACK, line: 0.4, line_color: WHITE, ..PLAIN }),
    // The clear edge of the negative, printed black around a whole frame:
    // against the picture.
    ("Black line on white", Border { width: 8.0, line: 0.7, ..PLAIN }),
    // Its carrier filed by hand to show that edge.
    ("Filed carrier", Border { width: 8.0, line: 1.2, rough: 60.0, ..PLAIN }),
    ("Mat", Border { width: 14.0, color: border::OFF_WHITE, bottom: 4.0, line: 0.2, gap: 1.0, ..PLAIN }),
    ("Instant print", INSTANT),
];

/// Whether `s` is a border's own values (`5`, `width=5,color=black`), not a
/// name.
fn is_values(s: &str) -> bool {
    s.contains('=') || s.split(',').next().is_some_and(|w| w.trim().parse::<f32>().is_ok())
}

/// The border a roll or a frame asks for: `--border`.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    None,
    /// One of the user's.
    Named(String),
    /// By its values.
    Own(Border),
}

impl Choice {
    pub fn parse(s: &str) -> std::result::Result<Choice, String> {
        let s = s.trim();
        match s {
            "" => Err("a border's name, or its values such as 5 or width=5,color=black (or none)".into()),
            NONE => Ok(Choice::None),
            s if is_values(s) => Border::parse(s).map(Choice::Own),
            s => Ok(Choice::Named(s.into())),
        }
    }
}

/// A border of the user's.
#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    pub name: String,
    pub border: Border,
}

impl Named {
    /// What does not do: whatever passes is read back.
    pub fn check(&self) -> Result<()> {
        let name = &self.name;
        if name.trim().is_empty() {
            bail!("a border needs a name");
        }
        if name.trim() != name || name == NONE || is_values(name) {
            bail!("{name:?} cannot name a border: it would be read as its values, or as no border");
        }
        if self.border.ratio.is_some() {
            bail!("{name}: the ratio is the export recipe's (ratio in {})", crate::recipes::FILE_NAME);
        }
        self.border.check().map_err(|e| anyhow::anyhow!("{name}: {e}"))
    }
}

/// The user's borders, in their order.
#[derive(Clone, Debug, PartialEq)]
pub struct Borders {
    pub list: Vec<Named>,
}

impl Default for Borders {
    /// Without a file: [`BUILT_IN`].
    fn default() -> Borders {
        Borders { list: BUILT_IN.map(|(name, border)| Named { name: name.into(), border }).to_vec() }
    }
}

impl Borders {
    pub fn get(&self, name: &str) -> Option<&Border> {
        self.list.iter().find(|b| b.name == name).map(|b| &b.border)
    }

    pub fn names(&self) -> Vec<String> {
        self.list.iter().map(|b| b.name.clone()).collect()
    }

    /// The border `choice` asks for; an unknown name is refused.
    pub fn chosen(&self, choice: &Choice) -> Result<Option<Border>> {
        let b = match choice {
            Choice::None => return Ok(None),
            Choice::Own(b) => b,
            Choice::Named(name) => self.get(name).with_context(|| match self.list.is_empty() {
                true => format!("no border named {name:?} ({FILE_NAME} has none)"),
                false => format!("no border named {name:?} (those are: {})", self.names().join(", ")),
            })?,
        };
        Ok(Some(b.clone()).filter(|b| !b.is_none()))
    }

    /// What `recipe` puts around a frame whose settings are `a`: the border
    /// they ask for (`border-on`: for these recipes alone), brought to the
    /// recipe's ratio; that ratio alone, without a border, is filled with
    /// white. Nothing on a DNG.
    pub fn of_recipe(&self, recipe: &Recipe, a: &ConvertArgs) -> Result<Option<Border>> {
        let b = match a.border.as_ref().filter(|_| recipe.takes(&a.border_on)) {
            Some(c) => self.chosen(c).with_context(|| format!("recipe {}", recipe.name))?,
            None => None,
        };
        Ok(match recipe.ratio {
            Some(_) => Some(Border { ratio: recipe.ratio, turn: recipe.turn, ..b.unwrap_or_default() }),
            None => b,
        })
    }

    /// The borders of a borders.toml (`place`: its name, for the errors).
    pub fn parse(text: &str, place: &str) -> Result<Borders> {
        let doc: toml_edit::DocumentMut = text.parse().with_context(|| format!("{place}: not TOML"))?;
        let mut list = Vec::new();
        for (key, item) in doc.iter() {
            let table = item.as_table_like().with_context(|| format!("{place}: {key} is a border, a table: [{key:?}]"))?;
            let border = read(table).map_err(|e| anyhow::anyhow!("{place}: [{key}] {e}"))?;
            let b = Named { name: key.into(), border };
            b.check().with_context(|| place.to_string())?;
            list.push(b);
        }
        Ok(Borders { list })
    }

    /// The borders as borders.toml holds them.
    pub fn to_toml(&self) -> String {
        self.document().to_string()
    }

    fn document(&self) -> toml_edit::DocumentMut {
        let mut doc = toml_edit::DocumentMut::new();
        doc.decor_mut().set_prefix("# plenka's borders: put around the positives of the rolls that name them.\n");
        for b in &self.list {
            let table: toml_edit::Table = b.border.fields().into_iter().map(|(k, v)| (k, toml_edit::Item::Value(value(v)))).collect();
            doc.insert(&b.name, toml_edit::Item::Table(table));
        }
        doc
    }

    /// The borders of `path`; without the file, those plenka comes with.
    pub fn load(path: &Path) -> Result<Borders> {
        match crate::config::read(path)? {
            Some(text) => Borders::parse(&text, &path.display().to_string()),
            None => Ok(Borders::default()),
        }
    }
}

impl UserFile for Borders {
    fn read(path: &Path) -> Result<Self> {
        Borders::load(path)
    }

    fn parsed(text: &str, place: &str) -> Result<Self> {
        Borders::parse(text, place)
    }

    fn checked(&self) -> Result<toml_edit::DocumentMut> {
        self.list.iter().try_for_each(Named::check)?;
        Ok(self.document())
    }

    fn same(&self, other: &Self) -> bool {
        self == other
    }
}

/// A border of the fields of `table`; one that draws nothing does.
fn read(table: &dyn toml_edit::TableLike) -> std::result::Result<Border, String> {
    let mut fields = Vec::new();
    for (k, v) in table.iter() {
        let v = match v.as_value() {
            // A comma would make another field of it.
            Some(toml_edit::Value::String(s)) if !s.value().contains(',') => s.value().clone(),
            Some(toml_edit::Value::Integer(n)) => n.value().to_string(),
            Some(toml_edit::Value::Float(x)) => x.value().to_string(),
            Some(toml_edit::Value::Boolean(b)) => b.value().to_string(),
            _ => return Err(format!("{k} is a number, a text, or true or false")),
        };
        fields.push(format!("{k}={v}"));
    }
    if fields.is_empty() { Ok(Border::default()) } else { Border::parse_fields(&fields.join(",")) }
}

fn value(v: Value) -> toml_edit::Value {
    match v {
        // As it is written, not the nearest f64's digits.
        Value::Number(n) if n.fract() == 0.0 => (n as i64).into(),
        Value::Number(n) => n.to_string().parse::<f64>().unwrap_or(n as f64).into(),
        Value::Text(t) => t.into(),
        Value::Switch(s) => s.into(),
    }
}

/// The user's borders file.
pub fn user_path() -> Result<PathBuf> {
    Ok(crate::config::dir()?.join(FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::OutFormat;

    fn args(border: Option<&str>) -> ConvertArgs {
        ConvertArgs { border: border.map(|b| Choice::parse(b).unwrap()), ..ConvertArgs::default() }
    }

    #[test]
    fn a_name_or_values() {
        let own = |s: &str| Choice::Own(Border::parse(s).unwrap());
        for (s, c) in [("5", own("5")), ("width=8,line=0.7", own("width=8,line=0.7")), (" none ", Choice::None), ("Filed carrier", Choice::Named("Filed carrier".into())), ("Blanc, noir", Choice::Named("Blanc, noir".into()))] {
            assert_eq!(Choice::parse(s).unwrap(), c, "{s}");
        }
        assert!(Choice::parse("").is_err() && Choice::parse("width=60").unwrap_err().contains("0 to 50"));
        // What names a border is never read as something else.
        for name in ["", " ", "none", "5", "5, wide", "a=b", " mat"] {
            assert!(Named { name: name.into(), border: PLAIN }.check().is_err(), "{name:?}");
        }
        for b in Borders::default().list {
            b.check().unwrap();
            assert_eq!(Choice::parse(&b.name).unwrap(), Choice::Named(b.name));
        }
    }

    #[test]
    fn read_and_written() {
        let d = crate::testutil::tmp_dir("borders");
        let path = d.join("conf").join(FILE_NAME);
        assert_eq!(Borders::load(&path).unwrap(), Borders::default());
        let mut b = Borders::default();
        b.save(&path, None).unwrap();
        assert_eq!(Borders::load(&path).unwrap(), b);
        // By hand, comments kept; one that draws nothing yet.
        std::fs::write(&path, "# mine\n[\"Blanc cassé\"] # for prints\nwidth = 6 # wide\ncolor = \"off-white\"\nline = 0.9\n\n[default]\n").unwrap();
        b = Borders::load(&path).unwrap();
        assert_eq!((b.names(), b.list[0].border.line), (vec!["Blanc cassé".to_string(), "default".into()], 0.9));
        b.list[0].border.line = 1.3;
        b.save(&path, None).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for kept in ["# mine\n", "# for prints", "width = 6 # wide", "line = 1.3\n"] {
            assert!(text.contains(kept), "{kept:?} in\n{text}");
        }
        assert_eq!(Borders::load(&path).unwrap(), b);
        // The last ones gone: none, not those plenka comes with.
        b.list.clear();
        b.save(&path, None).unwrap();
        assert!(Borders::load(&path).unwrap().list.is_empty());
        assert!(b.chosen(&Choice::Named("x".into())).unwrap_err().to_string().contains("has none"));
        for (text, why) in [("a = 1\n", "a table"), ("[a]\nwidht = 5\n", "not one of"), ("[a]\nwidth = [1]\n", "a number, a text"), ("[a]\ncolor = \"white,width=5\"\n", "a number, a text"), ("[a]\nwidth = 60\n", "0 to 50"), ("[a]\nwidth = 5\nratio = \"1:1\"\n", "the export recipe's"), ("[none]\nwidth = 5\n", "cannot name"), ("[a", "not TOML")] {
            let e = format!("{:#}", Borders::parse(text, "t").unwrap_err());
            assert!(e.contains(why), "{text}: {e}");
        }
    }

    /// The frame's or the roll's choice, on every recipe or on those named;
    /// the recipe's ratio, with it or alone.
    #[test]
    fn what_a_recipe_puts_around() {
        let all = Borders::default();
        let with = Recipe::new("web", OutFormat::Jpeg);
        let without = Recipe::new("print", OutFormat::Tiff);
        let on = |b: Option<&str>| ConvertArgs { border_on: vec!["web".into()], ..args(b) };
        let of = |r: &Recipe, b: Option<&str>| all.of_recipe(r, &on(b)).unwrap();
        assert_eq!(all.of_recipe(&without, &args(Some("Thin white"))).unwrap(), Some(PLAIN));
        assert_eq!(all.of_recipe(&Recipe::new("raw", OutFormat::Dng), &args(Some("Thin white"))).unwrap(), None);
        assert_eq!(of(&with, Some("Thin white")), Some(PLAIN));
        assert_eq!(of(&with, Some("5")).unwrap().width, 5.0);
        assert_eq!((of(&with, None), of(&with, Some("none")), of(&without, Some("Mat")), of(&without, Some("gone"))), (None, None, None, None));
        let e = format!("{:#}", all.of_recipe(&with, &args(Some("gone"))).unwrap_err());
        assert!(e.contains("recipe web") && e.contains("no border named \"gone\" (those are: Thin white, "), "{e}");
        let square = |r: &Recipe| Recipe { ratio: Some((1.0, 1.0)), turn: false, ..r.clone() };
        let ratio = Border { ratio: Some((1.0, 1.0)), turn: false, ..Border::default() };
        assert_eq!(of(&square(&with), Some("Thin white")), Some(Border { width: 3.0, ..ratio.clone() }));
        for (r, b) in [(&with, None), (&with, Some("none")), (&without, Some("Mat"))] {
            assert_eq!(of(&square(r), b), Some(ratio.clone()));
        }
        // Given with the values: the recipe's first.
        assert_eq!(of(&with, Some("5,ratio=4:5")).unwrap().ratio, Some((4.0, 5.0)));
        assert_eq!(of(&square(&with), Some("5,ratio=4:5")).unwrap().ratio, Some((1.0, 1.0)));
    }
}
