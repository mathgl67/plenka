// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A Panasonic Lumix that takes orders by USB, the GH5 and the G9 (`docs/panasonic.md`; never
//! tried on a camera yet). Its pictures are asked to go to its memory, and told by its events.
//! Nothing is erased in it.
//!
//! The numbers and the order of the operations are libgphoto2's (LGPL-2.1-or-later,
//! `camlibs/ptp2`, by Marcus Meissner and others), the layouts those of the GH5 recorded there.

use super::*;

/// The values of a group of settings, and all that they can be.
pub(super) const GET: u16 = 0x9402;
pub(super) const LIST: u16 = 0x9108;
pub(super) const WRITE: u16 = 0x9403;
const RELEASE: u16 = 0x9404;
pub(super) const GET_TARGET: u16 = 0x940A;
pub(super) const SET_TARGET: u16 = 0x940B;
const LIVE_VIEW: u16 = 0x9412;
pub(super) const MOVE_FOCUS: u16 = 0x9416;
pub(super) const GET_LIVE_VIEW: u16 = 0x9706;
/// Asked after some events, as Panasonic's own program does.
const ACKNOWLEDGE: u16 = 0x9401;

/// The groups of settings, and in each the setting that is written.
const ISO: u32 = 0x0200_0020;
const SHUTTER: u32 = 0x0200_0030;
const APERTURE: u32 = 0x0200_0040;
const FOCUS: u32 = 0x0200_0070;
/// From a group to the setting written there.
const WRITTEN: u32 = 1;
const FOCUS_BY_HAND: u32 = 3;

/// Where the pictures go: 0 the card, 1 its memory, 2 both.
pub(super) const TARGETS: u32 = 0x0800_0090;
const TARGET: u32 = 0x0800_0091;
const MEMORY: u16 = 1;

const BATTERY: u16 = 0x5001;
const LIVE_VIEW_OFF: u16 = 0xA00B;
const NOT_READY: u16 = 0xA102;

/// A new picture on the card, in its memory; the event that is to be acknowledged.
const ADDED: [u16; 2] = [0xC108, 0xC109];
const TO_ACKNOWLEDGE: u16 = 0xC101;

/// The longest a setting takes, and a picture beyond its exposure.
const SOON: Duration = Duration::from_secs(3);
const COMES: Duration = Duration::from_secs(15);

const BULB: u32 = 0xFFFF_0000;
/// A time in whole seconds and more: thousandths of a second; else what 1 is divided by, in
/// thousandths too.
const SECONDS: u32 = 0x8000_0000;

fn group(dial: Dial) -> u32 {
    match dial {
        Dial::Aperture => APERTURE,
        Dial::Shutter => SHUTTER,
        Dial::Iso => ISO,
    }
}

/// What the value `v` of `dial` stands for; none: automatic, or bulb.
fn known(dial: Dial, v: u32) -> Option<u32> {
    let short = |v: u32| (1..0xFFFF).contains(&v).then_some(v);
    match dial {
        // Tenths; 0: a lens without contacts.
        Dial::Aperture => (1..0xFFF0).contains(&v).then(|| v * 10),
        Dial::Shutter => {
            let n = v & !SECONDS;
            match (v & SECONDS != 0, n.is_multiple_of(1000)) {
                _ if v >= 0xFFFF_FFF0 => None,
                (true, true) => Some(short(n / 1000)? << 16 | 1),
                (true, false) => Some(short(n / 100)? << 16 | 10),
                (false, true) => Some(1 << 16 | short(n / 1000)?),
                (false, false) => Some(10 << 16 | short(n / 100)?),
            }
        }
        // Beyond: automatic, in more than one way.
        Dial::Iso => (1..0xFF_FFFF).contains(&v).then_some(v),
    }
}

/// The settings of an answer, each its number, its length then its bytes.
fn each(data: &[u8]) -> Result<Vec<(u32, &[u8])>> {
    let mut all = Vec::new();
    let mut r = Reader(data);
    while !r.0.is_empty() {
        let (number, len) = (r.u32()?, r.u32()? as usize);
        let value = r.0.get(..len).ok_or_else(|| Error::Protocol("a setting cut short".into()))?;
        r.skip(len)?;
        all.push((number, value));
    }
    Ok(all)
}

/// What a setting is, and can be.
#[derive(Debug, Default, PartialEq)]
struct Listed {
    now: u32,
    all: Vec<u32>,
}

/// The list of the setting `of`: it is in the one without a group that follows it.
fn listed(data: &[u8], of: u32) -> Result<Option<Listed>> {
    let all = each(data)?;
    let mut after = all.iter().skip_while(|(n, _)| *n != of).skip(1);
    let Some((_, body)) = after.next().filter(|(n, _)| *n < 0x100) else { return Ok(None) };
    let mut r = Reader(body);
    r.skip(16)?;
    let (kind, form) = (r.u32()?, r.u32()?);
    let value = |r: &mut Reader| match kind {
        4 => r.u16().map(u32::from),
        6 => r.u32(),
        _ => Err(Error::Protocol(format!("a setting of kind {kind}"))),
    };
    let now = value(&mut r)?;
    // A list, or limits.
    let all = if form == 2 { (0..r.u32()?).map(|_| value(&mut r)).collect::<Result<_>>()? } else { Vec::new() };
    Ok(Some(Listed { now, all }))
}

/// A number, its length then its value: how a setting is written.
fn written(number: u32, value: &[u8]) -> Vec<u8> {
    [&number.to_le_bytes()[..], &(value.len() as u32).to_le_bytes(), value].concat()
}

/// A setting's number when it is of 2 or 4 bytes.
fn number(value: &[u8]) -> Option<u32> {
    match *value {
        [a, b] => Some(u16::from_le_bytes([a, b]).into()),
        [a, b, c, d] => Some(u32::from_le_bytes([a, b, c, d])),
        _ => None,
    }
}

/// The values a setting can have: what is written, and what it stands for.
type Written = Vec<(u32, u32)>;

pub struct Panasonic<B: Bus> {
    ptp: Ptp<B>,
    info: DeviceInfo,
    /// The settings changed and what they were, put back at the end; where the pictures went.
    before: Vec<(u32, Vec<u8>)>,
    target: Option<u16>,
    live: bool,
    /// The objects told, not looked at yet.
    told: Vec<u32>,
    open: bool,
}

impl<B: Bus> Panasonic<B> {
    /// Open a session; no setting is changed.
    pub fn open(bus: B) -> Result<Panasonic<B>> {
        let (ptp, info) = present(bus)?;
        Panasonic::start(ptp, info)
    }

    /// Whether `info` is of one that takes orders. It does not tell all its operations.
    pub(super) fn is(info: &DeviceInfo) -> bool {
        [GET, LIST, WRITE, RELEASE].iter().all(|o| info.operations.contains(o))
    }

    /// [`Panasonic::open`], once the camera has said what it is.
    pub(super) fn start(mut ptp: Ptp<B>, info: DeviceInfo) -> Result<Panasonic<B>> {
        ptp.start()?;
        let mut c = Panasonic { ptp, info, before: Vec::new(), target: None, live: false, told: Vec::new(), open: true };
        // Those of its button from now on.
        c.news()?;
        Ok(c)
    }

    /// The value of the setting written of `group`; none: it does not have it, or not now.
    fn value(&mut self, group: u32) -> Result<Option<Vec<u8>>> {
        match self.ptp.patiently("reading a setting", GET, &[group], None, SOON) {
            Ok(data) => Ok(each(&data)?.into_iter().find(|(n, _)| *n == group + WRITTEN).map(|(_, v)| v.to_vec())),
            Err(Error::Refused { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn number(&mut self, group: u32) -> Result<Option<u32>> {
        Ok(self.value(group)?.as_deref().and_then(number))
    }

    /// Asked until `done`, `limit` at most; whether it came.
    fn until(&mut self, limit: Duration, mut done: impl FnMut(&mut Self) -> Result<bool>) -> Result<bool> {
        let mut waited = Duration::ZERO;
        loop {
            if done(self)? {
                return Ok(true);
            }
            if waited >= limit {
                return Ok(false);
            }
            self.ptp.bus.sleep(5 * PAUSE);
            waited += 5 * PAUSE;
        }
    }

    fn write(&mut self, what: &'static str, group: u32, value: &[u8]) -> Result<()> {
        let of = group + WRITTEN;
        self.ptp.patiently(what, WRITE, &[of], Some(&written(of, value)), SOON).map(drop)
    }

    /// Write the setting of `group`, and keep what it was to put it back at the end.
    fn change(&mut self, what: &'static str, group: u32, to: u32) -> Result<()> {
        let was = self.value(group)?.ok_or(Error::Refused { what, code: 0x200A })?;
        // It is written back at the end: never a damaged one.
        let Some(now) = number(&was) else { return Err(Error::Protocol(format!("{what}: a value of {} bytes", was.len()))) };
        if now == to {
            return Ok(());
        }
        let sent = self.write(what, group, &to.to_le_bytes()[..was.len()]);
        // Without an answer, it may be made all the same.
        if !matches!(sent, Err(Error::Refused { .. })) && self.before.iter().all(|b| b.0 != group) {
            self.before.push((group, was));
        }
        sent?;
        if self.until(SOON, |c| Ok(c.number(group)? == Some(to)))? { Ok(()) } else { Err(Error::Refused { what, code: 0xA005 }) }
    }

    /// The choices of `dial`, and what it writes for them.
    fn values(&mut self, dial: Dial) -> Result<Option<(Choices, Written)>> {
        let group = group(dial);
        let Some(now) = self.number(group)? else { return Ok(None) };
        let list = match self.ptp.patiently("describing a setting", LIST, &[group], None, SOON) {
            Ok(data) => listed(&data, group + WRITTEN)?.unwrap_or_default().all,
            Err(Error::Refused { .. }) => Vec::new(),
            Err(e) => return Err(e),
        };
        let mut all = Written::new();
        for v in list {
            if let Some(k) = known(dial, v).filter(|k| all.iter().all(|a| a.1 != *k)) {
                all.push((v, k));
            }
        }
        let now = known(dial, now);
        // Without contacts, a lens has no aperture to tell.
        let free = !all.is_empty() && (now.is_some() || dial != Dial::Aperture);
        Ok(Some((Choices { now: now.unwrap_or(if dial == Dial::Shutter { BULB } else { 0 }), free, all: all.iter().map(|a| a.1).collect() }, all)))
    }

    /// The events come since the last time.
    fn news(&mut self) -> Result<()> {
        /// More than a burst of them.
        const MOST: usize = 500;
        for _ in 0..MOST {
            let Some((code, of)) = self.ptp.event()? else { break };
            if ADDED.contains(&code) && of != 0 && !self.told.contains(&of) {
                self.told.push(of);
            } else if code == TO_ACKNOWLEDGE {
                // Refused, nothing is lost.
                self.ptp.run(ACKNOWLEDGE, &[of], None)?;
            }
        }
        Ok(())
    }

    /// Where its pictures go; none: it does not say.
    fn target(&mut self) -> Result<Option<u16>> {
        match self.ptp.patiently("asking where the pictures go", GET_TARGET, &[TARGETS], None, SOON) {
            Ok(data) => Ok(each(&data)?.into_iter().find(|(n, _)| *n == TARGET).and_then(|(_, v)| number(v)).map(|v| v as u16)),
            Err(Error::Refused { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn aim(&mut self, what: &'static str, to: u16) -> Result<()> {
        self.ptp.patiently(what, SET_TARGET, &[0], Some(&written(TARGET, &to.to_le_bytes())), SOON).map(drop)
    }

    /// The focus from here; refused where the camera's switch decides.
    fn by_hand(&mut self) -> Result<()> {
        match self.change("focusing by hand", FOCUS, FOCUS_BY_HAND) {
            Err(Error::Refused { .. }) => Ok(()),
            other => other,
        }
    }

    fn put_back(&mut self) -> Result<()> {
        const WHAT: &str = "putting its settings back";
        let mut refused = Ok(());
        go_on(&mut refused, self.live_view(false))?;
        for (group, was) in std::mem::take(&mut self.before).into_iter().rev() {
            let written = self.write(WHAT, group, &was);
            go_on(&mut refused, written)?;
        }
        if let Some(was) = self.target.take() {
            go_on(&mut refused, self.aim(WHAT, was))?;
        }
        go_on(&mut refused, self.ptp.ask("ending the session", CLOSE_SESSION, &[], None).map(drop))?;
        refused
    }

    fn end(&mut self) -> Result<()> {
        if std::mem::take(&mut self.open) { self.put_back() } else { Ok(()) }
    }
}

impl<B: Bus> Tethered for Panasonic<B> {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn can_shoot(&self) -> bool {
        Panasonic::<B>::is(&self.info)
    }

    /// The focus' operation is not among those it tells: one it does not have is refused.
    fn abilities(&self) -> Abilities {
        Abilities { live_view: self.info.operations.contains(&GET_LIVE_VIEW), magnifier: false, focus: Some(Steps::SIZES) }
    }

    fn settings(&mut self) -> Result<Vec<Setting>> {
        let mut all = Vec::new();
        if let (OK, data) = self.ptp.run(GET_VALUE, &[BATTERY.into()], None)?
            && let [v @ 0..=100] = data[..]
        {
            all.push(Setting { name: "battery", value: format!("{v}%") });
        }
        let (shutter, aperture) = (self.values(Dial::Shutter)?, self.values(Dial::Aperture)?);
        // Its dial's number is not known: what it lets set tells where it is.
        if let (Some(s), Some(a)) = (&shutter, &aperture) {
            let of = match (s.1.is_empty(), a.1.is_empty()) {
                (false, false) => 1,
                (true, true) => 2,
                (true, false) => 3,
                (false, true) => 4,
            };
            all.push(Setting { name: "mode", value: mode(of) });
        }
        for (dial, name, of) in [(Dial::Shutter, "shutter", shutter), (Dial::Aperture, "aperture", aperture)] {
            if let Some((c, _)) = of {
                all.push(Setting { name, value: if c.now == 0 { "not told by the lens".into() } else { dial.told(c.now) } });
            }
        }
        if let Some((c, _)) = self.values(Dial::Iso)? {
            let auto = c.now == 0;
            all.push(Setting { name: "ISO", value: if auto { "automatic".into() } else { Dial::Iso.told(c.now) } });
            all.push(Setting { name: AUTO_ISO_NAME, value: if auto { "on" } else { "off" }.into() });
        }
        if let Some(v) = self.number(FOCUS)? {
            let value = match v {
                0..=2 => "AF".into(),
                FOCUS_BY_HAND => "manual".into(),
                4 => "AF-S".into(),
                5 => "AF-C".into(),
                6 => "AF-F".into(),
                v => format!("{v:#06x}"),
            };
            all.push(Setting { name: "focus", value });
        }
        if let Some(v) = self.target()? {
            let value = match v {
                0 => "the card",
                MEMORY => "the camera's memory",
                _ => "the card and the camera's memory",
            };
            all.push(Setting { name: "pictures go to", value: value.into() });
        }
        Ok(all)
    }

    fn to_memory(&mut self) -> Result<()> {
        const WHAT: &str = "sending the pictures to its memory";
        let was = self.target()?;
        if was == Some(MEMORY) {
            return Ok(());
        }
        let sent = self.aim(WHAT, MEMORY);
        // Not told, it is what a camera of the shop has: the card.
        if !matches!(sent, Err(Error::Refused { .. })) {
            self.target = self.target.or(Some(was.unwrap_or(0)));
        }
        sent
    }

    /// The numbers of its files' kinds are not known: to be set on the camera.
    fn raw_only(&mut self) -> Result<()> {
        Ok(())
    }

    /// Its mode is its dial's: `settings` tells it, M is to be set there.
    fn take_control(&mut self) -> Result<()> {
        self.by_hand()?;
        // An automatic ISO would undo the exposure.
        if let Some((iso, _)) = self.values(Dial::Iso)?
            && iso.now == 0
            && let Some(&to) = iso.all.iter().min_by_key(|v| v.abs_diff(100))
        {
            match self.set(Dial::Iso, to) {
                Err(Error::Refused { .. }) => {}
                other => return other,
            }
        }
        Ok(())
    }

    /// The ends of their numbers: all are 0x0200 something.
    fn unsure(&self) -> &'static [(u16, &'static str)] {
        &[(0x0080, "mode"), (0x0070, "focus"), (0x00A0, "files"), (0x0060, "exposure compensation"), (0x0140, "burst and bracketing"), (0x01A0, "self-timer"), (0x0170, "preview")]
    }

    fn raw(&mut self, property: u16) -> Result<String> {
        let data = match self.ptp.run(GET, &[0x0200_0000 | u32::from(property)], None)? {
            (OK, data) => data,
            (code, _) => return Ok(reason(code)),
        };
        let told = |(n, v): (u32, &[u8])| format!("{:#06x}: {}", n & 0xFFFF, number(v).map_or_else(|| format!("{} bytes, not shown", v.len()), |v| v.to_string()));
        Ok(each(&data)?.into_iter().map(told).collect::<Vec<_>>().join(", "))
    }

    /// Not known of it.
    fn preview_exposure(&mut self) -> Result<bool> {
        Ok(false)
    }

    fn choices(&mut self, dial: Dial) -> Result<Choices> {
        Ok(self.values(dial)?.map(|v| v.0).unwrap_or_default())
    }

    fn set(&mut self, dial: Dial, to: u32) -> Result<()> {
        let refused = || Error::Refused { what: dial.what(), code: 0xA005 };
        let (c, all) = self.values(dial)?.ok_or_else(refused)?;
        if c.now == to {
            return Ok(());
        }
        let v = all.iter().find(|a| a.1 == to).ok_or_else(refused)?.0;
        self.change(dial.what(), group(dial), v)
    }

    fn live_view(&mut self, on: bool) -> Result<()> {
        const WHAT: &str = "live view";
        const START: u32 = 0x0D00_0010;
        const STOP: u32 = 0x0D00_0011;
        if on && !self.live {
            self.by_hand()?;
            // Without an answer, it may be on all the same.
            self.live = true;
            if let Err(e) = self.ptp.patiently(WHAT, LIVE_VIEW, &[START], None, SOON) {
                self.live = !matches!(e, Error::Refused { .. });
                return Err(e);
            }
            if !self.until(SOON, |c| Ok(c.seen()?.is_some()))? {
                self.live_view(false)?;
                return Err(Error::Refused { what: WHAT, code: NOT_READY });
            }
        } else if !on && self.live {
            self.live = false;
            self.ptp.patiently(WHAT, LIVE_VIEW, &[STOP], None, SOON)?;
        }
        Ok(())
    }

    fn seen(&mut self) -> Result<Option<View>> {
        const WHAT: &str = "live view";
        if !self.live {
            return Err(Error::Refused { what: WHAT, code: LIVE_VIEW_OFF });
        }
        let data = match self.ptp.run(GET_LIVE_VIEW, &[], None)? {
            (OK, data) => data,
            (BUSY, _) => return Ok(None),
            (code, _) => return Err(Error::Refused { what: WHAT, code }),
        };
        Ok(picture_at(&data).map(|at| View::of_middle(data[at..].to_vec(), 0)))
    }

    fn magnify(&mut self, wide: Option<u32>) -> Result<()> {
        if wide.is_none() { Ok(()) } else { Err(Error::Refused { what: "magnifying the live view", code: 0x2005 }) }
    }

    /// The end of its travel is not told.
    fn move_focus(&mut self, steps: i32) -> Result<bool> {
        const WHAT: &str = "moving the focus";
        const LENS: u32 = 0x0301_0011;
        /// Its two sizes, and how many of them make each of [`Steps::sizes`].
        const SIZES: [(usize, usize); 3] = [(0, 1), (1, 1), (1, 10)];
        /// Nearer, then further; slowly, then fast.
        const CODES: [[u16; 2]; 2] = [[2, 1], [3, 4]];
        if !self.live {
            return Err(Error::Refused { what: WHAT, code: LIVE_VIEW_OFF });
        }
        for size in Steps::sizes(steps) {
            let (size, times) = SIZES[size];
            let code = CODES[usize::from(steps > 0)][size];
            for _ in 0..times {
                self.ptp.patiently(WHAT, MOVE_FOCUS, &[LENS], Some(&written(LENS, &code.to_le_bytes())), SOON)?;
                self.ptp.bus.sleep(PAUSE);
            }
        }
        Ok(true)
    }

    /// Not asked: it would take the focus back from the computer.
    fn autofocus(&mut self) -> Result<()> {
        Err(Error::Refused { what: "focusing", code: 0xA002 })
    }

    fn shoot(&mut self) -> Result<()> {
        const ONCE: u32 = 0x0300_0011;
        self.to_memory()?;
        self.by_hand()?;
        // One of its button before is not this one's: told later, it does not end the wait.
        self.news()?;
        let before = self.told.len();
        self.ptp.patiently("releasing the shutter", RELEASE, &[ONCE], None, SOON)?;
        let time = self.number(SHUTTER)?.and_then(|v| known(Dial::Shutter, v)).and_then(|v| Dial::Shutter.number(v)).unwrap_or(0.0);
        // A long exposure may be followed by a dark one as long.
        self.until(COMES + Duration::from_secs_f64(2.0 * time), |c| {
            c.news()?;
            Ok(c.told.len() > before)
        })?;
        // Read too soon, it may be refused.
        self.ptp.bus.sleep(5 * PAUSE);
        Ok(())
    }

    fn arrived(&mut self) -> Result<Vec<u32>> {
        self.news()?;
        self.ptp.pictures(&mut self.told)
    }

    fn fetch(&mut self, number: u32) -> Result<Picture> {
        self.ptp.picture(number, SOON)
    }

    /// Nothing is asked to be erased: whether its memory frees itself is not known.
    fn saved(&mut self, _: u32) -> Result<bool> {
        Ok(false)
    }

    fn close(&mut self) -> Result<()> {
        self.end()
    }
}

impl<B: Bus> Drop for Panasonic<B> {
    fn drop(&mut self) {
        let _ = self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::super::simulator::{PanasonicCamera, RW2};
    use super::*;

    fn told(c: &mut Panasonic<PanasonicCamera>) -> Vec<String> {
        c.settings().unwrap().into_iter().map(|s| format!("{} {}", s.name, s.value)).collect()
    }

    /// As it was before the session.
    fn all_back(c: &Panasonic<PanasonicCamera>) {
        let was = PanasonicCamera::default();
        assert_eq!((c.ptp.bus.session, c.ptp.bus.live, c.ptp.bus.target), (false, false, was.target));
        assert_eq!(c.ptp.bus.settings, was.settings);
    }

    #[test]
    fn what_a_camera_says_of_itself() {
        let mut c = Panasonic::open(PanasonicCamera::default()).unwrap();
        assert_eq!((c.info().maker.as_str(), c.info().model.as_str()), ("Panasonic", "DC-GH5"));
        assert!(c.can_shoot());
        assert_eq!(c.abilities(), Abilities { live_view: true, magnifier: false, focus: Some(Steps::SIZES) });
        assert_eq!(told(&mut c), ["battery 75%", "mode M", "shutter 1/60 s", "aperture f/5.6", "ISO automatic", "automatic ISO on", "focus AF-S", "pictures go to the card"]);
        assert!(c.ptp.bus.written.is_empty(), "nothing was changed to know it");
        assert_eq!(c.raw(0x0070).unwrap(), "0x0071: 4, 0x0072: 6 bytes, not shown");
        assert!(c.raw(0x0999).unwrap().contains("0x200a"));
        c.close().unwrap();
        all_back(&c);
    }

    /// The list of the ISO, as the GH5 recorded gave it.
    #[test]
    fn a_list_recorded_is_read() {
        let n = |all: &[u32]| all.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let isos = [0xFFFF_FFFF, 0xFFFF_FFFE, 200, 400, 800, 1600, 3200, 6400, 12_800, 25_600];
        let data = [
            n(&[0x0200_0020, 0x14, 0x14, 0x1_0001, 0, 2, 0xCC]),
            n(&[0x0200_0021, 0x14, 0x14, 0x1_0001, 0, 1, 0x50]),
            n(&[1, 0x48, 0, 0x1_0001, 0, 1, 6, 2, 25_600, 10]),
            n(&isos),
            n(&[0x0200_0022, 0x14, 0x14, 0x1_0001, 0, 1, 0x44]),
            n(&[1, 0x20, 0, 0x1_0001, 0, 1, 6, 2, 0, 0]),
        ]
        .concat();
        assert_eq!(listed(&data, 0x0200_0021).unwrap(), Some(Listed { now: 25_600, all: isos.to_vec() }));
        assert_eq!(listed(&data, 0x0200_0022).unwrap(), Some(Listed::default()));
        assert_eq!((listed(&data, 0x0200_0020).unwrap(), listed(&data, 7).unwrap()), (None, None));
        for cut in (1..data.len()).filter(|n| ![28, 56, 136, 164].contains(n)) {
            assert!(listed(&data[..cut], 0x0200_0021).is_err(), "{cut}");
        }
    }

    #[test]
    fn pictures_go_to_its_memory() {
        let mut c = Panasonic::open(PanasonicCamera::default()).unwrap();
        c.to_memory().unwrap();
        // By its button first: it is not taken for the one asked.
        c.ptp.bus.press();
        c.shoot().unwrap();
        let all = c.arrived().unwrap();
        assert_eq!(all.len(), 2, "without the folder");
        assert!(c.arrived().unwrap().is_empty());
        let p = c.fetch(all[1]).unwrap();
        assert_eq!((p.info.name.as_str(), p.data.len()), ("P1000002.RW2", RW2));
        assert!(!c.saved(all[1]).unwrap());
        assert_eq!(c.fetch(all[1]).unwrap().data, p.data, "asked again");
        assert_eq!(c.ptp.bus.on_card, 0);
        assert!(c.ptp.bus.acknowledged > 0);
        c.close().unwrap();
        all_back(&c);
    }

    #[test]
    fn the_exposure_is_set_from_here_then_put_back() {
        let mut c = Panasonic::open(PanasonicCamera::default()).unwrap();
        c.raw_only().unwrap();
        c.take_control().unwrap();
        let speeds = c.choices(Dial::Shutter).unwrap();
        assert!(speeds.free);
        assert_eq!(speeds.all.iter().map(|&v| Dial::Shutter.told(v)).collect::<Vec<_>>(), ["60 s", "2 s", "1.3 s", "0.4 s", "1/60 s", "1/250 s", "1/8000 s"]);
        c.set(Dial::Shutter, 2 << 16 | 1).unwrap();
        c.set(Dial::Aperture, 800).unwrap();
        assert_eq!(told(&mut c)[1..7], ["mode M", "shutter 2 s", "aperture f/8", "ISO 200", "automatic ISO off", "focus manual"]);
        assert!(matches!(c.set(Dial::Iso, 123), Err(Error::Refused { code: 0xA005, .. })));
        assert!(!c.preview_exposure().unwrap());
        c.close().unwrap();
        all_back(&c);
    }

    #[test]
    fn its_dial_decides_of_the_mode() {
        let of = |mode: &str| {
            let mut c = Panasonic::open(PanasonicCamera::with(|c| c.mode = mode.chars().next().unwrap())).unwrap();
            c.take_control().unwrap();
            (told(&mut c)[1].clone(), c.choices(Dial::Shutter).unwrap().free)
        };
        assert_eq!(["M", "P", "A", "S"].map(of), [("mode M".into(), true), ("mode P".into(), false), ("mode A".into(), false), ("mode S".into(), true)]);
    }

    #[test]
    fn the_focus_moves_in_live_view() {
        let mut c = Panasonic::open(PanasonicCamera::default()).unwrap();
        assert!(matches!(c.seen(), Err(Error::Refused { code: LIVE_VIEW_OFF, .. })) && matches!(c.move_focus(1), Err(Error::Refused { code: LIVE_VIEW_OFF, .. })));
        c.live_view(true).unwrap();
        assert!(c.seen().unwrap().unwrap().jpeg.starts_with(&[0xFF, 0xD8, 0xFF]));
        assert!(c.move_focus(213).unwrap() && c.move_focus(-21).unwrap() && c.move_focus(0).unwrap());
        assert_eq!(c.ptp.bus.focus, 500 + 213 - 21);
        assert!(c.autofocus().is_err() && c.magnify(Some(640)).is_err() && c.magnify(None).is_ok());
        c.ptp.bus.refuse = Some((GET_LIVE_VIEW, 0x2002));
        assert!(matches!(c.seen(), Err(Error::Refused { what: "live view", code: 0x2002 })));
        c.close().unwrap();
        all_back(&c);
    }

    #[test]
    fn a_live_view_refused_or_that_never_comes_leaves_the_rest() {
        for (asleep, refuse, code) in [(u32::MAX, None, NOT_READY), (0, Some((LIVE_VIEW, 0x2002)), 0x2002)] {
            let mut c = Panasonic::open(PanasonicCamera::with(|c| (c.asleep, c.refuse) = (asleep, refuse))).unwrap();
            assert!(matches!(c.live_view(true), Err(Error::Refused { code: was, .. }) if was == code));
            assert!(!c.ptp.bus.live);
            c.shoot().unwrap();
            assert_eq!(c.arrived().unwrap().len(), 1);
            c.close().unwrap();
            all_back(&c);
        }
    }

    #[test]
    fn a_change_without_an_answer_is_put_back() {
        let mut c = Panasonic::open(PanasonicCamera::with(|c| c.silent = Some(ISO + WRITTEN))).unwrap();
        assert!(matches!(c.set(Dial::Iso, 400), Err(Error::Timeout)));
        assert_eq!(c.ptp.bus.settings[&(ISO + WRITTEN)], 400u32.to_le_bytes(), "made all the same");
        c.close().unwrap();
        all_back(&c);
    }

    /// Its switch has the focus, its pictures go nowhere else than to the card.
    #[test]
    fn what_it_refuses() {
        let mut c = Panasonic::open(PanasonicCamera::with(|c| (c.switch, c.blurred) = (true, true))).unwrap();
        c.take_control().unwrap();
        assert!(told(&mut c).contains(&"focus AF-S".into()));
        c.shoot().unwrap();
        assert!(c.arrived().unwrap().is_empty());
        let mut c = Panasonic::open(PanasonicCamera::with(|c| c.refuse = Some((SET_TARGET, 0x2005)))).unwrap();
        assert!(matches!(c.to_memory(), Err(Error::Refused { code: 0x2005, .. })) && c.shoot().is_err());
        c.close().unwrap();
        all_back(&c);
    }

    #[test]
    fn values_in_words() {
        let of = |v: u16| {
            let mut c = Panasonic::open(PanasonicCamera::with(|c| _ = c.settings.insert(FOCUS + WRITTEN, v.to_le_bytes().to_vec()))).unwrap();
            c.settings().unwrap().into_iter().find(|s| s.name == "focus").unwrap().value
        };
        assert_eq!([0, 3, 4, 5, 6, 9].map(of), ["AF", "manual", "AF-S", "AF-C", "AF-F", "0x0009"]);
        let of = |v: u16| told(&mut Panasonic::open(PanasonicCamera::with(|c| c.target = v)).unwrap()).pop().unwrap();
        assert_eq!([1, 2].map(of), ["pictures go to the camera's memory", "pictures go to the card and the camera's memory"]);
        let none = [(Dial::Shutter, u32::MAX), (Dial::Shutter, 0), (Dial::Shutter, SECONDS), (Dial::Shutter, 0x7FFF_FFFF), (Dial::Aperture, 0), (Dial::Iso, 0xFFFF_FFFE)];
        assert_eq!(none.map(|(d, v)| known(d, v)), [None; 6]);
    }

    #[test]
    fn one_that_gives_its_files_only_has_no_driver() {
        let e = super::super::open(PanasonicCamera::with(|c| c.bare = true)).err().unwrap();
        assert!(matches!(&e, Error::NoDriver(m) if m == "Panasonic DC-GH5"));
    }

    #[test]
    fn damaged_answers_are_errors() {
        for cut in (0..4000).step_by(7) {
            let _ = Panasonic::open(PanasonicCamera::with(|c| c.wire.cut = Some(cut))).and_then(|mut c| {
                c.settings()?;
                c.live_view(true)?;
                c.shoot()?;
                c.arrived()?.into_iter().try_for_each(|n| c.fetch(n).map(drop))
            });
        }
    }
}
