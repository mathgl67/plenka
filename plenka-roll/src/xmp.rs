// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! XMP packet of a positive: what `roll.toml` says about its frame, in the
//! standard properties photo software reads (Lightroom, darktable,
//! digiKam, exiftool…), plus the film and development details in plenka's
//! own namespace.
//!
//! - title: roll number and frame; description: roll description and the
//!   frame's note; creator: author; keywords: film and format;
//! - location (IPTC), camera (`tiff:Model`), lens, aperture, shutter speed,
//!   EI as ISO, shooting date when it is a single date;
//! - `plenka:` film, format, filters, development (developer, dilution,
//!   time, temperature, agitation, date, lab).

use crate::roll::{Roll, Value};
use std::fmt::Write as _;

/// plenka's XMP namespace, for what no standard property holds.
pub const NS: &str = "urn:x-plenka:roll:1.0/";

/// `s` as XML text, without the characters XML does not allow.
fn esc(s: &str) -> String {
    let allowed = |c: &char| !matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}');
    let s: String = s.chars().filter(allowed).collect();
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A number as an XMP rational: `2.8` → `28/10`.
pub(crate) fn rational(x: f64) -> String {
    let tenths = (x * 10.0).round() as i64;
    if tenths % 10 == 0 { format!("{}/1", tenths / 10) } else { format!("{tenths}/10") }
}

/// A time in seconds as an XMP rational, to the microsecond: `0.004` →
/// `1/250`, `2.5` → `5/2`.
fn seconds(x: f64) -> Option<String> {
    let (n, d) = ((x * 1e6).round(), 1_000_000u64);
    if !(1.0..=u32::MAX as f64 * 1e6).contains(&n) {
        return None;
    }
    let n = n as u64;
    let (mut a, mut b) = (n, d);
    while b > 0 {
        (a, b) = (b, a % b);
    }
    Some(format!("{}/{}", n / a, d / a))
}

/// `f/2.8`, `F2.8` or `2.8` → 2.8.
pub(crate) fn f_number(s: &str) -> Option<f64> {
    let t = s.trim().trim_start_matches(['f', 'F']).trim_start_matches('/').trim();
    t.replace(',', ".").parse().ok().filter(|&v: &f64| v > 0.0 && v.is_finite())
}

/// `1/30`, `1/30 s`, `2s` or `2` → the rational in seconds.
pub(crate) fn exposure_time(s: &str) -> Option<String> {
    let t = s.trim().trim_end_matches(['s', '"']).trim();
    match t.split_once('/') {
        Some((a, b)) => {
            let (a, b): (u32, u32) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
            (a > 0 && b > 0).then(|| format!("{a}/{b}"))
        }
        None => t.replace(',', ".").parse::<f64>().ok().and_then(seconds),
    }
}

/// A single date, `YYYY`, `YYYY-MM` or `YYYY-MM-DD`, as written.
pub(crate) fn single_date(s: &str) -> Option<&str> {
    let t = s.trim();
    let ok = match t.len() {
        4 | 7 | 10 => t.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() }),
        _ => false,
    };
    ok.then_some(t)
}

/// The XMP packet of frame `n`, or `None` when the roll file says nothing.
pub fn packet(roll: &Roll, n: u32) -> Option<Vec<u8>> {
    let fields = roll.resolved(n);
    if fields.is_empty() {
        return None;
    }
    let text = |k: &str| fields.iter().find(|(key, _)| *key == k).map(|(_, v)| v.display()).filter(|s| !s.is_empty());
    let mut body = String::new();
    let mut simple = |name: &str, value: Option<String>| {
        if let Some(v) = value {
            let _ = writeln!(body, "   <{name}>{}</{name}>", esc(&v));
        }
    };
    simple("tiff:Model", text("camera"));
    simple("aux:Lens", text("lens"));
    simple("exifEX:LensModel", text("lens"));
    simple("exif:FNumber", text("aperture").as_deref().and_then(f_number).map(rational));
    simple("exif:ExposureTime", text("speed").as_deref().and_then(exposure_time));
    simple("photoshop:DateCreated", text("shot").as_deref().and_then(single_date).map(str::to_string));
    simple("Iptc4xmpCore:Location", text("location"));
    simple("plenka:Frame", Some(n.to_string()));
    for (key, name) in [
        ("number", "plenka:Roll"),
        ("film", "plenka:Film"),
        ("format", "plenka:Format"),
        ("ei", "plenka:EI"),
        ("shot", "plenka:Shot"),
        ("developer", "plenka:Developer"),
        ("dilution", "plenka:Dilution"),
        ("time", "plenka:DevelopmentTime"),
        ("temperature", "plenka:Temperature"),
        ("agitation", "plenka:Agitation"),
        ("developed", "plenka:Developed"),
        ("lab", "plenka:Lab"),
    ] {
        simple(name, text(key));
    }
    let mut lists = String::new();
    let mut list = |name: &str, kind: &str, items: Vec<String>, lang: bool| {
        if items.is_empty() {
            return;
        }
        let _ = writeln!(lists, "   <{name}>\n    <rdf:{kind}>");
        for i in items {
            let attr = if lang { " xml:lang=\"x-default\"" } else { "" };
            let _ = writeln!(lists, "     <rdf:li{attr}>{}</rdf:li>", esc(&i));
        }
        let _ = writeln!(lists, "    </rdf:{kind}>\n   </{name}>");
    };
    let title = text("number").map(|r| format!("{r} / {n}"));
    list("dc:title", "Alt", title.into_iter().collect(), true);
    let description: Vec<String> = [text("description"), text("note")].into_iter().flatten().collect();
    list("dc:description", "Alt", (!description.is_empty()).then(|| description.join(" — ")).into_iter().collect(), true);
    list("dc:creator", "Seq", text("author").into_iter().collect(), false);
    list("dc:subject", "Bag", [text("film"), text("format")].into_iter().flatten().collect(), false);
    let iso = text("ei").filter(|e| e.parse::<u32>().is_ok());
    list("exif:ISOSpeedRatings", "Seq", iso.into_iter().collect(), false);
    let filters = match fields.iter().find(|(k, _)| *k == "filters") {
        Some((_, Value::List(l))) => l.clone(),
        _ => Vec::new(),
    };
    list("plenka:Filters", "Bag", filters, false);

    let xml = format!(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>
<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">
 <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">
  <rdf:Description rdf:about=\"\"
    xmlns:dc=\"http://purl.org/dc/elements/1.1/\"
    xmlns:tiff=\"http://ns.adobe.com/tiff/1.0/\"
    xmlns:exif=\"http://ns.adobe.com/exif/1.0/\"
    xmlns:exifEX=\"http://cipa.jp/exif/1.0/\"
    xmlns:aux=\"http://ns.adobe.com/exif/1.0/aux/\"
    xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\"
    xmlns:Iptc4xmpCore=\"http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/\"
    xmlns:plenka=\"{NS}\">
{body}{lists}  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end=\"w\"?>"
    );
    Some(xml.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_become_xmp_values() {
        assert_eq!(f_number("f/2.8").map(rational).as_deref(), Some("28/10"));
        assert_eq!(f_number("F8").map(rational).as_deref(), Some("8/1"));
        assert_eq!(f_number("grand"), None);
        assert_eq!(exposure_time("1/30").as_deref(), Some("1/30"));
        assert_eq!(exposure_time("1/125 s").as_deref(), Some("1/125"));
        assert_eq!(exposure_time("2s").as_deref(), Some("2/1"));
        assert_eq!(exposure_time("pose B"), None);
        // Decimal times are not rounded to tenths of a second.
        assert_eq!(exposure_time("0.004").as_deref(), Some("1/250"));
        assert_eq!(exposure_time("0,25 s").as_deref(), Some("1/4"));
        assert_eq!(exposure_time("2.5").as_deref(), Some("5/2"));
        assert_eq!((exposure_time("0"), exposure_time("inf"), f_number("inf")), (None, None, None));
        assert_eq!(single_date("2026-07-12"), Some("2026-07-12"));
        assert_eq!(single_date("2026-07"), Some("2026-07"));
        assert_eq!(single_date("2026-07-12 / 2026-07-20"), None);
    }

    #[test]
    fn text_is_valid_xml() {
        assert_eq!(esc("a\u{0}\u{1b}[31m <b> & \"c\"\n\té\u{ffff}"), "a[31m &lt;b&gt; &amp; &quot;c&quot;\n\té");
    }

    #[test]
    fn a_frame_s_packet() {
        let roll = Roll::parse(
            "number = \"2026-014\"\ndescription = \"Été & co\"\nauthor = \"M.\"\ncamera = \"Pen F\"\nlenses = [\"38 mm\", \"25 mm\"]\nfilm = \"HP5+\"\nei = 400\ndeveloper = \"Rodinal\"\n\
             [frames.12]\nnote = \"La vache\"\nlens = \"38 mm\"\nfilters = [\"orange\"]\naperture = \"f/2.8\"\nspeed = \"1/30\"\nshot = 2026-07-20\n",
            "r",
        )
        .unwrap();
        let xmp = String::from_utf8(packet(&roll, 12).unwrap()).unwrap();
        for s in [
            "<rdf:li xml:lang=\"x-default\">2026-014 / 12</rdf:li>",
            "<rdf:li xml:lang=\"x-default\">Été &amp; co — La vache</rdf:li>",
            "<tiff:Model>Pen F</tiff:Model>",
            "<exifEX:LensModel>38 mm</exifEX:LensModel>",
            "<exif:FNumber>28/10</exif:FNumber>",
            "<exif:ExposureTime>1/30</exif:ExposureTime>",
            "<photoshop:DateCreated>2026-07-20</photoshop:DateCreated>",
            "<rdf:li>400</rdf:li>",
            "<plenka:Developer>Rodinal</plenka:Developer>",
            "<rdf:li>orange</rdf:li>",
            "<rdf:li>HP5+</rdf:li>",
        ] {
            assert!(xmp.contains(s), "{s} in\n{xmp}");
        }
        // Frame 3 does not know which of the two lenses.
        let xmp3 = String::from_utf8(packet(&roll, 3).unwrap()).unwrap();
        assert!(!xmp3.contains("Lens"));
        assert!(packet(&Roll::default(), 1).is_none());
    }
}
