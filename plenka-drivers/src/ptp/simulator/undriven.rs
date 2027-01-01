// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A camera without a driver here: a Sony DSC-RX100, which gives its files and takes no order
//! (its operations and its settings are those libgphoto2 lists). It panics at any writing.

use super::*;

#[derive(Default)]
pub struct Undriven {
    pub session: bool,
    pub wire: Wire,
}

impl Undriven {
    /// The name its owner gave it, and its number: never to be told.
    pub const OWNER: &str = "Camille's camera";
    pub const SERIAL: &str = "00000000000000003282933001234567";
}

impl Bus for Undriven {
    fn send(&mut self, c: &[u8]) -> Result<()> {
        let Some(Asked::Operation(code, id, p)) = self.wire.asked(c) else { panic!("written to") };
        let of = p.first().copied().unwrap_or(0);
        let (reply, data) = match code {
            0x1001 => {
                let mut d = vec![100, 0, 0xFF, 0xFF, 0xFF, 0xFF, 100, 0];
                d.extend(text(""));
                d.extend([0, 0]);
                d.extend(codes(&[0x1001, 0x1002, 0x1003, 0x1004, 0x1007, 0x1008, 0x1009, 0x1014, 0x1015, 0x1016, 0x9801, 0x9280]));
                d.extend(codes(&[0x4004, 0x4005, 0x4006]));
                d.extend(codes(&[0x5001, 0xD402, 0xD303]));
                d.extend([codes(&[]), codes(&[0x3801])].concat());
                d.extend([text("Sony Corporation"), text("DSC-RX100"), text("1.0"), text(Undriven::SERIAL)].concat());
                (OK, Some(d))
            }
            0x1002 => {
                self.session = true;
                (OK, None)
            }
            _ if !self.session => (0x2003, None),
            0x1003 => {
                self.session = false;
                (OK, None)
            }
            0x1014 if of == 0x5001 => (OK, Some(vec![1, 0x50, 2, 0, 0, 100, 80, 0])),
            0x1014 if of == 0xD402 => (OK, Some([&[2, 0xD4, 0xFF, 0xFF, 1][..], &text(""), &text(Undriven::OWNER), &[0]].concat())),
            0x1015 if of == 0xD402 => (OK, Some(text(Undriven::OWNER))),
            0x1014 | 0x1015 => (0x200A, None),
            _ => panic!("{code:#06x} asked"),
        };
        if let Some(d) = data {
            self.wire.put(DATA, code, id, &d);
        }
        self.wire.put(RESPONSE, reply, id, &[]);
        Ok(())
    }

    fn receive(&mut self, max: usize) -> Result<Vec<u8>> {
        self.wire.receive(max)
    }

    fn packet(&self) -> usize {
        Wire::PACKET
    }
}
