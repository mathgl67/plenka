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

    let mut frames = Vec::new();
    for (r0, r1) in runs(&image, img.px(opt.min_gap_mm)) {
        if r1 - r0 < img.px(opt.min_frame_mm) {
            continue;
        }
        let (y0, y1) = (s.y + r0, s.y + r1);
        // Trim the rebate: keep columns where most pixels are image.
        let cols: Vec<bool> = (s.x..s.x + s.width)
            .map(|x| {
                let img_px = (y0..y1).filter(|&y| !is_base_level(img.at(x, y)) && img.at(x, y) > opt.opaque).count();
                img_px * 2 > y1 - y0
            })
            .collect();
        let Some((a, b)) = runs(&cols, img.px(1.0)).into_iter().max_by_key(|(a, b)| b - a) else { continue };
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
