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
//! checks them.

mod create;
mod gf;
mod packet;
mod verify;

use crate::progress::Report;
use crate::renumber::{parse_frames, Ranges};
use crate::{files, perf, renumber, room};
use anyhow::{bail, Context, Result};
use create::Plan;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
pub use verify::{Check, Checked, State};

/// The index's name.
const INDEX: &str = "scans.par2";
/// How the volume's begins.
const VOLUME: &str = "scans.vol";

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
    let f = std::fs::File::open(path)?;
    let length = f.metadata()?.len();
    Ok((Box::new(f), length))
}

/// How much parity: `--parity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Amount {
    /// Of the scans' size.
    Percent(u32),
    /// What makes the largest frame again, lost whole.
    Frame,
}

/// `--parity`: `10`, `10%` or `frame`.
pub fn parse_amount(s: &str) -> std::result::Result<Amount, String> {
    if s == "frame" {
        return Ok(Amount::Frame);
    }
    let percent = s.strip_suffix('%').unwrap_or(s).trim().parse().ok().filter(|p| (1..=100).contains(p));
    percent.map(Amount::Percent).ok_or_else(|| format!("{s}: expected a percentage, 1 to 100, or \"frame\""))
}

/// `plenka protect`.
#[derive(clap::Args, Debug, Clone)]
pub struct ProtectArgs {
    /// The roll's folder
    pub roll: PathBuf,
    /// How much parity: a percentage of the scans' size, or `frame`, enough
    /// to make the largest frame again
    #[arg(long, value_name = "PERCENT", default_value = "10", value_parser = parse_amount)]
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

/// The files of `dir` a parity protects: the scans and their infrared
/// passes, each with its frame.
fn scans(dir: &Path) -> Vec<(u32, PathBuf)> {
    files::roll_scans(dir).into_iter().flat_map(|(n, p)| files::frame_files(&p).into_iter().map(move |f| (n, f))).collect()
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// The frame a protected file was of.
fn frame_of(name: &str) -> Option<u32> {
    let scan = name.strip_suffix("-ir.tiff").map(|s| format!("{s}.tiff"));
    files::scan_number(Path::new(scan.as_deref().unwrap_or(name)))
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
fn load(dir: &Path, open: &Open) -> Option<(packet::Set, usize)> {
    let volumes = volumes(dir);
    let index = dir.join(INDEX);
    let paths: Vec<PathBuf> = std::iter::once(index).chain(volumes.iter().map(|v| v.0.clone())).collect();
    // Two sets when writing a new one was cut short: the one with blocks.
    let set = packet::read(&paths, open).into_iter().map(|(_, s)| s).max_by_key(|s| s.recovery.len())?;
    let of_set = |p: &Path| set.recovery.is_empty() || set.recovery.values().any(|(r, _)| r.file == p);
    let made = volumes.iter().filter(|v| of_set(&v.0)).map(|v| v.1).sum();
    Some((set, made))
}

fn check(dir: &Path, set: &packet::Set, made: usize, open: &Open, r: &dyn Report) -> Result<Check> {
    let _stage = perf::stage("parity check", 0);
    let names: Vec<String> = scans(dir).iter().map(|(_, p)| name_of(p)).collect();
    verify::verify(dir, &names, set, made, open, r)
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

/// How to repair the scans `c` found damaged.
fn repair_text(c: &Check) -> String {
    let names = if c.files.iter().any(|f| f.now.is_some()) { "; on a copy: it gives the frames renumbered since their old numbers back" } else { "" };
    format!("par2 repair {INDEX}, in the roll's folder{names}")
}

/// `plenka verify`: how the scans are, told to `r`; an error when they, or
/// their parity, are not as they were.
pub fn verify(a: &VerifyArgs, r: &dyn Report) -> Result<Check> {
    let dir = &a.roll;
    roll_folder(dir, r)?;
    if !is_protected(dir) {
        bail!("{}: no parity there; make it with plenka protect", dir.display());
    }
    let (set, made) = load(dir, &open).with_context(|| format!("{}: too little is left of the parity to check the scans with", dir.display()))?;
    let c = check(dir, &set, made, &open, r)?;
    tell(&c, r);
    let intact = c.files.iter().filter(|f| f.state == State::Intact).count();
    r.line(format!("{} of {} intact, {} of {} parity blocks", intact, files_text(c.files.len()), c.recovery, c.recovery_made));
    if intact < c.files.len() {
        let (lost, have) = (c.lost(), c.recovery);
        let end = if c.repairable() {
            format!("can be repaired: {} lost, {have} of parity ({})", count_text(lost, "block"), repair_text(&c))
        } else {
            format!("too much is lost to repair it all: {}, {have} of parity; look for a backup", count_text(lost, "block"))
        };
        bail!("{} damaged or missing; {end}", files_text(c.files.len() - intact));
    }
    if c.recovery < c.recovery_made {
        bail!("the scans are intact, their parity is damaged: make it again with plenka protect");
    }
    if !c.unprotected.is_empty() {
        r.line("Protect the new scans too: plenka protect".to_string());
    }
    Ok(c)
}

/// `plenka protect`: the scans checked against the parity there is, then
/// new parity made if it does not protect all of them as asked.
pub fn protect(a: &ProtectArgs, r: &dyn Report) -> Result<()> {
    let dir = &a.roll;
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
    let plan = Plan::new(&sizes, a.parity)?;
    if is_protected(dir) && still_good(dir, plan, a.accept.as_ref(), r)? {
        r.line(format!("{} protected already, and intact", files_text(scans.len())));
        return Ok(());
    }
    room::check(&dir.join(INDEX), plan.size())?;
    let total: u64 = sizes.iter().map(|s| s.1).sum();
    r.line(format!("{} to protect, {:.0} MB: {} blocks of {} KiB, {} of parity", files_text(scans.len()), total as f64 / 1e6, plan.blocks, plan.block >> 10, plan.recovery));
    let old = volumes(dir);
    let paths: Vec<PathBuf> = scans.into_iter().map(|s| s.1).collect();
    let _stage = perf::stage("parity", 0);
    let written = create::create(dir, &paths, plan, r)?;
    // Once the new parity is whole.
    for (p, _) in old.iter().filter(|(p, _)| !written.contains(&name_of(p))) {
        std::fs::remove_file(p).with_context(|| format!("remove {}", p.display()))?;
    }
    r.line(format!("Written: {}, {} ({:.0} MB)", written[0], written[1], plan.size() as f64 / 1e6));
    Ok(())
}

/// Whether the parity in `dir` is what `plan` would make. Refused when a
/// scan is not what it was, but for the frames `accept`ed.
fn still_good(dir: &Path, plan: Plan, accept: Option<&Ranges>, r: &dyn Report) -> Result<bool> {
    let Some((set, made)) = load(dir, &open) else {
        r.line("Too little is left of the parity there to check the scans with: it is made again from the scans as they are".to_string());
        return Ok(false);
    };
    if !set.creator.starts_with("plenka ") {
        bail!("{}: parity made by another program ({}): move its files away first", dir.join(INDEX).display(), set.creator);
    }
    r.line("Checking the scans against the parity there is".to_string());
    let c = check(dir, &set, made, &open, r)?;
    let accepted = |f: &Checked| frame_of(&f.name).is_some_and(|n| accept.is_some_and(|a| a.contains(n)));
    let changed: Vec<&Checked> = c.files.iter().filter(|f| f.state != State::Intact).collect();
    if changed.iter().any(|f| !accepted(f)) {
        tell(&c, r);
        bail!("not protected again: the damage would be kept. Repair the scans first{}, or, for frames you changed or removed yourself, give --accept with their numbers", if c.repairable() { format!(" ({})", repair_text(&c)) } else { String::new() });
    }
    let index = std::fs::read(dir.join(INDEX)).is_ok_and(|_| !packet::read(&[dir.join(INDEX)], &open).is_empty());
    Ok(index && changed.is_empty() && c.unprotected.is_empty() && c.files.iter().all(|f| f.now.is_none()) && c.recovery == c.recovery_made && (set.block, c.recovery) == (plan.block, plan.recovery))
}

#[cfg(test)]
mod tests;
