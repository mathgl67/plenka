// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Contact sheet: the positives of a roll on one A4 page, as on the film
//! (one row per strip, frame 1 on the left, not rotated), at real size
//! when they fit, with what `roll.toml` says about the roll and each frame,
//! and how it was scanned. To print and file with the negatives.

use crate::atomic::{self, Durable};
use crate::settings::{AreaMm, ContactPage, ContactTurn};
use crate::imageops::{mirror_plane, rotate_plane};
use crate::pdf::{self, text_width, Jpeg, Page};
use crate::roll::{Field, Group, Lang, Roll, Value};
use anyhow::Result;
use std::path::Path;

/// Resolution of the frames on the sheet at real size.
const TILE_DPI: f64 = 300.0;
/// Page and margins, in mm.
const A4: (f64, f64) = (210.0, 297.0);
const MARGIN: f64 = 10.0;
/// Space between frames of a strip, and below each strip's labels.
const FRAME_GAP: f64 = 0.8;
const ROW_GAP: f64 = 3.0;
/// Text sizes, in points.
const TITLE: f64 = 16.0;
const SUBTITLE: f64 = 11.0;
const INFO: f64 = 8.0;
const LABEL: f64 = 7.0;
const DETAIL: f64 = 6.0;
const FOOTER: f64 = 6.5;
/// Black border drawn around each frame, in mm at real size.
const BORDER: f64 = 0.8;
/// Most trimmed off each side of a frame to reach the picture, in mm.
const MAX_TRIM: f64 = 3.0;
/// Most lines of text under a frame.
const LABEL_LINES: usize = 5;
/// Space kept between the labels of neighbouring frames, in mm.
const LABEL_GAP: f64 = 1.5;

/// One frame for the sheet.
pub struct Tile {
    pub number: u32,
    width: usize,
    height: usize,
    channels: usize,
    /// 8-bit sRGB, interleaved.
    data: Vec<u8>,
    /// Size on the film, in mm (after turning: width along the strip).
    width_mm: f64,
    height_mm: f64,
    /// Where the scan lies in the holder (from the raw TIFF).
    pub place_mm: Option<AreaMm>,
    /// Mirrored: the film was scanned emulsion side up.
    mirrored: bool,
    /// When and on what it was scanned, and at what resolution.
    pub scanned: Option<String>,
    pub scanner: Option<String>,
    pub dpi: u32,
}

/// Average `plane` (`w` x `h`) down by `k` (>= 1).
fn downsample(plane: &[f32], w: usize, h: usize, k: f64) -> (usize, usize, Vec<f32>) {
    let (ow, oh) = (((w as f64 / k).round() as usize).max(1), ((h as f64 / k).round() as usize).max(1));
    let span = |o: usize, n: usize, on: usize| (o * n / on, ((o + 1) * n / on).max(o * n / on + 1));
    let mut out = Vec::with_capacity(ow * oh);
    for oy in 0..oh {
        let (y0, y1) = span(oy, h, oh);
        for ox in 0..ow {
            let (x0, x1) = span(ox, w, ow);
            let sum: f32 = (y0..y1).map(|y| plane[y * w + x0..y * w + x1].iter().sum::<f32>()).sum();
            out.push(sum / ((y1 - y0) * (x1 - x0)) as f32);
        }
    }
    (ow, oh, out)
}

/// A frame for the sheet from its rendered planes (sRGB-encoded, 0..1, as
/// scanned: `w` x `h` at `dpi`): reduced to [`TILE_DPI`], mirrored when
/// the film was scanned emulsion side up, and turned so that the strip,
/// which runs top to bottom in the holder, runs left to right. `trim`
/// cuts what surrounds the picture, for a frame the converter did not
/// crop: a cropped one is all picture, and its dark or bright flat sides
/// (a shadow, a sky) belong to it.
pub fn tile(planes: &[Vec<f32>], w: usize, h: usize, dpi: u32, mirror: bool, number: u32, trim: bool) -> Tile {
    let k = (dpi as f64 / TILE_DPI).max(1.0);
    let mut out = Vec::with_capacity(planes.len());
    let (mut tw, mut th) = (w, h);
    for p in planes {
        let (sw, sh, small) = downsample(p, w, h, k);
        let (rw, rh, turned) = rotate_plane(sw, sh, mirror_plane(sw, small, mirror), 270);
        (tw, th) = (rw, rh);
        out.push(turned);
    }
    let data = (0..tw * th).flat_map(|i| out.iter().map(move |p| (p[i].clamp(0.0, 1.0) * 255.0).round() as u8)).collect();
    let mm = |px: usize| px as f64 * 25.4 / dpi.max(1) as f64;
    let mut t = Tile {
        number,
        width: tw,
        height: th,
        channels: planes.len(),
        data,
        width_mm: mm(h),
        height_mm: mm(w),
        place_mm: None,
        mirrored: mirror,
        scanned: None,
        scanner: None,
        dpi,
    };
    if trim {
        t.crop_to_picture();
    }
    t
}

impl Tile {
    /// Width and height on the sheet at real size, with the border.
    fn outer(&self) -> (f64, f64) {
        (self.width_mm + 2.0 * BORDER, self.height_mm + 2.0 * BORDER)
    }

    /// Trim what surrounds the picture: the scan margin shows the film
    /// between frames and the holder's window, flat black or white in the
    /// positive, on some sides only. A side loses its rows or columns while
    /// they are flat and near black or white, at most [`MAX_TRIM`].
    fn crop_to_picture(&mut self) {
        let (w, h, ch) = (self.width, self.height, self.channels);
        if w < 10 || h < 10 {
            return;
        }
        let px_per_mm = w as f64 / self.width_mm;
        let max = (MAX_TRIM * px_per_mm).round() as usize;
        let lum = |x: usize, y: usize| -> f64 { (0..ch).map(|c| self.data[(y * w + x) * ch + c] as f64).sum::<f64>() / ch as f64 };
        // Mean and spread of a line, over the middle 60% of its length.
        let flat = |values: Vec<f64>| -> bool {
            let n = values.len() as f64;
            let mean = values.iter().sum::<f64>() / n;
            let sd = (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt();
            (mean < 30.0 || mean > 225.0) && sd < 10.0
        };
        let col = |x: usize| flat((h / 5..h * 4 / 5).map(|y| lum(x, y)).collect());
        let row = |y: usize| flat((w / 5..w * 4 / 5).map(|x| lum(x, y)).collect());
        // Trimmed lines from one side, plus about 0.2 mm for the soft edge
        // (its color fringe).
        let soft = (0.2 * px_per_mm).ceil() as usize;
        let trim = |is_border: &dyn Fn(usize) -> bool, n: usize, from_end: bool| -> usize {
            let k = (0..max.min(n / 4)).take_while(|&i| is_border(if from_end { n - 1 - i } else { i })).count();
            if k > 0 { (k + soft).min(max) } else { 0 }
        };
        let (left, right) = (trim(&col, w, false), trim(&col, w, true));
        let (top, bottom) = (trim(&row, h, false), trim(&row, h, true));
        if left + right + top + bottom == 0 {
            return;
        }
        let (nw, nh) = (w - left - right, h - top - bottom);
        let mut data = Vec::with_capacity(nw * nh * ch);
        for y in top..top + nh {
            data.extend_from_slice(&self.data[(y * w + left) * ch..(y * w + left + nw) * ch]);
        }
        self.data = data;
        self.width_mm *= nw as f64 / w as f64;
        self.height_mm *= nh as f64 / h as f64;
        (self.width, self.height) = (nw, nh);
    }

    /// How much brighter the top of the frame is than its bottom, -1..1,
    /// away from the borders (film rebate, holder).
    fn top_light(&self) -> f64 {
        let (w, h, ch) = (self.width, self.height, self.channels);
        let (x0, x1) = (w / 10, w - w / 10);
        let mean = |rows: std::ops::Range<usize>| -> f64 {
            let n = (rows.len() * (x1 - x0) * ch).max(1);
            let sum: u64 = rows.flat_map(|y| (y * w + x0) * ch..(y * w + x1) * ch).map(|i| self.data[i] as u64).sum();
            sum as f64 / n as f64
        };
        let (top, bottom) = (mean(h / 10..h * 4 / 10), mean(h * 6 / 10..h - h / 10));
        (top - bottom) / (top + bottom).max(1.0)
    }

    /// Undo [`tile`]'s quarter turn, for a strip that lay across the holder:
    /// its frames run left to right as scanned. Mirrored, they would run right
    /// to left: turned half more, the first is on the left again.
    fn lay_across(&mut self) {
        let (w, h, ch) = (self.width, self.height, self.channels);
        // A quarter clockwise.
        self.data = (0..w).flat_map(|y| (0..h).map(move |x| (y, h - 1 - x))).flat_map(|(x, y)| &self.data[(y * w + x) * ch..][..ch]).copied().collect();
        (self.width, self.height) = (h, w);
        (self.width_mm, self.height_mm) = (self.height_mm, self.width_mm);
        if self.mirrored {
            self.turn();
        }
    }

    /// Turn the frame upside down.
    fn turn(&mut self) {
        let ch = self.channels;
        let mut px: Vec<&[u8]> = self.data.chunks(ch).collect();
        px.reverse();
        self.data = px.concat();
    }
}

/// Whether to turn the strips upside down: asked, or, with `auto`, when
/// more frames are clearly brighter at the bottom than at the top. Returns
/// the decision and how many frames voted each way.
fn upside_down(tiles: &[Tile], turn: ContactTurn) -> (bool, usize, usize) {
    let light: Vec<f64> = tiles.iter().map(Tile::top_light).collect();
    let up = light.iter().filter(|&&d| d > 0.03).count();
    let down = light.iter().filter(|&&d| d < -0.03).count();
    let flip = match turn {
        ContactTurn::Auto => down > up,
        ContactTurn::None => false,
        ContactTurn::Half => true,
    };
    (flip, up, down)
}

/// Frames per strip when the scans do not say where they were: from the
/// frame length along the strip, what film sleeves hold.
fn guess_per_row(length_mm: f64) -> usize {
    match length_mm {
        l if l <= 24.0 => 12, // half frame
        l if l <= 42.0 => 6,  // 24 x 36
        l if l <= 50.0 => 4,  // 6 x 4.5
        l if l <= 95.0 => 3,  // 6 x 6 to 6 x 9
        l if l <= 140.0 => 2, // 4 x 5
        _ => 1,
    }
}

/// Frames of one strip of film, by their index.
#[derive(Debug, Clone, PartialEq)]
pub struct Strip {
    pub frames: Vec<usize>,
    /// Numbered up the holder (from its right, where the strips lie across
    /// it): the film loaded the other way round.
    pub upwards: bool,
}

/// The widest space between two frames that follow each other, mm.
const NEXT_MM: f64 = 8.0;

/// A frame of the roll: its number, and its place in the holder.
pub type Placed = (u32, AreaMm);

/// Whether the strips lie across the holder (Expression 1680) rather than
/// down it, by the frames next to each other whose numbers follow (not those
/// of a few frames chosen, the first of each strip). Down it when nothing says
/// otherwise. Frames much taller than wide are each alone
/// on a strip down the holder (6x12, 6x17), not beside each other on one.
pub fn across(places: &[Placed]) -> bool {
    let next = |from: f64, to: f64, size: f64| {
        let step = (to - from).abs();
        step > size / 2.0 && step < size + NEXT_MM
    };
    let same = |a: f64, b: f64| (a - b).abs() < 3.0;
    let count = |f: &dyn Fn(&AreaMm, &AreaMm) -> bool| places.windows(2).filter(|w| w[0].0.abs_diff(w[1].0) == 1 && f(&w[0].1, &w[1].1)).count();
    let beside = count(&|a, b| same(a.1, b.1) && next(a.0, b.0, a.2.min(b.2)) && a.2 > 0.7 * a.3);
    beside > count(&|a, b| same(a.0, b.0) && next(a.1, b.1, a.3.min(b.3)))
}

/// The strips of the frames at `places` (mm in the holder, in the roll's
/// order), which lie [`across`] it or down it. Frames of one strip share their
/// left edge and follow each other downwards, or upwards on a roll numbered
/// backwards; a jump back or sideways starts a new strip (also across scanning
/// batches, in the same slot). Two frames alone may read either way: as few
/// strips as can be, then all in one direction if they can.
pub fn strips_at(places: &[Placed]) -> Vec<Strip> {
    let across = across(places);
    // Where a frame is: its strip, and how far along it.
    let at = |i: usize| {
        let (x, y, ..) = places[i].1;
        if across { (y, x) } else { (x, y) }
    };
    let follows = |i: usize, up: bool| {
        let ((x0, y0), (x, y)) = (at(i - 1), at(i));
        (x - x0).abs() < 3.0 && if up { y < y0 } else { y > y0 }
    };
    // The fewest strips, then the fewest steps in the direction `rare`.
    let split = |rare: bool| {
        // Up to each frame: strips, rare steps, where its last strip begins,
        // which way it goes.
        let mut best = vec![(0usize, 0usize, 0usize, false)];
        for end in 1..=places.len() {
            let (n, r, ..) = best[end - 1];
            let mut found = (n + 1, r, end - 1, false);
            for up in [false, true] {
                let mut begin = end - 1;
                while begin > 0 && follows(begin, up) {
                    begin -= 1;
                    let (n, r, ..) = best[begin];
                    let steps = if up == rare { end - 1 - begin } else { 0 };
                    if (n + 1, r + steps) < (found.0, found.1) {
                        found = (n + 1, r + steps, begin, up);
                    }
                }
            }
            best.push(found);
        }
        best
    };
    let (down, up) = (split(true), split(false));
    let best = if up[places.len()].1 < down[places.len()].1 { up } else { down };
    let mut strips = Vec::new();
    let mut end = places.len();
    while end > 0 {
        let (_, _, begin, upwards) = best[end];
        strips.push(Strip { frames: (begin..end).collect(), upwards });
        end = begin;
    }
    strips.reverse();
    strips
}

/// Where the frames were in the holder, when all the scans say it.
fn places(tiles: &[Tile]) -> Option<Vec<Placed>> {
    tiles.iter().map(|t| Some((t.number, t.place_mm?))).collect()
}

/// The rows of the sheet: indices of the tiles, as the film lies in the
/// holder ([`strips_at`]). Without positions, `per_row` frames per row.
fn strips(tiles: &[Tile], per_row: Option<usize>) -> Vec<Vec<usize>> {
    let positions = places(tiles);
    match (per_row, positions) {
        (None, Some(p)) => {
            let row = |mut s: Strip| {
                if s.upwards {
                    s.frames.reverse();
                }
                s.frames
            };
            strips_at(&p).into_iter().map(row).collect()
        }
        (n, _) => {
            let n = n.unwrap_or_else(|| {
                let mut l: Vec<f64> = tiles.iter().map(|t| t.width_mm).collect();
                l.sort_by(|a, b| a.total_cmp(b));
                guess_per_row(l.get(l.len() / 2).copied().unwrap_or(36.0))
            });
            (0..tiles.len()).collect::<Vec<_>>().chunks(n.max(1)).map(<[usize]>::to_vec).collect()
        }
    }
}

/// A line of text: pieces placed at an offset (mm), bold or not.
type Line = Vec<(f64, bool, String)>;

/// Flow `runs` (bold, text) into lines `width` mm wide at `size` points,
/// breaking between words.
fn wrap(runs: &[(bool, String)], size: f64, width: f64) -> Vec<Line> {
    let mut lines: Vec<Line> = vec![Vec::new()];
    let mut x = 0.0;
    for (bold, text) in runs {
        for word in text.split_inclusive(' ') {
            let line = lines.last_mut().unwrap();
            let shown = word.trim_end();
            if !line.is_empty() && x + text_width(shown, size, *bold) > width {
                lines.push(Vec::new());
                x = 0.0;
            }
            let line = lines.last_mut().unwrap();
            if line.is_empty() && shown.is_empty() {
                continue; // no spaces at the start of a line
            }
            line.push((x, *bold, word.to_string()));
            x += text_width(word, size, *bold);
        }
    }
    lines.retain(|l| !l.is_empty());
    lines
}

/// Line height for `size` points, in mm.
fn leading(size: f64) -> f64 {
    size * 1.25 / pdf::PT_PER_MM
}

/// Labels of the footer, in English and French.
fn word(lang: Lang, en: &'static str, fr: &'static str) -> &'static str {
    if lang == Lang::Fr { fr } else { en }
}

/// How a frame's own field reads under it.
fn frame_detail(lang: Lang, field: &Field, v: &Value) -> String {
    match (field.key, v) {
        ("filters", Value::List(l)) if l.is_empty() => word(lang, "no filter", "sans filtre").to_string(),
        ("filters", _) => format!("{} {}", field.label(lang, v.len()).to_lowercase(), v.display()),
        ("ei", _) => format!("{} {}", field.label(lang, 1), v.display()),
        _ => v.display(),
    }
}

/// Text blocks of the sheet, measured for a page `width` mm wide.
struct Blocks {
    header: Vec<(f64, Vec<Line>)>,
    footer: Vec<(f64, Vec<Line>)>,
}

fn block_height(blocks: &[(f64, Vec<Line>)]) -> f64 {
    blocks.iter().map(|(size, lines)| lines.len() as f64 * leading(*size)).sum()
}

fn blocks(roll: &Roll, tiles: &[Tile], command: &str, scale: f64, width: f64) -> Blocks {
    let lang = roll.lang;
    let mut header = Vec::new();
    if let Some(n) = roll.get("number") {
        header.push((TITLE, wrap(&[(true, n.display())], TITLE, width)));
    }
    if let Some(d) = roll.get("description") {
        header.push((SUBTITLE, wrap(&[(false, d.display())], SUBTITLE, width)));
    }
    for group in [Group::Place, Group::Shooting, Group::Development, Group::Notes] {
        let mut runs = Vec::new();
        for (field, v) in roll.fields.iter().filter(|(f, _)| f.group == group) {
            if !runs.is_empty() {
                runs.push((false, "    ".to_string()));
            }
            runs.push((true, format!("{} ", field.label(lang, v.len()))));
            runs.push((false, v.display()));
        }
        if !runs.is_empty() {
            header.push((INFO, wrap(&runs, INFO, width)));
        }
    }

    // How it was scanned: every distinct value.
    let distinct = |v: Vec<String>| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in v {
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out
    };
    let mut days = distinct(tiles.iter().filter_map(|t| t.scanned.as_ref().map(|d| d.get(..10).unwrap_or(d).replace(':', "-"))).collect());
    days.sort();
    let mut facts: Vec<String> = Vec::new();
    match &days[..] {
        [] => {}
        [d] => facts.push(format!("{} {d}", word(lang, "Scanned", "Numérisé le"))),
        [a, .., b] => facts.push(format!("{} {a} – {b}", word(lang, "Scanned", "Numérisé du"))),
    }
    facts.extend(distinct(tiles.iter().filter_map(|t| t.scanner.as_deref().map(crate::tiff::with_maker)).collect()));
    facts.extend(distinct(tiles.iter().map(|t| format!("{} dpi", t.dpi)).collect()));
    let scale = if scale >= 0.999 { "1:1".to_string() } else { format!("{:.2}", scale).replace('.', if lang == Lang::Fr { "," } else { "." }) };
    facts.push(format!("{} {scale}", word(lang, "scale", "échelle")));
    facts.push(format!("plenka {}", crate::VERSION));
    let footer = vec![
        (FOOTER, wrap(&[(false, facts.join("  ·  "))], FOOTER, width)),
        (FOOTER, wrap(&[(false, command.to_string())], FOOTER, width)),
    ];
    Blocks { header, footer }
}

/// The text under one frame `width` mm wide: its number and note, then
/// what it sets itself, at most [`LABEL_LINES`] lines.
fn frame_label(roll: &Roll, t: &Tile, width: f64) -> Vec<(f64, Line)> {
    let width = (width - LABEL_GAP).max(5.0);
    let own = roll.frame(t.number);
    let note = own.iter().find(|(f, _)| f.key == "note").map(|(_, v)| v.display());
    let mut first = vec![(true, t.number.to_string())];
    if let Some(n) = note {
        first.push((false, format!("  {n}")));
    }
    let details: Vec<String> = own.iter().filter(|(f, _)| f.key != "note").map(|(f, v)| frame_detail(roll.lang, f, v)).collect();
    let mut lines: Vec<(f64, Line)> = wrap(&first, LABEL, width).into_iter().map(|l| (LABEL, l)).collect();
    if !details.is_empty() {
        lines.extend(wrap(&[(false, details.join(" · "))], DETAIL, width).into_iter().map(|l| (DETAIL, l)));
    }
    if lines.len() > LABEL_LINES {
        lines.truncate(LABEL_LINES);
        if let Some(last) = lines.last_mut().and_then(|(_, l)| l.last_mut()) {
            last.2 = format!("{}…", last.2.trim_end());
        }
    }
    lines
}

fn label_height(lines: &[(f64, Line)]) -> f64 {
    lines.iter().map(|(size, _)| leading(*size)).sum()
}

/// A layout of the sheet on a page `page` (width, height) mm.
struct Layout {
    page: (f64, f64),
    scale: f64,
    blocks: Blocks,
}

/// The largest scale (at most 1) at which the sheet fits `page`.
fn fit(roll: &Roll, tiles: &[Tile], rows: &[Vec<usize>], command: &str, page: (f64, f64)) -> Layout {
    let (w, h) = (page.0 - 2.0 * MARGIN, page.1 - 2.0 * MARGIN);
    let row_width = |r: &Vec<usize>| r.iter().map(|&i| tiles[i].outer().0).sum::<f64>();
    let gaps = |r: &Vec<usize>| FRAME_GAP * (r.len().saturating_sub(1)) as f64;
    let by_width = rows.iter().map(|r| (w - gaps(r)) / row_width(r)).fold(1.0, f64::min);
    let image_height: f64 = rows.iter().map(|r| r.iter().map(|&i| tiles[i].outer().1).fold(0.0, f64::max)).sum();
    let height_at = |s: f64| -> (f64, f64) {
        let text = block_height(&blocks(roll, tiles, command, s, w).header) + block_height(&blocks(roll, tiles, command, s, w).footer) + 2.0 * ROW_GAP;
        let labels: f64 = rows
            .iter()
            .map(|r| r.iter().map(|&i| label_height(&frame_label(roll, &tiles[i], tiles[i].outer().0 * s))).fold(0.0, f64::max) + ROW_GAP)
            .sum();
        (text + labels, image_height * s)
    };
    let mut s = by_width.min(1.0);
    for _ in 0..50 {
        let (fixed, images) = height_at(s);
        if fixed + images <= h {
            break;
        }
        // Smaller frames give narrower, so taller, labels: approach from above.
        s = ((h - fixed) / image_height).min(s * 0.98).max(0.05);
    }
    Layout { page, scale: s, blocks: blocks(roll, tiles, command, s, w) }
}

/// The sheet on A4 turned as `page` says; auto: landscape when the frames
/// are drawn larger there.
fn layout(roll: &Roll, tiles: &[Tile], rows: &[Vec<usize>], command: &str, page: ContactPage) -> Layout {
    let landscape = || fit(roll, tiles, rows, command, (A4.1, A4.0));
    match page {
        ContactPage::Portrait => fit(roll, tiles, rows, command, A4),
        ContactPage::Landscape => landscape(),
        ContactPage::Auto => {
            let (portrait, landscape) = (fit(roll, tiles, rows, command, A4), landscape());
            if landscape.scale > portrait.scale * 1.01 { landscape } else { portrait }
        }
    }
}

fn draw_lines(page: &mut Page, x: f64, y: &mut f64, size: f64, gray: f64, lines: &[Line]) {
    for line in lines {
        *y += leading(size);
        for (dx, bold, text) in line {
            page.text(x + dx, *y - 0.25 * leading(size), size, *bold, gray, text.trim_end());
        }
    }
}

fn jpeg(t: &Tile) -> Result<Jpeg> {
    let mut data = Vec::new();
    let color = if t.channels == 1 { jpeg_encoder::ColorType::Luma } else { jpeg_encoder::ColorType::Rgb };
    jpeg_encoder::Encoder::new(&mut data, 88).encode(&t.data, t.width as u16, t.height as u16, color).map_err(|e| anyhow::anyhow!("JPEG: {e}"))?;
    Ok(Jpeg { data, width: t.width as u32, height: t.height as u32, channels: t.channels as u8 })
}

/// How the sheet is laid out: frames per strip (else from the scans), the
/// strips' turn, the page's orientation.
#[derive(Clone, Copy, Debug)]
pub struct Sheet {
    pub per_row: Option<usize>,
    pub turn: ContactTurn,
    pub page: ContactPage,
}

/// Write the contact sheet of `tiles` (in roll order) to `path` as a PDF,
/// laid out as `sheet` says (the turn: see [`upside_down`]); `command`:
/// printed at the bottom.
pub fn write(path: &Path, mut tiles: Vec<Tile>, roll: &Roll, sheet: Sheet, command: &str, r: &dyn crate::progress::Report) -> Result<()> {
    let Sheet { per_row, turn, page } = sheet;
    let mut rows = strips(&tiles, per_row);
    if places(&tiles).is_some_and(|p| across(&p)) {
        tiles.iter_mut().for_each(Tile::lay_across);
    }
    let (flip, up, down) = upside_down(&tiles, turn);
    if flip {
        // The strip turned over in the sleeve: each frame upside down, frame 1 on the right.
        tiles.iter_mut().for_each(Tile::turn);
        rows.iter_mut().for_each(|r| r.reverse());
    }
    if turn == ContactTurn::Auto {
        let how = if flip { "turned upside down" } else { "as scanned" };
        r.line(format!("Contact sheet: strips {how} ({up} frames brighter at the top, {down} at the bottom; --contact-turn to choose)"));
    }
    let tiles = &tiles[..];
    let layout = layout(roll, tiles, &rows, command, page);
    let s = layout.scale;
    let mut page = Page::new(layout.page.0, layout.page.1);
    let width = layout.page.0 - 2.0 * MARGIN;

    let mut y = MARGIN;
    for (size, lines) in &layout.blocks.header {
        draw_lines(&mut page, MARGIN, &mut y, *size, 0.0, lines);
    }
    if !layout.blocks.header.is_empty() {
        y += ROW_GAP / 2.0;
        page.line(MARGIN, y, MARGIN + width, y, 0.6);
        y += ROW_GAP / 2.0;
    }
    for row in &rows {
        let mut x = MARGIN;
        let mut bottom: f64 = y;
        for &i in row {
            let t = &tiles[i];
            // The picture in an even black border, like the film around it.
            let ((tw, th), b) = ((t.outer().0 * s, t.outer().1 * s), BORDER * s);
            page.rect(x, y, tw, th, 0.0);
            page.image(jpeg(t)?, x + b, y + b, tw - 2.0 * b, th - 2.0 * b);
            let mut ly = y + th;
            for (size, line) in frame_label(roll, t, tw) {
                draw_lines(&mut page, x, &mut ly, size, 0.0, &[line]);
            }
            bottom = bottom.max(ly);
            x += tw + FRAME_GAP;
        }
        y = bottom + ROW_GAP;
    }
    // Footer at the bottom of the page.
    let mut fy = layout.page.1 - MARGIN - block_height(&layout.blocks.footer);
    page.line(MARGIN, fy - ROW_GAP / 2.0, MARGIN + width, fy - ROW_GAP / 2.0, 0.6);
    for (size, lines) in &layout.blocks.footer {
        draw_lines(&mut page, MARGIN, &mut fy, *size, 0.35, lines);
    }

    let title = [roll.get("number"), roll.get("description")].iter().flatten().map(|v| v.display()).collect::<Vec<_>>().join(" — ");
    atomic::write_with(path, Durable::Later, |file| Ok(pdf::write(file, page, &title)?))?;
    let orientation = if layout.page.0 > layout.page.1 { "landscape" } else { "portrait" };
    let strips = if rows.len() == 1 { "1 strip".to_string() } else { format!("{} strips", rows.len()) };
    r.line(format!("Contact sheet: {} frames in {strips}, A4 {orientation}, scale {s:.2} -> {}", tiles.len(), path.display()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 24x36 frame's place down the holder, its left and top given.
    fn place((x, y): (f64, f64)) -> AreaMm {
        (x, y, 26.0, 36.0)
    }

    fn tile_at(number: u32, len_mm: f64, pos: Option<(f64, f64)>) -> Tile {
        Tile {
            number,
            width: 10,
            height: 7,
            channels: 1,
            data: vec![128; 70],
            width_mm: len_mm,
            height_mm: len_mm * 0.7,
            place_mm: pos.map(place),
            mirrored: false,
            scanned: Some("2026:12:13 15:15:00".into()),
            scanner: Some("Perfection V850".into()),
            dpi: 3200,
        }
    }

    #[test]
    fn tiles_are_reduced_mirrored_and_turned() {
        // 4 x 2 px at 600 dpi: a gradient left to right, one bright pixel top-left.
        let mut p = vec![0.0f32, 0.0, 0.5, 0.5, 0.0, 0.0, 0.5, 0.5];
        p[0] = 1.0;
        let t = tile(&[p.clone()], 4, 2, 600, false, 3, true);
        // Halved (left 0.25, right 0.5), then turned a quarter
        // counter-clockwise: 1 x 2, the right side on top.
        assert_eq!((t.width, t.height, t.number), (1, 2, 3));
        assert_eq!(t.data, vec![128, 64]);
        let t = tile(&[p.clone()], 4, 2, 300, false, 1, true);
        assert_eq!((t.width, t.height), (2, 4));
        // The top-left pixel ends at the bottom-left; mirrored, at the top-left.
        assert_eq!(t.data[6], 255);
        assert_eq!(tile(&[p], 4, 2, 300, true, 1, true).data[0], 255);
        // Size on the film: along the strip is the scan's height.
        assert!((t.width_mm - 2.0 * 25.4 / 300.0).abs() < 1e-9 && (t.height_mm - 4.0 * 25.4 / 300.0).abs() < 1e-9);
    }

    #[test]
    fn strips_turn_when_most_frames_are_lit_from_below() {
        // 10 x 10 frames, bright in the top or bottom half.
        let lit = |top: bool| -> Tile {
            let mut t = tile_at(1, 38.0, None);
            (t.width, t.height) = (10, 10);
            t.data = (0..100).map(|i| if (i / 10 < 5) == top { 220 } else { 40 }).collect();
            t
        };
        let tiles = vec![lit(false), lit(false), lit(true)];
        assert_eq!(upside_down(&tiles, ContactTurn::Auto), (true, 1, 2));
        assert!(!upside_down(&tiles, ContactTurn::None).0);
        assert!(!upside_down(&[lit(true)], ContactTurn::Auto).0);
        assert!(upside_down(&[lit(true)], ContactTurn::Half).0);
        let mut t = lit(false);
        t.turn();
        assert!(t.top_light() > 0.5);
    }

    #[test]
    fn frames_are_cropped_to_the_picture() {
        // 300 dpi, 40 x 30 px: picture with texture, black film on the left
        // (5 px) and white holder at the bottom (4 px); a dark but textured
        // area of the picture on the right stays.
        let (w, h) = (40, 30);
        let plane: Vec<f32> = (0..w * h)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let texture = ((x * 7 + y * 13) % 11) as f32 / 11.0;
                if x < 5 { 0.02 } else if y >= h - 4 { 0.99 } else if x >= 34 { 0.05 + 0.2 * texture } else { 0.3 + 0.4 * texture }
            })
            .collect();
        // Back to the scan's layout: tile() turns it a quarter counter-clockwise.
        let (sw, sh, scan) = rotate_plane(w, h, plane, 90);
        let t = tile(std::slice::from_ref(&scan), sw, sh, 300, false, 1, true);
        // 5 px off the left, 4 off the bottom, each plus 3 for the soft
        // edge (0.2 mm); nothing elsewhere.
        assert_eq!((t.width, t.height), (w - 8, h - 7));
        assert!((t.width_mm - (w - 8) as f64 * 25.4 / 300.0).abs() < 1e-9);
        // A frame the converter cropped is all picture: a flat dark side
        // (a shadow) stays.
        let t = tile(&[scan], sw, sh, 300, false, 1, false);
        assert_eq!((t.width, t.height), (w, h));
    }

    #[test]
    fn strips_follow_the_holder() {
        // Two strips of 3, then a second batch in the same slot.
        let at = [(2.0, 16.5), (2.0, 54.1), (2.0, 91.9), (62.0, 16.3), (62.0, 54.1), (62.0, 91.9), (2.0, 16.5), (2.0, 54.0)];
        let tiles: Vec<Tile> = at.iter().enumerate().map(|(i, &p)| tile_at(i as u32 + 1, 38.0, Some(p))).collect();
        assert_eq!(strips(&tiles, None), vec![vec![0, 1, 2], vec![3, 4, 5], vec![6, 7]]);
        // Without positions: what a sleeve holds, or as asked.
        let tiles: Vec<Tile> = (0..14).map(|i| tile_at(i + 1, 38.0, None)).collect();
        assert_eq!(strips(&tiles, None).iter().map(Vec::len).collect::<Vec<_>>(), [6, 6, 2]);
        assert_eq!(strips(&tiles, Some(5)).iter().map(Vec::len).collect::<Vec<_>>(), [5, 5, 4]);
        let half: Vec<Tile> = (0..12).map(|i| tile_at(i + 1, 19.5, None)).collect();
        assert_eq!(strips(&half, None).len(), 1);
    }

    /// A roll numbered backwards: strips read up the holder, each row as the
    /// film lies; batches in the same slot stay apart.
    #[test]
    fn strips_numbered_backwards() {
        let of = |ys: &[f64]| strips_at(&(1..).zip(ys).map(|(n, &y)| (n, place((2.0, y)))).collect::<Vec<_>>()).into_iter().map(|s| (s.frames.len(), s.upwards)).collect::<Vec<_>>();
        // 3 + 3 + 3 + 1 frames of 6x7 in one slot, each strip reversed.
        assert_eq!(of(&[165.0, 91.0, 16.0, 165.0, 91.0, 16.0, 165.0, 91.0, 16.0, 16.0]), [(3, true), (3, true), (3, true), (1, false)]);
        // The whole roll reversed: the lone frame first.
        assert_eq!(of(&[90.0, 165.0, 91.0, 16.0]), [(1, false), (3, true)]);
        // A lone frame above or below the strip beside it.
        assert_eq!(of(&[90.0, 16.0, 91.0, 165.0]), [(1, false), (3, false)]);
        assert_eq!(of(&[16.0, 91.0, 165.0, 90.0]), [(3, false), (1, false)]);
        assert_eq!(of(&[5.0, 5.0]), [(1, false), (1, false)]);
        assert!(of(&[]).is_empty());
        let tiles: Vec<Tile> = [91.9, 54.1, 16.5].iter().enumerate().map(|(i, &y)| tile_at(i as u32 + 1, 38.0, Some((2.0, y)))).collect();
        assert_eq!(strips(&tiles, None), [[2, 1, 0]]);
    }

    /// The Expression 1680's holder: strips of two 6x9 frames across it.
    #[test]
    fn strips_across_the_holder() {
        let of = |at: &[(f64, f64)], (w, h): (f64, f64)| {
            let p: Vec<Placed> = (1..).zip(at).map(|(n, &(x, y))| (n, (x, y, w, h))).collect();
            (across(&p), strips_at(&p).into_iter().map(|s| (s.frames.len(), s.upwards)).collect::<Vec<_>>())
        };
        let size = (86.0, 58.0);
        assert_eq!(of(&[(20.0, 15.0), (107.0, 15.2), (20.0, 100.0), (107.0, 100.0), (20.0, 185.0)], size), (true, vec![(2, false), (2, false), (1, false)]));
        // Numbered backwards within each strip.
        assert_eq!(of(&[(107.0, 15.0), (20.0, 15.0), (107.0, 100.0), (20.0, 100.0)], size), (true, vec![(2, true), (2, true)]));
        // One frame on each strip down the holder.
        assert_eq!(of(&[(2.0, 16.0), (62.0, 16.0), (122.0, 16.0)], (59.0, 170.0)), (false, vec![(1, false); 3]));
        assert_eq!(of(&[(2.0, 16.0), (120.0, 16.0)], (97.0, 122.0)), (false, vec![(1, false); 2]));
        // The first frame of two 6x6 strips down the holder, chosen alone.
        let first = |n| [(1, (2.0, 16.0, 58.0, 58.0)), (n, (65.0, 16.0, 58.0, 58.0))];
        assert!(!across(&first(4)) && across(&first(2)));
    }

    /// The sheet of such a roll: one row per strip, each frame as scanned.
    #[test]
    fn a_sheet_of_strips_across() {
        let d = crate::testutil::tmp_dir("contact-across");
        let r = crate::progress::tests::Recorder::default();
        let tiles = (1..).zip([(20.0, 15.0), (107.0, 15.0), (20.0, 100.0), (107.0, 100.0)]).map(|(n, (x, y))| {
            // 85 x 57 mm.
            let mut t = tile(&[vec![0.5; 100 * 67]], 100, 67, 30, false, n, false);
            t.place_mm = Some((x, y, 85.0, 57.0));
            t
        });
        let sheet = Sheet { per_row: None, turn: ContactTurn::None, page: ContactPage::Landscape };
        write(&d.join("sheet.pdf"), tiles.collect(), &Roll::default(), sheet, "plenka", &r).unwrap();
        let lines = r.lines.take();
        assert!(lines.iter().any(|l| l.contains("4 frames in 2 strips")), "{lines:?}");
        // Drawn wider than tall.
        let pdf = std::fs::read(d.join("sheet.pdf")).unwrap();
        assert!(String::from_utf8_lossy(&pdf).contains("/Width 100"));
    }

    #[test]
    fn frames_of_a_strip_across_are_drawn_as_scanned() {
        // 4 x 2 px, each its own level; mirrored, turned half after it.
        let p: Vec<f32> = (0..8).map(|i| i as f32 / 10.0).collect();
        for mirror in [false, true] {
            let mut t = tile(std::slice::from_ref(&p), 4, 2, 300, mirror, 1, false);
            t.lay_across();
            assert_eq!((t.width, t.height), (4, 2));
            assert!(t.width_mm > t.height_mm);
            let level = |i: usize| (p[i] * 255.0).round() as u8;
            let expected: Vec<u8> = if mirror { [4, 5, 6, 7, 0, 1, 2, 3] } else { [0, 1, 2, 3, 4, 5, 6, 7] }.map(level).to_vec();
            assert_eq!(t.data, expected);
        }
    }

    #[test]
    fn text_wraps_between_words() {
        let lines = wrap(&[(true, "Film ".into()), (false, "Ilford HP5+ pushed to 1600".into())], 10.0, 30.0);
        assert!(lines.len() > 1);
        for l in &lines {
            let (x, bold, text) = l.last().unwrap();
            assert!(x + text_width(text.trim_end(), 10.0, *bold) <= 30.0 + 1e-9 || l.len() == 1);
            assert!(!l[0].2.starts_with(' '));
        }
    }

    #[test]
    fn a_roll_fits_one_page() {
        let roll = Roll::parse("lang = \"fr\"\nnumber = \"2026-014\"\ndescription = \"Été\"\n[frames.2]\nnote = \"La vache\"\nfilters = []", "r").unwrap();
        // 36 frames of 24 x 36 in 6 strips: 228 mm wide, too long for A4 portrait at 1:1.
        let tiles: Vec<Tile> = (0..36).map(|i| tile_at(i + 1, 38.0, None)).collect();
        let rows = strips(&tiles, None);
        let portrait = fit(&roll, &tiles, &rows, "plenka convert", A4);
        let landscape = fit(&roll, &tiles, &rows, "plenka convert", (A4.1, A4.0));
        assert!(portrait.scale < 1.0 && landscape.scale < 1.0);
        assert!(portrait.scale > 0.6, "{}", portrait.scale);
        // Two strips of three 6x7 fit at real size, in landscape.
        let big: Vec<Tile> = (0..6).map(|i| tile_at(i + 1, 72.0, None)).collect();
        assert!(fit(&roll, &big, &strips(&big, None), "", A4).scale < 1.0);
        assert_eq!(fit(&roll, &big, &strips(&big, None), "", (A4.1, A4.0)).scale, 1.0);
        // Auto takes landscape for them; portrait when asked.
        let page = |p| layout(&roll, &big, &strips(&big, None), "", p).page;
        assert_eq!(page(ContactPage::Auto), (A4.1, A4.0));
        assert_eq!(page(ContactPage::Portrait), A4);
        assert_eq!(page(ContactPage::Landscape), (A4.1, A4.0));
        // The label of frame 2 reads in French.
        let label = frame_label(&roll, &tiles[1], 40.0);
        let text: String = label.iter().flat_map(|(_, l)| l.iter().map(|p| p.2.clone())).collect();
        assert_eq!(text, "2  La vachesans filtre");
        let d = crate::testutil::tmp_dir("contact-pdf");
        let pdf = d.join("sheet.pdf");
        write(&pdf, tiles, &roll, Sheet { per_row: None, turn: ContactTurn::None, page: ContactPage::Auto }, "plenka convert roll-*.tiff --contact sheet.pdf", &crate::progress::Stderr).unwrap();
        assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
    }

    /// The header lists the roll's fields by group, the footer the days it
    /// was scanned; a frame's filters and EI read as words; a long label is
    /// cut short.
    #[test]
    fn the_roll_s_fields_and_each_frame_s() {
        let roll = Roll::parse("camera = \"Pen F\"\nlenses = [\"38 mm\", \"25 mm\"]\nfilm = \"HP5\"\nei = 800\n[frames.2]\nfilters = [\"yellow\"]\nei = 1600\n[frames.1]\nnote = \"a very long note that goes on and on, well past what a frame's label holds under a small frame, line after line after line\"", "r").unwrap();
        let mut tiles: Vec<Tile> = (0..2).map(|i| tile_at(i + 1, 125.0, None)).collect();
        tiles[1].scanned = Some("2026:12:15 09:00:00".into());
        let b = blocks(&roll, &tiles, "plenka convert", 1.0, 180.0);
        let text = |blocks: &[(f64, Vec<Line>)]| blocks.iter().flat_map(|(_, ls)| ls.iter().flatten().map(|p| p.2.clone())).collect::<String>();
        let header = text(&b.header);
        assert!(header.contains("Pen F") && header.contains("38 mm, 25 mm") && header.contains("800"), "{header}");
        let footer = text(&b.footer);
        assert!(footer.contains("Scanned 2026-12-13 – 2026-12-15"), "{footer}");
        let label = |i: usize| frame_label(&roll, &tiles[i], 20.0).iter().flat_map(|(_, l)| l.iter().map(|p| p.2.clone())).collect::<String>();
        assert!(label(0).ends_with('…'), "{}", label(0));
        assert!(label(1).contains("filter yellow") && label(1).contains("EI 1600"), "{}", label(1));
        // 4 x 5 sheets: two to a row; longer, one.
        assert_eq!((guess_per_row(125.0), guess_per_row(250.0)), (2, 1));
    }
}
