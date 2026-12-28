// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What the rolls opened so far say of their camera, lenses, film…, offered
//! where the Information step asks for one. Kept by roll: a name corrected in
//! its roll is no longer offered as it was.

use plenka_roll::roll::{Roll, RollFile, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Rolls remembered at most.
const ROLLS: usize = 200;
/// Suggestions shown at most.
const SHOWN: usize = 8;

/// The rolls' values, the latest roll first (kept between runs).
#[derive(Default, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Known(Vec<Of>);

#[derive(Default, Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Of {
    dir: PathBuf,
    /// By [`kind`].
    values: BTreeMap<String, Vec<String>>,
}

/// What the field `key` holds, for those that come back from roll to roll:
/// the roll's `lenses` and a frame's `lens` are the same things.
pub(super) fn kind(key: &str) -> Option<&str> {
    match key {
        "lens" | "lenses" => Some("lens"),
        "author" | "format" | "camera" | "filters" | "film" | "developer" | "dilution" | "lab" => Some(key),
        _ => None,
    }
}

/// `v` added to `to`, unless it is there, in capitals or not.
fn add(to: &mut Vec<String>, v: &str) {
    let v = v.trim();
    if !v.is_empty() && !to.iter().any(|o| o.to_lowercase() == v.to_lowercase()) {
        to.push(v.to_string());
    }
}

/// The values of `roll` by kind, those of the levels (the roll, a frame)
/// `but` says left out.
fn values(roll: &Roll, but: impl Fn(Option<u32>) -> bool) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let levels = std::iter::once((None, &roll.fields)).chain(roll.frames.iter().map(|(n, f)| (Some(*n), f)));
    for (field, value) in levels.filter(|l| !but(l.0)).flat_map(|l| l.1) {
        let Some(kind) = kind(field.key) else { continue };
        let to = out.entry(kind.to_string()).or_default();
        match value {
            Value::Text(v) => add(to, v),
            Value::List(v) => v.iter().for_each(|v| add(to, v)),
        }
    }
    out
}

impl Known {
    /// The roll in `dir` now says `file`: the latest.
    pub(super) fn learn(&mut self, dir: &Path, file: &RollFile) {
        let Ok(roll) = file.roll() else { return };
        self.0.retain(|o| o.dir != dir);
        let values = values(&roll, |_| false);
        if !values.is_empty() {
            self.0.insert(0, Of { dir: dir.to_path_buf(), values });
            self.0.truncate(ROLLS);
        }
    }

    /// The rolls `dirs`, the latest first, that are not known yet: read, and
    /// put after those that are.
    pub(super) fn catch_up(&mut self, dirs: &[PathBuf]) {
        for dir in dirs {
            if self.0.len() >= ROLLS || self.0.iter().any(|o| o.dir == *dir) {
                continue;
            }
            let Ok(roll) = Roll::load(&dir.join(plenka_roll::roll::FILE_NAME)) else { continue };
            self.0.push(Of { dir: dir.clone(), values: values(&roll, |_| false) });
        }
    }

    /// The camera and the film of the last roll opened before the one in `dir`
    /// that says either.
    pub(super) fn last(&self, dir: &Path) -> Vec<(&'static str, String)> {
        let of = |o: &Of| -> Vec<_> { ["camera", "film"].into_iter().filter_map(|k| Some((k, o.values.get(k)?.first()?.clone()))).collect() };
        self.0.iter().filter(|o| o.dir != dir).map(of).find(|v| !v.is_empty()).unwrap_or_default()
    }

    /// What to offer in the field `key` of the levels `at` of the roll in
    /// `dir`, `file` as it is, once `typed` is there: this roll's other levels
    /// first, then the other rolls', the latest first; what starts as typed
    /// before what has it further on.
    pub(super) fn offers(&self, dir: &Path, file: &RollFile, at: &[Option<u32>], key: &str, list: bool, typed: &str) -> Vec<String> {
        let Some(kind) = kind(key) else { return Vec::new() };
        let mut all = file.roll().ok().and_then(|r| values(&r, |l| at.contains(&l)).remove(kind)).unwrap_or_default();
        self.0.iter().filter(|o| o.dir != dir).filter_map(|o| o.values.get(kind)).flatten().for_each(|v| add(&mut all, v));
        // Of a list, the item under way; those there already are not offered.
        let (before, now) = if list { typed.rsplit_once(',').unwrap_or(("", typed)) } else { ("", typed) };
        let now = now.trim().to_lowercase();
        let there: Vec<String> = before.split(',').map(|v| v.trim().to_lowercase()).collect();
        // In a list, a value with a comma would be read back as two.
        all.retain(|v| {
            let low = v.to_lowercase();
            low.contains(&now) && low != now && !there.contains(&low) && !(list && v.contains(','))
        });
        all.sort_by_key(|v| !v.to_lowercase().starts_with(&now));
        all.truncate(SHOWN);
        all
    }
}

/// The text `typed` once `chosen` is taken: in a `list`, for its last item.
pub(super) fn taken(typed: &str, chosen: &str, list: bool) -> String {
    match typed.rsplit_once(',').filter(|_| list) {
        Some((before, _)) => format!("{before}, {chosen}"),
        None => chosen.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(text: &str) -> RollFile {
        RollFile::parse(text, "t").unwrap()
    }

    #[test]
    fn what_the_rolls_said_is_offered() {
        let mut k = Known::default();
        let (a, b, now) = (Path::new("/a"), Path::new("/b"), Path::new("/now"));
        k.learn(a, &file("film = \"Kodak Portra 400\"\nlenses = [\"75 mm\", \"45 mm\"]\nnote = \"x\"\n"));
        k.learn(b, &file("film = \"Ektar 100\"\n[frames.3]\nlens = \"150 mm\"\ncamera = \"Pentax 645\"\n"));
        let empty = file("");
        let of = |k: &Known, key: &str, list: bool, typed: &str| k.offers(now, &empty, &[None], key, list, typed);
        // The latest roll first; what starts as typed before what holds it.
        assert_eq!(of(&k, "film", false, ""), ["Ektar 100", "Kodak Portra 400"]);
        assert_eq!(of(&k, "film", false, "K"), ["Kodak Portra 400", "Ektar 100"]);
        assert_eq!(of(&k, "film", false, "portra"), ["Kodak Portra 400"]);
        assert!(of(&k, "film", false, "ektar 100").is_empty() && of(&k, "note", false, "").is_empty());
        assert_eq!(of(&k, "camera", false, ""), ["Pentax 645"]);
        // The last roll that says a camera or a film, not the one open.
        assert_eq!(k.last(now), [("camera", "Pentax 645".to_string()), ("film", "Ektar 100".into())]);
        assert_eq!(k.last(b), [("film", "Kodak Portra 400".to_string())]);
        // A list: the item under way, without those there.
        assert_eq!(of(&k, "lenses", true, "75 mm, "), ["150 mm", "45 mm"]);
        assert_eq!(of(&k, "lenses", true, "75 mm, 4"), ["45 mm"]);
        assert_eq!((taken("75 mm, 4", "45 mm", true), taken("Por", "Portra", false)), ("75 mm, 45 mm".into(), "Portra".into()));
        // This roll's other levels first, not what the field itself says.
        let here = file("lenses = [\"80 mm\"]\n[frames.1]\nlens = \"8\"\n");
        assert_eq!(k.offers(now, &here, &[Some(1)], "lens", false, "8"), ["80 mm"]);
        // Corrected in its roll, a name is no longer offered as it was.
        k.learn(a, &file("film = \"Portra 400\"\n"));
        assert_eq!(of(&k, "film", false, ""), ["Portra 400", "Ektar 100"]);
        k.learn(a, &empty);
        assert_eq!(of(&k, "film", false, ""), ["Ektar 100"]);
        // Capitals do not make another one.
        k.learn(a, &file("film = \"EKTAR 100\"\n"));
        assert_eq!(of(&k, "film", false, ""), ["EKTAR 100"]);
    }

    #[test]
    fn the_rolls_opened_before_are_read_once() {
        let d = plenka_roll::testutil::tmp_dir("known");
        let dirs: Vec<PathBuf> = ["1", "2", "3"].iter().map(|n| d.join(n)).collect();
        for (dir, film) in dirs.iter().zip(["A", "B"]) {
            std::fs::create_dir(dir).unwrap();
            std::fs::write(dir.join("roll.toml"), format!("film = \"{film}\"\n")).unwrap();
        }
        let mut k = Known::default();
        k.learn(&dirs[1], &file("film = \"Z\"\n"));
        k.catch_up(&dirs);
        assert_eq!(k.offers(Path::new("/now"), &file(""), &[None], "film", false, ""), ["Z", "A"]);
    }
}
