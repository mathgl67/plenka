//! Scanning: previews, frame detection, scans with or without infrared.

use crate::args::*;
use crate::convert::*;
use crate::device::*;
use crate::imageops::*;
use crate::output::*;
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
pub(crate) fn holder_black(preview: &escil::esci::job::Image, det: &filmscan::frames::Detection) -> Option<[f32; 3]> {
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

/// `<dir>/<stem>-ir.tiff` next to `output`.
pub(crate) fn ir_path(output: &std::path::Path) -> PathBuf {
    let stem = output.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    output.with_file_name(format!("{stem}-ir.tiff"))
}

pub(crate) fn scan_ice(t: Box<dyn Transport>, req: &ScanRequest, ir_depth: u8, output: &std::path::Path) -> Result<()> {
    let mut s = Esci::new(t);
    let ir_color = ModeArg::Gray.format(ir_depth);
    let start = Instant::now();
    let mut last = Instant::now();
    let mut pass = 0;
    let mut progress = |got: u64, total: u64| {
        if got == 0 {
            return;
        }
        if last.elapsed() > Duration::from_millis(500) || got >= total {
            last = Instant::now();
            eprint!("\r{:>5.1}%", got as f64 * 100.0 / total.max(1) as f64);
            if got >= total {
                pass += 1;
                eprintln!("  pass {pass} done at {:.0} s", start.elapsed().as_secs_f64());
            }
        }
    };
    let Some((rgb, ir)) = s.scan_ice(req, ir_color, false, &mut progress)? else {
        eprintln!("\nCancelled.");
        return Ok(());
    };
    write_tiff(&rgb, output)?;
    let irp = ir_path(output);
    write_tiff(&ir, &irp)?;
    eprintln!(
        "{} x {} px + infrared {} x {} in {:.0} s -> {}, {}",
        rgb.width,
        rgb.height,
        ir.width,
        ir.height,
        start.elapsed().as_secs_f64(),
        output.display(),
        irp.display()
    );
    Ok(())
}

pub(crate) fn frames_in(img: &escil::esci::job::Image, a: &DetectArgs) -> filmscan::frames::Detection {
    let opt = filmscan::frames::Options {
        film: match a.film {
            FilmArg::Bw | FilmArg::Color => filmscan::frames::Film::Negative,
            FilmArg::Slide => filmscan::frames::Film::Positive,
        },
        margin_mm: a.margin,
        min_frame_mm: a.min_frame,
        ..Default::default()
    };
    filmscan::frames::detect(&to_gray(img), &opt)
}

pub(crate) fn print_frames(det: &filmscan::frames::Detection, dpi: f64) {
    for (i, s) in det.strips.iter().enumerate() {
        let (l, t, w, h) = s.to_mm(dpi);
        println!("strip {}: {l:.1},{t:.1},{w:.1},{h:.1} mm  (film base {:.3})", i + 1, det.base_levels[i]);
    }
    for (i, f) in det.frames.iter().enumerate() {
        let (l, t, w, h) = f.to_mm(dpi);
        println!("frame {}: --area {l:.1},{t:.1},{w:.1},{h:.1}   ({w:.1} x {h:.1} mm)", i + 1);
    }
}

pub(crate) fn scan(t: Box<dyn Transport>, req: &ScanRequest, output: &std::path::Path) -> Result<()> {
    let mut s = Esci::new(t);
    let start = Instant::now();
    let mut last = Instant::now();
    let mut progress = |got: u64, total: u64| {
        if last.elapsed() > Duration::from_millis(250) || got >= total {
            last = Instant::now();
            eprint!("\r  {:>5.1}%  {:.1} / {:.1} MiB", got as f64 * 100.0 / total.max(1) as f64,
                got as f64 / 1048576.0, total as f64 / 1048576.0);
        }
    };
    eprintln!("Scanning {:?} {:?} at {} dpi...", req.source, req.color, req.resolution);
    let image = s.scan_image(req, &mut progress)?;
    eprintln!();
    let Some(image) = image else {
        eprintln!("Scan cancelled.");
        return Ok(());
    };
    eprintln!("Got {} x {} px in {:.1} s", image.width, image.height, start.elapsed().as_secs_f64());
    let file = std::io::BufWriter::new(std::fs::File::create(output).with_context(|| format!("create {}", output.display()))?);
    tiff::write(file, &image)?;
    eprintln!("Saved {}", output.display());
    Ok(())
}

/// What a scan asks of the film, checked before the scanner is opened.
pub(crate) fn check_scan_options(source: SourceArg, film: Option<FilmArg>, mode: ModeArg, ice: bool) -> Result<()> {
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
pub(crate) fn check_scanner(model: Option<&escil::Model>, source: SourceArg, ice: bool) -> Result<()> {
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
pub(crate) fn scan_command(a: &ScanArgs, scan_mode: u8, table_gain: Option<f64>) -> Result<()> {
    let ScanArgs { device, output, resolution, source, mode, depth, area, gamma, film, focus, ice, ir_depth, samples } = a;
    check_scan_options(*source, *film, *mode, *ice)?;
    let scanner = select(device.get())?;
    check_scanner(scanner.model, *source, *ice)?;
    let focus = match (*focus, scanner.model) {
        (Some(_), Some(m)) if !m.has_focus => {
            eprintln!(
                "warning: the {} has no focus command; --focus is ignored. Its focus follows \
                 the source: --source holder focuses on the holders (2.5 mm), --source glass on the glass (0.0 mm).",
                m.name
            );
            None
        }
        (f, _) => f,
    };
    let color = mode.format(*depth);
    let req = ScanRequest {
        source: match *source {
            SourceArg::Flatbed => Source::Flatbed,
            SourceArg::Holder => Source::Transparency,
            SourceArg::Glass => Source::TransparencyArea2,
        },
        color,
        resolution: *resolution,
        area: area.map(|(l, t, w, h)| (l / 25.4, t / 25.4, w / 25.4, h / 25.4)),
        gamma: gamma.unwrap_or(if *source == SourceArg::Flatbed { GammaArg::G18 } else { GammaArg::Linear }).code(),
        film_type: film.map_or(FilmType::Positive, |f| f.film_type()),
        focus,
        scanning_mode: scan_mode,
        table_gain,
        samples: *samples,
        ..Default::default()
    };
    if *ice {
        return scan_ice(transport(&scanner)?, &req, *ir_depth, output);
    }
    scan(transport(&scanner)?, &req, output)
}

/// `escil scan-frames`: preview the holder, find the frames, scan each one
/// and with `--convert` turn them into positives as one roll.
pub(crate) fn scan_frames(a: ScanFramesArgs) -> Result<()> {
    let ScanFramesArgs { device, output: prefix, dry_run, convert, resolution, mode, depth, gamma, ice, ir_depth, samples, detect, convert_args: conv } = a;
    if convert && gamma != GammaArg::Linear {
        bail!("--convert needs linear scans: --gamma 1.0");
    }
    if convert && detect.film == FilmArg::Slide {
        bail!("--convert is for negatives so far");
    }
    check_scan_options(SourceArg::Holder, Some(detect.film), mode, ice)?;
    let scanner = select(device.get())?;
    check_scanner(scanner.model, SourceArg::Holder, ice)?;
    let mut s = Esci::new(transport(&scanner)?);
    let film_type = detect.film.film_type();
    let color_film = detect.film == FilmArg::Color;
    let preview_req = ScanRequest {
        source: Source::Transparency,
        color: if color_film { ColorFormat::Rgb48 } else { ColorFormat::Gray16 },
        resolution: 100,
        gamma: escil::esci::job::gamma::LINEAR,
        film_type,
        ..Default::default()
    };
    eprintln!("Preview at 100 dpi...");
    let preview = s.scan_image(&preview_req, &mut |_, _| {})?.context("preview cancelled")?;
    let preview_path = PathBuf::from(format!("{prefix}-preview.tiff"));
    write_tiff(&preview, &preview_path)?;
    let det = frames_in(&preview, &detect);
    print_frames(&det, preview.resolution as f64);
    write_annotated(&preview, &det, std::path::Path::new(&format!("{prefix}-preview-frames.tiff")))?;
    if det.frames.is_empty() {
        bail!("no frames found; check {prefix}-preview-frames.tiff");
    }
    let mut conv = conv;
    if color_film && conv.black.is_none() {
        conv.black = holder_black(&preview, &det);
        if let Some(b) = conv.black {
            eprintln!("black level from the holder: {:.4},{:.4},{:.4}", b[0], b[1], b[2]);
        }
    }
    if dry_run {
        return Ok(());
    }
    let color = mode.format(depth);
    let dpi = preview.resolution as f64;
    let mut scanned = Vec::new();
    // How dusty each frame is (infrared, measured right after its scan),
    // and the command that scans it again.
    let mut dirt: Vec<(usize, String, Dirt)> = Vec::new();
    let mut rescan: Vec<String> = Vec::new();
    for (i, f) in det.frames.iter().enumerate() {
        let (l, t, w, h) = f.to_mm(dpi);
        let req = ScanRequest {
            source: Source::Transparency,
            color,
            resolution,
            area: Some((l / 25.4, t / 25.4, w / 25.4, h / 25.4)),
            gamma: gamma.code(),
            film_type,
            samples,
            ..Default::default()
        };
        let out = PathBuf::from(format!("{prefix}-{:02}.tiff", i + 1));
        rescan.push(
            ScanArgs {
                device: device.clone(),
                output: out.clone(),
                resolution,
                source: SourceArg::Holder,
                mode,
                depth,
                area: Some((l, t, w, h)),
                // Linear is the default for the holder.
                gamma: Some(gamma).filter(|&g| g != GammaArg::Linear),
                film: Some(detect.film),
                focus: None,
                ice,
                ir_depth,
                samples,
            }
            .command_line(),
        );
        eprintln!("Frame {} of {}: {:.1} x {:.1} mm at {} dpi", i + 1, det.frames.len(), w, h, resolution);
        let start = Instant::now();
        let mut last = Instant::now();
        let mut progress = |got: u64, total: u64| {
            if last.elapsed() > Duration::from_millis(500) || got >= total {
                last = Instant::now();
                eprint!("\r  {:>5.1}%", got as f64 * 100.0 / total.max(1) as f64);
            }
        };
        let (img, ir) = if ice {
            let Some((img, ir)) = s.scan_ice(&req, ModeArg::Gray.format(ir_depth), false, &mut progress)? else {
                eprintln!("\nCancelled.");
                return Ok(());
            };
            (img, Some(ir))
        } else {
            let Some(img) = s.scan_image(&req, &mut progress)? else {
                eprintln!("\nCancelled.");
                return Ok(());
            };
            (img, None)
        };
        eprintln!("\r  {} x {} px in {:.0} s -> {}", img.width, img.height, start.elapsed().as_secs_f64(), out.display());
        write_tiff(&img, &out)?;
        let mut mask = None;
        if let Some(ir) = &ir {
            write_tiff(ir, &ir_path(&out))?;
            let planes: Vec<Vec<f32>> = (0..3).map(|c| plane(&img, c)).collect();
            let rep = infrared_defects(&img, &planes, ir, &conv)?;
            let d = Dirt::Infrared(rep.defect_pixels as f64 * 100.0 / (img.width as f64 * img.height as f64));
            let warn = if d.too_much(&conv) { "  <- dusty: clean the film and scan this frame again" } else { "" };
            eprintln!("  dust: {}{warn}", d.describe());
            dirt.push((i, out.display().to_string(), d));
            mask = Some(rep.mask);
        }
        if convert {
            scanned.push(RollFrame {
                ir: ir.as_ref().map(|_| ir_path(&out)),
                output: PathBuf::from(format!("{prefix}-{:02}-positive.{}", i + 1, conv.format.unwrap_or(OutFormat::Tiff).ext())),
                input: out,
                // Found above: the conversion repairs without detecting again.
                mask,
            });
        }
    }
    if convert {
        // Infrared dirt is already measured; the conversion adds B&W dust.
        let measured = convert_roll(&scanned, &conv)?;
        for (i, d) in measured.into_iter().enumerate() {
            if let Some(d @ Dirt::Specks(_)) = d {
                dirt.push((i, scanned[i].input.display().to_string(), d));
            }
        }
    }
    report_dirt(&dirt, &conv, &|i| rescan.get(i).cloned());
    Ok(())
}
