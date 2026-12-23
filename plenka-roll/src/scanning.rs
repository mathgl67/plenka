// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Scanning: previews, frame detection, scans with or without infrared.

use crate::convert::{contact_name, convert_roll, infrared_defects, recipe_outputs, report_dirt, Dirt, Output, RollFrame};
use crate::recipes::Recipes;
use crate::signatures::{Signatures, Signing};
use crate::device::{select, session};
use crate::files::{frame_number, ir_path, prefix_dir, roll_file, roll_prefix, scanned_frames};
use crate::imageops::{plane, reduce, to_gray};
use crate::output::{write_annotated, write_scan, write_tiff};
use crate::tiff::Compression;
use crate::settings::{AreaMm, ConvertArgs, DetectArgs, Experiments, FilmArg, FilmSourceArg, FirstArg, GammaArg, ModeArg, ScanArgs, RollFilm, ScanFramesArgs, SourceArg};
use crate::settings_file::{SettingsFile, FILE_NAME, FILM};
use crate::perf;
use crate::progress::{Cancelled, Event, Report};
use crate::tiff;
use anyhow::{bail, Context, Result};
use plenka_drivers::esci::job::{ColorFormat, FilmType, Image, ScanRequest, Source};
use plenka_drivers::{CommandSet, Scanner};
use std::path::{Path, PathBuf};
use plenka_filmscan::frames::Fit;
use std::time::{Duration, Instant};

/// Per-channel median of the opaque holder in a color preview: pixels
/// outside every strip that let almost no light through.
pub fn holder_black(preview: &Image, det: &plenka_filmscan::frames::Detection) -> Option<[f32; 3]> {
    if preview.color.samples_per_pixel() != 3 {
        return None;
    }
    let planes: Vec<Vec<f32>> = (0..3).map(|c| plane(preview, c)).collect();
    let w = preview.width as usize;
    let inside = |x: usize, y: usize| det.strips.iter().any(|r| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height);
    let idx: Vec<usize> = (0..planes[0].len())
        .filter(|&i| !inside(i % w, i / w) && (planes[0][i] + planes[1][i] + planes[2][i]) / 3.0 < 0.005)
        .collect();
    if idx.len() < 100 {
        return None;
    }
    Some(std::array::from_fn(|c| {
        let mut v: Vec<f32> = idx.iter().map(|&i| planes[c][i]).collect();
        let k = v.len() / 2;
        *v.select_nth_unstable_by(k, |a, b| a.total_cmp(b)).1
    }))
}

/// A transfer progress callback: reports the transfer at most every
/// `every` and when a pass is complete (then calls `done`), and cancels
/// the scan when `r` is cancelled.
fn throttled<'a>(r: &'a dyn Report, every: Duration, mut done: impl FnMut() + 'a) -> impl FnMut(u64, u64) -> bool + 'a {
    let mut last = Instant::now();
    move |got, total| {
        if last.elapsed() > every || got >= total {
            last = Instant::now();
            r.event(Event::Transfer { got, total });
            if got >= total {
                done();
            }
        }
        !r.cancelled()
    }
}

/// Time `f`, a scan of frame `frame` (index in the roll), with what the
/// driver says of its passes: the visible one, then the infrared one.
fn timed_scan<T>(s: &mut dyn Scanner, frame: Option<usize>, f: impl FnOnce(&mut dyn Scanner) -> Result<T>) -> Result<T> {
    let job = perf::job("scan", frame);
    let result = f(s);
    job.outcome(&result);
    for (pass, t) in s.take_times().into_iter().enumerate() {
        let names = if pass == 0 { ["setup", "wait", "transfer", "host"] } else { ["ir-setup", "ir-wait", "ir-transfer", "ir-host"] };
        for (name, took) in names.into_iter().zip([t.setup, t.wait, t.transfer, t.host]) {
            perf::measured(name, took, 0);
        }
    }
    result
}

/// Scan with infrared to `output`; `ir`: the infrared pass' depth, and
/// whether it is Epson's "ICE Lite".
pub fn scan_ice(s: &mut dyn Scanner, req: &ScanRequest, ir: (u8, bool), output: &std::path::Path, c: Compression, r: &dyn Report) -> Result<()> {
    let (ir_depth, lite) = ir;
    let ir_color = ModeArg::Gray.format(ir_depth);
    let start = Instant::now();
    let mut pass = 0;
    let mut progress = throttled(r, Duration::from_millis(500), || {
        pass += 1;
        r.line(format!("  pass {pass} done at {:.0} s", start.elapsed().as_secs_f64()));
    });
    let (rgb, ir) = timed_scan(s, None, |s| Ok(s.scan_ice(req, ir_color, lite, &mut progress)?.ok_or(Cancelled)?))?;
    write_scan(&rgb, &tiff::ScanMeta::default(), c, output)?;
    let irp = ir_path(output);
    write_scan(&ir, &tiff::ScanMeta::default(), c, &irp)?;
    r.line(format!(
        "{} x {} px + infrared {} x {} in {:.0} s -> {}, {}",
        rgb.width,
        rgb.height,
        ir.width,
        ir.height,
        start.elapsed().as_secs_f64(),
        output.display(),
        irp.display()
    ));
    Ok(())
}

fn detect_options(a: &DetectArgs) -> plenka_filmscan::frames::Options {
    plenka_filmscan::frames::Options {
        film: match a.film {
            FilmArg::Bw | FilmArg::Color => plenka_filmscan::frames::Film::Negative,
            FilmArg::Slide => plenka_filmscan::frames::Film::Positive,
        },
        margin_mm: a.margin,
        min_frame_mm: a.min_frame,
        frame_size: a.frame_size,
        ..Default::default()
    }
}

pub fn frames_in(img: &Image, a: &DetectArgs) -> plenka_filmscan::frames::Detection {
    plenka_filmscan::frames::detect(&to_gray(img), &detect_options(a))
}

/// The strips and frames found, in mm, one line each (`plenka frames`).
pub fn frame_lines(det: &plenka_filmscan::frames::Detection, dpi: f64) -> Vec<String> {
    let strips = det.strips.iter().enumerate().map(|(i, s)| {
        let (l, t, w, h) = s.to_mm(dpi);
        format!("strip {}: {l:.1},{t:.1},{w:.1},{h:.1} mm  (film base {:.3})", i + 1, det.base_levels[i])
    });
    let frames = det.frames.iter().zip(&det.fits).enumerate().map(|(i, (f, fit))| {
        let (l, t, w, h) = f.to_mm(dpi);
        let how = match fit {
            Fit::Found => "",
            Fit::Split => ", split from a longer run",
            Fit::Blank => ", blank: no picture there",
        };
        format!("frame {}: --area {l:.1},{t:.1},{w:.1},{h:.1}   ({w:.1} x {h:.1} mm{how})", i + 1)
    });
    strips.chain(frames).collect()
}

pub fn scan(s: &mut dyn Scanner, req: &ScanRequest, output: &std::path::Path, c: Compression, r: &dyn Report) -> Result<()> {
    let start = Instant::now();
    let mut progress = throttled(r, Duration::from_millis(250), || {});
    r.line(format!("Scanning {:?} {:?} at {} dpi...", req.source, req.color, req.resolution));
    let image = timed_scan(s, None, |s| Ok(s.scan_image(req, &mut progress)?.ok_or(Cancelled)?))?;
    r.line(format!("Got {} x {} px in {:.1} s", image.width, image.height, start.elapsed().as_secs_f64()));
    write_scan(&image, &tiff::ScanMeta::default(), c, output)?;
    r.line(format!("Saved {}", output.display()));
    Ok(())
}

/// What a scan asks of the film, checked before the scanner is opened.
pub fn check_scan_options(source: SourceArg, film: Option<FilmArg>, mode: ModeArg, ice: bool) -> Result<()> {
    if !ice {
        return Ok(());
    }
    if film == Some(FilmArg::Bw) {
        bail!("--ice does not work on silver B&W film (it blocks infrared too); use --dust");
    }
    if mode == ModeArg::Gray {
        bail!("--ice needs --mode color");
    }
    if source != SourceArg::Holder {
        bail!("--ice needs --source holder (Digital ICE works in the film holder area)");
    }
    Ok(())
}

/// What a scan asks of the scanner: a scanner plenka can drive, with a
/// transparency unit for film and Digital ICE for `--ice`.
pub fn check_scanner(model: Option<&plenka_drivers::Model>, source: SourceArg, ice: bool) -> Result<()> {
    let Some(m) = model.filter(|m| matches!(m.command_set, CommandSet::Esci | CommandSet::HostBase | CommandSet::OpticFilm)) else {
        bail!("scanning is only implemented for ESC/I scanners, the V600 and Plustek's OpticFilm 135, 135i and 8200i so far");
    };
    if m.command_set != CommandSet::Esci && source != SourceArg::Holder {
        bail!("plenka scans only film in the holder with the {} (--source holder)", m.name);
    }
    if source != SourceArg::Flatbed && !m.has_tpu {
        bail!("the {} has no transparency unit for film", m.name);
    }
    if ice && !m.has_ice {
        bail!("the {} has no infrared light, which --ice needs; use --dust", m.name);
    }
    Ok(())
}

/// What a request asks of the scanner's model, before it is opened.
fn check_request(model: Option<&plenka_drivers::Model>, req: &ScanRequest, ice: bool) -> Result<()> {
    if model.is_some_and(|m| m.command_set == CommandSet::HostBase) {
        crate::v600::check(req, ice)?;
    }
    if let Some(film) = model.and_then(crate::plustek::of) {
        crate::plustek::check(film, req, ice)?;
    }
    Ok(())
}

/// The same for `scan-frames`: its preview, and a frame anywhere.
fn check_frames_request(model: Option<&plenka_drivers::Model>, a: &ScanFramesArgs) -> Result<()> {
    check_scanner(model, a.source.source(), a.ice)?;
    check_request(model, &preview_request(a), false)?;
    let probe = model.and_then(crate::plustek::of).map_or((40.0, 40.0, 24.0, 36.0), crate::plustek::a_frame);
    check_request(model, &frame_request(a, probe), a.ice)
}

/// Whether the scanner can scan every one of `areas`: told before the first
/// rather than in the middle of the roll.
pub fn check_areas(s: &dyn Scanner, a: &ScanFramesArgs, areas: &[AreaMm]) -> Result<()> {
    for (i, &area) in areas.iter().enumerate() {
        s.check(&frame_request(a, area), a.ice).with_context(|| format!("frame {} of {}", i + 1, areas.len()))?;
    }
    Ok(())
}

/// `plenka scan`; `x` comes from `plenka dev scan`.
pub fn scan_command(a: &ScanArgs, x: &Experiments, r: &dyn Report) -> Result<()> {
    check_scan_options(a.source, a.film, a.mode, a.ice)?;
    let scanner = select(a.device.get(), r)?;
    scan_on(scanner.model, || session(&scanner, r), a, x, r)
}

/// [`scan_command`] on the scanner `model`, which `open` opens once checked.
fn scan_on(model: Option<&plenka_drivers::Model>, open: impl FnOnce() -> Result<Box<dyn Scanner>>, a: &ScanArgs, x: &Experiments, r: &dyn Report) -> Result<()> {
    check_scanner(model, a.source, a.ice)?;
    let focus = match (a.focus, model) {
        (Some(_), Some(m)) if !m.has_focus => {
            r.line(format!(
                "warning: the {} has no focus command; --focus is ignored. On the scanners with a \
                 second film area (V700 to V850, 4990), focus follows the source: --source holder \
                 focuses on the holders (2.5 mm), --source glass on the glass (0.0 mm).",
                m.name
            ));
            None
        }
        (f, _) => f,
    };
    let req = scan_request(a, focus, x);
    check_request(model, &req, a.ice)?;
    if a.ice {
        return scan_ice(open()?.as_mut(), &req, (a.ir_depth, x.ice_lite), &a.output, a.compression, r);
    }
    scan(open()?.as_mut(), &req, &a.output, a.compression, r)
}

pub fn scan_request(a: &ScanArgs, focus: Option<f64>, x: &Experiments) -> ScanRequest {
    let ScanArgs { resolution, source, mode, depth, area, gamma, film, samples, .. } = a;
    ScanRequest {
        source: match *source {
            SourceArg::Flatbed => Source::Flatbed,
            SourceArg::Holder => Source::Transparency,
            SourceArg::Glass => Source::TransparencyArea2,
        },
        color: mode.format(*depth),
        resolution: *resolution,
        area: area.map(|(l, t, w, h)| (l / 25.4, t / 25.4, w / 25.4, h / 25.4)),
        gamma: gamma.unwrap_or(if *source == SourceArg::Flatbed { GammaArg::G18 } else { GammaArg::Linear }).code(),
        film_type: film.map_or(FilmType::Positive, |f| f.film_type()),
        focus,
        scanning_mode: x.scan_mode,
        table_gain: x.table_gain,
        block_lines: x.block_lines,
        ice_rgb_plain: x.ice_rgb_option == Some(1),
        samples: *samples,
        ..Default::default()
    }
}

/// `plenka scan-frames`: preview the holder, find the frames, scan each one
/// and with `--convert` turn them into positives as one roll.
pub fn scan_frames(a: ScanFramesArgs, recipes: &Recipes, signatures: &Signatures, r: &dyn Report) -> Result<()> {
    if a.convert && a.gamma != GammaArg::Linear {
        bail!("--convert needs linear scans: --gamma 1.0");
    }
    if a.convert {
        recipes.chosen(&a.convert_args.export)?;
    }
    check_scan_options(a.source.source(), Some(a.detect.film), a.mode, a.ice)?;
    let scanner = select(a.device.get(), r)?;
    check_frames_request(scanner.model, &a)?;
    scan_frames_with(session(&scanner, r)?.as_mut(), &a, scanner.model.map(|m| m.name), recipes, signatures, r)?;
    Ok(())
}

/// A session with a scanner, and its model's name.
pub type Session = (Box<dyn Scanner>, Option<&'static str>);

/// Open the scanner for `a`, film in the holder or on the glass, as
/// `scan-frames` does; its notes go to `r`.
pub fn open_for(a: &ScanFramesArgs, r: &dyn Report) -> Result<Session> {
    let scanner = select(a.device.get(), r)?;
    check_frames_request(scanner.model, a)?;
    Ok((session(&scanner, r)?, scanner.model.map(|m| m.name)))
}

/// `scan-frames`' settings from its options, as the command line reads
/// them (the defaults for what is not given).
pub fn scan_frames_args(options: &[&str]) -> Result<ScanFramesArgs> {
    #[derive(clap::Parser)]
    struct Options {
        #[command(flatten)]
        args: ScanFramesArgs,
    }
    use clap::Parser;
    Options::try_parse_from(std::iter::once("scan-frames").chain(options.iter().copied())).map(|o| o.args).map_err(|e| anyhow::anyhow!("{}", e.to_string().trim()))
}

/// The resolution frames are found at: a finer preview is reduced to it.
pub const DETECTION_DPI: u32 = 100;

/// The film area `scan-frames` scans: the holder's or the glass'.
fn film_source(a: &ScanFramesArgs) -> Source {
    match a.source {
        FilmSourceArg::Holder => Source::Transparency,
        FilmSourceArg::Glass => Source::TransparencyArea2,
    }
}

/// The preview of the film area (holder or glass) for `scan-frames`.
pub fn preview_request(a: &ScanFramesArgs) -> ScanRequest {
    ScanRequest {
        source: film_source(a),
        color: if a.detect.film != FilmArg::Bw { ColorFormat::Rgb48 } else { ColorFormat::Gray16 },
        resolution: a.preview_resolution,
        gamma: plenka_drivers::esci::job::gamma::LINEAR,
        film_type: a.detect.film.film_type(),
        ..Default::default()
    }
}

/// The scan of one frame found at `area_mm` (left, top, width, height).
pub fn frame_request(a: &ScanFramesArgs, (l, t, w, h): AreaMm) -> ScanRequest {
    ScanRequest {
        source: film_source(a),
        color: a.mode.format(a.depth),
        resolution: a.resolution,
        area: Some((l / 25.4, t / 25.4, w / 25.4, h / 25.4)),
        gamma: a.gamma.code(),
        film_type: a.detect.film.film_type(),
        samples: a.samples,
        ..Default::default()
    }
}

/// The preview of a batch of `scan-frames`: the scan of the holder, the
/// frames found on it, and the holder's black level.
pub struct Preview {
    pub image: Image,
    /// Found at [`DETECTION_DPI`], in its pixels.
    pub detection: plenka_filmscan::frames::Detection,
    /// Measured on the holder (color film, slides), when `--black` is not given.
    pub black: Option<[f32; 3]>,
    /// Where the preview and its annotated copy were written.
    pub path: PathBuf,
    pub annotated: PathBuf,
}

impl Preview {
    /// The frames found, in mm (left, top, width, height) in the holder.
    pub fn areas_mm(&self) -> Vec<AreaMm> {
        let dpi = self.image.resolution.min(DETECTION_DPI) as f64;
        self.detection.frames.iter().map(|f| f.to_mm(dpi)).collect()
    }
}

/// Scan the preview of a batch (`batch`: the suffix of its files, empty
/// for the first), write it with its annotated copy, and find the frames.
pub fn preview(s: &mut dyn Scanner, a: &ScanFramesArgs, prefix: &str, batch: &str, r: &dyn Report) -> Result<Preview> {
    r.line(format!("Preview at {} dpi...", a.preview_resolution));
    let image = timed_scan(s, None, |s| Ok(s.scan_image(&preview_request(a), &mut |_, _| !r.cancelled())?.ok_or(Cancelled)?))?;
    let path = roll_file(prefix, &format!("preview{batch}.tiff"));
    write_tiff(&image, &path)?;
    // Detection is tuned for 100 dpi: a finer preview is reduced for it.
    let reduced;
    let small = if image.resolution > DETECTION_DPI {
        reduced = reduce(&image, image.resolution / DETECTION_DPI);
        &reduced
    } else {
        &image
    };
    let detection = match s.windows() {
        Some(open) => plenka_filmscan::frames::windows(&to_gray(small), &plenka_filmscan::frames::Options { open, ..detect_options(&a.detect) }),
        None => frames_in(small, &a.detect),
    };
    frame_lines(&detection, small.resolution as f64).into_iter().for_each(|l| r.line(l));
    let annotated = roll_file(prefix, &format!("preview{batch}-frames.tiff"));
    write_annotated(small, &detection, &annotated)?;
    // On the glass, no opaque holder reads the scanner's black.
    let holder = a.source == FilmSourceArg::Holder;
    let black = if holder && a.detect.film != FilmArg::Bw && a.convert_args.black.is_none() { holder_black(small, &detection) } else { None };
    if let Some(b) = black {
        r.line(format!("black level from the holder: {:.4},{:.4},{:.4}", b[0], b[1], b[2]));
    }
    Ok(Preview { image, detection, black, path, annotated })
}

/// A frame scanned by [`scan_batch`], its files written.
pub struct ScannedFrame {
    /// Its number on the roll.
    pub number: u32,
    pub path: PathBuf,
    /// Its infrared pass (`--ice`).
    pub ir: Option<PathBuf>,
    /// The infrared defects found, and how dusty that makes the frame.
    pub mask: Option<Vec<u8>>,
    pub dirt: Option<Dirt>,
}

/// Where a batch is, by the frame's place in it.
pub enum BatchStep {
    /// The scanner starts on a frame.
    Begins(usize),
    /// A frame's files are written, its dust measured: most often while the
    /// next one is being scanned.
    Written(usize, ScannedFrame),
}

/// Scan the frame at `area` with its infrared pass (`--ice`).
fn scan_passes(s: &mut dyn Scanner, a: &ScanFramesArgs, area: AreaMm, path: &Path, r: &dyn Report, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<(Image, Option<Image>)> {
    let req = frame_request(a, area);
    let start = Instant::now();
    let (img, ir) = timed_scan(s, frame_number(path, 0).checked_sub(1).map(|n| n as usize), |s| {
        let scanned = if a.ice {
            s.scan_ice(&req, ModeArg::Gray.format(a.ir_depth), false, progress)?.map(|(img, ir)| (img, Some(ir)))
        } else {
            s.scan_image(&req, progress)?.map(|img| (img, None))
        };
        Ok(scanned.ok_or(Cancelled)?)
    })?;
    r.line(format!("  {} x {} px in {:.0} s -> {}", img.width, img.height, start.elapsed().as_secs_f64(), path.display()));
    Ok((img, ir))
}

/// The report of the work done behind the scan: nothing told, never
/// stopped, so that a frame scanned is always kept whole.
struct Behind;

impl Report for Behind {
    fn event(&self, _: Event<'_>) {}
}

/// Write a frame scanned at `area` to `path`, with its infrared pass, and
/// measure its dust.
fn finish_frame(img: Image, ir: Option<Image>, area: AreaMm, path: &Path, scanner: Option<&str>, conv: &ConvertArgs) -> Result<ScannedFrame> {
    let px = img.width as usize * img.height as usize;
    let number = frame_number(path, 0);
    let job = perf::job("scan-write", number.checked_sub(1).map(|n| n as usize));
    job.pixels(px);
    let result = (|| {
        // Where the frame lies in the holder: frames of one strip share
        // their left edge, which is how the contact sheet finds the strips.
        let meta = tiff::ScanMeta {
            scanner: scanner.map(str::to_string),
            date: Some(tiff::exif_date(std::time::SystemTime::now())),
            position_mm: Some((area.0, area.1)),
        };
        let write = |img: &Image, meta: &tiff::ScanMeta, path: &Path| perf::timed("write-scan", px, || write_scan(img, meta, conv.compression, path)).with_context(|| format!("write {}", path.display()));
        write(&img, &meta, path)?;
        let mut frame = ScannedFrame { number, path: path.to_path_buf(), ir: None, mask: None, dirt: None };
        if let Some(ir) = &ir {
            let irp = ir_path(path);
            write(ir, &tiff::ScanMeta::default(), &irp)?;
            let _t = perf::stage("ice-detect", px);
            let planes: Vec<Vec<f32>> = (0..3).map(|c| plane(&img, c)).collect();
            let rep = infrared_defects(&img, &planes, ir, conv, &Behind)?;
            let d = Dirt::Infrared(rep.defect_pixels as f64 * 100.0 / px as f64);
            (frame.ir, frame.mask, frame.dirt) = (Some(irp), Some(rep.mask), Some(d));
        }
        Ok(frame)
    })();
    job.outcome(&result);
    result
}

/// Scan `frames`, each an area (mm in the holder) and its file (its number
/// on the roll is in the name: `NN.tiff`, `<roll>-NN.tiff`), with their
/// infrared passes and their dust measured (`--ice`; `conv` for the
/// thresholds). `scanner`: the model name recorded in the TIFFs.
///
/// A frame's files are written while the scanner goes on with the next
/// one: at most one frame is behind, so that two at most are in memory.
/// `step` is told where the batch is, on the caller's thread and in the
/// frames' order. When `r` stops the batch ([`Cancelled`]) or the scanner
/// fails, the frame behind is still written; when a frame cannot be
/// written, the scan stops.
pub fn scan_batch(s: &mut dyn Scanner, a: &ScanFramesArgs, frames: &[(AreaMm, PathBuf)], scanner: Option<&str>, conv: &ConvertArgs, r: &dyn Report, step: &mut dyn FnMut(BatchStep)) -> Result<()> {
    type Writing<'s> = Option<(usize, std::thread::ScopedJoinHandle<'s, Result<ScannedFrame>>)>;
    // Wait for the frame behind and tell it.
    let settle = |behind: &mut Writing<'_>, step: &mut dyn FnMut(BatchStep)| -> Result<()> {
        let Some((i, writing)) = behind.take() else { return Ok(()) };
        let frame = writing.join().unwrap_or_else(|p| std::panic::resume_unwind(p))?;
        if let Some(d) = &frame.dirt {
            let warn = if d.too_much(conv) { "  <- dusty: clean the film and scan this frame again" } else { "" };
            // Named: the next frame's lines have begun.
            r.line(format!("  {}: dust: {}{warn}", frame.path.display(), d.describe()));
        }
        step(BatchStep::Written(i, frame));
        Ok(())
    };
    std::thread::scope(|scope| {
        let mut behind: Writing<'_> = None;
        for (i, (area, path)) in frames.iter().enumerate() {
            step(BatchStep::Begins(i));
            let mut transfer = throttled(r, Duration::from_millis(500), || {});
            let mut failed = None;
            let scanned = scan_passes(s, a, *area, path, r, &mut |got, total| {
                if behind.as_ref().is_some_and(|(_, w)| w.is_finished())
                    && let Err(e) = settle(&mut behind, step)
                {
                    failed = Some(e);
                    return false;
                }
                transfer(got, total)
            });
            // A frame that could not be written tells more than the scan
            // it stopped.
            let (img, ir) = match (scanned, failed.map_or_else(|| settle(&mut behind, step), Err)) {
                (Ok(images), Ok(())) => images,
                (Err(e), Ok(())) | (Ok(_), Err(e)) => return Err(e),
                (Err(e), Err(unwritten)) => {
                    if e.downcast_ref::<Cancelled>().is_none() {
                        r.line(format!("{e:#}"));
                    }
                    return Err(unwritten);
                }
            };
            behind = Some((i, scope.spawn(move || finish_frame(img, ir, *area, path, scanner, conv))));
        }
        settle(&mut behind, step)
    })
}

/// Slides are recorded in the roll's settings, so that `convert` and the
/// interface do not invert them: in a roll's own folder (`-o dir/`), as
/// elsewhere other rolls may lie next to the scans.
fn keep_film(a: &ScanFramesArgs, prefix: &str, r: &dyn Report) -> Result<()> {
    let dir = prefix_dir(prefix);
    if !(a.output.ends_with(['/', '\\']) || std::path::Path::new(&a.output).is_dir()) {
        r.line("note: to convert these slides later, give `convert` --film slide".to_string());
        return Ok(());
    }
    let path = dir.join(FILE_NAME);
    let text = if path.exists() { std::fs::read_to_string(&path)? } else { String::new() };
    if SettingsFile::parse(&text, &path.display().to_string())?.roll.contains_key(FILM) {
        return Ok(());
    }
    // First, before any table; the rest of the file as it is.
    std::fs::write(&path, format!("{FILM} = \"slide\"\n{text}")).with_context(|| format!("write {}", path.display()))?;
    r.line(format!("Slides: recorded in {}", path.display()));
    Ok(())
}

/// The outputs of each frame of the roll in `prefix`, by number: the
/// earlier batches' (`earlier`, those before `first`) and this one's
/// `count` frames from `first`, by the roll's recipes (`--export`, else the
/// default ones) into their folders of the roll; the contact sheet at its
/// root when asked.
fn roll_outputs(prefix: &str, earlier: &[(u32, PathBuf)], first: u32, count: usize, (recipes, signatures): (&Recipes, &Signatures), conv: &mut ConvertArgs) -> Result<std::collections::BTreeMap<u32, Vec<Output>>> {
    let frame_path = |n: u32| roll_file(prefix, &format!("{n:02}.tiff"));
    let base = prefix_dir(prefix);
    let roll = crate::roll::Roll::find(conv.roll.as_deref(), &frame_path(first))?;
    let chosen = recipes.chosen(&conv.export)?;
    if conv.contact_sheet && conv.contact.is_none() {
        conv.contact = Some(base.join(contact_name(&roll, &frame_path(first))));
    }
    let all: Vec<(u32, PathBuf)> = earlier.iter().filter(|(n, _)| *n < first).cloned().chain((0..count as u32).map(|i| (first + i, frame_path(first + i)))).collect();
    let numbered: Vec<(u32, &Path)> = all.iter().map(|(n, p)| (*n, p.as_path())).collect();
    let outputs = recipe_outputs(&numbered, &base, &chosen, conv, &Default::default(), &roll, signatures)?;
    // The signatures' files read once here: a missing one told before the
    // scans.
    Signing::load(outputs.iter().flatten().filter_map(|o| o.signature.as_ref()))?;
    Ok(all.iter().map(|(n, _)| *n).zip(outputs).collect())
}

/// The `plenka scan` command that scans the frame at `area` (mm) again
/// into `out`, as `scan-frames` scanned it.
fn rescan_command(a: &ScanFramesArgs, area: AreaMm, out: &Path) -> String {
    ScanArgs {
        device: a.device.clone(),
        output: out.to_path_buf(),
        resolution: a.resolution,
        source: SourceArg::Holder,
        mode: a.mode,
        depth: a.depth,
        area: Some(area),
        // Linear is the default for the holder.
        gamma: Some(a.gamma).filter(|&g| g != GammaArg::Linear),
        film: Some(a.detect.film),
        focus: None,
        ice: a.ice,
        ir_depth: a.ir_depth,
        samples: a.samples,
        compression: a.convert_args.compression,
    }
    .command_line()
}

/// `scan-frames` on an open scanner, options already checked: [`preview`],
/// then [`scan_frame`] for each frame found, then the conversion
/// (`--convert`). `scanner`: its model name, recorded in each frame's
/// TIFF. Returns the dusty-frame measures it reported; [`Cancelled`] when
/// `r` stops it.
pub fn scan_frames_with(s: &mut dyn Scanner, a: &ScanFramesArgs, scanner: Option<&str>, recipes: &Recipes, signatures: &Signatures, r: &dyn Report) -> Result<Vec<(usize, String, Dirt)>> {
    let prefix = &roll_prefix(&a.output)?;
    let detect = &a.detect;
    // A roll in several batches: this one's frames are numbered on from
    // `first`, and its preview gets that number.
    let earlier = scanned_frames(prefix);
    let first = match a.first {
        FirstArg::Number(n) => n,
        FirstArg::Next => earlier.last().map_or(1, |(n, _)| n + 1),
    };
    let batch = if first > 1 { format!("-{first:02}") } else { String::new() };
    let frame_path = |n: u32| roll_file(prefix, &format!("{n:02}.tiff"));
    let preview = preview(s, a, prefix, &batch, r)?;
    if preview.detection.frames.is_empty() {
        bail!("no frames found; check {}", preview.annotated.display());
    }
    let mut conv = a.convert_args.clone();
    conv.frame_size = detect.frame_size;
    conv.film = detect.film.roll();
    conv.black = conv.black.or(preview.black);
    if a.dry_run {
        return Ok(Vec::new());
    }
    let areas = preview.areas_mm();
    check_areas(s, a, &areas)?;
    // A scan is never overwritten: a second batch must say where it goes.
    if let Some(p) = (0..areas.len() as u32).map(|i| frame_path(first + i)).find(|p| p.exists()) {
        bail!("{} already exists: for the next batch of the roll use --first next (or a number), or remove the old scans", p.display());
    }
    if conv.film == RollFilm::Slide {
        keep_film(a, prefix, r)?;
    }
    if first > 1 {
        r.line(format!("Frames {first} to {} of the roll", first + areas.len() as u32 - 1));
    }
    // With --convert, the roll is converted whole, the earlier batches
    // too, by its recipes (--export, else the default ones) into their
    // folders of the roll (the names checked first).
    let names = if a.convert { roll_outputs(prefix, &earlier, first, areas.len(), (recipes, signatures), &mut conv)? } else { Default::default() };
    let positive = |n: u32| names[&n].clone();
    let mut scanned: Vec<RollFrame> = Vec::new();
    if a.convert {
        for (n, input) in earlier.into_iter().filter(|(n, _)| *n < first) {
            let ir = Some(ir_path(&input)).filter(|p| p.exists());
            scanned.push(RollFrame { outputs: positive(n), input, ir, mask: None, args: None });
        }
    }
    // How dusty each frame is (infrared, measured right after its scan),
    // and the command that scans it again.
    let mut dirt: Vec<(usize, String, Dirt)> = Vec::new();
    let mut rescan: Vec<String> = Vec::new();
    let frames: Vec<(AreaMm, PathBuf)> = areas.iter().enumerate().map(|(i, &area)| (area, frame_path(first + i as u32))).collect();
    // Cancelled: the frames scanned so far are kept, a next batch goes on
    // after them.
    scan_batch(s, a, &frames, scanner, &conv, r, &mut |step| match step {
        BatchStep::Begins(i) => {
            let ((l, t, w, h), out) = &frames[i];
            rescan.push(rescan_command(a, (*l, *t, *w, *h), out));
            r.line(format!("Frame {} ({} of {}): {w:.1} x {h:.1} mm at {} dpi", first + i as u32, i + 1, frames.len(), a.resolution));
        }
        BatchStep::Written(i, frame) => {
            let n = first + i as u32;
            if let Some(d) = frame.dirt {
                dirt.push((n as usize - 1, frame.path.display().to_string(), d));
            }
            if a.convert {
                // The defects found: the conversion repairs without detecting again.
                scanned.push(RollFrame { ir: frame.ir, outputs: positive(n), input: frame.path, mask: frame.mask, args: None });
            }
        }
    })?;
    if a.convert {
        // Infrared dirt is already measured; the conversion adds B&W dust.
        let measured = convert_roll(&scanned, &conv, r)?;
        for (i, d) in measured.into_iter().enumerate() {
            if let Some(d @ Dirt::Specks(_)) = d {
                let n = frame_number(&scanned[i].input, i);
                dirt.push((n as usize - 1, scanned[i].input.display().to_string(), d));
            }
        }
    }
    // `dirt` is by frame number - 1; `rescan` holds this batch's commands.
    report_dirt(&dirt, &conv, &|i| (i + 1).checked_sub(first as usize).and_then(|k| rescan.get(k)).cloned(), r);
    Ok(dirt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use plenka_drivers::esci::Esci;
    use crate::progress::Stderr;
    use crate::testutil::tmp_dir;
    use clap::Parser;
    use plenka_drivers::transport::mock::{scan_ice_script, scan_image_script, v850_identity, MockTransport};

    /// What `scan-frames` and `scan` refuse before looking for a scanner;
    /// frames told as split or blank.
    #[test]
    fn refused_before_the_scanner_is_looked_for() {
        let r = &crate::progress::Stderr;
        let e = scan_frames(scan_frames_args(&["--convert", "--gamma", "1.8"]), &Recipes::default(), &Signatures::default(), r).unwrap_err();
        assert!(e.to_string().contains("--convert needs linear scans"), "{e}");
        let e = scan_frames(scan_frames_args(&["--ice", "--film", "bw"]), &Recipes::default(), &Signatures::default(), r).unwrap_err();
        assert!(e.to_string().contains("silver B&W"), "{e}");
        let scan = crate::testcli::Scan::try_parse_from(["plenka", "--ice", "--mode", "gray", "-o", "x.tiff"]).unwrap().args;
        assert!(scan_command(&scan, &Experiments::default(), r).unwrap_err().to_string().contains("--mode color"));

        let rect = |x| plenka_filmscan::frames::Rect { x, y: 0, width: 100, height: 70 };
        let det = plenka_filmscan::frames::Detection { strips: vec![rect(0)], frames: vec![rect(0), rect(100)], fits: vec![Fit::Split, Fit::Blank], base_levels: vec![0.5] };
        let lines = frame_lines(&det, 100.0);
        assert!(lines[1].ends_with("split from a longer run)") && lines[2].ends_with("blank: no picture there)"), "{lines:?}");
        // Slides: dark film around the pictures; none on an empty preview.
        let img = Image { width: 50, height: 50, color: ColorFormat::Gray16, resolution: 100, data: vec![255; 50 * 50 * 2] };
        let detect = scan_frames_args(&["--film", "slide"]).detect;
        assert!(frames_in(&img, &detect).frames.is_empty());
    }

    fn scan_frames_args(extra: &[&str]) -> ScanFramesArgs {
        let a = crate::testcli::ScanFrames::try_parse_from([&["plenka"][..], extra].concat()).unwrap().args;
        let b = super::scan_frames_args(extra).unwrap();
        assert_eq!((a.output.as_str(), a.resolution, a.ice, a.detect.film == b.detect.film), (b.output.as_str(), b.resolution, b.ice, true));
        a
    }

    /// Film base per channel of the color negative.
    const BASE: [f32; 3] = [0.38, 0.26, 0.19];
    /// What the opaque holder reads.
    const HOLDER: f32 = 0.001;

    /// Transmission at (x, y) in 100 dpi pixels of the holder area: one
    /// strip of color negative at x 100..330, y 60..920, with two textured
    /// frames (rows 80..360 and 390..670, columns 110..320).
    fn holder(x: u32, y: u32, c: usize) -> f32 {
        if !(100..330).contains(&x) || !(60..920).contains(&y) {
            return HOLDER;
        }
        let in_frame = (110..320).contains(&x) && ((80..360).contains(&y) || (390..670).contains(&y));
        if !in_frame {
            return BASE[c];
        }
        let t = ((x * 7 + y * 13) % 17) as f32 / 17.0;
        BASE[c] * 10f32.powf(-(0.2 + 0.8 * t))
    }

    /// An RGB 16-bit image of `holder` at the pixels `x0.., y0..`.
    fn rgb48(x0: u32, y0: u32, w: u32, h: u32) -> Image {
        let mut data = Vec::new();
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                for c in 0..3 {
                    data.extend_from_slice(&((holder(x, y, c) * 65535.0).round() as u16).to_le_bytes());
                }
            }
        }
        Image { width: w, height: h, color: ColorFormat::Rgb48, resolution: 100, data }
    }

    #[test]
    fn scan_frames_with_infrared_then_convert() {
        let d = tmp_dir("scan-frames");
        let prefix = d.join("roll").display().to_string();
        std::fs::write(d.join(crate::roll::FILE_NAME), "number = \"2026-06\"\n").unwrap();
        let a = scan_frames_args(&["--film", "color", "--ice", "--convert", "--crop", "none", "--rotate", "0", "-r", "100", "-o", &prefix]);

        // The scanner sends the preview, then each frame found in it.
        let preview_req = preview_request(&a);
        let p = preview_req.to_parameters(&v850_identity()).unwrap();
        let preview = rgb48(0, 0, p.width, p.height);
        let mut script = scan_image_script(&preview_req, &preview.data, 1 << 16);
        let det = frames_in(&preview, &a.detect);
        assert_eq!(det.frames.len(), 2);
        let mut sizes = Vec::new();
        for (i, f) in det.frames.iter().enumerate() {
            let req = frame_request(&a, f.to_mm(100.0));
            let p = req.to_parameters(&v850_identity()).unwrap();
            let rgb = rgb48(p.x_offset, p.y_offset, p.width, p.height);
            // Infrared: clear film, and a 3 x 3 px speck on frame 1.
            let speck = |x: u32, y: u32| i == 0 && (40..43).contains(&x) && (50..53).contains(&y);
            let ir: Vec<u8> = (0..p.height).flat_map(|y| (0..p.width).map(move |x| if speck(x, y) { 20 } else { 230 })).collect();
            script.extend(scan_ice_script(&req, ColorFormat::Gray8, &rgb.data, &ir, 1 << 16));
            sizes.push((p.width, p.height));
        }

        let mut s = Esci::new(MockTransport::new(script));
        let dirt = scan_frames_with(&mut s, &a, Some("Perfection V850"), &Recipes::default(), &Signatures::default(), &crate::progress::Stderr).unwrap();
        assert!(s.into_inner().finished());

        // The infrared dirt was measured on each frame, the speck found.
        assert!(matches!(dirt[..], [(0, _, Dirt::Infrared(p1)), (1, _, Dirt::Infrared(p2))] if p1 > 0.0 && p2 == 0.0), "{dirt:?}");
        for name in ["preview", "preview-frames", "01", "01-ir", "02", "02-ir"] {
            assert!(d.join(format!("roll-{name}.tiff")).exists(), "{name}");
        }
        // Each raw frame records the scanner, the date and where it lies.
        for (i, f) in det.frames.iter().enumerate() {
            let meta = tiff::read_meta(&d.join(format!("roll-{:02}.tiff", i + 1))).unwrap();
            assert_eq!(meta.scanner.as_deref(), Some("Perfection V850"));
            assert!(meta.date.is_some());
            let ((x, y), (l, t, _, _)) = (meta.position_mm.unwrap(), f.to_mm(100.0));
            assert!((x - l).abs() < 1e-3 && (y - t).abs() < 1e-3, "{x},{y} vs {l},{t}");
        }
        for (i, &(w, h)) in sizes.iter().enumerate() {
            let pos = tiff::read(&d.join(format!("tiff/2026-06-{:02}.tiff", i + 1))).unwrap();
            assert_eq!((pos.width, pos.height, pos.color), (w, h, ColorFormat::Rgb48));
        }
    }

    /// What the mock scanner sends for `a`: the preview, then each frame
    /// found in it (no infrared).
    fn batch_script(a: &ScanFramesArgs) -> Vec<plenka_drivers::transport::mock::Step> {
        let preview_req = preview_request(a);
        let p = preview_req.to_parameters(&v850_identity()).unwrap();
        let preview = rgb48(0, 0, p.width, p.height);
        let mut script = scan_image_script(&preview_req, &preview.data, 1 << 16);
        for f in frames_in(&preview, &a.detect).frames {
            let req = frame_request(a, f.to_mm(100.0));
            let p = req.to_parameters(&v850_identity()).unwrap();
            script.extend(scan_image_script(&req, &rgb48(p.x_offset, p.y_offset, p.width, p.height).data, 1 << 16));
        }
        script
    }

    #[test]
    fn a_roll_in_two_batches() {
        // A roll's folder: the generic names.
        let d = tmp_dir("batches");
        let prefix = format!("{}/", d.display());
        std::fs::write(d.join(crate::roll::FILE_NAME), "number = \"r7\"\n").unwrap();
        let run = |extra: &[&str]| {
            let a = scan_frames_args(&[&["--film", "color", "-r", "100", "-o", &prefix][..], extra].concat());
            scan_frames_with(&mut Esci::new(MockTransport::new(batch_script(&a))), &a, None, &Recipes::default(), &Signatures::default(), &crate::progress::Stderr)
        };
        run(&[]).unwrap();
        assert_eq!(scanned_frames(&prefix).iter().map(|f| f.0).collect::<Vec<_>>(), [1, 2]);
        // A number that would overwrite the first batch: refused.
        let err = run(&["--first", "1"]).unwrap_err().to_string();
        assert!(err.contains("01.tiff already exists"), "{err}");
        // The same command again is the next batch: it goes on from 3,
        // keeps its own preview, and --convert takes the whole roll.
        run(&["--convert"]).unwrap();
        assert_eq!(scanned_frames(&prefix).iter().map(|f| f.0).collect::<Vec<_>>(), [1, 2, 3, 4]);
        for name in ["preview", "preview-03", "preview-03-frames", "tiff/r7-01", "tiff/r7-02", "tiff/r7-03", "tiff/r7-04"] {
            assert!(d.join(format!("{name}.tiff")).exists(), "{name}");
        }
        // A number works too, and is checked.
        assert!(run(&["--first", "4"]).unwrap_err().to_string().contains("04.tiff"));
        run(&["--first", "11", "--dry-run"]).unwrap();
        assert!(d.join("preview-11.tiff").exists());
        assert_eq!(crate::files::roll_scans(&d).len(), 4);
        assert!(crate::testcli::ScanFrames::try_parse_from(["plenka", "--first", "0"]).is_err());
    }

    /// `--convert` signs by the recipes that ask, `--signature none` does
    /// not; a signature whose picture is missing stops before the frames
    /// are scanned.
    #[test]
    fn a_batch_converted_is_signed() {
        use crate::signatures::Signature;
        let signed = Signature { text: "Proof".into(), size: 20.0, ..Signature::new("proof") };
        let gone = Signature { image: Some("gone.png".into()), ..Signature::new("gone") };
        let run = |name: &str, signature: &str, extra: &[&str]| {
            let d = tmp_dir(name);
            std::fs::write(d.join(crate::roll::FILE_NAME), "number = \"r7\"\n").unwrap();
            let prefix = format!("{}/", d.display());
            let a = scan_frames_args(&[&["--film", "color", "-r", "100", "--convert", "-o", &prefix][..], extra].concat());
            let mut recipes = Recipes::default();
            recipes.list[0].signature = Some(signature.into());
            let signatures = Signatures { list: vec![signed.clone(), gone.clone()], dir: d.to_path_buf() };
            let done = scan_frames_with(&mut Esci::new(MockTransport::new(batch_script(&a))), &a, None, &recipes, &signatures, &crate::progress::Stderr);
            (d, done)
        };
        let (with, done) = run("signed-batch", "proof", &[]);
        done.unwrap();
        let (without, done) = run("unsigned-batch", "proof", &["--signature", "none"]);
        done.unwrap();
        for n in ["01", "02"] {
            let read = |d: &Path, f: String| tiff::read(&d.join(f)).unwrap().data;
            assert_eq!(read(&with, format!("{n}.tiff")), read(&without, format!("{n}.tiff")), "the scans are the same");
            assert_ne!(read(&with, format!("tiff/r7-{n}.tiff")), read(&without, format!("tiff/r7-{n}.tiff")));
        }
        let (d, done) = run("signature-gone", "gone", &[]);
        let err = format!("{:#}", done.unwrap_err());
        assert!(err.contains("gone.png"), "{err}");
        assert!(d.join("preview.tiff").exists() && !d.join("01.tiff").exists());
    }

    /// Slides in a roll's own folder are recorded in its settings, the
    /// rest of the file as it was; a lone prefix writes no settings.
    #[test]
    fn slides_are_recorded_in_the_roll() {
        let d = tmp_dir("slide-film");
        let dir = d.join("roll");
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join(FILE_NAME);
        let keep = |output: String| {
            let a = scan_frames_args(&["--film", "slide", "-o", &output]);
            keep_film(&a, &roll_prefix(&a.output).unwrap(), &Stderr).unwrap();
        };
        keep(dir.join("lone").display().to_string());
        assert!(!file.exists());
        std::fs::write(&file, "# mine\nlocal = 0.2\n\n[frames.2]\nlocal = 0.1\n").unwrap();
        keep(format!("{}/", dir.display()));
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text, "film = \"slide\"\n# mine\nlocal = 0.2\n\n[frames.2]\nlocal = 0.1\n");
        keep(format!("{}/", dir.display()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }

    #[test]
    fn a_finer_preview_finds_the_same_frames() {
        let d = tmp_dir("scan-preview-200");
        let prefix = d.join("roll").display().to_string();
        let a = scan_frames_args(&["--film", "color", "--preview-resolution", "200", "-o", &prefix]);
        assert!(crate::testcli::ScanFrames::try_parse_from(["plenka", "--preview-resolution", "150"]).is_err());
        let req = preview_request(&a);
        assert_eq!(req.resolution, 200);
        let p = req.to_parameters(&v850_identity()).unwrap();
        // The 100 dpi holder, each pixel as 2 x 2.
        let coarse = rgb48(0, 0, p.width / 2, p.height / 2);
        let mut data = Vec::new();
        for y in 0..p.height {
            for x in 0..p.width {
                let i = (((y / 2).min(coarse.height - 1) * coarse.width + (x / 2).min(coarse.width - 1)) * 6) as usize;
                data.extend_from_slice(&coarse.data[i..i + 6]);
            }
        }
        let mut s = Esci::new(MockTransport::new(scan_image_script(&req, &data, 1 << 16)));
        let preview = preview(&mut s, &a, &prefix, "", &Stderr).unwrap();
        assert!(s.into_inner().finished());
        assert_eq!(preview.image.resolution, 200);
        let want: Vec<_> = frames_in(&coarse, &a.detect).frames.iter().map(|f| f.to_mm(100.0)).collect();
        assert_eq!((preview.areas_mm(), want.len()), (want, 2));
        assert!(preview.black.is_some());
    }

    /// `plenka scan` on a V850: its --focus told and ignored, the scan
    /// written; a request it cannot do refused before it is opened.
    #[test]
    fn a_scan_on_a_v850_without_its_focus() {
        use crate::progress::tests::Recorder;
        let d = tmp_dir("scan-one");
        let out = d.join("one.tiff").display().to_string();
        let parse = |extra: &[&str]| crate::testcli::Scan::try_parse_from([&["plenka", "-r", "100", "--depth", "16", "--source", "holder", "--area", "10,10,5,4", "-o", &out][..], extra].concat()).unwrap().args;
        let v850 = plenka_drivers::MODELS.iter().find(|m| m.pid == 0x0151);
        let a = parse(&["--focus", "2.5"]);
        let req = scan_request(&a, None, &Experiments::default());
        let p = req.to_parameters(&v850_identity()).unwrap();
        let script = scan_image_script(&req, &rgb48(0, 0, p.width, p.height).data, 1 << 16);
        let rec = Recorder::default();
        let open = || Ok(Box::new(Esci::new(MockTransport::new(script))) as Box<dyn Scanner>);
        scan_on(v850, open, &a, &Experiments::default(), &rec).unwrap();
        assert!(rec.lines.take().join("\n").contains("V850 Pro has no focus command; --focus is ignored"));
        assert_eq!(tiff::read(std::path::Path::new(&out)).unwrap().width, p.width);
        let never = || -> Result<Box<dyn Scanner>> { panic!("not opened") };
        let e = scan_on(None, never, &a, &Experiments::default(), &Recorder::default()).unwrap_err();
        assert!(e.to_string().contains("only implemented for ESC/I scanners, the V600"), "{e}");
        // On a V600: the flatbed refused, then a frame too close to the top.
        let v600 = plenka_drivers::MODELS.iter().find(|m| m.pid == 0x013a);
        let flatbed = crate::testcli::Scan::try_parse_from(["plenka", "-o", &out]).unwrap().args;
        assert!(scan_on(v600, never, &flatbed, &Experiments::default(), &Recorder::default()).unwrap_err().to_string().contains("--source holder"));
        let top = crate::testcli::Scan::try_parse_from(["plenka", "-r", "3200", "--source", "holder", "--area", "40,1,24,36", "-o", &out]).unwrap().args;
        assert!(scan_on(v600, never, &top, &Experiments::default(), &Recorder::default()).is_err());
    }

    #[test]
    fn the_interface_s_way_preview_then_a_corrected_frame() {
        let d = tmp_dir("scan-steps");
        let prefix = d.join("roll").display().to_string();
        let a = scan_frames_args(&["--film", "color", "-o", &prefix]);
        let preview_req = preview_request(&a);
        let p = preview_req.to_parameters(&v850_identity()).unwrap();
        let mut script = scan_image_script(&preview_req, &rgb48(0, 0, p.width, p.height).data, 1 << 16);
        // The second frame found, its top moved down 1 mm by the user.
        let det = frames_in(&rgb48(0, 0, p.width, p.height), &a.detect);
        let (l, t, w, h) = det.frames[1].to_mm(100.0);
        let moved = (l, t + 1.0, w, h);
        let req = frame_request(&a, moved);
        let fp = req.to_parameters(&v850_identity()).unwrap();
        script.extend(scan_image_script(&req, &rgb48(fp.x_offset, fp.y_offset, fp.width, fp.height).data, 1 << 16));
        let mut s = Esci::new(MockTransport::new(script));

        let preview = preview(&mut s, &a, &prefix, "", &Stderr).unwrap();
        assert_eq!(preview.areas_mm().len(), 2);
        assert!(preview.black.is_some() && preview.annotated.exists());
        let out = d.join("roll-02.tiff");
        let mut written = Vec::new();
        scan_batch(&mut s, &a, &[(moved, out.clone())], Some("Perfection V850"), &a.convert_args, &Stderr, &mut |step| {
            if let BatchStep::Written(i, f) = step {
                written.push((i, f));
            }
        })
        .unwrap();
        let [(0, frame)] = &written[..] else { panic!("one frame written") };
        assert!(s.into_inner().finished());
        assert_eq!((frame.number, frame.ir.is_none(), frame.dirt.is_none()), (2, true, true));
        let meta = tiff::read_meta(&out).unwrap();
        let (x, y) = meta.position_mm.unwrap();
        assert!((x - l).abs() < 1e-6 && (y - (t + 1.0)).abs() < 1e-6, "{x} {y}");
    }

    /// Film on the glass: area 2 (the glass' focus), no holder's black,
    /// no infrared pass.
    #[test]
    fn film_on_the_glass() {
        let d = tmp_dir("scan-glass");
        let prefix = d.join("roll").display().to_string();
        let a = scan_frames_args(&["--film", "color", "--source", "glass", "-o", &prefix]);
        let req = preview_request(&a);
        assert_eq!(req.source, Source::TransparencyArea2);
        let p = req.to_parameters(&v850_identity()).unwrap();
        let mut script = scan_image_script(&req, &rgb48(0, 0, p.width, p.height).data, 1 << 16);
        let area = (10.0, 10.0, 30.0, 20.0);
        let fr = frame_request(&a, area);
        assert_eq!(fr.source, Source::TransparencyArea2);
        let fp = fr.to_parameters(&v850_identity()).unwrap();
        script.extend(scan_image_script(&fr, &rgb48(fp.x_offset, fp.y_offset, fp.width, fp.height).data, 1 << 16));
        let mut s = Esci::new(MockTransport::new(script));
        let preview = preview(&mut s, &a, &prefix, "", &Stderr).unwrap();
        assert!(preview.black.is_none());
        scan_batch(&mut s, &a, &[(area, d.join("roll-01.tiff"))], None, &a.convert_args, &Stderr, &mut |_| {}).unwrap();
        assert!(s.into_inner().finished());
        assert!(check_scan_options(a.source.source(), Some(FilmArg::Color), ModeArg::Color, true).unwrap_err().to_string().contains("--source holder"));
    }

    #[test]
    fn dry_run_only_previews() {
        let d = tmp_dir("dry-run");
        let prefix = d.join("roll").display().to_string();
        let a = scan_frames_args(&["--film", "color", "--dry-run", "-o", &prefix]);
        let req = preview_request(&a);
        let p = req.to_parameters(&v850_identity()).unwrap();
        let preview = rgb48(0, 0, p.width, p.height);
        let mut s = Esci::new(MockTransport::new(scan_image_script(&req, &preview.data, 1 << 16)));
        assert!(scan_frames_with(&mut s, &a, None, &Recipes::default(), &Signatures::default(), &crate::progress::Stderr).unwrap().is_empty());
        assert!(s.into_inner().finished());
        assert!(d.join("roll-preview-frames.tiff").exists() && !d.join("roll-01.tiff").exists());

        // The holder's black level, measured outside the strip.
        let det = frames_in(&preview, &a.detect);
        let black = holder_black(&preview, &det).unwrap();
        assert!(black.iter().all(|&b| (b - HOLDER).abs() < 2e-5), "{black:?}");
        let gray = Image { color: ColorFormat::Gray16, data: crate::imageops::plane(&preview, 1).iter().flat_map(|v| ((v * 65535.0) as u16).to_le_bytes()).collect(), ..preview };
        assert!(holder_black(&gray, &det).is_none(), "color previews only");
        // Too little of the holder to measure: no level.
        let no_strips = plenka_filmscan::frames::Detection { strips: Vec::new(), frames: Vec::new(), fits: Vec::new(), base_levels: Vec::new() };
        assert!(holder_black(&rgb48(0, 0, 9, 9), &no_strips).is_none(), "81 pixels of holder");
    }

    #[test]
    fn scan_writes_the_tiff() {
        let d = tmp_dir("scan");
        let out = d.join("film.tiff");
        let cli = crate::testcli::Scan::try_parse_from(["plenka", "--source", "holder", "--mode", "gray", "--depth", "16", "-r", "100", "--area", "0,0,5,2.54", "--samples", "2", "-o", out.to_str().unwrap()]);
        let a = cli.unwrap().args;
        let req = scan_request(&a, None, &Experiments::default());
        assert_eq!((req.source, req.gamma, req.samples), (Source::Transparency, plenka_drivers::esci::job::gamma::LINEAR, 2));
        // 19 x 10 px, two readings per line: 20 rows sent.
        let rows: Vec<u8> = (0..19 * 20u16).flat_map(|v| (v * 100).to_le_bytes()).collect();
        let t = MockTransport::new(scan_image_script(&req, &rows, 100));
        scan(&mut Esci::new(t), &req, &out, Compression::default(), &crate::progress::Stderr).unwrap();
        let img = tiff::read(&out).unwrap();
        assert_eq!((img.width, img.height, img.color), (19, 10, ColorFormat::Gray16));
        // Row 0 is the mean of rows 0 and 1 as sent.
        assert_eq!(u16::from_le_bytes([img.data[0], img.data[1]]), (19 * 100) / 2);

        // Each source and its default transfer curve.
        let req_for = |src: &str| {
            let a = crate::testcli::Scan::try_parse_from(["plenka", "--source", src]).unwrap().args;
            let r = scan_request(&a, None, &Experiments::default());
            (r.source, r.gamma)
        };
        assert_eq!(req_for("flatbed"), (Source::Flatbed, plenka_drivers::esci::job::gamma::G18));
        assert_eq!(req_for("glass"), (Source::TransparencyArea2, plenka_drivers::esci::job::gamma::LINEAR));
    }

    /// The previews of the sample rolls in `captures/` and what detection
    /// finds on them, checked by eye: strips, then frames, in mm as
    /// `plenka frames` prints them. Each roll's README gives the same areas.
    const ROLLS: [(&str, &[&str], &[&str]); 7] = [
        ("film/2026-12-12_bw-120-6x7/roll1-preview.tiff", &["45.5,32.8,58.4,201.2"], &["45.5,35.8,58.4,72.9", "45.5,112.5,58.4,73.2"]),
        ("film/2026-12-12_bw-120-6x7/roll2-preview.tiff", &["45.5,32.8,58.4,201.2"], &["45.5,36.1,58.4,72.6", "45.5,112.5,58.4,73.2"]),
        (
            "film/2026-12-12_ektar-100-645/ektar-preview.tiff",
            &["2.3,16.5,59.2,223.3"],
            &["2.3,35.3,59.2,44.5", "2.3,84.3,59.2,44.5", "2.3,131.6,59.2,44.7", "2.3,181.6,59.2,44.5"],
        ),
        (
            "film/2026-12-13_portra-400-645/portra-preview.tiff",
            &["2.0,16.5,59.2,223.3"],
            &["2.0,23.9,59.2,44.7", "2.0,74.2,59.2,44.7", "2.0,123.4,59.2,44.7", "2.0,173.2,59.2,44.5"],
        ),
        (
            "film/2026-12-13_portra-160nc-135/portra160-preview.tiff",
            &["1.8,16.5,25.4,227.3", "62.0,16.3,25.4,227.1", "121.9,16.0,25.4,227.1"],
            &[
                "1.8,16.5,25.4,38.1", "1.8,54.1,25.4,38.4", "1.8,91.9,25.4,38.6", "1.8,130.0,25.4,38.4", "1.8,167.9,25.4,38.6", "1.8,206.0,25.4,37.8",
                "62.0,16.3,25.4,38.6", "62.0,54.1,25.4,38.6", "62.0,91.9,25.4,38.4", "62.0,130.0,25.4,38.4", "62.0,168.1,25.4,38.4", "62.0,206.0,25.4,37.3",
                "121.9,16.0,25.4,38.1", "121.9,53.3,25.4,38.6", "121.9,91.2,25.4,38.6", "121.9,129.3,25.4,38.6", "121.9,167.1,25.4,38.6", "121.9,205.2,25.4,37.8",
            ],
        ),
        (
            // Half frames; frames 3, 8 and 12 have edges as light as the base.
            "film/2026-12-13_bw-135-half-frame/roll1-preview.tiff",
            &["2.0,19.1,27.2,226.3"],
            &[
                "2.0,19.1,27.2,19.3", "2.0,37.8,27.2,19.6", "2.0,56.6,27.2,19.8", "2.0,75.9,27.2,19.3", "2.0,95.0,27.2,19.3", "2.0,113.5,27.2,19.6",
                "2.0,132.6,27.2,19.6", "2.0,151.9,27.2,19.3", "2.0,170.7,27.2,19.6", "2.0,189.7,27.2,19.6", "2.0,209.0,27.2,19.6", "2.0,227.6,27.2,17.8",
            ],
        ),
        (
            // Three frames: the holder's window is open glass past both
            // ends, read 0.99 (not clipped) under identity gamma tables.
            "film/2026-12-14-bw_6x6/2026-12-14-bw_6x6-preview.tiff",
            &["2.3,16.8,59.2,222.8"],
            &["2.3,37.1,59.2,59.7", "2.3,99.1,59.2,59.7", "2.3,160.0,59.2,59.7"],
        ),
    ];

    /// Frame detection on the real previews. The captures are not in git:
    /// a missing preview is skipped (and said), so the test passes anywhere
    /// but only checks something where the samples are.
    #[test]
    fn detection_on_the_sample_rolls_is_unchanged() {
        let captures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../captures");
        let detect = DetectArgs { film: FilmArg::Bw, margin: 1.0, min_frame: 15.0, frame_size: None };
        let mut checked = 0;
        for (preview, strips, frames) in ROLLS {
            let path = captures.join(preview);
            if !path.exists() {
                eprintln!("skipped (no sample): {preview}");
                continue;
            }
            let img = crate::tiff::read(&path).unwrap();
            let det = frames_in(&img, &detect);
            let mm = |rects: &[plenka_filmscan::frames::Rect]| -> Vec<String> {
                rects
                    .iter()
                    .map(|r| {
                        let (l, t, w, h) = r.to_mm(img.resolution as f64);
                        format!("{l:.1},{t:.1},{w:.1},{h:.1}")
                    })
                    .collect()
            };
            assert_eq!(mm(&det.strips), strips, "strips of {preview}");
            assert_eq!(mm(&det.frames), frames, "frames of {preview}");
            checked += 1;
        }
        eprintln!("{checked} of {} sample previews checked", ROLLS.len());
    }

    #[test]
    fn scans_refused_before_the_scanner_is_opened() {
        let err = |r: Result<()>| r.unwrap_err().to_string();
        let (holder, color) = (SourceArg::Holder, ModeArg::Color);
        assert!(check_scan_options(holder, Some(FilmArg::Color), color, true).is_ok());
        assert!(check_scan_options(SourceArg::Flatbed, Some(FilmArg::Bw), ModeArg::Gray, false).is_ok());
        assert!(err(check_scan_options(holder, Some(FilmArg::Bw), color, true)).contains("--dust"));
        assert!(err(check_scan_options(holder, None, ModeArg::Gray, true)).contains("--mode color"));
        assert!(err(check_scan_options(SourceArg::Glass, None, color, true)).contains("--source holder"));

        let v850 = plenka_drivers::model::lookup(plenka_drivers::EPSON_VID, 0x0151);
        assert!(check_scanner(v850, holder, true).is_ok());
        let no_film = plenka_drivers::Model { has_tpu: false, has_ice: false, ..*v850.unwrap() };
        assert!(err(check_scanner(Some(&no_film), holder, false)).contains("transparency unit"));
        assert!(check_scanner(Some(&no_film), SourceArg::Flatbed, false).is_ok());
        let no_ice = plenka_drivers::Model { has_ice: false, ..*v850.unwrap() };
        assert!(err(check_scanner(Some(&no_ice), holder, true)).contains("no infrared light"));
        let esci2 = plenka_drivers::Model { command_set: plenka_drivers::CommandSet::Esci2, ..*v850.unwrap() };
        assert!(err(check_scanner(Some(&esci2), holder, false)).contains("ESC/I scanners"));
        assert!(check_scanner(None, holder, false).is_err());
        let v600 = plenka_drivers::model::lookup(plenka_drivers::EPSON_VID, 0x013a);
        assert!(check_scanner(v600, holder, true).is_ok());
        assert!(err(check_scanner(v600, SourceArg::Flatbed, false)).contains("only film in the holder"));
        let asked = |o: &[&str]| check_frames_request(v600, &scan_frames_args(&[&["--film", "color", "-o", "x"][..], o].concat()));
        assert!(asked(&["-r", "2400", "--ice"]).is_ok());
        let other = |o: &[&str]| check_frames_request(v600, &scan_frames_args(&[&["-o", "x", "-r", "3200"][..], o].concat()));
        assert!(other(&["--film", "bw"]).is_ok() && other(&["--film", "slide", "--ice"]).is_ok());
        assert!(asked(&["-r", "4800"]).is_ok());
        assert!(err(asked(&["-r", "9600"])).contains("6400 dpi at most"));
        assert!(err(asked(&["-r", "3200", "--samples", "2"])).contains("read once"));
    }

    /// Stops the work once frame `n`'s scan has begun.
    struct StopAtFrame(u32, std::cell::Cell<bool>);

    impl Report for StopAtFrame {
        fn event(&self, e: Event<'_>) {
            if let Event::Line(l) = &e
                && l.starts_with(&format!("Frame {} ", self.0))
            {
                self.1.set(true);
            }
        }

        fn cancelled(&self) -> bool {
            self.1.get()
        }
    }

    #[test]
    fn a_cancelled_batch_keeps_its_scans() {
        use plenka_drivers::transport::mock::Step;
        let d = tmp_dir("cancelled");
        let prefix = d.join("roll").display().to_string();
        let a = scan_frames_args(&["--film", "color", "-r", "100", "-o", &prefix, "--convert"]);
        // Frame 2 is cancelled after its first block: the scanner is sent
        // CAN, which it acknowledges.
        let mut script = batch_script(&a);
        let started = script.iter().rposition(|s| matches!(s, Step::Write(w) if w == b"\x1cG")).unwrap();
        script.truncate(started + 3);
        script.extend([Step::Write(vec![0x18]), Step::Read(vec![0x06])]);
        let mut s = Esci::new(MockTransport::new(script));
        let r = StopAtFrame(2, Default::default());
        let err = scan_frames_with(&mut s, &a, None, &Recipes::default(), &Signatures::default(), &r).unwrap_err();
        assert!(err.downcast_ref::<Cancelled>().is_some(), "{err}");
        assert!(s.into_inner().finished(), "the script is played to its end");
        // Frame 1 is kept, frame 2 not written, nothing converted.
        assert_eq!(scanned_frames(&prefix).iter().map(|f| f.0).collect::<Vec<_>>(), [1]);
        assert!(!d.join("roll-01-positive.tiff").exists());
    }

    /// Two frames of a batch, in `d`.
    fn two_frames(d: &Path) -> Vec<(AreaMm, PathBuf)> {
        [20.0, 100.0].iter().zip(1..).map(|(&t, n)| ((28.0, t, 20.0, 15.0), d.join(format!("{n:02}.tiff")))).collect()
    }

    /// Scan [`two_frames`] on `s`: what was told, the report, the end.
    fn batch_steps(s: &mut dyn Scanner, d: &Path, a: &ScanFramesArgs) -> (Vec<String>, Vec<String>, Result<()>) {
        let (rec, mut steps) = (crate::progress::tests::Recorder::default(), Vec::new());
        let end = scan_batch(s, a, &two_frames(d), None, &a.convert_args, &rec, &mut |step| {
            steps.push(match step {
                BatchStep::Begins(i) => format!("begins {i}"),
                BatchStep::Written(i, f) => {
                    assert!(f.path.exists() && f.ir.as_ref().is_none_or(|p| p.exists()), "told once written");
                    format!("written {i}")
                }
            })
        });
        (steps, rec.lines.take(), end)
    }

    /// A scanner that gives its first frame at once; the second fails, or
    /// goes on until it is stopped.
    struct Second {
        fails: bool,
        scans: usize,
    }

    impl Scanner for Second {
        fn scan_image(&mut self, _: &ScanRequest, progress: plenka_drivers::esci::job::Progress<'_>) -> plenka_drivers::Result<Option<Image>> {
            self.scans += 1;
            if self.scans == 1 {
                return Ok(Some(rgb48(0, 0, 20, 10)));
            }
            if self.fails {
                return Err(plenka_drivers::Error::Invalid("the scanner failed".into()));
            }
            let start = Instant::now();
            while progress(1, 2) {
                assert!(start.elapsed() < Duration::from_secs(60), "never stopped");
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(None)
        }

        fn scan_ice(&mut self, _: &ScanRequest, _: ColorFormat, _: bool, _: plenka_drivers::esci::job::Progress<'_>) -> plenka_drivers::Result<Option<(Image, Image)>> {
            unreachable!()
        }
    }

    /// Each frame told once, in order, its dust under its own name.
    #[test]
    fn frames_are_written_behind_the_scan() {
        let d = tmp_dir("batch-behind");
        let a = scan_frames_args(&["--film", "color", "--ice", "-r", "100"]);
        let mut script = Vec::new();
        for (area, _) in two_frames(&d) {
            let req = frame_request(&a, area);
            let p = req.to_parameters(&v850_identity()).unwrap();
            let rgb = rgb48(p.x_offset, p.y_offset, p.width, p.height).data;
            script.extend(scan_ice_script(&req, ColorFormat::Gray8, &rgb, &vec![230; (p.width * p.height) as usize], 4096));
        }
        let mut s = Esci::new(MockTransport::new(script));
        let (steps, lines, end) = batch_steps(&mut s, &d, &a);
        end.unwrap();
        assert!(s.into_inner().finished());
        let of = |what: &str| steps.iter().filter(|s| s.starts_with(what)).cloned().collect::<Vec<_>>();
        assert_eq!((of("begins"), of("written")), (vec!["begins 0".into(), "begins 1".into()], vec!["written 0".into(), "written 1".into()]));
        assert_eq!(steps[..2], ["begins 0", "begins 1"], "the second frame does not wait for the first's files");
        let dust: Vec<&String> = lines.iter().filter(|l| l.contains("dust: ")).collect();
        assert!(dust.len() == 2 && dust[0].contains("01.tiff: ") && dust[1].contains("02.tiff: "), "{lines:?}");
        // Timed, with the passes of the driver.
        let records = perf::recent();
        for (kind, stage) in [("scan", "transfer"), ("scan", "ir-host"), ("scan-write", "write-scan"), ("scan-write", "ice-detect")] {
            assert!(records.iter().any(|r| r.kind == kind && r.stage == stage), "{kind} {stage}");
        }
    }

    /// A frame that cannot be written stops the next one's scan, and is
    /// the error told.
    #[test]
    fn a_frame_not_written_stops_the_batch() {
        let d = tmp_dir("batch-unwritten");
        std::fs::create_dir(d.join("01.tiff")).unwrap();
        let (steps, _, end) = batch_steps(&mut Second { fails: false, scans: 0 }, &d, &scan_frames_args(&["--film", "color"]));
        let e = end.unwrap_err();
        assert!(format!("{e:#}").contains("01.tiff") && e.downcast_ref::<Cancelled>().is_none(), "{e:#}");
        assert_eq!(steps, ["begins 0", "begins 1"]);
        assert!(!d.join("02.tiff").exists());
        // The scanner failing at the same time: both told.
        let (_, lines, end) = batch_steps(&mut Second { fails: true, scans: 0 }, &d, &scan_frames_args(&["--film", "color"]));
        assert!(format!("{:#}", end.unwrap_err()).contains("01.tiff"));
        assert!(lines.iter().any(|l| l.contains("the scanner failed")), "{lines:?}");
    }

    /// The scanner failing on a frame: the one before is written and told.
    #[test]
    fn a_scanner_failing_leaves_the_frame_before() {
        let d = tmp_dir("batch-failed");
        let (steps, _, end) = batch_steps(&mut Second { fails: true, scans: 0 }, &d, &scan_frames_args(&["--film", "color"]));
        assert!(end.unwrap_err().to_string().contains("the scanner failed"));
        assert_eq!(steps, ["begins 0", "begins 1", "written 0"]);
        assert_eq!(tiff::read(&d.join("01.tiff")).unwrap().data, rgb48(0, 0, 20, 10).data);
    }

    #[test]
    fn transfers_are_shown_in_mib() {
        let e = Event::Transfer { got: 3 << 20, total: 12 << 20 };
        assert_eq!(e.to_string(), " 25.0%  3.0 / 12.0 MiB");
        assert_eq!(crate::progress::percent(5, 0), 500.0, "an empty total does not divide by zero");
    }
}
