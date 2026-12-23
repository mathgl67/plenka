// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The V600's commands, one exchange each: settings, tables, moves, the
//! lamp, the sensor's windows and reads. `docs/v600.md` describes them.

use std::thread::sleep;
use std::time::Instant;

use super::calibrate;
use super::image::TRAILER;
use super::job::READY_TIMEOUT;
use super::motor::{self, Carriage, Move, Positions};
use super::sensor::{self, Analog, Exposure, Window};
use super::{HostBase, RS};
use crate::esci::job::Progress;
use crate::transport::Transport;
use crate::{Error, Result};

impl<T: Transport> HostBase<T> {
    /// A command with parameters, both acknowledged.
    pub(super) fn set(&mut self, command: u8, params: &[u8]) -> Result<()> {
        let what = format!("1E {command:02X}");
        self.transport.write(&[RS, command])?;
        self.ack(&what)?;
        self.transport.write(params)?;
        self.ack(&what)
    }

    /// `1E 84`: a table, after its kind and its size.
    pub(super) fn table(&mut self, kind: [u8; 5], data: &[u8]) -> Result<()> {
        self.transport.write(&[RS, 0x84])?;
        self.ack("1E 84")?;
        let size = (data.len() as u32).to_le_bytes();
        self.transport.write(&[&kind[..], &size[..3]].concat())?;
        self.transport.write(data)?;
        self.ack("a table")
    }

    pub(super) fn motor_table(&mut self, data: &[u8]) -> Result<()> {
        self.table([5, 0, 0, 1, 2], data)
    }

    /// The time of a motor step while lines are read.
    pub(super) fn rate(&mut self, step: u32) -> Result<()> {
        let step = u16::try_from(step).map_err(|_| Error::Invalid(format!("motor step of {step}")))?;
        self.motor_table(&step.to_le_bytes())
    }

    /// Wait until the scanner is neither moving nor warming up.
    pub(super) fn ready(&mut self) -> Result<()> {
        let start = Instant::now();
        loop {
            let s = self.status()?;
            if s.is_fatal() || s.needs_firmware() {
                return Err(Error::Protocol(format!("the scanner reports an error (status {:02x} {:02x}): turn it off and on again", s.0[0], s.0[1])));
            }
            if !s.is_busy() {
                return Ok(());
            }
            if start.elapsed() >= READY_TIMEOUT {
                return Err(Error::Busy);
            }
            sleep(self.poll);
        }
    }

    /// `1E 86`: the carriages must be where the moves brought them.
    pub(super) fn check_positions(&mut self) -> Result<()> {
        let p = Positions::parse(&self.ask([RS, 0x86], 4)?);
        if p != self.at {
            return Err(Error::Protocol(format!(
                "the carriages are at {} and {} instead of {} and {}: scan stopped, turn the scanner off and on again",
                p.lamp, p.sensor, self.at.lamp, self.at.sensor
            )));
        }
        Ok(())
    }

    pub(super) fn carriage(&mut self, c: Carriage) -> Result<()> {
        self.set(0x25, &[c as u8])?;
        self.moving = c;
        Ok(())
    }

    /// Prepare a move; `go` or a read starts it. Nothing is sent when it
    /// would leave the range known to be safe.
    pub(super) fn prepare(&mut self, m: Move) -> Result<()> {
        let to = self.at.after(self.moving, &m)?;
        self.set(0x01, &m.to_bytes())?;
        self.at = to;
        Ok(())
    }

    /// `1E 05`: make the move and wait for its end.
    pub(super) fn go(&mut self) -> Result<()> {
        self.transport.write(&[RS, 0x05])?;
        self.ack("1E 05")?;
        self.ready()
    }

    /// A long fast move.
    pub(super) fn travel(&mut self, m: Move) -> Result<()> {
        // Checked before its table is sent too.
        self.at.after(self.moving, &m)?;
        self.motor_table(&motor::travel())?;
        self.prepare(m)?;
        self.go()
    }

    /// `1E 22`: the lamp's time; `dark`, the reads without its light.
    pub(super) fn lamp(&mut self, time: u32, dark: bool) -> Result<()> {
        let mut b = [0; 12];
        b[6..9].copy_from_slice(&time.to_le_bytes()[..3]);
        b[9] = if dark { 4 } else { 0 };
        self.set(0x22, &b)
    }

    pub(super) fn analog(&mut self, a: Analog) -> Result<()> {
        self.set(0x31, &a.to_bytes())
    }

    pub(super) fn exposure(&mut self, e: Exposure) -> Result<()> {
        self.set(0x21, &e.to_bytes())
    }

    /// The film's.
    pub(super) fn film_events(&mut self, e: Exposure, film: Window, slot: u32) -> Result<()> {
        let end = if film.y_divisor == sensor::FINE { film.end.next_multiple_of(4) } else { film.end };
        self.table([7, 0, 0, 0, 0], &e.events_from(slot, Some((film.start, end))))
    }

    /// The covered pixels': their window opens at once.
    pub(super) fn covered_events(&mut self, e: Exposure, w: Window) -> Result<()> {
        self.table([7, 0, 0, 0, 0], &e.events_from(4, Some((w.start, w.end))))
    }

    pub(super) fn events(&mut self, e: Exposure, window: Option<(u16, u16)>) -> Result<()> {
        self.table([7, 0, 0, 0, 0], &e.events(window))
    }

    pub(super) fn window(&mut self, w: Window) -> Result<()> {
        self.set(0x41, &w.to_bytes())
    }

    pub(super) fn levels(&mut self, l: calibrate::Levels) -> Result<()> {
        self.set(0x42, &l.to_bytes())
    }

    /// The window of a raw read, its levels and fine settings.
    pub(super) fn plain_window(&mut self, w: Window, fine: [u8; 18]) -> Result<()> {
        self.window(w)?;
        self.levels(Default::default())?;
        self.set(0x43, &fine)
    }

    /// `1E 47`: read the window's lines. Cancelled, the scanner is told
    /// between two blocks, as Epson Scan does.
    pub(super) fn read(&mut self, w: Window, progress: Option<Progress<'_>>) -> Result<Option<Vec<u8>>> {
        self.ready()?;
        self.transport.write(&[RS, 0x47])?;
        let row = w.bytes_per_row();
        let total = row * w.lines as usize;
        let mut out = Vec::with_capacity(total);
        let mut left = w.lines;
        let mut progress = progress;
        let mut cancelled = false;
        while left > 0 {
            let lines = left.min(w.block);
            let n = row * lines as usize;
            let mut block = self.transport.read_exact(n + TRAILER)?;
            let t = &block[n..];
            if t[0] != 0x02 || u32::from_le_bytes([t[1], t[2], t[3], t[4]]) as usize != n {
                return Err(Error::Protocol(format!("image block of {n} bytes ends with {}", t.escape_ascii())));
            }
            block.truncate(n);
            out.extend_from_slice(&block);
            left -= lines;
            if let Some(p) = &mut progress {
                cancelled = !p(out.len() as u64, total as u64);
            }
            if cancelled && left > 0 {
                self.transport.write(&[RS, 0x18])?;
                self.ack("1E 18 (cancel)")?;
                break;
            }
        }
        Ok((!cancelled).then_some(out))
    }

    /// A calibration read. The carriages may still roll after its last
    /// block, and the scanner answers nothing but `ESC 03` then.
    pub(super) fn read_all(&mut self, w: Window) -> Result<Vec<u8>> {
        let data = self.read(w, None)?.unwrap_or_default();
        self.ready()?;
        Ok(data)
    }

    /// What a search found: in the tests' replays, what it did then.
    pub(super) fn settled(&mut self, _what: &'static str, value: u32) -> u32 {
        #[cfg(test)]
        if let Some(f) = &mut self.settle {
            return f(_what, value);
        }
        value
    }

    /// A command with one byte, acknowledged, then answered at length.
    pub(super) fn ask_with(&mut self, command: u8, param: u8, len: usize) -> Result<Vec<u8>> {
        self.transport.write(&[RS, command])?;
        self.ack(&format!("1E {command:02X}"))?;
        self.transport.write(&[param])?;
        self.transport.read_exact(len)
    }
}
