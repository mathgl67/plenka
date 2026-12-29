// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A Nikon: its pictures go to its own memory while the session lasts, whether it is
//! released from here or by its button, and are read from there. Nothing is ever erased:
//! the operation that does it is not here.

use super::data::{Choices, Reader, View};
use super::*;

const GET_DEVICE_INFO: u16 = 0x1001;
const OPEN_SESSION: u16 = 0x1002;
const CLOSE_SESSION: u16 = 0x1003;
const GET_OBJECT_INFO: u16 = 0x1008;
const GET_OBJECT: u16 = 0x1009;
const GET_DESCRIPTION: u16 = 0x1014;
const GET_VALUE: u16 = 0x1015;
const SET_VALUE: u16 = 0x1016;
/// Nikon's own: its settings beyond the standard's, the events since the last time, whether it is ready, the release.
const GET_OWN_SETTINGS: u16 = 0x90CA;
const GET_EVENTS: u16 = 0x90C7;
const DEVICE_READY: u16 = 0x90C8;
const CAPTURE: u16 = 0x9207;
/// Whether the computer, not the dials, has the settings.
const CONTROL: u16 = 0x90C2;
const AUTOFOCUS: u16 = 0x90C1;
const START_LIVE_VIEW: u16 = 0x9201;
const END_LIVE_VIEW: u16 = 0x9202;
const GET_LIVE_VIEW: u16 = 0x9203;
const MOVE_FOCUS: u16 = 0x9204;

const EXPOSURE_MODE: u16 = 0x500E;
const MANUAL: [u8; 2] = [1, 0];
const QUALITY: u16 = 0x5004;
const MAGNIFIER: u16 = 0xD1A3;

/// Where the pictures go: 0 the card, 1 the camera's memory.
const RECORDING_MEDIA: u16 = 0xD10B;
const MEMORY: u8 = 1;

const ADDED_IN_MEMORY: u16 = 0xC101;
/// The number of the picture in memory, for a camera that does not tell it.
const IN_MEMORY: u32 = 0xFFFF_0001;

/// For [`CAPTURE`]: released without focusing, the film being focused by hand.
const NO_FOCUS: u32 = 0xFFFF_FFFF;

/// The longest exposure waited for, and its writing.
const LONGEST: Duration = Duration::from_secs(90);

/// The longest a setting or the lens takes.
const SOON: Duration = Duration::from_secs(10);

/// A picture out of the camera.
pub struct Picture {
    pub info: ObjectInfo,
    pub data: Vec<u8>,
}

/// A setting of the camera, in words.
#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    pub name: &'static str,
    pub value: String,
}

/// What makes the exposure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dial {
    Aperture,
    Shutter,
    Iso,
}

impl Dial {
    fn property(self) -> u16 {
        match self {
            Dial::Aperture => 0x5007,
            Dial::Shutter => 0xD100,
            Dial::Iso => 0x500F,
        }
    }

    fn what(self) -> &'static str {
        match self {
            Dial::Aperture => "setting the aperture",
            Dial::Shutter => "setting the shutter speed",
            Dial::Iso => "setting the ISO",
        }
    }

    /// The f-number, the seconds or the ISO that `value` stands for; none: bulb.
    pub fn number(self, value: u32) -> Option<f64> {
        match self {
            Dial::Aperture => Some(f64::from(value) / 100.0),
            Dial::Iso => Some(value.into()),
            Dial::Shutter => match (value >> 16, value & 0xFFFF) {
                (0xFFFF, _) | (_, 0) => None,
                (n, d) => Some(f64::from(n) / f64::from(d)),
            },
        }
    }

    pub fn told(self, value: u32) -> String {
        match self {
            Dial::Aperture => format!("f/{}", f64::from(value) / 100.0),
            Dial::Shutter => shutter(value >> 16, value & 0xFFFF),
            Dial::Iso => value.to_string(),
        }
    }
}

pub struct Nikon<B: Bus> {
    ptp: Ptp<B>,
    info: DeviceInfo,
    /// The settings changed and what they were, put back at the end.
    before: Vec<(u16, Vec<u8>)>,
    controlled: bool,
    live: bool,
    open: bool,
}

impl<B: Bus> Nikon<B> {
    /// Open a session; no setting is changed.
    pub fn open(bus: B) -> Result<Nikon<B>> {
        let mut ptp = Ptp { bus, transaction: 0 };
        let mut info = DeviceInfo::parse(&ptp.ask("its description", GET_DEVICE_INFO, &[], None)?)?;
        // The session is opened by the transaction 0.
        ptp.transaction = 0;
        match ptp.run(OPEN_SESSION, &[1], None)?.0 {
            // One left by a program stopped short.
            OK | SESSION_OPEN => {}
            code => return Err(Error::Refused { what: "opening a session", code }),
        }
        ptp.transaction = ptp.transaction.max(1);
        if info.operations.contains(&GET_OWN_SETTINGS) {
            let own = ptp.ask("listing its settings", GET_OWN_SETTINGS, &[], None)?;
            info.properties.extend(Reader(&own).codes()?);
        }
        Ok(Nikon { ptp, info, before: Vec::new(), controlled: false, live: false, open: true })
    }

    pub fn info(&self) -> &DeviceInfo {
        &self.info
    }

    /// Whether it has the operations that [`Nikon::shoot`] and [`Nikon::arrived`] take.
    pub fn can_shoot(&self) -> bool {
        [GET_EVENTS, DEVICE_READY, CAPTURE].iter().all(|o| self.info.operations.contains(o)) && self.info.properties.contains(&RECORDING_MEDIA)
    }

    fn value(&mut self, property: u16) -> Result<Vec<u8>> {
        self.ptp.ask("reading a setting", GET_VALUE, &[property.into()], None)
    }

    /// Write a setting, and keep what it was to put it back at the end.
    fn change(&mut self, what: &'static str, property: u16, to: &[u8]) -> Result<()> {
        let was = self.value(property)?;
        // It is written back at the end: never a damaged one.
        if was.len() != to.len() {
            return Err(Error::Protocol(format!("{what}: a value of {} bytes", was.len())));
        }
        if was == to {
            return Ok(());
        }
        self.ptp.ask(what, SET_VALUE, &[property.into()], Some(to))?;
        if !self.before.iter().any(|(p, _)| *p == property) {
            self.before.push((property, was));
        }
        Ok(())
    }

    /// The settings that matter to photograph a film; those it does not have are left out.
    pub fn settings(&mut self) -> Result<Vec<Setting>> {
        type Told = fn(&mut Reader) -> Result<String>;
        let known: [(u16, &'static str, Told); 7] = [
            (0x5001, "battery", |r| Ok(format!("{}%", r.u8()?))),
            (EXPOSURE_MODE, "mode", |r| Ok(match r.u16()? {
                1 => "M".into(),
                2 => "P".into(),
                3 => "A".into(),
                4 => "S".into(),
                v => format!("{v:#06x}"),
            })),
            (Dial::Shutter.property(), "shutter", |r| Ok(Dial::Shutter.told(r.u32()?))),
            (Dial::Aperture.property(), "aperture", |r| Ok(Dial::Aperture.told(r.u16()?.into()))),
            (Dial::Iso.property(), "ISO", |r| Ok(Dial::Iso.told(r.u16()?.into()))),
            (0x500A, "focus", |r| Ok(match r.u16()? {
                1 => "manual".into(),
                0x8010 => "AF-S".into(),
                0x8011 => "AF-C".into(),
                0x8012 => "AF-A".into(),
                v => format!("{v:#06x}"),
            })),
            (RECORDING_MEDIA, "pictures go to", |r| Ok(match r.u8()? {
                0 => "the card".into(),
                MEMORY => "the camera's memory".into(),
                v => format!("{v}"),
            })),
        ];
        let mut all = Vec::new();
        for (code, name, told) in known {
            if self.info.properties.contains(&code) {
                let value = self.value(code)?;
                all.push(Setting { name, value: told(&mut Reader(&value))? });
            }
        }
        Ok(all)
    }

    /// From now on the pictures go to the camera's memory, those of its button too.
    pub fn to_memory(&mut self) -> Result<()> {
        self.change("sending the pictures to its memory", RECORDING_MEDIA, &[MEMORY])
    }

    /// From now on raw files alone, not the JPEGs beside them; nothing if the camera has no
    /// such choice.
    pub fn raw_only(&mut self) -> Result<()> {
        const RAW: u8 = 4;
        if !self.info.properties.contains(&QUALITY) {
            return Ok(());
        }
        let c = Choices::parse(&self.ptp.ask("describing a setting", GET_DESCRIPTION, &[QUALITY.into()], None)?)?;
        if c.all.contains(&RAW.into()) { self.change("asking for raw files", QUALITY, &[RAW]) } else { Ok(()) }
    }

    /// Take the exposure over from the camera's dials: mode M whatever its mode dial says,
    /// until the end of the session. On M already, nothing: its dials stay usable.
    pub fn take_control(&mut self) -> Result<()> {
        const WHAT: &str = "giving its settings to the computer";
        if self.value(EXPOSURE_MODE)? == MANUAL {
            return Ok(());
        }
        if !self.controlled {
            self.ptp.ask(WHAT, CONTROL, &[1], None)?;
            self.controlled = true;
        }
        self.change(WHAT, EXPOSURE_MODE, &MANUAL)
    }

    /// What `dial` is on, and what it can be on with this lens and in this mode.
    pub fn choices(&mut self, dial: Dial) -> Result<Choices> {
        Choices::parse(&self.ptp.ask("describing a setting", GET_DESCRIPTION, &[dial.property().into()], None)?)
    }

    /// Put `dial` on one of its [`Choices`]; the exposure must have been taken over.
    pub fn set(&mut self, dial: Dial, to: u32) -> Result<()> {
        let bytes = to.to_le_bytes();
        self.change(dial.what(), dial.property(), &bytes[..if dial == Dial::Shutter { 4 } else { 2 }])?;
        self.ptp.while_busy(dial.what(), DEVICE_READY, SOON)?;
        let now = self.choices(dial)?.now;
        if now != to {
            return Err(Error::Protocol(format!("{}: on {} still", dial.what(), dial.told(now))));
        }
        Ok(())
    }

    /// Show what the lens sees, the mirror up: needed to move the focus.
    pub fn live_view(&mut self, on: bool) -> Result<()> {
        const WHAT: &str = "live view";
        if on != self.live {
            self.ptp.ask(WHAT, if on { START_LIVE_VIEW } else { END_LIVE_VIEW }, &[], None)?;
            self.live = on;
            self.ptp.while_busy(WHAT, DEVICE_READY, SOON)?;
        }
        Ok(())
    }

    /// What the lens sees now, if the camera shows it at this moment; live view must be on.
    pub fn seen(&mut self) -> Result<Option<View>> {
        View::parse(self.ptp.ask("live view", GET_LIVE_VIEW, &[], None)?)
    }

    /// The camera's magnifier on its live view: a part `wide` pixels of the picture wide, or
    /// the nearest it has; none: the whole picture. The next [`View`]s tell what they show.
    pub fn magnify(&mut self, wide: Option<u32>) -> Result<()> {
        // Its levels, with the width each shows of a D750's 6016 pixels.
        const LEVELS: [(u8, u32); 4] = [(3, 1920), (5, 960), (6, 640), (7, 320)];
        let level = wide.map_or(0, |w| LEVELS.iter().min_by_key(|l| l.1.abs_diff(w)).unwrap().0);
        self.ptp.ask("magnifying the live view", SET_VALUE, &[MAGNIFIER.into()], Some(&[level])).map(drop)
    }

    /// Move the focus by `steps` of the lens' motor, away from the camera if positive; live
    /// view must be on. `false`: the lens is at the end of its travel.
    pub fn move_focus(&mut self, steps: i32) -> Result<bool> {
        const WHAT: &str = "moving the focus";
        const AT_THE_END: u16 = 0xA00C;
        if steps == 0 {
            return Ok(true);
        }
        let way = if steps < 0 { 1 } else { 2 };
        let code = match self.ptp.run(MOVE_FOCUS, &[way, steps.unsigned_abs().min(32767)], None)?.0 {
            OK => self.ptp.while_busy(WHAT, DEVICE_READY, SOON).err(),
            code => Some(Error::Refused { what: WHAT, code }),
        };
        match code {
            None => Ok(true),
            Some(Error::Refused { code: AT_THE_END, .. }) => Ok(false),
            Some(e) => Err(e),
        }
    }

    /// Let the camera focus by itself.
    pub fn autofocus(&mut self) -> Result<()> {
        const WHAT: &str = "focusing";
        self.ptp.ask(WHAT, AUTOFOCUS, &[], None)?;
        self.ptp.while_busy(WHAT, DEVICE_READY, SOON)
    }

    /// Release the shutter, without focusing; the pictures then come by [`Nikon::arrived`].
    pub fn shoot(&mut self) -> Result<()> {
        const WHAT: &str = "releasing the shutter";
        self.to_memory()?;
        self.ptp.ask(WHAT, CAPTURE, &[NO_FOCUS, MEMORY.into()], None)?;
        self.ptp.while_busy(WHAT, DEVICE_READY, LONGEST)
    }

    /// The pictures come in memory since the last time: their numbers.
    pub fn arrived(&mut self) -> Result<Vec<u32>> {
        let data = match self.ptp.run(GET_EVENTS, &[], None)? {
            (OK, data) => data,
            (BUSY, _) => return Ok(Vec::new()),
            (code, _) => return Err(Error::Refused { what: "asking what is new", code }),
        };
        let mut r = Reader(&data);
        let mut all = Vec::new();
        for _ in 0..r.u16()? {
            let (event, of) = (r.u16()?, r.u32()?);
            if event == ADDED_IN_MEMORY {
                all.push(if of == 0 { IN_MEMORY } else { of });
            }
        }
        Ok(all)
    }

    /// Read the picture `number`: the camera then frees its place in memory. One never read
    /// is told again by the next session.
    pub fn fetch(&mut self, number: u32) -> Result<Picture> {
        let info = ObjectInfo::parse(&self.ptp.ask("describing the picture", GET_OBJECT_INFO, &[number], None)?)?;
        let data = self.ptp.ask("sending the picture", GET_OBJECT, &[number], None)?;
        if data.is_empty() || info.size as usize != data.len() {
            return Err(Error::Protocol(format!("{} bytes of a picture of {}", data.len(), info.size)));
        }
        Ok(Picture { info, data })
    }

    /// Put the setting changed back and end the session.
    pub fn close(mut self) -> Result<()> {
        self.end()
    }

    fn end(&mut self) -> Result<()> {
        if !std::mem::take(&mut self.open) {
            return Ok(());
        }
        let mut back = self.live_view(false);
        // The last changed first: the mode after what it allowed to set.
        for (property, was) in std::mem::take(&mut self.before).into_iter().rev() {
            back = back.and(self.ptp.ask("putting its settings back", SET_VALUE, &[property.into()], Some(&was)).map(drop));
        }
        if std::mem::take(&mut self.controlled) {
            back = back.and(self.ptp.ask("giving its settings back", CONTROL, &[0], None).map(drop));
        }
        self.ptp.ask("ending the session", CLOSE_SESSION, &[], None)?;
        back
    }
}

impl<B: Bus> Drop for Nikon<B> {
    fn drop(&mut self) {
        let _ = self.end();
    }
}

/// An exposure time given as a fraction.
fn shutter(over: u32, under: u32) -> String {
    match (over, under) {
        (0xFFFF, _) => "bulb, or by the flash".into(),
        (_, 0) => "?".into(),
        (n, 1) => format!("{n} s"),
        (1, d) => format!("1/{d} s"),
        (n, d) => format!("{} s", (f64::from(n) / f64::from(d) * 10.0).round() / 10.0),
    }
}

#[cfg(test)]
mod tests {
    use super::super::simulator::{Camera, NEF};
    use super::*;

    #[test]
    fn what_a_camera_says_of_itself() {
        let mut c = Nikon::open(Camera::default()).unwrap();
        assert_eq!((c.info().maker.as_str(), c.info().model.as_str()), ("Nikon Corporation", "D750"));
        assert!(c.can_shoot());
        let all: Vec<String> = c.settings().unwrap().iter().map(|s| format!("{} {}", s.name, s.value)).collect();
        assert_eq!(all, ["battery 80%", "mode A", "shutter 1/40 s", "aperture f/3.2", "ISO 100", "focus AF-S", "pictures go to the card"]);
        // Nothing was changed to know it.
        assert!(!c.ptp.bus.changed);
    }

    #[test]
    fn a_picture_taken_from_here_and_one_by_the_button() {
        let mut c = Nikon::open(Camera::default()).unwrap();
        c.shoot().unwrap();
        c.ptp.bus.press();
        let all = c.arrived().unwrap();
        assert_eq!(all, [0x2F00_0001, 0x0F00_0002, 0x2F00_0003, 0x0F00_0004]);
        assert!(c.arrived().unwrap().is_empty());
        let raw = c.fetch(all[1]).unwrap();
        assert_eq!((raw.info.name.as_str(), raw.info.taken.as_str()), ("DSC_0000.NEF", "20261229T184502"));
        assert_eq!(raw.data, vec![0xA5; NEF]);
        // Its place is free.
        assert!(matches!(c.fetch(all[1]), Err(Error::Refused { code: 0x2009, .. })));
        assert_eq!(c.ptp.bus.media, MEMORY);
        c.end().unwrap();
        assert_eq!((c.ptp.bus.media, c.ptp.bus.session), (0, false));
    }

    #[test]
    fn a_session_left_open_is_taken_up_and_a_refusal_told() {
        let mut c = Nikon::open(Camera::with(|c| (c.session, c.refuse) = (true, Some((CAPTURE, 0xA004))))).unwrap();
        let e = c.shoot().unwrap_err().to_string();
        assert!(e.starts_with("releasing the shutter: the camera refused, not in its present state"), "{e}");
        // Usable after it, and put back.
        c.settings().unwrap();
        c.end().unwrap();
        assert_eq!(c.ptp.bus.media, 0);
    }

    #[test]
    fn damaged_answers_are_errors() {
        for cut in 0..400 {
            let _ = Nikon::open(Camera::with(|c| c.cut = Some(cut))).and_then(|mut c| {
                c.shoot()?;
                c.arrived()?.into_iter().try_for_each(|n| c.fetch(n).map(drop))
            });
        }
        assert!(DeviceInfo::parse(&[0xFF; 40]).is_err() && ObjectInfo::parse(&[0; 20]).is_err());
    }

    #[test]
    fn the_exposure_is_set_from_here_then_put_back() {
        let mut c = Nikon::open(Camera::default()).unwrap();
        // In mode A, the camera chooses the time.
        assert!(matches!(c.set(Dial::Shutter, 1 << 16 | 60), Err(Error::Refused { code: 0xA005, .. })));
        c.take_control().unwrap();
        c.set(Dial::Shutter, 10 << 16 | 25).unwrap();
        c.set(Dial::Aperture, 800).unwrap();
        c.set(Dial::Aperture, 560).unwrap();
        c.set(Dial::Iso, 200).unwrap();
        let all: Vec<String> = c.settings().unwrap().into_iter().map(|s| s.value).collect();
        assert_eq!(all[1..5], ["M", "0.4 s", "f/5.6", "200"]);
        let choices = c.choices(Dial::Shutter).unwrap();
        assert_eq!((choices.now, choices.free, choices.all.len()), (10 << 16 | 25, true, 5));
        assert_eq!(choices.all.iter().map(|&v| Dial::Shutter.number(v)).next_back(), Some(None), "bulb");
        c.end().unwrap();
        c.ptp.bus.session = true;
        let all: Vec<String> = c.settings().unwrap().into_iter().map(|s| s.value).collect();
        assert_eq!(all[1..5], ["A", "1/40 s", "f/3.2", "100"]);
        assert!(!c.ptp.bus.controlled);
    }

    #[test]
    fn raw_files_alone() {
        let mut c = Nikon::open(Camera::default()).unwrap();
        c.raw_only().unwrap();
        c.shoot().unwrap();
        assert_eq!(c.arrived().unwrap().len(), 1);
        c.end().unwrap();
        assert_eq!(c.ptp.bus.settings[&QUALITY.into()], [6]);
    }

    #[test]
    fn a_camera_on_m_keeps_its_dials() {
        let mut c = Nikon::open(Camera::with(|c| drop(c.settings.insert(EXPOSURE_MODE.into(), MANUAL.to_vec())))).unwrap();
        c.take_control().unwrap();
        c.set(Dial::Shutter, 1 << 16 | 60).unwrap();
        assert!(!c.ptp.bus.controlled);
    }

    #[test]
    fn the_focus_moves_in_live_view() {
        let mut c = Nikon::open(Camera::default()).unwrap();
        assert!(matches!(c.move_focus(10), Err(Error::Refused { code: 0xA00B, .. })));
        c.live_view(true).unwrap();
        let v = c.seen().unwrap().unwrap();
        assert!(v.jpeg.starts_with(&[0xFF, 0xD8, 0xFF]));
        assert_eq!((v.whole, v.shown), ((6016, 4016), (6016, 4016)));
        c.magnify(Some(600)).unwrap();
        let v = c.seen().unwrap().unwrap();
        assert_eq!((v.shown, v.center), ((640, 480), (3008, 2008)));
        c.magnify(None).unwrap();
        assert!(c.move_focus(600).unwrap() && c.move_focus(-100).unwrap() && c.move_focus(0).unwrap());
        assert_eq!(c.ptp.bus.focus, 500);
        assert!(!c.move_focus(2000).unwrap(), "the end of its travel");
        c.autofocus().unwrap();
        c.end().unwrap();
        assert!(!c.ptp.bus.live);
    }

    #[test]
    fn a_live_view_without_its_picture() {
        assert_eq!(View::parse(vec![0; 384]).unwrap(), None);
        assert!(View::parse(vec![0, 0, 0xFF, 0xD8, 0xFF]).is_err(), "no header");
    }

    #[test]
    fn exposure_times() {
        assert_eq!([shutter(1, 40), shutter(2, 1), shutter(13, 10), shutter(10, 25)], ["1/40 s", "2 s", "1.3 s", "0.4 s"]);
    }
}
