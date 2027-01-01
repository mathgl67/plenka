// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from OptiScan 135, Copyright (c) 2026 sasha_nordiclab (MIT, see mod.rs).

//! The holder of an OpticFilm 135i: where it stands, the start, the holder
//! drawn in and given back, as the recordings of its owners have them.
//! Unlike a 135, a 135i that a program closed is started again.

use super::chip::*;
use super::holder::{feed, outwards, BACK_STEPS, EJECT_STEPS, RAMP, STARTUP_STEPS};
use super::shape::Kind;
use super::tables::{AFTER_MOVE, IDLE_MOTOR};
use super::usb::Bus;
use crate::Result;
use std::time::Duration;

/// Bits of reg 0x32 a session leaves set until the power goes.
const KEPT: u8 = 0x18;
/// Reg 0x32 after a scan, by its resolution, the home sensor selected; the
/// second value is that of 600 dpi, the third of 7200 ([`BOTH_ROWS`]).
const AFTER_SCAN: [u8; 3] = [0x95, 0x8D, BOTH_ROWS];
const BOTH_ROWS: u8 = 0x15;
/// And with the loader's sensor, after the holder was given back.
const EJECTED: u8 = 0x9F;
const PAST: u8 = IDLE & !SENSOR | FEED_DONE;

/// Where a 135i stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StageI {
    /// To be started, no holder at the slot.
    Closed,
    /// Closed by a program, a holder at the slot.
    ClosedHolder,
    /// Just switched on with a holder in it: no known start.
    ColdHolder,
    /// Started, the slot empty: waits for the holder.
    Started,
    /// The holder came out, or was pushed in before it was asked for: it is
    /// to be pushed in (again).
    HolderOut,
    /// The same after a scan of this session.
    Ejected,
    /// The rollers did not take the holder.
    NotTaken,
    Loaded { scanned: bool },
    AfterPass { stopped: bool },
    Moving,
    Other(String),
}

const TOLD_BY: [u16; 8] = [0x37, 0x31, 0x32, 0x100, STATUS, 0x01, 0x02, 0x33];

impl StageI {
    fn of(gpio: u8, r: [u8; 8]) -> StageI {
        let [r37, r31, r32, r100, status, r01, r02, r33] = r;
        if status & MOTOR != 0 {
            return StageI::Moving;
        }
        let other = || StageI::Other(format!("gpio {gpio:02x}, {}", TOLD_BY.iter().zip(r).map(|(r, v)| format!("{r:03x}={v:02x}")).collect::<Vec<_>>().join(" ")));
        // Pins that differ from one scanner to another: reg 0x31 bits 0 and
        // 3, reg 0x37 bit 0.
        let (pins, known37) = (r31 | 0x09, gpio <= 1 && r37 & 0x1E == 0x14);
        let (dark, holder) = (status & !LAMP, status & SENSOR != 0);
        let switched_on = r37 | 1 == 0x15 && known37;
        if switched_on && status == 0x48 {
            return StageI::ColdHolder;
        }
        if switched_on && (status == 0x40 || (r01, r33, status) == (0x00, 0x06, 0xD0)) {
            return StageI::Closed;
        }
        // The standby bit low: closed by a program.
        if pins & 0x80 == 0 {
            return match status {
                _ if !known37 || pins != 0x7F => other(),
                0xF8 | 0xD8 | 0xE8 => StageI::ClosedHolder,
                0xD0 | 0xF0 | 0xE0 => StageI::Closed,
                _ => other(),
            };
        }
        if pins != 0xFF {
            return other();
        }
        let scanned32 = AFTER_SCAN[..2].contains(&r32);
        let started33 = r33 & 0x80 != 0;
        // The load writes reg 0x33 = 0e last, the start and the eject 8e.
        if started33 && dark | SCAN_DONE == IDLE && (r02 == 0x08 || [0x05, 0x1D, EJECTED & !HOME_SENSOR.1].contains(&r32) || scanned32) {
            return StageI::NotTaken;
        }
        if status == 0xD0 && r32 & !(KEPT | 0x40) == 0x03 {
            return StageI::Started;
        }
        if status == IDLE && r32 & !KEPT == 0x07 && r100 == 0xF0 {
            return StageI::HolderOut;
        }
        if started33 && status | SENSOR | SCAN_DONE == IDLE | FEED_DONE {
            if [EJECTED, 0x97, 0x8F].contains(&(r32 | 0x04)) {
                return StageI::Ejected;
            }
            if (r32 | 0x04) & !KEPT == 0x07 {
                return StageI::HolderOut;
            }
        }
        if !holder || r100 != 0xF0 {
            return other();
        }
        match dark {
            IDLE if [0x05, 0x1D].contains(&r32) => StageI::Loaded { scanned: false },
            0xD8 | 0xC8 if scanned32 && r02 == 0x1C => StageI::Loaded { scanned: true },
            0xF8 | 0xE8 if AFTER_SCAN.contains(&r32) && r02 == 0x30 => StageI::AfterPass { stopped: dark == 0xE8 },
            _ => other(),
        }
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

impl<B: Bus> Chip<B> {
    /// Where the scanner stands; nothing is written.
    pub fn stage_i(&mut self) -> Result<StageI> {
        self.at = "state";
        let gpio = self.gpio()?;
        let mut r = [0; 8];
        for (v, reg) in r.iter_mut().zip(TOLD_BY) {
            *v = self.read(reg)?;
        }
        Ok(StageI::of(gpio, r))
    }

    /// The registers of a move, those of the line with them. `scanned`: a
    /// scan has set its clock since the start.
    fn long_move(&mut self, reg02: u8, steps: u32, scanned: bool) -> Result<()> {
        let mut line = [&[(0x1C, 0x00), (0x02, reg02)][..], &feed(steps), &IDLE_MOTOR[4..7], &IDLE_MOTOR[8..], &RAMP].concat();
        if scanned {
            for (reg, v) in [(0x7E, 0x36), (0x7F, 0xB0), (0x91, 0x2A), (0x92, 0xF8)] {
                line.iter_mut().filter(|r| r.0 == reg).for_each(|r| r.1 = v);
            }
        }
        self.write(&line)
    }

    /// Start a 135i ([`StageI::Closed`] or [`StageI::ClosedHolder`]): a
    /// holder at the slot comes an inch out.
    pub fn start_i(&mut self) -> Result<()> {
        self.at = "start";
        if self.gpio()? > 1 {
            return self.fail("the scanner is not as when switched on");
        }
        self.bus.sleep(ms(52));
        let reg37 = self.read(0x37)?;
        let status = self.read(STATUS)?;
        let holder = status & SENSOR != 0;
        let idle = if holder { IDLE } else { IDLE & !SENSOR };
        self.bus.sleep(ms(849));
        self.write(&Kind::Of135i.base_regs(reg37))?;
        self.end_access_and_refresh(Kind::Of135i)?;
        self.bus.sleep(ms(38));
        self.expect(STATUS, &[idle])?;
        self.expect(STATUS, &[idle])?;
        self.write(&[(0x03, 0x00)])?;
        self.front_end_reset()?;
        self.buffer_state()?;

        self.at = "start, sensors";
        let (r31, r32) = if holder { (0xF7, 0x07) } else { (0xFF, 0x03) };
        self.set_bit(STANDBY, false, &[r31])?;
        self.set_bit(STANDBY, true, &[r31 & !STANDBY.1])?;
        self.set_bit(HOME_SENSOR, false, &[r32, r32 | KEPT])?;
        self.expect(STATUS, &[IDLE])?;
        self.write(&[(0x36, 0xFC)])?;
        self.write(&[(0x33, 0x8E)])?;
        self.set_bit(HOME_SENSOR, true, &[0x05, 0x05 | KEPT])?;
        self.expect(STATUS, &[idle])?;
        if holder {
            self.at = "start, the holder's move";
            self.out_move(&outwards(STARTUP_STEPS), &Kind::Of135i.start_table(), ms(3000), |_, _| None)?;
        }
        self.set_bit(LOADER_INTERRUPT, true, &[r32, r32 | KEPT])
    }

    /// The loader's sensor selected again after a load that did not take
    /// the holder.
    fn loader_sensor(&mut self) -> Result<()> {
        self.at = "the loader's sensor";
        let v = self.read(0x32)?;
        if v & HOME_SENSOR.1 == 0 {
            self.expect(0x32, &[0x05, 0x1D, 0x9D, 0x95, 0x8D])?;
            self.write(&[(0x32, v | HOME_SENSOR.1)])?;
        }
        Ok(())
    }

    /// What has to be done before the holder is pushed in.
    pub fn before_push(&mut self, stage: &StageI) -> Result<()> {
        if *stage == StageI::NotTaken { self.sequence(Self::loader_sensor) } else { Ok(()) }
    }

    /// Draw the holder in, just pushed in. False when the rollers did not
    /// take it: it can be pushed in `again`.
    pub fn load_i(&mut self, again: bool) -> Result<bool> {
        self.at = "loading the holder";
        let status = self.expect(STATUS, &[IDLE, IDLE | FEED_DONE, IDLE & !SCAN_DONE, 0xE8])?;
        let r32 = self.expect(0x32, &[0x07, 0x07 | KEPT, EJECTED, 0x97, 0x8F])?;
        let scanned = r32 & 0x80 != 0;
        // The first load after the start of an empty scanner is written
        // shorter.
        let first = !scanned && !again && status == IDLE;
        self.ignored = if status & SCAN_DONE == 0 { SCAN_DONE } else { 0 };
        self.write(&[(0x32, r32 & !HOME_SENSOR.1)])?;
        self.expect(0x100, &[0xF0])?;
        self.expect(STATUS, &[status])?;
        let table = if scanned { Kind::Of135i.scan_clock_table() } else { Kind::Of135i.start_table() };

        self.at = "loading the holder, forward";
        if first {
            self.write(&[&[(0x02, 0x18)][..], &RAMP, &feed(STARTUP_STEPS)].concat())?;
        } else {
            self.long_move(0x18, STARTUP_STEPS, scanned)?;
        }
        self.fast_tables(&table)?;
        let status = self.run_motor(ms(3000), |_, _| None)? | self.ignored;
        if status == IDLE | FEED_DONE {
            self.stop()?;
            return Ok(false);
        }
        if status != PAST {
            return self.fail(format!("the status is {status:02x} after the move, not {PAST:02x}"));
        }
        self.bus.sleep(AFTER_STOP);
        self.expect(STATUS, &[PAST])?;

        self.at = "loading the holder, back";
        self.long_move(0x1C, BACK_STEPS, scanned)?;
        self.fast_tables(&table)?;
        let status = self.run_motor(ms(1600), |s, took| (s & SENSOR == 0 && took > ms(1250)).then(|| "the home sensor does not see the holder come back".to_string()))? | self.ignored;
        if status != IDLE {
            return self.fail(format!("the status is {status:02x} after the move, not {IDLE:02x}"));
        }
        self.bus.sleep(AFTER_STOP);

        self.at = "after the holder's loading";
        self.write_all(AFTER_MOVE)?;
        self.expect(0x31, &[REG31])?;
        self.expect(0x100, &[0xF0])?;
        self.expect(STATUS, &[IDLE])?;
        if first {
            self.write_all(AFTER_MOVE)?;
            self.set_bit(LOADER_INTERRUPT, true, &[0x05, 0x05 | KEPT])?;
        }
        Ok(true)
    }

    /// Give the holder back: half an inch out, to be pulled. After a scan at
    /// 7200 dpi no holder is known to be loaded: the scanner is closed as by
    /// Plustek's program, and started again for the next.
    pub fn eject_i(&mut self) -> Result<()> {
        self.at = "eject";
        let r32 = self.expect(0x32, &[0x05, 0x1D, 0x95, 0x8D, 0x15])?;
        let scanned = AFTER_SCAN.contains(&r32);
        if r32 == BOTH_ROWS {
            self.set_bit(STANDBY, false, &[REG31])?;
        }
        self.write(&[(0x32, r32 & !HOME_SENSOR.1)])?;
        let status = self.expect(STATUS, &[IDLE, IDLE | LAMP, 0xF8, 0xFC, 0xE8, 0xEC, 0xC8, 0xCC])?;
        self.write(&[(0x36, 0xFC)])?;
        self.write(&[(0x33, 0x8E)])?;
        self.set_bit(HOME_SENSOR, true, &[r32])?;
        self.expect(STATUS, &[status])?;
        let (registers, table) = if scanned {
            (outwards(EJECT_STEPS), Kind::Of135i.scan_clock_table())
        } else {
            ([&[(0x1C, 0x00), (0x02, 0x18)][..], &feed(EJECT_STEPS), &IDLE_MOTOR[4..7], &IDLE_MOTOR[8..], &RAMP].concat(), Kind::Of135i.start_table())
        };
        self.out_move(&registers, &table, ms(2000), |status, _| (status & SENSOR == 0).then(|| "the sensor lost the holder".to_string()))?;
        if r32 == BOTH_ROWS {
            self.bus.sleep(ms(850));
            self.set_bit(STANDBY, false, &[REG31 & !STANDBY.1])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Registers read on its owners' scanners (OptiScan's docs/protocol.md
    /// and optiscan/of135i.py).
    #[test]
    fn stages_from_the_registers() {
        let of = |r37, r31, r32, r100, status, r01, r02, r33| StageI::of(0, [r37, r31, r32, r100, status, r01, r02, r33]);
        use StageI::*;
        assert_eq!(of(0x15, 0x7F, 0x82, 0x70, 0x40, 0, 0, 0x06), Closed);
        assert_eq!(of(0x14, 0x7E, 0x82, 0x70, 0xD0, 0, 0, 0x06), Closed);
        assert_eq!(of(0x15, 0x77, 0x86, 0xF0, 0x48, 0, 0, 0x06), ColdHolder);
        assert_eq!(of(0x95, 0x77, 0x9F, 0xF0, 0xF8, 0x22, 0x18, 0x8E), ClosedHolder);
        // Closed after a scan at 7200 dpi.
        assert_eq!(of(0x35, 0x7E, 0x1F, 0xF0, 0xF8, 0x22, 0x18, 0x8E), ClosedHolder);
        assert_eq!(of(0x35, 0xF7, 0x15, 0xF0, 0xF8, 0x22, 0x30, 0x0E), AfterPass { stopped: false });
        assert_eq!(of(0x35, 0x7F, 0x1B, 0x70, 0xF0, 0x22, 0x18, 0x8E), Closed);
        assert_eq!(of(0x15, 0xFF, 0x03, 0x70, 0xD0, 0x22, 0x78, 0x8E), Started);
        assert_eq!(of(0x15, 0xF7, 0x07, 0xF0, 0xD8, 0x22, 0x78, 0x8E), HolderOut);
        assert_eq!(of(0x15, 0xF7, 0x1F, 0xF0, 0xF8, 0x22, 0x18, 0x8E), HolderOut);
        assert_eq!(of(0x15, 0xFF, 0x1B, 0x70, 0xF0, 0x22, 0x18, 0x8E), HolderOut);
        assert_eq!(of(0x35, 0xF7, 0x9F, 0xF0, 0xF8, 0x22, 0x18, 0x8E), Ejected);
        assert_eq!(of(0x35, 0xF7, 0x1D, 0xF0, 0xD8, 0x22, 0x08, 0x8E), NotTaken);
        assert_eq!(of(0x15, 0xF7, 0x05, 0xF0, 0xD8, 0x22, 0x1C, 0x0E), Loaded { scanned: false });
        assert_eq!(of(0x35, 0xF7, 0x95, 0xF0, 0xC8, 0x22, 0x1C, 0x0E), Loaded { scanned: true });
        assert_eq!(of(0x35, 0xF7, 0x95, 0xF0, 0xF8, 0x22, 0x30, 0x0E), AfterPass { stopped: false });
        assert_eq!(of(0x35, 0xF7, 0x8D, 0xF0, 0xE8, 0x22, 0x30, 0x0E), AfterPass { stopped: true });
        assert_eq!(of(0x35, 0xF7, 0x95, 0x77, 0xF1, 0x22, 0x30, 0x0E), Moving);
        assert!(matches!(of(0x20, 0x77, 0x9F, 0xF0, 0xF8, 0x22, 0x18, 0x8E), Other(_)));
        assert!(matches!(of(0x35, 0xF7, 0x95, 0xF0, 0xD8, 0x22, 0x00, 0x0E), Other(_)));
    }
}
