// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Canon's CanoScan FS4000US, by USB: SCSI commands ([`usb`]), the motor,
//! the focus and the lamps driven by the scanner itself. From USB captures
//! of VueScan: `docs/fs4000.md`.

pub mod holder;
mod image;
#[cfg(any(test, feature = "mock"))]
pub mod simulator;
#[cfg(test)]
mod tests;
mod usb;

pub use usb::{UsbWire, Wire};

use crate::esci::job::{ColorFormat, FilmType, Image, Progress, ScanRequest, Source};
use crate::{Error, Result, Scanner};
use holder::{Holder, Window, DPI, LINES, STRIP, WIDTH};
use image::Raw;
use std::time::Duration;

/// Canon's USB vendor ID, and the FS4000US' product.
pub const VID: u16 = 0x04a9;
pub const PID: u16 = 0x3042;

/// The commands: SCSI's operation codes, then Canon's own.
pub mod op {
    pub const READY: u8 = 0x00;
    pub const SENSE: u8 = 0x03;
    pub const INQUIRY: u8 = 0x12;
    pub const MODE: u8 = 0x15;
    pub const RESERVE: u8 = 0x16;
    pub const RELEASE: u8 = 0x17;
    pub const SCAN: u8 = 0x1b;
    pub const WINDOW: u8 = 0x24;
    pub const READ: u8 = 0x28;
    pub const DATA_STATUS: u8 = 0x34;
    /// The status of the last command, which SCSI sends by itself.
    pub const STATUS: u8 = 0xc5;
    pub const EXPOSURE: u8 = 0xd6;
    pub const FOCUS: u8 = 0xe0;
    pub const STATE: u8 = 0xe1;
    /// Ends a scan, read to its end or not.
    pub const END: u8 = 0xe4;
    pub const MOVE: u8 = 0xe6;
    pub const LAMP: u8 = 0xe7;
    pub const E8: u8 = 0xe8;
    pub const F3: u8 = 0xf3;
}

const LAMPS_OFF: [u8; 2] = [0, 0];
const VISIBLE: [u8; 2] = [1, 0];
const INFRARED: [u8; 2] = [0, 1];
const F3_ON: [u8; 4] = [2, 0, 0, 0];

/// Exposures (`D6`), as multiples of the shortest light seen: that of a
/// preview, of a frame and of the infrared.
const PREVIEW_SPEED: u8 = 2;
const FRAME_SPEED: u8 = 6;
const INFRARED_SPEED: u8 = 12;

/// Of the infrared, which through film is under a quarter of the scale: on 8
/// bits, as it is kept, too few levels were left to find the dust.
const INFRARED_GAIN: f64 = 4.0;

/// What the sense tells (`80 1c`) once, after a holder was put in.
const HOLDER_IN: (u8, u8) = (0x80, 0x1c);
/// What a move's sense tells (`80 1d`) when the holder slipped on its wheel
/// and is no longer seen: to VueScan too. Told to the question of the state,
/// it is only news: the answer says that there is no holder.
const HOLDER_LOST: (u8, u8) = (0x80, 0x1d);

/// The focus when it was not searched: the middle of those found on film.
const USUAL_FOCUS: u16 = 0x74;
/// From the visible light's focus to the infrared's.
const INFRARED_FOCUS: u16 = 36;
/// Pixels where the focus is searched, at 4000 dpi.
const FOCUS_FROM: u16 = 500;
const FOCUS_TO: u16 = 3500;

/// The most read at once: whole lines within it.
const BLOCK: u32 = 63 << 10;
const BUSY_PAUSE: Duration = Duration::from_millis(500);
/// Pauses until a busy scanner is given up: 60 s (it starts, or draws a
/// holder in).
const BUSY_TIMES: usize = 120;

/// The lamp's light is steady when it changes by less than this in a second.
/// From cold it gains 10 % and more in two minutes.
const STEADY: f64 = 0.0003;
/// The longest it is waited for.
const WARM_AT_MOST: Duration = Duration::from_secs(180);
/// The lamp back at its light, once lit again after an infrared pass, which
/// cools it by 10 %.
const AFTER_INFRARED: Duration = Duration::from_secs(50);
/// What is read of a picture, again and again, to see its light change.
const BAND: (u32, u32) = (2400, 1000);

/// The film holder in the scanner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    /// 0: none; else [`Holder::kind`].
    pub holder: u8,
    pub frames: u8,
    pub position: u16,
    pub focus: u16,
}

/// An FS4000US.
pub struct Canon<W: Wire> {
    wire: W,
    /// The one in the scanner, once [`Canon::prepare`]d.
    holder: &'static Holder,
    /// The carriage's position and the focus found there.
    focused: Option<(u16, u16)>,
    /// It let a command without an answer: it is told nothing more.
    mute: bool,
    /// Since when the visible lamp is lit, without a pause.
    lit: Option<Duration>,
    /// Its light was seen steady.
    warm: bool,
}

/// The resolution scanned for `dpi`.
pub fn native(dpi: u32) -> Result<u32> {
    if dpi == 0 {
        return Err(Error::Invalid("a resolution of 0 dpi".into()));
    }
    holder::RESOLUTIONS.into_iter().find(|&r| r >= dpi).ok_or_else(|| Error::Invalid(format!("{dpi} dpi: this scanner scans at {DPI} dpi at most")))
}

/// Whether it can do `req` in `holder`, at a resolution of its own; nothing is
/// sent.
pub fn check(req: &ScanRequest, ice: bool, holder: &Holder) -> Result<()> {
    let invalid = |m: &str| Err(Error::Invalid(m.into()));
    if req.source != Source::Transparency {
        return invalid("this scanner scans only film in its holder");
    }
    if !holder::RESOLUTIONS.contains(&req.resolution) {
        return Err(Error::Invalid(format!("{} dpi: not a resolution of this scanner", req.resolution)));
    }
    if req.color != ColorFormat::Rgb48 {
        return invalid("this scanner is read in color, on 16 bits");
    }
    if req.samples > 1 {
        return invalid("this scanner reads each line once (--samples 1)");
    }
    match req.area {
        Some(area) => holder.window(area).map(|_| ()),
        None if ice => invalid("infrared needs an area: one picture at a time"),
        None if req.resolution > 1000 => invalid("the whole holder is scanned at 1000 dpi at most"),
        None => Ok(()),
    }
}

impl<W: Wire> Canon<W> {
    /// The scanner behind `wire`, checked to be one that is known.
    pub fn new(wire: W) -> Result<Canon<W>> {
        let mut s = Canon { wire, holder: &STRIP, focused: None, mute: false, lit: None, warm: false };
        let name = s.name()?;
        if !name.contains("IX-40015") {
            return Err(Error::Protocol(format!("an unknown scanner: {name}")));
        }
        Ok(s)
    }

    /// What the scanner calls itself, with its firmware's version.
    pub fn name(&mut self) -> Result<String> {
        let d = self.ask(op::INQUIRY, 36)?;
        let part = |r: std::ops::Range<usize>| String::from_utf8_lossy(&d[r]).trim().to_string();
        Ok(format!("{} {} {}", part(8..16), part(16..32), part(32..36)))
    }

    /// The last command's status: whether it is to be sent again, the
    /// scanner being busy, or having started or changed holders since (its
    /// "unit attention").
    fn again(&mut self, op: u8) -> Result<bool> {
        let status = self.wire.ask(op::STATUS, 0, 4)?;
        match status.get(1) {
            Some(0) => Ok(false),
            Some(8) => Ok(true),
            Some(2) => {
                let sense = self.wire.ask(op::SENSE, 0, 14)?;
                let _ = self.wire.ask(op::STATUS, 0, 4)?;
                let at = |i: usize| sense.get(i).copied().unwrap_or(0);
                match at(2) & 0xf {
                    0 | 6 => Ok(true),
                    9 if (at(12), at(13)) == HOLDER_IN || op == op::STATE && (at(12), at(13)) == HOLDER_LOST => Ok(true),
                    9 if (at(12), at(13)) == HOLDER_LOST => Err(Error::Protocol("the scanner lost the film holder, which slipped as it moved: push it in again".into())),
                    key => Err(Error::Protocol(format!("command {op:02x} failed: sense {key:x} {:02x} {:02x}", at(12), at(13)))),
                }
            }
            _ => Err(Error::Protocol(format!("command {op:02x}: status {status:02x?}"))),
        }
    }

    fn until_done<T>(&mut self, op: u8, f: impl FnMut(&mut W) -> Result<T>) -> Result<T> {
        // Each would last a minute more.
        if self.mute {
            return Err(Error::Timeout);
        }
        let r = self.repeat(op, f);
        self.mute |= matches!(r, Err(Error::Timeout));
        r
    }

    fn repeat<T>(&mut self, op: u8, mut f: impl FnMut(&mut W) -> Result<T>) -> Result<T> {
        for _ in 0..BUSY_TIMES {
            let r = f(&mut self.wire)?;
            if !self.again(op)? {
                return Ok(r);
            }
            self.wire.sleep(BUSY_PAUSE);
        }
        Err(Error::Busy)
    }

    fn send(&mut self, op: u8, data: &[u8]) -> Result<()> {
        self.until_done(op, |w| w.send(op, data))
    }

    fn ask(&mut self, op: u8, len: usize) -> Result<Vec<u8>> {
        let d = self.until_done(op, |w| w.ask(op, 0, len))?;
        if d.len() != len {
            return Err(Error::Protocol(format!("command {op:02x}: {} bytes instead of {len}", d.len())));
        }
        Ok(d)
    }

    pub fn state(&mut self) -> Result<State> {
        let d = self.ask(op::STATE, 28)?;
        let word = |i: usize| u16::from_be_bytes([d[i], d[i + 1]]);
        Ok(State { holder: d[0], frames: d[1], position: word(2), focus: word(6) })
    }

    /// Take the scanner; a scan that was left in the middle (plenka killed) is
    /// ended first: until then, it refuses everything else.
    fn take(&mut self) -> Result<()> {
        self.send(op::RESERVE, &[0])?;
        self.send(op::F3, &F3_ON).or_else(|_| {
            self.send(op::END, &[1])?;
            self.send(op::F3, &F3_ON)
        })
    }

    /// The film holder in the scanner.
    pub fn holder(&self) -> &'static Holder {
        self.holder
    }

    /// Take the scanner, a holder it knows in it.
    pub fn prepare(&mut self) -> Result<()> {
        self.take()?;
        match self.state()? {
            State { holder: 0, .. } => Err(Error::Invalid("no film holder in the scanner: push it in until the scanner draws it, then try again".into())),
            s => {
                self.holder = Holder::told(s.holder, s.frames).ok_or_else(|| Error::Invalid(format!("this film holder is not known yet (type {}, {} pictures): plenka scans those of a strip of six and of four slides", s.holder, s.frames)))?;
                Ok(())
            }
        }
    }

    /// Give the holder back; `false` when there is none.
    pub fn eject(&mut self) -> Result<bool> {
        self.take()?;
        if self.state()?.holder == 0 {
            return Ok(false);
        }
        self.send(op::MOVE, &[1, 1, 0, 0, 0])?;
        Ok(true)
    }

    fn light(&mut self, light: [u8; 2]) -> Result<()> {
        self.send(op::LAMP, &light)?;
        self.lit = if light == VISIBLE { self.lit.or(Some(self.wire.now())) } else { None };
        Ok(())
    }

    /// The light through the band of the picture at `position`.
    fn level(&mut self, position: u16, more: &mut dyn FnMut() -> bool) -> Result<Option<f64>> {
        let (y, lines) = BAND;
        let band = Window { position, x: 0, y, width: WIDTH, lines };
        let dpi = holder::RESOLUTIONS[0];
        let seen = self.pass(&band, dpi, VISIBLE, PREVIEW_SPEED, USUAL_FOCUS, &mut |_| more())?;
        Ok(seen.map(|(data, dark)| Raw { data: &data, dark, width: (WIDTH * dpi / DPI) as usize, step: DPI / dpi }.light()))
    }

    /// The lamp, the place and the exposure of what follows.
    fn aim(&mut self, position: u16, light: [u8; 2], window: &[u8; 72], speed: u8) -> Result<()> {
        self.light(light)?;
        self.send(op::MODE, &[0, 0, 0, 0, 3, 6, 0, 0, 0x0f, 0xa0, 0, 0])?;
        let [high, low] = position.to_be_bytes();
        self.send(op::MOVE, &[1, 4, high, low, 0])?;
        self.send(op::WINDOW, window)?;
        self.send(op::EXPOSURE, &exposure(speed))?;
        self.send(op::E8, &[0])
    }

    /// Search the focus on the picture of `w`.
    fn focus(&mut self, w: &Window) -> Result<u16> {
        if let Some((_, f)) = self.focused.filter(|f| f.0 == w.position) {
            return Ok(f);
        }
        self.aim(self.holder.focus_for(w), VISIBLE, &window(&self.holder.whole(0), DPI), PREVIEW_SPEED)?;
        let ([a, b], [c, d]) = (FOCUS_FROM.to_be_bytes(), FOCUS_TO.to_be_bytes());
        self.send(op::FOCUS, &[1, 0, 0, 0, a, b, c, d])?;
        let found = self.state()?.focus;
        self.finish()?;
        self.focused = Some((w.position, found));
        Ok(found)
    }

    /// Scan `area` with the focus just found: the next piece of a picture,
    /// which has the same size only so.
    pub fn focus_kept(&mut self, area: (f64, f64, f64, f64)) -> Result<()> {
        let position = self.holder.window(area)?.position;
        self.focused = self.focused.map(|(_, f)| (position, f));
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        self.light(VISIBLE)?;
        self.send(op::END, &[1])
    }

    /// Scan `w`: what the sensor read, and its pixels without light. `None`:
    /// stopped by `more`, told the bytes read.
    fn pass(&mut self, w: &Window, dpi: u32, light: [u8; 2], speed: u8, focus: u16, more: &mut dyn FnMut(u64) -> bool) -> Result<Option<(Vec<u8>, usize)>> {
        let r = self.read_pass(w, dpi, light, speed, focus, more);
        // The scan is ended whatever happened; its own error is told first.
        // In the middle of an image, only its end is accepted.
        let ended = if matches!(r, Ok(Some(_))) { Ok(()) } else { self.send(op::END, &[1]) }.and_then(|()| self.finish());
        let r = r?;
        ended?;
        Ok(r)
    }

    fn read_pass(&mut self, w: &Window, dpi: u32, light: [u8; 2], speed: u8, focus: u16, more: &mut dyn FnMut(u64) -> bool) -> Result<Option<(Vec<u8>, usize)>> {
        self.aim(w.position, light, &window(w, dpi), speed)?;
        let [high, low] = focus.to_be_bytes();
        self.send(op::FOCUS, &[2, 0, high, low, 0, 0, 0, 0])?;
        self.send(op::SCAN, &[0])?;
        self.send(op::READY, &[1])?;
        let d = self.ask(op::DATA_STATUS, 28)?;
        let word = |i: usize| u32::from_be_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
        let (line, lines) = (word(12), word(16));
        let width = w.width * dpi / DPI;
        // Checked before it is allocated.
        let dark = (line / 6).checked_sub(width).filter(|d| line % 6 == 0 && (8..=200).contains(d));
        let Some(dark) = dark.filter(|_| lines == w.lines * dpi / DPI) else {
            return Err(Error::Protocol(format!("{lines} lines of {line} bytes for {width} x {} pixels", w.lines * dpi / DPI)));
        };
        let total = (line * lines) as usize;
        let mut data = Vec::with_capacity(total);
        while data.len() < total {
            if !more(data.len() as u64) {
                return Ok(None);
            }
            let n = ((total - data.len()) as u32).min(BLOCK / line * line);
            // Its status comes after the image: asked before, it never does.
            self.wire.send(op::READ, &n.to_be_bytes()[1..])?;
            self.wire.read(n as usize, &mut data)?;
            if self.again(op::READ)? {
                return Err(Error::Protocol("the scanner stopped sending the image".into()));
            }
        }
        more(data.len() as u64);
        Ok(Some((data, dark as usize)))
    }

    /// The whole holder, picture by picture; black between them, but in the
    /// openings with `across_windows`.
    fn whole(&mut self, req: &ScanRequest, progress: Progress<'_>) -> Result<Option<Image>> {
        let (dpi, holder) = (req.resolution, self.holder);
        let width = (WIDTH * dpi / DPI) as usize;
        let last = holder.whole(holder.positions.len() - 1);
        let height = holder.first_line(&last, dpi) + (holder::SEEN * dpi / DPI) as usize;
        let mut out = vec![0; width * height * 6];
        // In the carriage's order: it only goes forward. With what is after a
        // picture, its number.
        let windows: Vec<(Window, Option<usize>)> = (0..holder.positions.len()).flat_map(|i| {
            let after = (req.across_windows && holder.paired && i % 2 == 0).then(|| (holder.after(i), Some(i)));
            [Some((holder.whole(i), None)), after].into_iter().flatten()
        }).collect();
        let total = windows.iter().map(|(w, _)| pass_bytes(w, dpi)).sum();
        let (mut done, mut across) = (0, Vec::new());
        for (w, after) in windows {
            let Some((data, dark)) = self.pass(&w, dpi, VISIBLE, PREVIEW_SPEED, USUAL_FOCUS, &mut |n| progress(done + n, total))? else { return Ok(None) };
            done += pass_bytes(&w, dpi);
            let part = Raw { data: &data, dark, width, step: DPI / dpi }.turned(gain(req, PREVIEW_SPEED), &[0, 1, 2]);
            let at = holder.first_line(&w, dpi) * width * 6;
            match after {
                Some(i) => across.push((i, at, part)),
                None => out[at..at + part.len()].copy_from_slice(&part),
            }
        }
        // Over the ends of both windows, the lamp having warmed since the first.
        let seen = (holder::SEEN * dpi / DPI) as usize * width * 6;
        for (i, at, mut part) in across {
            let [first, next] = [i, i + 1].map(|i| holder.first_line(&holder.whole(i), dpi) * width * 6);
            let end = at + part.len();
            image::at_the_light(&mut part, next - at.., &out[next..end]);
            image::at_the_light(&mut out[first..first + seen], at - first.., &part[..first + seen - at]);
            out[at..end].copy_from_slice(&part);
        }
        Ok(Some(Image { width: width as u32, height: height as u32, color: ColorFormat::Rgb48, resolution: dpi, data: out }))
    }

    /// A picture, and its infrared with `ice`.
    fn frame(&mut self, req: &ScanRequest, area: (f64, f64, f64, f64), ice: bool, progress: Progress<'_>) -> Result<Option<(Image, Option<Image>)>> {
        let (dpi, w) = (req.resolution, self.holder.window(area)?);
        let focus = self.focus(&w)?;
        let one = pass_bytes(&w, dpi);
        let total = one * (1 + ice as u64);
        let image = |(data, dark): (Vec<u8>, usize), color, gain, colors: &[usize]| {
            let raw = Raw { data: &data, dark, width: (w.width * dpi / DPI) as usize, step: DPI / dpi };
            Image { width: raw.width as u32, height: raw.lines() as u32, color, resolution: dpi, data: raw.turned(gain, colors) }
        };
        let speed = frame_speed(req);
        let Some(seen) = self.pass(&w, dpi, VISIBLE, speed, focus, &mut |n| progress(n, total))? else { return Ok(None) };
        let rgb = image(seen, ColorFormat::Rgb48, gain(req, speed), &[0, 1, 2]);
        if !ice {
            return Ok(Some((rgb, None)));
        }
        let Some(seen) = self.pass(&w, dpi, INFRARED, INFRARED_SPEED, focus.saturating_sub(INFRARED_FOCUS), &mut |n| progress(one + n, total))? else { return Ok(None) };
        // The row of the sensor for red sees the infrared best.
        let mut ir = image(seen, ColorFormat::Gray16, INFRARED_GAIN, &[0]);
        image::even_out(&mut ir.data, ir.width as usize, dpi);
        ir.data = image::laid_over(&ir.data, ir.width as usize, DPI / dpi, WIDTH - w.x - w.width);
        Ok(Some((rgb, Some(ir))))
    }
}

/// Bytes of a pass, about: for the progress told.
fn pass_bytes(w: &Window, dpi: u32) -> u64 {
    ((w.width * dpi / DPI + 40) * 6) as u64 * (w.lines * dpi / DPI) as u64
}

/// Color negatives let little light through. Slides, and B&W on its clear
/// base, are exposed as VueScan's previews: the light without film is then
/// three quarters of the scale, alike in R, G and B.
fn frame_speed(req: &ScanRequest) -> u8 {
    if req.film_type == FilmType::Negative { FRAME_SPEED } else { PREVIEW_SPEED }
}

/// So that a preview has the levels of the frames.
fn gain(req: &ScanRequest, speed: u8) -> f64 {
    frame_speed(req) as f64 / speed as f64
}

/// `24`: a window, in color on 14 bits.
fn window(w: &Window, dpi: u32) -> [u8; 72] {
    let mut d = [0; 72];
    d[7] = 64;
    let [_, _, high, low] = dpi.to_be_bytes();
    d[10..14].copy_from_slice(&[high, low, high, low]);
    for (i, v) in [w.x, w.y, w.width, w.lines].into_iter().enumerate() {
        d[14 + 4 * i..18 + 4 * i].copy_from_slice(&v.to_be_bytes());
    }
    (d[33], d[34], d[37], d[54]) = (5, 14, 3, 2);
    d
}

/// `D6`: the exposure, then gains, offsets and shutter times of R, G, B,
/// those of VueScan in every capture.
fn exposure(speed: u8) -> [u8; 38] {
    let mut d = [0; 38];
    (d[4], d[5], d[15]) = (0x20, 0x20, speed);
    d[22..37].copy_from_slice(&[0x2f, 0x24, 0x24, 0x01, 0x19, 0x01, 0x08, 0x01, 0x05, 0x02, 0xee, 0x01, 0x60, 0x00, 0xeb]);
    d
}

impl<W: Wire> Scanner for Canon<W> {
    fn check(&self, req: &ScanRequest, ice: bool) -> Result<()> {
        check(req, ice, self.holder)
    }

    /// The focus is searched meanwhile. Not for the whole holder: its frames
    /// are found whatever the light.
    fn warm_up(&mut self, req: &ScanRequest, more: &mut dyn FnMut() -> bool) -> Result<bool> {
        check(req, false, self.holder)?;
        let Some(area) = req.area else { return Ok(true) };
        if !more() {
            return Ok(false);
        }
        let w = self.holder.window(area)?;
        self.focus(&w)?;
        if self.warm {
            while self.lit.is_some_and(|lit| self.wire.now().saturating_sub(lit) < AFTER_INFRARED) {
                if !more() {
                    return Ok(false);
                }
                self.wire.sleep(BUSY_PAUSE);
            }
            return Ok(true);
        }
        let start = self.wire.now();
        let mut last: Option<(f64, Duration)> = None;
        while !self.warm {
            let Some(level) = self.level(w.position, more)? else { return Ok(false) };
            // Under one level, no light comes through: nothing to compare.
            let (level, now) = (level.max(1.0), self.wire.now());
            let steady = last.is_some_and(|(l, at)| (level / l - 1.0).abs() <= STEADY * (now - at).as_secs_f64());
            self.warm = steady || now.saturating_sub(start) > WARM_AT_MOST;
            last = Some((level, now));
        }
        Ok(true)
    }

    fn scan_image(&mut self, req: &ScanRequest, progress: Progress<'_>) -> Result<Option<Image>> {
        check(req, false, self.holder)?;
        match req.area {
            None => self.whole(req, progress),
            Some(area) => Ok(self.frame(req, area, false, progress)?.map(|(rgb, _)| rgb)),
        }
    }

    /// The infrared on 16 bits, whatever `ir_color`.
    fn scan_ice(&mut self, req: &ScanRequest, _ir_color: ColorFormat, _lite: bool, progress: Progress<'_>) -> Result<Option<(Image, Image)>> {
        check(req, true, self.holder)?;
        let Some(area) = req.area else { return Err(Error::Invalid("infrared needs an area".into())) };
        Ok(self.frame(req, area, true, progress)?.and_then(|(rgb, ir)| Some((rgb, ir?))))
    }
}

impl<W: Wire> Drop for Canon<W> {
    /// The lamps off and the scanner free, as VueScan leaves it.
    fn drop(&mut self) {
        if self.mute {
            return;
        }
        for (op, data) in [(op::LAMP, &LAMPS_OFF[..]), (op::F3, &[0; 4]), (op::RELEASE, &[0])] {
            let sent = self.wire.send(op, data).and_then(|_| self.wire.ask(op::STATUS, 0, 4));
            if sent.is_err() {
                return;
            }
        }
    }
}

const _: () = assert!(LINES == holder::SEEN + 2 * holder::COLOR_LINES);
