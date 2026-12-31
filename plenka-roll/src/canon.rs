// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Canon's FS4000US for the rest of plenka: scanned at the resolutions of
//! its driver, reduced here to what is asked.

use crate::imageops::plane;
use crate::perf;
use crate::pieces::joined;
use crate::settings::AreaMm;
use crate::v600::{at_resolution, on_8_bits, on_gray};
use anyhow::{Context, Result};
use plenka_drivers::canon::{self, holder::{Holder, Pieces}, Canon, Wire};
use plenka_drivers::esci::job::{ColorFormat, Image, Progress, ScanRequest};
use plenka_drivers::scanner::{Empty, Pictures};
use plenka_drivers::Scanner;

/// A picture where the scanner can scan one, to check a request before the
/// frames are found.
pub const A_FRAME: AreaMm = (0.5, 0.5, 24.0, 36.0);

/// The scan made for `req`: in color on 16 bits, whatever is asked.
fn native(req: &ScanRequest) -> plenka_drivers::Result<ScanRequest> {
    Ok(ScanRequest { resolution: canon::native(req.resolution)?, color: ColorFormat::Rgb48, ..req.clone() })
}

/// `img`, in color on 16 bits, as `req` asks for it.
fn as_asked(img: Image, req: &ScanRequest) -> Image {
    let img = if req.color.samples_per_pixel() == 1 { on_gray(img) } else { img };
    let img = at_resolution(img, req.resolution);
    if req.color.bits_per_sample() == 8 { Image { color: req.color, ..on_8_bits(img) } } else { img }
}

/// Whether the scanner can do `req`, with infrared or not, the holder in it not
/// known; nothing is sent.
pub fn check(req: &ScanRequest, ice: bool) -> plenka_drivers::Result<()> {
    let [strip, slides] = canon::holder::HOLDERS;
    check_in(strip, req, ice).or_else(|e| check_in(slides, req, ice).map_err(|_| e))
}

fn check_in(holder: &Holder, req: &ScanRequest, ice: bool) -> plenka_drivers::Result<()> {
    let req = native(req)?;
    match pieces(holder, &req)? {
        Some((parts, area)) => (0..parts.tops.len()).try_for_each(|i| canon::check(&ScanRequest { area: Some(parts.area(i, area)), ..req.clone() }, ice, holder)),
        None => canon::check(&req, ice, holder),
    }
}

/// Left, top, width and height, inches.
type Area = (f64, f64, f64, f64);

/// The pieces of a panoramic picture, and its area.
fn pieces(holder: &Holder, req: &ScanRequest) -> plenka_drivers::Result<Option<(Pieces, Area)>> {
    let Some(area) = req.area else { return Ok(None) };
    Ok(holder.pieces(area)?.map(|p| (p, area)))
}

/// An FS4000US that takes the resolutions the other scanners do, and what was
/// wrong with its scans.
pub struct Fs4000<W: Wire>(pub Canon<W>, Vec<String>);

/// Said when the holder slipped between a picture and its infrared, which the
/// scanner does not see.
fn slipped(rgb: &Image, ir: &Image) -> Option<String> {
    let _stage = perf::stage("infrared-place", rgb.width as usize * rgb.height as usize);
    let dpi = rgb.resolution as f64;
    // Green: the colors are alike there, and the infrared was measured on it.
    let lines = plenka_filmscan::align::slipped(&plane(ir, 0), &plane(rgb, 1), rgb.width as usize, rgb.height as usize, dpi)?;
    Some(format!(
        "warning: the infrared is {:.1} mm off its picture: the film holder moved between the two. \
         The dust cannot be cleaned on this scan: scan this picture again, without touching the holder",
        lines.unsigned_abs() as f64 / dpi * 25.4
    ))
}

impl<W: Wire> Fs4000<W> {
    /// A picture as the driver reads it, `req` at one of its resolutions, and
    /// its infrared with `ice`; a panoramic one piece by piece, the holder
    /// only moving forward.
    fn picture(&mut self, req: &ScanRequest, ice: bool, progress: Progress<'_>) -> plenka_drivers::Result<Option<(Image, Option<Image>)>> {
        let Some((parts, area)) = pieces(self.0.holder(), req)? else { return self.piece(req, ice, progress) };
        let (mut seen, mut infrared) = (Vec::new(), Vec::new());
        let n = parts.tops.len() as u64;
        for i in 0..n {
            let req = ScanRequest { area: Some(parts.area(i as usize, area)), ..req.clone() };
            if i > 0 {
                self.0.focus_kept(parts.area(i as usize, area))?;
                // The infrared before let the lamp cool.
                if !self.0.warm_up(&req, &mut || progress(0, 1))? {
                    return Ok(None);
                }
            }
            let mut of_all = |got, total| progress(i * total + got, n * total);
            let Some((rgb, ir)) = self.piece(&req, ice, &mut of_all)? else { return Ok(None) };
            seen.push(rgb);
            infrared.extend(ir);
        }
        let step = canon::holder::DPI / req.resolution;
        let line = |v: u32| (v / step) as usize;
        let tops: Vec<usize> = parts.tops.iter().map(|t| line(t - parts.tops[0])).collect();
        let how = joined(&seen, &tops);
        if how.blind {
            self.1.push("warning: the pieces of this panoramic picture have too little in common to be laid one over the other: look at the joins".into());
        }
        let whole = |images: &[Image]| how.image(images, line(parts.from - parts.tops[0]), line(parts.height));
        Ok(Some((whole(&seen), ice.then(|| whole(&infrared)))))
    }

    fn piece(&mut self, req: &ScanRequest, ice: bool, progress: Progress<'_>) -> plenka_drivers::Result<Option<(Image, Option<Image>)>> {
        if !ice {
            return Ok(self.0.scan_image(req, progress)?.map(|i| (i, None)));
        }
        let images = self.0.scan_ice(req, ColorFormat::Gray16, false, progress)?;
        Ok(images.map(|(rgb, ir)| {
            self.1.extend(slipped(&rgb, &ir));
            (rgb, Some(ir))
        }))
    }
}

impl<W: Wire> Scanner for Fs4000<W> {
    fn check(&self, req: &ScanRequest, ice: bool) -> plenka_drivers::Result<()> {
        check_in(self.0.holder(), req, ice)
    }

    /// Its holders have a window for each picture.
    fn windows(&self) -> Option<Empty> {
        Some(self.0.holder().empty)
    }

    fn pictures(&self) -> Option<Pictures> {
        Some(self.0.holder().pictures())
    }

    fn warm_up(&mut self, req: &ScanRequest, more: &mut dyn FnMut() -> bool) -> plenka_drivers::Result<bool> {
        let mut req = native(req)?;
        if let Some((parts, area)) = pieces(self.0.holder(), &req)? {
            req.area = Some(parts.area(0, area));
        }
        self.0.warm_up(&req, more)
    }

    fn scan_image(&mut self, req: &ScanRequest, progress: Progress<'_>) -> plenka_drivers::Result<Option<Image>> {
        let native = native(req)?;
        // The whole holder, or a picture.
        let image = if native.area.is_none() { self.0.scan_image(&native, progress)? } else { self.picture(&native, false, progress)?.map(|(i, _)| i) };
        Ok(image.map(|i| as_asked(i, req)))
    }

    fn scan_ice(&mut self, req: &ScanRequest, ir_color: ColorFormat, _lite: bool, progress: Progress<'_>) -> plenka_drivers::Result<Option<(Image, Image)>> {
        let images = self.picture(&native(req)?, true, progress)?;
        Ok(images.and_then(|(rgb, ir)| {
            let ir = at_resolution(ir?, req.resolution);
            Some((as_asked(rgb, req), if ir_color == ColorFormat::Gray8 { on_8_bits(ir) } else { ir }))
        }))
    }

    fn take_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.1)
    }
}

fn answering<W: Wire>(wire: W) -> Result<Canon<W>> {
    Canon::new(wire).context("the scanner does not answer: switch it off and on")
}

/// The scanner behind `wire`, ready to scan the holder in it.
pub fn open<W: Wire>(wire: W) -> Result<Fs4000<W>> {
    let mut s = answering(wire)?;
    s.prepare()?;
    Ok(Fs4000(s, Vec::new()))
}

/// Give the holder back (`plenka eject`), in words.
pub fn eject<W: Wire>(wire: W) -> Result<&'static str> {
    Ok(crate::plustek::EJECTED[!answering(wire)?.eject()? as usize])
}

/// What the scanner says of itself (`plenka info`): nothing moves.
pub fn info<W: Wire>(wire: W) -> Result<String> {
    let mut s = answering(wire)?;
    let (name, state) = (s.name()?, s.state()?);
    let (kind, n) = (state.holder, state.frames);
    let holder = match Holder::told(kind, n) {
        _ if kind == 0 => "none".to_string(),
        Some(h) => format!("{} {n} {}", if h.paired { "a strip of" } else { "for" }, if h.paired { "pictures" } else { "slides" }),
        None => format!("type {kind}, {n} pictures, not known yet"),
    };
    Ok(format!("{name}\nfilm holder: {holder}\ncarriage at {}, focus {}\n", state.position, state.focus))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::tests::Recorder;
    use crate::scanning::{check_areas, frame_request, preview, scan_batch, scan_frames_args, scan_ice};
    use crate::testutil::tmp_dir;
    use std::path::Path;
    use plenka_drivers::canon::simulator::{Sim, World};

    /// Negatives in the holder's six windows, opaque around them.
    fn negatives(x: f64, y: f64, c: usize) -> f64 {
        let along = (y * 25.4) % 38.03;
        if !(0.05..0.95).contains(&x) || !(0.3..37.0).contains(&along) {
            return 0.0;
        }
        if c == 3 { 0.1 } else { 0.3 + 0.15 * (x * 9.0).sin() * (y * 7.0).cos() }
    }

    #[test]
    fn a_strip_previewed_and_scanned() {
        let d = tmp_dir("canon-roll");
        let prefix = format!("{}/", d.display());
        let world = World::new(negatives);
        let rec = Recorder::default();
        let mut s = open(Sim(world.clone())).unwrap();
        let a = scan_frames_args(&["--film", "color", "-r", "250", "--ice", "-o", &prefix]).unwrap();
        let areas = preview(&mut s, &a, &prefix, "", &rec).unwrap().areas_mm();
        assert_eq!(areas.len(), 6, "{areas:?}");
        for (i, a) in areas.iter().enumerate() {
            let middle = a.1 + a.3 / 2.0;
            assert!((middle - (38.03 * i as f64 + 18.65)).abs() < 0.8, "frame {i} at {middle}");
        }
        check_areas(&s, &a, &areas).unwrap();
        let frames: Vec<_> = areas[..2].iter().enumerate().map(|(i, &area)| (area, d.join(format!("{:02}.tiff", i + 1)))).collect();
        scan_batch(&mut s, &a, &frames, None, &a.convert_args, &rec, &mut |_| {}).unwrap();
        let scan = crate::tiff::read(&d.join("02.tiff")).unwrap();
        assert_eq!((scan.resolution, scan.color), (250, ColorFormat::Rgb48));
        assert!(d.join("02-ir.tiff").exists());
        let (_, ir) = s.scan_ice(&frame_request(&a, A_FRAME), ColorFormat::Gray8, false, &mut |_, _| true).unwrap().unwrap();
        assert_eq!((ir.color, ir.data.len() as u32), (ColorFormat::Gray8, ir.width * ir.height));
        // Read in color on 16 bits whatever is asked.
        for color in [ColorFormat::Gray16, ColorFormat::Gray8, ColorFormat::Rgb24, ColorFormat::Rgb48] {
            let i = s.scan_image(&ScanRequest { color, ..frame_request(&a, A_FRAME) }, &mut |_, _| true).unwrap().unwrap();
            assert_eq!((i.color, i.data.len() as u32), (color, i.width * i.height * color.bytes_per_pixel()));
        }
    }

    /// Without a preview: the pictures asked, whole, in the holder's order.
    #[test]
    fn a_strip_not_previewed() {
        use crate::library::Library;
        use crate::scanning::scan_frames_with;
        use crate::settings_file::Layer;
        let d = tmp_dir("canon-pictures");
        let rec = Recorder::default();
        let world = World::new(negatives);
        let run = |o: &[&str], film: &str| {
            let a = scan_frames_args(&[&["--film", film, "-r", "250", "-o", &format!("{}/", d.display())], o].concat()).unwrap();
            scan_frames_with(&mut open(Sim(world.clone())).unwrap(), &a, &Layer::default(), None, &Library::default(), &rec).map_err(|e| format!("{e:#}"))
        };
        run(&["--pictures", "5,1-2"], "color").unwrap();
        assert!(!d.join("preview.tiff").exists() && !d.join("04.tiff").exists());
        for (n, i) in [(1, 0), (2, 1), (3, 4)] {
            let path = d.join(format!("0{n}.tiff"));
            let scan = crate::tiff::read(&path).unwrap();
            assert_eq!((scan.width, scan.height), (250, 368));
            let top = crate::tiff::read_meta(&path).unwrap().position_mm.unwrap().1;
            assert!((top - 38.02 * i as f64).abs() < 0.2, "{top}");
        }
        // A panoramic picture and another, whatever the order asked.
        run(&["--pictures", "6,3+4"], "color").unwrap();
        for (n, h, i) in [(4, 743, 2), (5, 368, 5)] {
            let path = d.join(format!("0{n}.tiff"));
            assert_eq!(crate::tiff::read(&path).unwrap().height, h);
            assert!((crate::tiff::read_meta(&path).unwrap().position_mm.unwrap().1 - 38.02 * i as f64).abs() < 0.2);
        }
        for (wrong, said) in [("2+3", "1+2, 3+4 or 5+6"), ("1+2,2", "alone too"), ("+", "1+2, 3+4 or 5+6"), ("1,x", "expected frame numbers")] {
            assert!(crate::scanning::parse_pictures(wrong).unwrap_err().contains(said), "{wrong}");
        }
        assert!(run(&["--pictures", "7+8"], "color").unwrap_err().contains("the holder has 6 pictures, not 8"));
        assert!(run(&["--pictures", "7"], "color").unwrap_err().contains("the holder has 6 pictures, not 7"));
        // Each window is the scanner's own, whole.
        let p = canon::holder::STRIP.pictures();
        for (area, at) in p.areas.iter().zip(canon::holder::STRIP.positions) {
            let w = canon::holder::STRIP.window(*area).unwrap();
            assert_eq!((w.position, w.x, w.width), (*at, 0, canon::holder::WIDTH));
        }
    }

    /// Mounted slides in the holder of four, the third place empty, the last
    /// one snow.
    #[test]
    fn slides_previewed_and_scanned() {
        fn mounted(x: f64, y: f64, c: usize) -> f64 {
            let (slide, along) = ((y * 25.4 / 61.75) as usize, (y * 25.4) % 61.75);
            match () {
                // What the real one gives without film, its lamp not warm.
                _ if slide == 2 => 1.4,
                _ if !(0.06..0.95).contains(&x) || !(1.4..36.0).contains(&along) => 0.0,
                _ if c == 3 => 0.1,
                _ if slide == 3 => if (15.0..17.0).contains(&along) { 0.2 } else { 2.0 },
                _ => 0.3 + 0.2 * (x * 9.0).sin() * (y * 7.0).cos(),
            }
        }
        let d = tmp_dir("canon-slides");
        let prefix = format!("{}/", d.display());
        let world = World::new(mounted);
        world.borrow_mut().holder = (2, 4);
        let rec = Recorder::default();
        let mut s = open(Sim(world)).unwrap();
        let a = scan_frames_args(&["--film", "slide", "-r", "250", "--ice", "-o", &prefix]).unwrap();
        let areas = preview(&mut s, &a, &prefix, "", &rec).unwrap().areas_mm();
        let tops: Vec<i32> = areas.iter().map(|a| ((a.1 + a.3 / 2.0 - 18.7) / 61.75).round() as i32).collect();
        assert!(tops == [0, 1, 3] && areas.iter().all(|a| (33.0..38.0).contains(&a.3)), "{areas:?}");
        check_areas(&s, &a, &areas).unwrap();
        let frames: Vec<_> = areas.iter().enumerate().map(|(i, &area)| (area, d.join(format!("{:02}.tiff", i + 1)))).collect();
        scan_batch(&mut s, &a, &frames, None, &a.convert_args, &rec, &mut |_| {}).unwrap();
        assert!(d.join("03.tiff").exists() && d.join("03-ir.tiff").exists());
        // No panoramic picture over two mounts.
        let pictures = |which: &str| crate::scanning::chosen(&crate::scanning::parse_pictures(which).unwrap(), &s.pictures().unwrap());
        assert_eq!(pictures("1-4").unwrap().len(), 4);
        assert!(pictures("1+2").unwrap_err().to_string().contains("bar between"));
    }

    /// A panoramic picture over two windows: one image, as if seen at once.
    #[test]
    fn a_panoramic_picture() {
        /// Shapes everywhere, 65 mm of film in the first opening.
        fn film(x: f64, y: f64, c: usize) -> f64 {
            if !(0.02..0.98).contains(&x) || !(0.3..2.9).contains(&y) {
                return 0.0;
            }
            let (i, j) = ((x * 170.0) as u64, (y * 170.0) as u64);
            let grain = ((i << 32 ^ j).wrapping_mul(0x9e3779b97f4a7c15) >> 29).wrapping_mul(0x9e3779b97f4a7c15) >> 44;
            (if c == 3 { 0.12 } else { 0.25 }) + 0.1 * grain as f64 / (1u64 << 20) as f64
        }
        let d = tmp_dir("canon-panoramic");
        let world = World::new(film);
        world.borrow_mut().cold = true;
        let mut s = open(Sim(world.clone())).unwrap();
        let a = scan_frames_args(&["--film", "color", "-r", "500", "--ice", "--ir-depth", "16", "-o", &format!("{}/", d.display())]).unwrap();
        let area = (0.0, 5.0, 25.4, 65.0);
        check_areas(&s, &a, &[area]).unwrap();
        let ends = std::cell::Cell::new((0, 0));
        let req = frame_request(&a, area);
        assert!(s.warm_up(&req, &mut || true).unwrap());
        let (rgb, ir) = s.scan_ice(&req, ColorFormat::Gray16, false, &mut |got, total| { ends.set((got, total)); true }).unwrap().unwrap();
        assert_eq!(ends.get().0, ends.get().1);
        assert_eq!((rgb.width, rgb.height, ir.width, ir.height), (500, 1279, 500, 1279));
        assert!(s.take_warnings().is_empty());
        // Against the film itself.
        let level = |i: &Image, x: usize, y: usize| { let n = i.color.samples_per_pixel() as usize; let o = 2 * ((y * 500 + x) * n + n / 2); u16::from_le_bytes([i.data[o], i.data[o + 1]]) as f64 };
        let mut off: Vec<f64> = (60..1200).flat_map(|y| (60..440).step_by(7).map(move |x| (x, y)))
            .map(|(x, y)| level(&rgb, x, y) / film((x as f64 + 0.5) / 500.0, (y as f64 + 0.5) / 500.0 + 5.0 / 25.4, 1)).collect();
        off.sort_by(f64::total_cmp);
        let (low, middle, high) = (off[off.len() / 10], off[off.len() / 2], off[off.len() * 9 / 10]);
        assert!(high / middle < 1.03 && low / middle > 0.97, "{low} {middle} {high}");
        // The infrared, made 1 % larger by the driver, lies elsewhere here: its light.
        let bands: Vec<f64> = (0..12).map(|k| (100 * k..100 * k + 100).flat_map(|y| (60..440).map(move |x| (x, y))).map(|(x, y)| level(&ir, x, y)).sum()).collect();
        assert!(bands[1..].iter().all(|b| (b / bands[1] - 1.0).abs() < 0.03), "{bands:?}");
        // Only forward, and one focus for the pieces.
        let told = world.borrow().told.clone();
        assert_eq!(told.iter().filter(|c| c.starts_with("> e0 01")).count(), 1);
        // Stopped in the second piece.
        assert!(s.scan_image(&req, &mut |got, total| 3 * got < 2 * total).unwrap().is_none());
        assert!(check(&frame_request(&a, (0.0, 0.0, 25.4, 100.0)), true).is_err());
        // Film without light in common.
        world.borrow_mut().film = |_, _, _| 0.2;
        s.scan_image(&req, &mut |_, _| true).unwrap().unwrap();
        assert!(s.take_warnings()[0].contains("too little in common"));
    }

    /// Found on the preview, among ordinary pictures.
    #[test]
    fn a_panoramic_picture_previewed() {
        /// 65 mm from 8 mm on, no film before; then ordinary pictures.
        fn film(x: f64, y: f64, _: usize) -> f64 {
            let (mm, along) = (y * 25.4, (y * 25.4) % 38.02);
            let picture = || 0.08 + 0.05 * (x * 14.0 + y).sin();
            match () {
                _ if !(0.03..0.97).contains(&x) => 0.0,
                _ if mm < 75.5 && !(7.0..73.5).contains(&mm) => 0.26,
                _ if mm < 75.5 => picture(),
                _ if !(1.0..36.5).contains(&along) => 0.26,
                _ => picture() + 0.03 * ((mm / 38.02).floor() * 2.0 + x * 40.0).sin(),
            }
        }
        let d = tmp_dir("canon-panoramic-preview");
        let prefix = format!("{}/", d.display());
        let rec = Recorder::default();
        let mut s = open(Sim(World::new(film))).unwrap();
        let find = |s: &mut Fs4000<Sim>, size: &[&str]| {
            let a = scan_frames_args(&[&["--film", "color", "-r", "500", "-o", &prefix], size].concat()).unwrap();
            let areas = preview(s, &a, &prefix, "", &rec).unwrap().areas_mm();
            check_areas(s, &a, &areas).unwrap();
            areas
        };
        let areas = find(&mut s, &[]);
        assert_eq!(areas.len(), 5, "{areas:?}");
        assert!((areas[0].1 - 6.0).abs() < 0.6 && (areas[0].3 - 68.5).abs() < 0.8, "{areas:?}");
        assert_eq!(find(&mut s, &["--frame-size", "135"]).len(), 6);
        let seam = || {
            let i = crate::tiff::read(&d.join("preview.tiff")).unwrap();
            assert_eq!(i.resolution, 100);
            let at = ((148 * i.width + 50) * 6) as usize;
            u16::from_le_bytes([i.data[at], i.data[at + 1]])
        };
        assert_eq!(seam(), 0);
        // Its middle is read too when the format says so.
        let wide = find(&mut s, &["--frame-size", "xpan"]);
        assert!(wide.len() == 3 && seam() > 1000, "{wide:?} {}", seam());
        assert!((wide[0].1 - 6.0).abs() < 0.6 && (wide[0].3 - 68.5).abs() < 0.8, "{wide:?}");
    }

    /// The previews scanned, `PLENKA_PREVIEWS`, and the frames found on them.
    #[test]
    #[ignore = "needs the scans"]
    fn scanned_previews() {
        for path in std::env::var("PLENKA_PREVIEWS").unwrap().split(':') {
            let image = crate::tiff::read(Path::new(path)).unwrap();
            let rows = |h: &Holder| (h.height() * image.resolution / canon::holder::DPI).abs_diff(image.height);
            let holder = canon::holder::HOLDERS.into_iter().min_by_key(|h| rows(h)).unwrap();
            for size in ["auto", "xpan"] {
                let a = scan_frames_args(if size == "auto" { &["--film", "color", "-r", "500"][..] } else { &["--film", "color", "-r", "500", "--frame-size", "xpan"][..] }).unwrap();
                let found = crate::scanning::frames_of_holder(&image, &a, holder.empty, Some(&holder.pictures()));
                println!("{path} {size}: {:?}", found.frames.iter().map(|f| f.to_mm(image.resolution as f64)).collect::<Vec<_>>());
            }
        }
    }

    /// The strips scanned on 2026-12-31, their infrared laid over as the driver
    /// does since: `PLENKA_FS4000`, folders of `b-01.tiff` and `b-01-ir.tiff`.
    #[test]
    #[ignore = "needs the scans"]
    fn scanned_strips() {
        for dir in std::env::var("PLENKA_FS4000").unwrap().split(':') {
            for i in 1..=6 {
                let read = |end: &str| crate::tiff::read(Path::new(&format!("{dir}/b-0{i}{end}.tiff"))).unwrap();
                let (rgb, ir) = (read(""), read("-ir"));
                let start = std::time::Instant::now();
                println!("{dir} {i}: {:?} in {:.2} s", slipped(&rgb, &ir), start.elapsed().as_secs_f64());
            }
        }
    }

    #[test]
    fn a_holder_that_moved_is_told() {
        // Dust, seen by the infrared at its place and in the picture further.
        fn dusty(x: f64, y: f64, c: usize) -> f64 {
            let y = if c == 3 { y } else { y - 0.05 };
            let speck = ((x * 90.0) as i64 * 7919 + (y * 90.0) as i64 * 104729) % 23 == 0 && (x * 90.0).fract() < 0.3 && (y * 90.0).fract() < 0.3;
            if speck { 0.02 } else { 0.1 + 0.05 * (x * 5.0).sin() }
        }
        let d = tmp_dir("canon-slip");
        let mut s = open(Sim(World::new(dusty))).unwrap();
        let rec = Recorder::default();
        let a = scan_frames_args(&["--film", "color", "-r", "500", "--ice", "-o", &format!("{}/", d.display())]).unwrap();
        scan_ice(&mut s, None, &frame_request(&a, A_FRAME), (8, false), &d.join("a.tiff"), Default::default(), &rec).unwrap();
        scan_batch(&mut s, &a, &[(A_FRAME, d.join("01.tiff"))], None, &a.convert_args, &rec, &mut |_| {}).unwrap();
        let said = rec.lines.borrow();
        assert_eq!(said.iter().filter(|l| l.contains("infrared is 1.3 mm off")).count(), 2, "{said:?}");
        let mut s = open(Sim(World::new(negatives))).unwrap();
        s.scan_ice(&frame_request(&a, A_FRAME), ColorFormat::Gray8, false, &mut |_, _| true).unwrap().unwrap();
        assert!(s.take_warnings().is_empty());
    }

    #[test]
    fn its_state_in_words_and_its_holder_given_back() {
        let world = World::new(negatives);
        let said = info(Sim(world.clone())).unwrap();
        assert!(said.starts_with("CANON IX-40015G 1.07\nfilm holder: a strip of 6"), "{said}");
        world.borrow_mut().holder = (2, 4);
        assert!(info(Sim(world.clone())).unwrap().contains("holder: for 4 slides"));
        assert_eq!([(); 2].map(|_| eject(Sim(world.clone())).unwrap()), crate::plustek::EJECTED);
        assert!(info(Sim(world.clone())).unwrap().contains("holder: none"));
        assert!(open(Sim(world)).err().unwrap().to_string().contains("no film holder"));
    }
}
