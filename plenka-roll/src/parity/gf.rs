// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! PAR2's arithmetic: the field of 65536 elements (polynomial 0x1100B),
//! where adding is XOR.
//!
//! [`add_products`] does nearly all of the work: many sums of the same
//! blocks, each with factors of its own. A factor is a sum of powers of 2, so
//! a sum of products is, power by power, a sum of blocks; from the highest
//! power down, it is doubled between two of them. Only XORs and shifts of
//! whole rows, which the compiler vectorizes for any processor: no
//! instruction of one processor, and faster than tables of products
//! (`docs/performance.md`). The blocks are first added four by four in
//! all the ways there are, once for all the sums.

use rayon::prelude::*;
use std::sync::LazyLock;

/// The nonzero elements: the order of 2, whose powers they all are.
const ORDER: u32 = 65535;

struct Tables {
    /// The power of 2 each element is (that of 0 is not used).
    log: Vec<u16>,
    exp: Vec<u16>,
}

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
    let (mut log, mut exp) = (vec![0u16; 65536], vec![0u16; ORDER as usize]);
    let mut x = 1u32;
    for (n, e) in exp.iter_mut().enumerate() {
        *e = x as u16;
        log[x as usize] = n as u16;
        x <<= 1;
        if x > 0xffff {
            x ^= 0x1100b;
        }
    }
    Tables { log, exp }
});

pub fn mul(a: u16, b: u16) -> u16 {
    if a == 0 || b == 0 {
        return 0;
    }
    let t = &*TABLES;
    t.exp[((t.log[a as usize] as u32 + t.log[b as usize] as u32) % ORDER) as usize]
}

/// 1 / `a`, which is not 0.
pub fn inverse(a: u16) -> u16 {
    let t = &*TABLES;
    t.exp[((ORDER - t.log[a as usize] as u32) % ORDER) as usize]
}

/// The constants of the input blocks, in order, as powers of 2: those that
/// are themselves of order 65535. There are 32768.
pub fn constants() -> impl Iterator<Item = u32> {
    (1..ORDER).filter(|n| n % 3 != 0 && n % 5 != 0 && n % 17 != 0 && n % 257 != 0)
}

/// What the block of constant 2^`log` is multiplied by in the recovery block
/// of this exponent: the constant to that power.
pub fn factor(log: u32, exponent: u32) -> u16 {
    TABLES.exp[(log as u64 * exponent as u64 % ORDER as u64) as usize]
}

/// `dst` += `src` × `factor`, both of 16-bit little-endian words.
pub fn mul_add(dst: &mut [u8], src: &[u8], factor: u16) {
    // The products of the low and of the high bytes: multiplying is linear,
    // so each is that of its lowest bit and of the rest.
    let (mut low, mut high) = ([0u16; 256], [0u16; 256]);
    for i in 1..256usize {
        let (bit, rest) = (i & i.wrapping_neg(), i & (i - 1));
        if rest == 0 {
            low[i] = mul(factor, bit as u16);
            high[i] = mul(factor, (bit << 8) as u16);
        } else {
            low[i] = low[rest] ^ low[bit];
            high[i] = high[rest] ^ high[bit];
        }
    }
    for (d, s) in dst.as_chunks_mut::<2>().0.iter_mut().zip(src.as_chunks::<2>().0) {
        *d = (u16::from_le_bytes(*d) ^ low[s[0] as usize] ^ high[s[1] as usize]).to_le_bytes();
    }
}

/// The blocks added together beforehand.
const GROUP: usize = 4;
/// The ways to add them, none of them included.
const WAYS: usize = 1 << GROUP;
/// The bytes of every block taken at once, and the blocks: added in all ways
/// (512 KiB a thread), they stay in the processor's second cache. Out of it,
/// the time doubles.
const COLUMN: usize = 2048;
const BLOCKS: usize = 64;

/// `acc` += each of `rows`.
fn add_rows(acc: &mut [u8], rows: &[&[u8]]) {
    let n = acc.len();
    let (fours, rest) = rows.as_chunks::<4>();
    for [a, b, c, d] in fours {
        let (a, b, c, d) = (&a[..n], &b[..n], &c[..n], &d[..n]);
        for i in 0..n {
            acc[i] ^= a[i] ^ b[i] ^ c[i] ^ d[i];
        }
    }
    for a in rest {
        acc.iter_mut().zip(*a).for_each(|(o, a)| *o ^= a);
    }
}

/// `acc` × 2.
fn double(acc: &mut [u8]) {
    for w in acc.as_chunks_mut::<2>().0 {
        let v = u16::from_le_bytes(*w);
        *w = ((v << 1) ^ (0x100b & 0u16.wrapping_sub(v >> 15))).to_le_bytes();
    }
}

/// To each of `sums`, add each of `blocks` × `factor(sum, block)`: all of one
/// length, even.
pub fn add_products(sums: &mut [Vec<u8>], blocks: &[&[u8]], factor: impl Fn(usize, usize) -> u16 + Sync) {
    for (i, some) in blocks.chunks(BLOCKS).enumerate() {
        add_some(sums, some, |s, b| factor(s, i * BLOCKS + b));
    }
}

/// [`add_products`] of at most [`BLOCKS`] blocks.
fn add_some(sums: &mut [Vec<u8>], blocks: &[&[u8]], factor: impl Fn(usize, usize) -> u16 + Sync) {
    let length = sums.first().map_or(0, Vec::len);
    let groups = blocks.len().div_ceil(GROUP);
    // For each sum, power (the highest first) and group: which blocks are
    // added, a bit each.
    let ways: Vec<Vec<u8>> = (0..sums.len()).into_par_iter().map(|s| {
        let mut w = vec![0; 16 * groups];
        for b in 0..blocks.len() {
            let f = factor(s, b);
            for power in 0..16 {
                w[power * groups + b / GROUP] |= ((f >> (15 - power) & 1) as u8) << (b % GROUP);
            }
        }
        w
    }).collect();
    // Column by column: each has its part of every sum.
    let mut columns: Vec<Vec<&mut [u8]>> = (0..length.div_ceil(COLUMN)).map(|_| Vec::with_capacity(sums.len())).collect();
    for s in sums {
        columns.iter_mut().zip(s.chunks_mut(COLUMN)).for_each(|(c, part)| c.push(part));
    }
    columns.into_par_iter().enumerate().for_each_init(|| vec![0u8; groups * WAYS * COLUMN], |added, (k, parts)| {
        let n = COLUMN.min(length - k * COLUMN);
        for (group, some) in added.as_chunks_mut::<{ WAYS * COLUMN }>().0.iter_mut().zip(blocks.chunks(GROUP)) {
            for (i, b) in some.iter().enumerate() {
                // The ways that have it: those without it, and it.
                let (without, with) = group.split_at_mut((1 << i) * COLUMN);
                for (o, a) in with.as_chunks_mut::<COLUMN>().0.iter_mut().zip(without.as_chunks::<COLUMN>().0) {
                    for ((o, a), b) in o[..n].iter_mut().zip(&a[..n]).zip(&b[k * COLUMN..][..n]) {
                        *o = a ^ b;
                    }
                }
            }
        }
        let mut acc = [0; COLUMN];
        let mut rows = Vec::with_capacity(groups);
        for (part, ways) in parts.into_iter().zip(&ways) {
            let acc = &mut acc[..n];
            acc.fill(0);
            for (power, ways) in ways.chunks_exact(groups.max(1)).enumerate() {
                if power > 0 {
                    double(acc);
                }
                rows.clear();
                rows.extend(ways.iter().enumerate().filter(|(_, w)| **w > 0).map(|(g, &w)| &added[(g * WAYS + w as usize) * COLUMN..][..n]));
                add_rows(acc, &rows);
            }
            part.iter_mut().zip(&*acc).for_each(|(o, a)| *o ^= a);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_constants_are_the_specifications() {
        let first: Vec<u16> = constants().take(11).map(|n| factor(n, 1)).collect();
        assert_eq!(first, [2, 4, 16, 128, 256, 2048, 8192, 16384, 4107, 32856, 17132]);
        assert_eq!(constants().count(), 32768);
    }

    /// The product by its definition: shifted, added, reduced.
    fn slow(a: u16, b: u16) -> u16 {
        let mut p = 0u32;
        for i in (0..16).rev() {
            p <<= 1;
            if p > 0xffff {
                p ^= 0x1100b;
            }
            if b >> i & 1 == 1 {
                p ^= a as u32;
            }
        }
        p as u16
    }

    #[test]
    fn products_are_those_of_the_field() {
        let mut x = 1u32;
        let mut next = || {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            (x >> 16) as u16
        };
        for _ in 0..5000 {
            let (a, b, d) = (next(), next(), next());
            assert_eq!(mul(a, b), slow(a, b), "{a} x {b}");
            assert!(a == 0 || slow(a, inverse(a)) == 1, "1 / {a}");
            let mut out = d.to_le_bytes();
            mul_add(&mut out, &a.to_le_bytes(), b);
            assert_eq!(u16::from_le_bytes(out), d ^ slow(a, b));
        }
        assert_eq!((mul(0, 7), mul(7, 0), factor(5, 0)), (0, 0, 1));
        assert_eq!(factor(2, 3), slow(4, slow(4, 4)));
    }

    /// As one product after the other, whatever the numbers and the length.
    #[test]
    fn sums_of_products_are_those_of_each() {
        let bytes = |seed: usize, n: usize| -> Vec<u8> { (0..n).map(|i| (((i + 7) * (seed * 2 + 31) * 0x9e37) >> 7) as u8).collect() };
        for (sums, blocks, length) in [(1, 1, 2), (3, 4, 4096), (2, 5, 4098), (7, 9, 12_290), (3, BLOCKS + 5, 4100), (5, 0, 64), (0, 3, 64)] {
            let blocks: Vec<Vec<u8>> = (0..blocks).map(|b| bytes(b, length)).collect();
            let blocks: Vec<&[u8]> = blocks.iter().map(Vec::as_slice).collect();
            // 0, 1 and the highest bit among them.
            let factor = |s: usize, b: usize| [0, 1, 0x8000, 0xffff, 0x1234][(s + b) % 5] ^ ((s * b) as u16);
            let mut want: Vec<Vec<u8>> = (0..sums).map(|s| bytes(s + 50, length)).collect();
            let mut got = want.clone();
            for (s, w) in want.iter_mut().enumerate() {
                blocks.iter().enumerate().for_each(|(b, block)| mul_add(w, block, factor(s, b)));
            }
            add_products(&mut got, &blocks, factor);
            assert!(got == want, "{sums} sums of {} blocks of {length}", blocks.len());
        }
    }
}
