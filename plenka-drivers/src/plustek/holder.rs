// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from OptiScan 135, Copyright (c) 2026 sasha_nordiclab (MIT, see mod.rs).

//! The film holder: the start of a scanner just switched on, the holder
//! drawn in, the holder given back. Each only from the state it is known
//! from ([`Stage`], read without writing anything): the start-up registers
//! sent in another state can run the motor on their own.

use super::chip::*;
use super::shape::Kind;
use super::tables::{AFTER_MOVE, IDLE_MOTOR};
use super::usb::Bus;
use crate::Result;
use std::time::Duration;

/// Where the scanner stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    /// Just switched on, a holder at the slot.
    Cold,
    /// Just switched on, no holder at the slot.
    NoHolder,
    /// Started: waits for the holder to be pushed in.
    Started,
    /// The holder given back: waits for the next one, out or at the slot.
    Ejected,
    /// The holder drawn in, no pass made.
    Loaded,
    /// A pass made, the holder inside.
    AfterPass,
    /// The motor runs.
    Moving,
    /// Nothing is known to be safe from there; the registers read.
    Other(String),
}

/// The registers that tell the stage.
const TOLD_BY: [u16; 9] = [0x01, 0x02, 0x03, 0x09, 0x31, 0x32, 0x33, 0x100, STATUS];

impl Stage {
    /// From the values of [`TOLD_BY`] and the gpio.
    fn of(gpio: u8, r: [u8; 9]) -> Stage {
        let [r01, r02, r03, r09, r31, r32, r33, r100, status] = r;
        if status & MOTOR != 0 {
            return Stage::Moving;
        }
        // A gpio of 1: a byte waits on the interrupt endpoint.
        if gpio <= 1 && (r01, r03) == (0, 0x8F) {
            match status {
                0x48 => return Stage::Cold,
                0x40 => return Stage::NoHolder,
                _ => {}
            }
        }
        // The Eject button may be held.
        if (r01, r09, r31 | BUTTON) == (0x22, 0, REG31) || (r01, r09, r31 | BUTTON) == (0x22, 0, 0xFF) {
            let holder = r31 | BUTTON == REG31;
            match (r02, r03, r32, r33, status) {
                (0x58, 0x00, 0x9F, _, IDLE) if holder && r100 == 0xF0 => return Stage::Started,
                (0x18, 0x00, 0x9F | 0x9B, _, 0xF8 | 0xF0) => return Stage::Ejected,
                (0x1C, 0x00, 0x9D, 0x0E, IDLE) if holder && r100 == 0xF0 => return Stage::Loaded,
                // A pass cancelled leaves 2e, and e8 or c8.
                (0x30, 0x20, 0x9D, 0x0E | 0x2E, 0xF8 | 0xE8 | 0xC8) if holder && r100 == 0xF0 => return Stage::AfterPass,
                _ => {}
            }
        }
        Stage::Other(format!("gpio {gpio:02x}, {}", TOLD_BY.iter().zip(r).map(|(r, v)| format!("{r:03x}={v:02x}")).collect::<Vec<_>>().join(" ")))
    }
}

pub(super) const STARTUP_STEPS: u32 = 6690;
pub(super) const BACK_STEPS: u32 = 71490;
pub(super) const EJECT_STEPS: u32 = 3090;
pub(super) const RAMP: [(u16, u8); 2] = [(0xAE, 0x00), (0xAF, 0xFF)];

pub(super) fn feed(steps: u32) -> [(u16, u8); 3] {
    [(0x3D, (steps >> 16) as u8), (0x3E, (steps >> 8) as u8), (0x3F, steps as u8)]
}

/// The registers of a move without the way back's bit: reg 0x02 = 18.
pub(super) fn outwards(steps: u32) -> Vec<(u16, u8)> {
    [&[(0x02, 0x18)][..], &RAMP, &feed(steps)].concat()
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

impl<B: Bus> Chip<B> {
    /// Where the scanner stands; nothing is written.
    pub fn stage(&mut self) -> Result<Stage> {
        self.at = "state";
        let gpio = self.gpio()?;
        let mut r = [0; 9];
        for (v, reg) in r.iter_mut().zip(TOLD_BY) {
            *v = self.read(reg)?;
        }
        Ok(Stage::of(gpio, r))
    }

    pub(super) fn end_access_and_refresh(&mut self, kind: Kind) -> Result<()> {
        self.end_access(0x0D)?;
        [(0x0B, 0x64), (0x13, kind.refresh()), (0x0B, 0x6C)].iter().try_for_each(|&r| self.write(&[r]))
    }

    /// A move of the holder outwards.
    pub(super) fn out_move(&mut self, registers: &[(u16, u8)], table: &[u8], limit: Duration, watch: impl FnMut(u8, Duration) -> Option<String>) -> Result<()> {
        self.write(&[(0x09, 0x08)])?;
        self.write(registers)?;
        self.fast_tables(table)?;
        let status = self.run_motor(limit, watch)?;
        if status & FEED_DONE == 0 {
            return self.fail("the motor stopped before the end of its move");
        }
        self.bus.sleep(AFTER_STOP);
        self.write(&[(0x09, 0x00)])
    }

    /// The start of a scanner just switched on ([`Stage::Cold`]), with a
    /// holder at the slot, which it moves an inch outwards.
    pub fn cold_start(&mut self) -> Result<()> {
        self.at = "start";
        if self.gpio()? > 1 {
            return self.fail("the scanner is not as when switched on");
        }
        self.expect(0x03, &[0x8F])?;
        self.expect(0x03, &[0x8F])?;
        let all = Kind::Of135.base_regs(0x21);
        self.write(&[(0x0E, 0x00)])?;
        self.write(&all)?;
        self.end_access_and_refresh(Kind::Of135)?;
        self.bus.sleep(ms(103));
        self.write(&[(0x0A, 0x48)])?;
        self.front_end_reset()?;
        self.bus.sleep(ms(53));
        self.expect(STATUS, &[IDLE])?;
        self.bus.sleep(ms(100));

        self.write(&all)?;
        self.end_access_and_refresh(Kind::Of135)?;
        self.bus.sleep(ms(13));
        self.expect(STATUS, &[IDLE])?;
        self.expect(STATUS, &[IDLE])?;
        self.write(&[(0x03, 0x00)])?;
        self.front_end_reset()?;
        self.buffer_state()?;

        self.at = "start, sensors";
        self.set_bit(STANDBY, false, &[REG31])?;
        self.bus.sleep(ms(11));
        self.set_bit(STANDBY, true, &[REG31 & !STANDBY.1])?;
        self.set_bit(HOME_SENSOR, false, &[0x9F])?;
        // The home sensor does not see a holder left deeper in (a scan cut
        // by the power switch): the move then brings it an inch out.
        let deeper = self.expect(STATUS, &[IDLE, IDLE & !SENSOR])? & SENSOR == 0;
        self.write(&[(0x36, 0xFC)])?;
        self.write(&[(0x33, 0x8E)])?;
        self.set_bit(HOME_SENSOR, true, &[if deeper { 0x99 } else { 0x9D }])?;
        self.expect(STATUS, &[IDLE])?;

        self.at = "start, the holder's move";
        self.out_move(&outwards(STARTUP_STEPS), &Kind::Of135.start_table(), ms(3000), |_, _| None)?;

        self.at = "start, end";
        self.set_bit(LOADER_INTERRUPT, true, &[0x9F])?;
        self.expect(0x03, &[0x00])?;
        self.write(IDLE_MOTOR)?;
        self.end_access_and_refresh(Kind::Of135)?;
        self.buffer_state()?;
        self.expect(STATUS, &[IDLE])?;
        self.write(&[(0x03, 0x00)])?;
        self.set_bit(STANDBY, true, &[REG31])
    }

    /// Draw the holder in, once it is pushed in: forward past the home
    /// sensor, then back to it. After an eject it may start from deeper.
    pub fn load(&mut self, after_eject: bool) -> Result<()> {
        self.at = "loading the holder";
        let before: &[u8] = if after_eject { &[IDLE, IDLE | FEED_DONE] } else { &[IDLE] };
        self.expect(STATUS, before)?;
        self.set_bit(HOME_SENSOR, false, &[0x9F])?;
        self.expect(0x100, &[0xF0])?;
        self.expect(STATUS, before)?;
        let table = Kind::Of135.start_table();

        self.at = "loading the holder, forward";
        self.write(&outwards(STARTUP_STEPS))?;
        self.fast_tables(&table)?;
        let past = IDLE & !SENSOR | FEED_DONE;
        let status = self.run_motor(ms(3000), |_, _| None)?;
        if status != past {
            return self.fail(format!("the status is {status:02x} after the move, not {past:02x}"));
        }
        self.bus.sleep(AFTER_STOP);
        self.expect(STATUS, &[past])?;

        self.at = "loading the holder, back";
        // The motor's idle registers, their first four replaced.
        self.write(&[&[(0x02, 0x1C)][..], &feed(BACK_STEPS), &IDLE_MOTOR[4..], &RAMP].concat())?;
        self.fast_tables(&table)?;
        let (sensor, end) = if after_eject { (2500, 3000) } else { (1250, 1600) };
        let status = self.run_motor(ms(end), |status, took| (status & SENSOR == 0 && took > ms(sensor)).then(|| "the home sensor does not see the holder come back".to_string()))?;
        if status != IDLE {
            return self.fail(format!("the status is {status:02x} after the move, not {IDLE:02x}"));
        }
        self.bus.sleep(AFTER_STOP);

        self.at = "after the holder's loading";
        self.write_all(AFTER_MOVE)?;
        self.expect(STATUS, &[IDLE])?;
        self.expect(0x31, &[REG31])?;
        self.expect(0x31, &[REG31])?;
        self.expect(0x100, &[0xF0])?;
        self.expect(STATUS, &[IDLE])?;
        Ok(())
    }

    /// Give the holder back: half an inch out, to be pulled. The chip stays
    /// awake: the next holder can be pushed in.
    pub fn eject(&mut self) -> Result<()> {
        let back = [IDLE, IDLE | FEED_DONE, 0xE8, 0xC8];
        self.at = "eject";
        self.write(&[(0x03, 0x00)])?;
        self.write(&[(0x03, 0x00)])?;
        self.expect(0x31, &[REG31, REG31 & !0x40, REG31 & !0x04, REG31 & !BUTTON])?;
        self.expect(STATUS, &back)?;
        self.set_bit(HOME_SENSOR, false, &[0x9D])?;
        self.expect(STATUS, &back)?;
        self.write(&[(0x36, 0xFC)])?;
        self.write(&[(0x33, 0x8E)])?;
        self.set_bit(HOME_SENSOR, true, &[0x9D])?;
        self.expect(STATUS, &back)?;
        self.out_move(&outwards(EJECT_STEPS), &Kind::Of135.scan_clock_table(), ms(2000), |status, _| (status & SENSOR == 0).then(|| "the sensor lost the holder".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_from_the_registers_read_on_a_scanner() {
        let of = |r: [u8; 9]| Stage::of(0, r);
        assert_eq!(of([0, 0, 0x8F, 0, 0xFF, 0x86, 0, 0xF0, 0x48]), Stage::Cold);
        assert_eq!(Stage::of(1, [0, 0, 0x8F, 0, 0xFF, 0x86, 0, 0xF0, 0x48]), Stage::Cold);
        assert_eq!(of([0, 0, 0x8F, 0, 0xFF, 0x82, 0, 0x70, 0x40]), Stage::NoHolder);
        assert_eq!(of([0x22, 0x58, 0, 0, 0xF7, 0x9F, 0x8E, 0xF0, 0xD8]), Stage::Started);
        // The Eject button held.
        assert_eq!(of([0x22, 0x58, 0, 0, 0xB3, 0x9F, 0x8E, 0xF0, 0xD8]), Stage::Started);
        assert_eq!(of([0x22, 0x18, 0, 0, 0xF7, 0x9F, 0x8E, 0xF0, 0xF8]), Stage::Ejected);
        assert_eq!(of([0x22, 0x18, 0, 0, 0xFF, 0x9B, 0x8E, 0xF0, 0xF0]), Stage::Ejected);
        assert_eq!(of([0x22, 0x1C, 0, 0, 0xF7, 0x9D, 0x0E, 0xF0, 0xD8]), Stage::Loaded);
        assert_eq!(of([0x22, 0x30, 0x20, 0, 0xF7, 0x9D, 0x0E, 0xF0, 0xF8]), Stage::AfterPass);
        for status in [0xE8, 0xC8] {
            assert_eq!(of([0x22, 0x30, 0x20, 0, 0xF7, 0x9D, 0x2E, 0xF0, status]), Stage::AfterPass);
        }
        assert_eq!(of([0x22, 0x30, 0x20, 0, 0xF7, 0x9D, 0x0E, 0xF3, 0xD1]), Stage::Moving);
        // Plustek's program closed: in standby (77), the holder pulled out
        // or not. The start-up registers sent there ran the motor.
        for r in [[0x22, 0x18, 0, 0, 0x77, 0x9F, 0x8E, 0xF0, 0xF8], [0x22, 0x18, 0, 0, 0x7F, 0x9B, 0x8E, 0xF0, 0xF0], [0x22, 0x58, 0, 0, 0xFF, 0x9B, 0x8E, 0xF0, 0xD0]] {
            assert!(matches!(of(r), Stage::Other(why) if why.contains("001=22")));
        }
    }
}
