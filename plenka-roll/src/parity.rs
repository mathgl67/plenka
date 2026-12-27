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

use crate::progress::Report;
use crate::renumber::{of_a_scan, parse_frames, Ranges};
use crate::{files, perf, renumber, room};
use anyhow::{bail, Context, Result};
use create::Plan;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use verify::Found;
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

/// `plenka repair`.
#[derive(clap::Args, Debug, Clone)]
pub struct RepairArgs {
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

/// [`load`], or why it cannot be.
fn load_some(dir: &Path, open: &Open) -> Result<(packet::Set, usize)> {
    if !is_protected(dir) {
        bail!("{}: no parity there; make it with plenka protect", dir.display());
    }
    load(dir, open).with_context(|| format!("{}: too little is left of the parity to check the scans with", dir.display()))
}

fn check(dir: &Path, set: &packet::Set, made: usize, open: &Open, r: &dyn Report) -> Result<(Check, Vec<Found>)> {
    let _stage = perf::stage("parity check", 0);
    let scans: Vec<String> = scans(dir).iter().map(|(_, p)| name_of(p)).collect();
    // An infrared pass whose scan is missing is still there.
    let alone = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.ends_with("-ir.tiff") && of_a_scan(n).is_some() && !scans.contains(n));
    let names: Vec<String> = scans.iter().cloned().chain(alone).collect();
    let (mut c, found) = verify::verify(dir, &names, set, made, open, r)?;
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

/// `plenka verify`: how the scans are, told to `r`; an error when they, or
/// their parity, are not as they were.
pub fn verify(a: &VerifyArgs, r: &dyn Report) -> Result<Check> {
    let dir = &a.roll;
    roll_folder(dir, r)?;
    let (set, made) = load_some(dir, &open)?;
    let (c, _) = check(dir, &set, made, &open, r)?;
    tell(&c, r);
    let intact = c.files.iter().filter(|f| f.state == State::Intact).count();
    r.line(format!("{} of {} intact, {} of {} parity blocks", intact, files_text(c.files.len()), c.recovery, c.recovery_made));
    if intact < c.files.len() {
        let (lost, have) = (c.lost(), c.recovery);
        let end = if c.repairable() {
            format!("can be repaired: {} lost, {have} of parity (plenka repair)", count_text(lost, "block"))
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

/// The memory a repair takes for blocks, bytes.
const MEMORY: u64 = 1 << 30;

/// `plenka repair`: the scans damaged or missing made again.
pub fn repair(a: &RepairArgs, r: &dyn Report) -> Result<()> {
    roll_folder(&a.roll, r)?;
    repair_within(&a.roll, MEMORY, &open, r)
}

fn repair_within(dir: &Path, memory: u64, open: &Open, r: &dyn Report) -> Result<()> {
    let (set, made) = load_some(dir, open)?;
    take_repaired(dir, &set, r)?;
    let (c, found) = check(dir, &set, made, open, r)?;
    tell(&c, r);
    let wrong = |f: &Checked| f.state != State::Intact;
    if !c.files.iter().any(wrong) {
        r.line(format!("{} intact: nothing to repair", files_text(c.files.len())));
        return Ok(());
    }
    if !c.repairable() {
        bail!("too much is lost to repair the scans: {}, {} of parity; nothing was changed; look for a backup", count_text(c.lost(), "block"), c.recovery);
    }
    // Those to make again, in the set's order, each with its name now.
    let names = NamesNow::new(dir, &c)?;
    let mut files = Vec::new();
    for (i, (id, f)) in set.ids.iter().zip(&found).enumerate() {
        let name = &set.files[id].name;
        if c.files.iter().any(|x| x.name == *name && wrong(x)) {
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
    for (i, name) in &files {
        let kept = found[*i].now.is_some().then(|| put_aside(dir, name)).transpose()?;
        take_place(dir, name)?;
        r.line(match kept {
            Some(k) => format!("  {name}: repaired; the damaged one is kept as {k}"),
            None => format!("  {name}: made again"),
        });
    }
    // Read back from the disk.
    let (c, _) = check(dir, &set, made, open, r)?;
    if c.files.iter().any(wrong) {
        tell(&c, r);
        bail!("the scans repaired do not read back as they were: this disk is not to be trusted, copy the roll to another");
    }
    r.line(format!("{} repaired, all {} intact", files_text(files.len()), c.files.len()));
    if c.recovery < c.recovery_made || !c.unprotected.is_empty() || c.files.iter().any(|f| f.now.is_some()) {
        r.line("The parity is no longer that of the whole roll as it is: make it again with plenka protect".to_string());
    }
    Ok(())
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

fn take_place(dir: &Path, name: &str) -> Result<()> {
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
    let (c, _) = check(dir, &set, made, &open, r)?;
    let accepted = |f: &Checked| of_a_scan(&f.name).is_some_and(|n| accept.is_some_and(|a| a.contains(n)));
    let changed: Vec<&Checked> = c.files.iter().filter(|f| f.state != State::Intact).collect();
    if changed.iter().any(|f| !accepted(f)) {
        tell(&c, r);
        bail!("not protected again: the damage would be kept. Repair the scans first{}, or, for frames you changed or removed yourself, give --accept with their numbers", if c.repairable() { " (plenka repair)" } else { "" });
    }
    let index = std::fs::read(dir.join(INDEX)).is_ok_and(|_| !packet::read(&[dir.join(INDEX)], &open).is_empty());
    Ok(index && changed.is_empty() && c.unprotected.is_empty() && c.files.iter().all(|f| f.now.is_none()) && c.recovery == c.recovery_made && (set.block, c.recovery) == (plan.block, plan.recovery))
}

#[cfg(test)]
mod tests;
