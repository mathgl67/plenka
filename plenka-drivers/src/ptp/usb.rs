// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The transfers of a camera (USB Still Image class): commands and data both ways
//! on two bulk endpoints.

use super::{Error, Result};
use crate::transport::pipe;
use nusb::transfer::{Buffer, Bulk, In, Out, TransferError};
use nusb::{Endpoint, MaybeFuture};
use std::time::Duration;

/// What the driver needs of the camera's USB, and of the time (the tests have their own).
pub trait Bus {
    fn send(&mut self, data: &[u8]) -> Result<()>;
    /// One transfer of `max` bytes at most, whole packets: it ends with a packet not full.
    fn receive(&mut self, max: usize) -> Result<Vec<u8>>;
    /// The size of a packet.
    fn packet(&self) -> usize;
    fn sleep(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

impl Bus for Box<dyn Bus + Send> {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        (**self).send(data)
    }

    fn receive(&mut self, max: usize) -> Result<Vec<u8>> {
        (**self).receive(max)
    }

    fn packet(&self) -> usize {
        (**self).packet()
    }

    fn sleep(&mut self, time: Duration) {
        (**self).sleep(time)
    }
}

impl<B: Bus + ?Sized> Bus for &mut B {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        (**self).send(data)
    }

    fn receive(&mut self, max: usize) -> Result<Vec<u8>> {
        (**self).receive(max)
    }

    fn packet(&self) -> usize {
        (**self).packet()
    }

    fn sleep(&mut self, time: Duration) {
        (**self).sleep(time)
    }
}

const TIMEOUT: Duration = Duration::from_secs(20);

/// The camera on USB.
pub struct UsbBus {
    _interface: nusb::Interface,
    bulk_in: Endpoint<Bulk, In>,
    bulk_out: Endpoint<Bulk, Out>,
}

/// Whether an interface is a camera's: Still Image, PTP.
pub(super) fn is_ptp(class: u8, subclass: u8, protocol: u8) -> bool {
    (class, subclass, protocol) == (6, 1, 1)
}

impl UsbBus {
    /// Never taken from the program that has it (gphoto2, the desktop's file manager).
    pub fn open(info: &nusb::DeviceInfo) -> Result<UsbBus> {
        let device = info.open().wait()?;
        crate::transport::configure(&device).map_err(|e| Error::Protocol(e.to_string()))?;
        let config = device.active_configuration().map_err(|e| Error::Protocol(format!("no active configuration: {e}")))?;
        let found = pipe::both_ways(&pipe::alternates(&config), |(class, subclass, protocol)| is_ptp(class, subclass, protocol));
        let (number, from, to) = found.ok_or_else(|| Error::Protocol("no PTP interface: is the camera's USB setting on MTP/PTP?".into()))?;
        let interface = device.claim_interface(number).wait().map_err(|e| if e.kind() == nusb::ErrorKind::Busy { Error::InUse } else { e.into() })?;
        Ok(UsbBus { bulk_in: interface.endpoint(from)?, bulk_out: interface.endpoint(to)?, _interface: interface })
    }
}

fn told(e: TransferError) -> Error {
    match e {
        TransferError::Cancelled => Error::Timeout,
        e => Error::Transfer(e),
    }
}

impl Bus for UsbBus {
    fn send(&mut self, data: &[u8]) -> Result<()> {
        // The answer is waited for before it is asked: an X-T3's was lost now and then otherwise,
        // and nothing came for the whole time.
        if self.bulk_in.pending() == 0 {
            self.bulk_in.submit(Buffer::new(self.packet()));
        }
        let c = self.bulk_out.transfer_blocking(data.to_vec().into(), TIMEOUT);
        if c.status == Err(TransferError::Stall) {
            let _ = self.bulk_out.clear_halt().wait();
        }
        c.status.map_err(told)?;
        if c.actual_len != data.len() {
            return Err(Error::Protocol(format!("short write: {} of {} bytes", c.actual_len, data.len())));
        }
        Ok(())
    }

    fn receive(&mut self, max: usize) -> Result<Vec<u8>> {
        if self.bulk_in.pending() == 0 {
            self.bulk_in.submit(Buffer::new(max));
        }
        let c = match self.bulk_in.wait_next_complete(TIMEOUT) {
            Some(c) => c,
            None => {
                self.bulk_in.cancel_all();
                self.bulk_in.wait_next_complete(Duration::from_secs(1)).ok_or(Error::Timeout)?
            }
        };
        if c.status == Err(TransferError::Stall) {
            let _ = self.bulk_in.clear_halt().wait();
        }
        c.status.map_err(told)?;
        Ok(c.buffer[..c.actual_len].to_vec())
    }

    fn packet(&self) -> usize {
        self.bulk_in.max_packet_size().max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_late_is_not_one_unplugged() {
        assert!(matches!(told(TransferError::Cancelled), Error::Timeout));
        assert!(matches!(told(TransferError::Disconnected), Error::Transfer(TransferError::Disconnected)));
    }

    #[test]
    fn a_still_image_interface_is_a_camera_s() {
        assert!(is_ptp(6, 1, 1));
        assert!(![(8, 6, 80), (6, 1, 2), (0xFF, 1, 1)].into_iter().any(|(c, s, p)| is_ptp(c, s, p)));
    }
}
