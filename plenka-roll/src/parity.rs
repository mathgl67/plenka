// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A roll's raw scans protected from what time does to disks: parity kept
//! beside them, from which blocks that went bad can be made again.
//!
//! The files are PAR2 (Parity Volume Set 2.0, 2003), written from its
//! specification: any PAR2 program checks and repairs a roll with them,
//! without plenka. `scans.par2`, the index, has the checksums;
//! `scans.vol000+N.par2` has them too, and the N recovery blocks. The
//! settings, which change, are not protected.
//!
//! [`protect`] makes the parity, after checking the scans against the one
//! there was: damage must not be taken for what the scans are. [`verify`]
//! checks them; [`repair`] makes again those damaged or missing, and keeps
//! the damaged ones.

mod create;
mod gf;
mod packet;
mod repair;
mod verify;

use crate::progress::{Cancelled, Event, Report};
use crate::renumber::{of_a_scan, parse_frames, Ranges};
use crate::{files, perf, renumber, room};
use anyhow::{bail, Context, Result};
use create::Plan;
use std::collections::BTreeMap;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use verify::Found;
pub use verify::{Check, Checked, State};

/// The index's name.
const INDEX: &str = "scans.par2";
/// How the volume's begins.
const VOLUME: &str = "scans.vol";

/// What is read at once, bytes.
const BATCH: u64 = 64 << 20;
/// A disk's sector: what it cannot read, it cannot by this much.
const SECTOR: u64 = 4096;

/// Where bytes are read from: a file, or, in the tests, a failing disk.
trait Source {
    /// Fill `buf` with what is at `offset`.
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()>;
}

impl Source for std::fs::File {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        self.seek(SeekFrom::Start(offset))?;
        self.read_exact(buf)
    }
}

/// Open a file: what reads it, and its length.
type Open<'a> = dyn Fn(&Path) -> io::Result<(Box<dyn Source>, u64)> + Sync + 'a;

fn open(path: &Path) -> io::Result<(Box<dyn Source>, u64)> {
    // Asked first: opening a pipe waits for the other end.
    let m = std::fs::metadata(path)?;
    if !m.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file"));
    }
    let (f, length) = (std::fs::File::open(path)?, m.len());
    Ok((Box::new(f), length))
}

/// How much parity: `--parity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Amount {
    /// 10% of the scans' size, and no less than [`Amount::Frame`].
    Usual,
    /// Of the scans' size.
    Percent(u32),
    /// What makes the largest frame again, lost whole.
    Frame,
}

/// `--parity`: `usual`, `frame`, `10` or `10%`.
pub fn parse_amount(s: &str) -> std::result::Result<Amount, String> {
    match s {
        "usual" => return Ok(Amount::Usual),
        "frame" => return Ok(Amount::Frame),
        _ => {}
    }
    let percent = s.strip_suffix('%').unwrap_or(s).trim().parse().ok().filter(|p| (1..=100).contains(p));
    percent.map(Amount::Percent).ok_or_else(|| format!("{s}: expected a percentage, 1 to 100, \"frame\" or \"usual\""))
}

/// `plenka protect`.
#[derive(clap::Args, Debug, Clone)]
pub struct ProtectArgs {
    /// The roll's folder
    pub roll: PathBuf,
    /// How much parity: a percentage of the scans' size; `frame`, enough to
    /// make the largest frame again; or `usual`, 10% and no less than `frame`
    #[arg(long, value_name = "PERCENT", default_value = "usual", value_parser = parse_amount)]
    pub parity: Amount,
    /// Frames whose scans you changed or removed yourself since they were
    /// protected: 1-6,9
    #[arg(long, value_name = "FRAMES", value_parser = parse_frames)]
    pub accept: Option<Ranges>,
}

/// `plenka verify`.
#[derive(clap::Args, Debug, Clone)]
pub struct VerifyArgs {
    /// The roll's folder
    pub roll: PathBuf,
}

/// `plenka repair`.
#[derive(clap::Args, Debug, Clone)]
pub struct RepairArgs {
    /// The roll's folder
    pub roll: PathBuf,
}

/// The steps of the work on a roll's parity, each with its progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The scans read and compared.
    Check,
    /// The parity computed.
    Protect,
    /// Lost blocks made again.
    Repair,
    /// The roll checked once repaired.
    Recheck,
}

impl std::fmt::Display for Step {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Step::Check => "Checking the scans against their parity",
            Step::Protect => "Computing the parity",
            Step::Repair => "Making again what is lost",
            Step::Recheck => "Checking the scans once repaired",
        })
    }
}

/// The progress of a step told, and whether to stop asked.
struct Progress<'a> {
    done: u64,
    total: u64,
    r: &'a dyn Report,
}

impl<'a> Progress<'a> {
    fn new(step: Step, total: u64, r: &'a dyn Report) -> Progress<'a> {
        r.event(Event::Parity(step));
        Progress { done: 0, total, r }
    }

    /// So many bytes more.
    fn add(&mut self, bytes: u64) -> Result<()> {
        if self.r.cancelled() {
            bail!(Cancelled);
        }
        self.done = (self.done + bytes).min(self.total);
        self.r.event(Event::Transfer { got: self.done, total: self.total });
        Ok(())
    }
}

/// What came of the work on a roll's parity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Checked: how all is.
    Checked(Check),
    /// So many files are protected already, as asked.
    Already(usize),
    /// New parity protects so many files; `unchecked`: too little was left
    /// of the former to tell whether they are what they were.
    Protected { files: usize, unchecked: bool },
    /// Not protected: scans are not what they were.
    Refused(Check),
    /// Nothing to repair among so many files.
    Whole(usize),
    /// Files made again, and the names the damaged ones have now; `stale`:
    /// the parity is not that of the roll as it is.
    Repaired { files: Vec<String>, kept: Vec<String>, stale: bool },
    /// Not repaired, nothing changed: more is lost than there is parity.
    TooMuch(Check),
}

/// What a glance at a roll's parity says, no scan read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// There is none.
    Unprotected,
    /// It is of the scans there are, by their names, lengths and beginnings.
    Current,
    /// So many scans are new to it, and so many it knows are no longer
    /// there as they were (or the parity itself is no longer whole).
    Stale { new: usize, gone: usize },
}

/// When a roll's scans were last found intact, in its folder.
const INTACT: &str = ".plenka/intact.toml";

/// When the scans of the roll in `dir` were last found intact, seconds since
/// 1970.
pub fn last_intact(dir: &Path) -> Option<u64> {
    let path = dir.join(INTACT);
    // A roll received from someone may hold anything there.
    if !std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() < 1000) {
        return None;
    }
    let t: toml::Table = std::fs::read_to_string(path).ok()?.parse().ok()?;
    t.get("time")?.as_integer()?.try_into().ok()
}

/// Keep that they are now. A roll on a disk that is only read is checked all
/// the same.
fn found_intact(dir: &Path, r: &dyn Report) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let text = format!("# When plenka last found the raw scans intact, seconds since 1970.\ntime = {now}\n");
    if let Err(e) = renumber::write_inside(dir, INTACT, &text) {
        r.line(format!("The date of this check is not kept: {e:#}"));
    }
}

/// The largest index looked at by [`standing`]: those plenka writes are
/// under 1 MB.
const LARGEST_INDEX: u64 = 16 << 20;

/// What a parity costs, and what it is worth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cost {
    /// On the disk, without the checksums.
    pub bytes: u64,
    /// How many times it makes the largest frame again.
    pub frames: usize,
}

/// What parity for the roll in `dir` costs; None: it cannot be made.
pub fn cost(dir: &Path, amount: Amount) -> Option<Cost> {
    let sizes: Vec<(u32, u64)> = scans(dir).iter().filter_map(|(n, p)| Some((*n, std::fs::metadata(p).ok()?.len()))).collect();
    let (plan, frame) = (Plan::new(&sizes, amount).ok()?, Plan::new(&sizes, Amount::Frame).ok()?);
    Some(Cost { bytes: plan.size(), frames: plan.recovery / frame.recovery.max(1) })
}

/// How the parity in `dir` stands: its index read, and the beginning of
/// each scan (one scanned again often has the same size).
pub fn standing(dir: &Path) -> Standing {
    if !is_protected(dir) {
        return Standing::Unprotected;
    }
    let there: BTreeMap<String, _> = scans(dir).iter().map(|(_, p)| name_of(p)).map(|n| (n.clone(), verify::identity(dir, &n, &open))).collect();
    let index = dir.join(INDEX);
    let sane = std::fs::metadata(&index).is_ok_and(|m| m.len() <= LARGEST_INDEX);
    let set = sane.then(|| packet::read(&[index], &open, &mut |_| Ok(())).ok()?.pop()).flatten().filter(|_| !volumes(dir).is_empty());
    let known: BTreeMap<&str, _> = set.iter().flat_map(|(_, s)| s.files.values()).map(|f| (f.name.as_str(), Some((f.head, f.length)))).collect();
    let new = there.keys().filter(|n| !known.contains_key(n.as_str())).count();
    let gone = known.iter().filter(|(n, f)| there.get(**n) != Some(f)).count();
    if set.is_some() && (new, gone) == (0, 0) { Standing::Current } else { Standing::Stale { new, gone } }
}

/// The files of `dir` a parity protects: the scans, their infrared
/// passes and raw files, each with its frame.
fn scans(dir: &Path) -> Vec<(u32, PathBuf)> {
    files::roll_scans(dir).into_iter().flat_map(|(n, p)| files::frame_files(&p).into_iter().map(move |f| (n, f))).collect()
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// The parity's volumes in `dir`, each with the recovery blocks its name
/// says it has.
fn volumes(dir: &Path) -> Vec<(PathBuf, usize)> {
    let count = |name: &str| name.strip_prefix(VOLUME)?.strip_suffix(".par2")?.split_once('+')?.1.parse().ok();
    let mut v: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| Some((e.path(), count(e.file_name().to_str()?)?))).collect();
    v.sort();
    v
}

/// Whether `dir` has parity files.
pub fn is_protected(dir: &Path) -> bool {
    dir.join(INDEX).exists() || !volumes(dir).is_empty()
}

/// The parity in `dir`, and the recovery blocks it was made with; None when
/// too little is left of it to tell what it protects.
fn load(dir: &Path, open: &Open, p: &mut Progress) -> Result<Option<(packet::Set, usize)>> {
    let volumes = volumes(dir);
    let index = dir.join(INDEX);
    let paths: Vec<PathBuf> = std::iter::once(index).chain(volumes.iter().map(|v| v.0.clone())).collect();
    // Two sets when writing a new one was cut short: the one with blocks.
    let set = packet::read(&paths, open, &mut |n| p.add(n))?.into_iter().map(|(_, s)| s).max_by_key(|s| s.recovery.len());
    let Some(set) = set else { return Ok(None) };
    let of_set = |p: &Path| set.recovery.is_empty() || set.recovery.values().any(|(r, _)| r.file == p);
    let made = volumes.iter().filter(|v| of_set(&v.0)).map(|v| v.1).sum();
    Ok(Some((set, made)))
}

/// The bytes a check of `dir` reads: its parity and its scans.
fn to_check(dir: &Path) -> u64 {
    let parity = volumes(dir).into_iter().map(|v| v.0).chain([dir.join(INDEX)]);
    parity.chain(scans(dir).into_iter().map(|s| s.1)).filter_map(|p| Some(std::fs::metadata(p).ok()?.len())).sum()
}

/// [`load`], or why it cannot be.
fn load_some(dir: &Path, open: &Open, p: &mut Progress) -> Result<(packet::Set, usize)> {
    if !is_protected(dir) {
        bail!("{}: no parity there; make it with plenka protect", dir.display());
    }
    load(dir, open, p)?.with_context(|| format!("{}: too little is left of the parity to check the scans with", dir.display()))
}

fn check(dir: &Path, set: &packet::Set, made: usize, open: &Open, p: &mut Progress) -> Result<(Check, Vec<Found>)> {
    let _stage = perf::stage("parity check", 0);
    let scans: Vec<String> = scans(dir).iter().map(|(_, p)| name_of(p)).collect();
    // An infrared pass or a raw file whose scan is missing is still there.
    let alone = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| (n.ends_with("-ir.tiff") || n.ends_with("-raw.dng")) && of_a_scan(n).is_some() && !scans.contains(n));
    let names: Vec<String> = scans.iter().cloned().chain(alone).collect();
    let (mut c, found) = verify::verify(dir, &names, set, made, open, p)?;
    // Alone, it is not one to protect.
    c.unprotected.retain(|n| scans.contains(n));
    Ok((c, found))
}

fn roll_folder(dir: &Path, r: &dyn Report) -> Result<()> {
    if !dir.is_dir() {
        bail!("{}: not a roll's folder", dir.display());
    }
    renumber::resume_telling(dir, r)
}

/// A line on each file that is not as it was, under its name.
fn tell(c: &Check, r: &dyn Report) {
    for f in &c.files {
        let now = f.now.as_ref().map(|n| format!(", now {n}")).unwrap_or_default();
        match f.state {
            State::Intact if f.now.is_some() => r.line(format!("  {}{now}: intact", f.name)),
            State::Intact => {}
            State::Damaged(0) => r.line(format!("  {}{now}: DAMAGED, bytes added at its end", f.name)),
            State::Damaged(n) if n == f.blocks => r.line(format!("  {}{now}: DAMAGED, or replaced: none of its {n} blocks is left", f.name)),
            State::Damaged(n) => r.line(format!("  {}{now}: DAMAGED, {n} of its {} blocks", f.name, f.blocks)),
            State::Missing => r.line(format!("  {}: MISSING", f.name)),
        }
    }
    for n in &c.unprotected {
        r.line(format!("  {n}: not protected yet"));
    }
}

/// Files, blocks, counted.
fn count_text(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn files_text(n: usize) -> String {
    count_text(n, "file")
}

/// The day of a time (seconds since 1970), in UTC: `2026-12-27`.
pub fn day(time: u64) -> String {
    let t = std::time::UNIX_EPOCH.checked_add(std::time::Duration::from_secs(time));
    t.map(crate::tiff::exif_date).unwrap_or_default().chars().take(10).map(|c| if c == ':' { '-' } else { c }).collect()
}

/// The scans of the roll in `dir` checked, told to `r`.
pub fn verify_roll(dir: &Path, r: &dyn Report) -> Result<Outcome> {
    roll_folder(dir, r)?;
    let p = &mut Progress::new(Step::Check, to_check(dir), r);
    let (set, made) = load_some(dir, &open, p)?;
    let (c, _) = check(dir, &set, made, &open, p)?;
    tell(&c, r);
    r.line(format!("{} of {} intact, {} of {} parity blocks", c.files.len() - c.wrong().count(), files_text(c.files.len()), c.recovery, c.recovery_made));
    if c.wrong().next().is_none() {
        found_intact(dir, r);
    } else if let Some(t) = last_intact(dir) {
        r.line(format!("All were intact on {} (UTC)", day(t)));
    }
    Ok(Outcome::Checked(c))
}

/// `plenka verify`: an error when the scans, or their parity, are not as
/// they were.
pub fn verify(a: &VerifyArgs, r: &dyn Report) -> Result<()> {
    let Outcome::Checked(c) = verify_roll(&a.roll, r)? else { return Ok(()) };
    let wrong = c.wrong().count();
    if wrong > 0 {
        let (lost, have) = (count_text(c.lost(), "block"), c.recovery);
        let end = if c.repairable() {
            format!("can be repaired: {lost} lost, {have} of parity (plenka repair)")
        } else {
            format!("too much is lost to repair it all: {lost}, {have} of parity; look for a backup")
        };
        bail!("{} damaged or missing; {end}", files_text(wrong));
    }
    if c.recovery < c.recovery_made {
        bail!("the scans are intact, their parity is damaged: make it again with plenka protect");
    }
    if !c.unprotected.is_empty() {
        r.line("Protect the new scans too: plenka protect".to_string());
    }
    Ok(())
}

/// `plenka protect`: an error when it is refused.
pub fn protect(a: &ProtectArgs, r: &dyn Report) -> Result<()> {
    if let Outcome::Refused(c) = protect_roll(&a.roll, a.parity, a.accept.as_ref(), r)? {
        bail!("not protected again: the damage would be kept. Repair the scans first{}, or, for frames you changed or removed yourself, give --accept with their numbers", if c.repairable() { " (plenka repair)" } else { "" });
    }
    Ok(())
}

/// The scans of the roll in `dir` checked against the parity there is, then
/// new parity made if it does not protect all of them as asked. Refused when
/// a scan is not what it was, but for the frames `accept`ed.
pub fn protect_roll(dir: &Path, amount: Amount, accept: Option<&Ranges>, r: &dyn Report) -> Result<Outcome> {
    roll_folder(dir, r)?;
    let scans = scans(dir);
    if scans.is_empty() {
        bail!("{}: no scans there", dir.display());
    }
    let length = |p: &Path| std::fs::metadata(p).map(|m| m.len()).with_context(|| format!("read {}", p.display()));
    let sizes = scans.iter().map(|(n, p)| Ok((*n, length(p)?))).collect::<Result<Vec<_>>>()?;
    if let Some((_, (_, p))) = sizes.iter().zip(&scans).find(|(s, _)| s.1 == 0) {
        bail!("{} is empty", p.display());
    }
    let plan = Plan::new(&sizes, amount)?;
    let mut unchecked = false;
    if is_protected(dir) {
        match compared(dir, plan, accept, r)? {
            Compared::Same => {
                r.line(format!("{} protected already, and intact", files_text(scans.len())));
                found_intact(dir, r);
                return Ok(Outcome::Already(scans.len()));
            }
            Compared::Damaged(c) => return Ok(Outcome::Refused(c)),
            Compared::Other => {}
            Compared::Unreadable => unchecked = true,
        }
    }
    room::check(&dir.join(INDEX), plan.size())?;
    let total: u64 = sizes.iter().map(|s| s.1).sum();
    r.line(format!("{} to protect, {:.0} MB: {} blocks of {} KiB, {} of parity", files_text(scans.len()), total as f64 / 1e6, plan.blocks, plan.block >> 10, plan.recovery));
    let old = volumes(dir);
    let count = scans.len();
    let paths: Vec<PathBuf> = scans.into_iter().map(|s| s.1).collect();
    let _stage = perf::stage("parity", 0);
    let written = create::create(dir, &paths, plan, r)?;
    // Once the new parity is whole.
    for (p, _) in old.iter().filter(|(p, _)| !written.contains(&name_of(p))) {
        std::fs::remove_file(p).with_context(|| format!("remove {}", p.display()))?;
    }
    r.line(format!("Written: {}, {} ({:.0} MB)", written[0], written[1], plan.size() as f64 / 1e6));
    // What they are to be from now on; but not known to be what they were.
    if !unchecked {
        found_intact(dir, r);
    }
    Ok(Outcome::Protected { files: count, unchecked })
}

/// The memory a repair takes for blocks, bytes.
const MEMORY: u64 = 1 << 30;

/// `plenka repair`: an error when too much is lost.
pub fn repair(a: &RepairArgs, r: &dyn Report) -> Result<()> {
    if let Outcome::TooMuch(c) = repair_roll(&a.roll, r)? {
        bail!("too much is lost to repair the scans: {}, {} of parity; nothing was changed; look for a backup", count_text(c.lost(), "block"), c.recovery);
    }
    Ok(())
}

/// The scans of the roll in `dir` damaged or missing made again.
pub fn repair_roll(dir: &Path, r: &dyn Report) -> Result<Outcome> {
    roll_folder(dir, r)?;
    repair_within(dir, MEMORY, &open, r)
}

fn repair_within(dir: &Path, memory: u64, open: &Open, r: &dyn Report) -> Result<Outcome> {
    let p = &mut Progress::new(Step::Check, to_check(dir), r);
    let (set, made) = load_some(dir, open, p)?;
    take_repaired(dir, &set, r)?;
    let (c, found) = check(dir, &set, made, open, p)?;
    tell(&c, r);
    if c.wrong().next().is_none() {
        r.line(format!("{} intact: nothing to repair", files_text(c.files.len())));
        found_intact(dir, r);
        return Ok(Outcome::Whole(c.files.len()));
    }
    if !c.repairable() {
        return Ok(Outcome::TooMuch(c));
    }
    // Those to make again, in the set's order, each with its name now.
    let names = NamesNow::new(dir, &c)?;
    let mut files = Vec::new();
    for (i, (id, f)) in set.ids.iter().zip(&found).enumerate() {
        let name = &set.files[id].name;
        if c.wrong().any(|x| x.name == *name) {
            files.push((i, f.now.clone().map_or_else(|| names.of(name), Ok)?));
        }
    }
    for (i, name) in files.iter().filter(|(i, _)| found[*i].now.is_none()) {
        if dir.join(name).symlink_metadata().is_ok() || files.iter().any(|(j, n)| j != i && n == name) {
            bail!("{name} is to be made again, but another file has its name: move it away first");
        }
    }
    let size = files.iter().map(|(i, _)| set.files[&set.ids[*i]].length).sum::<u64>() + c.lost() as u64 * set.block;
    room::check(&dir.join(INDEX), size)?;
    {
        let _stage = perf::stage("parity repair", 0);
        repair::Repair { dir, set: &set, found: &found, open, memory, r }.run(&files)?;
    }
    // All made and checked: each takes its place.
    let mut aside = Vec::new();
    for (i, name) in &files {
        let kept = found[*i].now.is_some().then(|| put_aside(dir, name)).transpose()?;
        take_place(dir, name)?;
        aside.extend(kept.clone());
        r.line(match kept {
            Some(k) => format!("  {name}: repaired; the damaged one is kept as {k}"),
            None => format!("  {name}: made again"),
        });
    }
    // Under the names they have now (from the system's memory as a rule: the
    // disk itself is not proved).
    let (c, _) = check(dir, &set, made, open, &mut Progress::new(Step::Recheck, to_check(dir), r))?;
    if c.wrong().next().is_some() {
        tell(&c, r);
        bail!("the scans repaired do not read back as they were: this disk is not to be trusted, copy the roll to another");
    }
    r.line(format!("{} repaired, all {} intact", files_text(files.len()), c.files.len()));
    found_intact(dir, r);
    let stale = c.recovery < c.recovery_made || !c.unprotected.is_empty() || c.files.iter().any(|f| f.now.is_some());
    if stale {
        r.line("The parity is no longer that of the whole roll as it is: make it again with plenka protect".to_string());
    }
    Ok(Outcome::Repaired { files: files.into_iter().map(|f| f.1).collect(), kept: aside, stale })
}

/// Files a repair cut short had made whole, and not put in their places:
/// those whose place is empty take it.
fn take_repaired(dir: &Path, set: &packet::Set, r: &dyn Report) -> Result<()> {
    let left = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(repair::REPAIRED)?.to_string()));
    for name in left.collect::<Vec<_>>() {
        // A frame's, of this set.
        let whole = |p: &Path| p.is_file() && !p.is_symlink() && std::fs::metadata(p).is_ok_and(|m| set.files.values().any(|f| f.length == m.len()));
        if of_a_scan(&name).is_some() && dir.join(&name).symlink_metadata().is_err() && whole(&repair::repaired(dir, &name)) {
            take_place(dir, &name)?;
            r.line(format!("  {name}: made whole by a repair cut short, put in its place"));
        }
    }
    Ok(())
}

/// The file made again takes its place, which is empty: a scan come there
/// meanwhile stays.
fn take_place(dir: &Path, name: &str) -> Result<()> {
    if dir.join(name).symlink_metadata().is_ok() {
        bail!("{name} came there while it was made again: left as it is; the one made again is {name}{}", repair::REPAIRED);
    }
    std::fs::rename(repair::repaired(dir, name), dir.join(name)).with_context(|| format!("rename {name}{} to {name}", repair::REPAIRED))
}

/// Rename the damaged file `name`, to a name that is not a scan's; which.
fn put_aside(dir: &Path, name: &str) -> Result<String> {
    let names = std::iter::once(format!("{name}.damaged")).chain((2..).map(|n| format!("{name}.damaged-{n}")));
    let kept = names.into_iter().find(|n| dir.join(n).symlink_metadata().is_err()).unwrap_or_default();
    std::fs::rename(dir.join(name), dir.join(&kept)).with_context(|| format!("rename {name} to {kept}"))?;
    Ok(kept)
}

/// The names that missing files would have now: the frames may have been
/// renumbered since they were protected.
struct NamesNow {
    /// The last renumberings, the oldest first: as many as explain the names
    /// of the files found. None: no number of them does.
    since: Option<Vec<renumber::Renumbering>>,
}

impl NamesNow {
    fn new(dir: &Path, c: &Check) -> Result<NamesNow> {
        let all = renumber::done(dir)?;
        let explains = |some: &[renumber::Renumbering]| {
            c.files.iter().filter(|f| f.state != State::Missing).all(|f| {
                let now = of_a_scan(f.now.as_ref().unwrap_or(&f.name));
                of_a_scan(&f.name).map(|n| some.iter().fold(n, |n, r| r.of(n))) == now
            })
        };
        let since = (0..=all.len()).rev().map(|i| &all[i..]).find(|some| explains(some)).map(<[_]>::to_vec);
        Ok(NamesNow { since })
    }

    fn of(&self, name: &str) -> Result<String> {
        let since = self.since.as_ref().with_context(|| format!("{name} is missing, and the frames were renamed since they were protected: plenka cannot tell its name now. Give the others their old names back, or repair a copy of the folder with par2 repair {INDEX}"))?;
        let n = of_a_scan(name).with_context(|| format!("{name}: not a scan's name"))?;
        let now = since.iter().fold(n, |n, r| r.of(n));
        if now == n {
            return Ok(name.to_string());
        }
        renumber::new_name(name, now).with_context(|| format!("{name}: not a scan's name"))
    }
}

/// The parity there is, beside what is to be made.
enum Compared {
    /// The same.
    Same,
    /// Another, of scans that are what they were, or accepted.
    Other,
    /// Too little of it is left to tell.
    Unreadable,
    /// Scans are not what they were.
    Damaged(Check),
}

fn compared(dir: &Path, plan: Plan, accept: Option<&Ranges>, r: &dyn Report) -> Result<Compared> {
    let p = &mut Progress::new(Step::Check, to_check(dir), r);
    let Some((set, made)) = load(dir, &open, p)? else {
        r.line("Too little is left of the parity there to check the scans with: it is made again from the scans as they are".to_string());
        return Ok(Compared::Unreadable);
    };
    if !set.creator.starts_with("plenka ") {
        bail!("{}: parity made by another program ({}): move its files away first", dir.join(INDEX).display(), set.creator);
    }
    let (c, _) = check(dir, &set, made, &open, p)?;
    let accepted = |f: &Checked| f.frame().is_some_and(|n| accept.is_some_and(|a| a.contains(n)));
    if c.wrong().any(|f| !accepted(f)) {
        tell(&c, r);
        return Ok(Compared::Damaged(c));
    }
    let index = !packet::read(&[dir.join(INDEX)], &open, &mut |_| Ok(()))?.is_empty();
    let named = c.wrong().next().is_none() && c.unprotected.is_empty() && c.files.iter().all(|f| f.now.is_none());
    let same = index && named && c.recovery == c.recovery_made && (set.block, c.recovery) == (plan.block, plan.recovery);
    Ok(if same { Compared::Same } else { Compared::Other })
}

#[cfg(test)]
mod tests;
