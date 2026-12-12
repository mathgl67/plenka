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
}

pub const MODELS: &[Model] = &[Model {
    name: "Epson Perfection V850 Pro",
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
}];

/// Look up a known model by USB IDs.
pub fn lookup(vid: u16, pid: u16) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.vid == vid && m.pid == pid)
}
