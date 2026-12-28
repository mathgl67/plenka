// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A roll's files checked against its parity, block by block: a sector that
//! cannot be read costs its block, not its file.

use super::packet::{self, File, Hash, Set, Sum, HEAD};
use super::{Open, Progress, BATCH};
use anyhow::{bail, Result};
use md5::{Digest, Md5};
use rayon::prelude::*;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// How a protected file is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Intact,
    /// Blocks that are not what they were; 0: only its end changed (bytes
    /// after it).
    Damaged(usize),
    Missing,
}

/// A protected file, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// Its name when it was protected.
    pub name: String,
    /// The one it has now, when it is another.
    pub now: Option<String>,
    pub state: State,
    pub blocks: usize,
}

impl Checked {
    /// The frame it was of when it was protected.
    pub fn frame(&self) -> Option<u32> {
        crate::renumber::of_a_scan(&self.name)
    }
}

/// A roll checked against its parity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub files: Vec<Checked>,
    /// The scans the parity does not know.
    pub unprotected: Vec<String>,
    /// The recovery blocks found whole, and those there were.
    pub recovery: usize,
    pub recovery_made: usize,
}

impl Check {
    /// The blocks to make again.
    pub fn lost(&self) -> usize {
        self.files.iter().map(|f| match f.state {
            State::Intact => 0,
            State::Damaged(n) => n,
            State::Missing => f.blocks,
        }).sum()
    }

    /// The files that are not what they were.
    pub fn wrong(&self) -> impl Iterator<Item = &Checked> {
        self.files.iter().filter(|f| f.state != State::Intact)
    }

    pub fn repairable(&self) -> bool {
        self.lost() <= self.recovery
    }
}

/// The zeros a file's last block is completed with.
const ZEROS: [u8; 4096] = [0; 4096];

/// The MD5 of `data` completed with zeros to a `block`.
fn hash_of(data: &[u8], block: u64) -> Hash {
    let mut h = Md5::new();
    h.update(data);
    let mut left = block - data.len() as u64;
    while left > 0 {
        let n = left.min(ZEROS.len() as u64);
        h.update(&ZEROS[..n as usize]);
        left -= n;
    }
    h.finalize().into()
}

/// The blocks of `sums` that `there`, a file's, are not.
fn wrong(there: &[Option<Hash>], sums: &[Sum]) -> Vec<usize> {
    sums.iter().enumerate().filter(|(i, s)| there.get(*i).copied().flatten() != Some(s.md5)).map(|(i, _)| i).collect()
}

/// The files read, for the progress told.
struct Reading<'a, 'r> {
    dir: &'a Path,
    open: &'a Open<'a>,
    block: u64,
    /// What is read, kept from one batch to the next.
    data: Vec<u8>,
    p: &'a mut Progress<'r>,
}

impl Reading<'_, '_> {
    /// The MD5 of each block of the file `name`, read as one of `length`
    /// bytes; None for those that are not there or cannot be read.
    fn blocks(&mut self, name: &str, length: u64) -> Result<Vec<Option<Hash>>> {
        let count = length.div_ceil(self.block) as usize;
        let Ok((mut src, there)) = (self.open)(&self.dir.join(name)) else { return Ok(vec![None; count]) };
        let block = self.block;
        let mut hashes = Vec::with_capacity(count);
        let batch = (BATCH / block).max(1) as usize;
        for first in (0..count).step_by(batch) {
            let some = batch.min(count - first);
            let from = first as u64 * block;
            // From one end to the other, as disks read fastest; the blocks
            // past the end of a file cut short are not there.
            let end = length.min(from + some as u64 * block);
            let has = if end <= there { end } else { from + (there.saturating_sub(from)) / block * block };
            self.data.resize((has - from) as usize, 0);
            let whole = src.read_at(from, &mut self.data).is_ok();
            let mut read = vec![whole; self.data.len().div_ceil(block as usize)];
            if !whole {
                // A part cannot be read: block by block, which.
                for (k, (d, read)) in self.data.chunks_mut(block as usize).zip(&mut read).enumerate() {
                    *read = src.read_at(from + k as u64 * block, d).is_ok();
                }
            }
            hashes.par_extend(self.data.par_chunks(block as usize).zip(read).map(|(d, read)| read.then(|| hash_of(d, block))));
            hashes.resize(first + some, None);
            self.p.add(end - from)?;
        }
        Ok(hashes)
    }
}

/// What `name` begins with, and its length: how a file renamed is known.
pub(super) fn identity(dir: &Path, name: &str, open: &Open) -> Option<(Hash, u64)> {
    let (mut src, length) = open(&dir.join(name)).ok()?;
    let mut head = vec![0; length.min(HEAD as u64) as usize];
    src.read_at(0, &mut head).ok()?;
    Some((packet::md5(&[&head]), length))
}

/// Where what is left of a protected file is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The file's name now; None: missing.
    pub now: Option<String>,
    /// Its blocks to make again.
    pub lost: Vec<usize>,
}

/// Check the files `names` of `dir` against `set`; `made`: the recovery
/// blocks it was made with. The files found are in the set's order.
pub fn verify(dir: &Path, names: &[String], set: &Set, made: usize, open: &Open, p: &mut Progress) -> Result<(Check, Vec<Found>)> {
    let files: Vec<(&File, &[Sum])> = set.ids.iter().filter_map(|id| Some((set.files.get(id)?, set.sums.get(id)?.as_slice()))).collect();
    if let Some((f, _)) = files.iter().find(|(f, _)| f.name.contains(['/', '\\', ':']) || f.name.starts_with('.')) {
        bail!("the parity is of a file that is not one of a roll's scans: {}", f.name);
    }
    let known: BTreeMap<&str, (Hash, u64)> = names.iter().filter_map(|n| Some((n.as_str(), identity(dir, n, open)?))).collect();
    let mut free: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let is = |f: &File, n: &str| known.get(n) == Some(&(f.head, f.length));
    // Each file is where it was, else under another name (a roll
    // renumbered since), else, its beginning damaged, still to be found.
    let mut places: Vec<Option<&str>> = vec![None; files.len()];
    for (p, (f, _)) in places.iter_mut().zip(&files) {
        *p = free.get(f.name.as_str()).copied().filter(|n| is(f, n));
        p.map(|n| free.remove(n));
    }
    for (p, (f, _)) in places.iter_mut().zip(&files).filter(|(p, _)| p.is_none()) {
        *p = free.iter().copied().find(|n| is(f, n));
        p.map(|n| free.remove(n));
    }
    let mut reading = Reading { dir, open, block: set.block, data: Vec::new(), p };
    let mut lost: Vec<Vec<usize>> = files.iter().map(|(_, s)| (0..s.len()).collect()).collect();
    for ((p, (f, sums)), w) in places.iter().zip(&files).zip(&mut lost) {
        if let Some(n) = p {
            *w = wrong(&reading.blocks(n, f.length)?, sums);
        }
    }
    // Those left: the free file that has the most of its blocks, its own
    // name first; one with none of them only under that name. Each is read
    // once for all of them: a roll scanned again has as many as frames.
    let mut seen: BTreeMap<(&str, u64), Vec<Option<Hash>>> = BTreeMap::new();
    for i in (0..files.len()).filter(|&i| places[i].is_none()).collect::<Vec<_>>() {
        let (f, sums) = files[i];
        let own = free.get(f.name.as_str()).copied();
        let others = free.iter().copied().filter(|n| Some(*n) != own && known.get(n).is_none_or(|k| k.1 == f.length));
        let mut best: Option<(Vec<usize>, &str)> = None;
        for n in own.into_iter().chain(others) {
            let there = match seen.entry((n, f.length)) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => e.insert(reading.blocks(n, f.length)?),
            };
            let w = wrong(there, sums);
            if best.as_ref().is_none_or(|b| w.len() < b.0.len()) && (w.len() < sums.len() || Some(n) == own) {
                best = Some((w, n));
            }
            if Some(n) == own && best.as_ref().is_some_and(|b| b.0.len() < sums.len()) {
                break;
            }
        }
        if let Some((w, n)) = best {
            (lost[i], places[i]) = (w, Some(n));
            free.remove(n);
        }
    }
    let mut checked: Vec<Checked> = files.iter().zip(&places).zip(&lost).map(|(((f, sums), p), w)| {
        let same_length = p.is_some_and(|n| open(&dir.join(n)).is_ok_and(|(_, l)| l == f.length));
        let state = match p {
            None => State::Missing,
            Some(_) if w.is_empty() && same_length => State::Intact,
            Some(_) => State::Damaged(w.len()),
        };
        Checked { name: f.name.clone(), now: p.filter(|n| *n != f.name).map(str::to_string), state, blocks: sums.len() }
    }).collect();
    checked.sort_by(|a, b| a.name.cmp(&b.name));
    let found = places.iter().zip(lost).map(|(p, lost)| Found { now: p.map(str::to_string), lost }).collect();
    let c = Check { files: checked, unprotected: free.into_iter().map(str::to_string).collect(), recovery: set.recovery.len(), recovery_made: made.max(set.recovery.len()) };
    Ok((c, found))
}
