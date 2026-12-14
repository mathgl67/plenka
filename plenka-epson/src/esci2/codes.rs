// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from Epson Scan 2, Copyright (C) SEIKO EPSON Corporation (LGPL-2.1).

//! ESC/I-2 protocol constants (from `ESCI2Defs.h`).

#![allow(dead_code)]

use super::fcc::Fcc;

const fn f(c: &[u8; 4]) -> Fcc {
    Fcc::new(c)
}

/// Control bytes for entering an ESC/I-2 mode: `FS` followed by a letter.
pub const FS: u8 = 0x1C;
pub const ACK: u8 = 0x06;
pub const FS_CONTROL: u8 = b'X';
pub const FS_INQUIRY: u8 = b'Y';
pub const FS_MAINTENANCE: u8 = b'Z';

/// Size of a reply header read.
pub const HEADER_SIZE: usize = 64;

pub mod request {
    use super::*;
    pub const FINALIZE: Fcc = f(b"FIN ");
    pub const CANCEL: Fcc = f(b"CAN ");
    pub const INFO: Fcc = f(b"INFO");
    pub const CAPA: Fcc = f(b"CAPA");
    pub const CAPB: Fcc = f(b"CAPB");
    pub const PARA: Fcc = f(b"PARA");
    pub const PARB: Fcc = f(b"PARB");
    pub const RESA: Fcc = f(b"RESA");
    pub const RESB: Fcc = f(b"RESB");
    pub const STATUS: Fcc = f(b"STAT");
    pub const AFM: Fcc = f(b"AFM ");
    pub const MECH: Fcc = f(b"MECH");
    pub const TRANSFER: Fcc = f(b"TRDT");
    pub const IMAGE: Fcc = f(b"IMG ");
    pub const PUSH_SCAN_READY: Fcc = f(b"SRDY");
    pub const JOB: Fcc = f(b"JOB ");
    pub const EXT_INFO: Fcc = f(b"EXI ");
    /// Reply to an unknown request code.
    pub const REPLY_UNKNOWN: Fcc = f(b"UNKN");
    /// Reply to a request not allowed in the current mode.
    pub const REPLY_INVALID: Fcc = f(b"INVD");
}

pub mod datatype {
    use super::*;
    pub const LIST: Fcc = f(b"LIST");
    pub const RANGE: Fcc = f(b"RANG");
}

pub mod header {
    use super::*;
    pub const ERROR: Fcc = f(b"#err");
    pub const NOT_READY: Fcc = f(b"#nrd");
    pub const PAGE_START: Fcc = f(b"#pst");
    pub const PAGE_END: Fcc = f(b"#pen");
    pub const LEFTOVER_PAGE: Fcc = f(b"#lft");
    pub const ATTENTION: Fcc = f(b"#atn");
    pub const SURFACE_TYPE: Fcc = f(b"#typ");
    pub const PARAMETER: Fcc = f(b"#par");
    pub const DOCUMENT_TYPE: Fcc = f(b"#doc");
    pub const DOUBLE_FEED_INFO: Fcc = f(b"#dfi");
    pub const SUSPEND_NOTIFY: Fcc = f(b"#sus");
    pub const TERMINATOR: Fcc = f(b"#---");
}

pub mod not_ready {
    use super::*;
    pub const USER_AUTH: Fcc = f(b"AFEN");
    pub const RESERVED: Fcc = f(b"RSVD");
    pub const WARMING_UP: Fcc = f(b"WUP ");
    pub const BUSY: Fcc = f(b"BUSY");
    pub const NONE: Fcc = f(b"NONE");
}

/// Error factors reported in `#err` (part, factor).
pub mod error_factor {
    use super::*;
    pub const COVER_OPEN: Fcc = f(b"OPN ");
    pub const PAPER_JAM: Fcc = f(b"PJ  ");
    pub const PAPER_EMPTY: Fcc = f(b"PE  ");
    pub const FATAL: Fcc = f(b"ERR ");
    pub const LAMP_TIME: Fcc = f(b"LTF ");
    pub const CR_LOCK: Fcc = f(b"LOCK");
    pub const DOUBLE_FEED: Fcc = f(b"DFED");
    pub const TRAY_CLOSE: Fcc = f(b"DTCL");
    pub const AUTH_FAIL: Fcc = f(b"AUTH");
    pub const NO_PERMISSION: Fcc = f(b"PERM");
    pub const CR_SHEET_SENSOR: Fcc = f(b"CSS ");
    pub const ET_SENSOR: Fcc = f(b"ETS ");
    pub const PAPER_PROTECT: Fcc = f(b"PPRT");
    pub const SEPARATION_LEVER: Fcc = f(b"SEP ");
    pub const POSE: Fcc = f(b"POSE");
    pub const GAP_SENSOR: Fcc = f(b"GAP ");
    pub const PAPER_REMOVE: Fcc = f(b"PRMW");
    pub const STACKER: Fcc = f(b"STK ");
    pub const SKEW: Fcc = f(b"PSKW");
    pub const PE_SENSOR: Fcc = f(b"PES ");

    /// Factors Epson Scan 2 treats as errors. It ignores any other factor.
    pub const KNOWN: &[Fcc] = &[
        COVER_OPEN, PAPER_JAM, PAPER_EMPTY, CR_LOCK, DOUBLE_FEED, TRAY_CLOSE, LAMP_TIME,
        AUTH_FAIL, NO_PERMISSION, CR_SHEET_SENSOR, STACKER, PAPER_REMOVE, SKEW, ET_SENSOR,
        PAPER_PROTECT, SEPARATION_LEVER, POSE, GAP_SENSOR, FATAL, PE_SENSOR,
    ];
}

/// Keys of the `INFO` reply.
pub mod info {
    use super::*;
    pub const ADF: Fcc = f(b"#ADF");
    pub const TPU: Fcc = f(b"#TPU");
    pub const FB: Fcc = f(b"#FB ");
    pub const MAX_IMAGE_PIXELS: Fcc = f(b"#IMX");
    pub const PUSH_BUTTON: Fcc = f(b"#PB ");
    pub const PRODUCT_NAME: Fcc = f(b"#PRD");
    pub const SERIAL_NUMBER: Fcc = f(b"#S/N");
    pub const VERSION: Fcc = f(b"#VER");
    pub const DEVICE_BUFFER_SIZE: Fcc = f(b"#DSZ");
    pub const EXT_DATA_PORT: Fcc = f(b"#EXT");
    pub const DUMMYLESS: Fcc = f(b"#DLS");
    pub const AUTHENTICATION: Fcc = f(b"#ATH");
    pub const INITIALIZATION: Fcc = f(b"#INI");
    pub const AUTO_FOCUS: Fcc = f(b"#FCA");
    pub const MANUAL_FOCUS: Fcc = f(b"#FCM");
    pub const AUTO_FEEDING_MODE: Fcc = f(b"#AFM");
    pub const MIN_DOUBLE_FEED_LEN: Fcc = f(b"#DFM");
    pub const CROPPABLE_RESOLUTION: Fcc = f(b"#CRR");
    pub const PUSH_SCAN_READY: Fcc = f(b"#SRD");
    pub const JOB: Fcc = f(b"#JOB");
    pub const EXT_INFO: Fcc = f(b"#EXI");
    pub const HASH_TYPE: Fcc = f(b"#HAT");

    // Sub-keys of #ADF / #FB / #TPU.
    pub const TYPE: Fcc = f(b"TYPE");
    pub const DUPLEX: Fcc = f(b"DPLX");
    pub const ORDER: Fcc = f(b"FORD");
    pub const PREFEED: Fcc = f(b"PREF");
    pub const WIDTH_DETECTION: Fcc = f(b"DETX");
    pub const HEIGHT_DETECTION: Fcc = f(b"DETY");
    pub const GUIDE_POSITION: Fcc = f(b"ALGN");
    pub const GUIDELESS: Fcc = f(b"GDLS");
    pub const AUTO_SCAN: Fcc = f(b"ASCN");
    pub const SCAN_AREA: Fcc = f(b"AREA");
    pub const MIN_DOCUMENT_SIZE: Fcc = f(b"AMIN");
    pub const MAX_DOCUMENT_SIZE: Fcc = f(b"AMAX");
    pub const BASIC_RESOLUTION: Fcc = f(b"RESO");
    pub const AUTO_RECOVERY: Fcc = f(b"RCVR");
    pub const OVERSCAN_SIZE: Fcc = f(b"OVSN");
    pub const CR_SHEET_DETECTION: Fcc = f(b"CRST");
    pub const LOAD: Fcc = f(b"LOAD");
}

/// Keys of the `CAPA` / `CAPB` reply.
pub mod cap {
    use super::*;
    pub const ADF: Fcc = f(b"#ADF");
    pub const TPU: Fcc = f(b"#TPU");
    pub const FB: Fcc = f(b"#FB ");
    pub const COLOR_FORMAT: Fcc = f(b"#COL");
    pub const IMAGE_FORMAT: Fcc = f(b"#FMT");
    pub const JPEG_QUALITY: Fcc = f(b"#JPG");
    pub const THRESHOLD: Fcc = f(b"#THR");
    pub const DITHER_HALFTONE: Fcc = f(b"#DTH");
    pub const GAMMA_MODE: Fcc = f(b"#GMM");
    pub const GAMMA_TABLE: Fcc = f(b"#GMT");
    pub const COLOR_MATRIX: Fcc = f(b"#CMX");
    pub const SHARPNESS_FILTER: Fcc = f(b"#SFL");
    pub const MIRRORING: Fcc = f(b"#MRR");
    pub const RESOLUTION_MAIN: Fcc = f(b"#RSM");
    pub const RESOLUTION_SUB: Fcc = f(b"#RSS");
    pub const CROPPING_SIZE: Fcc = f(b"#CRP");
    pub const FOCUS: Fcc = f(b"#FCS");
    pub const EDGE_FILL_COLOR: Fcc = f(b"#FLC");
    pub const EDGE_FILL_AREA: Fcc = f(b"#FLA");
    pub const QUIET_MODE: Fcc = f(b"#QIT");
    pub const LAMINATED_PAPER: Fcc = f(b"#LAM");
    pub const BG_REMOVAL: Fcc = f(b"#BGR");
    pub const BRIGHTNESS: Fcc = f(b"#BRT");
    pub const CONTRAST: Fcc = f(b"#CTR");
    pub const GAMMA_SCALE: Fcc = f(b"#GMS");
    pub const DETECT_BP: Fcc = f(b"#DBP");
    pub const DETECT_BP_LEVEL: Fcc = f(b"#DBL");
    pub const DETECT_CT: Fcc = f(b"#DCT");
    pub const SKIP_IMAGE: Fcc = f(b"#SIE");
    pub const COLOR_COUNTER_TYPE: Fcc = f(b"#CCT");

    // ADF sub-keys
    pub const ADF_DUPLEX: Fcc = f(b"DPLX");
    pub const ADF_PAPER_END_DETECTION: Fcc = f(b"PEDT");
    pub const ADF_DOUBLE_FEED_0: Fcc = f(b"DFL0");
    pub const ADF_DOUBLE_FEED_1: Fcc = f(b"DFL1");
    pub const ADF_DOUBLE_FEED_2: Fcc = f(b"DFL2");
    pub const ADF_DOUBLE_FEED_3: Fcc = f(b"DFL3");
    pub const ADF_LENGTH_DOUBLE_FEED: Fcc = f(b"LDF ");
    pub const ADF_SW_DOUBLE_FEED: Fcc = f(b"SDF ");
    pub const ADF_SW_PAPER_PROTECTION: Fcc = f(b"SPP ");
    pub const ADF_BG_BLACK: Fcc = f(b"BGBK");
    pub const ADF_BG_GRAY: Fcc = f(b"BGGY");
    pub const ADF_BG_WHITE: Fcc = f(b"BGWH");
    pub const ADF_PAPER_LOAD: Fcc = f(b"LOAD");
    pub const ADF_PAPER_EJECTION: Fcc = f(b"EJCT");
    pub const ADF_CROPPING_INSCRIBED: Fcc = f(b"CRPI");
    pub const ADF_OVERSCAN_CROPPING: Fcc = f(b"OVTN");
    pub const ADF_PASSPORT_CR_SHEET: Fcc = f(b"PCS ");
    pub const ADF_CLEANING: Fcc = f(b"CLEN");
    pub const ADF_CALIBRATION: Fcc = f(b"CALB");

    // Shared FB / TPU / ADF sub-keys
    pub const SCAN_SPEED_SELECTION: Fcc = f(b"FAST");
    pub const CROPPING: Fcc = f(b"CRP ");
    pub const SKEW_CORRECTION: Fcc = f(b"SKEW");
    pub const OVERSCAN_SIZE: Fcc = f(b"OVSN");
    pub const RESOLUTION: Fcc = f(b"RSMS");

    // FB sub-keys
    pub const FB_LAMP1: Fcc = f(b"LMP1");
    pub const FB_LAMP2: Fcc = f(b"LMP2");

    // TPU sub-keys
    pub const TPU_AREA1: Fcc = f(b"ARE1");
    pub const TPU_AREA2: Fcc = f(b"ARE2");
    pub const TPU_NEGATIVE: Fcc = f(b"NEGL");
    /// Written `'IR '` (3 characters) in Epson's source, which cannot match
    /// anything on the wire. The real code is still to be confirmed on the device.
    pub const TPU_INFRARED: Fcc = f(b"IR  ");
    pub const TPU_MAGNIFICATION_CORRECT: Fcc = f(b"MAGC");

    // Color formats
    pub const COLOR_RGB24: Fcc = f(b"C024");
    pub const COLOR_RGB48: Fcc = f(b"C048");
    pub const COLOR_MONO8: Fcc = f(b"M008");
    pub const COLOR_MONO16: Fcc = f(b"M016");
    // Image formats
    pub const FORMAT_RAW: Fcc = f(b"RAW ");
    pub const FORMAT_JPEG: Fcc = f(b"JPG ");
}

/// Keys of the `STAT` reply.
pub mod stat {
    use super::*;
    pub const ERROR: Fcc = f(b"#ERR");
    pub const PAPER_SIZE: Fcc = f(b"#PSZ");
    pub const FOCUS: Fcc = f(b"#FCS");
    pub const PUSH_BUTTON: Fcc = f(b"#PB ");
    pub const DOC_SEPARATION: Fcc = f(b"#SEP");
    pub const SCANNER_POSITION: Fcc = f(b"#POS");
    pub const CARD_SCANNING: Fcc = f(b"#CSL");
    pub const BATTERY: Fcc = f(b"#BAT");
    pub const SENSOR_GLASS: Fcc = f(b"#GLS");
    pub const WARNING: Fcc = f(b"#WRN");
    pub const SCAN_PARAMETER: Fcc = f(b"#USP");
    pub const ERROR_CODE: Fcc = f(b"#ERC");
    pub const SCAN_PARAMETER_ALL: Fcc = f(b"ALL ");
    pub const SCAN_PARAMETER_AFMC: Fcc = f(b"AFMC");
    pub const SCAN_PARAMETER_PCS: Fcc = f(b"PCS ");
    pub const FOCUS_VALID: Fcc = f(b"VALD");
    pub const FOCUS_INVALID: Fcc = f(b"INVD");
}
