// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! An Olympus OM-D or an OM System under the computer's control (`docs/olympus.md`; never tried
//! on a camera yet). Its pictures go to its card, whose numbers it tells by its events: they are
//! read there, and never erased.
//!
//! The numbers and the order of the operations are libgphoto2's (LGPL-2.1-or-later,
//! `camlibs/ptp2`, by Marcus Meissner and others), the settings' values those of the cameras
//! recorded there.

use super::*;
use std::collections::BTreeSet;

/// The button: 3 fully pressed, 6 let go.
const BUTTON: u16 = 0x9481;
pub(super) const GET_LIVE_VIEW: u16 = 0x9484;
const GET_CHANGED: u16 = 0x9486;
const MOVE_FOCUS: u16 = 0x9487;
const GET_STORES: u16 = 0x1004;

const BATTERY: u16 = 0x5001;
const FOCUS_MODE: u16 = 0xD003;
/// Read only: its dial's.
const MODE: u16 = 0xD006;
const QUALITY: u16 = 0xD00D;
const RAW_ALONE: u32 = 0x20;
/// Who drives it: 1 the computer, 2 itself.
const CONTROL: u16 = 0xD052;
const COMPUTER: u32 = 1;
const ITSELF: u32 = 2;
/// The size of the live view, its width then its height, 16 bits each; 0: off.
const LIVE: u16 = 0xD06D;
const USUAL: u32 = 1024 << 16 | 768;
const LIVE_VIEW_OFF: u16 = 0xA00B;
const NO_CARD: u16 = 0x2013;
const NOT_READY: u16 = 0xA102;

/// A new object, by the older ones, the newer ones, and the standard.
const ADDED: [u16; 3] = [0xC002, 0xC102, 0x4002];

/// The longest a setting takes, and its passage under the computer's control.
const SOON: Duration = Duration::from_secs(3);
const CONTROLLED: Duration = Duration::from_secs(5);
/// The longest a picture takes to be there, beyond its exposure.
const COMES: Duration = Duration::from_secs(15);

const BULB: u32 = 0xFFFF_0000;

/// The ISO is one setting, or since the OM-1 another.
const ISOS: [u16; 2] = [0xD1C0, 0xD007];

/// What the value `v` of `dial` stands for; none: automatic, or bulb.
fn known(dial: Dial, v: u32) -> Option<u32> {
    match dial {
        // Tenths; 0: a lens without contacts.
        Dial::Aperture => (1..0xFFF0).contains(&v).then(|| v * 10),
        // Both numbers are told in tenths, most often.
        Dial::Shutter => match (v >> 16, v & 0xFFFF) {
            (0 | 0xFFFF, _) | (_, 0) => None,
            (n, d) if n % 10 == 0 && d % 10 == 0 => Some((n / 10) << 16 | (d / 10)),
            _ => Some(v),
        },
        Dial::Iso => (1..0xFFF0).contains(&v).then_some(v).or_else(|| (0x1_0000..0xFFFF_0000).contains(&v).then_some(v)),
    }
}

/// The values a setting can have: what is written, and what it stands for.
type Written = Vec<(u32, u32)>;

pub struct Olympus<B: Bus> {
    ptp: Ptp<B>,
    info: DeviceInfo,
    /// The settings changed and what they were, put back at the end.
    before: Before,
    live: bool,
    /// The objects told, not looked at yet, and all those that were: some are told twice.
    told: Vec<u32>,
    seen: BTreeSet<u32>,
    open: bool,
}

impl<B: Bus> Olympus<B> {
    /// Open a session: the camera obeys the computer until its end.
    pub fn open(bus: B) -> Result<Olympus<B>> {
        let (ptp, info) = present(bus)?;
        Olympus::start(ptp, info)
    }

    /// Whether `info` is of one that takes orders.
    pub(super) fn is(info: &DeviceInfo) -> bool {
        [BUTTON, GET_CHANGED].iter().all(|o| info.operations.contains(o))
    }

    /// [`Olympus::open`], once the camera has said what it is.
    pub(super) fn start(mut ptp: Ptp<B>, info: DeviceInfo) -> Result<Olympus<B>> {
        const WHAT: &str = "being driven from here";
        ptp.start()?;
        let mut c = Olympus { ptp, info, before: Before::default(), live: false, told: Vec::new(), seen: BTreeSet::new(), open: true };
        c.write(WHAT, CONTROL, &(COMPUTER as u16).to_le_bytes())?;
        if !c.until(CONTROLLED, |c| Ok(c.number(CONTROL)? == Some(COMPUTER)))? {
            return Err(Error::Refused { what: WHAT, code: NOT_READY });
        }
        // Those of its button from now on.
        c.news()?;
        Ok(c)
    }

    /// The description of `property`; none: it does not have it, or not now.
    fn about(&mut self, property: u16) -> Result<Option<Choices>> {
        match self.ptp.patiently("describing a setting", GET_DESCRIPTION, &[property.into()], None, SOON) {
            Ok(data) => Choices::parse(&data).map(Some),
            Err(Error::Refused { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn number(&mut self, property: u16) -> Result<Option<u32>> {
        Ok(self.about(property)?.map(|c| c.now))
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

    fn write(&mut self, what: &'static str, property: u16, value: &[u8]) -> Result<()> {
        self.ptp.patiently(what, SET_VALUE, &[property.into()], Some(value), SOON).map(drop)
    }

    /// Write a setting, and keep what it was to put it back at the end.
    fn change(&mut self, what: &'static str, property: u16, to: u32) -> Result<()> {
        let was = self.ptp.patiently(what, GET_VALUE, &[property.into()], None, SOON)?;
        let wide = was.len();
        // It is written back at the end: never a damaged one.
        if ![1, 2, 4].contains(&wide) {
            return Err(Error::Protocol(format!("{what}: a value of {wide} bytes")));
        }
        let value = &to.to_le_bytes()[..wide];
        if was == value {
            return Ok(());
        }
        let sent = self.write(what, property, value);
        self.before.keep_unless_refused(property, was, &sent);
        sent?;
        // It says so once it is made.
        if self.until(SOON, |c| Ok(c.number(property)? == Some(to)))? { Ok(()) } else { Err(Error::Refused { what, code: 0xA005 }) }
    }

    /// Refused, the session goes on: its settings tell how it is.
    fn try_change(&mut self, what: &'static str, property: u16, to: u32) -> Result<()> {
        match self.change(what, property, to) {
            Err(Error::Refused { .. }) => Ok(()),
            other => other,
        }
    }

    /// The setting of `dial`, and how it is.
    fn dial(&mut self, dial: Dial) -> Result<Option<(u16, Choices)>> {
        let all: &[u16] = match dial {
            Dial::Aperture => &[0xD002],
            Dial::Shutter => &[0xD01C],
            Dial::Iso => &ISOS,
        };
        for &property in all {
            if let Some(c) = self.about(property)? {
                return Ok(Some((property, c)));
            }
        }
        Ok(None)
    }

    /// The choices of `dial`, its setting, and what it writes for them.
    fn values(&mut self, dial: Dial) -> Result<Option<(Choices, u16, Written)>> {
        let Some((property, c)) = self.dial(dial)? else { return Ok(None) };
        let mut all = Written::new();
        for v in c.all {
            if let Some(k) = known(dial, v).filter(|k| all.iter().all(|a| a.1 != *k)) {
                all.push((v, k));
            }
        }
        let now = known(dial, c.now);
        // Without contacts, a lens has no aperture to tell.
        let free = c.free && !all.is_empty() && (now.is_some() || dial != Dial::Aperture);
        Ok(Some((Choices { now: now.unwrap_or(if dial == Dial::Shutter { BULB } else { 0 }), free, all: all.iter().map(|a| a.1).collect() }, property, all)))
    }

    /// The events come since the last time.
    fn news(&mut self) -> Result<()> {
        /// More than a burst of them.
        const MOST: usize = 500;
        for _ in 0..MOST {
            let Some((code, of)) = self.ptp.event()? else { break };
            if ADDED.contains(&code) && of != 0 && self.seen.insert(of) {
                self.told.push(of);
            }
        }
        Ok(())
    }

    /// Whether a card is in it. Where none is, its stores have no number, or one that ends by 0.
    fn has_card(&mut self) -> Result<bool> {
        match self.ptp.run(GET_STORES, &[], None)? {
            (OK, data) => {
                let mut r = Reader(&data);
                let n = r.u32()?;
                Ok((0..n).map(|_| r.u32()).collect::<Result<Vec<_>>>()?.iter().any(|s| s & 0xFFFF != 0))
            }
            _ => Ok(true),
        }
    }

    /// The focus from here; it would focus at each release otherwise.
    fn by_hand(&mut self) -> Result<()> {
        self.try_change("focusing by hand", FOCUS_MODE, 1)
    }

    fn put_back(&mut self) -> Result<()> {
        const WHAT: &str = "putting its settings back";
        let mut refused = Ok(());
        go_on(&mut refused, self.live_view(false))?;
        for (property, was) in self.before.take() {
            let written = self.write(WHAT, property, &was);
            go_on(&mut refused, written)?;
        }
        // Its buttons again: even if a program stopped short had taken them.
        let given = self.write(WHAT, CONTROL, &(ITSELF as u16).to_le_bytes());
        go_on(&mut refused, given)?;
        let back = self.until(SOON, |c| Ok(c.number(CONTROL)? != Some(COMPUTER))).map(drop);
        go_on(&mut refused, back)?;
        go_on(&mut refused, self.ptp.ask("ending the session", CLOSE_SESSION, &[], None).map(drop))?;
        refused
    }

    fn end(&mut self) -> Result<()> {
        if std::mem::take(&mut self.open) { self.put_back() } else { Ok(()) }
    }
}

impl<B: Bus> Tethered for Olympus<B> {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn can_shoot(&self) -> bool {
        Olympus::<B>::is(&self.info)
    }

    /// Its magnifier's operation is known by its number only: not offered.
    fn abilities(&self) -> Abilities {
        let has = |o| self.info.operations.contains(&o);
        Abilities { live_view: has(GET_LIVE_VIEW), magnifier: false, focus: has(MOVE_FOCUS).then_some(Steps::SIZES) }
    }

    fn settings(&mut self) -> Result<Vec<Setting>> {
        let mut all = Vec::new();
        if let Some(v) = self.number(BATTERY)?.filter(|v| *v <= 100) {
            all.push(Setting { name: "battery", value: format!("{v}%") });
        }
        if let Some(v) = self.number(MODE)? {
            all.push(Setting { name: "mode", value: mode(v as u16) });
        }
        for (dial, name) in [(Dial::Shutter, "shutter"), (Dial::Aperture, "aperture"), (Dial::Iso, "ISO")] {
            if let Some((c, ..)) = self.values(dial)? {
                all.push(Setting { name, value: if c.now == 0 { if dial == Dial::Iso { "automatic" } else { "not told by the lens" }.into() } else { dial.told(c.now) } });
                if dial == Dial::Iso {
                    all.push(Setting { name: AUTO_ISO_NAME, value: if c.now == 0 { "on" } else { "off" }.into() });
                }
            }
        }
        if let Some(v) = self.number(FOCUS_MODE)? {
            let value = match v {
                1 => "manual".into(),
                2 => "AF-S".into(),
                0x8002 => "AF-C".into(),
                0x8001 => "AF-S, then by hand".into(),
                0x8004 => "manual, at a distance kept".into(),
                v => format!("{v:#06x}"),
            };
            all.push(Setting { name: "focus", value });
        }
        all.push(Setting { name: "pictures go to", value: "the card".into() });
        Ok(all)
    }

    /// Nothing: no other place than its card is known.
    fn to_memory(&mut self) -> Result<()> {
        Ok(())
    }

    fn raw_only(&mut self) -> Result<()> {
        if self.about(QUALITY)?.is_some_and(|c| c.all.contains(&RAW_ALONE)) { self.try_change("asking for raw files", QUALITY, RAW_ALONE) } else { Ok(()) }
    }

    /// Its mode is its dial's: `settings` tells it, M is to be set there.
    fn take_control(&mut self) -> Result<()> {
        self.by_hand()?;
        // An automatic ISO would undo the exposure.
        if let Some((iso, ..)) = self.values(Dial::Iso)?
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

    fn unsure(&self) -> &'static [(u16, &'static str)] {
        &[(CONTROL, "driven by the computer"), (LIVE, "size of the live view"), (0xD0CF, "magnifier"), (0xD0DC, "pictures go to"), (0xD009, "drive"), (0xD058, "pictures left on the card"), (0xD126, "on the second card"), (0xD12F, "battery"), (QUALITY, "files")]
    }

    fn raw(&mut self, property: u16) -> Result<String> {
        self.ptp.raw(property)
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
        let (c, property, all) = self.values(dial)?.ok_or_else(refused)?;
        if c.now == to {
            return Ok(());
        }
        let v = all.iter().find(|a| a.1 == to).ok_or_else(refused)?.0;
        self.change(dial.what(), property, v)
    }

    fn live_view(&mut self, on: bool) -> Result<()> {
        const WHAT: &str = "live view";
        if on && !self.live {
            let sizes = self.about(LIVE)?.ok_or(Error::Refused { what: WHAT, code: 0x200A })?.all;
            let size = if sizes.is_empty() || sizes.contains(&USUAL) { USUAL } else { sizes.into_iter().max().unwrap_or(USUAL) };
            self.by_hand()?;
            self.change(WHAT, LIVE, size)?;
            self.live = true;
            if !self.until(SOON, |c| Ok(c.seen()?.is_some()))? {
                self.live_view(false)?;
                return Err(Error::Refused { what: WHAT, code: NOT_READY });
            }
        } else if !on && self.live {
            self.live = false;
            return self.change(WHAT, LIVE, 0);
        }
        Ok(())
    }

    fn seen(&mut self) -> Result<Option<View>> {
        const WHAT: &str = "live view";
        if !self.live {
            return Err(Error::Refused { what: WHAT, code: LIVE_VIEW_OFF });
        }
        let data = match self.ptp.run(GET_LIVE_VIEW, &[1], None)? {
            (OK, data) => data,
            (BUSY, _) => return Ok(None),
            (code, _) => return Err(Error::Refused { what: WHAT, code }),
        };
        // Almost nothing, until the first one.
        Ok(picture_at(&data).map(|at| View::of_middle(data[at..].to_vec(), 0)))
    }

    fn magnify(&mut self, wide: Option<u32>) -> Result<()> {
        if wide.is_none() { Ok(()) } else { Err(Error::Refused { what: "magnifying the live view", code: 0x2005 }) }
    }

    /// The end of its travel is not told.
    fn move_focus(&mut self, steps: i32) -> Result<bool> {
        const WHAT: &str = "moving the focus";
        /// Its three sizes.
        const SIZES: [u32; 3] = [0x03, 0x0E, 0x3C];
        if !self.live {
            return Err(Error::Refused { what: WHAT, code: LIVE_VIEW_OFF });
        }
        let way = if steps < 0 { 1 } else { 2 };
        for size in Steps::sizes(steps) {
            self.ptp.patiently(WHAT, MOVE_FOCUS, &[way, SIZES[size]], None, SOON)?;
            self.ptp.bus.sleep(PAUSE);
        }
        Ok(true)
    }

    /// Not asked: it would take the focus back from the computer.
    fn autofocus(&mut self) -> Result<()> {
        Err(Error::Refused { what: "focusing", code: 0xA002 })
    }

    fn shoot(&mut self) -> Result<()> {
        const WHAT: &str = "releasing the shutter";
        self.by_hand()?;
        // One of its button before is not this one's: told later, it does not end the wait.
        self.news()?;
        let before = self.told.len();
        let pressed = self.ptp.patiently(WHAT, BUTTON, &[3], None, SOON);
        // Never left pressed.
        let up = self.ptp.patiently(WHAT, BUTTON, &[6], None, SOON);
        pressed.and(up)?;
        // What changed by it: read, as libgphoto2 does, for the camera to go on.
        self.ptp.run(GET_CHANGED, &[], None)?;
        // Without a card, nothing would come.
        let card = self.has_card()?;
        let time = self.values(Dial::Shutter)?.and_then(|v| Dial::Shutter.number(v.0.now)).unwrap_or(0.0);
        // A long exposure may be followed by a dark one as long.
        let limit = if card { COMES } else { SOON } + Duration::from_secs_f64(2.0 * time);
        let came = self.until(limit, |c| {
            c.news()?;
            Ok(c.told.len() > before)
        })?;
        if came || card { Ok(()) } else { Err(Error::Refused { what: WHAT, code: NO_CARD }) }
    }

    fn arrived(&mut self) -> Result<Vec<u32>> {
        self.news()?;
        self.ptp.pictures(&mut self.told)
    }

    fn fetch(&mut self, number: u32) -> Result<Picture> {
        self.ptp.picture(number, SOON)
    }

    /// It stays on the card.
    fn saved(&mut self, _: u32) -> Result<bool> {
        Ok(false)
    }

    fn close(&mut self) -> Result<()> {
        self.end()
    }
}

impl<B: Bus> Drop for Olympus<B> {
    fn drop(&mut self) {
        let _ = self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::super::simulator::{OlympusCamera, ORF};
    use super::*;

    fn told(c: &mut Olympus<OlympusCamera>) -> Vec<String> {
        c.settings().unwrap().into_iter().map(|s| format!("{} {}", s.name, s.value)).collect()
    }

    /// As it was before the session, the computer no longer driving it.
    fn all_back(c: &Olympus<OlympusCamera>) {
        assert!(!c.ptp.bus.session);
        assert_eq!(c.ptp.bus.settings, OlympusCamera::default().settings);
    }

    #[test]
    fn what_a_camera_says_of_itself() {
        let mut c = Olympus::open(OlympusCamera::default()).unwrap();
        assert_eq!((c.info().maker.as_str(), c.info().model.as_str()), ("OLYMPUS", "E-M1MarkIII"));
        assert!(c.can_shoot());
        assert_eq!(c.abilities(), Abilities { live_view: true, magnifier: false, focus: Some(Steps::SIZES) });
        assert_eq!(told(&mut c), ["battery 80%", "mode M", "shutter 1/60 s", "aperture f/5.6", "ISO automatic", "automatic ISO on", "focus AF-S", "pictures go to the card"]);
        assert_eq!(c.ptp.bus.written, [u32::from(CONTROL)], "nothing else was changed to know it");
        assert!(c.raw(0xD0DC).unwrap().starts_with("2 (free) of [3, 2, 1]"));
        c.close().unwrap();
        all_back(&c);
    }

    #[test]
    fn pictures_are_read_from_the_card_and_stay_there() {
        let mut c = Olympus::open(OlympusCamera::default()).unwrap();
        c.to_memory().unwrap();
        // By its button first: it is not taken for the one asked.
        c.ptp.bus.press();
        c.shoot().unwrap();
        let all = c.arrived().unwrap();
        assert_eq!(all.len(), 4, "raw files and JPEGs, neither the folder nor twice the same");
        assert!(c.arrived().unwrap().is_empty());
        let p = c.fetch(all[2]).unwrap();
        assert_eq!((p.info.name.as_str(), p.data.len()), ("P1010002.ORF", ORF));
        assert!(!c.saved(all[2]).unwrap(), "its place is not freed");
        assert_eq!(c.fetch(all[2]).unwrap().data, p.data);
        c.raw_only().unwrap();
        c.shoot().unwrap();
        assert_eq!(c.arrived().unwrap().len(), 1);
        assert_eq!(c.ptp.bus.pictures.len(), 5);
        assert!(c.ptp.bus.pressed.is_empty());
        c.close().unwrap();
        all_back(&c);
    }

    #[test]
    fn the_exposure_is_set_from_here_then_put_back() {
        let mut c = Olympus::open(OlympusCamera::default()).unwrap();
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

    /// Since the OM-1, the ISO has another number.
    #[test]
    fn an_om_system() {
        let mut c = Olympus::open(OlympusCamera::om_1()).unwrap();
        assert_eq!(c.info().maker, "OMSYSTEM");
        c.take_control().unwrap();
        c.set(Dial::Iso, 102_400).unwrap();
        assert_eq!(c.choices(Dial::Iso).unwrap().now, 102_400);
        c.shoot().unwrap();
        assert_eq!(c.arrived().unwrap().len(), 2);
        c.close().unwrap();
        assert_eq!(c.ptp.bus.settings, OlympusCamera::om_1().settings);
    }

    #[test]
    fn its_dial_decides_of_the_mode() {
        let mut c = Olympus::open(OlympusCamera::with(|c| _ = c.settings.insert(MODE.into(), 3))).unwrap();
        c.take_control().unwrap();
        assert_eq!(told(&mut c)[1], "mode A");
        assert!(!c.choices(Dial::Shutter).unwrap().free);
        assert!(matches!(c.set(Dial::Shutter, 2 << 16 | 1), Err(Error::Refused { code: 0x200F, .. })));
    }

    #[test]
    fn without_a_card_it_is_told() {
        for stores in [vec![], vec![0x0001_0000]] {
            let mut c = Olympus::open(OlympusCamera::with(|c| c.stores = stores)).unwrap();
            assert!(c.shoot().unwrap_err().to_string().contains("it has no card"));
            assert!(c.arrived().unwrap().is_empty() && c.ptp.bus.pressed.is_empty());
        }
        // There is one, and nothing came all the same.
        let mut c = Olympus::open(OlympusCamera::with(|c| c.blurred = true)).unwrap();
        c.shoot().unwrap();
        assert!(c.arrived().unwrap().is_empty());
    }

    #[test]
    fn the_focus_moves_in_live_view() {
        let mut c = Olympus::open(OlympusCamera::default()).unwrap();
        assert!(matches!(c.seen(), Err(Error::Refused { code: LIVE_VIEW_OFF, .. })) && matches!(c.move_focus(1), Err(Error::Refused { code: LIVE_VIEW_OFF, .. })));
        c.live_view(true).unwrap();
        assert_eq!(c.ptp.bus.settings[&LIVE.into()], USUAL);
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
    fn a_live_view_that_never_comes_leaves_the_rest() {
        let mut c = Olympus::open(OlympusCamera::with(|c| c.asleep = u32::MAX)).unwrap();
        assert!(matches!(c.live_view(true), Err(Error::Refused { code: NOT_READY, .. })));
        assert_eq!(c.ptp.bus.settings[&LIVE.into()], 0);
        c.shoot().unwrap();
        assert_eq!(c.arrived().unwrap().len(), 2);
        c.close().unwrap();
        all_back(&c);
    }

    #[test]
    fn one_that_wakes_up_or_does_not() {
        assert!(Olympus::open(OlympusCamera::with(|c| c.occupied = 4)).is_ok());
        let mut bus = OlympusCamera::with(|c| c.deaf = true);
        assert!(matches!(Olympus::open(&mut bus).err(), Some(Error::Refused { code: NOT_READY, .. })));
        assert!(!bus.session, "given back all the same");
    }

    #[test]
    fn a_change_without_an_answer_is_put_back() {
        let mut c = Olympus::open(OlympusCamera::with(|c| c.silent = Some(QUALITY.into()))).unwrap();
        assert!(matches!(c.raw_only(), Err(Error::Timeout)));
        assert_eq!(c.ptp.bus.settings[&QUALITY.into()], RAW_ALONE, "made all the same");
        c.close().unwrap();
        all_back(&c);
    }

    #[test]
    fn modes_in_words() {
        let of = |v: u32| {
            let mut c = Olympus::open(OlympusCamera::with(|c| _ = c.settings.insert(FOCUS_MODE.into(), v))).unwrap();
            c.settings().unwrap().into_iter().find(|s| s.name == "focus").unwrap().value
        };
        assert_eq!([1, 2, 0x8002, 0x8001, 0x8004, 9].map(of), ["manual", "AF-S", "AF-C", "AF-S, then by hand", "manual, at a distance kept", "0x0009"]);
        assert_eq!([(Dial::Shutter, 0xFFFF_FFFC), (Dial::Aperture, 0), (Dial::Iso, 0xFFFD), (Dial::Iso, u32::MAX)].map(|(d, v)| known(d, v)), [None; 4]);
    }

    #[test]
    fn one_without_these_operations_has_no_driver() {
        let e = super::super::open(OlympusCamera::with(|c| c.bare = true)).err().unwrap();
        assert!(matches!(&e, Error::NoDriver(m) if m == "OLYMPUS E-M1MarkIII"));
    }

    #[test]
    fn damaged_answers_are_errors() {
        for cut in (0..4000).step_by(7) {
            let _ = Olympus::open(OlympusCamera::with(|c| c.wire.cut = Some(cut))).and_then(|mut c| {
                c.live_view(true)?;
                c.shoot()?;
                c.arrived()?.into_iter().try_for_each(|n| c.fetch(n).map(drop))
            });
        }
    }
}
