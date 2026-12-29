// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A Nikon: its pictures go to its own memory while the session lasts, whether it is
//! released from here or by its button, and are read from there. Nothing is ever erased:
//! the operation that does it is not here.

use super::data::Reader;
use super::*;

const GET_DEVICE_INFO: u16 = 0x1001;
const OPEN_SESSION: u16 = 0x1002;
const CLOSE_SESSION: u16 = 0x1003;
const GET_OBJECT_INFO: u16 = 0x1008;
const GET_OBJECT: u16 = 0x1009;
const GET_VALUE: u16 = 0x1015;
const SET_VALUE: u16 = 0x1016;
/// Nikon's own: its settings beyond the standard's, the events since the last time, whether it is ready, the release.
const GET_OWN_SETTINGS: u16 = 0x90CA;
const GET_EVENTS: u16 = 0x90C7;
const DEVICE_READY: u16 = 0x90C8;
const CAPTURE: u16 = 0x9207;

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

pub struct Nikon<B: Bus> {
    ptp: Ptp<B>,
    info: DeviceInfo,
    /// Where the pictures went before [`Nikon::to_memory`], put back at the end.
    before: Option<u8>,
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
        Ok(Nikon { ptp, info, before: None, open: true })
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

    /// The settings that matter to photograph a film; those it does not have are left out.
    pub fn settings(&mut self) -> Result<Vec<Setting>> {
        type Told = fn(&mut Reader) -> Result<String>;
        let known: [(u16, &'static str, Told); 6] = [
            (0x5001, "battery", |r| Ok(format!("{}%", r.u8()?))),
            (0xD100, "shutter", |r| {
                let v = r.u32()?;
                Ok(shutter(v >> 16, v & 0xFFFF))
            }),
            (0x5007, "aperture", |r| Ok(format!("f/{}", f64::from(r.u16()?) / 100.0))),
            (0x500F, "ISO", |r| Ok(r.u16()?.to_string())),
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
        if self.before.is_none() {
            let now = Reader(&self.value(RECORDING_MEDIA)?).u8()?;
            self.set_media(MEMORY)?;
            self.before = Some(now);
        }
        Ok(())
    }

    fn set_media(&mut self, to: u8) -> Result<()> {
        self.ptp.ask("sending the pictures to its memory", SET_VALUE, &[RECORDING_MEDIA.into()], Some(&[to])).map(drop)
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
        let back = self.before.take().map_or(Ok(()), |m| self.set_media(m));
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
        assert_eq!(all, ["battery 80%", "shutter 1/40 s", "aperture f/8", "ISO 100", "focus AF-S", "pictures go to the card"]);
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
    fn exposure_times() {
        assert_eq!([shutter(1, 40), shutter(2, 1), shutter(13, 10), shutter(10, 25)], ["1/40 s", "2 s", "1.3 s", "0.4 s"]);
    }
}
