// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! An Alpha 7 IV in PC Remote for the tests, in ARW+JPEG, on A: made from what libgphoto2 says
//! of them (`docs/sony.md`), not from a camera's own answers. With `version` 200, one from before
//! the settings could be written.

use super::*;

/// The size of its raw files, unless told otherwise.
pub const ARW: usize = CHUNK + 1000;
const PICTURE: u32 = 0xFFFF_C001;
const LIVE: u32 = 0xFFFF_C002;
const AUTO: u64 = 0xFF_FFFF;
/// The speeds and the apertures an old one goes through, and its ISO: it jumps over 125.
const SPEEDS: [u64; 6] = [2 << 16 | 1, 1 << 16 | 1, 1 << 16 | 60, 1 << 16 | 80, 1 << 16 | 100, 1 << 16 | 250];
const FNUMBERS: [u64; 4] = [500, 560, 710, 800];
const ISOS: [u64; 5] = [AUTO, 100, 125, 200, 400];

pub struct SonyCamera {
    pub version: u16,
    /// As a card reader: it takes no order.
    pub bare: bool,
    /// Its mode is its dial's.
    pub dial_decides: bool,
    /// Its focus is its lens', and fails.
    pub blurred: bool,
    /// A setting whose first change is made without an answer.
    pub silent: Option<u32>,
    /// What it tells its pictures to be short of.
    pub told: u32,
    pub session: bool,
    pub settings: BTreeMap<u32, u64>,
    /// The settings written, in order.
    pub written: Vec<u32>,
    /// Its buttons held.
    pub pressed: Vec<u32>,
    /// Where the lens is, 0 to 1000.
    pub focus: i32,
    pub zoom: u32,
    /// Turns the lens' place into the JPEG of its live view; else a JPEG's first bytes.
    pub view: Option<fn(i32) -> Vec<u8>>,
    /// What it gives for each picture.
    pub file: Vec<u8>,
    /// Those in its memory.
    pub pictures: VecDeque<(String, Vec<u8>)>,
    /// It tells nothing of its settings yet, so many times.
    pub unready: u32,
    /// An operation refused, with which code.
    pub refuse: Option<(u16, u16)>,
    pub wire: Wire,
    connected: Vec<u32>,
    /// The live views asked before the first comes.
    pub asleep: u32,
    taken: u32,
}

impl Default for SonyCamera {
    fn default() -> SonyCamera {
        let settings = [(0x5004, 0x13), (0x5007, 560), (0x500A, 2), (0x500E, 3), (0xD20D, 1 << 16 | 60), (0xD213, 1), (0xD218, 80), (0xD21E, AUTO), (0xD222, 16), (0xD231, 2), (0xD253, 2), (0xD25A, 0)];
        SonyCamera {
            version: 300,
            bare: false,
            dial_decides: false,
            blurred: false,
            silent: None,
            told: 0,
            session: false,
            settings: settings.into(),
            written: Vec::new(),
            pressed: Vec::new(),
            focus: 500,
            zoom: 0,
            view: None,
            file: vec![0x6E; ARW],
            pictures: VecDeque::new(),
            unready: 0,
            refuse: None,
            wire: Wire::default(),
            connected: Vec::new(),
            asleep: 3,
            taken: 0,
        }
    }
}

impl SonyCamera {
    /// The name its owner gave: never to be told.
    pub const OWNER: &str = "Camille";

    pub fn with(set: impl FnOnce(&mut SonyCamera)) -> SonyCamera {
        let mut c = SonyCamera::default();
        set(&mut c);
        c
    }

    fn old(&self) -> bool {
        self.version < 300
    }

    /// The bytes of a setting's value.
    fn wide(property: u32) -> usize {
        match property {
            0x5004 | 0xD213 | 0xD218 | 0xD231 | 0xD253 | 0xD25A => 1,
            0xD20D | 0xD21E | 0x500E => 4,
            0xD254 => 8,
            _ => 2,
        }
    }

    /// What all its settings are, as it answers.
    pub fn all(&self) -> Vec<u8> {
        let mut d = (self.settings.len() as u64 + 2).to_le_bytes().to_vec();
        let m = self.settings[&0x500E] == 1;
        let mut one = |property: u32, now: u64, free: bool, limits: Option<(u64, u64)>, all: &[u64]| {
            let wide = SonyCamera::wide(property);
            let kind: u16 = match wide {
                1 => 2,
                2 => 4,
                4 => 6,
                _ => 8,
            };
            d.extend((property as u16).to_le_bytes());
            d.extend(kind.to_le_bytes());
            d.extend([if self.old() { 0 } else { 1 }, u8::from(free)]);
            let mut put = |v: u64| d.extend(&v.to_le_bytes()[..wide]);
            put(0);
            put(now);
            if let Some((least, most)) = limits {
                d.push(1);
                [least, most, 1].into_iter().for_each(|v| d.extend(&v.to_le_bytes()[..wide]));
                return;
            }
            d.push(2);
            // The newest have a second list.
            for _ in 0..if self.old() { 1 } else { 2 } {
                d.extend((all.len() as u16).to_le_bytes());
                all.iter().for_each(|v| d.extend(&v.to_le_bytes()[..wide]));
            }
        };
        let waiting = if self.pictures.is_empty() { 0 } else { 0x8000 + self.pictures.len() as u64 };
        one(0xD215, waiting, false, Some((0, 0xFFFF)), &[]);
        for (&property, &now) in &self.settings {
            match property {
                0xD222 | 0xD253 | 0xD25A if self.old() => {}
                0x5004 if !self.old() => {}
                0x5007 if self.old() => one(property, now, true, None, &FNUMBERS),
                0x5007 => one(property, now, true, Some((280, 2200)), &[]),
                0xD20D if self.old() => one(property, now, m, None, &SPEEDS),
                0xD20D => one(property, now, m, Some((1 << 16 | 8000, 30 << 16 | 1)), &[]),
                0xD21E => one(property, now, true, None, &ISOS),
                0x5004 => one(property, now, true, None, &[3, 0x10, 0x13]),
                0xD253 => one(property, now, true, None, &[1, 2, 3]),
                0xD231 => one(property, now, true, None, &[1, 2]),
                _ => one(property, now, true, None, &[]),
            }
        }
        if !self.old() {
            one(0xD254, u64::from(self.zoom) << 32, true, None, &[0, 10 << 32, 40 << 32, 80 << 32]);
        }
        // Its name, then a list of numbers, then one more setting.
        d.extend([&[2, 0xD4, 0xFF, 0xFF, 0, 1][..], &text(""), &text(SonyCamera::OWNER), &[0]].concat());
        d.extend([3, 0xD4, 2, 0x40, 0, 1, 0, 0, 0, 0, 2, 0, 0, 0, 7, 7, 0]);
        d.extend([4, 0xD4, 2, 0, 0, 1, 0, 9, 0]);
        d
    }

    /// A picture in its memory; nothing if they go to the card alone.
    pub fn press(&mut self) {
        if !self.old() && self.settings[&0xD222] == 16 {
            return;
        }
        self.taken += 1;
        let name = format!("DSC{:05}", self.taken);
        self.pictures.push_back((format!("{name}.ARW"), self.file.clone()));
        let raw_alone = if self.old() { self.settings[&0x5004] == 0x10 } else { self.settings[&0xD253] == 1 };
        if !raw_alone {
            self.pictures.push_back((format!("{name}.JPG"), vec![0xFF; 1000]));
        }
    }

    fn answer(&mut self, code: u16, id: u32, p: &[u32]) {
        let mut data = None;
        let first = p.first().copied().unwrap_or(0);
        let reply = match code {
            _ if self.refuse.is_some_and(|(c, _)| c == code) => self.refuse.unwrap().1,
            0x9202 if self.unready > 0 => {
                self.unready = self.unready.saturating_sub(1);
                data = Some(vec![0; 2]);
                OK
            }
            0x1001 => {
                let mut all = vec![0x1001, 0x1002, 0x1003, 0x1008, 0x1009, 0x1014, 0x1015];
                if !self.bare {
                    all.extend([0x9201, 0x9202, 0x9205, 0x9207, 0x9209]);
                }
                let mut d = vec![100, 0, 17, 0, 0, 0, 100, 0];
                d.extend(text("Sony PTP Extensions"));
                d.extend([0, 0]);
                d.extend([codes(&all), codes(&[]), codes(&[]), codes(&[]), codes(&[0x3801])].concat());
                d.extend([text("Sony Corporation"), text("ILCE-7M4"), text("1.00"), text("1")].concat());
                data = Some(d);
                OK
            }
            0x1002 if self.session => SESSION_OPEN,
            0x1002 => {
                self.session = true;
                OK
            }
            _ if !self.session => 0x2003,
            0x1003 => {
                self.session = false;
                OK
            }
            0x9201 => {
                self.connected.push(first);
                data = Some(vec![0; 8]);
                OK
            }
            0x9202 => {
                assert_eq!((&self.connected[..], first), (&[1, 2][..], 300));
                let own: Vec<u16> = self.settings.keys().map(|&k| k as u16).collect();
                data = Some([self.version.to_le_bytes().to_vec(), codes(&own), codes(&[0xD2C1, 0xD2C2])].concat());
                OK
            }
            _ if self.connected != [1, 2, 3] => panic!("{code:#06x} before it is connected"),
            0x9209 => {
                data = Some(self.all());
                OK
            }
            0x1008 | 0x1009 if first == LIVE && self.asleep > 0 => {
                self.asleep -= 1;
                0x2009
            }
            0x1008 if first == LIVE => {
                data = Some(vec![0; 60]);
                OK
            }
            0x1009 if first == LIVE => {
                let jpeg = self.view.map_or_else(|| vec![0xFF, 0xD8, 0xFF, 0xDB], |v| v(self.focus));
                // Its header may hold what looks like the picture's beginning.
                data = Some([&136u32.to_le_bytes()[..], &[0xFF, 0xD8, 0xFF, 0], &[0; 128], &jpeg].concat());
                OK
            }
            0x1008 | 0x1009 if first == PICTURE => {
                let (name, bytes) = self.pictures.front().expect("read before it was there: a real one crashes").clone();
                data = Some(if code == 0x1009 {
                    self.pictures.pop_front();
                    bytes
                } else {
                    [[&[0; 8][..], &(bytes.len() as u32 - self.told).to_le_bytes(), &[0; 40]].concat(), text(&name), text("20270101T120000"), text(""), text("")].concat()
                });
                OK
            }
            _ => panic!("{code:#06x} asked"),
        };
        if let Some(d) = data {
            self.wire.put(DATA, code, id, &d);
        }
        self.wire.put(RESPONSE, reply, id, &[]);
    }

    fn write(&mut self, property: u32, value: &[u8]) -> u16 {
        let v = value.iter().rev().fold(0u64, |v, &b| v << 8 | u64::from(b));
        assert_eq!(value.len(), SonyCamera::wide(property));
        if property == 0xD254 {
            self.zoom = (v >> 32) as u32;
            return OK;
        }
        let ours = self.old() || self.settings[&0xD25A] == 1 || property == 0xD25A;
        let m = self.settings[&0x500E] == 1;
        match property {
            _ if !ours => return 0x200F,
            0x500E if self.dial_decides => return 0x200F,
            // Taken, without any effect.
            0x500A if self.blurred => return OK,
            0xD20D if !m => return OK,
            0x5007 | 0xD20D | 0xD21E if self.old() => return 0x200A,
            _ => {}
        }
        // Told as a fraction of whole seconds.
        let v = if property == 0xD20D && v & 0xFFFF == 10 && (v >> 16) % 10 == 0 { ((v >> 16) / 10) << 16 | 1 } else { v };
        self.settings.insert(property, v);
        self.written.push(property);
        OK
    }

    fn control(&mut self, button: u32, value: &[u8]) -> u16 {
        match (button, value) {
            (0xD2C1 | 0xD2C2, [2, 0]) => {
                self.pressed.push(button);
                let by_hand = self.settings[&0x500A] == 1;
                if self.pressed == [0xD2C1, 0xD2C2] && (by_hand || !self.blurred) {
                    self.press();
                }
            }
            // One not held is let go for nothing, as after a press without an answer.
            (0xD2C1 | 0xD2C2, [1, 0]) => {
                if self.pressed.contains(&button) {
                    assert_eq!(self.pressed.pop(), Some(button), "let go in order");
                }
            }
            (0xD2D1, &[a, b]) => {
                assert_eq!(self.settings[&0x500A], 1, "the focus moved by hand only");
                let by = i16::from_le_bytes([a, b]);
                let size = match by.abs() {
                    1 => 1,
                    4 => 10,
                    7 => 100,
                    _ => panic!("{by}"),
                };
                self.focus = (self.focus + size * i32::from(by.signum())).clamp(0, 1000);
            }
            (0x5007 | 0xD20D | 0xD21E, &[by]) if self.old() => {
                let all: &[u64] = match button {
                    0x5007 => &FNUMBERS,
                    0xD20D => &SPEEDS,
                    _ => &ISOS,
                };
                let at = all.iter().position(|v| *v == self.settings[&button]).unwrap() as i32;
                let by = i32::from(by as i8);
                let mut to = (at + by).clamp(0, all.len() as i32 - 1);
                if all[to as usize] == 125 {
                    to += by.signum();
                }
                self.settings.insert(button, all[to as usize]);
            }
            other => panic!("{other:x?}"),
        }
        OK
    }
}

impl Bus for SonyCamera {
    fn send(&mut self, c: &[u8]) -> Result<()> {
        match self.wire.asked(c) {
            None => {}
            Some(Asked::Operation(code, id, p)) => self.answer(code, id, &p),
            Some(Asked::Write(id, property, value)) => {
                let reply = if self.wire.writing == 0x9207 { self.control(property, &value) } else { self.write(property, &value) };
                if self.silent == Some(property) {
                    self.silent = None;
                } else {
                    self.wire.put(RESPONSE, reply, id, &[]);
                }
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

    fn sleep(&mut self, _: Duration) {}
}
