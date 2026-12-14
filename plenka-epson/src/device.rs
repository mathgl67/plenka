// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! USB device discovery.

use nusb::MaybeFuture;

use crate::model::{self, Model};

/// An Epson USB device found on the bus.
#[derive(Debug)]
pub struct FoundScanner {
    pub info: nusb::DeviceInfo,
    /// `None` if the device is an Epson product plenka does not know yet.
    pub model: Option<&'static Model>,
}

/// List every Epson USB device, with its model profile when known.
pub fn find_scanners() -> crate::Result<Vec<FoundScanner>> {
    let devices = nusb::list_devices().wait()?;
    Ok(devices
        .filter(|d| d.vendor_id() == crate::EPSON_VID)
        .map(|info| {
            let model = model::lookup(info.vendor_id(), info.product_id());
            FoundScanner { info, model }
        })
        .collect())
}
