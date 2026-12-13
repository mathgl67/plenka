//! Scanning: previews, frame detection, scans with or without infrared.

use crate::args::*;
use crate::imageops::*;
use crate::output::*;
use crate::tiff;
use anyhow::{Context, Result};
use escil::esci::job::{ColorFormat, ScanRequest};
use escil::esci::Esci;
use escil::transport::Transport;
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

pub(crate) fn scan_ice<T: escil::transport::Transport>(t: T, req: &ScanRequest, ir_depth: u8, output: &std::path::Path) -> Result<()> {
    let mut s = Esci::new(t);
    let ir_color = if ir_depth == 8 { ColorFormat::Gray8 } else { ColorFormat::Gray16 };
    let start = Instant::now();
    let mut last = Instant::now();
    let mut pass = 0;
    let mut progress = |got: u64, total: u64| {
        if got == 0 || got < 1 {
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
            FilmArg::Negative | FilmArg::ColorNegative => filmscan::frames::Film::Negative,
            FilmArg::Positive => filmscan::frames::Film::Positive,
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
