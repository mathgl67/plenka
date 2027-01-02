// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! plenka-drivers: open-source drivers for film scanners.
//!
//! The protocol implementations are ported from the LGPL-2.1 sources of
//! Epson Scan 2 (`ES2Command`): [`esci`] for legacy ESC/I scanners such as
//! the Perfection V850, [`esci2`] for recent models. [`hostbase`] is the
//! Perfection V600's, from USB captures. [`plustek`] is another maker's:
//! the OpticFilm 135, 135i, 8200i and 8300i. [`canon`] is the CanoScan FS4000US',
//! from USB captures. [`ptp`] is for cameras, Nikon's, Fujifilm's, Canon's, Sony's, Olympus'
//! and Panasonic's.

/// An exchange printed on stderr (`PLENKA_TRACE`). `eprintln!` would panic once its reader is
/// gone, and leave the scanner in the middle of a transfer.
macro_rules! trace {
    ($($t:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), $($t)*);
    }};
}

pub mod canon;
pub mod device;
pub mod esci;
pub mod esci2;
pub mod hostbase;
pub mod model;
pub mod plustek;
pub mod ptp;
pub mod scanner;
pub mod transport;

pub use device::{find_scanners, FoundScanner};
/// The USB library, for what [`FoundScanner::info`] tells.
pub use nusb;
pub use model::{CommandSet, Model, MODELS};
pub use scanner::Scanner;

/// Epson's USB vendor ID.
pub const EPSON_VID: u16 = 0x04b8;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("USB error: {0}")]
    Usb(#[from] nusb::Error),
    #[error("USB transfer failed: {0}")]
    Transfer(nusb::transfer::TransferError),
    #[error("the scanner did not answer in time")]
    Timeout,
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("cannot encode: {0}")]
    Encode(String),
    #[error("scanner does not know request {0}")]
    UnknownRequest(esci2::Fcc),
    #[error("request {0} is not allowed in the current mode")]
    InvalidInMode(esci2::Fcc),
    #[error("scanner error: {part} {factor}")]
    Device { part: esci2::Fcc, factor: esci2::Fcc },
    #[error("scanner stayed busy")]
    Busy,
    #[error("scanner is in use by another program")]
    DeviceInUse,
    #[error("scanner requires authentication")]
    AuthRequired,
    #[error("{command} refused (reply {reply:#04x})")]
    Refused { command: String, reply: u8 },
    #[error("scanner error: {0}")]
    Scanner(esci::StatusError),
    #[error("invalid request: {0}")]
    Invalid(String),
}

impl From<nusb::transfer::TransferError> for Error {
    /// nusb cancels a transfer that lasts too long.
    fn from(e: nusb::transfer::TransferError) -> Self {
        match e {
            nusb::transfer::TransferError::Cancelled => Error::Timeout,
            e => Error::Transfer(e),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
