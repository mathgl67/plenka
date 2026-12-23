// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Lossless JPEG (ITU T.81 process 14, SOF3): the compression of integer
//! DNGs. 16-bit samples, 1 to 4 interleaved components, predictor 1 (the
//! sample to the left; the one above at the start of a row), one Huffman
//! table built for the image.

/// The difference of `s` to its prediction, as lossless JPEG codes it
/// (modulo 2^16, -32768..32767).
fn difference(s: u16, pred: u16) -> i32 {
    s.wrapping_sub(pred) as i16 as i32
}

/// The category of a difference: its number of bits, 16 for -32768.
fn category(d: i32) -> usize {
    if d == -32768 { 16 } else { (32 - d.unsigned_abs().leading_zeros()) as usize }
}

/// The differences of `data`, `w` x `h` pixels of `n` samples each.
fn differences(data: &[u16], w: usize, h: usize, n: usize) -> Vec<i32> {
    let row = w * n;
    let mut out = Vec::with_capacity(row * h);
    for y in 0..h {
        for i in 0..row {
            let pred = if i >= n {
                data[y * row + i - n]
            } else if y > 0 {
                data[(y - 1) * row + i]
            } else {
                1 << 15
            };
            out.push(difference(data[y * row + i], pred));
        }
    }
    out
}

/// Code lengths (at most 16 bits) of the 17 categories from their counts:
/// ITU T.81 annex K.2 and K.3, a reserved symbol keeping the all-ones code
/// unused. Returns the symbols in code order and how many codes of each
/// length (1 to 16) there are.
fn huffman(freq: &[u64; 17]) -> (Vec<u8>, [u8; 16]) {
    let reserved = freq.len();
    let mut f: Vec<u64> = freq.to_vec();
    f.push(1);
    let n = f.len();
    let (mut size, mut other) = (vec![0usize; n], vec![usize::MAX; n]);
    loop {
        // The least frequent symbol, the larger one on a tie, and the next.
        let least = |skip: usize| (0..n).filter(|&v| f[v] > 0 && v != skip).min_by_key(|&v| (f[v], std::cmp::Reverse(v)));
        let Some(mut v1) = least(usize::MAX) else { break };
        let Some(mut v2) = least(v1) else { break };
        f[v1] += f[v2];
        f[v2] = 0;
        size[v1] += 1;
        while other[v1] != usize::MAX {
            v1 = other[v1];
            size[v1] += 1;
        }
        other[v1] = v2;
        size[v2] += 1;
        while other[v2] != usize::MAX {
            v2 = other[v2];
            size[v2] += 1;
        }
    }
    let mut bits = [0u32; 40];
    for &s in &size {
        if s > 0 {
            bits[s] += 1;
        }
    }
    // Lengths over 16: a pair moved up, a shorter code split (K.3).
    for i in (17..bits.len()).rev() {
        while bits[i] > 0 {
            let mut j = i - 2;
            while bits[j] == 0 {
                j -= 1;
            }
            bits[i] -= 2;
            bits[i - 1] += 1;
            bits[j + 1] += 2;
            bits[j] -= 1;
        }
    }
    // The reserved symbol leaves the longest length.
    let longest = (1..=16).rev().find(|&i| bits[i] > 0).expect("two symbols at least");
    bits[longest] -= 1;
    let mut order: Vec<usize> = (0..n).filter(|&v| size[v] > 0 && v != reserved).collect();
    order.sort_by_key(|&v| (size[v], v));
    let mut counts = [0u8; 16];
    for (c, b) in counts.iter_mut().zip(&bits[1..=16]) {
        *c = *b as u8;
    }
    (order.into_iter().map(|v| v as u8).collect(), counts)
}

/// The code and length of each category, canonical from `counts`.
fn codes(symbols: &[u8], counts: &[u8; 16]) -> [(u16, u8); 17] {
    let mut out = [(0u16, 0u8); 17];
    let (mut code, mut k) = (0u32, 0);
    for (len, &c) in counts.iter().enumerate() {
        for _ in 0..c {
            out[symbols[k] as usize] = (code as u16, len as u8 + 1);
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    out
}

/// Entropy-coded bits, 0xFF bytes followed by a 0.
struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: u32, len: u32) {
        if len == 0 {
            return;
        }
        self.acc = (self.acc << len) | u64::from(v & ((1 << len) - 1));
        self.n += len;
        while self.n >= 8 {
            self.n -= 8;
            let b = (self.acc >> self.n) as u8;
            self.out.push(b);
            if b == 0xFF {
                self.out.push(0);
            }
        }
    }

    /// The last byte filled with ones.
    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            let pad = 8 - self.n;
            self.put((1 << pad) - 1, pad);
        }
        self.out
    }
}

fn segment(out: &mut Vec<u8>, marker: u8, body: &[u8]) {
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&(body.len() as u16 + 2).to_be_bytes());
    out.extend_from_slice(body);
}

/// `w` x `h` pixels of `n` interleaved 16-bit samples (row by row) as a
/// lossless JPEG.
pub fn encode(data: &[u16], w: usize, h: usize, n: usize) -> Vec<u8> {
    assert!((1..=4).contains(&n) && w > 0 && h > 0 && w <= 65535 && h <= 65535 && data.len() == w * h * n);
    let diffs = differences(data, w, h, n);
    let mut freq = [0u64; 17];
    for &d in &diffs {
        freq[category(d)] += 1;
    }
    let (symbols, counts) = huffman(&freq);
    let code = codes(&symbols, &counts);
    let mut out = vec![0xFF, 0xD8];
    let mut sof = vec![16];
    sof.extend_from_slice(&(h as u16).to_be_bytes());
    sof.extend_from_slice(&(w as u16).to_be_bytes());
    sof.push(n as u8);
    for c in 0..n as u8 {
        sof.extend_from_slice(&[c + 1, 0x11, 0]);
    }
    segment(&mut out, 0xC3, &sof);
    let mut dht = vec![0];
    dht.extend_from_slice(&counts);
    dht.extend_from_slice(&symbols);
    segment(&mut out, 0xC4, &dht);
    let mut sos = vec![n as u8];
    for c in 0..n as u8 {
        sos.extend_from_slice(&[c + 1, 0]);
    }
    sos.extend_from_slice(&[1, 0, 0]); // predictor 1, no point transform
    segment(&mut out, 0xDA, &sos);
    let mut bits = Bits { out, acc: 0, n: 0 };
    for &d in &diffs {
        let cat = category(d);
        let (c, len) = code[cat];
        bits.put(u32::from(c), u32::from(len));
        if cat < 16 {
            // Negative differences as d - 1 in `cat` bits.
            bits.put((if d < 0 { d - 1 } else { d }) as u32, cat as u32);
        }
    }
    let mut out = bits.finish();
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}

/// A Huffman table for decoding: per code length, the largest code and
/// where its symbols start (ITU T.81 F.2.2.3).
#[derive(Clone, Default)]
struct Table {
    max: [i32; 17],
    first: [i32; 17],
    at: [usize; 17],
    symbols: Vec<u8>,
}

impl Table {
    fn new(counts: &[u8], symbols: &[u8]) -> Table {
        let mut t = Table { max: [-1; 17], symbols: symbols.to_vec(), ..Table::default() };
        let (mut code, mut k) = (0i32, 0usize);
        for len in 1..=16 {
            let c = counts[len - 1] as usize;
            t.first[len] = code;
            t.at[len] = k;
            if c > 0 {
                t.max[len] = code + c as i32 - 1;
            }
            code = (code + c as i32) << 1;
            k += c;
        }
        t
    }
}

/// The entropy-coded bits after a scan header, 0xFF 0x00 read as 0xFF.
struct Reader<'a> {
    d: &'a [u8],
    at: usize,
    acc: u32,
    n: u32,
}

impl Reader<'_> {
    fn bit(&mut self) -> Result<i32, &'static str> {
        if self.n == 0 {
            let b = *self.d.get(self.at).ok_or("truncated lossless JPEG")?;
            if b == 0xFF {
                match self.d.get(self.at + 1) {
                    Some(0) => self.at += 1,
                    _ => return Err("truncated lossless JPEG"),
                }
            }
            self.at += 1;
            (self.acc, self.n) = (u32::from(b), 8);
        }
        self.n -= 1;
        Ok(((self.acc >> self.n) & 1) as i32)
    }

    fn bits(&mut self, n: u32) -> Result<i32, &'static str> {
        (0..n).try_fold(0, |v, _| Ok((v << 1) | self.bit()?))
    }

    fn symbol(&mut self, t: &Table) -> Result<usize, &'static str> {
        let mut code = 0;
        for len in 1..=16 {
            code = (code << 1) | self.bit()?;
            if code <= t.max[len] {
                let k = t.at[len] + (code - t.first[len]) as usize;
                return t.symbols.get(k).map(|&s| s as usize).ok_or("bad lossless JPEG table");
            }
        }
        Err("bad lossless JPEG code")
    }
}

/// The samples of a lossless JPEG (SOF3, up to 16 bits, components not
/// subsampled, predictors 1 to 7, no restart markers): width, height,
/// components, and the samples, interleaved row by row. Refused before
/// anything is allocated when the header gives more than `max_samples`
/// samples (a damaged header must not ask for gigabytes).
pub fn decode_within(j: &[u8], max_samples: usize) -> Result<(usize, usize, usize, Vec<u16>), &'static str> {
    const BAD: &str = "bad lossless JPEG";
    if j.get(..2) != Some(&[0xFF, 0xD8][..]) {
        return Err("not a JPEG");
    }
    let (mut w, mut h, mut n, mut precision) = (0usize, 0usize, 0usize, 0u32);
    let mut ids = Vec::new();
    let mut tables: [Option<Table>; 4] = Default::default();
    let mut at = 2;
    let (order, predictor, shift) = loop {
        let head = j.get(at..at + 4).ok_or(BAD)?;
        if head[0] != 0xFF {
            return Err(BAD);
        }
        let marker = head[1];
        let len = u16::from_be_bytes([head[2], head[3]]) as usize;
        let body = j.get(at + 4..at + 2 + len.max(2)).ok_or(BAD)?;
        at += 2 + len;
        match marker {
            0xC3 => {
                if body.len() < 6 || !ids.is_empty() {
                    return Err(BAD);
                }
                precision = u32::from(body[0]);
                h = u16::from_be_bytes([body[1], body[2]]) as usize;
                w = u16::from_be_bytes([body[3], body[4]]) as usize;
                n = body[5] as usize;
                if !(2..=16).contains(&precision) || !(1..=4).contains(&n) || body.len() < 6 + 3 * n || w == 0 || h == 0 {
                    return Err("unsupported lossless JPEG");
                }
                for c in 0..n {
                    if body[7 + 3 * c] != 0x11 {
                        return Err("subsampled lossless JPEG not supported");
                    }
                    ids.push(body[6 + 3 * c]);
                }
            }
            0xC4 => {
                let mut b = body;
                while !b.is_empty() {
                    let counts = b.get(1..17).ok_or(BAD)?;
                    let total: usize = counts.iter().map(|&c| c as usize).sum();
                    let symbols = b.get(17..17 + total).ok_or(BAD)?;
                    *tables.get_mut((b[0] & 15) as usize).ok_or(BAD)? = Some(Table::new(counts, symbols));
                    b = &b[17 + total..];
                }
            }
            0xDA => {
                let ns = *body.first().ok_or(BAD)? as usize;
                if ns != n || body.len() < 1 + 2 * ns + 3 {
                    return Err("unsupported lossless JPEG scan");
                }
                // For each component of the frame, its table.
                let mut order = vec![0usize; n];
                for k in 0..ns {
                    let (id, t) = (body[1 + 2 * k], (body[2 + 2 * k] >> 4) as usize);
                    let c = ids.iter().position(|&i| i == id).ok_or(BAD)?;
                    if t > 3 || tables[t].is_none() {
                        return Err(BAD);
                    }
                    order[c] = t;
                }
                let tail = &body[1 + 2 * ns..];
                break (order, tail[0], u32::from(tail[2] & 15));
            }
            0xDD => return Err("lossless JPEG with restart markers not supported"),
            0xC0..=0xCF => return Err("not a lossless JPEG"),
            _ => {}
        }
    };
    if n == 0 || !(1..=7).contains(&predictor) || shift >= precision {
        return Err("unsupported lossless JPEG");
    }
    let tables: Vec<&Table> = order.iter().map(|&t| tables[t].as_ref().expect("checked")).collect();
    let mut r = Reader { d: j, at, acc: 0, n: 0 };
    let row = w * n;
    let mask = ((1u32 << (precision - shift)) - 1) as i32;
    let mut out = vec![0u16; row.checked_mul(h).filter(|&k| k <= max_samples).ok_or("lossless JPEG larger than expected")?];
    for y in 0..h {
        for i in 0..row {
            let cat = r.symbol(tables[i % n])?;
            let d = match cat {
                0 => 0,
                16 => 32768,
                1..=15 => {
                    let v = r.bits(cat as u32)?;
                    if v < 1 << (cat - 1) { v - (1 << cat) + 1 } else { v }
                }
                _ => return Err(BAD),
            };
            let at = |dy: usize, dx: usize| i32::from(out[(y - dy) * row + i - dx * n]);
            let pred = match (y, i >= n) {
                (0, false) => 1 << (precision - shift - 1),
                (0, true) => at(0, 1),
                (_, false) => at(1, 0),
                _ => {
                    let (a, b, c) = (at(0, 1), at(1, 0), at(1, 1));
                    match predictor {
                        1 => a,
                        2 => b,
                        3 => c,
                        4 => a + b - c,
                        5 => a + ((b - c) >> 1),
                        6 => b + ((a - c) >> 1),
                        _ => (a + b) >> 1,
                    }
                }
            };
            out[y * row + i] = ((pred + d) & mask) as u16;
        }
    }
    if shift > 0 {
        out.iter_mut().for_each(|v| *v <<= shift);
    }
    Ok((w, h, n, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(j: &[u8]) -> Result<(usize, usize, usize, Vec<u16>), &'static str> {
        decode_within(j, usize::MAX)
    }

    #[test]
    fn round_trip() {
        // Smooth, noisy, flat, and the extremes (differences of -32768).
        let mut seed = 1u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as u16
        };
        for (w, h, n) in [(7, 5, 3), (16, 9, 1), (1, 1, 1), (3, 2, 2), (300, 4, 3)] {
            let smooth: Vec<u16> = (0..w * h * n).map(|i| (i as u16).wrapping_mul(97) / 3 + (noise() & 15)).collect();
            let wild: Vec<u16> = (0..w * h * n).map(|_| noise()).collect();
            let flat = vec![40000u16; w * h * n];
            let extremes: Vec<u16> = (0..w * h * n).map(|i| if (i / n) % 2 == 0 { 0 } else { 32768 }).collect();
            for data in [smooth, wild, flat, extremes] {
                let j = encode(&data, w, h, n);
                assert_eq!(decode(&j).unwrap(), (w, h, n, data), "{w} x {h} x {n}");
            }
        }
    }

    #[test]
    fn damaged_streams_are_refused() {
        let data: Vec<u16> = (0..64 * 3).map(|i| (i * 977) as u16).collect();
        let j = encode(&data, 8, 8, 3);
        for cut in [1, 3, 10, j.len() / 2] {
            assert!(decode(&j[..cut]).is_err(), "cut at {cut}");
        }
        let mut sof1 = j.clone();
        sof1[3] = 0xC1;
        assert!(decode(&sof1).is_err());
        // Larger than the caller expects: refused before decoding.
        assert_eq!(decode_within(&j, 8 * 8 * 3 - 1), Err("lossless JPEG larger than expected"));
        assert!(decode_within(&j, 8 * 8 * 3).is_ok());
        // Two frame headers, the first with another component: refused,
        // not taken for a component past the frame's.
        let sof = j.windows(2).position(|m| m == [0xFF, 0xC3]).unwrap();
        let len = u16::from_be_bytes([j[sof + 2], j[sof + 3]]) as usize;
        let mut header = j[sof..sof + 2 + len].to_vec();
        header[10] = 9;
        let mut twice = j[..sof].to_vec();
        twice.extend_from_slice(&header);
        twice.extend_from_slice(&j[sof..]);
        assert_eq!(decode(&twice), Err("bad lossless JPEG"));
    }

    /// What it is, its width, height and components, its bits, its point
    /// transform, its bytes.
    type Other = (&'static str, (usize, usize, usize), u32, u32, &'static str);

    /// Files libjpeg-turbo 3 wrote (`tj3Compress8`, `12` and `16`), without
    /// their first marker and their application segment. The samples are
    /// those of [`sample`].
    #[rustfmt::skip]
    const OTHERS: [Other; 10] = [
        ("4 x 3, 16 bits, predictor 1", (4, 3, 1), 16, 0, "ffc3000b100003000401011100ffc4001900000203010000000000000000000000000e0f0a0c0d10ffda0008010100010000e9f85b92d3343d8c22782a1a31bc5bd5b04019144d044fffd9"),
        ("4 x 3, 16 bits, predictor 2", (4, 3, 1), 16, 0, "ffc3000b100003000401011100ffc4001900000203010000000000000000000000000c0f0a0d0e10ffda0008010100020000e9f817256669bd8c6e0a3ea713246b7abcb1989776689fffd9"),
        ("4 x 3, 16 bits, predictor 3", (4, 3, 1), 16, 0, "ffc3000b100003000401011100ffc4001a00010001050000000000000000000000000f0d0a0b0c0e10ffda0008010100030000eafc32e4a4cd37d8c6004062d2c5737abb1573dac8a01fffd9"),
        ("4 x 3, 16 bits, predictor 4", (4, 3, 1), 16, 0, "ffc3000b100003000401011100ffc4001900010002030000000000000000000000000d0a0c0e0f10ffda0008010100040000e9f85b924cd33d8c7a21e887a235bd5bd10f443d11ffd9"),
        ("4 x 3, 16 bits, predictor 5", (4, 3, 1), 16, 0, "ffc3000b100003000401011100ffc4001900010002030000000000000000000000000e0a0c0d0f10ffda0008010100050000e9f85b92c99a3d8c410091454116b7ab5f88ce55bb37ffd9"),
        ("4 x 3, 16 bits, predictor 6", (4, 3, 1), 16, 0, "ffc3000b100003000401011100ffc4001900000203010000000000000000000000000c0f0a0d0e10ffda0008010100060000e9f817256669bd8cdea733249b7acb7ab7d2f134571cdfffd9"),
        ("4 x 3, 16 bits, predictor 7", (4, 3, 1), 16, 0, "ffc3000b100003000401011100ffc4001900000203010000000000000000000000000e0f0a0c0d10ffda0008010100070000e9f85b92d3343d8c3f46692db95c16f568b99deaf31c4fffd9"),
        ("3 x 3 of 3 components, predictor 4", (3, 3, 3), 16, 0, "ffc30011100003000303521100471100421100ffc4001700010101010000000000000000000000000e0f0d10ffda000c03520047004200040000e81f7c3e0515b399ca84159da2fc9d15336c717aea9fcd8e151c2a385470a8e151c2b2079c52b53bc385470a8e151c2a385470afffd9"),
        ("12 bits, predictor 1", (4, 3, 1), 12, 0, "ffc3000b0c0003000401011100ffc4001700010101010000000000000000000000000c09070affda00080101000100003fff007e0b92199b6304eea1ab787aba008a2d13ffd9"),
        ("8 bits, predictor 1, point transform 2", (4, 3, 1), 8, 2, "ffc3000b080003000401011100ffc4001800010003010000000000000000000000000600030504ffda00080101000100023ef30fb519db97e545043fffd9"),
    ];

    /// Another, with restart markers.
    const RESTARTS: &str = "ffc3000b100003000401011100ffc4001900000203010000000000000000000000000e0f0a0c0d10ffdd00040004ffda0008010100010000e9f85b92d334ffd05ec5913c150d18de7fffd17a9c304019144d044fffd9";

    fn sample(i: usize, bits: u32) -> u16 {
        ((i * i * 977 + i * 31) % (1 << bits)) as u16
    }

    fn jpeg(hex: &str) -> Vec<u8> {
        let bytes = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap());
        [0xFF, 0xD8].into_iter().chain(bytes).collect()
    }

    /// Scans and DNGs of other programs: every predictor, fewer bits, a
    /// point transform (the low bits dropped), as another encoder writes
    /// them.
    #[test]
    fn files_of_another_encoder_are_read() {
        for (what, (w, h, n), bits, shift, hex) in OTHERS {
            let want = (0..w * h * n).map(|i| sample(i, bits) >> shift << shift).collect();
            assert_eq!(decode(&jpeg(hex)), Ok((w, h, n, want)), "{what}");
        }
        assert_eq!(decode(&jpeg(RESTARTS)), Err("lossless JPEG with restart markers not supported"));
    }

    /// What the headers may ask and the decoder does not do is refused, not
    /// decoded wrong nor a panic.
    #[test]
    fn headers_out_of_range_are_refused() {
        let data: Vec<u16> = (0..12).map(|i| sample(i, 16)).collect();
        let j = encode(&data, 4, 3, 1);
        let at = |m: u8| j.windows(2).position(|b| b == [0xFF, m]).unwrap();
        let (sof, dht, sos) = (at(0xC3), at(0xC4), at(0xDA));
        let with = |i: usize, v: u8| {
            let mut j = j.clone();
            j[i] = v;
            decode(&j)
        };
        const NOT: &str = "unsupported lossless JPEG";
        const BAD: &str = "bad lossless JPEG";
        assert_eq!(decode(b"II*\0"), Err("not a JPEG"));
        assert_eq!(with(sof, 0), Err(BAD), "no marker");
        assert_eq!([with(sof + 4, 1), with(sof + 4, 17)], [Err(NOT), Err(NOT)], "precision");
        assert_eq!([with(sof + 6, 0), with(sof + 8, 0), with(sof + 9, 0)], [Err(NOT), Err(NOT), Err(NOT)], "height, width, components");
        assert_eq!(with(sof + 11, 0x21), Err("subsampled lossless JPEG not supported"));
        assert_eq!(with(dht + 4, 5), Err(BAD), "table 5");
        assert_eq!(with(sos + 4, 2), Err("unsupported lossless JPEG scan"), "components of the scan");
        assert_eq!(with(sos + 5, 7), Err(BAD), "a component the frame has not");
        assert_eq!(with(sos + 6, 0x10), Err(BAD), "a table not given");
        assert_eq!([with(sos + 7, 0), with(sos + 7, 8)], [Err(NOT), Err(NOT)], "predictor");
        // A category past 16, in the table.
        assert!(with(dht + 21, 17).is_err());
    }

    #[test]
    fn codes_are_at_most_16_bits() {
        // Each count twice the one before makes the longest unlimited codes
        // (17 bits here, with the reserved symbol).
        let freq: [u64; 17] = std::array::from_fn(|i| 1 << i);
        let (symbols, counts) = huffman(&freq);
        assert!(counts[15] > 0, "{counts:?}");
        assert_eq!(symbols.len(), 17);
        assert_eq!(counts.iter().map(|&c| c as usize).sum::<usize>(), 17);
        // Kraft: the codes fit, with the all-ones code left free.
        let kraft: f64 = counts.iter().enumerate().map(|(i, &c)| c as f64 / 2f64.powi(i as i32 + 1)).sum();
        assert!(kraft < 1.0);
        let code = codes(&symbols, &counts);
        assert!(code.iter().all(|&(c, len)| (1..=16).contains(&len) && u32::from(c) != (1 << len) - 1));
    }

    #[test]
    fn compresses_smooth_data() {
        let data: Vec<u16> = (0..256 * 256).map(|i| 20000 + (i % 256) as u16 * 3 + (i / 256) as u16).collect();
        assert!(encode(&data, 256, 256, 1).len() < data.len() * 2 / 4);
    }

    /// Bytes changed by a fixed seed: decoded or refused, never a panic.
    #[test]
    fn damaged_streams_do_not_panic() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let data: Vec<u16> = (0..40 * 20 * 3).map(|i| (i * 977 % 65536) as u16).collect();
        let good = encode(&data, 40, 20, 3);
        for _ in 0..20_000 {
            let mut wild = good.clone();
            for _ in 0..1 + next(4) {
                // Half of them in the headers.
                let at = if next(2) == 0 { next(wild.len()) } else { next(80) };
                wild[at] = next(256) as u8;
            }
            if let Ok((w, h, n, out)) = decode_within(&wild, 10_000) {
                assert_eq!(out.len(), w * h * n);
            }
        }
    }
}
