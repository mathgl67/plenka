// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The roll's settings file, `plenka.toml` next to the scans: the
//! conversion settings of the roll, and each frame's differences.
//!
//! Keys are the long names of `plenka convert`'s options, values what the
//! option takes: a number or text, `true` for a switch, a list for an
//! option given several times (`extra`). They go through the same parsers
//! as the command line, so they have its checks and its defaults.
//!
//! ```toml
//! exposure = 0.5
//! local = 0.3
//! rotate = "auto"
//!
//! [frames.7]
//! exposure = 1.2
//! rotate = 180
//! ```
//!
//! From the weakest: the defaults, the file's roll settings, the command
//! line's options (which set the roll's), a frame's own values. A frame
//! sets only what renders it alone ([`PER_FRAME`]); the analysis of the
//! roll and its outputs are the roll's.

use crate::settings::{ConvertArgs, RollFilm};
use anyhow::{bail, Context, Result};
use clap::{Args, FromArgMatches, ValueEnum};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Table};

/// The settings file's name, next to the scans.
pub const FILE_NAME: &str = "plenka.toml";

/// Options that do not go in the file: paths given for one run.
const NOT_IN_FILE: &[&str] = &["contact", "roll", "settings"];

/// The roll's frame format (`--frame-size` of `convert` and of
/// `scan-frames`' detection): not a [`ConvertArgs`] flag, as `scan-frames`
/// takes it with the detection's, but kept in the file for the crop.
pub const FRAME_SIZE: &str = "frame-size";

/// The roll's film, "negative" or "slide": like [`FRAME_SIZE`], given to
/// `scan-frames` with the detection's options.
pub const FILM: &str = "film";

/// The roll's keys that are not [`ConvertArgs`] flags.
const ROLL_ONLY: &[&str] = &[FRAME_SIZE, FILM];

/// A frame's key that is not a [`ConvertArgs`] flag: the lines the interface
/// worked its `perspective` out from ([`plenka_filmscan::perspective::Line`]),
/// kept to be taken up again. The rendering never reads them.
pub const PERSPECTIVE_LINES: &str = "perspective-lines";

/// A frame's key that is not a [`ConvertArgs`] flag: `true`, the frame is
/// rejected, left out of what is written ([`ConvertArgs::reject`]).
pub const REJECT: &str = "reject";

/// A frame's key that is not a [`ConvertArgs`] flag: `true`, the frame does
/// not count in the roll's analysis ([`ConvertArgs::uncounted`]).
pub const UNCOUNTED: &str = "uncounted";

/// A frame's key that is not a [`ConvertArgs`] flag: the analysis its tone and
/// color ([`TONE`]) were set on ([`crate::convert::Reference`]), written by the
/// interface.
pub const REFERENCE: &str = "reference";

/// The [`PER_FRAME`] options that say how light or what color a frame is: set
/// by eye on an analysis, which the frame then keeps ([`REFERENCE`]).
pub const TONE: &[&str] = &[
    "exposure",
    "black-point",
    "white-point",
    "curve",
    "shoulder",
    "preserve-hue",
    "balance",
    "balance-shadows",
    "balance-highlights",
    "contrast",
    "saturation",
    "vibrance",
    "slide-color",
    "local",
    "highlights",
    "shadows",
    "clarity",
    "vignette",
    "zone",
];

/// What slides default to, where negatives have other defaults: a slide
/// has its own contrast and highlight roll-off already, and its colors are
/// the film's once the scanner's are corrected.
const SLIDE_DEFAULTS: &[(&str, &str)] = &[("local", "0"), ("shoulder", "0.85"), ("slide-color", "1"), ("frame-exposure", "0")];

/// The options a frame may set on its own: how it is loaded and rendered.
pub const PER_FRAME: &[&str] = &[
    "exposure",
    "black-point",
    "white-point",
    "curve",
    "shoulder",
    "preserve-hue",
    "balance",
    "balance-shadows",
    "balance-highlights",
    "contrast",
    "saturation",
    "vibrance",
    "slide-color",
    "local",
    "highlights",
    "shadows",
    "clarity",
    "vignette",
    "vignette-size",
    "toning",
    "zone",
    "grain",
    "color-noise",
    "sharpen",
    "sharpen-radius",
    "sharpen-threshold",
    "deblur",
    "crop",
    "picture",
    "ratio",
    "angle",
    "perspective",
    "stretch",
    "deskew",
    "rotate",
    "mirror",
    "ice-width",
    "ice-threshold",
    "dust",
    "dust-size",
    "dust-strength",
    "dust-uniformity",
    "retouch",
    "signature",
    "border",
];

/// Options by long name: `None` for a switch given, else its values (one
/// per occurrence).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layer {
    options: BTreeMap<String, Option<Vec<String>>>,
    /// Settings laid on the roll's table under these options: the presets of
    /// the command line ([`Layer::over_preset`]).
    preset: toml::Table,
}

impl From<BTreeMap<String, Option<Vec<String>>>> for Layer {
    fn from(options: BTreeMap<String, Option<Vec<String>>>) -> Layer {
        Layer { options, preset: toml::Table::new() }
    }
}

/// clap's message `line`, the value it quotes cut short (a mask's strokes
/// may be 20 000 places): the reason follows it.
fn shortened(line: &str) -> String {
    match (line.find('\''), line.rfind("' for '")) {
        (Some(a), Some(b)) if b > a + 1 && line[a + 1..b].chars().count() > 80 => {
            let start: String = line[a + 1..b].chars().take(60).collect();
            format!("{}'{start}…{}", &line[..a], &line[b..])
        }
        _ => line.to_string(),
    }
}

impl Layer {
    /// Whether the option `long` (its long name) is set here.
    pub fn has(&self, long: &str) -> bool {
        self.options.contains_key(long)
    }

    /// The long names of the options set here.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.options.keys().map(String::as_str)
    }

    /// These options over the settings of a preset.
    pub fn over_preset(self, preset: toml::Table) -> Layer {
        Layer { preset, ..self }
    }

    /// Whether a preset lies under these options.
    pub fn has_preset(&self) -> bool {
        !self.preset.is_empty()
    }

    /// The conversion options given on a command line (`matches` of a
    /// command that flattens [`ConvertArgs`]), not their defaults.
    pub fn given(matches: &clap::ArgMatches) -> Layer {
        let mut layer = BTreeMap::new();
        for arg in command().get_arguments() {
            let (id, Some(long)) = (arg.get_id(), arg.get_long()) else { continue };
            if matches.value_source(id.as_str()) != Some(clap::parser::ValueSource::CommandLine) {
                continue;
            }
            let values = arg.get_action().takes_values().then(|| {
                matches.get_raw_occurrences(id.as_str()).into_iter().flatten().flatten().map(|v| v.to_string_lossy().into_owned()).collect()
            });
            layer.insert(long.to_string(), values);
        }
        Layer::from(layer)
    }

    /// A table of the file as options; `frame`: only per-frame options.
    fn of_table(table: &toml::Table, frame: bool, place: &str) -> Result<Layer> {
        let cmd = command();
        let mut layer = BTreeMap::new();
        for (key, value) in table {
            if ROLL_ONLY.contains(&key.as_str()) {
                if frame {
                    bail!("{place}: `{key}` is the roll's, not a frame's");
                }
                continue;
            }
            if key == PERSPECTIVE_LINES {
                if !frame {
                    bail!("{place}: `{key}` is a frame's, not the roll's");
                }
                let text = value.as_str().with_context(|| format!("{place}: `{key}` must be text"))?;
                plenka_filmscan::perspective::parse_lines(text).map_err(|e| anyhow::anyhow!("{place}: `{key}`: {e}"))?;
                continue;
            }
            if key == REFERENCE {
                if !frame {
                    bail!("{place}: `{key}` is a frame's, not the roll's");
                }
                reference_of(value).map_err(|e| anyhow::anyhow!("{place}: `{key}`: {e}"))?;
                continue;
            }
            if key == REJECT || key == UNCOUNTED {
                if !frame {
                    bail!("{place}: `{key}` is a frame's, not the roll's");
                }
                value.as_bool().with_context(|| format!("{place}: `{key}` is a switch: true or false"))?;
                continue;
            }
            let arg = cmd
                .get_arguments()
                .find(|a| a.get_long() == Some(key.as_str()) && !NOT_IN_FILE.contains(&key.as_str()))
                .with_context(|| format!("{place}: `{key}` is not a conversion setting"))?;
            if frame && !PER_FRAME.contains(&key.as_str()) {
                bail!("{place}: `{key}` is the roll's, not a frame's");
            }
            let text = |v: &toml::Value| -> Result<String> {
                Ok(match v {
                    toml::Value::String(s) => s.clone(),
                    toml::Value::Integer(i) => i.to_string(),
                    toml::Value::Float(f) => f.to_string(),
                    toml::Value::Datetime(d) => d.to_string(),
                    _ => bail!("{place}: `{key}` must be a number or text, or a list of them"),
                })
            };
            if !arg.get_action().takes_values() {
                match value {
                    toml::Value::Boolean(true) => {
                        layer.insert(key.clone(), None);
                    }
                    // Off: a frame turns off what the roll turned on.
                    toml::Value::Boolean(false) => {
                        layer.remove(key);
                    }
                    _ => bail!("{place}: `{key}` is a switch: true or false"),
                }
                continue;
            }
            let values = match value {
                toml::Value::Array(items) => items.iter().map(text).collect::<Result<Vec<_>>>()?,
                v => vec![text(v)?],
            };
            layer.insert(key.clone(), Some(values));
        }
        Ok(Layer::from(layer))
    }

    /// `self` with `over`'s options instead of its own.
    fn and(&self, over: &Layer) -> Layer {
        let mut l = self.options.clone();
        l.extend(over.options.iter().map(|(k, v)| (k.clone(), v.clone())));
        Layer::from(l)
    }

    /// Switches a frame's table turns off.
    fn without_switches_off(mut self, table: &toml::Table) -> Layer {
        for (k, v) in table {
            if v.as_bool() == Some(false) {
                self.options.remove(k);
            }
        }
        self
    }

    /// The settings these options make, the others at their defaults.
    fn args(&self, place: &str) -> Result<ConvertArgs> {
        let mut tokens = Vec::new();
        for (long, values) in &self.options {
            match values {
                None => tokens.push(format!("--{long}")),
                Some(vs) => tokens.extend(vs.iter().map(|v| format!("--{long}={v}"))),
            }
        }
        let m = command().try_get_matches_from(tokens).map_err(|e| {
            let text = e.to_string();
            let first = text.lines().next().unwrap_or_default().trim_start_matches("error: ");
            anyhow::anyhow!("{place}: {}", shortened(first))
        })?;
        let args = ConvertArgs::from_arg_matches(&m)?;
        if args.zone.len() > plenka_filmscan::zone::MAX_ZONES {
            bail!("{place}: {} masks (`zone`), at most {}", args.zone.len(), plenka_filmscan::zone::MAX_ZONES);
        }
        if args.retouch.len() > plenka_filmscan::retouch::MAX_STAMPS {
            bail!("{place}: {} strokes (`retouch`), at most {}", args.retouch.len(), plenka_filmscan::retouch::MAX_STAMPS);
        }
        Ok(args)
    }
}

/// The [`REFERENCE`] `v` says.
fn reference_of(v: &toml::Value) -> Result<crate::convert::Reference, String> {
    crate::convert::Reference::parse(v.as_str().ok_or("it must be text")?)
}

/// The conversion options alone, as a command.
fn command() -> clap::Command {
    ConvertArgs::augment_args(clap::Command::new("settings").no_binary_name(true))
}

/// The conversion settings of slides, with the options `given`.
pub fn slides(given: &Layer) -> Result<ConvertArgs> {
    let mut file = SettingsFile::default();
    file.roll.insert(FILM.into(), toml::Value::String("slide".into()));
    Ok(file.resolve(given, "slides")?.roll)
}

impl Default for ConvertArgs {
    /// The command line's defaults.
    fn default() -> Self {
        Layer::default().args("defaults").expect("the defaults parse")
    }
}

/// A settings file: the roll's table and each frame's (`[frames.N]`).
#[derive(Debug, Clone, Default)]
pub struct SettingsFile {
    pub roll: toml::Table,
    pub frames: BTreeMap<u32, toml::Table>,
    /// Where it was read from.
    pub path: Option<PathBuf>,
}

/// Settings resolved for a roll: the roll's, and those of each frame that
/// has its own (by frame number).
#[derive(Clone)]
pub struct Resolved {
    pub roll: ConvertArgs,
    pub frames: BTreeMap<u32, ConvertArgs>,
}

impl SettingsFile {
    /// Parse the text of a settings file, and check every value.
    pub fn parse(text: &str, name: &str) -> Result<SettingsFile> {
        let file = SettingsFile::read(text, name)?;
        file.check(name)?;
        Ok(file)
    }

    /// [`SettingsFile::parse`] without checking the values: for a text that
    /// was, thirty times faster.
    pub fn read(text: &str, name: &str) -> Result<SettingsFile> {
        let mut roll: toml::Table = text.parse().map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
        let mut frames = BTreeMap::new();
        if let Some(v) = roll.remove("frames") {
            let toml::Value::Table(t) = v else { bail!("{name}: `frames` must be tables [frames.N]") };
            for (k, v) in t {
                let n: u32 = k.parse().ok().filter(|&n| n > 0).with_context(|| format!("{name}: [frames.{k}]: N must be a frame number"))?;
                let toml::Value::Table(ft) = v else { bail!("{name}: frames.{k} must be a table [frames.{k}]") };
                frames.insert(n, ft);
            }
        }
        Ok(SettingsFile { roll, frames, path: None })
    }

    /// Whether every value is one its option takes (`name`: for the errors).
    pub fn check(&self, name: &str) -> Result<()> {
        self.resolve(&Layer::default(), name).map(|_| ())
    }

    /// Read a settings file.
    pub fn load(path: &Path) -> Result<SettingsFile> {
        let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        let mut file = SettingsFile::parse(&text, &path.display().to_string())?;
        file.path = Some(path.to_path_buf());
        Ok(file)
    }

    /// The settings file: `explicit` if given (it must exist), else
    /// [`FILE_NAME`] next to `scan` if there is one.
    pub fn find(explicit: Option<&Path>, scan: &Path) -> Result<Option<SettingsFile>> {
        if let Some(p) = explicit {
            return SettingsFile::load(p).map(Some);
        }
        let next_to = scan.parent().unwrap_or(Path::new(".")).join(FILE_NAME);
        next_to.exists().then(|| SettingsFile::load(&next_to)).transpose()
    }

    /// The settings of the roll and of its frames, with `given` (the
    /// command line's options, over its preset) over the file's roll settings.
    pub fn resolve(&self, given: &Layer, name: &str) -> Result<Resolved> {
        let film = match self.roll.get(FILM) {
            None => RollFilm::Negative,
            Some(v) => v.as_str().and_then(|s| RollFilm::from_str(s, true).ok()).with_context(|| format!("{name}: `{FILM}` must be \"negative\" or \"slide\""))?,
        };
        let mut defaults = Layer::default();
        if film == RollFilm::Slide {
            defaults.options.extend(SLIDE_DEFAULTS.iter().map(|(k, v)| (k.to_string(), Some(vec![v.to_string()]))));
        }
        let mut table = self.roll.clone();
        table.extend(given.preset.clone());
        let roll_layer = defaults.and(&Layer::of_table(&table, false, name)?).and(given);
        let frame_size = match self.roll.get(FRAME_SIZE) {
            None => None,
            Some(toml::Value::String(s)) => Some(crate::settings::parse_frame_size(s).map_err(|e| anyhow::anyhow!("{name}: `{FRAME_SIZE}`: {e}"))?),
            Some(_) => bail!("{name}: `{FRAME_SIZE}` must be text: \"135\", \"645\", \"60x70\"…"),
        };
        let mut roll = roll_layer.args(name)?;
        (roll.frame_size, roll.film) = (frame_size, film);
        let mut frames = BTreeMap::new();
        for (&n, t) in &self.frames {
            let place = format!("{name} [frames.{n}]");
            let own = Layer::of_table(t, true, &place)?;
            let mut f = roll_layer.and(&own).without_switches_off(t).args(&place)?;
            (f.frame_size, f.film) = (frame_size, film);
            let on = |key: &str| t.get(key).and_then(toml::Value::as_bool).unwrap_or(false);
            (f.reject, f.uncounted) = (on(REJECT), on(UNCOUNTED));
            f.exposure_of_roll = f.exposure.0.is_some() && !t.contains_key("exposure");
            // Checked with the table's keys.
            f.reference = t.get(REFERENCE).and_then(|v| reference_of(v).ok()).map(std::sync::Arc::new);
            frames.insert(n, f);
        }
        Ok(Resolved { roll, frames })
    }

    /// The file's text.
    pub fn to_toml(&self) -> String {
        let mut t = self.roll.clone();
        if !self.frames.is_empty() {
            let frames: toml::Table = self.frames.iter().map(|(n, f)| (n.to_string(), toml::Value::Table(f.clone()))).collect();
            t.insert("frames".into(), toml::Value::Table(frames));
        }
        t.to_string()
    }

    /// The file's text over `old`, the one there: its comments, its order
    /// and what does not change kept. An `old` that is not TOML is replaced.
    pub fn to_toml_over(&self, old: &str) -> String {
        let text = self.to_toml();
        let (Ok(mut doc), Ok(fresh)) = (old.parse::<DocumentMut>(), text.parse::<DocumentMut>()) else { return text };
        let (Ok(was), Ok(new)) = (old.parse::<toml::Table>(), text.parse::<toml::Table>()) else { return text };
        let heading = heading(&doc);
        merge(doc.as_table_mut(), &was, &new, fresh.as_table());
        if let Some((first, heading)) = heading
            && !doc.contains_key(&first)
        {
            put_heading(&mut doc, &heading);
        }
        let merged = doc.to_string();
        // Comments never cost a setting.
        if merged.parse::<toml::Table>().is_ok_and(|t| t == new) { merged } else { text }
    }

    /// Write the file, over the one there ([`SettingsFile::to_toml_over`]).
    pub fn save(&self, path: &Path) -> Result<()> {
        // One there that cannot be read is not written over.
        let text = match crate::config::read(path)? {
            Some(old) => self.to_toml_over(&old),
            None => self.to_toml(),
        };
        crate::atomic::write_in_roll(path, text)
    }
}

/// `new` (`fresh`, the same as a document) written into `doc`, which holds
/// `was`: only what differs is touched.
fn merge(doc: &mut Table, was: &toml::Table, new: &toml::Table, fresh: &Table) {
    for k in was.keys().filter(|k| !new.contains_key(*k)) {
        doc.remove(k);
    }
    for (k, v) in new {
        let old = was.get(k);
        if old == Some(v) {
            continue;
        }
        match (doc.get_mut(k), old, v, &fresh[k]) {
            (Some(Item::Table(t)), Some(toml::Value::Table(was)), toml::Value::Table(new), Item::Table(fresh)) => merge(t, was, new, fresh),
            // The comment at the end of its line stays.
            (Some(Item::Value(at)), _, _, Item::Value(value)) => {
                let decor = at.decor().clone();
                *at = value.clone();
                *at.decor_mut() = decor;
            }
            (_, _, _, item) => {
                doc.insert(k, placed_last(item));
            }
        }
    }
}

/// A copy of `item` whose tables come after those of the document it goes
/// to, not at their place in the one it is from.
fn placed_last(item: &Item) -> Item {
    let Item::Table(from) = item else { return item.clone() };
    let mut t = Table::new();
    t.set_implicit(from.is_implicit());
    for (k, v) in from {
        t.insert(k, placed_last(v));
    }
    Item::Table(t)
}

/// The first key, and the comments above it that an empty line sets apart:
/// the file's, not the key's.
fn heading(doc: &DocumentMut) -> Option<(String, String)> {
    let (name, item) = doc.iter().next()?;
    let decor = match item {
        Item::Table(t) => t.decor(),
        _ => doc.key(name)?.leaf_decor(),
    };
    let above = decor.prefix()?.as_str()?;
    let end = above.rfind("\n\n")? + 2;
    above[..end].contains('#').then(|| (name.to_string(), above[..end].to_string()))
}

/// Put `heading` at the top of `doc`, whose first key went.
fn put_heading(doc: &mut DocumentMut, heading: &str) {
    let with = |d: &toml_edit::Decor| format!("{heading}{}", d.prefix().and_then(|p| p.as_str()).unwrap_or("").trim_start_matches('\n'));
    if doc.is_empty() {
        return doc.set_trailing(heading);
    }
    match doc.as_table_mut().iter_mut().next() {
        Some((_, Item::Table(t))) if !t.is_implicit() => {
            let text = with(t.decor());
            t.decor_mut().set_prefix(text);
        }
        // `[frames]` is not written: the first of its frames is.
        Some((_, Item::Table(t))) => {
            if let Some((_, Item::Table(t))) = t.iter_mut().next() {
                let text = with(t.decor());
                t.decor_mut().set_prefix(text);
            }
        }
        Some((mut key, _)) => {
            let text = with(key.leaf_decor());
            key.leaf_decor_mut().set_prefix(text);
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{CropArg, Rotate, RotateEntry};

    fn table(text: &str) -> toml::Table {
        text.parse().unwrap()
    }

    /// A file that cannot be read (another encoding, no permission) is left as it is.
    #[test]
    fn a_file_that_does_not_read_is_not_written_over() {
        let d = crate::testutil::tmp_dir("settings-unread");
        let path = d.join(FILE_NAME);
        let old = b"# r\xe9glages\nexposure = 1\n";
        std::fs::write(&path, old).unwrap();
        let file = SettingsFile { roll: table("exposure = 0.5"), ..Default::default() };
        assert!(file.save(&path).unwrap_err().to_string().starts_with("read "));
        assert_eq!(std::fs::read(&path).unwrap(), old);
        std::fs::remove_file(&path).unwrap();
        file.save(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap().trim(), "exposure = 0.5");
    }

    /// Over the file's settings of the roll, under the options given and the
    /// frames' own.
    #[test]
    fn a_preset_lies_between_the_file_and_the_options() {
        let file = SettingsFile::parse("contrast = 0.1\ngrain = 0.4\nsaturation = 0.3\ndust = true\n[frames.2]\ncontrast = 0.9\n", "t").unwrap();
        let options = BTreeMap::from([("saturation".to_string(), Some(vec!["0.7".to_string()]))]);
        let given = Layer::from(options).over_preset(table("contrast = 0.5\nsaturation = 0.5\ndust = false"));
        let r = file.resolve(&given, "t").unwrap();
        assert_eq!((r.roll.contrast, r.roll.saturation, r.roll.grain, r.roll.dust), (0.5, 0.7, 0.4, false));
        assert_eq!((r.frames[&2].contrast, r.frames[&2].saturation, r.frames[&2].dust), (0.9, 0.7, false));
        // Slides have their own defaults, under the preset too.
        let slide = SettingsFile { roll: table("film = \"slide\""), ..Default::default() };
        let r = slide.resolve(&Layer::default().over_preset(table("local = 0.2")), "t").unwrap();
        assert_eq!((r.roll.local, r.roll.shoulder), (0.2, 0.85));
    }

    const EXAMPLE: &str = r#"
exposure = 0.5
local = 0.3
rotate = "auto"
dust = true
extra = ["jpeg:2048", "jpeg:800"]

[frames.7]
exposure = 1.2
rotate = 180
dust = false
"#;

    /// The perspective's lines are a frame's, checked, and change nothing
    /// in what the frame is rendered with.
    #[test]
    fn the_perspective_s_lines_are_kept() {
        let text = "[frames.7]\nperspective-lines = \"1,2,3,4;5,6,7,8\"\n";
        let f = SettingsFile::parse(text, "test").unwrap();
        assert!(f.frames[&7].contains_key(PERSPECTIVE_LINES));
        for wrong in ["perspective-lines = \"1,2,3,4\"\n", "[frames.7]\nperspective-lines = \"1,2\"\n", "[frames.7]\nperspective-lines = 3\n"] {
            assert!(SettingsFile::parse(wrong, "test").is_err(), "{wrong}");
        }
    }

    /// A rejected frame: a frame's switch alone.
    #[test]
    fn a_frame_is_rejected() {
        let f = SettingsFile::parse("[frames.7]\nreject = true\n[frames.8]\nreject = false\n", "test").unwrap();
        let res = f.resolve(&Layer::default(), "test").unwrap();
        assert!(res.frames[&7].reject && !res.frames[&8].reject && !res.roll.reject);
        for wrong in ["reject = true\n", "[frames.7]\nreject = \"yes\"\n"] {
            assert!(SettingsFile::parse(wrong, "test").is_err(), "{wrong}");
        }
    }

    /// The analysis a frame keeps, and whether it counts: a frame's alone.
    #[test]
    fn a_frame_keeps_its_analysis() {
        let kept = "key=1 base=0.5 black=0 white=1 contrast=0.6 exposure=1";
        let f = SettingsFile::parse(&format!("[frames.7]\nexposure = 1\nreference = \"{kept}\"\n[frames.8]\nuncounted = true\n"), "test").unwrap();
        let res = f.resolve(&Layer::default(), "test").unwrap();
        assert_eq!(res.frames[&7].reference.as_ref().unwrap().text(), kept.replace("key=1", "key=00000001"));
        assert!(res.frames[&8].uncounted && res.frames[&8].reference.is_none() && res.roll.reference.is_none());
        for wrong in ["uncounted = true\n", &format!("reference = \"{kept}\"\n"), "[frames.7]\nreference = 3\n", "[frames.7]\nreference = \"key=1\"\n"] {
            assert!(SettingsFile::parse(wrong, "test").is_err(), "{wrong}");
        }
    }

    /// Each option of a frame is its tone and color's, or not: a new one has
    /// to be put in one list or the other.
    #[test]
    fn what_a_frame_keeps_its_analysis_for() {
        const OTHERS: &[&str] = &[
            "vignette-size", // nothing without `vignette`
            "grain", "color-noise", "sharpen", "sharpen-radius", "sharpen-threshold", "deblur", // its detail
            "crop", "picture", "ratio", "angle", "perspective", "stretch", "deskew", "rotate", "mirror", // where it is
            "ice-width", "ice-threshold", "dust", "dust-size", "dust-strength", "dust-uniformity", "retouch", // its defects
            "signature", "border", "toning", // over the finished positive
        ];
        for k in PER_FRAME {
            assert!(TONE.contains(k) != OTHERS.contains(k), "{k}: in TONE or in OTHERS");
        }
        assert!(TONE.iter().chain(OTHERS).all(|k| PER_FRAME.contains(k)));
    }

    /// A file edited by hand keeps its comments and its order when saved:
    /// only what changed is written.
    #[test]
    fn comments_are_kept() {
        let old = "\
# Portra 400, summer 2026

# denser than usual
rotate = \"auto\"
exposure = 0.50 # by eye
dust = true

# against the light
[frames.7]
rotate = 180
exposure = 1.2   # the sky
";
        let mut f = SettingsFile::parse(old, FILE_NAME).unwrap();
        assert_eq!(f.to_toml_over(old), old);
        // A value changed, one added, one gone, a frame's, a new frame.
        f.roll.insert("exposure".into(), 0.75.into());
        f.roll.insert("grain".into(), 0.3.into());
        f.roll.remove("dust");
        f.frames.get_mut(&7).unwrap().insert("exposure".into(), 1.0.into());
        f.frames.insert(3, toml::Table::from_iter([("rotate".to_string(), 90.into())]));
        let new = f.to_toml_over(old);
        assert_eq!(new, old.replace("0.50 #", "0.75 #").replace("dust = true", "grain = 0.3").replace("1.2 ", "1.0 ") + "\n[frames.3]\nrotate = 90\n");
        assert_eq!(SettingsFile::parse(&new, FILE_NAME).unwrap().to_toml(), f.to_toml());
        // The first key gone: the file's heading stays, the key's comment
        // goes with it.
        f.roll.remove("rotate");
        assert!(f.to_toml_over(old).starts_with("# Portra 400, summer 2026\n\nexposure = 0.75 # by eye\n"), "{}", f.to_toml_over(old));
        f.roll.clear();
        assert!(f.to_toml_over(old).starts_with("# Portra 400, summer 2026\n\n"), "{}", f.to_toml_over(old));
        f.frames.clear();
        assert_eq!(f.to_toml_over(old), "# Portra 400, summer 2026\n\n");
        // Frames written another way, and a file that is not TOML.
        for old in ["frames = { 7 = { rotate = 90 } } # one line\n", "frames.7.rotate = 90\n", "not = [toml"] {
            let mut f = SettingsFile::default();
            f.frames.insert(7, toml::Table::from_iter([("rotate".to_string(), 180.into())]));
            f.roll.insert("grain".into(), 0.3.into());
            assert_eq!(SettingsFile::parse(&f.to_toml_over(old), FILE_NAME).unwrap().to_toml(), f.to_toml(), "{old}");
        }
        // On the disk.
        let d = crate::testutil::tmp_dir("settings-comments");
        let path = d.join(FILE_NAME);
        std::fs::write(&path, old).unwrap();
        let f = SettingsFile::parse(old, FILE_NAME).unwrap();
        f.save(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), old);
    }

    fn given(flags: &[&str]) -> Layer {
        let cmd = command();
        Layer::given(&cmd.try_get_matches_from(flags).unwrap())
    }

    #[test]
    fn defaults_are_the_command_line_s() {
        let d = ConvertArgs::default();
        assert_eq!((d.local, d.crop, d.exposure.0, d.output_depth), (0.5, CropArg::Auto, None, 16));
    }

    #[test]
    fn the_roll_then_the_command_line_then_a_frame() {
        let f = SettingsFile::parse(EXAMPLE, "plenka.toml").unwrap();
        let r = f.resolve(&given(&["--local", "0.7", "--contrast=-0.2"]), "plenka.toml").unwrap();
        // The file's roll settings, the command line's over them.
        assert_eq!((r.roll.exposure.0, r.roll.local, r.roll.contrast, r.roll.dust), (Some(0.5), 0.7, -0.2, true));
        assert_eq!(r.roll.extra.len(), 2);
        assert!(matches!(r.roll.rotate[..], [RotateEntry::At(Rotate::Auto)]));
        // Frame 7: its own, the roll's for the rest.
        let f7 = &r.frames[&7];
        assert_eq!((f7.exposure.0, f7.local, f7.contrast, f7.dust), (Some(1.2), 0.7, -0.2, false));
        assert!(!f7.exposure_of_roll);
        assert!(matches!(f7.rotate[..], [RotateEntry::At(Rotate::Angle(180))]));
        assert_eq!(r.frames.len(), 1);
        // Without a file, the command line's options alone.
        let r = SettingsFile::default().resolve(&given(&["--grain", "0.4"]), "-").unwrap();
        assert_eq!((r.roll.grain, r.roll.local), (0.4, 0.5));
    }

    #[test]
    fn what_it_refuses() {
        let err = |text: &str| SettingsFile::parse(text, "f").unwrap_err().to_string();
        assert!(err("expsure = 1").contains("`expsure` is not a conversion setting"));
        assert!(err("contact = \"a.pdf\"").contains("not a conversion setting"));
        assert!(err("[frames.2]\nfilm-gamma = 0.7").contains("`film-gamma` is the roll's"));
        assert!(err("local = 3").starts_with("f: invalid value '3' for '--local"), "{}", err("local = 3"));
        assert!(err("dust = 1").contains("switch"));
        assert!(err("[frames.x]\nlocal = 0.1").contains("frame number"));
        assert!(err("[frames.2]\nframe-size = \"135\"").contains("`frame-size` is the roll's"));
        assert!(err("frame-size = \"7x\"").contains("`frame-size`"));
        assert!(err("frame-size = 135").contains("`frame-size` must be text"));
        assert!(err("local = 1979-05-27").contains("invalid value '1979-05-27' for '--local"));
    }

    /// A frame's masks replace the roll's; an empty list leaves none.
    #[test]
    fn a_frame_has_its_own_masks() {
        let text = "zone = \"gradient:0,0,0,5;exposure=-1\"\n[frames.2]\nzone = [\"circle:5,5,2,2;exposure=1\", \"brush;paint=1,0.5,1:1,1 2,2;clarity=-0.5\"]\n[frames.3]\nzone = []\n[frames.4]\ncontrast = 0.1";
        let f = SettingsFile::parse(text, "f").unwrap();
        let of = |r: &Resolved, n: u32| r.frames[&n].zone.iter().map(|z| z.text()).collect::<Vec<_>>();
        let r = f.resolve(&given(&[]), "f").unwrap();
        assert_eq!(of(&r, 2), ["circle:5,5,2,2;exposure=1", "brush;clarity=-0.5;paint=1,0.5,1:1,1 2,2"]);
        assert!(of(&r, 3).is_empty());
        assert_eq!(of(&r, 4), ["gradient:0,0,0,5;exposure=-1"]);
        // The command line's instead of the roll's, not of a frame's.
        let r = f.resolve(&given(&["--zone", "brush;invert;exposure=0.5", "--zone", "circle:1,1,1,1"]), "f").unwrap();
        assert_eq!((r.roll.zone.len(), of(&r, 2).len(), of(&r, 3).len(), of(&r, 4).len()), (2, 2, 0, 2));
        // Written back as it was.
        assert_eq!(SettingsFile::parse(&f.to_toml(), "f").unwrap().to_toml(), f.to_toml());
        for bad in ["zone = \"circle:1,1\"", "zone = [1]", "zone = true"] {
            assert!(SettingsFile::parse(bad, "f").is_err(), "{bad}");
        }
        // A long one is refused in few words, its reason among them.
        let long = format!("zone = \"brush;exposure=9;paint=1,0,1:{}\"", "1,1 ".repeat(5000));
        let e = SettingsFile::parse(&long, "f").err().unwrap().to_string();
        assert!(e.len() < 300 && e.contains("exposure: expected a number"), "{e}");
        let many = format!("[frames.1]\nzone = [{}]", "\"brush\",".repeat(plenka_filmscan::zone::MAX_ZONES + 1));
        assert!(SettingsFile::parse(&many, "f").err().unwrap().to_string().contains("masks"));
    }

    #[test]
    fn a_frame_has_its_own_strokes() {
        let text = "[frames.2]\nretouch = [\"heal:0.4:12.3,8.1;from=1.2,0\", \"clone:1:3,4 5,6;from=0,2;feather=0.5\"]";
        let f = SettingsFile::parse(text, "f").unwrap();
        let r = f.resolve(&given(&[]), "f").unwrap();
        assert_eq!((r.roll.retouch.len(), r.frames[&2].retouch.len()), (0, 2));
        assert_eq!(SettingsFile::parse(&f.to_toml(), "f").unwrap().to_toml(), f.to_toml());
        for bad in ["retouch = \"heal:1\"", "retouch = [1]", "retouch = \"clone:1:1,1\""] {
            assert!(SettingsFile::parse(bad, "f").is_err(), "{bad}");
        }
        let many = format!("retouch = [{}]", "\"heal:1:1,1\",".repeat(plenka_filmscan::retouch::MAX_STAMPS + 1));
        assert!(SettingsFile::parse(&many, "f").err().unwrap().to_string().contains("strokes"));
    }

    #[test]
    fn a_frame_has_its_own_vignette() {
        let f = SettingsFile::parse("vignette = -0.5\nvignette-size = 0.3\n[frames.4]\nvignette = 0\n[frames.5]\nvignette-size = 0.6", "f").unwrap();
        let r = f.resolve(&given(&[]), "f").unwrap();
        let of = |a: &ConvertArgs| (a.vignette, a.vignette_size);
        assert_eq!((of(&r.roll), of(&r.frames[&4]), of(&r.frames[&5])), ((-0.5, 0.3), (0.0, 0.3), (-0.5, 0.6)));
        assert_eq!(of(&ConvertArgs::default()), (0.0, 0.2));
        assert!(SettingsFile::parse("vignette = 4", "f").is_err());
    }

    #[test]
    fn the_frame_size_is_the_roll_s() {
        let f = SettingsFile::parse("frame-size = \"645\"\n[frames.2]\nlocal = 0.1", "f").unwrap();
        let r = f.resolve(&Layer::default(), "f").unwrap();
        let size = r.roll.frame_size.expect("a frame size");
        assert_eq!((size.along_mm, size.across_mm), (41.5, 56.0));
        assert_eq!(r.frames[&2].frame_size.map(|s| s.along_mm), Some(41.5));
    }

    #[test]
    fn a_frame_has_its_own_ratio_or_none() {
        use crate::settings::Ratio;
        let f = SettingsFile::parse("ratio = \"3:2\"\n[frames.2]\nratio = \"6x6\"\n[frames.3]\nratio = \"free\"\n[frames.4]\nlocal = 0.1", "f").unwrap();
        let r = f.resolve(&Layer::default(), "f").unwrap();
        assert_eq!(r.roll.ratio.value(), Some(1.5));
        assert_eq!(r.frames[&2].ratio.value(), Some(1.0));
        assert_eq!(r.frames[&3].ratio, Ratio::Free);
        assert_eq!(r.frames[&4].ratio.value(), Some(1.5));
        assert_eq!(SettingsFile::parse("", "f").unwrap().resolve(&Layer::default(), "f").unwrap().roll.ratio, Ratio::Free);
    }

    #[test]
    fn slides_have_their_own_defaults() {
        let of = |text: &str, flags: &[&str]| SettingsFile::parse(text, "f").unwrap().resolve(&given(flags), "f").unwrap();
        let r = of("film = \"slide\"\n[frames.2]\nexposure = 1", &[]);
        assert_eq!((r.roll.film, r.roll.local, r.roll.shoulder), (RollFilm::Slide, 0.0, 0.85));
        assert_eq!((r.roll.slide_color, r.frames[&2].slide_color, of("", &[]).roll.slide_color), (1.0, 1.0, 0.0));
        assert_eq!(of("film = \"slide\"\nslide-color = 0", &[]).roll.slide_color, 0.0);
        assert_eq!((r.frames[&2].film, r.frames[&2].local), (RollFilm::Slide, 0.0));
        // The file's and the command line's values over them.
        assert_eq!(of("film = \"slide\"\nlocal = 0.3", &["--shoulder", "0.5"]).roll.local, 0.3);
        assert_eq!(of("film = \"slide\"\nlocal = 0.3", &["--shoulder", "0.5"]).roll.shoulder, 0.5);
        assert_eq!(of("film = \"negative\"", &[]).roll.local, 0.5);
        let err = |text: &str| SettingsFile::parse(text, "f").unwrap_err().to_string();
        assert!(err("film = \"velvia\"").contains("\"slide\""));
        assert!(err("[frames.2]\nfilm = \"slide\"").contains("`film` is the roll's"));
    }

    #[test]
    fn written_and_read_back() {
        let f = SettingsFile::parse(EXAMPLE, "a").unwrap();
        let g = SettingsFile::parse(&f.to_toml(), "b").unwrap();
        assert_eq!((g.roll, g.frames), (f.roll, f.frames));
    }

    /// As `plenka import --film slide` takes them: its options over the slides' defaults.
    #[test]
    fn slides_without_a_file() {
        let a = slides(&given(&["--local", "0.3"])).unwrap();
        assert_eq!((a.film, a.slide_color, a.shoulder, a.local), (RollFilm::Slide, 1.0, 0.85, 0.3));
    }

    /// A file asked for must be there; the one beside the scan need not.
    #[test]
    fn the_file_asked_for_or_the_scan_s() {
        let d = crate::testutil::tmp_dir("settings-find");
        let scan = d.join("01.tiff");
        assert!(SettingsFile::find(None, &scan).unwrap().is_none());
        std::fs::write(d.join(FILE_NAME), "exposure = 1.0\n").unwrap();
        assert_eq!(SettingsFile::find(None, &scan).unwrap().unwrap().roll, table("exposure = 1.0"));
        let other = d.join("other.toml");
        assert!(SettingsFile::find(Some(&other), &scan).is_err());
        std::fs::write(&other, "local = 0.1\n").unwrap();
        assert_eq!(SettingsFile::find(Some(&other), &scan).unwrap().unwrap().roll, table("local = 0.1"));
    }

    /// The heading stays at the top though the key under it goes, whatever comes next.
    #[test]
    fn the_heading_outlives_its_key() {
        for (left, rest) in [("[frames.2]\nlocal = 0.1", "[frames.2]\nlocal = 0.1"), ("local = 0.1", "local = 0.1"), ("", "")] {
            let d = crate::testutil::tmp_dir("settings-heading");
            let path = d.join(FILE_NAME);
            std::fs::write(&path, format!("# Portra, summer\n\n# by eye\nexposure = 1.0\n{left}\n")).unwrap();
            let mut file = SettingsFile::load(&path).unwrap();
            file.roll.remove("exposure");
            file.save(&path).unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.starts_with("# Portra, summer\n") && text.trim_end().ends_with(rest), "{text}");
            assert!(!text.contains("exposure"), "{text}");
        }
    }
}
