// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A D750 for the tests, in NEF+JPEG, without a card.

use super::*;

mod canon_eos;
mod fuji;
mod olympus;
mod panasonic;
mod replay;
mod sony;
mod undriven;
pub use canon_eos::{EosCamera, CR3};
pub use fuji::{FujiCamera, RAF};
pub use olympus::{OlympusCamera, ORF};
pub use panasonic::{PanasonicCamera, RW2};
pub use replay::Replay;
pub use sony::{SonyCamera, ARW};
pub use undriven::Undriven;
use std::collections::{BTreeMap, VecDeque};

/// The size of its raw files, unless told otherwise: with their header, whole packets.
pub const NEF: usize = 3 * CHUNK - HEADER;

/// The camera's end of the cable.
#[derive(Default)]
pub struct Wire {
    /// The answer whose end is lost, counted down.
    pub cut: Option<usize>,
    /// The transfers to come, and the command whose data are awaited.
    out: VecDeque<Vec<u8>>,
    awaiting: Option<(u32, u32)>,
    /// The operation those data are of.
    writing: u16,
}

/// What it is asked, the transaction second.
enum Asked {
    Operation(u16, u32, Vec<u32>),
    /// A setting's value, and its number if it is not with it.
    Write(u32, u32, Vec<u8>),
}

/// An EOS': the setting's number is in the data.
const EOS_WRITE: u16 = 0x9110;

impl Wire {
    const PACKET: usize = 512;

    /// The transfer `c`; none: its data are to come.
    fn asked(&mut self, c: &[u8]) -> Option<Asked> {
        let long = |i: usize| u32::from_le_bytes(c[i..i + 4].try_into().unwrap());
        let (kind, code, id) = (long(4) as u16, (long(4) >> 16) as u16, long(8));
        assert_eq!(long(0) as usize, c.len());
        match (kind, self.awaiting.take()) {
            (COMMAND, None) if [SET_VALUE, EOS_WRITE, 0x9205, 0x9207, 0x9403, 0x940B, 0x9416].contains(&code) && !(code == 0x9207 && c.len() > HEADER + 4) => {
                self.writing = code;
                self.awaiting = Some((id, if c.len() > HEADER { long(12) } else { 0 }));
                None
            }
            (COMMAND, None) => Some(Asked::Operation(code, id, (12..c.len()).step_by(4).map(long).collect())),
            (DATA, Some((of, property))) => {
                assert_eq!(of, id);
                Some(Asked::Write(id, property, c[HEADER..].to_vec()))
            }
            other => panic!("{other:?}"),
        }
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
        let full = whole.len().is_multiple_of(Wire::PACKET);
        self.out.push_back(whole);
        if full {
            self.out.push_back(Vec::new());
        }
    }

    fn receive(&mut self, max: usize) -> Result<Vec<u8>> {
        assert!(max.is_multiple_of(Wire::PACKET));
        let mut t = self.out.pop_front().ok_or(Error::Timeout)?;
        if t.len() > max {
            self.out.push_front(t.split_off(max));
        }
        Ok(t)
    }
}

#[derive(Default)]
pub struct Camera {
    pub session: bool,
    pub media: u8,
    /// What it gives for each picture, and in its live view: extensions and files, a JPEG.
    pub files: Vec<(&'static str, Vec<u8>)>,
    pub view: Vec<u8>,
    /// Its raw file for a shutter speed, instead of `files`.
    pub lit: Option<fn(u32) -> Vec<u8>>,
    /// The settings written, by their numbers; those of the start are in `value`.
    pub settings: BTreeMap<u32, Vec<u8>>,
    pub controlled: bool,
    pub live: bool,
    /// Where the lens is, 0 to 1000.
    pub focus: i32,
    /// Turns the lens' place into its live view's JPEG, instead of `view`.
    pub seen_from: Option<fn(i32) -> Vec<u8>>,
    /// Where its autofocus brings the lens, and how many times it was asked to.
    pub focuses_at: Option<i32>,
    pub focused: u32,
    /// Whether a setting was ever written.
    pub changed: bool,
    /// Settings it does not let write.
    pub kept: Vec<u32>,
    /// Settings it says it writes, and does not.
    pub deaf: Vec<u32>,
    /// An operation refused, with which code.
    pub refuse: Option<(u16, u16)>,
    /// Operations it is too busy for: which, how many more times it does them, then how many
    /// times it does not.
    pub occupied: Vec<(u16, u32, u32)>,
    /// Its live view ends by itself after so many pictures, once.
    pub views: Option<u32>,
    pub wire: Wire,
    pictures: BTreeMap<u32, (String, Vec<u8>)>,
    events: Vec<(u16, u32)>,
    busy: u32,
    taken: u32,
}

/// What a camera tells by itself.
fn event(code: u16, params: &[u32]) -> Vec<u8> {
    container(EVENT, code, 0, &params.iter().flat_map(|p| p.to_le_bytes()).collect::<Vec<_>>())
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

    fn value(&self, property: u32) -> Vec<u8> {
        if let Some(v) = self.settings.get(&property) {
            return v.clone();
        }
        match property {
            0x5001 => vec![80],
            0x5004 => vec![6],
            0x5007 => 320u16.to_le_bytes().to_vec(),
            0x500A => 0x8010u16.to_le_bytes().to_vec(),
            0x500E => 3u16.to_le_bytes().to_vec(),
            0x500F => 100u16.to_le_bytes().to_vec(),
            0xD054 | 0xD056 | 0xD1A5 | 0xD1B0 | 0xD1B3 | 0xD1A4 => vec![0],
            0xD1B1 => vec![250],
            0xD100 => (1u32 << 16 | 40).to_le_bytes().to_vec(),
            0xD10B => vec![self.media],
            0xD1A3 => vec![0],
            _ => panic!("property {property:#x}"),
        }
    }

    /// Its button: nothing without a card, unless the pictures go to its memory.
    pub fn press(&mut self) {
        if self.media != 1 {
            return;
        }
        let raw_only = self.value(0x5004) == [4];
        let speed = u32::from_le_bytes(self.value(0xD100).try_into().unwrap());
        let files = if let Some(lit) = self.lit { vec![("NEF", lit(speed))] } else if self.files.is_empty() { vec![("JPG", vec![0xA5; 1000]), ("NEF", vec![0xA5; NEF])] } else { self.files.clone() };
        for (ext, bytes) in files.into_iter().filter(|f| !(raw_only && f.0 == "JPG")) {
            self.taken += 1;
            let n = self.taken + if ext == "NEF" { 0x0F00_0000 } else { 0x2F00_0000 };
            self.pictures.insert(n, (format!("DSC_0000.{ext}"), bytes));
            self.events.push((0xC101, n));
        }
        self.events.push((0xC102, 0));
    }

    /// Whether it is too busy for this one.
    fn is_occupied(&mut self, code: u16) -> bool {
        let Some((_, before, times)) = self.occupied.iter_mut().find(|o| o.0 == code) else { return false };
        if *before > 0 {
            *before -= 1;
            return false;
        }
        let refused = *times > 0;
        *times = times.saturating_sub(1);
        refused
    }

    fn answer(&mut self, code: u16, id: u32, p: &[u32]) {
        let mut data = None;
        let first = p.first().copied().unwrap_or(0);
        let reply = match code {
            _ if self.refuse.is_some_and(|(c, _)| c == code) => self.refuse.unwrap().1,
            _ if self.is_occupied(code) => BUSY,
            0x1001 => {
                let mut d = vec![100, 0, 10, 0, 0, 0, 100, 0];
                d.extend(text("microsoft.com: 1.0"));
                d.extend([0, 0]);
                d.extend(codes(&[0x1001, 0x1002, 0x1003, 0x90CA, 0x90C7, 0x90C8, 0x9207, 0x90C1, 0x9201, 0x9202, 0x9203, 0x9204]));
                d.extend(codes(&[0x4002]));
                d.extend(codes(&[0x5001, 0x5004, 0x5007, 0x500A, 0x500E, 0x500F]));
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
            0x1014 => {
                let now = self.value(first);
                let (kind, all): (u16, &[u32]) = match first {
                    0xD1B1 => (1, &[]),
                    0xD054 | 0xD056 | 0xD1A5 | 0xD1B0 | 0xD1B3 | 0xD1A4 => (2, &[0, 1]),
                    0x5004 => (2, &[0, 1, 2, 4, 5, 6]),
                    0x5007 => (4, &[320, 400, 560, 800]),
                    0x500F => (4, &[100, 200, 1600]),
                    0xD100 => (6, &[1 << 16 | 60, 1 << 16 | 40, 10 << 16 | 25, 1 << 16 | 1, 0xFFFF_FFFF]),
                    _ => panic!("description of {first:#x}"),
                };
                let mut d = [&(first as u16).to_le_bytes()[..], &kind.to_le_bytes(), &[u8::from(first != 0xD1B1 && (first != 0xD1A5 || self.live))], &now, &now, &[2]].concat();
                d.extend((all.len() as u16).to_le_bytes());
                all.iter().for_each(|v| d.extend(&v.to_le_bytes()[..now.len()]));
                data = Some(d);
                OK
            }
            0x1015 => {
                data = Some(self.value(first));
                OK
            }
            0x90C2 => {
                self.controlled = first == 1;
                OK
            }
            0x90C1 => {
                self.focused += 1;
                self.focus = self.focuses_at.unwrap_or(self.focus);
                OK
            }
            0x9201 => {
                self.live = true;
                self.busy = 2;
                OK
            }
            0x9202 => {
                self.live = false;
                OK
            }
            0x9203 | 0x9204 if !self.live => 0xA00B,
            0x9203 if self.views == Some(0) => {
                (self.views, self.live) = (None, false);
                0xA00B
            }
            0x9203 => {
                self.views = self.views.map(|n| n - 1);
                let (w, h) = if self.settings.get(&0xD1A3).is_some_and(|z| z[0] == 6) { (640u16, 480u16) } else { (6016, 4016) };
                let numbers: Vec<u8> = [640, 424, 6016, 4016, w, h, 3008, 2008].iter().flat_map(|v: &u16| v.to_be_bytes()).collect();
                let jpeg = match self.seen_from {
                    Some(seen) => seen(self.focus),
                    None if self.view.is_empty() => vec![0xFF, 0xD8, 0xFF, 0xE0],
                    None => self.view.clone(),
                };
                data = Some([&[0; 8][..], &numbers, &[0; 360], &jpeg].concat());
                OK
            }
            0x9204 => {
                let to = self.focus + if p[0] == 1 { -(p[1] as i32) } else { p[1] as i32 };
                self.focus = to.clamp(0, 1000);
                self.busy = 2;
                if self.focus == to { OK } else { 0xA00C }
            }
            0x90CA => {
                data = Some(codes(&[0xD100, 0xD10B, 0xD054, 0xD1A3, 0xD1A5, 0xD1B1]));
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
            self.wire.put(DATA, code, id, &d);
        }
        self.wire.put(RESPONSE, reply, id, &[]);
    }
}

impl Bus for Camera {
    fn send(&mut self, c: &[u8]) -> Result<()> {
        match self.wire.asked(c) {
            None => {}
            Some(Asked::Operation(code, id, p)) => self.answer(code, id, &p),
            Some(Asked::Write(id, property, value)) => {
                assert_eq!(value.len(), self.value(property).len());
                self.changed = true;
                let m = self.value(0x500E) == [1, 0];
                let allowed = match property {
                    p if self.kept.contains(&p) => false,
                    0xD10B => {
                        self.media = value[0];
                        true
                    }
                    0x500E => self.controlled,
                    0xD100 => m,
                    0xD1A5 if !self.live => {
                        self.wire.put(RESPONSE, 0xA00B, id, &[]);
                        return Ok(());
                    }
                    _ => true,
                };
                if allowed && property != 0xD10B && !self.deaf.contains(&property) {
                    self.settings.insert(property, value);
                }
                self.wire.put(RESPONSE, if allowed { OK } else { 0xA005 }, id, &[]);
            }
        }
        Ok(())
    }

    fn receive(&mut self, max: usize) -> Result<Vec<u8>> {
        self.wire.receive(max)
    }

    fn packet(&self) -> usize {
        Wire::PACKET
    }

    // Hardly any time: its answers do not depend on it.
    fn sleep(&mut self, _: Duration) {
        std::thread::sleep(Duration::from_micros(100));
    }
}
