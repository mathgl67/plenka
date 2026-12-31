// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from Epson Scan 2, Copyright (C) SEIKO EPSON Corporation (LGPL-2.1).

//! High-level scan requests for ESC/I scanners (subset of `CESCIAccessor`).

use super::types::{gamma_channel, option_control, ExtIdentity, ScanParameters};
use super::{Esci, PassTimes, ScanEnd};
use crate::transport::Transport;
use crate::{Error, Result};
use std::time::Instant;

/// Where the light comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Reflective scan on the glass.
    Flatbed,
    /// Transparency unit, area 1 (`ESC e 0x01`): film holders. On the V850
    /// the optics focus at the holder height (Epson Scan's 2.5 mm).
    Transparency,
    /// Transparency unit, area 2 (`ESC e 0x05`, "film area guide"): the
    /// larger area for film on the glass. On the V850 the optics focus at
    /// the glass (0.0 mm): film in a holder scanned here is visibly softer.
    TransparencyArea2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorFormat {
    Gray8,
    Gray16,
    Rgb24,
    Rgb48,
}

impl ColorFormat {
    /// (color mode, data format) bytes of `FS W`.
    fn codes(self) -> (u8, u8) {
        match self {
            ColorFormat::Gray8 => (COLOR_MONO, BIT_DEPTH_8),
            ColorFormat::Gray16 => (COLOR_MONO, BIT_DEPTH_16),
            ColorFormat::Rgb24 => (COLOR_RGB, BIT_DEPTH_8),
            ColorFormat::Rgb48 => (COLOR_RGB, BIT_DEPTH_16),
        }
    }

    pub fn samples_per_pixel(self) -> u32 {
        match self {
            ColorFormat::Gray8 | ColorFormat::Gray16 => 1,
            ColorFormat::Rgb24 | ColorFormat::Rgb48 => 3,
        }
    }

    pub fn bits_per_sample(self) -> u32 {
        match self {
            ColorFormat::Gray8 | ColorFormat::Rgb24 => 8,
            ColorFormat::Gray16 | ColorFormat::Rgb48 => 16,
        }
    }

    pub fn bytes_per_pixel(self) -> u32 {
        self.samples_per_pixel() * self.bits_per_sample() / 8
    }
}

const COLOR_MONO: u8 = 0x00;
/// Pixel-sequential RGB (`kColorModePixelSeq`).
const COLOR_RGB: u8 = 0x13;
const BIT_DEPTH_8: u8 = 0x08;
const BIT_DEPTH_16: u8 = 0x10;

/// Film type byte of `FS W` (`kESFilmType*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilmType {
    /// Slides, and also black & white negatives in Epson Scan 2.
    Positive = 0,
    /// Color negatives.
    Negative = 1,
}

/// Focus range accepted by `ESC p`, in mm (Epson Scan 2's FOCUS_MIN/MAX).
pub const FOCUS_RANGE_MM: (f64, f64) = (-2.0, 6.0);

/// `ESC p` value for a focus position in mm: 0x40 + tenths of a millimetre.
pub fn focus_command(mm: f64) -> u8 {
    let mm = mm.clamp(FOCUS_RANGE_MM.0, FOCUS_RANGE_MM.1);
    ((mm * 10.0) + 0x40 as f64).round().min(0xFE as f64) as u8
}

/// Focus position in mm from an `ESC q` value.
pub fn focus_mm(command: u8) -> f64 {
    (command as f64 - 0x40 as f64) / 10.0
}

/// Gamma correction modes (`FS W` byte, `kESGammaMode*`).
pub mod gamma {
    /// Linear: what film processing wants.
    pub const LINEAR: u8 = 0x03;
    pub const G18: u8 = 0x04;
}

/// Same as Epson Scan 2's default transfer buffer.
pub const DEFAULT_BUFFER_SIZE: u32 = 256 * 1024;

/// Digital ICE pass, transparency unit only (`ScanForFilmICE`): an RGB
/// pass, then `ESC #`, then an infrared pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IcePass {
    /// Visible light pass (`ESC e 0x04`).
    Rgb,
    /// Infrared pass (`ESC e 0x03`).
    Infrared,
    /// Infrared pass, "ICE Lite" (`ESC e 0x06`).
    InfraredLite,
}

/// What to scan.
#[derive(Debug, Clone)]
pub struct ScanRequest {
    pub source: Source,
    pub color: ColorFormat,
    /// Dots per inch, same in both directions.
    pub resolution: u32,
    /// Area in inches: (left, top, width, height). `None` = whole source area.
    pub area: Option<(f64, f64, f64, f64)>,
    pub gamma: u8,
    /// Only used with the transparency unit.
    pub film_type: FilmType,
    /// Focus in mm (`None` = leave the scanner's current focus).
    pub focus: Option<f64>,
    /// Digital ICE pass, with [`Source::Transparency`] only.
    pub ice: Option<IcePass>,
    /// `FS W` scanning mode byte: 0 normal, 1 "high speed" for Epson Scan 2.
    /// VueScan uses 1 on the V850.
    pub scanning_mode: u8,
    /// Gain of the linear gamma tables (`ESC z`) sent before `FS W`
    /// (VueScan sends 3.6 for color negatives). `None`: identity tables.
    /// They are sent every time: the scanner keeps the last ones, even
    /// through `ESC @`, and Epson Scan leaves inverted ones.
    pub table_gain: Option<f64>,
    /// Readings per output line: the scan runs at `samples` times the
    /// vertical resolution and each group of lines is averaged (VueScan's
    /// "Number of samples"). 1 = normal.
    pub samples: u32,
    pub buffer_size: u32,
    /// Lines per block, instead of what fits in `buffer_size` (VueScan: 2
    /// for the visible pass, 8 for the infrared one).
    pub block_lines: Option<u8>,
    /// The visible pass of a Digital ICE scan as a plain film scan (`ESC e
    /// 0x01`), as VueScan does, instead of Epson Scan 2's 0x04.
    pub ice_rgb_plain: bool,
    /// Of a whole holder seen window by window (Canon's FS4000US): what is
    /// between the two windows of an opening too, for a panoramic picture.
    pub across_windows: bool,
}

/// `ESC m` identity matrix (1.0 = 0x20 on the diagonal), as VueScan and
/// Epson Scan 2 send it.
pub const IDENTITY_MATRIX: [u8; 9] = [0x20, 0, 0, 0, 0x20, 0, 0, 0, 0x20];

/// The gamma tables sent before every scan, by channel: the master table
/// too, which Epson Scan 2 uses (it would apply over R, G and B).
pub const TABLE_CHANNELS: [u8; 4] = [gamma_channel::MASTER, gamma_channel::RED, gamma_channel::GREEN, gamma_channel::BLUE];

/// A linear 256-entry gamma table with `gain`, clipped at 255.
pub fn linear_table(gain: f64) -> [u8; 256] {
    std::array::from_fn(|i| (i as f64 * gain).round().min(255.0) as u8)
}

impl Default for ScanRequest {
    fn default() -> Self {
        ScanRequest {
            source: Source::Flatbed,
            color: ColorFormat::Rgb24,
            resolution: 300,
            area: None,
            gamma: gamma::G18,
            film_type: FilmType::Positive,
            focus: None,
            ice: None,
            scanning_mode: 0,
            samples: 1,
            table_gain: None,
            buffer_size: DEFAULT_BUFFER_SIZE,
            block_lines: None,
            ice_rgb_plain: false,
            across_windows: false,
        }
    }
}

impl ScanRequest {
    /// Maximum area of the source, in inches.
    pub fn source_size(&self, id: &ExtIdentity) -> (f64, f64) {
        let (w, h) = match self.source {
            Source::Flatbed => id.fb_area,
            Source::Transparency => id.tpu_area,
            Source::TransparencyArea2 => id.tpu2_area,
        };
        let basic = id.basic_resolution.max(1) as f64;
        (w as f64 / basic, h as f64 / basic)
    }

    /// Build the `FS W` block, like `CreateScanningParametersParam`.
    pub fn to_parameters(&self, id: &ExtIdentity) -> Result<ScanParameters> {
        if self.resolution < id.min_resolution || self.resolution > id.max_resolution {
            return Err(Error::Invalid(format!(
                "resolution {} dpi outside {}..={}",
                self.resolution, id.min_resolution, id.max_resolution
            )));
        }
        let samples = self.samples.max(1);
        let y_res = self.resolution * samples;
        if y_res > id.max_resolution {
            return Err(Error::Invalid(format!("{} samples at {} dpi exceed {} dpi", samples, self.resolution, id.max_resolution)));
        }
        let res = self.resolution as f64;
        let (max_w, max_h) = self.source_size(id);
        // FS I gives no area for what the scanner lacks: the transparency
        // unit of an Expression XL without the option, the second film
        // area of the scanners with one lens.
        if max_w <= 0.0 || max_h <= 0.0 {
            return Err(Error::Invalid(match self.source {
                Source::Flatbed => "the scanner reports no flatbed area".into(),
                Source::Transparency => "no transparency unit attached (the scanner reports no film area)".into(),
                Source::TransparencyArea2 => {
                    "the scanner has no second film area for film on the glass: use the film holder area".into()
                }
            }));
        }
        let (left, top, width, height) = self.area.unwrap_or((0.0, 0.0, max_w, max_h));
        // Clip to the source area, like SetScanAreaInPixel. Vertically in
        // output lines, then times `samples`.
        let px = |inches: f64| (inches * res).floor().max(0.0) as u32;
        let (max_px_w, max_px_h) = (px(max_w), px(max_h));
        let x = px(left).min(max_px_w);
        let y = px(top).min(max_px_h);
        let w = px(width).min(max_px_w - x);
        let h = px(height).min(max_px_h - y);
        let (y, h) = (y * samples, h * samples);
        if w == 0 || h == 0 {
            return Err(Error::Invalid("scan area is empty".into()));
        }
        if w > id.max_width_pixels {
            return Err(Error::Invalid(format!("width {w} px exceeds the scanner's {} px", id.max_width_pixels)));
        }

        let bytes_per_row = w * self.color.bytes_per_pixel();
        let mut lines = (self.buffer_size / bytes_per_row).min(0xFF);
        if lines > 1 && !lines.is_multiple_of(2) {
            lines -= 1;
        }
        if let Some(n) = self.block_lines {
            // Some models take only even numbers of lines.
            if n == 0 || (n > 1 && n % 2 != 0) {
                return Err(Error::Invalid(format!("{n} lines per block: 1 or an even number")));
            }
            lines = n as u32;
        }
        if lines == 0 {
            return Err(Error::Invalid("one line does not fit in the transfer buffer".into()));
        }

        let (color, data_format) = self.color.codes();
        let option = match (self.source, self.ice) {
            (Source::Flatbed, None) => option_control::DISABLE,
            (Source::Transparency, None) => option_control::ENABLE,
            (Source::TransparencyArea2, None) => option_control::TPU_AREA_GUIDE,
            (Source::Transparency, Some(IcePass::Rgb)) if self.ice_rgb_plain => option_control::ENABLE,
            (Source::Transparency, Some(IcePass::Rgb)) => option_control::DICE_RGB,
            (Source::Transparency, Some(IcePass::Infrared)) => option_control::DICE_INFRARED,
            (Source::Transparency, Some(IcePass::InfraredLite)) => option_control::DICE_LITE_INFRARED,
            (_, Some(_)) => return Err(Error::Invalid("Digital ICE needs the transparency unit (area 1)".into())),
        };
        Ok(ScanParameters {
            x_resolution: self.resolution,
            y_resolution: y_res,
            x_offset: x,
            y_offset: y,
            width: w,
            height: h,
            color,
            data_format,
            option_control: option,
            scanning_mode: self.scanning_mode,
            block_line_number: lines as u8,
            gamma_correction: self.gamma,
            threshold: 0x80,
            film_type: if self.source == Source::Flatbed { 0 } else { self.film_type as u8 },
            ..Default::default()
        })
    }
}

/// A scanned image: rows top to bottom, samples interleaved, 16-bit
/// samples little-endian as the scanner sends them.
#[derive(Debug, Clone)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub color: ColorFormat,
    pub resolution: u32,
    pub data: Vec<u8>,
}

impl Image {
    pub fn bytes_per_row(&self) -> usize {
        (self.width * self.color.bytes_per_pixel()) as usize
    }

    /// Average each group of `n` rows into one (a trailing partial group is
    /// dropped). 16-bit samples are averaged as such.
    pub fn average_rows(&mut self, n: u32) {
        if n <= 1 {
            return;
        }
        let row = self.bytes_per_row();
        let out_rows = self.height / n;
        let sixteen = self.color.bits_per_sample() == 16;
        let mut out = Vec::with_capacity(out_rows as usize * row);
        for r in 0..out_rows as usize {
            let group = &self.data[r * n as usize * row..(r + 1) * n as usize * row];
            if sixteen {
                for i in (0..row).step_by(2) {
                    let sum: u32 = (0..n as usize).map(|k| u16::from_le_bytes([group[k * row + i], group[k * row + i + 1]]) as u32).sum();
                    out.extend_from_slice(&(((sum + n / 2) / n) as u16).to_le_bytes());
                }
            } else {
                for i in 0..row {
                    let sum: u32 = (0..n as usize).map(|k| group[k * row + i] as u32).sum();
                    out.push(((sum + n / 2) / n) as u8);
                }
            }
        }
        self.data = out;
        self.height = out_rows;
    }
}

/// Progress callback: (bytes received, total bytes expected); it returns
/// `false` to cancel the scan.
pub type Progress<'a> = &'a mut dyn FnMut(u64, u64) -> bool;

/// Pixels a scanner may add to the size asked, to round it.
const SIZE_SPARE: u32 = 64;

/// Bytes a scan may send past twice its image's, whatever its size.
const BLOCK_SPARE: u64 = 1 << 20;

/// Whether the size the scanner took (`set`) is about the one `asked`: a
/// wrong answer must not make room for gigabytes, nor an image without
/// pixels. At the resolution asked: another would be another place on the
/// film.
fn check_size(asked: &ScanParameters, set: &ScanParameters) -> Result<()> {
    let near = |set: u32, asked: u32| set > 0 && set <= asked.saturating_add(SIZE_SPARE);
    if (set.x_resolution, set.y_resolution) != (asked.x_resolution, asked.y_resolution) {
        return Err(Error::Protocol(format!("the scanner answers {} x {} dpi instead of {} x {}", set.x_resolution, set.y_resolution, asked.x_resolution, asked.y_resolution)));
    }
    if near(set.width, asked.width) && near(set.height, asked.height) {
        return Ok(());
    }
    Err(Error::Protocol(format!("the scanner answers {} x {} pixels instead of {} x {}", set.width, set.height, asked.width, asked.height)))
}

impl<T: Transport> Esci<T> {
    /// Run a scan (port of `CESCIAccessor::Scan` + `ScanForNormal`).
    pub fn scan_image(&mut self, req: &ScanRequest, progress: Progress<'_>) -> Result<Option<Image>> {
        let start = Instant::now();
        let id = self.extended_identity()?;
        if let Some(e) = self.status()?.error() {
            return Err(Error::Scanner(e));
        }
        let params = req.to_parameters(&id)?;
        // Select the light source first, like SetOptionControl (ESC e).
        self.set_option_unit(params.option_control)?;
        if let Some(mm) = req.focus {
            self.set_focus(focus_command(mm))?;
        }
        // Tables and matrix every time: the scanner keeps whatever the
        // last program loaded (Epson Scan's inverted tables included).
        let t = linear_table(req.table_gain.unwrap_or(1.0));
        for ch in TABLE_CHANNELS {
            match self.set_gamma_table(ch, &t) {
                // Older scanners may have no master table (SANE's epson2
                // loads only R, G and B): theirs are enough.
                Err(Error::Refused { .. }) if ch == gamma_channel::MASTER => {}
                r => r?,
            }
        }
        self.set_color_matrix_raw(&IDENTITY_MATRIX)?;
        self.set_scanning_parameters(&params)?;

        // What the scanner actually accepted.
        let set = self.scanning_parameters()?;
        check_size(&params, &set)?;
        let total = set.width as u64 * set.height as u64 * req.color.bytes_per_pixel() as u64;
        let mut data = Vec::with_capacity(total as usize);
        let setup = start.elapsed();
        // Twice what the image takes: more than any rounding of the blocks.
        let end = self.scan_within(2 * total + BLOCK_SPARE, |block| {
            data.extend_from_slice(block);
            Ok(progress(data.len() as u64, total))
        })?;
        if end == ScanEnd::Cancelled {
            return Ok(None);
        }
        if (data.len() as u64) < total {
            return Err(Error::Protocol(format!("the scanner sent {} bytes of the {total} of the image", data.len())));
        }
        self.passes.push(PassTimes { setup, ..self.times });
        let row = (set.width * req.color.bytes_per_pixel()) as usize;
        let height = (data.len() / row) as u32;
        data.truncate(height as usize * row);
        let mut img = Image { width: set.width, height, color: req.color, resolution: set.x_resolution, data };
        img.average_rows(set.y_resolution / set.x_resolution.max(1));
        Ok(Some(img))
    }

    /// Digital ICE film scan (`ScanForFilmICE`): the visible pass with
    /// `req.color`, `ESC #`, then the infrared pass in `ir_color` (Epson
    /// uses 8-bit gray). Same area and resolution for both.
    pub fn scan_ice(
        &mut self,
        req: &ScanRequest,
        ir_color: ColorFormat,
        lite: bool,
        progress: Progress<'_>,
    ) -> Result<Option<(Image, Image)>> {
        let rgb_req = ScanRequest { ice: Some(IcePass::Rgb), ..req.clone() };
        let Some(rgb) = self.scan_image(&rgb_req, &mut *progress)? else { return Ok(None) };
        self.use_dice()?;
        // The infrared pass only finds defects: no oversampling (VueScan
        // does the same).
        let ir_req = ScanRequest {
            color: ir_color,
            samples: 1,
            ice: Some(if lite { IcePass::InfraredLite } else { IcePass::Infrared }),
            ..req.clone()
        };
        let Some(ir) = self.scan_image(&ir_req, progress)? else { return Ok(None) };
        Ok(Some((rgb, ir)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v850() -> ExtIdentity {
        crate::transport::mock::v850_identity()
    }

    #[test]
    fn full_flatbed_at_150() {
        let req = ScanRequest { resolution: 150, ..Default::default() };
        let p = req.to_parameters(&v850()).unwrap();
        assert_eq!((p.width, p.height), (1275, 1755)); // 8.5 x 11.7 in
        assert_eq!((p.color, p.data_format), (0x13, 0x08));
        // 256 KiB / (1275 * 3) = 68 lines (even).
        assert_eq!(p.block_line_number, 68);
        assert_eq!(p.option_control, option_control::DISABLE);
    }

    #[test]
    fn samples_double_the_vertical_resolution() {
        let req = ScanRequest { resolution: 800, area: Some((0.1, 0.5, 1.0, 2.0)), samples: 2, ..Default::default() };
        let p = req.to_parameters(&v850()).unwrap();
        assert_eq!((p.x_resolution, p.y_resolution), (800, 1600));
        assert_eq!((p.x_offset, p.y_offset, p.width, p.height), (80, 800, 800, 3200));
        let mut img = Image { width: 2, height: 3, color: ColorFormat::Gray16, resolution: 800, data: vec![] };
        for v in [100u16, 200, 300, 401, 7, 7] {
            img.data.extend_from_slice(&v.to_le_bytes());
        }
        img.average_rows(2);
        assert_eq!((img.height, img.data.len()), (1, 4));
        assert_eq!(u16::from_le_bytes([img.data[0], img.data[1]]), 200);
        assert_eq!(u16::from_le_bytes([img.data[2], img.data[3]]), 301);
    }

    #[test]
    fn area_is_clipped() {
        let req = ScanRequest { resolution: 100, area: Some((8.0, 0.0, 2.0, 1.0)), ..Default::default() };
        let p = req.to_parameters(&v850()).unwrap();
        assert_eq!((p.x_offset, p.width, p.height), (800, 50, 100));
    }

    #[test]
    fn transparency_unit() {
        let req = ScanRequest {
            source: Source::Transparency,
            color: ColorFormat::Rgb48,
            resolution: 2400,
            ..Default::default()
        };
        let p = req.to_parameters(&v850()).unwrap();
        assert_eq!(p.option_control, option_control::ENABLE);
        let ice = |pass| ScanRequest { ice: Some(pass), ..req.clone() }.to_parameters(&v850()).unwrap().option_control;
        assert_eq!(ice(IcePass::Rgb), option_control::DICE_RGB);
        assert_eq!(ice(IcePass::Infrared), option_control::DICE_INFRARED);
        let flat = ScanRequest { source: Source::Flatbed, ice: Some(IcePass::Rgb), ..Default::default() };
        assert!(flat.to_parameters(&v850()).is_err());
        assert_eq!(p.data_format, 0x10);
        assert_eq!((p.width, p.height), (14160, 23280));
        assert_eq!(p.block_line_number, 2); // 84960 bytes per row
    }

    #[test]
    fn vuescan_table() {
        // As captured from VueScan 9.8.60 on the V850.
        let t = linear_table(3.6);
        assert_eq!(&t[..11], &[0, 4, 7, 11, 14, 18, 22, 25, 29, 32, 36]);
        assert_eq!((t[70], t[71], t[255]), (252, 255, 255));
    }

    #[test]
    fn focus_conversion() {
        assert_eq!(focus_command(0.0), 0x40);
        assert_eq!(focus_command(2.5), 0x59);
        assert_eq!(focus_command(-5.0), 0x40 - 20);
        assert_eq!(focus_mm(0x59), 2.5);
    }

    use crate::transport::mock::{scan_ice_script, scan_image_script as scan_script, MockTransport};

    fn gray16(values: &[u16]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    #[test]
    fn scan_image_sequence() {
        // 4 x 2 px at 100 dpi, 2 samples: the scanner sends 4 rows.
        let req = ScanRequest {
            source: Source::Transparency,
            color: ColorFormat::Gray16,
            resolution: 100,
            area: Some((0.0, 0.0, 0.04, 0.02)),
            gamma: gamma::LINEAR,
            table_gain: Some(3.6),
            samples: 2,
            ..Default::default()
        };
        let rows = gray16(&[10, 20, 30, 40, 12, 22, 32, 42, 100, 200, 300, 400, 300, 400, 500, 600]);
        let mut s = Esci::new(MockTransport::new(scan_script(&req, &rows, 12)));
        let mut calls = Vec::new();
        let img = s.scan_image(&req, &mut |got, total| {
            calls.push((got, total));
            true
        }).unwrap().unwrap();
        assert!(s.into_inner().finished());
        assert_eq!((img.width, img.height, img.resolution), (4, 2, 100));
        assert_eq!(img.data, gray16(&[11, 21, 31, 41, 200, 300, 400, 500]));
        assert_eq!(calls, vec![(12, 32), (24, 32), (32, 32)]);
    }

    fn hex(data: &[u8]) -> String {
        data.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// What is sent, byte for byte: `FS W` as VueScan sent it to a V850 for
    /// a frame at 800 x 1600 dpi (`captures/vuescan/usb-capture`), but the
    /// threshold, which only counts on 1 bit.
    #[test]
    fn a_frame_as_captured() {
        const FS_W: &str = "200300004006000063000000f008000000070000600a0000\
                            1310010102030000008000000001\
                            0000000000000000000000000000000000000000000000000000";
        let at = |px: u32| px as f64 / 800.0 + 1e-6;
        let req = ScanRequest {
            source: Source::Transparency,
            color: ColorFormat::Rgb48,
            resolution: 800,
            area: Some((at(99), at(1144), at(1792), at(1328))),
            gamma: gamma::LINEAR,
            film_type: FilmType::Negative,
            samples: 2,
            scanning_mode: 1,
            block_lines: Some(2),
            ..Default::default()
        };
        assert_eq!(hex(&req.to_parameters(&v850()).unwrap().to_bytes()), FS_W);
        // The whole exchange, in order.
        use crate::transport::mock::Step::Write;
        let image = vec![0; 1792 * 2656 * 6];
        let script = scan_script(&req, &image, 0x5400);
        let sent: Vec<String> = script.iter().filter_map(|s| if let Write(w) = s { Some(hex(&w[..w.len().min(64)])) } else { None }).collect();
        let table = |channel: &str| format!("{channel}{}", (0..63).map(|v| format!("{v:02x}")).collect::<String>());
        let tables = ["4d", "52", "47", "42"].map(table);
        let z = |i: usize| ["1b7a", &tables[i]];
        let expected = [&["1c49", "1c46", "1b65", "01"][..], &z(0), &z(1), &z(2), &z(3), &["1b6d", "200000002000000020", "1c57", FS_W, "1c53", "1c47"]].concat();
        assert_eq!(sent[..expected.len()], expected);
        assert!(sent[expected.len()..].iter().all(|s| s == "06"));
        // The mock takes nothing else.
        let mut s = Esci::new(MockTransport::new(script));
        let img = s.scan_image(&req, &mut |_, _| true).unwrap().unwrap();
        assert!(s.into_inner().finished());
        assert_eq!((img.width, img.height, img.resolution), (1792, 1328, 800));
    }

    /// The image has the size the scanner answers, a little off the one
    /// asked.
    #[test]
    fn a_size_the_scanner_rounds() {
        use crate::transport::mock::Step::{Read, Write};
        let req = ScanRequest { color: ColorFormat::Gray16, resolution: 100, area: Some((0.0, 0.0, 0.05, 0.03)), ..Default::default() };
        let rows = gray16(&(0..8 * 2).collect::<Vec<u16>>());
        let mut script = scan_script(&req, &rows, 12);
        let i = script.iter().position(|s| matches!(s, Write(w) if w[..] == [crate::esci::FS, b'S'])).unwrap();
        let set = ScanParameters { width: 8, height: 2, ..req.to_parameters(&v850()).unwrap() };
        script[i + 1] = Read(set.to_bytes().to_vec());
        let mut total = 0;
        let img = Esci::new(MockTransport::new(script)).scan_image(&req, &mut |_, t| {
            total = t;
            true
        }).unwrap().unwrap();
        assert_eq!((img.width, img.height, total), (8, 2, 32));
        assert_eq!(img.data, rows);
    }

    /// The lid open: told before anything is sent for the scan.
    #[test]
    fn a_cover_open_before_a_scan() {
        use crate::esci::types::{tpu_status, Status, StatusError};
        use crate::transport::mock::Step::Read;
        let req = ScanRequest { source: Source::Transparency, resolution: 100, area: Some((0.0, 0.0, 0.04, 0.02)), ..Default::default() };
        let mut script = scan_script(&req, &[0; 24], 12);
        let mut open = vec![0; Status::SIZE];
        open[2] = tpu_status::COVER_OPEN;
        script[3] = Read(open);
        script.truncate(4);
        let mut s = Esci::new(MockTransport::new(script));
        let r = s.scan_image(&req, &mut |_, _| true);
        assert!(matches!(r, Err(Error::Scanner(StatusError::TpuCoverOpen))));
        assert!(s.into_inner().finished());
    }

    /// Where a pass' time goes: the computer's own apart from the scanner's.
    #[test]
    fn a_pass_is_timed() {
        use std::time::Duration;
        let req = ScanRequest { resolution: 100, area: Some((0.0, 0.0, 0.04, 0.02)), ..Default::default() };
        let mut s = Esci::new(MockTransport::new(scan_script(&req, &[0; 24], 12)));
        let slow = &mut |_, _| {
            std::thread::sleep(Duration::from_millis(5));
            true
        };
        s.scan_image(&req, slow).unwrap().unwrap();
        let times = s.take_times();
        assert_eq!(times.len(), 1);
        assert!(times[0].host >= Duration::from_millis(10), "{times:?}");
        assert!(times[0].setup > Duration::ZERO && times[0].wait > Duration::ZERO && times[0].transfer > Duration::ZERO);
        assert!(s.take_times().is_empty(), "taken once");
    }

    /// What `plenka dev scan` tries, against the defaults.
    #[test]
    fn experimental_parameters() {
        let id = v850();
        let req = ScanRequest { source: Source::Transparency, color: ColorFormat::Rgb48, resolution: 2400, ice: Some(IcePass::Rgb), ..Default::default() };
        let usual = req.to_parameters(&id).unwrap();
        let plain = ScanRequest { ice_rgb_plain: true, block_lines: Some(8), ..req.clone() };
        let p = plain.to_parameters(&id).unwrap();
        assert_eq!((usual.option_control, p.option_control), (option_control::DICE_RGB, option_control::ENABLE));
        assert_eq!((usual.block_line_number, p.block_line_number), (2, 8));
        let ir = ScanRequest { ice: Some(IcePass::Infrared), ..plain }.to_parameters(&id).unwrap();
        assert_eq!(ir.option_control, option_control::DICE_INFRARED, "the visible pass alone changes");
        for n in [0, 3] {
            let e = ScanRequest { block_lines: Some(n), ..req.clone() }.to_parameters(&id).unwrap_err();
            assert!(e.to_string().contains("lines per block"), "{e}");
        }
    }

    #[test]
    fn a_refused_master_table_is_skipped() {
        use crate::esci::{ESC, NAK};
        use crate::transport::mock::Step::{Read, Write};
        let req = ScanRequest { resolution: 100, area: Some((0.0, 0.0, 0.02, 0.01)), ..Default::default() };
        let mut script = scan_script(&req, &[0; 6], 6);
        // The master table's ESC z (the first): NAK, its table not sent.
        let z = script.iter().position(|s| matches!(s, Write(w) if w[..] == [ESC, b'z'])).unwrap();
        script.splice(z..z + 4, [Write(vec![ESC, b'z']), Read(vec![NAK])]);
        let mut s = Esci::new(MockTransport::new(script));
        assert!(s.scan_image(&req, &mut |_, _| true).unwrap().is_some());
        assert!(s.into_inner().finished());
        // Any other table refused stops the scan.
        let mut script = scan_script(&req, &[0; 6], 6);
        script.splice(z + 4..z + 8, [Write(vec![ESC, b'z']), Read(vec![NAK])]);
        script.truncate(z + 6);
        let mut s = Esci::new(MockTransport::new(script));
        assert!(s.scan_image(&req, &mut |_, _| true).unwrap_err().to_string().contains("ESC z"));
    }

    /// What the scanner says it will send is checked before room is made
    /// for it.
    #[test]
    fn a_scan_of_a_wild_size_is_refused() {
        use crate::esci::{FS, STX};
        use crate::transport::mock::Step::{Read, Write};
        let req = ScanRequest { resolution: 100, area: Some((0.0, 0.0, 0.04, 0.02)), ..Default::default() };
        let script = scan_script(&req, &[0; 24], 12);
        let after = |command: u8| script.iter().position(|s| matches!(s, Write(w) if w[..] == [FS, command])).unwrap() + 1;
        let set = req.to_parameters(&v850()).unwrap();
        for (width, height) in [(0, set.height), (set.width, 0), (u32::MAX, set.height), (set.width, u32::MAX)] {
            let mut script = script.clone();
            script[after(b'S')] = Read(ScanParameters { width, height, ..set }.to_bytes().to_vec());
            script.truncate(after(b'S') + 1);
            let e = Esci::new(MockTransport::new(script)).scan_image(&req, &mut |_, _| true).unwrap_err().to_string();
            assert!(e.contains(&format!("{width} x {height}")), "{e}");
        }
        // Another resolution than asked.
        for (x_resolution, y_resolution) in [(200, 100), (100, 0)] {
            let mut script = script.clone();
            script[after(b'S')] = Read(ScanParameters { x_resolution, y_resolution, ..set }.to_bytes().to_vec());
            script.truncate(after(b'S') + 1);
            let e = Esci::new(MockTransport::new(script)).scan_image(&req, &mut |_, _| true).unwrap_err().to_string();
            assert!(e.contains(&format!("{x_resolution} x {y_resolution} dpi")), "{e}");
        }
        // Fewer lines than its size says.
        let e = Esci::new(MockTransport::new(scan_script(&req, &[0; 12], 12))).scan_image(&req, &mut |_, _| true).unwrap_err().to_string();
        assert!(e.contains("12 bytes of the 24"), "{e}");
        // Blocks: their size, how many less one, the last one's size.
        for blocks in [[u32::MAX, 1, 12], [12, u32::MAX, 12], [12, 1, u32::MAX], [0, 1, 0]] {
            let mut script = script.clone();
            let mut info = vec![STX, 0];
            blocks.iter().for_each(|v| info.extend_from_slice(&v.to_le_bytes()));
            script[after(b'G')] = Read(info);
            script.truncate(after(b'G') + 1);
            // Refused, the scanner is reset.
            script.extend([Write(vec![crate::esci::ESC, b'@']), Read(vec![crate::esci::ACK])]);
            let e = Esci::new(MockTransport::new(script)).scan_image(&req, &mut |_, _| true).unwrap_err().to_string();
            assert!(e.contains("blocks"), "{blocks:?}: {e}");
        }
    }

    #[test]
    fn scan_ice_sequence() {
        let req = ScanRequest {
            source: Source::Transparency,
            color: ColorFormat::Rgb24,
            resolution: 100,
            area: Some((0.1, 0.1, 0.02, 0.02)),
            gamma: gamma::LINEAR,
            samples: 2,
            ..Default::default()
        };
        let rgb: Vec<u8> = (0..24).collect();
        let ir = vec![200u8, 201, 202, 203];
        // The visible pass (ESC e 4), FS S, ESC # with the encrypted
        // parameters, then the infrared pass (ESC e 3) without samples.
        let script = scan_ice_script(&req, ColorFormat::Gray8, &rgb, &ir, 64);
        let mut s = Esci::new(MockTransport::new(script));
        let (rgb_img, ir_img) = s.scan_ice(&req, ColorFormat::Gray8, false, &mut |_, _| true).unwrap().unwrap();
        assert!(s.into_inner().finished());
        assert_eq!((rgb_img.width, rgb_img.height, rgb_img.color), (2, 2, ColorFormat::Rgb24));
        assert_eq!(rgb_img.data[..6], [3, 4, 5, 6, 7, 8]); // rows 0 and 1 averaged
        assert_eq!((ir_img.width, ir_img.height), (2, 2));
        assert_eq!(ir_img.data, ir);
    }

    #[test]
    fn resolution_range() {
        let req = ScanRequest { resolution: 20000, ..Default::default() };
        assert!(req.to_parameters(&v850()).is_err());
    }

    #[test]
    fn a_film_area_the_scanner_lacks_is_refused() {
        let id = ExtIdentity { tpu_area: (0, 0), tpu2_area: (0, 0), ..v850() };
        let err = |source| ScanRequest { source, resolution: 100, ..Default::default() }.to_parameters(&id).unwrap_err().to_string();
        assert!(err(Source::Transparency).contains("no transparency unit"));
        assert!(err(Source::TransparencyArea2).contains("no second film area"));
        assert!(ScanRequest { resolution: 100, ..Default::default() }.to_parameters(&id).is_ok());
    }

    #[test]
    fn transparency_area_2_for_film_on_the_glass() {
        let req = ScanRequest { source: Source::TransparencyArea2, resolution: 100, ..Default::default() };
        let p = req.to_parameters(&v850()).unwrap();
        assert_eq!(p.option_control, option_control::TPU_AREA_GUIDE);
        assert_eq!((p.width, p.height), (800, 1000)); // 8 x 10 in
        let lite = ScanRequest { source: Source::Transparency, ice: Some(IcePass::InfraredLite), ..req.clone() };
        assert_eq!(lite.to_parameters(&v850()).unwrap().option_control, option_control::DICE_LITE_INFRARED);
        let ice = ScanRequest { ice: Some(IcePass::Infrared), ..req };
        assert!(ice.to_parameters(&v850()).unwrap_err().to_string().contains("area 1"));
    }

    #[test]
    fn impossible_requests() {
        let err = |req: ScanRequest, id: &ExtIdentity| req.to_parameters(id).unwrap_err().to_string();
        let id = v850();
        assert!(err(ScanRequest { resolution: 4800, samples: 3, ..Default::default() }, &id).contains("samples"));
        assert!(err(ScanRequest { resolution: 100, area: Some((20.0, 0.0, 1.0, 1.0)), ..Default::default() }, &id).contains("empty"));
        let narrow = ExtIdentity { max_width_pixels: 100, ..id.clone() };
        assert!(err(ScanRequest { resolution: 100, ..Default::default() }, &narrow).contains("exceeds"));
        assert!(err(ScanRequest { resolution: 100, buffer_size: 10, ..Default::default() }, &id).contains("buffer"));
        // An odd line count per block is rounded down to an even one.
        let p = ScanRequest { resolution: 100, buffer_size: 850 * 3 * 5, ..Default::default() }.to_parameters(&id).unwrap();
        assert_eq!(p.block_line_number, 4);
    }
}
