// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A Nikon: its pictures go to its own memory while the session lasts, whether it is
//! released from here or by its button, and are read from there. Nothing is ever erased:
//! the operation that does it is not here.

use super::*;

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

const QUALITY: u16 = 0x5004;
const MAGNIFIER: u16 = 0xD1A3;

/// The camera changes the ISO by itself, in M too: 0 no, 1 yes.
const AUTO_ISO: u16 = 0xD054;
/// The live view as bright as the picture: 0 no, 1 yes. Written in live view only.
const EXPOSURE_PREVIEW: u16 = 0xD1A5;

/// How far from its own exposure the camera is, sixths of a stop on a D750.
const METER: u16 = 0xD1B1;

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

pub struct Nikon<B: Bus> {
    ptp: Ptp<B>,
    info: DeviceInfo,
    /// The settings changed and what they were, put back at the end.
    before: Before,
    controlled: bool,
    live: bool,
    /// [`EXPOSURE_PREVIEW`] was turned on here: off again before the live view ends.
    previewed: bool,
    open: bool,
}

impl<B: Bus> Nikon<B> {
    /// Open a session; no setting is changed.
    pub fn open(bus: B) -> Result<Nikon<B>> {
        let (ptp, info) = present(bus)?;
        Nikon::start(ptp, info)
    }

    /// [`Nikon::open`], once the camera has said what it is.
    pub(super) fn start(mut ptp: Ptp<B>, mut info: DeviceInfo) -> Result<Nikon<B>> {
        ptp.start()?;
        if info.operations.contains(&GET_OWN_SETTINGS) {
            let own = ptp.ask("listing its settings", GET_OWN_SETTINGS, &[], None)?;
            info.properties.extend(Reader(&own).codes()?);
        }
        Ok(Nikon { ptp, info, before: Before::default(), controlled: false, live: false, previewed: false, open: true })
    }

    /// Write a setting, and keep what it was to put it back at the end.
    fn change(&mut self, what: &'static str, property: u16, to: &[u8]) -> Result<()> {
        let Some(was) = self.ptp.other_than(what, property, to)? else { return Ok(()) };
        let written = self.ptp.ask(what, SET_VALUE, &[property.into()], Some(to)).map(drop);
        self.ptp.keep(&mut self.before, property, was, &written);
        written
    }

    fn end(&mut self) -> Result<()> {
        if !std::mem::take(&mut self.open) {
            return Ok(());
        }
        let mut back = self.live_view(false);
        for (property, was) in self.before.take() {
            back = back.and(self.ptp.ask("putting its settings back", SET_VALUE, &[property.into()], Some(&was)).map(drop));
        }
        if std::mem::take(&mut self.controlled) {
            back = back.and(self.ptp.ask("giving its settings back", CONTROL, &[0], None).map(drop));
        }
        self.ptp.ask("ending the session", CLOSE_SESSION, &[], None)?;
        back
    }
}

fn property(dial: Dial) -> u16 {
    match dial {
        Dial::Aperture => 0x5007,
        Dial::Shutter => 0xD100,
        Dial::Iso => 0x500F,
    }
}

impl<B: Bus> Tethered for Nikon<B> {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn can_shoot(&self) -> bool {
        [GET_EVENTS, DEVICE_READY, CAPTURE].iter().all(|o| self.info.operations.contains(o)) && self.info.properties.contains(&RECORDING_MEDIA)
    }

    fn abilities(&self) -> Abilities {
        let has = |all: &[u16]| all.iter().all(|o| self.info.operations.contains(o));
        let live_view = has(&[START_LIVE_VIEW, END_LIVE_VIEW, GET_LIVE_VIEW]);
        Abilities { live_view, magnifier: live_view && self.info.properties.contains(&MAGNIFIER), focus: (live_view && has(&[MOVE_FOCUS])).then_some(Steps::SMALL) }
    }

    fn settings(&mut self) -> Result<Vec<Setting>> {
        type Told = fn(&mut Reader) -> Result<String>;
        let known: [(u16, &'static str, Told); 8] = [
            (0x5001, "battery", |r| Ok(format!("{}%", r.u8()?))),
            (EXPOSURE_MODE, "mode", |r| Ok(mode(r.u16()?))),
            (property(Dial::Shutter), "shutter", |r| Ok(Dial::Shutter.told(r.u32()?))),
            (property(Dial::Aperture), "aperture", |r| Ok(Dial::Aperture.told(r.u16()?.into()))),
            (property(Dial::Iso), "ISO", |r| Ok(Dial::Iso.told(r.u16()?.into()))),
            (AUTO_ISO, AUTO_ISO_NAME, |r| Ok(if r.u8()? == 0 { "off" } else { "on" }.into())),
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
                let value = self.ptp.value(code)?;
                all.push(Setting { name, value: told(&mut Reader(&value))? });
            }
        }
        Ok(all)
    }

    fn to_memory(&mut self) -> Result<()> {
        self.change("sending the pictures to its memory", RECORDING_MEDIA, &[MEMORY])
    }

    fn raw_only(&mut self) -> Result<()> {
        const RAW: u8 = 4;
        if !self.info.properties.contains(&QUALITY) {
            return Ok(());
        }
        let c = self.ptp.describe(QUALITY)?;
        if c.all.contains(&RAW.into()) { self.change("asking for raw files", QUALITY, &[RAW]) } else { Ok(()) }
    }

    fn take_control(&mut self) -> Result<()> {
        const WHAT: &str = "giving its settings to the computer";
        if self.ptp.value(EXPOSURE_MODE)? != MANUAL {
            if !self.controlled {
                self.ptp.ask(WHAT, CONTROL, &[1], None)?;
                self.controlled = true;
            }
            self.change(WHAT, EXPOSURE_MODE, &MANUAL)?;
        }
        if !self.info.properties.contains(&AUTO_ISO) {
            return Ok(());
        }
        // Refused, the pictures can still be taken: `settings` tells that it is on.
        match self.change(WHAT, AUTO_ISO, &[0]) {
            Err(Error::Refused { .. }) => Ok(()),
            other => other,
        }
    }

    fn unsure(&self) -> &'static [(u16, &'static str)] {
        &[(AUTO_ISO, "automatic ISO"), (0xD056, "exposure step"), (EXPOSURE_PREVIEW, "exposure preview"), (METER, METER_NAME), (0xD1B0, "meter shown"), (0xD1B3, "meter lit"), (0xD1A4, "live view prohibited")]
    }

    fn raw(&mut self, property: u16) -> Result<String> {
        self.ptp.raw(property)
    }

    fn preview_exposure(&mut self) -> Result<bool> {
        if !self.info.properties.contains(&EXPOSURE_PREVIEW) || !self.ptp.describe(EXPOSURE_PREVIEW)?.free {
            return Ok(false);
        }
        if self.ptp.value(EXPOSURE_PREVIEW)? != [1] {
            self.ptp.ask("the live view as the picture", SET_VALUE, &[EXPOSURE_PREVIEW.into()], Some(&[1]))?;
            self.previewed = true;
        }
        Ok(true)
    }

    fn choices(&mut self, dial: Dial) -> Result<Choices> {
        self.ptp.describe(property(dial))
    }

    fn set(&mut self, dial: Dial, to: u32) -> Result<()> {
        let bytes = to.to_le_bytes();
        self.change(dial.what(), property(dial), &bytes[..if dial == Dial::Shutter { 4 } else { 2 }])?;
        self.ptp.while_busy(dial.what(), DEVICE_READY, SOON)?;
        let now = self.choices(dial)?.now;
        if now != to {
            return Err(Error::Protocol(format!("{}: on {} still", dial.what(), dial.told(now))));
        }
        Ok(())
    }

    fn live_view(&mut self, on: bool) -> Result<()> {
        const WHAT: &str = "live view";
        if on != self.live {
            if std::mem::take(&mut self.previewed) && !on {
                match self.ptp.ask(WHAT, SET_VALUE, &[EXPOSURE_PREVIEW.into()], Some(&[0])) {
                    // It ended by itself, and the preview with it.
                    Ok(_) | Err(Error::Refused { .. }) => {}
                    Err(e) => return Err(e),
                }
            }
            self.ptp.ask(WHAT, if on { START_LIVE_VIEW } else { END_LIVE_VIEW }, &[], None)?;
            self.live = on;
            self.ptp.while_busy(WHAT, DEVICE_READY, SOON)?;
        }
        Ok(())
    }

    fn seen(&mut self) -> Result<Option<View>> {
        View::parse(self.ptp.ask("live view", GET_LIVE_VIEW, &[], None)?)
    }

    fn magnify(&mut self, wide: Option<u32>) -> Result<()> {
        // Its levels, with the width each shows of a D750's 6016 pixels.
        const LEVELS: [(u8, u32); 4] = [(3, 1920), (5, 960), (6, 640), (7, 320)];
        let level = wide.map_or(0, |w| LEVELS.iter().min_by_key(|l| l.1.abs_diff(w)).unwrap().0);
        self.ptp.ask("magnifying the live view", SET_VALUE, &[MAGNIFIER.into()], Some(&[level])).map(drop)
    }

    fn move_focus(&mut self, steps: i32) -> Result<bool> {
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

    fn autofocus(&mut self) -> Result<()> {
        const WHAT: &str = "focusing";
        self.ptp.ask(WHAT, AUTOFOCUS, &[], None)?;
        self.ptp.while_busy(WHAT, DEVICE_READY, SOON)
    }

    fn shoot(&mut self) -> Result<()> {
        const WHAT: &str = "releasing the shutter";
        self.to_memory()?;
        self.ptp.ask(WHAT, CAPTURE, &[NO_FOCUS, MEMORY.into()], None)?;
        self.ptp.while_busy(WHAT, DEVICE_READY, LONGEST)
    }

    fn arrived(&mut self) -> Result<Vec<u32>> {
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

    fn fetch(&mut self, number: u32) -> Result<Picture> {
        let info = ObjectInfo::parse(&self.ptp.ask("describing the picture", GET_OBJECT_INFO, &[number], None)?)?;
        let data = self.ptp.ask("sending the picture", GET_OBJECT, &[number], None)?;
        Picture::whole(info, data)
    }

    fn saved(&mut self, _: u32) -> Result<bool> {
        Ok(true)
    }

    fn close(&mut self) -> Result<()> {
        self.end()
    }
}

impl<B: Bus> Drop for Nikon<B> {
    fn drop(&mut self) {
        let _ = self.end();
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
        assert_eq!(all, ["battery 80%", "mode A", "shutter 1/40 s", "aperture f/3.2", "ISO 100", "automatic ISO off", "focus AF-S", "pictures go to the card"]);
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

    /// A setting changed without its answer coming back is put back at the end too; one refused is not.
    #[test]
    fn a_change_half_made_is_put_back() {
        let mut c = Nikon::open(Camera::default()).unwrap();
        c.ptp.ask("", SET_VALUE, &[property(Dial::Iso).into()], Some(&800u16.to_le_bytes())).unwrap();
        for (of, was) in [(property(Dial::Iso), 100u16), (property(Dial::Aperture), 320)] {
            let was = was.to_le_bytes().to_vec();
            c.ptp.keep(&mut c.before, of, was, &Err(Error::Timeout));
        }
        assert_eq!(c.before.0, [(property(Dial::Iso), 100u16.to_le_bytes().to_vec())]);
        c.end().unwrap();
        assert_eq!(c.ptp.bus.settings[&property(Dial::Iso).into()], 100u16.to_le_bytes());
    }

    #[test]
    fn damaged_answers_are_errors() {
        for cut in 0..400 {
            let _ = Nikon::open(Camera::with(|c| c.wire.cut = Some(cut))).and_then(|mut c| {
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

    /// It would undo the exposure, with the dial on M too.
    #[test]
    fn the_automatic_iso_is_off_until_the_end() {
        for mode in [3u16, 1] {
            let on = |c: &mut Camera| {
                c.settings.insert(EXPOSURE_MODE.into(), mode.to_le_bytes().to_vec());
                c.settings.insert(AUTO_ISO.into(), vec![1]);
            };
            let auto = |c: &mut Nikon<Camera>| c.settings().unwrap().into_iter().find(|s| s.name == AUTO_ISO_NAME).unwrap().value;
            let mut c = Nikon::open(Camera::with(on)).unwrap();
            assert_eq!(auto(&mut c), "on");
            c.take_control().unwrap();
            assert_eq!(auto(&mut c), "off");
            c.end().unwrap();
            assert_eq!((&c.ptp.bus.settings[&AUTO_ISO.into()], &c.ptp.bus.settings[&EXPOSURE_MODE.into()]), (&vec![1], &mode.to_le_bytes().to_vec()));
            // Kept by the camera: the session goes on, and it is told.
            let mut c = Nikon::open(Camera::with(|c| {
                on(c);
                c.kept.push(AUTO_ISO.into());
            })).unwrap();
            c.take_control().unwrap();
            assert_eq!(auto(&mut c), "on");
        }
    }

    #[test]
    fn what_is_not_sure_is_read_as_it_is() {
        let mut c = Nikon::open(Camera::default()).unwrap();
        assert_eq!(c.raw(property(Dial::Iso)).unwrap(), "100 (free) of [100, 200, 1600]");
        assert_eq!(c.raw(METER).unwrap(), "-6 (read only) of []");
        // Its own in the live view only.
        assert!(!c.preview_exposure().unwrap());
        c.live_view(true).unwrap();
        assert!(c.preview_exposure().unwrap());
        c.end().unwrap();
        assert_eq!(c.ptp.bus.settings[&EXPOSURE_PREVIEW.into()], [0]);
        c.ptp.bus.session = true;
        c.ptp.bus.refuse = Some((GET_DESCRIPTION, 0x200A));
        assert_eq!(c.raw(METER).unwrap(), "code 0x200a");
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
    fn modes_in_words() {
        let of = |v: u16| {
            let mut c = Nikon::open(Camera::with(|c| drop(c.settings.insert(0x500A, v.to_le_bytes().to_vec())))).unwrap();
            c.settings().unwrap().into_iter().find(|s| s.name == "focus").unwrap().value
        };
        assert_eq!([1, 0x8010, 0x8011, 0x8012, 0x8013].map(of), ["manual", "AF-S", "AF-C", "AF-A", "0x8013"]);
        let mut c = Nikon::open(Camera::with(|c| c.media = 2)).unwrap();
        assert_eq!(c.settings().unwrap().pop().unwrap().value, "2");
    }

    #[test]
    fn a_setting_that_does_not_take_is_told() {
        let mut c = Nikon::open(Camera::with(|c| c.deaf = vec![property(Dial::Iso).into()])).unwrap();
        let e = c.set(Dial::Iso, 200).unwrap_err().to_string();
        assert!(e.contains("on 100 still"), "{e}");
    }

    /// Too busy to say what is new: nothing yet, and it is asked again.
    #[test]
    fn a_busy_camera_has_no_news() {
        let mut c = Nikon::open(Camera::with(|c| c.occupied = vec![(GET_EVENTS, 0, 1)])).unwrap();
        c.shoot().unwrap();
        assert!(c.arrived().unwrap().is_empty());
        assert_eq!(c.arrived().unwrap().len(), 2);
    }
}
