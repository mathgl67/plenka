// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from Epson Scan 2, Copyright (C) SEIKO EPSON Corporation (LGPL-2.1).

//! ESC/I reply and parameter structures (from `ESCICommand.h`).
//!
//! All multi-byte fields are little-endian and the structures are packed.

use crate::{Error, Result};

/// Little-endian cursor over a reply.
struct Le<'a> {
    data: &'a [u8],
    pos: usize,
    what: &'static str,
}

impl<'a> Le<'a> {
    fn new(data: &'a [u8], what: &'static str) -> Self {
        Le { data, pos: 0, what }
    }

    fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let s = self
            .data
            .get(self.pos..self.pos + n)
            .ok_or_else(|| Error::Protocol(format!("{} reply too short ({} bytes)", self.what, self.data.len())))?;
        self.pos += n;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.bytes(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }

    fn text(&mut self, n: usize) -> Result<String> {
        let b = self.bytes(n)?;
        let end = b.iter().position(|&c| c == 0).unwrap_or(n);
        Ok(String::from_utf8_lossy(&b[..end]).trim_end().to_string())
    }

    fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }
}

/// Status bits of an info block (`ST_ESCI_INFO_BLOCK.un8Status`).
pub mod info_status {
    pub const EXT_COMMANDS: u8 = 1 << 1;
    pub const OPTION: u8 = 1 << 4;
    pub const AREA_END: u8 = 1 << 5;
    pub const NOT_READY: u8 = 1 << 6;
    pub const FATAL: u8 = 1 << 7;
}

/// Status byte appended to each image block.
pub mod block_status {
    pub const CANCEL: u8 = 1 << 4;
    pub const PAPER_END: u8 = 1 << 5;
    pub const NOT_READY: u8 = 1 << 6;
    pub const FATAL: u8 = 1 << 7;
}

/// `ESC I`: command level, supported resolutions, maximum area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub command_level: [u8; 2],
    pub resolutions: Vec<u16>,
    pub max_width: u16,
    pub max_height: u16,
}

impl Identity {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Le::new(data, "ESC I");
        let command_level = r.bytes(2)?.try_into().unwrap();
        let mut resolutions = Vec::new();
        let mut tag = 0;
        while r.remaining() > 0 {
            tag = r.u8()?;
            if tag != b'R' {
                break;
            }
            resolutions.push(r.u16()?);
        }
        let (mut max_width, mut max_height) = (0, 0);
        if tag == b'A' {
            max_width = r.u16()?;
            max_height = r.u16()?;
        }
        Ok(Identity { command_level, resolutions, max_width, max_height })
    }

    /// `'D'` level scanners are "dumb": no extended commands.
    pub fn is_dumb(&self) -> bool {
        self.command_level[0] == b'D'
    }
}

/// `FS I`: extended identity (80 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtIdentity {
    pub command_level: [u8; 2],
    pub basic_resolution: u32,
    pub min_resolution: u32,
    pub max_resolution: u32,
    pub max_width_pixels: u32,
    /// Flatbed area, in pixels at the basic resolution.
    pub fb_area: (u32, u32),
    pub adf_area: (u32, u32),
    /// Transparency unit area (area 1).
    pub tpu_area: (u32, u32),
    /// Second transparency unit area (area 2).
    pub tpu2_area: (u32, u32),
    pub main_status: u8,
    pub main_status2: u8,
    pub main_status3: u8,
    pub product_name: String,
    pub rom_version: String,
    pub input_bit_depth: u8,
    pub output_bit_depth: u8,
}

impl ExtIdentity {
    pub const SIZE: usize = 80;

    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Le::new(data, "FS I");
        let command_level = r.bytes(2)?.try_into().unwrap();
        r.bytes(2)?;
        let basic_resolution = r.u32()?;
        let min_resolution = r.u32()?;
        let max_resolution = r.u32()?;
        let max_width_pixels = r.u32()?;
        let fb_area = (r.u32()?, r.u32()?);
        let adf_area = (r.u32()?, r.u32()?);
        let tpu_area = (r.u32()?, r.u32()?);
        let main_status = r.u8()?;
        let main_status2 = r.u8()?;
        let product_name = r.text(16)?;
        let rom_version = r.text(4)?;
        let input_bit_depth = r.u8()?;
        let output_bit_depth = r.u8()?;
        let tpu2_area = (r.u32()?, r.u32()?);
        let main_status3 = r.u8()?;
        Ok(ExtIdentity {
            command_level,
            basic_resolution,
            min_resolution,
            max_resolution,
            max_width_pixels,
            fb_area,
            adf_area,
            tpu_area,
            tpu2_area,
            main_status,
            main_status2,
            main_status3,
            product_name,
            rom_version,
            input_bit_depth,
            output_bit_depth,
        })
    }

    pub fn command_level_str(&self) -> String {
        String::from_utf8_lossy(&self.command_level).into_owned()
    }
}

/// Bits of `Status::main`.
pub mod main_status {
    pub const CANCEL_WARMUP_SUPPORTED: u8 = 1 << 0;
    pub const WARMING_UP: u8 = 1 << 1;
    pub const NOT_READY: u8 = 1 << 6;
    pub const FATAL: u8 = 1 << 7;
}

/// Bits of `Status::adf`.
pub mod adf_status {
    pub const DUPLEX_ENABLED: u8 = 1 << 0;
    pub const COVER_OPEN: u8 = 1 << 1;
    pub const PAPER_JAM: u8 = 1 << 2;
    pub const PAPER_EMPTY: u8 = 1 << 3;
    pub const ERROR: u8 = 1 << 5;
    pub const ENABLED: u8 = 1 << 6;
    pub const INSTALLED: u8 = 1 << 7;
}

/// Bits of `Status::adf2`.
pub mod adf_status2 {
    pub const TRAY_CLOSE: u8 = 1 << 1;
    pub const DOUBLE_FEED: u8 = 1 << 4;
}

/// Bits of `Status::tpu`.
pub mod tpu_status {
    pub const LAMP_ERROR: u8 = 1 << 0;
    pub const COVER_OPEN: u8 = 1 << 1;
    pub const ERROR: u8 = 1 << 5;
    pub const ENABLED: u8 = 1 << 6;
    pub const INSTALLED: u8 = 1 << 7;
}

/// `FS F`: scanner status (16 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Status {
    pub main: u8,
    pub adf: u8,
    pub tpu: u8,
    pub main2: u8,
    pub holder: u8,
    pub adf_paper_size: u16,
    pub main_paper_size: u16,
    pub tpu2: u8,
    pub adf2: u8,
}

/// A problem reported by `FS F`, in the order Epson Scan 2 checks them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusError {
    TrayClose,
    DoubleFeed,
    AdfCoverOpen,
    PaperEmpty,
    PaperJam,
    AdfError,
    LampError,
    TpuCoverOpen,
    TpuError,
    Busy,
    Fatal,
}

impl std::fmt::Display for StatusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            StatusError::TrayClose => "ADF tray closed",
            StatusError::DoubleFeed => "double feed",
            StatusError::AdfCoverOpen => "ADF cover open",
            StatusError::PaperEmpty => "paper empty",
            StatusError::PaperJam => "paper jam",
            StatusError::AdfError => "ADF error",
            StatusError::LampError => "transparency unit lamp error",
            StatusError::TpuCoverOpen => "transparency unit cover open",
            StatusError::TpuError => "transparency unit error",
            StatusError::Busy => "busy",
            StatusError::Fatal => "fatal error",
        })
    }
}

impl Status {
    pub const SIZE: usize = 16;

    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Le::new(data, "FS F");
        Ok(Status {
            main: r.u8()?,
            adf: r.u8()?,
            tpu: r.u8()?,
            main2: r.u8()?,
            holder: r.u8()?,
            adf_paper_size: r.u16()?,
            main_paper_size: r.u16()?,
            tpu2: r.u8()?,
            adf2: r.u8()?,
        })
    }

    pub fn is_warming_up(&self) -> bool {
        self.main & main_status::WARMING_UP != 0
    }

    pub fn tpu_installed(&self) -> bool {
        self.tpu & tpu_status::INSTALLED != 0
    }

    /// Port of `CESCIAccessor::GetErrorStatus`.
    pub fn error(&self) -> Option<StatusError> {
        use StatusError::*;
        let checks = [
            (self.adf2 & adf_status2::TRAY_CLOSE, TrayClose),
            (self.adf2 & adf_status2::DOUBLE_FEED, DoubleFeed),
            (self.adf & adf_status::COVER_OPEN, AdfCoverOpen),
            (self.adf & adf_status::PAPER_EMPTY, PaperEmpty),
            (self.adf & adf_status::PAPER_JAM, PaperJam),
            (self.adf & adf_status::ERROR, AdfError),
            (self.tpu & tpu_status::LAMP_ERROR, LampError),
            (self.tpu & tpu_status::COVER_OPEN, TpuCoverOpen),
            (self.tpu & tpu_status::ERROR, TpuError),
            (self.main & main_status::NOT_READY, Busy),
            (self.main & main_status::FATAL, Fatal),
        ];
        checks.into_iter().find(|(bit, _)| *bit != 0).map(|(_, e)| e)
    }
}

/// `ESC f`: extended status (42 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtStatus {
    pub status: u8,
    pub adf_status: u8,
    pub adf_size: (u16, u16),
    pub tpu_status: u8,
    pub tpu_size: (u16, u16),
    pub status2: u8,
    pub size: (u16, u16),
    pub adf_paper_size: [u8; 2],
    pub main_paper_size: [u8; 2],
    pub product_name: String,
}

impl ExtStatus {
    pub const SIZE: usize = 42;

    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() != Self::SIZE {
            return Err(Error::Protocol(format!("ESC f reply is {} bytes, expected {}", data.len(), Self::SIZE)));
        }
        let mut r = Le::new(data, "ESC f");
        let status = r.u8()?;
        let adf_status = r.u8()?;
        let adf_size = (r.u16()?, r.u16()?);
        let tpu_status = r.u8()?;
        let tpu_size = (r.u16()?, r.u16()?);
        let status2 = r.u8()?;
        let size = (r.u16()?, r.u16()?);
        let adf_paper_size = [r.u8()?, r.u8()?];
        let main_paper_size = [r.u8()?, r.u8()?];
        r.bytes(6)?;
        let product_name = r.text(16)?;
        Ok(ExtStatus {
            status,
            adf_status,
            adf_size,
            tpu_status,
            tpu_size,
            status2,
            size,
            adf_paper_size,
            main_paper_size,
            product_name,
        })
    }
}

/// `ESC i`: hardware property (only used on "dumb" scanners).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HwProperty {
    pub standard_resolution: u16,
    pub sensor: u8,
    pub color_sequence: u8,
    pub line_spacing: (u8, u8),
    pub x_resolutions: Vec<u16>,
    pub y_resolutions: Vec<u16>,
}

impl HwProperty {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Le::new(data, "ESC i");
        let standard_resolution = r.u16()?;
        let sensor = r.u8()?;
        let color_sequence = r.u8()?;
        let line_spacing = (r.u8()?, r.u8()?);
        r.bytes(8)?;
        let mut lists = [Vec::new(), Vec::new()];
        for list in &mut lists {
            loop {
                let v = r.u16()?;
                if v == 0 {
                    break;
                }
                list.push(v);
            }
        }
        let [x_resolutions, y_resolutions] = lists;
        Ok(HwProperty { standard_resolution, sensor, color_sequence, line_spacing, x_resolutions, y_resolutions })
    }
}

/// Values of `ScanParameters::option_control` (`ESC e` / `FS W`).
pub mod option_control {
    pub const DISABLE: u8 = 0x00;
    /// Use the option unit: the transparency unit on the V850.
    pub const ENABLE: u8 = 0x01;
    pub const ADF_DUPLEX: u8 = 0x02;
    pub const DICE_INFRARED: u8 = 0x03;
    pub const DICE_RGB: u8 = 0x04;
    pub const TPU_AREA_GUIDE: u8 = 0x05;
    pub const DICE_LITE_INFRARED: u8 = 0x06;
}

/// Focus values (`ESC p`).
pub mod focus {
    pub const DEFAULT: u8 = 0x40;
    pub const AUTO: u8 = 0xFF;
}

/// Gamma channels (`ESC z`).
pub mod gamma_channel {
    pub const MASTER: u8 = b'M';
    pub const RED: u8 = b'R';
    pub const GREEN: u8 = b'G';
    pub const BLUE: u8 = b'B';
}

/// `FS W` / `FS S`: all scanning parameters at once (64 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScanParameters {
    pub x_resolution: u32,
    pub y_resolution: u32,
    pub x_offset: u32,
    pub y_offset: u32,
    pub width: u32,
    pub height: u32,
    pub color: u8,
    pub data_format: u8,
    pub option_control: u8,
    pub scanning_mode: u8,
    pub block_line_number: u8,
    pub gamma_correction: u8,
    pub brightness: u8,
    pub color_correction: u8,
    pub halftone_mode: u8,
    pub threshold: u8,
    pub auto_area_segmentation: u8,
    pub sharpness: u8,
    pub mirroring: u8,
    pub film_type: u8,
    pub lamp_mode: u8,
    pub double_feed_detection: u8,
    pub auto_scan: u8,
    pub quiet_mode: u8,
    pub light_intensity: u16,
}

impl ScanParameters {
    pub const SIZE: usize = 64;

    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Le::new(data, "FS S");
        Ok(ScanParameters {
            x_resolution: r.u32()?,
            y_resolution: r.u32()?,
            x_offset: r.u32()?,
            y_offset: r.u32()?,
            width: r.u32()?,
            height: r.u32()?,
            color: r.u8()?,
            data_format: r.u8()?,
            option_control: r.u8()?,
            scanning_mode: r.u8()?,
            block_line_number: r.u8()?,
            gamma_correction: r.u8()?,
            brightness: r.u8()?,
            color_correction: r.u8()?,
            halftone_mode: r.u8()?,
            threshold: r.u8()?,
            auto_area_segmentation: r.u8()?,
            sharpness: r.u8()?,
            mirroring: r.u8()?,
            film_type: r.u8()?,
            lamp_mode: r.u8()?,
            double_feed_detection: r.u8()?,
            auto_scan: r.u8()?,
            quiet_mode: r.u8()?,
            light_intensity: r.u16()?,
        })
    }

    pub fn to_bytes(&self) -> [u8; Self::SIZE] {
        let mut b = Vec::with_capacity(Self::SIZE);
        for v in [self.x_resolution, self.y_resolution, self.x_offset, self.y_offset, self.width, self.height] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&[
            self.color,
            self.data_format,
            self.option_control,
            self.scanning_mode,
            self.block_line_number,
            self.gamma_correction,
            self.brightness,
            self.color_correction,
            self.halftone_mode,
            self.threshold,
            self.auto_area_segmentation,
            self.sharpness,
            self.mirroring,
            self.film_type,
            self.lamp_mode,
            self.double_feed_detection,
            self.auto_scan,
            self.quiet_mode,
        ]);
        b.extend_from_slice(&self.light_intensity.to_le_bytes());
        b.resize(Self::SIZE, 0);
        b.try_into().unwrap()
    }
}

/// `FS G` reply: how the image will be sent (14 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageInfo {
    pub status: u8,
    /// Size of each full block.
    pub block_size: u32,
    /// Number of blocks minus one (the last block has `last_block_size`).
    pub last_block_index: u32,
    pub last_block_size: u32,
}

impl ImageInfo {
    pub const SIZE: usize = 14;

    pub fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Le::new(data, "FS G");
        let header = r.u8()?;
        if header != super::STX {
            return Err(Error::Protocol(format!("FS G reply starts with {header:#04x}, expected STX")));
        }
        Ok(ImageInfo {
            status: r.u8()?,
            block_size: r.u32()?,
            last_block_index: r.u32()?,
            last_block_size: r.u32()?,
        })
    }

    pub fn total_bytes(&self) -> u64 {
        (self.block_size as u64 * self.last_block_index as u64).saturating_add(self.last_block_size as u64)
    }
}

/// `DICEGetEncryptedBytes`: obfuscation used by `ESC #` to unlock Digital ICE.
pub fn dice_encrypt(plain: &[u8]) -> Vec<u8> {
    const KEY1: [u8; 5] = [0xc6, 0x30, 0xb8, 0x53, 0x9c];
    const KEY2: [u8; 8] = [0x81, 0x79, 0xf9, 0x44, 0x97, 0x1a, 0x5d, 0x36];
    plain
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let x = (p ^ KEY1[i % KEY1.len()]).rotate_right(3);
            (x ^ KEY2[i % KEY2.len()]).rotate_left(3)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::mock::V850_FS_I;

    #[test]
    fn v850_extended_identity() {
        assert_eq!(V850_FS_I.len(), ExtIdentity::SIZE);
        let id = ExtIdentity::parse(V850_FS_I).unwrap();
        assert_eq!(id.command_level_str(), "B8");
        assert_eq!(id.basic_resolution, 4800);
        assert_eq!(id.min_resolution, 25);
        assert_eq!(id.max_resolution, 12800);
        assert_eq!(id.fb_area, (40800, 56160)); // 8.5 x 11.7 in
        assert_eq!(id.tpu_area, (28320, 46560));
        assert_eq!(id.tpu2_area, (38400, 48000));
        assert_eq!(id.product_name, "GT-X980");
        assert_eq!(id.rom_version, "1.11");
        assert_eq!((id.input_bit_depth, id.output_bit_depth), (16, 16));
    }

    #[test]
    fn v850_identity() {
        // Data block of the ESC I reply (after the 4-byte info block), truncated.
        let id = Identity::parse(b"B8R2\x00R<\x00R\x80\x0cA@j@\x92").unwrap();
        assert_eq!(id.command_level, *b"B8");
        assert_eq!(id.resolutions, vec![50, 60, 3200]);
        assert_eq!((id.max_width, id.max_height), (27200, 37440));
    }

    #[test]
    fn scan_parameters_round_trip() {
        let p = ScanParameters {
            x_resolution: 2400,
            y_resolution: 2400,
            width: 1000,
            height: 2000,
            color: 0x13,
            data_format: 16,
            option_control: option_control::ENABLE,
            film_type: 1,
            light_intensity: 0x1234,
            ..Default::default()
        };
        let b = p.to_bytes();
        assert_eq!(&b[..4], &2400u32.to_le_bytes());
        assert_eq!(b[24], 0x13);
        assert_eq!(&b[42..44], &[0x34, 0x12]);
        assert_eq!(ScanParameters::parse(&b).unwrap(), p);
    }

    #[test]
    fn dice_matches_reference() {
        // Computed by hand from DICEGetEncryptedBytes for the first byte:
        // 0x00 ^ 0xc6 = 0xc6, ror 3 = 0xd8, ^ 0x81 = 0x59, rol 3 = 0xca.
        assert_eq!(dice_encrypt(&[0x00])[0], 0xca);
        // VueScan 9.8.60 on the V850 (captures/vuescan/usb-capture, frame
        // 324939): the first 32 bytes of the FS S reply, then the ESC #
        // block it sent, which the scanner ACKed.
        let fs_s = b"\x20\x03\0\0\x40\x06\0\0\x63\0\0\0\xf0\x08\0\0\0\x07\0\0\x60\x0a\0\0\x13\x10\x01\x01\x02\x03\0\0";
        let sent = b"\xea\xf8\x77\x71\x60\x10\xda\x09\x3c\x57\x09\x12\xf4\x8b\x76\x77\x3c\x74\x9c\xbe\x1a\xea\x52\xe2\x83\x1d\xfe\x9b\xed\x4f\x2c\x81";
        assert_eq!(dice_encrypt(fs_s), sent);
    }

    #[test]
    fn status_errors() {
        let s = Status { tpu: tpu_status::INSTALLED | tpu_status::COVER_OPEN, ..Default::default() };
        assert_eq!(s.error(), Some(StatusError::TpuCoverOpen));
        assert!(s.tpu_installed());
        assert_eq!(Status::default().error(), None);
    }

    #[test]
    fn short_and_wrong_replies() {
        assert!(ExtIdentity::parse(&V850_FS_I[..20]).is_err());
        assert!(ImageInfo::parse(&[0x02, 0, 1, 0]).is_err(), "cut short");
        let err = ImageInfo::parse(&[0x15; ImageInfo::SIZE]).unwrap_err().to_string();
        assert!(err.contains("expected STX"), "{err}");
        let info = ImageInfo::parse(&[0x02, 0, 0x10, 0, 0, 0, 2, 0, 0, 0, 0x08, 0, 0, 0]).unwrap();
        assert_eq!(info.total_bytes(), 16 * 2 + 8);
        // Identity: a dumb scanner, no resolutions, no area.
        let id = Identity::parse(b"D1").unwrap();
        assert!(id.is_dumb() && id.resolutions.is_empty() && (id.max_width, id.max_height) == (0, 0));
        assert!(!Identity::parse(b"B8").unwrap().is_dumb());
    }

    #[test]
    fn hardware_property() {
        let mut b = vec![0x60, 0x09, 1, 2, 3, 4];
        b.extend([0; 8]);
        for list in [&[300u16, 600][..], &[300]] {
            list.iter().for_each(|v| b.extend(v.to_le_bytes()));
            b.extend([0, 0]);
        }
        let hw = HwProperty::parse(&b).unwrap();
        assert_eq!((hw.standard_resolution, hw.sensor, hw.color_sequence, hw.line_spacing), (2400, 1, 2, (3, 4)));
        assert_eq!((hw.x_resolutions, hw.y_resolutions), (vec![300, 600], vec![300]));
        assert!(HwProperty::parse(&b[..b.len() - 2]).is_err(), "a list without its end");
    }

    #[test]
    fn errors_as_text() {
        use StatusError::*;
        let all = [TrayClose, DoubleFeed, AdfCoverOpen, PaperEmpty, PaperJam, AdfError, LampError, TpuCoverOpen, TpuError, Busy, Fatal];
        let texts: Vec<String> = all.iter().map(|e| e.to_string()).collect();
        assert!(texts.iter().all(|t| !t.is_empty()));
        assert_eq!(texts.iter().collect::<std::collections::BTreeSet<_>>().len(), all.len(), "each its own");
    }
}
