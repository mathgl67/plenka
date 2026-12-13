//! Byte transport to the scanner.

use std::collections::VecDeque;
use std::time::Duration;

use nusb::transfer::{Buffer, Bulk, In, Out, TransferError};
use nusb::{Endpoint, MaybeFuture};

use crate::{Error, Result};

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

/// Wraps a transport and prints every exchange to stderr.
pub struct Trace<T>(pub T);

fn hex(data: &[u8]) -> String {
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

/// Scripted transport for tests: checks writes and plays back replies.
/// Also built with the `mock` feature, for the tests of other crates.
#[cfg(any(test, feature = "mock"))]
pub mod mock {
    use super::*;
    use crate::esci::job::{linear_table, ScanRequest};
    use crate::esci::types::{ExtIdentity, Status};
    use crate::esci::{ACK, ESC, FS, STX};

/// `FS I` reply captured from a V850 (firmware 1.11).
pub const V850_FS_I: &[u8] = b"B8\x00\x00\xc0\x12\x00\x00\x19\x00\x00\x00\x002\x00\x00`\x9f\x00\x00`\x9f\x00\x00`\xdb\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xa0n\x00\x00\xe0\xb5\x00\x00\x87\x10GT-X980         1.11\x10\x10\x00\x96\x00\x00\x80\xbb\x00\x00\x00\x00\x00\x00";

/// [`V850_FS_I`], parsed.
pub fn v850_identity() -> ExtIdentity {
    ExtIdentity::parse(V850_FS_I).unwrap()
}

    #[derive(Debug)]
    pub enum Step {
        Write(Vec<u8>),
        Read(Vec<u8>),
        /// Bytes the device sends unasked, consumed by `drain`.
        Unsolicited(Vec<u8>),
        /// The device does not answer: the read times out.
        Silence,
    }

    #[derive(Default)]
    pub struct MockTransport {
        pub script: VecDeque<Step>,
        incoming: VecDeque<u8>,
        timeout: Duration,
    }

    impl MockTransport {
        pub fn new(script: Vec<Step>) -> Self {
            MockTransport { script: script.into(), incoming: VecDeque::new(), timeout: DEFAULT_TIMEOUT }
        }

        pub fn finished(&self) -> bool {
            self.script.is_empty() && self.incoming.is_empty()
        }
    }

    impl Transport for MockTransport {
        fn write(&mut self, data: &[u8]) -> Result<()> {
            match self.script.pop_front() {
                Some(Step::Write(expected)) => {
                    assert_eq!(
                        data.escape_ascii().to_string(),
                        expected.escape_ascii().to_string(),
                        "unexpected write"
                    );
                    Ok(())
                }
                other => panic!("unexpected write {:?}, script has {other:?}", data.escape_ascii().to_string()),
            }
        }

        fn read_exact(&mut self, len: usize) -> Result<Vec<u8>> {
            while self.incoming.len() < len {
                match self.script.pop_front() {
                    Some(Step::Read(d)) => self.incoming.extend(d),
                    Some(Step::Silence) => return Err(Error::Protocol("timeout".into())),
                    other => panic!("read of {len} bytes, script has {other:?}"),
                }
            }
            Ok(self.incoming.drain(..len).collect())
        }
    }

    impl Drain for MockTransport {
        fn drain(&mut self, _quiet: Duration) -> Result<usize> {
            let mut n = self.incoming.len();
            self.incoming.clear();
            while let Some(Step::Unsolicited(_)) = self.script.front() {
                let Some(Step::Unsolicited(d)) = self.script.pop_front() else { unreachable!() };
                n += d.len();
            }
            Ok(n)
        }

        fn timeout(&self) -> Duration {
            self.timeout
        }

        fn set_timeout(&mut self, timeout: Duration) {
            self.timeout = timeout;
        }
    }

    /// The exchanges of one `scan_image` call for `req` on a V850, the
    /// scanner accepting the parameters and sending `image` in blocks of
    /// `block` bytes.
    pub fn scan_image_script(req: &ScanRequest, image: &[u8], block: usize) -> Vec<Step> {
        use Step::*;
        let p = req.to_parameters(&v850_identity()).unwrap();
        let mut s = vec![
            Write(vec![FS, b'I']),
            Read(V850_FS_I.to_vec()),
            Write(vec![FS, b'F']),
            Read(vec![0; Status::SIZE]),
            Write(vec![ESC, b'e']),
            Read(vec![ACK]),
            Write(vec![p.option_control]),
            Read(vec![ACK]),
        ];
        if let Some(g) = req.table_gain {
            for ch in *b"RGB" {
                let mut param = vec![ch];
                param.extend_from_slice(&linear_table(g));
                s.extend([Write(vec![ESC, b'z']), Read(vec![ACK]), Write(param), Read(vec![ACK])]);
            }
        }
        s.extend([
            Write(vec![FS, b'W']),
            Read(vec![ACK]),
            Write(p.to_bytes().to_vec()),
            Read(vec![ACK]),
            Write(vec![FS, b'S']),
            Read(p.to_bytes().to_vec()),
            Write(vec![FS, b'G']),
        ]);
        let blocks: Vec<&[u8]> = image.chunks(block).collect();
        let mut info = vec![STX, 0];
        for v in [block, blocks.len() - 1, blocks.last().unwrap().len()] {
            info.extend_from_slice(&(v as u32).to_le_bytes());
        }
        s.push(Read(info));
        for (i, b) in blocks.iter().enumerate() {
            s.push(Read([b, &[0u8][..]].concat()));
            if i + 1 < blocks.len() {
                s.push(Write(vec![ACK]));
            }
        }
        s
    }

    /// The exchanges of one `scan_ice` call for `req` on a V850: the
    /// visible pass sending `rgb`, `ESC #`, the infrared pass in `ir_color`
    /// sending `ir`.
    pub fn scan_ice_script(req: &ScanRequest, ir_color: crate::esci::job::ColorFormat, rgb: &[u8], ir: &[u8], block: usize) -> Vec<Step> {
        use crate::esci::job::IcePass;
        use Step::*;
        let rgb_req = ScanRequest { ice: Some(IcePass::Rgb), ..req.clone() };
        let ir_req = ScanRequest { ice: Some(IcePass::Infrared), color: ir_color, samples: 1, ..req.clone() };
        let set = rgb_req.to_parameters(&v850_identity()).unwrap().to_bytes();
        let mut s = scan_image_script(&rgb_req, rgb, block);
        s.extend([
            Write(vec![FS, b'S']),
            Read(set.to_vec()),
            Write(vec![ESC, b'#']),
            Read(vec![ACK]),
            Write(crate::esci::types::dice_encrypt(&set[..32])),
            Read(vec![ACK]),
        ]);
        s.extend(scan_image_script(&ir_req, ir, block));
        s
    }
}
