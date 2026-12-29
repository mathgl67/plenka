// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A D750 for the tests, in NEF+JPEG, without a card.

use super::*;
use std::collections::{BTreeMap, VecDeque};

/// The size of its raw files: with their header, whole packets.
pub const NEF: usize = 3 * CHUNK - HEADER;

#[derive(Default)]
pub struct Camera {
    pub session: bool,
    pub media: u8,
    /// Whether a setting was ever written.
    pub changed: bool,
    /// An operation refused, with which code.
    pub refuse: Option<(u16, u16)>,
    /// The answer whose end is lost, counted down.
    pub cut: Option<usize>,
    /// The transfers to come, and the command whose data are awaited.
    out: VecDeque<Vec<u8>>,
    awaiting: Option<(u32, u32)>,
    pictures: BTreeMap<u32, (String, Vec<u8>)>,
    events: Vec<(u16, u32)>,
    busy: u32,
    taken: u32,
}

fn text(s: &str) -> Vec<u8> {
    let mut v = vec![s.len() as u8 + 1];
    v.extend(s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    v
}

fn codes(all: &[u16]) -> Vec<u8> {
    let mut v = (all.len() as u32).to_le_bytes().to_vec();
    v.extend(all.iter().flat_map(|c| c.to_le_bytes()));
    v
}

impl Camera {
    pub fn with(set: impl FnOnce(&mut Camera)) -> Camera {
        let mut c = Camera::default();
        set(&mut c);
        c
    }

    /// Its button: nothing without a card, unless the pictures go to its memory.
    pub fn press(&mut self) {
        if self.media != 1 {
            return;
        }
        for (ext, len) in [("JPG", 1000), ("NEF", NEF)] {
            self.taken += 1;
            let n = self.taken + if ext == "NEF" { 0x0F00_0000 } else { 0x2F00_0000 };
            self.pictures.insert(n, (format!("DSC_0000.{ext}"), vec![0xA5; len]));
            self.events.push((0xC101, n));
        }
        self.events.push((0xC102, 0));
    }

    fn put(&mut self, kind: u16, code: u16, id: u32, body: &[u8]) {
        let mut whole = container(kind, code, id, body);
        if let Some(n) = &mut self.cut {
            if *n < whole.len() {
                whole.truncate(*n);
                self.cut = None;
            } else {
                *n -= whole.len();
            }
        }
        // Data that fill their last packet are ended by an empty one.
        let full = whole.len().is_multiple_of(self.packet());
        self.out.push_back(whole);
        if full {
            self.out.push_back(Vec::new());
        }
    }

    fn answer(&mut self, code: u16, id: u32, p: &[u32]) {
        let mut data = None;
        let first = p.first().copied().unwrap_or(0);
        let reply = match code {
            _ if self.refuse.is_some_and(|(c, _)| c == code) => self.refuse.unwrap().1,
            0x1001 => {
                let mut d = vec![100, 0, 10, 0, 0, 0, 100, 0];
                d.extend(text("microsoft.com: 1.0"));
                d.extend([0, 0]);
                d.extend(codes(&[0x1001, 0x1002, 0x1003, 0x90CA, 0x90C7, 0x90C8, 0x9207]));
                d.extend(codes(&[0x4002]));
                d.extend(codes(&[0x5001, 0x5007, 0x500A, 0x500F]));
                d.extend([codes(&[]), codes(&[0x3801])].concat());
                d.extend([text("Nikon Corporation"), text("D750"), text("V1.15"), text("1")].concat());
                data = Some(d);
                OK
            }
            0x1002 if self.session => SESSION_OPEN,
            0x1002 => {
                assert_eq!((id, first), (0, 1));
                self.session = true;
                OK
            }
            _ if !self.session => 0x2003,
            0x1003 => {
                self.session = false;
                OK
            }
            0x1008 | 0x1009 if !self.pictures.contains_key(&first) => 0x2009,
            0x1008 => {
                let (name, bytes) = &self.pictures[&first];
                let mut d = [&[0; 8][..], &(bytes.len() as u32).to_le_bytes(), &[0; 40]].concat();
                d.extend([text(name), text("20261229T184502"), text(""), text("")].concat());
                data = Some(d);
                OK
            }
            0x1009 => {
                data = self.pictures.remove(&first).map(|p| p.1);
                OK
            }
            0x1015 => {
                data = Some(match first {
                    0x5001 => vec![80],
                    0x5007 => 800u16.to_le_bytes().to_vec(),
                    0x500A => 0x8010u16.to_le_bytes().to_vec(),
                    0x500F => 100u16.to_le_bytes().to_vec(),
                    0xD100 => (1u32 << 16 | 40).to_le_bytes().to_vec(),
                    0xD10B => vec![self.media],
                    _ => panic!("property {first:#x}"),
                });
                OK
            }
            0x90CA => {
                data = Some(codes(&[0xD100, 0xD10B]));
                OK
            }
            0x90C7 => {
                let mut d = (self.events.len() as u16).to_le_bytes().to_vec();
                for (e, of) in self.events.drain(..) {
                    d.extend(e.to_le_bytes());
                    d.extend(of.to_le_bytes());
                }
                data = Some(d);
                OK
            }
            0x90C8 if self.busy > 0 => {
                self.busy -= 1;
                BUSY
            }
            0x90C8 => OK,
            0x9207 => {
                assert_eq!(p, [0xFFFF_FFFF, 1]);
                self.press();
                self.busy = 3;
                OK
            }
            _ => 0x2005,
        };
        if let Some(d) = data {
            self.put(DATA, code, id, &d);
        }
        self.put(RESPONSE, reply, id, &[]);
    }
}

impl Bus for Camera {
    fn send(&mut self, c: &[u8]) -> Result<()> {
        let long = |i: usize| u32::from_le_bytes(c[i..i + 4].try_into().unwrap());
        let (kind, code, id) = (long(4) as u16, (long(4) >> 16) as u16, long(8));
        assert_eq!(long(0) as usize, c.len());
        match (kind, self.awaiting.take()) {
            (COMMAND, None) if code == 0x1016 => self.awaiting = Some((id, long(12))),
            (COMMAND, None) => {
                let p: Vec<u32> = (12..c.len()).step_by(4).map(long).collect();
                self.answer(code, id, &p);
            }
            (DATA, Some((of, property))) => {
                assert_eq!((of, property), (id, 0xD10B), "the only setting written");
                (self.media, self.changed) = (c[12], true);
                self.put(RESPONSE, OK, id, &[]);
            }
            other => panic!("{other:?}"),
        }
        Ok(())
    }

    fn receive(&mut self, max: usize) -> Result<Vec<u8>> {
        assert!(max.is_multiple_of(self.packet()));
        let mut t = self.out.pop_front().ok_or(Error::Timeout)?;
        if t.len() > max {
            self.out.push_front(t.split_off(max));
        }
        Ok(t)
    }

    fn packet(&self) -> usize {
        512
    }

    fn sleep(&mut self, _: Duration) {}
}
