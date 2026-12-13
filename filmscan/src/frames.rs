//! Find film strips and frames in a transmission preview.
//!
//! Works on a linear luminance image of a whole holder area:
//!
//! 1. **Strips**: the holder is opaque, so strips are runs of columns where
//!    a good share of pixels let light through.
//! 2. **Frames**: inside a strip, rows between frames (and unexposed film)
//!    are uniform and sit at the film base level: the brightest uniform level
//!    on a negative, near black on a slide. The other rows are image.
//! 3. **Width**: within a frame's rows, columns that are mostly base level
//!    (the film rebate) are trimmed off.
//!
//! Strips are assumed to run vertically, as in the Epson V-series holders.

/// A single-channel linear image, values 0.0 (opaque) to 1.0 (full light).
#[derive(Debug, Clone)]
pub struct Gray {
    pub width: usize,
    pub height: usize,
    /// Pixels per inch.
    pub dpi: f64,
    pub data: Vec<f32>,
}

impl Gray {
    pub fn at(&self, x: usize, y: usize) -> f32 {
        self.data[y * self.width + x]
    }

    fn px(&self, mm: f64) -> usize {
        (mm / 25.4 * self.dpi).round().max(0.0) as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Film {
    /// Base is bright, gaps between frames are bright.
    Negative,
    /// Slides: gaps between frames are opaque.
    Positive,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub film: Film,
    /// Transmission under which a pixel counts as holder / opaque.
    pub opaque: f32,
    /// Transmission above which a pixel counts as open (no film at all).
    pub open: f32,
    /// Narrowest strip, in mm.
    pub min_strip_mm: f64,
    /// Shortest frame, in mm.
    pub min_frame_mm: f64,
    /// Separator runs shorter than this inside an image are ignored, in mm.
    pub min_gap_mm: f64,
    /// Added around each frame (negative to crop inside), in mm.
    pub margin_mm: f64,
    /// The film's frame format, when known (`--frame-size`).
    pub frame_size: Option<FrameSize>,
}

/// A frame format: the picture's length along the film and width across
/// it, in mm (nominal: cameras differ by a millimetre or two).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameSize {
    pub along_mm: f64,
    pub across_mm: f64,
    /// Sheet film: one picture per sheet, in either orientation.
    pub sheet: bool,
}

/// Named formats: name, length along the film, width across, sheet film.
pub const FRAME_SIZES: &[(&str, f64, f64, bool)] = &[
    ("135", 36.0, 24.0, false),
    ("half", 18.0, 24.0, false),
    ("xpan", 65.0, 24.0, false),
    ("645", 41.5, 56.0, false),
    ("6x6", 56.0, 56.0, false),
    ("6x7", 69.5, 56.0, false),
    ("6x8", 76.0, 56.0, false),
    ("6x9", 84.0, 56.0, false),
    ("6x12", 112.0, 56.0, false),
    ("6x17", 168.0, 56.0, false),
    ("4x5", 120.0, 95.0, true),
    ("5x7", 170.0, 120.0, true),
    ("8x10", 245.0, 195.0, true),
];

impl FrameSize {
    /// A name from [`FRAME_SIZES`], or `LxW` in mm (length along the film
    /// by width across).
    pub fn parse(s: &str) -> Result<FrameSize, String> {
        if let Some(&(_, along_mm, across_mm, sheet)) = FRAME_SIZES.iter().find(|f| f.0.eq_ignore_ascii_case(s)) {
            return Ok(FrameSize { along_mm, across_mm, sheet });
        }
        let names: Vec<&str> = FRAME_SIZES.iter().map(|f| f.0).collect();
        let err = || format!("frame size: one of {}, or LxW in mm (length along the film x width across)", names.join(", "));
        let (l, w) = s.split_once(['x', 'X']).ok_or_else(err)?;
        let (along_mm, across_mm): (f64, f64) = (l.trim().parse().map_err(|_| err())?, w.trim().parse().map_err(|_| err())?);
        if !(along_mm.is_finite() && across_mm.is_finite() && along_mm >= 5.0 && across_mm >= 5.0) {
            return Err(err());
        }
        Ok(FrameSize { along_mm, across_mm, sheet: false })
    }
}

impl Default for Options {
    fn default() -> Self {
        Options {
            film: Film::Negative,
            // The V850 holder reads ~0.001; dense color negative areas ~0.01.
            opaque: 0.005,
            open: 0.995,
            min_strip_mm: 8.0,
            min_frame_mm: 15.0,
            min_gap_mm: 0.8,
            margin_mm: 1.0,
            frame_size: None,
        }
    }
}

/// Rectangle in pixels of the preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl Rect {
    /// (left, top, width, height) in mm at `dpi`.
    pub fn to_mm(&self, dpi: f64) -> (f64, f64, f64, f64) {
        let mm = |p: usize| p as f64 * 25.4 / dpi;
        (mm(self.x), mm(self.y), mm(self.width), mm(self.height))
    }
}

#[derive(Debug, Clone)]
pub struct Detection {
    pub strips: Vec<Rect>,
    /// Frames in reading order: strip by strip, top to bottom.
    pub frames: Vec<Rect>,
    /// Estimated film base level (transmission) per strip.
    pub base_levels: Vec<f32>,
}

pub fn detect(img: &Gray, opt: &Options) -> Detection {
    let mut det = Detection { strips: Vec::new(), frames: Vec::new(), base_levels: Vec::new() };
    for strip in find_strips(img, opt) {
        let (frames, base) = find_frames(img, strip, opt);
        det.strips.push(strip);
        det.base_levels.push(base);
        det.frames.extend(frames);
    }
    det
}

/// Frames (row ranges in a strip, and whether blank) fitted to a known
/// format:
/// - sheet film: one frame over everything found;
/// - a run about k frames long (touching frames, a dark night shot) is
///   split in k;
/// - a gap between two frames that holds whole frames gets blank ones
///   (unexposed: they look like film base), so that the numbering follows
///   the film.
fn fit_to_size(found: Vec<(usize, usize, bool)>, f: FrameSize, img: &Gray) -> Vec<(usize, usize, bool)> {
    if found.is_empty() {
        return found;
    }
    if f.sheet {
        return vec![(found[0].0, found.last().unwrap().1, false)];
    }
    let (along, gap) = (img.px(f.along_mm) as f64, img.px(2.0) as f64);
    let mut split = Vec::new();
    for (a, b, blank) in found {
        let len = (b - a) as f64;
        let k = ((len + gap) / (along + gap)).round().max(1.0) as usize;
        if k >= 2 && len > 1.5 * along {
            let piece = (len - (k - 1) as f64 * gap) / k as f64;
            for i in 0..k {
                let start = a as f64 + i as f64 * (piece + gap);
                split.push((start.round() as usize, (start + piece).round() as usize, blank));
            }
        } else {
            split.push((a, b, blank));
        }
    }
    let mut out = vec![split[0]];
    for &next in &split[1..] {
        let prev = *out.last().unwrap();
        let space = (next.0 - prev.1) as f64;
        if space > 0.8 * along + 2.0 * gap {
            let k = ((space - gap) / (along + gap)).round().max(1.0) as usize;
            for i in 0..k {
                let centre = prev.1 as f64 + space * (2 * i + 1) as f64 / (2 * k) as f64;
                out.push(((centre - along / 2.0).round() as usize, (centre + along / 2.0).round() as usize, true));
            }
        }
        out.push(next);
    }
    out
}

/// Runs of `true` as (start, end exclusive), merging gaps shorter than `bridge`.
fn runs(flags: &[bool], bridge: usize) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < flags.len() {
        if flags[i] {
            let start = i;
            while i < flags.len() && flags[i] {
                i += 1;
            }
            match out.last_mut() {
                Some(last) if start - last.1 <= bridge => last.1 = i,
                _ => out.push((start, i)),
            }
        } else {
            i += 1;
        }
    }
    out
}

fn find_strips(img: &Gray, opt: &Options) -> Vec<Rect> {
    let lit_cols: Vec<bool> = (0..img.width)
        .map(|x| {
            let lit = (0..img.height).filter(|&y| img.at(x, y) > opt.opaque).count();
            lit as f64 > 0.3 * img.height as f64
        })
        .collect();
    let min_w = img.px(opt.min_strip_mm);
    runs(&lit_cols, 1)
        .into_iter()
        .filter(|(a, b)| b - a >= min_w)
        .filter_map(|(x0, x1)| {
            // Vertical extent: rows lit over most of the strip's middle half.
            let (c0, c1) = (x0 + (x1 - x0) / 4, x1 - (x1 - x0) / 4);
            let lit_rows: Vec<bool> = (0..img.height)
                .map(|y| {
                    let lit = (c0..c1).filter(|&x| img.at(x, y) > opt.opaque).count();
                    lit * 2 > c1 - c0
                })
                .collect();
            // Slides have opaque gaps: bridge them to get the whole strip.
            let bridge = if opt.film == Film::Positive { img.px(10.0) } else { 2 };
            let r = runs(&lit_rows, bridge).into_iter().max_by_key(|(a, b)| b - a)?;
            // Glass outside the holder is not film: mostly open.
            let n = (r.1 - r.0) * (c1 - c0);
            let open = (r.0..r.1).flat_map(|y| (c0..c1).map(move |x| (x, y))).filter(|&(x, y)| img.at(x, y) >= opt.open).count();
            if open * 10 > n * 6 {
                return None;
            }
            Some(Rect { x: x0, y: r.0, width: x1 - x0, height: r.1 - r.0 })
        })
        .collect()
}

fn percentile(mut v: Vec<f32>, p: f64) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn find_frames(img: &Gray, s: Rect, opt: &Options) -> (Vec<Rect>, f32) {
    // Row statistics over the strip's inner 80%, away from the edges.
    let inset = s.width / 10;
    let (c0, c1) = (s.x + inset, s.x + s.width - inset);
    let n = (c1 - c0) as f32;
    let rows: Vec<(f32, f32)> = (s.y..s.y + s.height)
        .map(|y| {
            let mean = (c0..c1).map(|x| img.at(x, y)).sum::<f32>() / n;
            let var = (c0..c1).map(|x| (img.at(x, y) - mean).powi(2)).sum::<f32>() / n;
            (mean, var.sqrt())
        })
        .collect();
    let uniform = |(m, sd): (f32, f32)| sd <= 0.06 * m.max(0.01) + 0.004;

    let means: Vec<f32> = rows.iter().map(|r| r.0).collect();
    let low = percentile(means.clone(), 0.05);
    // The film base is the brightest uniform level that is not an open
    // area (holder window past the end of the film).
    let base = match opt.film {
        Film::Negative => {
            // Only rows on a plateau: uniform, not open, and with neighbours
            // within 0.5 mm at the same level. Transitions next to the open
            // window are excluded that way.
            let k = img.px(0.5).max(1);
            let plateau = |i: usize| {
                let r = rows[i];
                uniform(r)
                    && r.0 < opt.open
                    && i >= k
                    && i + k < rows.len()
                    && (i - k..=i + k).all(|j| uniform(rows[j]) && (rows[j].0 - r.0).abs() <= 0.02)
            };
            let b = (0..rows.len()).filter(|&i| plateau(i)).map(|i| rows[i].0).fold(0.0, f32::max);
            if b > 0.0 { b } else { percentile(means.iter().copied().filter(|&m| m < opt.open).collect(), 0.99) }
        }
        Film::Positive => 0.0,
    };
    // Open areas count as separators too.
    let is_base_level = |v: f32| {
        v >= opt.open
            || match opt.film {
                Film::Negative => v >= base - 0.15 * (base - low).max(0.0),
                Film::Positive => v <= opt.opaque * 2.0,
            }
    };
    let separator: Vec<bool> = rows.iter().map(|&r| is_base_level(r.0) && (uniform(r) || opt.film == Film::Positive)).collect();
    let image: Vec<bool> = separator.iter().map(|s| !s).collect();

    let min_frame = match opt.frame_size {
        // A sheet is one frame however its picture splits: see below.
        Some(f) if f.sheet => img.px(opt.min_frame_mm),
        Some(f) => img.px(0.6 * f.along_mm),
        None => img.px(opt.min_frame_mm),
    };
    let found: Vec<(usize, usize, bool)> =
        runs(&image, img.px(opt.min_gap_mm)).into_iter().filter(|(r0, r1)| r1 - r0 >= min_frame).map(|(a, b)| (a, b, false)).collect();
    let ranges = match opt.frame_size {
        Some(f) => fit_to_size(found, f, img),
        None => found,
    };
    // Across the strip: trim the rebate, keeping the columns where most
    // pixels are image. A blank frame takes its neighbours' columns.
    let mut cols: Vec<Option<(usize, usize)>> = ranges
        .iter()
        .map(|&(r0, r1, blank)| {
            if blank {
                return None;
            }
            let (y0, y1) = (s.y + r0, s.y + r1);
            let cols: Vec<bool> = (s.x..s.x + s.width)
                .map(|x| {
                    let img_px = (y0..y1).filter(|&y| !is_base_level(img.at(x, y)) && img.at(x, y) > opt.opaque).count();
                    img_px * 2 > y1 - y0
                })
                .collect();
            let (a, b) = runs(&cols, img.px(1.0)).into_iter().max_by_key(|(a, b)| b - a)?;
            // The format's width (1 mm more: cameras differ), when the trim
            // is far from it.
            match opt.frame_size {
                Some(f) if !f.sheet && (b - a).abs_diff(img.px(f.across_mm)) > img.px(3.0) => {
                    let w = img.px(f.across_mm + 1.0).min(s.width);
                    let a = ((a + b) / 2).saturating_sub(w / 2).min(s.width - w);
                    Some((a, a + w))
                }
                _ => Some((a, b)),
            }
        })
        .collect();
    let known: Vec<(usize, usize)> = cols.iter().flatten().copied().collect();
    if !known.is_empty() {
        let median = |mut v: Vec<usize>| {
            v.sort_unstable();
            v[v.len() / 2]
        };
        let typical = (median(known.iter().map(|c| c.0).collect()), median(known.iter().map(|c| c.1).collect()));
        for (c, r) in cols.iter_mut().zip(&ranges) {
            if r.2 {
                *c = Some(typical);
            }
        }
    }
    let mut frames = Vec::new();
    for (&(r0, r1, _), c) in ranges.iter().zip(&cols) {
        let Some((a, b)) = *c else { continue };
        let (y0, y1) = (s.y + r0, s.y + r1);
        let m = img.px(opt.margin_mm.abs()) as isize * opt.margin_mm.signum() as isize;
        let clamp = |v: isize, lo: usize, hi: usize| v.clamp(lo as isize, hi as isize) as usize;
        let x0 = clamp((s.x + a) as isize - m, s.x, s.x + s.width);
        let x1 = clamp((s.x + b) as isize + m, s.x, s.x + s.width);
        let fy0 = clamp(y0 as isize - m, s.y, s.y + s.height);
        let fy1 = clamp(y1 as isize + m, s.y, s.y + s.height);
        if x1 > x0 && fy1 > fy0 {
            frames.push(Rect { x: x0, y: fy0, width: x1 - x0, height: fy1 - fy0 });
        }
    }
    // One camera made the strip: its frames share the extent across it. A
    // frame whose edge is as light as the base gets trimmed too far above,
    // so with enough frames to outvote it, use the strip's median edges.
    if frames.len() >= 3 {
        let median = |mut v: Vec<usize>| {
            v.sort_unstable();
            v[v.len() / 2]
        };
        let x0 = median(frames.iter().map(|f| f.x).collect());
        let x1 = median(frames.iter().map(|f| f.x + f.width).collect());
        for f in &mut frames {
            f.x = x0;
            f.width = x1 - x0;
        }
    }
    (frames, base)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 100 dpi 35 mm strip (columns 100..238) of five frames 36 x 24 mm
    /// on a 38 mm pitch from row 60; `blank` frames are left at base,
    /// `touching` makes frame 2 run into frame 3.
    fn strip_135(blank: &[usize], touching: bool) -> Gray {
        let (w, h) = (340, 900);
        let mut data = vec![0.002f32; w * h];
        for y in 40..860 {
            for x in 100..238 {
                data[y * w + x] = 0.85;
            }
        }
        for i in 0..5 {
            if blank.contains(&i) {
                continue;
            }
            let y0 = 60 + i * 150;
            let y1 = if touching && i == 1 { y0 + 150 } else { y0 + 142 };
            for y in y0..y1 {
                for x in 122..217 {
                    data[y * w + x] = 0.1 + 0.4 * ((x * 7 + y * 13) % 17) as f32 / 17.0;
                }
            }
        }
        Gray { width: w, height: h, dpi: 100.0, data }
    }

    fn rows(det: &Detection) -> Vec<(usize, usize)> {
        det.frames.iter().map(|f| (f.y, f.y + f.height)).collect()
    }

    #[test]
    fn the_format_keeps_blank_frames_and_splits_touching_ones() {
        let size = FrameSize::parse("135").unwrap();
        let plain = Options { margin_mm: 0.0, ..Default::default() };
        let hinted = Options { frame_size: Some(size), ..plain.clone() };
        // A blank frame: missed without the format, kept with it.
        let img = strip_135(&[2], false);
        assert_eq!(detect(&img, &plain).frames.len(), 4);
        let det = detect(&img, &hinted);
        assert_eq!(rows(&det)[2], (360, 502));
        assert_eq!(det.frames[2].x, det.frames[1].x);
        assert_eq!(det.frames.len(), 5);
        // Touching frames: one long run without the format, two with it.
        let img = strip_135(&[], true);
        assert_eq!(detect(&img, &plain).frames.len(), 4);
        let r = rows(&detect(&img, &hinted));
        assert_eq!(r.len(), 5);
        assert!(r[1].0 == 210 && r[2].1 == 502 && r[2].0 > r[1].1, "{r:?}");
        // Widths close to the format's are kept as found.
        assert!(det.frames.iter().all(|f| f.width == 95), "{:?}", det.frames);
        // A strip without a visible rebate: the width comes from the format
        // (24 mm and 1 mm of tolerance), centred.
        let mut img = strip_135(&[], false);
        for y in 0..img.height {
            for x in 100..238 {
                if img.data[y * img.width + 150] < 0.6 {
                    img.data[y * img.width + x] = 0.1 + 0.4 * ((x * 7 + y * 13) % 17) as f32 / 17.0;
                }
            }
        }
        assert!(detect(&img, &plain).frames.iter().all(|f| f.width == 138));
        assert!(detect(&img, &hinted).frames.iter().all(|f| f.width == 98 && f.x == 120), "{:?}", detect(&img, &hinted).frames);
    }

    #[test]
    fn a_sheet_is_one_frame() {
        // Two pictures-like runs inside one sheet: one frame with 4x5.
        let img = strip_135(&[2], false);
        let det = detect(&img, &Options { margin_mm: 0.0, frame_size: Some(FrameSize::parse("4x5").unwrap()), ..Default::default() });
        assert_eq!(rows(&det), [(60, 802)]);
    }

    #[test]
    fn frame_sizes_parse() {
        assert_eq!(FrameSize::parse("645").unwrap(), FrameSize { along_mm: 41.5, across_mm: 56.0, sheet: false });
        assert!(FrameSize::parse("8X10").unwrap().sheet);
        assert_eq!(FrameSize::parse("40x56").unwrap(), FrameSize { along_mm: 40.0, across_mm: 56.0, sheet: false });
        assert!(FrameSize::parse("6x").is_err() && FrameSize::parse("big").is_err() && FrameSize::parse("1x2").is_err());
    }

    /// A 100 dpi holder: opaque, one strip at x 100..330 (58 mm) with film
    /// base 0.9, two textured frames, a blank tail.
    fn synthetic() -> Gray {
        let (w, h) = (590, 970);
        let mut data = vec![0.005f32; w * h];
        for y in 60..920 {
            for x in 100..330 {
                data[y * w + x] = 0.9;
            }
        }
        // Frames: rows 80..360 and 390..670, columns 110..320.
        for (fy0, fy1) in [(80, 360), (390, 670)] {
            for y in fy0..fy1 {
                for x in 110..320 {
                    let t = ((x * 7 + y * 13) % 17) as f32 / 17.0;
                    data[y * w + x] = 0.15 + 0.4 * t;
                }
            }
        }
        Gray { width: w, height: h, dpi: 100.0, data }
    }

    #[test]
    fn finds_strip_and_frames() {
        let img = synthetic();
        let det = detect(&img, &Options { margin_mm: 0.0, ..Default::default() });
        assert_eq!(det.strips, vec![Rect { x: 100, y: 60, width: 230, height: 860 }]);
        assert_eq!(
            det.frames,
            vec![
                Rect { x: 110, y: 80, width: 210, height: 280 },
                Rect { x: 110, y: 390, width: 210, height: 280 },
            ]
        );
        assert!((det.base_levels[0] - 0.9).abs() < 1e-6);
    }

    /// Half frames on 35 mm: one frame's left side is as light as the base
    /// (overexposed sky in a negative). It keeps the strip's extent.
    #[test]
    fn frame_with_a_light_edge_keeps_the_strip_width() {
        let (w, h) = (590, 970);
        let mut data = vec![0.005f32; w * h];
        for y in 60..920 {
            for x in 100..210 {
                data[y * w + x] = 0.9;
            }
        }
        for (i, fy0) in [80, 160, 240, 320].into_iter().enumerate() {
            for y in fy0..fy0 + 72 {
                for x in 108..202 {
                    let t = ((x * 7 + y * 13) % 17) as f32 / 17.0;
                    // Frame 2: its left 30 columns are bare base level.
                    data[y * w + x] = if i == 1 && x < 138 { 0.9 } else { 0.15 + 0.4 * t };
                }
            }
        }
        let img = Gray { width: w, height: h, dpi: 100.0, data };
        let det = detect(&img, &Options { margin_mm: 0.0, ..Default::default() });
        assert_eq!(det.frames.len(), 4);
        for f in &det.frames {
            assert_eq!((f.x, f.width), (108, 94), "{f:?}");
        }
    }

    #[test]
    fn margin_and_mm() {
        let img = synthetic();
        let det = detect(&img, &Options { margin_mm: 1.0, ..Default::default() });
        // 1 mm at 100 dpi = 4 px.
        assert_eq!(det.frames[0], Rect { x: 106, y: 76, width: 218, height: 288 });
        let (l, t, w, h) = det.frames[0].to_mm(100.0);
        assert!((l - 26.924).abs() < 1e-3 && (t - 19.304).abs() < 1e-3);
        assert!((w - 55.372).abs() < 1e-3 && (h - 73.152).abs() < 1e-3);
    }

    #[test]
    fn open_glass_beside_the_holder_is_not_a_strip() {
        let mut img = synthetic();
        for y in 0..img.height {
            for x in 450..img.width {
                img.data[y * img.width + x] = 1.0;
            }
        }
        let det = detect(&img, &Options { margin_mm: 0.0, ..Default::default() });
        assert_eq!(det.strips.len(), 1);
        assert_eq!(det.frames.len(), 2);
    }

    #[test]
    fn open_holder_window_is_not_the_base() {
        let mut img = synthetic();
        // Film ends at row 740; below it the holder window is open (1.0).
        for y in 740..920 {
            for x in 100..330 {
                img.data[y * img.width + x] = 1.0;
            }
        }
        let det = detect(&img, &Options { margin_mm: 0.0, ..Default::default() });
        assert!((det.base_levels[0] - 0.9).abs() < 1e-6);
        assert_eq!(det.frames.len(), 2);
    }

    #[test]
    fn slides_have_opaque_gaps() {
        // A strip of slide film: opaque (0.003) around and between two
        // frames 30 px (7.6 mm) apart, which do not split the strip.
        let mut img = synthetic();
        for v in img.data.iter_mut() {
            if *v == 0.9 {
                *v = 0.003;
            }
        }
        let det = detect(&img, &Options { film: Film::Positive, margin_mm: 0.0, ..Default::default() });
        assert_eq!(det.strips, vec![Rect { x: 110, y: 80, width: 210, height: 590 }]);
        assert_eq!(
            det.frames,
            vec![Rect { x: 110, y: 80, width: 210, height: 280 }, Rect { x: 110, y: 390, width: 210, height: 280 }]
        );
        assert_eq!(det.base_levels, vec![0.0]);
        // Read as negatives, the dark gaps are image: one long frame.
        let det = detect(&img, &Options { margin_mm: 0.0, ..Default::default() });
        assert_eq!(det.frames.len(), 1);
    }

    #[test]
    fn uniform_sky_inside_a_frame_is_not_a_gap() {
        let mut img = synthetic();
        // A uniform, darker band (dense sky on a negative) inside frame 1.
        for y in 200..300 {
            for x in 110..320 {
                img.data[y * img.width + x] = 0.3;
            }
        }
        let det = detect(&img, &Options { margin_mm: 0.0, ..Default::default() });
        assert_eq!(det.frames.len(), 2);
        assert_eq!(det.frames[0].height, 280);
    }
}
