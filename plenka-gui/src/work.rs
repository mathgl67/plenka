//! The work done off the interface thread: measuring the frames of a roll
//! (with their reduced copies), rendering previews, exporting. Results come
//! back as [`Msg`]s; each job is stopped by its own flag or generation.

use eframe::egui;
use plenka_roll::convert::{self, Measured, Proxy, RollAnalysis, RollFrame};
use plenka_epson::esci::Esci;
use plenka_epson::transport::Transport;
use plenka_roll::progress::{Event, Pass, Report};
use plenka_roll::scanning;
use plenka_roll::settings::{AreaMm, ColorSpaceArg, ConvertArgs, OutFormat, ScanFramesArgs};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

/// Long edge of the reduced frames kept for previews, in pixels.
pub const PROXY_EDGE: usize = 800;

/// What the work sends back.
pub enum Msg {
    /// A line of the report.
    Line(String),
    /// Frame `index` measured, by the measuring started as `round`.
    Measured { round: u64, index: usize, measured: Arc<Measured>, proxy: Arc<Proxy> },
    Failed { round: u64, index: usize, error: String },
    /// The roll's analysis behind the previews of `generation`.
    Analysis { generation: u64, analysis: Arc<RollAnalysis> },
    /// A frame rendered at full size, for the analysis of `generation`.
    Detail { index: usize, generation: u64, result: Result<Detail, String> },
    /// A frame's preview; generation 0 is the frame alone, before the roll.
    Preview { index: usize, generation: u64, image: egui::ColorImage },
    /// The export reached frame `index` of `count` in `pass`.
    ExportFrame { pass: Pass, index: usize, count: usize },
    /// The export finished: how dusty each frame is, where measured.
    ExportDone(Result<Vec<Option<convert::Dirt>>, String>),
    /// The holder's preview, and the frames found on it.
    HolderPreview(Result<HolderPreview, String>),
    /// The scan reached frame `index` of `count`.
    ScanFrame { index: usize, count: usize },
    /// A transfer from the scanner, percent done.
    Transfer(f64),
    /// A frame's scan is written (with its infrared pass): the roll can
    /// show it while the next ones are scanned.
    FrameScanned(std::path::PathBuf),
    /// The frames are scanned (or the scan failed, or was stopped).
    ScanDone(Result<(), String>),
}

/// A report that sends to the interface, and wakes it.
#[derive(Clone)]
pub struct ToApp {
    pub tx: Sender<Msg>,
    pub ctx: egui::Context,
    pub cancel: Arc<AtomicBool>,
}

impl ToApp {
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }
}

impl Report for ToApp {
    fn event(&self, e: Event<'_>) {
        match e {
            Event::Frame { pass, index, count, .. } => {
                self.send(Msg::Line(e.to_string()));
                self.send(Msg::ExportFrame { pass, index, count });
            }
            Event::Transfer { got, total } => self.send(Msg::Transfer(plenka_roll::progress::percent(got, total))),
            _ => self.send(Msg::Line(e.to_string())),
        }
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// A report that keeps nothing (provisional analyses).
struct Quiet;

impl Report for Quiet {
    fn event(&self, _: Event<'_>) {}
}

/// How many frames to work on at once: a full frame at 4800 dpi takes
/// about a gigabyte while it is measured.
fn workers(limit: usize) -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, limit)
}

/// The settings a preview is rendered with: the frame's, drawn in sRGB on
/// the screen, nothing written.
fn preview_args(a: &ConvertArgs) -> ConvertArgs {
    let mut p = a.clone();
    p.color_space = ColorSpaceArg::Srgb;
    p.contact = None;
    p.contact_sheet = false;
    p.extra.clear();
    p.resize = None;
    p.format = Some(OutFormat::Tiff);
    p
}

/// Render the preview of `frame` (index `i` in `roll`'s frames).
fn preview(frame: &RollFrame, i: usize, m: &Measured, proxy: &Proxy, roll: &RollAnalysis, a: &ConvertArgs) -> anyhow::Result<egui::ColorImage> {
    let fa = preview_args(frame.args.as_ref().unwrap_or(a));
    let an = convert::with_own_exposure(roll.of_frame(i), frame);
    let number = plenka_roll::files::frame_number(&frame.input, i);
    let out = convert::render(proxy.frame(proxy.picture(&fa, roll, m)), &an, roll.rotations[i], OutFormat::Tiff, &fa, number, &Quiet)?;
    Ok(egui::ColorImage::from_rgb([out.width, out.height], &rgb(out)?))
}

/// A rendered frame's pixels, 8-bit RGB.
fn rgb(out: convert::Rendered) -> anyhow::Result<Vec<u8>> {
    let planes = out.planes.expect("rendered for the screen");
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Ok(match &planes[..] {
        [g] => g.iter().flat_map(|&v| [byte(v); 3]).collect(),
        [r, g, b] => r.iter().zip(g).zip(b).flat_map(|((&r, &g), &b)| [byte(r), byte(g), byte(b)]).collect(),
        _ => anyhow::bail!("{} planes", planes.len()),
    })
}

/// Side of the tiles a full-size frame is cut into (textures have a
/// largest size).
const TILE: usize = 2048;

/// A frame at full size, for the frame view: the image, and copies
/// halved down to about the preview's size (the screen's textures have no
/// mipmaps: drawing a large image small would alias).
pub struct Detail {
    pub width: usize,
    pub height: usize,
    /// Level `k` is the frame halved `k` times, cut in tiles: each tile's
    /// place (pixels of that level) and its image.
    pub levels: Vec<Vec<([usize; 2], egui::ColorImage)>>,
}

/// `rgb` (`w` x `h`) halved, by 2 x 2 averages.
fn halve(rgb: &[u8], w: usize, h: usize) -> (Vec<u8>, usize, usize) {
    let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = Vec::with_capacity(nw * nh * 3);
    for y in 0..nh {
        let (y0, y1) = (2 * y, (2 * y + 1).min(h - 1));
        for x in 0..nw {
            let (x0, x1) = (2 * x, (2 * x + 1).min(w - 1));
            for c in 0..3 {
                let at = |x: usize, y: usize| rgb[(y * w + x) * 3 + c] as u32;
                out.push(((at(x0, y0) + at(x1, y0) + at(x0, y1) + at(x1, y1) + 2) / 4) as u8);
            }
        }
    }
    (out, nw, nh)
}

/// `rgb` (`w` x `h`) cut in tiles of [`TILE`] pixels.
fn tiles(rgb: &[u8], w: usize, h: usize) -> Vec<([usize; 2], egui::ColorImage)> {
    let mut out = Vec::new();
    for y0 in (0..h).step_by(TILE) {
        for x0 in (0..w).step_by(TILE) {
            let (tw, th) = (TILE.min(w - x0), TILE.min(h - y0));
            let mut t = Vec::with_capacity(tw * th * 3);
            for y in y0..y0 + th {
                t.extend_from_slice(&rgb[(y * w + x0) * 3..(y * w + x0 + tw) * 3]);
            }
            out.push(([x0, y0], egui::ColorImage::from_rgb([tw, th], &t)));
        }
    }
    out
}

impl Detail {
    fn new(rgb: Vec<u8>, width: usize, height: usize, smallest: usize) -> Detail {
        let mut levels = vec![tiles(&rgb, width, height)];
        let (mut img, mut w, mut h) = (rgb, width, height);
        while w.max(h) / 2 >= smallest {
            (img, w, h) = halve(&img, w, h);
            levels.push(tiles(&img, w, h));
        }
        Detail { width, height, levels }
    }
}

/// Render frame `it` (index `k` in `roll`'s frames) at full size, as the
/// export would, and send it.
pub fn detail(it: Item, k: usize, roll: Arc<RollAnalysis>, a: ConvertArgs, generation: u64, to: ToApp) {
    std::thread::spawn(move || {
        let result = (|| {
            let fa = preview_args(it.frame.args.as_ref().unwrap_or(&a));
            let frame = convert::load_frame(&it.frame, &fa, it.measured.mask.as_deref(), roll.picture(&it.measured), &Quiet)?;
            let an = convert::with_own_exposure(roll.of_frame(k), &it.frame);
            let number = plenka_roll::files::frame_number(&it.frame.input, k);
            let out = convert::render(frame, &an, roll.rotations[k], OutFormat::Tiff, &fa, number, &Quiet)?;
            let (w, h) = (out.width, out.height);
            Ok(Detail::new(rgb(out)?, w, h, PROXY_EDGE))
        })();
        to.send(Msg::Detail { index: it.index, generation, result: result.map_err(|e: anyhow::Error| format!("{e:#}")) });
    });
}

/// Measure the frames (each with its index in the roll), a few at a time,
/// each with its reduced copy, and show it at once on its own analysis (the
/// roll's comes when all are measured). `round` tells this measuring's
/// results from an older one's.
pub fn measure(frames: Vec<(usize, RollFrame)>, a: ConvertArgs, round: u64, to: ToApp) {
    std::thread::spawn(move || {
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..workers(3) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= frames.len() || to.cancelled() {
                            break;
                        }
                        let (index, f) = (frames[i].0, &frames[i].1);
                        match convert::measure_with_proxy(f, &a, PROXY_EDGE, &to) {
                            Ok((m, proxy)) => {
                                let alone = convert::analyse_roll(std::slice::from_ref(f), std::slice::from_ref(&m), &a, &Quiet)
                                    .and_then(|roll| preview(f, 0, &m, &proxy, &roll, &a));
                                to.send(Msg::Measured { round, index, measured: Arc::new(m), proxy: Arc::new(proxy) });
                                match alone {
                                    Ok(image) => to.send(Msg::Preview { index, generation: 0, image }),
                                    Err(e) => to.send(Msg::Line(format!("{}: {e:#}", f.input.display()))),
                                }
                            }
                            Err(e) => to.send(Msg::Failed { round, index, error: format!("{e:#}") }),
                        }
                    }
                });
            }
        });
    });
}

/// A measured frame for the roll's render: its index in the interface.
#[derive(Clone)]
pub struct Item {
    pub index: usize,
    pub frame: RollFrame,
    pub measured: Arc<Measured>,
    pub proxy: Arc<Proxy>,
}

/// Analyse the roll and render the previews of `only` (all without it),
/// unless a newer generation starts.
pub fn render(items: Vec<Item>, a: ConvertArgs, generation: u64, current: Arc<AtomicU64>, only: Option<usize>, to: ToApp) {
    std::thread::spawn(move || {
        let frames: Vec<RollFrame> = items.iter().map(|it| it.frame.clone()).collect();
        let measured: Vec<&Measured> = items.iter().map(|it| &*it.measured).collect();
        let roll = match convert::analyse_roll(&frames, &measured, &a, &Quiet) {
            Ok(r) => r,
            Err(e) => return to.send(Msg::Line(format!("analysis: {e:#}"))),
        };
        let todo: Vec<usize> = (0..items.len()).filter(|&k| only.is_none_or(|i| items[k].index == i)).collect();
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..workers(8) {
                s.spawn(|| {
                    loop {
                        let n = next.fetch_add(1, Ordering::Relaxed);
                        if n >= todo.len() || current.load(Ordering::Relaxed) != generation {
                            break;
                        }
                        let k = todo[n];
                        let it = &items[k];
                        match preview(&it.frame, k, &it.measured, &it.proxy, &roll, &a) {
                            Ok(image) => to.send(Msg::Preview { index: it.index, generation, image }),
                            Err(e) => to.send(Msg::Line(format!("{}: {e:#}", it.frame.input.display()))),
                        }
                    }
                });
            }
        });
        to.send(Msg::Analysis { generation, analysis: Arc::new(roll) });
    });
}

/// Convert the roll to its positives, as `plenka convert` does.
pub fn export(frames: Vec<RollFrame>, a: ConvertArgs, to: ToApp) {
    std::thread::spawn(move || {
        let result = (|| {
            if let Some(dir) = frames.first().and_then(|f| f.output.parent()) {
                std::fs::create_dir_all(dir)?;
            }
            convert::convert_roll(&frames, &a, &to)
        })();
        to.send(Msg::ExportDone(result.map_err(|e| format!("{e:#}"))));
    });
}

/// Opens the scanner for the holder (`ice`: with infrared), its notes to
/// the report: the session and the model's name. Tests give a scripted
/// scanner.
pub type Opener = Arc<dyn Fn(bool, &dyn Report) -> anyhow::Result<(Esci<Box<dyn Transport>>, Option<String>)> + Send + Sync>;

/// The scanner plugged in.
pub fn usb_scanner() -> Opener {
    Arc::new(|ice, r| scanning::open_holder(None, ice, r).map(|(s, model)| (s, model.map(str::to_string))))
}

/// The holder's preview for the interface.
pub struct HolderPreview {
    pub image: egui::ColorImage,
    /// Its resolution (dpi).
    pub dpi: f64,
    /// The frames found, mm (left, top, width, height) in the holder.
    pub areas: Vec<AreaMm>,
    /// The holder's black level (color film).
    pub black: Option<[f32; 3]>,
}

/// A linear scan for the screen, brightest at white, as on a light table.
pub fn linear_image(img: &plenka_epson::esci::job::Image) -> egui::ColorImage {
    let planes: Vec<Vec<f32>> = (0..img.color.samples_per_pixel() as usize).map(|c| plenka_roll::imageops::plane(img, c)).collect();
    let top = planes.iter().flat_map(|p| p.iter()).fold(1e-6f32, |m, &v| m.max(v));
    let byte = |v: f32| ((v / top).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
    let rgb: Vec<u8> = match &planes[..] {
        [r, g, b] => r.iter().zip(g).zip(b).flat_map(|((&r, &g), &b)| [byte(r), byte(g), byte(b)]).collect(),
        _ => planes[0].iter().flat_map(|&v| [byte(v); 3]).collect(),
    };
    egui::ColorImage::from_rgb([img.width as usize, img.height as usize], &rgb)
}

/// Scan the holder's preview (written as `<prefix>-preview<batch>.tiff`
/// with its annotated copy) and find the frames.
pub fn scan_preview(open: Opener, a: ScanFramesArgs, prefix: String, batch: String, to: ToApp) {
    std::thread::spawn(move || {
        let result = (|| {
            let (mut s, _) = open(a.ice, &to)?;
            let p = scanning::preview(&mut s, &a, &prefix, &batch, &to)?;
            Ok(HolderPreview { image: linear_image(&p.image), dpi: p.image.resolution as f64, areas: p.areas_mm(), black: p.black })
        })();
        to.send(Msg::HolderPreview(result.map_err(|e: anyhow::Error| format!("{e:#}"))));
    });
}

/// Scan `areas` (mm in the holder) as frames `first`, `first + 1`… of the
/// roll at `prefix` (`<prefix>-NN.tiff`), never over an earlier scan.
pub fn scan_frames(open: Opener, a: ScanFramesArgs, areas: Vec<AreaMm>, first: u32, prefix: String, to: ToApp) {
    std::thread::spawn(move || {
        let result = (|| {
            let path = |i: usize| std::path::PathBuf::from(format!("{prefix}-{:02}.tiff", first + i as u32));
            if let Some(p) = (0..areas.len()).map(path).find(|p| p.exists()) {
                anyhow::bail!("{} already exists", p.display());
            }
            let (mut s, model) = open(a.ice, &to)?;
            for (i, &area) in areas.iter().enumerate() {
                to.send(Msg::ScanFrame { index: i, count: areas.len() });
                let n = first + i as u32;
                to.send(Msg::Line(format!("Frame {n} ({} of {}): {:.1} x {:.1} mm at {} dpi", i + 1, areas.len(), area.2, area.3, a.resolution)));
                scanning::scan_frame(&mut s, &a, area, &path(i), model.as_deref(), &a.convert_args, &to)?;
                to.send(Msg::FrameScanned(path(i)));
            }
            Ok(())
        })();
        to.send(Msg::ScanDone(result.map_err(|e: anyhow::Error| format!("{e:#}"))));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testroll::synthetic_roll;
    use plenka_roll::settings::CropArg;
    use std::sync::mpsc::{channel, Receiver};
    use std::time::Duration;

    fn next(rx: &Receiver<Msg>) -> Msg {
        rx.recv_timeout(Duration::from_secs(120)).expect("the work answers")
    }

    #[test]
    fn measure_then_render_then_export() {
        let d = synthetic_roll("work", 3);
        let frames: Vec<RollFrame> = plenka_roll::files::roll_scans(&d)
            .into_iter()
            .map(|(n, input)| RollFrame { output: d.join("positives").join(format!("r-{n:02}-positive.tiff")), input, ir: None, mask: None, args: None })
            .collect();
        assert_eq!(plenka_roll::files::roll_scans(&d).len(), 3);
        let a = ConvertArgs {
            crop: CropArg::None,
            rotate: vec![plenka_roll::settings::RotateEntry::At(plenka_roll::settings::Rotate::Angle(90))],
            ..Default::default()
        };
        let (tx, rx) = channel();
        let to = ToApp { tx, ctx: egui::Context::default(), cancel: Arc::new(AtomicBool::new(false)) };

        // Each frame measured, then shown on its own analysis.
        measure(frames.iter().cloned().enumerate().collect(), a.clone(), 1, to.clone());
        let (mut measured, mut provisional) = (vec![None; 3], 0);
        while measured.iter().any(Option::is_none) || provisional < 3 {
            match next(&rx) {
                Msg::Measured { index, measured: m, proxy, .. } => measured[index] = Some((m, proxy)),
                Msg::Preview { generation: 0, image, .. } => {
                    assert_eq!(image.resolution(), [200, 300], "turned a quarter");
                    provisional += 1;
                }
                Msg::Failed { error, .. } => panic!("{error}"),
                _ => {}
            }
        }
        // The roll's previews, newest generation.
        let items: Vec<Item> = frames
            .iter()
            .zip(measured)
            .enumerate()
            .map(|(index, (f, m))| {
                let (measured, proxy) = m.unwrap();
                Item { index, frame: f.clone(), measured, proxy }
            })
            .collect();
        render(items.clone(), a.clone(), 1, Arc::new(AtomicU64::new(1)), None, to.clone());
        let (mut shown, mut analysed) = (0, None);
        while shown < 3 || analysed.is_none() {
            match next(&rx) {
                Msg::Preview { generation: 1, .. } => shown += 1,
                Msg::Analysis { generation: 1, analysis } => {
                    assert_eq!(analysis.rotations, [90, 90, 90]);
                    analysed = Some(analysis);
                }
                _ => {}
            }
        }
        // A frame at full size, turned, in tiles of each level.
        detail(items[1].clone(), 1, analysed.unwrap(), a.clone(), 1, to.clone());
        loop {
            if let Msg::Detail { index, generation, result } = next(&rx) {
                let d = result.unwrap();
                assert_eq!((index, generation, d.width, d.height), (1, 1, 200, 300));
                assert_eq!(d.levels.len(), 1);
                assert_eq!(d.levels[0][0].1.resolution(), [200, 300]);
                break;
            }
        }
        let big = Detail::new(vec![7; 5000 * 3000 * 3], 5000, 3000, 800);
        let sizes: Vec<_> = big.levels.iter().map(|l| (l.len(), l.last().unwrap().0)).collect();
        assert_eq!(sizes, [(6, [4096, 2048]), (2, [2048, 0]), (1, [0, 0])]);
        assert_eq!(big.levels[2][0].1.resolution(), [1250, 750]);
        // The positives, as `plenka convert` writes them.
        export(frames.clone(), a, to);
        loop {
            if let Msg::ExportDone(r) = next(&rx) {
                r.unwrap();
                break;
            }
        }
        assert!(frames.iter().all(|f| f.output.exists()));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
