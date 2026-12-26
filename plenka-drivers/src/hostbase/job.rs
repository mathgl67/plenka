// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A whole pass on the V600: find the reference mark, set the light, the
//! gains and the offsets, read white and dark, then the film.
//!
//! The commands and their order are those of the captures, also where what
//! they do is not known (`docs/v600.md` says which): the tests compare them
//! byte for byte. The carriages' positions are computed for each move and
//! compared with those the scanner tells: a pass stops at the first
//! difference, error or unexpected level.

use std::time::Duration;

use super::calibrate;
use super::calibration::Calibration;
use super::image::{infrared_columns, infrared_pixel, line_shift, realign, shift_lines, LineOffsets, Starts};
use super::motor::{self, Carriage, Move, Positions};
use super::sensor::{Place, Read, Window};
use super::{HostBase, RS};
use crate::esci::job::{gamma, linear_table, ColorFormat, FilmType, Image, Progress, ScanRequest, Source};
use crate::esci::{option_control, ScanParameters};
use crate::transport::Transport;
use crate::{Error, Result, Scanner};

/// The longest a move or a read's start may take: a preview's return home
/// is the longest seen, under a minute.
pub(super) const READY_TIMEOUT: Duration = Duration::from_secs(120);

/// The film's first line, in the scan's coordinates, is this far before
/// the position the calibration ends at (1/1600 inch).
pub(super) const ORIGIN: u32 = 349;

/// The nearest first line, in 1/1600 inch: the way there is then the
/// shortest fast move captured, 703 steps.
pub(super) const FIRST_LINE: u32 = ORIGIN + 703 - 768;

/// The film area's width, in 1/3200 inch.
pub(super) const FILM_WIDTH: u32 = 8640;

/// Longer than the film area, inches: the moves are checked after
/// ([`Pass::stays_in_range`]), from a height that can be computed with.
const FILM_LENGTH: u32 = 12;

/// The level of the read that tells whether the document mat is still in
/// the lid: at its highest without it, some hundreds with it.
pub(super) const MAT: f64 = 30000.0;

/// `1E 43` in the reads for the mark; what it does is not known.
pub(super) const FINE_MARK: [u8; 18] = [0, 0x80, 0, 0x80, 0, 0x80, 0x09, 0x78, 0xEC, 0x79, 0xF2, 0x7A, 0, 0, 0, 0, 0, 0];
/// `1E 43` in the other reads.
pub(super) const FINE: [u8; 18] = [0, 0x80, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0, 0, 0, 0, 0];

/// The resolutions captured, with what depends on them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// 3200 x 1600 dpi, as Epson Scan does for 1600 and 2400 dpi.
    Half,
    /// 3200 x 3200 dpi, as VueScan does.
    Full,
    /// 6400 x 6400 dpi, as Epson Scan does.
    Quad,
    /// The whole holder at 400 dpi, as VueScan does.
    Preview,
}

/// The preview's image as scanned, and what it has before the holder's
/// corner as the 3200 dpi scans count: measured on the 4 frames of a
/// capture, within a column and a line.
/// Two lines less than VueScan's: the sensor's carriage then stays in the
/// range seen even with the mark found at its last line.
pub(super) const PREVIEW: (u32, u32) = (1080, 3814);
pub(super) const PREVIEW_BEFORE: (u32, u32) = (3, 1);

/// The frame the captures' first 3200 dpi pass scanned, in inches: the one
/// to try first on a scanner.
pub const CAPTURED_FRAME: (f64, f64, f64, f64) = (4932.0 / 3200.0, 1416.0 / 3200.0, 2984.0 / 3200.0, 4528.0 / 3200.0);

impl Mode {
    fn y_resolution(self) -> u32 {
        match self {
            Mode::Half => 1600,
            Mode::Full => 3200,
            Mode::Quad => 6400,
            Mode::Preview => 400,
        }
    }

    fn x_resolution(self) -> u32 {
        match self {
            Mode::Half | Mode::Full => 3200,
            Mode::Quad => 6400,
            Mode::Preview => 400,
        }
    }

    pub(super) fn y_divisor(self) -> u8 {
        (self.y_resolution() / 1600).max(1) as u8
    }

    /// Its calibration's windows and times.
    pub(super) fn light(self) -> Light {
        if self == Mode::Preview {
            return Light { lit: (2371, 4531), covered: (32, 48), first: 1500, base: 3840, rest: 4012 };
        }
        if self == Mode::Quad {
            return Light { lit: (4820, 22100), covered: (200, 392), first: 4000, base: 7576, rest: 7599 };
        }
        Light { lit: (4786, 13426), covered: (100, 196), first: 4000, base: 7472, rest: 7603 }
    }

    /// Line times are a multiple of it, for the motor to follow.
    fn period_step(self) -> u32 {
        16 / self.y_divisor() as u32
    }

    /// What the calibration's line times are rounded up to.
    pub(super) fn rounding(self) -> u32 {
        self.period_step().max(8)
    }

    /// The time of a film line, `width` sensor pixels wide.
    pub(super) fn line_time(self, place: Place, width: usize) -> u32 {
        let t = if self == Mode::Quad { place.fine_line_time(width as u32) } else { place.line_time(width as u32) };
        t.next_multiple_of(self.rounding())
    }

    /// The sensor pixel (`Place::pixel`) of the scan's column 0: each
    /// program has its own, and it moves by 16 from one day to another.
    fn first_pixel(self) -> u32 {
        match self {
            Mode::Half => 9517,
            Mode::Full => 9516,
            // The same place of the film as at 3200 dpi.
            Mode::Quad => 2 * 9516 + FINE_ORIGIN as u32,
            Mode::Preview => 2360,
        }
    }
}

/// What the light's and the offsets' searches go by.
pub(super) struct Light {
    /// The sensor pixels of the film area, and covered ones.
    pub(super) lit: (u16, u16),
    pub(super) covered: (u16, u16),
    /// The first lamp time tried.
    pub(super) first: u32,
    /// The exposure of red while the offsets are searched, and the least
    /// time from the end of the longest one to the line's.
    pub(super) base: u32,
    pub(super) rest: u32,
}

/// What lights the film.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Beam {
    Visible,
    Infrared,
}

/// One pass: the area in the scan's own dots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pass {
    pub mode: Mode,
    pub light: Beam,
    /// The visible light's: for the mask of color negatives, or neutral.
    pub film: FilmType,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Pass {
    /// Columns the infrared image has more, for the same film.
    fn wider(&self) -> u32 {
        if self.light == Beam::Infrared { (self.width * 8 / 1000 + 2).max(25) } else { 0 }
    }

    /// Sensor pixels are read by 16, with more of them in infrared.
    fn padded(&self) -> u32 {
        let more = if self.light == Beam::Infrared { self.wider().max(32) } else { 0 };
        (self.width + more).next_multiple_of(16)
    }

    /// Those that count, of the padded ones.
    pub(super) fn used(&self) -> usize {
        (self.width + self.wider()) as usize
    }

    /// Sensor pixels read for those.
    fn sensor_pixels(&self) -> u32 {
        self.padded() * if self.mode == Mode::Preview { 2 } else { 1 }
    }

    fn y_1600(&self) -> u32 {
        self.y / self.mode.y_divisor() as u32
    }

    fn lines(&self) -> Result<u32> {
        let extra = LineOffsets::at(self.mode.x_resolution(), self.mode.y_resolution())?.extra_lines() as u32;
        // VueScan reads 2 lines more in visible light.
        // Epson Scan 4 more at 6400 dpi; a motor step is four lines there.
        Ok(match (self.mode, self.light) {
            (Mode::Full, Beam::Visible) => self.height + extra + 2,
            (Mode::Quad, _) => (self.height + extra + 4).next_multiple_of(4),
            _ => self.height + extra,
        })
    }

    /// Lines in each block of the image.
    fn block(&self) -> u32 {
        256 * 1024 / (self.padded() * 6)
    }

    fn check(&self) -> Result<()> {
        if self.width == 0 || self.height == 0 {
            return Err(Error::Invalid("scan area is empty".into()));
        }
        if self.mode == Mode::Preview {
            if (self.light, self.x, self.y) != (Beam::Visible, 0, 0) || !(PREVIEW.0 - 8..=PREVIEW.0).contains(&self.width) || !(PREVIEW.1 - 8..=PREVIEW.1 + 2).contains(&self.height) {
                return Err(Error::Invalid("the V600's preview is of the whole film area".into()));
            }
            return Ok(());
        }
        if self.y_1600() < FIRST_LINE {
            return Err(Error::Invalid(format!("the V600 cannot start this close to the top yet: {:.1} mm at least", FIRST_LINE as f64 / 1600.0 * 25.4)));
        }
        if self.x.saturating_add(self.width) > FILM_WIDTH * (self.mode.x_resolution() / 3200) {
            return Err(Error::Invalid("the area is wider than the V600's film area".into()));
        }
        if self.y.saturating_add(self.height) > FILM_LENGTH * self.mode.y_resolution() {
            return Err(Error::Invalid("the area is longer than the V600's film area".into()));
        }
        Ok(())
    }

    /// Whether the film's moves stay in the range seen, from where the
    /// calibration ends with the mark found at `line`.
    fn stays_in_range(&self, line: usize) -> Result<()> {
        let sensor = if self.light == Beam::Visible { 740 } else { 1780 };
        let start = Positions { lamp: 1450, sensor: sensor + 8 * (line as i32 - 69) };
        film_moves(self)?.iter().try_fold(start, |at, m| at.after(Carriage::Both, m))?;
        Ok(())
    }

    /// `1E 57`: the first 42 bytes of `FS W`'s.
    fn parameters(&self) -> Vec<u8> {
        let visible = self.light == Beam::Visible;
        let row = self.width * if visible { 6 } else { 2 };
        let epson = matches!(self.mode, Mode::Half | Mode::Quad);
        let lines = if epson { self.block() } else { (256 * 1024 / row) & !1 };
        let p = ScanParameters {
            x_resolution: self.mode.x_resolution(),
            y_resolution: self.mode.y_resolution(),
            x_offset: self.x,
            y_offset: self.y,
            width: self.width,
            height: self.height,
            color: if visible { 0x13 } else { 0x20 },
            data_format: 16,
            option_control: if visible { option_control::ENABLE } else { option_control::DICE_INFRARED },
            block_line_number: lines.min(255) as u8,
            gamma_correction: if epson { gamma::G18 } else { gamma::LINEAR },
            scanning_mode: (self.mode == Mode::Preview) as u8,
            film_type: if visible { self.film as u8 } else { 0 },
            ..Default::default()
        };
        p.to_bytes()[..42].to_vec()
    }
}

/// A pass's image: 16-bit RGB, with the padding's columns.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Scanned {
    pub data: Vec<u8>,
    pub width: usize,
    /// The sensor pixel of the first column, as 3200 dpi (6400 for a 6400
    /// dpi image) counts them.
    pub start: usize,
}

impl Scanned {
    /// A 6400 dpi image at 3200, its first `width` columns: to compare with
    /// the infrared one.
    fn halved(&self, width: usize) -> Scanned {
        let row = self.width * 6;
        let at = |line: &[u8], i: usize| u16::from_le_bytes([line[i], line[i + 1]]) as u32;
        let data = self
            .data
            .chunks_exact(2 * row)
            .flat_map(|two| {
                let (a, b) = two.split_at(row);
                (0..width / 2).flat_map(move |x| {
                    (0..3).flat_map(move |c| {
                        let (i, j) = (12 * x + 2 * c, 12 * x + 2 * c + 6);
                        (((at(a, i) + at(a, j) + at(b, i) + at(b, j) + 2) / 4) as u16).to_le_bytes()
                    })
                })
            })
            .collect();
        Scanned { data, width: width / 2, start: (self.start - FINE_ORIGIN) / 2 }
    }

    /// The columns averaged by two: 3200 x 1600 dpi made 1600 x 1600.
    fn narrowed(&self, width: usize) -> Vec<u8> {
        let at = |p: &[u8; 12], c: usize| u16::from_le_bytes([p[2 * c], p[2 * c + 1]]) as u32;
        let lines = self.data.chunks_exact(self.width * 6);
        lines.flat_map(|l| l[..width * 6].as_chunks::<12>().0.iter().flat_map(|p| (0..3).flat_map(|c| ((at(p, c) + at(p, c + 3)).div_ceil(2) as u16).to_le_bytes()))).collect()
    }

    /// The first `width` columns.
    fn columns(&self, width: usize) -> Vec<u8> {
        self.data.chunks_exact(self.width * 6).flat_map(|l| &l[..width * 6]).copied().collect()
    }
}

/// The infrared image over the visible one, as 16-bit samples: red's, the
/// three rows of the sensor seeing the same light. Green's has a bright
/// column (sensor pixel 8560) in all the captured passes.
fn over(visible: &Scanned, infrared: &Scanned, width: usize) -> Vec<u16> {
    let green: Vec<u16> = visible
        .data
        .chunks_exact(visible.width * 6)
        .flat_map(|l| l[..width * 6].as_chunks::<6>().0.iter().map(|p| u16::from_le_bytes([p[2], p[3]])))
        .collect();
    let at = Starts { visible: visible.start, infrared: infrared.start };
    let ir = infrared_columns(&infrared.data, infrared.width, width, at, 0);
    let shift = line_shift(&green, &ir, width);
    shift_lines(&ir, width, shift)
}

/// Where the pixels at 6400 dpi start, counted by halves of 3200 dpi ones:
/// measured on a frame captured at both, within a quarter of a pixel.
pub(super) const FINE_ORIGIN: usize = 86;

/// Samples of an image `width` wide, twice as many both ways.
fn doubled(p: &[u16], width: usize) -> Vec<u16> {
    let height = p.len() / width;
    // The two samples around, the nearest counting three times.
    let around = |i: usize, n: usize| {
        let near = i / 2;
        (near, if i.is_multiple_of(2) { near.saturating_sub(1) } else { (near + 1).min(n - 1) })
    };
    (0..2 * height)
        .flat_map(|y| {
            let (a, b) = around(y, height);
            (0..2 * width).map(move |x| {
                let (l, r) = around(x, width);
                let v = |y: usize, x: usize| p[y * width + x] as u32;
                ((9 * v(a, l) + 3 * v(a, r) + 3 * v(b, l) + v(b, r) + 8) / 16) as u16
            })
        })
        .collect()
}

impl<T: Transport> HostBase<T> {
    /// One pass: its image, put back line by line; `None` when it was
    /// cancelled.
    pub(crate) fn pass(&mut self, p: &Pass, progress: Progress<'_>) -> Result<Option<Scanned>> {
        p.check()?;
        // The way to the film and through it, before anything moves.
        p.stays_in_range(69)?;
        let film = film_moves(p)?;

        self.ready()?;
        for channel in [0xFC, 0xFD, 0xFE] {
            self.table([3, 0, channel, 0x1F, 2], &linear_table(1.0))?;
        }
        // Whether the lid's light unit is there, and the last fault.
        self.ready()?;
        let light = self.ask([RS, 0xA1], 1)?[0];
        if light & 1 == 0 {
            return Err(Error::Protocol(format!("the lid's light unit is not ready ({light:02x}): switch the scanner off and on; if it comes back, check the lid's cable")));
        }
        self.ask([RS, 0x65], 1)?;
        self.scanning_parameters()?;
        self.set(0x57, &p.parameters())?;
        // Home.
        self.at = Positions::default();
        self.moving = Carriage::Both;
        self.check_positions()?;

        let mut pixel = p.mode.first_pixel() + p.x;
        if p.light == Beam::Infrared {
            pixel = infrared_pixel(pixel as f64) as u32 - 2;
        }
        if p.mode == Mode::Quad {
            // On the captured one of the four kinds of pixels.
            pixel -= (pixel + 2) % 4;
        }
        let pixel = self.settled("first pixel", pixel);
        let place = match p.mode {
            Mode::Preview => Place { start: pixel as u16, slot: 0 },
            Mode::Quad => Place::of_fine(pixel),
            _ => Place::of(pixel),
        };
        let start = place.start;
        let film_window = Window {
            start,
            end: start + p.sensor_pixels() as u16,
            lines: p.lines()?,
            block: p.block(),
            kind: Read::Image { white_step: 8 },
            y_divisor: p.mode.y_divisor(),
            coarse: p.mode == Mode::Preview,
        };
        let c = match p.light {
            Beam::Visible => self.calibrate_visible(p, film_window, place)?,
            Beam::Infrared => self.calibrate_infrared(p, film_window, place.slot)?,
        };

        let raw = self.read_film(p, film_window, film, &c, progress)?;
        // The carriages go home by themselves.
        self.ready()?;
        let Some(raw) = raw else { return Ok(None) };
        let offsets = LineOffsets::at(p.mode.x_resolution(), p.mode.y_resolution())?;
        let width = film_window.columns();
        let mut data = realign(&raw, width, start as usize, offsets)?;
        data.truncate(width * 6 * p.height as usize);
        Ok(Some(Scanned { data, width, start: pixel as usize }))
    }

    /// Go to the film and read it.
    fn read_film(&mut self, p: &Pass, w: Window, [there, through]: [Move; 2], c: &Calibration, progress: Progress<'_>) -> Result<Option<Vec<u8>>> {
        self.set(0x5A, &[if p.mode == Mode::Half { 2 } else { 1 }, 0, 0, 0])?;
        if p.mode == Mode::Preview {
            self.rate(138)?;
            self.prepare(there)?;
            self.go()?;
        } else if there.accelerate == 256 {
            self.motor_table(&motor::lamp())?;
            self.prepare(there)?;
            self.go()?;
        } else {
            self.travel(there)?;
        }
        self.lamp(c.lamp, false)?;
        // The step found with the shading.
        self.window(Window { kind: Read::Image { white_step: c.white_step }, ..w })?;
        self.levels(c.levels)?;
        self.set(0x43, &FINE)?;
        self.table([6, 0, 0x10, 1, 2], &c.shading)?;
        if p.mode == Mode::Preview {
            self.motor_table(&motor::preview())?;
        } else {
            self.rate(c.period / p.mode.period_step())?;
        }
        self.prepare(through)?;
        self.read(w, Some(progress))
    }
}

/// What a pass can do, from a request: 1600, 3200 or 6400 dpi, film in the
/// holder, 16 bits; the infrared one, at 3200 dpi for 6400 too. B&W is lit as slides are, as Epson Scan does.
fn full_pass(req: &ScanRequest, light: Beam) -> Result<Pass> {
    let not_yet = |what: &str| Err(Error::Invalid(format!("the V600 cannot do this yet: {what}")));
    if req.source != Source::Transparency {
        return not_yet("only film in its holder is known");
    }
    if ![400, 1600, 3200, 6400].contains(&req.resolution) || req.samples > 1 {
        return not_yet("only 1600, 3200 and 6400 dpi, and 400 for a preview, read once, are known");
    }
    if req.resolution == 1600 && light == Beam::Infrared {
        return not_yet("the infrared pass is only known at 3200 dpi");
    }
    if req.color != ColorFormat::Rgb48 || req.gamma != gamma::LINEAR || req.table_gain.is_some_and(|g| g != 1.0) {
        return not_yet("only linear 48-bit color is known");
    }
    let film = if req.film_type == FilmType::Negative { FilmType::Negative } else { FilmType::Positive };
    if req.resolution == 400 {
        if light == Beam::Infrared || req.area.is_some() {
            return not_yet("400 dpi is for a preview of the whole film area, without infrared");
        }
        let pass = Pass { mode: Mode::Preview, light, film, x: 0, y: 0, width: PREVIEW.0, height: PREVIEW.1 };
        pass.stays_in_range(*calibrate::MARK_LINES.end())?;
        return Ok(pass);
    }
    let Some((left, top, width, height)) = req.area else {
        return not_yet("the area to scan has to be given");
    };
    let mode = match req.resolution {
        1600 => Mode::Half,
        6400 => Mode::Quad,
        _ => Mode::Full,
    };
    let dots = |inches: f64, dpi: u32| (inches * dpi as f64).floor().max(0.0) as u32;
    let (xres, yres) = (mode.x_resolution(), mode.y_resolution());
    // The motor's steps are two lines, or four; the columns go by two where
    // the image is put together from another resolution.
    let y = dots(top, yres);
    let pass = Pass { mode, light: Beam::Visible, film, x: dots(left, xres), y: y - y % mode.y_divisor() as u32, width: dots(width, xres), height: dots(height, yres) };
    let pass = match mode {
        Mode::Half => Pass { width: pass.width & !1, ..pass },
        Mode::Quad => Pass { x: pass.x & !1, width: pass.width & !1, height: pass.height & !1, ..pass },
        _ => pass,
    };
    let pass = if light == Beam::Infrared { infrared(&pass) } else { pass };
    pass.check()?;
    pass.stays_in_range(*calibrate::MARK_LINES.end())?;
    Ok(pass)
}

/// The infrared pass of a visible one: at 3200 dpi, the only one known.
fn infrared(p: &Pass) -> Pass {
    let n = if p.mode == Mode::Quad { 2 } else { 1 };
    Pass { mode: Mode::Full, light: Beam::Infrared, x: p.x / n, y: p.y / n, width: p.width / n, height: p.height / n, ..*p }
}

/// Whether the V600 can do this, with its infrared pass or not: an error
/// says what it cannot. Scans check it themselves; nothing is sent.
pub fn check(req: &ScanRequest, ice: bool) -> Result<()> {
    full_pass(req, Beam::Visible)?;
    if ice {
        full_pass(req, Beam::Infrared)?;
    }
    Ok(())
}

impl<T: Transport> Scanner for HostBase<T> {
    fn scan_image(&mut self, req: &ScanRequest, progress: Progress<'_>) -> Result<Option<Image>> {
        let p = full_pass(req, Beam::Visible)?;
        let Some(s) = self.pass(&p, progress)? else { return Ok(None) };
        if p.mode == Mode::Preview {
            // From the holder's corner.
            let (left, top) = PREVIEW_BEFORE;
            let (from, to) = (left as usize * 6, p.width as usize * 6);
            let data = s.data.chunks_exact(s.width * 6).skip(top as usize).flat_map(|l| &l[from..to]).copied().collect();
            return Ok(Some(Image { width: p.width - left, height: p.height - top, color: ColorFormat::Rgb48, resolution: 400, data }));
        }
        let (width, data) = if p.mode == Mode::Half { (p.width / 2, s.narrowed(p.width as usize)) } else { (p.width, s.columns(p.width as usize)) };
        Ok(Some(Image { width, height: p.height, color: ColorFormat::Rgb48, resolution: p.mode.y_resolution(), data }))
    }

    /// The infrared pass is another one, its image put over the first's.
    fn scan_ice(&mut self, req: &ScanRequest, ir_color: ColorFormat, _lite: bool, progress: Progress<'_>) -> Result<Option<(Image, Image)>> {
        full_pass(req, Beam::Infrared)?;
        let p = full_pass(req, Beam::Visible)?;
        let Some(visible) = self.pass(&p, progress)? else { return Ok(None) };
        let Some(infrared) = self.pass(&infrared(&p), progress)? else { return Ok(None) };
        let width = p.width as usize;
        let ir = if p.mode == Mode::Quad { doubled(&over(&visible.halved(width), &infrared, width / 2), width / 2) } else { over(&visible, &infrared, width) };
        let samples = ir_color.samples_per_pixel() as usize;
        let data = if ir_color.bits_per_sample() == 16 {
            ir.iter().flat_map(|v| v.to_le_bytes().repeat(samples)).collect()
        } else {
            ir.iter().flat_map(|v| vec![(v >> 8) as u8; samples]).collect()
        };
        let image = |color, data| Image { width: p.width, height: p.height, color, resolution: p.mode.y_resolution(), data };
        Ok(Some((image(ColorFormat::Rgb48, visible.columns(width)), image(ir_color, data))))
    }
}

/// To the film's first line, then through it.
fn film_moves(p: &Pass) -> Result<[Move; 2]> {
    if p.mode == Mode::Preview {
        return Ok([Move::slow(67), Move::preview(p.lines()?)]);
    }
    let way = p.y_1600() + 768 - ORIGIN;
    // Too short for the long moves' acceleration: between the captured
    // 1025 and 1031, which of the two is not known.
    let there = if way < 1030 { Move::short(way)? } else { Move::travel(way)? };
    Ok([there, Move::read(p.lines()? / p.mode.y_divisor() as u32 + 32, 32)])
}

#[cfg(test)]
#[path = "job_tests.rs"]
mod tests;
