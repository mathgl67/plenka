// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A V600 for the tests, as far as its captures tell: it lights, moves and
//! reads a made-up film, and panics at whatever a real one was never
//! asked.

use std::collections::VecDeque;

use super::motor::{Positions, FARTHEST};
use crate::transport::Transport;
use crate::{Error, Result};

fn u16_at(b: &[u8], i: usize) -> u32 {
    u16::from_le_bytes([b[i], b[i + 1]]) as u32
}

/// A command: its code, what was sent after it.
pub(crate) type Sent = (u8, Vec<u8>);

/// How long the parameters of a command are; `None` when it has none.
fn params(command: u8) -> Option<usize> {
    Some(match command {
        0x57 => 42,
        0x25 | 0x11 | 0xA2 | 0x87 | 0x45 => 1,
        0x01 | 0x31 | 0x22 => 12,
        0x5A | 0x8A => 4,
        0x21 => 26,
        0x41 => 22,
        0x42 => 24,
        0x43 => 18,
        0x84 => 8,
        _ => return None,
    })
}

/// The commands a host sends, taken out of its writes, with the
/// acknowledgments; what they mean is for [`V600`] and the replay.
#[derive(Default)]
pub(crate) struct Commands {
    waiting: Option<(u8, Vec<u8>, usize)>,
    pub status_polls: usize,
}

pub(crate) enum Heard {
    /// Nothing to do yet but acknowledge, or not even that.
    Ack,
    Silent,
    Status,
    Done(Sent),
}

impl Commands {
    pub fn write(&mut self, data: &[u8]) -> Heard {
        if let Some((command, mut got, want)) = self.waiting.take() {
            got.extend_from_slice(data);
            let mut want = want;
            if command == 0x84 && got.len() == 8 {
                want = 8 + u32::from_le_bytes([got[5], got[6], got[7], 0]) as usize;
            }
            assert!(got.len() <= want, "too much for 1E {command:02X}");
            if got.len() < want {
                self.waiting = Some((command, got, want));
                return Heard::Silent;
            }
            return Heard::Done((command, got));
        }
        match *data {
            [0x1B, 0x03] => {
                self.status_polls += 1;
                Heard::Status
            }
            [0x1B, 0x40] => Heard::Ack,
            [0x1E, c] => match params(c) {
                Some(n) => {
                    self.waiting = Some((c, Vec::new(), n));
                    Heard::Ack
                }
                None => Heard::Done((c, Vec::new())),
            },
            _ => panic!("unexpected write: {}", data.escape_ascii()),
        }
    }
}

/// The film: a level for a sensor pixel and a place along the way (1/3200
/// inch from the sensor's home).
pub(crate) type Film = fn(x: i64, y: i64, c: usize) -> u16;

pub(crate) struct V600 {
    commands: Commands,
    out: VecDeque<u8>,
    pub log: Vec<Sent>,
    pub at: Positions,
    moving: u8,
    /// The move prepared, and where the film's read starts.
    planned: Option<(i32, bool, u32)>,
    read_from: i32,
    film: Film,
    analog: Vec<u8>,
    lamp: (u32, bool),
    window: Vec<u8>,
    /// The carriage is this many steps short of where it counts (a lost
    /// step, a jam).
    pub lost: i32,
    /// Report this status from this command on.
    pub fail: Option<(usize, u8)>,
    /// How bright the lamp is, 1 in order.
    pub brightness: f64,
    homing: bool,
    /// Moving, until a status tells it stopped: it answers nothing else.
    rolling: bool,
    /// Do not answer the film's read.
    pub no_film: bool,
    /// The document mat is in the lid.
    pub mat: bool,
    /// The line where the mark's read gets dark.
    pub mark: u32,
    /// The lid's light unit is not there.
    pub no_lid: bool,
    /// Where the last window opened.
    slot: i64,
    /// The rest of a film's read that was cancelled is not sent.
    pub cancelled: bool,
}

impl V600 {
    pub fn new(film: Film) -> Self {
        V600 {
            commands: Commands::default(),
            out: VecDeque::new(),
            log: Vec::new(),
            at: Positions::default(),
            moving: 3,
            planned: None,
            read_from: 0,
            film,
            analog: vec![0; 12],
            lamp: (0, false),
            window: vec![0; 22],
            lost: 0,
            fail: None,
            brightness: 1.0,
            homing: false,
            rolling: false,
            no_film: false,
            mat: false,
            mark: 69,
            no_lid: false,
            slot: 0,
            cancelled: false,
        }
    }

    fn travel(&mut self, distance: i32) {
        if self.moving != 2 {
            self.at.lamp += distance;
        }
        if self.moving != 0 {
            self.at.sensor += distance;
        }
        let p = self.at;
        assert!((0..=FARTHEST.lamp).contains(&p.lamp) && (0..=FARTHEST.sensor).contains(&p.sensor), "the carriage hits its stop: {p:?}");
    }

    fn run(&mut self, (c, p): Sent) {
        self.log.push((c, p.clone()));
        match c {
            0x53 => self.out.extend([0u8; 42]),
            0x86 => {
                let sensor = self.at.sensor - self.lost;
                self.out.extend((self.at.lamp as u16).to_le_bytes());
                self.out.extend((sensor as u16).to_le_bytes());
            }
            0x92 => self.out.extend([0u8; 16]),
            0x97 => self.out.extend([0u8; 28]),
            0xA1 => self.out.push_back(if self.no_lid { 2 } else { 3 }),
            0x65 => self.out.push_back(0),
            0x87 => self.out.extend(vec![0u8; if p[0] == 0 { 10 } else { 18 }]),
            0x05 => {
                let (d, read, _) = self.planned.take().expect("a move without its steps");
                assert!(!read, "a read's move started alone");
                self.travel(d);
                self.rolling = true;
                self.out.push_back(6);
            }
            0x47 => self.read(),
            0x18 => {
                self.cancelled = true;
                self.homing = true;
                self.out.clear();
                self.out.push_back(6);
            }
            _ => {
                match c {
                    0x45 => {
                        self.at = Positions::default();
                        self.rolling = true;
                    }
                    0x84 if p[0] == 7 && p[25] & 0x30 == 0x10 => self.slot = (u16_at(&p, 24) as i64 - 16) / 24 - 12,
                    0x25 => self.moving = p[0],
                    0x31 => self.analog = p,
                    0x22 => self.lamp = (u16_at(&p, 6), p[9] == 4),
                    0x41 => self.window = p,
                    0x01 => {
                        let ramps: i32 = [6, 8].iter().map(|&i| u16_at(&p, i) as i32).map(|v| if v > 0 { v + 1 } else { 0 }).sum();
                        let d = u32::from_le_bytes([p[0], p[1], p[2], p[3]]) as i32 + ramps;
                        let read = p[10] & 0x10 == 0;
                        self.planned = Some((if p[10] & 0x20 != 0 { -d } else { d }, read, u16_at(&p, 4)));
                    }
                    _ => {}
                }
                self.out.push_back(6);
            }
        }
    }

    fn read(&mut self) {
        let w = self.window.clone();
        let (start, end) = (u16_at(&w, 0), u16_at(&w, 2));
        let (lines, block) = (u16_at(&w, 4), u16_at(&w, 18));
        if let Some((d, read, lead)) = self.planned.take() {
            assert!(read, "a move left undone before a read");
            self.read_from = self.at.sensor + lead as i32;
            self.rolling = true;
            self.travel(d);
        }
        let film = w[11] & 0x80 != 0;
        assert!(!film || w[11] == if w[9] == 4 { 0x80 } else { 0x83 }, "a shading format never seen");
        if film && self.no_film {
            return;
        }
        let infrared = self.lamp.0 == 0;
        let code = |c: usize| u16::from_be_bytes([self.analog[2 * c], self.analog[2 * c + 1]]) as f64;
        let mut data = Vec::new();
        let mut in_block = 0;
        for y in 0..lines {
            let coarse = w[10] == 4;
            for x in (start..end).step_by(if film && coarse { 2 } else { 1 }) {
                for c in 0..3 {
                    if w[8] == 1 {
                        data.push(self.light(w[10], c, y, infrared));
                        continue;
                    }
                    let v = if w[10] == 2 {
                        if self.mat { 400 } else { 65535 }
                    } else if film && coarse {
                        // Four steps a line, the colors ten lines apart.
                        let y = self.read_from as i64 + 4 * (y as i64 - (2 - c as i64) * 10);
                        (self.film)(x as i64, y, c)
                    } else if film {
                        let y_res = 1600 * w[9] as i64;
                        let late = (2 - c as i64) * (y_res / 40) + (x as i64 % 2) * (y_res / 400);
                        // Four kinds of pixels at 6400 dpi.
                        let fine = y_res == 6400;
                        let late = if fine { (2 - c as i64) * 160 + (x as i64 % 2) * 80 + i64::from(x % 4 < 2) * 16 } else { late };
                        let y = self.read_from as i64 * (y_res / 1600) + y as i64 - late;
                        (self.film)(x as i64 + if fine { 72 } else { 24 } * self.slot, y, c)
                    } else if w[11] == 0x40 {
                        51000 + (x % 64 * 20) as u16 + 500 * c as u16
                    } else {
                        // Dark: the offset's, pixels of noise.
                        let noise = (x * 7 + y * 3) % 5;
                        let at_9000 = if infrared {
                            [1310.0, 1244.0, 1680.0]
                        } else if coarse {
                            [2074.0, 1591.0, 2012.0]
                        } else { [1544.0, 1330.0, 1835.0] };
                        (at_9000[c] + 0.3 * (code(c) - 36864.0)).max(0.0) as u16 + noise as u16
                    };
                    data.extend_from_slice(&v.to_le_bytes());
                }
            }
            in_block += 1;
            if in_block == block || y + 1 == lines {
                let n = data.len() as u32;
                self.out.extend(data.drain(..));
                self.out.push_back(2);
                self.out.extend(n.to_le_bytes());
                self.out.extend([0, 0x80, 0]);
                in_block = 0;
            }
        }
        if film {
            self.homing = true;
        }
    }

    /// The light alone, on 8 bits: levels as in the captures.
    fn light(&self, kind: u8, c: usize, line: u32, infrared: bool) -> u8 {
        if kind == 8 {
            // The reference mark.
            return match line {
                _ if self.mat => 3,
                l if (10..self.mark).contains(&l) => 255,
                _ => 60,
            };
        }
        // The lamp's levels below were read with the negatives' gains.
        let amplified = super::sensor::gain(self.analog[8 + c]) / super::sensor::gain(super::calibrate::WHITE_GAINS[c]);
        let level = if infrared {
            let code = self.analog[8 + c];
            super::sensor::gain(code) * [217.0, 192.0, 209.0][c] * if kind == 2 { 0.9 } else { 1.0 }
        } else if kind == 4 {
            self.lamp.0 as f64 * [162.5, 247.5, 241.5][c] / 1500.0 * amplified
        } else {
            self.lamp.0 as f64 * [211.7 / 4000.0, 228.0 / 2783.0, 222.0 / 2783.0][c] * amplified
        };
        (level * self.brightness).min(255.0) as u8
    }
}

impl Transport for V600 {
    fn write(&mut self, data: &[u8]) -> Result<()> {
        assert!(self.out.is_empty() || data == [0x1E, 0x18], "{} bytes left unread before {}", self.out.len(), data.escape_ascii());
        assert!(!self.rolling || data == [0x1B, 0x03] || data == [0x1E, 0x18], "{} while the scanner moves", data.escape_ascii());
        match self.commands.write(data) {
            Heard::Ack => self.out.push_back(6),
            Heard::Silent => {}
            Heard::Status => {
                let failed = self.fail.filter(|f| self.log.len() >= f.0).map(|f| f.1);
                // Home by itself after the film, busy for a while.
                let homing = std::mem::take(&mut self.homing);
                if homing {
                    self.at = Positions::default();
                }
                let busy = std::mem::take(&mut self.rolling) || homing;
                self.out.extend([failed.unwrap_or(if busy { 0x58 } else { 0x18 }), 1]);
            }
            Heard::Done(sent) => self.run(sent),
        }
        Ok(())
    }

    fn read_exact(&mut self, len: usize) -> Result<Vec<u8>> {
        if self.out.len() < len {
            return Err(Error::Protocol(format!("timeout: {} of {len} bytes", self.out.len())));
        }
        Ok(self.out.drain(..len).collect())
    }
}
