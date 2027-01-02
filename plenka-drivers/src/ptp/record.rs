// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What goes through a camera's cable, written down for a driver to be made or put right
//! without the camera (`plenka dev camera --record`). Its owner sends it: pictures, serial
//! numbers and texts are left out, of each only the length is told; so is all that an operation
//! not known here sends.
//!
//! A line each: when (seconds), which way, then an operation and its parameters, a response,
//! the data's length and their first bytes, an event the camera told by itself, or an error.
//!
//! ```text
//!    0.012 > 0x1015 0x500f
//!    0.013 < data 2 6400
//!    0.013 < 0x2001
//!    0.452 * 0xc102 0x9
//! ```
//!
//! The simulators' `Replay` answers from it.

use super::*;
use std::fmt::Write;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The lines so far.
pub type Log = Arc<Mutex<String>>;

/// The most kept of a container: more than any list of settings.
const MOST: usize = 64 << 10;
/// What is told of a picture: its kind is there, not yet what the camera writes of itself.
const PICTURE: usize = 16;

/// A camera's cable, what goes through it written to a [`Log`].
pub struct Recorder<B: Bus> {
    bus: B,
    log: Log,
    began: Instant,
    /// The operation under way: its code, its transaction, its first parameter.
    asked: (u16, u32, u32),
    /// The camera's, once told.
    maker: Maker,
    coming: Option<Coming>,
}

/// A container not whole yet.
struct Coming {
    kind: u16,
    code: u16,
    id: u32,
    /// Its length without its header, and how much came.
    len: usize,
    came: usize,
    head: Vec<u8>,
}

impl<B: Bus> Recorder<B> {
    pub fn new(bus: B) -> (Recorder<B>, Log) {
        let log = Log::default();
        (Recorder { bus, log: log.clone(), began: Instant::now(), asked: (0, 0, 0), maker: Maker::Other, coming: None }, log)
    }

    fn line(&self, text: &str) {
        let mut log = self.log.lock().unwrap_or_else(|e| e.into_inner());
        let _ = writeln!(log, "{:9.3} {text}", self.began.elapsed().as_secs_f64());
    }

    fn data(&self, way: char, id: u32, len: usize, head: &[u8]) {
        // The settings all at once, the owner's texts among them.
        let masked = match (self.maker, self.asked.0) {
            (Maker::Canon, canon_eos::GET_EVENTS) => Some(canon_eos::without_names(head)),
            (Maker::Sony, sony::GET_ALL) => Some(sony::without_names(head)),
            _ => None,
        };
        let head = masked.as_deref().unwrap_or(head);
        // Of another transaction, it is not known what it holds.
        let shown = if id == self.asked.1 { shown(self.asked.0, self.asked.2, self.maker, head).min(head.len()) } else { 0 };
        let hex: String = head[..shown].iter().map(|b| format!("{b:02x}")).collect();
        self.line(format!("{way} data {len} {hex}").trim_end());
    }

    fn sent(&mut self, c: &[u8]) {
        let Some((kind, code, id)) = header(c) else { return };
        let body = &c[HEADER..];
        if kind != COMMAND {
            return self.data('>', id, body.len(), body);
        }
        let params = parameters(c);
        self.asked = (code, id, params.first().copied().unwrap_or(0));
        self.coming = None;
        self.line(&format!("> {code:#06x}{}", in_hex(&params)));
    }

    fn received(&mut self, data: &[u8]) {
        let mut c = match self.coming.take() {
            Some(mut c) => {
                c.came += data.len();
                let room = MOST.saturating_sub(c.head.len()).min(data.len());
                c.head.extend(&data[..room]);
                c
            }
            None if data.is_empty() => return,
            None => {
                let len = data.first_chunk::<4>().map_or(0, |l| u32::from_le_bytes(*l) as usize);
                let Some((kind, code, id)) = header(data).filter(|_| len >= HEADER) else {
                    return self.line(&format!("! {} bytes that are no container", data.len()));
                };
                let body = &data[HEADER..];
                Coming { kind, code, id, len: len - HEADER, came: body.len(), head: body[..body.len().min(MOST)].to_vec() }
            }
        };
        if c.came < c.len {
            self.coming = Some(c);
            return;
        }
        if c.kind != DATA {
            return self.line(&format!("< {:#06x}{}", c.code, if c.id == self.asked.1 { "" } else { " of another transaction" }));
        }
        c.head.truncate(c.len);
        if self.asked.0 == GET_DEVICE_INFO && let Ok(i) = DeviceInfo::parse(&c.head) {
            self.maker = Maker::of(&i);
        }
        self.data('<', c.id, c.len, &c.head);
    }

    fn failed(&mut self, e: &Error) {
        if let Some(c) = self.coming.take() {
            self.line(&format!("! {} bytes of {} came", c.came, c.len));
        }
        self.line(&format!("! {e}"));
    }
}

/// The parameters of a command or of an event.
fn parameters(c: &[u8]) -> Vec<u32> {
    c.get(HEADER..).unwrap_or_default().as_chunks::<4>().0.iter().map(|p| u32::from_le_bytes(*p)).collect()
}

fn in_hex(params: &[u32]) -> String {
    params.iter().map(|p| format!(" {p:#x}")).collect()
}

/// A container's kind, code and transaction.
fn header(c: &[u8]) -> Option<(u16, u16, u32)> {
    let h = c.first_chunk::<HEADER>()?;
    Some((u16::from_le_bytes([h[4], h[5]]), u16::from_le_bytes([h[6], h[7]]), u32::from_le_bytes([h[8], h[9], h[10], h[11]])))
}

/// How many of the first bytes of `data`, of the operation `code` and its first parameter `of`,
/// tell nothing of the owner nor of the camera's own number.
fn shown(code: u16, of: u32, maker: Maker, data: &[u8]) -> usize {
    /// Nikon's settings' numbers, its events, its live view.
    const NIKON: [u16; 2] = [0x90CA, 0x90C7];
    const NIKON_VIEW: u16 = 0x9203;
    // Where reading by `read` ends.
    let until = |read: fn(&mut Reader) -> Result<()>| {
        let mut r = Reader(data);
        read(&mut r).map_or(0, |()| data.len() - r.0.len())
    };
    match code {
        // All but the serial number, the last.
        GET_DEVICE_INFO => until(|r| {
            r.skip(8)?;
            r.text()?;
            r.u16()?;
            (0..5).try_for_each(|_| r.codes().map(drop))?;
            (0..3).try_for_each(|_| r.text().map(drop))
        }),
        // The stores and the objects: numbers. A store's kind and room, not its name.
        0x1004 | 0x1007 => data.len(),
        0x1005 => data.len().min(26),
        // Up to the date, not the keywords.
        GET_OBJECT_INFO => until(|r| {
            r.skip(52)?;
            (0..2).try_for_each(|_| r.text().map(drop))
        }),
        GET_OBJECT if maker == Maker::Sony && of == sony::LIVE => sony::picture_at(data).map_or(0, |at| (at + 3).min(data.len())),
        GET_OBJECT | 0x101B => data.len().min(PICTURE),
        // Its number, its kind, whether it is free; beyond, a text or a list may be a name.
        GET_DESCRIPTION => match data.get(2..4) {
            Some(&[1..=8, 0]) => data.len(),
            _ => data.len().min(5),
        },
        GET_VALUE | SET_VALUE if u16::try_from(of).is_ok_and(|p| value_shown(p, data)) => data.len(),
        // What may name someone is zeros there already; only numbers are written.
        canon_eos::GET_EVENTS | canon_eos::WRITE if maker == Maker::Canon => data.len(),
        sony::GET_ALL | sony::GET_OWN | sony::WRITE | sony::CONTROL if maker == Maker::Sony => data.len(),
        // Up to the picture, what comes after it is left out.
        canon_eos::GET_LIVE_VIEW if maker == Maker::Canon => canon_eos::picture(data).map_or(0, |p| p.as_ptr() as usize - data.as_ptr() as usize + 3),
        panasonic::GET_LIVE_VIEW if maker == Maker::Panasonic => picture_at(data).map_or(0, |at| (at + 3).min(data.len())),
        // The exposure's settings and where the pictures go; its other groups may hold texts.
        panasonic::GET | panasonic::LIST | panasonic::WRITE | panasonic::GET_TARGET if maker == Maker::Panasonic && (of >> 24 == 2 || of == panasonic::TARGETS) => data.len(),
        panasonic::SET_TARGET | panasonic::MOVE_FOCUS if maker == Maker::Panasonic => data.len().min(10),
        olympus::GET_LIVE_VIEW if maker == Maker::Olympus => picture_at(data).map_or(0, |at| (at + 3).min(data.len())),
        _ if maker == Maker::Nikon && NIKON.contains(&code) => data.len(),
        NIKON_VIEW if maker == Maker::Nikon => data.windows(3).take(1024).position(|w| w == [0xFF, 0xD8, 0xFF]).map_or(0, |at| at + 3),
        _ => 0,
    }
}

/// Whether the value `data` of `property` is a number, or a text known to name nobody.
pub(super) fn value_shown(property: u16, data: &[u8]) -> bool {
    matches!(data.len(), 1 | 2 | 4 | 8) || property == fuji::LENS_APERTURES
}

impl<B: Bus> Bus for Recorder<B> {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        self.sent(data);
        self.bus.send(data).inspect_err(|e| self.failed(e))
    }

    fn receive(&mut self, max: usize) -> Result<Vec<u8>> {
        match self.bus.receive(max) {
            Ok(data) => {
                self.received(&data);
                Ok(data)
            }
            Err(e) => {
                self.failed(&e);
                Err(e)
            }
        }
    }

    fn packet(&self) -> usize {
        self.bus.packet()
    }

    /// Numbers only, all written.
    fn event(&mut self) -> Result<Option<Vec<u8>>> {
        let e = self.bus.event().inspect_err(|e| self.failed(e))?;
        if let Some((c, (_, code, _))) = e.as_deref().and_then(|c| Some((c, header(c)?))) {
            self.line(&format!("* {code:#06x}{}", in_hex(&parameters(c))));
        }
        Ok(e)
    }

    fn sleep(&mut self, time: Duration) {
        self.bus.sleep(time)
    }
}

#[cfg(test)]
mod tests {
    use super::super::simulator::{Camera, EosCamera, FujiCamera, OlympusCamera, PanasonicCamera, Replay, SonyCamera, Undriven};
    use super::*;

    /// A picture taken, the exposure and the focus set, by the driver on `bus`.
    fn session(bus: impl Bus) -> Vec<String> {
        let mut c = open(bus).unwrap();
        let mut told: Vec<String> = c.settings().unwrap().into_iter().map(|s| s.value).collect();
        c.take_control().unwrap();
        let speed = c.choices(Dial::Shutter).unwrap().all[1];
        c.set(Dial::Shutter, speed).unwrap();
        c.live_view(true).unwrap();
        told.push(format!("{:?}", c.seen().unwrap().map(|v| v.shown)));
        c.move_focus(50).unwrap();
        c.shoot().unwrap();
        for n in c.arrived().unwrap() {
            let p = c.fetch(n).unwrap();
            told.push(format!("{} {}", p.info.name, p.data.len()));
            c.saved(n).unwrap();
        }
        c.close().unwrap();
        told
    }

    #[test]
    fn a_session_recorded_is_played_again() {
        const FILE: &[u8] = &[0x5A; 3000];
        let nikon = || Camera::with(|c| c.files = vec![("NEF", FILE.to_vec())]);
        let fuji = || FujiCamera::with(|c| c.file = FILE.to_vec());
        let eos = || EosCamera::with(|c| c.file = FILE.to_vec());
        let sony = || SonyCamera::with(|c| c.file = FILE.to_vec());
        let lumix = || PanasonicCamera::with(|c| c.file = FILE.to_vec());
        let olympus = || OlympusCamera::with(|c| c.file = FILE.to_vec());
        for (told, (played, log)) in [(session(lumix()), recorded(lumix())), (session(olympus()), recorded(olympus())), (session(sony()), recorded(sony())), (session(nikon()), recorded(nikon())), (session(fuji()), recorded(fuji())), (session(eos()), recorded(eos()))] {
            assert_eq!(told, played);
            assert!(told.iter().any(|t| t.ends_with(" 3000")), "{told:?}");
            assert_eq!(told, session(Replay::of(&log)), "{log}");
            // The picture is not there, nor the serial number ("1").
            assert!(!log.contains(&"5a".repeat(PICTURE + 1)) && log.contains("< data 3000 5a5a"), "{log}");
        }
    }

    fn recorded(bus: impl Bus) -> (Vec<String>, String) {
        let (bus, log) = Recorder::new(bus);
        let told = session(bus);
        let log = log.lock().unwrap().clone();
        (told, log)
    }

    #[test]
    fn what_names_someone_is_left_out() {
        let (bus, log) = Recorder::new(Undriven::default());
        let (info, all) = describe(bus).unwrap();
        assert_eq!(info.model, "DSC-RX100");
        let text = format!("{all:?}");
        assert!(text.contains("not shown") && !text.contains(Undriven::OWNER), "{text}");
        let log = log.lock().unwrap().clone();
        for secret in [Undriven::OWNER, Undriven::SERIAL] {
            let wide: String = secret.encode_utf16().flat_map(u16::to_le_bytes).map(|b| format!("{b:02x}")).collect();
            assert!(!log.contains(&wide) && !log.contains(secret), "{secret} in {log}");
        }
        // It plays again all the same.
        assert_eq!(describe(Replay::of(&log)).unwrap().0, info);
    }

    /// An EOS tells its owner's name among its settings.
    #[test]
    fn an_eos_names_nobody() {
        let (_, log) = recorded(EosCamera::default());
        let hex = |t: &[u8]| t.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert!(!log.contains(&hex(&EosCamera::OWNER.as_bytes()[..4])), "{log}");
        assert!(log.contains(&hex(b"IMG_0001.CR3")));
        // A name so short that it has the length of a number.
        let event = |p: u32, v: [u8; 4]| [&16u32.to_le_bytes()[..], &0xC189u32.to_le_bytes(), &p.to_le_bytes(), &v].concat();
        let all = [event(0xD1FE, *b"Jo\0\0"), event(0xD103, [0x48, 0, 0, 0]), event(0xD115, [0x4A, 0, 0, 0])].concat();
        let kept = canon_eos::without_names(&all);
        assert_eq!((&kept[12..16], &kept[28..32], &kept[44..48]), (&[0; 4][..], &[0x48, 0, 0, 0][..], &[0; 4][..]));
        // Cut in the middle of one: nothing of it.
        assert_eq!(canon_eos::without_names(&all[..30])[16..], [0; 14]);
    }

    /// An operation of a maker not known here, a list, a text: only their length.
    #[test]
    fn what_is_not_known_is_left_out() {
        let text = [&[3u8][..], &[74, 0, 111, 0, 0, 0]].concat();
        assert_eq!(shown(0x9209, 0, Maker::Other, &[1; 40]), 0);
        assert_eq!(shown(0x9203, 0, Maker::Other, &[1; 40]), 0);
        assert_eq!(shown(GET_VALUE, 0xD402, Maker::Other, &text), 0);
        assert_eq!(shown(SET_VALUE, 0xD402, Maker::Other, &text), 0);
        assert_eq!(shown(GET_VALUE, 0x500F, Maker::Other, &[100, 0]), 2);
        assert_eq!(shown(GET_DESCRIPTION, 0xD402, Maker::Other, &[2, 0xD4, 0xFF, 0xFF, 1, 3, 74, 0]), 5);
        assert_eq!(shown(GET_DESCRIPTION, 0xD407, Maker::Other, &[7, 0xD4, 2, 0x40, 1, 3, 74, 0]), 5);
        assert_eq!(shown(GET_OBJECT, 1, Maker::Other, &[9; 4000]), PICTURE);
        assert_eq!(shown(GET_DEVICE_INFO, 0, Maker::Other, &[0xFF; 20]), 0);
    }

    #[test]
    fn an_answer_cut_is_told() {
        let (bus, log) = Recorder::new(Camera::with(|c| c.wire.cut = Some(40)));
        assert!(open(bus).is_err());
        let log = log.lock().unwrap().clone();
        // The response came in the place of what was lost.
        assert!(log.contains("! 40 bytes of ") && log.contains("! the camera did not answer in time"), "{log}");
        // So it is again.
        assert!(matches!(open(Replay::of(&log)).err(), Some(Error::Timeout)));
    }
}
