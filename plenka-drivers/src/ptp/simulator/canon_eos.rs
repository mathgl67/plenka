// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! An EOS R8 for the tests, in CR3+JPEG, on Av: made from what libgphoto2 says of them
//! (`docs/canon-eos.md`), not from a camera's own answers.

use super::*;

/// The size of its raw files, unless told otherwise.
pub const CR3: usize = 2 * CHUNK + 1000;

const MODE: u32 = 0xD105;
const LEFT: u32 = 0xD11B;
const TO: u32 = 0xD11C;
const FILES: u32 = 0xD120;
const VIEW: u32 = 0xD1B0;

pub struct EosCamera {
    pub model: &'static str,
    /// Without the operations of an EOS.
    pub bare: bool,
    /// One whose release is `0x910F`, and its result.
    pub old: bool,
    pub result: u32,
    /// Its mode is its dial's.
    pub dial_decides: bool,
    pub session: bool,
    pub remote_events: bool,
    pub settings: BTreeMap<u32, Vec<u8>>,
    /// The settings written, in order.
    pub written: Vec<u32>,
    /// Where the lens is, 0 to 1000.
    pub focus: i32,
    pub zoom: u32,
    /// Turns the lens' place into the JPEG of its live view; else a JPEG's first bytes.
    pub view: Option<fn(i32) -> Vec<u8>>,
    /// Its button: 1 half pressed, 2 fully.
    pub pressed: u32,
    /// An operation refused with this first parameter, and with which code.
    pub refuse: Option<(u16, u32, u16)>,
    /// Its next setting is written without an answer.
    pub silent: bool,
    pub kept_on: u32,
    /// What it gives for each picture.
    pub file: Vec<u8>,
    pub pictures: BTreeMap<u32, Vec<u8>>,
    pub wire: Wire,
    events: Vec<u8>,
    remote: bool,
    /// The views asked before the first one comes.
    rising: u32,
    /// How much of each picture was read.
    read: BTreeMap<u32, usize>,
    taken: u32,
}

fn long(v: u32) -> Vec<u8> {
    v.to_le_bytes().to_vec()
}

fn longs(all: &[u32]) -> Vec<u8> {
    all.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Each kind of files: a raw file and a JPEG, a JPEG, a raw file with losses, one without.
fn kinds() -> [Vec<u8>; 4] {
    [longs(&[2, 16, 6, 0, 4, 16, 1, 0, 3]), longs(&[1, 16, 1, 0, 3]), longs(&[1, 16, 6, 0, 3]), longs(&[1, 16, 6, 0, 4])]
}

impl Default for EosCamera {
    fn default() -> EosCamera {
        let settings = [(0xD101, 0x30), (0xD102, 0x68), (0xD103, 0), (MODE, 2), (0xD108, 0), (LEFT, 0), (TO, 2), (VIEW, 1), (0xD1B1, 0), (0xD1B7, 1)];
        let mut settings: BTreeMap<u32, Vec<u8>> = settings.into_iter().map(|(p, v)| (p, long(v))).collect();
        settings.insert(FILES, kinds()[0].clone());
        settings.insert(0xD115, EosCamera::OWNER.as_bytes().to_vec());
        EosCamera {
            model: "Canon EOS R8",
            bare: false,
            old: false,
            result: 0,
            dial_decides: false,
            session: false,
            remote_events: false,
            settings,
            written: Vec::new(),
            focus: 500,
            zoom: 1,
            view: None,
            pressed: 0,
            refuse: None,
            silent: false,
            kept_on: 0,
            file: vec![0x3C; CR3],
            pictures: BTreeMap::new(),
            wire: Wire::default(),
            events: Vec::new(),
            remote: false,
            rising: 0,
            read: BTreeMap::new(),
            taken: 0,
        }
    }
}

impl EosCamera {
    /// The name its owner gave: never to be told.
    pub const OWNER: &str = "Camille\0";

    pub fn with(set: impl FnOnce(&mut EosCamera)) -> EosCamera {
        let mut c = EosCamera::default();
        set(&mut c);
        c
    }

    fn number(&self, property: u32) -> u32 {
        u32::from_le_bytes(self.settings[&property][..].try_into().unwrap())
    }

    fn event(&mut self, kind: u32, body: &[u8]) {
        self.events.extend(longs(&[body.len() as u32 + 8, kind]));
        self.events.extend(body);
    }

    /// What `property` is and can be, in the events to come.
    pub fn tell(&mut self, property: u32) {
        let value = [long(property), self.settings[&property].clone()].concat();
        self.event(0xC189, &value);
        let m = self.number(MODE) == 3;
        let (n, all) = match property {
            FILES => (4, kinds().concat()),
            _ => {
                let all: &[u32] = match property {
                    0xD101 => &[0x28, 0x30, 0x38],
                    0xD102 if m => &[0x0C, 0x30, 0x43, 0x68, 0x70],
                    0xD103 => &[0, 0x48, 0x50, 0x68],
                    VIEW => &[0, 1, 2, 3],
                    _ => &[],
                };
                (all.len() as u32, longs(all))
            }
        };
        self.event(0xC18A, &[longs(&[property, 3, n]), all].concat());
    }

    /// A picture asked to be taken to the computer; nothing if they go to the card.
    pub fn press(&mut self) {
        if self.number(TO) != 4 {
            return;
        }
        assert!(self.number(LEFT) > 0, "released before the computer's room is known");
        let raw = (0x3C, self.file.clone());
        let files = if self.settings[&FILES] == kinds()[0] { vec![raw, (0xFF, vec![0xFF; 1000])] } else { vec![raw] };
        for (first, bytes) in files {
            self.taken += 1;
            let number = 0x9140_0000 + self.taken;
            let (format, name) = if first == 0xFF { (0x3801, "IMG_0001.JPG") } else { (0xB108, "IMG_0001.CR3") };
            let body = [longs(&[number, format, 0, bytes.len() as u32, 0]), format!("{name}\0\0\0\0").into_bytes()].concat();
            self.event(0xC186, &body);
            self.pictures.insert(number, bytes);
        }
    }

    fn answer(&mut self, code: u16, id: u32, p: &[u32]) {
        let (mut data, mut said) = (None, Vec::new());
        let first = p.first().copied().unwrap_or(0);
        let live = self.number(VIEW) & 2 != 0;
        let reply = match code {
            _ if self.refuse.is_some_and(|(c, of, _)| (c, of) == (code, first)) => self.refuse.unwrap().2,
            0x1001 => {
                let mut all = vec![0x1001, 0x1002, 0x1003, 0x1014, 0x1015, 0x101B];
                if !self.bare {
                    all.extend([0x9110, 0x9114, 0x9115, 0x9116, 0x9117, 0x911A, 0x911D, 0x9153, 0x9154, 0x9155, 0x9158, 0x9160, 0x910F]);
                    all.extend(if self.old { &[][..] } else { &[0x9128, 0x9129] });
                }
                let mut d = vec![100, 0, 11, 0, 0, 0, 100, 0];
                d.extend(text(""));
                d.extend([0, 0]);
                d.extend([codes(&all), codes(&[]), codes(&[0x5001]), codes(&[]), codes(&[0x3801])].concat());
                d.extend([text("Canon.Inc"), text(self.model), text("3-1.0.0"), text("1")].concat());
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
            0x9114 => {
                self.remote = first == 1;
                OK
            }
            0x9115 => {
                self.remote_events = first == 1;
                if self.remote_events {
                    self.settings.keys().copied().collect::<Vec<_>>().into_iter().for_each(|p| self.tell(p));
                }
                OK
            }
            0x9116 => {
                assert!(self.remote && self.remote_events);
                data = Some([std::mem::take(&mut self.events), longs(&[8, 0])].concat());
                OK
            }
            0x911A => {
                self.settings.insert(LEFT, long(500));
                self.tell(LEFT);
                OK
            }
            0x911D => {
                self.kept_on += 1;
                OK
            }
            0x910F => {
                said = long(self.result);
                if self.result == 0 {
                    self.press();
                }
                OK
            }
            0x9128 => {
                assert_eq!((p[1], self.pressed), (1, first - 1), "without focusing, half first");
                self.pressed = first;
                if first == 2 {
                    self.press();
                }
                OK
            }
            0x9129 => {
                self.pressed = first - 1;
                OK
            }
            0x101B | 0x9117 if !self.pictures.contains_key(&first) => 0x2009,
            0x101B => {
                assert!(p[2] as usize <= CHUNK, "too much at once");
                let (from, whole) = (p[1] as usize, &self.pictures[&first]);
                let to = (from + p[2] as usize).min(whole.len());
                data = Some(whole[from..to].to_vec());
                *self.read.entry(first).or_default() += to - from;
                OK
            }
            0x9117 => {
                let whole = self.pictures.remove(&first).unwrap();
                assert!(self.read.remove(&first) >= Some(whole.len()), "freed before it was read");
                OK
            }
            0x9153..=0x9158 if !live => 0xA005,
            0x9153 if self.rising > 0 => {
                self.rising -= 1;
                0xA102
            }
            0x9153 => {
                let jpeg = self.view.map_or_else(|| vec![0xFF, 0xD8, 0xFF, 0xDB], |v| v(self.focus));
                let of = |kind: u32, body: &[u8]| [longs(&[body.len() as u32 + 8, kind]), body.to_vec()].concat();
                data = Some([of(5, &longs(&[2400, 1600])), of(1, &jpeg), of(17, &[0; 64])].concat());
                OK
            }
            0x9154 | 0x9160 => OK,
            0x9155 => {
                let by = [1, 10, 100][(first & 0xFF) as usize - 1];
                self.focus = (self.focus + if first & 0x8000 == 0 { -by } else { by }).clamp(0, 1000);
                OK
            }
            0x9158 => {
                assert!([1, 5, 10].contains(&first));
                self.zoom = first;
                OK
            }
            _ => panic!("{code:#06x} asked"),
        };
        if let Some(d) = data {
            self.wire.put(DATA, code, id, &d);
        }
        self.wire.put(RESPONSE, reply, id, &said);
    }

    fn write(&mut self, data: &[u8]) -> u16 {
        let of = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
        let (property, value) = (of(4), &data[8..]);
        assert_eq!((of(0) as usize, self.remote), (data.len(), true));
        match property {
            MODE if self.dial_decides => return 0xA005,
            0xD102 if self.number(MODE) != 3 => return 0xA005,
            FILES => assert!(kinds().iter().any(|k| k == value)),
            _ => assert_eq!(value.len(), self.settings[&property].len()),
        }
        if property == VIEW {
            self.zoom = 1;
        }
        if property == VIEW && value[0] & 2 != 0 {
            assert_eq!(self.number(0xD1B1), 1);
            self.rising = 3;
        }
        self.settings.insert(property, value.to_vec());
        self.written.push(property);
        self.tell(property);
        if property == MODE {
            self.tell(0xD102);
        }
        if property == TO {
            self.settings.insert(LEFT, long(0));
            self.tell(LEFT);
        }
        OK
    }
}

impl Bus for EosCamera {
    fn send(&mut self, c: &[u8]) -> Result<()> {
        match self.wire.asked(c) {
            None => {}
            Some(Asked::Operation(code, id, p)) => self.answer(code, id, &p),
            Some(Asked::Write(id, _, data)) => {
                let reply = self.write(&data);
                if !std::mem::take(&mut self.silent) {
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
