// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A Sony Alpha in "PC Remote" (`docs/sony.md`; never tried on a camera yet): all its settings
//! read at once, its pictures taken from its memory, which frees them there. What is on the
//! card is never touched.
//!
//! The numbers, the layouts and the order of the operations are libgphoto2's (LGPL-2.1-or-later,
//! `camlibs/ptp2`, by Marcus Meissner and others); Sony's own documentation is for companies only
//! and was not read.

use super::*;
use std::collections::BTreeMap;
use std::time::Instant;

const CONNECT: u16 = 0x9201;
pub(super) const GET_OWN: u16 = 0x9202;
pub(super) const WRITE: u16 = 0x9205;
/// A button pressed, or a setting moved by so many steps.
pub(super) const CONTROL: u16 = 0x9207;
pub(super) const GET_ALL: u16 = 0x9209;

/// The newest version of its protocol known here.
const NEWEST: u32 = 300;

const FOCUS_MODE: u16 = 0x500A;
/// The files, before the version 300 and since.
const QUALITY: [(u16, u64); 2] = [(0x5004, 0x10), (0xD253, 1)];
const FOCUSED: u16 = 0xD213;
/// 0x8000 and more: a picture can be read. Read before, the camera crashes.
const IN_MEMORY: u16 = 0xD215;
const READY: u64 = 0x8000;
const BATTERY: u16 = 0xD218;
/// Where the pictures go: 1 the computer, 16 the card, 17 both.
const DESTINATION: u16 = 0xD222;
const COMPUTER: u64 = 1;
/// The live view as bright as the picture: 1 yes, 2 no.
const EFFECT: u16 = 0xD231;
const MAGNIFIER: u16 = 0xD254;
/// Who has the settings: 0 the camera, 1 the computer.
const PRIORITY: u16 = 0xD25A;
const HALF: u16 = 0xD2C1;
const FULLY: u16 = 0xD2C2;
const MOVE_FOCUS: u16 = 0xD2D1;

/// Its pictures have always these numbers.
const PICTURE: u32 = 0xFFFF_C001;
pub(super) const LIVE: u32 = 0xFFFF_C002;
const NO_OBJECT: u16 = 0x2009;
const TOO_SOON: u16 = 0x200F;
const LIVE_VIEW_OFF: u16 = 0xA00B;

/// The longest a setting takes: 0.7 s was seen on an old one.
const SOON: Duration = Duration::from_secs(3);
/// The longest a picture takes to be there, beyond its exposure.
const COMES: Duration = Duration::from_secs(15);
/// Some release nothing before this time after the connection.
const WAKES: Duration = Duration::from_secs(3);

const BULB: u32 = 0xFFFF_0000;

/// The steps of a setting it gives the limits of only.
const APERTURES: [u32; 37] = [100, 110, 120, 140, 160, 180, 200, 220, 250, 280, 320, 350, 400, 450, 500, 560, 630, 710, 800, 900, 1000, 1100, 1300, 1400, 1600, 1800, 2000, 2200, 2500, 2900, 3200, 3600, 4200, 4500, 5000, 5700, 6400];
const TIMES: [(u32, u32); 61] = [
    (30, 1), (25, 1), (20, 1), (15, 1), (13, 1), (10, 1), (8, 1), (6, 1), (5, 1), (4, 1), (32, 10), (25, 10), (2, 1), (16, 10), (13, 10), (1, 1),
    (8, 10), (6, 10), (5, 10), (4, 10), (1, 3), (1, 4), (1, 5), (1, 6), (1, 8), (1, 10), (1, 13), (1, 15), (1, 20), (1, 25), (1, 30), (1, 40),
    (1, 50), (1, 60), (1, 80), (1, 100), (1, 125), (1, 160), (1, 200), (1, 250), (1, 320), (1, 400), (1, 500), (1, 640), (1, 800), (1, 1000), (1, 1250), (1, 1600),
    (1, 2000), (1, 2500), (1, 3200), (1, 4000), (1, 5000), (1, 6400), (1, 8000), (1, 10000), (1, 12500), (1, 16000), (1, 20000), (1, 25000), (1, 32000),
];

fn property(dial: Dial) -> u16 {
    match dial {
        Dial::Aperture => 0x5007,
        Dial::Shutter => 0xD20D,
        Dial::Iso => 0xD21E,
    }
}

/// What the value `v` of `dial` stands for; none: automatic, or bulb.
fn known(dial: Dial, v: u64) -> Option<u32> {
    let v = u32::try_from(v).ok()?;
    match dial {
        Dial::Aperture => (1..0xFFFE).contains(&v).then_some(v),
        // Whole seconds are told in tenths too.
        Dial::Shutter => match (v >> 16, v & 0xFFFF) {
            (0, _) | (_, 0) | (0xFFFF, _) => None,
            (n, 10) if n % 10 == 0 => Some((n / 10) << 16 | 1),
            _ => Some(v),
        },
        // Beyond: automatic, and several pictures made one.
        Dial::Iso => (1..0xFF_FFFF).contains(&v).then_some(v),
    }
}

/// Whether two values of `dial` are one: whole seconds are told otherwise than they are written.
fn same(dial: Dial, a: u64, b: u64) -> bool {
    a == b || known(dial, a).is_some_and(|k| known(dial, b) == Some(k))
}

/// A setting as the camera describes it. Numbers only: of a text, nothing is kept.
#[derive(Debug, Clone, Default, PartialEq)]
struct Described {
    /// The bytes of its value.
    wide: usize,
    /// As it says: whether it can be written, and whether it can now.
    way: u8,
    enabled: u8,
    now: u64,
    limits: Option<(u64, u64)>,
    all: Vec<u64>,
}

/// A value of the kind `kind`: how many bytes it takes and, of a number, which. An error: a
/// kind not known, nothing can be read beyond.
fn value(r: &mut Reader, kind: u16) -> Result<(usize, Option<u64>)> {
    const TEXT: u16 = 0xFFFF;
    const LIST: u16 = 0x4000;
    let wide = match kind & !LIST {
        1 | 2 => 1,
        3 | 4 => 2,
        5 | 6 => 4,
        7 | 8 => 8,
        9 | 10 => 16,
        _ if kind == TEXT => {
            let n = usize::from(r.u8()?);
            r.skip(2 * n)?;
            return Ok((1 + 2 * n, None));
        }
        _ => return Err(Error::Protocol(format!("a setting of kind {kind:#x}"))),
    };
    if kind & LIST != 0 {
        let n = r.u32()? as usize;
        let len = n.checked_mul(wide).ok_or_else(|| Error::Protocol("a list without end".into()))?;
        r.skip(len)?;
        return Ok((4 + len, None));
    }
    if wide > 8 {
        r.skip(wide)?;
        return Ok((wide, None));
    }
    let v = (0..wide).try_fold(0, |v, i| Ok::<_, Error>(v | u64::from(r.u8()?) << (8 * i)))?;
    Ok((wide, Some(v)))
}

/// The next setting of the answer that has them all.
fn described(r: &mut Reader) -> Result<(u16, Described)> {
    let (property, kind) = (r.u16()?, r.u16()?);
    let (way, enabled) = (r.u8()?, r.u8()?);
    value(r, kind)?;
    let (wide, now) = value(r, kind)?;
    let mut d = Described { wide: if now.is_some() { wide } else { 0 }, way, enabled, now: now.unwrap_or(0), ..Described::default() };
    let list = |r: &mut Reader| -> Result<Vec<u64>> {
        let n = r.u16()?;
        (0..n).map(|_| Ok(value(r, kind)?.1.unwrap_or(0))).collect()
    };
    match r.u8()? {
        1 => {
            let (least, most) = (value(r, kind)?.1, value(r, kind)?.1);
            value(r, kind)?;
            d.limits = least.zip(most);
        }
        2 => {
            d.all = list(r)?;
            // The newest have a second list, where the others have the next setting's number.
            if r.0.len() >= 2 && u16::from_le_bytes([r.0[0], r.0[1]]) < 0x200 {
                let second = list(r)?;
                if !second.is_empty() {
                    d.all = second;
                }
            }
        }
        _ => {}
    }
    Ok((property, d))
}

/// Where the lengths are in the rest of a setting that is no number, `r`: each is told by how
/// far it is from the end, and its bytes.
fn lengths(r: &mut Reader, kind: u16, tell: &mut dyn FnMut(usize, usize)) -> Result<()> {
    let of_value = if kind == 0xFFFF { 1 } else if kind & 0x4000 != 0 { 4 } else { 0 };
    let values = |r: &mut Reader, n: u16, tell: &mut dyn FnMut(usize, usize)| {
        (0..n).try_for_each(|_| {
            tell(r.0.len(), of_value);
            value(r, kind).map(drop)
        })
    };
    values(r, 2, tell)?;
    tell(r.0.len(), 1);
    match r.u8()? {
        1 => values(r, 3, tell),
        2 => {
            while !r.0.is_empty() {
                tell(r.0.len(), 2);
                let n = r.u16()?;
                values(r, n, tell)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// The answer that has all the settings, without the texts nor the lists of values that are
/// not one number, zeros in their place. For a recording.
pub(super) fn without_names(data: &[u8]) -> Vec<u8> {
    let mut kept = vec![0; data.len()];
    let Some(mut rest) = data.get(8..) else { return kept };
    kept[..8].copy_from_slice(&data[..8]);
    while !rest.is_empty() {
        let from = data.len() - rest.len();
        let mut r = Reader(rest);
        let Ok(_) = described(&mut r) else { break };
        let to = data.len() - r.0.len();
        let kind = u16::from_le_bytes([data[from + 2], data[from + 3]]);
        kept[from..from + 6].copy_from_slice(&data[from..from + 6]);
        if (1..=8).contains(&kind) {
            kept[from..to].copy_from_slice(&data[from..to]);
        } else {
            // Its lengths, without which the next one is not found.
            let _ = lengths(&mut Reader(&data[from + 6..to]), kind, &mut |at, n| {
                let at = to - at;
                kept[at..at + n].copy_from_slice(&data[at..at + n]);
            });
        }
        rest = &data[to..];
    }
    kept
}

/// Where the JPEG begins in the live view's object: its first number says it.
pub(super) fn picture_at(data: &[u8]) -> Option<usize> {
    let at = Reader(data).u32().ok()? as usize;
    let begins = |at: usize| data.get(at..).is_some_and(|d| d.starts_with(&[0xFF, 0xD8, 0xFF]));
    if begins(at) { Some(at) } else { data.windows(3).take(4096).position(|w| w == [0xFF, 0xD8, 0xFF]) }
}

pub struct Sony<B: Bus> {
    ptp: Ptp<B>,
    info: DeviceInfo,
    /// Its settings, as they were read last.
    now: BTreeMap<u16, Described>,
    /// Since the version 300 a setting is written; before, most are moved by steps.
    writes: bool,
    /// The settings changed and what they were, put back at the end.
    before: Before,
    /// The same, of an old one's dials moved by steps.
    moved: Vec<(Dial, u64)>,
    live: bool,
    /// The magnifier's tenths; 0: none.
    zoom: u32,
    /// The pictures read, kept until they are safe: the camera has them no longer.
    held: BTreeMap<u32, Picture>,
    taken: u32,
    since: Instant,
    open: bool,
}

impl<B: Bus> Sony<B> {
    /// Open a session; no setting is changed.
    pub fn open(bus: B) -> Result<Sony<B>> {
        let (ptp, info) = present(bus)?;
        Sony::start(ptp, info)
    }

    /// Whether `info` is of one that takes orders: not as a card reader, nor an RX100 of 2012.
    pub(super) fn is(info: &DeviceInfo) -> bool {
        [CONNECT, GET_OWN, WRITE, CONTROL, GET_ALL].iter().all(|o| info.operations.contains(o))
    }

    /// [`Sony::open`], once the camera has said what it is.
    pub(super) fn start(mut ptp: Ptp<B>, info: DeviceInfo) -> Result<Sony<B>> {
        const WHAT: &str = "being driven from here";
        ptp.start()?;
        let mut c = Sony { ptp, info, now: BTreeMap::new(), writes: false, before: Before::default(), moved: Vec::new(), live: false, zoom: 0, held: BTreeMap::new(), taken: 0, since: Instant::now(), open: true };
        for phase in [1, 2] {
            c.ptp.patiently(WHAT, CONNECT, &[phase, 0, 0], None, SOON)?;
        }
        let mut waited = Duration::ZERO;
        loop {
            let own = c.ptp.patiently(WHAT, GET_OWN, &[NEWEST, 1], None, SOON)?;
            if own.len() > 2 {
                let mut r = Reader(&own);
                c.writes = u32::from(r.u16()?) >= NEWEST;
                let codes = [r.codes()?, r.codes().unwrap_or_default()].concat();
                c.info.properties.extend(codes.into_iter().filter(|p| p & 0x7000 == 0x5000));
                break;
            }
            if waited >= SOON {
                return Err(Error::Refused { what: WHAT, code: 0xA102 });
            }
            c.ptp.bus.sleep(5 * PAUSE);
            waited += 5 * PAUSE;
        }
        c.ptp.patiently(WHAT, CONNECT, &[3, 0, 0], None, SOON)?;
        c.news()?;
        Ok(c)
    }

    /// All its settings read again.
    fn news(&mut self) -> Result<()> {
        let data = match self.ptp.run(GET_ALL, &[], None)? {
            (OK, data) => data,
            (BUSY, _) => return Ok(()),
            (code, _) => return Err(Error::Refused { what: "reading its settings", code }),
        };
        let mut r = Reader(&data);
        // How many there are.
        r.skip(8)?;
        while !r.0.is_empty() {
            // Beyond one that does not read, nothing is known: what was read before stays.
            let Ok((property, d)) = described(&mut r) else { break };
            self.now.insert(property, d);
        }
        Ok(())
    }

    fn number(&self, property: u16) -> Option<u64> {
        self.now.get(&property).filter(|d| d.wide > 0).map(|d| d.now)
    }

    /// The settings read until `done`, `limit` at most; whether it came.
    fn until(&mut self, limit: Duration, done: impl Fn(&Self) -> bool) -> Result<bool> {
        let mut waited = Duration::ZERO;
        loop {
            self.news()?;
            if done(self) {
                return Ok(true);
            }
            if waited >= limit {
                return Ok(false);
            }
            self.ptp.bus.sleep(2 * PAUSE);
            waited += 2 * PAUSE;
        }
    }

    /// The settings obey the computer from now on, if it knows who has them.
    fn priority(&mut self) -> Result<()> {
        match self.number(PRIORITY) {
            Some(v) if v != 1 => self.change("giving its settings to the computer", PRIORITY, 1),
            _ => Ok(()),
        }
    }

    /// Write a setting, and keep what it was to put it back at the end.
    fn change(&mut self, what: &'static str, property: u16, to: u64) -> Result<()> {
        let Some(d) = self.now.get(&property).filter(|d| d.wide > 0) else { return Err(Error::Refused { what, code: 0x200A }) };
        let (was, wide) = (d.now, d.wide);
        if was == to {
            return Ok(());
        }
        if property != PRIORITY {
            self.priority()?;
        }
        let bytes = |v: u64| v.to_le_bytes()[..wide].to_vec();
        let sent = self.ptp.patiently(what, WRITE, &[property.into()], Some(&bytes(to)), SOON);
        self.before.keep_unless_refused(property, bytes(was), &sent);
        sent?;
        // It says so once it is made.
        let made = |c: &Self| c.number(property).is_some_and(|now| now == to || property == self::property(Dial::Shutter) && same(Dial::Shutter, now, to));
        if self.until(SOON, made)? { Ok(()) } else { Err(Error::Refused { what, code: 0xA005 }) }
    }

    /// Refused, the session goes on: its settings tell how it is.
    fn try_change(&mut self, what: &'static str, property: u16, to: u64) -> Result<()> {
        match self.change(what, property, to) {
            Err(Error::Refused { .. }) => Ok(()),
            other => other,
        }
    }

    /// Of an old one: `dial` moved by steps through its values until it is on `to`.
    fn step_to(&mut self, dial: Dial, to: u64) -> Result<()> {
        let refused = Err(Error::Refused { what: dial.what(), code: 0xA005 });
        let all = self.listed(dial);
        let place = |v: u64| all.iter().position(|&a| same(dial, a, v));
        let Some(goal) = place(to) else { return refused };
        let now = |c: &Self| c.number(property(dial));
        let mut one_by_one = false;
        for _ in 0..100 {
            // A value not in its list is before all the others.
            let by = goal as i64 - now(self).and_then(place).map_or(-1, |at| at as i64);
            if by == 0 {
                return Ok(());
            }
            let by = if one_by_one { by.signum() } else { by.clamp(-100, 100) };
            self.ptp.patiently(dial.what(), CONTROL, &[property(dial).into()], Some(&[by as i8 as u8]), SOON)?;
            let was = now(self);
            if !self.until(SOON, |c| now(c) != was)? {
                return refused;
            }
            // Its list may have values it jumps over.
            let passed = now(self).and_then(place).is_some_and(|at| (goal as i64 - at as i64).signum() == -by.signum());
            if passed && one_by_one {
                return refused;
            }
            one_by_one |= passed;
        }
        refused
    }

    /// The focus from here; an AF lens would focus at each release otherwise.
    fn by_hand(&mut self) -> Result<()> {
        self.try_change("focusing by hand", FOCUS_MODE, 1)
    }

    /// The values `dial` can have, as it writes them.
    fn listed(&self, dial: Dial) -> Vec<u64> {
        let Some(d) = self.now.get(&property(dial)) else { return Vec::new() };
        match (d.limits, dial) {
            _ if !d.all.is_empty() => d.all.clone(),
            (Some((least, most)), Dial::Aperture) => APERTURES.into_iter().map(u64::from).filter(|v| (least..=most).contains(v)).collect(),
            (Some((least, most)), Dial::Shutter) => {
                // Its limits are fractions: the shortest and the longest, unless they are any number.
                let time = |v: u64| u32::try_from(v).ok().filter(|&v| v > 0xFFFF).and_then(|v| Dial::Shutter.number(v));
                let (from, to) = (time(least).unwrap_or(0.0), time(most).unwrap_or(f64::MAX));
                // Since the version 300, whole seconds are written in tenths.
                let written = |(n, d): (u32, u32)| if self.writes && d == 1 { (n * 10) << 16 | 10 } else { n << 16 | d };
                TIMES.into_iter().filter(|&(n, d)| (from * 0.99..=to * 1.01).contains(&(f64::from(n) / f64::from(d)))).map(|t| written(t).into()).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The choices of `dial`, and what it writes for them.
    fn values(&self, dial: Dial) -> (Choices, Vec<(u64, u32)>) {
        let Some(d) = self.now.get(&property(dial)) else { return Default::default() };
        let mut all: Vec<(u64, u32)> = Vec::new();
        for v in self.listed(dial) {
            if let Some(k) = known(dial, v).filter(|k| all.iter().all(|a| a.1 != *k)) {
                all.push((v, k));
            }
        }
        // Without contacts, a lens has no aperture to tell.
        let now = known(dial, d.now);
        // An old one says it of some settings only.
        let writable = if self.writes { d.way == 1 && d.enabled == 1 } else { d.way & 0x80 != 0 || d.enabled == 1 };
        let free = writable && !all.is_empty() && (now.is_some() || dial == Dial::Iso);
        (Choices { now: now.unwrap_or(if dial == Dial::Shutter { BULB } else { 0 }), free, all: all.iter().map(|a| a.1).collect() }, all)
    }

    fn press(&mut self, button: u16, down: bool) -> Result<()> {
        let to = if down { 2u16 } else { 1 };
        self.ptp.patiently("releasing the shutter", CONTROL, &[button.into()], Some(&to.to_le_bytes()), SOON).map(drop)
    }

    fn release(&mut self) -> Result<()> {
        let mut pressed = self.press(HALF, true).and_then(|()| self.press(FULLY, true));
        if pressed.is_ok() {
            self.ptp.bus.sleep(5 * PAUSE);
            if self.number(FOCUS_MODE) != Some(1) {
                // Held until it is in focus; then it releases, or not.
                pressed = self.until(Duration::from_secs(1), |c| matches!(c.number(FOCUSED), Some(2 | 3)) || c.ready()).map(drop);
            }
        }
        // Never left pressed.
        let up = self.press(FULLY, false);
        pressed.and(up).and(self.press(HALF, false))
    }

    /// Whether a picture can be read from its memory.
    fn ready(&self) -> bool {
        self.number(IN_MEMORY).is_some_and(|n| n >= READY)
    }

    /// The magnifications it has, tenths, and the whole number that asks for each.
    fn zooms(&self) -> Vec<(u32, u64)> {
        // In the middle, of the 640 x 480 places it counts.
        const MIDDLE: u64 = 320 << 16 | 240;
        self.now.get(&MAGNIFIER).filter(|d| d.wide == 8).map(|d| d.all.iter().map(|v| ((v >> 32) as u32, v >> 32 << 32 | MIDDLE)).filter(|z| z.0 > 10).collect()).unwrap_or_default()
    }

    fn put_back(&mut self) -> Result<()> {
        let mut refused = Ok(());
        go_on(&mut refused, self.live_view(false))?;
        // First, while its mode lets them move.
        for (dial, was) in std::mem::take(&mut self.moved).into_iter().rev() {
            go_on(&mut refused, self.step_to(dial, was))?;
        }
        for (property, was) in self.before.take() {
            let written = self.ptp.patiently("putting its settings back", WRITE, &[property.into()], Some(&was), SOON).map(drop);
            go_on(&mut refused, written)?;
        }
        go_on(&mut refused, self.ptp.ask("ending the session", CLOSE_SESSION, &[], None).map(drop))?;
        refused
    }

    fn end(&mut self) -> Result<()> {
        if std::mem::take(&mut self.open) { self.put_back() } else { Ok(()) }
    }
}

impl<B: Bus> Tethered for Sony<B> {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn can_shoot(&self) -> bool {
        self.now.contains_key(&IN_MEMORY)
    }

    fn abilities(&self) -> Abilities {
        // The buttons are not all in its lists: one it does not have is refused.
        Abilities { live_view: true, magnifier: !self.zooms().is_empty(), focus: self.writes.then_some(Steps::SIZES) }
    }

    fn settings(&mut self) -> Result<Vec<Setting>> {
        self.news()?;
        let mut all = Vec::new();
        // -1, as it writes it: not known.
        if let Some(v) = self.number(BATTERY).filter(|v| *v <= 100) {
            all.push(Setting { name: "battery", value: format!("{v}%") });
        }
        if let Some(v) = self.number(EXPOSURE_MODE) {
            all.push(Setting { name: "mode", value: mode(v as u16) });
        }
        for (dial, name) in [(Dial::Shutter, "shutter"), (Dial::Aperture, "aperture"), (Dial::Iso, "ISO")] {
            if self.number(property(dial)).is_some() {
                let now = self.values(dial).0.now;
                all.push(Setting { name, value: if now == 0 { if dial == Dial::Iso { "automatic" } else { "not told by the lens" }.into() } else { dial.told(now) } });
            }
        }
        if let Some(v) = self.number(property(Dial::Iso)) {
            all.push(Setting { name: AUTO_ISO_NAME, value: if known(Dial::Iso, v).is_none() { "on" } else { "off" }.into() });
        }
        if let Some(v) = self.number(FOCUS_MODE) {
            let value = match v {
                1 => "manual".into(),
                2 => "AF-S".into(),
                0x8004 => "AF-C".into(),
                0x8005 => "AF-A".into(),
                0x8006 => "DMF".into(),
                v => format!("{v:#06x}"),
            };
            all.push(Setting { name: "focus", value });
        }
        if let Some(v) = self.number(DESTINATION) {
            let value = match v {
                COMPUTER => "the computer",
                16 => "the card",
                _ => "the computer and the card",
            };
            all.push(Setting { name: "pictures go to", value: value.into() });
        }
        Ok(all)
    }

    fn to_memory(&mut self) -> Result<()> {
        self.priority()?;
        // An old one has no choice: in PC Remote they go to the computer.
        if self.number(DESTINATION).is_some() { self.change("sending the pictures to the computer", DESTINATION, COMPUTER) } else { Ok(()) }
    }

    fn raw_only(&mut self) -> Result<()> {
        let (property, raw) = QUALITY[usize::from(self.writes)];
        if self.now.get(&property).is_some_and(|d| d.all.contains(&raw)) { self.try_change("asking for raw files", property, raw) } else { Ok(()) }
    }

    fn take_control(&mut self) -> Result<()> {
        const WHAT: &str = "giving its settings to the computer";
        self.priority()?;
        // Refused where the dial alone decides: `settings` tells the mode it is on.
        if self.number(EXPOSURE_MODE).is_some() {
            self.try_change(WHAT, EXPOSURE_MODE, 1)?;
        }
        self.by_hand()?;
        // An automatic ISO would undo the exposure.
        let (iso, all) = self.values(Dial::Iso);
        if iso.now == 0
            && let Some(&(_, v)) = all.iter().min_by_key(|a| a.1.abs_diff(100))
        {
            match self.set(Dial::Iso, v) {
                Err(Error::Refused { .. }) => {}
                other => return other,
            }
        }
        Ok(())
    }

    fn unsure(&self) -> &'static [(u16, &'static str)] {
        &[(EFFECT, "the settings' effect on the live view"), (0xD221, "live view"), (MAGNIFIER, "magnifier"), (0xD235, "focus moved from here"), (PRIORITY, "priority"), (DESTINATION, "pictures go to"), (IN_MEMORY, "pictures in memory"), (FOCUSED, "in focus"), (0xD24C, "the lens' place"), (0xD264, "remote control held back")]
    }

    fn raw(&mut self, property: u16) -> Result<String> {
        self.news()?;
        Ok(match self.now.get(&property) {
            None => "not told".into(),
            Some(d) if d.wide == 0 => "not a number, not shown".into(),
            Some(d) => format!("{} (way {:#x}, enabled {}) of {:?}, limits {:?}", d.now, d.way, d.enabled, d.all, d.limits),
        })
    }

    fn preview_exposure(&mut self) -> Result<bool> {
        if self.number(EFFECT).is_none() {
            return Ok(false);
        }
        self.try_change("the live view as the picture", EFFECT, 1)?;
        Ok(self.number(EFFECT) == Some(1))
    }

    fn choices(&mut self, dial: Dial) -> Result<Choices> {
        Ok(self.values(dial).0)
    }

    fn set(&mut self, dial: Dial, to: u32) -> Result<()> {
        let (c, all) = self.values(dial);
        let Some(&(v, _)) = all.iter().find(|a| a.1 == to) else { return Err(Error::Refused { what: dial.what(), code: 0xA005 }) };
        if c.now == to {
            return Ok(());
        }
        if self.writes {
            return self.change(dial.what(), property(dial), v);
        }
        self.priority()?;
        if let Some(was) = self.number(property(dial)).filter(|_| self.moved.iter().all(|m| m.0 != dial)) {
            self.moved.push((dial, was));
        }
        self.step_to(dial, v)
    }

    fn live_view(&mut self, on: bool) -> Result<()> {
        const WHAT: &str = "live view";
        if on && !self.live {
            // It is always there in PC Remote, after a while.
            self.priority()?;
            self.by_hand()?;
            self.live = true;
            let mut waited = Duration::ZERO;
            while self.seen()?.is_none() {
                if waited >= SOON {
                    self.live = false;
                    return Err(Error::Refused { what: WHAT, code: 0xA102 });
                }
                self.ptp.bus.sleep(5 * PAUSE);
                waited += 5 * PAUSE;
            }
        } else if !on && self.live {
            let whole = self.magnify(None);
            self.live = false;
            return whole;
        }
        Ok(())
    }

    fn seen(&mut self) -> Result<Option<View>> {
        const WHAT: &str = "live view";
        if !self.live {
            return Err(Error::Refused { what: WHAT, code: LIVE_VIEW_OFF });
        }
        let mut data = Vec::new();
        for code in [GET_OBJECT_INFO, GET_OBJECT] {
            data = match self.ptp.run(code, &[LIVE], None)? {
                (OK, data) => data,
                (BUSY | NO_OBJECT | TOO_SOON, _) => return Ok(None),
                (code, _) => return Err(Error::Refused { what: WHAT, code }),
            };
        }
        let Some(at) = picture_at(&data) else { return Ok(None) };
        let jpeg = data.split_off(at);
        Ok(Some(View::of_middle(jpeg, self.zoom)))
    }

    fn magnify(&mut self, wide: Option<u32>) -> Result<()> {
        const WHAT: &str = "magnifying the live view";
        let (zoom, v) = match wide {
            None => (0, 0),
            Some(w) => self.zooms().into_iter().min_by_key(|z| (View::WIDE * 10 / z.0).abs_diff(w)).ok_or(Error::Refused { what: WHAT, code: 0x2005 })?,
        };
        if zoom != self.zoom {
            self.ptp.patiently(WHAT, WRITE, &[MAGNIFIER.into()], Some(&v.to_le_bytes()), SOON)?;
            self.zoom = zoom;
        }
        Ok(())
    }

    /// The end of its travel is not told.
    fn move_focus(&mut self, steps: i32) -> Result<bool> {
        const WHAT: &str = "moving the focus";
        /// Its sizes go from 1 to 7.
        const CODES: [i16; 3] = [1, 4, 7];
        if !self.live {
            return Err(Error::Refused { what: WHAT, code: LIVE_VIEW_OFF });
        }
        for size in Steps::sizes(steps) {
            let by = CODES[size] * steps.signum() as i16;
            self.ptp.patiently(WHAT, CONTROL, &[MOVE_FOCUS.into()], Some(&by.to_le_bytes()), SOON)?;
            self.ptp.bus.sleep(PAUSE);
        }
        Ok(true)
    }

    /// Not asked: it would take the focus back from the computer.
    fn autofocus(&mut self) -> Result<()> {
        Err(Error::Refused { what: "focusing", code: 0xA002 })
    }

    fn shoot(&mut self) -> Result<()> {
        self.to_memory()?;
        self.by_hand()?;
        self.ptp.bus.sleep(WAKES.saturating_sub(self.since.elapsed()));
        // One of its button before is not this one's: taken out first, and told later.
        self.take_out()?;
        self.release()?;
        let time = Dial::Shutter.number(self.values(Dial::Shutter).0.now).unwrap_or(0.0);
        // A long exposure may be followed by a dark one as long.
        self.until(COMES + Duration::from_secs_f64(2.0 * time), Self::ready).map(drop)
    }

    fn arrived(&mut self) -> Result<Vec<u32>> {
        self.news()?;
        self.take_out()?;
        let new = self.held.keys().copied().filter(|n| *n > self.taken).collect::<Vec<_>>();
        self.taken = new.last().copied().unwrap_or(self.taken);
        Ok(new)
    }

    fn fetch(&mut self, number: u32) -> Result<Picture> {
        let p = self.held.get(&number).ok_or(Error::Refused { what: "sending the picture", code: NO_OBJECT })?;
        Ok(Picture { info: p.info.clone(), data: p.data.clone() })
    }

    /// Gone from the camera already; here too, now.
    fn saved(&mut self, number: u32) -> Result<bool> {
        Ok(self.held.remove(&number).is_some())
    }

    fn close(&mut self) -> Result<()> {
        self.end()
    }
}

impl<B: Bus> Sony<B> {
    /// The pictures of its memory read, which frees them there.
    fn take_out(&mut self) -> Result<()> {
        /// More than a release gives.
        const MOST: usize = 20;
        for _ in 0..MOST {
            if !self.ready() {
                break;
            }
            let mut info = ObjectInfo::parse(&self.ptp.patiently("describing the picture", GET_OBJECT_INFO, &[PICTURE], None, SOON)?)?;
            let data = self.ptp.patiently("sending the picture", GET_OBJECT, &[PICTURE], None, SOON)?;
            // Gone from the camera: kept whatever it announced, all that it sent having come.
            info.size = data.len() as u32;
            let number = self.held.last_key_value().map_or(0, |l| *l.0).max(self.taken) + 1;
            self.held.insert(number, Picture { info, data });
            self.news()?;
        }
        Ok(())
    }
}

impl<B: Bus> Drop for Sony<B> {
    fn drop(&mut self) {
        let _ = self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::super::simulator::{SonyCamera, ARW};
    use super::*;

    fn told(c: &mut Sony<SonyCamera>) -> Vec<String> {
        c.settings().unwrap().into_iter().map(|s| format!("{} {}", s.name, s.value)).collect()
    }

    fn old() -> SonyCamera {
        SonyCamera::with(|c| c.version = 200)
    }

    #[test]
    fn what_a_camera_says_of_itself() {
        let mut c = Sony::open(SonyCamera::default()).unwrap();
        assert_eq!((c.info().maker.as_str(), c.info().model.as_str()), ("Sony Corporation", "ILCE-7M4"));
        assert!(c.can_shoot());
        assert_eq!(c.abilities(), Abilities { live_view: true, magnifier: true, focus: Some(Steps::SIZES) });
        assert_eq!(told(&mut c), ["battery 80%", "mode A", "shutter 1/60 s", "aperture f/5.6", "ISO automatic", "automatic ISO on", "focus AF-S", "pictures go to the card"]);
        assert!(c.ptp.bus.written.is_empty(), "nothing was changed to know it");
        assert!(c.raw(EFFECT).unwrap().starts_with("2 (way 0x1, enabled 1) of [1, 2]"));
        assert_eq!((c.raw(0xD402).unwrap(), c.raw(0xD999).unwrap()), ("not a number, not shown".into(), "not told".into()));
        c.close().unwrap();
        assert!(!c.ptp.bus.session);
    }

    #[test]
    fn pictures_are_kept_here_until_they_are_safe() {
        let mut c = Sony::open(SonyCamera::default()).unwrap();
        c.to_memory().unwrap();
        // By its button first: it is not taken for the one asked.
        c.ptp.bus.press();
        c.shoot().unwrap();
        let all = c.arrived().unwrap();
        assert_eq!(all, [1, 2, 3, 4], "raw files and JPEGs");
        assert!(c.arrived().unwrap().is_empty() && c.ptp.bus.pictures.is_empty());
        let p = c.fetch(1).unwrap();
        assert_eq!((p.info.name.as_str(), p.data.len()), ("DSC00001.ARW", ARW));
        // Its file failed: asked again.
        assert_eq!(c.fetch(1).unwrap().data, p.data);
        assert!(c.saved(1).unwrap() && !c.saved(1).unwrap());
        assert!(matches!(c.fetch(1), Err(Error::Refused { code: NO_OBJECT, .. })));
        c.raw_only().unwrap();
        c.shoot().unwrap();
        assert_eq!(c.arrived().unwrap(), [5]);
        c.close().unwrap();
        assert_eq!(c.ptp.bus.settings, SonyCamera::default().settings, "all put back");
    }

    #[test]
    fn the_exposure_is_set_from_here_then_put_back() {
        let mut c = Sony::open(SonyCamera::default()).unwrap();
        assert!(!c.choices(Dial::Shutter).unwrap().free, "the camera chooses the time");
        c.take_control().unwrap();
        let speeds = c.choices(Dial::Shutter).unwrap();
        assert!(speeds.free);
        assert_eq!([speeds.all[0], *speeds.all.last().unwrap()].map(|v| Dial::Shutter.told(v)), ["30 s", "1/8000 s"]);
        // The lens' apertures alone.
        let f = c.choices(Dial::Aperture).unwrap().all;
        assert_eq!((f[0], f[f.len() - 1]), (280, 2200));
        c.set(Dial::Shutter, 2 << 16 | 1).unwrap();
        c.set(Dial::Aperture, 800).unwrap();
        assert_eq!(c.choices(Dial::Shutter).unwrap().now, 2 << 16 | 1, "one of its choices");
        assert_eq!(told(&mut c)[1..7], ["mode M", "shutter 2 s", "aperture f/8", "ISO 100", "automatic ISO off", "focus manual"]);
        assert!(matches!(c.set(Dial::Iso, 123), Err(Error::Refused { code: 0xA005, .. })));
        assert!(c.preview_exposure().unwrap());
        c.close().unwrap();
        assert_eq!(c.ptp.bus.settings, SonyCamera::default().settings);
    }

    #[test]
    fn a_change_without_an_answer_is_put_back() {
        let mut c = Sony::open(SonyCamera::with(|c| c.silent = Some(0xD222))).unwrap();
        assert!(matches!(c.to_memory(), Err(Error::Timeout)));
        assert_eq!(c.ptp.bus.settings[&0xD222], 1, "made all the same");
        c.close().unwrap();
        assert_eq!(c.ptp.bus.settings, SonyCamera::default().settings);
    }

    /// Reading has freed it in the camera: whatever size it told, it is not thrown away.
    #[test]
    fn a_picture_of_another_size_than_told_is_kept() {
        let mut c = Sony::open(SonyCamera::with(|c| c.told = 7)).unwrap();
        c.shoot().unwrap();
        let all = c.arrived().unwrap();
        let p = c.fetch(all[0]).unwrap();
        assert_eq!((p.data.len(), p.info.size as usize), (ARW, ARW));
    }

    #[test]
    fn a_live_view_that_never_comes_leaves_the_rest() {
        let mut c = Sony::open(SonyCamera::with(|c| c.asleep = u32::MAX)).unwrap();
        assert!(matches!(c.live_view(true), Err(Error::Refused { code: 0xA102, .. })));
        c.shoot().unwrap();
        assert_eq!(c.arrived().unwrap().len(), 2);
        c.close().unwrap();
        assert_eq!(c.ptp.bus.settings, SonyCamera::default().settings);
    }

    #[test]
    fn a_mode_refused_is_told() {
        let mut c = Sony::open(SonyCamera::with(|c| c.dial_decides = true)).unwrap();
        c.take_control().unwrap();
        assert_eq!(told(&mut c)[1], "mode A");
    }

    /// Before the version 300: settings moved by steps, no choice of where the pictures go.
    #[test]
    fn an_old_one() {
        let mut c = Sony::open(old()).unwrap();
        assert!(c.can_shoot());
        assert_eq!(c.abilities(), Abilities { live_view: true, magnifier: false, focus: None });
        c.take_control().unwrap();
        for (dial, to) in [(Dial::Shutter, 1 << 16 | 250), (Dial::Shutter, 2 << 16 | 1), (Dial::Aperture, 800), (Dial::Iso, 400), (Dial::Iso, 100)] {
            c.set(dial, to).unwrap();
            assert_eq!(c.choices(dial).unwrap().now, to);
        }
        c.raw_only().unwrap();
        c.shoot().unwrap();
        assert_eq!(c.arrived().unwrap().len(), 1);
        // A value of its list that it does not have: told, not searched without end.
        assert!(matches!(c.set(Dial::Iso, 125), Err(Error::Refused { code: 0xA005, .. })));
        c.close().unwrap();
        assert_eq!(c.ptp.bus.settings, SonyCamera::default().settings, "its automatic ISO too");
    }

    #[test]
    fn the_focus_moves_in_live_view() {
        let mut c = Sony::open(SonyCamera::default()).unwrap();
        assert!(matches!(c.seen(), Err(Error::Refused { code: LIVE_VIEW_OFF, .. })) && matches!(c.move_focus(1), Err(Error::Refused { code: LIVE_VIEW_OFF, .. })));
        c.live_view(true).unwrap();
        let v = c.seen().unwrap().unwrap();
        assert!(v.jpeg.starts_with(&[0xFF, 0xD8, 0xFF]));
        assert_eq!((v.whole, v.shown), ((6000, 4000), (6000, 4000)));
        c.magnify(Some(640)).unwrap();
        assert_eq!(c.seen().unwrap().unwrap().shown, (750, 500));
        assert!(c.move_focus(213).unwrap() && c.move_focus(-21).unwrap() && c.move_focus(0).unwrap());
        assert_eq!(c.ptp.bus.focus, 500 + 213 - 21);
        assert!(c.autofocus().is_err());
        c.close().unwrap();
        assert_eq!(c.ptp.bus.zoom, 0);
    }

    #[test]
    fn one_that_takes_no_order_is_told_to_change_its_mode() {
        let e = super::super::open(SonyCamera::with(|c| c.bare = true)).err().unwrap();
        assert!(matches!(&e, Error::NotRemote(m) if m == "Sony Corporation ILCE-7M4"));
        assert!(e.to_string().contains("PC Remote"));
    }

    #[test]
    fn a_picture_that_does_not_come_ends_the_wait() {
        let mut c = Sony::open(SonyCamera::with(|c| c.blurred = true)).unwrap();
        // Its focus cannot be taken over, and fails.
        c.shoot().unwrap();
        assert!(c.arrived().unwrap().is_empty());
        assert!(c.ptp.bus.pressed.is_empty());
    }

    #[test]
    fn modes_in_words() {
        let of = |property: u32, v: u64, name: &str| {
            let mut c = Sony::open(SonyCamera::with(|c| _ = c.settings.insert(property, v))).unwrap();
            c.settings().unwrap().into_iter().find(|s| s.name == name).unwrap().value
        };
        assert_eq!([1, 2, 0x8004, 0x8005, 0x8006, 9].map(|v| of(FOCUS_MODE.into(), v, "focus")), ["manual", "AF-S", "AF-C", "AF-A", "DMF", "0x0009"]);
        assert_eq!([1, 16, 17].map(|v| of(DESTINATION.into(), v, "pictures go to")), ["the computer", "the card", "the computer and the card"]);
    }

    /// Not ready yet, then ready; never ready; settings it refuses to tell.
    #[test]
    fn one_that_wakes_up() {
        let mut c = Sony::open(SonyCamera::with(|c| c.unready = 2)).unwrap();
        assert!(c.can_shoot() && c.writes);
        let e = Sony::open(SonyCamera::with(|c| c.unready = u32::MAX)).err();
        assert!(matches!(e, Some(Error::Refused { code: 0xA102, .. })));
        c.live_view(true).unwrap();
        c.ptp.bus.refuse = Some((GET_ALL, BUSY));
        assert!(c.arrived().unwrap().is_empty(), "busy: asked again later");
        c.ptp.bus.refuse = Some((GET_ALL, 0x2002));
        assert!(matches!(c.arrived(), Err(Error::Refused { what: "reading its settings", code: 0x2002 })));
        c.ptp.bus.refuse = Some((GET_OBJECT, 0x2002));
        assert!(matches!(c.seen(), Err(Error::Refused { what: "live view", code: 0x2002 })));
    }

    #[test]
    fn what_is_so_already_is_not_written() {
        let mut c = Sony::open(SonyCamera::with(|c| _ = c.settings.remove(&EFFECT.into()))).unwrap();
        c.set(Dial::Aperture, 560).unwrap();
        assert!(!c.preview_exposure().unwrap(), "it has no such setting");
        assert!(c.ptp.bus.written.is_empty());
    }

    #[test]
    fn damaged_answers_are_errors() {
        for cut in (0..3000).step_by(7) {
            let _ = Sony::open(SonyCamera::with(|c| c.wire.cut = Some(cut))).and_then(|mut c| {
                c.shoot()?;
                c.arrived()?.into_iter().try_for_each(|n| c.fetch(n).map(drop))
            });
        }
        for kind in [0u16, 0x4006, 9, 0xFFFF, 6] {
            let bytes = [&[1, 0xD2][..], &kind.to_le_bytes(), &[1, 1], &[0xFF; 30]].concat();
            let _ = described(&mut Reader(&bytes));
            assert_eq!(without_names(&bytes).len(), bytes.len());
        }
        assert!(picture_at(&[0xFF; 9]).is_none() && picture_at(&[1]).is_none());
    }

    #[test]
    fn its_texts_are_left_out() {
        let all = SonyCamera::default().all();
        let kept = without_names(&all);
        let name: Vec<u8> = SonyCamera::OWNER.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(all.windows(name.len()).any(|w| w == name) && !kept.windows(6).any(|w| w == &name[..6]));
        // What follows it is there.
        let read = |data: &[u8]| {
            let mut r = Reader(&data[8..]);
            std::iter::from_fn(|| described(&mut r).ok()).collect::<Vec<_>>()
        };
        assert_eq!(read(&all), read(&kept));
        // One with choices, twice as the newest have them, then a number.
        let word = |t: &str| [&[t.len() as u8][..], &t.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>()].concat();
        let list = [&[2, 0][..], &word("Camille"), &word("Dominique")].concat();
        let all = [&[0; 8][..], &[2, 0xD4, 0xFF, 0xFF, 1, 1], &word(""), &word("Camille"), &[2], &list, &list, &[4, 0xD4, 2, 0, 0, 1, 0, 9, 0]].concat();
        let kept = without_names(&all);
        assert!(!kept.contains(&b'C') && !kept.contains(&b'D'));
        assert_eq!((read(&all), read(&kept).len()), (read(&kept), 2));
    }
}
