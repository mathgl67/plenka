// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Plustek's OpticFilm scanners for the rest of plenka: made ready with
//! the person's help (the holder pushed in), then scanned at the
//! resolutions of their passes, reduced here to what is asked.

use crate::progress::{Cancelled, Event, Report};
use crate::settings::AreaMm;
use crate::v600::{at_resolution, on_8_bits, on_gray};
use anyhow::{Context, Result};
use plenka_drivers::esci::job::{ColorFormat, Image, Progress, ScanRequest};
use plenka_drivers::plustek::{Ask, Bus, OpticFilm, Plustek};
use plenka_drivers::{Model, Scanner};

/// What the person is asked, in the order of [`Ask`].
pub const ASKS: [&str; 3] = [
    "Put the film holder at the scanner's slot, without pushing it in",
    "Push the film holder into the scanner until it draws it in",
    "Take the film holder out of the slot, then push it in until the scanner draws it in",
];

fn words(ask: Ask) -> &'static str {
    ASKS[match ask {
        Ask::Slot => 0,
        Ask::Push => 1,
        Ask::PushAgain => 2,
    }]
}

pub fn of(model: &Model) -> Option<OpticFilm> {
    OpticFilm::of(model.pid).filter(|_| model.vid == plenka_drivers::plustek::VID)
}

/// The scan made for `req`, with infrared or not.
fn native(model: OpticFilm, req: &ScanRequest, ice: bool) -> plenka_drivers::Result<ScanRequest> {
    let color = if req.color == ColorFormat::Gray16 { ColorFormat::Rgb48 } else { req.color };
    Ok(ScanRequest { resolution: model.native(req.resolution, ice)?, color, ..req.clone() })
}

/// Whether `model` can do `req`, with infrared or not; nothing is sent.
pub fn check(model: OpticFilm, req: &ScanRequest, ice: bool) -> plenka_drivers::Result<()> {
    model.check(&native(model, req, ice)?, ice)
}

/// A frame where `model` can scan one, to check a request before the frames
/// are found.
pub fn a_frame(model: OpticFilm) -> AreaMm {
    if model == OpticFilm::Of8200i { (1.0, 1.0, 34.0, 23.0) } else { (6.0, 26.0, 24.0, 36.0) }
}

/// Whether a scan that takes `room` bytes has the `free` mebibytes for it, where
/// they are known, and some for the rest.
fn fits(room: u64, free: Option<u64>) -> plenka_drivers::Result<()> {
    let gb = |bytes: u64| bytes as f64 / 1e9;
    match free.map(|mb| mb << 20) {
        Some(free) if room / 8 * 9 > free => Err(plenka_drivers::Error::Invalid(format!(
            "the scan of the whole holder takes {:.1} GB of memory at this resolution, and {:.1} GB are free: close other programs, or scan at a lower resolution",
            gb(room),
            gb(free)
        ))),
        _ => Ok(()),
    }
}

/// An OpticFilm that takes the resolutions the other scanners do.
pub struct Film<B: Bus>(pub Plustek<B>);

impl<B: Bus> Scanner for Film<B> {
    fn check(&self, req: &ScanRequest, ice: bool) -> plenka_drivers::Result<()> {
        check(self.0.model, req, ice)?;
        fits(self.0.room(req.resolution, ice)?, crate::perf::available_mb())
    }

    /// Three quarters of full scale is open light; film passes less.
    fn windows(&self) -> Option<plenka_drivers::scanner::Empty> {
        Some(plenka_drivers::scanner::Empty { light: 0.72, part: 0.2 })
    }

    fn scan_image(&mut self, req: &ScanRequest, progress: Progress<'_>) -> plenka_drivers::Result<Option<Image>> {
        self.check(req, false)?;
        let image = self.0.scan_image(&native(self.0.model, req, false)?, progress)?;
        let image = if req.color == ColorFormat::Gray16 { image.map(on_gray) } else { image };
        Ok(image.map(|i| at_resolution(i, req.resolution)))
    }

    fn scan_ice(&mut self, req: &ScanRequest, ir_color: ColorFormat, lite: bool, progress: Progress<'_>) -> plenka_drivers::Result<Option<(Image, Image)>> {
        self.check(req, true)?;
        let images = self.0.scan_ice(&native(self.0.model, req, true)?, ir_color, lite, progress)?;
        Ok(images.map(|(rgb, ir)| {
            let ir = at_resolution(ir, req.resolution);
            (at_resolution(rgb, req.resolution), if ir_color == ColorFormat::Gray8 { on_8_bits(ir) } else { ir })
        }))
    }
}

/// Make the scanner on `bus` ready, its holder drawn in.
pub fn open<B: Bus>(model: OpticFilm, bus: B, r: &dyn Report) -> Result<Film<B>> {
    let mut s = Plustek::new(model, bus);
    let ready = s.prepare(&mut |ask| {
        if let Some(ask) = ask {
            r.event(Event::Ask(words(ask)));
        }
        !r.cancelled()
    });
    if !ready.context("the scanner cannot be made ready")? {
        return Err(Cancelled.into());
    }
    Ok(Film(s))
}

/// What [`eject`] says: the holder given back, or none was in.
pub const EJECTED: [&str; 2] = ["The film holder is out: pull it.", "No film holder is drawn in."];

/// Give the holder back (`plenka eject`), in words.
pub fn eject<B: Bus>(model: OpticFilm, bus: B) -> Result<&'static str> {
    Ok(EJECTED[!Plustek::new(model, bus).eject()? as usize])
}

/// What the scanner says of itself (`plenka info`): nothing is written.
pub fn info<B: Bus>(model: OpticFilm, bus: B) -> Result<String> {
    Ok(format!("state: {}\n", Plustek::new(model, bus).state()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::tests::Recorder;
    use crate::scanning::{check_areas, frame_request, preview, scan_batch, scan_frames_args};
    use crate::testutil::tmp_dir;
    use plenka_drivers::plustek::simulator::{Place, Sim, World};

    #[test]
    fn a_scan_that_memory_has_no_room_for_is_refused() {
        assert!(fits(0, Some(0)).is_ok() && fits(4 << 30, None).is_ok() && fits(4 << 30, Some(4608)).is_ok());
        let e = fits(4_600_000_000, Some(4096)).unwrap_err().to_string();
        assert!(e.contains("4.6 GB") && e.contains("4.3 GB are free"), "{e}");
    }

    /// The six windows of the holder of a 135 with negatives in them.
    fn negatives(x: f64, y: f64) -> f64 {
        const WINDOWS: [(f64, f64); 6] = [(3545.0, 8661.0), (8917.0, 14025.0), (14293.0, 19398.0), (19672.0, 24764.0), (25046.0, 30130.0), (30408.0, 35494.0)];
        let (px, line) = (x * 3600.0, y * 3600.0 + 97.0);
        if !(942.0..4432.0).contains(&px) || !WINDOWS.iter().any(|w| (w.0..w.1).contains(&line)) {
            return 0.0;
        }
        0.12 + 0.1 * (px / 300.0).sin() * (line / 410.0).cos()
    }

    #[test]
    fn a_holder_of_a_135_previewed_and_its_frames_cut() {
        let d = tmp_dir("plustek-roll");
        let prefix = format!("{}/", d.display());
        let world = World::new(OpticFilm::Of135, Place::Home);
        world.borrow_mut().film = negatives;
        // As a session before left it: the holder pushed in, then drawn.
        world.borrow_mut().place = Place::Slot;
        let rec = Recorder::default();
        let pushes = world.clone();
        let mut film = Plustek::new(OpticFilm::Of135, Sim(world.clone()));
        assert!(film.prepare(&mut |ask| {
            if ask.is_none() {
                pushes.borrow_mut().push(true);
            }
            true
        }).unwrap());
        drop(film);
        // The next one finds it in.
        let mut s = open(OpticFilm::Of135, Sim(world.clone()), &rec).unwrap();
        assert!(rec.lines.borrow().is_empty());
        let a = scan_frames_args(&["--film", "color", "-r", "240", "--frame-size", "135", "-o", &prefix]).unwrap();
        let p = preview(&mut s, &a, &prefix, "", &rec).unwrap();
        let areas = p.areas_mm();
        assert_eq!(areas.len(), 6, "{areas:?}");
        for (i, a) in areas.iter().enumerate() {
            let middle = a.1 + a.3 / 2.0;
            let want = [6103.0, 11471.0, 16845.0, 22218.0, 27588.0, 32951.0][i] / 3600.0 * 25.4;
            assert!((middle - want).abs() < 1.0, "frame {i} at {middle}, not {want}");
        }
        check_areas(&s, &a, &areas).unwrap();
        let frames: Vec<_> = areas.iter().enumerate().map(|(i, &area)| (area, d.join(format!("{:02}.tiff", i + 1)))).collect();
        scan_batch(&mut s, &a, &frames, None, &a.convert_args, &rec, &mut |_| {}).unwrap();
        let scan = crate::tiff::read(&d.join("06.tiff")).unwrap();
        assert_eq!((scan.resolution, scan.color), (240, ColorFormat::Rgb48));
        // Gray, and 8 bits asked of an infrared pass that a 135 has not.
        let gray = ScanRequest { color: ColorFormat::Gray16, ..frame_request(&a, areas[0]) };
        assert_eq!(s.scan_image(&gray, &mut |_, _| true).unwrap().unwrap().color, ColorFormat::Gray16);
        assert!(s.scan_ice(&gray, ColorFormat::Gray8, false, &mut |_, _| true).is_err());
        assert!(info(OpticFilm::Of135, Sim(world.clone())).unwrap().contains("AfterPass"));
        assert_eq!([(); 2].map(|_| eject(OpticFilm::Of135, Sim(world.clone())).unwrap()), EJECTED);
        // Out: asked for again, and given up.
        struct GivenUp(Recorder);
        impl Report for GivenUp {
            fn event(&self, e: Event<'_>) {
                self.0.event(e);
            }
            fn cancelled(&self) -> bool {
                true
            }
        }
        let r = GivenUp(Recorder::default());
        assert!(open(OpticFilm::Of135, Sim(world), &r).err().unwrap().is::<Cancelled>());
        assert_eq!(*r.0.lines.borrow(), [ASKS[2]]);
    }

    #[test]
    fn an_8200i_scans_with_infrared_on_8_bits() {
        let world = World::new(OpticFilm::Of8200i, Place::Slot);
        let mut s = open(OpticFilm::Of8200i, Sim(world), &Recorder::default()).unwrap();
        let prefix = "x/";
        let a = scan_frames_args(&["--film", "color", "-r", "500", "--ice", "-o", prefix]).unwrap();
        let req = frame_request(&a, a_frame(OpticFilm::Of8200i));
        s.check(&req, true).unwrap();
        let (rgb, ir) = s.scan_ice(&req, ColorFormat::Gray8, false, &mut |_, _| true).unwrap().unwrap();
        assert_eq!((rgb.resolution, rgb.width, ir.width, ir.color), (500, ir.width, rgb.width, ColorFormat::Gray8));
        assert_eq!(ir.data.len() as u32, ir.width * ir.height);
    }
}
