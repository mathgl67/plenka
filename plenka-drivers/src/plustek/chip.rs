// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from OptiScan 135, Copyright (c) 2026 sasha_nordiclab (MIT, see mod.rs).

//! The scanner's chip: registers, tables, and the motor, started only
//! where a sequence says so and stopped when a move is not the recorded one.

use super::tables::{Group, AFE_REGS};
use super::usb::Bus;
use crate::{Error, Result};
use std::time::Duration;

/// The status register and its bits.
pub const STATUS: u16 = 0x101;
pub const EMPTY: u8 = 0x40;
pub const FEED_DONE: u8 = 0x20;
pub const SCAN_DONE: u8 = 0x10;
/// The sensor selected ([`HOME_SENSOR`]) sees the holder.
pub const SENSOR: u8 = 0x08;
pub const LAMP: u8 = 0x04;
pub const MOTOR: u8 = 0x01;
/// At rest, a holder in, the lamp off.
pub const IDLE: u8 = 0xD8;

/// Register bits, and what reg 0x31 reads with a holder in.
pub const STANDBY: (u16, u8) = (0x31, 0x80);
pub const HOME_SENSOR: (u16, u8) = (0x32, 0x02);
pub const LOADER_INTERRUPT: (u16, u8) = (0x32, 0x01);
pub const REG31: u8 = 0xF7;
/// Bits of reg 0x31 that are low while the Eject button is held.
pub const BUTTON: u8 = 0x44;

const SET_REGISTERS: u16 = 0x83;
const BULK_SETUP: u16 = 0x82;
const END_ACCESS: u16 = 0x8C;
const END_READ: u16 = 0x8D;
const READ: u16 = 0x8E;

/// Where the two tables of a fast move go, and the three of a pass.
pub const FAST_TABLES: [u32; 2] = [0x1000_C000, 0x1001_0000];
pub const SCAN_TABLES: [u32; 3] = [0x1000_0000, 0x1000_4000, 0x1000_8000];
pub const IMAGE: u32 = 0x1000_0000;

/// The motor bit must show within this time of a start.
const NO_START: Duration = Duration::from_millis(500);
pub const AFTER_STOP: Duration = Duration::from_millis(11);

/// What a write may start.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Nothing,
    Motor,
    Scan,
}

/// Refuse a write that would start the motor (reg 0x0F) or a scan (reg 0x01
/// bit 0) where none is meant, and every request the driver does not know
/// (0x8B: the flash memory, the reset).
pub fn guard(value: u16, data: &[u8], start: Start) -> Result<()> {
    let refused = |why: &str| Err(Error::Protocol(format!("write {value:04x} not sent: {why}")));
    match value {
        END_ACCESS | END_READ => Ok(()),
        BULK_SETUP if data.len() == 8 => Ok(()),
        0x183 if data.len().is_multiple_of(2) => Ok(()),
        SET_REGISTERS if data.len().is_multiple_of(2) => {
            for p in data.as_chunks::<2>().0 {
                match p {
                    [0x0F, v] if *v != 0 && start != Start::Motor => return refused("it would start the motor"),
                    [0x01, v] if v & 1 != 0 && start != Start::Scan => return refused("it would start a scan"),
                    _ => {}
                }
            }
            Ok(())
        }
        _ => refused("unknown request"),
    }
}

pub struct Chip<B: Bus> {
    pub bus: B,
    /// What the driver is doing, for its messages.
    pub at: &'static str,
    /// What was last written to reg 0x02 (the motor's power).
    pub reg02: Option<u8>,
    /// Status bits that read either way after a pass, or one stopped.
    pub ignored: u8,
    /// Bits of reg 0x32 the chip changes by itself during the scan.
    pub light: u8,
    /// A 135i: some pins are not the same on every one.
    pub pins: bool,
    /// What the chip answers after a transfer is known: not on an 8300i.
    pub judged: bool,
    /// The motor's stop was sent already.
    stopped: bool,
}

impl<B: Bus> Chip<B> {
    pub fn new(bus: B) -> Self {
        Chip { bus, at: "", reg02: None, ignored: 0, light: 0, pins: false, judged: true, stopped: false }
    }

    /// Run a sequence. When an answer is not the one known, nothing more is
    /// sent but the motor's stop, if it runs; after a failed transfer,
    /// nothing at all.
    pub fn sequence<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.stopped = false;
        let done = f(self);
        if let Err(Error::Protocol(_)) = &done
            && !self.stopped
            && self.read(STATUS).is_ok_and(|s| s & MOTOR != 0)
        {
            // The first error is what tells.
            let _ = self.stop();
        }
        done
    }

    pub fn fail<T>(&self, why: impl std::fmt::Display) -> Result<T> {
        Err(Error::Protocol(format!("{}: {why}", self.at)))
    }

    fn out(&mut self, value: u16, index: u16, data: &[u8], start: Start) -> Result<()> {
        guard(value, data, start)?;
        self.bus.control_out(value, index, data)
    }

    /// Write registers: 32 at most a transfer, those above 0xFF apart.
    pub fn write(&mut self, regs: &[(u16, u8)]) -> Result<()> {
        for high in [0, 0x100] {
            let group: Vec<_> = regs.iter().filter(|r| r.0 & 0x100 == high).collect();
            for batch in group.chunks(32) {
                let data: Vec<u8> = batch.iter().flat_map(|&&(r, v)| [r as u8, v]).collect();
                self.out(SET_REGISTERS | high, 0, &data, Start::Nothing)?;
            }
        }
        if let Some(r) = regs.iter().rev().find(|r| r.0 == 0x02) {
            self.reg02 = Some(r.1);
        }
        Ok(())
    }

    pub fn write_all(&mut self, groups: &[Group]) -> Result<()> {
        groups.iter().try_for_each(|g| self.write(g))
    }

    /// Start a scan in `mode` (reg 0x01).
    pub fn start_scan(&mut self, mode: u8) -> Result<()> {
        self.out(SET_REGISTERS, 0, &[0x01, mode], Start::Scan)?;
        self.start_motor()
    }

    pub(super) fn start_motor(&mut self) -> Result<()> {
        self.out(SET_REGISTERS, 0, &[0x0F, 0x01], Start::Motor)
    }

    pub fn read(&mut self, reg: u16) -> Result<u8> {
        let got = self.bus.control_in((reg & 0x100) | READ, (reg & 0xFF) << 8 | 0x22, 2)?;
        match got[..] {
            [v, 0x55] => Ok(v),
            _ => self.fail(format!("register {reg:03x} answered {got:02x?}")),
        }
    }

    /// Read a register that must have one of the values `known`.
    pub fn expect(&mut self, reg: u16, known: &[u8]) -> Result<u8> {
        let got = self.read(reg)?;
        let either = match reg {
            STATUS => self.ignored,
            0x31 if self.pins => 0x09,
            0x32 => self.light,
            _ => 0,
        };
        if known.iter().any(|&k| got | either == k | either) {
            return Ok(got);
        }
        self.fail(format!("register {reg:03x} reads {got:02x}, not {known:02x?}"))
    }

    /// The chip's byte for a byte waiting on the interrupt endpoint.
    pub fn gpio(&mut self) -> Result<u8> {
        match self.bus.control_in(0x8A, 0x26FE, 1)?[..] {
            [v] => Ok(v),
            _ => self.fail("no answer"),
        }
    }

    pub fn set_bit(&mut self, (reg, mask): (u16, u8), on: bool, known: &[u8]) -> Result<()> {
        let v = self.expect(reg, known)?;
        self.write(&[(reg, if on { v | mask } else { v & !mask })])
    }

    pub fn buffer_state(&mut self) -> Result<()> {
        match self.bus.control_in(READ, 0, 1)?[..] {
            [0] => Ok(()),
            ref other => self.fail(format!("buffer state {other:02x?}")),
        }
    }

    /// The chip done with a bulk transfer.
    pub fn transfer_done(&mut self) -> Result<()> {
        if !self.judged {
            return Ok(());
        }
        let mut last = Vec::new();
        for _ in 0..256 {
            last = self.bus.control_in(READ, 0x18, 1)?;
            if last.first().is_none_or(|v| v & 0x0C == 0) {
                break;
            }
        }
        if last == [2] { Ok(()) } else { self.fail(format!("the transfer ended with {last:02x?}")) }
    }

    pub fn end_access(&mut self, v: u8) -> Result<()> {
        self.out(END_ACCESS, 0x10, &[v], Start::Nothing)?;
        self.out(END_ACCESS, 0x13, &[v], Start::Nothing)
    }

    pub fn end_read(&mut self) -> Result<()> {
        self.out(END_READ, 0, &[0], Start::Nothing)
    }

    /// Write registers of the analog front end, from `first` on.
    pub fn front_end(&mut self, first: u16, codes: &[u16]) -> Result<()> {
        codes.iter().zip(first..).try_for_each(|(&v, reg)| self.write(&[(0x51, reg as u8), (0x5D, (v >> 8) as u8), (0x5E, v as u8)]))
    }

    pub fn front_end_reset(&mut self) -> Result<()> {
        self.front_end(0, &AFE_REGS.iter().map(|r| r.1).collect::<Vec<_>>())
    }

    /// Announce a bulk transfer: index 1 to the chip, 0 from it, 8 from it for
    /// the whole pass of an 8200i.
    pub(super) fn bulk(&mut self, address: u32, len: usize, index: u16) -> Result<()> {
        let setup = [address.to_le_bytes(), (len as u32).to_le_bytes()].concat();
        self.out(BULK_SETUP, index, &setup, Start::Nothing)
    }

    /// Send `data`, `announced` bytes of it told, to the chip's memory; the
    /// last 512 apart if `split`.
    pub fn upload(&mut self, address: u32, data: &[u8], announced: usize, split: bool) -> Result<()> {
        self.bulk(address, announced, 1)?;
        let (first, last) = data.split_at(if split { data.len() - 512 } else { 0 });
        if split {
            self.bus.bulk_out(first)?;
        }
        self.bus.bulk_out(last)?;
        self.transfer_done()
    }

    pub fn read_image(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
        self.bulk(IMAGE, len, 0)?;
        self.bus.bulk_in(len, into)
    }

    /// Upload the table of a fast move.
    pub fn fast_tables(&mut self, table: &[u8]) -> Result<()> {
        FAST_TABLES.iter().try_for_each(|&a| self.upload(a, table, table.len(), false))
    }

    /// End a move early, as Plustek's driver does: the motor's power off,
    /// then a feed of one step for its counter to finish.
    pub fn stop(&mut self) -> Result<()> {
        self.stopped = true;
        let power = self.read(0x02)?;
        self.write(&[(0x02, power & !0x10)])?;
        self.write(&[(0x3D, 0), (0x3E, 0), (0x3F, 1)])
    }

    /// Start the motor and wait for the end of its move: the last status.
    /// Stopped if it does not start, lasts more than `limit`, or `watch`
    /// (status, time since the start) says what is wrong.
    pub fn run_motor(&mut self, limit: Duration, mut watch: impl FnMut(u8, Duration) -> Option<String>) -> Result<u8> {
        let began = self.bus.now();
        let moved = (|| {
            self.start_motor()?;
            let mut started = false;
            loop {
                let status = self.read(STATUS)?;
                let took = self.bus.now().saturating_sub(began);
                started |= status & MOTOR != 0;
                if started && status & MOTOR == 0 {
                    return Ok(status);
                }
                if !started && took > NO_START {
                    return self.fail("the motor does not start");
                }
                if took > limit {
                    return self.fail(format!("the move is not over after {:.1} s", limit.as_secs_f64()));
                }
                if let Some(wrong) = watch(status, took) {
                    return self.fail(wrong);
                }
            }
        })();
        if moved.is_err() {
            // The first error is what tells.
            let _ = self.stop();
        }
        moved
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A chip that answers the same whatever is asked, each look at its clock a tenth of a
    /// second later.
    pub struct Same {
        pub says: Vec<u8>,
        pub sent: Vec<(u16, Vec<u8>)>,
        pub clock: std::cell::Cell<Duration>,
    }

    impl Bus for Same {
        fn control_out(&mut self, value: u16, _: u16, data: &[u8]) -> Result<()> {
            self.sent.push((value, data.to_vec()));
            Ok(())
        }
        fn control_in(&mut self, _: u16, _: u16, _: usize) -> Result<Vec<u8>> {
            Ok(self.says.clone())
        }
        fn bulk_out(&mut self, _: &[u8]) -> Result<()> {
            Ok(())
        }
        fn bulk_in(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
            into.resize(into.len() + len, 0);
            Ok(())
        }
        fn interrupt(&mut self, _: Duration) -> Result<Option<u8>> {
            Ok(None)
        }
        fn sleep(&mut self, time: Duration) {
            self.clock.set(self.clock.get() + time);
        }
        fn now(&self) -> Duration {
            self.clock.set(self.clock.get() + Duration::from_millis(100));
            self.clock.get()
        }
    }

    pub fn same(says: &[u8]) -> Chip<Same> {
        let mut c = Chip::new(Same { says: says.to_vec(), sent: Vec::new(), clock: Default::default() });
        c.at = "test";
        c
    }

    pub fn said<T>(r: Result<T>) -> String {
        r.err().expect("refused").to_string()
    }

    /// The flash memory and the reset are behind requests like these.
    #[test]
    fn what_is_never_sent() {
        for (value, data) in [(0x8B, &[0u8, 0][..]), (SET_REGISTERS, &[0x01]), (BULK_SETUP, &[0; 7])] {
            let mut c = same(&[0, 0x55]);
            assert!(said(c.out(value, 0, data, Start::Scan)).contains("not sent: unknown request"));
            assert!(c.bus.sent.is_empty());
        }
        assert!(said(guard(SET_REGISTERS, &[0x0F, 1], Start::Scan)).contains("start the motor"));
        assert!(said(guard(SET_REGISTERS, &[0x01, 1], Start::Motor)).contains("start a scan"));
    }

    #[test]
    fn answers_not_known_are_told() {
        assert!(said(same(&[7]).read(0x101)).contains("test: register 101 answered [07]"));
        assert!(said(same(&[7, 0x55]).expect(0x40, &[1, 2])).contains("register 040 reads 07, not [01, 02]"));
        assert!(said(same(&[]).gpio()).contains("no answer"));
        assert!(said(same(&[3]).buffer_state()).contains("buffer state [03]"));
        // It never ends, or ends otherwise.
        for end in [0x0C, 3] {
            assert!(said(same(&[end]).transfer_done()).contains(&format!("the transfer ended with [{end:02x}]")));
            assert!(said(same(&[end]).upload(0, &[0; 1024], 1024, true)).contains("the transfer ended"));
        }
    }

    /// What is wrong in a move stops it at once: the motor's power off, its counter ended.
    #[test]
    fn a_move_seen_wrong_is_stopped() {
        let mut c = same(&[MOTOR | 0x10, 0x55]);
        assert!(said(c.run_motor(Duration::from_secs(9), |_, _| Some("it slips".into()))).contains("it slips"));
        let sent: Vec<&[u8]> = c.bus.sent.iter().map(|s| &s.1[..]).collect();
        assert_eq!(sent, [&[0x0F, 1][..], &[0x02, MOTOR], &[0x3D, 0, 0x3E, 0, 0x3F, 1]]);
        // So is one that a sequence leaves running.
        let mut c = same(&[MOTOR | 0x10, 0x55]);
        assert!(c.sequence(|c| c.expect(0x40, &[0])).is_err());
        assert_eq!(c.bus.sent.last().unwrap().1, [0x3D, 0, 0x3E, 0, 0x3F, 1]);
    }
}
