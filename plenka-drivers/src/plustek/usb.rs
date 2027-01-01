// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The transfers an OpticFilm takes: control transfers for its registers,
//! bulk ones for tables and image, one interrupt byte for its buttons.

use crate::transport::{hex, Trace};
use crate::{Error, Result};
use nusb::transfer::{Buffer, Bulk, ControlIn, ControlOut, ControlType, In, Interrupt, Out, Recipient, TransferError};
use nusb::{Endpoint, MaybeFuture};
use std::time::{Duration, Instant};

/// What the driver needs of the scanner's USB, and of the time (the tests
/// have their own).
pub trait Bus {
    fn control_out(&mut self, value: u16, index: u16, data: &[u8]) -> Result<()>;
    fn control_in(&mut self, value: u16, index: u16, len: usize) -> Result<Vec<u8>>;
    fn bulk_out(&mut self, data: &[u8]) -> Result<()>;
    /// `len` bytes added to `into`.
    fn bulk_in(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()>;
    /// The byte of a button or of the holder pushed in, if one comes in time.
    fn interrupt(&mut self, timeout: Duration) -> Result<Option<u8>>;
    fn sleep(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
    /// The time since some fixed moment.
    fn now(&self) -> Duration;
}

/// The request number of a control transfer: one for all of them, but on an
/// 8300i, whose registers and bulk announcements have another than the rest.
pub(super) fn request(pid: u16, value: u16, index: u16) -> u8 {
    let register = matches!(value & 0xFF, 0x82 | 0x83) || value & 0xFF == 0x8E && index & 0xFF == 0x22;
    match (pid, register) {
        (super::PID_8300I, true) => 0x04,
        (super::PID_8300I, false) => 0x0C,
        _ => 0xA0,
    }
}

const CONTROL_TIMEOUT: Duration = Duration::from_secs(1);
const BULK_TIMEOUT: Duration = Duration::from_secs(5);
const EP_OUT: u8 = 0x02;
const EP_IN: u8 = 0x81;
const EP_INTERRUPT: u8 = 0x83;
/// The most asked in one bulk transfer (whole packets).
const CHUNK: usize = 1 << 20;

/// The scanner on USB.
pub struct UsbBus {
    interface: nusb::Interface,
    bulk_in: Endpoint<Bulk, In>,
    bulk_out: Endpoint<Bulk, Out>,
    interrupt: Endpoint<Interrupt, In>,
    began: Instant,
    pid: u16,
}

impl UsbBus {
    pub fn open(info: &nusb::DeviceInfo) -> Result<UsbBus> {
        let device = info.open().wait()?;
        crate::transport::configure(&device)?;
        let interface = device.detach_and_claim_interface(0).wait()?;
        Ok(UsbBus {
            bulk_in: interface.endpoint(EP_IN)?,
            bulk_out: interface.endpoint(EP_OUT)?,
            interrupt: interface.endpoint(EP_INTERRUPT)?,
            interface,
            began: Instant::now(),
            pid: info.product_id(),
        })
    }
}

impl Bus for UsbBus {
    fn control_out(&mut self, value: u16, index: u16, data: &[u8]) -> Result<()> {
        let c = ControlOut { control_type: ControlType::Vendor, recipient: Recipient::Device, request: request(self.pid, value, index), value, index, data };
        self.interface.control_out(c, CONTROL_TIMEOUT).wait().map_err(Error::from)
    }

    fn control_in(&mut self, value: u16, index: u16, len: usize) -> Result<Vec<u8>> {
        let c = ControlIn { control_type: ControlType::Vendor, recipient: Recipient::Device, request: request(self.pid, value, index), value, index, length: len as u16 };
        self.interface.control_in(c, CONTROL_TIMEOUT).wait().map_err(Error::from)
    }

    fn bulk_out(&mut self, data: &[u8]) -> Result<()> {
        let c = self.bulk_out.transfer_blocking(data.to_vec().into(), BULK_TIMEOUT);
        c.status.map_err(Error::from)?;
        if c.actual_len != data.len() {
            return Err(Error::Protocol(format!("short write: {} of {} bytes", c.actual_len, data.len())));
        }
        Ok(())
    }

    fn bulk_in(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
        let packet = self.bulk_in.max_packet_size().max(1);
        let mut left = len;
        while left > 0 {
            let c = self.bulk_in.transfer_blocking(Buffer::new(left.min(CHUNK).next_multiple_of(packet)), BULK_TIMEOUT);
            c.status.map_err(Error::from)?;
            if c.actual_len == 0 || c.actual_len > left {
                return Err(Error::Protocol(format!("{} bytes of image data where {left} of {len} were left", c.actual_len)));
            }
            into.extend_from_slice(&c.buffer[..c.actual_len]);
            left -= c.actual_len;
        }
        Ok(())
    }

    fn interrupt(&mut self, timeout: Duration) -> Result<Option<u8>> {
        let packet = self.interrupt.max_packet_size().max(1);
        let c = self.interrupt.transfer_blocking(Buffer::new(packet), timeout);
        match c.status {
            Ok(()) => Ok(c.buffer[..c.actual_len].first().copied()),
            Err(TransferError::Cancelled) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn now(&self) -> Duration {
        self.began.elapsed()
    }
}

impl<B: Bus + ?Sized> Bus for Box<B> {
    fn control_out(&mut self, value: u16, index: u16, data: &[u8]) -> Result<()> {
        (**self).control_out(value, index, data)
    }

    fn control_in(&mut self, value: u16, index: u16, len: usize) -> Result<Vec<u8>> {
        (**self).control_in(value, index, len)
    }

    fn bulk_out(&mut self, data: &[u8]) -> Result<()> {
        (**self).bulk_out(data)
    }

    fn bulk_in(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
        (**self).bulk_in(len, into)
    }

    fn interrupt(&mut self, timeout: Duration) -> Result<Option<u8>> {
        (**self).interrupt(timeout)
    }

    fn sleep(&mut self, time: Duration) {
        (**self).sleep(time)
    }

    fn now(&self) -> Duration {
        (**self).now()
    }
}

/// Every exchange printed to stderr, the image told by its length.
impl<B: Bus> Bus for Trace<B> {
    fn control_out(&mut self, value: u16, index: u16, data: &[u8]) -> Result<()> {
        trace!("> {value:04x} {index:04x}: {}", hex(data));
        self.0.control_out(value, index, data)
    }

    fn control_in(&mut self, value: u16, index: u16, len: usize) -> Result<Vec<u8>> {
        let r = self.0.control_in(value, index, len);
        match &r {
            Ok(d) => trace!("< {value:04x} {index:04x}: {}", hex(d)),
            Err(e) => trace!("< {value:04x} {index:04x}: error: {e}"),
        }
        r
    }

    fn bulk_out(&mut self, data: &[u8]) -> Result<()> {
        trace!("> bulk: {}", hex(data));
        self.0.bulk_out(data)
    }

    fn bulk_in(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
        let r = self.0.bulk_in(len, into);
        trace!("< bulk: {len} bytes{}", r.as_ref().err().map_or(String::new(), |e| format!(", error: {e}")));
        r
    }

    fn interrupt(&mut self, timeout: Duration) -> Result<Option<u8>> {
        let r = self.0.interrupt(timeout);
        if let Ok(Some(b)) = &r {
            trace!("< interrupt: {b:02x}");
        }
        r
    }

    fn sleep(&mut self, time: Duration) {
        self.0.sleep(time)
    }

    fn now(&self) -> Duration {
        self.0.now()
    }
}
