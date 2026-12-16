// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What the V600's sensor is told: which pixels to read, for how long,
//! with which gain. Times are in the sensor's clock ticks. Rules found on
//! the USB captures (`docs/v600.md`).

/// Pixels and lines of a read (`1E 41`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    /// Sensor pixels, from `start` up to `end`.
    pub start: u16,
    pub end: u16,
    pub lines: u32,
    /// Lines sent together, with one trailer.
    pub block: u32,
    pub kind: Read,
    /// The vertical resolution over 1600, or 3 on the sensor's test.
    pub y_divisor: u8,
    /// The preview's: pixels of 1/800 inch, two of them for a column of
    /// the film's image.
    pub coarse: bool,
}

/// What is done to the samples before they are sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read {
    /// The reference mark: 8 bits.
    Mark,
    /// 8 bits, to set the light.
    Light,
    /// 8 bits, by the infrared pass, with the lamp's carriage still or moving.
    InfraredLight { moving: bool },
    /// 16 bits, a read whose use is not known.
    Unknown,
    /// 16 bits as they are.
    Plain,
    /// Minus the dark levels of `1E 42`.
    White,
    /// Corrected by the shading table, whose white levels have this step.
    Image { white_step: u8 },
}

impl Window {
    pub fn width(&self) -> usize {
        (self.end - self.start) as usize
    }

    pub fn bytes_per_row(&self) -> usize {
        let sample = if matches!(self.kind, Read::Mark | Read::Light | Read::InfraredLight { .. }) { 1 } else { 2 };
        self.columns() * 3 * sample
    }

    /// Pixels in each line sent.
    pub fn columns(&self) -> usize {
        let halved = self.coarse && matches!(self.kind, Read::Image { .. });
        self.width() / if halved { 2 } else { 1 }
    }

    pub fn to_bytes(self) -> [u8; 22] {
        let mut b = [0; 22];
        b[0..2].copy_from_slice(&self.start.to_le_bytes());
        b[2..4].copy_from_slice(&self.end.to_le_bytes());
        b[4..8].copy_from_slice(&self.lines.to_le_bytes());
        b[9] = self.y_divisor;
        b[10] = 1;
        b[16] = 0x80;
        b[18..22].copy_from_slice(&self.block.to_le_bytes());
        match self.kind {
            Read::Mark => (b[8], b[10], b[17]) = (1, 8, 0x80),
            Read::Light => b[8] = 1,
            Read::InfraredLight { moving } => (b[8], b[10], b[17]) = (1, 2, if moving { 0x80 } else { 0 }),
            Read::Unknown => b[10] = 2,
            Read::Plain => {}
            Read::White => (b[11], b[17]) = (0x40, 0x80),
            Read::Image { white_step } => {
                // The low bits: 8 less those of the shading's dark levels.
                let format = 0x80 | (8 - dark_bits(self.y_divisor)) as u8;
                (b[11], b[12], b[15], b[16], b[17]) = (format, 0x80, (white_step.ilog2() as u8) << 4, 0, 0xA0);
            }
        }
        if self.coarse && self.kind != Read::White {
            b[10] = 4;
            if matches!(self.kind, Read::Image { .. }) {
                b[8] = 0x10;
            }
        }
        b
    }
}

/// The bits of a shading word that hold its dark level: more at 6400 dpi,
/// whose pixels differ more.
pub fn dark_bits(y_divisor: u8) -> u32 {
    if y_divisor == FINE { 8 } else { 5 }
}

/// [`Window::y_divisor`] at 6400 dpi.
pub const FINE: u8 = 4;

/// The sensor's windows open every 24 ticks, 48 pixels.
const SLOT: u32 = 24;

fn opening(slot: u32) -> u32 {
    SLOT * (slot + 12) + 16
}

/// Where a 3200 dpi window is on the sensor: its first pixel as `1E 41`
/// counts it is only true with the slot it opens at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub start: u16,
    pub slot: u32,
}

impl Place {
    /// The place of a pixel, counted along the whole sensor: as both
    /// captured programs choose it.
    pub fn of(pixel: u32) -> Self {
        let slot = (pixel + SLOT - 8) / (2 * SLOT);
        Place { start: (pixel - SLOT * slot) as u16, slot }
    }

    /// [`Place::of`] at 6400 dpi, a slot being 96 pixels: the first of the
    /// four kinds of pixels must be the captured one, the others' lines
    /// were measured from it.
    pub fn of_fine(pixel: u32) -> Self {
        let slot = (pixel + 32) / (4 * SLOT);
        Place { start: (pixel - 3 * SLOT * slot) as u16, slot }
    }

    /// The pixel of [`Place::of_fine`].
    pub fn fine_pixel(self) -> u32 {
        self.start as u32 + 3 * SLOT * self.slot
    }

    /// [`Place::line_time`] at 6400 dpi.
    pub fn fine_line_time(self, width: u32) -> u32 {
        let closing = (self.start as u32 + width).next_multiple_of(4) + 480;
        (3 * (closing - opening(self.slot))).div_ceil(8) + 7395
    }

    pub fn pixel(self) -> u32 {
        self.start as u32 + SLOT * self.slot
    }

    /// The time of a line `width` pixels wide.
    pub fn line_time(self, width: u32) -> u32 {
        let closing = (self.start as u32 + width).next_multiple_of(2) + 480;
        (closing - opening(self.slot)).div_ceil(4) + 7395
    }
}

/// `1E 21`: the time of a line, then how long each color is exposed (0:
/// the whole line).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Exposure {
    pub period: u32,
    pub colors: [u32; 3],
}

impl Exposure {
    pub fn whole(period: u32) -> Self {
        Exposure { period, colors: [0; 3] }
    }

    pub fn to_bytes(self) -> [u8; 26] {
        let mut b = [0; 26];
        for (i, v) in [self.period, self.colors[0], self.colors[1], self.colors[2]].into_iter().enumerate() {
            b[3 * i..3 * i + 3].copy_from_slice(&v.to_le_bytes()[..3]);
        }
        b
    }

    /// The sensor's events over a line (the table of type 7): a time, in
    /// half ticks, and what happens then. `window`: the pixels read, told
    /// in all reads but the mark's and the preview's.
    pub fn events(&self, window: Option<(u16, u16)>) -> Vec<u8> {
        // The fixed windows': an odd first pixel goes with the slot before.
        self.events_from(window.map_or(0, |(a, _)| a as u32 / SLOT - a as u32 % 2), window)
    }

    /// The same, the window opening at `slot`: see [`Place`].
    pub fn events_from(&self, slot: u32, window: Option<(u16, u16)>) -> Vec<u8> {
        const FROM: u16 = 0x1000;
        const TO: u16 = 0x2000;
        let mut e: Vec<(u32, u16)> = vec![(0, 0), (40, 0x39C0), (200, 0x39C0), (400, TO)];
        match window {
            None => e[3].1 = FROM,
            Some((_, b)) => {
                let b = b as u32;
                let from = opening(slot);
                if from <= 400 {
                    e[3].1 = FROM;
                } else {
                    e.push((from, FROM));
                }
                e.push((b.next_multiple_of(2) + 480, TO));
            }
        }
        if self.colors != [0; 3] {
            let ends = self.colors.map(|c| 2 * c);
            let (first, last) = (*ends.iter().min().unwrap(), *ends.iter().max().unwrap());
            if window.is_some() {
                e.push((first - 4, 0x3000));
            }
            let mut shut: Vec<(u32, u16)> = Vec::new();
            for (t, color) in ends.into_iter().zip([0x40, 0x80, 0x100]) {
                for t in [t, t + 200] {
                    match shut.iter_mut().find(|s| s.0 == t) {
                        Some(s) => s.1 |= color,
                        None => shut.push((t, color)),
                    }
                }
            }
            shut.sort_unstable();
            e.extend(shut);
            if window.is_some() {
                e.push((last + 204, TO));
            }
        }
        if window.is_some() {
            e.push((2 * self.period - 8, FROM));
        }
        let mut b: Vec<u8> = e.into_iter().flat_map(|(t, f)| [(t as u16).to_le_bytes(), f.to_le_bytes()].concat()).collect();
        b.resize(256, 0xFF);
        b
    }
}

/// `1E 31`: the offset (0x8000: none) and the gain (0 to 63) of each color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Analog {
    pub offsets: [u16; 3],
    pub gains: [u8; 3],
}

impl Analog {
    pub fn gains(gains: [u8; 3]) -> Self {
        Analog { offsets: [0x8000; 3], gains }
    }

    /// Offsets are sent high byte first.
    pub fn to_bytes(self) -> [u8; 12] {
        let mut b = [0; 12];
        for (i, o) in self.offsets.into_iter().enumerate() {
            b[2 * i..2 * i + 2].copy_from_slice(&o.to_be_bytes());
        }
        b[8..11].copy_from_slice(&self.gains);
        b
    }
}

/// The gain of a code, 1 for 0: the amplifier is an AD9826 or alike (the
/// levels measured at two codes agree with its formula).
pub fn gain(code: u8) -> f64 {
    378.0 / (63.0 + 5.0 * (63.0 - code as f64))
}

/// The highest code whose gain is at most `g`.
pub fn gain_code(g: f64) -> u8 {
    (0..=63).rev().find(|&c| gain(c) <= g).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(e: Exposure, w: Option<(u16, u16)>) -> Vec<(u16, u16)> {
        read(e.events(w))
    }

    fn from_slot(e: Exposure, slot: u32, w: (u16, u16)) -> Vec<(u16, u16)> {
        read(e.events_from(slot, Some(w)))
    }

    fn read(b: Vec<u8>) -> Vec<(u16, u16)> {
        assert_eq!(b.len(), 256);
        let u = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        (0..64).map(|i| (u(4 * i), u(4 * i + 2))).take_while(|e| e.0 != 0xFFFF).collect()
    }

    #[test]
    fn events_as_captured() {
        assert_eq!(events(Exposure::whole(5760), None), [(0, 0), (40, 0x39C0), (200, 0x39C0), (400, 0x1000)]);
        let light = events(Exposure::whole(9616), Some((4786, 13426)));
        assert_eq!(light[3..], [(400, 0x2000), (5080, 0x1000), (13906, 0x2000), (19224, 0x1000)]);
        // Green and blue together, the window starting at once.
        let e = Exposure { period: 16528, colors: [7472, 8913, 8913] };
        assert_eq!(
            events(e, Some((100, 196)))[3..],
            [(400, 0x1000), (676, 0x2000), (14940, 0x3000), (14944, 0x40), (15144, 0x40), (17826, 0x180), (18026, 0x180), (18030, 0x2000), (33048, 0x1000)]
        );
        // Blue before green, an odd first pixel.
        let e = Exposure { period: 17216, colors: [8144, 9605, 9594] };
        assert_eq!(
            from_slot(e, 303, (7301, 10037))[4..],
            [(7576, 0x1000), (10518, 0x2000), (16284, 0x3000), (16288, 0x40), (16488, 0x40), (19188, 0x100), (19210, 0x80), (19388, 0x100), (19410, 0x80), (19414, 0x2000), (34424, 0x1000)]
        );
    }

    #[test]
    fn places_as_captured() {
        // Epson Scan's origin was at 9515, 9501 or 9517, VueScan's at 9516
        // or 9501.
        for (origin, x, start, slot, width, time) in [
            (9515, 276, 4895, 204, 2960, 8184),
            (9515, 306, 4925, 204, 2928, 8184),
            (9515, 102, 4817, 200, 3120, 8224),
            (9515, 4907, 7222, 300, 2864, 8168),
            (9515, 306, 4925, 204, 7472, 9320),
            (9501, 359, 4940, 205, 2880, 8168),
            (9501, 373, 4930, 206, 2784, 8136),
            (9501, 216, 4869, 202, 3040, 8208),
            (9517, 5056, 7301, 303, 2736, 8136),
            (9516, 4932, 7224, 301, 2992, 8192),
            (9516, 4900, 7216, 300, 3040, 8208),
        ] {
            let p = Place::of(origin + x);
            assert_eq!(p, Place { start, slot });
            assert_eq!(p.pixel(), origin + x);
            assert_eq!(p.line_time(width).next_multiple_of(8), time, "{x}");
        }
    }

    #[test]
    fn places_at_6400_dpi_as_captured() {
        for (pixel, start, slot) in [(19125 + 613, 4978, 205), (19125 + 511, 4948, 204)] {
            let p = Place::of_fine(pixel);
            assert_eq!((p, p.fine_pixel()), (Place { start, slot }, pixel));
            assert_eq!(p.fine_line_time(5728).next_multiple_of(8), 9632);
        }
        // The whole film area, to set the light.
        assert_eq!(Place { start: 4820, slot: 200 }.fine_line_time(17280).next_multiple_of(8), 13952);
    }

    #[test]
    fn windows_as_captured() {
        let hex = |w: Window| w.to_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>();
        let w = Window { start: 7224, end: 10216, lines: 32, block: 32, kind: Read::White, y_divisor: 2, coarse: false };
        assert_eq!(hex(w), "381ce827200000000002014000000000808020000000");
        assert_eq!(w.bytes_per_row(), 2992 * 6);
        let image = Window { lines: 4698, block: 14, kind: Read::Image { white_step: 8 }, ..w };
        assert_eq!(hex(image), "381ce8275a120000000201838000003000a00e000000");
        let fine = Window { start: 4978, end: 10706, lines: 9200, block: 7, kind: Read::Image { white_step: 32 }, y_divisor: 4, coarse: false };
        assert_eq!(hex(fine), "7213d229f0230000000401808000005000a007000000");
        let mark = Window { start: 3215, end: 3599, lines: 150, block: 150, kind: Read::Mark, y_divisor: 1, coarse: false };
        assert_eq!(hex(mark), "8f0c0f0e960000000101080000000000808096000000");
        assert_eq!(mark.bytes_per_row(), 1152);
        let w = Window { start: 2641, end: 4257, lines: 4, block: 4, kind: Read::Unknown, y_divisor: 1, coarse: false };
        assert_eq!(hex(w), "510aa110040000000001020000000000800004000000");
        let w = Window { start: 4543, end: 13887, lines: 490, block: 245, kind: Read::InfraredLight { moving: true }, y_divisor: 3, coarse: false };
        assert_eq!(hex(w), "bf113f36ea01000001030200000000008080f5000000");
    }

    #[test]
    fn gains_of_the_amplifier() {
        assert_eq!(gain(0), 1.0);
        assert!((gain(63) - 6.0).abs() < 1e-9);
        assert_eq!(gain_code(gain(30) + 1e-6), 30);
        assert_eq!(gain_code(0.5), 0);
        let a = Analog { offsets: [0x8C00, 0x9000, 0x8800], gains: [0x10, 0x1D, 0x2C] };
        assert_eq!(a.to_bytes(), [0x8C, 0, 0x90, 0, 0x88, 0, 0, 0, 0x10, 0x1D, 0x2C, 0]);
    }
}
