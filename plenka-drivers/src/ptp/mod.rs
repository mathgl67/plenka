// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Cameras driven through USB by PTP (ISO 15740, PIMA 15740): Nikon's, Fujifilm's, Canon's EOS,
//! Sony's Alpha, Olympus' (OM System) and Panasonic's Lumix, whose own operations and settings
//! release the shutter and give the pictures from the camera's memory, so that no card is needed
//! and the one there is not written; an Olympus alone writes its pictures to its card. No card is ever erased.
//!
//! Written from the standard and from what a D750 and an X-T3 answer; the numbers of Nikon's
//! operations are facts libgphoto2 (LGPL-2.1) records too, and all that is known here of
//! the four others comes from it.

use std::time::Duration;

mod canon_eos;
mod data;
mod fuji;
mod nikon;
mod olympus;
mod panasonic;
mod record;
/// A camera for the tests (also with the `mock` feature).
#[cfg(any(test, feature = "mock"))]
pub mod simulator;
mod sony;
mod usb;

pub use canon_eos::CanonEos;
pub use data::{Choices, DeviceInfo, Dial, ObjectInfo, Picture, Setting, View};
pub use fuji::Fuji;
pub use nikon::Nikon;
pub use olympus::Olympus;
pub use panasonic::Panasonic;
pub use record::{Log, Recorder};
pub use sony::Sony;
pub use usb::{Bus, UsbBus};
use data::Reader;

/// The makers' USB vendor IDs.
pub const NIKON_VID: u16 = 0x04b0;
pub const FUJIFILM_VID: u16 = 0x04cb;
pub const CANON_VID: u16 = 0x04a9;
pub const SONY_VID: u16 = 0x054c;
pub const OLYMPUS_VID: u16 = 0x07b4;
pub const OM_SYSTEM_VID: u16 = 0x33a2;
pub const PANASONIC_VID: u16 = 0x04da;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("USB error: {0}")]
    Usb(#[from] nusb::Error),
    #[error("USB transfer failed: {0}")]
    Transfer(nusb::transfer::TransferError),
    #[error("the camera did not answer in time")]
    Timeout,
    #[error("the camera is in use by another program (gphoto2, or the desktop's file manager: eject it there)")]
    InUse,
    #[error("the camera's answer makes no sense: {0}")]
    Protocol(String),
    /// Its maker and its model.
    #[error("{0}: plenka does not drive this camera by USB: import its pictures, or watch the folder its own program saves them in")]
    NoDriver(String),
    /// The same, of a Sony, whose USB mode may be another.
    #[error("{0}: it takes no order from the computer: set its USB connection to PC Remote or, if it has no such choice, import its pictures")]
    NotRemote(String),
    #[error("{what}: the camera refused, {}", reason(*.code))]
    Refused { what: &'static str, code: u16 },
}

impl Error {
    /// Whether the same may be asked again a little later.
    pub fn is_busy(&self) -> bool {
        matches!(self, Error::Refused { code: BUSY, .. })
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Not a camera's answer: an old EOS whose lens is on AF.
const WOULD_FOCUS: u16 = 0xFF01;

/// A response's code in words.
fn reason(code: u16) -> String {
    let words = match code {
        0x2005 => "it does not know this operation",
        0x200C => "its card is full",
        0x200E => "its card is protected",
        0x2013 => "it has no card",
        BUSY => "it is busy",
        0xA002 => "it could not focus",
        0xA005 => "wrong setting for this mode",
        0xA00B => "live view is off",
        0xA00E => "too small a move for this lens",
        0xA101 => "its battery is low",
        0xA102 => "it is not ready",
        WOULD_FOCUS => "put its lens on MF: this model focuses before it releases",
        0xA004 => "not in its present state (a menu open, live view, no lens?)",
        _ => return format!("code {code:#06x}"),
    };
    format!("{words} ({code:#06x})")
}

/// Whether the maker `vendor_id` has a driver here.
pub fn has_driver(vendor_id: u16) -> bool {
    [NIKON_VID, FUJIFILM_VID, CANON_VID, SONY_VID, OLYMPUS_VID, OM_SYSTEM_VID, PANASONIC_VID].contains(&vendor_id)
}

/// What speaks PTP on the bus: cameras of any make, and phones.
pub fn find_cameras() -> Result<Vec<nusb::DeviceInfo>> {
    use nusb::MaybeFuture;
    let ptp = |d: &nusb::DeviceInfo| d.interfaces().any(|i| usb::is_ptp(i.class(), i.subclass(), i.protocol()));
    Ok(nusb::list_devices().wait()?.filter(ptp).collect())
}

/// What a camera driven has, beyond its settings and its release.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Abilities {
    pub live_view: bool,
    pub magnifier: bool,
    /// How the lens is moved from here; none: by hand only.
    pub focus: Option<Steps>,
}

/// The moves that suit a lens' motor, in the steps of [`Tethered::move_focus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Steps {
    /// Of a search: near the sharpest place, and on the way to it.
    pub fine: i32,
    pub coarse: i32,
    /// The first of a pass through the whole focus.
    pub pass: i32,
    /// The play of the motor when it changes its way, at most.
    pub play: i32,
    /// For the eye, the longest first.
    pub by_hand: [i32; 3],
}

impl Steps {
    /// Measured on a D750 with a 60 mm; they suit an X-T3 too.
    pub const SMALL: Steps = Steps { fine: 15, coarse: 40, pass: 100, play: 200, by_hand: [1000, 150, 20] };

    /// Of a lens moved by three sizes of moves, [`Steps::sizes`]. How many small ones make a large
    /// one depends on the lens: a guess, not measured.
    pub const SIZES: Steps = Steps { fine: 3, coarse: 10, pass: 30, play: 20, by_hand: [100, 10, 1] };

    /// The moves that make `steps`, whatever their way, the largest first: 0 is the small size, of
    /// one step, 1 the middle one, of 10, 2 the large one, of 100.
    fn sizes(steps: i32) -> impl Iterator<Item = usize> {
        let n = steps.unsigned_abs().min(10_000) as usize;
        [(2, n / 100), (1, n / 10 % 10), (0, n % 10)].into_iter().flat_map(|(size, times)| std::iter::repeat_n(size, times))
    }
}

/// A camera driven from here, whatever its make; what was changed is put back when it is
/// closed or dropped.
pub trait Tethered {
    fn info(&self) -> &DeviceInfo;

    /// Whether it has the operations that [`Tethered::shoot`] and [`Tethered::arrived`] take.
    fn can_shoot(&self) -> bool;

    fn abilities(&self) -> Abilities;

    /// The settings that matter to photograph a film; those it does not have are left out.
    fn settings(&mut self) -> Result<Vec<Setting>>;

    /// From now on the pictures go to the camera's memory, those of its button too.
    fn to_memory(&mut self) -> Result<()>;

    /// From now on raw files alone, not the JPEGs beside them; nothing if the camera has no
    /// such choice.
    fn raw_only(&mut self) -> Result<()>;

    /// Take the exposure over from the camera's dials: mode M whatever its mode dial says,
    /// until the end of the session. On M already, nothing: its dials stay usable.
    fn take_control(&mut self) -> Result<()>;

    /// The settings that tell of the exposure beyond the [`Dial`]s, of which little is
    /// known: for `plenka dev camera --probe`.
    fn unsure(&self) -> &'static [(u16, &'static str)];

    /// What the camera says of the setting `property`, in words.
    fn raw(&mut self, property: u16) -> Result<String>;

    /// Ask for a live view as bright as the picture would be; `false`: the camera has no
    /// such setting, or keeps it for itself now.
    fn preview_exposure(&mut self) -> Result<bool>;

    /// What `dial` is on, and what it can be on with this lens and in this mode.
    fn choices(&mut self, dial: Dial) -> Result<Choices>;

    /// Put `dial` on one of its [`Choices`]; the exposure must have been taken over.
    fn set(&mut self, dial: Dial, to: u32) -> Result<()>;

    /// Show what the lens sees, the mirror up: needed to move the focus.
    fn live_view(&mut self, on: bool) -> Result<()>;

    /// What the lens sees now, if the camera shows it at this moment; live view must be on.
    fn seen(&mut self) -> Result<Option<View>>;

    /// The camera's magnifier on its live view: a part `wide` pixels of the picture wide, or
    /// the nearest it has; none: the whole picture. The next [`View`]s tell what they show.
    fn magnify(&mut self, wide: Option<u32>) -> Result<()>;

    /// Move the focus by `steps` of the lens' motor, away from the camera if positive; live
    /// view must be on. `false`: the lens is at the end of its travel.
    fn move_focus(&mut self, steps: i32) -> Result<bool>;

    /// Let the camera focus by itself.
    fn autofocus(&mut self) -> Result<()>;

    /// Release the shutter, without focusing; the pictures then come by [`Tethered::arrived`].
    fn shoot(&mut self) -> Result<()>;

    /// The pictures come in memory since the last time: their numbers.
    fn arrived(&mut self) -> Result<Vec<u32>>;

    /// Read the picture `number`: the camera then frees its place in memory. One never read
    /// is told again by the next session.
    fn fetch(&mut self, number: u32) -> Result<Picture>;

    /// The picture `number` is safe on the computer, written and read again: its place may be
    /// freed. A Nikon and a Sony have done it already; an EOS does it then; a Fujifilm keeps it, and only one released from
    /// here, in its own memory, is then deleted; an Olympus keeps it on its card, and nothing is
    /// deleted in a Panasonic. Whether its place is free.
    fn saved(&mut self, number: u32) -> Result<bool>;

    /// Put the setting changed back and end the session.
    fn close(&mut self) -> Result<()>;
}

/// Who made a camera: the same numbers are other operations for another.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Maker {
    Nikon,
    Fujifilm,
    Canon,
    Sony,
    Olympus,
    Panasonic,
    Other,
}

impl Maker {
    fn of(info: &DeviceInfo) -> Maker {
        let name = info.maker.to_uppercase();
        let known = [
            ("NIKON", Maker::Nikon), ("FUJI", Maker::Fujifilm), ("CANON", Maker::Canon), ("SONY", Maker::Sony),
            // "OMSYSTEM", its name since 2022.
            ("OLYMPUS", Maker::Olympus), ("OM", Maker::Olympus), ("PANASONIC", Maker::Panasonic),
        ];
        known.into_iter().find(|(begins, _)| name.starts_with(begins)).map_or(Maker::Other, |k| k.1)
    }
}

/// Open a session with the camera on `bus`; no setting is changed.
pub fn open<'a, B: Bus + 'a>(bus: B) -> Result<Box<dyn Tethered + 'a>> {
    let (ptp, info) = present(bus)?;
    let name = || format!("{} {}", info.maker, info.model).trim().to_string();
    Ok(match Maker::of(&info) {
        Maker::Fujifilm => Box::new(Fuji::start(ptp, info)?),
        Maker::Canon if CanonEos::<B>::is(&info) => Box::new(CanonEos::start(ptp, info)?),
        Maker::Nikon => Box::new(Nikon::start(ptp, info)?),
        Maker::Sony if Sony::<B>::is(&info) => Box::new(Sony::start(ptp, info)?),
        Maker::Sony => return Err(Error::NotRemote(name())),
        Maker::Olympus if Olympus::<B>::is(&info) => Box::new(Olympus::start(ptp, info)?),
        Maker::Panasonic if Panasonic::<B>::is(&info) => Box::new(Panasonic::start(ptp, info)?),
        Maker::Canon | Maker::Olympus | Maker::Panasonic | Maker::Other => return Err(Error::NoDriver(name())),
    })
}

/// What a camera without a driver says of itself: its settings in words, by their numbers.
/// Nothing is written there.
pub fn describe<B: Bus>(bus: B) -> Result<(DeviceInfo, Vec<(u16, String)>)> {
    let (mut ptp, info) = present(bus)?;
    ptp.start()?;
    let all = info.properties.iter().map(|&p| Ok((p, ptp.raw(p)?))).collect::<Result<_>>();
    let closed = ptp.ask("ending the session", CLOSE_SESSION, &[], None);
    let all = all?;
    closed?;
    Ok((info, all))
}

/// What the camera on `bus` is, before any session.
fn present<B: Bus>(bus: B) -> Result<(Ptp<B>, DeviceInfo)> {
    let mut ptp = Ptp { bus, transaction: 0, replied: Vec::new() };
    let info = DeviceInfo::parse(&ptp.ask("its description", GET_DEVICE_INFO, &[], None)?)?;
    Ok((ptp, info))
}

/// The standard's operations.
const GET_DEVICE_INFO: u16 = 0x1001;
const OPEN_SESSION: u16 = 0x1002;
const CLOSE_SESSION: u16 = 0x1003;
const GET_OBJECT_INFO: u16 = 0x1008;
const GET_OBJECT: u16 = 0x1009;
const GET_DESCRIPTION: u16 = 0x1014;
const GET_VALUE: u16 = 0x1015;
const SET_VALUE: u16 = 0x1016;

/// The [`Setting`]s of the automatic ISO, "on" or "off", and of the light meter.
pub const AUTO_ISO_NAME: &str = "automatic ISO";
pub const METER_NAME: &str = "meter";

const EXPOSURE_MODE: u16 = 0x500E;
/// Of the exposure, and of a Fujifilm's focus.
const MANUAL: [u8; 2] = [1, 0];

/// The exposure mode `v` in words.
fn mode(v: u16) -> String {
    match v {
        1 => "M".into(),
        2 => "P".into(),
        3 => "A".into(),
        4 => "S".into(),
        v => format!("{v:#06x}"),
    }
}

/// Between two tries.
const PAUSE: Duration = Duration::from_millis(20);

const OK: u16 = 0x2001;
const BUSY: u16 = 0x2019;
const SESSION_OPEN: u16 = 0x201E;

/// The kinds of a container.
const COMMAND: u16 = 1;
const DATA: u16 = 2;
const RESPONSE: u16 = 3;
const EVENT: u16 = 4;
/// A container's length, kind, code and transaction.
const HEADER: usize = 12;
/// The most asked in one transfer (whole packets).
const CHUNK: usize = 1 << 20;
/// More than any camera's file: a length beyond is not believed.
const LARGEST: usize = 512 << 20;

/// The settings changed and what they were, to put back at the end.
#[derive(Default)]
struct Before(Vec<(u16, Vec<u8>)>);

impl Before {
    /// `property` was `was` before its first change.
    fn keep(&mut self, property: u16, was: Vec<u8>) {
        if !self.0.iter().any(|(p, _)| *p == property) {
            self.0.push((property, was));
        }
    }

    /// The same, `sent` being how its change went: without an answer, it may be made all the same.
    fn keep_unless_refused<T>(&mut self, property: u16, was: Vec<u8>, sent: &Result<T>) {
        if !matches!(sent, Err(Error::Refused { .. })) {
            self.keep(property, was);
        }
    }

    /// The last changed first: a mode after what it allowed to set.
    fn take(&mut self) -> impl Iterator<Item = (u16, Vec<u8>)> + use<> {
        std::mem::take(&mut self.0).into_iter().rev()
    }
}

/// What is done at the end goes on after a refusal, the first kept in `refused`; anything else,
/// as a silence, stops there.
fn go_on(refused: &mut Result<()>, done: Result<()>) -> Result<()> {
    match done {
        Err(e @ Error::Refused { .. }) => {
            if refused.is_ok() {
                *refused = Err(e);
            }
            Ok(())
        }
        other => other,
    }
}

/// Where a JPEG begins in an answer, after a header.
fn picture_at(data: &[u8]) -> Option<usize> {
    data.windows(3).take(4096).position(|w| w == [0xFF, 0xD8, 0xFF])
}

/// The values a setting can have: what is written, and what it stands for.
type Written = Vec<(u32, u32)>;

/// The setting of `dial`, on `now`, `list` being what can be written there: its choices, and
/// what each is written as. `known`: what a value stands for; none: automatic, or bulb.
/// `writable`, as the camera says.
fn values_of(dial: Dial, now: u32, list: Vec<u32>, writable: bool, known: fn(Dial, u32) -> Option<u32>) -> (Choices, Written) {
    const BULB: u32 = 0xFFFF_0000;
    let mut all = Written::new();
    for v in list {
        if let Some(k) = known(dial, v).filter(|k| all.iter().all(|a| a.1 != *k)) {
            all.push((v, k));
        }
    }
    let now = known(dial, now);
    // Without contacts, a lens has no aperture to tell.
    let free = writable && !all.is_empty() && (now.is_some() || dial != Dial::Aperture);
    (Choices { now: now.unwrap_or(if dial == Dial::Shutter { BULB } else { 0 }), free, all: all.iter().map(|a| a.1).collect() }, all)
}

/// The ISO nearest to 100 if `iso` is automatic, which would undo the exposure.
fn fixed_iso(iso: &Choices) -> Option<u32> {
    iso.all.iter().copied().filter(|_| iso.now == 0).min_by_key(|v| v.abs_diff(100))
}

/// The [`Setting`]s of an exposure's dial on `now`, 0 not being a value.
fn dial_settings(dial: Dial, now: u32) -> Vec<Setting> {
    let name = match dial {
        Dial::Shutter => "shutter",
        Dial::Aperture => "aperture",
        Dial::Iso => "ISO",
    };
    let value = match (now, dial) {
        (0, Dial::Iso) => "automatic".into(),
        (0, _) => "not told by the lens".into(),
        _ => dial.told(now),
    };
    let mut all = vec![Setting { name, value }];
    if dial == Dial::Iso {
        all.push(Setting { name: AUTO_ISO_NAME, value: if now == 0 { "on" } else { "off" }.into() });
    }
    all
}

/// An object a camera told by an event, not looked at yet.
struct Told {
    number: u32,
    /// How many times it was refused.
    refused: u8,
}

/// A camera and its transactions, one at a time.
struct Ptp<B: Bus> {
    bus: B,
    transaction: u32,
    /// The parameters of the last response.
    replied: Vec<u8>,
}

impl<B: Bus> Ptp<B> {
    /// One operation: its command, the data sent with it, then what comes back.
    /// Gives the response's code and the data received.
    fn run(&mut self, code: u16, params: &[u32], sent: Option<&[u8]>) -> Result<(u16, Vec<u8>)> {
        let id = self.transaction;
        self.transaction = self.transaction.wrapping_add(1);
        let params: Vec<u8> = params.iter().flat_map(|p| p.to_le_bytes()).collect();
        self.bus.send(&container(COMMAND, code, id, &params))?;
        if let Some(data) = sent {
            self.bus.send(&container(DATA, code, id, data))?;
        }
        let mut data = Vec::new();
        // What an operation cut short left may come first.
        for _ in 0..16 {
            let (kind, answer, of, body) = self.container()?;
            match kind {
                _ if of != id => {}
                DATA => data = body,
                RESPONSE => {
                    self.replied = body;
                    return Ok((answer, data));
                }
                _ => return Err(Error::Protocol(format!("container of kind {kind}"))),
            }
        }
        Err(Error::Protocol(format!("no response to {code:#06x}")))
    }

    /// [`Ptp::run`], anything but OK being an error of `what`.
    fn ask(&mut self, what: &'static str, code: u16, params: &[u32], sent: Option<&[u8]>) -> Result<Vec<u8>> {
        match self.run(code, params, sent)? {
            (OK, data) => Ok(data),
            (code, _) => Err(Error::Refused { what, code }),
        }
    }

    /// [`Ptp::ask`], again while the camera is busy, `limit` at most.
    fn patiently(&mut self, what: &'static str, code: u16, params: &[u32], sent: Option<&[u8]>, limit: Duration) -> Result<Vec<u8>> {
        let mut waited = Duration::ZERO;
        loop {
            match self.run(code, params, sent)? {
                (OK, data) => return Ok(data),
                (BUSY, _) if waited < limit => {
                    self.bus.sleep(PAUSE);
                    waited += PAUSE;
                }
                (code, _) => return Err(Error::Refused { what, code }),
            }
        }
    }

    /// Open a session, by the transaction 0.
    fn start(&mut self) -> Result<()> {
        self.transaction = 0;
        match self.run(OPEN_SESSION, &[1], None)?.0 {
            // One left by a program stopped short.
            OK | SESSION_OPEN => {}
            code => return Err(Error::Refused { what: "opening a session", code }),
        }
        self.transaction = self.transaction.max(1);
        Ok(())
    }

    fn value(&mut self, property: u16) -> Result<Vec<u8>> {
        self.ask("reading a setting", GET_VALUE, &[property.into()], None)
    }

    fn describe(&mut self, property: u16) -> Result<Choices> {
        Choices::parse(&self.ask("describing a setting", GET_DESCRIPTION, &[property.into()], None)?)
    }

    /// A setting whatever its kind: its description, else its bytes. A text may be the owner's
    /// name or a serial number: only its length is told.
    fn raw(&mut self, property: u16) -> Result<String> {
        let data = match self.run(GET_DESCRIPTION, &[property.into()], None)? {
            (OK, data) => data,
            (code, _) => return Ok(reason(code)),
        };
        if let Ok(c) = Choices::parse(&data) {
            let signed = |v: &u32| (*v as i32).to_string();
            let all: Vec<String> = c.all.iter().map(signed).collect();
            return Ok(format!("{} ({}) of [{}]", signed(&c.now), if c.free { "free" } else { "read only" }, all.join(", ")));
        }
        Ok(match self.run(GET_VALUE, &[property.into()], None)? {
            (OK, data) if record::value_shown(property, &data) => match Reader(&data).text() {
                Ok(t) if !t.is_empty() && t.chars().all(|c| c.is_ascii_graphic() || c == ' ') => format!("\"{t}\""),
                _ => data.iter().take(64).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "),
            },
            (OK, data) => format!("{} bytes, not shown", data.len()),
            (code, _) => reason(code),
        })
    }

    /// What the camera told by itself and its first parameter, if anything came.
    fn event(&mut self) -> Result<Option<(u16, u32)>> {
        // Anything but an event there is passed over.
        for _ in 0..16 {
            let Some(c) = self.bus.event()? else { break };
            let mut r = Reader(&c);
            r.skip(4)?;
            let (kind, code) = (r.u16()?, r.u16()?);
            r.skip(4)?;
            if kind == EVENT {
                return Ok(Some((code, r.u32().unwrap_or(0))));
            }
        }
        Ok(None)
    }

    /// Of the objects `told` by events, those that are pictures, taken out of it: a camera tells
    /// its new folders too. One it is too busy for stays there; so does one it refuses, asked too soon
    /// perhaps, for a while.
    fn pictures(&mut self, told: &mut Vec<Told>) -> Result<Vec<u32>> {
        const FOLDER: [u8; 2] = 0x3001u16.to_le_bytes();
        /// Some 2 s, as the pictures are asked.
        const TRIES: u8 = 10;
        let mut pictures = Vec::new();
        while let Some(t) = told.first_mut() {
            match self.run(GET_OBJECT_INFO, &[t.number], None)? {
                (OK, data) if data.get(4..6).is_some_and(|f| f != FOLDER) => pictures.push(t.number),
                (OK, _) => {}
                (BUSY, _) => break,
                _ => {
                    t.refused += 1;
                    if t.refused < TRIES {
                        break;
                    }
                }
            }
            told.remove(0);
        }
        Ok(pictures)
    }

    /// The picture `number`, of a camera that tells the size of its files.
    fn picture(&mut self, number: u32, limit: Duration) -> Result<Picture> {
        const WHAT: &str = "sending the picture";
        let info = ObjectInfo::parse(&self.patiently("describing the picture", GET_OBJECT_INFO, &[number], None, limit)?)?;
        let data = self.patiently(WHAT, GET_OBJECT, &[number], None, limit)?;
        Picture::whole(info, data)
    }

    /// The value of `property`, if it is another than `to`, to be written there.
    fn other_than(&mut self, what: &'static str, property: u16, to: &[u8]) -> Result<Option<Vec<u8>>> {
        let was = self.value(property)?;
        // It is written back at the end: never a damaged one.
        if was.len() != to.len() {
            return Err(Error::Protocol(format!("{what}: a value of {} bytes", was.len())));
        }
        Ok((was != to).then_some(was))
    }

    /// Keep what `property` was, `written` being how its change went: one that failed on the
    /// way may be made all the same.
    fn keep(&mut self, before: &mut Before, property: u16, was: Vec<u8>, written: &Result<()>) {
        if written.is_ok() || self.value(property).is_ok_and(|now| now != was) {
            before.keep(property, was);
        }
    }

    /// The next container: kind, code, transaction and what it holds.
    fn container(&mut self) -> Result<(u16, u16, u32, Vec<u8>)> {
        let packet = self.bus.packet();
        // An empty packet ends the data that fill their last one.
        let mut got = Vec::new();
        for _ in 0..8 {
            got = self.bus.receive(packet)?;
            if !got.is_empty() {
                break;
            }
        }
        if got.len() < HEADER {
            return Err(Error::Protocol(format!("{} bytes for a header", got.len())));
        }
        let long = |i: usize| u32::from_le_bytes([got[i], got[i + 1], got[i + 2], got[i + 3]]);
        let short = |i: usize| u16::from_le_bytes([got[i], got[i + 1]]);
        let (len, kind, code, id) = (long(0) as usize, short(4), short(6), long(8));
        if !(HEADER..=LARGEST).contains(&len) || got.len() > len {
            return Err(Error::Protocol(format!("a container of {len} bytes")));
        }
        // Never more asked than what is left: the next container stays apart.
        let mut empty = 0;
        while got.len() < len {
            let more = self.bus.receive((len - got.len()).min(CHUNK).next_multiple_of(packet))?;
            empty = if more.is_empty() { empty + 1 } else { 0 };
            if empty > 8 || got.len() + more.len() > len {
                return Err(Error::Protocol(format!("{} bytes of {len} came", got.len() + more.len())));
            }
            got.extend(more);
        }
        got.drain(..HEADER);
        Ok((kind, code, id, got))
    }

    /// Ask `ready` again while the camera is busy, `limit` at most.
    fn while_busy(&mut self, what: &'static str, ready: u16, limit: Duration) -> Result<()> {
        const PAUSE: Duration = Duration::from_millis(50);
        let mut waited = Duration::ZERO;
        loop {
            match self.run(ready, &[], None)?.0 {
                OK => return Ok(()),
                BUSY if waited < limit => {
                    self.bus.sleep(PAUSE);
                    waited += PAUSE;
                }
                BUSY => return Err(Error::Timeout),
                code => return Err(Error::Refused { what, code }),
            }
        }
    }
}

fn container(kind: u16, code: u16, id: u32, body: &[u8]) -> Vec<u8> {
    let mut c = ((HEADER + body.len()) as u32).to_le_bytes().to_vec();
    c.extend(kind.to_le_bytes());
    c.extend(code.to_le_bytes());
    c.extend(id.to_le_bytes());
    c.extend(body);
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// A camera that sends these transfers, whatever it is asked.
    struct Says(VecDeque<Vec<u8>>);

    impl Bus for Says {
        fn send(&mut self, _: &[u8]) -> Result<()> {
            Ok(())
        }
        fn receive(&mut self, _: usize) -> Result<Vec<u8>> {
            self.0.pop_front().ok_or(Error::Timeout)
        }
        fn packet(&self) -> usize {
            512
        }
        fn sleep(&mut self, _: Duration) {}
    }

    fn says(all: impl IntoIterator<Item = Vec<u8>>) -> Ptp<Says> {
        Ptp { bus: Says(all.into_iter().collect()), transaction: 5, replied: Vec::new() }
    }

    #[test]
    fn an_answer_that_makes_no_sense_is_an_error() {
        let error = |all: Vec<Vec<u8>>| says(all).ask("asking", 0x1001, &[], None).unwrap_err().to_string();
        assert!(error(vec![container(4, OK, 5, &[])]).contains("container of kind 4"));
        assert!(error(vec![vec![1; 5]]).contains("5 bytes for a header"));
        for wrong in [3, u32::MAX] {
            let mut c = container(RESPONSE, OK, 5, &[]);
            c[..4].copy_from_slice(&wrong.to_le_bytes());
            assert!(error(vec![c]).contains(&format!("a container of {wrong} bytes")));
        }
        // More than it told, or the rest that never comes.
        let begun = container(DATA, 0x1001, 5, &[7; 600])[..512].to_vec();
        assert!(error(vec![begun.clone(), vec![7; 101]]).contains("613 bytes of 612 came"));
        assert!(error([vec![begun], vec![vec![]; 9]].concat()).contains("512 bytes of 612 came"));
        // Answers of other transactions, without end.
        assert!(error(vec![container(RESPONSE, OK, 4, &[]); 20]).contains("no response to 0x1001"));
        // One of them, then its own.
        let good = says([container(RESPONSE, OK, 4, &[]), container(DATA, 0x1001, 5, &[1, 2]), container(RESPONSE, OK, 5, &[])]).ask("asking", 0x1001, &[], None);
        assert_eq!(good.unwrap(), [1, 2]);
    }

    #[test]
    fn a_busy_camera_is_asked_again_until_the_limit() {
        let replies = |codes: &[u16]| says(codes.iter().enumerate().map(|(i, &c)| container(RESPONSE, c, 5 + i as u32, &[])).collect::<Vec<_>>());
        let wait = Duration::from_millis(100);
        assert!(replies(&[BUSY, BUSY, OK]).while_busy("waiting", 0x90C8, wait).is_ok());
        assert!(matches!(replies(&[BUSY; 4]).while_busy("waiting", 0x90C8, wait), Err(Error::Timeout)));
        assert!(matches!(replies(&[BUSY, 0xA002]).while_busy("waiting", 0x90C8, wait), Err(Error::Refused { what: "waiting", code: 0xA002 })));
        assert!(replies(&[BUSY; 9]).patiently("asking", 0x1001, &[], None, wait).unwrap_err().is_busy());
        // The first transaction of a session is 0.
        assert!(matches!(says([container(RESPONSE, 0x2002, 0, &[])]).start(), Err(Error::Refused { what: "opening a session", code: 0x2002 })));
    }

    #[test]
    fn what_it_refuses_is_told_in_words() {
        let told = |code| Error::Refused { what: "releasing the shutter", code }.to_string();
        assert_eq!(told(0x200C), "releasing the shutter: the camera refused, its card is full (0x200c)");
        for (code, words) in [(0x2005, "does not know"), (0x200E, "protected"), (0x2013, "no card"), (BUSY, "busy"), (0xA00E, "too small a move"), (0xA101, "battery"), (0xA102, "not ready")] {
            assert!(told(code).contains(words), "{code:#x}: {}", told(code));
        }
        assert!(told(0x2FFF).ends_with("refused, code 0x2fff"));
    }

    /// At the end, a refusal does not stop the rest, and the first is the one told.
    #[test]
    fn the_first_refusal_of_the_end_is_kept() {
        let refused = |code| Err(Error::Refused { what: "ending", code });
        let mut kept = Ok(());
        assert!(go_on(&mut kept, refused(1)).is_ok() && go_on(&mut kept, refused(2)).is_ok() && go_on(&mut kept, Ok(())).is_ok());
        assert!(matches!(kept, Err(Error::Refused { code: 1, .. })));
        assert!(matches!(go_on(&mut Ok(()), Err(Error::Timeout)), Err(Error::Timeout)));
    }

    #[test]
    fn makers_and_modes() {
        assert!([NIKON_VID, FUJIFILM_VID, CANON_VID, SONY_VID, OLYMPUS_VID, OM_SYSTEM_VID, PANASONIC_VID].into_iter().all(has_driver) && !has_driver(crate::EPSON_VID));
        assert_eq!([1, 2, 3, 4, 0x8010].map(mode), ["M", "P", "A", "S", "0x8010"]);
    }
}
