// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The driver against recordings of the scanners: each transfer has to be
//! the next one recorded, the pauses no shorter than Plustek's.

use super::usb::Bus;
use crate::{Error, Result};
use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
enum Item {
    Out(u16, u16, Vec<u8>),
    In(u16, u16, Vec<u8>),
    /// The length, and what was sent where it is known.
    BulkOut(usize, Vec<u8>),
    BulkIn(usize),
    Signal(u8),
}

/// A bus that answers as recorded (`testdata/from_usbtrace.py`).
pub struct Replay {
    /// Time, transfer, how many more times, time of the last.
    items: VecDeque<(f64, Item, usize, f64)>,
    now: Cell<f64>,
    /// Image data of the calibration, then black.
    pub images: VecDeque<Vec<u8>>,
    /// Bytes still to come of a read the recording has in one piece.
    owed: usize,
    /// Registers whose values may differ: they follow from the image.
    pub free: Vec<u8>,
    /// How the reads are held against the recording's; writes always are.
    pub reads: Reads,
    /// What each register read last ([`Reads::Others`]).
    last: HashMap<(u16, u16), Vec<u8>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reads {
    /// The same ones.
    Same,
    /// The program recorded makes more: they are passed over.
    More,
    /// It makes others: one it does not make before its next write is
    /// answered with what the register read last.
    Others,
}

impl Replay {
    pub fn new(text: &str) -> Replay {
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let word = |s: &str| u16::from_str_radix(s, 16).unwrap();
        let items = text
            .lines()
            .filter(|l| !l.starts_with('#'))
            .map(|line| {
                let mut f: Vec<&str> = line.split(' ').collect();
                let at: f64 = f[0].parse().unwrap();
                let (mut times, mut last) = (1, at);
                if let [.., n, t] = f[..]
                    && let Some(n) = n.strip_prefix('x')
                {
                    (times, last) = (n.parse().unwrap(), t.parse().unwrap());
                    f.truncate(f.len() - 2);
                }
                let data = |i: usize| f.get(i).map_or(Vec::new(), |s| hex(s));
                let item = match f[1] {
                    "O" => Item::Out(word(f[2]), word(f[3]), data(4)),
                    "I" => Item::In(word(f[2]), word(f[3]), data(4)),
                    "B" => Item::BulkOut(f[2].parse().unwrap(), data(3)),
                    "D" => Item::BulkIn(f[2].parse().unwrap()),
                    "S" => Item::Signal(hex(f[2])[0]),
                    other => panic!("{other}"),
                };
                (at, item, times, last)
            })
            .collect();
        Replay { items, now: Cell::new(0.0), images: VecDeque::new(), owed: 0, free: vec![], reads: Reads::Same, last: HashMap::new() }
    }

    /// On to the first transfer `wanted` says, from `skip` transfers before.
    pub fn seek(&mut self, back: usize, wanted: impl Fn(&[u8], u16) -> bool) {
        let at = self.items.iter().position(|i| matches!(&i.1, Item::Out(value, _, d) if wanted(d, *value))).expect("not in the recording");
        self.items.drain(..at - back);
        self.now.set(self.items[0].0);
    }

    /// Answer `v` to a read of `reg` that comes next.
    pub fn put_back(&mut self, reg: u16, v: u8) {
        let at = self.items[0].0;
        self.items.push_front((at, Item::In(0x8E, reg << 8 | 0x22, vec![v, 0x55]), 1, at));
    }

    pub fn left(&self) -> usize {
        self.items.len()
    }

    fn signals_passed(&mut self) {
        while matches!(self.items.front(), Some((_, Item::Signal(_), ..))) {
            self.items.pop_front();
        }
    }

    fn next(&mut self, asked: &str, same: impl Fn(&Item) -> bool) -> Result<Item> {
        self.signals_passed();
        while self.reads != Reads::Same && matches!(self.items.front(), Some((_, i @ Item::In(..), ..)) if !same(i)) {
            if let Some((_, Item::In(v, x, d), ..)) = self.items.pop_front() {
                self.last.insert((v, x), d);
            }
            self.signals_passed();
        }
        let Some((at, item, times, last)) = self.items.front_mut() else { return Err(Error::Invalid(format!("{asked}: the recording is over"))) };
        if !same(item) {
            return Err(Error::Invalid(format!("{asked} where the recording has {item:02x?} at {at} ms")));
        }
        let (item, step) = (item.clone(), (*last - *at) / *times as f64);
        self.now.set(self.now.get().max(*at));
        *at += step;
        *times -= 1;
        if *times == 0 {
            self.items.pop_front();
        }
        Ok(item)
    }
}

impl Bus for Replay {
    fn control_out(&mut self, value: u16, index: u16, data: &[u8]) -> Result<()> {
        // Requests of the pass come as one item with their data.
        if value == 0x82 && index != 1 && matches!(self.items.front(), Some((_, Item::BulkIn(_), ..))) {
            return Ok(());
        }
        let free = self.free.clone();
        let codes = data.first().is_some_and(|r| *r == 0x51) && data.len() == 6;
        self.next(&format!("sends {value:04x} {index:04x} {data:02x?}"), |i| {
            let Item::Out(v, x, d) = i else { return false };
            (*v, *x) == (value, index) && (d == data || codes && !free.is_empty() && d.len() == 6 && d[..2] == data[..2] || d.len() == data.len() && value == 0x83 && d.chunks(2).zip(data.chunks(2)).all(|(a, b)| a == b || a[0] == b[0] && free.contains(&a[0])))
        })?;
        Ok(())
    }

    fn control_in(&mut self, value: u16, index: u16, len: usize) -> Result<Vec<u8>> {
        if self.reads == Reads::Others {
            let same = |i: &Item| matches!(i, Item::In(v, x, _) if (*v, *x) == (value, index));
            let reads = self.items.iter().take_while(|i| matches!(i.1, Item::In(..) | Item::Signal(_)));
            if !reads.clone().any(|i| same(&i.1)) {
                for i in reads {
                    if let Item::In(v, x, d) = &i.1 {
                        self.last.insert((*v, *x), d.clone());
                    }
                }
                self.now.set(self.now.get() + 1.0);
                // The chip at rest, where it was never asked.
                return Ok(self.last.get(&(value, index)).cloned().unwrap_or(if len == 1 { vec![2] } else { vec![0xF0, 0x55] }));
            }
        }
        match self.next(&format!("reads {value:04x} {index:04x}"), |i| matches!(i, Item::In(v, x, d) if (*v, *x) == (value, index) && d.len() == len))? {
            Item::In(_, _, d) => Ok(d),
            _ => unreachable!(),
        }
    }

    fn bulk_out(&mut self, data: &[u8]) -> Result<()> {
        self.next(&format!("sends a table of {} bytes", data.len()), |i| matches!(i, Item::BulkOut(n, d) if *n == data.len() && (d.is_empty() || d == data)))?;
        Ok(())
    }

    fn bulk_in(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
        if self.owed == 0 {
            let Item::BulkIn(n) = self.next(&format!("reads {len} bytes"), |i| matches!(i, Item::BulkIn(n) if *n >= len))? else { unreachable!() };
            self.owed = n;
        }
        self.owed -= len;
        match self.images.pop_front() {
            Some(d) => {
                assert_eq!(d.len(), len);
                into.extend(d);
            }
            None => into.resize(into.len() + len, 0),
        }
        Ok(())
    }

    fn interrupt(&mut self, timeout: Duration) -> Result<Option<u8>> {
        // Reads that plenka does not make may come before the byte.
        let before = if self.reads == Reads::Others { self.items.iter().take_while(|i| matches!(i.1, Item::In(..))).count() } else { 0 };
        let Some(&(t, Item::Signal(b), ..)) = self.items.get(before) else {
            self.sleep(timeout);
            return Ok(None);
        };
        self.items.drain(..=before);
        self.now.set(self.now.get().max(t));
        Ok(Some(b))
    }

    fn sleep(&mut self, time: Duration) {
        self.now.set(self.now.get() + time.as_secs_f64() * 1e3);
    }

    fn now(&self) -> Duration {
        Duration::from_secs_f64(self.now.get() / 1e3)
    }
}

/// A line whose covered pixels, 31 of them, read `black`, the others `light`.
pub fn line(pixels: usize, black: [u16; 3], light: [u16; 3]) -> Vec<u8> {
    (0..pixels).flat_map(|p| if p < 31 { black } else { light }).flat_map(u16::to_le_bytes).collect()
}

mod tests {
    use super::super::chip::Chip;
    use super::super::shape::{Kind, Levels, Shape, SENSOR_PIXELS, SHADING_LINES, SHORT_PIXELS};
    use super::*;

    const LIT: [u16; 3] = [30000; 3];

    /// The black and white measured in the recording of a 135, so that its
    /// front end codes come out.
    fn measures(m: &Shape) -> VecDeque<Vec<u8>> {
        let block = |light| line(m.pixels, light, light).repeat(SHADING_LINES);
        VecDeque::from([
            line(SHORT_PIXELS, [2448, 2438, 2401], LIT),
            line(SHORT_PIXELS, [5143, 5141, 5116], LIT),
            line(SENSOR_PIXELS, [0; 3], [31325, 41796, 35064]),
            line(SHORT_PIXELS, [6617, 5048, 5904], LIT),
            line(SHORT_PIXELS, [13238, 10135, 11940], LIT),
            block([500, 600, 610]),
            block([60000, 61000, 62000]),
        ])
    }

    #[test]
    fn a_whole_session_of_the_135_as_recorded() {
        let mut c = Chip::new(Replay::new(include_str!("testdata/session.txt")));
        c.bus.now.set(724.0);
        c.sequence(Chip::cold_start).unwrap();
        // The holder is pushed in 24 s later, half a second before the load.
        c.bus.seek(2, |d, _| d == [0x32, 0x9D]);
        c.sequence(|c| c.load(false)).unwrap();
        let m = Shape::new(Kind::Of135, 3600, false);
        c.bus.images = measures(&m);
        c.bus.seek(2, |d, v| (d, v) == (&[0x0D], 0x8C));
        let mut bytes = 0;
        assert!(c.scan(&m, &Levels::vendor(Kind::Of135), &mut |d| {
            bytes += d.len();
            true
        }).unwrap());
        assert_eq!(bytes, 36219 * 31104);
        // Plustek's quit: an eject, but for the standby bit it clears.
        assert!(c.bus.left() > 0);
    }

    fn of_135i(text: &str) -> Chip<Replay> {
        let mut c = Chip::new(Replay::new(text));
        c.pins = true;
        c.bus.free = vec![0x5D, 0x5E];
        c
    }

    /// Blank lines of the right levels, as many as the calibration reads.
    fn measures_135i(m: &Shape) -> VecDeque<Vec<u8>> {
        let lights = 1 + m.infrared as usize;
        let short = |black: u16| line(SHORT_PIXELS, [black; 3], LIT).repeat(lights);
        let block = |light| line(m.pixels, [light; 3], [light; 3]).repeat(SHADING_LINES * lights);
        VecDeque::from([short(2500), short(5100), line(m.sensor, [0; 3], [35000; 3]).repeat(lights), short(5000), short(10000), block(600), block(60000)])
    }

    #[test]
    fn a_135i_started_empty_and_loaded_as_recorded() {
        let mut c = of_135i(include_str!("testdata/of135i-open.txt"));
        c.bus.now.set(343.0);
        c.sequence(Chip::start_i).unwrap();
        c.bus.seek(2, |d, _| d == [0x32, 0x05]);
        assert!(c.sequence(|c| c.load_i(false)).unwrap());
    }

    /// The holder of the recording with infrared was loaded with the lamp lit:
    /// not done here.
    fn a_scan(text: &str, dpi: u32, infrared: bool) {
        let mut c = of_135i(text);
        c.bus.reads = if dpi == 7200 { Reads::More } else { Reads::Same };
        // Two writes of that unit's program are not the sequence's: a bit of
        // reg 0x35 whenever it finds it set, and its red gain a step lower
        // before the pass, at every resolution.
        for own in [vec![0x35, 0xBB], vec![0x51, 0x02, 0x5D, 0x00, 0x5E, 0x2F]] {
            c.bus.items.retain(|i| i.1 != Item::Out(0x83, 0, own.clone()));
        }
        c.bus.now.set(300.0);
        c.sequence(Chip::start_i).unwrap();
        if !infrared {
            c.bus.seek(2, |d, _| d.len() == 2 && d[0] == 0x32 && d[1] & 0x02 == 0);
            assert!(c.sequence(|c| c.load_i(false)).unwrap());
        }
        let m = Shape::new(Kind::Of135i, dpi, infrared);
        c.bus.images = measures_135i(&m);
        c.bus.seek(2, |d, v| (d, v) == (&[0x0D], 0x8C));
        // Five reads by the set-up; the others are the program's waiting.
        c.bus.items[0].2 = 5;
        let mut bytes = 0;
        assert!(c.scan(&m, &Levels::vendor(Kind::Of135i), &mut |d| {
            bytes += d.len();
            true
        }).unwrap());
        assert_eq!(bytes, m.lines * m.line_bytes());
        // The program's quit begins with the lamp and the standby bit, which
        // is ours too after 7200 dpi.
        let first = if dpi == 7200 { 0x31 } else { 0x32 };
        let reads = if dpi == 7200 { 2 } else { 1 };
        c.bus.seek(reads, |d, _| d.len() == 2 && d[0] == first && (first == 0x31 || d[1] & 0x02 == 0));
        c.sequence(Chip::eject_i).unwrap();
    }

    #[test]
    fn the_scans_of_a_135i_as_recorded() {
        a_scan(include_str!("testdata/of135i-3600.txt"), 3600, false);
    }

    #[test]
    fn a_scan_of_a_135i_at_1200_dpi_as_recorded() {
        a_scan(include_str!("testdata/of135i-1200.txt"), 1200, false);
    }

    /// Both rows of the sensor: 4.6 GB, here in blank reads of eight lines.
    #[test]
    fn a_scan_of_a_135i_at_7200_dpi_as_recorded() {
        a_scan(include_str!("testdata/of135i-7200.txt"), 7200, false);
    }

    #[test]
    fn a_scan_of_a_135i_with_infrared_as_recorded() {
        a_scan(include_str!("testdata/of135i-infrared.txt"), 3600, true);
    }
}
