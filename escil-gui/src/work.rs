//! The work done off the interface thread: measuring the frames of a roll
//! (with their reduced copies), rendering previews, exporting. Results come
//! back as [`Msg`]s; each job is stopped by its own flag or generation.

use eframe::egui;
use escil_roll::convert::{self, Measured, Proxy, RollAnalysis, RollFrame};
use escil_roll::progress::{Event, Pass, Report};
use escil_roll::settings::{ColorSpaceArg, ConvertArgs, OutFormat};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

/// Long edge of the reduced frames kept for previews, in pixels.
pub const PROXY_EDGE: usize = 800;

/// What the work sends back.
pub enum Msg {
    /// A line of the report.
    Line(String),
    Measured { index: usize, measured: Arc<Measured>, proxy: Arc<Proxy> },
    Failed { index: usize, error: String },
    /// The roll's analysis behind the previews of `generation`.
    Analysis { generation: u64, analysis: Box<RollAnalysis> },
    /// A frame's preview; generation 0 is the frame alone, before the roll.
    Preview { index: usize, generation: u64, image: egui::ColorImage },
    /// The export reached frame `index` of `count` in `pass`.
    ExportFrame { pass: Pass, index: usize, count: usize },
    ExportDone(Result<(), String>),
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
            Event::Transfer { .. } => {}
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
    p.extra.clear();
    p.resize = None;
    p.format = Some(OutFormat::Tiff);
    p
}

/// Render the preview of `frame` (index `i` in `roll`'s frames).
fn preview(frame: &RollFrame, i: usize, m: &Measured, proxy: &Proxy, roll: &RollAnalysis, a: &ConvertArgs) -> anyhow::Result<egui::ColorImage> {
    let fa = preview_args(frame.args.as_ref().unwrap_or(a));
    let an = convert::with_own_exposure(roll.of_frame(i), frame);
    let number = escil_roll::roll::frame_number(&frame.input, i);
    let out = convert::render(proxy.frame(roll.picture(m)), &an, roll.rotations[i], OutFormat::Tiff, &fa, number, &Quiet)?;
    let planes = out.planes.expect("rendered for the screen");
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let rgb: Vec<u8> = match &planes[..] {
        [g] => g.iter().flat_map(|&v| [byte(v); 3]).collect(),
        [r, g, b] => r.iter().zip(g).zip(b).flat_map(|((&r, &g), &b)| [byte(r), byte(g), byte(b)]).collect(),
        _ => anyhow::bail!("{} planes", planes.len()),
    };
    Ok(egui::ColorImage::from_rgb([out.width, out.height], &rgb))
}

/// Measure every frame, a few at a time, each with its reduced copy, and
/// show it at once on its own analysis (the roll's comes when all are
/// measured).
pub fn measure(frames: Vec<RollFrame>, a: ConvertArgs, to: ToApp) {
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
                        let f = &frames[i];
                        match convert::measure_with_proxy(f, &a, PROXY_EDGE, &to) {
                            Ok((m, proxy)) => {
                                let alone = convert::analyse_roll(std::slice::from_ref(f), std::slice::from_ref(&m), &a, &Quiet)
                                    .and_then(|roll| preview(f, 0, &m, &proxy, &roll, &a));
                                to.send(Msg::Measured { index: i, measured: Arc::new(m), proxy: Arc::new(proxy) });
                                match alone {
                                    Ok(image) => to.send(Msg::Preview { index: i, generation: 0, image }),
                                    Err(e) => to.send(Msg::Line(format!("{}: {e:#}", f.input.display()))),
                                }
                            }
                            Err(e) => to.send(Msg::Failed { index: i, error: format!("{e:#}") }),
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
        to.send(Msg::Analysis { generation, analysis: Box::new(roll) });
    });
}

/// Convert the roll to its positives, as `escil convert` does.
pub fn export(frames: Vec<RollFrame>, a: ConvertArgs, to: ToApp) {
    std::thread::spawn(move || {
        let result = (|| {
            if let Some(dir) = frames.first().and_then(|f| f.output.parent()) {
                std::fs::create_dir_all(dir)?;
            }
            convert::convert_roll(&frames, &a, &to).map(|_| ())
        })();
        to.send(Msg::ExportDone(result.map_err(|e| format!("{e:#}"))));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use escil::esci::job::{ColorFormat, Image};
    use escil_roll::settings::CropArg;
    use std::sync::mpsc::{channel, Receiver};
    use std::time::Duration;

    /// A color negative of a gray ramp, `exposure` stops off.
    fn negative(w: u32, h: u32, exposure: f32) -> Image {
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                for c in 0..3 {
                    let base = [0.34f32, 0.23, 0.17][c];
                    let gamma = [0.52f32, 0.6, 0.78][c];
                    let tex = ((x * 7 + y * 13) % 11) as f32 / 11.0 * 0.05;
                    let log_l = -2.0 + 2.0 * x as f32 / (w - 1) as f32 + tex + exposure;
                    let t = base * 10f32.powf(-(0.05 + gamma * (log_l + 2.0)));
                    data.extend_from_slice(&((t.clamp(0.0, 1.0) * 65535.0).round() as u16).to_le_bytes());
                }
            }
        }
        Image { width: w, height: h, color: ColorFormat::Rgb48, resolution: 2400, data }
    }

    fn next(rx: &Receiver<Msg>) -> Msg {
        rx.recv_timeout(Duration::from_secs(120)).expect("the work answers")
    }

    #[test]
    fn measure_then_render_then_export() {
        let d = std::env::temp_dir().join(format!("escil-gui-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let frames: Vec<RollFrame> = (1..=3)
            .map(|n| {
                let input = d.join(format!("r-{n:02}.tiff"));
                escil_roll::tiff::write(std::fs::File::create(&input).unwrap(), &negative(300, 200, -0.2 * n as f32)).unwrap();
                RollFrame { output: d.join("positives").join(format!("r-{n:02}-positive.tiff")), input, ir: None, mask: None, args: None }
            })
            .collect();
        assert_eq!(escil_roll::scanning::roll_scans(&d).len(), 3);
        let a = ConvertArgs {
            crop: CropArg::None,
            rotate: vec![escil_roll::settings::RotateEntry::At(escil_roll::settings::Rotate::Angle(90))],
            ..Default::default()
        };
        let (tx, rx) = channel();
        let to = ToApp { tx, ctx: egui::Context::default(), cancel: Arc::new(AtomicBool::new(false)) };

        // Each frame measured, then shown on its own analysis.
        measure(frames.clone(), a.clone(), to.clone());
        let (mut measured, mut provisional) = (vec![None; 3], 0);
        while measured.iter().any(Option::is_none) || provisional < 3 {
            match next(&rx) {
                Msg::Measured { index, measured: m, proxy } => measured[index] = Some((m, proxy)),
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
        render(items, a.clone(), 1, Arc::new(AtomicU64::new(1)), None, to.clone());
        let (mut shown, mut analysed) = (0, false);
        while shown < 3 || !analysed {
            match next(&rx) {
                Msg::Preview { generation: 1, .. } => shown += 1,
                Msg::Analysis { generation: 1, analysis } => {
                    analysed = true;
                    assert_eq!(analysis.rotations, [90, 90, 90]);
                }
                _ => {}
            }
        }
        // The positives, as `escil convert` writes them.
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
