// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from Epson Scan 2, Copyright (C) SEIKO EPSON Corporation (LGPL-2.1).

//! Legacy ESC/I command layer with `FS` extended commands (port of
//! `CESCICommand`). Used by the Perfection V700/V750/V800/V850 and other
//! level B7/B8 scanners.
//!
//! Commands are a control byte (`ESC` or `FS`) followed by a letter. Replies
//! take one of four forms:
//!
//! 1. nothing;
//! 2. a fixed-size structure (`FS I`, `FS F`, `FS S`, `FS G`);
//!    or a single ACK/NAK byte;
//! 3. a 4-byte info block (`STX`, status, u16 length) and a data block
//!    (`ESC I`, `ESC f`, `ESC i`, `ESC q`, `ESC !`);
//! 4. ACK, then the host sends a parameter block, then a reply
//!    (`FS W`, `ESC e`, `ESC p`, `ESC z`, `ESC m`, `ESC #`).

pub mod job;
pub mod types;

use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::transport::Transport;
use crate::{Error, Result};
pub use types::*;

pub const ESC: u8 = 0x1B;
pub const FS: u8 = 0x1C;
pub const STX: u8 = 0x02;
pub const ACK: u8 = 0x06;
pub const NAK: u8 = 0x15;
pub const BUSY: u8 = 0x07;
pub const EOT: u8 = 0x04;
pub const CAN: u8 = 0x18;

/// Command letters (from `ESCICommand.h`).
pub mod cmd {
    pub const IDENTITY: u8 = b'I';
    pub const STATUS: u8 = b'F';
    pub const START_SCANNING: u8 = b'G';
    pub const HW_PROPERTY: u8 = b'i';
    pub const EXT_STATUS: u8 = b'f';
    pub const BUTTON_STATUS: u8 = b'!';
    pub const SET_SCANNING_PARAMETERS: u8 = b'W';
    pub const GET_SCANNING_PARAMETERS: u8 = b'S';
    pub const SET_GAMMA_TABLE: u8 = b'z';
    pub const SET_COLOR_MATRIX: u8 = b'm';
    pub const SET_OPTION_UNIT: u8 = b'e';
    pub const SET_FOCUS: u8 = b'p';
    pub const GET_FOCUS: u8 = b'q';
    pub const CANCEL_WARMUP: u8 = b'w';
    pub const INITIALIZE: u8 = b'@';
    pub const CAPTURE: u8 = b'(';
    pub const RELEASE: u8 = b')';
    pub const USE_DICE: u8 = b'#';
}

/// Replies to `ESC (` / `ESC )`.
pub mod capture_reply {
    pub const SUCCESS: u8 = 0x80;
    pub const NAK: u8 = 0x15;
    pub const NOT_READY: u8 = 0x40;
    pub const NO_PERMISSION: u8 = 0xC0;
}

/// What happened to a scan started with [`Esci::scan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanEnd {
    Complete,
    /// Cancelled by the scanner (its cancel button) or by the sink.
    Cancelled,
}

/// Where the time of a pass went, on the computer's clock.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PassTimes {
    /// The settings sent, before the scan starts.
    pub setup: Duration,
    /// From the start asked to the first block: the lamp, the carriage.
    pub wait: Duration,
    /// Waiting for the blocks after the first.
    pub transfer: Duration,
    /// The computer's own: from each block received to its ACK sent. The
    /// scanner stops when its memory is full: this should stay small.
    pub host: Duration,
}

/// An ESC/I session over a transport.
pub struct Esci<T: Transport> {
    transport: T,
    /// How long to wait for the lamp to warm up before giving up.
    pub warmup_timeout: Duration,
    /// How often to poll the status while the lamp warms up.
    pub warmup_poll: Duration,
    /// Ignore the cancel bit of the image blocks' status: some scanners
    /// set it on their own (`Model::false_cancel`). The sink still cancels.
    pub ignore_cancel: bool,
    /// The times of the scan under way, then of the passes finished.
    times: PassTimes,
    passes: Vec<PassTimes>,
}

impl<T: Transport> Esci<T> {
    pub fn new(transport: T) -> Self {
        Esci { transport, warmup_timeout: Duration::from_secs(60), warmup_poll: Duration::from_secs(1), ignore_cancel: false, times: PassTimes::default(), passes: Vec::new() }
    }

    pub fn into_inner(self) -> T {
        self.transport
    }

    /// The times of the passes completed since they were last taken.
    pub fn take_times(&mut self) -> Vec<PassTimes> {
        std::mem::take(&mut self.passes)
    }

    // -- the four command forms -------------------------------------------

    /// Form 1: send a command, read nothing.
    fn send(&mut self, control: u8, command: Option<u8>) -> Result<()> {
        match command {
            Some(c) => self.transport.write(&[control, c]),
            None => self.transport.write(&[control]),
        }
    }

    /// Form 2: send a command, read a fixed-size reply.
    fn send_read(&mut self, control: u8, command: Option<u8>, len: usize) -> Result<Vec<u8>> {
        self.send(control, command)?;
        self.transport.read_exact(len)
    }

    /// Form 2A: send a command, read a one-byte answer.
    fn send_ack(&mut self, control: u8, command: Option<u8>) -> Result<u8> {
        Ok(self.send_read(control, command, 1)?[0])
    }

    /// Form 3: send a command, read an info block and its data block.
    fn send_block(&mut self, control: u8, command: u8) -> Result<(u8, Vec<u8>)> {
        // A refusal is a lone NAK: read one byte, then the rest, rather than
        // wait for a header that does not come.
        let mut info = self.send_read(control, Some(command), 1)?;
        if info[0] == NAK {
            return Err(Error::Refused { command: command_name(control, command), reply: NAK });
        }
        info.extend(self.transport.read_exact(3)?);
        if info[0] != STX {
            return Err(Error::Protocol(format!(
                "{} {} reply starts with {:#04x}, expected STX",
                control_name(control),
                command as char,
                info[0]
            )));
        }
        let len = u16::from_le_bytes([info[2], info[3]]) as usize;
        let data = self.transport.read_exact(len)?;
        Ok((info[1], data))
    }

    /// Form 4: send a command, expect ACK, send parameters, read a reply.
    fn send_param(&mut self, control: u8, command: u8, param: &[u8], reply_len: usize) -> Result<Vec<u8>> {
        let ack = self.send_ack(control, Some(command))?;
        if ack != ACK {
            return Err(Error::Refused { command: command_name(control, command), reply: ack });
        }
        self.transport.write(param)?;
        self.transport.read_exact(reply_len)
    }

    /// Form 4A: like form 4 with a one-byte answer that must be ACK.
    fn send_param_ack(&mut self, control: u8, command: u8, param: &[u8]) -> Result<()> {
        let reply = self.send_param(control, command, param, 1)?[0];
        if reply != ACK {
            return Err(Error::Refused { command: command_name(control, command), reply });
        }
        Ok(())
    }

    fn expect_ack(&mut self, control: u8, command: Option<u8>) -> Result<()> {
        let reply = self.send_ack(control, command)?;
        if reply != ACK {
            let name = match command {
                Some(c) => command_name(control, c),
                None => control_name(control).to_string(),
            };
            return Err(Error::Refused { command: name, reply });
        }
        Ok(())
    }

    // -- queries -----------------------------------------------------------

    /// `ESC I`: command level and resolution list.
    pub fn identity(&mut self) -> Result<Identity> {
        let (_, data) = self.send_block(ESC, cmd::IDENTITY)?;
        Identity::parse(&data)
    }

    /// `FS I`: basic resolution, areas, product name, firmware version.
    pub fn extended_identity(&mut self) -> Result<ExtIdentity> {
        let data = self.send_read(FS, Some(cmd::IDENTITY), ExtIdentity::SIZE)?;
        ExtIdentity::parse(&data)
    }

    /// `FS F`: status of the main unit, ADF and transparency unit.
    pub fn status(&mut self) -> Result<Status> {
        let data = self.send_read(FS, Some(cmd::STATUS), Status::SIZE)?;
        Status::parse(&data)
    }

    /// `ESC f`: extended status.
    pub fn extended_status(&mut self) -> Result<ExtStatus> {
        let (status, data) = self.send_block(ESC, cmd::EXT_STATUS)?;
        check_info_status(status)?;
        ExtStatus::parse(&data)
    }

    /// `ESC i`: hardware property (only meaningful on "dumb" scanners).
    pub fn hw_property(&mut self) -> Result<HwProperty> {
        let (_, data) = self.send_block(ESC, cmd::HW_PROPERTY)?;
        HwProperty::parse(&data)
    }

    /// `FS S`: the scanning parameters currently set.
    pub fn scanning_parameters(&mut self) -> Result<ScanParameters> {
        let data = self.send_read(FS, Some(cmd::GET_SCANNING_PARAMETERS), ScanParameters::SIZE)?;
        ScanParameters::parse(&data)
    }

    /// `ESC q`: current focus position.
    pub fn focus(&mut self) -> Result<u8> {
        let (status, data) = self.send_block(ESC, cmd::GET_FOCUS)?;
        check_info_status(status)?;
        match data.as_slice() {
            [0, position, ..] => Ok(*position),
            [error, ..] => Err(Error::Protocol(format!("focus error {error:#04x}"))),
            [] => Err(Error::Protocol("empty focus reply".into())),
        }
    }

    /// `ESC !`: push-button status.
    pub fn button_status(&mut self) -> Result<u8> {
        let (_, data) = self.send_block(ESC, cmd::BUTTON_STATUS)?;
        data.first().copied().ok_or_else(|| Error::Protocol("empty button reply".into()))
    }

    // -- settings ----------------------------------------------------------

    /// `ESC @`: reset the scanner to its defaults.
    pub fn initialize(&mut self) -> Result<()> {
        self.expect_ack(ESC, Some(cmd::INITIALIZE))
    }

    /// `FS W`: set all scanning parameters.
    pub fn set_scanning_parameters(&mut self, p: &ScanParameters) -> Result<()> {
        self.send_param_ack(FS, cmd::SET_SCANNING_PARAMETERS, &p.to_bytes())
    }

    /// `ESC e`: select the option unit (see [`option_control`]).
    pub fn set_option_unit(&mut self, option: u8) -> Result<()> {
        self.send_param_ack(ESC, cmd::SET_OPTION_UNIT, &[option])
    }

    /// `ESC p`: set the focus position (see [`focus`]).
    pub fn set_focus(&mut self, position: u8) -> Result<()> {
        self.send_param_ack(ESC, cmd::SET_FOCUS, &[position])
    }

    /// `ESC z`: download a 256-entry gamma table for one channel.
    pub fn set_gamma_table(&mut self, channel: u8, table: &[u8; 256]) -> Result<()> {
        let mut param = Vec::with_capacity(257);
        param.push(channel);
        param.extend_from_slice(table);
        self.send_param_ack(ESC, cmd::SET_GAMMA_TABLE, &param)
    }

    /// `ESC m`: download a color correction matrix, already encoded in
    /// the scanner's order (sign-magnitude bytes, scale 32).
    pub fn set_color_matrix_raw(&mut self, encoded: &[u8; 9]) -> Result<()> {
        self.send_param_ack(ESC, cmd::SET_COLOR_MATRIX, encoded)
    }

    /// `ESC #`: unlock Digital ICE for the parameters currently set.
    pub fn use_dice(&mut self) -> Result<()> {
        let params = self.scanning_parameters()?.to_bytes();
        let encrypted = dice_encrypt(&params[..32]);
        self.send_param_ack(ESC, cmd::USE_DICE, &encrypted)
    }

    /// `ESC (`: reserve the scanner. Returns false if the scanner does not
    /// support reservation (NAK).
    pub fn capture(&mut self) -> Result<bool> {
        match self.send_ack(ESC, Some(cmd::CAPTURE))? {
            capture_reply::SUCCESS => Ok(true),
            capture_reply::NOT_READY => Err(Error::DeviceInUse),
            _ => Ok(false),
        }
    }

    /// `ESC )`: release a reservation made with [`Self::capture`].
    pub fn release(&mut self) -> Result<()> {
        match self.send_ack(ESC, Some(cmd::RELEASE))? {
            capture_reply::SUCCESS => Ok(()),
            reply => Err(Error::Refused { command: command_name(ESC, cmd::RELEASE), reply }),
        }
    }

    // -- scanning ----------------------------------------------------------

    /// Wait while the lamp warms up (polls `FS F` every `warmup_poll`).
    pub fn wait_warmup(&mut self) -> Result<()> {
        let start = Instant::now();
        while self.status()?.is_warming_up() {
            if start.elapsed() > self.warmup_timeout {
                return Err(Error::Protocol("lamp warm-up timed out".into()));
            }
            sleep(self.warmup_poll);
        }
        Ok(())
    }

    /// `FS G`: start scanning with the parameters set. Retries once after
    /// warm-up, like `RequestStartScanning`.
    pub fn start_scanning(&mut self) -> Result<ImageInfo> {
        let mut info = ImageInfo::parse(&self.send_read(FS, Some(cmd::START_SCANNING), ImageInfo::SIZE)?)?;
        if info.status & info_status::FATAL != 0 {
            let status = self.status()?;
            match status.error() {
                Some(StatusError::Busy) | None => {}
                Some(e) => return Err(Error::Scanner(e)),
            }
            self.wait_warmup()?;
            info = ImageInfo::parse(&self.send_read(FS, Some(cmd::START_SCANNING), ImageInfo::SIZE)?)?;
        }
        check_info_status(info.status)?;
        Ok(info)
    }

    /// Read one image block and its trailing status byte.
    pub fn read_block(&mut self, len: u32) -> Result<(Vec<u8>, u8)> {
        let mut data = self.transport.read_exact(len as usize + 1)?;
        let status = data.pop().unwrap();
        Ok((data, status))
    }

    /// `CAN`: abort the transfer.
    pub fn cancel(&mut self) -> Result<()> {
        self.expect_ack(CAN, None)
    }

    /// `EOT`: end the transfer early (ADF paper end).
    pub fn end_transmission(&mut self) -> Result<()> {
        self.expect_ack(EOT, None)
    }

    /// Run a whole scan with the parameters already set: start, then read
    /// every block and hand it to `sink`. Port of `RequestScanToImage`.
    ///
    /// `sink` returns `false` to cancel. On error the scanner is reset
    /// with `ESC @`, after a `CAN` if it was waiting for a block's ACK (it
    /// ignores other commands then).
    pub fn scan(&mut self, sink: impl FnMut(&[u8]) -> Result<bool>) -> Result<ScanEnd> {
        self.scan_within(u64::MAX, sink)
    }

    /// [`Self::scan`], refused when the scanner announces more than `most`
    /// bytes, or blocks without any.
    pub(crate) fn scan_within(&mut self, most: u64, mut sink: impl FnMut(&[u8]) -> Result<bool>) -> Result<ScanEnd> {
        let mut awaiting_ack = false;
        let mut times = PassTimes::default();
        let result = (|| {
            let mut asked = Instant::now();
            let info = self.start_scanning()?;
            if info.total_bytes() > most || (info.block_size == 0 && info.last_block_index > 0) {
                return Err(Error::Protocol(format!("the scanner announces {} blocks of {} bytes and one of {}", info.last_block_index, info.block_size, info.last_block_size)));
            }
            let mut index = 0u32;
            loop {
                let last = index == info.last_block_index;
                let len = if last { info.last_block_size } else { info.block_size };
                let (data, status) = self.read_block(len)?;
                let received = Instant::now();
                *(if index == 0 { &mut times.wait } else { &mut times.transfer }) += received - asked;
                if status & block_status::FATAL != 0 {
                    let s = self.status()?;
                    return Err(s.error().map_or(Error::Protocol("fatal error during scan".into()), Error::Scanner));
                }
                awaiting_ack = !last;
                let keep_going = sink(&data)?;
                let button = status & block_status::CANCEL != 0 && !self.ignore_cancel;
                if button || !keep_going {
                    if !last {
                        awaiting_ack = false;
                        self.cancel()?;
                    }
                    return Ok(ScanEnd::Cancelled);
                }
                if last {
                    times.host += received.elapsed();
                    return Ok(ScanEnd::Complete);
                }
                self.transport.write(&[ACK])?;
                asked = Instant::now();
                times.host += asked - received;
                awaiting_ack = false;
                index += 1;
            }
        })();
        if result.is_err() {
            if awaiting_ack {
                let _ = self.cancel();
            }
            let _ = self.initialize();
        }
        self.times = times;
        result
    }
}

fn check_info_status(status: u8) -> Result<()> {
    if status & info_status::NOT_READY != 0 {
        return Err(Error::Busy);
    }
    if status & info_status::FATAL != 0 {
        return Err(Error::Protocol("scanner reports a fatal error".into()));
    }
    Ok(())
}

fn control_name(control: u8) -> &'static str {
    match control {
        ESC => "ESC",
        FS => "FS",
        CAN => "CAN",
        EOT => "EOT",
        _ => "?",
    }
}

fn command_name(control: u8, command: u8) -> String {
    format!("{} {}", control_name(control), command as char)
}

/// How [`resync`] found the scanner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resync {
    /// It answered straight away.
    Clean,
    /// It was left mid-exchange (an interrupted scan, another program):
    /// `drained` bytes were discarded and a `CAN` sent.
    Recovered { drained: usize },
}

/// Bring a scanner left in an unknown state back to answering commands.
///
/// An interrupted scan leaves the scanner sending a data block or waiting
/// for its ACK, and it ignores new commands. This discards pending input,
/// sends `CAN` (which ends a transfer, like Epson's cancel) and checks
/// with `FS F`, all with short timeouts. Fails if it still does not
/// answer: a USB reset is the next step.
pub fn resync<T: crate::transport::Drain>(t: &mut T) -> Result<Resync> {
    let saved = t.timeout();
    t.set_timeout(Duration::from_secs(3));
    // A scanner without the FS commands (ESC/I below level B7) answers
    // FS F with a lone NAK: read one byte, then the rest.
    let probe = |t: &mut T| -> Result<()> {
        t.write(&[FS, cmd::STATUS])?;
        let first = t.read_exact(1)?;
        match t.read_exact(Status::SIZE - 1) {
            Ok(rest) => Status::parse(&[first, rest].concat()).map(|_| ()),
            Err(_) if first[0] == NAK => Err(Error::Refused { command: command_name(FS, cmd::STATUS), reply: NAK }),
            Err(e) => Err(e),
        }
    };
    let result = (|| {
        let mut drained = t.drain(Duration::from_millis(300))?;
        if drained == 0 && probe(t).is_ok() {
            return Ok(Resync::Clean);
        }
        drained += t.drain(Duration::from_millis(300))?;
        t.write(&[CAN])?;
        drained += t.drain(Duration::from_millis(500))?;
        probe(t).map(|_| Resync::Recovered { drained })
    })();
    t.set_timeout(saved);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::mock::{MockTransport, Step::*};

    fn info_block(status: u8, data: &[u8]) -> Vec<u8> {
        let mut v = vec![STX, status];
        v.extend_from_slice(&(data.len() as u16).to_le_bytes());
        v
    }

    #[test]
    fn identity_uses_info_block() {
        let data = b"B8R2\x00A@j@\x92";
        let mut s = Esci::new(MockTransport::new(vec![
            Write(vec![ESC, b'I']),
            Read(info_block(0, data)),
            Read(data.to_vec()),
        ]));
        let id = s.identity().unwrap();
        assert_eq!(id.resolutions, vec![50]);
        assert!(s.into_inner().finished());
    }

    #[test]
    fn set_parameters_handshake() {
        let p = ScanParameters { x_resolution: 300, y_resolution: 300, ..Default::default() };
        let mut s = Esci::new(MockTransport::new(vec![
            Write(vec![FS, b'W']),
            Read(vec![ACK]),
            Write(p.to_bytes().to_vec()),
            Read(vec![ACK]),
        ]));
        s.set_scanning_parameters(&p).unwrap();
        assert!(s.into_inner().finished());
    }

    #[test]
    fn refused_parameters() {
        let mut s = Esci::new(MockTransport::new(vec![
            Write(vec![ESC, b'e']),
            Read(vec![ACK]),
            Write(vec![1]),
            Read(vec![NAK]),
        ]));
        assert!(matches!(s.set_option_unit(1), Err(Error::Refused { reply: NAK, .. })));
    }

    fn image_info(block: u32, last_index: u32, last: u32) -> Vec<u8> {
        let mut v = vec![STX, 0];
        for x in [block, last_index, last] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        v
    }

    #[test]
    fn scan_reads_blocks_and_acks() {
        let mut s = Esci::new(MockTransport::new(vec![
            Write(vec![FS, b'G']),
            Read(image_info(4, 2, 2)),
            Read(b"aaaa\x00".to_vec()),
            Write(vec![ACK]),
            Read(b"bbbb\x00".to_vec()),
            Write(vec![ACK]),
            Read(b"cc\x00".to_vec()),
        ]));
        let mut image = Vec::new();
        let end = s
            .scan(|d| {
                image.extend_from_slice(d);
                Ok(true)
            })
            .unwrap();
        assert_eq!(end, ScanEnd::Complete);
        assert_eq!(image, b"aaaabbbbcc");
        assert!(s.into_inner().finished());
    }

    #[test]
    fn scan_cancelled_by_button() {
        let mut s = Esci::new(MockTransport::new(vec![
            Write(vec![FS, b'G']),
            Read(image_info(4, 2, 2)),
            Read(vec![b'a', b'a', b'a', b'a', block_status::CANCEL]),
            Write(vec![CAN]),
            Read(vec![ACK]),
        ]));
        assert_eq!(s.scan(|_| Ok(true)).unwrap(), ScanEnd::Cancelled);
        assert!(s.into_inner().finished());
    }

    #[test]
    fn resync_clean_and_mid_transfer() {
        use crate::transport::Drain;
        let status = || Read(vec![0; Status::SIZE]);
        let mut t = MockTransport::new(vec![Write(vec![FS, b'F']), status()]);
        assert_eq!(resync(&mut t).unwrap(), Resync::Clean);
        assert!(t.finished());
        assert_eq!(t.timeout(), crate::transport::DEFAULT_TIMEOUT, "timeout restored");

        // Left mid-block: the rest of the block comes, so CAN right away.
        let mut t = MockTransport::new(vec![
            Unsolicited(vec![7; 100]),
            Write(vec![CAN]),
            Unsolicited(vec![ACK]),
            Write(vec![FS, b'F']),
            status(),
        ]);
        assert_eq!(resync(&mut t).unwrap(), Resync::Recovered { drained: 101 });
        assert!(t.finished());

        // Waiting for an ACK (nothing comes, FS F is ignored): CAN.
        let mut t = MockTransport::new(vec![
            Write(vec![FS, b'F']),
            Silence,
            Write(vec![CAN]),
            Unsolicited(vec![ACK]),
            Write(vec![FS, b'F']),
            status(),
        ]);
        assert_eq!(resync(&mut t).unwrap(), Resync::Recovered { drained: 1 });
        assert!(t.finished());

        // Still silent after CAN: an error, for the caller to reset USB.
        let mut t = MockTransport::new(vec![Write(vec![FS, b'F']), Silence, Write(vec![CAN]), Write(vec![FS, b'F']), Silence]);
        assert!(resync(&mut t).is_err());

        // A lone NAK, before and after CAN: no FS commands.
        let mut t = MockTransport::new(vec![
            Write(vec![FS, b'F']),
            Read(vec![NAK]),
            Silence,
            Write(vec![CAN]),
            Write(vec![FS, b'F']),
            Read(vec![NAK]),
            Silence,
        ]);
        assert!(matches!(resync(&mut t), Err(Error::Refused { reply: NAK, .. })));
        assert!(t.finished());
        // A status that starts with 0x15 is still a status.
        let mut t = MockTransport::new(vec![Write(vec![FS, b'F']), Read(vec![NAK]), Read(vec![0; Status::SIZE - 1])]);
        assert_eq!(resync(&mut t).unwrap(), Resync::Clean);
    }

    /// The Perfection 1650's status, 0x12 on `FS G` and on every block:
    /// a cancel for the other scanners, nothing with `ignore_cancel`.
    #[test]
    fn a_false_cancel_bit_is_ignored() {
        let start = || {
            let mut info = image_info(4, 1, 2);
            info[1] = 0x12;
            vec![Write(vec![FS, b'G']), Read(info), Read(b"aaaa\x12".to_vec())]
        };
        let cancelled = || {
            let mut s = start();
            s.extend([Write(vec![CAN]), Read(vec![ACK])]);
            s
        };
        let session = |script: Vec<crate::transport::mock::Step>, ignore: bool| {
            let mut s = Esci::new(MockTransport::new(script));
            s.ignore_cancel = ignore;
            s
        };
        let mut whole = start();
        whole.extend([Write(vec![ACK]), Read(b"bb\x12".to_vec())]);
        let mut s = session(whole, true);
        let mut image = Vec::new();
        let end = s.scan(|d| {
            image.extend_from_slice(d);
            Ok(true)
        });
        assert_eq!((end.unwrap(), &image[..]), (ScanEnd::Complete, &b"aaaabb"[..]));
        assert!(s.into_inner().finished());

        assert_eq!(session(cancelled(), false).scan(|_| Ok(true)).unwrap(), ScanEnd::Cancelled);
        // The user's own cancel, and a fatal error, still stop it.
        assert_eq!(session(cancelled(), true).scan(|_| Ok(false)).unwrap(), ScanEnd::Cancelled);
        let mut fatal = start();
        fatal.pop();
        fatal.extend([Read(b"aaaa\x92".to_vec()), Write(vec![FS, b'F']), Read(vec![0; Status::SIZE]), Write(vec![ESC, b'@']), Read(vec![ACK])]);
        assert!(session(fatal, true).scan(|_| Ok(true)).is_err());
    }

    #[test]
    fn scan_cancelled_by_sink() {
        let mut s = Esci::new(MockTransport::new(vec![
            Write(vec![FS, b'G']),
            Read(image_info(4, 2, 2)),
            Read(b"aaaa\x00".to_vec()),
            Write(vec![CAN]),
            Read(vec![ACK]),
        ]));
        assert_eq!(s.scan(|_| Ok(false)).unwrap(), ScanEnd::Cancelled);
        assert!(s.into_inner().finished());
    }

    #[test]
    fn sink_error_cancels_then_resets() {
        // The scanner waits for the block's ACK: CAN first, then ESC @.
        let mut s = Esci::new(MockTransport::new(vec![
            Write(vec![FS, b'G']),
            Read(image_info(4, 2, 2)),
            Read(b"aaaa\x00".to_vec()),
            Write(vec![CAN]),
            Read(vec![ACK]),
            Write(vec![ESC, b'@']),
            Read(vec![ACK]),
        ]));
        let r = s.scan(|_| Err(Error::Invalid("disk full".into())));
        assert!(matches!(r, Err(Error::Invalid(_))));
        assert!(s.into_inner().finished());
    }

    #[test]
    fn fatal_block_reports_the_status_error() {
        let mut status = [0u8; Status::SIZE];
        status[2] = tpu_status::COVER_OPEN;
        let mut seen = 0;
        let mut s = Esci::new(MockTransport::new(vec![
            Write(vec![FS, b'G']),
            Read(image_info(4, 2, 2)),
            Read(vec![b'a', b'a', b'a', b'a', block_status::FATAL]),
            Write(vec![FS, b'F']),
            Read(status.to_vec()),
            Write(vec![ESC, b'@']),
            Read(vec![ACK]),
        ]));
        let r = s.scan(|_| {
            seen += 1;
            Ok(true)
        });
        assert!(matches!(r, Err(Error::Scanner(StatusError::TpuCoverOpen))), "{r:?}");
        assert_eq!(seen, 0, "the data of a failed block is not used");
        assert!(s.into_inner().finished());
    }

    #[test]
    fn start_reports_a_status_error() {
        let mut fatal = image_info(4, 0, 4);
        fatal[1] = info_status::FATAL;
        let mut open = [0u8; Status::SIZE];
        open[2] = tpu_status::COVER_OPEN;
        let mut s = Esci::new(MockTransport::new(vec![Write(vec![FS, b'G']), Read(fatal), Write(vec![FS, b'F']), Read(open.to_vec())]));
        assert!(matches!(s.start_scanning(), Err(Error::Scanner(StatusError::TpuCoverOpen))));
        assert!(s.into_inner().finished());
    }

    #[test]
    fn warm_up_times_out() {
        let mut warm = [0u8; Status::SIZE];
        warm[0] = main_status::WARMING_UP;
        let mut s = Esci::new(MockTransport::new(vec![Write(vec![FS, b'F']), Read(warm.to_vec())]));
        s.warmup_timeout = Duration::ZERO;
        assert!(s.wait_warmup().unwrap_err().to_string().contains("warm-up timed out"));
    }

    #[test]
    fn info_block_must_start_with_stx() {
        let mut s = Esci::new(MockTransport::new(vec![Write(vec![ESC, b'I']), Read(vec![ACK, 0, 0, 0])]));
        let e = s.identity().unwrap_err().to_string();
        assert!(e.contains("ESC I") && e.contains("expected STX"), "{e}");
        // A lone NAK is a refusal: nothing more is waited for.
        let mut s = Esci::new(MockTransport::new(vec![Write(vec![ESC, b'I']), Read(vec![NAK])]));
        assert!(matches!(s.identity(), Err(Error::Refused { reply: NAK, .. })));
    }

    #[test]
    fn focus_replies() {
        let focus = |status: u8, data: &[u8]| {
            let mut s = Esci::new(MockTransport::new(vec![Write(vec![ESC, b'q']), Read(info_block(status, data)), Read(data.to_vec())]));
            s.focus()
        };
        assert_eq!(focus(0, &[0, 0x59]).unwrap(), 0x59);
        assert!(focus(0, &[3, 0]).unwrap_err().to_string().contains("focus error 0x03"));
        assert!(focus(0, &[]).is_err());
        assert!(matches!(focus(info_status::NOT_READY, &[0, 0x40]), Err(Error::Busy)));
    }

    #[test]
    fn extended_status() {
        let mut data = vec![0u8; ExtStatus::SIZE];
        data[0] = 0x80;
        data[6] = tpu_status::INSTALLED;
        data[7..9].copy_from_slice(&1234u16.to_le_bytes());
        data[26..33].copy_from_slice(b"GT-X980");
        let mut s = Esci::new(MockTransport::new(vec![Write(vec![ESC, b'f']), Read(info_block(0, &data)), Read(data.clone())]));
        let es = s.extended_status().unwrap();
        assert_eq!((es.status, es.tpu_status, es.tpu_size.0, es.product_name.as_str()), (0x80, tpu_status::INSTALLED, 1234, "GT-X980"));
        assert!(ExtStatus::parse(&data[..41]).is_err());
    }

    /// The one-byte commands: what each answer means.
    #[test]
    fn capture_release_button_and_refusals() {
        let one = |command: Vec<u8>, reply: u8| Esci::new(MockTransport::new(vec![Write(command), Read(vec![reply])]));
        assert!(one(vec![ESC, b'('], capture_reply::SUCCESS).capture().unwrap());
        assert!(!one(vec![ESC, b'('], capture_reply::NO_PERMISSION).capture().unwrap());
        assert!(matches!(one(vec![ESC, b'('], capture_reply::NOT_READY).capture(), Err(Error::DeviceInUse)));
        one(vec![ESC, b')'], capture_reply::SUCCESS).release().unwrap();
        assert!(one(vec![ESC, b')'], NAK).release().unwrap_err().to_string().contains("ESC ) refused"));
        one(vec![EOT], ACK).end_transmission().unwrap();
        assert!(one(vec![EOT], NAK).end_transmission().unwrap_err().to_string().contains("EOT refused"));
        assert!(one(vec![ESC, b'@'], NAK).initialize().unwrap_err().to_string().contains("ESC @ refused"));
        assert_eq!((control_name(FS), control_name(CAN), control_name(0x99)), ("FS", "CAN", "?"));

        let block = |command: u8, data: &[u8]| Esci::new(MockTransport::new(vec![Write(vec![ESC, command]), Read(info_block(0, data)), Read(data.to_vec())]));
        assert_eq!(block(b'!', &[3]).button_status().unwrap(), 3);
        assert!(block(b'!', &[]).button_status().is_err());
        assert!(block(b'i', &[1, 2]).hw_property().is_err());
        assert!(matches!(check_info_status(info_status::FATAL), Err(Error::Protocol(_))));
    }

    #[test]
    fn refused_before_the_parameters() {
        let mut s = Esci::new(MockTransport::new(vec![Write(vec![ESC, b'z']), Read(vec![NAK])]));
        let e = s.set_gamma_table(gamma_channel::RED, &[0; 256]).unwrap_err().to_string();
        assert!(e.contains("ESC z refused"), "{e}");
        assert!(s.into_inner().finished(), "the table is not sent");
    }

    #[test]
    fn start_retries_after_warm_up() {
        let mut warm = [0u8; Status::SIZE];
        warm[0] = main_status::WARMING_UP;
        let mut fatal = image_info(4, 0, 4);
        fatal[1] = info_status::FATAL;
        let mut s = Esci::new(MockTransport::new(vec![
            Write(vec![FS, b'G']),
            Read(fatal),
            Write(vec![FS, b'F']),
            Read(warm.to_vec()),
            // wait_warmup: still warming up, then ready.
            Write(vec![FS, b'F']),
            Read(warm.to_vec()),
            Write(vec![FS, b'F']),
            Read(vec![0; Status::SIZE]),
            Write(vec![FS, b'G']),
            Read(image_info(4, 0, 4)),
        ]));
        s.warmup_poll = Duration::ZERO;
        let info = s.start_scanning().unwrap();
        assert_eq!((info.block_size, info.last_block_index), (4, 0));
        assert!(s.into_inner().finished());
    }
}
