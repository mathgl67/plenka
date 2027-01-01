// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Byte transport to the scanner.

use std::collections::VecDeque;
use std::time::Duration;

use nusb::transfer::{Bulk, In, Out};
use nusb::{Endpoint, MaybeFuture};

use crate::{Error, Result};

pub mod log;
/// The scripted transport of the tests (also with the `mock` feature).
#[cfg(any(test, feature = "mock"))]
pub mod mock;
pub(crate) mod pipe;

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

        let (number, addr_in, addr_out) = pipe::both_ways(&pipe::alternates(&config), |(class, _, protocol)| (class, protocol) == (0xFF, 0xFF))
            .ok_or_else(|| Error::Protocol("no vendor interface with bulk endpoints".into()))?;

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
        pipe::drain(|| self.read_some(quiet))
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
        pipe::read_packet(&mut self.ep_in, timeout)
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
        trace!("> {}", hex(data));
        self.0.write(data)
    }

    fn read_exact(&mut self, len: usize) -> Result<Vec<u8>> {
        let r = self.0.read_exact(len);
        match &r {
            Ok(d) => trace!("< {}", hex(d)),
            Err(e) => trace!("< error: {e}"),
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

impl Transport for UsbTransport {
    fn write(&mut self, data: &[u8]) -> Result<()> {
        let sent = pipe::write(&mut self.ep_out, data, self.timeout);
        pipe::unstalled(&mut self.ep_out, sent)
    }

    fn read_exact(&mut self, len: usize) -> Result<Vec<u8>> {
        pipe::read_exact(&mut self.ep_in, &mut self.pending, len, self.timeout)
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
