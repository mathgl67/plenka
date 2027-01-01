// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! An OpticFilm that answers: its registers, the holder or the carriage
//! moved in time, a lamp, a front end with offsets and gains, the shading
//! table applied to what the sensor sees. It checks what the driver works
//! out, the replays (`replay.rs`) what it sends. With the `mock` feature,
//! for the tests of other crates.

use super::levels::code_gain;
use super::usb::Bus;
use super::OpticFilm;
use crate::{Error, Result};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Out,
    /// At the slot or, for an 8200i's carriage, home.
    Slot,
    /// Past the home sensor, or away.
    Past,
    Home,
}

pub struct World {
    model: OpticFilm,
    regs: [u8; 0x200],
    started: bool,
    pub place: Place,
    now: f64,
    /// The motor runs until then, and what is so after it.
    busy: f64,
    then: (Place, bool),
    feed_done: bool,
    scan_done: bool,
    signals: Vec<(f64, u8)>,
    front_end: [u16; 8],
    selected: usize,
    /// Dark and gain of every sample.
    table: Vec<(u32, u32)>,
    upload: Option<(u32, usize)>,
    block: usize,
    image: Vec<u8>,
    given: usize,
    reading: bool,
    /// The carriage's last feed.
    fed: u32,
    /// The feed of the widest window, and the ticks of its lines.
    home: f64,
    normal: f64,
    /// Ticks of a line of the last pass.
    pub period: u32,
    /// Transfers that fail from then on.
    pub fails_at: Option<f64>,
    /// Reads of the image left before one that times out, once.
    pub late: Option<usize>,
    /// The motor does not turn; it never ends its move.
    pub stuck: bool,
    pub endless: bool,
    /// The lamp gives no light.
    pub dark: bool,
    /// The start of the motor, counted.
    pub moves: usize,
    /// The light through the film at a place (inches): 1 for none.
    pub film: fn(f64, f64) -> f64,
    /// Infrared pixels and lines aside, as a holder that was touched.
    pub aside: (f64, f64),
    /// The holder is not taken by the rollers, this many times.
    pub slips: usize,
}

pub struct Sim(pub Rc<RefCell<World>>);

/// Light through the film at a place, 1 for none.
pub fn film(x: f64, y: f64) -> f64 {
    if (0.2..1.2).contains(&x) && (0.3..0.8).contains(&y) { 0.1 + 0.4 * x } else { 1.0 }
}

impl World {
    pub fn new(model: OpticFilm, place: Place) -> Rc<RefCell<World>> {
        let mut regs = [0; 0x200];
        regs[0x03] = 0x8F;
        regs[0x31] = 0x7F;
        regs[0x32] = 0x82;
        regs[0x33] = 0x06;
        regs[0x37] = if model == OpticFilm::Of135i { 0x15 } else { 0x21 };
        Rc::new(RefCell::new(World {
            model,
            regs,
            started: false,
            place,
            now: 0.0,
            busy: 0.0,
            then: (place, false),
            feed_done: false,
            scan_done: false,
            signals: vec![],
            front_end: [0; 8],
            selected: 0,
            table: vec![],
            upload: None,
            block: 0,
            image: vec![],
            given: 0,
            reading: false,
            fed: 0,
            home: if model == OpticFilm::Of8300i { 13112.0 } else { 13124.0 },
            normal: if model == OpticFilm::Of8300i { 15000.0 } else { 14000.0 },
            period: 0,
            fails_at: None,
            late: None,
            stuck: false,
            endless: false,
            dark: false,
            moves: 0,
            film,
            slips: 0,
            aside: (0.0, 0.0),
        }))
    }

    /// The holder pushed in, `signal`: with its byte.
    pub fn push(&mut self, signal: bool) {
        self.place = Place::Slot;
        if signal {
            self.signals.push((self.now, 0x08));
        }
    }

    fn carriage(&self) -> bool {
        !self.model.draws()
    }

    fn step(&mut self) -> Result<()> {
        self.now += 0.0002;
        if self.busy > 0.0 && self.now >= self.busy {
            self.busy = 0.0;
            (self.place, self.feed_done) = self.then;
        }
        if self.fails_at.is_some_and(|t| self.now > t) {
            return Err(Error::Invalid("unplugged".into()));
        }
        Ok(())
    }

    fn sees(&self) -> bool {
        if self.carriage() {
            return self.place != Place::Past;
        }
        if self.regs[0x32] & 2 != 0 { self.place != Place::Out } else { self.place != Place::Past }
    }

    fn get(&self, reg: usize) -> u8 {
        let moving = self.busy > 0.0;
        match reg {
            0x101 if !self.started => 0x40 | if self.place != Place::Out { 0x08 } else { 0 } | if self.carriage() { 0x04 } else { 0 },
            0x101 => {
                // A 135i on its way back shows it already.
                let back = self.model == OpticFilm::Of135i && self.regs[2] == 0x30 && !self.reading;
                let bits = [(!self.reading, 0x40), (self.feed_done && !moving || back && moving, 0x20), (self.scan_done, 0x10), (self.sees(), 0x08), (self.regs[3] & 0x10 != 0, 0x04), (moving, 0x01)];
                bits.iter().filter(|b| b.0).fold(0x80, |a, b| a | b.1)
            }
            0x100 => (if self.place == Place::Out { 0x70 } else { 0xF0 }) | (self.reading || (moving && self.regs[2] == 0x30)) as u8,
            0x102..=0x105 => 4,
            0x31 => (self.regs[0x31] & 0x80) | 0x77 | if self.place == Place::Out { 0x08 } else { 0 },
            // Some bits are the scanner's own.
            0x32 if self.started && self.model == OpticFilm::Of135 => self.regs[0x32] | 0x80,
            0x32 if self.started && self.model == OpticFilm::Of135i => {
                let v = self.regs[0x32];
                (v & 0x83) | if self.sees() { 0x04 } else { 0 } | if v & 0x80 != 0 { 0x08 } else { 0 }
            }
            _ => self.regs[reg],
        }
    }

    fn set(&mut self, reg: usize, v: u8) {
        self.regs[reg] = v;
        match reg {
            0x02 => {
                self.started = true;
                self.scan_done |= v == 0x78;
                self.feed_done &= v != 0x78 && (v & 0x10 != 0 || self.carriage());
                // The motor's power off: it stops.
                if v & 0x10 == 0 && self.busy > 0.0 {
                    self.busy = self.now;
                    self.then = (Place::Past, true);
                }
            }
            0x13 => self.feed_done = false,
            0x51 => self.selected = v as usize & 7,
            0x5D => self.front_end[self.selected] = (v as u16) << 8,
            0x5E => self.front_end[self.selected] |= v as u16,
            0x0F if v == 1 => self.start(),
            // The block that brings home a carriage left away, in 6 s from
            // the far end.
            0x0B if v == 0x8C && self.carriage() && self.place == Place::Past => {
                self.busy = self.now + 6.0;
                self.then = (Place::Slot, true);
            }
            _ => {}
        }
    }

    fn feed(&self) -> u32 {
        (self.regs[0x3D] as u32) << 16 | (self.regs[0x3E] as u32) << 8 | self.regs[0x3F] as u32
    }

    fn start(&mut self) {
        let (mode, power) = (self.regs[1], self.regs[2]);
        if mode & 1 != 0 {
            self.reading = true;
            self.given = 0;
            if self.block == 7 {
                self.period = self.number(0x7D, 3) as u32;
            }
            if power & 0x10 != 0 {
                self.place = Place::Past;
            }
            self.make_block();
            return;
        }
        assert!(power & 0x10 != 0, "a move without power");
        self.moves += 1;
        if self.stuck {
            return;
        }
        let took = 0.1 + self.feed() as f64 * if self.carriage() { 0.083e-3 } else { 0.2e-3 };
        if self.carriage() {
            self.busy = self.now + took;
            self.then = (Place::Past, true);
            self.fed = self.feed();
            if self.feed() == 28292 {
                self.signals.push((self.now + 0.95, 0x04));
            }
            if self.endless {
                self.busy = f64::INFINITY;
            }
            return;
        }
        let out = self.regs[0x09] == 0x08;
        self.busy = self.now + if power == 0x1C { 1.1 } else { took };
        self.then = match (power, out) {
            (0x1C, _) => (Place::Home, false),
            (_, true) => (Place::Slot, true),
            _ if self.slips > 0 => {
                self.slips -= 1;
                (Place::Slot, true)
            }
            _ => (Place::Past, true),
        };
        if self.endless {
            self.busy = f64::INFINITY;
        }
    }

    /// The motor turning now.
    pub fn moving(&self) -> bool {
        self.busy > self.now
    }

    /// A number over registers.
    fn number(&self, first: usize, size: usize) -> usize {
        self.regs[first..first + size].iter().fold(0, |n, &v| n << 8 | v as usize)
    }

    /// The samples of the calibration's next block, or of the pass.
    fn make_block(&mut self) {
        let of135 = self.model == OpticFilm::Of135;
        let long = if self.carriage() { 10378 } else { 5184 };
        let infrared = self.carriage() && self.regs[0x37] & 4 != 0;
        let lit = !self.dark && (self.regs[3] & 0x10 != 0 || infrared);
        // A carriage's window is where its registers say.
        let (first, across) = (self.number(0x83, 2), self.number(0x2C, 2) * 6);
        let window = (self.number(0x86, 2).saturating_sub(first) * across / 7200, self.number(0x25, 3));
        let (pixels, lines) = match (self.block, self.model) {
            (0 | 1 | 3 | 4, _) => (512, 1),
            (2, _) => (long, 1),
            (b, OpticFilm::Of135) => (5184, if b == 7 { 3019 } else { 128 }),
            (b, OpticFilm::Of135i) => (876, if b == 7 { 6037 } else { 128 }),
            _ => window,
        };
        // The covered pixels are only in the calibration's lines.
        let covered = if self.block < 5 { 51 } else { 0 };
        let (unity, dpi, row) = match self.model {
            OpticFilm::Of135 => (0x4000, 3600.0, 1),
            OpticFilm::Of135i => (0x4000, 600.0, 2),
            _ => (0x2000, across as f64, 24 * across / 7200),
        };
        let along = if of135 { 300.0 } else { dpi };
        let late = if self.carriage() { [0, row, 2 * row] } else { [2 * row, row, 0] };
        // Where the window lies in the widest, and its light.
        let at = if self.carriage() { ((first as f64 - 242.0) / 7200.0, (self.fed as f64 - self.home) / 14400.0) } else { (0.0, 0.0) };
        let longer = if self.carriage() && self.block == 7 { self.number(0x7D, 3) as f64 / self.normal } else { 1.0 };
        let aside = if infrared { self.aside } else { (0.0, 0.0) };
        let front: Vec<(f64, f64)> = (0..3)
            .map(|c| {
                let o = self.front_end[5 + c];
                let offset = if o & 0x100 != 0 { -((o & 0xFF) as f64) } else { o as f64 };
                (1200.0 + 24.0 * offset, code_gain(self.front_end[2 + c]))
            })
            .collect();
        self.image.clear();
        for y in 0..lines {
            for x in 0..pixels {
                for c in 0..3 {
                    let (black, gain) = front[c];
                    // The light falls towards the edges.
                    let light = if lit && x >= covered { 30000.0 * (1.0 - 0.3 * (x as f64 / pixels as f64 - 0.5).abs()) } else { 0.0 };
                    let through = if self.block == 7 { (self.film)((x as f64 - aside.0) / dpi + at.0, (y as f64 - late[c] as f64 - aside.1) / along + at.1) } else { 1.0 };
                    let mut v = ((black + light * through * longer) * gain).min(65535.0);
                    if self.block >= 6 {
                        let (dark, scale) = self.table[3 * x + c];
                        v = (v - dark as f64) * scale as f64 / unity as f64;
                    }
                    self.image.extend((v.clamp(0.0, 65535.0) as u16).to_le_bytes());
                }
            }
        }
        self.block = (self.block + 1) % 8;
    }

    /// The data over: the lines end, a pass brings the holder home.
    fn end_scan(&mut self) {
        if !self.reading {
            return;
        }
        self.reading = false;
        self.scan_done = self.given >= self.image.len();
        if self.regs[2] == 0x30 {
            // An 8300i's white lines end so too, the carriage near home.
            self.busy = self.now + if self.block == 7 { 0.2 } else { 2.0 };
            self.then = (if self.carriage() { Place::Slot } else { Place::Home }, true);
        }
    }
}

impl Bus for Sim {
    fn control_out(&mut self, value: u16, index: u16, data: &[u8]) -> Result<()> {
        let mut w = self.0.borrow_mut();
        w.step()?;
        match value {
            0x83 | 0x183 => {
                for p in data.chunks(2) {
                    let reg = (value & 0x100) as usize | p[0] as usize;
                    if reg == 1 && p[1] & 1 == 0 {
                        w.regs[1] = p[1];
                        w.end_scan();
                    } else {
                        w.set(reg, p[1]);
                    }
                }
            }
            0x82 => {
                let word = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
                w.upload = (index == 1).then(|| (word(0), word(4) as usize));
                if index == 1 && word(0) == 0x1001_4000 {
                    w.table.clear();
                }
            }
            0x8C | 0x8D => {}
            _ => panic!("request {value:04x}"),
        }
        Ok(())
    }

    fn control_in(&mut self, value: u16, index: u16, len: usize) -> Result<Vec<u8>> {
        let mut w = self.0.borrow_mut();
        w.step()?;
        Ok(match (value, len) {
            (0x8A, _) => vec![0],
            // The byte of the interrupt, asked for.
            (0x8E, 1) if index == 0x21 => {
                let now = w.now;
                let at = w.signals.iter().position(|s| s.0 <= now);
                vec![at.map_or(0, |i| w.signals.remove(i).1)]
            }
            (_, 1) => vec![if index == 0x18 { 2 } else { 0 }],
            _ => vec![w.get((value & 0x100) as usize | (index >> 8) as usize), 0x55],
        })
    }

    fn bulk_out(&mut self, data: &[u8]) -> Result<()> {
        let mut w = self.0.borrow_mut();
        w.step()?;
        if let Some((0x1001_4000, _)) = w.upload {
            for block in data.chunks(512) {
                w.table.extend(block[..block.len().min(504)].chunks(4).map(|e| (u16::from_le_bytes([e[0], e[1]]) as u32, u16::from_le_bytes([e[2], e[3]]) as u32)));
            }
        }
        Ok(())
    }

    fn bulk_in(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
        let mut w = self.0.borrow_mut();
        w.step()?;
        if let Some(n) = w.late {
            w.late = n.checked_sub(1);
            if n == 0 {
                return Err(Error::Timeout);
            }
        }
        let at = w.given;
        into.extend_from_slice(&w.image[at..at + len]);
        w.given += len;
        Ok(())
    }

    fn interrupt(&mut self, timeout: Duration) -> Result<Option<u8>> {
        let mut w = self.0.borrow_mut();
        w.step()?;
        let end = w.now + timeout.as_secs_f64();
        if let Some(i) = w.signals.iter().position(|s| s.0 <= end) {
            let (at, b) = w.signals.remove(i);
            w.now = w.now.max(at);
            return Ok(Some(b));
        }
        w.now = end;
        Ok(None)
    }

    fn sleep(&mut self, time: Duration) {
        self.0.borrow_mut().now += time.as_secs_f64();
    }

    fn now(&self) -> Duration {
        Duration::from_secs_f64(self.0.borrow().now)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Ask, Plustek};
    use super::*;
    use crate::esci::job::{gamma, ColorFormat, FilmType, Image, ScanRequest, Source};
    use crate::Scanner;

    fn request(resolution: u32, area: Option<(f64, f64, f64, f64)>) -> ScanRequest {
        ScanRequest { source: Source::Transparency, color: ColorFormat::Rgb48, resolution, area, gamma: gamma::LINEAR, film_type: FilmType::Positive, ..Default::default() }
    }

    fn open(model: OpticFilm, place: Place) -> (Plustek<Sim>, Rc<RefCell<World>>) {
        let world = World::new(model, place);
        (Plustek::new(model, Sim(world.clone())), world)
    }

    type Asked = Rc<RefCell<Vec<Ask>>>;

    /// Someone who does what is asked, a step each time they are looked at.
    fn person(world: &Rc<RefCell<World>>, signal: bool) -> (Asked, impl FnMut(Option<Ask>) -> bool + use<>) {
        let (world, asked) = (world.clone(), Asked::default());
        let (told, mut todo) = (asked.clone(), vec![]);
        let does = move |ask| {
            match ask {
                Some(ask) => {
                    told.borrow_mut().push(ask);
                    todo = if ask == Ask::PushAgain { vec![Place::Slot, Place::Out] } else { vec![Place::Slot] };
                }
                None => match todo.pop() {
                    Some(Place::Out) => world.borrow_mut().place = Place::Out,
                    Some(_) => world.borrow_mut().push(signal),
                    None => {}
                },
            }
            true
        };
        (asked, does)
    }

    fn at(img: &Image, x: f64, y: f64) -> [f64; 3] {
        let i = |v: f64| (v * img.resolution as f64) as usize;
        let p = 6 * (i(y) * img.width as usize + i(x));
        std::array::from_fn(|c| u16::from_le_bytes([img.data[p + 2 * c], img.data[p + 2 * c + 1]]) as f64 / 0xC000 as f64)
    }
    /// Open light at three quarters of full scale, the film's own light in
    /// proportion, on each color at its place.
    fn shows_the_film(img: &Image, flipped: bool, from: f64) {
        let wide = img.width as f64 / img.resolution as f64;
        for (x, y) in [(0.1, 0.5), (0.4, 0.35), (0.7, 0.5), (1.1, 0.78), (0.6, 0.1), (0.6, 0.9)] {
            let got = at(img, if flipped { wide - x } else { x }, y - from);
            for v in got {
                assert!((v - film(x, y)).abs() < 0.02, "{got:?} at {x},{y}, not {}", film(x, y));
            }
        }
    }

    #[test]
    fn a_135_from_the_switch_to_the_eject() {
        let (mut s, w) = open(OpticFilm::Of135, Place::Out);
        assert_eq!(s.state().unwrap(), "NoHolder");
        let (asked, mut does) = person(&w, true);
        assert!(s.prepare(&mut does).unwrap());
        assert_eq!(*asked.borrow(), [Ask::Slot, Ask::Push]);
        let moves = w.borrow().moves;
        let whole = s.scan_image(&request(300, None), &mut |_, _| true).unwrap().unwrap();
        assert_eq!((whole.width, whole.height, whole.resolution), (432, 8 + 3017, 300));
        shows_the_film(&whole, true, -8.0 / 300.0);
        // A frame at another resolution, then one cut from the same pass.
        let mut reads = 0;
        let area = Some((0.2, 0.2, 1.0, 0.7));
        let mut count = |_, _| {
            reads += 1;
            true
        };
        let a = s.scan_image(&request(150, area), &mut count).unwrap().unwrap();
        let b = s.scan_image(&request(150, area), &mut count).unwrap().unwrap();
        assert_eq!((a.width, a.height, a.data == b.data), (150, 105, true));
        assert_eq!(reads, 3019usize.div_ceil(16));
        // Already in: nothing asked, nothing moved but by the passes.
        assert!(s.prepare(&mut |_| panic!("asked")).unwrap());
        assert_eq!(w.borrow().moves, moves);
        assert_eq!(s.state().unwrap(), "AfterPass");
        // Stopped, and scanned again.
        assert!(s.scan_image(&request(300, None), &mut |got, _| got < 1 << 20).unwrap().is_none());
        // On the last lines too, the pass then ended as a whole one.
        assert!(s.scan_image(&request(300, None), &mut |got, total| got < total).unwrap().is_none());
        assert!(s.scan_image(&request(100, None), &mut |_, _| true).unwrap().is_some());
        assert!(s.eject().unwrap());
        assert!(!s.eject().unwrap());
        assert_eq!(s.state().unwrap(), "Ejected");
        assert!(s.scan_image(&request(300, None), &mut |_, _| true).unwrap_err().to_string().contains("not in the scanner"));
        assert!(!s.prepare(&mut |_| false).unwrap());
        let (asked, mut does) = person(&w, true);
        assert!(s.prepare(&mut does).unwrap());
        assert_eq!(*asked.borrow(), [Ask::PushAgain]);
        // The scanner unplugged in the middle.
        w.borrow_mut().fails_at = Some(0.0);
        assert!(s.scan_image(&request(300, None), &mut |_, _| true).is_err());
    }

    #[test]
    fn a_135i_with_or_without_its_byte() {
        for signal in [true, false] {
            let (mut s, w) = open(OpticFilm::Of135i, Place::Out);
            let (asked, mut does) = person(&w, signal);
            w.borrow_mut().slips = 1;
            assert!(s.prepare(&mut does).unwrap());
            assert_eq!(*asked.borrow(), [Ask::Push, Ask::PushAgain]);
            let img = s.scan_image(&request(600, None), &mut |_, _| true).unwrap().unwrap();
            assert_eq!((img.width, img.height), (876, 6033));
            shows_the_film(&img, true, 0.0);
            // Memory for the whole holder, but for the pass held.
            let held = 876 * 6033 * 6;
            assert_eq!([(600, false), (7200, false), (3600, true)].map(|(r, ice)| s.room(r, ice).unwrap()), [0, 10512 * 72389 * 6 - held, 5256 * 36175 * 8 - held]);
            assert!(s.scan_image(&request(300, None), &mut |_, _| true).unwrap().is_some());
            assert!(s.eject().unwrap());
            let (asked, mut does) = person(&w, signal);
            assert!(s.prepare(&mut does).unwrap());
            assert_eq!(*asked.borrow(), [Ask::PushAgain]);
            assert!(s.scan_image(&request(600, None), &mut |_, _| true).unwrap().is_some());
        }
        // Switched on with a holder in it.
        let (mut s, w) = open(OpticFilm::Of135i, Place::Slot);
        let (asked, mut does) = person(&w, true);
        assert!(s.prepare(&mut does).unwrap());
        assert_eq!(asked.borrow()[0], Ask::PushAgain);
    }

    #[test]
    fn an_8200i_scans_its_window() {
        let (mut s, w) = open(OpticFilm::Of8200i, Place::Slot);
        assert!(s.prepare(&mut |_| panic!("asked")).unwrap());
        let img = s.scan_image(&request(600, None), &mut |_, _| true).unwrap().unwrap();
        assert_eq!((img.width, img.height), (864, 601));
        shows_the_film(&img, false, 0.0);
        let mut last = (0, 0);
        let (rgb, ir) = s.scan_ice(&request(300, Some((0.1, 0.1, 1.2, 0.8))), ColorFormat::Gray16, false, &mut |got, total| {
            last = (got, total);
            true
        }).unwrap().unwrap();
        assert_eq!((rgb.width, rgb.height, ir.width, ir.height, ir.color), (360, 240, 360, 240, ColorFormat::Gray16));
        assert_eq!(last, (2 * 605 * 864 * 6, 2 * 605 * 864 * 6));
        assert!(s.scan_image(&request(600, None), &mut |_, _| false).unwrap().is_none());
        // On the visible pass's last bytes: the infrared pass does not start.
        let mut most = 0;
        let ice = s.scan_ice(&request(300, None), ColorFormat::Gray16, false, &mut |got, total| {
            most = got;
            got < total / 2
        });
        assert!(ice.unwrap().is_none() && most == 605 * 864 * 6, "{most}");
        assert_eq!(s.state().unwrap(), "Ready { lamp: false }");
        assert!(s.eject().is_err());
        // Away from home: brought back by the start.
        w.borrow_mut().place = Place::Past;
        assert_eq!(s.state().unwrap(), "Away { scanning: false }");
        assert!(s.prepare(&mut |_| panic!("asked")).unwrap());
        assert_eq!((s.state().unwrap().as_str(), w.borrow().place), ("Ready { lamp: false }", Place::Slot));
        assert!(s.scan_image(&request(600, None), &mut |_, _| true).unwrap().is_some());
        // On its way: waited for.
        w.borrow_mut().place = Place::Past;
        w.borrow_mut().set(0x02, 0x78);
        w.borrow_mut().set(0x0B, 0x8C);
        assert!(s.prepare(&mut |_| panic!("asked")).unwrap());
        assert_eq!(s.state().unwrap(), "Ready { lamp: false }");
    }

    /// A frame of dense film: a longer exposure, from the preview or from a
    /// quick pass, and the same image; the infrared, that lies aside, on the
    /// color.
    #[test]
    fn an_8200i_takes_the_exposure_of_the_frame() {
        fn dense(x: f64, y: f64) -> f64 {
            let (i, j) = ((x / 0.035).floor(), (y / 0.04).floor());
            let (cx, cy) = (0.035 * (i + 0.5 + 0.3 * (i * 7.0 + j).sin()), 0.04 * (j + 0.5 + 0.3 * (i + j * 5.0).cos()));
            let speck = (x - cx).powi(2) + (y - cy).powi(2) < 0.0016f64.powi(2);
            (0.1 + 0.1 * x) * if speck { 0.4 } else { 1.0 }
        }
        let (mut s, w) = open(OpticFilm::Of8200i, Place::Slot);
        w.borrow_mut().film = dense;
        let area = Some((0.2, 0.15, 1.0, 0.5));
        let normal = {
            s.scan_image(&request(1200, None), &mut |_, _| true).unwrap().unwrap();
            w.borrow().period
        };
        assert!(normal > 2 * 14000, "the whole window metered by a quick pass: {normal}");
        let (mut passes, mut last) = (vec![], (0, 0));
        for preview in [true, false] {
            if preview {
                s.scan_image(&request(600, None), &mut |_, _| true).unwrap().unwrap();
                assert_eq!(w.borrow().period, 14000);
            } else {
                s.preview = None;
            }
            passes.push(s.scan_image(&request(1200, area), &mut |got, total| {
                last = (got, total);
                true
            }).unwrap().unwrap());
            assert!(w.borrow().period > 4 * 14000 && last.0 == last.1, "{}: {last:?}", w.borrow().period);
        }
        assert!(passes[0].data == passes[1].data);
        // On the scale of exposure 1: the sensor of this scanner is linear,
        // which the real one is not quite.
        let clear = |x, y| at(&passes[0], x - 0.2, y - 0.15)[0] / dense(x, y);
        for (x, y) in [(0.3, 0.2), (0.7, 0.4), (1.1, 0.6)] {
            assert!((clear(x, y) - 1.0).abs() < 0.08, "{}", clear(x, y));
        }
        // Dust of the infrared pass two lines down, a pixel left.
        w.borrow_mut().aside = (-1.0, 2.0);
        let (color, ir) = s.scan_ice(&request(1200, area), ColorFormat::Gray16, false, &mut |_, _| true).unwrap().unwrap();
        assert_eq!(w.borrow().period, 14000, "the infrared at exposure 1");
        let (c, i) = (color.data.as_chunks::<6>().0, ir.data.as_chunks::<2>().0);
        let ratio = |p: usize| u16::from_le_bytes([c[p][0], c[p][1]]) as f64 / u16::from_le_bytes(i[p]) as f64;
        let middle = ratio(c.len() / 2);
        assert!((0..c.len()).all(|p| (ratio(p) / middle - 1.0).abs() < 0.15), "specks on specks");
    }

    #[test]
    fn an_8300i_scans_its_window() {
        let (mut s, w) = open(OpticFilm::Of8300i, Place::Slot);
        assert_eq!(s.state().unwrap(), "NotStarted");
        assert!(s.prepare(&mut |_| panic!("asked")).unwrap());
        let img = s.scan_image(&request(600, None), &mut |_, _| true).unwrap().unwrap();
        assert_eq!((img.width, img.height), (864, 600));
        shows_the_film(&img, false, 0.0);
        let (rgb, ir) = s.scan_ice(&request(1200, Some((0.1, 0.1, 1.2, 0.8))), ColorFormat::Gray16, false, &mut |_, _| true).unwrap().unwrap();
        assert_eq!((rgb.width, rgb.height, ir.width, ir.height), (1440, 960, 1440, 960));
        assert_eq!(w.borrow().period, 15000);
        assert!(s.scan_image(&request(1200, None), &mut |_, _| false).unwrap().is_none());
        assert_eq!((s.state().unwrap().as_str(), s.eject().is_err()), ("Ready { lamp: false }", true));
        // No way home is known from there.
        w.borrow_mut().place = Place::Past;
        assert!(s.prepare(&mut |_| true).unwrap_err().to_string().contains("switch the scanner off"));
    }

    /// A read that times out in the middle of a pass is the error told; the
    /// motor is stopped, and an 8200i's carriage home, ready for a scan.
    #[test]
    fn a_read_that_times_out_mid_pass() {
        for model in [OpticFilm::Of135, OpticFilm::Of135i, OpticFilm::Of8200i] {
            let (mut s, w) = open(model, if model == OpticFilm::Of8200i { Place::Slot } else { Place::Out });
            assert!(s.prepare(&mut person(&w, true).1).unwrap());
            let mut reads = 0;
            let e = s.scan_image(&request(300, None), &mut |_, _| {
                reads += 1;
                w.borrow_mut().late = (reads == 2).then_some(0);
                true
            }).unwrap_err();
            assert!(matches!(e, Error::Timeout) && reads == 2, "{model:?}: {e}");
            assert!(!w.borrow().moving(), "{model:?}");
            if model == OpticFilm::Of8200i {
                assert_eq!(s.state().unwrap(), "Ready { lamp: false }");
                assert!(s.scan_image(&request(300, None), &mut |_, _| true).unwrap().is_some());
            } else {
                assert_eq!(w.borrow().regs[2] & 0x10, 0, "the motor's power is off");
            }
        }
    }

    /// A motor that does not turn or does not stop, a lamp that gives no
    /// light: told, the motor at rest.
    #[test]
    fn a_motor_or_a_lamp_that_fails() {
        let error = |model, wrong: fn(&mut World)| {
            let (mut s, w) = open(model, if model == OpticFilm::Of8200i { Place::Slot } else { Place::Out });
            let mut does = person(&w, true).1;
            if model == OpticFilm::Of8200i {
                s.prepare(&mut does).unwrap();
            }
            wrong(&mut w.borrow_mut());
            let e = s.prepare(&mut does).and_then(|_| s.scan_image(&request(300, None), &mut |_, _| true)).unwrap_err().to_string();
            assert!(!w.borrow().moving(), "{model:?}: {e}");
            e
        };
        for model in [OpticFilm::Of135, OpticFilm::Of135i, OpticFilm::Of8200i] {
            let carriage = model == OpticFilm::Of8200i;
            let e = error(model, |w| w.stuck = true);
            assert!(e.contains(if carriage { "did not report its reference" } else { "the motor does not start" }), "{model:?}: {e}");
            let e = error(model, |w| w.endless = true);
            assert!(e.contains(if carriage { "the first step: not within" } else { "the move is not over" }), "{model:?}: {e}");
            let e = error(model, |w| w.dark = true);
            assert!(e.contains("too little light"), "{model:?}: {e}");
        }
    }

    /// A state nothing is known of, or a motor left running: the person is told what to do, and
    /// the motor is not started.
    #[test]
    fn a_state_not_known_moves_nothing() {
        for model in [OpticFilm::Of135, OpticFilm::Of135i] {
            let wrong = |change: fn(&mut World)| {
                let (mut s, w) = open(model, Place::Out);
                assert!(s.prepare(&mut person(&w, true).1).unwrap());
                let moves = w.borrow().moves;
                change(&mut w.borrow_mut());
                let (e, f) = (s.prepare(&mut |_| panic!("asked")).unwrap_err().to_string(), s.eject().unwrap_err().to_string());
                assert_eq!(w.borrow().moves, moves, "{model:?}");
                (e, f)
            };
            let (e, f) = wrong(|w| w.regs[0x32] = 0);
            assert!([&e, &f].iter().all(|e| e.contains("does not know (gpio ") && e.contains("switch it off, take the holder out")), "{model:?}: {e}, {f}");
            let (e, f) = wrong(|w| w.busy = f64::INFINITY);
            assert!(e.contains("its motor does not stop") && f.contains("its motor runs"), "{model:?}: {e}, {f}");
        }
    }

    /// The person gives up, or does not push the holder far enough.
    #[test]
    fn a_holder_that_does_not_come() {
        let (mut s, _) = open(OpticFilm::Of135i, Place::Slot);
        assert!(!s.prepare(&mut |_| false).unwrap(), "asked to take it out");
        assert!(!s.prepare(&mut |ask| ask.is_some()).unwrap(), "while it is waited for");
        for model in [OpticFilm::Of135, OpticFilm::Of135i] {
            let (mut s, w) = open(model, Place::Out);
            assert!(s.prepare(&mut person(&w, true).1).unwrap() && s.eject().unwrap());
            assert!(!s.prepare(&mut |ask| ask.is_some()).unwrap(), "{model:?}");
            // Its byte comes, but it is not at the sensor.
            let e = s.prepare(&mut |ask| {
                if ask.is_none() {
                    w.borrow_mut().push(true);
                    w.borrow_mut().place = Place::Out;
                }
                true
            }).unwrap_err().to_string();
            assert!(e.contains("not pushed in far enough"), "{model:?}: {e}");
        }
    }

    #[test]
    fn what_cannot_be_scanned_is_refused() {
        use OpticFilm::*;
        let refused = |m: OpticFilm, r: &ScanRequest, ice| m.check(r, ice).unwrap_err().to_string();
        let good = request(3600, Some((0.2, 1.0, 1.0, 1.4)));
        assert!(Of135.check(&good, false).is_ok() && Of135i.check(&good, true).is_ok());
        assert!(refused(Of135, &good, true).contains("no infrared"));
        assert!(refused(Of135, &request(4800, None), false).contains("3600 dpi at most"));
        assert!(refused(Of8200i, &request(7200, None), true).contains("with infrared"));
        assert!(refused(Of8200i, &good, false).contains("outside"));
        assert!(refused(Of135, &request(0, None), false).contains("0 dpi"));
        for wrong in [
            ScanRequest { source: Source::Flatbed, ..good.clone() },
            ScanRequest { samples: 2, ..good.clone() },
            ScanRequest { color: ColorFormat::Rgb24, ..good.clone() },
        ] {
            assert!(refused(Of135, &wrong, false).contains("cannot do this"));
        }
        assert!(Of135i.check(&request(7200, good.area), false).is_ok());
        assert!(refused(Of135i, &request(7200, None), true).contains("3600 dpi at most with infrared"));
        let (mut s, w) = open(Of8200i, Place::Slot);
        let e = s.scan_image(&request(1000, None), &mut |_, _| panic!("begun")).unwrap_err().to_string();
        assert!(e.contains("scan at 1200 dpi and reduce") && w.borrow().moves == 0, "{e}");
        assert!(Scanner::check(&s, &good, false).is_err() && Scanner::check(&s, &request(1200, None), true).is_ok());
        // Resolutions that divide a pass'.
        assert_eq!([100, 250, 300, 800, 1000, 2400].map(|r| Of135.native(r, false).unwrap()), [100, 300, 300, 900, 1200, 3600]);
        assert_eq!([100, 1800, 2400, 4800].map(|r| Of135i.native(r, false).unwrap()), [100, 1800, 3600, 7200]);
        assert_eq!([2400, 4800].map(|r| Of8200i.native(r, false).unwrap()), [2400, 7200]);
        assert_eq!([OpticFilm::of(0x1422), OpticFilm::of(0x181F), OpticFilm::of(0x1424)], [Some(Of135), Some(Of8300i), None]);
        assert!(refused(Of8300i, &request(7200, None), false).contains("3600 dpi at most") && Of8300i.check(&request(3600, None), true).is_ok());
    }
}
