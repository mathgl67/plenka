// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67
// Ported from Epson Scan 2, Copyright (C) SEIKO EPSON Corporation (LGPL-2.1).

//! Rule-driven parsing of ESC/I-2 replies into a tree of values.
//!
//! A reply is a flat stream of primitives; the grammar of what follows each
//! key is not self-describing, so each reply type comes with a rule table
//! (port of the `*PaseRule()` tables of `ESCI2Command.cpp`). Unknown keys are
//! skipped one token at a time, like Epson Scan 2 does.

use std::collections::BTreeMap;
use std::fmt;

use super::codec::{Token, Tokenizer};
use super::codes::{cap, datatype, header, info, stat};
use super::fcc::Fcc;
use crate::{Error, Result};

/// What follows a key.
#[derive(Debug, Clone, Copy)]
pub enum Rule {
    /// One primitive.
    OneValue,
    /// Nothing: the key's presence means true.
    Boolean,
    /// The key and the codes that follow, up to the next `#` key, are all true.
    BooleanList,
    /// Two numbers: width, height.
    Size,
    /// Four numbers: x, y, width, height.
    Rect,
    /// A byte string, read as text.
    Str,
    /// Primitives up to the next `#` key.
    List,
    /// Two numbers: min, max.
    Range,
    /// `LIST ...` or `RANG min max`.
    ListOrRange,
    /// Part code, then a value: `{part: value}`.
    PartValue,
    /// Three numbers: width, dummy bytes per line, height.
    PageStart,
    /// Two numbers: width, height.
    PageEnd,
    /// Eight numbers (background levels).
    BgLevel,
    /// `VALD n` or `INVD`.
    Focus,
    /// End of a reply header.
    Terminator,
    /// The next key is parsed with a sub-table, into a nested map.
    Nested(Rules),
}

pub type Rules = &'static [(Fcc, Rule)];

/// A parsed value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Bool(bool),
    Num(i64),
    Code(Fcc),
    Str(String),
    Data(Vec<u8>),
    Size { width: i64, height: i64 },
    Rect { x: i64, y: i64, width: i64, height: i64 },
    List(Vec<Value>),
    Range { min: i64, max: i64 },
    Nums(Vec<i64>),
    Map(Dict),
}

pub type Dict = BTreeMap<Fcc, Value>;

impl From<Token> for Value {
    fn from(t: Token) -> Self {
        match t {
            Token::Code(c) => Value::Code(c),
            Token::Num(n) => Value::Num(n),
            Token::Data(d) => Value::Data(d),
        }
    }
}

impl Value {
    pub fn as_num(&self) -> Option<i64> {
        match self {
            Value::Num(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_code(&self) -> Option<Fcc> {
        match self {
            Value::Code(c) => Some(*c),
            _ => None,
        }
    }

    pub fn as_map(&self) -> Option<&Dict> {
        match self {
            Value::Map(m) => Some(m),
            _ => None,
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Bool(b) => write!(f, "{b}"),
            Value::Num(n) => write!(f, "{n}"),
            Value::Code(c) => write!(f, "'{c}'"),
            Value::Str(s) => write!(f, "{s:?}"),
            Value::Data(d) => write!(f, "h\"{}\"", d.escape_ascii()),
            Value::Size { width, height } => write!(f, "{width} x {height}"),
            Value::Rect { x, y, width, height } => write!(f, "({x}, {y}) {width} x {height}"),
            Value::Range { min, max } => write!(f, "{min}..={max}"),
            Value::List(v) => {
                write!(f, "[")?;
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{x}")?;
                }
                write!(f, "]")
            }
            Value::Nums(v) => write!(f, "{v:?}"),
            Value::Map(m) => {
                write!(f, "{{")?;
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "'{k}': {v}")?;
                }
                write!(f, "}}")
            }
        }
    }
}

/// Print a dictionary as an indented tree.
pub fn write_tree(out: &mut impl fmt::Write, dict: &Dict, indent: usize) -> fmt::Result {
    for (k, v) in dict {
        match v {
            Value::Map(m) => {
                writeln!(out, "{:indent$}{k}", "")?;
                write_tree(out, m, indent + 2)?;
            }
            _ => writeln!(out, "{:indent$}{k}  {v}", "")?,
        }
    }
    Ok(())
}

/// Parse a whole reply (header or payload) with the given rules.
pub fn parse(tok: &mut Tokenizer<'_>, rules: Rules) -> Result<Dict> {
    let mut dict = Dict::new();
    let Some(mut next) = tok.next_token()? else {
        return Err(Error::Protocol("empty reply".into()));
    };
    loop {
        match element(next, tok, rules, &mut dict)? {
            Some(t) => next = t,
            None => return Ok(dict),
        }
    }
}

fn lookup(rules: Rules, key: Fcc) -> Option<Rule> {
    rules.iter().find(|(k, _)| *k == key).map(|(_, r)| *r)
}

fn num(tok: &mut Tokenizer<'_>) -> Result<Option<i64>> {
    Ok(tok.next_token()?.and_then(|t| t.as_num()))
}

/// Parse one element starting at `key`; returns the token after it.
fn element(key: Token, tok: &mut Tokenizer<'_>, rules: Rules, dict: &mut Dict) -> Result<Option<Token>> {
    let Token::Code(key) = key else { return tok.next_token() };
    let Some(rule) = lookup(rules, key) else { return tok.next_token() };

    match rule {
        Rule::Nested(sub) => {
            let Some(next) = tok.next_token()? else { return Ok(None) };
            let entry = dict.entry(key).or_insert_with(|| Value::Map(Dict::new()));
            if !matches!(entry, Value::Map(_)) {
                *entry = Value::Map(Dict::new());
            }
            let Value::Map(sub_dict) = entry else { unreachable!() };
            element(next, tok, sub, sub_dict)
        }
        Rule::OneValue => {
            let Some(v) = tok.next_token()? else { return Ok(None) };
            dict.insert(key, v.into());
            tok.next_token()
        }
        Rule::Boolean => {
            dict.insert(key, Value::Bool(true));
            tok.next_token()
        }
        Rule::BooleanList => {
            dict.insert(key, Value::Bool(true));
            loop {
                match tok.next_token()? {
                    Some(Token::Code(c)) if !c.is_key() => {
                        dict.insert(c, Value::Bool(true));
                    }
                    other => return Ok(other),
                }
            }
        }
        Rule::Size => {
            let (Some(width), Some(height)) = (num(tok)?, num(tok)?) else { return Ok(None) };
            dict.insert(key, Value::Size { width, height });
            tok.next_token()
        }
        Rule::Rect => {
            let (Some(x), Some(y), Some(width), Some(height)) = (num(tok)?, num(tok)?, num(tok)?, num(tok)?)
            else {
                return Ok(None);
            };
            dict.insert(key, Value::Rect { x, y, width, height });
            tok.next_token()
        }
        Rule::Str => {
            if let Some(Token::Data(d)) = tok.next_token()? {
                let s = String::from_utf8_lossy(&d).trim_end_matches([' ', '\0']).to_string();
                if !s.is_empty() {
                    dict.insert(key, Value::Str(s));
                }
            }
            tok.next_token()
        }
        Rule::List => list(key, tok, dict),
        Rule::Range => range(key, tok, dict),
        Rule::ListOrRange => match tok.next_token()? {
            Some(Token::Code(c)) if c == datatype::LIST => list(key, tok, dict),
            Some(Token::Code(c)) if c == datatype::RANGE => range(key, tok, dict),
            Some(Token::Code(_)) => tok.next_token(),
            other => Ok(other),
        },
        Rule::PartValue => {
            let (part, value) = (tok.next_token()?, tok.next_token()?);
            if let (Some(Token::Code(part)), Some(value)) = (part, value) {
                let entry = dict.entry(key).or_insert_with(|| Value::Map(Dict::new()));
                if let Value::Map(m) = entry {
                    m.insert(part, value.into());
                }
            }
            tok.next_token()
        }
        Rule::PageStart | Rule::PageEnd | Rule::BgLevel => {
            let n = match rule {
                Rule::PageStart => 3,
                Rule::PageEnd => 2,
                _ => 8,
            };
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                let Some(x) = num(tok)? else { return Ok(None) };
                v.push(x);
            }
            dict.insert(key, Value::Nums(v));
            tok.next_token()
        }
        Rule::Focus => {
            if let Some(Token::Code(part)) = tok.next_token()? {
                let value = if part == stat::FOCUS_VALID {
                    num(tok)?
                } else if part == stat::FOCUS_INVALID {
                    Some(0)
                } else {
                    None
                };
                if let Some(v) = value {
                    let entry = dict.entry(key).or_insert_with(|| Value::Map(Dict::new()));
                    if let Value::Map(m) = entry {
                        m.insert(part, Value::Num(v));
                    }
                }
            }
            tok.next_token()
        }
        Rule::Terminator => {
            tok.detach_refill();
            Ok(None)
        }
    }
}

fn list(key: Fcc, tok: &mut Tokenizer<'_>, dict: &mut Dict) -> Result<Option<Token>> {
    let mut items = match dict.remove(&key) {
        Some(Value::List(v)) => v,
        _ => Vec::new(),
    };
    let next = loop {
        match tok.next_token()? {
            Some(Token::Code(c)) if c.is_key() => break Some(Token::Code(c)),
            Some(t) => items.push(t.into()),
            None => break None,
        }
    };
    dict.insert(key, Value::List(items));
    Ok(next)
}

fn range(key: Fcc, tok: &mut Tokenizer<'_>, dict: &mut Dict) -> Result<Option<Token>> {
    let (Some(min), Some(max)) = (num(tok)?, num(tok)?) else { return Ok(None) };
    dict.insert(key, Value::Range { min, max });
    tok.next_token()
}

// ---------------------------------------------------------------------------
// Rule tables
// ---------------------------------------------------------------------------

use Rule::*;

pub static HEADER: Rules = &[
    (header::ERROR, PartValue),
    (header::ATTENTION, OneValue),
    (header::NOT_READY, OneValue),
    (header::PARAMETER, OneValue),
    (header::SURFACE_TYPE, OneValue),
    (header::PAGE_START, PageStart),
    (header::PAGE_END, PageEnd),
    (header::LEFTOVER_PAGE, OneValue),
    (header::DOCUMENT_TYPE, List),
    (header::DOUBLE_FEED_INFO, OneValue),
    (header::SUSPEND_NOTIFY, Boolean),
    (header::TERMINATOR, Terminator),
];

static INFO_ADF: Rules = &[
    (info::TYPE, OneValue),
    (info::DUPLEX, OneValue),
    (info::ORDER, OneValue),
    (info::PREFEED, Boolean),
    (info::WIDTH_DETECTION, Boolean),
    (info::HEIGHT_DETECTION, Boolean),
    (info::GUIDE_POSITION, OneValue),
    (info::GUIDELESS, Boolean),
    (info::AUTO_SCAN, Boolean),
    (info::SCAN_AREA, Size),
    (info::MIN_DOCUMENT_SIZE, Size),
    (info::MAX_DOCUMENT_SIZE, Size),
    (info::BASIC_RESOLUTION, OneValue),
    (info::AUTO_RECOVERY, Boolean),
    (info::OVERSCAN_SIZE, Size),
    (info::CR_SHEET_DETECTION, Boolean),
    (info::LOAD, Boolean),
];

static INFO_FB: Rules = &[
    (info::WIDTH_DETECTION, Boolean),
    (info::HEIGHT_DETECTION, Boolean),
    (info::GUIDE_POSITION, OneValue),
    (info::SCAN_AREA, Size),
    (info::BASIC_RESOLUTION, OneValue),
    (info::OVERSCAN_SIZE, Size),
];

static INFO_TPU: Rules = &[
    (info::SCAN_AREA, Size),
    (info::BASIC_RESOLUTION, OneValue),
    (info::OVERSCAN_SIZE, Size),
];

pub static INFO: Rules = &[
    (info::ADF, Nested(INFO_ADF)),
    (info::FB, Nested(INFO_FB)),
    (info::TPU, Nested(INFO_TPU)),
    (info::MAX_IMAGE_PIXELS, Size),
    (info::PUSH_BUTTON, Boolean),
    (info::PRODUCT_NAME, Str),
    (info::SERIAL_NUMBER, Str),
    (info::VERSION, Str),
    (info::DEVICE_BUFFER_SIZE, OneValue),
    (info::DUMMYLESS, Boolean),
    (info::AUTHENTICATION, Boolean),
    (info::INITIALIZATION, Boolean),
    (info::AUTO_FOCUS, Boolean),
    (info::MANUAL_FOCUS, ListOrRange),
    (info::AUTO_FEEDING_MODE, Boolean),
    (info::MIN_DOUBLE_FEED_LEN, OneValue),
    (info::CROPPABLE_RESOLUTION, ListOrRange),
    (info::PUSH_SCAN_READY, Boolean),
    (info::JOB, ListOrRange),
    (info::EXT_INFO, Boolean),
    (info::HASH_TYPE, OneValue),
];

static CAP_ADF: Rules = &[
    (cap::ADF_DUPLEX, Boolean),
    (cap::ADF_PAPER_END_DETECTION, Boolean),
    (cap::ADF_DOUBLE_FEED_0, BooleanList),
    (cap::ADF_DOUBLE_FEED_1, BooleanList),
    (cap::ADF_DOUBLE_FEED_2, BooleanList),
    (cap::ADF_DOUBLE_FEED_3, BooleanList),
    (cap::ADF_LENGTH_DOUBLE_FEED, Boolean),
    (cap::ADF_SW_DOUBLE_FEED, Boolean),
    (cap::ADF_SW_PAPER_PROTECTION, Boolean),
    (cap::SCAN_SPEED_SELECTION, Boolean),
    (cap::ADF_BG_BLACK, BooleanList),
    (cap::ADF_BG_GRAY, BooleanList),
    (cap::ADF_BG_WHITE, BooleanList),
    (cap::ADF_PAPER_LOAD, Boolean),
    (cap::ADF_PAPER_EJECTION, Boolean),
    (cap::CROPPING, BooleanList),
    (cap::ADF_CROPPING_INSCRIBED, BooleanList),
    (cap::SKEW_CORRECTION, Boolean),
    (cap::OVERSCAN_SIZE, BooleanList),
    (cap::ADF_OVERSCAN_CROPPING, BooleanList),
    (cap::ADF_PASSPORT_CR_SHEET, Boolean),
    (cap::RESOLUTION, ListOrRange),
    (cap::ADF_CLEANING, Boolean),
    (cap::ADF_CALIBRATION, Boolean),
];

static CAP_FB: Rules = &[
    (cap::FB_LAMP1, BooleanList),
    (cap::FB_LAMP2, BooleanList),
    (cap::SCAN_SPEED_SELECTION, Boolean),
    (cap::CROPPING, Boolean),
    (cap::SKEW_CORRECTION, Boolean),
    (cap::OVERSCAN_SIZE, Boolean),
    (cap::RESOLUTION, ListOrRange),
];

static CAP_TPU: Rules = &[
    (cap::TPU_NEGATIVE, Boolean),
    (cap::TPU_INFRARED, Boolean),
    (cap::TPU_MAGNIFICATION_CORRECT, Boolean),
    (cap::SCAN_SPEED_SELECTION, Boolean),
    (cap::CROPPING, Boolean),
    (cap::SKEW_CORRECTION, Boolean),
    (cap::OVERSCAN_SIZE, Boolean),
    (cap::RESOLUTION, ListOrRange),
];

pub static CAPABILITIES: Rules = &[
    (cap::ADF, Nested(CAP_ADF)),
    (cap::FB, Nested(CAP_FB)),
    (cap::TPU, Nested(CAP_TPU)),
    (cap::COLOR_FORMAT, ListOrRange),
    (cap::IMAGE_FORMAT, ListOrRange),
    (cap::JPEG_QUALITY, ListOrRange),
    (cap::THRESHOLD, ListOrRange),
    (cap::CONTRAST, ListOrRange),
    (cap::BRIGHTNESS, ListOrRange),
    (cap::GAMMA_SCALE, ListOrRange),
    (cap::SHARPNESS_FILTER, ListOrRange),
    (cap::BG_REMOVAL, ListOrRange),
    (cap::COLOR_COUNTER_TYPE, ListOrRange),
    (cap::DITHER_HALFTONE, ListOrRange),
    (cap::GAMMA_MODE, ListOrRange),
    (cap::GAMMA_TABLE, ListOrRange),
    (cap::COLOR_MATRIX, ListOrRange),
    (cap::DETECT_BP, ListOrRange),
    (cap::DETECT_BP_LEVEL, ListOrRange),
    (cap::DETECT_CT, ListOrRange),
    (cap::SKIP_IMAGE, ListOrRange),
    (cap::MIRRORING, ListOrRange),
    (cap::RESOLUTION_MAIN, ListOrRange),
    (cap::RESOLUTION_SUB, ListOrRange),
    (cap::CROPPING_SIZE, ListOrRange),
    (cap::FOCUS, ListOrRange),
    (cap::EDGE_FILL_COLOR, ListOrRange),
    (cap::EDGE_FILL_AREA, ListOrRange),
    (cap::QUIET_MODE, ListOrRange),
    (cap::LAMINATED_PAPER, ListOrRange),
];

static STAT_SCAN_PARAMETER: Rules = &[
    (stat::SCAN_PARAMETER_ALL, Boolean),
    (stat::SCAN_PARAMETER_AFMC, Boolean),
    (stat::SCAN_PARAMETER_PCS, Boolean),
];

pub static STATUS: Rules = &[
    (stat::PAPER_SIZE, PartValue),
    (stat::ERROR, PartValue),
    (stat::PUSH_BUTTON, OneValue),
    (stat::DOC_SEPARATION, OneValue),
    (stat::CARD_SCANNING, OneValue),
    (stat::BATTERY, OneValue),
    (stat::SENSOR_GLASS, OneValue),
    (stat::SCANNER_POSITION, OneValue),
    (stat::WARNING, PartValue),
    (stat::FOCUS, Focus),
    (stat::ERROR_CODE, OneValue),
    (stat::SCAN_PARAMETER, Nested(STAT_SCAN_PARAMETER)),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::esci2::codes;

    fn p(bytes: &[u8], rules: Rules) -> Dict {
        parse(&mut Tokenizer::new(bytes), rules).unwrap()
    }

    #[test]
    fn info_reply() {
        let d = p(
            b"#FB DETX#FB AREAi0021590i0029720#TPURESOd400#PRDh00DPerfection V8\0\0\0#DSZi0262144#VERh004X980",
            INFO,
        );
        let fb = d[&info::FB].as_map().unwrap();
        assert_eq!(fb[&info::WIDTH_DETECTION], Value::Bool(true));
        assert_eq!(fb[&info::SCAN_AREA], Value::Size { width: 21590, height: 29720 });
        assert_eq!(d[&info::TPU].as_map().unwrap()[&info::BASIC_RESOLUTION], Value::Num(400));
        assert_eq!(d[&info::PRODUCT_NAME].as_str(), Some("Perfection V8"));
        assert_eq!(d[&info::DEVICE_BUFFER_SIZE], Value::Num(262144));
        assert_eq!(d[&info::VERSION].as_str(), Some("X980"));
    }

    #[test]
    fn list_and_range() {
        let d = p(b"#COLLISTC024C048M008#RSMRANGd050i0006400#FB RSMSLISTd300d600", CAPABILITIES);
        assert_eq!(
            d[&cap::COLOR_FORMAT],
            Value::List(vec![
                Value::Code(cap::COLOR_RGB24),
                Value::Code(cap::COLOR_RGB48),
                Value::Code(cap::COLOR_MONO8)
            ])
        );
        assert_eq!(d[&cap::RESOLUTION_MAIN], Value::Range { min: 50, max: 6400 });
        assert_eq!(
            d[&cap::FB].as_map().unwrap()[&cap::RESOLUTION],
            Value::List(vec![Value::Num(300), Value::Num(600)])
        );
    }

    #[test]
    fn header_with_error_and_terminator() {
        let d = p(b"#errTPU OPN #nrdBUSY#---garbage", HEADER);
        assert_eq!(
            d[&header::ERROR].as_map().unwrap()[&Fcc::new(b"TPU ")],
            Value::Code(codes::error_factor::COVER_OPEN)
        );
        assert_eq!(d[&header::NOT_READY], Value::Code(codes::not_ready::BUSY));
    }

    #[test]
    fn unknown_keys_are_skipped() {
        let d = p(b"#ZZZ#PRDh002ok\0\0", INFO);
        assert_eq!(d[&info::PRODUCT_NAME].as_str(), Some("ok"));
    }

    #[test]
    fn page_numbers_and_flags() {
        let d = p(b"#pstd001i0004800d002#pend001d003#sus#---", HEADER);
        assert_eq!(d[&header::PAGE_START], Value::Nums(vec![1, 4800, 2]));
        assert_eq!(d[&header::PAGE_END], Value::Nums(vec![1, 3]));
        assert_eq!(d[&header::SUSPEND_NOTIFY], Value::Bool(true));
        // A page start cut short: what came before is kept.
        let d = p(b"#sus#pstd001", HEADER);
        assert!(d.contains_key(&header::SUSPEND_NOTIFY) && !d.contains_key(&header::PAGE_START));
    }

    #[test]
    fn status_focus_and_errors() {
        let d = p(b"#FCSVALDd025#ERRADF PJ  #WRNTPU LMP ", STATUS);
        let focus = d[&stat::FOCUS].as_map().unwrap();
        assert_eq!(focus[&stat::FOCUS_VALID].as_num(), Some(25));
        assert_eq!(d[&stat::ERROR].as_map().unwrap()[&Fcc::new(b"ADF ")].as_code(), Some(Fcc::new(b"PJ  ")));
        assert!(d[&stat::WARNING].as_map().is_some());
        // An invalid focus reads 0; an unknown part is left out.
        let d = p(b"#FCSINVD", STATUS);
        assert_eq!(d[&stat::FOCUS].as_map().unwrap()[&stat::FOCUS_INVALID], Value::Num(0));
        let d = p(b"#FCSWHAT#FCSINVD", STATUS);
        assert_eq!(d[&stat::FOCUS].as_map().unwrap().len(), 1);
    }

    #[test]
    fn boolean_lists_and_nested_tables() {
        // A table's key comes again before each of its elements.
        let d = p(b"#ADFCRP CRPI#TPUFAST#TPURSMSRANGd050d100#COLC024", CAPABILITIES);
        let adf = d[&cap::ADF].as_map().unwrap();
        assert_eq!(adf[&cap::CROPPING], Value::Bool(true));
        assert_eq!(adf[&cap::ADF_CROPPING_INSCRIBED], Value::Bool(true));
        let tpu = d[&cap::TPU].as_map().unwrap();
        assert_eq!(tpu[&cap::SCAN_SPEED_SELECTION], Value::Bool(true));
        assert_eq!(tpu[&cap::RESOLUTION], Value::Range { min: 50, max: 100 });
        // A list-or-range key followed by neither: skipped.
        assert!(!d.contains_key(&cap::COLOR_FORMAT));
    }

    #[test]
    fn short_and_empty_replies() {
        assert!(parse(&mut Tokenizer::new(&b""[..]), INFO).is_err(), "an empty reply");
        // A size without its height, a blank string: left out.
        let d = p(b"#PRDh004    #FB AREAi0021590", INFO);
        assert!(!d.contains_key(&info::PRODUCT_NAME));
        assert!(!d[&info::FB].as_map().unwrap().contains_key(&info::SCAN_AREA));
        // A range without its maximum.
        let d = p(b"#RSMRANGd050", CAPABILITIES);
        assert!(!d.contains_key(&cap::RESOLUTION_MAIN));
    }

    #[test]
    fn values_as_text() {
        let mut m = Dict::new();
        m.insert(Fcc::new(b"A   "), Value::Num(1));
        let cases = [
            (Value::Bool(true), "true"),
            (Value::Num(-3), "-3"),
            (Value::Code(Fcc::new(b"RAW ")), "'RAW '"),
            (Value::Str("V850".into()), "\"V850\""),
            (Value::Data(vec![b'a', 0]), "h\"a\\x00\""),
            (Value::Size { width: 2, height: 3 }, "2 x 3"),
            (Value::Rect { x: 1, y: 2, width: 3, height: 4 }, "(1, 2) 3 x 4"),
            (Value::Range { min: 50, max: 6400 }, "50..=6400"),
            (Value::List(vec![Value::Num(1), Value::Num(2)]), "[1, 2]"),
            (Value::Nums(vec![1, 2]), "[1, 2]"),
            (Value::Map(m.clone()), "{'A   ': 1}"),
        ];
        for (v, text) in cases {
            assert_eq!(v.to_string(), text);
        }
        assert_eq!((Value::Num(1).as_str(), Value::Num(1).as_code(), Value::Num(1).as_map()), (None, None, None));
        let mut top = Dict::new();
        top.insert(Fcc::new(b"#FB "), Value::Map(m));
        top.insert(Fcc::new(b"#VER"), Value::Str("1.11".into()));
        let mut out = String::new();
        write_tree(&mut out, &top, 2).unwrap();
        assert_eq!(out, "  #FB \n    A     1\n  #VER  \"1.11\"\n");
    }

    /// Replies made of the keys known, in any order, with bytes changed by a
    /// fixed seed: read or refused, never a panic.
    #[test]
    fn damaged_replies_do_not_panic() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        let all = [HEADER, INFO, CAPABILITIES, STATUS];
        for _ in 0..20_000 {
            let rules = all[next(all.len())];
            let mut reply = Vec::new();
            for _ in 0..1 + next(12) {
                match next(6) {
                    0 => reply.extend_from_slice(b"d123"),
                    1 => reply.extend_from_slice(b"i-000200"),
                    2 => reply.extend_from_slice(b"x00000FF"),
                    3 => reply.extend_from_slice(b"h005abcde\0\0\0"),
                    _ => reply.extend_from_slice(rules[next(rules.len())].0.as_bytes()),
                }
            }
            if next(2) == 0 {
                let at = next(reply.len());
                reply[at] = next(256) as u8;
            }
            reply.truncate(1 + next(reply.len()));
            let _ = parse(&mut Tokenizer::new(reply), rules);
        }
    }

    #[test]
    fn every_value_in_words() {
        const KEY: Fcc = Fcc::new(b"#KEY");
        const SUB: Fcc = Fcc::new(b"#SUB");
        let d = p(b"#KEYd001d002d010d020#SUBd100d600", &[(KEY, Rule::Rect), (SUB, Rule::Range)]);
        assert_eq!((d[&KEY].to_string().as_str(), d[&SUB].to_string().as_str()), ("(1, 2) 10 x 20", "100..=600"));
        // Cut short, a value is left out.
        assert!(p(b"#KEYd001d002", &[(KEY, Rule::Rect)]).is_empty() && p(b"#SUBd100", &[(SUB, Rule::Range)]).is_empty());
        let map = Value::Map([(KEY, Value::Num(1)), (SUB, Value::Bool(true))].into());
        assert_eq!(map.to_string(), "{'#KEY': 1, '#SUB': true}");
        assert_eq!(Value::List(vec![Value::Code(KEY), Value::Str("a".into()), Value::Data(b"\x01b".to_vec())]).to_string(), r#"['#KEY', "a", h"\x01b"]"#);
        assert_eq!((Value::Size { width: 3, height: 4 }.to_string(), Value::Nums(vec![1, 2]).to_string()), ("3 x 4".into(), "[1, 2]".into()));
        assert_eq!((map.as_num(), map.as_str(), map.as_code(), Value::Num(1).as_map()), (None, None, None, None));
    }
}
