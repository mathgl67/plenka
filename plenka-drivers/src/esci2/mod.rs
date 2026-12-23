// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from Epson Scan 2, Copyright (C) SEIKO EPSON Corporation (LGPL-2.1).

//! ESC/I-2 command layer (port of `CESCI2Command`).
//!
//! A session is a sequence of modes. `FS Y` enters inquiry mode, `FS X`
//! control mode, and `FIN ` leaves the current mode. In a mode, each
//! request is a four-character code plus a hex length, optionally followed
//! by a parameter block. The scanner answers with a 64-byte header (code,
//! payload size, header fields up to `#---`) followed by the payload.

pub mod codec;
pub mod codes;
pub mod fcc;
pub mod parse;

use std::thread::sleep;
use std::time::Duration;

use crate::transport::Transport;
use crate::{Error, Result};
use codec::{Encoder, Tokenizer};
use codes::{error_factor, header, not_ready, request};
pub use fcc::Fcc;
pub use parse::{Dict, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    None,
    /// Scanning and mechanical control (`FS X`).
    Control,
    /// Read-only queries (`FS Y`).
    Inquiry,
    /// Maintenance (`FS Z`).
    Maintenance,
}

/// Reply to one request.
#[derive(Debug, Clone)]
pub struct Reply {
    pub code: Fcc,
    pub header: Dict,
    pub payload: Vec<u8>,
}

/// An ESC/I-2 session over a transport.
pub struct Esci2<T: Transport> {
    /// `None` only after [`Self::into_inner`].
    transport: Option<T>,
    mode: Mode,
    /// How often to retry while the scanner reports busy or warming up.
    pub busy_retries: u32,
    pub busy_interval: Duration,
}

impl<T: Transport> Esci2<T> {
    pub fn new(transport: T) -> Self {
        Esci2 {
            transport: Some(transport),
            mode: Mode::None,
            busy_retries: 600,
            busy_interval: Duration::from_millis(100),
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    fn io(&mut self) -> &mut T {
        self.transport.as_mut().expect("transport taken by into_inner")
    }

    /// Leave the current mode and enter `mode`.
    pub fn set_mode(&mut self, mode: Mode) -> Result<()> {
        if mode == self.mode {
            return Ok(());
        }
        if self.mode != Mode::None {
            self.run_sequence(request::FINALIZE, None)?;
            self.mode = Mode::None;
        }
        let letter = match mode {
            Mode::None => return Ok(()),
            Mode::Control => codes::FS_CONTROL,
            Mode::Inquiry => codes::FS_INQUIRY,
            Mode::Maintenance => codes::FS_MAINTENANCE,
        };
        self.io().write(&[codes::FS, letter])?;
        let ack = self.io().read_exact(1)?;
        if ack[0] != codes::ACK {
            return Err(Error::Protocol(format!("mode {mode:?} refused: got {:#04x} instead of ACK", ack[0])));
        }
        self.mode = mode;
        Ok(())
    }

    /// Run `code` in one of the `accepted` modes (the first one if a switch is
    /// needed), then go back to the previous mode, like `RequestRunSequence`.
    pub fn request_in(&mut self, accepted: &[Mode], code: Fcc, params: Option<&[u8]>) -> Result<Reply> {
        let previous = self.mode;
        if !accepted.contains(&self.mode) {
            self.set_mode(accepted[0])?;
        }
        let result = self.run_sequence(code, params);
        let restore = self.set_mode(previous);
        let reply = result?;
        restore?;
        Ok(reply)
    }

    /// Send one request in the current mode and read its reply, retrying while
    /// the scanner is busy.
    pub fn run_sequence(&mut self, code: Fcc, params: Option<&[u8]>) -> Result<Reply> {
        if self.mode == Mode::None {
            return Err(Error::Protocol(format!("request {code} sent outside of any mode")));
        }
        let mut retries = self.busy_retries;
        loop {
            self.send_request(code, params)?;
            let reply = self.receive_reply()?;
            if reply.code != code {
                return Err(match reply.code {
                    request::REPLY_UNKNOWN => Error::UnknownRequest(code),
                    request::REPLY_INVALID => Error::InvalidInMode(code),
                    got => Error::Protocol(format!("expected reply {code}, got {got}")),
                });
            }
            if let Some(Value::Map(errors)) = reply.header.get(&header::ERROR) {
                // Epson Scan 2 only treats known factors as errors.
                if let Some((part, factor)) = errors
                    .iter()
                    .find_map(|(p, f)| f.as_code().filter(|f| error_factor::KNOWN.contains(f)).map(|f| (*p, f)))
                {
                    return Err(Error::Device { part, factor });
                }
            }
            match reply.header.get(&header::NOT_READY).and_then(Value::as_code) {
                Some(not_ready::BUSY | not_ready::WARMING_UP) if retries > 0 => {
                    retries -= 1;
                    sleep(self.busy_interval);
                    continue;
                }
                Some(not_ready::BUSY | not_ready::WARMING_UP) => return Err(Error::Busy),
                Some(not_ready::RESERVED) => return Err(Error::DeviceInUse),
                Some(not_ready::USER_AUTH) => return Err(Error::AuthRequired),
                _ => return Ok(reply),
            }
        }
    }

    fn send_request(&mut self, code: Fcc, params: Option<&[u8]>) -> Result<()> {
        let mut e = Encoder::new();
        e.code(code).hex(params.map_or(0, |p| p.len()) as u32)?;
        self.io().write(e.as_bytes())?;
        if let Some(p) = params {
            self.io().write(p)?;
        }
        Ok(())
    }

    fn receive_reply(&mut self) -> Result<Reply> {
        let head = self.io().read_exact(codes::HEADER_SIZE)?;
        let transport = self.io();
        let mut refill = |n: usize| transport.read_exact(n);
        let mut tok = Tokenizer::with_refill(head, &mut refill);

        let code = tok
            .next_token()?
            .and_then(|t| t.as_code())
            .ok_or_else(|| Error::Protocol("reply without code".into()))?;
        let size = tok
            .next_token()?
            .and_then(|t| t.as_num())
            .ok_or_else(|| Error::Protocol("reply without size".into()))?;
        let header = parse::parse(&mut tok, parse::HEADER)?;
        drop(tok);

        let payload = if size > 0 { self.io().read_exact(size as usize)? } else { Vec::new() };
        Ok(Reply { code, header, payload })
    }

    fn query(&mut self, code: Fcc, rules: parse::Rules) -> Result<Dict> {
        let reply = self.request_in(&[Mode::Inquiry, Mode::Control], code, None)?;
        if reply.payload.is_empty() {
            return Ok(Dict::new());
        }
        parse::parse(&mut Tokenizer::new(reply.payload), rules)
    }

    /// `INFO`: product, firmware, scan areas, basic resolutions.
    pub fn info(&mut self) -> Result<Dict> {
        self.query(request::INFO, parse::INFO)
    }

    /// `CAPA`: settable parameters and their allowed values.
    pub fn capabilities(&mut self) -> Result<Dict> {
        self.query(request::CAPA, parse::CAPABILITIES)
    }

    /// `STAT`: errors, focus, paper size.
    pub fn status(&mut self) -> Result<Dict> {
        self.query(request::STATUS, parse::STATUS)
    }

    /// Leave any mode. Called on drop, but errors are only visible here.
    pub fn close(&mut self) -> Result<()> {
        self.set_mode(Mode::None)
    }

    /// Leave any mode and give the transport back.
    pub fn into_inner(mut self) -> T {
        let _ = self.close();
        self.transport.take().expect("transport present until into_inner")
    }
}

impl<T: Transport> Drop for Esci2<T> {
    fn drop(&mut self) {
        if self.transport.is_some() {
            let _ = self.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::mock::{MockTransport, Step::*};

    fn header(code: &[u8; 4], size: usize, fields: &[u8]) -> Vec<u8> {
        let mut h = Encoder::new();
        h.code(Fcc::new(code)).hex(size as u32).unwrap();
        let mut v = h.into_bytes();
        v.extend_from_slice(fields);
        v.extend_from_slice(b"#---");
        v.resize(64, 0);
        v
    }

    #[test]
    fn info_sequence() {
        let payload = b"#PRDh004V850#TPURESOd400".to_vec();
        let script = vec![
            Write(vec![0x1C, b'Y']),
            Read(vec![0x06]),
            Write(b"INFOx0000000".to_vec()),
            Read(header(b"INFO", payload.len(), b"")),
            Read(payload),
            Write(b"FIN x0000000".to_vec()),
            Read(header(b"FIN ", 0, b"")),
        ];
        let mut s = Esci2::new(MockTransport::new(script));
        let info = s.info().unwrap();
        assert_eq!(info[&codes::info::PRODUCT_NAME].as_str(), Some("V850"));
        assert_eq!(s.mode(), Mode::None);
        assert!(s.into_inner().finished());
    }

    #[test]
    fn busy_then_ready() {
        let script = vec![
            Write(vec![0x1C, b'Y']),
            Read(vec![0x06]),
            Write(b"STATx0000000".to_vec()),
            Read(header(b"STAT", 0, b"#nrdBUSY")),
            Write(b"STATx0000000".to_vec()),
            Read(header(b"STAT", 0, b"")),
            Write(b"FIN x0000000".to_vec()),
            Read(header(b"FIN ", 0, b"")),
        ];
        let mut s = Esci2::new(MockTransport::new(script));
        s.busy_interval = Duration::ZERO;
        assert!(s.status().unwrap().is_empty());
        assert!(s.into_inner().finished());
    }

    #[test]
    fn device_error_is_reported_and_mode_restored() {
        let script = vec![
            Write(vec![0x1C, b'Y']),
            Read(vec![0x06]),
            Write(b"STATx0000000".to_vec()),
            Read(header(b"STAT", 0, b"#errTPU OPN ")),
            Write(b"FIN x0000000".to_vec()),
            Read(header(b"FIN ", 0, b"")),
        ];
        let mut s = Esci2::new(MockTransport::new(script));
        match s.status() {
            Err(Error::Device { part, factor }) => {
                assert_eq!(part, Fcc::new(b"TPU "));
                assert_eq!(factor, error_factor::COVER_OPEN);
            }
            other => panic!("{other:?}"),
        }
        assert!(s.into_inner().finished());
    }

    /// What a request may get back instead of its reply: each told as its
    /// own error, the mode left afterwards.
    #[test]
    fn replies_that_are_not_the_request_s() {
        let run = |reply: Vec<u8>| {
            let script = vec![
                Write(vec![0x1C, b'Y']),
                Read(vec![0x06]),
                Write(b"CAPAx0000000".to_vec()),
                Read(reply),
                Write(b"FIN x0000000".to_vec()),
                Read(header(b"FIN ", 0, b"")),
            ];
            let mut s = Esci2::new(MockTransport::new(script));
            s.busy_retries = 0;
            let e = s.capabilities().unwrap_err();
            assert!(s.into_inner().finished());
            e
        };
        assert!(matches!(run(header(b"UNKN", 0, b"")), Error::UnknownRequest(_)));
        assert!(matches!(run(header(b"INVD", 0, b"")), Error::InvalidInMode(_)));
        assert!(run(header(b"INFO", 0, b"")).to_string().contains("expected reply CAPA, got INFO"));
        assert!(matches!(run(header(b"CAPA", 0, b"#nrdBUSY")), Error::Busy));
        assert!(matches!(run(header(b"CAPA", 0, b"#nrdRSVD")), Error::DeviceInUse));
        assert!(matches!(run(header(b"CAPA", 0, b"#nrdAFEN")), Error::AuthRequired));
    }

    #[test]
    fn modes_refused_and_requests_outside_them() {
        let mut s = Esci2::new(MockTransport::new(vec![Write(vec![0x1C, b'X']), Read(vec![0x15])]));
        let e = s.request_in(&[Mode::Control], Fcc::new(b"INFO"), None).unwrap_err();
        assert!(e.to_string().contains("mode Control refused: got 0x15"), "{e}");
        assert!(s.run_sequence(Fcc::new(b"INFO"), None).unwrap_err().to_string().contains("outside of any mode"));
        // Parameters follow the request.
        let script = vec![
            Write(vec![0x1C, b'Z']),
            Read(vec![0x06]),
            Write(b"PARAx0000004".to_vec()),
            Write(b"#ABC".to_vec()),
            Read(header(b"PARA", 0, b"")),
            Write(b"FIN x0000000".to_vec()),
            Read(header(b"FIN ", 0, b"")),
        ];
        let mut s = Esci2::new(MockTransport::new(script));
        s.request_in(&[Mode::Maintenance], Fcc::new(b"PARA"), Some(b"#ABC")).unwrap();
        assert!(s.into_inner().finished());
        // A reply without its code, or its size.
        for bad in [vec![0u8; 64], { let mut v = b"CAPA".to_vec(); v.resize(64, 0); v }] {
            let script = vec![Write(vec![0x1C, b'Y']), Read(vec![0x06]), Write(b"CAPAx0000000".to_vec()), Read(bad), Write(b"FIN x0000000".to_vec()), Read(header(b"FIN ", 0, b""))];
            let e = Esci2::new(MockTransport::new(script)).capabilities().unwrap_err();
            assert!(e.to_string().contains("reply without"), "{e}");
        }
    }

    #[test]
    fn long_header_is_refilled() {
        // 60 bytes of fields + terminator: the terminator lands past byte 64.
        let mut fields = Vec::new();
        for _ in 0..12 {
            fields.extend_from_slice(b"#atnNONE");
        }
        let mut h = b"STATx0000000".to_vec();
        h.extend_from_slice(&fields);
        h.extend_from_slice(b"#---");
        let (first, rest) = h.split_at(64);
        let script = vec![
            Write(vec![0x1C, b'Y']),
            Read(vec![0x06]),
            Write(b"STATx0000000".to_vec()),
            Read(first.to_vec()),
            Read(rest.to_vec()),
            Write(b"FIN x0000000".to_vec()),
            Read(header(b"FIN ", 0, b"")),
        ];
        let mut s = Esci2::new(MockTransport::new(script));
        s.status().unwrap();
        assert!(s.into_inner().finished());
    }
}
