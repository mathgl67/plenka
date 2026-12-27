// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! PAR2's arithmetic: the field of 65536 elements (polynomial 0x1100B),
//! where adding is XOR.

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
}
