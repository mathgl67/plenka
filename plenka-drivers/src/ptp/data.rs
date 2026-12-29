// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What a camera tells of itself and of its pictures, read from its answers: they may be
//! damaged, nothing is read past their end.

use super::{Error, Result};

/// Values read one after the other.
pub(super) struct Reader<'a>(pub &'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let (v, rest) = self.0.split_first_chunk::<N>().ok_or_else(|| Error::Protocol("cut short".into()))?;
        self.0 = rest;
        Ok(*v)
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take::<1>()?[0])
    }

    pub fn u16(&mut self) -> Result<u16> {
        self.take().map(u16::from_le_bytes)
    }

    pub fn u32(&mut self) -> Result<u32> {
        self.take().map(u32::from_le_bytes)
    }

    /// UTF-16, its length in one byte, a zero at the end.
    pub fn text(&mut self) -> Result<String> {
        let n = self.u8()?;
        let units = (0..n).map(|_| self.u16()).collect::<Result<Vec<u16>>>()?;
        Ok(String::from_utf16_lossy(&units).trim_end_matches('\0').to_string())
    }

    pub fn codes(&mut self) -> Result<Vec<u16>> {
        let n = self.u32()?;
        (0..n).map(|_| self.u16()).collect()
    }
}

/// A camera, as it presents itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeviceInfo {
    pub maker: String,
    pub model: String,
    pub version: String,
    pub operations: Vec<u16>,
    pub events: Vec<u16>,
    pub properties: Vec<u16>,
}

impl DeviceInfo {
    pub(super) fn parse(data: &[u8]) -> Result<DeviceInfo> {
        let mut r = Reader(data);
        // The standard's version, the vendor's extension, its version, its text, the mode.
        r.u16()?;
        r.u32()?;
        r.u16()?;
        r.text()?;
        r.u16()?;
        let (operations, events, properties) = (r.codes()?, r.codes()?, r.codes()?);
        // The formats of captures, then of pictures.
        r.codes()?;
        r.codes()?;
        Ok(DeviceInfo { maker: r.text()?, model: r.text()?, version: r.text()?, operations, events, properties })
    }
}

/// A picture the camera holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObjectInfo {
    pub size: u32,
    /// Its name there.
    pub name: String,
    /// When it was taken, by the camera's clock: `20261229T184502`.
    pub taken: String,
}

impl ObjectInfo {
    pub(super) fn parse(data: &[u8]) -> Result<ObjectInfo> {
        let mut r = Reader(data);
        // Storage, format, protection.
        r.u32()?;
        r.u16()?;
        r.u16()?;
        let size = r.u32()?;
        // The thumbnail's format; its size, width and height, the picture's width, height and
        // depth, its folder; the folder's kind, its description, the picture's rank.
        r.u16()?;
        for _ in 0..7 {
            r.u32()?;
        }
        r.u16()?;
        r.u32()?;
        r.u32()?;
        Ok(ObjectInfo { size, name: r.text()?, taken: r.text()? })
    }
}

/// A setting's value and those it can have.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choices {
    pub now: u32,
    /// Whether it can be written, as the camera says.
    pub free: bool,
    /// In the camera's order.
    pub all: Vec<u32>,
}

impl Choices {
    pub(super) fn parse(data: &[u8]) -> Result<Choices> {
        let mut r = Reader(data);
        r.u16()?;
        let kind = r.u16()?;
        let value = |r: &mut Reader| match kind {
            2 => r.u8().map(u32::from),
            // With a sign: its bits, extended.
            3 => r.u16().map(|v| i32::from(v as i16) as u32),
            4 => r.u16().map(u32::from),
            5 | 6 => r.u32(),
            _ => Err(Error::Protocol(format!("a setting of kind {kind}"))),
        };
        let free = r.u8()? == 1;
        // The factory's value, then its own.
        value(&mut r)?;
        let now = value(&mut r)?;
        // A list, or anything else.
        let all = if r.u8()? == 2 { (0..r.u16()?).map(|_| value(&mut r)).collect::<Result<_>>()? } else { Vec::new() };
        Ok(Choices { now, free, all })
    }
}

/// A picture of the live view.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub jpeg: Vec<u8>,
    /// The size of the pictures the camera takes, in pixels.
    pub whole: (u32, u32),
    /// Of what is shown of it, and where its middle is.
    pub shown: (u32, u32),
    pub center: (u32, u32),
}

impl View {
    /// Nikon's header, whose size depends on the model, then the JPEG. Its numbers are the
    /// other way round from all the rest of PTP. None: a header alone, as while the shutter
    /// is open.
    pub(super) fn parse(mut data: Vec<u8>) -> Result<Option<View>> {
        let Some(at) = data.windows(3).position(|w| w == [0xFF, 0xD8, 0xFF]) else { return Ok(None) };
        let pair = |i: usize| match data[..at].get(i..i + 4) {
            Some(&[a, b, c, d]) => Ok((u32::from(u16::from_be_bytes([a, b])), u32::from(u16::from_be_bytes([c, d])))),
            _ => Err(Error::Protocol("a live view's header cut short".into())),
        };
        let (whole, shown, center) = (pair(12)?, pair(16)?, pair(20)?);
        data.drain(..at);
        Ok(Some(View { jpeg: data, whole, shown, center }))
    }
}
