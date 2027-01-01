// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Scanning: previews, frame detection, scans with or without infrared.

use crate::convert::{contact_name, convert_roll, infrared_defects, leave_out_rejected, recipe_outputs, replaced, report_dirt, roll_settings, tell_unused, Dirt, Output, RollFrame};
use crate::{awake, room};
use crate::library::Library;
use crate::signatures::Signing;
use crate::device::{select, session};
use crate::files::{frame_number, ir_path, prefix_dir, raw_path, roll_file, roll_prefix, scanned_frames};
use crate::imageops::{plane, reduce, to_gray};
use crate::output::{write_annotated, write_scan, write_tiff};
use crate::tiff::Compression;
use crate::settings::{AreaMm, ConvertArgs, DetectArgs, Experiments, FilmArg, FilmSourceArg, FirstArg, GammaArg, ModeArg, ScanArgs, RollFilm, ScanFramesArgs, SourceArg};
use crate::settings_file::{Layer, SettingsFile, FILE_NAME, FILM};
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
        // Nothing sent yet: only asked whether to go on.
        if (last.elapsed() > every || got >= total) && (got > 0 || total == 0) {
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

/// The lamp of `s` made ready for `req`; `progress`: of the scan that follows.
fn warmed(s: &mut dyn Scanner, req: &ScanRequest, r: &dyn Report, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<()> {
    let _stage = perf::stage("warm-up", 0);
    let mut told = false;
    let ready = s.warm_up(req, &mut || {
        if !std::mem::replace(&mut told, true) {
            r.event(Event::Warming);
        }
        progress(0, 1)
    })?;
    if ready { Ok(()) } else { Err(Cancelled.into()) }
}

/// Scan with infrared to `output`; `ir`: the infrared pass' depth, and
/// whether it is Epson's "ICE Lite".
pub fn scan_ice(s: &mut dyn Scanner, scanner: Option<&str>, req: &ScanRequest, ir: (u8, bool), output: &std::path::Path, c: Compression, r: &dyn Report) -> Result<()> {
    let _awake = awake::keep();
    let (ir_depth, lite) = ir;
    let ir_color = ModeArg::Gray.format(ir_depth);
    room::check(output, room::of_scan(req, Some(ir_color), c))?;
    let start = Instant::now();
    let mut pass = 0;
    let mut progress = throttled(r, Duration::from_millis(500), || {
        pass += 1;
        r.line(format!("  pass {pass} done at {:.0} s", start.elapsed().as_secs_f64()));
    });
    let (rgb, ir) = timed_scan(s, None, |s| {
        warmed(s, req, r, &mut progress)?;
        Ok(s.scan_ice(req, ir_color, lite, &mut progress)?.ok_or(Cancelled)?)
    })?;
    write_scan(&rgb, &meta_of(scanner, req), c, output)?;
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
    s.take_warnings().into_iter().for_each(|w| r.line(w));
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

/// What a scan's TIFF says of it: the scanner, now, and where the frame lies
/// in the holder (its left and top, mm): frames of one strip share their
/// left edge, which is how the contact sheet finds the strips.
fn scan_meta(scanner: Option<&str>, position_mm: Option<(f64, f64)>) -> tiff::ScanMeta {
    tiff::ScanMeta { scanner: scanner.map(str::to_string), date: Some(tiff::exif_date(std::time::SystemTime::now())), position_mm, ..Default::default() }
}

/// [`scan_meta`] of a request.
fn meta_of(scanner: Option<&str>, req: &ScanRequest) -> tiff::ScanMeta {
    scan_meta(scanner, req.area.map(|(l, t, ..)| (l * 25.4, t * 25.4)))
}

pub fn scan(s: &mut dyn Scanner, scanner: Option<&str>, req: &ScanRequest, output: &std::path::Path, c: Compression, r: &dyn Report) -> Result<()> {
    let _awake = awake::keep();
    room::check(output, room::of_scan(req, None, c))?;
    let start = Instant::now();
    let mut progress = throttled(r, Duration::from_millis(250), || {});
    r.line(format!("Scanning {:?} {:?} at {} dpi...", req.source, req.color, req.resolution));
    let image = timed_scan(s, None, |s| {
        warmed(s, req, r, &mut progress)?;
        Ok(s.scan_image(req, &mut progress)?.ok_or(Cancelled)?)
    })?;
    r.line(format!("Got {} x {} px in {:.1} s", image.width, image.height, start.elapsed().as_secs_f64()));
    write_scan(&image, &meta_of(scanner, req), c, output)?;
    r.line(format!("Saved {}", output.display()));
    // The infrared pass of the scan replaced: `convert` would repair this
    // one with its defects.
    let old = ir_path(output);
    if old.exists() {
        std::fs::remove_file(&old).with_context(|| format!("remove {}, the infrared pass of the scan replaced", old.display()))?;
        r.line(format!("Removed {}: the infrared pass of the scan replaced", old.display()));
    }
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
    let Some(m) = model.filter(|m| matches!(m.command_set, CommandSet::Esci | CommandSet::HostBase | CommandSet::OpticFilm | CommandSet::Canon)) else {
        bail!("scanning is only implemented for ESC/I scanners, the V600, Plustek's OpticFilm 135, 135i, 8200i and 8300i and Canon's FS4000US so far");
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
    if model.is_some_and(|m| m.command_set == CommandSet::Canon) {
        crate::canon::check(req, ice)?;
    }
    Ok(())
}

/// The same for `scan-frames`: its preview, and a frame anywhere.
fn check_frames_request(model: Option<&plenka_drivers::Model>, a: &ScanFramesArgs) -> Result<()> {
    check_scanner(model, a.source.source(), a.ice)?;
    check_request(model, &preview_request(a), false)?;
    let probe = match model {
        Some(m) if m.command_set == CommandSet::Canon => crate::canon::A_FRAME,
        _ => model.and_then(crate::plustek::of).map_or((40.0, 40.0, 24.0, 36.0), crate::plustek::a_frame),
    };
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

/// Whether the holder in `s` is still the one the frames were placed on.
pub fn check_holder(s: &dyn Scanner, placed_on: Option<&plenka_drivers::scanner::Pictures>) -> Result<()> {
    if placed_on.is_some_and(|p| s.pictures().as_ref() != Some(p)) {
        bail!("another film holder is in the scanner: make a preview of it");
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
    let name = model.map(|m| m.name);
    if a.ice {
        return scan_ice(open()?.as_mut(), name, &req, (a.ir_depth, x.ice_lite), &a.output, a.compression, r);
    }
    scan(open()?.as_mut(), name, &req, &a.output, a.compression, r)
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
pub fn scan_frames(a: ScanFramesArgs, given: &Layer, library: &Library, r: &dyn Report) -> Result<()> {
    if a.convert && a.gamma != GammaArg::Linear {
        bail!("--convert needs linear scans: --gamma 1.0");
    }
    if a.convert {
        library.recipes.to_export(&a.convert_args.export)?;
    }
    check_scan_options(a.source.source(), Some(a.detect.film), a.mode, a.ice)?;
    let scanner = select(a.device.get(), r)?;
    check_frames_request(scanner.model, &a)?;
    scan_frames_with(session(&scanner, r)?.as_mut(), &a, given, scanner.model.map(|m| m.name), library, r)?;
    Ok(())
}

/// A session with a scanner.
pub struct Session {
    pub scanner: Box<dyn Scanner>,
    /// Its model's name.
    pub model: Option<&'static str>,
    /// What `--device` calls it, to open the same one again.
    pub id: String,
}

/// Open the scanner for `a`, film in the holder or on the glass, as
/// `scan-frames` does; its notes go to `r`.
pub fn open_for(a: &ScanFramesArgs, r: &dyn Report) -> Result<Session> {
    let scanner = select(a.device.get(), r)?;
    check_frames_request(scanner.model, a)?;
    Ok(Session { scanner: session(&scanner, r)?, model: scanner.model.map(|m| m.name), id: crate::device::id(&scanner) })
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
        across_windows: a.detect.frame_size.is_some_and(|f| f.panoramic()),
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

/// What the scan of a frame at `area` makes: its width and height, pixels,
/// and about how many bytes on the disk, its infrared pass with it.
pub fn frame_makes(a: &ScanFramesArgs, area: AreaMm) -> (f64, f64, u64) {
    let px = |mm: f64| mm / 25.4 * a.resolution as f64;
    let ir = a.ice.then(|| ModeArg::Gray.format(a.ir_depth));
    (px(area.2), px(area.3), room::of_scan(&frame_request(a, area), ir, a.convert_args.compression))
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

/// The pictures of the holder of `s`, mm, and its black level: scanned
/// without a preview.
fn pictures(s: &dyn Scanner) -> Result<plenka_drivers::scanner::Pictures> {
    s.pictures().context("--pictures: this scanner's holder does not have its pictures at known places; leave it out")
}

/// Places of a holder's pictures, in mm.
pub fn in_mm(areas: &[(f64, f64, f64, f64)]) -> Vec<AreaMm> {
    areas.iter().map(|&(l, t, w, h)| (l * 25.4, t * 25.4, w * 25.4, h * 25.4)).collect()
}

/// The frames of a holder with a window for each, those `empty` left out;
/// panoramic ones over two of `known`.
pub(crate) fn frames_of_holder(img: &Image, a: &ScanFramesArgs, empty: plenka_drivers::scanner::Empty, known: Option<&plenka_drivers::scanner::Pictures>) -> plenka_filmscan::frames::Detection {
    let (gray, opt) = (to_gray(img), plenka_filmscan::frames::Options { open: empty.light, open_but: empty.part, ..detect_options(&a.detect) });
    let openings = known.map_or_else(Vec::new, |p| openings(p, gray.dpi));
    plenka_filmscan::frames::panoramic(&gray, plenka_filmscan::frames::windows(&gray, &opt), &openings, &opt)
}

/// The openings of a holder over two of its pictures, in rows at `dpi`.
fn openings(p: &plenka_drivers::scanner::Pictures, dpi: f64) -> Vec<plenka_filmscan::frames::Opening> {
    let row = |inches: f64| inches * dpi;
    p.areas.as_chunks::<2>().0.iter().take(p.wide.len()).map(|[a, b]| {
        // A row seen in part is not one of the picture.
        let unseen = (row(a.1 + a.3).floor() as usize, row(b.1).ceil() as usize);
        plenka_filmscan::frames::Opening { top: row(a.1).ceil() as usize, unseen, bottom: row(b.1 + b.3).floor() as usize }
    }).collect()
}

/// `--pictures`: pictures of the holder, and pairs of them (each told by its
/// first) that one panoramic picture covers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    alone: crate::renumber::Ranges,
    pairs: Vec<u32>,
}

/// `1-6`, `1+2,3,5-6`.
pub fn parse_pictures(s: &str) -> std::result::Result<Chosen, String> {
    let (pairs, alone): (Vec<&str>, Vec<&str>) = s.split(',').partition(|p| p.contains('+'));
    let pair = |p: &str| {
        let (a, b) = p.split_once('+')?;
        let (a, b) = (a.trim().parse::<u32>().ok()?, b.trim().parse::<u32>().ok()?);
        (a % 2 == 1 && a.checked_add(1) == Some(b)).then_some(a)
    };
    let pairs = pairs.into_iter().map(|p| pair(p).ok_or_else(|| format!("{p}: a panoramic picture is over 1+2, 3+4 or 5+6"))).collect::<std::result::Result<Vec<_>, _>>()?;
    let alone = if alone.is_empty() { crate::renumber::Ranges::these([]) } else { crate::renumber::parse_frames(&alone.join(","))? };
    if let Some(a) = pairs.iter().find(|&&a| alone.contains(a) || alone.contains(a + 1)) {
        return Err(format!("{a}+{}: one of them is asked alone too", a + 1));
    }
    Ok(Chosen { alone, pairs })
}

/// Those of `all` that `which` names, mm, in the holder's order: it never
/// moves back.
pub(crate) fn chosen(which: &Chosen, all: &plenka_drivers::scanner::Pictures) -> Result<Vec<AreaMm>> {
    let n = all.areas.len();
    if let Some(most) = which.alone.0.iter().map(|(_, to)| *to).chain(which.pairs.iter().map(|a| a + 1)).find(|&most| most as usize > n) {
        bail!("--pictures: the holder has {n} pictures, not {most}");
    }
    if all.wide.is_empty() && !which.pairs.is_empty() {
        bail!("--pictures: this holder has a bar between its pictures, no panoramic one fits");
    }
    let alone = in_mm(&all.areas).into_iter().zip(1..).filter(|(_, n)| which.alone.contains(*n));
    let wide = in_mm(&all.wide).into_iter().zip((1..).step_by(2)).filter(|(_, n)| which.pairs.contains(n));
    let mut areas: Vec<AreaMm> = alone.chain(wide).map(|(a, _)| a).collect();
    areas.sort_by(|a, b| a.1.total_cmp(&b.1));
    Ok(areas)
}

/// Scan the preview of a batch (`batch`: the suffix of its files, empty
/// for the first), write it with its annotated copy, and find the frames.
pub fn preview(s: &mut dyn Scanner, a: &ScanFramesArgs, prefix: &str, batch: &str, r: &dyn Report) -> Result<Preview> {
    let _awake = awake::keep();
    r.line(format!("Preview at {} dpi...", a.preview_resolution));
    let image = timed_scan(s, None, |s| Ok(s.scan_image(&preview_request(a), &mut throttled(r, Duration::from_millis(500), || {}))?.ok_or(Cancelled)?))?;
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
        Some(empty) => frames_of_holder(small, a, empty, s.pictures().as_ref()),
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
        warmed(s, &req, r, progress)?;
        let scanned = if a.ice {
            s.scan_ice(&req, ModeArg::Gray.format(a.ir_depth), false, progress)?.map(|(img, ir)| (img, Some(ir)))
        } else {
            s.scan_image(&req, progress)?.map(|img| (img, None))
        };
        Ok(scanned.ok_or(Cancelled)?)
    })?;
    r.line(format!("  {} x {} px in {:.0} s -> {}", img.width, img.height, start.elapsed().as_secs_f64(), path.display()));
    s.take_warnings().into_iter().for_each(|w| r.line(format!("  {w}")));
    Ok((img, ir))
}

/// The report of the work done behind the scan: nothing told, never
/// stopped, so that a frame scanned is always kept whole.
struct Behind;

impl Report for Behind {
    fn event(&self, _: Event<'_>) {}
}

/// What an earlier scan left where a frame is to be scanned as `path`: the
/// scan, or its infrared pass or raw file alone, which would be taken for the new one's.
pub fn earlier_file(path: &Path) -> Option<PathBuf> {
    [path.to_path_buf(), ir_path(path), raw_path(path)].into_iter().find(|p| p.exists())
}

/// Write a frame scanned at `area` to `path`, with its infrared pass, and
/// measure its dust.
fn finish_frame(img: Image, ir: Option<Image>, area: AreaMm, path: &Path, scanner: Option<&str>, conv: &ConvertArgs) -> Result<ScannedFrame> {
    let px = img.width as usize * img.height as usize;
    let number = frame_number(path, 0);
    let job = perf::job("scan-write", number.checked_sub(1).map(|n| n as usize));
    job.pixels(px);
    let result = (|| {
        let meta = scan_meta(scanner, Some((area.0, area.1)));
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
/// written, the scan stops. Nothing starts when the disk has not the room
/// for them all.
pub fn scan_batch(s: &mut dyn Scanner, a: &ScanFramesArgs, frames: &[(AreaMm, PathBuf)], scanner: Option<&str>, conv: &ConvertArgs, r: &dyn Report, step: &mut dyn FnMut(BatchStep)) -> Result<()> {
    let _awake = awake::keep();
    if let Some((_, first)) = frames.first() {
        let ir = a.ice.then(|| ModeArg::Gray.format(a.ir_depth));
        room::check(first, frames.iter().map(|(area, _)| room::of_scan(&frame_request(a, *area), ir, conv.compression)).sum())?;
    }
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
    // First, before any table; the rest of the file as it is, but for the
    // mark some Windows editors begin it with, wrong anywhere else.
    let text = text.trim_start_matches('\u{feff}');
    crate::atomic::write_in_roll(&path, format!("{FILM} = \"slide\"\n{text}"))?;
    r.line(format!("Slides: recorded in {}", path.display()));
    Ok(())
}

/// The outputs of each frame of the roll in `prefix`, by number: the
/// earlier batches' (`earlier`, those before `first`) and this one's
/// `count` frames from `first`, by the roll's recipes (`--export`, else the
/// default ones) into their folders of the roll; the contact sheet at its
/// root when asked.
fn roll_outputs(prefix: &str, earlier: &[(u32, PathBuf)], first: u32, count: usize, library: &Library, (conv, own, given): (&mut ConvertArgs, &std::collections::BTreeMap<u32, ConvertArgs>, &Layer), r: &dyn Report) -> Result<std::collections::BTreeMap<u32, Vec<Output>>> {
    let frame_path = |n: u32| roll_file(prefix, &format!("{n:02}.tiff"));
    let base = prefix_dir(prefix);
    let roll = crate::roll::Roll::find(conv.roll.as_deref(), &frame_path(first))?;
    let chosen = library.recipes.to_export(&conv.export)?;
    if conv.contact_sheet && conv.contact.is_none() {
        conv.contact = Some(base.join(contact_name(&roll, &frame_path(first))));
    }
    let all: Vec<(u32, PathBuf)> = earlier.iter().filter(|(n, _)| *n < first).cloned().chain((0..count as u32).map(|i| (first + i, frame_path(first + i)))).collect();
    let numbered: Vec<(u32, &Path)> = all.iter().map(|(n, p)| (*n, p.as_path())).collect();
    let outputs = recipe_outputs(&numbered, &base, conv, own, &roll, library)?;
    tell_unused(conv, |o| given.has(o), &chosen, r);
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
        source: a.source.source(),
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
/// TIFF. Returns the dusty-frame measures it reported, by frame number;
/// [`Cancelled`] when `r` stops it.
pub fn scan_frames_with(s: &mut dyn Scanner, a: &ScanFramesArgs, given: &Layer, scanner: Option<&str>, library: &Library, r: &dyn Report) -> Result<Vec<(usize, String, Dirt)>> {
    let prefix = &roll_prefix(&a.output)?;
    crate::renumber::resume_telling(&prefix_dir(prefix), r)?;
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
    let (areas, black) = match &a.pictures {
        Some(which) => {
            let all = pictures(s)?;
            let areas = chosen(which, &all)?;
            for (l, t, w, h) in &areas {
                r.line(format!("picture: --area {l:.1},{t:.1},{w:.1},{h:.1}"));
            }
            (areas, (detect.film != FilmArg::Bw).then_some(all.black))
        }
        None => {
            let preview = preview(s, a, prefix, &batch, r)?;
            if preview.detection.frames.is_empty() {
                bail!("no frames found; check {}", preview.annotated.display());
            }
            (preview.areas_mm(), preview.black)
        }
    };
    let mut conv = a.convert_args.clone();
    conv.frame_size = detect.frame_size;
    conv.film = detect.film.roll();
    conv.black = conv.black.or(black);
    if a.dry_run {
        return Ok(Vec::new());
    }
    let mut scan_conv = conv.clone();
    check_areas(s, a, &areas)?;
    // A scan is never overwritten: a second batch must say where it goes.
    if let Some(p) = (0..areas.len() as u32).find_map(|i| earlier_file(&frame_path(first + i))) {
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
    // By the roll's settings (plenka.toml), as `convert` would.
    let mut own = std::collections::BTreeMap::new();
    if a.convert {
        let (film, frame_size, black, stored) = (conv.film, conv.frame_size, conv.black, conv.compression);
        (conv, own) = roll_settings(&conv, given, Some(film), &frame_path(first), r)?;
        for f in std::iter::once(&mut conv).chain(own.values_mut()) {
            f.frame_size = frame_size.or(f.frame_size);
            f.black = f.black.or(black);
        }
        // The scans are stored as the command line says.
        scan_conv = ConvertArgs { compression: stored, ..conv.clone() };
    }
    let names = if a.convert { roll_outputs(prefix, &earlier, first, areas.len(), library, (&mut conv, &own, given), r)? } else { Default::default() };
    let positive = |n: u32| names[&n].clone();
    let mut scanned: Vec<RollFrame> = Vec::new();
    if a.convert {
        for (n, input) in earlier.into_iter().filter(|(n, _)| *n < first) {
            let ir = Some(ir_path(&input)).filter(|p| p.exists());
            scanned.push(RollFrame { outputs: positive(n), input, ir, mask: None, args: own.get(&n).cloned() });
        }
    }
    // How dusty each frame is (infrared, measured right after its scan),
    // and the command that scans it again.
    let mut dirt: Vec<(usize, String, Dirt)> = Vec::new();
    let mut rescan: Vec<String> = Vec::new();
    // The frames with their own thresholds: detected again as they say.
    let mut again: std::collections::BTreeSet<u32> = Default::default();
    let frames: Vec<(AreaMm, PathBuf)> = areas.iter().enumerate().map(|(i, &area)| (area, frame_path(first + i as u32))).collect();
    // Cancelled: the frames scanned so far are kept, a next batch goes on
    // after them.
    scan_batch(s, a, &frames, scanner, &scan_conv, r, &mut |step| match step {
        BatchStep::Begins(i) => {
            let ((l, t, w, h), out) = &frames[i];
            rescan.push(rescan_command(a, (*l, *t, *w, *h), out));
            r.line(format!("Frame {} ({} of {}): {w:.1} x {h:.1} mm at {} dpi", first + i as u32, i + 1, frames.len(), a.resolution));
        }
        BatchStep::Written(i, frame) => {
            let n = first + i as u32;
            let differs = own.get(&n).is_some_and(|f| (f.ice_width, f.ice_threshold) != (scan_conv.ice_width, scan_conv.ice_threshold));
            if differs {
                again.insert(n);
            } else if let Some(d) = frame.dirt {
                dirt.push((n as usize, frame.path.display().to_string(), d));
            }
            if a.convert {
                // The defects found: the conversion repairs without detecting again.
                scanned.push(RollFrame { ir: frame.ir, outputs: positive(n), input: frame.path, mask: frame.mask.filter(|_| !differs), args: own.get(&n).cloned() });
            }
        }
    })?;
    if a.convert && !leave_out_rejected(&mut scanned, r) {
        // Not an error: the scans are made.
        r.line(format!("Nothing converted: every frame is rejected (`reject` in {FILE_NAME})"));
    } else if a.convert {
        // Infrared dirt is already measured; the conversion adds B&W dust.
        replaced(&scanned, r);
        let measured = convert_roll(&scanned, &conv, r)?;
        for (i, d) in measured.into_iter().enumerate() {
            let n = frame_number(&scanned[i].input, i);
            if let Some(d) = d.filter(|d| matches!(d, Dirt::Specks(_)) || again.contains(&n)) {
                dirt.push((n as usize, scanned[i].input.display().to_string(), d));
            }
        }
    }
    // `dirt` is by frame number; `rescan` holds this batch's commands.
    report_dirt(&dirt, &conv, &|n| n.checked_sub(first as usize).and_then(|k| rescan.get(k)).cloned(), r);
    Ok(dirt)
}

#[cfg(test)]
mod tests;
