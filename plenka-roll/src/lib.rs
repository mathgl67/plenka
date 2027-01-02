// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Film rolls for plenka: what the `plenka` command line does, as a library
//! the GUI shares.
//!
//! - [`settings`]: the conversion, scan and detection settings (they are
//!   also the command line's flags, with their help).
//! - [`settings_file`]: `plenka.toml`, a roll's settings and its frames'.
//! - [`scanning`]: `scan` and `scan-frames` on any transport; [`device`]
//!   opens the scanner.
//! - [`convert`]: a roll's two-pass conversion (analysis, then render).
//! - [`files`]: the names of a roll's files (scans, infrared, positives).
//! - [`output`], [`tiff`], [`icc`], [`xmp`], [`exif`]: the files written.
//! - [`import`]: pictures other programs made, brought into a roll.
//! - [`renumber`]: the frames renumbered as the negative.
//! - [`parity`]: the scans protected from a disk's decay (PAR2).
//! - [`history`]: the versions of a roll's settings and information.
//! - [`roll`]: `roll.toml`, the roll's information; [`contact`] and [`pdf`]:
//!   the contact sheet.
//! - [`library`]: what the user keeps for all rolls: the export
//!   [`recipes`], the [`signatures`] laid over the positives, the
//!   [`borders`] put around them.
//! - [`presets`]: settings under a name, laid on a roll or on frames.
//! - [`keys`]: the interface's keys changed by the user.
//! - [`progress`]: the events work reports, and cancelling it; [`perf`]:
//!   how long it takes.
//! - [`awake`]: the computer kept from sleeping while a scanner works.
//! - [`notify`]: a notification of the desktop.
//! - [`support`]: the report a user sends about a scanner.
//! - [`imageops`]: small image helpers.

mod atomic;
pub mod awake;
pub mod borders;
pub mod camera;
pub mod config;
pub mod contact;
pub mod convert;
pub mod curves;
pub mod device;
pub mod exif;
pub mod files;
pub mod history;
pub mod icc;
pub mod imageops;
pub mod import;
pub mod interrupt;
pub mod keys;
pub mod library;
mod ljpeg;
pub mod notify;
pub mod output;
pub mod parity;
pub mod pdf;
pub mod perf;
pub mod canon;
mod pieces;
pub mod plustek;
pub mod presets;
pub mod progress;
pub mod recipes;
pub mod renumber;
pub mod roll;
mod room;
pub mod sandbox;
pub mod scanning;
pub mod settings;
pub mod settings_file;
pub mod signatures;
pub mod support;
/// Helpers of the tests (also with the `testutil` feature).
#[cfg(any(test, feature = "testutil"))]
pub mod testutil;
pub mod tiff;
pub mod v600;
pub mod xmp;

/// plenka's version, as the programs show it and the files record it. A
/// nightly build (`.github/workflows/release.yml`) sets `PLENKA_VERSION`,
/// with its commit: "0.2.0 (3d401f4)".
pub const VERSION: &str = match option_env!("PLENKA_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// Parsers for the settings alone, as the command line reads them, for
/// the tests.
#[cfg(test)]
pub(crate) mod testcli {
    use crate::settings::{ConvertArgs, ScanArgs, ScanFramesArgs};
    use clap::Parser;

    #[derive(Parser)]
    pub struct Convert {
        pub inputs: Vec<std::path::PathBuf>,
        #[arg(short, long)]
        pub output: std::path::PathBuf,
        #[command(flatten)]
        pub convert: ConvertArgs,
    }

    #[derive(Parser)]
    pub struct ScanFrames {
        #[command(flatten)]
        pub args: ScanFramesArgs,
    }

    #[derive(Parser)]
    pub struct Scan {
        #[command(flatten)]
        pub args: ScanArgs,
    }
}
