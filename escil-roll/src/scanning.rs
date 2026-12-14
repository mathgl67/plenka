//! Scanning: previews, frame detection, scans with or without infrared.

use crate::settings::*;
use crate::convert::*;
use crate::device::*;
use crate::imageops::*;
use crate::output::*;
use crate::progress::{Cancelled, Event, Report};
use crate::tiff;
use anyhow::{bail, Context, Result};
use escil::esci::job::{ColorFormat, FilmType, ScanRequest, Source};
use escil::esci::Esci;
use escil::transport::Transport;
use escil::CommandSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Per-channel median of the opaque holder in a color preview: pixels
/// outside every strip that let almost no light through.
pub fn holder_black(preview: &escil::esci::job::Image, det: &filmscan::frames::Detection) -> Option<[f32; 3]> {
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

/// `<dir>/<stem>-ir.tiff` next to `output`.
pub fn ir_path(output: &std::path::Path) -> PathBuf {
    let stem = output.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    output.with_file_name(format!("{stem}-ir.tiff"))
}

pub fn scan_ice(t: impl Transport, req: &ScanRequest, ir_depth: u8, output: &std::path::Path, r: &dyn Report) -> Result<()> {
    let mut s = Esci::new(t);
    let ir_color = ModeArg::Gray.format(ir_depth);
    let start = Instant::now();
    let mut pass = 0;
    let mut progress = throttled(r, Duration::from_millis(500), || {
        pass += 1;
        r.line(format!("  pass {pass} done at {:.0} s", start.elapsed().as_secs_f64()));
    });
    let (rgb, ir) = s.scan_ice(req, ir_color, false, &mut progress)?.ok_or(Cancelled)?;
    write_tiff(&rgb, output)?;
    let irp = ir_path(output);
    write_tiff(&ir, &irp)?;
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

pub fn frames_in(img: &escil::esci::job::Image, a: &DetectArgs) -> filmscan::frames::Detection {
    let opt = filmscan::frames::Options {
        film: match a.film {
            FilmArg::Bw | FilmArg::Color => filmscan::frames::Film::Negative,
            FilmArg::Slide => filmscan::frames::Film::Positive,
        },
        margin_mm: a.margin,
        min_frame_mm: a.min_frame,
        frame_size: a.frame_size,
        ..Default::default()
    };
    filmscan::frames::detect(&to_gray(img), &opt)
}

/// The strips and frames found, in mm, one line each (`escil frames`).
pub fn frame_lines(det: &filmscan::frames::Detection, dpi: f64) -> Vec<String> {
    let strips = det.strips.iter().enumerate().map(|(i, s)| {
        let (l, t, w, h) = s.to_mm(dpi);
        format!("strip {}: {l:.1},{t:.1},{w:.1},{h:.1} mm  (film base {:.3})", i + 1, det.base_levels[i])
    });
    let frames = det.frames.iter().enumerate().map(|(i, f)| {
        let (l, t, w, h) = f.to_mm(dpi);
        format!("frame {}: --area {l:.1},{t:.1},{w:.1},{h:.1}   ({w:.1} x {h:.1} mm)", i + 1)
    });
    strips.chain(frames).collect()
}

pub fn scan(t: impl Transport, req: &ScanRequest, output: &std::path::Path, r: &dyn Report) -> Result<()> {
    let mut s = Esci::new(t);
    let start = Instant::now();
    let mut progress = throttled(r, Duration::from_millis(250), || {});
    r.line(format!("Scanning {:?} {:?} at {} dpi...", req.source, req.color, req.resolution));
    let image = s.scan_image(req, &mut progress)?.ok_or(Cancelled)?;
    r.line(format!("Got {} x {} px in {:.1} s", image.width, image.height, start.elapsed().as_secs_f64()));
    let file = std::io::BufWriter::new(std::fs::File::create(output).with_context(|| format!("create {}", output.display()))?);
    tiff::write(file, &image)?;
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

/// What a scan asks of the scanner: a scanner escil can drive, with a
/// transparency unit for film and Digital ICE for `--ice`.
pub fn check_scanner(model: Option<&escil::Model>, source: SourceArg, ice: bool) -> Result<()> {
    let Some(m) = model.filter(|m| m.command_set == CommandSet::Esci) else {
        bail!("scanning is only implemented for ESC/I scanners so far");
    };
    if source != SourceArg::Flatbed && !m.has_tpu {
        bail!("the {} has no transparency unit for film", m.name);
    }
    if ice && !m.has_ice {
        bail!("the {} has no Digital ICE (infrared pass)", m.name);
    }
    Ok(())
}

/// `escil scan`; `scan_mode` and `table_gain` come from `escil dev scan`.
pub fn scan_command(a: &ScanArgs, scan_mode: u8, table_gain: Option<f64>, r: &dyn Report) -> Result<()> {
    check_scan_options(a.source, a.film, a.mode, a.ice)?;
    let scanner = select(a.device.get(), r)?;
    check_scanner(scanner.model, a.source, a.ice)?;
    let focus = match (a.focus, scanner.model) {
        (Some(_), Some(m)) if !m.has_focus => {
            r.line(format!(
                "warning: the {} has no focus command; --focus is ignored. Its focus follows \
                 the source: --source holder focuses on the holders (2.5 mm), --source glass on the glass (0.0 mm).",
                m.name
            ));
            None
        }
        (f, _) => f,
    };
    let req = scan_request(a, focus, scan_mode, table_gain);
    if a.ice {
        return scan_ice(transport(&scanner, r)?, &req, a.ir_depth, &a.output, r);
    }
    scan(transport(&scanner, r)?, &req, &a.output, r)
}

/// The request for `escil scan` (focus as checked against the model).
pub fn scan_request(a: &ScanArgs, focus: Option<f64>, scan_mode: u8, table_gain: Option<f64>) -> ScanRequest {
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
        scanning_mode: scan_mode,
        table_gain,
        samples: *samples,
        ..Default::default()
    }
}

/// `escil scan-frames`: preview the holder, find the frames, scan each one
/// and with `--convert` turn them into positives as one roll.
pub fn scan_frames(a: ScanFramesArgs, r: &dyn Report) -> Result<()> {
    if a.convert && a.gamma != GammaArg::Linear {
        bail!("--convert needs linear scans: --gamma 1.0");
    }
    if a.convert && a.detect.film == FilmArg::Slide {
        bail!("--convert is for negatives so far");
    }
    check_scan_options(SourceArg::Holder, Some(a.detect.film), a.mode, a.ice)?;
    let scanner = select(a.device.get(), r)?;
    check_scanner(scanner.model, SourceArg::Holder, a.ice)?;
    scan_frames_with(&mut Esci::new(transport(&scanner, r)?), &a, scanner.model.map(|m| m.name), r)?;
    Ok(())
}

/// A session with a scanner, and its model's name.
pub type Session = (Esci<Box<dyn Transport>>, Option<&'static str>);

/// Open the scanner for frames in the holder (`ice`: with infrared), as
/// `scan-frames` does; its notes go to `r`.
pub fn open_holder(device: Option<&str>, ice: bool, r: &dyn Report) -> Result<Session> {
    let scanner = select(device, r)?;
    check_scanner(scanner.model, SourceArg::Holder, ice)?;
    Ok((Esci::new(transport(&scanner, r)?), scanner.model.map(|m| m.name)))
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

/// The preview of the holder area for `scan-frames`.
pub fn preview_request(a: &ScanFramesArgs) -> ScanRequest {
    ScanRequest {
        source: Source::Transparency,
        color: if a.detect.film == FilmArg::Color { ColorFormat::Rgb48 } else { ColorFormat::Gray16 },
        resolution: a.preview_resolution,
        gamma: escil::esci::job::gamma::LINEAR,
        film_type: a.detect.film.film_type(),
        ..Default::default()
    }
}

/// The scan of one frame found at `area_mm` (left, top, width, height).
pub fn frame_request(a: &ScanFramesArgs, (l, t, w, h): (f64, f64, f64, f64)) -> ScanRequest {
    ScanRequest {
        source: Source::Transparency,
        color: a.mode.format(a.depth),
        resolution: a.resolution,
        area: Some((l / 25.4, t / 25.4, w / 25.4, h / 25.4)),
        gamma: a.gamma.code(),
        film_type: a.detect.film.film_type(),
        samples: a.samples,
        ..Default::default()
    }
}

/// The frame scans already made under `prefix` (`<prefix>-NN.tiff`), by
/// number.
pub fn scanned_frames(prefix: &str) -> Vec<(u32, PathBuf)> {
    let path = PathBuf::from(prefix);
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let stem = format!("{}-", path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let digits = name.strip_prefix(&stem)?.strip_suffix(".tiff")?;
            let ok = digits.len() >= 2 && digits.chars().all(|c| c.is_ascii_digit());
            ok.then(|| (digits.parse().ok(), PathBuf::from(format!("{prefix}-{digits}.tiff"))))
                .and_then(|(n, p)| Some((n?, p)))
        })
        .collect();
    found.sort();
    found
}

/// The frame scans of a roll's folder, by number: `<name>-NN.tiff` (two
/// digits or more), not previews (`*-preview-NN`).
pub fn roll_scans(dir: &std::path::Path) -> Vec<(u32, PathBuf)> {
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_name()?.to_str()?.to_string();
            let stem = name.strip_suffix(".tiff").or_else(|| name.strip_suffix(".tif"))?;
            let (head, digits) = stem.rsplit_once('-')?;
            let ok = digits.len() >= 2 && digits.chars().all(|c| c.is_ascii_digit()) && !head.ends_with("-preview") && head != "preview";
            ok.then(|| digits.parse().ok().map(|n| (n, path))).flatten()
        })
        .collect();
    found.sort();
    found
}

/// The file prefix for `-o`: as given, or for a directory (an existing
/// one, or a name ending with `/`, created here) `dir/<dir name>`.
pub fn roll_prefix(output: &str) -> Result<String> {
    let path = std::path::Path::new(output);
    if !(output.ends_with('/') || path.is_dir()) {
        return Ok(output.to_string());
    }
    std::fs::create_dir_all(path).with_context(|| format!("create {}", path.display()))?;
    let name = path.canonicalize()?.file_name().map(|n| n.to_string_lossy().into_owned()).context("-o: a directory with a name")?;
    Ok(path.join(name).display().to_string())
}

/// The preview of a batch of `scan-frames`: the scan of the holder, the
/// frames found on it, and the holder's black level.
pub struct Preview {
    pub image: escil::esci::job::Image,
    /// Found at [`DETECTION_DPI`], in its pixels.
    pub detection: filmscan::frames::Detection,
    /// Measured on the holder (color film), when `--black` is not given.
    pub black: Option<[f32; 3]>,
    /// Where the preview and its annotated copy were written.
    pub path: PathBuf,
    pub annotated: PathBuf,
}

impl Preview {
    /// The frames found, in mm (left, top, width, height) in the holder.
    pub fn areas_mm(&self) -> Vec<(f64, f64, f64, f64)> {
        let dpi = self.image.resolution.min(DETECTION_DPI) as f64;
        self.detection.frames.iter().map(|f| f.to_mm(dpi)).collect()
    }
}

/// Scan the preview of a batch (`batch`: the suffix of its files, empty
/// for the first), write it with its annotated copy, and find the frames.
pub fn preview<T: Transport>(s: &mut Esci<T>, a: &ScanFramesArgs, prefix: &str, batch: &str, r: &dyn Report) -> Result<Preview> {
    r.line(format!("Preview at {} dpi...", a.preview_resolution));
    let image = s.scan_image(&preview_request(a), &mut |_, _| !r.cancelled())?.ok_or(Cancelled)?;
    let path = PathBuf::from(format!("{prefix}-preview{batch}.tiff"));
    write_tiff(&image, &path)?;
    // Detection is tuned for 100 dpi: a finer preview is reduced for it.
    let reduced;
    let small = if image.resolution > DETECTION_DPI {
        reduced = reduce(&image, image.resolution / DETECTION_DPI);
        &reduced
    } else {
        &image
    };
    let detection = frames_in(small, &a.detect);
    frame_lines(&detection, small.resolution as f64).into_iter().for_each(|l| r.line(l));
    let annotated = PathBuf::from(format!("{prefix}-preview{batch}-frames.tiff"));
    write_annotated(small, &detection, &annotated)?;
    let black = if a.detect.film == FilmArg::Color && a.convert_args.black.is_none() { holder_black(small, &detection) } else { None };
    if let Some(b) = black {
        r.line(format!("black level from the holder: {:.4},{:.4},{:.4}", b[0], b[1], b[2]));
    }
    Ok(Preview { image, detection, black, path, annotated })
}

/// A frame scanned by [`scan_frame`].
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

/// Scan frame `number` of the roll at `area` (mm in the holder) to
/// `path`, with its infrared pass and its dust measured (`--ice`; `conv`
/// for the thresholds); [`Cancelled`] when `r` stops it. `scanner`: the
/// model name recorded in the TIFF.
#[allow(clippy::too_many_arguments)]
pub fn scan_frame<T: Transport>(
    s: &mut Esci<T>,
    a: &ScanFramesArgs,
    area: (f64, f64, f64, f64),
    number: u32,
    path: &std::path::Path,
    scanner: Option<&str>,
    conv: &ConvertArgs,
    r: &dyn Report,
) -> Result<ScannedFrame> {
    let req = frame_request(a, area);
    let start = Instant::now();
    let mut progress = throttled(r, Duration::from_millis(500), || {});
    let scanned = if a.ice {
        s.scan_ice(&req, ModeArg::Gray.format(a.ir_depth), false, &mut progress)?.map(|(img, ir)| (img, Some(ir)))
    } else {
        s.scan_image(&req, &mut progress)?.map(|img| (img, None))
    };
    let (img, ir) = scanned.ok_or(Cancelled)?;
    r.line(format!("  {} x {} px in {:.0} s -> {}", img.width, img.height, start.elapsed().as_secs_f64(), path.display()));
    // Where the frame lies in the holder: frames of one strip share
    // their left edge, which is how the contact sheet finds the strips.
    let meta = tiff::ScanMeta {
        scanner: scanner.map(str::to_string),
        date: Some(tiff::exif_date(std::time::SystemTime::now())),
        position_mm: Some((area.0, area.1)),
    };
    write_scan(&img, &meta, path)?;
    let mut frame = ScannedFrame { number, path: path.to_path_buf(), ir: None, mask: None, dirt: None };
    if let Some(ir) = &ir {
        let irp = ir_path(path);
        write_tiff(ir, &irp)?;
        let planes: Vec<Vec<f32>> = (0..3).map(|c| plane(&img, c)).collect();
        let rep = infrared_defects(&img, &planes, ir, conv)?;
        let d = Dirt::Infrared(rep.defect_pixels as f64 * 100.0 / (img.width as f64 * img.height as f64));
        let warn = if d.too_much(conv) { "  <- dusty: clean the film and scan this frame again" } else { "" };
        r.line(format!("  dust: {}{warn}", d.describe()));
        (frame.ir, frame.mask, frame.dirt) = (Some(irp), Some(rep.mask), Some(d));
    }
    Ok(frame)
}

/// `scan-frames` on an open scanner, options already checked: [`preview`],
/// then [`scan_frame`] for each frame found, then the conversion
/// (`--convert`). `scanner`: its model name, recorded in each frame's
/// TIFF. Returns the dusty-frame measures it reported; [`Cancelled`] when
/// `r` stops it.
pub fn scan_frames_with<T: Transport>(s: &mut Esci<T>, a: &ScanFramesArgs, scanner: Option<&str>, r: &dyn Report) -> Result<Vec<(usize, String, Dirt)>> {
    let prefix = &roll_prefix(&a.output)?;
    let (device, detect) = (&a.device, &a.detect);
    // A roll in several batches: this one's frames are numbered on from
    // `first`, and its preview gets that number.
    let earlier = scanned_frames(prefix);
    let first = match a.first {
        FirstArg::Number(n) => n,
        FirstArg::Next => earlier.last().map_or(1, |(n, _)| n + 1),
    };
    let batch = if first > 1 { format!("-{first:02}") } else { String::new() };
    let frame_path = |n: u32| PathBuf::from(format!("{prefix}-{n:02}.tiff"));
    let preview = preview(s, a, prefix, &batch, r)?;
    if preview.detection.frames.is_empty() {
        bail!("no frames found; check {}", preview.annotated.display());
    }
    let mut conv = a.convert_args.clone();
    conv.frame_size = detect.frame_size;
    conv.black = conv.black.or(preview.black);
    if a.dry_run {
        return Ok(Vec::new());
    }
    let areas = preview.areas_mm();
    // A scan is never overwritten: a second batch must say where it goes.
    if let Some(p) = (0..areas.len() as u32).map(|i| frame_path(first + i)).find(|p| p.exists()) {
        bail!("{} already exists: for the next batch of the roll use --first next (or a number), or remove the old scans", p.display());
    }
    if first > 1 {
        r.line(format!("Frames {first} to {} of the roll", first + areas.len() as u32 - 1));
    }
    let positive = |n: u32| PathBuf::from(format!("{prefix}-{n:02}-positive.{}", conv.format.unwrap_or(OutFormat::Tiff).ext()));
    // With --convert, the roll is converted whole: the earlier batches too.
    let mut scanned: Vec<RollFrame> = Vec::new();
    if a.convert {
        for (n, input) in earlier.into_iter().filter(|(n, _)| *n < first) {
            let ir = Some(ir_path(&input)).filter(|p| p.exists());
            scanned.push(RollFrame { output: positive(n), input, ir, mask: None, args: None });
        }
    }
    // How dusty each frame is (infrared, measured right after its scan),
    // and the command that scans it again.
    let mut dirt: Vec<(usize, String, Dirt)> = Vec::new();
    let mut rescan: Vec<String> = Vec::new();
    for (i, &(l, t, w, h)) in areas.iter().enumerate() {
        let n = first + i as u32;
        let out = frame_path(n);
        rescan.push(
            ScanArgs {
                device: device.clone(),
                output: out.clone(),
                resolution: a.resolution,
                source: SourceArg::Holder,
                mode: a.mode,
                depth: a.depth,
                area: Some((l, t, w, h)),
                // Linear is the default for the holder.
                gamma: Some(a.gamma).filter(|&g| g != GammaArg::Linear),
                film: Some(detect.film),
                focus: None,
                ice: a.ice,
                ir_depth: a.ir_depth,
                samples: a.samples,
            }
            .command_line(),
        );
        r.line(format!("Frame {n} ({} of {}): {:.1} x {:.1} mm at {} dpi", i + 1, areas.len(), w, h, a.resolution));
        // Cancelled: the frames scanned so far are kept, a next batch
        // goes on after them.
        let frame = scan_frame(s, a, (l, t, w, h), n, &out, scanner, &conv, r)?;
        if let Some(d) = frame.dirt {
            dirt.push((n as usize - 1, out.display().to_string(), d));
        }
        if a.convert {
            // The defects found: the conversion repairs without detecting again.
            scanned.push(RollFrame { ir: frame.ir, output: positive(n), input: frame.path, mask: frame.mask, args: None });
        }
    }
    if a.convert {
        // Infrared dirt is already measured; the conversion adds B&W dust.
        let measured = convert_roll(&scanned, &conv, r)?;
        for (i, d) in measured.into_iter().enumerate() {
            if let Some(d @ Dirt::Specks(_)) = d {
                let n = crate::roll::frame_number(&scanned[i].input, i);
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
    use crate::progress::Stderr;
    use crate::testutil::tmp_dir;
    use clap::Parser;
    use escil::esci::job::Image;
    use escil::transport::mock::{scan_ice_script, scan_image_script, v850_identity, MockTransport};

    fn scan_frames_args(extra: &[&str]) -> ScanFramesArgs {
        let a = crate::testcli::ScanFrames::try_parse_from([&["escil"][..], extra].concat()).unwrap().args;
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
        let a = scan_frames_args(&["--film", "color", "--ice", "--convert", "--crop", "none", "-r", "100", "-o", &prefix]);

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
        let dirt = scan_frames_with(&mut s, &a, Some("Perfection V850"), &crate::progress::Stderr).unwrap();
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
            let pos = tiff::read(&d.join(format!("roll-{:02}-positive.tiff", i + 1))).unwrap();
            assert_eq!((pos.width, pos.height, pos.color), (w, h, ColorFormat::Rgb48));
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// What the mock scanner sends for `a`: the preview, then each frame
    /// found in it (no infrared).
    fn batch_script(a: &ScanFramesArgs) -> Vec<escil::transport::mock::Step> {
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
    fn a_directory_holds_the_roll() {
        let d = tmp_dir("roll-dir");
        let dir = d.join("2026-014");
        let prefix = roll_prefix(&format!("{}/", dir.display())).unwrap();
        assert!(dir.is_dir());
        assert!(prefix.ends_with("2026-014/2026-014"), "{prefix}");
        // An existing directory without the slash, and a plain prefix.
        assert_eq!(roll_prefix(&dir.display().to_string()).unwrap(), prefix);
        assert_eq!(roll_prefix("out/roll1").unwrap(), "out/roll1");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_roll_in_two_batches() {
        let d = tmp_dir("batches");
        let prefix = d.join("roll").display().to_string();
        let run = |extra: &[&str]| {
            let a = scan_frames_args(&[&["--film", "color", "-r", "100", "-o", &prefix][..], extra].concat());
            scan_frames_with(&mut Esci::new(MockTransport::new(batch_script(&a))), &a, None, &crate::progress::Stderr)
        };
        run(&[]).unwrap();
        assert_eq!(scanned_frames(&prefix).iter().map(|f| f.0).collect::<Vec<_>>(), [1, 2]);
        // A number that would overwrite the first batch: refused.
        let err = run(&["--first", "1"]).unwrap_err().to_string();
        assert!(err.contains("roll-01.tiff already exists"), "{err}");
        // The same command again is the next batch: it goes on from 3,
        // keeps its own preview, and --convert takes the whole roll.
        run(&["--convert"]).unwrap();
        assert_eq!(scanned_frames(&prefix).iter().map(|f| f.0).collect::<Vec<_>>(), [1, 2, 3, 4]);
        for name in ["preview", "preview-03", "preview-03-frames", "01-positive", "02-positive", "03-positive", "04-positive"] {
            assert!(d.join(format!("roll-{name}.tiff")).exists(), "{name}");
        }
        // A number works too, and is checked.
        assert!(run(&["--first", "4"]).unwrap_err().to_string().contains("roll-04.tiff"));
        run(&["--first", "11", "--dry-run"]).unwrap();
        assert!(d.join("roll-preview-11.tiff").exists());
        assert!(crate::testcli::ScanFrames::try_parse_from(["escil", "--first", "0"]).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_finer_preview_finds_the_same_frames() {
        let d = tmp_dir("scan-preview-200");
        let prefix = d.join("roll").display().to_string();
        let a = scan_frames_args(&["--film", "color", "--preview-resolution", "200", "-o", &prefix]);
        assert!(crate::testcli::ScanFrames::try_parse_from(["escil", "--preview-resolution", "150"]).is_err());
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
        std::fs::remove_dir_all(&d).unwrap();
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
        let frame = scan_frame(&mut s, &a, moved, 2, &out, Some("Perfection V850"), &a.convert_args, &Stderr).unwrap();
        assert!(s.into_inner().finished());
        assert_eq!((frame.number, frame.ir.is_none(), frame.dirt.is_none()), (2, true, true));
        let meta = tiff::read_meta(&out).unwrap();
        let (x, y) = meta.position_mm.unwrap();
        assert!((x - l).abs() < 1e-6 && (y - (t + 1.0)).abs() < 1e-6, "{x} {y}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_scans_of_a_roll_s_folder() {
        let d = tmp_dir("roll-scans");
        for name in ["roll-02.tiff", "roll-01.tiff", "roll-01-ir.tiff", "roll-01-positive.tiff", "roll-preview.tiff", "roll-preview-11.tiff", "roll-1.tiff", "notes.txt"] {
            std::fs::write(d.join(name), b"").unwrap();
        }
        let found: Vec<u32> = roll_scans(&d).into_iter().map(|(n, _)| n).collect();
        assert_eq!(found, [1, 2]);
        std::fs::remove_dir_all(&d).unwrap();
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
        assert!(scan_frames_with(&mut s, &a, None, &crate::progress::Stderr).unwrap().is_empty());
        assert!(s.into_inner().finished());
        assert!(d.join("roll-preview-frames.tiff").exists() && !d.join("roll-01.tiff").exists());

        // The holder's black level, measured outside the strip.
        let det = frames_in(&preview, &a.detect);
        let black = holder_black(&preview, &det).unwrap();
        assert!(black.iter().all(|&b| (b - HOLDER).abs() < 2e-5), "{black:?}");
        let gray = Image { color: ColorFormat::Gray16, data: crate::imageops::plane(&preview, 1).iter().flat_map(|v| ((v * 65535.0) as u16).to_le_bytes()).collect(), ..preview };
        assert!(holder_black(&gray, &det).is_none(), "color previews only");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn scan_writes_the_tiff() {
        let d = tmp_dir("scan");
        let out = d.join("film.tiff");
        let cli = crate::testcli::Scan::try_parse_from(["escil", "--source", "holder", "--mode", "gray", "--depth", "16", "-r", "100", "--area", "0,0,5,2.54", "--samples", "2", "-o", out.to_str().unwrap()]);
        let a = cli.unwrap().args;
        let req = scan_request(&a, None, 0, None);
        assert_eq!((req.source, req.gamma, req.samples), (Source::Transparency, escil::esci::job::gamma::LINEAR, 2));
        // 19 x 10 px, two readings per line: 20 rows sent.
        let rows: Vec<u8> = (0..19 * 20u16).flat_map(|v| (v * 100).to_le_bytes()).collect();
        let t = MockTransport::new(scan_image_script(&req, &rows, 100));
        scan(t, &req, &out, &crate::progress::Stderr).unwrap();
        let img = tiff::read(&out).unwrap();
        assert_eq!((img.width, img.height, img.color), (19, 10, ColorFormat::Gray16));
        // Row 0 is the mean of rows 0 and 1 as sent.
        assert_eq!(u16::from_le_bytes([img.data[0], img.data[1]]), (19 * 100) / 2);

        // Each source and its default transfer curve.
        let req_for = |src: &str| {
            let a = crate::testcli::Scan::try_parse_from(["escil", "--source", src]).unwrap().args;
            let r = scan_request(&a, None, 0, None);
            (r.source, r.gamma)
        };
        assert_eq!(req_for("flatbed"), (Source::Flatbed, escil::esci::job::gamma::G18));
        assert_eq!(req_for("glass"), (Source::TransparencyArea2, escil::esci::job::gamma::LINEAR));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn infrared_file_name() {
        assert_eq!(ir_path(std::path::Path::new("dir/roll-01.tiff")), PathBuf::from("dir/roll-01-ir.tiff"));
        assert_eq!(ir_path(std::path::Path::new("scan")), PathBuf::from("scan-ir.tiff"));
    }

    /// The previews of the sample rolls in `captures/` and what detection
    /// finds on them, checked by eye: strips, then frames, in mm as
    /// `escil frames` prints them. Each roll's README gives the same areas.
    const ROLLS: [(&str, &[&str], &[&str]); 6] = [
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
            let mm = |rects: &[filmscan::frames::Rect]| -> Vec<String> {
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

        let v850 = escil::model::lookup(escil::EPSON_VID, 0x0151);
        assert!(check_scanner(v850, holder, true).is_ok());
        let no_film = escil::Model { has_tpu: false, has_ice: false, ..*v850.unwrap() };
        assert!(err(check_scanner(Some(&no_film), holder, false)).contains("transparency unit"));
        assert!(check_scanner(Some(&no_film), SourceArg::Flatbed, false).is_ok());
        let no_ice = escil::Model { has_ice: false, ..*v850.unwrap() };
        assert!(err(check_scanner(Some(&no_ice), holder, true)).contains("Digital ICE"));
        let esci2 = escil::Model { command_set: escil::CommandSet::Esci2, ..*v850.unwrap() };
        assert!(err(check_scanner(Some(&esci2), holder, false)).contains("ESC/I scanners"));
        assert!(check_scanner(None, holder, false).is_err());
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
        use escil::transport::mock::Step;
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
        let err = scan_frames_with(&mut s, &a, None, &r).unwrap_err();
        assert!(err.downcast_ref::<Cancelled>().is_some(), "{err}");
        assert!(s.into_inner().finished(), "the script is played to its end");
        // Frame 1 is kept, frame 2 not written, nothing converted.
        assert_eq!(scanned_frames(&prefix).iter().map(|f| f.0).collect::<Vec<_>>(), [1]);
        assert!(!d.join("roll-01-positive.tiff").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn transfers_are_shown_in_mib() {
        let e = Event::Transfer { got: 3 << 20, total: 12 << 20 };
        assert_eq!(e.to_string(), " 25.0%  3.0 / 12.0 MiB");
        assert_eq!(crate::progress::percent(5, 0), 500.0, "an empty total does not divide by zero");
    }
}
