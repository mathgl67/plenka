// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from OptiScan 135, Copyright (c) 2026 sasha_nordiclab (MIT, see mod.rs).

//! A scan of an OpticFilm 135 or 135i, the holder loaded: the front end and
//! the shading calibrated, then one pass over the whole holder, which the
//! chip brings back home by itself.

use super::chip::*;
use super::levels::{self, offset_code, samples, shading_level, OFFSETS};
use super::shape::{Kind, Levels, Lines, Shape, SHADING_LINES, SHORT_PIXELS};
use super::tables::{AFTER_MOVE, CAL_SHORT_WINDOW};
use super::usb::Bus;
use crate::{Error, Result};
use std::time::Duration;

/// Where the shading tables go: the only one, or the infrared's, then the
/// color's.
const SHADING: [u32; 2] = [0x1001_4000, 0x1003_4000];
const UNITY: u32 = 0x4000;
/// The covered pixels.
const COVERED: std::ops::Range<usize> = 4..21;
/// Black asked for the dark lines.
const DARK_LEVEL: i32 = 0x300;
/// The first data of a scan, and its end, come within these.
const DATA_LIMIT: Duration = Duration::from_secs(1);
const STOP_LIMIT: Duration = Duration::from_secs(5);
/// The holder is back about 15 s after the last line.
const RETURN_LIMIT: Duration = Duration::from_secs(25);
/// The infrared light's bit of reg 0x32, which the chip switches itself.
const INFRARED: u8 = 0x20;

/// What the image of the pass goes to, by whole lines: false to stop.
pub type Sink<'a> = &'a mut dyn FnMut(&[u8]) -> bool;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

impl<B: Bus> Chip<B> {
    fn lines(&mut self, lines: &Lines) -> Result<()> {
        lines.iter().try_for_each(|l| self.write(l))
    }

    fn offsets(&mut self, offsets: [i32; 3]) -> Result<()> {
        self.front_end(5, &offsets.map(offset_code))
    }

    /// The whole scan; false when the sink stopped it (the holder is home
    /// all the same).
    pub fn scan(&mut self, m: &Shape, levels: &Levels, sink: Sink<'_>) -> Result<bool> {
        self.light = if m.infrared { INFRARED } else { 0 };
        let done = self.sequence(|c| {
            c.set_up(m)?;
            let (offsets, span) = c.calibrate_front_end(m, levels)?;
            c.calibrate_shading(m, levels, offsets, span)?;
            c.pass(m, sink)
        });
        self.light = 0;
        done
    }

    fn set_up(&mut self, m: &Shape) -> Result<()> {
        self.at = "scan, set-up";
        let (before, pause, after) = if m.kind == Kind::Of135 { (1, 22, 2) } else { (2, 9, 3) };
        // The lamp may be on already.
        let mut idle = IDLE;
        for _ in 0..before {
            idle = self.expect(STATUS, &[IDLE, IDLE | LAMP])?;
        }
        self.bus.sleep(ms(pause));
        for _ in 0..after {
            self.expect(STATUS, &[idle])?;
        }
        self.buffer_state()?;
        self.end_access(0x0D)?;
        self.expect(STATUS, &[idle])?;
        self.write(&[(0x03, 0x30)])?;
        self.write(&[(0x03, 0x30)])?;
        self.set_bit(STANDBY, true, &[REG31])?;
        self.bus.sleep(ms(52));
        self.end_access(m.access)?;
        self.lines(&m.mode)?;
        let (gain, offset) = m.front_end;
        self.front_end(0, &[0xF8, 0x80, gain, gain, gain, offset, offset, offset])?;
        self.expect(STATUS, &[IDLE | LAMP])?;
        self.set_bit(HOME_SENSOR, false, &[m.reg32.1])?;
        self.bus.sleep(ms(12));
        for _ in 0..3 {
            self.expect(STATUS, &[IDLE | LAMP])?;
        }
        Ok(())
    }

    /// Wait for the first data of a scan just started.
    fn wait_data(&mut self, words: u32) -> Result<()> {
        let began = self.bus.now();
        let mut empty = true;
        loop {
            empty = empty && self.read(STATUS)? & EMPTY != 0;
            if !empty {
                let mut n = 0;
                for reg in 0x102..=0x105 {
                    n = n << 8 | self.read(reg)? as u32;
                }
                if n >= words {
                    return Ok(());
                }
            }
            if self.bus.now().saturating_sub(began) > DATA_LIMIT {
                return self.fail("no image data comes");
            }
        }
    }

    /// Lines read with the motor off, in one piece, then the scan's end.
    fn still(&mut self, m: &Shape, mode: u8, words: u32, len: usize, pause: Duration) -> Result<Vec<u16>> {
        if self.reg02 != Some(0) {
            return self.fail("the motor's power is not off");
        }
        let mut data = Vec::with_capacity(len);
        let read: Result<()> = (|| {
            self.start_scan(mode)?;
            self.wait_data(words)?;
            self.read_image(len, &mut data)?;
            self.transfer_done()?;
            self.bus.sleep(pause);
            Ok(())
        })();
        self.write(&[(0x01, mode & !1)])?;
        read?;
        if mode == 0x03 {
            self.settle(m)?;
        }
        Ok(samples(&data))
    }

    fn scanning(&mut self) -> Result<bool> {
        Ok(self.read(0x100)? & 0x03 != 0)
    }

    fn wait_stopped(&mut self) -> Result<()> {
        let began = self.bus.now();
        while self.scanning()? {
            if self.bus.now().saturating_sub(began) > STOP_LIMIT {
                return self.fail("the scan does not stop");
            }
        }
        Ok(())
    }

    fn settle(&mut self, m: &Shape) -> Result<()> {
        // A 135i that has stopped at the first look needs no pause.
        if m.kind == Kind::Of135i && !self.scanning()? {
            return Ok(());
        }
        self.wait_stopped()?;
        self.read(0x100)?;
        self.bus.sleep(ms(12));
        Ok(())
    }

    /// One line; with infrared, the brighter of its two lights.
    fn one_line(&mut self, m: &Shape, pixels: usize) -> Result<Vec<u16>> {
        let lights = 1 + m.infrared as usize;
        let line = self.still(m, 0x03, 3, pixels * 6 * lights, Duration::ZERO)?;
        self.expect(STATUS, &[IDLE | LAMP])?;
        let (a, b) = line.split_at(pixels * 3);
        Ok(if m.infrared { a.iter().zip(b).map(|(&a, &b)| a.max(b)).collect() } else { line })
    }

    /// The offsets that bring black to 0, and what black moves by over
    /// [`OFFSETS`]. `clear`: what is written to reg 0x0D before the first.
    fn zero(&mut self, m: &Shape, clear: [u8; 3], pause: Duration) -> Result<([i32; 3], [i32; 3])> {
        let mut black = [[0; 3]; 2];
        for (i, code) in OFFSETS.into_iter().enumerate() {
            self.front_end(5, &[code; 3])?;
            if i == 0 {
                self.bus.sleep(pause);
            }
            for v in if i == 0 { clear } else { [7; 3] } {
                self.write(&[(0x0D, v)])?;
            }
            black[i] = levels::black(&self.one_line(m, SHORT_PIXELS)?, COVERED);
        }
        let span: [i32; 3] = std::array::from_fn(|c| black[1][c] - black[0][c]);
        if span.iter().any(|&s| s <= 0) {
            return self.fail(format!("black does not follow the offsets: {black:?}"));
        }
        Ok((std::array::from_fn(|c| levels::moved(OFFSETS[1] as i32, -black[1][c], span[c])), span))
    }

    fn calibrate_front_end(&mut self, m: &Shape, levels: &Levels) -> Result<([i32; 3], [i32; 3])> {
        self.at = "scan, front end";
        self.lines(&m.clock)?;
        self.lines(&m.short)?;
        self.front_end(2, &[0; 3])?;
        let (clear, pause) = if m.infrared { ([1, 5, 7], ms(0)) } else { ([5, 5, 7], ms(11)) };
        let (offsets, _) = self.zero(m, clear, pause)?;
        self.offsets(offsets)?;
        self.expect(STATUS, &[IDLE | LAMP])?;
        self.expect(STATUS, &[IDLE | LAMP])?;

        self.lines(&m.clock)?;
        self.lines(&m.line)?;
        self.front_end(2, &[0; 3])?;
        self.write(&[(0x0D, 7)])?;
        self.write(&[(0x0D, 7)])?;
        let white = levels::white(&self.one_line(m, m.sensor)?);
        if white.iter().any(|&w| w < 0x1000) {
            return self.fail(format!("the lamp gives too little light: {white:?}"));
        }
        let gains: [u16; 3] = std::array::from_fn(|c| levels::gain_code(levels.line[c] as f64 / white[c] as f64));
        self.front_end(2, &gains)?;

        self.write(CAL_SHORT_WINDOW)?;
        let (offsets, span) = self.zero(m, [7; 3], ms(0))?;
        self.offsets(offsets)?;
        self.expect(STATUS, &[IDLE | LAMP])?;
        self.expect(STATUS, &[IDLE | LAMP])?;
        Ok((offsets, span))
    }

    /// The level of every sample, of each light: the infrared first.
    fn shading_levels(m: &Shape, lines: &[u16]) -> Vec<Vec<u32>> {
        let line = m.pixels * 3;
        if !m.infrared {
            return vec![shading_level(lines, line)];
        }
        let (a, b): (Vec<_>, Vec<_>) = lines.chunks_exact(2 * line).map(|p| p.split_at(line)).unzip();
        vec![shading_level(&a.concat(), line), shading_level(&b.concat(), line)]
    }

    fn upload_shading(&mut self, tables: &[(Vec<u8>, usize)], idle: u8) -> Result<()> {
        for (i, (wire, announced)) in tables.iter().enumerate() {
            if i > 0 {
                self.expect(0x100, &[0xF0])?;
                self.expect(STATUS, &[idle])?;
            }
            self.upload(SHADING[i], wire, *announced, true)?;
        }
        Ok(())
    }

    fn calibrate_shading(&mut self, m: &Shape, levels: &Levels, offsets: [i32; 3], span: [i32; 3]) -> Result<()> {
        let dark_offsets: [i32; 3] = std::array::from_fn(|c| levels::moved(offsets[c], DARK_LEVEL, span[c]));
        let block = SHADING_LINES * m.line_bytes() * (1 + m.infrared as usize);

        self.at = "scan, dark lines";
        self.write(&[(0x03, 0x20)])?;
        if m.infrared {
            self.write(&[(0x19, 0x00)])?;
            let v = self.read(0x32)?;
            self.write(&[(0x32, v & !INFRARED)])?;
        }
        self.bus.sleep(ms(if m.infrared { 100 } else { 300 }));
        self.lines(&m.clock)?;
        self.lines(&m.dark)?;
        self.offsets(dark_offsets)?;
        let lines = self.still(m, 0x03, 3, block, Duration::ZERO)?;
        self.expect(STATUS, &[IDLE])?;
        let dark = Self::shading_levels(m, &lines);
        let tables: Vec<_> = dark.iter().map(|d| levels::table(d.iter().map(|&d| (d, UNITY)))).collect();
        self.upload_shading(&tables, IDLE)?;

        self.at = "scan, white lines";
        self.write(&[(0x03, 0x30)])?;
        if m.infrared {
            self.write(&[(0x19, 0x08)])?;
            let v = self.read(0x32)?;
            self.write(&[(0x32, v | INFRARED)])?;
        }
        self.offsets(std::array::from_fn(|c| levels::moved(dark_offsets[c], levels.black, span[c])))?;
        self.expect(STATUS, &[IDLE | LAMP])?;
        self.bus.sleep(ms(12));
        self.expect(STATUS, &[IDLE | LAMP])?;
        self.lines(&m.clock)?;
        self.lines(&m.white)?;
        let lines = self.still(m, 0x23, 2, block, ms(if m.infrared { 0 } else { 100 }))?;
        self.wait_stopped()?;
        let began = self.bus.now();
        while self.read(STATUS)? != IDLE | LAMP {
            if self.bus.now().saturating_sub(began) > STOP_LIMIT {
                return self.fail("the lines do not end");
            }
        }
        // Read through the dark table.
        let white = Self::shading_levels(m, &lines);
        let open = if m.infrared { [levels.open_infrared, levels.open] } else { [levels.open; 2] };
        let tables: Vec<_> = (dark.iter().zip(&white).zip(open))
            .map(|((dark, white), open)| levels::table(dark.iter().zip(white).enumerate().map(|(i, (&d, &w))| (d, levels::shading_gain(w, open[i % 3], UNITY)))))
            .collect();
        self.upload_shading(&tables, IDLE | LAMP)
    }

    fn pass(&mut self, m: &Shape, sink: Sink<'_>) -> Result<bool> {
        self.at = "scan, set-up of the pass";
        let lit = [IDLE | LAMP];
        self.expect(STATUS, &lit)?;
        self.expect(0x100, &[0xF0])?;
        self.expect(STATUS, &lit)?;
        self.write(&[(0x0A, 0x48)])?;
        self.lines(&m.clock)?;
        self.expect(STATUS, &lit)?;
        self.fast_tables(&m.kind.scan_clock_table())?;
        self.expect(STATUS, &lit)?;
        for address in SCAN_TABLES {
            self.upload(address, &m.scan_table, m.scan_table.len(), false)?;
        }
        self.bus.sleep(ms(14));
        self.write(&[(0x03, 0x30)])?;
        self.lines(&m.pass)?;
        if m.kind == Kind::Of135i {
            for (reg, v) in [(0x7D, 0x00), (0x7E, 0x36), (0x7F, 0xB0)] {
                self.expect(reg, &[v])?;
            }
        }
        self.at = "scan";
        let whole = match self.pass_lines(m, sink) {
            Ok(whole) => whole,
            Err(e) => {
                // The first error is what tells.
                let _ = self.stop();
                return Err(e);
            }
        };
        let last = self.bus.now();
        self.at = "scan, end";
        if m.kind == Kind::Of135i {
            self.write(&[(0x01, 0x22)])?;
        }
        self.end_read()?;
        match self.transfer_done() {
            Err(Error::Protocol(_)) if !whole => {}
            r => r?,
        }
        self.read(STATUS)?;
        self.write(&[(0x03, 0x20)])?;
        self.write(&[(0x01, 0x22)])?;
        // Stopped early: "scan done" stays clear, "feed done" too when the
        // holder had not left its sensor.
        const BACK: u8 = IDLE | FEED_DONE;
        let back: &[u8] = if whole { &[BACK] } else { &[BACK, 0xE8, 0xC8] };
        match m.kind {
            Kind::Of135 => self.come_back(last, back)?,
            Kind::Of135i => self.come_back_135i(last, m, whole, back)?,
        }
        Ok(whole)
    }

    fn pass_lines(&mut self, m: &Shape, sink: Sink<'_>) -> Result<bool> {
        self.start_scan(0x23)?;
        self.wait_data(3)?;
        // A 135i is not stopped before a sixth of an inch: not known there.
        let least = if m.kind == Kind::Of135i { m.lines / 60 } else { 0 };
        let (mut left, mut wanted) = (m.lines, true);
        let mut chunk = Vec::with_capacity(m.read_lines * m.line_bytes());
        while left > 0 {
            let n = left.min(m.read_lines);
            chunk.clear();
            self.read_image(n * m.line_bytes(), &mut chunk)?;
            left -= n;
            wanted = wanted && sink(&chunk);
            if !wanted && left > 0 && m.lines - left >= least {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn after_pass(&mut self) -> Result<()> {
        self.read(0x06)?;
        self.write(&[(0x02, 0x30)])?;
        self.write_all(AFTER_MOVE)
    }

    fn come_back(&mut self, last: Duration, back: &[u8]) -> Result<()> {
        self.at = "the holder's way back";
        while self.scanning()? {
            if self.bus.now().saturating_sub(last) > RETURN_LIMIT {
                return self.fail("the holder is not back");
            }
            self.bus.sleep(ms(10));
        }
        self.read(0x100)?;
        self.bus.sleep(ms(13));
        self.expect(STATUS, back)?;
        self.bus.sleep(ms(520));
        self.after_pass()?;
        self.expect(STATUS, back)?;
        Ok(())
    }

    /// Plustek's program ends a 135i's pass while its holder is on its way.
    fn come_back_135i(&mut self, last: Duration, m: &Shape, whole: bool, back: &[u8]) -> Result<()> {
        self.at = "the holder's way back";
        self.bus.sleep(ms(800));
        self.write(&[(0x3A, 0x00)])?;
        self.set_bit((0x15, 0x10), false, &[0x90])?;
        self.bus.sleep(ms(11));
        self.after_pass()?;
        for reg in [STATUS, 0x100, STATUS] {
            let v = self.read(reg)?;
            if whole && reg == STATUS && v != 0xF1 {
                return self.fail(format!("the status is {v:02x} on the way, not f1"));
            }
        }
        self.write(&[(0x03, 0x00)])?;
        if m.infrared {
            let v = self.read(0x32)?;
            self.write(&[(0x32, v & !INFRARED)])?;
            self.write(&[(0x19, 0x00)])?;
        }
        loop {
            self.read(0x31)?;
            if !self.scanning()? {
                break;
            }
            if self.bus.now().saturating_sub(last) > RETURN_LIMIT {
                return self.fail("the holder is not back");
            }
            self.bus.sleep(ms(900));
        }
        self.expect(STATUS, back)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::chip::tests::{said, same};
    use super::*;

    /// A chip that stays as it is: each wait ends, and says for what.
    #[test]
    fn every_wait_has_an_end() {
        let m = Shape::new(Kind::Of135, 3600, false);
        // Nothing comes: the buffer stays empty; then something, always too little.
        assert!(said(same(&[EMPTY, 0x55]).wait_data(1)).contains("no image data comes"));
        assert!(said(same(&[0, 0x55]).wait_data(1)).contains("no image data comes"));
        // Its scan never ends.
        assert!(said(same(&[3, 0x55]).settle(&m)).contains("the scan does not stop"));
        assert!(said(same(&[3, 0x55]).come_back(Duration::ZERO, &[IDLE])).contains("the holder's way back: the holder is not back"));
    }

    #[test]
    fn lines_are_not_read_with_the_motor_on() {
        let m = Shape::new(Kind::Of135, 3600, false);
        let mut c = same(&[0, 0x55]);
        c.reg02 = Some(0x10);
        assert!(said(c.still(&m, 0x03, 3, 6, Duration::ZERO)).contains("the motor's power is not off"));
        assert!(c.bus.sent.is_empty(), "no scan started");
    }

    /// Black read the same whatever the offsets: the calibration ends there.
    #[test]
    fn black_that_does_not_move_ends_the_calibration() {
        let m = Shape::new(Kind::Of135i, 3600, false);
        let mut c = same(&[(IDLE | LAMP) & !EMPTY, 0x55]);
        (c.reg02, c.ignored, c.judged) = (Some(0), EMPTY, false);
        let e = said(c.zero(&m, [0; 3], Duration::ZERO));
        assert!(e.contains("black does not follow the offsets: [[0, 0, 0], [0, 0, 0]]"), "{e}");
    }
}
