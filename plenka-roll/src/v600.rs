// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The Perfection V600 for the rest of plenka: its driver scans at 400 dpi
//! (the whole film area), 1600, 3200 and 6400 dpi (a frame), reduced here
//! to what is asked; its firmware is kept in plenka's configuration folder.

use crate::imageops::reduce;
use crate::progress::Report;
use anyhow::{bail, Context, Result};
use plenka_filmscan::resize::resample;
use plenka_drivers::esci::job::{ColorFormat, Image, Progress, ScanRequest};
use plenka_drivers::hostbase::firmware::Firmware;
use plenka_drivers::hostbase::{job, HostBase};
use plenka_drivers::transport::Transport;
use plenka_drivers::{Error, Scanner};
use std::path::{Path, PathBuf};

const PREVIEW_DPI: u32 = 400;
const FRAME_DPI: [u32; 3] = [1600, 3200, 6400];
/// The infrared pass's, and the least of a scan with one.
const INFRARED_DPI: u32 = 3200;

/// The scan the V600 makes for `req`, with infrared or not.
fn native(req: &ScanRequest, ice: bool) -> plenka_drivers::Result<ScanRequest> {
    let resolution = match req.resolution {
        0 => return Err(Error::Invalid("a resolution of 0 dpi".into())),
        r if r <= PREVIEW_DPI && req.area.is_none() => PREVIEW_DPI,
        r => {
            let least = if ice { r.max(INFRARED_DPI) } else { r };
            match FRAME_DPI.into_iter().find(|&d| d >= least) {
                Some(d) => d,
                None => return Err(Error::Invalid(format!("{r} dpi: the V600 scans at 6400 dpi at most"))),
            }
        }
    };
    // Scanned in color, as Epson Scan does: see `on_gray`.
    let color = if req.color == ColorFormat::Gray16 { ColorFormat::Rgb48 } else { req.color };
    Ok(ScanRequest { resolution, color, ..req.clone() })
}

/// Whether the V600 can do `req`, with infrared or not; nothing is sent.
pub fn check(req: &ScanRequest, ice: bool) -> plenka_drivers::Result<()> {
    job::check(&native(req, ice)?, ice)
}

/// `img` at `dpi`, at most its own.
pub(crate) fn at_resolution(img: Image, dpi: u32) -> Image {
    if dpi >= img.resolution {
        return img;
    }
    if img.resolution.is_multiple_of(dpi) {
        return reduce(&img, img.resolution / dpi);
    }
    let spp = img.color.samples_per_pixel() as usize;
    let (w, h) = (img.width as usize, img.height as usize);
    let size = |n: usize| ((n as f64 * dpi as f64 / img.resolution as f64).round() as usize).max(1);
    let (nw, nh) = (size(w), size(h));
    let samples: Vec<f32> = img.data.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b) as f32).collect();
    let mut data = vec![0; nw * nh * spp * 2];
    for c in 0..spp {
        let plane: Vec<f32> = samples.iter().skip(c).step_by(spp).copied().collect();
        for (i, v) in resample(&plane, w, h, nw, nh).into_iter().enumerate() {
            let at = 2 * (i * spp + c);
            data[at..at + 2].copy_from_slice(&(v.round().clamp(0.0, 65535.0) as u16).to_le_bytes());
        }
    }
    Image { width: nw as u32, height: nh as u32, color: img.color, resolution: dpi, data }
}

/// A gray image from a 16-bit color one: the mean of the three colors, for
/// the least noise.
pub(crate) fn on_gray(img: Image) -> Image {
    let sample = |p: &[u8; 6], c: usize| u16::from_le_bytes([p[2 * c], p[2 * c + 1]]) as u32;
    let data = img.data.as_chunks::<6>().0.iter().flat_map(|p| (((0..3).map(|c| sample(p, c)).sum::<u32>() + 1) / 3).to_le_bytes()[..2].to_vec()).collect();
    Image { color: ColorFormat::Gray16, data, ..img }
}

/// A 16-bit image on 8 bits.
pub(crate) fn on_8_bits(img: Image) -> Image {
    let data = img.data.as_chunks::<2>().0.iter().map(|b| ((u16::from_le_bytes(*b) as u32 + 128) / 257) as u8).collect();
    Image { color: ColorFormat::Gray8, data, ..img }
}

/// A V600 that takes the resolutions the other scanners do.
pub struct V600<S>(pub S);

impl<S: Scanner> Scanner for V600<S> {
    fn check(&self, req: &ScanRequest, ice: bool) -> plenka_drivers::Result<()> {
        check(req, ice)
    }

    fn scan_image(&mut self, req: &ScanRequest, progress: Progress<'_>) -> plenka_drivers::Result<Option<Image>> {
        let image = self.0.scan_image(&native(req, false)?, progress)?;
        let image = if req.color == ColorFormat::Gray16 { image.map(on_gray) } else { image };
        Ok(image.map(|i| at_resolution(i, req.resolution)))
    }

    fn scan_ice(&mut self, req: &ScanRequest, ir_color: ColorFormat, lite: bool, progress: Progress<'_>) -> plenka_drivers::Result<Option<(Image, Image)>> {
        // Read on 16 bits whatever is asked.
        let images = self.0.scan_ice(&native(req, true)?, ColorFormat::Gray16, lite, progress)?;
        Ok(images.map(|(rgb, ir)| {
            let ir = at_resolution(ir, req.resolution);
            (at_resolution(rgb, req.resolution), if ir_color == ColorFormat::Gray8 { on_8_bits(ir) } else { ir })
        }))
    }

    fn take_times(&mut self) -> Vec<plenka_drivers::esci::PassTimes> {
        self.0.take_times()
    }
}

/// Where the firmware is kept: `plenka/v600-firmware.bin` in the user's
/// configuration folder.
pub fn firmware_path() -> Result<PathBuf> {
    Ok(crate::config::dir()?.join("v600-firmware.bin"))
}

/// Read and check a firmware file.
pub fn read_firmware(path: &Path) -> Result<Firmware> {
    let data = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    Firmware::new(data).with_context(|| path.display().to_string())
}

/// Keep `fw` at `path`, where [`open`] finds it.
pub fn keep_firmware(fw: &Firmware, path: &Path) -> Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).with_context(|| format!("create {}", folder.display()))?;
    }
    crate::atomic::write(path, fw.bytes())
}

/// Make the scanner ready to scan: its firmware sent if it has none, its
/// carriages at home.
pub fn open<T: Transport>(transport: T, firmware: &Path, r: &dyn Report) -> Result<V600<HostBase<T>>> {
    let mut s = HostBase::new(transport);
    if s.status()?.needs_firmware() {
        if !firmware.exists() {
            bail!(
                "the V600 needs its firmware, which is Epson's and does not come with plenka: give it once with \
                 `plenka dev v600 --firmware FILE` (kept in {}; the user guide tells where to find it)",
                firmware.display()
            );
        }
        let fw = read_firmware(firmware)?;
        r.line("Sending the V600 its firmware: it starts, and may move its carriage...".to_string());
        s.upload_firmware(&fw)?;
    }
    s.start()?;
    let at = s.state()?.at;
    if (at.lamp, at.sensor) != (0, 0) {
        bail!("the V600's carriages are not at rest (a scan was interrupted): switch the scanner off and on");
    }
    Ok(V600(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::tmp_dir;
    use plenka_drivers::esci::job::{FilmType, Source};

    /// Gives a flat image of the size asked, and keeps the requests.
    #[derive(Default)]
    struct Flat(Vec<ScanRequest>);

    impl Flat {
        fn image(&mut self, req: &ScanRequest, color: ColorFormat) -> Image {
            self.0.push(req.clone());
            let (_, _, w, h) = req.area.unwrap_or((0.0, 0.0, 1.0, 2.0));
            let px = |v: f64| (v * req.resolution as f64) as u32;
            let (width, height) = (px(w), px(h));
            let data = [0x34u8, 0x12].repeat((width * height * color.samples_per_pixel()) as usize);
            Image { width, height, color, resolution: req.resolution, data }
        }
    }

    impl Scanner for Flat {
        fn scan_image(&mut self, req: &ScanRequest, _: Progress<'_>) -> plenka_drivers::Result<Option<Image>> {
            Ok(Some(self.image(req, req.color)))
        }

        fn scan_ice(&mut self, req: &ScanRequest, ir: ColorFormat, _: bool, _: Progress<'_>) -> plenka_drivers::Result<Option<(Image, Image)>> {
            Ok(Some((self.image(req, req.color), self.image(req, ir))))
        }
    }

    fn request(resolution: u32, area: Option<(f64, f64, f64, f64)>) -> ScanRequest {
        ScanRequest { source: Source::Transparency, color: ColorFormat::Rgb48, resolution, area, film_type: FilmType::Negative, gamma: plenka_drivers::esci::job::gamma::LINEAR, ..Default::default() }
    }

    #[test]
    fn an_endless_area_is_refused() {
        for dpi in [1600, 3200, 6400] {
            for (top, height) in [(2.0, 1e9), (1e9, 1.0), (2.0, 12.5)] {
                for ice in [false, true] {
                    let e = check(&request(dpi, Some((0.5, top, 1.0, height))), ice).unwrap_err().to_string();
                    assert!(e.contains("longer than the V600's film area"), "{dpi} {top} {height}: {e}");
                }
            }
        }
    }

    #[test]
    fn scans_are_reduced_to_what_is_asked() {
        let mut s = V600(Flat::default());
        for (dpi, size) in [(100, (100, 200)), (300, (300, 600)), (400, (400, 800))] {
            let i = s.scan_image(&request(dpi, None), &mut |_, _| true).unwrap().unwrap();
            assert_eq!((i.width, i.height, i.resolution), (size.0, size.1, dpi));
            assert!(i.data.as_chunks::<2>().0.iter().all(|b| *b == [0x34, 0x12]), "{dpi}");
        }
        let frame = Some((1.5, 1.0, 0.1, 0.2));
        for (dpi, size) in [(1600, (160, 320)), (2400, (240, 480)), (3200, (320, 640)), (4800, (480, 960)), (5000, (500, 1000)), (6400, (640, 1280)), (300, (30, 60))] {
            let alone = s.scan_image(&request(dpi, frame), &mut |_, _| true).unwrap().unwrap();
            assert_eq!((alone.width, alone.height, alone.resolution), (size.0, size.1, dpi));
            let (rgb, ir) = s.scan_ice(&request(dpi, frame), ColorFormat::Gray16, false, &mut |_, _| true).unwrap().unwrap();
            for i in [rgb, ir] {
                assert_eq!((i.width, i.height, i.resolution), (size.0, size.1, dpi));
                assert!(i.data.as_chunks::<2>().0.iter().all(|b| *b == [0x34, 0x12]), "{dpi}");
            }
        }
        // B&W: scanned in color.
        let gray = ScanRequest { color: ColorFormat::Gray16, film_type: FilmType::Positive, ..request(2400, frame) };
        let i = s.scan_image(&gray, &mut |_, _| true).unwrap().unwrap();
        assert_eq!((i.width, i.height, i.color, i.data.len()), (240, 480, ColorFormat::Gray16, 240 * 480 * 2));
        assert!(i.data.as_chunks::<2>().0.iter().all(|b| *b == [0x34, 0x12]));
        assert_eq!(s.0.0.last().unwrap().color, ColorFormat::Rgb48);
        // The infrared on 8 bits, the default of scan-frames.
        let (_, ir) = s.scan_ice(&request(2400, frame), ColorFormat::Gray8, false, &mut |_, _| true).unwrap().unwrap();
        assert_eq!((ir.color, ir.data.len()), (ColorFormat::Gray8, 240 * 480));
        assert!(ir.data.iter().all(|&v| v == 0x12), "0x1234 / 257");
        let scanned = |dpi, ice| native(&request(dpi, frame), ice).unwrap().resolution;
        assert_eq!([300, 1600, 1601, 3200, 3201, 4800, 6400].map(|d| scanned(d, false)), [1600, 1600, 3200, 3200, 6400, 6400, 6400]);
        assert_eq!([300, 1600, 3200, 4800].map(|d| scanned(d, true)), [3200, 3200, 3200, 6400]);
    }

    #[test]
    fn what_it_cannot_do_is_told_first() {
        let frame = Some((1.5, 1.0, 1.0, 1.4));
        assert!(check(&request(2400, frame), true).is_ok() && check(&request(100, None), false).is_ok());
        let err = |q: ScanRequest| check(&q, false).unwrap_err().to_string();
        assert!(check(&request(4800, frame), true).is_ok());
        assert!(err(request(9600, frame)).contains("6400 dpi at most"));
        assert!(err(request(3200, None)).contains("area"));
        assert!(check(&ScanRequest { film_type: FilmType::Positive, color: ColorFormat::Gray16, ..request(3200, frame) }, false).is_ok());
        assert!(err(ScanRequest { color: ColorFormat::Rgb24, ..request(3200, frame) }).contains("48-bit"));
        assert!(err(ScanRequest { samples: 2, ..request(3200, frame) }).contains("read once"));
        assert!(err(request(3200, Some((1.5, 0.0, 1.0, 1.4)))).contains("close to the top"));
        assert!(check(&request(3200, Some((1.5, 8.6, 1.0, 1.4))), false).is_err(), "beyond the end");
        // The last frame of a 35 mm strip, its infrared pass included.
        let last = [1.0, 197.4, 25.1, 38.1].map(|mm| mm / 25.4);
        assert!(check(&request(3200, Some((last[0], last[1], last[2], last[3]))), true).is_ok());
    }

    #[test]
    fn a_missing_firmware_is_explained() {
        use plenka_drivers::transport::mock::{MockTransport, Step};
        let d = tmp_dir("firmware");
        let none = MockTransport::new(vec![Step::Write(vec![0x1B, 3]), Step::Read(vec![0x28, 0])]);
        let e = open(none, &d.join("none.bin"), &crate::progress::Stderr).err().unwrap().to_string();
        assert!(e.contains("dev v600 --firmware"), "{e}");
        assert!(read_firmware(&d.join("none.bin")).is_err());
        assert!(firmware_path().unwrap().ends_with("plenka/v600-firmware.bin"));
        // Kept, its folder made; a file that is not the known firmware
        // refused, before anything is sent.
        let kept = d.join("config/plenka/v600-firmware.bin");
        keep_firmware(&Firmware::unchecked(vec![1; 16]), &kept).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), [1; 16]);
        let e = format!("{:#}", read_firmware(&kept).err().unwrap());
        assert!(e.contains("not a V600 firmware: 16 bytes"), "{e}");
        let some = MockTransport::new(vec![Step::Write(vec![0x1B, 3]), Step::Read(vec![0x28, 0])]);
        assert!(open(some, &kept, &crate::progress::Stderr).is_err());
        assert!(keep_firmware(&Firmware::unchecked(vec![1]), &kept.join("under-a-file")).is_err());
    }

    #[test]
    fn carriages_left_away_stop_everything() {
        use plenka_drivers::transport::mock::{MockTransport, Step};
        let (w, r) = (|b: &[u8]| Step::Write(b.to_vec()), |b: &[u8]| Step::Read(b.to_vec()));
        let script = |at: [u8; 4]| {
            MockTransport::new(vec![
                w(&[0x1B, 3]), r(&[0x18, 1]),
                w(&[0x1E, 0xE1]), r(&[6]), w(&[0x0B, 0, 0x64, 0x65, 0, 0]), r(&[6]), w(&[0x1B, 0x40]), r(&[6]),
                w(&[0x1E, 0xA1]), r(&[3]), w(&[0x1E, 0x65]), r(&[0]), w(&[0x1E, 0x86]), r(&at),
            ])
        };
        let open = |at| open(script(at), Path::new("unused"), &crate::progress::Stderr).err().map(|e| e.to_string());
        assert_eq!(open([0; 4]), None);
        assert!(open([0x96, 5, 0x30, 7]).unwrap().contains("off and on"));
    }

    #[test]
    fn what_it_refuses_as_a_scanner() {
        let mut s = V600(Flat::default());
        let e = s.scan_image(&request(0, None), &mut |_, _| true).unwrap_err().to_string();
        assert!(e.contains("a resolution of 0 dpi"), "{e}");
        assert!(s.0.0.is_empty(), "nothing was asked of it");
        assert!(Scanner::check(&s, &request(9600, Some((1.5, 1.0, 1.0, 1.4))), false).is_err());
        assert!(Scanner::check(&s, &request(3200, Some((1.5, 1.0, 1.0, 1.4))), true).is_ok());
        assert!(s.take_times().is_empty());
    }
}
