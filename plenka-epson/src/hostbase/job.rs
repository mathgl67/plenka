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

use std::thread::sleep;
use std::time::{Duration, Instant};

use super::calibrate::{self, Offsets};
use super::image::{infrared_columns, infrared_pixel, line_shift, realign, shift_lines, LineOffsets, Starts, TRAILER};
use super::motor::{self, Carriage, Move, Positions};
use super::sensor::{self, Analog, Exposure, Place, Read, Window};
use super::{HostBase, RS};
use crate::esci::job::{gamma, linear_table, ColorFormat, FilmType, Image, Progress, ScanRequest, Source};
use crate::esci::{option_control, ScanParameters};
use crate::transport::Transport;
use crate::{Error, Result, Scanner};

/// The longest a move or a read's start may take: a preview's return home
/// is the longest seen, under a minute.
const READY_TIMEOUT: Duration = Duration::from_secs(120);

/// The film's first line, in the scan's coordinates, is this far before
/// the position the calibration ends at (1/1600 inch).
const ORIGIN: u32 = 349;

/// The nearest first line, in 1/1600 inch: the way there is then the
/// shortest fast move captured, 703 steps.
const FIRST_LINE: u32 = ORIGIN + 703 - 768;

/// The film area's width, in 1/3200 inch.
const FILM_WIDTH: u32 = 8640;

/// The level of the read that tells whether the document mat is still in
/// the lid: at its highest without it, some hundreds with it.
const MAT: f64 = 30000.0;

/// `1E 43` in the reads for the mark; what it does is not known.
const FINE_MARK: [u8; 18] = [0, 0x80, 0, 0x80, 0, 0x80, 0x09, 0x78, 0xEC, 0x79, 0xF2, 0x7A, 0, 0, 0, 0, 0, 0];
/// `1E 43` in the other reads.
const FINE: [u8; 18] = [0, 0x80, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0x80, 0, 0, 0, 0, 0, 0];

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
const PREVIEW: (u32, u32) = (1080, 3814);
const PREVIEW_BEFORE: (u32, u32) = (3, 1);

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

    fn y_divisor(self) -> u8 {
        (self.y_resolution() / 1600).max(1) as u8
    }

    /// Its calibration's windows and times.
    fn light(self) -> Light {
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
    fn rounding(self) -> u32 {
        self.period_step().max(8)
    }

    /// The time of a film line, `width` sensor pixels wide.
    fn line_time(self, place: Place, width: usize) -> u32 {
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
struct Light {
    /// The sensor pixels of the film area, and covered ones.
    lit: (u16, u16),
    covered: (u16, u16),
    /// The first lamp time tried.
    first: u32,
    /// The exposure of red while the offsets are searched, and the least
    /// time from the end of the longest one to the line's.
    base: u32,
    rest: u32,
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
    fn used(&self) -> usize {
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
const FINE_ORIGIN: usize = 86;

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

/// What the calibration leaves for the film.
struct Calibration {
    levels: calibrate::Levels,
    white_step: u8,
    shading: Vec<u8>,
    /// The time of a line, and the lamp's in it.
    period: u32,
    lamp: u32,
}

impl<T: Transport> HostBase<T> {
    /// A command with parameters, both acknowledged.
    fn set(&mut self, command: u8, params: &[u8]) -> Result<()> {
        let what = format!("1E {command:02X}");
        self.transport.write(&[RS, command])?;
        self.ack(&what)?;
        self.transport.write(params)?;
        self.ack(&what)
    }

    /// `1E 84`: a table, after its kind and its size.
    fn table(&mut self, kind: [u8; 5], data: &[u8]) -> Result<()> {
        self.transport.write(&[RS, 0x84])?;
        self.ack("1E 84")?;
        let size = (data.len() as u32).to_le_bytes();
        self.transport.write(&[&kind[..], &size[..3]].concat())?;
        self.transport.write(data)?;
        self.ack("a table")
    }

    fn motor_table(&mut self, data: &[u8]) -> Result<()> {
        self.table([5, 0, 0, 1, 2], data)
    }

    /// The time of a motor step while lines are read.
    fn rate(&mut self, step: u32) -> Result<()> {
        let step = u16::try_from(step).map_err(|_| Error::Invalid(format!("motor step of {step}")))?;
        self.motor_table(&step.to_le_bytes())
    }

    /// Wait until the scanner is neither moving nor warming up.
    fn ready(&mut self) -> Result<()> {
        let start = Instant::now();
        loop {
            let s = self.status()?;
            if s.is_fatal() || s.needs_firmware() {
                return Err(Error::Protocol(format!("the scanner reports an error (status {:02x} {:02x}): turn it off and on again", s.0[0], s.0[1])));
            }
            if !s.is_busy() {
                return Ok(());
            }
            if start.elapsed() >= READY_TIMEOUT {
                return Err(Error::Busy);
            }
            sleep(self.poll);
        }
    }

    /// `1E 86`: the carriages must be where the moves brought them.
    fn check_positions(&mut self) -> Result<()> {
        let p = Positions::parse(&self.ask([RS, 0x86], 4)?);
        if p != self.at {
            return Err(Error::Protocol(format!(
                "the carriages are at {} and {} instead of {} and {}: scan stopped, turn the scanner off and on again",
                p.lamp, p.sensor, self.at.lamp, self.at.sensor
            )));
        }
        Ok(())
    }

    fn carriage(&mut self, c: Carriage) -> Result<()> {
        self.set(0x25, &[c as u8])?;
        self.moving = c;
        Ok(())
    }

    /// Prepare a move; `go` or a read starts it. Nothing is sent when it
    /// would leave the range known to be safe.
    fn prepare(&mut self, m: Move) -> Result<()> {
        let to = self.at.after(self.moving, &m)?;
        self.set(0x01, &m.to_bytes())?;
        self.at = to;
        Ok(())
    }

    /// `1E 05`: make the move and wait for its end.
    fn go(&mut self) -> Result<()> {
        self.transport.write(&[RS, 0x05])?;
        self.ack("1E 05")?;
        self.ready()
    }

    /// A long fast move.
    fn travel(&mut self, m: Move) -> Result<()> {
        // Checked before its table is sent too.
        self.at.after(self.moving, &m)?;
        self.motor_table(&motor::travel())?;
        self.prepare(m)?;
        self.go()
    }

    /// `1E 22`: the lamp's time; `dark`, the reads without its light.
    fn lamp(&mut self, time: u32, dark: bool) -> Result<()> {
        let mut b = [0; 12];
        b[6..9].copy_from_slice(&time.to_le_bytes()[..3]);
        b[9] = if dark { 4 } else { 0 };
        self.set(0x22, &b)
    }

    fn analog(&mut self, a: Analog) -> Result<()> {
        self.set(0x31, &a.to_bytes())
    }

    fn exposure(&mut self, e: Exposure) -> Result<()> {
        self.set(0x21, &e.to_bytes())
    }

    /// The film's.
    fn film_events(&mut self, e: Exposure, film: Window, slot: u32) -> Result<()> {
        let end = if film.y_divisor == sensor::FINE { film.end.next_multiple_of(4) } else { film.end };
        self.table([7, 0, 0, 0, 0], &e.events_from(slot, Some((film.start, end))))
    }

    /// The covered pixels': their window opens at once.
    fn covered_events(&mut self, e: Exposure, w: Window) -> Result<()> {
        self.table([7, 0, 0, 0, 0], &e.events_from(4, Some((w.start, w.end))))
    }

    fn events(&mut self, e: Exposure, window: Option<(u16, u16)>) -> Result<()> {
        self.table([7, 0, 0, 0, 0], &e.events(window))
    }

    fn window(&mut self, w: Window) -> Result<()> {
        self.set(0x41, &w.to_bytes())
    }

    fn levels(&mut self, l: calibrate::Levels) -> Result<()> {
        self.set(0x42, &l.to_bytes())
    }

    /// The window of a raw read, its levels and fine settings.
    fn plain_window(&mut self, w: Window, fine: [u8; 18]) -> Result<()> {
        self.window(w)?;
        self.levels(Default::default())?;
        self.set(0x43, &fine)
    }

    /// `1E 47`: read the window's lines. Cancelled, the scanner is told
    /// between two blocks, as Epson Scan does.
    fn read(&mut self, w: Window, progress: Option<Progress<'_>>) -> Result<Option<Vec<u8>>> {
        self.ready()?;
        self.transport.write(&[RS, 0x47])?;
        let row = w.bytes_per_row();
        let total = row * w.lines as usize;
        let mut out = Vec::with_capacity(total);
        let mut left = w.lines;
        let mut progress = progress;
        let mut cancelled = false;
        while left > 0 {
            let lines = left.min(w.block);
            let n = row * lines as usize;
            let mut block = self.transport.read_exact(n + TRAILER)?;
            let t = &block[n..];
            if t[0] != 0x02 || u32::from_le_bytes([t[1], t[2], t[3], t[4]]) as usize != n {
                return Err(Error::Protocol(format!("image block of {n} bytes ends with {}", t.escape_ascii())));
            }
            block.truncate(n);
            out.extend_from_slice(&block);
            left -= lines;
            if let Some(p) = &mut progress {
                cancelled = !p(out.len() as u64, total as u64);
            }
            if cancelled && left > 0 {
                self.transport.write(&[RS, 0x18])?;
                self.ack("1E 18 (cancel)")?;
                break;
            }
        }
        Ok((!cancelled).then_some(out))
    }

    /// A calibration read. The carriages may still roll after its last
    /// block, and the scanner answers nothing but `ESC 03` then.
    fn read_all(&mut self, w: Window) -> Result<Vec<u8>> {
        let data = self.read(w, None)?.unwrap_or_default();
        self.ready()?;
        Ok(data)
    }

    /// What a search found: in the tests' replays, what it did then.
    fn settled(&mut self, _what: &'static str, value: u32) -> u32 {
        #[cfg(test)]
        if let Some(f) = &mut self.settle {
            return f(_what, value);
        }
        value
    }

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

    /// Read the reference mark and bring the sensor's carriage back to
    /// where the white is read.
    fn find_mark(&mut self, light: Beam) -> Result<()> {
        let visible = light == Beam::Visible;
        self.set(0x11, &[3])?;
        self.analog(Analog::gains(if visible { [0x1E; 3] } else { [0x32; 3] }))?;
        let e = Exposure::whole(5760);
        self.exposure(e)?;
        self.events(e, None)?;
        self.lamp(if visible { 5760 } else { 0 }, false)?;
        let w = Window { start: 3215, end: 3599, lines: 150, block: 150, kind: Read::Mark, y_divisor: 1, coarse: false };
        self.plain_window(w, FINE_MARK)?;
        self.motor_table(&motor::mark())?;
        self.prepare(Move::MARK)?;
        let mark = self.read_all(w)?;
        // No light at all, as with the document mat in the lid: Epson Scan
        // goes on from the usual line to the read that tells it.
        let dark = visible && mark.iter().all(|&v| v < 16);
        let line = if dark { 69 } else { calibrate::find_mark(&mark, w.width())? };
        self.ready()?;
        let back = (1120 + 8 * 69 - 8 * line) as u32;
        self.travel(Move::travel(back)?.back())?;
        if visible {
            // The same distance. VueScan's last byte is not always 0.
            let [low, high] = (back as u16).to_le_bytes();
            self.set(0x8A, &[low, high, 0, 0])?;
        }
        Ok(())
    }

    /// The brightest levels of the light alone.
    fn light_levels(&mut self, w: Window) -> Result<[f64; 3]> {
        Ok(calibrate::bright_levels(&self.read_all(w)?, w.width()))
    }

    /// The lamp's time for color `c`.
    fn find_light(&mut self, c: usize, first: u32, w: Window) -> Result<u32> {
        let mut time = first;
        self.lamp(time, false)?;
        self.plain_window(w, FINE)?;
        for _ in 0..10 {
            self.lamp(time, false)?;
            self.window(w)?;
            let level = self.light_levels(w)?[c];
            let next = calibrate::next_light(time, level);
            if next == time {
                return Ok(time);
            }
            time = if level < 255.0 { self.settled(["red", "green", "blue"][c], next) } else { next };
            calibrate::check_light(time, first)?;
        }
        Err(Error::Protocol("the light cannot be set: the lamp is not steady".into()))
    }

    /// The offsets, on the sensor's covered pixels; then their levels.
    /// `set`: the sensor has `gains` already.
    fn find_offsets(&mut self, gains: [u8; 3], w: Window, lamp: u32, light: Beam, set: bool) -> Result<(Offsets, Vec<[f64; 3]>)> {
        let visible = light == Beam::Visible;
        let mut o = Offsets::default();
        loop {
            // The infrared pass has its first ones set already.
            let first = o.codes == [0x8000; 3];
            if visible || !first {
                if !(first && set) {
                    self.analog(Analog { offsets: o.codes, gains })?;
                }
                if visible {
                    self.set(0xA2, &[3])?;
                }
                self.window(w)?;
            }
            let dark = calibrate::mean(&calibrate::columns(&self.read_all(w)?, w.width()));
            if o.read(dark)? {
                break;
            }
        }
        if visible {
            self.set(0xA2, &[2])?;
            self.set(0xA2, &[3])?;
        }
        self.set(0x5A, &[0; 4])?;
        self.lamp(lamp, visible)?;
        let w = Window { lines: 8, block: 8, ..w };
        self.plain_window(w, FINE)?;
        let covered = calibrate::columns(&self.read_all(w)?, w.width());
        if visible {
            self.set(0xA2, &[2])?;
        }
        Ok((o, covered))
    }

    /// The white read: 32 lines while moving a little.
    fn read_white(&mut self, film: Window, covered: &[[f64; 3]], period: u32) -> Result<Vec<[f64; 3]>> {
        let w = Window { lines: 32, block: 32, kind: Read::White, y_divisor: 2, ..film };
        self.window(w)?;
        self.levels(if film.coarse || film.y_divisor == sensor::FINE { calibrate::Levels::dark_coarse(covered) } else { calibrate::Levels::dark(covered, film.start) })?;
        self.set(0x43, &FINE)?;
        self.rate(period / 8)?;
        self.prepare(Move::read(20, 4))?;
        Ok(calibrate::white_columns(&self.read_all(w)?, w.width()))
    }

    /// The dark read: 64 lines, in two halves for a wide area (at 7472
    /// pixels in the captures, not at 3120: the limit is between).
    fn read_dark(&mut self, film: Window) -> Result<Vec<[f64; 3]>> {
        let reads = if film.width() > 3200 { 2 } else { 1 };
        let lines = 64 / reads;
        let w = Window { lines, block: lines, kind: Read::Plain, ..film };
        self.plain_window(w, FINE)?;
        let mut data = Vec::new();
        for _ in 0..reads {
            self.window(w)?;
            data.extend(self.read_all(w)?);
        }
        Ok(calibrate::columns(&data, w.width()))
    }

    fn calibrate_visible(&mut self, p: &Pass, film: Window, place: Place) -> Result<Calibration> {
        let d = p.mode.y_divisor();
        let round = |t: u32| t.next_multiple_of(p.mode.rounding());
        let preview = p.mode == Mode::Preview;
        let l = p.mode.light();
        let start = match p.mode {
            Mode::Full => [0, 2, 2, 2],
            Mode::Half => [0, 1, 1, 2],
            Mode::Quad => [0, 1, 0, 1],
            Mode::Preview => [0; 4],
        };

        self.carriage(Carriage::Lamp)?;
        self.travel(Move::travel(1430)?)?;
        self.check_positions()?;
        self.set(0xA2, &[2])?;
        self.carriage(Carriage::Sensor)?;
        self.set(0x5A, &start)?;
        self.find_mark(p.light)?;

        // Whether the light comes through the lid's window.
        self.analog(Analog::gains([1; 3]))?;
        self.ask([RS, 0x92], 16)?;
        self.set(0x5A, &start)?;
        self.exposure(Exposure::whole(8064))?;
        self.lamp(8064, false)?;
        let w = Window { start: 2641, end: 4257, lines: 4, block: 4, kind: Read::Unknown, y_divisor: 1, coarse: false };
        self.plain_window(w, FINE_MARK)?;
        let through = calibrate::mean(&calibrate::columns(&self.read_all(w)?, w.width()));
        if through.iter().any(|&v| v < MAT) {
            // Home, as Epson Scan does then; `ESC @` clears the error.
            self.set(0x45, &[1])?;
            let start = Instant::now();
            while self.status()?.is_busy() && start.elapsed() < READY_TIMEOUT {
                sleep(self.poll);
            }
            self.transport.write(&[crate::esci::ESC, 0x40])?;
            self.ack("ESC @")?;
            return Err(Error::Protocol("no light comes from the lid: take the document mat out of it".into()));
        }
        self.carriage(Carriage::Both)?;
        self.ask_with(0x87, 0, 10)?;
        self.check_positions()?;

        // The lamp's time, red first.
        let neutral = p.film != FilmType::Negative;
        self.analog(Analog::gains(if neutral { calibrate::NEUTRAL_GAINS } else { calibrate::WHITE_GAINS }))?;
        self.set(0x5A, &[0; 4])?;
        let w = Window { start: l.lit.0, end: l.lit.1, lines: 4, block: 4, kind: Read::Light, y_divisor: d, coarse: preview };
        if preview {
            self.exposure(Exposure::whole(l.base))?;
        } else {
            self.set(0x11, &[u8::from(p.mode != Mode::Quad)])?;
            let e = Exposure::whole(match p.mode {
                Mode::Full => 9608,
                Mode::Quad => 13952,
                _ => 9616,
            });
            self.exposure(e)?;
            self.events(e, Some((w.start, w.end)))?;
        }
        let red = self.find_light(0, l.first, w)?;
        if neutral {
            return self.calibrate_neutral(p, film, place, w, red);
        }
        self.set(0x5A, &[0; 4])?;
        let green = self.find_light(1, l.first, w)?;
        self.set(0x5A, &[0; 4])?;
        let blue = self.find_light(2, l.first, w)?;
        if green > red || blue > red {
            return Err(Error::Protocol(format!("unexpected light: {red}, {green} and {blue} ticks for red, green and blue")));
        }
        let (gains, balance) = calibrate::image_gains([red, green, blue]);

        // The offsets, each color having its own exposure.
        let longer = [0, red - green, red - blue];
        let exposures = |base: u32| {
            let colors = longer.map(|l| base + l);
            Exposure { period: round(colors[1].max(colors[2]) + l.rest), colors }
        };
        self.set(0x5A, &[0; 4])?;
        self.analog(Analog::gains(gains))?;
        let lamp = red + l.base;
        let e = exposures(l.base);
        self.exposure(e)?;
        let w = Window { start: l.covered.0, end: l.covered.1, lines: 4, block: 4, kind: Read::Plain, y_divisor: d, coarse: preview };
        if preview {
            // Its lines do not say which pixels are read.
            self.events(e, None)?;
        } else {
            self.covered_events(e, w)?;
        }
        self.lamp(lamp, true)?;
        self.plain_window(w, FINE)?;
        self.ask([RS, 0x92], 16)?;
        let (offsets, covered) = self.find_offsets(calibrate::WHITE_GAINS, w, lamp, p.light, false)?;

        // White, then dark. The preview's lines keep their time.
        self.set(0x5A, &[0; 4])?;
        let (period, white_period) = if preview {
            self.lamp(lamp, false)?;
            (l.base, e.period)
        } else {
            let period = p.mode.line_time(place, film.width());
            let lamp = red + period;
            let e = exposures(period);
            self.exposure(e)?;
            self.film_events(e, film, place.slot)?;
            self.lamp(lamp, false)?;
            (period, e.period)
        };
        let white = self.read_white(film, &covered, white_period)?;
        self.set(0xA2, &[3])?;
        self.set(0x5A, &[0; 4])?;
        self.analog(Analog { offsets: offsets.codes, gains })?;
        let e = Exposure::whole(period);
        self.exposure(e)?;
        if preview {
            self.events(e, None)?;
        } else {
            self.film_events(e, film, place.slot)?;
        }
        self.lamp(red, true)?;
        let dark = self.read_dark(film)?;
        self.set(0xA2, &[2])?;
        self.check_positions()?;
        if matches!(p.mode, Mode::Full | Mode::Quad) {
            self.ask([RS, 0x97], 28)?;
        }
        let used = p.used() * if preview { 2 } else { 1 };
        let (levels, white_step, shading) = calibrate::shading(&white, &dark, balance, used, preview, sensor::dark_bits(d))?;
        Ok(Calibration { levels, white_step, shading, period, lamp: red })
    }

    /// The rest of [`HostBase::calibrate_visible`] for slides and B&W: one
    /// time of the lamp for the three colors, their gains making them alike.
    /// `lit`: the window the light is looked at through.
    fn calibrate_neutral(&mut self, p: &Pass, film: Window, place: Place, lit: Window, red: u32) -> Result<Calibration> {
        let preview = p.mode == Mode::Preview;
        let l = p.mode.light();
        let mut gains = calibrate::NEUTRAL_GAINS;
        // Then less light and more gain, as Epson Scan does.
        let dimmed = self.settled("dimmed", calibrate::dimmed(red, preview));
        for lamp in [red, dimmed] {
            self.set(0x5A, &[0; 4])?;
            self.lamp(lamp, false)?;
            self.plain_window(lit, FINE)?;
            gains = self.find_gains(gains, lit)?;
        }

        self.set(0x5A, &[0; 4])?;
        let period = if preview { l.base } else { p.mode.line_time(place, film.width()) };
        let e = Exposure::whole(period);
        let w = Window { start: l.covered.0, end: l.covered.1, kind: Read::Plain, ..lit };
        if !preview {
            self.exposure(e)?;
            self.covered_events(e, w)?;
        }
        self.lamp(dimmed, true)?;
        self.plain_window(w, FINE)?;
        self.ask([RS, 0x92], 16)?;
        let (_, covered) = self.find_offsets(gains, w, dimmed, p.light, true)?;

        self.set(0x5A, &[0; 4])?;
        if !preview {
            self.exposure(e)?;
            self.film_events(e, film, place.slot)?;
        }
        self.lamp(dimmed, false)?;
        let white = self.read_white(film, &covered, period)?;
        self.set(0xA2, &[3])?;
        self.set(0x5A, &[0; 4])?;
        // The bare light is then just under the highest level. Epson Scan
        // lit one film 1.5 times longer, its automatic exposure it seems.
        let lamp = self.settled("film's light", dimmed);
        self.lamp(lamp, true)?;
        let dark = self.read_dark(film)?;
        self.set(0xA2, &[2])?;
        self.check_positions()?;
        if matches!(p.mode, Mode::Full | Mode::Quad) {
            self.ask([RS, 0x97], 28)?;
        }
        let used = p.used() * if preview { 2 } else { 1 };
        let (levels, white_step, shading) = calibrate::shading(&white, &dark, [1.0; 3], used, preview, sensor::dark_bits(p.mode.y_divisor()))?;
        Ok(Calibration { levels, white_step, shading, period, lamp })
    }

    fn calibrate_infrared(&mut self, p: &Pass, film: Window, slot: u32) -> Result<Calibration> {
        let d = p.mode.y_divisor();
        self.check_positions()?;
        self.carriage(Carriage::Sensor)?;
        self.travel(Move::travel(1040)?)?;
        self.set(0xA2, &[6])?;
        self.check_positions()?;
        self.carriage(Carriage::Lamp)?;
        self.travel(Move::travel(1430)?)?;
        self.set(0xA2, &[6])?;
        self.carriage(Carriage::Sensor)?;
        self.set(0x5A, &[0; 4])?;
        self.find_mark(p.light)?;
        self.check_positions()?;
        self.check_positions()?;
        self.carriage(Carriage::Lamp)?;
        self.ask_with(0x87, 0, 10)?;

        // The lamp unit's infrared light, looked at along its length: what
        // the read is for is not known, its result is not used here.
        let w = Window { start: 4786, end: 13426, lines: 4, block: 4, kind: Read::InfraredLight { moving: false }, y_divisor: 3, coarse: false };
        let gains = [0x13, 0x1B, 0x13];
        self.analog(Analog::gains(gains))?;
        self.set(0x5A, &[0; 4])?;
        self.set(0x11, &[1])?;
        let e = Exposure::whole(9792);
        self.exposure(e)?;
        self.events(e, Some((w.start, w.end)))?;
        self.lamp(0, false)?;
        self.plain_window(w, FINE_MARK)?;
        self.find_gains(gains, w)?;
        self.check_positions()?;
        let short = |s: &mut Self, distance: u32, back: bool| -> Result<()> {
            let m = Move::short(distance)?;
            s.motor_table(&motor::lamp())?;
            s.prepare(if back { m.back() } else { m })?;
            s.go()
        };
        self.carriage(Carriage::Sensor)?;
        short(self, 720, true)?;
        self.carriage(Carriage::Lamp)?;
        self.check_positions()?;
        short(self, 912, true)?;
        self.set(0x5A, &[0; 4])?;
        // It follows the origin of the day in the captures.
        let start = self.settled("lamp unit", 4543) as u16;
        let w = Window { start, end: start + 9344, lines: 490, block: 245, kind: Read::InfraredLight { moving: true }, y_divisor: 3, coarse: false };
        let e = Exposure::whole(16672);
        self.exposure(e)?;
        self.events(e, Some((w.start, w.end)))?;
        self.lamp(0, false)?;
        self.plain_window(w, FINE)?;
        self.rate(1563)?;
        self.prepare(Move::read(358, 32))?;
        self.read_all(w)?;
        self.ask_with(0x87, 1, 18)?;
        self.check_positions()?;
        self.rate(138)?;
        self.prepare(Move::slow(554))?;
        self.go()?;
        self.check_positions()?;
        self.carriage(Carriage::Sensor)?;
        short(self, 720, false)?;
        self.ask_with(0x87, 1, 18)?;
        self.ask_with(0x87, 0, 10)?;
        self.carriage(Carriage::Both)?;
        self.ask_with(0x87, 0, 10)?;
        self.check_positions()?;

        // The gains, at the film's line time.
        let period = 12000;
        let e = Exposure::whole(period);
        self.analog(Analog::gains([0; 3]))?;
        self.set(0x5A, &[0; 4])?;
        self.exposure(e)?;
        self.events(e, Some((4786, 13426)))?;
        self.lamp(0, false)?;
        let w = Window { start: 4786, end: 13426, lines: 4, block: 4, kind: Read::Light, y_divisor: d, coarse: false };
        self.plain_window(w, FINE_MARK)?;
        let gains = self.find_gains([0; 3], w)?;

        self.set(0x5A, &[0; 4])?;
        self.exposure(e)?;
        self.events(e, Some((100, 196)))?;
        self.lamp(0, false)?;
        let w = Window { start: 100, end: 196, lines: 4, block: 4, kind: Read::Plain, y_divisor: d, coarse: false };
        self.plain_window(w, FINE)?;
        self.ask([RS, 0x92], 16)?;
        let (_, covered) = self.find_offsets(gains, w, 0, p.light, true)?;

        self.set(0x5A, &[0; 4])?;
        self.exposure(e)?;
        self.film_events(e, film, slot)?;
        self.lamp(0, false)?;
        let white = self.read_white(film, &covered, period)?;
        self.set(0xA2, &[5])?;
        self.set(0x5A, &[0; 4])?;
        self.lamp(0, false)?;
        let dark = self.read_dark(film)?;
        self.set(0xA2, &[4])?;
        self.check_positions()?;
        let (levels, white_step, shading) = calibrate::shading(&white, &dark, [1.0; 3], p.used(), false, sensor::dark_bits(d))?;
        Ok(Calibration { levels, white_step, shading, period, lamp: 0 })
    }

    /// The gains that bring the light of the three colors to its level.
    fn find_gains(&mut self, start: [u8; 3], w: Window) -> Result<[u8; 3]> {
        let mut gains = start;
        self.window(w)?;
        for _ in 0..6 {
            let levels = self.light_levels(w)?;
            let next = calibrate::infrared_gains(gains, levels);
            let next = self.settled("gains", u32::from_be_bytes([0, next[0], next[1], next[2]])).to_be_bytes();
            let next = [next[1], next[2], next[3]];
            if next == gains {
                return Ok(gains);
            }
            gains = next;
            self.analog(Analog::gains(gains))?;
            self.window(w)?;
        }
        Err(Error::Protocol("the light's gains cannot be set".into()))
    }

    /// A command with one byte, acknowledged, then answered at length.
    fn ask_with(&mut self, command: u8, param: u8, len: usize) -> Result<Vec<u8>> {
        self.transport.write(&[RS, command])?;
        self.ack(&format!("1E {command:02X}"))?;
        self.transport.write(&[param])?;
        self.transport.read_exact(len)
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
