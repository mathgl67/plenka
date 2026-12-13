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

/// The frame number of a scan: the digits at the end of its file name
/// (`roll1-07.tiff` is 7), else `index + 1`.
pub fn frame_number(path: &Path, index: usize) -> u32 {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let digits: String = stem.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse().ok().filter(|&n| n > 0).unwrap_or(index as u32 + 1)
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
    fn frame_numbers_come_from_file_names() {
        assert_eq!(frame_number(Path::new("dir/roll1-07.tiff"), 0), 7);
        assert_eq!(frame_number(Path::new("portra160-18.tiff"), 0), 18);
        assert_eq!(frame_number(Path::new("scan.tiff"), 4), 5);
        assert_eq!(frame_number(Path::new("x-00.tiff"), 2), 3);
    }
}
