// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! "Host based" scanners: the Perfection V600. The computer moves the
//! motor, calibrates and realigns the image; Epson's own code for it is
//! closed. What is known comes from USB captures: see `docs/v600.md`.
//!
//! - [`firmware`]: the upload after each start.
//! - [`motor`]: the moves, kept within the range seen in the captures.
//! - [`sensor`]: the windows, exposures and gains.
//! - [`calibrate`]: what is computed from the calibration reads.
//! - [`job`]: a whole pass, checked against the captured ones.
//! - [`image`]: the image's realignment.
//!
//! **No pass was ever run on a scanner**: `plenka-roll` refuses to scan
//! with it until one was.

pub mod calibrate;
mod calibration;
mod commands;
pub mod firmware;
pub mod image;
pub mod job;
pub mod motor;
pub mod sensor;
/// A simulated V600 for the tests (also with the `mock` feature).
#[cfg(any(test, feature = "mock"))]
pub mod simulator;

use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::esci::{ScanParameters, ACK, ESC};
use crate::transport::Transport;
use crate::{Error, Result};
use firmware::Firmware;

/// The control byte of the low-level commands.
const RS: u8 = 0x1E;

/// `ESC 03`: two status bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status(pub [u8; 2]);

impl Status {
    /// The usual ESC/I bits: the captures show the first two.
    const NOT_READY: u8 = 0x40;
    const WARMING_UP: u8 = 0x02;
    const FATAL: u8 = 0x80;
    /// Seen as 0x28 before the firmware upload, 0x18 after.
    const NO_FIRMWARE: u8 = 0x20;

    pub fn needs_firmware(self) -> bool {
        self.0[0] & Self::NO_FIRMWARE != 0
    }

    /// Scanning, moving or starting.
    pub fn is_busy(self) -> bool {
        self.0[0] & (Self::NOT_READY | Self::WARMING_UP) != 0
    }

    pub fn is_fatal(self) -> bool {
        self.0[0] & Self::FATAL != 0
    }
}

/// What the scanner says of itself, without moving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    /// `1E A1`: the lid's light unit: 3, 5 or 0x0B in all the captures, 0
    /// or 2 the time its lamp stayed dark.
    pub light: u8,
    /// `1E 65`: 0, or 2 after a scan with the document mat in the lid.
    pub fault: u8,
    /// `1E 86`: where the carriages are.
    pub at: motor::Positions,
}

/// `ESC 13`: who the scanner is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub vendor: String,
    pub product: String,
    pub version: String,
}

/// A session with a host based scanner.
pub struct HostBase<T: Transport> {
    transport: T,
    /// How long the scanner may take to start after the upload (12 s in
    /// the capture).
    pub start_timeout: Duration,
    /// How often to ask whether it has.
    pub poll: Duration,
    /// Where the carriages should be, and which of them moves.
    at: motor::Positions,
    moving: motor::Carriage,
    /// The tests' replay of a capture: what a search found there, for the
    /// one found here (noise makes them differ a little).
    #[cfg(test)]
    settle: Option<Box<dyn FnMut(&'static str, u32) -> u32>>,
}

impl<T: Transport> HostBase<T> {
    pub fn new(transport: T) -> Self {
        HostBase {
            transport,
            start_timeout: Duration::from_secs(60),
            poll: Duration::from_millis(200),
            at: motor::Positions::default(),
            moving: motor::Carriage::Both,
            #[cfg(test)]
            settle: None,
        }
    }

    pub fn into_inner(self) -> T {
        self.transport
    }

    fn ask(&mut self, command: [u8; 2], len: usize) -> Result<Vec<u8>> {
        self.transport.write(&command)?;
        self.transport.read_exact(len)
    }

    fn ack(&mut self, what: &str) -> Result<()> {
        match self.transport.read_exact(1)?[0] {
            ACK => Ok(()),
            reply => Err(Error::Refused { command: what.into(), reply }),
        }
    }

    pub fn status(&mut self) -> Result<Status> {
        let d = self.ask([ESC, 0x03], 2)?;
        Ok(Status([d[0], d[1]]))
    }

    /// Only once the firmware is there: never asked before in the captures.
    pub fn identity(&mut self) -> Result<Identity> {
        let d = self.ask([ESC, 0x13], 28)?;
        let text = |r: std::ops::Range<usize>| String::from_utf8_lossy(&d[r]).trim().to_string();
        Ok(Identity { vendor: text(0..8), product: text(8..24), version: text(24..28) })
    }

    /// `1E 53`: the parameters of the last scan (the first 42 bytes of
    /// `FS W`'s).
    pub fn scanning_parameters(&mut self) -> Result<ScanParameters> {
        let mut d = self.ask([RS, 0x53], 42)?;
        d.resize(ScanParameters::SIZE, 0);
        ScanParameters::parse(&d)
    }

    /// Questions only: nothing moves.
    pub fn state(&mut self) -> Result<State> {
        let light = self.ask([RS, 0xA1], 1)?[0];
        let fault = self.ask([RS, 0x65], 1)?[0];
        Ok(State { light, fault, at: motor::Positions::parse(&self.ask([RS, 0x86], 4)?) })
    }

    /// What the captured programs send when they open the scanner.
    pub fn start(&mut self) -> Result<()> {
        self.transport.write(&[RS, 0xE1])?;
        self.ack("1E E1")?;
        self.transport.write(&[0x0B, 0, 0x64, 0x65, 0, 0])?;
        self.ack("1E E1")?;
        self.transport.write(&[ESC, 0x40])?;
        self.ack("ESC @")
    }

    /// Load the firmware, start it and wait until the scanner is ready.
    /// Refused when it has one already. Starting it, the scanner tests
    /// itself: its lamp and its carriage may move.
    pub fn upload_firmware(&mut self, fw: &Firmware) -> Result<Status> {
        if !self.status()?.needs_firmware() {
            return Err(Error::Invalid("the scanner has its firmware already".into()));
        }
        self.transport.write(&[ESC, 0x06])?;
        self.ack("ESC 06")?;
        self.transport.write(&firmware::HEADER)?;
        // In the same pieces as VueScan.
        let (first, rest) = fw.bytes().split_at(65520);
        self.transport.write(first)?;
        self.transport.write(rest)?;
        self.transport.write(&[fw.checksum()])?;
        self.ack("the firmware")?;
        self.transport.write(&[ESC, 0x16])?;
        self.ack("ESC 16")?;
        self.transport.write(&[0x80])?;
        self.ack("the firmware's start")?;

        let start = Instant::now();
        loop {
            let s = self.status()?;
            if s.is_fatal() || s.needs_firmware() {
                return Err(Error::Protocol(format!("the firmware did not start (status {:02x} {:02x})", s.0[0], s.0[1])));
            }
            if !s.is_busy() {
                return Ok(s);
            }
            if start.elapsed() >= self.start_timeout {
                return Err(Error::Busy);
            }
            sleep(self.poll);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::mock::{MockTransport, Step};
    use Step::{Read, Write};

    fn session(script: Vec<Step>) -> HostBase<MockTransport> {
        let mut s = HostBase::new(MockTransport::new(script));
        s.poll = Duration::ZERO;
        s
    }

    fn status(a: u8) -> [Step; 2] {
        [Write(vec![0x1B, 0x03]), Read(vec![a, if a == 0x28 { 0 } else { 0x81 }])]
    }

    fn upload(fw: &Firmware) -> Vec<Step> {
        vec![
            Write(vec![0x1B, 0x06]),
            Read(vec![6]),
            Write(vec![1, 0, 1, 0]),
            Write(fw.bytes()[..65520].to_vec()),
            Write(fw.bytes()[65520..].to_vec()),
            Write(vec![fw.checksum()]),
            Read(vec![6]),
            Write(vec![0x1B, 0x16]),
            Read(vec![6]),
            Write(vec![0x80]),
            Read(vec![6]),
        ]
    }

    #[test]
    fn uploads_as_the_capture_does() {
        let fw = Firmware::unchecked(vec![7; firmware::SIZE]);
        // Statuses as captured: none, starting, starting and busy, ready.
        let mut script: Vec<Step> = status(0x28).into();
        script.extend(upload(&fw));
        for s in [0x1A, 0x1A, 0x5A, 0x1A, 0x18] {
            script.extend(status(s));
        }
        let mut s = session(script);
        assert_eq!(s.upload_firmware(&fw).unwrap(), Status([0x18, 0x81]));
        assert!(s.into_inner().finished());
    }

    #[test]
    fn no_upload_over_a_running_firmware() {
        let fw = Firmware::unchecked(vec![7; firmware::SIZE]);
        let mut s = session(status(0x18).into());
        assert!(s.upload_firmware(&fw).unwrap_err().to_string().contains("already"));
        assert!(s.into_inner().finished());
    }

    #[test]
    fn an_upload_that_fails_says_so() {
        let fw = Firmware::unchecked(vec![7; firmware::SIZE]);
        let mut refused: Vec<Step> = status(0x28).into();
        refused.extend(upload(&fw).into_iter().take(6));
        refused.push(Read(vec![0x15]));
        assert!(matches!(session(refused).upload_firmware(&fw), Err(Error::Refused { reply: 0x15, .. })));
        let mut dead: Vec<Step> = status(0x28).into();
        dead.extend(upload(&fw));
        dead.extend(status(0x28));
        assert!(session(dead).upload_firmware(&fw).unwrap_err().to_string().contains("did not start"));
    }

    #[test]
    fn who_it_is() {
        // Captured replies.
        let params = "6400000050000000000000000000000050030000a8030000000100000003000000800000000000000000";
        let params = (0..42).map(|i| u8::from_str_radix(&params[2 * i..2 * i + 2], 16).unwrap()).collect();
        let mut s = session(vec![
            Write(vec![0x1B, 0x13]),
            Read(b"EPSON   GT-X820         1.10".to_vec()),
            Write(vec![0x1E, 0x53]),
            Read(params),
        ]);
        let id = s.identity().unwrap();
        assert_eq!((&*id.vendor, &*id.product, &*id.version), ("EPSON", "GT-X820", "1.10"));
        let p = s.scanning_parameters().unwrap();
        assert_eq!((p.x_resolution, p.y_resolution, p.width, p.height), (100, 80, 848, 936));
    }
}
