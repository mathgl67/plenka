// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The frames of a roll renumbered, as the negative numbers them (a film
//! scanned emulsion side up often comes last frame first): the scans and
//! their infrared passes renamed, and what names them by number in
//! `plenka.toml` and `roll.toml` moved along.
//!
//! [`Renumbering`] says which number becomes which; [`apply`] does it. The
//! work is written first in a journal (`.plenka/renumbering.toml`), so that
//! one cut short is ended by [`resume`] when the roll is next opened; each
//! one done is kept in a log (`.plenka/renumbered.toml`), by which
//! [`crate::history`] reads its older versions.

use crate::files::{self, LAST_NUMBER};
use crate::settings::{parse_rotate_entry, RotateEntry};
use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, TableLike};

/// The renumbering under way, in the roll's folder.
const JOURNAL: &str = ".plenka/renumbering.toml";
/// Those done, the oldest first.
const LOG: &str = ".plenka/renumbered.toml";
/// The end of the scans' names between the old one and the new one: not one
/// the roll's scans have.
const AWAY: &str = ".renumbering";

/// Which number becomes which. Always a permutation: a number taken by a
/// frame gives its own to what the settings held under it (a frame deleted by
/// hand, whose settings stayed), so that nothing is lost and
/// [`Renumbering::inverse`] brings everything back.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Renumbering {
    /// The numbers that change.
    moves: Moves,
    /// The roll's frames before it, in order: what a `rotate` list goes by.
    frames: Vec<u32>,
}

/// The frames whose number in `wanted` will not do: out of range, given
/// twice, or that of a frame of `frames` that keeps it.
pub fn conflicts(frames: &[u32], wanted: &Moves) -> BTreeSet<u32> {
    let mut takers: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &n in frames {
        takers.entry(wanted.get(&n).copied().unwrap_or(n)).or_default().push(n);
    }
    let wrong = |to: u32, from: &[u32]| from.len() > 1 || !(1..=LAST_NUMBER).contains(&to);
    takers.into_iter().filter(|(to, from)| wrong(*to, from)).flat_map(|(_, from)| from).collect()
}

/// `chosen`, some of a roll's frames, numbered the other way round among
/// their own numbers.
pub fn reversed(chosen: &[u32]) -> Moves {
    let numbers: Vec<u32> = chosen.iter().copied().collect::<BTreeSet<_>>().into_iter().collect();
    numbers.iter().copied().zip(numbers.iter().rev().copied()).collect()
}

/// `chosen` numbered on from `first`, in order.
pub fn numbered_from(chosen: &[u32], first: u32) -> Moves {
    chosen.iter().copied().collect::<BTreeSet<_>>().into_iter().zip((0..).map(|i| first.saturating_add(i))).collect()
}

/// `chosen` numbered the other way round within each strip of film of
/// `scans` (the whole roll, in order), by where the scans say they were in
/// the holder.
pub fn strips_reversed(scans: &[(u32, PathBuf)], chosen: &[u32]) -> Result<Moves> {
    let place = |(n, p): &(u32, PathBuf)| Some((*n, crate::tiff::read_place(p).ok()??));
    let Some(places) = scans.iter().map(place).collect::<Option<Vec<_>>>() else {
        bail!("the scans do not say where they were in the holder: the strips are not known");
    };
    let strip = |s: crate::contact::Strip| reversed(&s.frames.iter().map(|&i| scans[i].0).filter(|n| chosen.contains(n)).collect::<Vec<_>>());
    Ok(crate::contact::strips_at(&places).into_iter().flat_map(strip).collect())
}

/// `--map`'s and the log's text: `1=36,2=35`.
pub fn parse_moves(s: &str) -> std::result::Result<Moves, String> {
    let mut moves = BTreeMap::new();
    for pair in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let number = |t: &str| t.trim().parse::<u32>().ok().filter(|n| (1..=LAST_NUMBER).contains(n));
        let (from, to) = pair.split_once('=').and_then(|(a, b)| Some((number(a)?, number(b)?))).ok_or_else(|| format!("{pair}: expected OLD=NEW, two frame numbers (1 or more)"))?;
        if moves.insert(from, to).is_some() {
            return Err(format!("frame {from} is given two numbers"));
        }
    }
    Ok(moves)
}

impl Renumbering {
    /// The frames `frames` of a roll (all of them) renumbered as `wanted`
    /// says, those it does not name keeping their number.
    pub fn new(frames: &[u32], wanted: &Moves) -> Result<Renumbering> {
        let there: BTreeSet<u32> = frames.iter().copied().collect();
        if there.len() != frames.len() {
            bail!("two scans of the roll have the same number: rename one by hand first");
        }
        if let Some(n) = wanted.keys().find(|n| !there.contains(n)) {
            bail!("the roll has no frame {n}");
        }
        if let Some(n) = conflicts(frames, wanted).first() {
            let to = wanted.get(n).copied().unwrap_or(*n);
            if !(1..=LAST_NUMBER).contains(&to) {
                bail!("frame {n}: {to} is not a frame number (1 to {LAST_NUMBER})");
            }
            bail!("two frames would be number {to}");
        }
        let mut moves: Moves = wanted.iter().filter(|(a, b)| a != b).map(|(a, b)| (*a, *b)).collect();
        // The numbers taken that no frame leaves, for those left.
        let taken: BTreeSet<u32> = moves.values().copied().collect();
        let left: Vec<u32> = moves.keys().copied().filter(|n| !taken.contains(n)).collect();
        let entered: Vec<u32> = taken.into_iter().filter(|n| !moves.contains_key(n)).collect();
        moves.extend(entered.into_iter().zip(left));
        Ok(Renumbering { moves, frames: there.into_iter().collect() })
    }

    /// The number frame `n` gets.
    pub fn of(&self, n: u32) -> u32 {
        self.moves.get(&n).copied().unwrap_or(n)
    }

    /// Whether every frame keeps its number.
    pub fn is_empty(&self) -> bool {
        self.moves.is_empty()
    }

    /// The frames of the roll that change number, and theirs.
    pub fn changes(&self) -> Vec<(u32, u32)> {
        self.frames.iter().map(|&n| (n, self.of(n))).filter(|(a, b)| a != b).collect()
    }

    /// The one that undoes it.
    pub fn inverse(&self) -> Renumbering {
        let mut frames: Vec<u32> = self.frames.iter().map(|&n| self.of(n)).collect();
        frames.sort_unstable();
        Renumbering { moves: self.moves.iter().map(|(a, b)| (*b, *a)).collect(), frames }
    }

    /// The same, on a roll whose frames are now `frames`: some were deleted
    /// or scanned since. A permutation does on any.
    pub fn on(&self, frames: &[u32]) -> Renumbering {
        let frames: BTreeSet<u32> = frames.iter().copied().collect();
        Renumbering { moves: self.moves.clone(), frames: frames.into_iter().collect() }
    }

    fn to_table(&self) -> toml::Table {
        let list = |v: Vec<String>| toml::Value::String(v.join(","));
        let mut t = toml::Table::new();
        t.insert("moves".into(), list(self.moves.iter().map(|(a, b)| format!("{a}={b}")).collect()));
        t.insert("frames".into(), list(self.frames.iter().map(u32::to_string).collect()));
        t
    }

    /// As [`Renumbering::to_table`] wrote it, checked: the file may come
    /// from elsewhere.
    fn of_table(t: &toml::Table) -> Result<Renumbering> {
        let text = |key: &str| t.get(key).and_then(|v| v.as_str()).with_context(|| format!("`{key}` is missing"));
        let moves = parse_moves(text("moves")?).map_err(anyhow::Error::msg)?;
        let frames = text("frames")?.split(',').filter(|s| !s.is_empty()).map(|s| s.parse::<u32>().with_context(|| format!("{s}: not a frame number"))).collect::<Result<Vec<_>>>()?;
        if moves.keys().collect::<BTreeSet<_>>() != moves.values().collect::<BTreeSet<_>>() || !frames.is_sorted_by(|a, b| a < b) {
            bail!("not a renumbering");
        }
        Ok(Renumbering { moves, frames })
    }

    /// The text of `plenka.toml` after it.
    pub fn settings(&self, text: &str) -> Result<String> {
        self.text(text, crate::settings_file::FILE_NAME)
    }

    /// The text of `roll.toml` after it.
    pub fn info(&self, text: &str) -> Result<String> {
        self.text(text, crate::roll::FILE_NAME)
    }

    /// The text of either file after it: `[frames.N]` and `rotate` say the
    /// same frames; its comments and layout kept.
    fn text(&self, text: &str, name: &str) -> Result<String> {
        let mut doc = text.trim_start_matches('\u{feff}').parse::<DocumentMut>().map_err(|e| anyhow::anyhow!("{name}: {e}"))?;
        let settings = name == crate::settings_file::FILE_NAME;
        if settings {
            self.rotate(doc.as_table_mut());
        }
        if let Some(frames) = doc.get_mut("frames").and_then(Item::as_table_like_mut) {
            // As numbers: `[frames.01]` is frame 1.
            let keys: Vec<(String, u32)> = frames.iter().filter_map(|(k, _)| Some((k.to_string(), k.parse().ok()?))).collect();
            if keys.iter().map(|(_, n)| n).collect::<BTreeSet<_>>().len() != keys.len() {
                bail!("{name}: a frame has two tables [frames.N]");
            }
            let moved: Vec<(u32, Item)> = keys.iter().filter(|(_, n)| self.moves.contains_key(n)).filter_map(|(k, n)| Some((self.of(*n), frames.remove(k)?))).collect();
            for (n, item) in moved {
                frames.insert(&n.to_string(), item);
            }
            if settings {
                for (_, item) in frames.iter_mut() {
                    if let Some(t) = item.as_table_like_mut() {
                        self.rotate(t);
                    }
                }
            }
        }
        Ok(doc.to_string())
    }

    /// `rotate` in `table` for the frames as renumbered: its `N=angle`, and
    /// its list, which goes by the frames' places.
    fn rotate(&self, table: &mut dyn TableLike) {
        let Some(value) = table.get_mut("rotate").and_then(Item::as_value_mut) else { return };
        let texts: Vec<String> = match &*value {
            toml_edit::Value::String(s) => vec![s.value().clone()],
            toml_edit::Value::Array(a) => a.iter().map(|v| v.as_str().map_or_else(|| v.to_string().trim().to_string(), str::to_string)).collect(),
            // One angle: every frame's.
            _ => return,
        };
        let entries: Vec<&str> = texts.iter().flat_map(|t| t.split(',')).collect();
        // Not one plenka reads: left as it is, for its error.
        let Ok(parsed) = entries.iter().map(|e| parse_rotate_entry(e)).collect::<std::result::Result<Vec<_>, _>>() else { return };
        let angle = |e: &str| e.rsplit('=').next().unwrap_or(e).trim().to_string();
        let mut list = Vec::new();
        let mut named = Vec::new();
        for (e, p) in entries.iter().zip(&parsed) {
            match p {
                RotateEntry::At(_) => list.push(angle(e)),
                RotateEntry::Frame(n, _) => named.push(format!("{}={}", self.of(*n), angle(e))),
            }
        }
        let mut new = self.places(&list);
        new.extend(named);
        if new.iter().map(String::as_str).ne(entries) {
            let decor = value.decor().clone();
            *value = toml_edit::Value::from(new.join(","));
            *value.decor_mut() = decor;
        }
    }

    /// A `rotate` list, one entry a frame in order and the last for those
    /// after it, for the frames in their new order.
    fn places(&self, list: &[String]) -> Vec<String> {
        let Some(last) = list.last() else { return Vec::new() };
        if list.len() == 1 {
            return list.to_vec();
        }
        let mut order: Vec<(u32, usize)> = self.frames.iter().enumerate().map(|(i, &n)| (self.of(n), i)).collect();
        order.sort_unstable();
        let mut new: Vec<String> = order.into_iter().map(|(_, i)| list.get(i).unwrap_or(last).clone()).collect();
        // Those of the frames still to scan.
        new.extend(list.iter().skip(new.len()).cloned());
        new.push(last.clone());
        while new.len() > 1 && new[new.len() - 1] == new[new.len() - 2] {
            new.pop();
        }
        new
    }
}

/// The renumberings done in the roll of `dir`, the oldest first (none when
/// their file cannot be read, with why).
pub(crate) fn done(dir: &Path) -> Result<Vec<Renumbering>> {
    let path = dir.join(LOG);
    if path.symlink_metadata().is_err() {
        return Ok(Vec::new());
    }
    files::inside(dir, &path)?;
    let read = || -> Result<Vec<Renumbering>> {
        let t: toml::Table = std::fs::read_to_string(&path)?.parse()?;
        let list = t.get("renumbered").and_then(|v| v.as_array()).context("`renumbered` is missing")?;
        list.iter().map(|v| Renumbering::of_table(v.as_table().context("`renumbered` is not a list of tables")?)).collect()
    };
    read().with_context(|| format!("read {}", path.display()))
}

/// `plenka renumber`.
#[derive(clap::Args, Debug, Clone)]
#[command(group = clap::ArgGroup::new("numbers").required(true))]
pub struct RenumberArgs {
    /// The roll's folder
    pub roll: PathBuf,
    /// Number the frames the other way round (the last one first)
    #[arg(long, group = "numbers")]
    pub reverse: bool,
    /// Number them the other way round within each strip of film, as the
    /// scans say they were in the holder
    #[arg(long, group = "numbers")]
    pub reverse_strips: bool,
    /// Number them on from N, in order
    #[arg(long, value_name = "N", group = "numbers", value_parser = clap::value_parser!(u32).range(1..=LAST_NUMBER as i64))]
    pub first: Option<u32>,
    /// Give frames their numbers: OLD=NEW,... (1=36,2=35)
    #[arg(long, value_name = "OLD=NEW,...", group = "numbers", value_parser = parse_moves)]
    pub map: Option<Moves>,
    /// Only these frames: 1-6,9 (default: all)
    #[arg(long, value_name = "FRAMES", value_parser = parse_frames, conflicts_with = "map")]
    pub frames: Option<Ranges>,
    /// Say what would be renumbered, and change nothing
    #[arg(long)]
    pub dry_run: bool,
}

/// Which frame gets which number.
pub type Moves = BTreeMap<u32, u32>;

/// Frame numbers as `--frames` gives them: from, to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranges(pub(crate) Vec<(u32, u32)>);

impl Ranges {
    /// These numbers alone.
    pub fn these(numbers: impl IntoIterator<Item = u32>) -> Ranges {
        Ranges(numbers.into_iter().map(|n| (n, n)).collect())
    }

    pub fn contains(&self, n: u32) -> bool {
        self.0.iter().any(|(a, b)| (*a..=*b).contains(&n))
    }
}

/// `--frames`: `1-6,9`.
pub fn parse_frames(s: &str) -> std::result::Result<Ranges, String> {
    let number = |t: &str| t.trim().parse::<u32>().ok().filter(|&n| n > 0);
    let range = |r: &str| {
        let (a, b) = r.split_once('-').unwrap_or((r, r));
        number(a).zip(number(b)).filter(|(a, b)| a <= b).ok_or_else(|| format!("{r}: expected frame numbers, 1-6,9"))
    };
    s.split(',').map(range).collect::<std::result::Result<_, _>>().map(Ranges)
}

/// `plenka renumber`: what changes told to `r`, then done.
pub fn run(a: &RenumberArgs, r: &dyn crate::progress::Report) -> Result<()> {
    let dir = &a.roll;
    if !dir.is_dir() {
        bail!("{}: not a roll's folder", dir.display());
    }
    resume_telling(dir, r)?;
    let scans = files::roll_scans(dir);
    let all: Vec<u32> = scans.iter().map(|(n, _)| *n).collect();
    if all.is_empty() {
        bail!("{}: no scans there", dir.display());
    }
    let chosen: Vec<u32> = match &a.frames {
        None => all.clone(),
        Some(Ranges(ranges)) => {
            if let Some((from, to)) = ranges.iter().find(|(from, to)| !all.iter().any(|n| (from..=to).contains(&n))) {
                bail!("the roll has no frame {}", if from == to { from.to_string() } else { format!("{from} to {to}") });
            }
            all.iter().copied().filter(|n| ranges.iter().any(|(from, to)| (from..=to).contains(&n))).collect()
        }
    };
    let wanted = match (&a.map, a.first) {
        (Some(map), _) => map.clone(),
        (_, Some(first)) => numbered_from(&chosen, first),
        _ if a.reverse_strips => strips_reversed(&scans, &chosen)?,
        _ => reversed(&chosen),
    };
    let how = Renumbering::new(&all, &wanted)?;
    for (from, to) in how.changes() {
        r.line(format!("  frame {from} -> {to}"));
    }
    if how.is_empty() {
        r.line("Every frame has its number already".to_string());
    } else if a.dry_run {
        r.line("Nothing changed (--dry-run)".to_string());
    } else {
        apply(dir, &how)?;
        r.line(format!("{} frames renumbered; positives already exported keep their names", how.changes().len()));
    }
    Ok(())
}

/// [`resume`], told to `r` when there was something to end.
pub(crate) fn resume_telling(dir: &Path, r: &dyn crate::progress::Report) -> Result<()> {
    if resume(dir)? {
        r.line(format!("{}: a renumbering of the frames cut short was ended", dir.display()));
    }
    Ok(())
}

/// Which way a renumbering cut short is taken up: its scans on their way out
/// of their names, or into the new ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Out,
    In,
}

/// A renumbering under way: all that ending it takes.
#[derive(Debug, Clone, PartialEq)]
struct Journal {
    step: Step,
    how: Renumbering,
    /// How many were done before it.
    before: usize,
    /// The files renamed, by name: the old one, the new one.
    files: Vec<(String, String)>,
    /// The new texts of the roll's two files.
    settings: Option<String>,
    info: Option<String>,
}

impl Journal {
    fn write(&self, dir: &Path) -> Result<()> {
        let mut t = self.how.to_table();
        t.insert("step".into(), toml::Value::String(if self.step == Step::Out { "out" } else { "in" }.into()));
        t.insert("before".into(), toml::Value::Integer(self.before as i64));
        let pair = |(a, b): &(String, String)| toml::Value::Array(vec![a.clone().into(), b.clone().into()]);
        t.insert("files".into(), toml::Value::Array(self.files.iter().map(pair).collect()));
        for (key, text) in [("settings", &self.settings), ("info", &self.info)] {
            if let Some(text) = text {
                t.insert(key.into(), toml::Value::String(text.clone()));
            }
        }
        write_inside(dir, JOURNAL, &t.to_string())
    }

    /// The journal of `dir`'s roll, if a renumbering was cut short; it may
    /// come from elsewhere, and names only scans of this folder.
    fn read(dir: &Path) -> Result<Option<Journal>> {
        let path = dir.join(JOURNAL);
        if path.symlink_metadata().is_err() {
            return Ok(None);
        }
        files::inside(dir, &path)?;
        refuse_links(dir)?;
        let read = || -> Result<Journal> {
            let t: toml::Table = std::fs::read_to_string(&path)?.parse()?;
            let how = Renumbering::of_table(&t)?;
            let step = match t.get("step").and_then(|v| v.as_str()) {
                Some("out") => Step::Out,
                Some("in") => Step::In,
                _ => bail!("`step` is missing"),
            };
            let before = t.get("before").and_then(|v| v.as_integer()).and_then(|n| usize::try_from(n).ok()).context("`before` is missing")?;
            let mut pairs = Vec::new();
            for v in t.get("files").and_then(|v| v.as_array()).context("`files` is missing")? {
                let names: Vec<&str> = v.as_array().into_iter().flatten().filter_map(|n| n.as_str()).collect();
                let [old, new] = names[..] else { bail!("`files` is not a list of two names") };
                let number = of_a_scan(old).with_context(|| format!("{old}: not a scan"))?;
                if new_name(old, how.of(number)).as_deref() != Some(new) {
                    bail!("{old} does not become {new}");
                }
                pairs.push((old.to_string(), new.to_string()));
            }
            let text = |key: &str| t.get(key).and_then(|v| v.as_str()).map(str::to_string);
            let j = Journal { step, how, before, files: pairs, settings: text("settings"), info: text("info") };
            check_texts(j.settings.as_deref(), j.info.as_deref())?;
            Ok(j)
        };
        read().map(Some).with_context(|| format!("a renumbering was cut short, and {} cannot be read to end it: give the scans named `.*{AWAY}` their names back, then remove that file", path.display()))
    }
}

/// Write `name`, a file of plenka's own in the roll's folder.
pub(crate) fn write_inside(dir: &Path, name: &str, text: &str) -> Result<()> {
    let path = dir.join(name);
    files::inside(dir, &path)?;
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).with_context(|| format!("create {}", d.display()))?;
    }
    crate::atomic::write(&path, text)
}

/// The frame number of a scan's file name, or of its infrared pass's or raw file's; none
/// for a path.
pub(crate) fn of_a_scan(name: &str) -> Option<u32> {
    if name.contains(['/', '\\', ':']) {
        return None;
    }
    let scan = name.strip_suffix("-ir.tiff").or(name.strip_suffix("-raw.dng")).map_or_else(|| name.to_string(), |stem| format!("{stem}.tiff"));
    files::scan_number(Path::new(&scan))
}

/// The name of file `name` (a scan, an infrared pass, a raw file) as frame `n`'s.
pub(crate) fn new_name(name: &str, n: u32) -> Option<String> {
    let (stem, end) = ["-ir.tiff", "-raw.dng", ".tiff", ".tif"].iter().find_map(|end| Some((name.strip_suffix(end)?, end)))?;
    let head = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    Some(format!("{head}{n:02}{end}"))
}

/// The files' texts, checked as plenka reads them.
fn check_texts(settings: Option<&str>, info: Option<&str>) -> Result<()> {
    if let Some(s) = settings {
        crate::settings_file::SettingsFile::parse(s, crate::settings_file::FILE_NAME)?;
    }
    if let Some(s) = info {
        crate::roll::Roll::parse(s, crate::roll::FILE_NAME)?;
    }
    Ok(())
}

fn away(dir: &Path, new: &str) -> PathBuf {
    dir.join(format!(".{new}{AWAY}"))
}

fn there(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Whether a renumbering of the roll in `dir` was cut short, and not ended.
pub fn pending(dir: &Path) -> bool {
    there(&dir.join(JOURNAL))
}

/// Refuse the roll's two files when they are links: what they lead to is not
/// this roll's alone, and a roll received from someone may lead anywhere.
fn refuse_links(dir: &Path) -> Result<()> {
    for path in [crate::settings_file::FILE_NAME, crate::roll::FILE_NAME].map(|n| dir.join(n)) {
        if path.is_symlink() {
            bail!("{}: a link; other rolls may share it, and their frames would be renumbered too. Replace the link by the file", path.display());
        }
    }
    Ok(())
}

/// Rename a file, never over another (but one made between the look and the
/// rename: the system has no call for both everywhere).
fn rename(from: &Path, to: &Path) -> Result<()> {
    if there(to) {
        bail!("{} already exists", to.display());
    }
    std::fs::rename(from, to).with_context(|| format!("rename {} to {}", from.display(), to.display()))
}

/// Renumber the roll in `dir`: its scans, its settings and information, all
/// or nothing. Refused, nothing touched, where it cannot be done whole.
pub fn apply(dir: &Path, how: &Renumbering) -> Result<()> {
    resume(dir)?;
    if how.is_empty() {
        return Ok(());
    }
    let scans = files::roll_scans(dir);
    if scans.iter().map(|(n, _)| *n).ne(how.frames.iter().copied()) {
        bail!("the scans in {} are no longer those that were numbered: open the roll again", dir.display());
    }
    let mut renamed = Vec::new();
    for (n, path) in scans.iter().filter(|(n, _)| how.of(*n) != *n) {
        for p in files::frame_files(path) {
            let old = p.file_name().and_then(|f| f.to_str()).with_context(|| format!("{}: not a name plenka can change", p.display()))?;
            let new = new_name(old, how.of(*n)).with_context(|| format!("{old}: not a scan's name"))?;
            renamed.push((old.to_string(), new));
        }
    }
    // Free, or freed: an infrared pass left alone under a new number would
    // be taken for the frame's.
    let leaving: BTreeSet<&str> = renamed.iter().map(|(old, _)| old.as_str()).collect();
    for (_, new) in &renamed {
        let new = dir.join(new);
        for p in [files::ir_path(&new), files::raw_path(&new), new] {
            if there(&p) && !p.file_name().and_then(|f| f.to_str()).is_some_and(|f| leaving.contains(f)) {
                bail!("{} already exists: move it away first", p.display());
            }
        }
    }
    if let Some((_, new)) = renamed.iter().find(|(_, new)| there(&away(dir, new))) {
        bail!("{} already exists: move it away first", away(dir, new).display());
    }
    refuse_links(dir)?;
    let read = |name: &str| -> Result<Option<String>> {
        let path = dir.join(name);
        if !path.exists() {
            return Ok(None);
        }
        std::fs::read_to_string(&path).map(Some).with_context(|| format!("read {}", path.display()))
    };
    let (settings, info) = (read(crate::settings_file::FILE_NAME)?, read(crate::roll::FILE_NAME)?);
    check_texts(settings.as_deref(), info.as_deref())?;
    let new = |old: &Option<String>, f: &dyn Fn(&str) -> Result<String>| old.as_deref().map(f).transpose();
    let journal = Journal { step: Step::Out, how: how.clone(), before: done(dir)?.len(), files: renamed, settings: new(&settings, &|t| how.settings(t))?, info: new(&info, &|t| how.info(t))? };
    check_texts(journal.settings.as_deref(), journal.info.as_deref())?;
    journal.write(dir)?;
    let out = go_out(dir, &journal).and_then(|()| Journal { step: Step::In, ..journal.clone() }.write(dir));
    if let Err(e) = out {
        go_back(dir, &journal, settings.as_deref(), info.as_deref()).with_context(|| format!("{e:#}; and going back failed: open the roll again to end the renumbering"))?;
        return Err(e.context("nothing was renumbered"));
    }
    come_in(dir, &journal)
}

/// End a renumbering of the roll in `dir` that was cut short (a crash, a
/// power cut); whether there was one.
pub fn resume(dir: &Path) -> Result<bool> {
    let Some(journal) = Journal::read(dir)? else { return Ok(false) };
    if journal.step == Step::Out {
        go_out(dir, &journal)?;
        Journal { step: Step::In, ..journal.clone() }.write(dir)?;
    }
    come_in(dir, &journal)?;
    Ok(true)
}

/// The scans out of their names, the new texts written; again from where it
/// stopped.
fn go_out(dir: &Path, j: &Journal) -> Result<()> {
    for (old, new) in &j.files {
        let (from, to) = (dir.join(old), away(dir, new));
        // No scan has its new name yet: one with the old name is still to move.
        if there(&from) || !there(&to) {
            rename(&from, &to)?;
        }
    }
    write_texts(dir, j.settings.as_deref(), j.info.as_deref())
}

fn write_texts(dir: &Path, settings: Option<&str>, info: Option<&str>) -> Result<()> {
    for (name, text) in [(crate::settings_file::FILE_NAME, settings), (crate::roll::FILE_NAME, info)] {
        let path = dir.join(name);
        // Not where it says so already: a read-only one, which stopped the
        // work, does not stop going back too.
        if let Some(text) = text.filter(|t| !std::fs::read_to_string(&path).is_ok_and(|now| now == *t)) {
            crate::atomic::write_in_roll(&path, text)?;
        }
    }
    Ok(())
}

/// Undo [`go_out`], wherever it stopped.
fn go_back(dir: &Path, j: &Journal, settings: Option<&str>, info: Option<&str>) -> Result<()> {
    for (old, new) in &j.files {
        let (from, to) = (away(dir, new), dir.join(old));
        if there(&from) {
            rename(&from, &to)?;
        }
    }
    write_texts(dir, settings, info)?;
    remove_journal(dir)
}

/// The scans into their new names, the renumbering kept in the log.
fn come_in(dir: &Path, j: &Journal) -> Result<()> {
    for (_, new) in &j.files {
        let (from, to) = (away(dir, new), dir.join(new));
        if there(&from) || !there(&to) {
            rename(&from, &to)?;
        }
    }
    let mut all = done(dir)?;
    if all.len() == j.before {
        all.push(j.how.clone());
        let mut t = toml::Table::new();
        t.insert("renumbered".into(), toml::Value::Array(all.iter().map(|r| toml::Value::Table(r.to_table())).collect()));
        write_inside(dir, LOG, &t.to_string())?;
    }
    remove_journal(dir)
}

fn remove_journal(dir: &Path) -> Result<()> {
    let path = dir.join(JOURNAL);
    std::fs::remove_file(&path).with_context(|| format!("remove {}", path.display()))
}

#[cfg(test)]
mod tests;
