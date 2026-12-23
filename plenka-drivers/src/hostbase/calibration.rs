// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A pass's calibration on the V600: the reference mark, the light, the
//! gains and offsets, white and dark, in the captures' order.

use std::thread::sleep;
use std::time::Instant;

use super::calibrate::{self, Offsets};
use super::job::{Beam, Mode, Pass, FINE, FINE_MARK, MAT, READY_TIMEOUT};
use super::motor::{self, Carriage, Move};
use super::sensor::{self, Analog, Exposure, Place, Read, Window};
use super::{HostBase, RS};
use crate::esci::job::FilmType;
use crate::transport::Transport;
use crate::{Error, Result};

/// What the calibration leaves for the film.
pub(super) struct Calibration {
    pub(super) levels: calibrate::Levels,
    pub(super) white_step: u8,
    pub(super) shading: Vec<u8>,
    /// The time of a line, and the lamp's in it.
    pub(super) period: u32,
    pub(super) lamp: u32,
}

impl<T: Transport> HostBase<T> {
    /// Read the reference mark and bring the sensor's carriage back to
    /// where the white is read.
    pub(super) fn find_mark(&mut self, light: Beam) -> Result<()> {
        let visible = light == Beam::Visible;
        self.set(0x11, &[3])?;
        self.analog(Analog::gains(if visible { [0x1E; 3] } else { [0x32; 3] }))?;
        let e = Exposure::whole(5760);
        self.exposure(e)?;
        self.events(e, None)?;
        self.lamp(if visible { 5760 } else { 0 }, false)?;
        let w = Window { start: 3215, end: 3599, lines: 150, block: 150, kind: Read::Mark, y_divisor: 1, coarse: false };
        self.plain_window(w, FINE_MARK)?;
        self.motor_table(&motor::mark())?;
        self.prepare(Move::MARK)?;
        let mark = self.read_all(w)?;
        // No light at all, as with the document mat in the lid: Epson Scan
        // goes on from the usual line to the read that tells it.
        let dark = visible && mark.iter().all(|&v| v < 16);
        let line = if dark { 69 } else { calibrate::find_mark(&mark, w.width())? };
        self.ready()?;
        let back = (1120 + 8 * 69 - 8 * line) as u32;
        self.travel(Move::travel(back)?.back())?;
        if visible {
            // The same distance. VueScan's last byte is not always 0.
            let [low, high] = (back as u16).to_le_bytes();
            self.set(0x8A, &[low, high, 0, 0])?;
        }
        Ok(())
    }

    /// The brightest levels of the light alone.
    pub(super) fn light_levels(&mut self, w: Window) -> Result<[f64; 3]> {
        Ok(calibrate::bright_levels(&self.read_all(w)?, w.width()))
    }

    /// The lamp's time for color `c`.
    pub(super) fn find_light(&mut self, c: usize, first: u32, w: Window) -> Result<u32> {
        let mut time = first;
        self.lamp(time, false)?;
        self.plain_window(w, FINE)?;
        for _ in 0..10 {
            self.lamp(time, false)?;
            self.window(w)?;
            let level = self.light_levels(w)?[c];
            let next = calibrate::next_light(time, level);
            if next == time {
                return Ok(time);
            }
            time = if level < 255.0 { self.settled(["red", "green", "blue"][c], next) } else { next };
            calibrate::check_light(time, first)?;
        }
        Err(Error::Protocol("the light cannot be set: the lamp is not steady".into()))
    }

    /// The offsets, on the sensor's covered pixels; then their levels.
    /// `set`: the sensor has `gains` already.
    pub(super) fn find_offsets(&mut self, gains: [u8; 3], w: Window, lamp: u32, light: Beam, set: bool) -> Result<(Offsets, Vec<[f64; 3]>)> {
        let visible = light == Beam::Visible;
        let mut o = Offsets::default();
        loop {
            // The infrared pass has its first ones set already.
            let first = o.codes == [0x8000; 3];
            if visible || !first {
                if !(first && set) {
                    self.analog(Analog { offsets: o.codes, gains })?;
                }
                if visible {
                    self.set(0xA2, &[3])?;
                }
                self.window(w)?;
            }
            let dark = calibrate::mean(&calibrate::columns(&self.read_all(w)?, w.width()));
            if o.read(dark)? {
                break;
            }
        }
        if visible {
            self.set(0xA2, &[2])?;
            self.set(0xA2, &[3])?;
        }
        self.set(0x5A, &[0; 4])?;
        self.lamp(lamp, visible)?;
        let w = Window { lines: 8, block: 8, ..w };
        self.plain_window(w, FINE)?;
        let covered = calibrate::columns(&self.read_all(w)?, w.width());
        if visible {
            self.set(0xA2, &[2])?;
        }
        Ok((o, covered))
    }

    /// The white read: 32 lines while moving a little.
    pub(super) fn read_white(&mut self, film: Window, covered: &[[f64; 3]], period: u32) -> Result<Vec<[f64; 3]>> {
        let w = Window { lines: 32, block: 32, kind: Read::White, y_divisor: 2, ..film };
        self.window(w)?;
        self.levels(if film.coarse || film.y_divisor == sensor::FINE { calibrate::Levels::dark_coarse(covered) } else { calibrate::Levels::dark(covered, film.start) })?;
        self.set(0x43, &FINE)?;
        self.rate(period / 8)?;
        self.prepare(Move::read(20, 4))?;
        Ok(calibrate::white_columns(&self.read_all(w)?, w.width()))
    }

    /// The dark read: 64 lines, in two halves for a wide area (at 7472
    /// pixels in the captures, not at 3120: the limit is between).
    pub(super) fn read_dark(&mut self, film: Window) -> Result<Vec<[f64; 3]>> {
        let reads = if film.width() > 3200 { 2 } else { 1 };
        let lines = 64 / reads;
        let w = Window { lines, block: lines, kind: Read::Plain, ..film };
        self.plain_window(w, FINE)?;
        let mut data = Vec::new();
        for _ in 0..reads {
            self.window(w)?;
            data.extend(self.read_all(w)?);
        }
        Ok(calibrate::columns(&data, w.width()))
    }

    pub(super) fn calibrate_visible(&mut self, p: &Pass, film: Window, place: Place) -> Result<Calibration> {
        let d = p.mode.y_divisor();
        let round = |t: u32| t.next_multiple_of(p.mode.rounding());
        let preview = p.mode == Mode::Preview;
        let l = p.mode.light();
        let start = match p.mode {
            Mode::Full => [0, 2, 2, 2],
            Mode::Half => [0, 1, 1, 2],
            Mode::Quad => [0, 1, 0, 1],
            Mode::Preview => [0; 4],
        };

        self.carriage(Carriage::Lamp)?;
        self.travel(Move::travel(1430)?)?;
        self.check_positions()?;
        self.set(0xA2, &[2])?;
        self.carriage(Carriage::Sensor)?;
        self.set(0x5A, &start)?;
        self.find_mark(p.light)?;

        self.check_lid(start)?;
        self.carriage(Carriage::Both)?;
        self.ask_with(0x87, 0, 10)?;
        self.check_positions()?;

        // The lamp's time, red first.
        let neutral = p.film != FilmType::Negative;
        self.analog(Analog::gains(if neutral { calibrate::NEUTRAL_GAINS } else { calibrate::WHITE_GAINS }))?;
        self.set(0x5A, &[0; 4])?;
        let w = Window { start: l.lit.0, end: l.lit.1, lines: 4, block: 4, kind: Read::Light, y_divisor: d, coarse: preview };
        if preview {
            self.exposure(Exposure::whole(l.base))?;
        } else {
            self.set(0x11, &[u8::from(p.mode != Mode::Quad)])?;
            let e = Exposure::whole(match p.mode {
                Mode::Full => 9608,
                Mode::Quad => 13952,
                _ => 9616,
            });
            self.exposure(e)?;
            self.events(e, Some((w.start, w.end)))?;
        }
        let red = self.find_light(0, l.first, w)?;
        if neutral {
            return self.calibrate_neutral(p, film, place, w, red);
        }
        self.set(0x5A, &[0; 4])?;
        let green = self.find_light(1, l.first, w)?;
        self.set(0x5A, &[0; 4])?;
        let blue = self.find_light(2, l.first, w)?;
        if green > red || blue > red {
            return Err(Error::Protocol(format!("unexpected light: {red}, {green} and {blue} ticks for red, green and blue")));
        }
        let (gains, balance) = calibrate::image_gains([red, green, blue]);

        // The offsets, each color having its own exposure.
        let longer = [0, red - green, red - blue];
        let exposures = |base: u32| {
            let colors = longer.map(|l| base + l);
            Exposure { period: round(colors[1].max(colors[2]) + l.rest), colors }
        };
        self.set(0x5A, &[0; 4])?;
        self.analog(Analog::gains(gains))?;
        let lamp = red + l.base;
        let e = exposures(l.base);
        self.exposure(e)?;
        let w = Window { start: l.covered.0, end: l.covered.1, lines: 4, block: 4, kind: Read::Plain, y_divisor: d, coarse: preview };
        if preview {
            // Its lines do not say which pixels are read.
            self.events(e, None)?;
        } else {
            self.covered_events(e, w)?;
        }
        self.lamp(lamp, true)?;
        self.plain_window(w, FINE)?;
        self.ask([RS, 0x92], 16)?;
        let (offsets, covered) = self.find_offsets(calibrate::WHITE_GAINS, w, lamp, p.light, false)?;

        // White, then dark. The preview's lines keep their time.
        self.set(0x5A, &[0; 4])?;
        let (period, white_period) = if preview {
            self.lamp(lamp, false)?;
            (l.base, e.period)
        } else {
            let period = p.mode.line_time(place, film.width());
            let lamp = red + period;
            let e = exposures(period);
            self.exposure(e)?;
            self.film_events(e, film, place.slot)?;
            self.lamp(lamp, false)?;
            (period, e.period)
        };
        let white = self.read_white(film, &covered, white_period)?;
        self.set(0xA2, &[3])?;
        self.set(0x5A, &[0; 4])?;
        self.analog(Analog { offsets: offsets.codes, gains })?;
        let e = Exposure::whole(period);
        self.exposure(e)?;
        if preview {
            self.events(e, None)?;
        } else {
            self.film_events(e, film, place.slot)?;
        }
        self.lamp(red, true)?;
        let dark = self.read_dark(film)?;
        self.set(0xA2, &[2])?;
        self.check_positions()?;
        if matches!(p.mode, Mode::Full | Mode::Quad) {
            self.ask([RS, 0x97], 28)?;
        }
        let used = p.used() * if preview { 2 } else { 1 };
        let (levels, white_step, shading) = calibrate::shading(&white, &dark, balance, used, preview, sensor::dark_bits(d))?;
        Ok(Calibration { levels, white_step, shading, period, lamp: red })
    }

    /// The rest of [`HostBase::calibrate_visible`] for slides and B&W: one
    /// time of the lamp for the three colors, their gains making them alike.
    /// `lit`: the window the light is looked at through.
    pub(super) fn calibrate_neutral(&mut self, p: &Pass, film: Window, place: Place, lit: Window, red: u32) -> Result<Calibration> {
        let preview = p.mode == Mode::Preview;
        let l = p.mode.light();
        let mut gains = calibrate::NEUTRAL_GAINS;
        // Then less light and more gain, as Epson Scan does.
        let dimmed = self.settled("dimmed", calibrate::dimmed(red, preview));
        for lamp in [red, dimmed] {
            self.set(0x5A, &[0; 4])?;
            self.lamp(lamp, false)?;
            self.plain_window(lit, FINE)?;
            gains = self.find_gains(gains, lit)?;
        }

        self.set(0x5A, &[0; 4])?;
        let period = if preview { l.base } else { p.mode.line_time(place, film.width()) };
        let e = Exposure::whole(period);
        let w = Window { start: l.covered.0, end: l.covered.1, kind: Read::Plain, ..lit };
        if !preview {
            self.exposure(e)?;
            self.covered_events(e, w)?;
        }
        self.lamp(dimmed, true)?;
        self.plain_window(w, FINE)?;
        self.ask([RS, 0x92], 16)?;
        let (_, covered) = self.find_offsets(gains, w, dimmed, p.light, true)?;

        self.set(0x5A, &[0; 4])?;
        if !preview {
            self.exposure(e)?;
            self.film_events(e, film, place.slot)?;
        }
        self.lamp(dimmed, false)?;
        let white = self.read_white(film, &covered, period)?;
        self.set(0xA2, &[3])?;
        self.set(0x5A, &[0; 4])?;
        // The bare light is then just under the highest level. Epson Scan
        // lit one film 1.5 times longer, its automatic exposure it seems.
        let lamp = self.settled("film's light", dimmed);
        self.lamp(lamp, true)?;
        let dark = self.read_dark(film)?;
        self.set(0xA2, &[2])?;
        self.check_positions()?;
        if matches!(p.mode, Mode::Full | Mode::Quad) {
            self.ask([RS, 0x97], 28)?;
        }
        let used = p.used() * if preview { 2 } else { 1 };
        let (levels, white_step, shading) = calibrate::shading(&white, &dark, [1.0; 3], used, preview, sensor::dark_bits(p.mode.y_divisor()))?;
        Ok(Calibration { levels, white_step, shading, period, lamp })
    }

    pub(super) fn calibrate_infrared(&mut self, p: &Pass, film: Window, slot: u32) -> Result<Calibration> {
        let d = p.mode.y_divisor();
        self.check_positions()?;
        self.carriage(Carriage::Sensor)?;
        self.travel(Move::travel(1040)?)?;
        self.set(0xA2, &[6])?;
        self.check_positions()?;
        self.carriage(Carriage::Lamp)?;
        self.travel(Move::travel(1430)?)?;
        self.set(0xA2, &[6])?;
        self.carriage(Carriage::Sensor)?;
        self.set(0x5A, &[0; 4])?;
        self.find_mark(p.light)?;
        self.check_positions()?;
        self.check_positions()?;
        self.carriage(Carriage::Lamp)?;
        self.ask_with(0x87, 0, 10)?;

        self.read_lamp_unit()?;

        // The gains, at the film's line time.
        let period = 12000;
        let e = Exposure::whole(period);
        self.analog(Analog::gains([0; 3]))?;
        self.set(0x5A, &[0; 4])?;
        self.exposure(e)?;
        self.events(e, Some((4786, 13426)))?;
        self.lamp(0, false)?;
        let w = Window { start: 4786, end: 13426, lines: 4, block: 4, kind: Read::Light, y_divisor: d, coarse: false };
        self.plain_window(w, FINE_MARK)?;
        let gains = self.find_gains([0; 3], w)?;

        self.set(0x5A, &[0; 4])?;
        self.exposure(e)?;
        self.events(e, Some((100, 196)))?;
        self.lamp(0, false)?;
        let w = Window { start: 100, end: 196, lines: 4, block: 4, kind: Read::Plain, y_divisor: d, coarse: false };
        self.plain_window(w, FINE)?;
        self.ask([RS, 0x92], 16)?;
        let (_, covered) = self.find_offsets(gains, w, 0, p.light, true)?;

        self.set(0x5A, &[0; 4])?;
        self.exposure(e)?;
        self.film_events(e, film, slot)?;
        self.lamp(0, false)?;
        let white = self.read_white(film, &covered, period)?;
        self.set(0xA2, &[5])?;
        self.set(0x5A, &[0; 4])?;
        self.lamp(0, false)?;
        let dark = self.read_dark(film)?;
        self.set(0xA2, &[4])?;
        self.check_positions()?;
        let (levels, white_step, shading) = calibrate::shading(&white, &dark, [1.0; 3], p.used(), false, sensor::dark_bits(d))?;
        Ok(Calibration { levels, white_step, shading, period, lamp: 0 })
    }

    /// Whether the light comes through the lid's window: refused, the
    /// carriage sent home, when the document mat is still in the lid.
    /// `start`: the `5A` parameters of the pass.
    fn check_lid(&mut self, start: [u8; 4]) -> Result<()> {
        self.analog(Analog::gains([1; 3]))?;
        self.ask([RS, 0x92], 16)?;
        self.set(0x5A, &start)?;
        self.exposure(Exposure::whole(8064))?;
        self.lamp(8064, false)?;
        let w = Window { start: 2641, end: 4257, lines: 4, block: 4, kind: Read::Unknown, y_divisor: 1, coarse: false };
        self.plain_window(w, FINE_MARK)?;
        let through = calibrate::mean(&calibrate::columns(&self.read_all(w)?, w.width()));
        if through.iter().any(|&v| v < MAT) {
            // Home, as Epson Scan does then; `ESC @` clears the error.
            self.set(0x45, &[1])?;
            let start = Instant::now();
            while self.status()?.is_busy() && start.elapsed() < READY_TIMEOUT {
                sleep(self.poll);
            }
            self.transport.write(&[crate::esci::ESC, 0x40])?;
            self.ack("ESC @")?;
            return Err(Error::Protocol("no light comes from the lid: take the document mat out of it".into()));
        }
        Ok(())
    }

    /// The lamp unit's infrared light, looked at along its length: what
    /// the read is for is not known, its result is not used here.
    fn read_lamp_unit(&mut self) -> Result<()> {
        let w = Window { start: 4786, end: 13426, lines: 4, block: 4, kind: Read::InfraredLight { moving: false }, y_divisor: 3, coarse: false };
        let gains = [0x13, 0x1B, 0x13];
        self.analog(Analog::gains(gains))?;
        self.set(0x5A, &[0; 4])?;
        self.set(0x11, &[1])?;
        let e = Exposure::whole(9792);
        self.exposure(e)?;
        self.events(e, Some((w.start, w.end)))?;
        self.lamp(0, false)?;
        self.plain_window(w, FINE_MARK)?;
        self.find_gains(gains, w)?;
        self.check_positions()?;
        let short = |s: &mut Self, distance: u32, back: bool| -> Result<()> {
            let m = Move::short(distance)?;
            s.motor_table(&motor::lamp())?;
            s.prepare(if back { m.back() } else { m })?;
            s.go()
        };
        self.carriage(Carriage::Sensor)?;
        short(self, 720, true)?;
        self.carriage(Carriage::Lamp)?;
        self.check_positions()?;
        short(self, 912, true)?;
        self.set(0x5A, &[0; 4])?;
        // It follows the origin of the day in the captures.
        let start = self.settled("lamp unit", 4543) as u16;
        let w = Window { start, end: start + 9344, lines: 490, block: 245, kind: Read::InfraredLight { moving: true }, y_divisor: 3, coarse: false };
        let e = Exposure::whole(16672);
        self.exposure(e)?;
        self.events(e, Some((w.start, w.end)))?;
        self.lamp(0, false)?;
        self.plain_window(w, FINE)?;
        self.rate(1563)?;
        self.prepare(Move::read(358, 32))?;
        self.read_all(w)?;
        self.ask_with(0x87, 1, 18)?;
        self.check_positions()?;
        self.rate(138)?;
        self.prepare(Move::slow(554))?;
        self.go()?;
        self.check_positions()?;
        self.carriage(Carriage::Sensor)?;
        short(self, 720, false)?;
        self.ask_with(0x87, 1, 18)?;
        self.ask_with(0x87, 0, 10)?;
        self.carriage(Carriage::Both)?;
        self.ask_with(0x87, 0, 10)?;
        self.check_positions()?;
        Ok(())
    }

    /// The gains that bring the light of the three colors to its level.
    pub(super) fn find_gains(&mut self, start: [u8; 3], w: Window) -> Result<[u8; 3]> {
        let mut gains = start;
        self.window(w)?;
        for _ in 0..6 {
            let levels = self.light_levels(w)?;
            let next = calibrate::infrared_gains(gains, levels);
            let next = self.settled("gains", u32::from_be_bytes([0, next[0], next[1], next[2]])).to_be_bytes();
            let next = [next[1], next[2], next[3]];
            if next == gains {
                return Ok(gains);
            }
            gains = next;
            self.analog(Analog::gains(gains))?;
            self.window(w)?;
        }
        Err(Error::Protocol("the light's gains cannot be set".into()))
    }
}
