// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! plenka-gui: the film interface. For now, the light table of a roll
//! already scanned: its frames rendered with the roll's settings, which
//! are edited here, saved in the roll's `plenka.toml` and exported as
//! positives the way `plenka convert` makes them.

// No console window next to the interface on Windows (release builds:
// a debug build keeps it, for the traces).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod accel;
mod app;
mod i18n;
mod rects;
mod scan;
mod widgets;
#[cfg(test)]
mod testroll;
mod work;

fn main() -> eframe::Result {
    let dir = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    // The work leaves a core to the interface.
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let _ = rayon::ThreadPoolBuilder::new().num_threads(cores.saturating_sub(1).max(1)).build_global();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 900.0])
            .with_title("plenka")
            .with_app_id("plenka")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/logo-256.png")).expect("the logo is a PNG")),
        ..Default::default()
    };
    eframe::run_native("plenka", options, Box::new(|cc| Ok(Box::new(app::App::new(cc, dir)))))
}
