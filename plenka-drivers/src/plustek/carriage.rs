// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from OptiScan 135, Copyright (c) 2026 sasha_nordiclab (MIT, see mod.rs).

//! The OpticFilm 8200i and 8300i (`machine.rs`): the holder is pushed by
//! hand, a carriage moves inside. The same chip as the 135's in another
//! machine: the moves of a 135 must never be sent to it. A scan calibrates,
//! takes the carriage to its reference (the byte 04), then to the window,
//! makes one pass, and the chip brings the carriage home.

use super::chip::*;
use super::levels::{self, offset_code, samples, shading_level, OFFSETS};
use super::machine::{Machine, Take, Window};
use super::scan::Sink;
use super::shape::{buffer_layout, LINE_PERIOD, SHADING_LINES, SHORT_PIXELS};
use super::tables::{packed, steps};
use super::usb::Bus;
use crate::Result;
use std::time::Duration;

/// The carriage at its reference, or back there: an interrupt byte.
const REFERENCE: u8 = 0x04;
/// Asked for on the way to the reference, not reached.
const REFERENCE_FEED: u32 = 28292;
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
/// Bytes of a request of an 8300i, for its tables and whole lines.
const REQUEST: usize = 61440;
/// The light of an 8300i settles, on or off.
const SETTLES: Duration = Duration::from_millis(500);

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
/// Bytes an 8300i's program keeps in the scanner's memory.
const MEMORY: [(u32, [u8; 34]); 2] = [(0x000F_FF00, [0; 34]), (0x000F_FF01, {
    let mut m = [0; 34];
    m[32] = 0x33;
    m
})];
/// An 8300i's rest at the start, and its sensor's timing before the still
/// lines.
const REST: &str = "a2=00 a3=00 a4=00 a6=00 a7=00 a8=00 a9=00 aa=00 ac=00 ad=01 ae=00";
const TIMING: &str = "04=42 05=40 06=10 0b=6c 1c=20 1d=80 1e=20 3b=01 52=08 53=0a 54=00 55=02 56=04 57=06 5a=22 5b=4a 70=06 71=07 72=07 73=08 81=40";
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

/// MAXWD.
fn width(w: &Window, pixels: usize) -> String {
    wide(0x28, 10851 + (pixels / if w.dpi >= 3600 { 2 } else { 4 }) as u32, 3)
}

fn across(w: &Window) -> String {
    format!("80=00 81=40 82=00 {} 85=00 {} {}", wide(0x83, w.first, 2), wide(0x86, w.last, 2), wide(0x2C, w.dpi / 6, 2))
}

fn buffers(bytes: usize) -> usize {
    bytes.div_ceil(0x2000).max(1)
}

/// Reg 0x2b where the carriage gets up to speed: the lines of the ramp and
/// one more.
fn ramp_buffers(table: &[u16], period: u32, line: usize) -> usize {
    let ramp: u32 = table[..steps(table)].iter().map(|&t| t as u32).sum();
    buffers(((ramp + period) / period) as usize * line)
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

/// Where the scanner stands.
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
    fn of(started: &[u8], [r0b, r16, r17, r30, r34, r02, r100, status]: [u8; 8]) -> StageC {
        let scanning = r100 & 1 != 0;
        if status & MOTOR != 0 {
            return StageC::Moving { scanning, hangs: status & EMPTY != 0 && status & FEED_DONE == 0 && r02 & 0x10 == 0 };
        }
        if status & HOME == 0 {
            return StageC::Away { scanning };
        }
        if !started.contains(&r0b) || [r16, r17, r30, r34] != [0x27, 0x0C, 0x6F, 0x80] {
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
    pub fn stage_c(&mut self, of: &Machine) -> Result<StageC> {
        self.at = "state";
        let mut r = [0; 8];
        for (v, reg) in r.iter_mut().zip(TOLD_BY) {
            *v = self.read(reg)?;
        }
        Ok(StageC::of(of.started, r))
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

    /// Make the scanner ready to scan, whatever program left it. The start-up
    /// block makes an 8200i's chip bring home a carriage that is not there;
    /// no way home of an 8300i's is known.
    pub fn start_c(&mut self, of: &Machine) -> Result<()> {
        // One on its way is given the time to arrive.
        let began = self.bus.now();
        let stage = loop {
            let stage = self.stage_c(of)?;
            if !matches!(stage, StageC::Moving { scanning: false, hangs: false }) || self.bus.now().saturating_sub(began) > COMES_HOME_LIMIT {
                break stage;
            }
            self.bus.sleep(ms(100));
        };
        let away = match stage {
            StageC::Ready { lamp: false } => return Ok(()),
            // Its scans begin with the start-up block.
            StageC::Ready { .. } if of.anew => return Ok(()),
            StageC::Ready { lamp: true } | StageC::NotStarted => false,
            StageC::Away { scanning: false } | StageC::Moving { scanning: false, hangs: false } if !of.anew => true,
            StageC::Away { .. } => return self.fail("the carriage is not at home: switch the scanner off, wait 30 s, switch it on"),
            _ => return self.fail("the scanner is still in a scan: switch it off, wait 30 s, switch it on"),
        };
        self.sequence(|c| {
            c.at = "start";
            if away {
                c.way_home()?;
                c.until_home(COMES_HOME_LIMIT)?;
            }
            if of.anew {
                c.start_up(of)?;
                c.w("03=10")?;
                c.w("03=00")?;
            } else {
                c.power_on()?;
            }
            c.until_home(COMES_HOME_LIMIT)
        })
    }

    /// The whole start-up block of an 8300i.
    fn start_up(&mut self, of: &Machine) -> Result<()> {
        for (address, bytes) in &MEMORY {
            self.upload(*address, bytes, bytes.len(), false)?;
        }
        POWER_ON.iter().try_for_each(|t| self.w(t))?;
        self.end_access(0x0E)?;
        ["0b=84", "13=0f", "0b=8c"].iter().try_for_each(|t| self.w(t))?;
        self.clock_c()?;
        self.front_end(0, &FRONT_END)?;
        self.w(REST)?;
        self.fast_tables(&packed(&of.fast_table()))?;
        self.scan_tables(&of.table(of.line_period()))
    }

    fn scan_tables(&mut self, table: &[u16]) -> Result<()> {
        SCAN_TABLES.iter().try_for_each(|&a| self.upload(a, &packed(table), 2 * table.len(), false))
    }

    /// The infrared light of an 8300i: the other bits of its register are
    /// written back as they read.
    fn infrared_c(&mut self, on: bool) -> Result<()> {
        let v = self.read(0x37)?;
        self.write(&[(0x37, if on { v | INFRARED } else { v & !INFRARED })])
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

    /// Make the pass `t`, in color or by the infrared light; false when the sink
    /// stopped it. The carriage is home at the end, also after an error
    /// where it can be.
    pub fn scan_c(&mut self, t: &Take, aim: &Aim, sink: Sink<'_>) -> Result<bool> {
        t.check()?;
        self.at = "scan";
        let r37 = self.read(0x37)?;
        if r37 & INFRARED != 0 && !t.infrared {
            self.write(&[(0x37, r37 & !INFRARED)])?;
        }
        let mut passing = false;
        let done = self.a_scan(t, aim, sink, &mut passing);
        if done.is_err() {
            // The first error is what tells.
            let _ = if passing { self.end_pass(t, true) } else { self.rest() };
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
    fn end_pass(&mut self, t: &Take, cut: bool) -> Result<()> {
        // An 8300i's pass is read by requests, and stops between two.
        if cut && !t.of.anew {
            self.end_read()?;
        }
        if t.infrared && !t.of.anew {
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

    fn a_scan(&mut self, t: &Take, aim: &Aim, sink: Sink<'_>, passing: &mut bool) -> Result<bool> {
        if t.of.anew { self.set_up_anew(t)? } else { self.set_up_c(t)? }
        let calibration = self.codes(t)?;
        let gains = self.shading(t, aim, calibration)?;
        // An 8300i keeps those of its white lines.
        if !t.infrared && !t.of.anew {
            self.front_end(2, &gains)?;
        }
        self.clock_c()?;
        self.go_to_window(t)?;
        self.pass_c(t, sink, passing)
    }

    fn set_up_anew(&mut self, t: &Take) -> Result<()> {
        let clock = |c: &mut Self| {
            c.end_access(0x0E)?;
            c.end_access(t.of.clock)?;
            c.w("0b=6c")?;
            c.w("13=08")
        };
        clock(self)?;
        self.start_up(t.of)?;
        clock(self)?;
        if t.infrared {
            self.w("03=20")?;
            self.infrared_c(true)?;
        } else {
            self.w("03=30")?;
        }
        self.bus.sleep(SETTLES);
        self.w(&format!("{TIMING} {NO_CHANNEL_PERIODS}"))?;
        self.w("33=04")?;
        self.w("af=46")
    }

    fn set_up_c(&mut self, t: &Take) -> Result<()> {
        // Awake, then the registers of the scan.
        let r33 = self.read(0x33)? | 0x10;
        self.end_access(t.of.clock)?;
        ["03=20", "03=30", "03=20", "03=30"].iter().try_for_each(|t| self.w(t))?;
        self.write(&[(0x33, r33)])?;
        self.write(&[(0x33, r33 | 0x08)])?;
        self.end_access(t.of.clock)?;
        SCAN.iter().try_for_each(|t| self.w(t))?;
        self.front_end(0, &FRONT_END)?;
        ["03=00", "03=20", "03=20", "03=30", "03=20", "03=30"].iter().try_for_each(|t| self.w(t))?;
        if t.infrared {
            self.w("03=20")?;
            self.w("37=f4")?;
        }
        self.w("02=18 ae=00 af=46 3d=00 3e=00 3f=01")?;
        self.fast_tables(&packed(&t.of.fast_table()))?;
        self.start_motor()?;
        self.until_stopped("the first step", STEP_LIMIT)
    }

    fn clock_c(&mut self) -> Result<()> {
        buffer_layout(16).iter().try_for_each(|l| self.write(l))
    }

    /// One block of lines with the carriage still, or setting off.
    fn block(&mut self, len: usize, white: bool, anew: bool) -> Result<Vec<u16>> {
        let mode = if white { 0x23 } else { 0x03 };
        self.start_scan(mode)?;
        self.until("the calibration's data", DATA_LIMIT, |_, s| Ok(s & EMPTY == 0))?;
        self.bulk(IMAGE, len, 0)?;
        let mut data = Vec::with_capacity(len);
        while data.len() < len {
            self.bus.bulk_in((len - data.len()).min(CHUNK), &mut data)?;
        }
        self.answered()?;
        if white && !anew {
            self.bus.sleep(ms(100));
        }
        self.write(&[(0x01, mode & !1)])?;
        self.until("the end of the calibration's lines", END_LIMIT, |c, s| Ok(s & MOTOR == 0 && (anew || c.read(0x100)? & 1 == 0)))?;
        Ok(samples(&data))
    }

    fn answered(&mut self) -> Result<()> {
        // What an 8300i answers is not known.
        if self.judged && self.bus.control_in(0x8E, 0x18, 1)?.is_empty() { self.fail("no answer after the data") } else { Ok(()) }
    }

    /// The offsets that bring black to 0, and what it moves by.
    fn zero_c(&mut self, clear: &[u8], anew: bool) -> Result<([i32; 3], [i32; 3])> {
        let mut black = [[0; 3]; 2];
        for (i, code) in OFFSETS.into_iter().enumerate() {
            self.front_end(5, &[code; 3])?;
            for &v in if i == 0 || anew { clear } else { &[7; 3] } {
                self.write(&[(0x0D, v)])?;
            }
            black[i] = levels::black(&self.block(SHORT_PIXELS * 6, false, anew)?, COVERED);
        }
        let span: [i32; 3] = std::array::from_fn(|c| black[1][c] - black[0][c]);
        if span.iter().any(|&s| s < 1000) {
            return self.fail(format!("black does not follow the offsets: {black:?}"));
        }
        Ok((std::array::from_fn(|c| levels::moved(OFFSETS[1] as i32, -black[1][c], span[c])), span))
    }

    /// Gains, offsets that bring black to 0, and what black moves by.
    fn codes(&mut self, t: &Take) -> Result<([u16; 3], [i32; 3], [i32; 3])> {
        self.at = "scan, front end";
        let (window, anew) = (t.window, t.of.anew);
        // Reg 0x0d before a line: once is enough for an 8300i.
        let clear = |n: &'static [u8]| if anew { &[7][..] } else { n };
        if !anew {
            let mut period = packed(&[LINE_PERIOD as u16; 2]);
            period.resize(512, 0);
            for address in SCAN_TABLES {
                self.upload(address, &period, 4, false)?;
            }
        }
        self.clock_c()?;
        self.write(&[(0x114, 0x80)])?;
        self.write(&[(0x115, 0x80)])?;
        self.w(&format!("02=00 3d=00 3e=00 3f=01 {} 1c=20 {NO_CHANNEL_PERIODS} 2c=04 2d=b0 80=00 81=40 {SHORT_WINDOW} 04=42 01=02 05=40 a2=00 a3=00", wide(0x7D, t.of.line_period(), 3)))?;
        self.w(&format!("a6=00 a7=01 a8=00 a9=01 1d=80 a4=00 a5=01 ac=00 ad=01 {}25=00 26=00 27=01 {} 2b=02", if anew { "" } else { "0d=04 " }, width(window, SHORT_PIXELS)))?;
        self.front_end(2, &[0; 3])?;
        let (offsets, _) = self.zero_c(clear(&[5, 5, 7]), anew)?;
        self.front_end(5, &offsets.map(offset_code))?;
        self.clock_c()?;
        let width = regs(&width(window, LINE_PIXELS));
        self.w("01=02 04=42 05=40 3d=00 3e=00 3f=01 a6=00 a7=01 a8=00 a9=01 2c=04 2d=b0 02=00 a2=00 a3=00 1d=80 a4=00 a5=01 ac=00 ad=01 80=00 81=40 82=00 83=00 84=40 85=00 86=28 87=ca 25=00 26=00 27=01 28=00")?;
        self.write(&[width[1], width[2], (0x2B, 0x17)])?;
        self.front_end(2, &[0; 3])?;
        for &v in clear(&[7, 7]) {
            self.write(&[(0x0D, v)])?;
        }
        let white = levels::white(&self.block(LINE_PIXELS * 6, false, anew)?);
        let gains = white.map(|w| levels::gain_code(LINE_LEVEL / w.max(1) as f64));
        if gains.contains(&levels::LAST_GAIN) {
            return self.fail(format!("the lamp gives too little light: {white:?}"));
        }
        self.front_end(2, &gains)?;
        self.w(SHORT_WINDOW)?;
        let (offsets, span) = self.zero_c(clear(&[7; 3]), anew)?;
        self.front_end(5, &offsets.map(offset_code))?;
        Ok((gains, offsets, span))
    }

    /// The shading table, from dark lines then white ones; the gains of the
    /// pass.
    fn shading(&mut self, t: &Take, aim: &Aim, (gains, offsets, span): ([u16; 3], [i32; 3], [i32; 3])) -> Result<[u16; 3]> {
        let (window, infrared, anew) = (t.window, t.infrared, t.of.anew);
        let (line, turns) = (window.line_bytes(), format!("1d={:x}", 0x80 | t.turns(true)));
        self.at = "scan, dark lines";
        match infrared {
            true if anew => self.infrared_c(false)?,
            true => self.w("37=30")?,
            false => self.w("03=20")?,
        }
        self.bus.sleep(if anew { SETTLES } else { ms(300) });
        self.clock_c()?;
        let across = across(window);
        self.w(&format!("01=02 04=42 05=40 3d=00 3e=00 3f=01 a6=00 a7=01 a8=00 a9=01 02=00 {across} a2=00 a3=01 {turns} ac=00 ad=01 0d=07 a4=00 a5=01 25=00 26=00 27=80"))?;
        let width = width(window, window.pixels());
        self.w(&format!("{width} 2b={:x}", buffers(3 * line)))?;
        // The dark lines of the infrared keep black at 0.
        let dark_offsets = if infrared { offsets } else { std::array::from_fn(|c| levels::moved(offsets[c], DARK_LEVEL, span[c])) };
        if !infrared {
            self.front_end(5, &dark_offsets.map(offset_code))?;
        }
        let dark = shading_level(&self.block(SHADING_LINES * line, false, anew)?, line / 2);
        let (wire, announced) = levels::table(dark.iter().map(|&d| (d, UNITY)));
        self.shading_table(&wire, announced, anew)?;

        self.at = "scan, white lines";
        match infrared {
            true if anew => self.infrared_c(true)?,
            true => self.w("37=b4")?,
            false => self.w("03=30")?,
        }
        let white_offsets: [i32; 3] = std::array::from_fn(|c| levels::moved(dark_offsets[c], aim.black, span[c]));
        self.front_end(5, &white_offsets.map(offset_code))?;
        self.clock_c()?;
        let table = t.of.table(t.of.line_period() / 4 * (t.turns(true) + 1));
        self.scan_tables(&table)?;
        if anew {
            self.bus.sleep(SETTLES);
        }
        let held = if anew { ramp_buffers(&table, t.of.line_period(), line) } else { buffers(line * if t.turns(true) > 0 { 2 } else { 1 }) };
        let n = steps(&table) as u32;
        self.w(&format!("01=22 04=42 05=40 3d=00 3e=00 3f=01 a6=00 a7=01 a8=00 a9=01 {across} 02={} a2=00 a3=00 {turns} ac=00 ad=01 0d=07 3b=00 1c=20 {} aa=00", if anew { "30" } else { "10" }, wide(0xA4, n, 2)))?;
        self.w(&format!("ab={n:x} {width} 2b={held:x} 25=00 26=00 27=80"))?;
        let white = shading_level(&self.block(SHADING_LINES * line, true, anew)?, line / 2);
        if anew {
            // The chip brings the carriage home, as after a pass.
            self.until_home(HOME_LIMIT)?;
            self.w("02=00")?;
        }
        let (wire, announced) = levels::table(dark.iter().zip(&white).enumerate().map(|(i, (&d, &w))| (d, levels::shading_gain(w, aim.open[i % 3], UNITY))));
        self.shading_table(&wire, announced, anew)?;
        self.w("0a=40")?;
        Ok(std::array::from_fn(|c| levels::gain_code(levels::code_gain(gains[c]) * aim.raised[c] + 1e-9)))
    }

    /// The shading table up; an 8300i is sent the bytes announced, in pieces.
    fn shading_table(&mut self, wire: &[u8], announced: usize, anew: bool) -> Result<()> {
        if !anew {
            return self.upload(SHADING, wire, announced, true);
        }
        self.bulk(SHADING, announced, 1)?;
        for piece in wire[..announced].chunks(REQUEST) {
            self.bus.bulk_out(piece)?;
        }
        self.transfer_done()
    }

    /// The byte of the reference, waited for `time`: on the interrupt
    /// endpoint; an 8300i's programs ask the chip for it.
    fn told_reference(&mut self, time: Duration) -> Result<bool> {
        // Another byte is a button's.
        if self.judged {
            return Ok(self.bus.interrupt(time)? == Some(REFERENCE));
        }
        Ok(self.bus.interrupt(time.min(ms(5)))? == Some(REFERENCE) || self.bus.control_in(0x8E, 0x21, 1)?.first() == Some(&REFERENCE))
    }

    /// The carriage to its reference, then to the first line.
    fn go_to_window(&mut self, t: &Take) -> Result<()> {
        let period = wide(0x7D, t.period(), 3);
        let n = steps(&t.table()) as u32;
        self.w(&format!("3b=01 01=22 04=42 05=48 {} a6=00 a7=00 a8=00 a9=00 {period} {} 1d={:x} 1c=20 {} {} 02=18 ae=00", wide(0x3D, REFERENCE_FEED, 3), across(t.window), 0x80 | t.turns(false), wide(0xA4, n, 2), wide(0xAA, n, 2)))?;
        self.w("af=7f")?;
        if t.of.anew {
            self.w("33=1f")?;
        }
        self.fast_tables(&packed(&t.of.reference_table()))?;
        self.at = "the carriage's way to its reference";
        // The byte of the last way home may still wait.
        let mut waiting = 0;
        while self.bus.interrupt(ms(20))?.is_some() {
            waiting += 1;
            if waiting == 16 {
                return self.fail("the interrupt endpoint does not fall silent");
            }
        }
        if !self.judged {
            // Given once, and taken off here.
            self.bus.control_in(0x8E, 0x21, 1)?;
        }
        self.start_motor()?;
        let began = self.bus.now();
        loop {
            let took = self.bus.now().saturating_sub(began);
            if took >= REFERENCE_LATE {
                return self.fail("the carriage did not report its reference");
            }
            if self.told_reference(REFERENCE_LATE - took)? {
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
        self.w(&format!("{} 02=18 {period} 1c=20 {NO_CHANNEL_PERIODS} ae=00 af=ff", wide(0x3D, t.feed(), 3)))?;
        self.fast_tables(&packed(&t.of.fast_table()))?;
        self.start_motor()?;
        self.until_stopped("the carriage's way to the frame", ms(150 + t.feed() as u64 * 125 / 1000))
    }

    fn pass_c(&mut self, t: &Take, sink: Sink<'_>, passing: &mut bool) -> Result<bool> {
        self.at = "scan, set-up of the pass";
        let (window, table) = (t.window, t.table());
        self.scan_tables(&table)?;
        self.w(if t.infrared { "03=20" } else { "03=30" })?;
        let held = ramp_buffers(&table, t.period(), window.line_bytes());
        self.w(&format!(
            "02=30 3d=00 3e=00 3f=01 {} 1c=20 {NO_CHANNEL_PERIODS} ae=00 af=ff ac=00 ad=01 0d=07 {} 2b={held:x} {} 05=40",
            wide(0x7D, t.period(), 3),
            width(window, window.pixels()),
            wide(0x25, window.lines as u32, 3)
        ))?;
        *passing = true;
        self.start_scan(0x23)?;
        self.until("the pass's data", DATA_LIMIT, |_, s| Ok(s & EMPTY == 0))?;
        self.at = "scan";
        // One request for the whole pass; whole lines at a time for an 8300i.
        let mut left = window.lines * window.line_bytes();
        let most = if t.of.anew { REQUEST / window.line_bytes() * window.line_bytes() } else { CHUNK };
        if !t.of.anew {
            self.bulk(IMAGE, left, 8)?;
        }
        let mut chunk = Vec::with_capacity(most);
        while left > 0 {
            chunk.clear();
            let len = left.min(most);
            if t.of.anew {
                self.bulk(IMAGE, len, 8)?;
            }
            self.bus.bulk_in(len, &mut chunk)?;
            left -= chunk.len();
            if !sink(&chunk) && left > 0 {
                *passing = false;
                self.end_pass(t, true)?;
                return Ok(false);
            }
        }
        self.answered()?;
        *passing = false;
        self.end_pass(t, false)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::machine::{OF8200I, OF8300I};
    use super::super::replay::{line, Reads, Replay};
    use super::*;
    use std::collections::{BTreeMap, HashMap, VecDeque};

    #[test]
    fn stages() {
        let ready = [0x4C, 0x27, 0x0C, 0x6F, 0x80, 0x78, 0xB0, 0xD8];
        let with = |i: usize, v: u8| {
            let mut r = ready;
            r[i] = v;
            StageC::of(OF8200I.started, r)
        };
        assert_eq!(StageC::of(OF8200I.started, ready), StageC::Ready { lamp: false });
        assert_eq!(with(7, 0xDC), StageC::Ready { lamp: true });
        assert_eq!(with(0, 0x6C), StageC::NotStarted);
        assert_eq!(with(7, 0xD0), StageC::Away { scanning: false });
        assert_eq!(with(7, 0xC9), StageC::Moving { scanning: false, hangs: false });
        assert_eq!(StageC::of(OF8200I.started, [0x4C, 0x27, 0x0C, 0x6F, 0x80, 0x08, 0xB1, 0xC9]), StageC::Moving { scanning: true, hangs: true });
        assert_eq!([0x8C, 0x6C, 0x4C].map(|v| StageC::of(OF8300I.started, [v, 0x27, 0x0C, 0x6F, 0x80, 0x78, 0xB0, 0xDC])), [StageC::Ready { lamp: true }, StageC::Ready { lamp: true }, StageC::NotStarted]);
    }

    type Registers = BTreeMap<u16, u8>;
    type Tables = BTreeMap<u32, Vec<u16>>;

    /// A bus that notes what is sent, and answers as a scanner whose carriage
    /// is always where it is waited for.
    #[derive(Default)]
    struct Ledger {
        sent: Vec<String>,
        regs: Registers,
        tables: Tables,
        at: u32,
        /// Registers and tables at each start of the motor.
        starts: Vec<(Registers, Tables)>,
        blocks: usize,
        now: Duration,
    }

    impl Bus for Ledger {
        fn control_out(&mut self, value: u16, index: u16, data: &[u8]) -> Result<()> {
            let head = format!("{:02x} {value:04x} {index:04x} ", super::super::usb::request(super::super::PID_8300I, value, index));
            let hex: String = data.iter().map(|b| format!("{b:02x}")).collect();
            match self.sent.last_mut() {
                // Writes one after the other are cut otherwise.
                Some(last) if head.starts_with("04 0083") && last.starts_with(&head) => last.push_str(&hex),
                _ => self.sent.push(head + &hex),
            }
            if value == 0x82 {
                self.at = u32::from_le_bytes(data[..4].try_into().unwrap());
                return Ok(());
            }
            if value & 0xFF != 0x83 {
                return Ok(());
            }
            for p in data.chunks(2) {
                match p[0] as u16 | value & 0x100 {
                    0x0F => self.starts.push((self.regs.clone(), self.tables.clone())),
                    0x51 | 0x5D | 0x5E => {}
                    reg => {
                        self.regs.insert(reg, p[1]);
                    }
                }
            }
            Ok(())
        }

        fn control_in(&mut self, _: u16, index: u16, len: usize) -> Result<Vec<u8>> {
            self.now += ms(1);
            Ok(match (len, index >> 8) {
                // The byte of the reference, a second after the start.
                (1, _) => {
                    self.now += ms(900);
                    vec![REFERENCE]
                }
                (_, 0x01) => vec![0x9C, 0x55],
                (_, reg) => vec![self.regs.get(&reg).copied().unwrap_or(0xC0), 0x55],
            })
        }

        fn bulk_out(&mut self, data: &[u8]) -> Result<()> {
            let table: Vec<u16> = data.as_chunks::<2>().0.iter().map(|&b| u16::from_le_bytes(b)).collect();
            match data.len() {
                512 => {
                    self.sent.push(format!("curve {}", table[255]));
                    self.tables.insert(self.at, table);
                }
                34 => self.sent.push(format!("bulk {}", data.iter().map(|b| format!("{b:02x}")).collect::<String>())),
                _ => assert!(data.len() <= REQUEST),
            }
            Ok(())
        }

        fn bulk_in(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
            // Black at the two offsets, white, black again, the dark lines
            // and the white ones.
            let level = [2500, 6000, 30000, 5000, 9000, 1500, 50000].get(self.blocks).copied().unwrap_or(0);
            let black = if self.blocks == 2 { 0 } else { level };
            into.extend(line(len / 6, [black; 3], [level; 3]));
            self.blocks += (self.blocks < 5 || into.len() >= 128 * 1728 * 6 && into.len().is_multiple_of(128)) as usize;
            Ok(())
        }

        fn interrupt(&mut self, _: Duration) -> Result<Option<u8>> {
            Ok(None)
        }

        fn sleep(&mut self, time: Duration) {
            self.now += time;
        }

        fn now(&self) -> Duration {
            self.now
        }
    }

    /// The start-up blocks, then the registers and motor tables at every start
    /// of the motor, against an 8300i's owner's logs.
    #[test]
    fn an_8300i_is_sent_what_its_program_sent() {
        let text = include_str!("testdata/of8300i.txt");
        let curves: HashMap<&str, Vec<u16>> = (text.lines().filter_map(|l| l.strip_prefix("curve ")))
            .filter_map(|l| l.split_once(' ')).map(|(name, v)| (name, v.split(' ').map(|n| n.parse().unwrap()).collect())).collect();
        // Writes one after the other together, as the ledger has them.
        let sequence = |name: &str| {
            let mut out: Vec<String> = vec![];
            for l in text.lines().skip_while(|l| *l != format!("sequence {name}")).skip(1).take_while(|l| !l.starts_with("sequence") && !l.starts_with("scan")) {
                match out.last_mut() {
                    Some(last) if l.starts_with("04 0083") && last.starts_with("04 0083") => last.push_str(&l[13..]),
                    _ => out.push(l.to_string()),
                }
            }
            out
        };
        let ledger = || {
            let mut c = Chip::new(Ledger::default());
            c.judged = false;
            c
        };
        let mut c = ledger();
        c.start_up(&OF8300I).unwrap();
        // The program goes on with the lamp.
        assert_eq!(c.bus.sent[..], sequence("start")[..c.bus.sent.len()]);
        assert_eq!(sequence("start")[c.bus.sent.len()..], ["04 0083 0000 0330"]);

        let mut scans = text.split("\nscan ").skip(1).peekable();
        assert!(scans.peek().is_some());
        for scan in scans {
            let mut lines = scan.lines();
            let (dpi, infrared) = lines.next().unwrap().split_once(' ').unwrap();
            let window = OF8300I.windows.iter().find(|w| w.dpi.to_string() == dpi).unwrap();
            let take = Take { of: &OF8300I, window, infrared: infrared == "1", exposure: 1.0 };
            let mut c = ledger();
            assert!(c.scan_c(&take, &Aim::linear(), &mut |_| true).unwrap());
            if take.infrared {
                let (again, last) = (sequence("again"), c.bus.sent.len());
                let n = again.len() - 1;
                assert!(last > n && c.bus.sent[..n] == again[..n] && c.bus.sent[n].starts_with(&again[n]), "the start-up block again");
            }
            let theirs: Vec<&str> = lines.take_while(|l| l.starts_with("at ")).collect();
            assert_eq!((theirs.len(), c.bus.starts.len()), (10, 10));
            let mut want = Registers::new();
            for (n, (start, (regs, tables))) in theirs.iter().zip(&c.bus.starts).enumerate() {
                let (changed, loaded) = start[3..].split_once(" | ").unwrap();
                want.extend(self::regs(changed));
                let mut want = want.clone();
                if take.infrared && n == 9 {
                    // Their program flattens the infrared's lines itself; ours
                    // leaves it to the chip, as on an 8200i.
                    assert_eq!(want.insert(0x01, 0x23), Some(0x03));
                }
                let mut regs = regs.clone();
                // Its other bits are the chip's own.
                let light = [&mut want, &mut regs].map(|r| r.remove(&0x37).is_some_and(|v| v & INFRARED != 0));
                assert_eq!(light[0], light[1], "{dpi} {infrared}, start {n}");
                let differ: Vec<_> = want.iter().filter(|(r, v)| regs.get(r) != Some(v)).chain(regs.iter().filter(|(r, _)| !want.contains_key(r))).collect();
                assert!(differ.is_empty(), "{dpi} {infrared}, start {n}: theirs {differ:02x?}");
                for table in loaded.split(' ') {
                    let (at, last) = table.split_once(':').unwrap();
                    assert_eq!(tables[&u32::from_str_radix(at, 16).unwrap()], curves[last], "{dpi} {infrared}, start {n}, table {at}");
                }
            }
        }
    }

    fn scanner(text: &str) -> Chip<Replay> {
        let mut c = Chip::new(Replay::new(text));
        c.bus.free = vec![0x5D, 0x5E];
        c
    }

    fn replayed(text: &str, (dpi, exposure): (u32, f64), infrared: bool, reg33: u8, stop_after: usize) {
        let mut w = *OF8200I.windows.iter().find(|w| w.dpi == dpi).unwrap();
        if dpi == 7200 {
            // Three lines fewer than VueScan's, that day.
            w.lines = 6878;
        }
        let mut c = scanner(text);
        // VueScan on Windows reads other registers than on a Mac.
        c.bus.reads = if exposure == 1.0 { Reads::Same } else { Reads::Others };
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
        let whole = c.scan_c(&Take { of: &OF8200I, window: &w, infrared, exposure }, &Aim::vuescan(infrared), &mut |d| {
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
        replayed(include_str!("testdata/of8200i-preview600.txt"), (600, 1.0), false, 0x1F, usize::MAX);
        replayed(include_str!("testdata/of8200i-infrared3600.txt"), (3600, 1.0), true, 0x07, usize::MAX);
        replayed(include_str!("testdata/of8200i-scan7200.txt"), (7200, 1.0), false, 0x1F, usize::MAX);
        // VueScan's second pass, of twice the exposure.
        replayed(include_str!("testdata/of8200i-exposure1200.txt"), (1200, 2.0), false, 0x07, usize::MAX);
        // Stopped by its owner.
        replayed(include_str!("testdata/of8200i-cancel.txt"), (3600, 1.0), false, 0x07, 25_690_112);
    }
}
