// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from OptiScan 135, Copyright (c) 2026 sasha_nordiclab (MIT, see mod.rs).

//! The OpticFilm 8200i: the holder is pushed by hand, a carriage moves
//! inside. The same chip as the 135's in another machine: the moves of a
//! 135 must never be sent to it. A scan calibrates, takes the carriage to
//! its reference (the interrupt byte 04), then to the window, makes one pass,
//! and the chip brings the carriage home.

use super::chip::*;
use super::levels::{self, offset_code, samples, shading_level, OFFSETS};
use super::scan::Sink;
use super::shape::{buffer_layout, LINE_PERIOD, SHADING_LINES, SHORT_PIXELS};
use super::tables::{curve, packed, steps};
use super::usb::Bus;
use crate::{Error, Result};
use std::time::Duration;

/// Steps of the carriage in an inch, and pixels of the sensor.
pub const STEPS_PER_INCH: u32 = 14400;
pub const SENSOR_DPI: u32 = 7200;
/// The carriage at its reference, or back there: an interrupt byte.
const REFERENCE: u8 = 0x04;
/// Asked for on the way to the reference, not reached; no window goes
/// further either.
const LAST_STEP: u32 = 28292;
const FIRST_FEED: u32 = 13124;
const FIRST_PIXEL: u32 = 242;
const LAST_PIXEL: u32 = 10610;
const TICK_NS: u32 = 400;
const SHADING: u32 = 0x1001_4000;
const UNITY: u32 = 0x2000;
const COVERED: std::ops::Range<usize> = 19..51;
const LINE_PIXELS: usize = 10378;
/// Level the gains aim the white line at, and black asked for the dark lines.
const LINE_LEVEL: f64 = 0xE000 as f64;
const DARK_LEVEL: i32 = 0x500;
/// The home sensor's bit of the status, and the infrared light's of reg 0x37.
const HOME: u8 = SENSOR;
const INFRARED: u8 = 0x04;

const DATA_LIMIT: Duration = Duration::from_secs(2);
const END_LIMIT: Duration = Duration::from_secs(1);
const STEP_LIMIT: Duration = Duration::from_millis(500);
/// The reference comes 0.93 to 1 s after the start; 1.6 s are 3 mm past it.
const REFERENCE_EARLY: Duration = Duration::from_millis(600);
const REFERENCE_LATE: Duration = Duration::from_millis(1600);
const HOME_LIMIT: Duration = Duration::from_secs(8);
/// The start-up block brings a carriage home from the far end in 6 s.
const COMES_HOME_LIMIT: Duration = Duration::from_secs(10);
const CHUNK: usize = 1 << 18;

/// The registers of the start, and those before a scan.
const POWER_ON: [&str; 4] = [
    "01=22 02=78 03=20 04=02 05=48 06=18 07=00 08=00 09=00 0a=40 0b=6c 0c=00 0d=00 11=00 12=04 13=08 14=01 15=80 16=27 17=0c 18=10 19=02 1a=00 1b=00 1c=00 1d=00 1e=10 1f=00 20=0c 21=00 22=1a 23=00",
    "24=1a 25=00 26=00 27=00 2b=20 2c=12 2d=c0 30=6f 31=00 32=22 33=04 34=80 35=2f 36=1c 37=c0 38=44 39=00 3a=00 3b=ff 3c=ff 3d=00 3e=00 3f=01 4f=03 52=07 53=09 54=0b 55=01 56=03 57=05 5a=12 5b=00",
    "5c=40 5e=1f 5f=05 60=00 61=00 63=20 67=7f 68=7f 69=01 70=01 71=02 72=03 73=04 74=00 75=00 76=00 77=00 78=00 79=0f 7a=ff 7b=ff 7c=ff 7d=00 7e=2a 7f=f8 80=00 81=22 82=00 83=01 84=18 85=00 86=00",
    "87=00 93=00 94=00 95=00 9d=08 a0=12 a4=00 a5=20 a6=00 a7=00 a8=00 a9=00 aa=00 ab=30 b8=00 b9=38 ba=00 bd=00 be=00 bf=00",
];
const SCAN: [&str; 4] = [
    "01=22 02=78 04=02 05=48 06=f0 07=00 08=00 09=00 0a=40 0b=4c 0c=00 0d=00 11=00 12=04 13=08 14=01 15=80 16=27 17=0c 18=10 19=02 1a=00 1b=00 1c=20 1d=80 1e=20 1f=00 20=0c 21=00 22=1a 23=00 24=1a",
    "25=00 26=00 27=00 2b=20 2c=12 2d=c0 30=6f 31=00 32=22 34=80 35=2f 36=1c 37=c0 38=44 39=00 3a=00 3b=01 3c=ff 3d=00 3e=00 3f=01 4f=03 52=0b 53=0d 54=0f 55=01 56=05 57=07 5a=31 5b=79 5c=40 5e=1f",
    "5f=05 60=00 61=00 63=20 67=7f 68=7f 69=01 70=0a 71=0b 72=0c 73=0d 74=00 75=00 76=00 77=00 78=00 79=0f 7a=ff 7b=ff 7c=ff 7d=00 7e=36 7f=b0 80=00 81=22 82=00 83=01 84=18 85=00 86=00 87=00 93=00",
    "94=00 95=00 9d=08 a0=12 a4=00 a5=20 a6=00 a7=00 a8=00 a9=00 aa=00 ab=30 b8=00 b9=38 ba=00 bd=00 be=00 bf=00 03=20 33=04",
];
const FRONT_END: [u16; 8] = [0xF8, 0x80, 0, 0, 0, 0, 0, 0];
const NO_CHANNEL_PERIODS: &str = "8a=00 8b=00 8c=00 8d=00 8e=00 8f=00 90=00 91=00 92=00";
const SHORT_WINDOW: &str = "82=00 83=00 84=40 85=00 86=02 87=40";

/// Registers and values written as `reg=value`, in hex.
fn regs(text: &str) -> Vec<(u16, u8)> {
    let hex = |s| u16::from_str_radix(s, 16).expect("hex");
    text.split_whitespace().map(|p| p.split_once('=').map(|(r, v)| (hex(r), hex(v) as u8)).expect("reg=value")).collect()
}

/// A value over `size` registers, as `reg=value`.
fn wide(first: u16, value: u32, size: u16) -> String {
    (0..size).map(|i| format!("{:x}={:x} ", first + i, value >> (8 * (size - 1 - i)) & 0xFF)).collect()
}

/// The part of the film a scan takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub dpi: u32,
    /// Pixels of the sensor, the last left out.
    pub first: u32,
    pub last: u32,
    /// The carriage's steps from the reference to the first line.
    pub feed: u32,
    pub lines: usize,
}

/// The windows scanned on owners' scanners, one for each resolution.
pub const WINDOWS: [Window; 5] = [
    Window { dpi: 600, first: 242, last: 10610, feed: 13124, lines: 605 },
    Window { dpi: 1200, first: 410, last: 10370, feed: 13524, lines: 1147 },
    Window { dpi: 2400, first: 410, last: 10370, feed: 13524, lines: 2293 },
    Window { dpi: 3600, first: 410, last: 10370, feed: 13524, lines: 3439 },
    Window { dpi: 7200, first: 410, last: 10370, feed: 13524, lines: 6881 },
];

impl Window {
    pub fn pixels(&self) -> usize {
        ((self.last - self.first) * self.dpi / SENSOR_DPI) as usize
    }

    pub fn line_bytes(&self) -> usize {
        self.pixels() * 6
    }

    /// Line periods of a line, less one: a long line is not sent in one.
    fn turns(&self, still: bool) -> u32 {
        if still { (self.line_bytes().div_ceil(19920) - 1) as u32 } else { (self.line_bytes() > 29880) as u32 }
    }

    /// Whether it lies where the recordings have been.
    fn check(&self) -> Result<()> {
        let end = self.feed + (self.lines as u32 * STEPS_PER_INCH).div_ceil(self.dpi);
        if self.first < FIRST_PIXEL || self.last > LAST_PIXEL || self.first >= self.last || self.feed < FIRST_FEED || end > LAST_STEP {
            return Err(Error::Invalid("the window lies outside the carriage's known travel".into()));
        }
        Ok(())
    }

    fn width(&self, pixels: usize) -> String {
        wide(0x28, 10851 + (pixels / if self.dpi >= 3600 { 2 } else { 4 }) as u32, 3)
    }

    fn across(&self) -> String {
        format!("80=00 81=40 82=00 {} 85=00 {} {}", wide(0x83, self.first, 2), wide(0x86, self.last, 2), wide(0x2C, self.dpi / 6, 2))
    }

    fn table(&self, period: u32) -> Vec<u16> {
        curve(TICK_NS, (30, 20000, 260), Some(period))
    }
}

fn buffers(bytes: usize) -> usize {
    bytes.div_ceil(0x2000).max(1)
}

fn fast_table() -> Vec<u8> {
    packed(&curve(TICK_NS, (30, 12000, 260), None))
}

/// The levels the shading table aims open light at, of 0x10000, and those of
/// the black: of the front end's gains after the white lines, too.
#[derive(Debug, Clone)]
pub struct Aim {
    open: [u32; 3],
    /// The gains of the pass over those of the calibration.
    raised: [f64; 3],
    black: i32,
}

impl Aim {
    /// Open light at three quarters of full scale, black at 0.
    pub fn linear() -> Self {
        Aim { open: [0xC000; 3], raised: [1.0; 3], black: 0 }
    }

    /// VueScan's, for color or infrared.
    #[cfg(test)]
    pub fn vuescan(infrared: bool) -> Self {
        if infrared {
            Aim { open: [0x13000; 3], raised: [1.0; 3], black: 0x800 }
        } else {
            Aim { open: [66846, 66191, 66846], raised: [1.07, 1.10, 1.12], black: 0x100 }
        }
    }
}

/// Where an 8200i stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StageC {
    /// Just switched on, or left by another program.
    NotStarted,
    /// Started; the lamp may have been left on by another program.
    Ready { lamp: bool },
    /// The carriage is not at home.
    Away { scanning: bool },
    Moving { scanning: bool, hangs: bool },
}

const TOLD_BY: [u16; 8] = [0x0B, 0x16, 0x17, 0x30, 0x34, 0x02, 0x100, STATUS];

impl StageC {
    fn of([r0b, r16, r17, r30, r34, r02, r100, status]: [u8; 8]) -> StageC {
        let scanning = r100 & 1 != 0;
        if status & MOTOR != 0 {
            return StageC::Moving { scanning, hangs: status & EMPTY != 0 && status & FEED_DONE == 0 && r02 & 0x10 == 0 };
        }
        if status & HOME == 0 {
            return StageC::Away { scanning };
        }
        if [r0b, r16, r17, r30, r34] != [0x4C, 0x27, 0x0C, 0x6F, 0x80] {
            return StageC::NotStarted;
        }
        StageC::Ready { lamp: status & LAMP != 0 }
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

impl<B: Bus> Chip<B> {
    /// Where the scanner stands; nothing is written.
    pub fn stage_c(&mut self) -> Result<StageC> {
        self.at = "state";
        let mut r = [0; 8];
        for (v, reg) in r.iter_mut().zip(TOLD_BY) {
            *v = self.read(reg)?;
        }
        Ok(StageC::of(r))
    }

    fn w(&mut self, text: &str) -> Result<()> {
        self.write(&regs(text))
    }

    /// Poll the status until `done`.
    fn until(&mut self, what: &'static str, limit: Duration, mut done: impl FnMut(&mut Self, u8) -> Result<bool>) -> Result<()> {
        self.at = what;
        let began = self.bus.now();
        loop {
            let status = self.read(STATUS)?;
            if done(self, status)? {
                return Ok(());
            }
            if self.bus.now().saturating_sub(began) > limit {
                return self.fail(format!("not within {:.1} s (status {status:02x})", limit.as_secs_f64()));
            }
        }
    }

    fn until_stopped(&mut self, what: &'static str, limit: Duration) -> Result<()> {
        self.until(what, limit, |_, s| Ok(s & MOTOR == 0))
    }

    fn until_home(&mut self, limit: Duration) -> Result<()> {
        self.until("the carriage's way home", limit, |_, s| Ok(s & MOTOR == 0 && s & HOME != 0))
    }

    /// Make an 8200i ready to scan, whatever program left it. The start-up
    /// block makes the chip bring home a carriage that is not there.
    pub fn start_c(&mut self) -> Result<()> {
        // One on its way is given the time to arrive.
        let began = self.bus.now();
        let stage = loop {
            let stage = self.stage_c()?;
            if !matches!(stage, StageC::Moving { scanning: false, hangs: false }) || self.bus.now().saturating_sub(began) > COMES_HOME_LIMIT {
                break stage;
            }
            self.bus.sleep(ms(100));
        };
        let away = match stage {
            StageC::Ready { lamp: false } => return Ok(()),
            StageC::Ready { lamp: true } | StageC::NotStarted => false,
            StageC::Away { scanning: false } | StageC::Moving { scanning: false, hangs: false } => true,
            _ => return self.fail("the scanner is still in a scan: switch it off, wait 30 s, switch it on"),
        };
        self.sequence(|c| {
            c.at = "start";
            if away {
                c.way_home()?;
                c.until_home(COMES_HOME_LIMIT)?;
            }
            c.power_on()?;
            c.until_home(COMES_HOME_LIMIT)
        })
    }

    fn power_on(&mut self) -> Result<()> {
        POWER_ON.iter().try_for_each(|t| self.w(t))?;
        self.end_access(0x0C)?;
        for t in ["0b=44", "13=0f", "0b=4c", "03=10", "03=00"] {
            self.w(t)?;
        }
        self.front_end(0, &FRONT_END)?;
        ["33=07", "33=07", "33=17", "33=1f"].iter().try_for_each(|t| self.w(t))
    }

    /// What VueScan sent when it was opened again after a pass was cut off.
    fn way_home(&mut self) -> Result<()> {
        self.w("0e=00")?;
        for again in [false, true] {
            POWER_ON.iter().try_for_each(|t| self.w(&t.replace("36=1c", "36=04")))?;
            self.end_access(0x0E)?;
            if !again {
                ["0b=84", "13=0f", "0b=8c"].iter().try_for_each(|t| self.w(t))?;
                self.bus.sleep(ms(100));
                self.w("0a=40")?;
                self.front_end(0, &FRONT_END)?;
                self.bus.sleep(ms(50));
            }
        }
        Ok(())
    }

    /// Scan `window`, in color or by the infrared light; false when the sink
    /// stopped it. The carriage is home at the end, also after an error
    /// where it can be.
    pub fn scan_c(&mut self, window: &Window, infrared: bool, aim: &Aim, sink: Sink<'_>) -> Result<bool> {
        window.check()?;
        self.at = "scan";
        let r37 = self.read(0x37)?;
        if r37 & INFRARED != 0 && !infrared {
            self.write(&[(0x37, r37 & !INFRARED)])?;
        }
        let mut passing = false;
        let done = self.a_scan(window, infrared, aim, sink, &mut passing);
        if done.is_err() {
            // The first error is what tells.
            let _ = if passing { self.end_pass(infrared, true) } else { self.rest() };
        }
        let light = self.read(0x37).and_then(|v| self.write(&[(0x37, v & !INFRARED)]));
        let whole = done?;
        light?;
        Ok(whole)
    }

    /// The motor stopped, if it runs, the scan and the lamp off.
    fn rest(&mut self) -> Result<()> {
        if self.read(STATUS)? & MOTOR != 0 {
            self.stop()?;
        }
        ["01=22", "03=20", "03=10", "03=00"].iter().try_for_each(|t| self.w(t))
    }

    /// The end of a pass, `cut` short or not: the chip brings the carriage
    /// home by itself.
    fn end_pass(&mut self, infrared: bool, cut: bool) -> Result<()> {
        if cut {
            self.end_read()?;
        }
        if infrared {
            self.w("03=00")?;
            self.w("03=20")?;
        }
        ["03=30", "03=20", "01=22", "02=30", "03=10", "03=00"].iter().try_for_each(|t| self.w(t))?;
        let home = self.until_home(HOME_LIMIT);
        if home.is_err() && self.read(STATUS)? & MOTOR != 0 {
            let _ = self.stop();
        }
        home
    }

    fn a_scan(&mut self, window: &Window, infrared: bool, aim: &Aim, sink: Sink<'_>, passing: &mut bool) -> Result<bool> {
        // Awake, then the registers of the scan.
        let r33 = self.read(0x33)? | 0x10;
        self.end_access(0x0C)?;
        ["03=20", "03=30", "03=20", "03=30"].iter().try_for_each(|t| self.w(t))?;
        self.write(&[(0x33, r33)])?;
        self.write(&[(0x33, r33 | 0x08)])?;
        self.end_access(0x0C)?;
        SCAN.iter().try_for_each(|t| self.w(t))?;
        self.front_end(0, &FRONT_END)?;
        ["03=00", "03=20", "03=20", "03=30", "03=20", "03=30"].iter().try_for_each(|t| self.w(t))?;
        if infrared {
            self.w("03=20")?;
            self.w("37=f4")?;
        }
        self.w("02=18 ae=00 af=46 3d=00 3e=00 3f=01")?;
        self.fast_tables(&fast_table())?;
        self.start_motor()?;
        self.until_stopped("the first step", STEP_LIMIT)?;

        let calibration = self.codes(window)?;
        let gains = self.shading(window, infrared, aim, calibration)?;
        if !infrared {
            self.front_end(2, &gains)?;
        }
        self.clock_c()?;
        self.go_to_window(window)?;
        self.pass_c(window, infrared, sink, passing)
    }

    fn clock_c(&mut self) -> Result<()> {
        buffer_layout(16).iter().try_for_each(|l| self.write(l))
    }

    /// One block of lines with the carriage still, or setting off.
    fn block(&mut self, len: usize, white: bool) -> Result<Vec<u16>> {
        let mode = if white { 0x23 } else { 0x03 };
        self.start_scan(mode)?;
        self.until("the calibration's data", DATA_LIMIT, |_, s| Ok(s & EMPTY == 0))?;
        self.bulk(IMAGE, len, 0)?;
        let mut data = Vec::with_capacity(len);
        while data.len() < len {
            self.bus.bulk_in((len - data.len()).min(CHUNK), &mut data)?;
        }
        self.answered()?;
        if white {
            self.bus.sleep(ms(100));
        }
        self.write(&[(0x01, mode & !1)])?;
        self.until("the end of the calibration's lines", END_LIMIT, |c, s| Ok(s & MOTOR == 0 && c.read(0x100)? & 1 == 0))?;
        Ok(samples(&data))
    }

    fn answered(&mut self) -> Result<()> {
        if self.bus.control_in(0x8E, 0x18, 1)?.is_empty() { self.fail("no answer after the data") } else { Ok(()) }
    }

    /// The offsets that bring black to 0, and what it moves by.
    fn zero_c(&mut self, clear: [u8; 3]) -> Result<([i32; 3], [i32; 3])> {
        let mut black = [[0; 3]; 2];
        for (i, code) in OFFSETS.into_iter().enumerate() {
            self.front_end(5, &[code; 3])?;
            for v in if i == 0 { clear } else { [7; 3] } {
                self.write(&[(0x0D, v)])?;
            }
            black[i] = levels::black(&self.block(SHORT_PIXELS * 6, false)?, COVERED);
        }
        let span: [i32; 3] = std::array::from_fn(|c| black[1][c] - black[0][c]);
        if span.iter().any(|&s| s < 1000) {
            return self.fail(format!("black does not follow the offsets: {black:?}"));
        }
        Ok((std::array::from_fn(|c| levels::moved(OFFSETS[1] as i32, -black[1][c], span[c])), span))
    }

    /// Gains, offsets that bring black to 0, and what black moves by.
    fn codes(&mut self, window: &Window) -> Result<([u16; 3], [i32; 3], [i32; 3])> {
        self.at = "scan, front end";
        let mut period = packed(&[LINE_PERIOD as u16; 2]);
        period.resize(512, 0);
        for address in SCAN_TABLES {
            self.upload(address, &period, 4, false)?;
        }
        self.clock_c()?;
        self.write(&[(0x114, 0x80)])?;
        self.write(&[(0x115, 0x80)])?;
        self.w(&format!("02=00 3d=00 3e=00 3f=01 {} 1c=20 {NO_CHANNEL_PERIODS} 2c=04 2d=b0 80=00 81=40 {SHORT_WINDOW} 04=42 01=02 05=40 a2=00 a3=00", wide(0x7D, LINE_PERIOD, 3)))?;
        self.w(&format!("a6=00 a7=01 a8=00 a9=01 1d=80 a4=00 a5=01 ac=00 ad=01 0d=04 25=00 26=00 27=01 {} 2b=02", window.width(SHORT_PIXELS)))?;
        self.front_end(2, &[0; 3])?;
        let (offsets, _) = self.zero_c([5, 5, 7])?;
        self.front_end(5, &offsets.map(offset_code))?;
        self.clock_c()?;
        let width = regs(&window.width(LINE_PIXELS));
        self.w("01=02 04=42 05=40 3d=00 3e=00 3f=01 a6=00 a7=01 a8=00 a9=01 2c=04 2d=b0 02=00 a2=00 a3=00 1d=80 a4=00 a5=01 ac=00 ad=01 80=00 81=40 82=00 83=00 84=40 85=00 86=28 87=ca 25=00 26=00 27=01 28=00")?;
        self.write(&[width[1], width[2], (0x2B, 0x17)])?;
        self.front_end(2, &[0; 3])?;
        self.write(&[(0x0D, 7)])?;
        self.write(&[(0x0D, 7)])?;
        let white = levels::white(&self.block(LINE_PIXELS * 6, false)?);
        let gains = white.map(|w| levels::gain_code(LINE_LEVEL / w.max(1) as f64));
        if gains.contains(&levels::LAST_GAIN) {
            return self.fail(format!("the lamp gives too little light: {white:?}"));
        }
        self.front_end(2, &gains)?;
        self.w(SHORT_WINDOW)?;
        let (offsets, span) = self.zero_c([7; 3])?;
        self.front_end(5, &offsets.map(offset_code))?;
        Ok((gains, offsets, span))
    }

    /// The shading table, from dark lines then white ones; the gains of the
    /// pass.
    fn shading(&mut self, window: &Window, infrared: bool, aim: &Aim, (gains, offsets, span): ([u16; 3], [i32; 3], [i32; 3])) -> Result<[u16; 3]> {
        let (line, turns) = (window.line_bytes(), format!("1d={:x}", 0x80 | window.turns(true)));
        self.at = "scan, dark lines";
        self.w(if infrared { "37=30" } else { "03=20" })?;
        self.bus.sleep(ms(300));
        self.clock_c()?;
        let across = window.across();
        self.w(&format!("01=02 04=42 05=40 3d=00 3e=00 3f=01 a6=00 a7=01 a8=00 a9=01 02=00 {across} a2=00 a3=01 {turns} ac=00 ad=01 0d=07 a4=00 a5=01 25=00 26=00 27=80"))?;
        let width = window.width(window.pixels());
        self.w(&format!("{width} 2b={:x}", buffers(3 * line)))?;
        // The dark lines of the infrared keep black at 0.
        let dark_offsets = if infrared { offsets } else { std::array::from_fn(|c| levels::moved(offsets[c], DARK_LEVEL, span[c])) };
        if !infrared {
            self.front_end(5, &dark_offsets.map(offset_code))?;
        }
        let dark = shading_level(&self.block(SHADING_LINES * line, false)?, line / 2);
        let (wire, announced) = levels::table(dark.iter().map(|&d| (d, UNITY)));
        self.upload(SHADING, &wire, announced, true)?;

        self.at = "scan, white lines";
        self.w(if infrared { "37=b4" } else { "03=30" })?;
        let white_offsets: [i32; 3] = std::array::from_fn(|c| levels::moved(dark_offsets[c], aim.black, span[c]));
        self.front_end(5, &white_offsets.map(offset_code))?;
        self.clock_c()?;
        let table = window.table(LINE_PERIOD / 4 * (window.turns(true) + 1));
        for address in SCAN_TABLES {
            self.upload(address, &packed(&table), 2 * table.len(), false)?;
        }
        let n = steps(&table) as u32;
        self.w(&format!("01=22 04=42 05=40 3d=00 3e=00 3f=01 a6=00 a7=01 a8=00 a9=01 {across} 02=10 a2=00 a3=00 {turns} ac=00 ad=01 0d=07 3b=00 1c=20 {} aa=00", wide(0xA4, n, 2)))?;
        self.w(&format!("ab={n:x} {width} 2b={:x} 25=00 26=00 27=80", buffers(line * if window.turns(true) > 0 { 2 } else { 1 })))?;
        let white = shading_level(&self.block(SHADING_LINES * line, true)?, line / 2);
        let (wire, announced) = levels::table(dark.iter().zip(&white).enumerate().map(|(i, (&d, &w))| (d, levels::shading_gain(w, aim.open[i % 3], UNITY))));
        self.upload(SHADING, &wire, announced, true)?;
        self.w("0a=40")?;
        Ok(std::array::from_fn(|c| levels::gain_code(levels::code_gain(gains[c]) * aim.raised[c] + 1e-9)))
    }

    /// The carriage to its reference, then to the first line.
    fn go_to_window(&mut self, window: &Window) -> Result<()> {
        let period = wide(0x7D, LINE_PERIOD, 3);
        let n = steps(&self.pass_table(window)) as u32;
        self.w(&format!("3b=01 01=22 04=42 05=48 {} a6=00 a7=00 a8=00 a9=00 {period} {} 1d={:x} 1c=20 {} {} 02=18 ae=00", wide(0x3D, LAST_STEP, 3), window.across(), 0x80 | window.turns(false), wide(0xA4, n, 2), wide(0xAA, n, 2)))?;
        self.w("af=7f")?;
        self.fast_tables(&packed(&curve(TICK_NS, (60, 2400, 360), None)))?;
        self.at = "the carriage's way to its reference";
        // The byte of the last way home may still wait.
        let mut waiting = 0;
        while self.bus.interrupt(ms(20))?.is_some() {
            waiting += 1;
            if waiting == 16 {
                return self.fail("the interrupt endpoint does not fall silent");
            }
        }
        self.start_motor()?;
        let began = self.bus.now();
        loop {
            let took = self.bus.now().saturating_sub(began);
            if took >= REFERENCE_LATE {
                return self.fail("the carriage did not report its reference");
            }
            // Another byte is a button's.
            if self.bus.interrupt(REFERENCE_LATE - took)? == Some(REFERENCE) {
                break;
            }
        }
        if self.bus.now().saturating_sub(began) < REFERENCE_EARLY {
            return self.fail("the carriage reported its reference too early");
        }
        self.w("02=08")?;
        self.w("3d=00 3e=00 3f=01")?;
        self.until_stopped("the stop at the reference", STEP_LIMIT)?;
        self.w("02=18")?;
        self.w(&format!("{} 02=18 {period} 1c=20 {NO_CHANNEL_PERIODS} ae=00 af=ff", wide(0x3D, window.feed, 3)))?;
        self.fast_tables(&fast_table())?;
        self.start_motor()?;
        self.until_stopped("the carriage's way to the frame", ms(150 + window.feed as u64 * 125 / 1000))
    }

    fn pass_table(&self, window: &Window) -> Vec<u16> {
        window.table(LINE_PERIOD * window.dpi * (window.turns(false) + 1) / STEPS_PER_INCH)
    }

    fn pass_c(&mut self, window: &Window, infrared: bool, sink: Sink<'_>, passing: &mut bool) -> Result<bool> {
        self.at = "scan, set-up of the pass";
        let table = self.pass_table(window);
        for address in SCAN_TABLES {
            self.upload(address, &packed(&table), 2 * table.len(), false)?;
        }
        self.w(if infrared { "03=20" } else { "03=30" })?;
        let ramp: u32 = table[..steps(&table)].iter().map(|&t| t as u32).sum();
        let held = buffers(((ramp + LINE_PERIOD) / LINE_PERIOD) as usize * window.line_bytes());
        self.w(&format!(
            "02=30 3d=00 3e=00 3f=01 {} 1c=20 {NO_CHANNEL_PERIODS} ae=00 af=ff ac=00 ad=01 0d=07 {} 2b={held:x} {} 05=40",
            wide(0x7D, LINE_PERIOD, 3),
            window.width(window.pixels()),
            wide(0x25, window.lines as u32, 3)
        ))?;
        *passing = true;
        self.start_scan(0x23)?;
        self.until("the pass's data", DATA_LIMIT, |_, s| Ok(s & EMPTY == 0))?;
        self.at = "scan";
        // One request for the whole pass.
        let mut left = window.lines * window.line_bytes();
        self.bulk(IMAGE, left, 8)?;
        let mut chunk = Vec::with_capacity(CHUNK);
        while left > 0 {
            chunk.clear();
            self.bus.bulk_in(left.min(CHUNK), &mut chunk)?;
            left -= chunk.len();
            if !sink(&chunk) && left > 0 {
                *passing = false;
                self.end_pass(infrared, true)?;
                return Ok(false);
            }
        }
        self.answered()?;
        *passing = false;
        self.end_pass(infrared, false)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::replay::{line, Replay};
    use super::*;
    use std::collections::VecDeque;

    #[test]
    fn stages_and_windows() {
        let ready = [0x4C, 0x27, 0x0C, 0x6F, 0x80, 0x78, 0xB0, 0xD8];
        let with = |i: usize, v: u8| {
            let mut r = ready;
            r[i] = v;
            StageC::of(r)
        };
        assert_eq!(StageC::of(ready), StageC::Ready { lamp: false });
        assert_eq!(with(7, 0xDC), StageC::Ready { lamp: true });
        assert_eq!(with(0, 0x6C), StageC::NotStarted);
        assert_eq!(with(7, 0xD0), StageC::Away { scanning: false });
        assert_eq!(with(7, 0xC9), StageC::Moving { scanning: false, hangs: false });
        assert_eq!(StageC::of([0x4C, 0x27, 0x0C, 0x6F, 0x80, 0x08, 0xB1, 0xC9]), StageC::Moving { scanning: true, hangs: true });
        assert!(WINDOWS.iter().all(|w| w.check().is_ok()));
        assert!(Window { feed: 20000, ..WINDOWS[4] }.check().is_err() && Window { last: 10611, ..WINDOWS[0] }.check().is_err());
    }

    fn scanner(text: &str) -> Chip<Replay> {
        let mut c = Chip::new(Replay::new(text));
        c.bus.free = vec![0x5D, 0x5E];
        c
    }

    fn replayed(text: &str, dpi: u32, infrared: bool, reg33: u8, stop_after: usize) {
        let mut w = *WINDOWS.iter().find(|w| w.dpi == dpi).unwrap();
        if dpi == 7200 {
            // Three lines fewer than VueScan's, that day.
            w.lines = 6878;
        }
        let mut c = scanner(text);
        // What was read before the scan is another program's order.
        c.bus.seek(0, |d, v| (d, v) == (&[0x0C], 0x8C));
        c.bus.put_back(0x33, reg33);
        c.bus.put_back(0x37, 0xB0);
        let short = |v: u16| line(SHORT_PIXELS, [v; 3], [v; 3]);
        c.bus.images = VecDeque::from([short(2500), short(6000), line(LINE_PIXELS, [0; 3], [30000; 3]), short(5000), short(9000)]);
        for level in [1500, 50000] {
            let mut left = line(w.pixels(), [level; 3], [level; 3]).repeat(SHADING_LINES);
            while !left.is_empty() {
                let rest = left.split_off(left.len().min(CHUNK));
                c.bus.images.push_back(left);
                left = rest;
            }
        }
        let mut got = 0;
        let whole = c.scan_c(&w, infrared, &Aim::vuescan(infrared), &mut |d| {
            got += d.len();
            got < stop_after
        });
        assert_eq!(whole.unwrap(), stop_after == usize::MAX);
        assert!(got == w.lines * w.line_bytes() || got >= stop_after);
    }

    #[test]
    fn started_as_optiscan_starts_it() {
        let mut c = scanner(include_str!("testdata/of8200i-start.txt"));
        c.bus.seek(0, |d, v| v == 0x83 && d.len() == 64);
        c.sequence(|c| {
            c.power_on()?;
            c.until_home(COMES_HOME_LIMIT)
        }).unwrap();
    }

    /// Scans that OptiScan's driver made on an owner's scanner.
    #[test]
    fn scans_as_they_ran_on_a_scanner() {
        replayed(include_str!("testdata/of8200i-preview600.txt"), 600, false, 0x1F, usize::MAX);
        replayed(include_str!("testdata/of8200i-infrared3600.txt"), 3600, true, 0x07, usize::MAX);
        replayed(include_str!("testdata/of8200i-scan7200.txt"), 7200, false, 0x1F, usize::MAX);
        // Stopped by its owner.
        replayed(include_str!("testdata/of8200i-cancel.txt"), 3600, false, 0x07, 25_690_112);
    }
}
