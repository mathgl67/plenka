// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A GH5 for the tests, in RW2 alone, on M: made from what libgphoto2 says of it and from the
//! answers recorded there (`docs/panasonic.md`), not from a camera's own.

use super::*;

/// The size of its raw files, unless told otherwise.
pub const RW2: usize = CHUNK + 1000;
const ISO: u32 = 0x0200_0021;
const SHUTTER: u32 = 0x0200_0031;
const APERTURE: u32 = 0x0200_0041;
const FOCUS: u32 = 0x0200_0071;
const SECONDS: u32 = 0x8000_0000;
const SPEEDS: [u32; 8] = [u32::MAX, SECONDS | 60_000, SECONDS | 2000, SECONDS | 1300, 2500, 60_000, 250_000, 8_000_000];

pub struct PanasonicCamera {
    /// Without the operations that drive it.
    pub bare: bool,
    /// Its dial: M, P, A or S.
    pub mode: char,
    /// The switch on its body has the focus.
    pub switch: bool,
    /// Nothing comes of a release.
    pub blurred: bool,
    /// A setting whose first change is made without an answer.
    pub silent: Option<u32>,
    pub session: bool,
    pub settings: BTreeMap<u32, Vec<u8>>,
    /// The settings written, in order.
    pub written: Vec<u32>,
    /// Where its pictures go: 0 the card, 1 its memory.
    pub target: u16,
    /// How many went to its card.
    pub on_card: u32,
    /// The events it was told of.
    pub acknowledged: u32,
    pub live: bool,
    /// Where the lens is, 0 to 1000.
    pub focus: i32,
    /// Turns the lens' place into the JPEG of its live view; else a JPEG's first bytes.
    pub view: Option<fn(i32) -> Vec<u8>>,
    /// What it gives for each picture.
    pub file: Vec<u8>,
    pub pictures: BTreeMap<u32, (String, Vec<u8>)>,
    /// An operation refused, with which code.
    pub refuse: Option<(u16, u16)>,
    /// The live views asked before the first comes.
    pub asleep: u32,
    pub wire: Wire,
    events: VecDeque<Vec<u8>>,
    taken: u32,
}

impl Default for PanasonicCamera {
    fn default() -> PanasonicCamera {
        let long = |v: u32| v.to_le_bytes().to_vec();
        let short = |v: u16| v.to_le_bytes().to_vec();
        PanasonicCamera {
            bare: false,
            mode: 'M',
            switch: false,
            blurred: false,
            silent: None,
            session: false,
            settings: [(ISO, long(u32::MAX)), (0x0200_0022, long(0)), (SHUTTER, long(60_000)), (0x0200_0032, vec![0; 8]), (APERTURE, short(56)), (0x0200_0042, vec![38, 0, 220, 0]), (FOCUS, short(4)), (0x0200_0072, vec![0; 6])].into(),
            written: Vec::new(),
            target: 0,
            on_card: 0,
            acknowledged: 0,
            live: false,
            focus: 500,
            view: None,
            file: vec![0x50; RW2],
            pictures: BTreeMap::new(),
            refuse: None,
            asleep: 3,
            wire: Wire::default(),
            events: VecDeque::new(),
            taken: 0,
        }
    }
}

/// A number, a length, then its bytes.
fn entry(number: u32, value: &[u8]) -> Vec<u8> {
    [&number.to_le_bytes()[..], &(value.len() as u32).to_le_bytes(), value].concat()
}

fn longs(all: &[u32]) -> Vec<u8> {
    all.iter().flat_map(|v| v.to_le_bytes()).collect()
}

impl PanasonicCamera {
    pub fn with(set: impl FnOnce(&mut PanasonicCamera)) -> PanasonicCamera {
        let mut c = PanasonicCamera::default();
        set(&mut c);
        c
    }

    /// A picture where they go.
    pub fn press(&mut self) {
        if self.blurred {
            return;
        }
        self.taken += 1;
        // Its settings change, it works, it makes a folder; then the picture.
        self.events.extend([event(0xC101, &[0x0200_0030]), event(0xC107, &[1]), event(0xC108, &[0x1000])]);
        let n = 0x2000 + self.taken;
        self.pictures.insert(n, (format!("P100{:04}.RW2", self.taken), self.file.clone()));
        self.on_card += u32::from(self.target != 1);
        self.events.push_back(event(if self.target == 1 { 0xC109 } else { 0xC108 }, &[n]));
    }

    /// The settings of the group `of`, and their lists.
    fn group(&self, of: u32) -> Vec<(u32, &Vec<u8>, Vec<u32>)> {
        let list = |n: u32| match n {
            ISO => vec![u32::MAX, u32::MAX - 1, 200, 400, 800, 25_600],
            SHUTTER if "MS".contains(self.mode) => SPEEDS.to_vec(),
            APERTURE if "MA".contains(self.mode) => vec![28, 40, 56, 80, 110],
            FOCUS => vec![4, 5, 6, 3],
            _ => Vec::new(),
        };
        self.settings.range(of..of + 0x10).map(|(&n, v)| (n, v, list(n))).collect()
    }

    fn answer(&mut self, code: u16, id: u32, p: &[u32]) {
        let mut data = None;
        let first = p.first().copied().unwrap_or(0);
        let reply = match code {
            _ if self.refuse.is_some_and(|(c, _)| c == code) => self.refuse.unwrap().1,
            0x1001 => {
                let mut all = vec![0x1001, 0x1002, 0x1003, 0x1008, 0x1009, 0x100B, 0x1014, 0x1015, 0x1016];
                if !self.bare {
                    all.extend([0x9102, 0x9103, 0x9104, 0x9402, 0x9403, 0x9108, 0x9404, 0x9412, 0x9706]);
                }
                let mut d = vec![100, 0, 0x1C, 0, 0, 0, 100, 0];
                d.extend([text(""), vec![0, 0], codes(&all), codes(&[0xC108, 0xC109, 0xC101, 0xC107]), codes(&[0x5001]), codes(&[]), codes(&[0x3801])].concat());
                d.extend([text("Panasonic"), text("DC-GH5"), text("2.3"), text("1")].concat());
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
            0x1015 if first == 0x5001 => {
                data = Some(vec![75]);
                OK
            }
            0x1008 if first == 0x1000 => {
                data = Some([&[0; 4][..], &[1, 0x30], &[0; 46], &text("100_PANA"), &text(""), &text(""), &text("")].concat());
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
            0x9401 => {
                self.acknowledged += 1;
                data = Some(vec![0; 8]);
                OK
            }
            0x9402 => {
                let all = self.group(first);
                let d: Vec<u8> = all.iter().flat_map(|(n, v, _)| entry(*n, v)).collect();
                if d.is_empty() {
                    0x200A
                } else {
                    data = Some(d);
                    OK
                }
            }
            0x9108 => {
                let mut d = Vec::new();
                for (n, v, list) in self.group(first) {
                    let (kind, wide) = if v.len() == 2 { (4, 2) } else { (6, 4) };
                    let body = [longs(&[0, 0x1_0001, 0, 1, kind, 2]), v[..wide].to_vec(), longs(&[list.len() as u32]), list.iter().flat_map(|v| v.to_le_bytes()[..wide].to_vec()).collect()].concat();
                    d.extend(entry(n, &longs(&[0x14, 0x1_0001, 0, 1, body.len() as u32 + 8])));
                    d.extend(entry(1, &body));
                }
                let whole = entry(first, &longs(&[0x14, 0x1_0001, 0, 2, d.len() as u32]));
                data = Some([whole, d].concat());
                OK
            }
            0x940A => {
                assert_eq!(first, 0x0800_0090);
                data = Some(entry(0x0800_0091, &self.target.to_le_bytes()));
                OK
            }
            0x9404 => {
                assert_eq!(first, 0x0300_0011);
                self.press();
                OK
            }
            0x9412 => {
                self.live = match first {
                    0x0D00_0010 => true,
                    0x0D00_0011 => false,
                    _ => panic!("{first:#x}"),
                };
                OK
            }
            0x9706 if !self.live => 0x200F,
            0x9706 if self.asleep > 0 => {
                self.asleep -= 1;
                BUSY
            }
            0x9706 => {
                let jpeg = self.view.map_or_else(|| vec![0xFF, 0xD8, 0xFF, 0xDB], |v| v(self.focus));
                data = Some([&[0; 128][..], &jpeg].concat());
                OK
            }
            _ => panic!("{code:#06x} asked"),
        };
        if let Some(d) = data {
            self.wire.put(DATA, code, id, &d);
        }
        self.wire.put(RESPONSE, reply, id, &[]);
    }

    fn write(&mut self, code: u16, of: u32, data: &[u8]) -> u16 {
        if let Some((_, reply)) = self.refuse.filter(|r| r.0 == code) {
            return reply;
        }
        let long = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
        let (number, value) = (long(0), &data[8..]);
        assert_eq!(long(4) as usize, value.len());
        match code {
            0x9403 => {
                assert_eq!((of, value.len()), (number, self.settings[&number].len()));
                if number == FOCUS && self.switch {
                    return 0x200F;
                }
                self.settings.insert(number, value.to_vec());
                self.written.push(number);
            }
            0x940B => {
                assert_eq!((of, number), (0, 0x0800_0091));
                self.target = u16::from_le_bytes([value[0], value[1]]);
            }
            _ => {
                assert_eq!((of, number, self.settings[&FOCUS][0]), (0x0301_0011, 0x0301_0011, 3), "the focus moved by hand only");
                let by = match value[0] {
                    1 => -10,
                    2 => -1,
                    3 => 1,
                    4 => 10,
                    v => panic!("{v}"),
                };
                self.focus = (self.focus + by).clamp(0, 1000);
            }
        }
        OK
    }
}

impl Bus for PanasonicCamera {
    fn send(&mut self, c: &[u8]) -> Result<()> {
        match self.wire.asked(c) {
            None => {}
            Some(Asked::Operation(code, id, p)) => self.answer(code, id, &p),
            Some(Asked::Write(id, of, data)) => {
                let reply = self.write(self.wire.writing, of, &data);
                if self.silent == Some(of) {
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
