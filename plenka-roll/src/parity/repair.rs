// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Blocks lost made again from the parity, and the files that had them.
//!
//! A recovery block is the sum of all the blocks, each multiplied by a
//! factor. Less those still there, what is left are sums of the lost ones
//! alone: as many equations as blocks lost, solved by inverting the matrix
//! of their factors.

use super::packet::{Hash, Set};
use super::verify::Found;
use super::{gf, Open, Progress, Source, Step, BATCH};
use crate::atomic::{self, Durable};
use crate::progress::{Cancelled, Report};
use anyhow::{bail, ensure, Context, Result};
use md5::{Digest, Md5};
use rayon::prelude::*;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The end of the name of a file made again, until it takes its place.
pub const REPAIRED: &str = ".repaired";
/// The most blocks made again at once: the matrix takes their square.
const MOST_LOST: usize = 8192;
/// How many choices of recovery blocks are tried: PAR2's matrices are
/// invertible but for about one in 65000.
const TRIES: usize = 16;

/// A block of the roll: the constant it is multiplied by, its file in the
/// set's order, its number there.
#[derive(Debug, Clone, Copy)]
struct Block {
    log: u32,
    file: usize,
    index: usize,
}

/// The inverse of the square matrix of `factor(row, column)`, its rows as
/// little-endian words; None where it has none.
fn inverted(n: usize, factor: impl Fn(usize, usize) -> u16, stop: impl Fn() -> Result<()>) -> Result<Option<Vec<Vec<u8>>>> {
    let at = |row: &[u8], c: usize| u16::from_le_bytes([row[2 * c], row[2 * c + 1]]);
    // The matrix, and beside it the identity, which becomes the inverse.
    let mut rows: Vec<Vec<u8>> = (0..n).map(|r| {
        let word = |c: usize| if c < n { factor(r, c) } else { (c - n == r) as u16 };
        (0..2 * n).flat_map(|c| word(c).to_le_bytes()).collect()
    }).collect();
    for c in 0..n {
        stop()?;
        let Some(pivot) = (c..n).find(|&r| at(&rows[r], c) != 0) else { return Ok(None) };
        rows.swap(c, pivot);
        let mut one = vec![0; 4 * n];
        gf::mul_add(&mut one, &rows[c], gf::inverse(at(&rows[c], c)));
        rows.par_iter_mut().enumerate().filter(|(r, _)| *r != c).for_each(|(_, row)| {
            let f = at(row, c);
            if f != 0 {
                gf::mul_add(row, &one, f);
            }
        });
        rows[c] = one;
    }
    Ok(Some(rows.into_iter().map(|r| r[2 * n..].to_vec()).collect()))
}

/// The recovery blocks to use for those lost, by exponent, and the inverse
/// of their matrix.
fn solve(exponents: &[u32], lost: &[Block], stop: impl Fn() -> Result<()>) -> Result<(Vec<u32>, Vec<Vec<u8>>)> {
    let n = lost.len();
    ensure!(n <= MOST_LOST, "{n} blocks to make again are more than plenka does: use par2cmdline");
    for some in exponents.windows(n.max(1)).take(TRIES) {
        if let Some(m) = inverted(n, |r, c| gf::factor(lost[c].log, some[r]), &stop)? {
            return Ok((some[..n].to_vec(), m));
        }
    }
    bail!("the parity blocks left cannot make these again together (rare, and a limit of PAR2)")
}

/// The blocks made again, kept on the disk until their files are; removed
/// when dropped.
struct Scratch(PathBuf, File);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// What a repair works on.
pub struct Repair<'a> {
    pub dir: &'a Path,
    pub set: &'a Set,
    /// The files, in the set's order.
    pub found: &'a [Found],
    pub open: &'a Open<'a>,
    /// The memory for blocks, bytes.
    pub memory: u64,
    pub r: &'a dyn Report,
}

impl Repair<'_> {
    fn stop(&self) -> Result<()> {
        if self.r.cancelled() {
            bail!(Cancelled);
        }
        Ok(())
    }

    fn source(&self, file: usize) -> Result<Box<dyn Source>> {
        let name = self.found[file].now.as_deref().context("a missing file read")?;
        Ok((self.open)(&self.dir.join(name)).with_context(|| format!("read {name}"))?.0)
    }

    /// The length of the file `i` when it was protected.
    fn length(&self, i: usize) -> u64 {
        self.set.files[&self.set.ids[i]].length
    }

    /// Make again the files `(place in the set, name)`, each beside its
    /// place under a name of its own ([`REPAIRED`]), checked whole. All of
    /// them, or none.
    pub fn run(&self, files: &[(usize, String)]) -> Result<()> {
        let mut constants = gf::constants();
        let mut blocks = Vec::new();
        for file in 0..self.found.len() {
            let n = self.length(file).div_ceil(self.set.block) as usize;
            blocks.extend((0..n).zip(constants.by_ref()).map(|(index, log)| Block { log, file, index }));
        }
        let mut is_lost: Vec<Vec<bool>> = (0..self.found.len()).map(|i| vec![false; self.length(i).div_ceil(self.set.block) as usize]).collect();
        self.found.iter().zip(&mut is_lost).for_each(|(f, l)| f.lost.iter().for_each(|&i| l[i] = true));
        let (lost, good): (Vec<Block>, Vec<Block>) = blocks.into_iter().partition(|b| is_lost[b.file][b.index]);
        let path = self.dir.join(format!(".scans.{}.repair.part", std::process::id()));
        let file = File::options().read(true).write(true).create_new(true).open(&path).with_context(|| format!("create {}", path.display()))?;
        let mut scratch = Scratch(path, file);
        if !lost.is_empty() {
            self.make_again(&lost, &good, &mut scratch.1)?;
        }
        for (k, (i, name)) in files.iter().enumerate() {
            self.write(*i, name, &lost, &mut scratch.1).inspect_err(|_| {
                files[..k].iter().for_each(|(_, name)| drop(std::fs::remove_file(repaired(self.dir, name))));
            })?;
        }
        Ok(())
    }

    /// The blocks `lost`, one after the other into `out`.
    fn make_again(&self, lost: &[Block], good: &[Block], out: &mut File) -> Result<()> {
        use std::io::{Seek, SeekFrom};
        let exponents: Vec<u32> = self.set.recovery.keys().copied().collect();
        let (exponents, matrix) = solve(&exponents, lost, || self.stop())?;
        // A part of every block at a time, for the memory.
        let block = self.set.block;
        let part = (self.memory / (2 * lost.len() as u64) / 4096 * 4096).clamp(4096, block.max(4096)).min(block);
        let total = good.len() as u64 * block;
        let mut p = Progress::new(Step::Repair, total, self.r);
        for from in (0..block).step_by(part as usize) {
            let size = part.min(block - from) as usize;
            let mut sums = exponents.iter().map(|e| {
                let (at, _) = &self.set.recovery[e];
                let mut b = vec![0; size];
                let mut src = (self.open)(&at.file)?.0;
                src.read_at(at.offset + from, &mut b)?;
                Ok(b)
            }).collect::<std::io::Result<Vec<_>>>().context("read the parity")?;
            let mut data = vec![0; size * (BATCH as usize / size).clamp(1, good.len().max(1))];
            let mut source: Option<(usize, Box<dyn Source>)> = None;
            for some in good.chunks(data.len() / size) {
                for (b, d) in some.iter().zip(data.chunks_exact_mut(size)) {
                    let at = b.index as u64 * block + from;
                    let n = self.length(b.file).saturating_sub(at).min(size as u64) as usize;
                    d[n..].fill(0);
                    if source.as_ref().is_none_or(|s| s.0 != b.file) {
                        source = Some((b.file, self.source(b.file)?));
                    }
                    if let Some((_, src)) = source.as_mut().filter(|_| n > 0) {
                        src.read_at(at, &mut d[..n]).with_context(|| format!("read {}", self.found[b.file].now.as_deref().unwrap_or_default()))?;
                    }
                }
                let blocks: Vec<&[u8]> = data.chunks_exact(size).take(some.len()).collect();
                gf::add_products(&mut sums, &blocks, |s, b| gf::factor(some[b].log, exponents[s]));
                p.add((some.len() * size) as u64)?;
            }
            let mut made = vec![vec![0; size]; lost.len()];
            let sums: Vec<&[u8]> = sums.iter().map(Vec::as_slice).collect();
            gf::add_products(&mut made, &sums, |m, s| u16::from_le_bytes([matrix[m][2 * s], matrix[m][2 * s + 1]]));
            for (k, b) in made.iter().enumerate() {
                out.seek(SeekFrom::Start(k as u64 * block + from)).and_then(|_| out.write_all(b)).context("write the blocks made again")?;
            }
        }
        Ok(())
    }

    /// The file `i` of the set, for the place of `name`: the blocks it has,
    /// and those made again. Not kept if it is not, whole, what it was.
    fn write(&self, i: usize, name: &str, lost: &[Block], scratch: &mut File) -> Result<()> {
        let (block, length) = (self.set.block, self.length(i));
        let mut again = lost.iter().enumerate().filter(|(_, b)| b.file == i).map(|(k, b)| (k, b.index)).peekable();
        let mut src = self.found[i].now.is_some().then(|| self.source(i)).transpose()?;
        let to = repaired(self.dir, name);
        if to.is_symlink() {
            bail!("{}: a link; not written (remove it)", to.display());
        }
        atomic::write_with(&to, Durable::Disk, |w| {
            let mut md5 = Md5::new();
            let mut data = vec![0; block as usize];
            for index in 0..length.div_ceil(block) as usize {
                self.stop()?;
                let at = index as u64 * block;
                let d = &mut data[..block.min(length - at) as usize];
                match (again.next_if(|a| a.1 == index), &mut src) {
                    (Some((k, _)), _) => scratch.read_at(k as u64 * block, d)?,
                    (None, Some(src)) => src.read_at(at, d)?,
                    (None, None) => bail!("block {index} is missing"),
                }
                md5.update(&*d);
                w.write_all(d)?;
            }
            ensure!(Hash::from(md5.finalize()) == self.set.files[&self.set.ids[i]].md5, "what was made again is not what the scan was: nothing was changed");
            Ok(())
        })
    }
}

/// The file made again for the place of `name`, until it takes it.
pub fn repaired(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}{REPAIRED}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_matrix_times_its_inverse_is_the_identity() {
        let logs: Vec<u32> = gf::constants().skip(3).step_by(7).take(20).collect();
        let factor = |r: usize, c: usize| gf::factor(logs[c], r as u32 * 3);
        let go = || Ok(());
        let m = inverted(20, factor, go).unwrap().unwrap();
        for (r, row) in m.iter().enumerate() {
            for c in 0..20 {
                let sum = row.as_chunks::<2>().0.iter().enumerate().fold(0, |s, (k, f)| s ^ gf::mul(u16::from_le_bytes(*f), factor(k, c)));
                assert_eq!(sum, (r == c) as u16, "{r} {c}");
            }
        }
        // Twice the same row; then a first pivot that is 0.
        assert!(inverted(2, |_, c| c as u16 + 1, go).unwrap().is_none());
        assert_eq!(inverted(2, |r, c| (r != c) as u16, go).unwrap().unwrap(), [[0, 0, 1, 0], [1, 0, 0, 0]]);
    }

    #[test]
    fn other_blocks_are_taken_when_some_do_not_do() {
        let lost: Vec<Block> = gf::constants().take(2).map(|log| Block { log, file: 0, index: 0 }).collect();
        // The same block twice is of no use.
        let (used, _) = solve(&[4, 4, 9], &lost, || Ok(())).unwrap();
        assert_eq!(used, [4, 9]);
        assert!(solve(&[4, 4, 4], &lost, || Ok(())).is_err());
        assert!(solve(&[4, 9], &lost, || bail!(Cancelled)).unwrap_err().is::<Cancelled>());
    }
}
