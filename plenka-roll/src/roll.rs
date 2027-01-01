// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What the photographer knows about a roll: an optional TOML file
//! (`roll.toml` next to the scans) with the camera, film, development…
//! Every field is optional. `[frames.N]` tables add or override fields for
//! frame N (the number at the end of the scan's file name).

use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Language of the labels printed on the contact sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Fr,
}

/// Where a field goes on the contact sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Title block: printed without a label.
    Title,
    Place,
    Shooting,
    Development,
    Notes,
}

/// A field of the roll file: TOML key, group, labels (en, fr) for one
/// value and for several, whether it may appear in `[frames.N]`.
pub struct Field {
    pub key: &'static str,
    pub group: Group,
    labels: [(&'static str, &'static str); 2],
    pub list: bool,
    pub per_frame: bool,
    pub per_roll: bool,
}

const fn f(key: &'static str, group: Group, en: (&'static str, &'static str), fr: (&'static str, &'static str)) -> Field {
    Field { key, group, labels: [en, fr], list: false, per_frame: false, per_roll: true }
}

/// The fields, in the order they are printed.
pub static FIELDS: &[Field] = &[
    f("number", Group::Title, ("", ""), ("", "")),
    f("description", Group::Title, ("", ""), ("", "")),
    Field { per_frame: true, ..f("location", Group::Place, ("Location", ""), ("Lieu", "")) },
    Field { per_frame: true, ..f("shot", Group::Place, ("Shot", ""), ("Prise de vue", "")) },
    f("author", Group::Place, ("Author", ""), ("Auteur", "")),
    f("format", Group::Place, ("Format", ""), ("Format", "")),
    Field { per_frame: true, ..f("camera", Group::Shooting, ("Camera", ""), ("Appareil", "")) },
    Field { list: true, ..f("lenses", Group::Shooting, ("Lens", "Lenses"), ("Objectif", "Objectifs")) },
    Field { per_frame: true, per_roll: false, ..f("lens", Group::Shooting, ("Lens", ""), ("Objectif", "")) },
    Field { list: true, per_frame: true, ..f("filters", Group::Shooting, ("Filter", "Filters"), ("Filtre", "Filtres")) },
    f("film", Group::Shooting, ("Film", ""), ("Film", "")),
    Field { per_frame: true, ..f("ei", Group::Shooting, ("EI", ""), ("IE", "")) },
    Field { per_frame: true, per_roll: false, ..f("aperture", Group::Shooting, ("", ""), ("", "")) },
    Field { per_frame: true, per_roll: false, ..f("speed", Group::Shooting, ("", ""), ("", "")) },
    f("developer", Group::Development, ("Developer", ""), ("Révélateur", "")),
    f("dilution", Group::Development, ("Dilution", ""), ("Dilution", "")),
    f("time", Group::Development, ("Time", ""), ("Temps", "")),
    f("temperature", Group::Development, ("Temperature", ""), ("Température", "")),
    f("agitation", Group::Development, ("Agitation", ""), ("Agitation", "")),
    f("developed", Group::Development, ("Developed", ""), ("Développé le", "")),
    f("lab", Group::Development, ("Lab", ""), ("Labo", "")),
    Field { per_frame: true, ..f("note", Group::Notes, ("Note", ""), ("Note", "")) },
];

impl Field {
    /// The field's name in an interface, in English (plural for a list).
    pub fn title(&self) -> &'static str {
        match self.key {
            "number" => "Number",
            "description" => "Description",
            "shot" => "Date",
            "aperture" => "Aperture",
            "speed" => "Speed",
            _ if self.list => self.labels[0].1,
            _ => self.labels[0].0,
        }
    }

    /// Label for `n` values in `lang`.
    pub fn label(&self, lang: Lang, n: usize) -> &'static str {
        let (one, many) = self.labels[lang as usize];
        if n > 1 && !many.is_empty() { many } else { one }
    }
}

/// A field's value: text, or a list (lenses, filters).
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(String),
    List(Vec<String>),
}

impl Value {
    /// Number of values (for singular / plural labels).
    pub fn len(&self) -> usize {
        match self {
            Value::Text(_) => 1,
            Value::List(v) => v.len(),
        }
    }

    /// Whether there is no value (an empty list).
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn display(&self) -> String {
        match self {
            Value::Text(s) => s.clone(),
            Value::List(v) => v.join(", "),
        }
    }
}

/// Fields set at one level (the roll, or one frame), in [`FIELDS`] order.
pub type Fields = Vec<(&'static Field, Value)>;

#[derive(Debug, Default)]
pub struct Roll {
    pub lang: Lang,
    pub fields: Fields,
    pub frames: BTreeMap<u32, Fields>,
    /// Where it was read from.
    pub path: Option<PathBuf>,
    /// What reading it noted (a roll file found, a field ignored), for the
    /// report.
    pub notes: Vec<String>,
}

impl std::fmt::Debug for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.key)
    }
}

/// A TOML value as text: strings as they are, numbers and dates written
/// out, arrays joined.
fn text_of(v: &toml::Value) -> Option<String> {
    Some(match v {
        toml::Value::String(s) => s.trim().to_string(),
        toml::Value::Integer(i) => i.to_string(),
        toml::Value::Float(x) => x.to_string(),
        toml::Value::Datetime(d) => d.to_string(),
        toml::Value::Boolean(b) => b.to_string(),
        toml::Value::Array(a) => a.iter().map(text_of).collect::<Option<Vec<_>>>()?.join(" – "),
        toml::Value::Table(_) => return None,
    })
}

fn parse_fields(table: &toml::Table, frame: Option<u32>, where_: &str, notes: &mut Vec<String>) -> Result<Fields> {
    let mut out: Fields = Vec::new();
    for (key, v) in table {
        // `lens` at the roll level means a one-lens roll.
        let key = if frame.is_none() && key == "lens" { "lenses" } else { key.as_str() };
        let Some(field) = FIELDS.iter().find(|f| f.key == key && if frame.is_some() { f.per_frame } else { f.per_roll }) else {
            if frame.is_none() && (key == "lang" || key == "frames") {
                continue;
            }
            notes.push(format!("  note: {where_}: unknown field `{key}`, ignored"));
            continue;
        };
        let value = if field.list {
            // Items are single values, not lists.
            let item = |v: &toml::Value| if matches!(v, toml::Value::Array(_)) { None } else { text_of(v) };
            let items = match v {
                toml::Value::Array(a) => a.iter().map(item).collect::<Option<Vec<_>>>(),
                other => text_of(other).map(|s| vec![s]),
            };
            Value::List(items.with_context(|| format!("{where_}: `{key}` must be text or a list of text"))?)
        } else {
            Value::Text(text_of(v).with_context(|| format!("{where_}: `{key}` must be text, a number or a date"))?)
        };
        out.push((field, value));
    }
    out.sort_by_key(|(f, _)| FIELDS.iter().position(|g| std::ptr::eq(g, *f)));
    Ok(out)
}

impl Roll {
    /// Parse the text of a roll file.
    pub fn parse(text: &str, name: &str) -> Result<Roll> {
        let table: toml::Table = text.parse().map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
        let lang = match table.get("lang").map(|v| v.as_str()) {
            None => Lang::En,
            Some(Some("en")) => Lang::En,
            Some(Some("fr")) => Lang::Fr,
            Some(_) => bail!("{name}: lang must be \"en\" or \"fr\""),
        };
        let mut notes = Vec::new();
        let fields = parse_fields(&table, None, name, &mut notes)?;
        let mut frames = BTreeMap::new();
        if let Some(v) = table.get("frames") {
            let toml::Value::Table(t) = v else { bail!("{name}: `frames` must be tables [frames.N]") };
            for (k, v) in t {
                let n: u32 = k.parse().ok().filter(|&n| n > 0).with_context(|| format!("{name}: [frames.{k}]: N must be a frame number"))?;
                let toml::Value::Table(ft) = v else { bail!("{name}: frames.{k} must be a table [frames.{k}]") };
                frames.insert(n, parse_fields(ft, Some(n), &format!("{name} [frames.{k}]"), &mut notes)?);
            }
        }
        Ok(Roll { lang, fields, frames, path: None, notes })
    }

    /// Read a roll file.
    pub fn load(path: &Path) -> Result<Roll> {
        let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        let mut roll = Roll::parse(&text, &path.display().to_string())?;
        roll.path = Some(path.to_path_buf());
        Ok(roll)
    }

    /// The roll file: `explicit` if given (it must exist), else
    /// `roll.toml` next to `scan` if there is one, else an empty roll.
    pub fn find(explicit: Option<&Path>, scan: &Path) -> Result<Roll> {
        if let Some(p) = explicit {
            return Roll::load(p);
        }
        let next_to = scan.parent().unwrap_or(Path::new(".")).join("roll.toml");
        if next_to.exists() {
            let mut roll = Roll::load(&next_to)?;
            roll.notes.insert(0, format!("Roll information: {}", next_to.display()));
            return Ok(roll);
        }
        Ok(Roll::default())
    }

    /// The roll-level value of `key`.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.fields.iter().find(|(f, _)| f.key == key).map(|(_, v)| v)
    }

    /// What applies to frame `n`, by key: its own fields, else the roll's.
    /// A roll's `lenses` or `filters` count for a frame only when there
    /// is one: with several, which one was used is not known. Keys:
    /// those of [`FIELDS`], `lens` for the lens.
    pub fn resolved(&self, n: u32) -> Vec<(&'static str, Value)> {
        let mut out: Vec<(&'static str, Value)> = Vec::new();
        for (f, v) in &self.fields {
            match (f.key, v) {
                ("lenses", Value::List(l)) if l.len() == 1 => out.push(("lens", Value::Text(l[0].clone()))),
                ("lenses", _) => {}
                ("filters", Value::List(l)) if l.len() > 1 => {}
                _ => out.push((f.key, v.clone())),
            }
        }
        for (f, v) in self.frame(n) {
            match out.iter_mut().find(|(k, _)| *k == f.key) {
                Some(slot) => slot.1 = v.clone(),
                None => out.push((f.key, v.clone())),
            }
        }
        out
    }

    /// What frame `n` sets itself.
    pub fn frame(&self, n: u32) -> &[(&'static Field, Value)] {
        self.frames.get(&n).map(|v| &v[..]).unwrap_or(&[])
    }
}

/// The name of the roll file next to the scans.
pub const FILE_NAME: &str = "roll.toml";

/// A roll file to edit: its text as a document, so that what is not
/// changed (comments, order, layout, numbers and dates) stays as written.
/// Values are edited as text; a list's items are separated by commas.
pub struct RollFile {
    doc: toml_edit::DocumentMut,
}

/// An item's value as text (lists joined by commas).
fn item_text(item: &toml_edit::Item) -> Option<String> {
    fn value_text(v: &toml_edit::Value) -> Option<String> {
        use toml_edit::Value as V;
        Some(match v {
            V::String(s) => s.value().trim().to_string(),
            V::Integer(i) => i.value().to_string(),
            V::Float(x) => x.value().to_string(),
            V::Boolean(b) => b.value().to_string(),
            V::Datetime(d) => d.value().to_string(),
            V::Array(a) => a.iter().map(value_text).collect::<Option<Vec<_>>>()?.join(", "),
            V::InlineTable(_) => return None,
        })
    }
    value_text(item.as_value()?)
}

impl RollFile {
    /// Parse the text of a roll file (it is checked as [`Roll::parse`]
    /// would).
    pub fn parse(text: &str, name: &str) -> Result<RollFile> {
        Roll::parse(text, name)?;
        let doc = text.parse::<toml_edit::DocumentMut>().map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
        Ok(RollFile { doc })
    }

    /// The roll file `path`, empty if there is none.
    pub fn open(path: &Path) -> Result<RollFile> {
        if !path.exists() {
            return Ok(RollFile { doc: toml_edit::DocumentMut::new() });
        }
        let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        RollFile::parse(&text, &path.display().to_string())
    }

    pub fn lang(&self) -> Lang {
        match self.doc.get("lang").and_then(|v| v.as_str()) {
            Some("fr") => Lang::Fr,
            _ => Lang::En,
        }
    }

    /// Whether the file says the language, rather than leave the default.
    pub fn says_lang(&self) -> bool {
        self.doc.contains_key("lang")
    }

    pub fn set_lang(&mut self, lang: Lang) {
        match lang {
            Lang::Fr => self.put(None, "lang", toml_edit::Value::from("fr")),
            // Written too: chosen, not left unsaid.
            Lang::En => self.put(None, "lang", toml_edit::Value::from("en")),
        }
    }

    /// The fields a level can set: the roll's, or a frame's.
    pub fn fields(frame: Option<u32>) -> impl Iterator<Item = &'static Field> {
        FIELDS.iter().filter(move |f| if frame.is_some() { f.per_frame } else { f.per_roll })
    }

    fn table(&self, frame: Option<u32>) -> Option<&dyn toml_edit::TableLike> {
        match frame {
            None => Some(self.doc.as_table()),
            Some(n) => self.doc.get("frames")?.get(n.to_string())?.as_table_like(),
        }
    }

    fn table_mut(&mut self, frame: Option<u32>) -> Option<&mut dyn toml_edit::TableLike> {
        match frame {
            None => Some(self.doc.as_table_mut()),
            Some(n) => {
                let mut implicit = toml_edit::Table::new();
                implicit.set_implicit(true);
                let frames = self.doc.entry("frames").or_insert(toml_edit::Item::Table(implicit)).as_table_like_mut()?;
                let key = n.to_string();
                if frames.get(&key).is_none() {
                    frames.insert(&key, toml_edit::Item::Table(toml_edit::Table::new()));
                }
                frames.get_mut(&key)?.as_table_like_mut()
            }
        }
    }

    /// `key`'s text at a level, empty when it is not set.
    pub fn text(&self, frame: Option<u32>, key: &str) -> String {
        let Some(t) = self.table(frame) else { return String::new() };
        // `lens` at the roll level means a one-lens roll.
        let item = t.get(key).or_else(|| if frame.is_none() && key == "lenses" { t.get("lens") } else { None });
        item.and_then(item_text).unwrap_or_default()
    }

    /// Set `key` at a level from its text; empty text removes it (and a
    /// frame's table once it is empty).
    pub fn set(&mut self, frame: Option<u32>, key: &str, text: &str) {
        let list = FIELDS.iter().any(|f| f.key == key && f.list);
        if frame.is_none() && key == "lenses" {
            self.doc.remove("lens");
        }
        let text = text.trim();
        if text.is_empty() {
            if let Some(t) = self.table_mut(frame) {
                t.remove(key);
            }
            if let Some(n) = frame {
                self.prune(n);
            }
            return;
        }
        let v = if list {
            toml_edit::Value::Array(text.split(',').map(str::trim).filter(|s| !s.is_empty()).collect())
        } else {
            toml_edit::Value::from(text)
        };
        self.put(frame, key, v);
    }

    /// Set a value, keeping the comment that followed the old one.
    fn put(&mut self, frame: Option<u32>, key: &str, mut v: toml_edit::Value) {
        let Some(t) = self.table_mut(frame) else { return };
        match t.get_mut(key).and_then(|i| i.as_value_mut()) {
            Some(old) => {
                *v.decor_mut() = old.decor().clone();
                *old = v;
            }
            None => {
                t.insert(key, toml_edit::Item::Value(v));
            }
        }
    }

    /// Remove frame `n`'s fields (a deleted frame), and `frames` when
    /// empty.
    pub fn remove_frame(&mut self, n: u32) {
        if let Some(frames) = self.doc.get_mut("frames").and_then(|f| f.as_table_like_mut()) {
            frames.remove(&n.to_string());
        }
        self.prune(n);
    }

    /// Remove frame `n`'s table when empty, and `frames` when empty.
    fn prune(&mut self, n: u32) {
        let Some(frames) = self.doc.get_mut("frames").and_then(|f| f.as_table_like_mut()) else { return };
        let key = n.to_string();
        if frames.get(&key).and_then(|t| t.as_table_like()).is_some_and(|t| t.is_empty()) {
            frames.remove(&key);
        }
        if frames.is_empty() {
            self.doc.remove("frames");
        }
    }

    /// The roll as `plenka convert` reads it.
    pub fn roll(&self) -> Result<Roll> {
        Roll::parse(&self.to_string(), FILE_NAME)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        crate::atomic::write_in_roll(path, self.to_string())
    }
}

impl std::fmt::Display for RollFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.doc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = r#"
lang        = "fr"
number      = "2026-014"
description = "Vacances à la maison, été"
shot        = "2026-07-12 / 2026-07-20"
camera      = "Olympus Pen F"
lenses      = ["F.Zuiko 38 mm f/1.8", "G.Zuiko 25 mm f/4"]
filters     = "jaune"
film        = "Ilford HP5+"
ei          = 400
developed   = 2026-08-02
colour      = "typo"

[frames.1]
note    = "Claire, fauteuil"
lens    = "G.Zuiko 25 mm f/4"
filters = []

[frames.12]
note     = "La vache"
aperture = "f/2.8"
location = "Col de l'Escrinet"
"#;

    #[test]
    fn parses_the_roll_and_its_frames() {
        let r = Roll::parse(EXAMPLE, "roll.toml").unwrap();
        assert_eq!(r.lang, Lang::Fr);
        // In print order; unknown `colour` skipped; numbers and dates as text.
        let keys: Vec<&str> = r.fields.iter().map(|(f, _)| f.key).collect();
        assert_eq!(keys, ["number", "description", "shot", "camera", "lenses", "filters", "film", "ei", "developed"]);
        assert_eq!(r.get("ei"), Some(&Value::Text("400".into())));
        assert_eq!(r.get("developed"), Some(&Value::Text("2026-08-02".into())));
        // A single filter is a list of one.
        assert_eq!(r.get("filters"), Some(&Value::List(vec!["jaune".into()])));
        let lenses = r.get("lenses").unwrap();
        assert_eq!(FIELDS.iter().find(|f| f.key == "lenses").unwrap().label(r.lang, lenses.len()), "Objectifs");
        // Frame 1: lens and no filter; frame 12: its own place.
        let f1: Vec<(&str, Value)> = r.frame(1).iter().map(|(f, v)| (f.key, v.clone())).collect();
        assert_eq!(f1[0], ("lens", Value::Text("G.Zuiko 25 mm f/4".into())));
        assert_eq!(f1[1], ("filters", Value::List(vec![])));
        assert_eq!(r.frame(12).iter().map(|(f, _)| f.key).collect::<Vec<_>>(), ["location", "aperture", "note"]);
        assert!(r.frame(5).is_empty());
    }

    #[test]
    fn a_frame_takes_its_own_fields_then_the_roll_s() {
        let r = Roll::parse(EXAMPLE, "roll.toml").unwrap();
        let get = |n: u32, k: &str| r.resolved(n).into_iter().find(|(key, _)| *key == k).map(|(_, v)| v.display());
        // Two lenses on the roll: only frames that say which one have one.
        assert_eq!(get(1, "lens").as_deref(), Some("G.Zuiko 25 mm f/4"));
        assert_eq!(get(5, "lens"), None);
        // One filter on the roll applies, unless the frame says otherwise.
        assert_eq!(get(5, "filters").as_deref(), Some("jaune"));
        assert_eq!(get(1, "filters").as_deref(), Some(""));
        assert_eq!(get(12, "location").as_deref(), Some("Col de l'Escrinet"));
        assert_eq!(get(12, "film").as_deref(), Some("Ilford HP5+"));
        let one = Roll::parse("lenses = [\"50 mm\"]", "r").unwrap();
        assert_eq!(one.resolved(3), vec![("lens", Value::Text("50 mm".into()))]);
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        assert!(Roll::parse("number = ", "r").is_err());
        assert!(Roll::parse("lang = \"de\"", "r").is_err());
        assert!(Roll::parse("[frames.x]\nnote = \"a\"", "r").is_err());
        assert!(Roll::parse("lenses = [[1]]", "r").is_err());
        // Roll-only fields are not per frame (ignored there, with a note).
        assert!(Roll::parse("[frames.2]\nfilm = \"HP5\"", "r").unwrap().frame(2).is_empty());
        assert!(Roll::parse("", "r").unwrap().fields.is_empty());
    }

    #[test]
    fn a_roll_file_is_edited_as_written() {
        let text = "# My roll\nlang = \"fr\"\nfilm = \"HP5+\"   # pushed\nei = 800\ndeveloped = 2026-08-02\nlens = \"38 mm\"\n\n[frames.3]\nnote = \"x\"\n";
        let mut f = RollFile::parse(text, "roll.toml").unwrap();
        assert_eq!((f.lang(), f.text(None, "lenses"), f.text(None, "ei"), f.text(Some(3), "note")), (Lang::Fr, "38 mm".to_string(), "800".to_string(), "x".to_string()));
        f.set(None, "film", "Ilford HP5+");
        f.set(None, "lenses", "38 mm, 25 mm");
        f.set(Some(12), "aperture", "f/2.8");
        f.set(Some(3), "note", "");
        let out = f.to_string();
        // Comments, the order and untouched values stay; the frame that
        // lost its last field goes; a new one is a [frames.N] table.
        assert!(out.starts_with("# My roll\nlang = \"fr\"\nfilm = \"Ilford HP5+\"   # pushed\nei = 800\ndeveloped = 2026-08-02\n"), "{out}");
        assert!(out.contains("lenses = [\"38 mm\", \"25 mm\"]") && !out.contains("lens ="), "{out}");
        assert!(out.contains("[frames.12]\naperture = \"f/2.8\"") && !out.contains("[frames.3]") && !out.contains("[frames]\n"), "{out}");
        let roll = f.roll().unwrap();
        assert_eq!(roll.get("lenses"), Some(&Value::List(vec!["38 mm".into(), "25 mm".into()])));
        assert_eq!(roll.resolved(12).iter().find(|(k, _)| *k == "aperture").map(|(_, v)| v.display()), Some("f/2.8".into()));
        f.set_lang(Lang::En);
        f.set(Some(12), "aperture", "");
        assert!(!f.to_string().contains("frames") && f.to_string().contains("lang = \"en\"") && f.says_lang());
        // A deleted frame's fields go, the others' and the comments stay.
        let mut h = RollFile::parse("# notes\nfilm = \"HP5\"\n\n[frames.2]\nnote = \"a\"\n\n[frames.4]\nnote = \"b\"\n", "r").unwrap();
        h.remove_frame(2);
        assert_eq!(h.to_string(), "# notes\nfilm = \"HP5\"\n\n[frames.4]\nnote = \"b\"\n");
        h.remove_frame(4);
        h.remove_frame(9);
        assert_eq!(h.to_string(), "# notes\nfilm = \"HP5\"\n");
        // A new file.
        let mut g = RollFile::open(Path::new("/nonexistent/roll.toml")).unwrap();
        g.set(None, "camera", "Pen F");
        assert_eq!(g.to_string(), "camera = \"Pen F\"\n");
    }

    /// Values of every TOML kind read as text; a file named, found next to
    /// the scan, or none.
    #[test]
    fn values_of_every_kind_and_where_the_file_is() {
        let r = Roll::parse("lang = \"en\"\nei = 3.5\nnumber = true\ncamera = [\"Pen\", 2]", "r").unwrap();
        assert_eq!(r.lang, Lang::En);
        assert_eq!((r.get("ei").map(Value::display), r.get("number").map(Value::display)), (Some("3.5".into()), Some("true".into())));
        assert_eq!(r.get("camera").map(Value::display), Some("Pen – 2".into()));
        assert!(Roll::parse("note = { a = 1 }", "r").unwrap_err().to_string().contains("must be text"));
        assert!(!Value::Text("x".into()).is_empty() && Value::List(Vec::new()).is_empty());
        assert_eq!(format!("{:?}", FIELDS[0]), FIELDS[0].key);

        let d = crate::testutil::tmp_dir("roll-find");
        let scan = d.join("r-01.tiff");
        assert!(Roll::find(None, &scan).unwrap().fields.is_empty());
        assert!(Roll::find(Some(&d.join("other.toml")), &scan).is_err());
        std::fs::write(d.join("roll.toml"), "camera = \"Pen F\"\n").unwrap();
        let found = Roll::find(None, &scan).unwrap();
        assert!(found.notes[0].starts_with("Roll information: "), "{:?}", found.notes);
        assert_eq!(Roll::find(Some(&d.join("roll.toml")), &scan).unwrap().get("camera").map(Value::display), Some("Pen F".into()));

        // Edited: other kinds shown as text, French set.
        let mut f = RollFile::parse("ei = 3.5\nnumber = true\ndeveloped = 2026-08-02\n", "r").unwrap();
        assert_eq!((f.text(None, "ei"), f.text(None, "number"), f.text(None, "developed")), ("3.5".into(), "true".into(), "2026-08-02".into()));
        f.set_lang(Lang::Fr);
        assert!(f.to_string().contains("lang = \"fr\""));
        f.set(None, "ei", "");
        assert!(!f.to_string().contains("ei ="));
        f.save(&d.join("saved.toml")).unwrap();
        assert!(std::fs::read_to_string(d.join("saved.toml")).unwrap().contains("lang = \"fr\""));
    }
}
