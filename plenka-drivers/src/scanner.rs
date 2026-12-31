// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! What a driver offers, whatever the scanner speaks.

use crate::esci::job::{ColorFormat, Image, Progress, ScanRequest};
use crate::esci::{Esci, PassTimes};
use crate::transport::Transport;
use crate::Result;

/// Pictures at places known beforehand.
#[derive(Debug, Clone, PartialEq)]
pub struct Pictures {
    /// Left, top, width and height in the holder, inches, in the order the
    /// holder goes through the scanner.
    pub areas: Vec<(f64, f64, f64, f64)>,
    /// Those of a panoramic picture, each over two of the others: the first
    /// and the second, the third and the fourth...
    pub wide: Vec<(f64, f64, f64, f64)>,
    /// What the scanner reads of its opaque holder, of full scale.
    pub black: [f32; 3],
}

/// The light of a holder's window without film: more than `light`, of full
/// scale, over all of it but the `part` that is the darkest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Empty {
    pub light: f32,
    pub part: f64,
}

/// An open scanner that can scan.
pub trait Scanner {
    /// Whether it can do this scan, with its infrared pass or not, as far
    /// as is known before it starts. Nothing is sent.
    fn check(&self, _req: &ScanRequest, _ice: bool) -> Result<()> {
        Ok(())
    }

    /// Whether its holder has a window for each frame, opaque bars between
    /// them, and how a window without film is told.
    fn windows(&self) -> Option<Empty> {
        None
    }

    /// The pictures of its holder, where they always are: scanned without a
    /// preview.
    fn pictures(&self) -> Option<Pictures> {
        None
    }

    /// Wait until the lamp's light is steady enough for `req`; `more` is
    /// asked all along whether to go on. `false`: it said no.
    fn warm_up(&mut self, _req: &ScanRequest, _more: &mut dyn FnMut() -> bool) -> Result<bool> {
        Ok(true)
    }

    /// Run a scan; `None` when it was cancelled.
    fn scan_image(&mut self, req: &ScanRequest, progress: Progress<'_>) -> Result<Option<Image>>;

    /// A film scan with its infrared pass (in `ir_color`), same area and
    /// resolution; `lite` is Epson's "ICE Lite".
    fn scan_ice(&mut self, req: &ScanRequest, ir_color: ColorFormat, lite: bool, progress: Progress<'_>) -> Result<Option<(Image, Image)>>;

    /// Where the time of the passes completed since the last call went, in
    /// order; empty from a driver that does not measure it.
    fn take_times(&mut self) -> Vec<PassTimes> {
        Vec::new()
    }

    /// What was wrong with the scans done since the last call, though they
    /// are whole: for the person at the scanner.
    fn take_warnings(&mut self) -> Vec<String> {
        Vec::new()
    }
}

impl<T: Transport> Scanner for Esci<T> {
    fn scan_image(&mut self, req: &ScanRequest, progress: Progress<'_>) -> Result<Option<Image>> {
        Esci::scan_image(self, req, progress)
    }

    fn scan_ice(&mut self, req: &ScanRequest, ir_color: ColorFormat, lite: bool, progress: Progress<'_>) -> Result<Option<(Image, Image)>> {
        Esci::scan_ice(self, req, ir_color, lite, progress)
    }

    fn take_times(&mut self) -> Vec<PassTimes> {
        Esci::take_times(self)
    }
}
