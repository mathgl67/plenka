// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A Canon EOS (`docs/canon-eos.md`; never tried on a camera yet): remote mode, its settings
//! told by its events and written by one operation, its pictures sent to the computer without
//! a card. It keeps a picture until it is told that it is safe here ([`Tethered::saved`]);
//! what is on the card is never touched.
//!
//! The numbers, the layouts and the order of the operations are libgphoto2's (LGPL-2.1-or-later,
//! `camlibs/ptp2`, by Marcus Meissner and others).

use super::*;
use std::collections::BTreeMap;
use std::time::Instant;

/// The standard's: a part of a picture.
const GET_PART: u16 = 0x101B;
/// The release of the old ones, which focuses first.
const RELEASE: u16 = 0x910F;
pub(super) const WRITE: u16 = 0x9110;
const REMOTE_MODE: u16 = 0x9114;
const EVENT_MODE: u16 = 0x9115;
pub(super) const GET_EVENTS: u16 = 0x9116;
const TRANSFERRED: u16 = 0x9117;
/// The room left on the computer.
const ROOM: u16 = 0x911A;
const KEEP_ON: u16 = 0x911D;
/// The button pressed and let go: 1 half, 2 fully.
const PRESS: u16 = 0x9128;
const LET_GO: u16 = 0x9129;
pub(super) const GET_LIVE_VIEW: u16 = 0x9153;
const AUTOFOCUS: u16 = 0x9154;
const MOVE_FOCUS: u16 = 0x9155;
const ZOOM: u16 = 0x9158;
const END_AUTOFOCUS: u16 = 0x9160;

const OWN_MODE: u16 = 0xD105;
const FOCUS_MODE: u16 = 0xD108;
const OWNER: u16 = 0xD115;
const SHOTS_LEFT: u16 = 0xD11B;
/// Where the pictures go: [`COMPUTER`], or a card.
const DESTINATION: u16 = 0xD11C;
const COMPUTER: u32 = 4;
const QUALITY: u16 = 0xD120;
const NICKNAME: u16 = 0xD125;
const SERIAL: u16 = 0xD1AF;
/// Where the live view goes, a bit each: 1 its screen, [`TO_COMPUTER`].
const VIEW_TO: u16 = 0xD1B0;
const TO_COMPUTER: u32 = 2;
/// Whether it has a live view: 0 no, 1 yes.
const VIEW_ON: u16 = 0xD1B1;
/// The live view as bright as the picture, if it is what its name says ("ExposureSimMode").
const SIMULATION: u16 = 0xD1B7;
const ARTIST: u16 = 0xD1D0;
const COPYRIGHT: u16 = 0xD1D1;
const BATTERY: u16 = 0x5001;

/// The events: a setting's value, those it can have, a picture to take (older, then newer ones).
const CHANGED: u32 = 0xC189;
const CAN_BE: u32 = 0xC18A;
const TAKE: [u32; 2] = [0xC186, 0xC1A9];
const TAKE_LONG_NAME: u32 = 0xC1B8;

/// Its modes, and its focus' by hand.
const MANUAL_MODE: u32 = 3;
const FOCUS_BY_HAND: u32 = 3;

const NOT_READY: u16 = 0xA102;
const LIVE_VIEW_OFF: u16 = 0xA00B;

/// The longest a setting takes.
const SOON: Duration = Duration::from_secs(5);
/// The longest a picture takes to be there, beyond its exposure.
const COMES: Duration = Duration::from_secs(15);

/// Those that no longer answer once their session is closed: it is left open, and taken up.
const LEFT_OPEN: [&str; 8] = ["Canon EOS 5D Mark IV", "Canon EOS 80D", "Canon EOS 5DS", "Canon EOS 5DS R", "Canon EOS R", "Canon EOS 2000D", "Canon EOS 1500D", "Canon EOS RP"];

const BULB: u32 = 0xFFFF_0000;

/// Its codes, eight for a stop, and what they stand for.
const APERTURES: [(u32, u32); 52] = [
    (0x08, 100), (0x0B, 110), (0x0C, 120), (0x0D, 120), (0x10, 140), (0x13, 160), (0x14, 180), (0x15, 180), (0x18, 200), (0x1B, 220), (0x1C, 250), (0x1D, 250),
    (0x20, 280), (0x23, 320), (0x24, 350), (0x25, 350), (0x28, 400), (0x2B, 450), (0x2C, 450), (0x2D, 500), (0x30, 560), (0x33, 630), (0x34, 670), (0x35, 710),
    (0x38, 800), (0x3B, 900), (0x3C, 950), (0x3D, 1000), (0x40, 1100), (0x43, 1300), (0x44, 1300), (0x45, 1400), (0x48, 1600), (0x4B, 1800), (0x4C, 1900), (0x4D, 2000),
    (0x50, 2200), (0x53, 2500), (0x54, 2700), (0x55, 2900), (0x58, 3200), (0x5B, 3600), (0x5C, 3800), (0x5D, 4000), (0x60, 4500), (0x63, 5100), (0x64, 5400), (0x65, 5700),
    (0x68, 6400), (0x6B, 7200), (0x6D, 8100), (0x70, 9100),
];
const TIMES: [(u32, (u32, u32)); 72] = [
    (0x10, (30, 1)), (0x13, (25, 1)), (0x14, (20, 1)), (0x15, (20, 1)), (0x18, (15, 1)), (0x1B, (13, 1)), (0x1C, (10, 1)), (0x1D, (10, 1)), (0x20, (8, 1)),
    (0x23, (6, 1)), (0x24, (6, 1)), (0x25, (5, 1)), (0x28, (4, 1)), (0x2B, (16, 5)), (0x2C, (3, 1)), (0x2D, (5, 2)), (0x30, (2, 1)), (0x33, (8, 5)),
    (0x34, (3, 2)), (0x35, (13, 10)), (0x38, (1, 1)), (0x3B, (4, 5)), (0x3C, (7, 10)), (0x3D, (3, 5)), (0x40, (1, 2)), (0x43, (2, 5)), (0x44, (3, 10)),
    (0x45, (3, 10)), (0x48, (1, 4)), (0x4B, (1, 5)), (0x4C, (1, 6)), (0x4D, (1, 6)), (0x50, (1, 8)), (0x53, (1, 10)), (0x54, (1, 10)), (0x55, (1, 13)),
    (0x58, (1, 15)), (0x5B, (1, 20)), (0x5C, (1, 20)), (0x5D, (1, 25)), (0x60, (1, 30)), (0x63, (1, 40)), (0x64, (1, 45)), (0x65, (1, 50)), (0x68, (1, 60)),
    (0x6B, (1, 80)), (0x6C, (1, 90)), (0x6D, (1, 100)), (0x70, (1, 125)), (0x73, (1, 160)), (0x74, (1, 180)), (0x75, (1, 200)), (0x78, (1, 250)), (0x7B, (1, 320)),
    (0x7C, (1, 350)), (0x7D, (1, 400)), (0x80, (1, 500)), (0x83, (1, 640)), (0x84, (1, 750)), (0x85, (1, 800)), (0x88, (1, 1000)), (0x8B, (1, 1250)), (0x8C, (1, 1500)),
    (0x8D, (1, 1600)), (0x90, (1, 2000)), (0x93, (1, 2500)), (0x94, (1, 3000)), (0x95, (1, 3200)), (0x98, (1, 4000)), (0x9D, (1, 6400)), (0xA0, (1, 8000)), (0xA8, (1, 16000)),
];
/// The ISO 100, and the thirds of a stop above a whole one.
const ISO_100: u32 = 0x48;
const ISOS: [(u32, [u32; 3]); 14] = [
    (0x38, [25, 0, 0]), (0x40, [50, 64, 80]), (0x48, [100, 125, 160]), (0x50, [200, 250, 320]), (0x58, [400, 500, 640]), (0x60, [800, 1000, 1250]), (0x68, [1600, 2000, 2500]),
    (0x70, [3200, 4000, 5000]), (0x78, [6400, 8000, 10000]), (0x80, [12800, 16000, 20000]), (0x88, [25600, 32000, 40000]), (0x90, [51200, 64000, 80000]), (0x98, [102_400, 0, 0]), (0xA0, [204_800, 0, 0]),
];

/// What the code `v` of `dial` stands for; none: automatic, bulb, or not known.
fn known(dial: Dial, v: u32) -> Option<u32> {
    match dial {
        Dial::Aperture => APERTURES.iter().find(|a| a.0 == v).map(|a| a.1),
        Dial::Shutter => TIMES.iter().find(|t| t.0 == v).map(|&(_, (n, d))| n << 16 | d),
        Dial::Iso => ISOS.iter().find(|i| i.0 == v & !7).and_then(|i| Some(i.1[[0, 3, 5].iter().position(|&t| t == v & 7)?])).filter(|&i| i > 0),
    }
}

fn property(dial: Dial) -> u16 {
    match dial {
        Dial::Aperture => 0xD101,
        Dial::Shutter => 0xD102,
        Dial::Iso => 0xD103,
    }
}

pub struct CanonEos<B: Bus> {
    ptp: Ptp<B>,
    info: DeviceInfo,
    /// Its settings and those they can have, as its events told them last.
    now: BTreeMap<u16, Vec<u8>>,
    can_be: BTreeMap<u16, Vec<u32>>,
    /// The kinds of files it can give, as it writes them.
    files: Vec<Vec<u8>>,
    /// The settings changed and what they were, put back at the end.
    before: Before,
    /// Where the live view went before it came here.
    live: Option<u32>,
    zoom: u32,
    /// The pictures it holds for the computer, and those not told yet.
    held: BTreeMap<u32, ObjectInfo>,
    new: Vec<u32>,
    /// When it was last kept from turning itself off.
    kept_on: Instant,
    open: bool,
}

impl<B: Bus> CanonEos<B> {
    /// Open a session; no setting is changed.
    pub fn open(bus: B) -> Result<CanonEos<B>> {
        let (ptp, info) = present(bus)?;
        CanonEos::start(ptp, info)
    }

    /// Whether `info` is of one driven here: the EOS M and the PowerShot have other ways.
    pub(super) fn is(info: &DeviceInfo) -> bool {
        let model = info.model.to_uppercase();
        let eos = model.split_once("EOS ").is_some_and(|(_, m)| !m.starts_with('M'));
        eos && [REMOTE_MODE, EVENT_MODE, GET_EVENTS, WRITE].iter().all(|o| info.operations.contains(o))
    }

    /// [`CanonEos::open`], once the camera has said what it is.
    pub(super) fn start(mut ptp: Ptp<B>, info: DeviceInfo) -> Result<CanonEos<B>> {
        const WHAT: &str = "being driven from here";
        ptp.start()?;
        let mut c = CanonEos {
            ptp, info, now: BTreeMap::new(), can_be: BTreeMap::new(), files: Vec::new(), before: Before::default(), live: None, zoom: 1,
            held: BTreeMap::new(), new: Vec::new(), kept_on: Instant::now(), open: true,
        };
        c.ptp.patiently(WHAT, REMOTE_MODE, &[1], None, SOON)?;
        c.ptp.patiently(WHAT, EVENT_MODE, &[1], None, SOON)?;
        // Asked too soon, it may tell nothing yet; an old one has no live view to tell.
        for _ in 0..20 {
            c.news()?;
            if c.now.contains_key(&VIEW_TO) {
                break;
            }
            c.ptp.bus.sleep(PAUSE);
        }
        let told: Vec<u16> = c.now.keys().copied().filter(|p| !c.info.properties.contains(p)).collect();
        c.info.properties.extend(told);
        Ok(c)
    }

    fn has(&self, operation: u16) -> bool {
        self.info.operations.contains(&operation)
    }

    /// The number `property` was last said to be.
    fn number(&self, property: u16) -> Option<u32> {
        self.now.get(&property).and_then(|v| Reader(v).u32().ok())
    }

    /// What happened since the last time: settings changed, pictures to take.
    fn news(&mut self) -> Result<()> {
        let data = match self.ptp.run(GET_EVENTS, &[], None)? {
            (OK, data) => data,
            (BUSY, _) => return Ok(()),
            (code, _) => return Err(Error::Refused { what: "asking what is new", code }),
        };
        for (kind, body) in records(&data) {
            // One that is cut short says nothing.
            let _ = self.event(kind, body);
        }
        Ok(())
    }

    fn event(&mut self, kind: u32, body: &[u8]) -> Result<()> {
        let mut r = Reader(body);
        match kind {
            CHANGED => {
                let of = r.u32()?;
                if let Ok(of) = u16::try_from(of) {
                    self.now.insert(of, r.0.to_vec());
                }
            }
            CAN_BE => {
                let (of, form, n) = (r.u32()?, r.u32()?, r.u32()?);
                let Ok(of) = u16::try_from(of) else { return Ok(()) };
                // Another form holds no list.
                if form != 3 {
                    return Ok(());
                }
                if of == QUALITY {
                    self.files = (0..n).map(|_| file_kind(&mut r)).collect::<Result<_>>()?;
                } else {
                    let all = (0..n).map(|_| r.u32()).collect::<Result<_>>()?;
                    self.can_be.insert(of, all);
                }
            }
            _ if TAKE.contains(&kind) || kind == TAKE_LONG_NAME => {
                let (number, format) = (r.u32()?, r.u32()? as u16);
                r.skip(4)?;
                let size = r.u32()?;
                r.skip(4)?;
                let name: String = r.0.iter().take_while(|&&b| b != 0).map(|&b| char::from(b)).collect();
                let good = TAKE.contains(&kind) && name.contains('.') && name.chars().all(|c| c.is_ascii_graphic());
                let name = if good { name } else { format!("capture.{}", extension(format)) };
                if self.held.insert(number, ObjectInfo { size, name, taken: String::new() }).is_none() {
                    self.new.push(number);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Write a setting as its bytes are.
    fn send(&mut self, what: &'static str, property: u16, to: &[u8]) -> Result<()> {
        let data = [&(to.len() as u32 + 8).to_le_bytes()[..], &u32::from(property).to_le_bytes(), to].concat();
        self.ptp.patiently(what, WRITE, &[], Some(&data), SOON)?;
        // Its events say if it is otherwise.
        self.now.insert(property, to.to_vec());
        Ok(())
    }

    fn write(&mut self, what: &'static str, property: u16, to: &[u8]) -> Result<()> {
        self.send(what, property, to)?;
        self.news()
    }

    /// [`CanonEos::change`]; refused, the session goes on: its settings tell how it is.
    fn try_change(&mut self, what: &'static str, property: u16, to: &[u8]) -> Result<()> {
        match self.change(what, property, to) {
            Err(Error::Refused { .. }) => Ok(()),
            other => other,
        }
    }

    /// Write a setting, and keep what it was to put it back at the end.
    fn change(&mut self, what: &'static str, property: u16, to: &[u8]) -> Result<()> {
        let Some(was) = self.now.get(&property).cloned() else { return Err(Error::Refused { what, code: 0x200A }) };
        if was == to {
            return Ok(());
        }
        let sent = self.send(what, property, to);
        self.before.keep_unless_refused(property, was, &sent);
        sent?;
        self.news()
    }

    /// The choices of `dial`, and the codes it writes for them.
    fn values(&self, dial: Dial) -> (Choices, Vec<(u32, u32)>) {
        let of = property(dial);
        let mut all: Vec<(u32, u32)> = Vec::new();
        for &v in self.can_be.get(&of).into_iter().flatten() {
            if let Some(k) = known(dial, v).filter(|k| all.iter().all(|a| a.1 != *k)) {
                all.push((v, k));
            }
        }
        let now = self.number(of).and_then(|v| known(dial, v)).unwrap_or(if dial == Dial::Shutter { BULB } else { 0 });
        // No choice is its way to say that the mode decides.
        (Choices { now, free: !all.is_empty(), all: all.iter().map(|a| a.1).collect() }, all)
    }

    fn release(&mut self) -> Result<()> {
        const WHAT: &str = "releasing the shutter";
        /// Without focusing: the film was.
        const AS_IT_IS: u32 = 1;
        const HALF: u32 = 1;
        const FULLY: u32 = 2;
        if !self.has(PRESS) {
            if self.number(FOCUS_MODE) != Some(FOCUS_BY_HAND) {
                return Err(Error::Refused { what: WHAT, code: WOULD_FOCUS });
            }
            self.ptp.patiently(WHAT, RELEASE, &[], None, SOON)?;
            return match Reader(&self.ptp.replied).u32() {
                Ok(0) | Err(_) => Ok(()),
                Ok(1) => Err(Error::Refused { what: WHAT, code: 0xA002 }),
                Ok(7) => Err(Error::Refused { what: WHAT, code: 0x200C }),
                Ok(8) => Err(Error::Refused { what: WHAT, code: 0x200E }),
                Ok(_) => Err(Error::Refused { what: WHAT, code: 0xA004 }),
            };
        }
        self.ptp.patiently(WHAT, PRESS, &[HALF, AS_IT_IS], None, SOON)?;
        self.ptp.bus.sleep(5 * PAUSE);
        let pressed = self.news().and_then(|()| self.ptp.patiently(WHAT, PRESS, &[FULLY, AS_IT_IS], None, SOON));
        // Never left pressed.
        let up = if pressed.is_ok() { self.ptp.patiently(WHAT, LET_GO, &[FULLY], None, SOON).map(drop) } else { Ok(()) };
        let half = self.ptp.patiently(WHAT, LET_GO, &[HALF], None, SOON).map(drop);
        pressed.map(drop).and(up).and(half)
    }

    /// The live view here or not, the camera's screen left as it was.
    fn view_to(&mut self, to: u32) -> Result<()> {
        self.write("live view", VIEW_TO, &to.to_le_bytes())
    }

    /// All put back; what it refuses is told at the end, a silence stops there.
    fn put_back(&mut self) -> Result<()> {
        let mut refused = Ok(());
        go_on(&mut refused, self.live_view(false))?;
        for (property, was) in self.before.take() {
            go_on(&mut refused, self.write("putting its settings back", property, &was))?;
        }
        // Off, then on: its screen comes back.
        for (operation, mode) in [(REMOTE_MODE, 0), (REMOTE_MODE, 1), (EVENT_MODE, 0)] {
            go_on(&mut refused, self.ptp.patiently("giving its settings back", operation, &[mode], None, SOON).map(drop))?;
        }
        if !LEFT_OPEN.contains(&self.info.model.as_str()) {
            go_on(&mut refused, self.ptp.ask("ending the session", CLOSE_SESSION, &[], None).map(drop))?;
        }
        refused
    }

    fn end(&mut self) -> Result<()> {
        if std::mem::take(&mut self.open) { self.put_back() } else { Ok(()) }
    }
}

/// The records of an answer: each has its length, itself included, its kind, and what it holds.
/// It ends with one of no kind, or what makes no sense.
fn records(data: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    let mut rest = data;
    std::iter::from_fn(move || {
        let mut r = Reader(rest);
        let (len, kind) = (r.u32().ok()? as usize, r.u32().ok()?);
        let body = rest.get(8..len).filter(|_| kind != 0)?;
        rest = &rest[len..];
        Some((kind, body))
    })
}

/// The next kind of files of a list, as its bytes are: how many files for a picture, then the
/// length, the type, the size and the compression of each.
fn file_kind(r: &mut Reader) -> Result<Vec<u8>> {
    let whole = r.0;
    for _ in 0..r.u32()? {
        let len = r.u32()? as usize;
        r.skip(len.checked_sub(4).ok_or_else(|| Error::Protocol("a kind of files of no length".into()))?)?;
    }
    Ok(whole[..whole.len() - r.0.len()].to_vec())
}

/// The raw file of the kind `of`: its size and its compression; none: no raw file, or more.
fn raw_alone(of: &[u8]) -> Option<(u32, u32)> {
    raw_in(of).filter(|_| of.len() == 20)
}

/// The same, with others beside it or not.
fn raw_in(of: &[u8]) -> Option<(u32, u32)> {
    const RAW: u32 = 6;
    let n: Vec<u32> = of.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
    n.get(1..)?.chunks(4).find_map(|f| matches!(f, [16, RAW, ..]).then(|| Some((*f.get(2)?, *f.get(3)?)))?)
}

fn extension(format: u16) -> &'static str {
    match format {
        0x3801 => "JPG",
        0xB101 | 0xB103 => "CR2",
        0xB108 => "CR3",
        0xB10B => "HIF",
        _ => "bin",
    }
}

/// The events `data` without what may name someone: a text is zeros, whatever is not known to
/// be a number too. For a recording.
pub(super) fn without_names(data: &[u8]) -> Vec<u8> {
    const TEXTS: [u16; 5] = [OWNER, NICKNAME, SERIAL, ARTIST, COPYRIGHT];
    let mut kept = vec![0; data.len()];
    let mut at = 0;
    for (kind, body) in records(data) {
        let of = Reader(body).u32().ok().and_then(|p| u16::try_from(p).ok());
        let shown = match kind {
            CAN_BE => body.len(),
            _ if TAKE.contains(&kind) => body.len(),
            TAKE_LONG_NAME => body.len().min(16),
            CHANGED => match (of, &body[4.min(body.len())..]) {
                (Some(QUALITY), _) => body.len(),
                (Some(p), v) if v.len() == 4 && !TEXTS.contains(&p) && !v[..2].iter().all(u8::is_ascii_alphanumeric) => body.len(),
                _ => body.len().min(4),
            },
            // Its length and its kind alone.
            _ => 0,
        };
        kept[at..at + 8 + shown].copy_from_slice(&data[at..at + 8 + shown]);
        at += 8 + body.len();
    }
    kept
}

/// The live view's JPEG among the records of an answer.
pub(super) fn picture(data: &[u8]) -> Option<&[u8]> {
    records(data).find(|(kind, body)| [1, 9, 11].contains(kind) && body.starts_with(&[0xFF, 0xD8, 0xFF])).map(|r| r.1)
}

impl<B: Bus> Tethered for CanonEos<B> {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn can_shoot(&self) -> bool {
        [GET_PART, TRANSFERRED].iter().all(|&o| self.has(o)) && (self.has(PRESS) || self.has(RELEASE)) && self.now.contains_key(&DESTINATION)
    }

    fn abilities(&self) -> Abilities {
        let live_view = self.has(GET_LIVE_VIEW) && self.now.contains_key(&VIEW_TO);
        // The old ones want the lens on AF to move it, and on MF not to focus at the release.
        let focus = live_view && self.has(MOVE_FOCUS) && self.has(PRESS);
        Abilities { live_view, magnifier: live_view && self.has(ZOOM), focus: focus.then_some(Steps::SIZES) }
    }

    fn settings(&mut self) -> Result<Vec<Setting>> {
        self.news()?;
        let mut all = Vec::new();
        if self.info.properties.contains(&BATTERY)
            && let (OK, v) = self.ptp.run(GET_VALUE, &[BATTERY.into()], None)?
        {
            all.push(Setting { name: "battery", value: format!("{}%", Reader(&v).u8()?) });
        }
        if let Some(v) = self.number(OWN_MODE) {
            let value = match v {
                0 => "P".into(),
                1 => "Tv".into(),
                2 => "Av".into(),
                MANUAL_MODE => "M".into(),
                4 => "B".into(),
                v => format!("{v:#06x}"),
            };
            all.push(Setting { name: "mode", value });
        }
        for (dial, name) in [(Dial::Shutter, "shutter"), (Dial::Aperture, "aperture"), (Dial::Iso, "ISO")] {
            if self.now.contains_key(&property(dial)) {
                let now = self.values(dial).0.now;
                all.push(Setting { name, value: if now == 0 { "automatic".into() } else { dial.told(now) } });
            }
        }
        if let Some(v) = self.number(property(Dial::Iso)) {
            all.push(Setting { name: AUTO_ISO_NAME, value: if v < 2 { "on" } else { "off" }.into() });
        }
        if let Some(v) = self.number(FOCUS_MODE) {
            let value = match v {
                0 => "One-Shot".into(),
                1 => "AI Servo".into(),
                2 => "AI Focus".into(),
                FOCUS_BY_HAND => "manual".into(),
                v => format!("{v:#06x}"),
            };
            all.push(Setting { name: "focus", value });
        }
        if let Some(v) = self.number(DESTINATION) {
            all.push(Setting { name: "pictures go to", value: if v == COMPUTER { "the computer" } else { "the card" }.into() });
        }
        Ok(all)
    }

    fn to_memory(&mut self) -> Result<()> {
        const WHAT: &str = "sending the pictures to the computer";
        /// Fewer left than this, the computer's room is told again.
        const FEW: u32 = 100;
        self.change(WHAT, DESTINATION, &COMPUTER.to_le_bytes())?;
        if self.has(ROOM) && self.number(SHOTS_LEFT).is_none_or(|n| n < FEW) {
            self.ptp.patiently(WHAT, ROOM, &[0x0FFF_FFFF, 0x1000, 1], None, SOON)?;
            // A release before it has counted them is lost.
            let mut waited = Duration::ZERO;
            while self.number(SHOTS_LEFT) == Some(0) && waited < SOON {
                self.ptp.bus.sleep(PAUSE);
                waited += PAUSE;
                self.news()?;
            }
        }
        Ok(())
    }

    fn raw_only(&mut self) -> Result<()> {
        let Some(now) = self.now.get(&QUALITY) else { return Ok(()) };
        if raw_alone(now).is_some() {
            return Ok(());
        }
        // The raw file it gives already beside the JPEG, else the whole one, without loss first.
        let mine = raw_in(now);
        let best = self.files.iter().filter_map(|f| Some((raw_alone(f)?, f))).filter(|(k, _)| mine.is_none_or(|m| m == *k)).min_by_key(|((size, loss), _)| (*size, std::cmp::Reverse(*loss)));
        match best.map(|b| b.1.clone()) {
            Some(f) => self.change("asking for raw files", QUALITY, &f),
            None => Ok(()),
        }
    }

    fn take_control(&mut self) -> Result<()> {
        const WHAT: &str = "giving its settings to the computer";
        // Refused where the dial alone decides: `settings` tells the mode it is on.
        if self.number(OWN_MODE).is_some_and(|m| m != MANUAL_MODE) {
            self.try_change(WHAT, OWN_MODE, &MANUAL_MODE.to_le_bytes())?;
        }
        // An automatic ISO would undo the exposure.
        let (iso, all) = self.values(Dial::Iso);
        if iso.now == 0
            && let Some(&(v, _)) = all.iter().min_by_key(|a| a.0.abs_diff(ISO_100))
        {
            self.try_change(WHAT, property(Dial::Iso), &v.to_le_bytes())?;
        }
        Ok(())
    }

    fn unsure(&self) -> &'static [(u16, &'static str)] {
        &[(SIMULATION, "exposure simulation"), (VIEW_ON, "live view allowed"), (VIEW_TO, "live view goes to"), (0xD138, "mode dial"), (FOCUS_MODE, "focus mode"), (0xD1AB, "temperature"), (SHOTS_LEFT, "shots left"), (DESTINATION, "pictures go to"), (QUALITY, "files")]
    }

    fn raw(&mut self, property: u16) -> Result<String> {
        self.news()?;
        let Some(v) = self.now.get(&property) else { return Ok("not told".into()) };
        Ok(match self.number(property) {
            Some(n) if v.len() == 4 => format!("{n} of {:?}", self.can_be.get(&property).map_or(&[][..], |a| a)),
            _ if property == QUALITY => v.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "),
            _ => format!("{} bytes, not shown", v.len()),
        })
    }

    /// Read only: which of its values can be written is not known.
    fn preview_exposure(&mut self) -> Result<bool> {
        Ok(self.number(SIMULATION) == Some(1))
    }

    fn choices(&mut self, dial: Dial) -> Result<Choices> {
        Ok(self.values(dial).0)
    }

    fn set(&mut self, dial: Dial, to: u32) -> Result<()> {
        let refused = Error::Refused { what: dial.what(), code: 0xA005 };
        let Some(&(v, _)) = self.values(dial).1.iter().find(|a| a.1 == to) else { return Err(refused) };
        self.change(dial.what(), property(dial), &v.to_le_bytes())?;
        // It may come back to what it was.
        for _ in 0..3 {
            self.ptp.bus.sleep(PAUSE);
            self.news()?;
        }
        if self.values(dial).0.now == to { Ok(()) } else { Err(refused) }
    }

    fn live_view(&mut self, on: bool) -> Result<()> {
        const WHAT: &str = "live view";
        match (on, self.live) {
            (true, None) => {
                let Some(was) = self.number(VIEW_TO) else { return Err(Error::Refused { what: WHAT, code: 0x2005 }) };
                if self.number(VIEW_ON) == Some(0) {
                    self.change(WHAT, VIEW_ON, &1u32.to_le_bytes())?;
                }
                // One left here by a program stopped short goes back to nothing.
                self.live = Some(was & !TO_COMPUTER);
                self.view_to(was | TO_COMPUTER)?;
                // The mirror goes up: a second and more.
                let mut waited = Duration::ZERO;
                while self.seen()?.is_none() {
                    if waited >= SOON {
                        self.live_view(false)?;
                        return Err(Error::Refused { what: WHAT, code: NOT_READY });
                    }
                    self.ptp.bus.sleep(5 * PAUSE);
                    waited += 5 * PAUSE;
                }
            }
            (false, Some(was)) => {
                // Ended by the camera, its magnifier is too.
                let whole = if self.number(VIEW_TO).is_some_and(|to| to & TO_COMPUTER != 0) { self.magnify(None) } else { Ok(()) };
                self.zoom = 1;
                self.live = None;
                self.view_to(was)?;
                whole?;
            }
            _ => {}
        }
        Ok(())
    }

    fn seen(&mut self) -> Result<Option<View>> {
        const WHAT: &str = "live view";
        /// As its own programs ask.
        const ALL: u32 = 0x0020_0000;
        if self.live.is_none() || self.number(VIEW_TO).is_some_and(|to| to & TO_COMPUTER == 0) {
            return Err(Error::Refused { what: WHAT, code: LIVE_VIEW_OFF });
        }
        let data = match self.ptp.run(GET_LIVE_VIEW, &[ALL, 0, 0], None)? {
            (OK, data) => data,
            (BUSY | NOT_READY, _) => return Ok(None),
            (code, _) => return Err(Error::Refused { what: WHAT, code }),
        };
        let Some(jpeg) = picture(&data) else { return Ok(None) };
        Ok(Some(View::of_middle(jpeg.to_vec(), self.zoom * 10)))
    }

    fn magnify(&mut self, wide: Option<u32>) -> Result<()> {
        let zoom = wide.map_or(1, |w| [5, 10].into_iter().min_by_key(|z| (View::WIDE / z).abs_diff(w)).unwrap());
        if zoom != self.zoom {
            self.ptp.patiently("magnifying the live view", ZOOM, &[zoom], None, SOON)?;
            self.zoom = zoom;
        }
        Ok(())
    }

    /// The end of its travel is not told.
    fn move_focus(&mut self, steps: i32) -> Result<bool> {
        const WHAT: &str = "moving the focus";
        /// Away from the camera.
        const FURTHER: u32 = 0x8000;
        if self.live.is_none() {
            return Err(Error::Refused { what: WHAT, code: LIVE_VIEW_OFF });
        }
        for size in Steps::sizes(steps) {
            let code = size as u32 + 1;
            self.ptp.patiently(WHAT, MOVE_FOCUS, &[if steps > 0 { code | FURTHER } else { code }], None, SOON)?;
            self.ptp.bus.sleep(PAUSE);
        }
        self.news()?;
        Ok(true)
    }

    fn autofocus(&mut self) -> Result<()> {
        const WHAT: &str = "focusing";
        /// How it ends is not told in a way that is known.
        const TAKES: Duration = Duration::from_millis(1500);
        if !self.has(AUTOFOCUS) || !self.has(END_AUTOFOCUS) {
            return Err(Error::Refused { what: WHAT, code: 0xA002 });
        }
        self.ptp.patiently(WHAT, AUTOFOCUS, &[], None, SOON)?;
        self.ptp.bus.sleep(TAKES);
        self.ptp.patiently(WHAT, END_AUTOFOCUS, &[], None, SOON)?;
        self.news()
    }

    fn shoot(&mut self) -> Result<()> {
        self.to_memory()?;
        self.news()?;
        let held = self.new.len();
        self.release()?;
        let time = Dial::Shutter.number(self.values(Dial::Shutter).0.now).unwrap_or(0.0);
        // A long exposure may be followed by a dark one as long.
        let limit = COMES + Duration::from_secs_f64(2.0 * time);
        let mut waited = Duration::ZERO;
        while self.new.len() == held && waited < limit {
            self.ptp.bus.sleep(2 * PAUSE);
            waited += 2 * PAUSE;
            self.news()?;
        }
        Ok(())
    }

    fn arrived(&mut self) -> Result<Vec<u32>> {
        const EVERY: Duration = Duration::from_secs(10);
        if self.has(KEEP_ON) && self.kept_on.elapsed() > EVERY {
            self.ptp.run(KEEP_ON, &[], None)?;
            self.kept_on = Instant::now();
        }
        self.news()?;
        Ok(std::mem::take(&mut self.new))
    }

    /// By parts: some stop answering when asked for more at once.
    fn fetch(&mut self, number: u32) -> Result<Picture> {
        const WHAT: &str = "sending the picture";
        let info = self.held.get(&number).cloned().ok_or(Error::Refused { what: WHAT, code: 0x2009 })?;
        let size = info.size as usize;
        if size > LARGEST {
            return Err(Error::Protocol(format!("a picture of {size} bytes")));
        }
        let mut data = Vec::new();
        while data.len() < size {
            let part = self.ptp.patiently(WHAT, GET_PART, &[number, data.len() as u32, (size - data.len()).min(CHUNK) as u32], None, SOON)?;
            if part.is_empty() {
                break;
            }
            data.extend(part);
        }
        Picture::whole(info, data)
    }

    fn saved(&mut self, number: u32) -> Result<bool> {
        if !self.held.contains_key(&number) {
            return Ok(false);
        }
        self.ptp.patiently("freeing its memory", TRANSFERRED, &[number], None, SOON)?;
        // Its number may serve again.
        self.held.remove(&number);
        Ok(true)
    }

    fn close(&mut self) -> Result<()> {
        self.end()
    }
}

impl<B: Bus> Drop for CanonEos<B> {
    fn drop(&mut self) {
        let _ = self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::super::simulator::{EosCamera, CR3};
    use super::*;

    fn told(c: &mut CanonEos<EosCamera>) -> Vec<String> {
        c.settings().unwrap().into_iter().map(|s| format!("{} {}", s.name, s.value)).collect()
    }

    #[test]
    fn what_a_camera_says_of_itself() {
        let mut c = CanonEos::open(EosCamera::default()).unwrap();
        assert_eq!((c.info().maker.as_str(), c.info().model.as_str()), ("Canon.Inc", "Canon EOS R8"));
        assert!(c.can_shoot());
        assert_eq!(c.abilities(), Abilities { live_view: true, magnifier: true, focus: Some(Steps::SIZES) });
        assert_eq!(told(&mut c), ["battery 75%", "mode Av", "shutter 1/60 s", "aperture f/5.6", "ISO automatic", "automatic ISO on", "focus One-Shot", "pictures go to the card"]);
        assert!(c.ptp.bus.written.is_empty(), "nothing was changed to know it");
        assert_eq!(c.raw(VIEW_TO).unwrap(), "1 of [0, 1, 2, 3]");
        assert_eq!(c.raw(OWNER).unwrap(), "8 bytes, not shown");
        assert_eq!(c.raw(0xD1FF).unwrap(), "not told");
        c.close().unwrap();
        assert!(!c.ptp.bus.session && !c.ptp.bus.remote_events);
    }

    #[test]
    fn a_picture_is_freed_only_once_safe() {
        let mut c = CanonEos::open(EosCamera::default()).unwrap();
        c.raw_only().unwrap();
        c.shoot().unwrap();
        c.ptp.bus.press();
        let all = c.arrived().unwrap();
        assert_eq!(all.len(), 2, "raw files alone");
        assert!(c.arrived().unwrap().is_empty());
        for &n in &all {
            let p = c.fetch(n).unwrap();
            assert_eq!((p.info.name.as_str(), p.data.len()), ("IMG_0001.CR3", CR3));
            assert!(c.ptp.bus.pictures.contains_key(&n), "kept until it is safe");
            assert!(c.saved(n).unwrap() && !c.saved(n).unwrap());
            assert!(!c.ptp.bus.pictures.contains_key(&n));
        }
        assert!(matches!(c.fetch(all[0]), Err(Error::Refused { code: 0x2009, .. })));
        let before = EosCamera::default().settings;
        c.close().unwrap();
        assert_eq!(c.ptp.bus.settings, before, "all put back");
    }

    #[test]
    fn a_live_view_that_never_comes_leaves_the_rest() {
        let mut c = CanonEos::open(EosCamera::with(|c| c.refuse = Some((GET_LIVE_VIEW, 0x0020_0000, NOT_READY)))).unwrap();
        assert!(matches!(c.live_view(true), Err(Error::Refused { code: NOT_READY, .. })));
        c.shoot().unwrap();
        assert_eq!(c.arrived().unwrap().len(), 2);
        c.close().unwrap();
        assert_eq!(c.ptp.bus.settings, EosCamera::default().settings);
    }

    #[test]
    fn a_change_without_an_answer_is_put_back() {
        let mut c = CanonEos::open(EosCamera::with(|c| c.silent = true)).unwrap();
        assert!(matches!(c.to_memory(), Err(Error::Timeout)));
        assert_ne!(c.ptp.bus.settings, EosCamera::default().settings, "made all the same");
        c.close().unwrap();
        assert_eq!(c.ptp.bus.settings, EosCamera::default().settings);
    }

    #[test]
    fn the_exposure_is_set_from_here_then_put_back() {
        let mut c = CanonEos::open(EosCamera::default()).unwrap();
        // The camera chooses the time.
        assert!(!c.choices(Dial::Shutter).unwrap().free);
        assert!(matches!(c.set(Dial::Shutter, 1 << 16 | 60), Err(Error::Refused { code: 0xA005, .. })));
        c.take_control().unwrap();
        let speeds = c.choices(Dial::Shutter).unwrap();
        assert!(speeds.free);
        assert_eq!(speeds.all.iter().map(|&v| Dial::Shutter.told(v)).collect::<Vec<_>>(), ["2 s", "0.4 s", "1/60 s", "1/125 s"], "without bulb");
        c.set(Dial::Shutter, 2 << 16 | 5).unwrap();
        c.set(Dial::Aperture, 800).unwrap();
        assert_eq!(told(&mut c)[1..6], ["mode M", "shutter 0.4 s", "aperture f/8", "ISO 100", "automatic ISO off"]);
        c.close().unwrap();
        assert_eq!(c.ptp.bus.settings, EosCamera::default().settings);
    }

    /// Where its dial alone decides, the session goes on and the mode is told.
    #[test]
    fn a_mode_refused_is_told() {
        let mut c = CanonEos::open(EosCamera::with(|c| c.dial_decides = true)).unwrap();
        c.take_control().unwrap();
        assert_eq!(told(&mut c)[1], "mode Av");
        c.shoot().unwrap();
        assert_eq!(c.arrived().unwrap().len(), 2, "its JPEG too");
    }

    #[test]
    fn the_focus_moves_in_live_view() {
        let mut c = CanonEos::open(EosCamera::default()).unwrap();
        assert!(matches!(c.move_focus(10), Err(Error::Refused { code: LIVE_VIEW_OFF, .. })));
        assert!(matches!(c.seen(), Err(Error::Refused { code: LIVE_VIEW_OFF, .. })));
        c.live_view(true).unwrap();
        let v = c.seen().unwrap().unwrap();
        assert!(v.jpeg.starts_with(&[0xFF, 0xD8, 0xFF]));
        assert_eq!((v.whole, v.shown), ((6000, 4000), (6000, 4000)));
        c.magnify(Some(640)).unwrap();
        assert_eq!(c.seen().unwrap().unwrap().shown, (600, 400));
        assert!(c.move_focus(213).unwrap() && c.move_focus(-21).unwrap() && c.move_focus(0).unwrap());
        assert_eq!(c.ptp.bus.focus, 500 + 213 - 21);
        c.autofocus().unwrap();
        // Ended by the camera: told, and begun again.
        c.ptp.bus.settings.insert(VIEW_TO.into(), 1u32.to_le_bytes().to_vec());
        c.ptp.bus.tell(VIEW_TO.into());
        c.arrived().unwrap();
        assert!(matches!(c.seen(), Err(Error::Refused { code: LIVE_VIEW_OFF, .. })));
        c.live_view(false).unwrap();
        c.live_view(true).unwrap();
        c.close().unwrap();
        assert_eq!((c.ptp.bus.zoom, &c.ptp.bus.settings), (1, &EosCamera::default().settings));
    }

    /// One of 2008: released as it is only with its lens on MF.
    #[test]
    fn an_old_one() {
        let old = |focus: u32| EosCamera::with(|c| {
            c.old = true;
            c.settings.insert(FOCUS_MODE.into(), focus.to_le_bytes().to_vec());
        });
        let mut c = CanonEos::open(old(0)).unwrap();
        assert!(c.can_shoot() && c.abilities().focus.is_none());
        let e = c.shoot().unwrap_err().to_string();
        assert!(e.contains("put its lens on MF"), "{e}");
        let mut c = CanonEos::open(old(3)).unwrap();
        c.shoot().unwrap();
        assert_eq!(c.arrived().unwrap().len(), 2);
        for (result, code) in [(1, 0xA002), (7, 0x200C), (8, 0x200E), (3, 0xA004)] {
            c.ptp.bus.result = result;
            assert!(matches!(c.shoot(), Err(Error::Refused { code: got, .. }) if got == code));
        }
    }

    #[test]
    fn a_release_refused_leaves_nothing_pressed() {
        let mut c = CanonEos::open(EosCamera::with(|c| c.refuse = Some((PRESS, 2, 0xA005)))).unwrap();
        assert!(matches!(c.shoot(), Err(Error::Refused { code: 0xA005, .. })));
        assert_eq!(c.ptp.bus.pressed, 0);
        c.close().unwrap();
    }

    #[test]
    fn other_canons_are_not_taken_for_an_eos() {
        for model in ["Canon EOS M50", "Canon PowerShot G7 X", "Canon EOS 350D DIGITAL"] {
            // The last has none of its operations.
            let bus = EosCamera::with(|c| (c.model, c.bare) = (model, model.contains("350D")));
            assert!(matches!(super::super::open(bus).err(), Some(Error::NoDriver(m)) if m.contains(model)));
        }
        let mut c = CanonEos::open(EosCamera::with(|c| c.model = "Canon EOS RP")).unwrap();
        c.close().unwrap();
        assert!(c.ptp.bus.session, "left open");
    }

    #[test]
    fn it_is_kept_from_turning_off() {
        let mut c = CanonEos::open(EosCamera::default()).unwrap();
        c.arrived().unwrap();
        assert_eq!(c.ptp.bus.kept_on, 0);
        let Some(before) = Instant::now().checked_sub(Duration::from_secs(11)) else { return };
        c.kept_on = before;
        c.arrived().unwrap();
        c.arrived().unwrap();
        assert_eq!(c.ptp.bus.kept_on, 1);
    }

    #[test]
    fn events_refused_or_late() {
        // Busy for good: it opens, and nothing is known of it.
        let mut c = CanonEos::open(EosCamera::with(|c| c.refuse = Some((GET_EVENTS, 0, BUSY)))).unwrap();
        assert!(!c.can_shoot() && !c.abilities().live_view);
        assert!(c.raw_only().is_ok() && c.ptp.bus.written.is_empty());
        assert!(matches!(c.to_memory(), Err(Error::Refused { code: 0x200A, .. })));
        // Refused once open.
        c.ptp.bus.refuse = Some((GET_EVENTS, 0, 0xA005));
        assert!(matches!(c.arrived(), Err(Error::Refused { what: "asking what is new", code: 0xA005 })));
    }

    #[test]
    fn modes_in_words() {
        let mut c = CanonEos::open(EosCamera::default()).unwrap();
        let mut of = |property, v: u32, name: &str| {
            c.now.insert(property, v.to_le_bytes().to_vec());
            c.settings().unwrap().into_iter().find(|s| s.name == name).unwrap().value
        };
        assert_eq!([0, 1, 2, 3, 4, 9].map(|v| of(OWN_MODE, v, "mode")), ["P", "Tv", "Av", "M", "B", "0x0009"]);
        assert_eq!([0, 1, 2, 3, 7].map(|v| of(FOCUS_MODE, v, "focus")), ["One-Shot", "AI Servo", "AI Focus", "manual", "0x0007"]);
        assert_eq!(of(DESTINATION, COMPUTER, "pictures go to"), "the computer");
    }

    /// A name that could lead elsewhere, or none: one of ours, by the kind of its file.
    #[test]
    fn a_picture_without_a_good_name_has_one() {
        let mut c = CanonEos::open(EosCamera::default()).unwrap();
        let mut named = |number: u32, format: u32, name: &[u8]| {
            let body = [&[number, format, 0, 1000, 0].map(u32::to_le_bytes).concat()[..], name, &[0]].concat();
            c.event(TAKE[0], &body).unwrap();
            c.held[&number].name.clone()
        };
        assert_eq!(named(1, 0xB108, b"IMG_0001.CR3"), "IMG_0001.CR3");
        for (i, (format, name)) in [(0x3801, "JPG"), (0xB101, "CR2"), (0xB103, "CR2"), (0xB108, "CR3"), (0xB10B, "HIF"), (0x3000, "bin")].into_iter().enumerate() {
            assert_eq!(named(10 + i as u32, format, b"no name"), format!("capture.{name}"));
        }
        assert_eq!(c.arrived().unwrap().len(), 7);
        // A size that is not believed is not asked for.
        c.held.get_mut(&1).unwrap().size = u32::MAX;
        assert!(c.fetch(1).err().unwrap().to_string().contains("a picture of 4294967295 bytes"));
    }

    #[test]
    fn what_it_has_not_is_not_asked() {
        let mut c = CanonEos::open(EosCamera::default()).unwrap();
        // Raw files alone already; then a camera without any.
        let raw = c.files[3].clone();
        c.now.insert(QUALITY, raw);
        c.raw_only().unwrap();
        let jpeg = c.files[1].clone();
        c.now.insert(QUALITY, jpeg.clone());
        c.files = vec![jpeg];
        c.raw_only().unwrap();
        assert!(c.ptp.bus.written.is_empty());
        c.info.operations.retain(|&o| o != AUTOFOCUS);
        assert!(matches!(c.autofocus(), Err(Error::Refused { code: 0xA002, .. })));
        // A list in a form not known is passed over.
        let before = c.can_be.clone();
        c.event(CAN_BE, &[property(Dial::Iso).into(), 1, 9].map(u32::to_le_bytes).concat()).unwrap();
        assert_eq!(c.can_be, before);
        c.live_view(true).unwrap();
        c.ptp.bus.refuse = Some((GET_LIVE_VIEW, 0x0020_0000, 0xA005));
        assert!(matches!(c.seen(), Err(Error::Refused { code: 0xA005, .. })));
    }

    /// Of a recording: the numbers of a picture, not its name; nothing of a kind not known.
    #[test]
    fn a_long_name_is_left_out() {
        let of = |kind: u32, body: &[u8]| [&(body.len() as u32 + 8).to_le_bytes()[..], &kind.to_le_bytes(), body].concat();
        let all = [of(TAKE_LONG_NAME, &[&[9; 16][..], b"Camille.CR3"].concat()), of(0xC1FF, b"Camille")].concat();
        let kept = without_names(&all);
        assert_eq!(kept.len(), all.len());
        assert!(kept[8..24] == [9; 16] && !kept.windows(3).any(|w| w == b"Cam"));
    }

    #[test]
    fn damaged_answers_are_errors() {
        for cut in (0..3000).step_by(7) {
            let _ = CanonEos::open(EosCamera::with(|c| c.wire.cut = Some(cut))).and_then(|mut c| {
                c.shoot()?;
                c.arrived()?.into_iter().try_for_each(|n| c.fetch(n).map(drop))
            });
        }
        // Lengths that make no sense.
        assert_eq!(records(&[0xFF; 40]).count() + records(&[0; 40]).count() + records(&[4, 0, 0, 0, 1, 0, 0, 0]).count(), 0);
        assert!(file_kind(&mut Reader(&[1, 0, 0, 0, 2, 0, 0, 0, 0, 0])).is_err());
        assert!(raw_in(&[]).is_none() && raw_in(&[1, 0, 0, 0, 16, 0, 0, 0, 6, 0, 0, 0]).is_none());
    }

    #[test]
    fn its_codes() {
        // Eight for a stop, whatever the table says of each.
        for (code, f) in APERTURES {
            let stops = (f64::from(code) - 8.0) / 8.0;
            assert!((f64::from(f) / 100.0 / (stops / 2.0).exp2() - 1.0).abs() < 0.08, "{code:#x}");
        }
        for (code, (n, d)) in TIMES {
            let t = (-(f64::from(code) - 56.0) / 8.0).exp2();
            assert!((f64::from(n) / f64::from(d) / t - 1.0).abs() < 0.16, "{code:#x}");
        }
        assert_eq!([0x48, 0x4B, 0x4D, 0x60, 0].map(|v| known(Dial::Iso, v)), [Some(100), Some(125), Some(160), Some(800), None]);
        assert_eq!([known(Dial::Iso, 0x3B), known(Dial::Shutter, 0x0C), known(Dial::Aperture, 0xFFFF)], [None; 3]);
    }
}
