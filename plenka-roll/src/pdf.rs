// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Minimal PDF writer: pages of JPEG images and Helvetica text, which is
//! what a contact sheet needs. Text uses the standard Helvetica fonts
//! (every PDF reader has them) in WinAnsiEncoding, so French accents
//! print; characters outside it print as `?`.

use std::fmt::Write as _;
use std::io::{self, Write};

/// Points per millimetre.
pub const PT_PER_MM: f64 = 72.0 / 25.4;

/// A JPEG to place on the page.
pub struct Jpeg {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// 1 (gray) or 3 (RGB).
    pub channels: u8,
}

/// One page being drawn, in millimetres from the top-left corner.
pub struct Page {
    pub width_mm: f64,
    pub height_mm: f64,
    content: String,
    images: Vec<Jpeg>,
}

impl Page {
    pub fn new(width_mm: f64, height_mm: f64) -> Page {
        Page { width_mm, height_mm, content: String::new(), images: Vec::new() }
    }

    /// Draw `img` with its top-left corner at (`x`, `y`), `w` x `h` mm.
    pub fn image(&mut self, img: Jpeg, x: f64, y: f64, w: f64, h: f64) {
        let n = self.images.len();
        self.images.push(img);
        let (px, py) = (x * PT_PER_MM, (self.height_mm - y - h) * PT_PER_MM);
        let _ = writeln!(self.content, "q {:.3} 0 0 {:.3} {px:.3} {py:.3} cm /Im{n} Do Q", w * PT_PER_MM, h * PT_PER_MM);
    }

    /// Write `text` with its baseline at `y` mm from the top, starting at
    /// `x`; `gray` 0 is black.
    pub fn text(&mut self, x: f64, y: f64, size: f64, bold: bool, gray: f64, text: &str) {
        let font = if bold { "F2" } else { "F1" };
        let (px, py) = (x * PT_PER_MM, (self.height_mm - y) * PT_PER_MM);
        let _ = writeln!(self.content, "BT {gray:.2} g /{font} {size:.2} Tf 1 0 0 1 {px:.3} {py:.3} Tm ({}) Tj ET", escape(&win_ansi(text)));
    }

    /// A filled rectangle, top-left corner at (`x`, `y`), in mm.
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, gray: f64) {
        let (px, py) = (x * PT_PER_MM, (self.height_mm - y - h) * PT_PER_MM);
        let _ = writeln!(self.content, "q {gray:.2} g {px:.3} {py:.3} {:.3} {:.3} re f Q", w * PT_PER_MM, h * PT_PER_MM);
    }

    /// A thin line from (`x0`, `y0`) to (`x1`, `y1`), in mm.
    pub fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, gray: f64) {
        let p = |x: f64, y: f64| (x * PT_PER_MM, (self.height_mm - y) * PT_PER_MM);
        let ((ax, ay), (bx, by)) = (p(x0, y0), p(x1, y1));
        let _ = writeln!(self.content, "q {gray:.2} G 0.4 w {ax:.3} {ay:.3} m {bx:.3} {by:.3} l S Q");
    }
}

/// Width of `text` in mm at `size` points: Helvetica's metrics (bold is
/// close to 6% wider), accented letters as their base letter.
pub fn text_width(text: &str, size: f64, bold: bool) -> f64 {
    let em: f64 = text.chars().map(|c| glyph_width(c) as f64).sum::<f64>() / 1000.0;
    em * size * if bold { 1.06 } else { 1.0 } / PT_PER_MM
}

fn glyph_width(c: char) -> u16 {
    // Helvetica AFM widths, ASCII 32..=126.
    const ASCII: [u16; 95] = [
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, // ' '..'/'
        556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, // '0'..'?'
        1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, // '@'..'O'
        667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, // 'P'..'_'
        333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, // '`'..'o'
        556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584, // 'p'..'~'
    ];
    let base = match c {
        'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'ö' | 'õ' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ÿ' | 'ý' => 'y',
        'À' | 'Á' | 'Â' | 'Ä' | 'Ã' | 'Å' => 'A',
        'Ç' => 'C',
        'È' | 'É' | 'Ê' | 'Ë' => 'E',
        'Î' | 'Ï' => 'I',
        'Ô' | 'Ö' => 'O',
        'Ù' | 'Û' | 'Ü' => 'U',
        _ => c,
    };
    match base {
        ' '..='~' => ASCII[base as usize - 32],
        '°' => 400,
        '×' => 584,
        '–' => 556,
        '—' | '…' | 'œ' => 1000,
        '·' | '’' | '‘' => 278,
        '“' | '”' => 333,
        'Œ' | 'æ' => 1000,
        _ => 556,
    }
}

/// `text` in WinAnsiEncoding (Windows-1252); unknown characters become `?`.
fn win_ansi(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            '\u{20}'..='\u{7e}' | '\u{a0}'..='\u{ff}' => c as u8,
            '€' => 0x80,
            '…' => 0x85,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '•' => 0x95,
            '–' => 0x96,
            '—' => 0x97,
            'Œ' => 0x8c,
            'œ' => 0x9c,
            _ => b'?',
        })
        .collect()
}

/// Bytes of a PDF literal string, without the parentheses.
fn escape(bytes: &[u8]) -> String {
    let mut s = String::new();
    for &b in bytes {
        match b {
            b'(' | b')' | b'\\' => {
                s.push('\\');
                s.push(b as char);
            }
            0x20..=0x7e => s.push(b as char),
            _ => {
                let _ = write!(s, "\\{b:03o}");
            }
        }
    }
    s
}

/// A PDF text string (document info): UTF-16BE with a byte order mark.
fn info_string(text: &str) -> String {
    let mut s = String::from("<FEFF");
    for u in text.encode_utf16() {
        let _ = write!(s, "{u:04X}");
    }
    s.push('>');
    s
}

/// Write a one-page PDF. `title` goes in the document info.
pub fn write(mut w: impl Write, page: Page, title: &str) -> io::Result<()> {
    let mut objects: Vec<Vec<u8>> = Vec::new();
    let n_images = page.images.len();
    // 1 catalog, 2 pages, 3 page, 4-5 fonts, 6 content, 7 info, 8.. images.
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec());
    let xobjects: String = (0..n_images).map(|i| format!("/Im{i} {} 0 R ", 8 + i)).collect();
    objects.push(
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.3} {:.3}] /Resources << /Font << /F1 4 0 R /F2 5 0 R >> /XObject << {xobjects}>> >> /Contents 6 0 R >>",
            page.width_mm * PT_PER_MM,
            page.height_mm * PT_PER_MM
        )
        .into_bytes(),
    );
    for font in ["Helvetica", "Helvetica-Bold"] {
        objects.push(format!("<< /Type /Font /Subtype /Type1 /BaseFont /{font} /Encoding /WinAnsiEncoding >>").into_bytes());
    }
    let mut content = format!("<< /Length {} >>\nstream\n", page.content.len()).into_bytes();
    content.extend_from_slice(page.content.as_bytes());
    content.extend_from_slice(b"\nendstream");
    objects.push(content);
    objects.push(format!("<< /Title {} /Producer (plenka {}) >>", info_string(title), crate::VERSION).into_bytes());
    for img in page.images {
        let space = if img.channels == 1 { "DeviceGray" } else { "DeviceRGB" };
        let mut o = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /{space} /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            img.width,
            img.height,
            img.data.len()
        )
        .into_bytes();
        o.extend_from_slice(&img.data);
        o.extend_from_slice(b"\nendstream");
        objects.push(o);
    }

    let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R /Info 7 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    w.write_all(&out)?;
    w.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_follow_helvetica() {
        // "Hello" = 722 + 556 + 222 + 222 + 556 = 2278 / 1000 em.
        assert!((text_width("Hello", 10.0, false) - 22.78 / PT_PER_MM).abs() < 1e-9);
        assert_eq!(text_width("é", 10.0, false), text_width("e", 10.0, false));
        assert!(text_width("Hello", 10.0, true) > text_width("Hello", 10.0, false));
    }

    /// Accented letters as wide as their base letter; the typographic
    /// signs French text uses, by their own widths.
    #[test]
    fn accents_and_signs() {
        let w = |s: &str| text_width(s, 10.0, false);
        for (accented, plain) in [("àçìñòùÿ", "acinouy"), ("ÀÇÎÔÙ", "ACIOU")] {
            assert_eq!(w(accented), w(plain), "{accented}");
        }
        let em = w("—");
        assert_eq!((w("…"), w("œ"), w("Œ"), w("æ")), (em, em, em, em));
        assert!(w("°") < w("×") && w("×") > w("–") && w("“”") > w("‘’"));
        assert_eq!(w("✓"), w("–"));
        assert_eq!(win_ansi("‘’“”•–—Œ"), vec![0x91, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x8c]);
    }

    #[test]
    fn text_is_win_ansi_and_escaped() {
        assert_eq!(escape(&win_ansi("Révélateur (1+50) 20 °C")), "R\\351v\\351lateur \\(1+50\\) 20 \\260C");
        assert_eq!(win_ansi("œ…€✓"), vec![0x9c, 0x85, 0x80, b'?']);
        assert_eq!(info_string("é"), "<FEFF00E9>");
    }

    #[test]
    fn writes_a_well_formed_pdf() {
        let mut page = Page::new(210.0, 297.0);
        page.text(10.0, 20.0, 12.0, true, 0.0, "Planche");
        page.line(10.0, 22.0, 200.0, 22.0, 0.5);
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 80).encode(&[128; 4 * 3], 4, 3, jpeg_encoder::ColorType::Luma).unwrap();
        page.image(Jpeg { data: jpeg.clone(), width: 4, height: 3, channels: 1 }, 10.0, 30.0, 40.0, 30.0);
        let mut out = Vec::new();
        write(&mut out, page, "2026-014").unwrap();
        assert!(out.starts_with(b"%PDF-1.4"));
        assert!(out.ends_with(b"%%EOF\n"));
        // The xref offsets point at the objects.
        let tail = String::from_utf8_lossy(&out[out.len() - 64..]).into_owned();
        let xref: usize = tail.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        assert!(out[xref..].starts_with(b"xref"));
        let table = String::from_utf8(out[xref..].to_vec()).unwrap();
        let entries: Vec<usize> = table.lines().skip(3).take(8).map(|l| l[..10].parse().unwrap()).collect();
        for (i, &o) in entries.iter().enumerate() {
            assert!(out[o..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "object {}", i + 1);
        }
        // The JPEG is embedded as is.
        assert!(out.windows(jpeg.len()).any(|w| w == jpeg));
    }
}
