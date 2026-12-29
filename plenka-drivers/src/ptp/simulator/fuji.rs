// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A Fujifilm for the tests, in USB tether shooting: it answers what an X-T3 did, with a lens
//! that goes from -13 to 1364.

use super::*;

/// The size of its raw files, unless told otherwise.
pub const RAF: usize = CHUNK + 1000;
const LIVE: u32 = 0x8000_0001;

pub struct FujiCamera {
    pub session: bool,
    pub settings: BTreeMap<u32, Vec<u8>>,
    /// The settings written, in order.
    pub written: Vec<u32>,
    pub live: bool,
    /// No picture in the live view.
    pub none: bool,
    /// Its focus fails.
    pub blurred: bool,
    /// Half pressed.
    half: bool,
    /// The kind of its store: 3 its memory, 4 a card.
    pub store: u16,
    /// What it gives for each picture.
    pub file: Vec<u8>,
    pub pictures: BTreeMap<u32, Vec<u8>>,
    /// Turns the lens' place into the JPEG of its live view; else that place, after a JPEG's
    /// first bytes.
    pub view: Option<fn(i16) -> Vec<u8>>,
    /// The answer whose end is lost, counted down.
    pub cut: Option<usize>,
    /// The live view's picture waiting to be deleted.
    waiting: Option<Vec<u8>>,
    /// The transaction that started it.
    started: u32,
    out: VecDeque<Vec<u8>>,
    awaiting: Option<(u32, u32)>,
    taken: u32,
}

impl Default for FujiCamera {
    fn default() -> FujiCamera {
        let short = |v: u16| v.to_le_bytes().to_vec();
        let settings = [
            (0xD207, short(1)),
            (0xD208, short(0x0304)),
            (0xD209, short(0)),
            (0xD20C, short(4)),
            (0xD018, short(2)),
            (0xD01B, short(1)),
            (0xD171, short(480)),
            (0x500E, short(6)),
            (0x500A, short(0x8002)),
            (0x5007, short(220)),
            (0x500D, 9843u32.to_le_bytes().to_vec()),
            (0x500F, (-1i32).to_le_bytes().to_vec()),
        ];
        FujiCamera {
            session: false,
            settings: settings.into(),
            written: Vec::new(),
            live: false,
            none: false,
            blurred: false,
            half: false,
            store: 3,
            file: vec![0x5A; RAF],
            pictures: BTreeMap::new(),
            view: None,
            cut: None,
            waiting: None,
            started: 0,
            out: VecDeque::new(),
            awaiting: None,
            taken: 0,
        }
    }
}

impl FujiCamera {
    pub fn with(set: impl FnOnce(&mut FujiCamera)) -> FujiCamera {
        let mut c = FujiCamera::default();
        set(&mut c);
        c
    }

    /// A picture in its memory.
    pub fn press(&mut self) {
        self.taken += 1;
        self.pictures.insert(self.taken, self.file.clone());
    }

    fn see(&mut self) {
        if self.live && !self.none && self.waiting.is_none() {
            let place = i16::from_le_bytes(self.settings[&0xD171][..].try_into().unwrap());
            self.waiting = Some(self.view.map_or_else(|| [&[0xFF, 0xD8, 0xFF, 0xDB][..], &place.to_le_bytes()].concat(), |v| v(place)));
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
        let full = whole.len().is_multiple_of(self.packet());
        self.out.push_back(whole);
        if full {
            self.out.push_back(Vec::new());
        }
    }

    fn answer(&mut self, code: u16, id: u32, p: &[u32]) {
        let mut data = None;
        let first = p.first().copied().unwrap_or(0);
        self.see();
        let object = if first == LIVE { self.waiting.clone() } else { self.pictures.get(&first).cloned() };
        let reply = match code {
            0x1001 => {
                let mut d = vec![100, 0, 6, 0, 0, 0, 100, 0];
                d.extend(text("fujifilm.co.jp: 1.0; "));
                d.extend([0, 0]);
                d.extend(codes(&[0x1001, 0x1002, 0x1003, 0x100E, 0x101C]));
                d.extend(codes(&[0x4002]));
                d.extend(codes(&self.settings.keys().filter(|k| ![0x5007, 0x500D].contains(*k)).map(|&k| k as u16).collect::<Vec<_>>()));
                d.extend([codes(&[]), codes(&[0x3801])].concat());
                d.extend([text("FUJIFILM"), text("X-T3"), text("5.11"), text("1")].concat());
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
            0x1005 => {
                data = Some([self.store.to_le_bytes().to_vec(), vec![0; 24]].concat());
                OK
            }
            0x1007 => {
                let all: Vec<u32> = self.pictures.keys().copied().chain(self.live.then_some(LIVE)).collect();
                data = Some([(all.len() as u32).to_le_bytes().to_vec(), all.iter().flat_map(|n| n.to_le_bytes()).collect()].concat());
                OK
            }
            0x1008 | 0x1009 | 0x100B if object.is_none() => 0x2009,
            0x1008 => {
                let mut d = [&1u32.to_le_bytes()[..], &[0; 4], &(object.unwrap().len() as u32).to_le_bytes(), &[0; 40]].concat();
                d.extend([text(&format!("DSCF{first:04}.RAF")), text("20261229T184502"), text(""), text("")].concat());
                data = Some(d);
                OK
            }
            0x1009 => {
                data = object;
                OK
            }
            0x100B => {
                if first == LIVE { self.waiting = None } else { drop(self.pictures.remove(&first)) }
                OK
            }
            0x100E if self.settings[&0xD207] != [2, 0] => BUSY,
            0x100E => {
                assert!(!self.live, "released in the live view");
                let by_hand = self.settings[&0x500A] == [1, 0];
                match self.settings[&0xD208][..] {
                    [0, 2] => {
                        self.half = !self.blurred;
                        self.settings.insert(0xD209, vec![if self.blurred { 3 } else if by_hand { 4 } else { 2 }, 0]);
                        OK
                    }
                    [4, 3] if std::mem::take(&mut self.half) => {
                        self.press();
                        OK
                    }
                    [4, 3] => 0x2002,
                    [4, 0] => OK,
                    ref other => panic!("{other:x?}"),
                }
            }
            0x1014 => {
                let now = self.settings[&first].clone();
                let (kind, all): (u16, Vec<i32>) = match first {
                    0x5007 => (4, vec![200, 220, 560, 800]),
                    0x500D => (6, vec![1_000_000, 15625, 9843, -1]),
                    0x500F => (5, vec![-1, -2, -3, 160, 200, 1600]),
                    0xD018 => (4, vec![1, 2, 3]),
                    // Told in manual focus only.
                    0xD171 if self.settings[&0x500A] != [1, 0] => (3, vec![0; 6]),
                    0xD171 => (3, vec![-13, 1364, 140, 225, 5, 0]),
                    _ => panic!("description of {first:#x}"),
                };
                let mut d = [&(first as u16).to_le_bytes()[..], &kind.to_le_bytes(), &[1], &now, &now, &[2]].concat();
                d.extend((all.len() as u16).to_le_bytes());
                all.iter().for_each(|v| d.extend(&v.to_le_bytes()[..now.len()]));
                data = Some(d);
                OK
            }
            0x1015 => {
                data = Some(self.settings[&first].clone());
                OK
            }
            0x1018 => {
                assert_eq!(first, self.started);
                (self.live, self.waiting) = (false, None);
                OK
            }
            0x101C if self.live || self.settings[&0xD207] != [2, 0] => BUSY,
            0x101C => {
                (self.live, self.started) = (true, id);
                OK
            }
            _ => 0x2005,
        };
        if let Some(d) = data {
            self.put(DATA, code, id, &d);
        }
        self.put(RESPONSE, reply, id, &[]);
    }

    fn write(&mut self, property: u32, value: &[u8]) -> u16 {
        // The live view's next picture is made before.
        self.see();
        let ours = self.settings[&0xD207] == [2, 0];
        let manual = self.settings[&0x500A] == [1, 0];
        assert_eq!(self.settings[&property].len(), value.len());
        match property {
            0xD207 if value == [1, 0] && !self.pictures.is_empty() => return BUSY,
            0xD207 => {}
            _ if !ours => return BUSY,
            0x500A | 0xD01B if self.live => return BUSY,
            0xD171 | 0xD01B if !manual => return 0xA005,
            0x500D if self.settings[&0x500E] != [1, 0] => return 0xA005,
            _ => {}
        }
        self.settings.insert(property, value.to_vec());
        self.written.push(property);
        OK
    }
}

impl Bus for FujiCamera {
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
                assert_eq!(of, id);
                let reply = self.write(property, &c[HEADER..]);
                self.put(RESPONSE, reply, id, &[]);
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
