// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from OptiScan 135, Copyright (c) 2026 sasha_nordiclab (MIT, see mod.rs).

//! From the calibration's lines to the codes of the analog front end and to
//! the shading table (pure computations).

/// The two offset codes the black is measured at.
pub const OFFSETS: [u16; 2] = [0x80, 0xFF];
/// The last gain code: 6 times.
pub const LAST_GAIN: u16 = 63;

/// The 16-bit samples of image data.
pub fn samples(data: &[u8]) -> Vec<u16> {
    data.as_chunks::<2>().0.iter().map(|&b| u16::from_le_bytes(b)).collect()
}

/// Mean of a line's covered pixels, those of `range`, by channel.
pub fn black(line: &[u16], range: std::ops::Range<usize>) -> [i32; 3] {
    let n = range.len() as i32;
    std::array::from_fn(|c| range.clone().map(|p| line[3 * p + c] as i32).sum::<i32>() / n)
}

/// The brightest mean of four pixels of a line, by channel.
pub fn white(line: &[u16]) -> [i32; 3] {
    std::array::from_fn(|c| line.chunks(12).map(|b| b.iter().skip(c).step_by(3).map(|&v| v as i32).sum::<i32>() / (b.len() / 3).max(1) as i32).max().unwrap_or(0))
}

/// The gain of a code: 1 to 6.
pub fn code_gain(code: u16) -> f64 {
    6.0 / (6.0 - 5.0 * code as f64 / 63.0)
}

/// The largest code whose gain is `gain` at most.
pub fn gain_code(gain: f64) -> u16 {
    if gain <= 1.0 { 0 } else { ((75.6 - 75.6 / gain) as u16).min(LAST_GAIN) }
}

/// Signed offset moved so that black changes by `delta`, `span` being its
/// change from the first of [`OFFSETS`] to the second.
pub fn moved(offset: i32, delta: i32, span: i32) -> i32 {
    (offset + delta * (OFFSETS[1] - OFFSETS[0]) as i32 / if span == 0 { 1 } else { span }).clamp(-255, 255)
}

/// The register value of a signed offset.
pub fn offset_code(offset: i32) -> u16 {
    if offset >= 0 { offset as u16 } else { 0x100 | -offset as u16 }
}

/// The level of every sample over the shading lines: the 16 highest and the
/// 16 lowest left out, the others' mean.
pub fn shading_level(lines: &[u16], line: usize) -> Vec<u32> {
    let rows = lines.len() / line;
    let mut column = vec![0u16; rows];
    (0..line)
        .map(|x| {
            for (v, row) in column.iter_mut().zip(lines.chunks_exact(line)) {
                *v = row[x];
            }
            column.sort_unstable();
            let kept = &column[16..rows - 16];
            kept.iter().map(|&v| v as u32).sum::<u32>() / kept.len() as u32
        })
        .collect()
}

/// A shading table as it is sent, and the length announced: a dark and a
/// gain for every sample, 126 of them in each block of 512 bytes.
pub fn table(entries: impl Iterator<Item = (u32, u32)>) -> (Vec<u8>, usize) {
    let entries: Vec<(u32, u32)> = entries.collect();
    let mut wire = Vec::with_capacity(entries.len().div_ceil(126) * 512);
    for block in entries.chunks(126) {
        for &(dark, gain) in block {
            wire.extend((dark.min(0xFFFF) as u16).to_le_bytes());
            wire.extend((gain.min(0xFFFF) as u16).to_le_bytes());
        }
        wire.resize(wire.len().next_multiple_of(512), 0);
    }
    (wire, entries.len() / 126 * 512 + entries.len() % 126 * 4)
}

/// The gain that brings a white of `white` to `level`.
pub fn shading_gain(white: u32, level: u32, unity: u32) -> u32 {
    if white == 0 { 0xFFFF } else { (level as u64 * unity as u64 / white as u64).min(0xFFFF) as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The levels and codes of a recorded scan (OptiScan's tests/test_afe.py).
    #[test]
    fn the_codes_of_a_recorded_scan() {
        let pair = |low: [i32; 3], high: [i32; 3]| -> ([i32; 3], [i32; 3]) {
            let span: [i32; 3] = std::array::from_fn(|c| high[c] - low[c]);
            (std::array::from_fn(|c| moved(0xFF, -high[c], span[c])), span)
        };
        assert_eq!(pair([2544, 2642, 2583], [5112, 5117, 5068]).0, [3, -7, -4]);
        assert_eq!([30990, 41294, 34843].map(|w| gain_code(0x14000 as f64 / w as f64)), [47, 37, 43]);
        let (zero, span) = pair([6766, 5016, 5885], [13593, 10076, 11875]);
        assert_eq!(zero, [3, 3, 4]);
        let dark: [i32; 3] = std::array::from_fn(|c| moved(zero[c], 0x300, span[c]));
        assert_eq!(dark, [17, 22, 20]);
        assert_eq!(std::array::from_fn(|c| moved(dark[c], 0x200, span[c])), [26, 34, 30]);
        assert_eq!((offset_code(-7), offset_code(7)), (0x107, 7));
        assert_eq!((gain_code(1.0), gain_code(9.0), gain_code(code_gain(20) + 1e-9)), (0, 63, 20));
    }

    #[test]
    fn shading_levels_and_table() {
        // 128 lines of two samples; 16 outliers at each end are left out.
        let lines: Vec<u16> = (0..128).flat_map(|i| [if i < 16 { 0 } else if i < 32 { 65535 } else { 100 }, 7]).collect();
        assert_eq!(shading_level(&lines, 2), [100, 7]);
        let (wire, announced) = table((0..127).map(|i| (i, 0x4000)));
        assert_eq!((wire.len(), announced), (1024, 516));
        assert_eq!((&wire[504..512], &wire[512..516]), (&[0u8; 8][..], &[126, 0, 0, 0x40][..]));
        assert_eq!((shading_gain(0x8000, 0xC000, 0x4000), shading_gain(0, 1, 1)), (0x6000, 0xFFFF));
        let line: Vec<u16> = (0..8).flat_map(|i| [i, 2 * i, 100]).collect();
        assert_eq!((white(&line), black(&line, 1..3)), ([5, 11, 100], [1, 3, 100]));
    }
}
