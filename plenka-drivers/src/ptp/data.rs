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

    pub fn skip(&mut self, n: usize) -> Result<()> {
        self.0 = self.0.get(n..).ok_or_else(|| Error::Protocol("cut short".into()))?;
        Ok(())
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

/// A picture out of the camera.
pub struct Picture {
    pub info: ObjectInfo,
    pub data: Vec<u8>,
}

impl Picture {
    /// The file `data` of the picture `info` tells, if it came to its end.
    pub(super) fn whole(info: ObjectInfo, data: Vec<u8>) -> Result<Picture> {
        if data.is_empty() || info.size as usize != data.len() {
            return Err(Error::Protocol(format!("{} bytes of a picture of {}", data.len(), info.size)));
        }
        Ok(Picture { info, data })
    }
}

/// A setting of the camera, in words.
#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    pub name: &'static str,
    pub value: String,
}

/// What makes the exposure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dial {
    Aperture,
    Shutter,
    Iso,
}

impl Dial {
    pub(super) fn what(self) -> &'static str {
        match self {
            Dial::Aperture => "setting the aperture",
            Dial::Shutter => "setting the shutter speed",
            Dial::Iso => "setting the ISO",
        }
    }

    /// The f-number, the seconds or the ISO that `value` stands for; none: bulb.
    pub fn number(self, value: u32) -> Option<f64> {
        match self {
            Dial::Aperture => Some(f64::from(value) / 100.0),
            Dial::Iso => Some(value.into()),
            Dial::Shutter => match (value >> 16, value & 0xFFFF) {
                (0xFFFF, _) | (_, 0) => None,
                (n, d) => Some(f64::from(n) / f64::from(d)),
            },
        }
    }

    pub fn told(self, value: u32) -> String {
        match self {
            Dial::Aperture => format!("f/{}", f64::from(value) / 100.0),
            Dial::Shutter => shutter(value >> 16, value & 0xFFFF),
            Dial::Iso => value.to_string(),
        }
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
            1 => r.u8().map(|v| i32::from(v as i8) as u32),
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
    /// Of a camera that tells neither the size of its pictures, taken to be this wide, nor what it
    /// shows of them: their middle, magnified by so many tenths. Only the share matters.
    pub(super) const WIDE: u32 = 6000;

    pub(super) fn of_middle(jpeg: Vec<u8>, tenths: u32) -> View {
        let (w, h) = jpeg_size(&jpeg).unwrap_or((3, 2));
        let whole = (View::WIDE, (u64::from(View::WIDE) * u64::from(h) / u64::from(w)) as u32);
        let part = |of: u32| (u64::from(of) * 10 / u64::from(tenths.max(10))) as u32;
        View { jpeg, whole, shown: (part(whole.0), part(whole.1)), center: (whole.0 / 2, whole.1 / 2) }
    }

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

/// The width and the height of a JPEG, as its frame says.
pub(super) fn jpeg_size(jpeg: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        let &[0xFF, marker, a, b] = jpeg.get(at..at + 4)? else { return None };
        // A frame, whatever its coding; the others of these numbers are tables.
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let &[h1, h2, w1, w2] = jpeg.get(at + 5..at + 9)? else { return None };
            let size = (u16::from_be_bytes([w1, w2]).into(), u16::from_be_bytes([h1, h2]).into());
            return Some(size).filter(|s| s.0 > 0 && s.1 > 0);
        }
        at += 2 + usize::from(u16::from_be_bytes([a, b]));
    }
}

/// An exposure time given as a fraction.
fn shutter(over: u32, under: u32) -> String {
    match (over, under) {
        (0xFFFF, _) => "bulb, or by the flash".into(),
        (_, 0) => "?".into(),
        (n, 1) => format!("{n} s"),
        (1, d) => format!("1/{d} s"),
        (n, d) => format!("{} s", (f64::from(n) / f64::from(d) * 10.0).round() / 10.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_of_a_jpeg() {
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2, 0xFF, 0xC0, 0, 17, 8, 0x02, 0x80, 0x03, 0xC0, 3];
        assert_eq!(jpeg_size(&jpeg), Some((960, 640)));
        assert!((0..jpeg.len() - 1).all(|n| jpeg_size(&jpeg[..n]).is_none()));
        assert_eq!(jpeg_size(&[0xFF; 40]), None);
    }

    #[test]
    fn exposure_times() {
        assert_eq!([shutter(1, 40), shutter(2, 1), shutter(13, 10), shutter(10, 25)], ["1/40 s", "2 s", "1.3 s", "0.4 s"]);
    }
}
