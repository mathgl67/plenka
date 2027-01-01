// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Plustek's 35 mm film scanners: the OpticFilm 135 and 135i, which draw a
//! holder of film in and scan the whole of it in one pass, and the OpticFilm
//! 8200i, whose holder is pushed by hand from frame to frame.
//!
//! The computer drives the scanner's chip: its registers, motor, lamp and
//! calibration. The sequences are ported from OptiScan 135
//! (<https://github.com/sasha-nordiclab/optiscan135>), which took them from
//! recordings of Plustek's and VueScan's programs, under its license:
//!
//! > MIT License
//! >
//! > Copyright (c) 2026 sasha_nordiclab
//! >
//! > Permission is hereby granted, free of charge, to any person obtaining a copy
//! > of this software and associated documentation files (the "Software"), to deal
//! > in the Software without restriction, including without limitation the rights
//! > to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! > copies of the Software, and to permit persons to whom the Software is
//! > furnished to do so, subject to the following conditions:
//! >
//! > The above copyright notice and this permission notice shall be included in all
//! > copies or substantial portions of the Software.
//! >
//! > THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! > IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! > FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! > AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! > LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! > OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! > SOFTWARE.

mod carriage;
mod chip;
mod holder;
mod holder_i;
mod image;
mod exposure;
mod levels;
mod machine;
mod register;
#[cfg(test)]
mod replay;
mod scan;
mod shape;
#[cfg(any(test, feature = "mock"))]
pub mod simulator;
mod tables;
mod usb;

pub use usb::{Bus, UsbBus};

use crate::esci::job::{gamma, ColorFormat, Image, Progress, ScanRequest, Source};
use crate::{Error, Result, Scanner};
use carriage::Aim;
use machine::{Machine, Take, Window, OF8200I, OF8300I};
use chip::{Chip, FEED_DONE, MOTOR, SCAN_DONE, SENSOR, STATUS};
use holder::Stage;
use holder_i::StageI;
use image::{Lay, Pixels, Plane, Stack};
use shape::{Kind, Levels, Shape};
use std::time::Duration;

/// Plustek's USB vendor ID.
pub const VID: u16 = 0x07b3;

/// The scanners known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpticFilm {
    Of135,
    Of135i,
    Of8200i,
    Of8300i,
}

const PID_8300I: u16 = 0x181F;

/// The finest pass of a holder with one row of the sensor.
const HOLDER_DPI: u32 = 3600;
/// The byte of a holder pushed in.
const PUSHED: u8 = 0x08;

/// What the person at the scanner is told while it is made ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// The holder is to be put at the slot, to start the scanner.
    Slot,
    /// The holder is to be pushed in until the scanner draws it.
    Push,
    /// It stands at the slot: taken out first, then pushed in.
    PushAgain,
}

impl OpticFilm {
    pub fn of(pid: u16) -> Option<OpticFilm> {
        match pid {
            0x1422 => Some(OpticFilm::Of135),
            0x1436 => Some(OpticFilm::Of135i),
            0x1825 => Some(OpticFilm::Of8200i),
            PID_8300I => Some(OpticFilm::Of8300i),
            _ => None,
        }
    }

    /// The resolutions it scans at without infrared, finest last.
    pub fn resolutions(self) -> &'static [u32] {
        self.passes(false)
    }

    /// The finest scan with infrared; 0 without its light.
    pub fn finest_infrared(self) -> u32 {
        self.passes(true).last().copied().unwrap_or(0)
    }

    /// The passes made, with infrared or not, finest last.
    fn passes(self, ice: bool) -> &'static [u32] {
        match (self, ice) {
            (OpticFilm::Of135, _) => Kind::Of135.resolutions(ice),
            (OpticFilm::Of135i, _) => Kind::Of135i.resolutions(ice),
            // Those run with infrared on a scanner.
            (OpticFilm::Of8200i, true) => &[600, 1200, 3600],
            (OpticFilm::Of8200i, false) => &[600, 1200, 2400, 3600, 7200],
            (OpticFilm::Of8300i, _) => &[1200, 3600],
        }
    }

    /// The pass for a scan at `resolution`, and the resolution it is
    /// averaged to, `resolution` or the next above that divides the pass'.
    fn pass_for(self, resolution: u32, ice: bool) -> Result<(u32, u32)> {
        let passes = self.passes(ice);
        let Some(&most) = passes.last() else { return Err(Error::Invalid("this scanner has no infrared light".into())) };
        if resolution == 0 {
            return Err(Error::Invalid("a resolution of 0 dpi".into()));
        }
        let Some(&pass) = passes.iter().find(|&&p| p >= resolution) else {
            let with = if ice { " with infrared" } else { "" };
            return Err(Error::Invalid(format!("{resolution} dpi: this scanner scans at {most} dpi at most{with}")));
        };
        // Its lines and its pixels in whole numbers.
        let mut n = pass / resolution;
        while pass % n != 0 {
            n -= 1;
        }
        Ok((pass, pass / n))
    }

    /// The resolution scanned for `resolution`: at least that.
    pub fn native(self, resolution: u32, ice: bool) -> Result<u32> {
        Ok(self.pass_for(resolution, ice)?.1)
    }

    /// The scanner whose holder is moved by hand, above a carriage.
    fn machine(self) -> Option<&'static Machine> {
        match self {
            OpticFilm::Of135 | OpticFilm::Of135i => None,
            OpticFilm::Of8200i => Some(&OF8200I),
            OpticFilm::Of8300i => Some(&OF8300I),
        }
    }

    /// Whether it draws the holder in, and gives it back.
    pub fn draws(self) -> bool {
        self.machine().is_none()
    }

    /// What a preview shows, width and height in inches.
    fn field(self) -> (f64, f64) {
        match self {
            OpticFilm::Of135 => (5184.0 / 3600.0, 10.04),
            OpticFilm::Of135i => (5256.0 / 3600.0, 10.04),
            OpticFilm::Of8200i => OF8200I.field(),
            OpticFilm::Of8300i => OF8300I.field(),
        }
    }

    /// Whether this scan can be made, with infrared or not; nothing is sent.
    pub fn check(self, req: &ScanRequest, ice: bool) -> Result<()> {
        let cannot = |what: &str| Err(Error::Invalid(format!("the OpticFilm scanners cannot do this: {what}")));
        if req.source != Source::Transparency {
            return cannot("they scan only film in its holder");
        }
        if req.samples > 1 {
            return cannot("each line is read once");
        }
        if req.color != ColorFormat::Rgb48 || req.gamma != gamma::LINEAR || req.table_gain.is_some_and(|g| g != 1.0) {
            return cannot("their scans are linear, on 16 bits");
        }
        self.pass_for(req.resolution, ice)?;
        if let Some((left, top, width, height)) = req.area {
            let (w, h) = self.field();
            // The margin around a frame may go past the edge.
            let inside = |at: f64, size: f64, end: f64| size > 0.0 && at + size / 2.0 > 0.0 && at + size / 2.0 < end;
            if !inside(left, width, w) || !inside(top, height, h) {
                return Err(Error::Invalid(format!("the area lies outside what the scanner sees, {:.1} x {:.1} mm", w * 25.4, h * 25.4)));
            }
        }
        Ok(())
    }
}

/// The part of `plane` at `area` (inches), as much of it as there is.
fn within(plane: &Plane, area: Option<(f64, f64, f64, f64)>, (x0, y0): (f64, f64)) -> Result<Pixels> {
    let Some((left, top, width, height)) = area else { return Ok((0, 0, plane.width, plane.height)) };
    let dpi = plane.resolution as f64;
    let span = |at: f64, size: f64, most: usize| {
        let edge = |v: f64| ((v * dpi).round().max(0.0) as usize).min(most);
        (edge(at), edge(at + size))
    };
    let ((l, r), (t, b)) = (span(left - x0, width, plane.width), span(top - y0, height, plane.height));
    if l >= r || t >= b {
        return Err(Error::Invalid("the area lies outside what the scanner sees".into()));
    }
    Ok((l, t, r - l, b - t))
}

/// How the lines of a pass over the holder lie.
fn holder_lay(kind: Kind, (dpi, kept): (u32, u32), pixels: usize) -> Lay {
    let row = (12 * dpi / HOLDER_DPI) as usize;
    // The width of a 135's lines is the sensor's whatever the lines'.
    let sensor = if kind == Kind::Of135 { HOLDER_DPI } else { dpi };
    Lay {
        pixels,
        across: (sensor / kept) as usize,
        along: (dpi / kept) as usize,
        flip: true,
        late: [2 * row, row, 0],
        // With both rows, the even pixels see the film 4 lines before the
        // others.
        comb: if dpi > HOLDER_DPI { 4 } else { 0 },
        comb_first: false,
        // The preview of a 135 begins 8.1 lines late.
        before: if (kind, dpi) == (Kind::Of135, 300) { (8.1 * kept as f64 / 300.0).round() as usize } else { 0 },
        gray: false,
    }
}

/// A pass of the holder, for the frames cut from it.
struct Kept {
    color: Plane,
    infrared: Option<Plane>,
}

/// An open OpticFilm.
pub struct Plustek<B: Bus> {
    pub model: OpticFilm,
    chip: Chip<B>,
    /// The last pass over the holder still in the scanner.
    kept: Option<Kept>,
    /// The last preview of an 8200i's window, for the exposure of a frame
    /// placed on it.
    preview: Option<Plane>,
    /// The levels aimed at.
    #[cfg(test)]
    vendor: bool,
}

/// Whether a holder pushed in is on its way: 5 s at most.
const AT_REST: Duration = Duration::from_secs(5);

impl<B: Bus> Plustek<B> {
    pub fn new(model: OpticFilm, bus: B) -> Self {
        let mut chip = Chip::new(bus);
        chip.pins = model == OpticFilm::Of135i;
        chip.judged = model != OpticFilm::Of8300i;
        Plustek {
            model,
            chip,
            kept: None,
            preview: None,
            #[cfg(test)]
            vendor: false,
        }
    }

    fn unknown<T>(state: &str) -> Result<T> {
        Err(Error::Protocol(format!("the scanner is in a state this driver does not know ({state}): switch it off, take the holder out, and switch it on again")))
    }

    /// Where the scanner stands, in words (`plenka info`); nothing is
    /// written.
    pub fn state(&mut self) -> Result<String> {
        Ok(match self.model {
            OpticFilm::Of135 => format!("{:?}", self.chip.stage()?),
            OpticFilm::Of135i => format!("{:?}", self.chip.stage_i()?),
            OpticFilm::Of8200i => format!("{:?}", self.chip.stage_c(&OF8200I)?),
            OpticFilm::Of8300i => format!("{:?}", self.chip.stage_c(&OF8300I)?),
        })
    }

    /// Make the scanner ready to scan: started, the holder drawn in. `ask` is
    /// told what the person has to do, then called again and again (`None`)
    /// while it is waited for; false gives up, and so does this.
    pub fn prepare(&mut self, ask: &mut dyn FnMut(Option<Ask>) -> bool) -> Result<bool> {
        match self.model {
            OpticFilm::Of135 => self.prepare_135(ask),
            OpticFilm::Of135i => self.prepare_135i(ask),
            OpticFilm::Of8200i => self.chip.start_c(&OF8200I).map(|()| true),
            OpticFilm::Of8300i => self.chip.start_c(&OF8300I).map(|()| true),
        }
    }

    /// Read the stage until the motor is at rest.
    fn at_rest<S>(&mut self, stage: impl Fn(&mut Chip<B>) -> Result<S>, moving: impl Fn(&S) -> bool) -> Result<S> {
        let began = self.chip.bus.now();
        loop {
            let s = stage(&mut self.chip)?;
            // A holder comes back from a pass in 15 s.
            if !moving(&s) || self.chip.bus.now().saturating_sub(began) > Duration::from_secs(25) {
                return Ok(s);
            }
            self.chip.bus.sleep(Duration::from_millis(200));
        }
    }

    fn prepare_135(&mut self, ask: &mut dyn FnMut(Option<Ask>) -> bool) -> Result<bool> {
        let mut asked = false;
        loop {
            match self.at_rest(Chip::stage, |s| *s == Stage::Moving)? {
                Stage::Loaded | Stage::AfterPass => return Ok(true),
                Stage::Cold => {
                    self.chip.bus.sleep(Duration::from_millis(500));
                    self.chip.sequence(Chip::cold_start)?;
                }
                Stage::NoHolder => {
                    if !std::mem::replace(&mut asked, true) && !ask(Some(Ask::Slot)) || !ask(None) {
                        return Ok(false);
                    }
                    self.chip.bus.sleep(Duration::from_millis(200));
                }
                stage @ (Stage::Started | Stage::Ejected) => {
                    let ejected = stage == Stage::Ejected;
                    if !self.pushed(if ejected { Ask::PushAgain } else { Ask::Push }, None, ask)? {
                        return Ok(false);
                    }
                    self.chip.ignored = 0;
                    self.chip.sequence(|c| c.load(ejected))?;
                    self.kept = None;
                    return Ok(true);
                }
                Stage::Moving => return Self::unknown("its motor does not stop"),
                Stage::Other(state) => return Self::unknown(&state),
            }
        }
    }

    fn prepare_135i(&mut self, ask: &mut dyn FnMut(Option<Ask>) -> bool) -> Result<bool> {
        loop {
            match self.at_rest(Chip::stage_i, |s| *s == StageI::Moving)? {
                StageI::Loaded { .. } | StageI::AfterPass { .. } => return Ok(true),
                StageI::Closed | StageI::ClosedHolder => self.chip.sequence(Chip::start_i)?,
                StageI::ColdHolder => {
                    // No start is known with a holder in: taken out first.
                    if !ask(Some(Ask::PushAgain)) {
                        return Ok(false);
                    }
                    while self.chip.stage_i()? == StageI::ColdHolder {
                        if !ask(None) {
                            return Ok(false);
                        }
                        self.chip.bus.sleep(Duration::from_millis(200));
                    }
                }
                StageI::Moving => return Self::unknown("its motor does not stop"),
                StageI::Other(state) => return Self::unknown(&state),
                stage => {
                    self.chip.before_push(&stage)?;
                    let (what, out) = if stage == StageI::Started { (Ask::Push, true) } else { (Ask::PushAgain, false) };
                    if !self.pushed(what, Some(out), ask)? {
                        return Ok(false);
                    }
                    self.kept = None;
                    // Else the rollers did not take it: pushed in again.
                    if self.chip.sequence(|c| c.load_i(stage == StageI::NotTaken))? {
                        return Ok(true);
                    }
                }
            }
        }
    }

    /// Wait until the holder is pushed in, told by an interrupt byte; `out`:
    /// also by the slot's sensor (some 135i's send no byte), from whether
    /// the slot is empty now.
    fn pushed(&mut self, what: Ask, out: Option<bool>, ask: &mut dyn FnMut(Option<Ask>) -> bool) -> Result<bool> {
        // Bytes that came before are not this push.
        for _ in 0..16 {
            if self.chip.bus.interrupt(Duration::from_millis(20))?.is_none() {
                break;
            }
        }
        if !ask(Some(what)) {
            return Ok(false);
        }
        let mut out = out;
        loop {
            // Other bytes are the buttons'.
            if self.chip.bus.interrupt(Duration::from_millis(200))? == Some(PUSHED) {
                break;
            }
            if let Some(out) = &mut out {
                let status = self.chip.read(STATUS)?;
                if status & (MOTOR | SENSOR) == SENSOR && *out {
                    break;
                }
                *out |= status & (MOTOR | SENSOR) == 0;
            }
            if !ask(None) {
                return Ok(false);
            }
        }
        // As long as Plustek's program waits.
        self.chip.bus.sleep(Duration::from_millis(500));
        let began = self.chip.bus.now();
        while self.chip.read(STATUS)? & (SENSOR | MOTOR) != SENSOR {
            if self.chip.bus.now().saturating_sub(began) > AT_REST {
                return Err(Error::Protocol("the holder was not pushed in far enough: push it until it stops, then start again".into()));
            }
            self.chip.bus.sleep(Duration::from_millis(100));
        }
        Ok(true)
    }

    /// Give the holder back; false when none is drawn in.
    pub fn eject(&mut self) -> Result<bool> {
        self.kept = None;
        let c = &mut self.chip;
        match self.model {
            OpticFilm::Of135 => match c.stage()? {
                Stage::Loaded | Stage::AfterPass => c.sequence(Chip::eject)?,
                Stage::Other(state) => return Self::unknown(&state),
                Stage::Moving => return Self::unknown("its motor runs"),
                _ => return Ok(false),
            },
            OpticFilm::Of135i => match c.stage_i()? {
                StageI::Loaded { .. } | StageI::AfterPass { .. } => c.sequence(Chip::eject_i)?,
                StageI::Other(state) => return Self::unknown(&state),
                StageI::Moving => return Self::unknown("its motor runs"),
                _ => return Ok(false),
            },
            OpticFilm::Of8200i | OpticFilm::Of8300i => return Err(Error::Invalid("the holder of this scanner is moved by hand".into())),
        }
        Ok(true)
    }

    /// The shape of the next pass over the holder, by where it stands.
    fn next_pass(&mut self, kind: Kind, dpi: u32, infrared: bool) -> Result<Shape> {
        let shape = Shape::new(kind, dpi, infrared);
        let not_loaded = || Err(Error::Protocol("the holder is not in the scanner".into()));
        let (ignored, shape) = match kind {
            Kind::Of135 => match self.chip.stage()? {
                Stage::Loaded => (0, shape),
                Stage::AfterPass => (FEED_DONE | SCAN_DONE, shape),
                _ => return not_loaded(),
            },
            Kind::Of135i => match self.chip.stage_i()? {
                StageI::Loaded { scanned: false } => (0, shape),
                StageI::Loaded { scanned: true } => (SCAN_DONE, shape.later(false)),
                StageI::AfterPass { .. } => (FEED_DONE | SCAN_DONE, shape.later(true)),
                _ => return not_loaded(),
            },
        };
        self.chip.ignored = ignored;
        Ok(shape)
    }

    fn levels(&self, kind: Kind) -> Levels {
        #[cfg(test)]
        if self.vendor {
            return Levels::vendor(kind);
        }
        Levels::linear(kind)
    }

    /// The kind of a scanner that draws the holder in.
    fn kind(&self) -> Option<Kind> {
        match self.model {
            OpticFilm::Of135 => Some(Kind::Of135),
            OpticFilm::Of135i => Some(Kind::Of135i),
            OpticFilm::Of8200i | OpticFilm::Of8300i => None,
        }
    }

    /// Whether the pass kept is good for a frame at `resolution`.
    fn good(&self, resolution: u32, ice: bool) -> bool {
        self.kept.as_ref().is_some_and(|k| k.color.resolution == resolution && (!ice || k.infrared.is_some()))
    }

    /// The bytes of memory that a scan at `resolution` takes more than is
    /// held: the whole holder's, 4.6 GB at 7200 dpi.
    pub fn room(&self, resolution: u32, ice: bool) -> Result<u64> {
        let (Some(kind), (dpi, kept)) = (self.kind(), self.model.pass_for(resolution, ice)?) else { return Ok(0) };
        if self.good(kept, ice) {
            return Ok(0);
        }
        let m = Shape::new(kind, dpi, ice);
        let (w, h) = Stack::size(&holder_lay(kind, (dpi, kept), m.pixels), if ice { m.lines / 2 } else { m.lines });
        let held = self.kept.as_ref().map_or(0, |k| (k.color.data.len() + k.infrared.as_ref().map_or(0, |i| i.data.len())) * 2);
        Ok((w * h * if ice { 8 } else { 6 }).saturating_sub(held) as u64)
    }

    /// One pass over the whole holder at `dpi`, averaged to `kept`; `None`
    /// when it was cancelled.
    fn holder_pass(&mut self, kind: Kind, (dpi, kept): (u32, u32), infrared: bool, progress: Progress<'_>) -> Result<Option<Kept>> {
        let m = self.next_pass(kind, dpi, infrared)?;
        let lay = holder_lay(kind, (dpi, kept), m.pixels);
        let lines = if infrared { m.lines / 2 } else { m.lines };
        let mut color = Stack::new(lay, lines);
        // An infrared line comes before its color line, a pair late.
        let mut ir = infrared.then(|| Stack::new(Lay { gray: true, late: lay.late.map(|l| l + 1), ..lay }, lines));
        let (total, mut got) = ((m.lines * m.line_bytes()) as u64, 0u64);
        let levels = self.levels(kind);
        let mut stopped = false;
        let whole = self.chip.scan(&m, &levels, &mut |data| {
            for line in data.chunks_exact(m.line_bytes()) {
                match &mut ir {
                    Some(ir) if (got / m.line_bytes() as u64).is_multiple_of(2) => ir.add(line),
                    _ => color.add(line),
                }
                got += line.len() as u64;
            }
            stopped |= !progress(got, total);
            !stopped
        })?;
        // Stopped on the last lines, the pass ended as a whole one.
        Ok((whole && !stopped).then(|| {
            let (color, mut infrared) = (color.done(kept), ir.map(|ir| ir.done(kept)));
            if let Some(ir) = &mut infrared {
                register::by_the_window(ir, &color);
            }
            Kept { color, infrared }
        }))
    }

    /// One pass of an 8200i's window, on the scale of exposure 1.
    fn window_pass(&mut self, take: &Take, kept: u32, progress: &mut dyn FnMut(u64) -> bool) -> Result<Option<Plane>> {
        let window = take.window;
        let row = (24 * window.dpi / machine::SENSOR_DPI) as usize;
        let n = (window.dpi / kept) as usize;
        let lay = Lay {
            pixels: window.pixels(),
            across: n,
            along: n,
            flip: false,
            // Red comes first.
            late: [0, row, 2 * row],
            comb: if window.dpi == machine::SENSOR_DPI { 4 } else { 0 },
            comb_first: window.first.is_multiple_of(2),
            before: 0,
            gray: take.infrared,
        };
        let (mut stack, mut got) = (Stack::new(lay, window.lines), 0);
        let mut stopped = false;
        let whole = self.chip.scan_c(take, &Aim::linear(), &mut |data| {
            stack.push(data);
            got += data.len() as u64;
            stopped |= !progress(got);
            !stopped
        })?;
        // Stopped on the last lines, the pass ended as a whole one: the
        // infrared pass must not start.
        Ok((whole && !stopped).then(|| {
            let mut plane = stack.done(kept);
            exposure::at_one(&mut plane, take.period() as f64 / take.of.line_period() as f64);
            plane
        }))
    }

    fn scan(&mut self, req: &ScanRequest, ice: bool, progress: Progress<'_>) -> Result<Option<(Image, Option<Image>)>> {
        self.model.check(req, ice)?;
        let (pass, kept) = self.model.pass_for(req.resolution, ice)?;
        if kept != req.resolution {
            return Err(Error::Invalid(format!("{} dpi: scan at {kept} dpi and reduce", req.resolution)));
        }
        if let Some(of) = self.model.machine() {
            return self.scan_window(of, req, pass, ice, progress);
        }
        let Some(kind) = self.kind() else { return Ok(None) };
        // Every frame of a batch is cut from one pass; a preview is a new one.
        if req.area.is_none() || !self.good(kept, ice) {
            self.kept = None;
            self.kept = self.holder_pass(kind, (pass, kept), ice, progress)?;
        }
        let Some(k) = &self.kept else { return Ok(None) };
        let at = within(&k.color, req.area, (0.0, 0.0))?;
        Ok(Some((k.color.cut(at), if ice { k.infrared.as_ref().map(|i| i.cut(at)) } else { None })))
    }

    fn scan_window(&mut self, of: &'static Machine, req: &ScanRequest, dpi: u32, ice: bool, progress: Progress<'_>) -> Result<Option<(Image, Option<Image>)>> {
        let window = of.windows.iter().find(|w| w.dpi == dpi).ok_or_else(|| Error::Invalid(format!("no window at {dpi} dpi")))?;
        let first = &of.windows[0];
        let bytes = |w: &Window| (w.lines * w.line_bytes()) as u64;
        // A scan finer than the preview has the exposure its film allows. The
        // whole window asked for: the holder may have been moved since.
        let (longer, known) = (dpi > first.dpi && of.longest(dpi) > 1.0, req.area.is_some() && self.preview.is_some());
        let before = if longer && !known { bytes(first) } else { 0 };
        let total = before + bytes(window) * if ice { 2 } else { 1 };
        self.chip.start_c(of)?;
        let mut take = Take { of, window, infrared: false, exposure: 1.0 };
        if before > 0 {
            self.preview = None;
            let Some(seen) = self.window_pass(&Take { window: first, ..take }, first.dpi, &mut |got| progress(got, total))? else { return Ok(None) };
            self.preview = Some(seen);
        }
        if let Some(seen) = self.preview.as_ref().filter(|_| longer) {
            take.exposure = exposure::of_frame(seen, within(seen, req.area, (0.0, 0.0))?, of.longest(dpi));
        }
        let Some(color) = self.window_pass(&take, req.resolution, &mut |got| progress(before + got, total))? else { return Ok(None) };
        if dpi == first.dpi && req.area.is_none() {
            self.preview = Some(Plane { data: color.data.clone(), ..color });
        }
        let ir = if ice {
            let take = Take { infrared: true, exposure: 1.0, ..take };
            let Some(mut ir) = self.window_pass(&take, req.resolution, &mut |got| progress(before + bytes(window) + got, total))? else { return Ok(None) };
            register::by_the_dust(&mut ir, &color);
            Some(ir)
        } else {
            None
        };
        // Places are those of the preview, whose window is the widest.
        let from = ((window.first - first.first) as f64 / machine::SENSOR_DPI as f64, (window.feed - first.feed) as f64 / machine::STEPS_PER_INCH as f64);
        let at = within(&color, req.area, from)?;
        if req.area.is_none() {
            return Ok(Some((color.whole(), ir.map(|i| i.whole()))));
        }
        Ok(Some((color.cut(at), ir.map(|i| i.cut(at)))))
    }
}

impl<B: Bus> Scanner for Plustek<B> {
    fn check(&self, req: &ScanRequest, ice: bool) -> Result<()> {
        self.model.check(req, ice)
    }

    fn scan_image(&mut self, req: &ScanRequest, progress: Progress<'_>) -> Result<Option<Image>> {
        Ok(self.scan(req, false, progress)?.map(|(image, _)| image))
    }

    /// The infrared is on 16 bits, whatever `ir_color`.
    fn scan_ice(&mut self, req: &ScanRequest, _ir_color: ColorFormat, _lite: bool, progress: Progress<'_>) -> Result<Option<(Image, Image)>> {
        Ok(self.scan(req, true, progress)?.and_then(|(image, ir)| Some((image, ir?))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slanted line on the film seen by both rows of a 135i's sensor comes
    /// out straight, each color with it.
    #[test]
    fn both_rows_of_the_sensor_make_one_image() {
        let lay = holder_lay(Kind::Of135i, (7200, 7200), 12);
        assert_eq!((lay.late, lay.comb), ([48, 24, 0], 4));
        let film = |x: usize, y: usize, c: usize| (300 * y + 20 * x + 5 * c) as u16;
        let mut s = Stack::new(lay, 90);
        for y in 0..90usize {
            // A pixel sees at line y what lies `late` lines before.
            let line: Vec<u8> = (0..36).flat_map(|i| {
                let (x, c) = (i / 3, i % 3);
                film(x, y.saturating_sub(lay.late[c] + 4 * (x % 2)), c).to_le_bytes()
            }).collect();
            s.add(&line);
        }
        let p = s.done(7200);
        assert_eq!((p.width, p.height), (12, 90 - 52));
        for (i, v) in p.data.iter().enumerate() {
            assert_eq!(*v, film(11 - i / 3 % 12, i / 36, i % 3), "{i}");
        }
    }
}
