// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Signatures: a text or a picture laid over the exported positives, set
//! once by the user in `signatures.toml` of their configuration folder. A
//! roll names its own (`signature` in plenka.toml, `--signature`), a frame
//! another one, or `none`; the export recipes that sign lay it over
//! ([`crate::recipes::Recipe::signature`]).
//!
//! Every length is a percentage of the picture's short edge, so that a
//! signature looks the same at every size. The options follow LightCraft's
//! export watermark (MIT/Apache-2.0); the text is set in Inter (SIL Open
//! Font License, `assets/fonts/OFL-Inter.txt`) or a font of the user's.

use crate::recipes::{Recipe, Signed};
use crate::roll::{Roll, FIELDS};
use crate::settings::ConvertArgs;
use ab_glyph::{Font, FontRef, FontVec, ScaleFont};
use anyhow::{bail, Context, Result};
use plenka_filmscan::border::{Border, Layout};
use plenka_filmscan::color::Space;
use plenka_filmscan::overlay::{Mark, Place, Stamp};
use std::path::{Path, PathBuf};

/// The file of the signatures in the configuration folder.
pub const FILE_NAME: &str = "signatures.toml";

/// The name that stands for no signature.
pub const NONE: &str = "none";

/// The font plenka comes with.
static INTER: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");

/// Most pixels of a signature's picture.
const MAX_PIXELS: u64 = 1 << 26;

/// Most characters of a text drawn.
const MAX_CHARS: usize = 1000;

/// The nine places: name, across, down.
pub const ANCHORS: [(&str, (i8, i8)); 9] = [
    ("top-left", (-1, -1)),
    ("top", (0, -1)),
    ("top-right", (1, -1)),
    ("left", (-1, 0)),
    ("center", (0, 0)),
    ("right", (1, 0)),
    ("bottom-left", (-1, 1)),
    ("bottom", (0, 1)),
    ("bottom-right", (1, 1)),
];

/// The color a signature is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// White, or dark where the picture is light under it.
    Auto,
    /// The picture's own colors (a text: automatic).
    Own,
    /// This one, sRGB.
    Rgb([u8; 3]),
}

impl Ink {
    /// As signatures.toml writes it.
    pub fn text(self) -> String {
        match self {
            Ink::Auto => "auto".into(),
            Ink::Own => "own".into(),
            Ink::Rgb([r, g, b]) => format!("#{r:02x}{g:02x}{b:02x}"),
        }
    }

    pub fn parse(s: &str) -> std::result::Result<Ink, String> {
        let hex = |s: &str| {
            let n = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
            let n = u32::from_str_radix(n, 16).ok()?;
            Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
        };
        match s.trim() {
            "auto" => Ok(Ink::Auto),
            "own" => Ok(Ink::Own),
            other => hex(other).map(Ink::Rgb).ok_or_else(|| format!("{other:?}: a color is auto, own (the picture's) or #rrggbb")),
        }
    }
}

/// One signature.
#[derive(Clone, Debug, PartialEq)]
pub struct Signature {
    /// Its name, as recipes give it.
    pub name: String,
    /// Its text, lines and fields ([`expand`]); unused with a picture.
    pub text: String,
    /// A PNG drawn instead of the text.
    pub image: Option<PathBuf>,
    /// A .ttf or .otf file; none: Inter.
    pub font: Option<PathBuf>,
    /// Of [`ANCHORS`]: across and down, -1 to 1.
    pub anchor: (i8, i8),
    /// The height of a line, or of the picture: % of the short edge.
    pub size: f32,
    /// From the side edges, from the top or bottom one: % of the short edge.
    pub margin: (f32, f32),
    /// Degrees, clockwise.
    pub angle: f32,
    /// %.
    pub opacity: f32,
    pub color: Ink,
    pub shadow: bool,
    /// Repeated over the whole picture.
    pub tile: bool,
    /// Between the repeated marks: % of the short edge.
    pub gap: f32,
    /// In the border, under the picture or over it (by the anchor), where
    /// the output has one wide enough; else over the picture.
    pub in_border: bool,
}

/// What `place` says in signatures.toml.
const PLACES: [&str; 2] = ["photo", "border"];

/// The ranges of a signature's numbers.
pub const SIZE: std::ops::RangeInclusive<f32> = 0.5..=100.0;
pub const MARGIN: std::ops::RangeInclusive<f32> = 0.0..=40.0;
pub const ANGLE: std::ops::RangeInclusive<f32> = -180.0..=180.0;
pub const OPACITY: std::ops::RangeInclusive<f32> = 0.0..=100.0;
pub const GAP: std::ops::RangeInclusive<f32> = 0.0..=100.0;

impl Signature {
    /// A signature named `name`: the author, in the bottom right corner.
    pub fn new(name: &str) -> Signature {
        Signature {
            name: name.into(),
            text: "© {author}".into(),
            image: None,
            font: None,
            anchor: (1, 1),
            size: 3.5,
            margin: (2.5, 2.5),
            angle: 0.0,
            opacity: 70.0,
            color: Ink::Auto,
            shadow: true,
            tile: false,
            gap: 15.0,
            in_border: false,
        }
    }

    /// What does not do.
    pub fn check(&self) -> Result<()> {
        let name = &self.name;
        if name.trim().is_empty() {
            bail!("a signature needs a name");
        }
        if name == NONE {
            bail!("{NONE:?} stands for no signature: give this one another name");
        }
        if self.image.as_ref().is_some_and(|p| p.as_os_str().is_empty()) {
            bail!("{name}: choose its picture, a PNG");
        }
        if self.image.is_none() {
            check_text(&self.text).map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
        }
        for (what, v, range) in [("size", self.size, SIZE), ("margin", self.margin.0, MARGIN), ("margin", self.margin.1, MARGIN), ("angle", self.angle, ANGLE), ("opacity", self.opacity, OPACITY), ("gap", self.gap, GAP)] {
            if !range.contains(&v) {
                bail!("{name}: {what} is {} to {}, not {v}", range.start(), range.end());
            }
        }
        Ok(())
    }
}

/// The fields of a text: roll.toml's, the frame's number, the year.
pub fn field_names() -> Vec<&'static str> {
    let mut names: Vec<&str> = FIELDS.iter().map(|f| f.key).filter(|k| *k != "lenses").collect();
    names.extend(["frame", "roll", "year"]);
    names
}

/// A line's pieces: the literals around its fields, one more than those.
fn pieces(line: &str) -> std::result::Result<(Vec<&str>, Vec<&str>), String> {
    let (mut literals, mut fields) = (Vec::new(), Vec::new());
    let mut rest = line;
    while let Some(open) = rest.find(['{', '}']) {
        if rest[open..].starts_with('}') {
            return Err(format!("{line}: a }} without its {{"));
        }
        let close = rest[open..].find('}').ok_or_else(|| format!("{line}: a {{ without its }}"))? + open;
        literals.push(&rest[..open]);
        fields.push(&rest[open + 1..close]);
        rest = &rest[close + 1..];
    }
    literals.push(rest);
    Ok((literals, fields))
}

/// Whether a signature's text will do: some text, its fields known.
pub fn check_text(text: &str) -> std::result::Result<(), String> {
    if text.trim().is_empty() {
        return Err("a signature needs a text, or a picture".into());
    }
    let known = field_names();
    for line in text.lines() {
        if let Some(f) = pieces(line)?.1.iter().find(|f| !known.contains(f)) {
            return Err(format!("{{{f}}}: not a field of a signature (those are {})", known.iter().map(|f| format!("{{{f}}}")).collect::<Vec<_>>().join(", ")));
        }
    }
    Ok(())
}

/// `text` with its fields replaced by what `value` gives. A field without
/// a value goes with what separates it from the one before (from the next
/// one, for the first); a line whose fields are all without a value goes
/// altogether.
pub fn expand(text: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let mut lines = Vec::new();
    for line in text.lines() {
        let (literals, fields) = pieces(line).unwrap_or_default();
        // A text alone (or one still being typed): as it is.
        if fields.is_empty() {
            lines.push(line.to_string());
            continue;
        }
        let values: Vec<Option<String>> = fields.iter().map(|f| value(f).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())).collect();
        if values.iter().all(Option::is_none) {
            continue;
        }
        let mut out = literals[0].to_string();
        let mut some = false;
        for (i, v) in values.iter().enumerate() {
            let Some(v) = v else { continue };
            if some {
                out.push_str(literals[i]);
            }
            out.push_str(v);
            some = true;
        }
        out.push_str(literals[literals.len() - 1]);
        lines.push(out.trim_end().to_string());
    }
    lines.join("\n").trim_end().to_string()
}

/// What the fields stand for, for frame `number` of the roll in the folder
/// named `folder`.
pub fn values(roll: &Roll, number: u32, folder: &str) -> impl Fn(&str) -> Option<String> + use<> {
    let fields = roll.resolved(number);
    let folder = folder.to_string();
    move |key| {
        let get = |key: &str| fields.iter().find(|(k, _)| *k == key).map(|(_, v)| v.display());
        match key {
            "frame" => Some(format!("{number:02}")),
            "roll" => Some(folder.clone()),
            "number" => get("number").or_else(|| Some(folder.clone())),
            "year" => ["shot", "developed"].iter().find_map(|k| year(&get(k)?)),
            _ => get(key),
        }
    }
}

/// The first year written in a date or a text: four digits alone, 18xx to
/// 20xx.
fn year(text: &str) -> Option<String> {
    text.split(|c: char| !c.is_ascii_digit()).find(|n| n.len() == 4 && ["18", "19", "20"].contains(&&n[..2])).map(str::to_string)
}

/// The user's signatures, in their order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Signatures {
    pub list: Vec<Signature>,
    /// The file's folder: a picture or a font given without a folder is
    /// there.
    pub dir: PathBuf,
}

impl Signatures {
    pub fn get(&self, name: &str) -> Option<&Signature> {
        self.list.iter().find(|s| s.name == name)
    }

    pub fn names(&self) -> Vec<String> {
        self.list.iter().map(|s| s.name.clone()).collect()
    }

    /// The signature `name`, its files' places whole; none for [`NONE`];
    /// an unknown name is refused.
    pub fn chosen(&self, name: &str) -> Result<Option<Signature>> {
        if name == NONE {
            return Ok(None);
        }
        let s = self.get(name).with_context(|| match self.list.is_empty() {
            true => format!("no signature named {name:?} ({FILE_NAME} has none)"),
            false => format!("no signature named {name:?} (those are: {})", self.names().join(", ")),
        })?;
        Ok(Some(self.placed(s)))
    }

    /// What signs the positives of `recipe` for a frame whose settings are
    /// `a`: nothing if the recipe does not sign, else the signature the
    /// settings name, or the one an old recipe names itself.
    pub fn of_recipe(&self, recipe: &Recipe, a: &ConvertArgs) -> Result<Option<Signature>> {
        let own = match &recipe.signature {
            Signed::No => return Ok(None),
            Signed::Roll => None,
            Signed::Named(s) => Some(s),
        };
        let Some(s) = a.signature.as_ref().or(own) else { return Ok(None) };
        self.chosen(s).with_context(|| format!("recipe {}", recipe.name))
    }

    /// `s` with its files' places whole.
    pub fn placed(&self, s: &Signature) -> Signature {
        let whole = |p: &Option<PathBuf>| p.as_ref().map(|p| self.dir.join(p));
        Signature { image: whole(&s.image), font: whole(&s.font), ..s.clone() }
    }

    /// The signatures of a signatures.toml (`place`: its name, for the
    /// errors).
    pub fn parse(text: &str, place: &str) -> Result<Signatures> {
        let doc: toml_edit::DocumentMut = text.parse().with_context(|| format!("{place}: not TOML"))?;
        let mut list = Vec::new();
        for (key, item) in doc.iter() {
            let table = item.as_table_like().with_context(|| format!("{place}: {key} is a signature, a table: [{key}]"))?;
            let mut s = Signature::new(key);
            // A picture: its own colors and a larger size unless told.
            if table.contains_key("image") {
                (s.text, s.color, s.size) = (String::new(), Ink::Own, 10.0);
            }
            for (field, v) in table.iter() {
                let at = || format!("{place}: [{key}] {field}");
                let text = || v.as_str().map(str::to_string).with_context(|| format!("{} is a text", at()));
                let float = |v: &toml_edit::Value| v.as_float().or(v.as_integer().map(|i| i as f64)).map(|f| f as f32);
                let number = || v.as_value().and_then(float).with_context(|| format!("{} is a number", at()));
                let switch = || v.as_bool().with_context(|| format!("{} is true or false", at()));
                match field {
                    "text" => s.text = text()?,
                    "image" => s.image = Some(text()?.into()),
                    "font" => s.font = Some(text()?.into()),
                    "anchor" => {
                        let name = text()?;
                        s.anchor = ANCHORS.iter().find(|a| a.0 == name).with_context(|| format!("{} is one of {}", at(), ANCHORS.map(|a| a.0).join(", ")))?.1;
                    }
                    "size" => s.size = number()?,
                    "margin" => {
                        let both = v.as_array().and_then(|a| Some((float(a.get(0)?)?, float(a.get(1).filter(|_| a.len() == 2)?)?)));
                        s.margin = both.or_else(|| number().ok().map(|n| (n, n))).with_context(|| format!("{} is a number, or two: [side, top or bottom]", at()))?;
                    }
                    "angle" => s.angle = number()?,
                    "opacity" => s.opacity = number()?,
                    "color" => s.color = Ink::parse(&text()?).map_err(|e| anyhow::anyhow!("{}: {e}", at()))?,
                    "shadow" => s.shadow = switch()?,
                    "tile" => s.tile = switch()?,
                    "gap" => s.gap = number()?,
                    "place" => {
                        let name = text()?;
                        s.in_border = PLACES.iter().position(|p| *p == name).with_context(|| format!("{} is {}", at(), PLACES.join(" or ")))? == 1;
                    }
                    _ => bail!("{place}: [{key}] {field}: not a field of a signature (text, image, font, anchor, size, margin, angle, opacity, color, shadow, tile, gap, place)"),
                }
            }
            s.check().with_context(|| place.to_string())?;
            list.push(s);
        }
        Ok(Signatures { list, dir: PathBuf::new() })
    }

    /// The signatures as signatures.toml holds them.
    pub fn to_toml(&self) -> String {
        self.document().to_string()
    }

    fn document(&self) -> toml_edit::DocumentMut {
        use toml_edit::value;
        // As written by hand: 3.5, not 3.5000000001 nor 3.4999.
        let number = |v: f32| (v as f64 * 100.0).round() / 100.0;
        let mut doc = toml_edit::DocumentMut::new();
        doc.decor_mut().set_prefix("# plenka's signatures: laid over the positives of the rolls that name them.\n");
        for s in &self.list {
            let mut t = toml_edit::Table::new();
            if !s.text.is_empty() || s.image.is_none() {
                t["text"] = value(&s.text);
            }
            if let Some(p) = &s.image {
                t["image"] = value(p.display().to_string());
            }
            if let Some(p) = &s.font {
                t["font"] = value(p.display().to_string());
            }
            t["anchor"] = value(ANCHORS.iter().find(|a| a.1 == s.anchor).map_or("bottom-right", |a| a.0));
            t["size"] = value(number(s.size));
            t["margin"] = value(toml_edit::Array::from_iter([number(s.margin.0), number(s.margin.1)]));
            t["angle"] = value(number(s.angle));
            t["opacity"] = value(number(s.opacity));
            t["color"] = value(s.color.text());
            t["shadow"] = value(s.shadow);
            t["tile"] = value(s.tile);
            t["gap"] = value(number(s.gap));
            if s.in_border {
                t["place"] = value(PLACES[1]);
            }
            doc.insert(&s.name, toml_edit::Item::Table(t));
        }
        doc
    }

    /// The signatures of `path`; without the file, none.
    pub fn load(path: &Path) -> Result<Signatures> {
        let read = match crate::recipes::read_config(path)? {
            Some(text) => Signatures::parse(&text, &path.display().to_string())?,
            None => Signatures::default(),
        };
        Ok(Signatures { dir: path.parent().unwrap_or(Path::new("")).to_path_buf(), ..read })
    }

    /// The signatures written to `path`, over the file there (its comments
    /// kept).
    pub fn save(&self, path: &Path) -> Result<()> {
        let text = match crate::recipes::read_config(path) {
            Ok(Some(old)) => crate::recipes::toml_over(self.document(), &old),
            _ => self.to_toml(),
        };
        crate::recipes::write_config(path, &text)
    }
}

/// The user's signatures file.
pub fn user_path() -> Result<PathBuf> {
    Ok(crate::recipes::config_dir()?.join(FILE_NAME))
}

/// A signature's files read: its font, its picture.
pub struct Assets {
    font: Option<FontVec>,
    image: Option<Mark>,
}

impl Assets {
    /// The files of `s` (their places whole: [`Signatures::placed`]).
    pub fn load(s: &Signature) -> Result<Assets> {
        let of = |p: &Path| format!("signature {}: {}", s.name, p.display());
        if let Some(p) = &s.image {
            return Ok(Assets { font: None, image: Some(read_png(p).with_context(|| of(p))?) });
        }
        let font = s.font.as_ref().map(|p| {
            let bytes = std::fs::read(p).with_context(|| of(p))?;
            FontVec::try_from_vec(bytes).with_context(|| format!("{}: not a font plenka reads (.ttf or .otf)", of(p)))
        });
        Ok(Assets { font: font.transpose()?, image: None })
    }

    /// `s` on a picture of `size`, its fields given by `value`; none when
    /// there is nothing to draw.
    pub fn stamp(&self, s: &Signature, value: impl Fn(&str) -> Option<String>, size: (usize, usize)) -> Option<Stamp> {
        let short = size.0.min(size.1) as f32;
        let of = |percent: f32| percent / 100.0 * short;
        let height = of(s.size);
        let place = Place {
            anchor: s.anchor,
            margin: (of(s.margin.0), of(s.margin.1)),
            angle: s.angle,
            opacity: s.opacity / 100.0,
            shadow: None,
            tile: s.tile.then(|| of(s.gap)),
        };
        let (mark, height) = match &self.image {
            Some(m) => {
                let k = height / m.height as f32;
                let k = k * place.fit((m.width as f32 * k, height), size);
                let to = |n: usize| ((n as f32 * k).round() as usize).max(1);
                let mut mark = m.resized(to(m.width), to(m.height));
                if s.color != Ink::Own {
                    mark.color = None;
                }
                (mark, m.height as f32 * k / 4.0)
            }
            None => {
                let text = expand(&s.text, value);
                let mark = self.text(&text, height, s.anchor.0)?;
                let k = place.fit((mark.width as f32, mark.height as f32), size);
                if k < 1.0 { (self.text(&text, height * k * 0.99, s.anchor.0)?, height * k) } else { (mark, height) }
            }
        };
        Some(Stamp::new(&mark, &Place { shadow: s.shadow.then_some(height * 0.05), ..place }, size))
    }

    /// `text` in lines `px` high, against the left, the middle or the
    /// right (`side`); none when nothing shows.
    fn text(&self, text: &str, px: f32, side: i8) -> Option<Mark> {
        let inter = FontRef::try_from_slice(INTER).expect("the font plenka comes with");
        let has = |c: char| self.font.as_ref().is_some_and(|f| f.glyph_id(c).0 != 0);
        // Every glyph's outline, its line's start at 0.
        let mut lines = Vec::new();
        for (row, line) in text.chars().take(MAX_CHARS).collect::<String>().lines().enumerate() {
            let mut x = 0.0;
            let mut last = None;
            let mut glyphs = Vec::new();
            for c in line.chars().filter(|c| !c.is_control()) {
                // The user's font, Inter for what it lacks.
                let own = has(c);
                let mut set = |f: &dyn Fn(f32) -> Set| {
                    let s = f(x);
                    x += s.kern + s.advance;
                    glyphs.extend(s.outline);
                };
                let before = last.filter(|(_, o)| *o == own).map(|(c, _)| c);
                match &self.font {
                    Some(font) if own => set(&|x| glyph(font, before, c, px, x, row)),
                    _ => set(&|x| glyph(&inter, before, c, px, x, row)),
                }
                last = Some((c, own));
            }
            lines.push((x, glyphs));
        }
        let wide = lines.iter().map(|l| l.0).fold(0.0, f32::max);
        // The ink's box across; down, the lines' too: the same from frame
        // to frame whatever the letters.
        let (mut left, mut right, mut top, mut bottom) = (f32::MAX, f32::MIN, 0.0f32, lines.len() as f32 * px);
        let shift = |x: f32| (wide - x) * (side + 1) as f32 / 2.0;
        for (x, glyphs) in &lines {
            for b in glyphs.iter().map(|g| g.px_bounds()) {
                (left, right) = (left.min(b.min.x + shift(*x)), right.max(b.max.x + shift(*x)));
                (top, bottom) = (top.min(b.min.y), bottom.max(b.max.y));
            }
        }
        if left >= right {
            return None;
        }
        let (left, top) = (left.floor(), top.floor());
        let (w, h) = ((right - left).ceil() as usize + 1, (bottom - top).ceil() as usize);
        let mut alpha = vec![0.0f32; w * h];
        for (x, glyphs) in &lines {
            for g in glyphs {
                let b = g.px_bounds();
                let (x0, y0) = ((b.min.x + shift(*x) - left).round() as usize, (b.min.y - top).round() as usize);
                g.draw(|x, y, cover| {
                    let (x, y) = (x0 + x as usize, y0 + y as usize);
                    if x < w && y < h {
                        let a = &mut alpha[y * w + x];
                        *a = a.max(cover.min(1.0));
                    }
                });
            }
        }
        Some(Mark { width: w, height: h, alpha, color: None })
    }
}

/// A character set: its outline, its kerning and advance.
struct Set {
    outline: Option<ab_glyph::OutlinedGlyph>,
    kern: f32,
    advance: f32,
}

/// `c` of `font` at `x` on line `row` of lines `px` high, after `before`.
fn glyph(font: &impl Font, before: Option<char>, c: char, px: f32, x: f32, row: usize) -> Set {
    let scaled = font.as_scaled(px);
    let id = font.glyph_id(c);
    let kern = before.map_or(0.0, |b| scaled.kern(font.glyph_id(b), id));
    let at = ab_glyph::point(x + kern, row as f32 * px + scaled.ascent());
    Set { outline: font.outline_glyph(id.with_scale_and_position(px, at)), kern, advance: scaled.h_advance(id) }
}

/// A PNG as a mark: its transparency, its colors.
fn read_png(path: &Path) -> Result<Mark> {
    let mut decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path)?));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().context("not a PNG plenka reads")?;
    let (w, h) = (reader.info().width as u64, reader.info().height as u64);
    if w * h > MAX_PIXELS {
        bail!("{w} x {h} pixels: too large for a signature");
    }
    let mut data = vec![0; reader.output_buffer_size().context("too large")?];
    let info = reader.next_frame(&mut data).context("not a PNG plenka reads")?;
    let n = info.color_type.samples();
    let (w, h) = (w as usize, h as usize);
    let mut alpha = Vec::with_capacity(w * h);
    let mut color = [(); 3].map(|_| Vec::with_capacity(w * h));
    for p in data[..info.buffer_size()].chunks_exact(n) {
        let v = |k: usize| p[k] as f32 / 255.0;
        let (rgb, a) = match n {
            1 => ([v(0); 3], 1.0),
            2 => ([v(0); 3], v(1)),
            3 => ([v(0), v(1), v(2)], 1.0),
            _ => ([v(0), v(1), v(2)], v(3)),
        };
        alpha.push(a);
        color.iter_mut().zip(rgb).for_each(|(c, v)| c.push(v * a));
    }
    Ok(Mark { width: w, height: h, alpha, color: Some(color) })
}

/// The ink `s` is drawn in over the picture `planes`, where `stamp` puts it.
pub fn ink(s: &Signature, stamp: &Stamp, planes: &[Vec<f32>]) -> [u8; 3] {
    match s.color {
        Ink::Rgb(c) => c,
        _ => stamp.ink_for(planes),
    }
}

/// `s`, which goes in the border, as it is to be stamped on the band of
/// `layout` it is written in (left, top, width, height in the file): in the
/// middle of its height, its lengths still those of the picture. None when
/// it goes over the picture, or the border has no room.
pub fn in_band(s: &Signature, layout: &Layout) -> Option<(Signature, [usize; 4])> {
    let band = layout.band(s.anchor.1 < 0).filter(|_| s.in_border)?;
    let [_, _, w, h] = layout.picture;
    let k = w.min(h) as f32 / band[2].min(band[3]) as f32;
    Some((Signature { anchor: (s.anchor.0, 0), size: s.size * k, margin: (s.margin.0 * k, 0.0), shadow: false, tile: false, ..s.clone() }, band))
}

/// The ink `s` is drawn in on a border of the color `paper` (sRGB).
pub fn ink_in_border(s: &Signature, paper: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = paper.map(|v| v as f32 / 255.0);
    match s.color {
        Ink::Rgb(c) => c,
        _ => plenka_filmscan::overlay::ink_on(0.2126 * r + 0.7152 * g + 0.0722 * b),
    }
}

/// The signatures of an export, their files read once.
#[derive(Default)]
pub struct Signing(Vec<(Signature, Assets)>);

impl Signing {
    /// Read the files of `signatures`; one that does not read stops the
    /// export before its work.
    pub fn load<'a>(signatures: impl Iterator<Item = &'a Signature>) -> Result<Signing> {
        let mut out: Vec<(Signature, Assets)> = Vec::new();
        for s in signatures {
            if !out.iter().any(|(o, _)| o == s) {
                out.push((s.clone(), Assets::load(s)?));
            }
        }
        Ok(Signing(out))
    }

    /// `planes` (`w` x `h`, encoded in `space`) signed by `s`; none when
    /// it has nothing to draw.
    pub fn sign(&self, s: &Signature, value: impl Fn(&str) -> Option<String>, planes: &[Vec<f32>], (w, h): (usize, usize), space: Space) -> Option<Vec<Vec<f32>>> {
        let (_, assets) = self.0.iter().find(|(o, _)| o == s)?;
        let stamp = assets.stamp(s, value, (w, h))?;
        let mut out = planes.to_vec();
        stamp.draw(&mut out, space, ink(s, &stamp, planes));
        Some(out)
    }

    /// `planes`, a picture in its `border` laid out by `layout`, signed by
    /// `s` in the border when it goes there and there is room.
    pub fn sign_border(&self, s: &Signature, value: impl Fn(&str) -> Option<String>, planes: &mut [Vec<f32>], (border, layout): (&Border, &Layout), space: Space) {
        let Some((_, assets)) = self.0.iter().find(|(o, _)| o == s) else { return };
        let Some((s, [x, y, w, h])) = in_band(s, layout) else { return };
        let Some(stamp) = assets.stamp(&s, value, (w, h)) else { return };
        let row = |j: usize| (y + j) * layout.width + x;
        let mut band: Vec<Vec<f32>> = planes.iter().map(|p| (0..h).flat_map(|j| &p[row(j)..row(j) + w]).copied().collect()).collect();
        stamp.draw(&mut band, space, ink_in_border(&s, border.color));
        for (p, b) in planes.iter_mut().zip(&band) {
            for (j, from) in b.chunks(w).enumerate() {
                p[row(j)..row(j) + w].copy_from_slice(from);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::tmp_dir;

    #[test]
    fn read_and_written() {
        let text = "[small]\ntext = \"© {year} {author}\\n{film}\"\nanchor = \"bottom-left\"\nsize = 3\nmargin = 4\ncolor = \"#FFcc00\"\nshadow = false\n\n[logo]\nimage = \"logo.png\"\nopacity = 40.5\ntile = true\nangle = -30\nmargin = [1, 2.5]\n";
        let s = Signatures::parse(text, "t").unwrap();
        assert_eq!(s.names(), ["small", "logo"]);
        let small = s.get("small").unwrap();
        assert_eq!((small.anchor, small.size, small.margin, small.color, small.shadow), ((-1, 1), 3.0, (4.0, 4.0), Ink::Rgb([255, 204, 0]), false));
        let logo = s.get("logo").unwrap();
        assert_eq!((logo.opacity, logo.tile, logo.angle, logo.margin, logo.color, logo.size), (40.5, true, -30.0, (1.0, 2.5), Ink::Own, 10.0));
        assert_eq!(Signatures::parse(&s.to_toml(), "again").unwrap(), s);
        // Its files next to the file.
        let s = Signatures { dir: "/conf".into(), ..s };
        assert_eq!(s.chosen("logo").unwrap().unwrap().image.unwrap(), Path::new("/conf").join("logo.png"));
        assert_eq!(s.chosen("none").unwrap(), None);
        assert!(s.chosen("x").unwrap_err().to_string().contains("those are: small, logo"));
        assert!(Signatures::default().chosen("x").unwrap_err().to_string().contains("has none"));
    }

    #[test]
    fn saved_over_the_file() {
        let d = tmp_dir("signatures");
        let path = d.join("conf").join(FILE_NAME);
        assert_eq!(Signatures::load(&path).unwrap().list, []);
        let mut s = Signatures { list: vec![Signature::new("a"), Signature::new("b")], dir: d.join("conf") };
        s.save(&path).unwrap();
        assert_eq!(Signatures::load(&path).unwrap(), s);
        // A comment of the user's stays.
        std::fs::write(&path, std::fs::read_to_string(&path).unwrap().replace("[b]", "# mine\n[b]")).unwrap();
        s.list[0].size = 5.0;
        s.save(&path).unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("# mine\n[b]"));
        assert_eq!(Signatures::load(&path).unwrap(), s);
    }

    #[test]
    fn one_that_goes_in_the_border() {
        let read = Signatures::parse("[a]\nplace = \"border\"\nanchor = \"bottom\"\n[b]\nplace = \"photo\"\n", "t").unwrap();
        assert!(read.list[0].in_border && !read.list[1].in_border);
        assert_eq!(Signatures::parse(&read.to_toml(), "again").unwrap(), read);
        // Unsaid when over the photograph, as before.
        assert_eq!(read.to_toml().matches("place").count(), 1);
        assert!(format!("{:#}", Signatures::parse("[a]\nplace = \"side\"\n", "t").unwrap_err()).contains("photo or border"));
        let border = Border::parse("5,color=white,bottom=15").unwrap();
        let layout = border.layout(600, 400, None);
        let s = Signature { text: "Ilford".into(), size: 4.0, opacity: 100.0, ..read.list[0].clone() };
        let signing = Signing::load([&s].into_iter()).unwrap();
        let plain = layout.draw(&border, &[vec![0.5; 600 * 400]], Space::Srgb);
        let signed = |s: &Signature, l: &Layout, plain: &[Vec<f32>]| {
            let mut p = plain.to_vec();
            signing.sign_border(s, |_| None, &mut p, (&border, l), Space::Srgb);
            let at: Vec<(usize, usize)> = (0..p[0].len()).filter(|&i| p[0][i] != plain[0][i]).map(|i| (i % l.width, i / l.width)).collect();
            (at, p[0].iter().copied().fold(1.0f32, f32::min))
        };
        // Dark on the white band, in its middle, no pixel on the picture.
        let (at, darkest) = signed(&s, &layout, &plain);
        assert!(!at.is_empty() && darkest < 0.2, "{darkest}");
        let [x, y, w, h] = layout.band(false).unwrap();
        let (left, right) = (at.iter().map(|p| p.0).min().unwrap(), at.iter().map(|p| p.0).max().unwrap());
        assert!(at.iter().all(|p| p.1 >= y && p.1 < y + h));
        assert!((left + right).abs_diff(2 * x + w) <= 4, "{left} {right}");
        // Its size is still the picture's: 4 % of 400 pixels, not of the band.
        let high = at.iter().map(|p| p.1).max().unwrap() - at.iter().map(|p| p.1).min().unwrap();
        assert!((8..=16).contains(&high), "{high}");
        // Too large for the band: reduced to it.
        let (large, _) = in_band(&Signature { size: 60.0, ..s.clone() }, &layout).unwrap();
        let b = Assets { font: None, image: None }.stamp(&large, |_| None, (w, h)).unwrap().bounds();
        assert!(b[3] - b[1] <= h);
        // No room, or not for the border: nothing here.
        let thin = Border::parse("1").unwrap().layout(600, 400, None);
        assert!(in_band(&s, &thin).is_none() && in_band(&Signature { in_border: false, ..s.clone() }, &layout).is_none());
        assert_eq!([s.color, Ink::Rgb([1, 2, 3])].map(|c| ink_in_border(&Signature { color: c, ..s.clone() }, [0; 3])), [[255; 3], [1, 2, 3]]);
    }

    #[test]
    fn what_it_refuses() {
        let err = |text: &str| format!("{:#}", Signatures::parse(text, "f").unwrap_err());
        assert!(err("[a]\ntext = \"{autor}\"").contains("{autor}: not a field"));
        assert!(err("[a]\ntext = \"{author\"").contains("without its }"));
        assert!(err("[a]\ntext = \"author}\"").contains("without its {"));
        assert!(err("[a]\ntext = \" \"").contains("needs a text"));
        assert!(err("[none]\ntext = \"x\"").contains("another name"));
        assert!(err("[a]\nsize = 0").contains("size is 0.5 to 100"));
        assert!(err("[a]\nanchor = \"middle\"").contains("bottom-right"));
        assert!(err("[a]\ncolor = \"red\"").contains("#rrggbb"));
        assert!(err("[a]\nmargin = [1, 2, 3]").contains("or two"));
        assert!(err("[a]\nshadow = 1").contains("true or false"));
        assert!(err("[a]\nfoo = 1").contains("not a field"));
        assert!(err("[a]\nimage = \"\"").contains("a PNG"));
        assert!(err("a = 1").contains("a table"));
    }

    #[test]
    fn fields_without_a_value_go_with_their_separator() {
        let with = |known: &'static [(&str, &str)]| move |k: &str| known.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
        let text = "© {year} {author}\n{film} · {camera} · {lens}";
        assert_eq!(expand(text, with(&[("year", "2026"), ("author", "Jo"), ("film", "HP5"), ("camera", "M6"), ("lens", "50 mm")])), "© 2026 Jo\nHP5 · M6 · 50 mm");
        assert_eq!(expand(text, with(&[("author", "Jo"), ("film", "HP5"), ("lens", "50 mm")])), "© Jo\nHP5 · 50 mm");
        assert_eq!(expand(text, with(&[("author", "Jo"), ("camera", "M6")])), "© Jo\nM6");
        assert_eq!(expand(text, with(&[("film", "HP5"), ("author", " ")])), "HP5");
        assert_eq!(expand(text, with(&[])), "");
        assert_eq!(expand("Épreuve", with(&[])), "Épreuve");
    }

    #[test]
    fn values_of_a_frame() {
        let roll = Roll::parse("author = \"Jo\"\ndeveloped = 1998-05-02\nlenses = [\"50 mm\"]\n[frames.3]\nshot = \"14 juillet 1997, soir\"\ncamera = \"M6\"\n", "t").unwrap();
        let v = values(&roll, 3, "holidays");
        let get = |k: &str| v(k).unwrap_or_default();
        assert_eq!([get("author"), get("camera"), get("lens"), get("frame"), get("year"), get("number"), get("film")], ["Jo", "M6", "50 mm", "03", "1997", "holidays", ""].map(String::from));
        let v = values(&roll, 4, "holidays");
        assert_eq!((v("year").as_deref(), v("camera")), (Some("1998"), None));
        assert_eq!((year("12/05/98 n° 12345"), year("0098")), (None, None));
    }

    fn cover(s: &Signature, size: (usize, usize)) -> (Vec<f32>, [usize; 4]) {
        let stamp = Assets::load(s).unwrap().stamp(s, |_| Some("Agnès".into()), size).unwrap();
        let mut planes = vec![vec![0.0; size.0 * size.1]];
        stamp.draw(&mut planes, Space::Srgb, [255; 3]);
        let on: Vec<(usize, usize)> = (0..size.0 * size.1).filter(|&i| planes[0][i] > 0.1).map(|i| (i % size.0, i / size.0)).collect();
        let b = [on.iter().map(|p| p.0).min().unwrap(), on.iter().map(|p| p.1).min().unwrap(), on.iter().map(|p| p.0).max().unwrap(), on.iter().map(|p| p.1).max().unwrap()];
        (planes.remove(0), b)
    }

    #[test]
    fn a_text_in_its_corner_at_every_size() {
        let s = Signature { opacity: 100.0, shadow: false, size: 10.0, margin: (5.0, 5.0), ..Signature::new("a") };
        let (_, small) = cover(&s, (300, 200));
        let (_, large) = cover(&s, (1200, 800));
        for (a, b) in small.iter().zip(large) {
            assert!((*a as f32 * 4.0 - b as f32).abs() <= 8.0, "{small:?} {large:?}");
        }
        // Against its margins (10 px): the last letter's edge.
        assert!((286..290).contains(&small[2]) && small[3] < 190 && small[1] >= 168, "{small:?}");
        // A text wider than the picture is reduced to it.
        let long = Signature { text: "a very long signature indeed ".repeat(4), ..s };
        let (_, b) = cover(&long, (300, 200));
        assert!(b[0] < 15 && b[2] < 290, "{b:?}");
        // Nothing to write: nothing drawn.
        assert!(Assets::load(&long).unwrap().stamp(&Signature { text: "{film}".into(), ..long }, |_| None, (300, 200)).is_none());
    }

    fn save_png(path: &Path, color: png::ColorType, data: &[u8], w: u32, h: u32) {
        let mut e = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
        e.set_color(color);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(data).unwrap();
    }

    #[test]
    fn a_picture_with_its_colors_or_in_one_ink() {
        let d = tmp_dir("signature-png");
        let path = d.join("logo.png");
        // Red, its right half transparent.
        let data: Vec<u8> = (0..20 * 10).flat_map(|i| [255, 0, 0, if i % 20 < 10 { 255 } else { 0 }]).collect();
        save_png(&path, png::ColorType::Rgba, &data, 20, 10);
        let s = Signature { image: Some(path.clone()), color: Ink::Own, size: 20.0, anchor: (0, 0), opacity: 100.0, shadow: false, ..Signature::new("logo") };
        let signing = Signing::load([&s, &s].into_iter()).unwrap();
        assert_eq!(signing.0.len(), 1);
        let planes = vec![vec![0.5; 100 * 100]; 3];
        let out = signing.sign(&s, |_| None, &planes, (100, 100), Space::Srgb).unwrap();
        let at = |out: &[Vec<f32>], x: usize| [0, 1, 2].map(|k| (out[k][50 * 100 + x] * 100.0).round());
        assert_eq!((at(&out, 35), at(&out, 60), at(&out, 20)), ([100.0, 0.0, 0.0], [50.0; 3], [50.0; 3]));
        // As a mask: in the ink asked.
        let blue = Signature { color: Ink::Rgb([0, 0, 255]), ..s.clone() };
        let out = Signing::load([&blue].into_iter()).unwrap().sign(&blue, |_| None, &planes, (100, 100), Space::Srgb).unwrap();
        assert_eq!(at(&out, 35), [0.0, 0.0, 100.0]);
        // Gray and opaque PNGs too.
        for (color, n) in [(png::ColorType::Grayscale, 1), (png::ColorType::GrayscaleAlpha, 2), (png::ColorType::Rgb, 3)] {
            save_png(&path, color, &vec![255; 20 * 10 * n], 20, 10);
            let m = read_png(&path).unwrap();
            assert!(m.alpha.iter().all(|a| *a == 1.0) && m.color.unwrap()[2][0] == 1.0);
        }
        // Files that will not do.
        std::fs::write(&path, "no").unwrap();
        assert!(format!("{:#}", Assets::load(&s).err().unwrap()).contains("not a PNG"));
        let s = Signature { image: None, font: Some(path), ..s };
        assert!(format!("{:#}", Assets::load(&s).err().unwrap()).contains("not a font"));
        let s = Signature { font: Some(d.join("gone.ttf")), ..s };
        assert!(format!("{:#}", Assets::load(&s).err().unwrap()).contains("gone.ttf"));
    }

    #[test]
    fn a_font_of_the_user_s() {
        let d = tmp_dir("signature-font");
        let path = d.join("mine.ttf");
        std::fs::write(&path, INTER).unwrap();
        let s = Signature { shadow: false, ..Signature::new("a") };
        let own = Signature { font: Some(path), ..s.clone() };
        assert_eq!(cover(&s, (600, 400)).0, cover(&own, (600, 400)).0);
    }
}
