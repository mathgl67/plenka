// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! An FS4000US that answers as the real one, for the tests: it panics at a
//! command out of what VueScan's captures have.

use super::holder::{Holder, COLOR_LINES, DPI, LINES, SEEN, WIDTH};
use super::{op, Wire};
use crate::{Error, Result};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// The light through the film at a place of the holder (inches from its left
/// and its top, as plenka sees it), 0 to 1, by color (3: infrared).
pub type Film = fn(f64, f64, usize) -> f64;

/// What an image takes, whatever its size.
const IMAGE_TIME: Duration = Duration::from_secs(15);

/// The scanner and what it was told, shared with the test.
pub struct World {
    pub film: Film,
    /// The holder in it: its type and its pictures.
    pub holder: (u8, u8),
    /// Commands still answered by "busy", then by "I started".
    pub busy: usize,
    pub started: bool,
    /// The next answer's sense key and code are this error.
    pub fails: Option<(u8, u8, u8)>,
    pub focus: u16,
    /// Every command, in hex as in `testdata/`.
    pub told: Vec<String>,
    pub lamp: [u8; 2],
    /// Its clock: pauses, and the time an image takes.
    pub time: Duration,
    /// How long the visible lamp was lit, and whether it was cold: its
    /// light then rises, and falls as it is off.
    pub warmth: Duration,
    pub cold: bool,
    position: u16,
    window: [u32; 5],
    speed: u8,
    status: u8,
    image: Vec<u8>,
    sent: usize,
}

impl World {
    pub fn new(film: Film) -> Rc<RefCell<World>> {
        Rc::new(RefCell::new(World {
            film,
            holder: (1, 6),
            busy: 0,
            started: false,
            fails: None,
            focus: 0x76,
            told: Vec::new(),
            lamp: [0, 0],
            time: Duration::ZERO,
            warmth: Duration::ZERO,
            cold: false,
            position: 0,
            window: [0; 5],
            speed: 0,
            status: 0,
            image: Vec::new(),
            sent: 0,
        }))
    }

    fn pass_time(&mut self, time: Duration) {
        self.time += time;
        self.warmth = if self.lamp == [1, 0] { self.warmth + time } else { self.warmth.saturating_sub(time) };
    }

    /// Of the light of a warm lamp: 0.9 when cold.
    pub fn power(&self) -> f64 {
        if self.cold { 1.0 - 0.1 * (-self.warmth.as_secs_f64() / 35.0).exp() } else { 1.0 }
    }

    fn held(&self) -> &'static Holder {
        Holder::told(self.holder.0, self.holder.1).expect("a holder known")
    }

    fn dpi(&self) -> u32 {
        self.window[0]
    }

    /// Bytes of a line, and lines.
    fn size(&self) -> (u32, u32) {
        ((self.window[3] * self.dpi() / DPI + 40) * 6, self.window[4] * self.dpi() / DPI)
    }

    /// What the sensor reads of the window.
    fn scan(&mut self) {
        self.pass_time(IMAGE_TIME);
        let power = if self.lamp == [1, 0] { self.power() } else { 1.0 };
        let step = DPI / self.dpi();
        let [_, x0, y0, width, lines] = self.window;
        let top = (self.position as f64 - self.held().positions[0] as f64) * 12.5;
        self.image.clear();
        self.sent = 0;
        for line in 0..lines / step {
            for x in 0..40 + width / step {
                for c in 0..3 {
                    let black = [220, 330, 356][c];
                    let light = if x < 40 {
                        0.0
                    } else {
                        // Turned by half a turn; green and blue see it later.
                        let seen = (y0 + line * step) as f64 - (c as u32 * COLOR_LINES) as f64;
                        let (h, v) = ((WIDTH - x0) as f64 - ((x - 40) * step) as f64, top + SEEN as f64 - seen);
                        (self.film)(h / DPI as f64, v / DPI as f64, if self.lamp == [0, 1] { 3 } else { c })
                    };
                    let v = black as f64 + light * power * 2000.0 * self.speed as f64;
                    self.image.extend_from_slice(&(v.min(16383.0) as u16).to_le_bytes());
                }
            }
        }
    }
}

/// The scanner's USB.
pub struct Sim(pub Rc<RefCell<World>>);

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

impl Wire for Sim {
    fn send(&mut self, op: u8, d: &[u8]) -> Result<()> {
        let w = &mut *self.0.borrow_mut();
        assert_eq!(w.status, 0, "the status of the last command was not read");
        w.told.push(format!("> {op:02x} {}", hex(d)));
        w.status = 1;
        if w.busy > 0 || w.started || w.fails.is_some() {
            return Ok(());
        }
        // An image not read to its end.
        if !w.image.is_empty() && !matches!(op, op::READ | op::READY | op::END | op::RESERVE | op::RELEASE) {
            w.fails = Some((5, 0x2c, 0));
            return Ok(());
        }
        let word = |i: usize| u16::from_be_bytes([d[i], d[i + 1]]);
        let long = |i: usize| u32::from_be_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
        match (op, d.len()) {
            (op::LAMP, 2) => w.lamp = [d[0], d[1]],
            (op::MOVE, 5) if d[1] == 1 => w.holder = (0, 0),
            (op::MOVE, 5) => {
                let known = w.held();
                assert!((known.focus_at[0]..=*known.positions.last().unwrap()).contains(&word(2)), "a move to {}", word(2));
                w.position = word(2);
            }
            (op::WINDOW, 72) => {
                w.window = [word(10) as u32, long(14), long(18), long(22), long(26)];
                let [dpi, x, y, width, lines] = w.window;
                assert!(super::holder::RESOLUTIONS.contains(&dpi) && x + width <= WIDTH && y + lines <= LINES, "{:?}", w.window);
            }
            (op::EXPOSURE, 38) => w.speed = d[15],
            (op::FOCUS, 8) if d[0] == 2 => assert!((0x40..0x90).contains(&word(2))),
            (op::SCAN, 1) => w.scan(),
            (op::END, 1) => w.image.clear(),
            (op::READ, 3) => {
                w.sent = u32::from_be_bytes([0, d[0], d[1], d[2]]) as usize;
                assert!(w.sent <= w.image.len() && w.sent < 1 << 16);
                w.status = 2;
            }
            (op::FOCUS, 8) | (op::MODE, 12) | (op::READY | op::RESERVE | op::RELEASE | op::E8, 1) | (op::F3, 4) => {}
            _ => panic!("command {op:02x} {}", hex(d)),
        }
        Ok(())
    }

    fn ask(&mut self, op: u8, _page: u8, len: usize) -> Result<Vec<u8>> {
        let w = &mut *self.0.borrow_mut();
        let mut d = vec![0; len];
        if op == op::STATUS {
            assert_ne!(w.status, 2, "the status asked before the image: the scanner never answers");
            w.status = 0;
            d[1] = if w.busy > 0 { 8 } else if w.started || w.fails.is_some() { 2 } else { 0 };
            w.busy = w.busy.saturating_sub(1);
            return Ok(d);
        }
        w.status = 1;
        if op == op::SENSE {
            (d[2], d[12], d[13]) = w.fails.take().unwrap_or((6, 0, 0));
            w.started = false;
            return Ok(d);
        }
        w.told.push(format!("< {op:02x}"));
        match op {
            op::INQUIRY => d.copy_from_slice(b"\x06\0\x02\x02\x1f\0\0\x10CANON   IX-40015G       1.07"),
            op::STATE => {
                (d[0], d[1]) = w.holder;
                d[2..4].copy_from_slice(&w.position.to_be_bytes());
                d[6..8].copy_from_slice(&w.focus.to_be_bytes());
            }
            op::DATA_STATUS => {
                let (line, lines) = w.size();
                d[12..16].copy_from_slice(&line.to_be_bytes());
                d[16..20].copy_from_slice(&lines.to_be_bytes());
            }
            _ => panic!("question {op:02x}"),
        }
        Ok(d)
    }

    fn read(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
        let w = &mut *self.0.borrow_mut();
        if w.sent != len {
            return Err(Error::Timeout);
        }
        into.extend(w.image.drain(..len));
        (w.sent, w.status) = (0, 1);
        Ok(())
    }

    fn sleep(&mut self, time: Duration) {
        self.0.borrow_mut().pass_time(time);
    }

    fn now(&self) -> Duration {
        self.0.borrow().time
    }
}
