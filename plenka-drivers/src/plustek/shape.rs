// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from OptiScan 135, Copyright (c) 2026 sasha_nordiclab (MIT, see mod.rs).

//! What the OpticFilm 135 and 135i are sent differently: the values of the
//! start-up, and those of a scan at each resolution.

use super::tables::{self, curve, packed, steps, Group};

/// Ticks of a line, whatever the resolution.
pub const LINE_PERIOD: u32 = 14000;
/// Lines of the shading measures.
pub const SHADING_LINES: usize = 128;
/// Pixels of a line of the sensor read for the light's level; twice as many
/// with both its rows.
pub const SENSOR_PIXELS: usize = 5184;
/// Pixels of the short lines, for the black.
pub const SHORT_PIXELS: usize = 512;

/// Register groups, each one transfer.
pub type Lines = Vec<Vec<(u16, u8)>>;

fn lines(groups: &[Group]) -> Lines {
    groups.iter().map(|g| g.to_vec()).collect()
}

/// `base` with other values in some registers, each in its place.
fn with(mut base: Lines, values: &[(u16, u8)]) -> Lines {
    for &(reg, v) in values {
        let place = base.iter_mut().flatten().find(|r| r.0 == reg);
        place.unwrap_or_else(|| panic!("register {reg:03x} is not in these lines")).1 = v;
    }
    base
}

/// A value over registers from `first` on, the highest byte first.
fn wide<const N: usize>(first: u16, value: usize) -> [(u16, u8); N] {
    std::array::from_fn(|i| (first + i as u16, (value >> (8 * (N - 1 - i))) as u8))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Of135,
    Of135i,
}

impl Kind {
    /// The resolutions along the holder of the passes, with infrared or not.
    pub fn resolutions(self, infrared: bool) -> &'static [u32] {
        match (self, infrared) {
            (Kind::Of135, false) => &[300, 3600],
            (Kind::Of135, true) => &[],
            (Kind::Of135i, false) => &[600, 1200, 3600, 7200],
            (Kind::Of135i, true) => &[3600],
        }
    }

    /// The start-up registers; a 135i's reg 0x37 is written as it was read.
    pub fn base_regs(self, reg37: u8) -> Vec<(u16, u8)> {
        let base = vec![tables::BASE_REGS.to_vec()];
        let regs = match self {
            Kind::Of135 => base,
            Kind::Of135i => with(base, &[(0x35, 0xFB), (0x37, reg37), (0x3B, 0x00), (0x3C, 0x00)]),
        };
        regs.into_iter().flatten().chain(tables::EXT_REGS.iter().copied()).collect()
    }

    /// Written to reg 0x13 when a buffer access ends.
    pub fn refresh(self) -> u8 {
        if self == Kind::Of135 { 0x0F } else { 0x0D }
    }

    /// The fast moves before a scan is set up.
    pub fn start_table(self) -> Vec<u8> {
        packed(&match self {
            Kind::Of135 => curve(250, (30, 4800, 180), None),
            Kind::Of135i => curve(500, (30, 2500, 180), None),
        })
    }

    /// The fast moves once a scan has set its clock.
    pub fn scan_clock_table(self) -> Vec<u8> {
        packed(&match self {
            Kind::Of135 => curve(400, (30, 4800, 180), None),
            Kind::Of135i => curve(532, (30, 2500, 180), None),
        })
    }
}

/// Levels the calibration aims at, of 0x10000 for full scale.
#[derive(Debug, Clone)]
pub struct Levels {
    /// Open light, by the front end's gains.
    pub line: [u32; 3],
    /// Open light in the picture, by the shading table.
    pub open: [u32; 3],
    /// The same in the infrared.
    pub open_infrared: [u32; 3],
    /// Black added after the dark lines (the picture's black is then not 0).
    pub black: i32,
}

impl Levels {
    /// Open light at three quarters of full scale and black at 0: a linear
    /// transmission, where Plustek's levels cut the light of clear film off.
    pub fn linear(kind: Kind) -> Self {
        let open = [0xC000; 3];
        Levels { line: if kind == Kind::Of135 { open } else { [0xD600; 3] }, open, open_infrared: open, black: 0 }
    }

    /// Plustek's.
    #[cfg(test)]
    pub fn vendor(kind: Kind) -> Self {
        let (line, open) = if kind == Kind::Of135 { (0x14000, [0x14000, 0x14000, 0x15000]) } else { (0xD600, [0x14000, 0x14800, 0x15600]) };
        Levels { line: [line; 3], open, open_infrared: [0xF000; 3], black: 0x200 }
    }
}

/// A scan of the whole holder at one resolution.
pub struct Shape {
    pub kind: Kind,
    /// An infrared line, then a color line, in turn.
    pub infrared: bool,
    /// Pixels of a line of the pass.
    pub pixels: usize,
    /// Pixels of the line read for the light's level.
    pub sensor: usize,
    /// Lines of the pass, the infrared ones included.
    pub lines: usize,
    /// Lines of a read.
    pub read_lines: usize,
    /// The end of the scan's set-up.
    pub access: u8,
    pub mode: Lines,
    /// The front end's gains and offsets at first.
    pub front_end: (u16, u16),
    /// Reg 0x32 with the home sensor selected, and with the loader's.
    pub reg32: (u8, u8),
    pub clock: Lines,
    pub short: Lines,
    pub line: Lines,
    pub dark: Lines,
    pub white: Lines,
    pub pass: Lines,
    pub scan_table: Vec<u8>,
}

impl Shape {
    pub fn line_bytes(&self) -> usize {
        self.pixels * 6
    }

    pub fn new(kind: Kind, dpi: u32, infrared: bool) -> Shape {
        assert!(kind.resolutions(infrared).contains(&dpi), "no pass at {dpi} dpi");
        match kind {
            Kind::Of135 => Shape::of_135(dpi),
            Kind::Of135i if infrared => Shape::of_135i_infrared(),
            Kind::Of135i => Shape::of_135i(dpi),
        }
    }

    fn of_135(dpi: u32) -> Shape {
        let table = curve(400, (30, 6000, 180), Some(LINE_PERIOD * dpi / 7200));
        let (count, pixels) = (holder_lines(dpi), SENSOR_PIXELS);
        let pass = with(lines(tables::PASS), &pass_values(&table, count, pixels));
        Shape {
            kind: Kind::Of135,
            infrared: false,
            pixels,
            sensor: SENSOR_PIXELS,
            lines: count,
            read_lines: 16,
            access: 0x0C,
            mode: lines(tables::SCAN_MODE_TABLE),
            front_end: (0, 0),
            reg32: (0x9D, 0x9F),
            clock: lines(tables::CLOCK_BLOCK),
            short: lines(tables::CAL_SHORT),
            line: lines(tables::CAL_LINE),
            dark: lines(tables::CAL_DARK),
            white: lines(tables::CAL_WHITE),
            pass,
            scan_table: packed(&table),
        }
    }

    /// The 135i: another clock, 32 banks of shading, a line of 5256 pixels.
    /// At 7200 dpi both rows of the sensor are read: twice the pixels, a line
    /// in two line periods, and one shading table for the two.
    fn of_135i(dpi: u32) -> Shape {
        // Pixels made of the sensor's 5256, and what follows: registers of
        // the dark and white lines, lines of a read.
        let both = dpi > 3600;
        let rows = 1 + both as usize;
        let (across, pixels, dark, (white_steps, white_buffer), read_lines) = match dpi {
            600 => (200, 876, 0x01, (0x0B, 0x07), 99),
            1200 => (400, 1752, 0x02, (0x0B, 0x0D), 49),
            3600 => (1200, 5256, 0x04, (0x04, 0x1F), 16),
            _ => (1200, 2 * 5256, 0x08, (0x03, 0x3E), 8),
        };
        let fine = dpi >= 3600;
        let table = curve(266, (30, 5000, 180), Some(LINE_PERIOD * dpi / 7200 * rows as u32));
        // Four lines more at 7200 dpi, those between the two rows.
        let count = holder_lines(dpi) + if both { 4 } else { 0 };
        let sensor = SENSOR_PIXELS * rows;
        let longest = |pixels: usize| wide::<2>(0x29, 10807 + pixels / if fine { 2 } else { 4 });
        let window = [&wide::<2>(0x2C, across)[..], &wide::<2>(0x86, 35 + 5256 * rows), &longest(pixels)].concat();
        let still = [&window[..], &[(0x1D, fine as u8 + both as u8)]].concat();
        // The first group begins with reg 0x1C there.
        let mut mode = with(lines(tables::SCAN_MODE_TABLE), &[(0x15, 0x90), (0x3B, 0x00), (0x3C, 0x01), (0x91, 0x2A), (0x92, 0xF8), (0x0B, 0x8C)]);
        let at = mode[0].iter().position(|r| r.0 == 0x1C).expect("reg 0x1C");
        let first = mode[0].remove(at);
        mode[0].insert(0, first);
        if dpi == 600 {
            mode = with(mode, &[(0x3B, 0x02), (0x3C, 0x00)]);
        }
        if both {
            mode = with(mode, tables::BOTH_ROWS);
        }
        let mut line = with(lines(tables::CAL_LINE), &longest(sensor));
        if both {
            line = with(line, &[&wide::<2>(0x86, 35 + sensor)[..], &[(0x2B, 0x08)]].concat());
        }
        Shape {
            kind: Kind::Of135i,
            infrared: false,
            pixels,
            sensor,
            lines: count,
            read_lines,
            access: 0x0E,
            mode,
            front_end: (0x1C, 0x80),
            reg32: match dpi {
                600 => (0x8D, 0x8F),
                7200 => (0x15, 0x17),
                _ => (0x95, 0x97),
            },
            clock: buffer_layout(32),
            short: with(lines(tables::CAL_SHORT), &longest(SHORT_PIXELS)),
            line,
            dark: with(lines(tables::CAL_DARK), &[&still[..], &[(0x2B, dark)]].concat()),
            white: with(lines(tables::CAL_WHITE), &[&still[..], &[(0xA5, white_steps), (0xAB, white_steps), (0x2B, white_buffer)]].concat()),
            pass: with(lines(tables::PASS), &[&window[..], &[(0x91, 0x2A), (0x92, 0xF8), (0x1D, both as u8)], &pass_values(&table, count, pixels)].concat()),
            scan_table: packed(&table),
        }
    }

    /// The 135i's pass with infrared: a line of each light in turn, each
    /// with its shading table, at half the speed.
    fn of_135i_infrared() -> Shape {
        let m = Shape::of_135i(3600);
        let table = curve(266, (30, 5000, 180), Some(LINE_PERIOD));
        let count = 2 * m.lines - 40;
        let longest = wide::<2>(0x29, 4 * 2681 - 1 + 5256 / 2);
        let still = [&longest[..], &[(0x26, 0x01), (0x27, 0x00)]].concat();
        let mut clock = buffer_layout(64);
        clock.splice(0..3, [vec![(0xD0, 0x0A)], vec![(0xD1, 0x1A)]]);
        let mut short: Lines = vec![m.short[0].iter().copied().filter(|r| r.0 != 0x0D).collect()];
        short[0].push((0x27, 0x02));
        short.push(vec![(0x28, 0x00), (0x29, 0x2A), (0x2A, 0xE3), (0x2B, 0x01)]);
        Shape {
            infrared: true,
            lines: count,
            mode: with(m.mode, &[(0x0C, 0x01), (0x19, 0x08), (0x32, 0xBF)]),
            clock,
            short,
            line: with(m.line, &[(0x27, 0x02), (0x29, 0x34), (0x2A, 0x03)]),
            dark: with(m.dark, &still),
            white: with(m.white, &still),
            pass: with(m.pass, &[&longest[..], &pass_values(&table, count, 5256)].concat()),
            scan_table: packed(&table),
            ..m
        }
    }

    /// The same scan for a 135i that has scanned already since it was
    /// started: `after_pass` when the holder did not go out since.
    pub fn later(self, after_pass: bool) -> Shape {
        if self.kind == Kind::Of135 {
            return self;
        }
        // Buffers for 8 lines, 1 at first.
        let eight = |pixels: usize| [(0x2B, (8 * pixels * 6).div_ceil(0x2000) as u8)];
        let line_bytes = self.pixels;
        Shape {
            mode: if after_pass { rising(self.mode) } else { self.mode },
            short: with(self.short, &eight(SHORT_PIXELS)),
            line: with(self.line, &eight(self.sensor)),
            dark: with(self.dark, &eight(line_bytes)),
            ..self
        }
    }
}

/// The scan's register table in the order Plustek's program sends it after
/// a pass.
fn rising(mode: Lines) -> Lines {
    const LAST: [u16; 7] = [0x90, 0x91, 0x92, 0x03, 0x31, 0x88, 0x89];
    let mut mode = mode;
    let high = mode.pop().expect("the registers above ff");
    let mut regs: Vec<(u16, u8)> = mode.into_iter().flatten().filter(|r| !(0x8A..=0x8F).contains(&r.0)).collect();
    regs.sort_by_key(|r| (LAST.iter().position(|&l| l == r.0).map_or(0, |i| i + 1), r.0));
    regs.chunks(32).map(<[_]>::to_vec).chain([high]).collect()
}

/// Lines of a pass over the ten inches of the holder.
fn holder_lines(dpi: u32) -> usize {
    (10 * dpi + 48 * dpi / 7200 + 1 + 54 * dpi / 1000) as usize
}

/// The registers of a pass that follow from its table and its lines.
fn pass_values(table: &[u16], count: usize, pixels: usize) -> Vec<(u16, u8)> {
    let n = steps(table);
    let ramp: u32 = table[..n].iter().map(|&t| t as u32).sum();
    let buffers = ((ramp + LINE_PERIOD) / LINE_PERIOD) as usize * pixels * 6;
    [&wide::<3>(0x25, count)[..], &[(0xA5, n as u8), (0xAB, n as u8), (0x2B, buffers.div_ceil(0x2000).max(1) as u8)]].concat()
}

/// Registers d0-f8: the chip's memory with `banks` banks of shading table,
/// then six line buffers.
pub fn buffer_layout(banks: usize) -> Lines {
    let first = 40 + 4 * banks;
    let size = (16384 - first) / 6;
    let mut out: Lines = [0xD0, 0xD1, 0xD2].iter().map(|&r| vec![(r, 0x0A)]).collect();
    for k in 0..6 {
        let start = first + k * size;
        for (reg, v) in [(0xE0, start), (0xE2, start + size - 1)] {
            out.push(wide::<2>(reg + 4 * k as u16, v).to_vec());
        }
    }
    out.push(vec![(0xF8, 0x05)]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recorded_values_come_out_of_the_arithmetic() {
        assert_eq!(buffer_layout(8), lines(tables::CLOCK_BLOCK));
        // The pass recorded from a 135 at 3600 dpi.
        let m = Shape::new(Kind::Of135, 3600, false);
        assert_eq!((m.lines, m.pass), (36219, lines(tables::PASS)));
        let m = Shape::new(Kind::Of135, 300, false);
        assert_eq!((m.lines, m.scan_table[510..].to_vec()), (3019, 583u16.to_le_bytes().to_vec()));
        assert_eq!([600, 1200].map(holder_lines), [6037, 12073]);
        let value = |l: &Lines, reg: u16| l.iter().flatten().find(|r| r.0 == reg).unwrap().1;
        for (dpi, n, buffers) in [(600, 0x75, 0x10), (1200, 0x23, 0x14), (3600, 0x06, 0x1F), (7200, 0x02, 0x2F)] {
            let m = Shape::new(Kind::Of135i, dpi, false);
            assert_eq!([0xA5, 0xAB, 0x2B].map(|r| value(&m.pass, r)), [n, n, buffers], "{dpi} dpi");
        }
        let m = Shape::new(Kind::Of135i, 3600, true);
        assert_eq!([0xA5, 0xAB, 0x2B].map(|r| value(&m.pass, r)), [0x03, 0x03, 0x1B]);
        // Later scans: buffers for 8 lines.
        assert_eq!(value(&m.later(true).dark, 0x2B), 0x1F);
    }
}
