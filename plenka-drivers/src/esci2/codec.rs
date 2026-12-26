// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from Epson Scan 2, Copyright (C) SEIKO EPSON Corporation (LGPL-2.1).

//! ESC/I-2 primitive encoding.
//!
//! Every primitive is a multiple of 4 bytes, tagged by its first byte:
//!
//! | wire           | meaning                         |
//! |----------------|---------------------------------|
//! | `d123`         | decimal, 0..=999                |
//! | `i-000200`     | signed decimal, 7 characters    |
//! | `x00000FF`     | hexadecimal, 7 digits           |
//! | `h005DS-50...` | byte string, 3 hex digits length, padded to 4 |
//! | anything else  | a four-character code           |

use super::fcc::Fcc;
use crate::{Error, Result};

/// One decoded primitive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    Code(Fcc),
    Num(i64),
    Data(Vec<u8>),
}

impl Token {
    pub fn as_code(&self) -> Option<Fcc> {
        match self {
            Token::Code(c) => Some(*c),
            _ => None,
        }
    }

    pub fn as_num(&self) -> Option<i64> {
        match self {
            Token::Num(n) => Some(*n),
            _ => None,
        }
    }
}

impl std::fmt::Display for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Token::Code(c) => write!(f, "'{c}'"),
            Token::Num(n) => write!(f, "{n}"),
            Token::Data(d) => write!(f, "h\"{}\"", d.escape_ascii()),
        }
    }
}

/// Builds an ESC/I-2 byte stream.
#[derive(Debug, Default, Clone)]
pub struct Encoder {
    data: Vec<u8>,
}

impl Encoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn code(&mut self, code: Fcc) -> &mut Self {
        self.data.extend_from_slice(code.as_bytes());
        self
    }

    /// `dNNN`, 0..=999.
    pub fn decimal(&mut self, v: u16) -> Result<&mut Self> {
        if v > 999 {
            return Err(Error::Encode(format!("decimal {v} out of range")));
        }
        self.data.extend_from_slice(format!("d{v:03}").as_bytes());
        Ok(self)
    }

    /// `iNNNNNNN`, -999999..=9999999.
    pub fn integer(&mut self, v: i32) -> Result<&mut Self> {
        if !(-999_999..=9_999_999).contains(&v) {
            return Err(Error::Encode(format!("integer {v} out of range")));
        }
        self.data.extend_from_slice(format!("i{v:07}").as_bytes());
        Ok(self)
    }

    /// `xHHHHHHH`, up to 0xFFFFFFF.
    pub fn hex(&mut self, v: u32) -> Result<&mut Self> {
        if v > 0xFFF_FFFF {
            return Err(Error::Encode(format!("hex {v:#x} out of range")));
        }
        self.data.extend_from_slice(format!("x{v:07X}").as_bytes());
        Ok(self)
    }

    /// `hLLL` followed by the bytes, zero-padded to a multiple of 4.
    pub fn bytes(&mut self, v: &[u8]) -> Result<&mut Self> {
        if v.len() > 0xFFF {
            return Err(Error::Encode(format!("data of {} bytes too long", v.len())));
        }
        self.data.extend_from_slice(format!("h{:03X}", v.len()).as_bytes());
        self.data.extend_from_slice(v);
        self.data.resize(self.data.len().next_multiple_of(4), 0);
        Ok(self)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }
}

/// Source of extra bytes when a reply header does not fit in the first read.
pub type Refill<'a> = &'a mut dyn FnMut(usize) -> Result<Vec<u8>>;

/// Decodes primitives one at a time.
///
/// Reply headers are read 64 bytes at a time. If the terminator has not been
/// reached by then, the tokenizer asks its refill source for the missing bytes,
/// like `CESCI2DataEnumerator` does with its data source.
pub struct Tokenizer<'a> {
    buf: Vec<u8>,
    pos: usize,
    refill: Option<Refill<'a>>,
}

impl<'a> Tokenizer<'a> {
    pub fn new(buf: impl Into<Vec<u8>>) -> Self {
        Tokenizer { buf: buf.into(), pos: 0, refill: None }
    }

    pub fn with_refill(buf: impl Into<Vec<u8>>, refill: Refill<'a>) -> Self {
        Tokenizer { buf: buf.into(), pos: 0, refill: Some(refill) }
    }

    /// Stop asking the refill source for more bytes.
    pub fn detach_refill(&mut self) {
        self.refill = None;
    }

    fn take(&mut self, n: usize) -> Result<Option<&[u8]>> {
        let avail = self.buf.len() - self.pos;
        if avail < n {
            match self.refill.as_mut() {
                Some(refill) => {
                    let more = refill(n - avail)?;
                    self.buf.extend_from_slice(&more);
                }
                None => return Ok(None),
            }
            if self.buf.len() - self.pos < n {
                return Ok(None);
            }
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(Some(s))
    }

    /// Next primitive, or `None` at the end of the data.
    pub fn next_token(&mut self) -> Result<Option<Token>> {
        let Some(head) = self.take(4)? else { return Ok(None) };
        let head: [u8; 4] = head.try_into().unwrap();
        let tok = match head[0] {
            b'd' => Token::Num(parse_num(&head[1..], 10)?),
            b'i' | b'x' => {
                let Some(rest) = self.take(4)? else { return Ok(None) };
                let mut digits = head[1..].to_vec();
                digits.extend_from_slice(rest);
                Token::Num(parse_num(&digits, if head[0] == b'i' { 10 } else { 16 })?)
            }
            b'h' => {
                let len = usize::try_from(parse_num(&head[1..], 16)?).map_err(|_| Error::Protocol(format!("malformed length {:?}", head.escape_ascii().to_string())))?;
                let Some(data) = self.take(len.next_multiple_of(4))? else { return Ok(None) };
                Token::Data(data[..len].to_vec())
            }
            _ => Token::Code(Fcc(head)),
        };
        Ok(Some(tok))
    }

    /// Decode everything that is left (for debugging and raw dumps).
    pub fn collect_all(&mut self) -> Result<Vec<Token>> {
        let mut v = Vec::new();
        while let Some(t) = self.next_token()? {
            v.push(t);
        }
        Ok(v)
    }
}

fn parse_num(digits: &[u8], radix: u32) -> Result<i64> {
    std::str::from_utf8(digits)
        .ok()
        .and_then(|s| i64::from_str_radix(s.trim(), radix).ok())
        .ok_or_else(|| Error::Protocol(format!("malformed number {:?}", digits.escape_ascii().to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_primitives() {
        let mut e = Encoder::new();
        e.code(Fcc::new(b"INFO"));
        e.hex(0).unwrap();
        e.decimal(5).unwrap();
        e.integer(-200).unwrap();
        e.bytes(b"DS-50").unwrap();
        assert_eq!(e.as_bytes(), b"INFOx0000000d005i-000200h005DS-50\0\0\0");
    }

    #[test]
    fn a_negative_length_is_refused() {
        let e = Tokenizer::new(&b"h-01abcd"[..]).next_token().unwrap_err().to_string();
        assert!(e.contains("malformed length"), "{e}");
    }

    #[test]
    fn decode_primitives() {
        let mut t = Tokenizer::new(&b"#ADFd005i-000200x00000FFh005DS-50\0\0\0"[..]);
        assert_eq!(
            t.collect_all().unwrap(),
            vec![
                Token::Code(Fcc::new(b"#ADF")),
                Token::Num(5),
                Token::Num(-200),
                Token::Num(255),
                Token::Data(b"DS-50".to_vec()),
            ]
        );
    }

    #[test]
    fn refill_on_short_buffer() {
        let mut calls = Vec::new();
        let mut refill = |n: usize| {
            calls.push(n);
            Ok(b"0042".to_vec())
        };
        let mut t = Tokenizer::with_refill(&b"#DSZi000"[..], &mut refill);
        assert_eq!(t.next_token().unwrap(), Some(Token::Code(Fcc::new(b"#DSZ"))));
        assert_eq!(t.next_token().unwrap(), Some(Token::Num(42)));
        drop(t);
        assert_eq!(calls, vec![4]);
    }

    #[test]
    fn range_checks() {
        assert!(Encoder::new().decimal(1000).is_err());
        assert!(Encoder::new().hex(0x1000_0000).is_err());
    }
}
