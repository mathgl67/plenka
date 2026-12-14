// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from Epson Scan 2, Copyright (C) SEIKO EPSON Corporation (LGPL-2.1).

//! Four-character codes, the keys and enum values of ESC/I-2.

use std::fmt;

/// A four-character code such as `INFO`, `#ADF` or `RAW `.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Fcc(pub [u8; 4]);

impl Fcc {
    pub const fn new(code: &[u8; 4]) -> Self {
        Fcc(*code)
    }

    pub fn as_bytes(&self) -> &[u8; 4] {
        &self.0
    }

    /// True if the code contains `#`, the marker the protocol uses for
    /// top-level keys (lists stop at the next such key).
    pub fn is_key(&self) -> bool {
        self.0.contains(&b'#')
    }
}

impl fmt::Display for Fcc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for &b in &self.0 {
            if b.is_ascii_graphic() || b == b' ' {
                write!(f, "{}", b as char)?;
            } else {
                write!(f, "\\x{b:02x}")?;
            }
        }
        Ok(())
    }
}

impl fmt::Debug for Fcc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "'{self}'")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_as_text() {
        let c = Fcc::new(b"#FB ");
        assert!(c.is_key() && !Fcc::new(b"RAW ").is_key());
        assert_eq!(c.as_bytes(), b"#FB ");
        assert_eq!(format!("{c} {c:?}"), "#FB  '#FB '");
        assert_eq!(Fcc([b'A', 0, 0x7f, b'z']).to_string(), "A\\x00\\x7fz");
    }
}
