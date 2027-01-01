// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from Epson Scan 2, Copyright (C) SEIKO EPSON Corporation (LGPL-2.1).

//! Per-model profiles. Adding a scanner should mean adding an entry here,
//! not writing new code paths.

/// Command protocol family spoken by the scanner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandSet {
    /// Legacy ESC/I with the `FS` extended commands (levels B7/B8).
    /// Epson Scan 2 calls it `kPrvHRD_CommandType_FS` (model JSON value 1).
    Esci,
    /// ESC/I-2 (model JSON value 4).
    Esci2,
    /// Low-level commands, the computer driving the motor and calibrating
    /// (model JSON value 3, Epson's closed interpreter): `docs/v600.md`.
    HostBase,
    /// Plustek's OpticFilm 135, 135i, 8200i and 8300i: the registers of their chip
    /// ([`crate::plustek`], `docs/plustek.md`).
    OpticFilm,
    /// Canon's CanoScan FS4000US: SCSI commands over USB
    /// ([`crate::canon`], `docs/fs4000.md`).
    Canon,
}

/// Static description of a supported scanner model.
#[derive(Debug, Clone, Copy)]
pub struct Model {
    /// Marketing name.
    pub name: &'static str,
    /// Japanese / internal name.
    pub alt_name: &'static str,
    /// Epson Scan 2 model ID (e.g. `ES00FE`).
    pub es2_id: &'static str,
    pub vid: u16,
    pub pid: u16,
    pub command_set: CommandSet,
    /// Has a transparency unit (film scanning).
    pub has_tpu: bool,
    /// Supports Digital ICE (infrared channel).
    pub has_ice: bool,
    /// Motorized focus (`ESC p`). Without it the scanner ACKs `ESC p` but
    /// ignores it, and focus is set with the film holders' height adjusters.
    pub has_focus: bool,
    /// Sets the cancel bit in the status of every image block of a scan
    /// nobody cancelled ([`crate::esci::Esci::ignore_cancel`]).
    pub false_cancel: bool,
}

/// Plustek's scanners, not run on one by plenka: OptiScan 135's sequences.
const fn optic_film(name: &'static str, pid: u16, has_ice: bool) -> Model {
    Model { name, alt_name: "", es2_id: "", vid: crate::plustek::VID, pid, command_set: CommandSet::OpticFilm, has_tpu: true, has_ice, has_focus: false, false_cancel: false }
}

pub const MODELS: &[Model] = &[
    Model {
        // The V800 Photo and the V850 Pro are the same scanner for software:
        // same USB ID, same Epson Scan 2 model file (ES00FE lists both names).
        name: "Epson Perfection V800 Photo / V850 Pro",
        alt_name: "GT-X980",
        es2_id: "ES00FE",
        vid: crate::EPSON_VID,
        pid: 0x0151,
        // Confirmed on the device: NAKs the ESC/I-2 `FS X`/`FS Y`, answers
        // `FS I` with command level B8, firmware 1.11.
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: true,
        // ES00FE.json has no ESFocus key. Confirmed on the device: ESC p is
        // ACKed but ignored (ESC q stays 0x40, same sharpness at 0, 1, 2, 2.5,
        // 3 mm). Focus follows the TPU area instead: area 1 is focused for the
        // holders, area 2 for the glass (31% less sharp on film in a holder).
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // Not tested on the device. Epson Scan 2 model file ES0063 ("GT-X900",
        // "PerfectionV700"; the V750 Pro has the same USB ID): same command set
        // (FS, kPrvHRD_CommandType_FS) and the same film features as ES00FE:
        // two lenses (ESDoubleLens), TPU area 2 (ESTPU2Bit 2), Digital ICE and
        // ICE Lite, all film sizes (ESFilmSizeRange 63), no ESFocus key, no
        // model-specific quirk in ModelInfo.json. No firmware upload (the udev
        // rules list none for 012c).
        name: "Epson Perfection V700 Photo / V750 Pro",
        alt_name: "GT-X900",
        es2_id: "ES0063",
        vid: crate::EPSON_VID,
        pid: 0x012c,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: true,
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // Not tested on the device, nor in Epson Scan 2 (no model file).
        // SANE's epson2 backend (facts only, its code is GPL-2.0) lists
        // 012a as the GT-X800 / Perfection 4990 Photo, status "good", with
        // the FS extended commands, and reads its TPU area 2 from FS I as
        // for the GT-X900 and GT-X980. Digital ICE: the same ESC # exchange.
        name: "Epson Perfection 4990 Photo",
        alt_name: "GT-X800",
        es2_id: "",
        vid: crate::EPSON_VID,
        pid: 0x012a,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: true,
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // Not tested on the device, nor in Epson Scan 2 (no model file).
        // SANE's epson2 lists 0128 as the GT-X700 / Perfection 4870 Photo,
        // status "complete"; resolutions from FS I. SANE reads a TPU area 2
        // only for the GT-X800/X900/X980: film on the glass is refused if FS I
        // reports none.
        name: "Epson Perfection 4870 Photo",
        alt_name: "GT-X700",
        es2_id: "",
        vid: crate::EPSON_VID,
        pid: 0x0128,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: true,
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // Not tested on the device, nor in Epson Scan 2 (no model file).
        // Sold in Japan only; SANE's epson2 lists 0135, status "good".
        name: "Epson GT-X970",
        alt_name: "GT-X970",
        es2_id: "",
        vid: crate::EPSON_VID,
        pid: 0x0135,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: true,
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // Not tested on the device, nor in Epson Scan 2 (no model file).
        // SANE's epson2 lists 010e as the ES-2200 / Expression 1680, status
        // "complete" (the 1680 Pro is the same scanner sold with the
        // transparency unit, IEEE 1394 an option), and reads its images
        // with FS G as for the Expression 1600 before it. Whether it takes
        // FS I and FS W is not known: a refusal is reported at the opening
        // (`esci::resync`). No Digital ICE.
        name: "Epson Expression 1680 / 1680 Pro",
        alt_name: "ES-2200",
        es2_id: "",
        vid: crate::EPSON_VID,
        pid: 0x010e,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: false,
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // Not tested on the device. A3 flatbeds speaking FS (ESCommandType 1
        // in their Epson Scan 2 model files), the transparency unit an
        // option: without it FS I gives no TPU area and film is refused.
        // No Digital ICE.
        name: "Epson Expression 10000XL",
        alt_name: "ES-10000G",
        es2_id: "ES003F",
        vid: crate::EPSON_VID,
        pid: 0x0129,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: false,
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // As the 10000XL.
        name: "Epson Expression 11000XL",
        alt_name: "ES-G11000",
        es2_id: "ES00DF",
        vid: crate::EPSON_VID,
        pid: 0x014b,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: false,
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // As the 10000XL.
        name: "Epson Expression 12000XL",
        alt_name: "DS-G20000",
        es2_id: "ES012C",
        vid: crate::EPSON_VID,
        pid: 0x015b,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: false,
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // Not tested by us, nor in Epson Scan 2 (no model file). SANE's logs
        // (Debian bug 597922) show it at level B8, answering FS I (basic 1600
        // dpi, film area 48 x 231 mm: a 35 mm strip), FS F, FS W and FS G, and
        // its FS G and image blocks with status 0x12: the cancel bit, wrongly.
        // The transparency unit is built in the 1650 Photo, an option of the
        // 1650.
        name: "Epson Perfection 1650 / 1650 Photo",
        alt_name: "GT-8200",
        es2_id: "",
        vid: crate::EPSON_VID,
        pid: 0x0110,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: false,
        has_focus: false,
        false_cancel: true,
    },
    Model {
        // Not tested on the device, nor in Epson Scan 2 (no model file). SANE's
        // epson2 lists 010a as the GT-8700, status "complete". Whether it takes
        // the FS commands is not known: a refusal is reported at the opening.
        name: "Epson Perfection 1640SU / 1640SU Photo",
        alt_name: "GT-8700",
        es2_id: "",
        vid: crate::EPSON_VID,
        pid: 0x010a,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: false,
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // As the 1640SU: SANE "complete", the FS commands not proven.
        name: "Epson Perfection 1660 Photo",
        alt_name: "GT-8300UF",
        es2_id: "",
        vid: crate::EPSON_VID,
        pid: 0x011e,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: false,
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // As the 1640SU: SANE "complete", the FS commands not proven.
        name: "Epson Perfection 2400 Photo",
        alt_name: "GT-9300UF",
        es2_id: "",
        vid: crate::EPSON_VID,
        pid: 0x011b,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: false,
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // As the 1640SU: SANE "complete", the FS commands not proven.
        name: "Epson Perfection 2450 Photo",
        alt_name: "GT-9700F",
        es2_id: "",
        vid: crate::EPSON_VID,
        pid: 0x0112,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: false,
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // As the 1640SU: SANE "complete", the FS commands not proven.
        name: "Epson Perfection 3200 Photo",
        alt_name: "GT-9800F",
        es2_id: "",
        vid: crate::EPSON_VID,
        pid: 0x011c,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: false,
        has_focus: false,
        false_cancel: false,
    },
    Model {
        // As the 1640SU; SANE masks its cancel bit as the 1650's.
        name: "Epson Expression 1600",
        alt_name: "ES-2000",
        es2_id: "",
        vid: crate::EPSON_VID,
        pid: 0x0107,
        command_set: CommandSet::Esci,
        has_tpu: true,
        has_ice: false,
        has_focus: false,
        false_cancel: true,
    },
    Model {
        // Film in the holder only. One lens, no TPU area 2.
        name: "Epson Perfection V600 Photo",
        alt_name: "GT-X820",
        es2_id: "ES00A1",
        vid: crate::EPSON_VID,
        pid: 0x013a,
        command_set: CommandSet::HostBase,
        has_tpu: true,
        has_ice: true,
        has_focus: false,
        false_cancel: false,
    },
    optic_film("Plustek OpticFilm 135", 0x1422, false),
    optic_film("Plustek OpticFilm 135i", 0x1436, true),
    optic_film("Plustek OpticFilm 8200i", 0x1825, true),
    optic_film("Plustek OpticFilm 8300i", 0x181F, true),
    Model {
        // Run on a scanner, whose holder slips (docs/fs4000.md). Its focus is searched on each picture by the driver.
        name: "Canon CanoScan FS4000US",
        alt_name: "IX-40015G",
        es2_id: "",
        vid: crate::canon::VID,
        pid: crate::canon::PID,
        command_set: CommandSet::Canon,
        has_tpu: true,
        has_ice: true,
        has_focus: false,
        false_cancel: false,
    },
];

/// Look up a known model by USB IDs.
pub fn lookup(vid: u16, pid: u16) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.vid == vid && m.pid == pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn film_scanners() {
        let v850 = lookup(crate::EPSON_VID, 0x0151).unwrap();
        assert!(v850.name.contains("V800") && v850.name.contains("V850"));
        let v700 = lookup(crate::EPSON_VID, 0x012c).unwrap();
        assert_eq!(
            (v700.es2_id, v700.command_set),
            ("ES0063", CommandSet::Esci)
        );
        assert!(v700.has_tpu && v700.has_ice);
        assert_eq!(lookup(crate::EPSON_VID, 0x013a).unwrap().command_set, CommandSet::HostBase);
        for pid in [0x012a, 0x0128, 0x0135, 0x010e, 0x0129, 0x014b, 0x015b, 0x0110, 0x010a, 0x011e, 0x011b, 0x0112, 0x011c, 0x0107] {
            let m = lookup(crate::EPSON_VID, pid).unwrap();
            assert!(m.command_set == CommandSet::Esci && m.has_tpu && !m.has_focus, "{}", m.name);
        }
        assert!(lookup(crate::EPSON_VID, 0x012a).unwrap().has_ice);
        assert!(!lookup(crate::EPSON_VID, 0x0129).unwrap().has_ice);
        let cancels: Vec<u16> = MODELS.iter().filter(|m| m.false_cancel).map(|m| m.pid).collect();
        assert_eq!(cancels, [0x0110, 0x0107]);
        assert!(!lookup(crate::EPSON_VID, 0x0110).unwrap().has_ice);
        for m in MODELS.iter().filter(|m| m.command_set == CommandSet::OpticFilm) {
            assert_eq!(lookup(crate::plustek::VID, m.pid).unwrap().name, m.name);
            assert!(crate::plustek::OpticFilm::of(m.pid).is_some());
        }
        let mut pids: Vec<u16> = MODELS.iter().map(|m| m.pid).collect();
        pids.sort();
        pids.dedup();
        assert_eq!(pids.len(), MODELS.len(), "one entry per USB ID");
    }
}
