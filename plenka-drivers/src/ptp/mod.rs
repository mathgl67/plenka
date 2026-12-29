// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Cameras driven through USB by PTP (ISO 15740, PIMA 15740): Nikon's, whose own
//! operations release the shutter and give the pictures from the camera's memory, so that
//! no card is needed and the one there is never written nor erased.
//!
//! Written from the standard and from what a D750 answers; the numbers of Nikon's
//! operations are facts libgphoto2 (LGPL-2.1) records too.

use std::time::Duration;

mod data;
mod fuji;
mod nikon;
/// A camera for the tests (also with the `mock` feature).
#[cfg(any(test, feature = "mock"))]
pub mod simulator;
mod usb;

pub use data::{Choices, DeviceInfo, ObjectInfo, View};
pub use nikon::{Dial, Nikon, Picture, Setting};
pub use usb::{Bus, UsbBus};

/// Nikon's USB vendor ID.
pub const NIKON_VID: u16 = 0x04b0;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("USB error: {0}")]
    Usb(#[from] nusb::Error),
    #[error("USB transfer failed: {0}")]
    Transfer(nusb::transfer::TransferError),
    #[error("the camera did not answer in time")]
    Timeout,
    #[error("the camera is in use by another program (gphoto2, or the desktop's file manager: eject it there)")]
    InUse,
    #[error("the camera's answer makes no sense: {0}")]
    Protocol(String),
    #[error("{what}: the camera refused, {}", reason(*.code))]
    Refused { what: &'static str, code: u16 },
}

pub type Result<T> = std::result::Result<T, Error>;

/// A response's code in words.
fn reason(code: u16) -> String {
    let words = match code {
        0x2005 => "it does not know this operation",
        0x200C => "its card is full",
        0x200E => "its card is protected",
        0x2013 => "it has no card",
        BUSY => "it is busy",
        0xA002 => "it could not focus",
        0xA005 => "wrong setting for this mode",
        0xA00B => "live view is off",
        0xA00E => "too small a move for this lens",
        0xA004 => "not in its present state (a menu open, live view, no lens?)",
        _ => return format!("code {code:#06x}"),
    };
    format!("{words} ({code:#06x})")
}

/// The cameras of Nikon on the bus that speak PTP.
pub fn find_cameras() -> Result<Vec<nusb::DeviceInfo>> {
    use nusb::MaybeFuture;
    let ptp = |d: &nusb::DeviceInfo| d.interfaces().any(|i| usb::is_ptp(i.class(), i.subclass(), i.protocol()));
    Ok(nusb::list_devices().wait()?.filter(|d| d.vendor_id() == NIKON_VID && ptp(d)).collect())
}

const OK: u16 = 0x2001;
const BUSY: u16 = 0x2019;
const SESSION_OPEN: u16 = 0x201E;

/// The kinds of a container.
const COMMAND: u16 = 1;
const DATA: u16 = 2;
const RESPONSE: u16 = 3;
/// A container's length, kind, code and transaction.
const HEADER: usize = 12;
/// The most asked in one transfer (whole packets).
const CHUNK: usize = 1 << 20;
/// More than any camera's file: a length beyond is not believed.
const LARGEST: usize = 512 << 20;

/// A camera and its transactions, one at a time.
struct Ptp<B: Bus> {
    bus: B,
    transaction: u32,
}

impl<B: Bus> Ptp<B> {
    /// One operation: its command, the data sent with it, then what comes back.
    /// Gives the response's code and the data received.
    fn run(&mut self, code: u16, params: &[u32], sent: Option<&[u8]>) -> Result<(u16, Vec<u8>)> {
        let id = self.transaction;
        self.transaction = self.transaction.wrapping_add(1);
        let params: Vec<u8> = params.iter().flat_map(|p| p.to_le_bytes()).collect();
        self.bus.send(&container(COMMAND, code, id, &params))?;
        if let Some(data) = sent {
            self.bus.send(&container(DATA, code, id, data))?;
        }
        let mut data = Vec::new();
        // What an operation cut short left may come first.
        for _ in 0..16 {
            let (kind, answer, of, body) = self.container()?;
            match kind {
                _ if of != id => {}
                DATA => data = body,
                RESPONSE => return Ok((answer, data)),
                _ => return Err(Error::Protocol(format!("container of kind {kind}"))),
            }
        }
        Err(Error::Protocol(format!("no response to {code:#06x}")))
    }

    /// [`Ptp::run`], anything but OK being an error of `what`.
    fn ask(&mut self, what: &'static str, code: u16, params: &[u32], sent: Option<&[u8]>) -> Result<Vec<u8>> {
        match self.run(code, params, sent)? {
            (OK, data) => Ok(data),
            (code, _) => Err(Error::Refused { what, code }),
        }
    }

    /// The next container: kind, code, transaction and what it holds.
    fn container(&mut self) -> Result<(u16, u16, u32, Vec<u8>)> {
        let packet = self.bus.packet();
        // An empty packet ends the data that fill their last one.
        let mut got = Vec::new();
        for _ in 0..8 {
            got = self.bus.receive(packet)?;
            if !got.is_empty() {
                break;
            }
        }
        if got.len() < HEADER {
            return Err(Error::Protocol(format!("{} bytes for a header", got.len())));
        }
        let long = |i: usize| u32::from_le_bytes([got[i], got[i + 1], got[i + 2], got[i + 3]]);
        let short = |i: usize| u16::from_le_bytes([got[i], got[i + 1]]);
        let (len, kind, code, id) = (long(0) as usize, short(4), short(6), long(8));
        if !(HEADER..=LARGEST).contains(&len) || got.len() > len {
            return Err(Error::Protocol(format!("a container of {len} bytes")));
        }
        // Never more asked than what is left: the next container stays apart.
        let mut empty = 0;
        while got.len() < len {
            let more = self.bus.receive((len - got.len()).min(CHUNK).next_multiple_of(packet))?;
            empty = if more.is_empty() { empty + 1 } else { 0 };
            if empty > 8 || got.len() + more.len() > len {
                return Err(Error::Protocol(format!("{} bytes of {len} came", got.len() + more.len())));
            }
            got.extend(more);
        }
        got.drain(..HEADER);
        Ok((kind, code, id, got))
    }

    /// Ask `ready` again while the camera is busy, `limit` at most.
    fn while_busy(&mut self, what: &'static str, ready: u16, limit: Duration) -> Result<()> {
        const PAUSE: Duration = Duration::from_millis(50);
        let mut waited = Duration::ZERO;
        loop {
            match self.run(ready, &[], None)?.0 {
                OK => return Ok(()),
                BUSY if waited < limit => {
                    self.bus.sleep(PAUSE);
                    waited += PAUSE;
                }
                BUSY => return Err(Error::Timeout),
                code => return Err(Error::Refused { what, code }),
            }
        }
    }
}

fn container(kind: u16, code: u16, id: u32, body: &[u8]) -> Vec<u8> {
    let mut c = ((HEADER + body.len()) as u32).to_le_bytes().to_vec();
    c.extend(kind.to_le_bytes());
    c.extend(code.to_le_bytes());
    c.extend(id.to_le_bytes());
    c.extend(body);
    c
}
