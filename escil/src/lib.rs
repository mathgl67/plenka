//! escil: open-source driver library for Epson scanners.
//!
//! The protocol implementation is informed by the LGPL-2.1 sources of
//! Epson Scan 2 (`ES2Command`), which contain the ESC/I and ESC/I-2
//! command layers.

pub mod device;
pub mod model;

pub use device::{find_scanners, FoundScanner};
pub use model::{CommandSet, Model, MODELS};

/// Epson's USB vendor ID.
pub const EPSON_VID: u16 = 0x04b8;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("USB error: {0}")]
    Usb(#[from] nusb::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
