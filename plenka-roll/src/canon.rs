// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Canon's FS4000US for the rest of plenka: scanned at the resolutions of
//! its driver, reduced here to what is asked.

use crate::imageops::plane;
use crate::perf;
use crate::settings::AreaMm;
use crate::v600::{at_resolution, on_8_bits, on_gray};
use anyhow::{Context, Result};
use plenka_drivers::canon::{self, Canon, Wire};
use plenka_drivers::esci::job::{ColorFormat, Image, Progress, ScanRequest};
use plenka_drivers::scanner::Pictures;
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

/// Whether the scanner can do `req`, with infrared or not; nothing is sent.
pub fn check(req: &ScanRequest, ice: bool) -> plenka_drivers::Result<()> {
    canon::check(&native(req)?, ice)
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

impl<W: Wire> Scanner for Fs4000<W> {
    fn check(&self, req: &ScanRequest, ice: bool) -> plenka_drivers::Result<()> {
        check(req, ice)
    }

    /// Its holder has a window for each picture. One without film is over the
    /// scale as color negatives are exposed; not as slides are, where it is
    /// scanned.
    fn windows(&self) -> Option<f32> {
        Some(0.95)
    }

    fn pictures(&self) -> Option<Pictures> {
        Some(canon::holder::pictures())
    }

    fn scan_image(&mut self, req: &ScanRequest, progress: Progress<'_>) -> plenka_drivers::Result<Option<Image>> {
        Ok(self.0.scan_image(&native(req)?, progress)?.map(|i| as_asked(i, req)))
    }

    fn scan_ice(&mut self, req: &ScanRequest, ir_color: ColorFormat, lite: bool, progress: Progress<'_>) -> plenka_drivers::Result<Option<(Image, Image)>> {
        let images = self.0.scan_ice(&native(req)?, ir_color, lite, progress)?;
        Ok(images.map(|(rgb, ir)| {
            self.1.extend(slipped(&rgb, &ir));
            let ir = at_resolution(ir, req.resolution);
            (as_asked(rgb, req), if ir_color == ColorFormat::Gray8 { on_8_bits(ir) } else { ir })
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
    let holder = match (state.holder, state.frames) {
        (0, _) => "none".to_string(),
        (1, 6) => "a strip of 6 pictures".to_string(),
        (kind, n) => format!("type {kind}, {n} pictures, not known yet"),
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
        assert!(run(&["--pictures", "7"], "color").unwrap_err().contains("the holder has 6 pictures, not 7"));
        // Each window is the scanner's own, whole.
        let p = canon::holder::pictures();
        for (area, at) in p.areas.iter().zip(canon::holder::POSITIONS) {
            let w = canon::holder::Window::of(*area).unwrap();
            assert_eq!((w.position, w.x, w.width), (at, 0, canon::holder::WIDTH));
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
        assert!(info(Sim(world.clone())).unwrap().contains("type 2, 4 pictures"));
        assert_eq!([(); 2].map(|_| eject(Sim(world.clone())).unwrap()), crate::plustek::EJECTED);
        assert!(info(Sim(world.clone())).unwrap().contains("holder: none"));
        assert!(open(Sim(world)).err().unwrap().to_string().contains("no film holder"));
    }
}
