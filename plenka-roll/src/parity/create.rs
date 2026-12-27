// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A roll's parity computed and written.

use super::packet::{self, File, Hash, Sum, HEAD, MOST_BLOCKS};
use super::{gf, Amount, INDEX, VOLUME};
use crate::atomic::{self, Durable};
use crate::progress::{Cancelled, Event, Report};
use anyhow::{bail, Context, Result};
use md5::{Digest, Md5};
use rayon::prelude::*;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// About how many blocks a roll is cut into: a damaged byte costs one.
const BLOCKS: u64 = 2000;
/// The blocks' size is a multiple of this, a disk's sector.
const SECTOR: u64 = 4096;
/// Smaller blocks would only make more checksums.
const SMALLEST: u64 = 4 * SECTOR;
/// What is read at once, and the recovery blocks computed at once (in
/// several passes over the scans when there are more), bytes.
const BATCH: u64 = 64 << 20;
const MEMORY: u64 = 1 << 30;
/// How many times the vital packets are in the volume.
const COPIES: usize = 8;

/// The sizes of a parity to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub block: u64,
    /// Blocks protected, and of parity.
    pub blocks: usize,
    pub recovery: usize,
}

impl Plan {
    /// For files of these lengths, each with its frame.
    pub fn new(files: &[(u32, u64)], amount: Amount) -> Result<Plan> {
        let total: u64 = files.iter().map(|f| f.1).sum();
        let block = total.div_ceil(BLOCKS).next_multiple_of(SECTOR).max(SMALLEST);
        let of = |frame: Option<u32>| files.iter().filter(|f| frame.is_none_or(|n| n == f.0)).map(|f| f.1.div_ceil(block) as usize).sum::<usize>();
        let blocks = of(None);
        if blocks == 0 || blocks > MOST_BLOCKS {
            bail!("{} files: not a number parity can be made for", files.len());
        }
        let recovery = match amount {
            Amount::Percent(p) => (blocks * p as usize).div_ceil(100),
            Amount::Frame => files.iter().map(|f| of(Some(f.0))).max().unwrap_or(0),
        };
        Ok(Plan { block, blocks, recovery })
    }

    /// The bytes of parity, without the checksums.
    pub fn size(&self) -> u64 {
        self.block * self.recovery as u64
    }
}

/// A file as it was when first looked at.
struct Input {
    path: PathBuf,
    file: File,
    modified: Option<SystemTime>,
    sums: Vec<Sum>,
}

impl Input {
    fn new(path: &Path) -> Result<Input> {
        let read = || format!("read {}", path.display());
        let name = path.file_name().and_then(|n| n.to_str()).with_context(|| format!("{}: not a name PAR2 can hold", path.display()))?;
        let f = std::fs::File::open(path).with_context(read)?;
        let m = f.metadata().with_context(read)?;
        let mut head = Vec::new();
        f.take(HEAD as u64).read_to_end(&mut head).with_context(read)?;
        let file = File { name: name.to_string(), length: m.len(), md5: [0; 16], head: packet::md5(&[&head]) };
        Ok(Input { path: path.to_path_buf(), file, modified: m.modified().ok(), sums: Vec::new() })
    }

    /// Refuse a file that changed since: its parity would be of neither.
    fn check(&self) -> Result<()> {
        let m = std::fs::metadata(&self.path).with_context(|| format!("read {}", self.path.display()))?;
        if m.len() != self.file.length || m.modified().ok() != self.modified {
            bail!("{} changed while its parity was computed: start again", self.path.display());
        }
        Ok(())
    }
}

/// The parity being computed.
struct Work<'a> {
    inputs: Vec<Input>,
    plan: Plan,
    /// The recovery blocks a pass computes.
    pass: usize,
    done: u64,
    r: &'a dyn Report,
}

impl Work<'_> {
    /// Recovery blocks `exponents`, by one pass over the scans; the first
    /// one also takes the checksums.
    fn encode(&mut self, exponents: std::ops::Range<u32>) -> Result<Vec<Vec<u8>>> {
        let block = self.plan.block as usize;
        let first = exponents.start == 0;
        let total = self.total();
        let mut out = vec![vec![0u8; block]; exponents.len()];
        let mut constants = gf::constants();
        let batch = (BATCH / self.plan.block).max(1) as usize;
        let mut data = vec![0u8; block * batch];
        for input in &mut self.inputs {
            let read = || format!("read {}", input.path.display());
            let mut f = std::fs::File::open(&input.path).with_context(read)?;
            let mut whole = Md5::new();
            let mut left = input.file.length;
            while left > 0 {
                if self.r.cancelled() {
                    bail!(Cancelled);
                }
                let n = left.min(data.len() as u64) as usize;
                f.read_exact(&mut data[..n]).with_context(read)?;
                left -= n as u64;
                let end = n.next_multiple_of(block);
                data[n..end].fill(0);
                // The constants last: a zip takes one more of what comes first.
                let blocks: Vec<(&[u8], u32)> = data[..end].chunks_exact(block).zip(constants.by_ref()).collect();
                let mut encode = || {
                    out.par_iter_mut().zip(exponents.clone()).for_each(|(o, e)| {
                        for (b, log) in &blocks {
                            gf::mul_add(o, b, gf::factor(*log, e));
                        }
                    })
                };
                if first {
                    let sums = || blocks.par_iter().map(|(b, _)| Sum { md5: packet::md5(&[b]), crc: crc32fast::hash(b) }).collect::<Vec<_>>();
                    let (_, (_, sums)) = rayon::join(encode, || rayon::join(|| whole.update(&data[..n]), sums));
                    input.sums.extend(sums);
                } else {
                    encode();
                }
                self.done += n as u64;
                self.r.event(Event::Transfer { got: self.done, total });
            }
            if first {
                input.file.md5 = whole.finalize().into();
            }
        }
        self.inputs.iter().try_for_each(Input::check)?;
        Ok(out)
    }

    /// What all the passes read.
    fn total(&self) -> u64 {
        self.inputs.iter().map(|i| i.file.length).sum::<u64>() * self.plan.recovery.div_ceil(self.pass) as u64
    }
}

/// Write the parity of `files` in `dir`: the index and the volume, whose
/// names are returned.
pub fn create(dir: &Path, files: &[PathBuf], plan: Plan, r: &dyn Report) -> Result<[String; 2]> {
    create_within(dir, files, plan, MEMORY, r)
}

/// [`create`], with `memory` bytes of recovery blocks at once.
pub(super) fn create_within(dir: &Path, files: &[PathBuf], plan: Plan, memory: u64, r: &dyn Report) -> Result<[String; 2]> {
    let mut inputs = files.iter().map(|p| Input::new(p)).collect::<Result<Vec<_>>>()?;
    if inputs.iter().map(|i| i.file.blocks(plan.block)).sum::<usize>() != plan.blocks {
        bail!("the scans changed while their parity was planned: start again");
    }
    inputs.sort_by_key(|i| packet::order(&i.file.id()));
    let ids: Vec<Hash> = inputs.iter().map(|i| i.file.id()).collect();
    let main = packet::main_body(plan.block, &ids);
    let set = packet::md5(&[&main]);
    let creator = format!("plenka {} https://github.com/mathgl67/plenka", crate::VERSION);

    let count = plan.recovery;
    let pass = ((memory / plan.block) as usize).clamp(1, count);
    let mut work = Work { inputs, plan, pass, done: 0, r };
    let digits = count.to_string().len().max(3);
    let volume = format!("{VOLUME}{:0digits$}+{count}.par2", 0);
    // A roll received from someone may hold links to anything.
    for name in [INDEX, &volume] {
        if dir.join(name).is_symlink() {
            bail!("{}: a link; not written (remove it)", dir.join(name).display());
        }
    }
    let mut vital = Vec::new();
    atomic::write_with(&dir.join(&volume), Durable::Disk, |w| {
        // The vital packets at both ends and between, evenly.
        let copies = COPIES.min(count + 1).max(2);
        let mut written = 0;
        for from in (0..count).step_by(pass) {
            let exponents = from as u32..(from + pass).min(count) as u32;
            let blocks = work.encode(exponents.clone())?;
            if vital.is_empty() {
                let all: Vec<(File, Vec<Sum>)> = work.inputs.iter().map(|i| (i.file.clone(), i.sums.clone())).collect();
                vital = packet::vital(&set, &main, &all, &creator);
            }
            for (e, b) in exponents.zip(&blocks) {
                if e as usize * (copies - 1) >= written * count {
                    w.write_all(&vital)?;
                    written += 1;
                }
                w.write_all(&packet::recovery_header(&set, e, b))?;
                w.write_all(b)?;
            }
        }
        Ok(w.write_all(&vital)?)
    })?;
    atomic::write(&dir.join(INDEX), &vital)?;
    Ok([INDEX.to_string(), volume])
}
