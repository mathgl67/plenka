// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The transfers an OpticFilm takes: control transfers for its registers,
//! bulk ones for tables and image, one interrupt byte for its buttons.

use crate::transport::{hex, pipe, Trace};
use crate::{Error, Result};
use nusb::transfer::{Bulk, ControlIn, ControlOut, ControlType, In, Interrupt, Out, Recipient};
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
        pipe::write(&mut self.bulk_out, data, BULK_TIMEOUT)
    }

    fn bulk_in(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
        pipe::read_image(&mut self.bulk_in, len, CHUNK, BULK_TIMEOUT, into)
    }

    fn interrupt(&mut self, timeout: Duration) -> Result<Option<u8>> {
        Ok(pipe::read_packet(&mut self.interrupt, timeout)?.first().copied())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::log::ExchangeLog;
    use nusb::transfer::TransferError;

    /// A bus that keeps what it is told, and answers the same each time.
    #[derive(Default)]
    struct Told {
        calls: Vec<String>,
        slept: Duration,
        unplugged: bool,
    }

    impl Told {
        fn said<T>(&mut self, call: String, answer: T) -> Result<T> {
            self.calls.push(call);
            if self.unplugged { Err(Error::Transfer(TransferError::Disconnected)) } else { Ok(answer) }
        }
    }

    impl Bus for Told {
        fn control_out(&mut self, value: u16, index: u16, data: &[u8]) -> Result<()> {
            self.said(format!("out {value:x} {index:x} {data:x?}"), ())
        }
        fn control_in(&mut self, value: u16, index: u16, len: usize) -> Result<Vec<u8>> {
            self.said(format!("in {value:x} {index:x}"), vec![0x5A; len])
        }
        fn bulk_out(&mut self, data: &[u8]) -> Result<()> {
            self.said(format!("bulk {}", data.len()), ())
        }
        fn bulk_in(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
            into.extend(vec![0xC3; len]);
            self.said(format!("image {len}"), ())
        }
        fn interrupt(&mut self, timeout: Duration) -> Result<Option<u8>> {
            self.said(format!("byte {}", timeout.as_millis()), (!timeout.is_zero()).then_some(8))
        }
        fn sleep(&mut self, time: Duration) {
            self.slept += time;
        }
        fn now(&self) -> Duration {
            self.slept
        }
    }

    /// Every transfer once; the answers, or how many failed.
    fn every_transfer(bus: &mut impl Bus) -> (Vec<u8>, usize) {
        let (mut got, mut image, mut failed) = (Vec::new(), vec![1], 0);
        let mut count = |r: Result<()>| failed += r.is_err() as usize;
        count(bus.control_out(0x83, 0, &[1, 2]));
        count(bus.control_in(0x8E, 0x22, 2).map(|d| got.extend(d)));
        count(bus.bulk_out(&[0xEE; 300]));
        count(bus.bulk_in(200, &mut image));
        count(bus.interrupt(Duration::from_millis(20)).map(|b| got.extend(b)));
        count(bus.interrupt(Duration::ZERO).map(|b| got.extend(b)));
        bus.sleep(Duration::from_secs(3));
        assert_eq!((image.len(), image[0], bus.now()), (201, 1, Duration::from_secs(3)));
        (got, failed)
    }

    #[test]
    fn traced_or_logged_the_transfers_are_the_same() {
        let mut bare = Told::default();
        assert_eq!(every_transfer(&mut bare), (vec![0x5A, 0x5A, 8], 0));
        let log = ExchangeLog::default();
        let mut logged = log.record("an OpticFilm", Told::default());
        assert_eq!(every_transfer(&mut logged), (vec![0x5A, 0x5A, 8], 0));
        assert_eq!(logged.into_inner().calls, bare.calls);
        let mut traced = Trace(Told::default());
        assert_eq!(every_transfer(&mut traced), (vec![0x5A, 0x5A, 8], 0));
        assert_eq!(traced.0.calls, bare.calls);
        let mut boxed: Box<dyn Bus> = Box::new(Told::default());
        assert_eq!(every_transfer(&mut boxed), (vec![0x5A, 0x5A, 8], 0));
        let text = log.text();
        for part in ["> 0083 0000 01 02", "< 008e 0022 5a 5a", "> 300 bytes", "< 200 bytes", "< interrupt 08"] {
            assert!(text.contains(part), "{part} in\n{text}");
        }
        assert!(!text.contains("c3") && !text.contains("ee ee"), "the image and the tables by their length\n{text}");
    }

    #[test]
    fn errors_are_passed_on_and_logged() {
        let unplugged = || Told { unplugged: true, ..Default::default() };
        let log = ExchangeLog::default();
        assert_eq!(every_transfer(&mut log.record("an OpticFilm", unplugged())), (vec![], 6));
        assert_eq!(every_transfer(&mut Trace(unplugged())), (vec![], 6));
        let text = log.text();
        for part in ["> error: USB transfer failed", "< 008e 0022 error: ", "< error, 200 bytes asked: ", "< interrupt error: "] {
            assert!(text.contains(part), "{part} in\n{text}");
        }
    }

    #[test]
    fn the_requests_of_an_8300i_are_others() {
        assert_eq!(request(super::super::PID_8300I, 0x183, 0), 0x04, "a register");
        assert_eq!(request(super::super::PID_8300I, 0x8E, 0x0122), 0x04, "a register read");
        assert_eq!(request(super::super::PID_8300I, 0x8E, 0x21), 0x0C);
        assert_eq!([0x83, 0x8E].map(|v| request(0x1422, v, 0x22)), [0xA0; 2]);
    }
}
