// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The V600's firmware, which it forgets when it loses power. It is
//! Epson's: plenka does not have it, the user brings the file.

use crate::{Error, Result};

pub const SIZE: usize = 65536;

/// Sent before it: 65,537, the size with the checksum.
pub const HEADER: [u8; 4] = [1, 0, 1, 0];

/// CRC-32 of the firmware known to run on a V600 (the one VueScan sends).
const KNOWN: [u32; 1] = [0x22d5_b862];

/// A firmware to upload.
#[derive(Clone, PartialEq, Eq)]
pub struct Firmware(Vec<u8>);

impl Firmware {
    /// Only a firmware known to run is taken: another file could leave the
    /// scanner, and its motor, in any state.
    pub fn new(data: Vec<u8>) -> Result<Self> {
        if data.len() != SIZE {
            return Err(Error::Invalid(format!("not a V600 firmware: {} bytes instead of {SIZE}", data.len())));
        }
        let crc = crc32(&data);
        if !KNOWN.contains(&crc) {
            return Err(Error::Invalid(format!("unknown V600 firmware (CRC-32 {crc:08x}): not sent")));
        }
        Ok(Firmware(data))
    }

    /// Any bytes, for the tests (also with the `mock` feature).
    #[cfg(any(test, feature = "mock"))]
    pub fn unchecked(data: Vec<u8>) -> Self {
        Firmware(data)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// Sent after it: the sum of its bytes.
    pub fn checksum(&self) -> u8 {
        self.0.iter().fold(0, |a, &b| a.wrapping_add(b))
    }
}

pub(super) fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |crc, &b| (0..8).fold(crc ^ b as u32, |c, _| (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_files_are_refused() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926); // the standard check value
        let err = |d| Firmware::new(d).err().unwrap().to_string();
        assert!(err(vec![0; 100]).contains("100 bytes"));
        assert!(err(vec![0; SIZE]).contains("unknown"));
    }

    #[test]
    fn checksum_is_the_sum() {
        assert_eq!(Firmware::unchecked(vec![200, 100]).checksum(), 44);
    }
}
