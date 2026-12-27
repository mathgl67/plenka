// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The packets PAR2 files are made of: written, and found again in files
//! that may be damaged. Each has its own checksum: one that does not match
//! is passed over, and the search goes on after it.

use super::{Source, SECTOR};
use anyhow::Result;
use md5::{Digest, Md5};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// An MD5: of a file, a block, or the name of a file or of a set.
pub type Hash = [u8; 16];

const MAGIC: &[u8; 8] = b"PAR2\0PKT";
const HEADER: u64 = 64;
const MAIN: &Hash = b"PAR 2.0\0Main\0\0\0\0";
const FILE: &Hash = b"PAR 2.0\0FileDesc";
const SUMS: &Hash = b"PAR 2.0\0IFSC\0\0\0\0";
const RECOVERY: &Hash = b"PAR 2.0\0RecvSlic";
const CREATOR: &Hash = b"PAR 2.0\0Creator\0";
/// The longest body kept in memory (a recovery block is not): the sums of
/// the most blocks a set has are far under it.
const LONGEST: u64 = 16 << 20;
/// The largest block taken from a file.
const LARGEST_BLOCK: u64 = 1 << 30;
/// How many times a file's length is read of packets that turn out not to be
/// whole: damage takes a few, packets made to lie would take for ever.
const PATIENCE: u64 = 16;
/// The most blocks a set protects.
pub const MOST_BLOCKS: usize = 32768;
/// The part of a file that names it.
pub const HEAD: usize = 16384;

pub fn md5(parts: &[&[u8]]) -> Hash {
    let mut h = Md5::new();
    parts.iter().for_each(|p| h.update(p));
    h.finalize().into()
}

/// A protected file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub name: String,
    pub length: u64,
    /// The MD5 of the whole file, and of its first 16 KiB.
    pub md5: Hash,
    pub head: Hash,
}

impl File {
    /// The file's name in the set, which its order there comes from.
    pub fn id(&self) -> Hash {
        md5(&[&self.head, &self.length.to_le_bytes(), self.name.as_bytes()])
    }

    pub fn blocks(&self, block: u64) -> usize {
        self.length.div_ceil(block) as usize
    }
}

/// The order of the files in a set: their names as numbers, the last byte
/// first.
pub fn order(id: &Hash) -> u128 {
    u128::from_le_bytes(*id)
}

/// A block's checksums.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sum {
    pub md5: Hash,
    pub crc: u32,
}

/// The body of the main packet; its MD5 names the set.
pub fn main_body(block: u64, ids: &[Hash]) -> Vec<u8> {
    let mut b = block.to_le_bytes().to_vec();
    b.extend((ids.len() as u32).to_le_bytes());
    b.extend(ids.as_flattened());
    b
}

/// Text to a multiple of 4 bytes.
fn padded(text: &str) -> Vec<u8> {
    let mut b = text.as_bytes().to_vec();
    b.resize(b.len().next_multiple_of(4), 0);
    b
}

fn header(set: &Hash, kind: &Hash, body: &[&[u8]]) -> Vec<u8> {
    let length = HEADER + body.iter().map(|b| b.len() as u64).sum::<u64>();
    let parts: Vec<&[u8]> = [&set[..], &kind[..]].into_iter().chain(body.iter().copied()).collect();
    let mut h = MAGIC.to_vec();
    h.extend(length.to_le_bytes());
    h.extend(md5(&parts));
    h.extend(set);
    h.extend(kind);
    h
}

fn packet(set: &Hash, kind: &Hash, body: &[u8]) -> Vec<u8> {
    let mut p = header(set, kind, &[body]);
    p.extend(body);
    p
}

/// All the packets of a set but its recovery blocks: what each of its files
/// holds, several times over.
pub fn vital(set: &Hash, main: &[u8], files: &[(File, Vec<Sum>)], creator: &str) -> Vec<u8> {
    let mut out = packet(set, MAIN, main);
    for (f, sums) in files {
        let id = f.id();
        let desc = [&id[..], &f.md5, &f.head, &f.length.to_le_bytes(), &padded(&f.name)].concat();
        out.extend(packet(set, FILE, &desc));
        let mut body = id.to_vec();
        for s in sums {
            body.extend(s.md5);
            body.extend(s.crc.to_le_bytes());
        }
        out.extend(packet(set, SUMS, &body));
    }
    out.extend(packet(set, CREATOR, &padded(creator)));
    out
}

/// What comes before a recovery block's data in its packet.
pub fn recovery_header(set: &Hash, exponent: u32, data: &[u8]) -> Vec<u8> {
    let e = exponent.to_le_bytes();
    let mut h = header(set, RECOVERY, &[&e, data]);
    h.extend(e);
    h
}

/// A whole recovery block, and where its data are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recovery {
    pub file: PathBuf,
    pub offset: u64,
}

/// What was found of a set.
#[derive(Debug, Default)]
pub struct Set {
    /// The size of its blocks.
    pub block: u64,
    /// Its files, in the order of their blocks.
    pub ids: Vec<Hash>,
    pub files: HashMap<Hash, File>,
    pub sums: HashMap<Hash, Vec<Sum>>,
    /// The recovery blocks by exponent, each with its length.
    pub recovery: BTreeMap<u32, (Recovery, u64)>,
    /// The program that made it, as it says.
    pub creator: String,
}

impl Set {
    /// Whether the main packet, a description of each file and its blocks'
    /// checksums were found, and agree. What does not fit is dropped.
    fn whole(&mut self) -> bool {
        let block = self.block;
        if block == 0 {
            return false;
        }
        self.recovery.retain(|_, (_, length)| *length == block);
        let blocks = |id| self.files.get(id).filter(|f: &&File| f.length > 0).map(|f| f.length.div_ceil(block));
        self.ids.iter().all(|id| blocks(id).is_some_and(|n| self.sums.get(id).is_some_and(|s| s.len() as u64 == n)))
    }
}

fn hash_at(b: &[u8], at: usize) -> Option<Hash> {
    b.get(at..at + 16)?.try_into().ok()
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// A padded text; None where it is not one.
fn text(b: &[u8]) -> Option<String> {
    let end = b.iter().rposition(|&c| c != 0)? + 1;
    String::from_utf8(b[..end].to_vec()).ok()
}

/// Take in a packet whose checksum is right; one that says nonsense is
/// passed over.
fn take(set: &mut Set, kind: &Hash, body: &[u8]) -> Option<()> {
    if kind == MAIN {
        let block = u64_at(body, 0).filter(|b| *b > 0 && b % 4 == 0 && *b <= LARGEST_BLOCK)?;
        let count = u32::from_le_bytes(body.get(8..12)?.try_into().ok()?) as usize;
        let ids = body[12..].as_chunks::<16>().0.get(..count).filter(|i| (1..=MOST_BLOCKS).contains(&i.len()))?;
        (set.block, set.ids) = (block, ids.to_vec());
    } else if kind == FILE {
        let id = hash_at(body, 0)?;
        let f = File { md5: hash_at(body, 16)?, head: hash_at(body, 32)?, length: u64_at(body, 48)?, name: text(&body[56..])? };
        set.files.insert(id, f);
    } else if kind == SUMS {
        let sum = |c: &[u8; 20]| Sum { md5: hash_at(c, 0).unwrap_or_default(), crc: u32::from_le_bytes([c[16], c[17], c[18], c[19]]) };
        set.sums.insert(hash_at(body, 0)?, body[16..].as_chunks::<20>().0.iter().map(sum).collect());
    } else if kind == CREATOR {
        set.creator = text(body)?;
    }
    Some(())
}

/// The sets whose packets the files hold, by name; only those that say all
/// their files. What cannot be read is passed over, 4 KiB at a time. What is
/// read is told, which may stop it.
pub fn read(files: &[PathBuf], open: &super::Open, told: &mut dyn FnMut(u64) -> Result<()>) -> Result<Vec<(Hash, Set)>> {
    let mut sets: BTreeMap<Hash, Set> = BTreeMap::new();
    for path in files {
        if let Ok((mut src, length)) = open(path) {
            read_file(path, &mut *src, length, &mut sets, told)?;
        }
    }
    Ok(sets.into_iter().filter_map(|(id, mut s)| s.whole().then_some((id, s))).collect())
}

fn read_file(path: &Path, src: &mut dyn Source, length: u64, sets: &mut BTreeMap<Hash, Set>, told: &mut dyn FnMut(u64) -> Result<()>) -> Result<()> {
    let (mut at, mut patience) = (0, length.saturating_mul(PATIENCE));
    while at + HEADER <= length {
        let from = at;
        at = match read_packet(path, src, at, length, sets, &mut patience) {
            Some(size) => at + size,
            None => next_magic(src, at + 1, length).unwrap_or(length),
        };
        told(at - from)?;
    }
    Ok(())
}

/// The packet at `at`, taken into its set; its length, None where there is
/// not a whole one. What is read of it is taken from `patience`, and given
/// back when it is whole; one longer than what is left is not read.
fn read_packet(path: &Path, src: &mut dyn Source, at: u64, length: u64, sets: &mut BTreeMap<Hash, Set>, patience: &mut u64) -> Option<u64> {
    let mut h = [0; HEADER as usize];
    src.read_at(at, &mut h).ok()?;
    let size = u64_at(&h, 8)?;
    if &h[..8] != MAGIC || size % 4 != 0 || size < HEADER || size > length - at {
        return None;
    }
    let left = patience.checked_sub(size)?;
    let before = std::mem::replace(patience, left);
    let (sum, id, kind) = (hash_at(&h, 16)?, hash_at(&h, 32)?, hash_at(&h, 48)?);
    let body = size - HEADER;
    let keep = &kind != RECOVERY && body <= LONGEST;
    let mut kept = Vec::new();
    let mut md5 = Md5::new();
    md5.update(&h[32..]);
    let mut piece = vec![0; body.min(1 << 20) as usize];
    let mut done = 0;
    let mut exponent = [0; 4];
    while done < body {
        let n = (body - done).min(piece.len() as u64) as usize;
        src.read_at(at + HEADER + done, &mut piece[..n]).ok()?;
        md5.update(&piece[..n]);
        if keep {
            kept.extend(&piece[..n]);
        } else if done == 0 {
            exponent = piece.get(..4)?.try_into().ok()?;
        }
        done += n as u64;
    }
    if <Hash>::from(md5.finalize()) != sum {
        return None;
    }
    *patience = before;
    if keep {
        // A set is only opened by a packet that means something.
        take(sets.entry(id).or_default(), &kind, &kept);
    } else if &kind == RECOVERY && body > 4 {
        let found = Recovery { file: path.to_path_buf(), offset: at + HEADER + 4 };
        sets.entry(id).or_default().recovery.insert(u32::from_le_bytes(exponent), (found, body - 4));
    }
    Some(size)
}

/// Where the next packet seems to begin, from `at` on.
fn next_magic(src: &mut dyn Source, mut at: u64, length: u64) -> Option<u64> {
    let mut window = vec![0; 1 << 16];
    // Little at first: the next one may be near.
    let mut some = SECTOR as usize;
    while at + HEADER <= length {
        let mut n = (length - at).min(some as u64) as usize;
        some = (2 * some).min(window.len());
        if src.read_at(at, &mut window[..n]).is_err() {
            // Something here cannot be read: to the end of the sector.
            n = n.min((SECTOR - at % SECTOR) as usize);
            if src.read_at(at, &mut window[..n]).is_err() {
                at += n as u64;
                continue;
            }
        }
        if let Some(i) = window[..n].windows(8).position(|w| w == MAGIC) {
            return Some(at + i as u64);
        }
        // One may begin in the last bytes.
        at += n.saturating_sub(7).max(1) as u64;
    }
    None
}
