// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! How dusty a frame is: infrared defects (color), specks (B&W).

use crate::imageops::plane;
use crate::progress::{stop_of, unless_stopped, Report};
use crate::settings::{ConvertArgs, DustArgs};
use anyhow::{bail, Result};
use plenka_epson::esci::job::Image;
use rayon::prelude::*;
use std::time::Instant;

/// How dusty a frame is, as measured by the cleaning.
#[derive(Clone, Copy, Debug)]
pub enum Dirt {
    /// Percent of the frame's pixels found defective in the infrared pass.
    Infrared(f64),
    /// Specks removed per cm² of film by `--dust` (B&W).
    Specks(f64),
}

impl Dirt {
    /// Over the `--dust-warn` thresholds.
    pub fn too_much(self, a: &ConvertArgs) -> bool {
        match self {
            Dirt::Infrared(p) => a.dust_warn > 0.0 && p > a.dust_warn,
            Dirt::Specks(n) => a.dust_warn_specks > 0.0 && n > a.dust_warn_specks,
        }
    }

    pub fn describe(self) -> String {
        match self {
            Dirt::Infrared(p) => format!("{p:.2}% of the frame defective in infrared"),
            Dirt::Specks(n) => format!("{n:.1} dust specks per cm²"),
        }
    }
}

/// Infrared cleaning settings.
fn ice_params(a: &ConvertArgs) -> plenka_filmscan::ice::IceParams {
    plenka_filmscan::ice::IceParams { max_width_mm: a.ice_width, threshold: a.ice_threshold, ..Default::default() }
}

/// Defects found in the infrared pass `ir` of a color scan whose linear
/// planes are `planes`; stopped as `r` says.
pub fn infrared_defects(img: &Image, planes: &[Vec<f32>], ir: &Image, a: &ConvertArgs, r: &dyn Report) -> Result<plenka_filmscan::ice::IceReport> {
    let (w, h) = (img.width as usize, img.height as usize);
    if (ir.width, ir.height) != (img.width, img.height) {
        bail!("infrared is {}x{}, image {}x{}", ir.width, ir.height, img.width, img.height);
    }
    let p = ice_params(a);
    let vis: Vec<f32> = (0..w * h).into_par_iter().map(|i| (planes[0][i] + planes[1][i] + planes[2][i]) / 3.0).collect();
    unless_stopped(plenka_filmscan::ice::defect_mask_until(&plane(ir, 0), &vis, w, h, img.resolution as f64, &p, stop_of(r)))
}

/// Print the frames over the dust thresholds; `rescan(i)` gives the command
/// to scan frame `i` again, when known.
pub fn report_dirt(dirt: &[(usize, String, Dirt)], a: &ConvertArgs, rescan: &dyn Fn(usize) -> Option<String>, r: &dyn Report) {
    let dusty: Vec<_> = dirt.iter().filter(|(_, _, d)| d.too_much(a)).collect();
    if dusty.is_empty() {
        return;
    }
    r.line("\nDusty frames: clean the film (blower, antistatic brush; the holder too) and scan them again:".to_string());
    for (i, name, d) in dusty {
        r.line(format!("  frame {} ({name}): {}", i + 1, d.describe()));
        if let Some(cmd) = rescan(*i) {
            r.line(format!("    {cmd}"));
        }
    }
}

/// `--dust` on a gray positive: the specks removed, reported.
pub fn run_dust(gray: &mut plenka_filmscan::frames::Gray, a: &DustArgs, r: &dyn Report) -> plenka_filmscan::dust::DustReport {
    let start = Instant::now();
    let rep = plenka_filmscan::dust::remove_dust(
        gray,
        &plenka_filmscan::dust::DustParams {
            max_size_mm: a.dust_size,
            strength: a.dust_strength,
            grow: a.dust_strength / 2.0,
            uniformity: a.dust_uniformity,
            ..Default::default()
        },
    );
    r.line(format!(
        "  dust: {} specks removed ({} px); left alone: {} larger marks, {} on texture; {:.1} s",
        rep.removed,
        rep.pixels,
        rep.skipped_large,
        rep.skipped_textured,
        start.elapsed().as_secs_f64()
    ));
    rep
}
