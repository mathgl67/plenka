// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Byte transport to the scanner.

use std::collections::VecDeque;
use std::time::Duration;

use nusb::transfer::{Buffer, Bulk, In, Out, TransferError};
use nusb::{Endpoint, MaybeFuture};

use crate::{Error, Result};

pub mod log;
/// The scripted transport of the tests (also with the `mock` feature).
#[cfg(any(test, feature = "mock"))]
pub mod mock;

/// A bidirectional byte pipe. ESC/I-2 sends messages as separate writes and
/// reads exact lengths.
pub trait Transport {
    fn write(&mut self, data: &[u8]) -> Result<()>;
    fn read_exact(&mut self, len: usize) -> Result<Vec<u8>>;
}

/// A transport that can discard what the device sends unasked and change
/// its timeout: what [`crate::esci::resync`] needs.
pub trait Drain: Transport {
    /// Read and discard input until the device stays quiet for `quiet`;
    /// returns the number of bytes dropped.
    fn drain(&mut self, quiet: Duration) -> Result<usize>;
    fn timeout(&self) -> Duration;
    fn set_timeout(&mut self, timeout: Duration);
}

impl Drain for UsbTransport {
    fn drain(&mut self, quiet: Duration) -> Result<usize> {
        UsbTransport::drain(self, quiet)
    }

    fn timeout(&self) -> Duration {
        UsbTransport::timeout(self)
    }

    fn set_timeout(&mut self, timeout: Duration) {
        UsbTransport::set_timeout(self, timeout)
    }
}

/// Same timeout as Epson Scan 2.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);

/// USB bulk transport.
///
/// Picks the first vendor-specific interface (class 0xFF, protocol 0xFF) that
/// has a bulk IN and a bulk OUT endpoint, like `USBInterfaceImpl::SetupInterface`.
pub struct UsbTransport {
    device: nusb::Device,
    _interface: nusb::Interface,
    ep_in: Endpoint<Bulk, In>,
    ep_out: Endpoint<Bulk, Out>,
    pending: VecDeque<u8>,
    timeout: Duration,
}

impl UsbTransport {
    pub fn open(info: &nusb::DeviceInfo) -> Result<Self> {
        let device = info.open().wait()?;
        configure(&device)?;
        let config = device
            .active_configuration()
            .map_err(|e| Error::Protocol(format!("no active configuration: {e}")))?;

        let mut found = None;
        for alt in config.interface_alt_settings() {
            if alt.class() != 0xFF || alt.protocol() != 0xFF {
                continue;
            }
            let mut ep_in = None;
            let mut ep_out = None;
            for ep in alt.endpoints() {
                if ep.transfer_type() != nusb::descriptors::TransferType::Bulk {
                    continue;
                }
                match ep.direction() {
                    nusb::transfer::Direction::In => ep_in = ep_in.or(Some(ep.address())),
                    nusb::transfer::Direction::Out => ep_out = ep_out.or(Some(ep.address())),
                }
            }
            if let (Some(i), Some(o)) = (ep_in, ep_out) {
                found = Some((alt.interface_number(), i, o));
                break;
            }
        }
        let (number, addr_in, addr_out) =
            found.ok_or_else(|| Error::Protocol("no vendor interface with bulk endpoints".into()))?;

        let interface = device.detach_and_claim_interface(number).wait()?;
        let ep_in = interface.endpoint::<Bulk, In>(addr_in)?;
        let ep_out = interface.endpoint::<Bulk, Out>(addr_out)?;
        Ok(UsbTransport {
            device,
            _interface: interface,
            ep_in,
            ep_out,
            pending: VecDeque::new(),
            timeout: DEFAULT_TIMEOUT,
        })
    }

    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Read and discard whatever the device sends until it stays quiet for
    /// `quiet` (or 512 MiB went by). Returns the number of bytes dropped.
    pub fn drain(&mut self, quiet: Duration) -> Result<usize> {
        let mut total = 0;
        loop {
            let got = self.read_some(quiet)?;
            if got.is_empty() || total > 512 << 20 {
                return Ok(total);
            }
            total += got.len();
        }
    }

    /// USB port reset. The device re-enumerates: open it again afterwards.
    pub fn reset(self) -> Result<()> {
        self.device.reset().wait()?;
        Ok(())
    }

    /// One IN transfer of up to one packet: whatever the device sends within
    /// `timeout`, possibly nothing. For probing.
    pub fn read_some(&mut self, timeout: Duration) -> Result<Vec<u8>> {
        if !self.pending.is_empty() {
            return Ok(self.pending.drain(..).collect());
        }
        let mps = self.ep_in.max_packet_size().max(1);
        let c = self.ep_in.transfer_blocking(Buffer::new(mps), timeout);
        match c.status {
            Ok(()) => Ok(c.buffer[..c.actual_len].to_vec()),
            Err(TransferError::Cancelled) => Ok(Vec::new()),
            Err(e) => Err(Error::Transfer(e)),
        }
    }
}

/// macOS leaves a device that no driver took unconfigured (just plugged in,
/// after a USB reset, or once Image Capture let it go): set its first
/// configuration, as nusb's documentation does.
pub(crate) fn configure(device: &nusb::Device) -> Result<()> {
    if device.active_configuration().is_err() {
        let value = device.configurations().next().map_or(1, |c| c.configuration_value());
        device
            .set_configuration(value)
            .wait()
            .map_err(|e| Error::Protocol(format!("the scanner is not configured, and setting configuration {value} failed: {e}")))?;
    }
    Ok(())
}

/// Wraps a transport and prints every exchange to stderr.
pub struct Trace<T>(pub T);

pub(crate) fn hex(data: &[u8]) -> String {
    let mut s: String = data.iter().take(96).map(|b| format!("{b:02x} ")).collect();
    if data.len() > 96 {
        s.push_str(&format!("... ({} bytes)", data.len()));
    }
    let ascii: String = data
        .iter()
        .take(96)
        .map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' })
        .collect();
    format!("{s} |{ascii}|")
}

impl<T: Transport> Transport for Trace<T> {
    fn write(&mut self, data: &[u8]) -> Result<()> {
        eprintln!("> {}", hex(data));
        self.0.write(data)
    }

    fn read_exact(&mut self, len: usize) -> Result<Vec<u8>> {
        let r = self.0.read_exact(len);
        match &r {
            Ok(d) => eprintln!("< {}", hex(d)),
            Err(e) => eprintln!("< error: {e}"),
        }
        r
    }
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn write(&mut self, data: &[u8]) -> Result<()> {
        (**self).write(data)
    }

    fn read_exact(&mut self, len: usize) -> Result<Vec<u8>> {
        (**self).read_exact(len)
    }
}

fn check(status: std::result::Result<(), TransferError>) -> Result<()> {
    status.map_err(Error::Transfer)
}

impl Transport for UsbTransport {
    fn write(&mut self, data: &[u8]) -> Result<()> {
        let mut buf = Buffer::new(data.len());
        buf.extend_from_slice(data);
        let c = self.ep_out.transfer_blocking(buf, self.timeout);
        if c.status == Err(TransferError::Stall) {
            let _ = self.ep_out.clear_halt().wait();
        }
        check(c.status)?;
        if c.actual_len != data.len() {
            return Err(Error::Protocol(format!("short write: {} of {} bytes", c.actual_len, data.len())));
        }
        Ok(())
    }

    fn read_exact(&mut self, len: usize) -> Result<Vec<u8>> {
        // IN transfers must be a multiple of the packet size. Ask for the
        // missing bytes rounded up, and keep any surplus for the next read.
        let mps = self.ep_in.max_packet_size().max(1);
        // A zero-length packet can end a transfer, but a device that keeps
        // sending nothing would make this loop spin.
        let mut empty = 0;
        while self.pending.len() < len {
            let want = (len - self.pending.len()).next_multiple_of(mps);
            let c = self.ep_in.transfer_blocking(Buffer::new(want), self.timeout);
            if c.status == Err(TransferError::Stall) {
                let _ = self.ep_in.clear_halt().wait();
            }
            check(c.status)?;
            if c.actual_len == 0 {
                empty += 1;
                if empty > 8 {
                    return Err(Error::Protocol(format!("device sends empty packets ({} of {len} bytes read)", self.pending.len())));
                }
                continue;
            }
            empty = 0;
            self.pending.extend(&c.buffer[..c.actual_len]);
        }
        Ok(self.pending.drain(..len).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::mock::{MockTransport, Step};
    use super::*;

    #[test]
    fn trace_passes_every_exchange_through() {
        let script = vec![Step::Write(b"\x1cF".to_vec()), Step::Read(vec![0x06, 0x80]), Step::Silence];
        let mut t: Box<dyn Transport> = Box::new(Trace(MockTransport::new(script)));
        t.write(b"\x1cF").unwrap();
        assert_eq!(t.read_exact(2).unwrap(), [0x06, 0x80]);
        assert!(t.read_exact(1).is_err(), "an error is passed on too");
    }

    #[test]
    fn traced_bytes_in_hex_and_ascii() {
        assert_eq!(hex(b"FS\x00"), "46 53 00  |FS.|");
        let long = hex(&[b'a'; 100]);
        assert!(long.contains("... (100 bytes)") && long.ends_with(&format!("|{}|", "a".repeat(96))), "{long}");
    }
}
