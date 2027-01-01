// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! An E-M1 Mark III for the tests, in ORF+JPEG on M, with a card: made from what libgphoto2 says
//! of them and from the one recorded there (`docs/olympus.md`), not from a camera's own answers.
//! [`OlympusCamera::om_1`] is an OM-1, whose ISO has another number.

use super::*;

/// The size of its raw files, unless told otherwise.
pub const ORF: usize = CHUNK + 1000;
const CARD: u32 = 0x0001_0001;
const AUTO: u32 = 0xFFFF;

const fn time(over: u32, under: u32) -> u32 {
    over << 16 | under
}

const SPEEDS: [u32; 10] = [0xFFFF_FFFA, 0xFFFF_FFFD, 0xFFFF_FFFC, time(600, 10), time(20, 10), time(13, 10), time(10, 25), time(10, 600), time(10, 2500), time(1, 8000)];

pub struct OlympusCamera {
    pub om_1: bool,
    /// Without the operations that drive it.
    pub bare: bool,
    /// Its autofocus fails; on manual too, nothing comes of a release.
    pub blurred: bool,
    /// The computer never gets to drive it.
    pub deaf: bool,
    /// A setting whose first change is made without an answer.
    pub silent: Option<u32>,
    pub session: bool,
    pub settings: BTreeMap<u32, u32>,
    /// The settings written, in order.
    pub written: Vec<u32>,
    /// Its button, while it is held.
    pub pressed: Vec<u32>,
    /// Where the lens is, 0 to 1000.
    pub focus: i32,
    /// Turns the lens' place into the JPEG of its live view; else a JPEG's first bytes.
    pub view: Option<fn(i32) -> Vec<u8>>,
    /// What it gives for each picture.
    pub file: Vec<u8>,
    /// Those on its card.
    pub pictures: BTreeMap<u32, (String, Vec<u8>)>,
    /// Its stores' numbers.
    pub stores: Vec<u32>,
    /// An operation refused, with which code.
    pub refuse: Option<(u16, u16)>,
    /// Busy for so many questions.
    pub occupied: u32,
    /// The live views asked before the first comes.
    pub asleep: u32,
    pub wire: Wire,
    events: VecDeque<Vec<u8>>,
    taken: u32,
}

impl Default for OlympusCamera {
    fn default() -> OlympusCamera {
        let settings = [(0x5001, 80), (0xD002, 56), (0xD003, 2), (0xD006, 1), (0xD007, AUTO), (0xD009, 1), (0xD00D, 0x121), (0xD01C, time(10, 600)), (0xD052, 2), (0xD06D, 0), (0xD0DC, 2)];
        OlympusCamera {
            om_1: false,
            bare: false,
            blurred: false,
            deaf: false,
            silent: None,
            session: false,
            settings: settings.into(),
            written: Vec::new(),
            pressed: Vec::new(),
            focus: 500,
            view: None,
            file: vec![0x4F; ORF],
            pictures: BTreeMap::new(),
            stores: vec![CARD],
            refuse: None,
            occupied: 0,
            asleep: 3,
            wire: Wire::default(),
            events: VecDeque::new(),
            taken: 0,
        }
    }
}

impl OlympusCamera {
    pub fn with(set: impl FnOnce(&mut OlympusCamera)) -> OlympusCamera {
        let mut c = OlympusCamera::default();
        set(&mut c);
        c
    }

    pub fn om_1() -> OlympusCamera {
        OlympusCamera::with(|c| {
            c.om_1 = true;
            c.settings.remove(&0xD007);
            c.settings.insert(0xD1C0, u32::MAX);
        })
    }

    /// The bytes of a setting's value.
    fn wide(property: u32) -> usize {
        match property {
            0x5001 => 1,
            0xD01C | 0xD06D | 0xD1C0 => 4,
            _ => 2,
        }
    }

    fn event(&mut self, old: u16, of: u32) {
        // The newer ones count from 0xC100.
        self.events.push_back(event(if self.om_1 { old + 0x100 } else { old }, &[of]));
    }

    /// A picture on its card; nothing without one.
    pub fn press(&mut self) {
        if !self.stores.contains(&CARD) || self.blurred {
            return;
        }
        self.taken += 1;
        // Its settings change meanwhile, the focus is told; its first one makes a folder.
        self.event(0xC001, 0xD058);
        self.event(0xC003, 1);
        if self.taken == 1 {
            self.events.push_back(event(0x4002, &[0x9000_0000]));
        }
        let raw_alone = self.settings[&0xD00D] == 0x20;
        for (i, ext) in ["ORF", "JPG"].into_iter().enumerate().take(if raw_alone { 1 } else { 2 }) {
            let n = 0x9000_0000 + self.taken * 2 + i as u32;
            self.pictures.insert(n, (format!("P101{:04}.{ext}", self.taken), if i == 0 { self.file.clone() } else { vec![0xFF; 1000] }));
            self.event(0xC002, n);
            self.events.push_back(event(0x4002, &[n]));
        }
    }

    /// How it describes `property`; none: it does not have it.
    fn about(&self, property: u32) -> Option<Vec<u8>> {
        let now = *self.settings.get(&property)?;
        let wide = OlympusCamera::wide(property);
        let m = self.settings[&0xD006] == 1;
        let (free, all): (bool, &[u32]) = match property {
            0xD002 => (true, &[28, 40, 56, 80, 110]),
            0xD003 => (true, &[2, 0x8002, 1, 0x8001, 0x8004]),
            0xD007 => (true, &[AUTO, 0xFFFD, 200, 400, 800]),
            0xD1C0 => (true, &[u32::MAX, 200, 400, 102_400]),
            0xD00D => (true, &[0x20, 0x101, 0x121]),
            0xD01C => (m, &SPEEDS),
            0xD052 => (true, &[1, 2]),
            0xD06D => (true, &[0, 800 << 16 | 600, 1280 << 16 | 960, 320 << 16 | 240, 640 << 16 | 480, 1024 << 16 | 768]),
            0xD0DC => (true, &[3, 2, 1]),
            _ => (false, &[]),
        };
        let kind: u16 = [0, 2, 4, 0, 6][wide];
        let value = |v: u32| v.to_le_bytes()[..wide].to_vec();
        let mut d = [&(property as u16).to_le_bytes()[..], &kind.to_le_bytes(), &[u8::from(free)], &value(now), &value(now), &[2], &(all.len() as u16).to_le_bytes()].concat();
        all.iter().for_each(|&v| d.extend(value(v)));
        Some(d)
    }

    fn answer(&mut self, code: u16, id: u32, p: &[u32]) {
        let mut data = None;
        let first = p.first().copied().unwrap_or(0);
        let driven = self.settings[&0xD052] == 1;
        let reply = match code {
            _ if self.refuse.is_some_and(|(c, _)| c == code) => self.refuse.unwrap().1,
            0x1001 => {
                let mut all = vec![0x1001, 0x1002, 0x1003, 0x1004, 0x1008, 0x1009, 0x1014, 0x1015, 0x1016];
                if !self.bare {
                    all.extend([0x9481, 0x9484, 0x9486, 0x9487]);
                }
                let own: Vec<u16> = self.settings.keys().map(|&k| k as u16).collect();
                let mut d = vec![100, 0, 0, 0, 0, 0, 100, 0];
                d.extend([text(""), vec![0, 0], codes(&all), codes(&[0x4002, 0xC002]), codes(&own), codes(&[]), codes(&[0x3801])].concat());
                let (maker, model) = if self.om_1 { ("OMSYSTEM", "OM-1") } else { ("OLYMPUS", "E-M1MarkIII") };
                d.extend([text(maker), text(model), text("1.0"), text("1")].concat());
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
                assert!(!driven, "left without its buttons");
                self.session = false;
                OK
            }
            _ if self.occupied > 0 => {
                self.occupied -= 1;
                BUSY
            }
            0x1004 => {
                data = Some([(self.stores.len() as u32).to_le_bytes().to_vec(), self.stores.iter().flat_map(|s| s.to_le_bytes()).collect()].concat());
                OK
            }
            0x1014 => {
                data = self.about(first);
                if data.is_some() { OK } else { 0x200A }
            }
            0x1015 => {
                data = self.settings.get(&first).map(|v| v.to_le_bytes()[..OlympusCamera::wide(first)].to_vec());
                if data.is_some() { OK } else { 0x200A }
            }
            0x1008 if first == 0x9000_0000 => {
                data = Some([&[0; 4][..], &[1, 0x30], &[0; 46], &text("101OLYMP"), &text(""), &text(""), &text("")].concat());
                OK
            }
            0x1008 | 0x1009 if !self.pictures.contains_key(&first) => 0x2009,
            0x1008 => {
                let (name, bytes) = &self.pictures[&first];
                data = Some([[&[0; 8][..], &(bytes.len() as u32).to_le_bytes(), &[0; 40]].concat(), text(name), text("20270102T120000"), text(""), text("")].concat());
                OK
            }
            0x1009 => {
                data = Some(self.pictures[&first].1.clone());
                OK
            }
            _ if !driven => panic!("{code:#06x} before the computer drives it"),
            0x9481 if first == 3 => {
                self.pressed.push(first);
                self.press();
                OK
            }
            0x9481 => {
                assert_eq!((first, self.pressed.pop()), (6, Some(3)));
                OK
            }
            0x9486 => {
                data = Some(codes(&[]));
                OK
            }
            0x9484 if self.settings[&0xD06D] == 0 => 0x200F,
            0x9484 if self.asleep > 0 => {
                self.asleep -= 1;
                data = Some(vec![0; 64]);
                OK
            }
            0x9484 => {
                let jpeg = self.view.map_or_else(|| vec![0xFF, 0xD8, 0xFF, 0xDB], |v| v(self.focus));
                data = Some([&[0; 300][..], &jpeg].concat());
                OK
            }
            0x9487 => {
                let size = match p[1] {
                    0x03 => 1,
                    0x0E => 10,
                    0x3C => 100,
                    _ => panic!("{p:x?}"),
                };
                assert_eq!(self.settings[&0xD003], 1, "the focus moved by hand only");
                self.focus = (self.focus + if p[0] == 1 { -size } else { size }).clamp(0, 1000);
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
        assert_eq!(value.len(), OlympusCamera::wide(property));
        let v = value.iter().rev().fold(0u32, |v, &b| v << 8 | u32::from(b));
        let about = self.about(property).expect("a setting it has");
        if about[4] == 0 {
            return 0x200F;
        }
        if property == 0xD052 && self.deaf {
            return OK;
        }
        assert!(property == 0xD052 || self.settings[&0xD052] == 1, "{property:#x} written before the computer drives it");
        self.settings.insert(property, v);
        self.written.push(property);
        OK
    }
}

impl Bus for OlympusCamera {
    fn send(&mut self, c: &[u8]) -> Result<()> {
        match self.wire.asked(c) {
            None => {}
            Some(Asked::Operation(code, id, p)) => self.answer(code, id, &p),
            Some(Asked::Write(id, property, value)) => {
                let reply = self.write(property, &value);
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

    fn event(&mut self) -> Result<Option<Vec<u8>>> {
        Ok(self.events.pop_front())
    }

    fn sleep(&mut self, _: Duration) {}
}
