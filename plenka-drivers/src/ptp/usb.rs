// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The transfers of a camera (USB Still Image class): commands and data both ways
//! on two bulk endpoints, what the camera tells by itself on an interrupt one.

use super::{Error, Result};
use crate::transport::pipe;
use nusb::transfer::{Buffer, Bulk, In, Interrupt, Out, TransferError};
use nusb::{Endpoint, MaybeFuture};
use std::time::Duration;

/// What the driver needs of the camera's USB, and of the time (the tests have their own).
pub trait Bus {
    fn send(&mut self, data: &[u8]) -> Result<()>;
    /// One transfer of `max` bytes at most, whole packets: it ends with a packet not full.
    fn receive(&mut self, max: usize) -> Result<Vec<u8>>;
    /// The size of a packet.
    fn packet(&self) -> usize;
    /// The next event the camera told by itself, a whole container; none: nothing now, it is
    /// not waited for.
    fn event(&mut self) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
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

    fn event(&mut self) -> Result<Option<Vec<u8>>> {
        (**self).event()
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

    fn event(&mut self) -> Result<Option<Vec<u8>>> {
        (**self).event()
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
    /// Read for the makes whose driver asks for the events only.
    events: Option<Endpoint<Interrupt, In>>,
    /// What came of an event not whole yet.
    begun: Vec<u8>,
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
        let all = pipe::alternates(&config);
        let found = pipe::both_ways(&all, |(class, subclass, protocol)| is_ptp(class, subclass, protocol));
        let (number, from, to) = found.ok_or_else(|| Error::Protocol("no PTP interface: is the camera's USB setting on MTP/PTP?".into()))?;
        let interface = device.claim_interface(number).wait().map_err(|e| if e.kind() == nusb::ErrorKind::Busy { Error::InUse } else { e.into() })?;
        let tells = all.iter().filter(|a| a.number == number).find_map(|a| a.tells);
        let events = tells.and_then(|e| interface.endpoint(e).ok());
        Ok(UsbBus { bulk_in: interface.endpoint(from)?, bulk_out: interface.endpoint(to)?, events, begun: Vec::new(), _interface: interface })
    }
}

/// The first whole event of `begun`, taken out of it. What cannot be one is dropped.
fn first_event(begun: &mut Vec<u8>) -> Option<Vec<u8>> {
    /// A header and five parameters, as the standard has it, and some room.
    const MOST: usize = 64;
    let len = u32::from_le_bytes(*begun.first_chunk::<4>()?) as usize;
    if !(super::HEADER..=MOST).contains(&len) {
        begun.clear();
        return None;
    }
    (begun.len() >= len).then(|| begun.drain(..len).collect())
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

    fn event(&mut self) -> Result<Option<Vec<u8>>> {
        /// Asked ahead: they come in bursts.
        const AHEAD: usize = 4;
        const NOW: Duration = Duration::from_millis(1);
        let Some(events) = &mut self.events else { return Ok(None) };
        // An event may take several packets; empty ones are not waited after without end.
        for _ in 0..32 {
            if let Some(whole) = first_event(&mut self.begun) {
                return Ok(Some(whole));
            }
            while events.pending() < AHEAD {
                events.submit(Buffer::new(events.max_packet_size().max(1)));
            }
            let Some(c) = events.wait_next_complete(NOW) else { break };
            match c.status {
                Ok(()) => self.begun.extend(&c.buffer[..c.actual_len]),
                Err(TransferError::Cancelled) => break,
                Err(TransferError::Stall) => {
                    events.cancel_all();
                    while events.pending() > 0 && events.wait_next_complete(Duration::from_secs(1)).is_some() {}
                    let _ = events.clear_halt().wait();
                    self.begun.clear();
                    break;
                }
                Err(e) => return Err(told(e)),
            }
        }
        Ok(None)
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
    fn events_come_in_pieces_or_together() {
        let event = |code: u16, of: u32| super::super::container(4, code, 1, &of.to_le_bytes());
        let (a, b) = (event(0xC102, 7), event(0xC101, 8));
        let mut begun = a[..8].to_vec();
        assert_eq!(first_event(&mut begun), None);
        begun.extend([&a[8..], &b].concat());
        assert_eq!((first_event(&mut begun), first_event(&mut begun), first_event(&mut begun)), (Some(a), Some(b), None));
        // No length of an event: nothing of it can be read.
        for len in [3, 65, u32::MAX] {
            let mut begun = [&len.to_le_bytes()[..], &[0; 12]].concat();
            assert_eq!(first_event(&mut begun), None);
            assert!(begun.is_empty());
        }
    }

    #[test]
    fn a_still_image_interface_is_a_camera_s() {
        assert!(is_ptp(6, 1, 1));
        assert!(![(8, 6, 80), (6, 1, 2), (0xFF, 1, 1)].into_iter().any(|(c, s, p)| is_ptp(c, s, p)));
    }
}
