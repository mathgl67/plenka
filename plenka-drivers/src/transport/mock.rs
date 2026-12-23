// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Scripted transport for tests: checks writes and plays back replies.
//! Also built with the `mock` feature, for the tests of other crates.

use super::{Drain, Transport, DEFAULT_TIMEOUT};
use crate::esci::job::{linear_table, ScanRequest};
use crate::esci::types::{ExtIdentity, Status};
use crate::esci::{ACK, ESC, FS, STX};
use crate::{Error, Result};
use std::collections::VecDeque;
use std::time::Duration;

/// `FS I` reply captured from a V850 (firmware 1.11).
pub const V850_FS_I: &[u8] = b"B8\x00\x00\xc0\x12\x00\x00\x19\x00\x00\x00\x002\x00\x00`\x9f\x00\x00`\x9f\x00\x00`\xdb\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xa0n\x00\x00\xe0\xb5\x00\x00\x87\x10GT-X980         1.11\x10\x10\x00\x96\x00\x00\x80\xbb\x00\x00\x00\x00\x00\x00";

/// [`V850_FS_I`], parsed.
pub fn v850_identity() -> ExtIdentity {
    ExtIdentity::parse(V850_FS_I).unwrap()
}

#[derive(Clone, Debug)]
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
    for ch in crate::esci::job::TABLE_CHANNELS {
        let mut param = vec![ch];
        param.extend_from_slice(&linear_table(req.table_gain.unwrap_or(1.0)));
        s.extend([Write(vec![ESC, b'z']), Read(vec![ACK]), Write(param), Read(vec![ACK])]);
    }
    s.extend([
        Write(vec![ESC, b'm']),
        Read(vec![ACK]),
        Write(crate::esci::job::IDENTITY_MATRIX.to_vec()),
        Read(vec![ACK]),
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
