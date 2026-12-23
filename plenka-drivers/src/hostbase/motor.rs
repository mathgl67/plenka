// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The V600's two carriages, the lamp's (in the lid) and the sensor's:
//! their moves, and the checks that keep them within what the captures
//! show. All in steps of 1/1600 inch. See `docs/v600.md`.

use crate::{Error, Result};

/// Which carriages `1E 01` moves (`1E 25`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carriage {
    Lamp = 0,
    Sensor = 2,
    Both = 3,
}

/// Where the carriages are, as `1E 86` tells: 0 is home.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Positions {
    pub lamp: i32,
    pub sensor: i32,
}

/// The farthest each carriage went in the captures, counted from home. The
/// lamp's: Epson Scan's preview of the whole film area, from the cold start.
/// The sensor's: Epson Scan's scan of the whole document glass (capture D5);
/// the infrared pass of a frame at the film's end needs more than the
/// preview's 16807, as it starts 1040 steps further.
pub const FARTHEST: Positions = Positions { lamp: 17517, sensor: 20053 };

impl Positions {
    pub fn parse(reply: &[u8]) -> Self {
        let at = |i: usize| u16::from_le_bytes([reply[i], reply[i + 1]]) as i32;
        Positions { lamp: at(0), sensor: at(2) }
    }

    /// Where `m` brings them; an error when it is out of the range seen.
    pub fn after(self, carriage: Carriage, m: &Move) -> Result<Self> {
        let d = if m.backward { -m.distance() } else { m.distance() };
        let mut p = self;
        if carriage != Carriage::Sensor {
            p.lamp += d;
        }
        if carriage != Carriage::Lamp {
            p.sensor += d;
        }
        let within = |at: i32, max: i32| (0..=max).contains(&at);
        if !within(p.lamp, FARTHEST.lamp) || !within(p.sensor, FARTHEST.sensor) {
            return Err(Error::Invalid(format!(
                "this would move the carriages to {} and {}, outside 0 to {} and {}: not done",
                p.lamp, p.sensor, FARTHEST.lamp, FARTHEST.sensor
            )));
        }
        Ok(p)
    }
}

/// `1E 01`: one move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    /// Steps at full speed.
    pub steps: u32,
    /// Steps before the first line of a read, within `steps`.
    pub lead: u16,
    /// Steps to reach that speed and to stop, from the table sent before:
    /// 0 for a speed that needs none.
    pub accelerate: u16,
    pub stop: u16,
    pub backward: bool,
    /// The rest of the last byte: what kind of move it is.
    kind: u8,
}

impl Move {
    /// A fast move over `distance` steps, with the [`travel`] table.
    pub fn travel(distance: u32) -> Result<Self> {
        Self::fast(distance, 512)
    }

    /// A fast move with the [`lamp`] table.
    pub fn short(distance: u32) -> Result<Self> {
        Self::fast(distance, 256)
    }

    fn fast(distance: u32, accelerate: u16) -> Result<Self> {
        let steps = distance
            .checked_sub(accelerate as u32 + 256)
            .filter(|&s| s > 0)
            .ok_or_else(|| Error::Invalid(format!("{distance} steps are too few for a fast move")))?;
        Ok(Move { steps, lead: 0, accelerate, stop: 256, backward: false, kind: 0x10 })
    }

    pub fn back(self) -> Self {
        Move { backward: true, ..self }
    }

    /// A slow move, without acceleration.
    pub fn slow(steps: u32) -> Self {
        Move { steps, lead: 0, accelerate: 0, stop: 0, backward: false, kind: 0x18 }
    }

    /// While lines are read, at their speed.
    pub fn read(steps: u32, lead: u16) -> Self {
        Move { steps, lead, accelerate: 0, stop: 0, backward: false, kind: 0x08 }
    }

    /// The read of the reference mark, with the [`mark`] table.
    pub const MARK: Move = Move { steps: 1328, lead: 128, accelerate: 256, stop: 256, backward: false, kind: 0x02 };

    /// The preview's read, four steps a line, with the [`preview`] table.
    pub fn preview(lines: u32) -> Self {
        Move { steps: 4 * lines + 128, ..Self::MARK }
    }

    /// Steps made in all.
    pub fn distance(&self) -> i32 {
        self.steps as i32 + self.accelerate as i32 + self.stop as i32
    }

    pub fn to_bytes(self) -> [u8; 12] {
        let mut b = [0; 12];
        b[0..4].copy_from_slice(&self.steps.to_le_bytes());
        b[4..6].copy_from_slice(&self.lead.to_le_bytes());
        b[6..8].copy_from_slice(&self.accelerate.saturating_sub(1).to_le_bytes());
        b[8..10].copy_from_slice(&self.stop.saturating_sub(1).to_le_bytes());
        b[10] = self.kind | if self.backward { 0x20 } else { 0 };
        b
    }
}

/// Step periods at a constant acceleration, from `start` to about `end`
/// over `n` steps and no shorter than `last`: the captured tables, but for
/// a few periods one unit off (`corrections`: index, difference).
fn ramp(n: usize, start: f64, end: f64, last: u16, corrections: &[(usize, i16)]) -> Vec<u16> {
    let z = ((start / end).powi(2) - 1.0) / n as f64;
    let mut t: Vec<u16> = (0..n).map(|i| ((start / (1.0 + z * i as f64).sqrt()) as u16).max(last)).collect();
    for &(i, d) in corrections {
        t[i] = t[i].wrapping_add_signed(d);
    }
    t
}

fn bytes(t: &[u16]) -> Vec<u8> {
    t.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// The table of the long moves: 512 steps to start, then 256 to stop.
pub fn travel() -> Vec<u8> {
    let up = [
        (0, 1), (1, 1), (2, -1), (7, -1), (13, -1), (17, -1), (18, -1),
        (44, -1), (201, 1), (221, 1), (241, 1), (284, 1), (296, 1), (460, 1),
    ];
    let down = [
        (1, -3), (2, -3), (3, -3), (4, -2), (5, -2), (6, -2), (7, -1), (8, -1),
        (9, -1), (10, -1), (11, -1), (12, -1), (13, -1), (15, -1), (16, -1), (18, -1),
        (19, -1), (20, -1), (22, -1), (32, -1), (36, -1), (155, 1), (177, 1), (209, 1),
    ];
    bytes(&[ramp(512, 2499.0, 221.89, 222, &up), ramp(256, 2500.4, 221.55, 222, &down)].concat())
}

/// The table of the reference mark's read.
pub fn mark() -> Vec<u8> {
    bytes(&ramp(512, 1249.85, 359.52, 360, &[(8, 1), (407, -1)]))
}

/// The table of the preview's read.
pub fn preview() -> Vec<u8> {
    bytes(&ramp(512, 1250.0, 479.4, 480, &[]))
}

/// The table of the infrared pass's short moves.
pub fn lamp() -> Vec<u8> {
    let c = [
        (0, 1), (1, -1), (2, -2), (3, -1), (4, -1), (5, -1), (6, -1), (7, -1), (8, -1),
        (9, -1), (10, -1), (15, -1), (27, -1), (118, 1), (169, 1), (198, 1), (213, 1),
    ];
    bytes(&ramp(256, 2499.0, 249.24, 250, &c))
}

#[cfg(test)]
mod tests {
    use super::super::firmware::crc32;
    use super::*;

    #[test]
    fn the_tables_are_the_captured_ones() {
        assert_eq!(crc32(&travel()), 0x0641_9ccd);
        assert_eq!(crc32(&mark()), 0x2e49_10aa);
        assert_eq!(crc32(&lamp()), 0x8460_866a);
        assert_eq!(crc32(&preview()), 0x5c3f_99f8);
    }

    #[test]
    fn moves_as_captured() {
        let hex = |m: Move| m.to_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(Move::travel(1430).unwrap()), "960200000000ff01ff001000");
        assert_eq!(hex(Move::MARK), "300500008000ff00ff000200");
        assert_eq!(hex(Move::travel(1120).unwrap().back()), "600100000000ff01ff003000");
        assert_eq!(hex(Move::short(720).unwrap().back()), "d00000000000ff00ff003000");
        assert_eq!(hex(Move::slow(554)), "2a0200000000000000001800");
        assert_eq!(hex(Move::preview(3836)), "703c00008000ff00ff000200");
        assert_eq!(hex(Move::read(2381, 32)), "4d0900002000000000000800");
        assert!(Move::travel(768).is_err());
    }

    #[test]
    fn nothing_leaves_the_range_seen() {
        let p = Positions { lamp: 1430, sensor: 720 };
        let m = Move::travel(1120).unwrap();
        assert_eq!(p.after(Carriage::Both, &m).unwrap(), Positions { lamp: 2550, sensor: 1840 });
        assert_eq!(p.after(Carriage::Lamp, &m.back()).unwrap(), Positions { lamp: 310, sensor: 720 });
        let e = p.after(Carriage::Both, &m.back()).unwrap_err().to_string();
        assert!(e.contains("outside 0 to 17517"), "{e}");
        assert!(p.after(Carriage::Sensor, &Move::travel(19334).unwrap()).is_err());
        assert!(p.after(Carriage::Sensor, &Move::travel(19333).unwrap()).is_ok());
    }
}
