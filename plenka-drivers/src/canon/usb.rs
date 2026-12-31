// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! SCSI commands over USB, Canon's way: the operation code in a vendor
//! control transfer, its parameters as the data, the image by the bulk pipe.

use crate::transport::{hex, Trace};
use crate::{Error, Result};
use nusb::transfer::{Buffer, Bulk, ControlIn, ControlOut, ControlType, In, Recipient};
use nusb::{Endpoint, MaybeFuture};
use std::time::Duration;

/// What the driver needs of the scanner's USB (the tests have their own).
pub trait Wire {
    /// A command and its parameters.
    fn send(&mut self, op: u8, data: &[u8]) -> Result<()>;
    /// What a command answers; `page`: of [`super::op::INQUIRY`].
    fn ask(&mut self, op: u8, page: u8, len: usize) -> Result<Vec<u8>>;
    /// `len` bytes of the image, added to `into`.
    fn read(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()>;
    fn sleep(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
    /// The time, from any origin.
    fn now(&self) -> Duration {
        static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        ORIGIN.get_or_init(std::time::Instant::now).elapsed()
    }
}

/// The scanner answers a command once it is done: a focus takes 6 s, a move
/// to an end of the holder more.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);
/// What the scanner is, it tells at once, even while it scans.
const NAME_TIMEOUT: Duration = Duration::from_secs(5);
const IMAGE_TIMEOUT: Duration = Duration::from_secs(30);
const AFTER_RESET: Duration = Duration::from_millis(500);
const EP_IN: u8 = 0x81;

/// The request number: another one for the commands of a single byte.
fn request(len: usize) -> u8 {
    if len == 1 { 0x0c } else { 0x04 }
}

/// The scanner on USB.
pub struct UsbWire {
    interface: nusb::Interface,
    image: Endpoint<Bulk, In>,
}

impl UsbWire {
    /// Its port is reset first: switched on since, the scanner refuses the
    /// first command, then answers nothing more, not even to the system.
    /// Windows cannot reset it.
    pub fn open(info: &nusb::DeviceInfo) -> Result<UsbWire> {
        let device = info.open().wait()?;
        if device.reset().wait().is_ok() {
            std::thread::sleep(AFTER_RESET);
        }
        drop(device);
        let device = info.open().wait()?;
        crate::transport::configure(&device)?;
        let interface = device.detach_and_claim_interface(0).wait()?;
        Ok(UsbWire { image: interface.endpoint(EP_IN)?, interface })
    }
}

impl Wire for UsbWire {
    fn send(&mut self, op: u8, data: &[u8]) -> Result<()> {
        let c = ControlOut { control_type: ControlType::Vendor, recipient: Recipient::Device, request: request(data.len()), value: (op as u16) << 8, index: 0, data };
        self.interface.control_out(c, COMMAND_TIMEOUT).wait().map_err(Error::from)
    }

    fn ask(&mut self, op: u8, page: u8, len: usize) -> Result<Vec<u8>> {
        let c = ControlIn { control_type: ControlType::Vendor, recipient: Recipient::Device, request: 0x04, value: u16::from_be_bytes([op, page]), index: 0, length: len as u16 };
        let timeout = if op == super::op::INQUIRY { NAME_TIMEOUT } else { COMMAND_TIMEOUT };
        self.interface.control_in(c, timeout).wait().map_err(Error::from)
    }

    fn read(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
        let packet = self.image.max_packet_size().max(1);
        let mut left = len;
        while left > 0 {
            let c = self.image.transfer_blocking(Buffer::new(left.next_multiple_of(packet)), IMAGE_TIMEOUT);
            c.status.map_err(Error::from)?;
            if c.actual_len == 0 || c.actual_len > left {
                return Err(Error::Protocol(format!("{} bytes of image data where {left} of {len} were left", c.actual_len)));
            }
            into.extend_from_slice(&c.buffer[..c.actual_len]);
            left -= c.actual_len;
        }
        Ok(())
    }
}

impl<W: Wire + ?Sized> Wire for Box<W> {
    fn send(&mut self, op: u8, data: &[u8]) -> Result<()> {
        (**self).send(op, data)
    }

    fn ask(&mut self, op: u8, page: u8, len: usize) -> Result<Vec<u8>> {
        (**self).ask(op, page, len)
    }

    fn read(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
        (**self).read(len, into)
    }

    fn sleep(&mut self, time: Duration) {
        (**self).sleep(time)
    }

    fn now(&self) -> Duration {
        (**self).now()
    }
}

/// Every exchange printed to stderr, the image told by its length.
impl<W: Wire> Wire for Trace<W> {
    fn send(&mut self, op: u8, data: &[u8]) -> Result<()> {
        trace!("> {op:02x}: {}", hex(data));
        self.0.send(op, data)
    }

    fn ask(&mut self, op: u8, page: u8, len: usize) -> Result<Vec<u8>> {
        let r = self.0.ask(op, page, len);
        match &r {
            Ok(d) => trace!("< {op:02x} {page:02x}: {}", hex(d)),
            Err(e) => trace!("< {op:02x} {page:02x}: error: {e}"),
        }
        r
    }

    fn read(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
        let r = self.0.read(len, into);
        trace!("< image: {len} bytes{}", r.as_ref().err().map_or(String::new(), |e| format!(", error: {e}")));
        r
    }

    fn sleep(&mut self, time: Duration) {
        self.0.sleep(time)
    }

    fn now(&self) -> Duration {
        self.0.now()
    }
}
