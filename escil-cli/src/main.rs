use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use escil::esci2::codec::Tokenizer;
use escil::esci2::parse::write_tree;
use escil::esci::job::{ColorFormat, FilmType, ScanRequest, Source};
use escil::esci::Esci;
use escil::esci2::{Dict, Esci2, Fcc, Mode};
use escil::CommandSet;
mod icc;
mod tiff;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use escil::transport::{Trace, Transport, UsbTransport};

#[derive(Parser)]
#[command(name = "escil", version, about = "Open-source Epson scanner tool")]
struct Cli {
    /// Device to use, as VID:PID in hex (default: first known scanner)
    #[arg(long, short, global = true)]
    device: Option<String>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List connected Epson devices
    List,
    /// List models known to escil
    Models,
    /// Query the scanner (identity, capabilities, status)
    Info,
    /// Scan to a TIFF file
    Scan {
        /// Output file
        #[arg(short, long, default_value = "scan.tiff")]
        output: PathBuf,
        /// Resolution in dpi
        #[arg(short, long, default_value_t = 150)]
        resolution: u32,
        /// Light source
        #[arg(long, value_enum, default_value_t = SourceArg::Flatbed)]
        source: SourceArg,
        /// Color mode
        #[arg(long, value_enum, default_value_t = ModeArg::Color)]
        mode: ModeArg,
        /// Bits per channel
        #[arg(long, default_value_t = 8, value_parser = parse_depth)]
        depth: u8,
        /// Area in millimetres: left,top,width,height (default: whole source)
        #[arg(long, value_parser = parse_area)]
        area: Option<(f64, f64, f64, f64)>,
        /// Linear gamma (1.0) instead of 1.8
        #[arg(long)]
        linear: bool,
        /// Film type for the transparency unit (B&W negatives: positive, then escil invert)
        #[arg(long, value_enum, default_value_t = FilmArg::Positive)]
        film: FilmArg,
        /// Focus position in mm (-2 to 6; default: leave as is)
        #[arg(long, allow_hyphen_values = true)]
        focus: Option<f64>,
        /// Digital ICE: also scan the infrared channel to <output>-ir.tiff (--source tpu)
        #[arg(long)]
        ice: bool,
        /// Bits of the infrared pass with --ice: 8 (Epson Scan) or 16 (VueScan)
        #[arg(long, default_value_t = 8, value_parser = parse_depth)]
        ir_depth: u8,
        /// Experimental: FS W scanning mode byte (VueScan uses 1)
        #[arg(long, default_value_t = 0)]
        scan_mode: u8,
        /// Experimental: send linear R,G,B gamma tables with this gain (VueScan: 3.6)
        #[arg(long)]
        table_gain: Option<f64>,
        /// Readings averaged per output line: the scan runs at N times the
        /// vertical resolution (VueScan's "Number of samples"); N times slower
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=4))]
        samples: u32,
    },
    /// Experiment with focus: optionally select a source, set ESC p, read ESC q
    Focus {
        /// Raw ESC p value in hex (e.g. 40, 59, ff), or nothing to only read
        value: Option<String>,
        /// Select the transparency unit (ESC e 1) first
        #[arg(long)]
        tpu: bool,
    },
    /// Find the frames in a transparency unit preview TIFF
    Frames {
        /// Preview written by `escil scan --source tpu ...`
        preview: PathBuf,
        #[command(flatten)]
        detect: DetectArgs,
        /// Write an annotated 8-bit copy of the preview with the frames drawn
        #[arg(long)]
        annotate: Option<PathBuf>,
    },
    /// Preview the transparency unit, find the frames, scan each one
    ScanFrames {
        /// Output prefix: files are <prefix>-01.tiff, <prefix>-02.tiff, ...
        #[arg(short, long, default_value = "frame")]
        prefix: String,
        /// Resolution of the frame scans in dpi
        #[arg(short, long, default_value_t = 2400)]
        resolution: u32,
        /// Color mode
        #[arg(long, value_enum, default_value_t = ModeArg::Color)]
        mode: ModeArg,
        /// Bits per channel
        #[arg(long, default_value_t = 16, value_parser = parse_depth)]
        depth: u8,
        /// Gamma 1.8 instead of linear
        #[arg(long)]
        gamma18: bool,
        #[command(flatten)]
        detect: DetectArgs,
        /// Only preview and detect, do not scan the frames
        #[arg(long)]
        dry_run: bool,
        /// Also write a positive of each frame (<prefix>-NN-positive.tiff)
        #[arg(long)]
        invert: bool,
        /// Digital ICE: infrared pass for each frame (<prefix>-NN-ir.tiff), used by --invert
        /// to remove dust and scratches. Color film only.
        #[arg(long)]
        ice: bool,
        /// Bits of the infrared pass with --ice: 8 (Epson Scan) or 16 (VueScan)
        #[arg(long, default_value_t = 8, value_parser = parse_depth)]
        ir_depth: u8,
        /// Readings averaged per output line: the scan runs at N times the
        /// vertical resolution (VueScan's "Number of samples"); N times slower
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=4))]
        samples: u32,
        /// Conversion settings (with --invert)
        #[command(flatten)]
        convert: ConvertArgs,
    },
    /// Convert negative scans (linear TIFFs, B&W or color) to positives
    Invert {
        /// Linear negative scans; several are converted as one roll.
        /// <name>-ir.tiff next to a color scan is used as its infrared pass;
        /// files named *-ir.tiff or *-positive.tiff are skipped
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Output file, or with several inputs a directory, where each
        /// positive is named <name>-positive.tiff
        #[arg(short, long)]
        output: PathBuf,
        /// Do not use the infrared passes found next to the scans
        #[arg(long)]
        no_ir: bool,
        #[command(flatten)]
        convert: ConvertArgs,
    },
    /// Remove dust specks from a positive gray TIFF (bright specks)
    Dust {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        /// Also write the filled mask (white = filled)
        #[arg(long)]
        mask: Option<PathBuf>,
        #[command(flatten)]
        dust: DustArgs,
    },
    /// Compare the sharpness of TIFF files written by `escil scan`
    Sharpness {
        files: Vec<PathBuf>,
    },
    /// Try safe handshakes with short timeouts and print the raw replies
    Probe,
    /// Send one request and dump the raw reply (for protocol exploration)
    Raw {
        /// Four-character request code, e.g. INFO, CAPA, STAT, RESA
        code: String,
        /// Send it in control mode instead of inquiry mode
        #[arg(long)]
        control: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::List => list(),
        Command::Models => {
            for m in escil::MODELS {
                println!(
                    "{:04x}:{:04x}  {} ({}, {})  {:?}{}{}",
                    m.vid, m.pid, m.name, m.alt_name, m.es2_id, m.command_set,
                    if m.has_tpu { " TPU" } else { "" },
                    if m.has_ice { " ICE" } else { "" },
                );
            }
            Ok(())
        }
        Command::Info => {
            let scanner = select(cli.device.as_deref())?;
            let set = scanner.model.map_or(CommandSet::Esci2, |m| m.command_set);
            if set == CommandSet::Esci {
                return esci_info(transport(&scanner)?);
            }
            let mut s = Esci2::new(transport(&scanner)?);
            section("INFO", &s.info()?);
            section("CAPA", &s.capabilities()?);
            section("STAT", &s.status()?);
            s.close()?;
            Ok(())
        }
        Command::Probe => probe(cli.device.as_deref()),
        Command::Focus { value, tpu } => {
            let mut s = Esci::new(transport(&select(cli.device.as_deref())?)?);
            if tpu {
                s.set_option_unit(escil::esci::option_control::ENABLE)?;
                println!("ESC e 01 -> ACK");
            }
            println!("ESC q before: {:#04x}", s.focus()?);
            if let Some(v) = value {
                let v = u8::from_str_radix(v.trim_start_matches("0x"), 16)?;
                match s.set_focus(v) {
                    Ok(()) => println!("ESC p {v:#04x} -> ACK"),
                    Err(e) => println!("ESC p {v:#04x} -> {e}"),
                }
                for i in 0..3 {
                    println!("ESC q after ({i}): {:#04x}", s.focus()?);
                    std::thread::sleep(Duration::from_millis(500));
                }
                let st = s.status()?;
                println!("FS F main {:#04x} main2 {:#04x} tpu {:#04x}", st.main, st.main2, st.tpu);
            }
            Ok(())
        }
        Command::Frames { preview, detect, annotate } => {
            let img = tiff::read(&preview).with_context(|| format!("read {}", preview.display()))?;
            let det = frames_in(&img, &detect);
            print_frames(&det, img.resolution as f64);
            if let Some(out) = annotate {
                write_annotated(&img, &det, &out)?;
                eprintln!("Annotated preview: {}", out.display());
            }
            Ok(())
        }
        Command::ScanFrames { prefix, resolution, mode, depth, gamma18, detect, dry_run, invert, ice, ir_depth, samples, convert: conv } => {
            if invert && gamma18 {
                bail!("--invert needs linear scans; drop --gamma18");
            }
            if invert && detect.film == FilmArg::Positive {
                bail!("--invert is for negatives");
            }
            let scanner = select(cli.device.as_deref())?;
            if scanner.model.map(|m| m.command_set) != Some(CommandSet::Esci) {
                bail!("scanning is only implemented for ESC/I scanners so far");
            }
            let mut s = Esci::new(transport(&scanner)?);
            let film_type = match detect.film {
                FilmArg::Positive => FilmType::Positive,
                FilmArg::Negative => FilmType::Positive, // raw data; inversion is ours
                // Per-channel exposure for the orange mask; still linear.
                FilmArg::ColorNegative => FilmType::Negative,
            };
            let color_film = detect.film == FilmArg::ColorNegative;
            if ice && detect.film == FilmArg::Negative {
                bail!("--ice does not work on silver B&W film (it blocks infrared too); use --dust");
            }
            if ice && matches!(mode, ModeArg::Gray) {
                bail!("--ice needs --mode color");
            }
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
            let color = match (mode, depth) {
                (ModeArg::Color, 8) => ColorFormat::Rgb24,
                (ModeArg::Color, _) => ColorFormat::Rgb48,
                (ModeArg::Gray, 8) => ColorFormat::Gray8,
                (ModeArg::Gray, _) => ColorFormat::Gray16,
            };
            let dpi = preview.resolution as f64;
            let mut scanned = Vec::new();
            for (i, f) in det.frames.iter().enumerate() {
                let (l, t, w, h) = f.to_mm(dpi);
                let req = ScanRequest {
                    source: Source::Transparency,
                    color,
                    resolution,
                    area: Some((l / 25.4, t / 25.4, w / 25.4, h / 25.4)),
                    gamma: if gamma18 { escil::esci::job::gamma::G18 } else { escil::esci::job::gamma::LINEAR },
                    film_type,
                    samples,
                    ..Default::default()
                };
                let out = PathBuf::from(format!("{prefix}-{:02}.tiff", i + 1));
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
                    let Some((img, ir)) = s.scan_ice(&req, if ir_depth == 16 { ColorFormat::Gray16 } else { ColorFormat::Gray8 }, false, &mut progress)? else {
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
                if let Some(ir) = &ir {
                    write_tiff(ir, &ir_path(&out))?;
                }
                if invert {
                    scanned.push(RollFrame {
                        ir: ir.as_ref().map(|_| ir_path(&out)),
                        output: PathBuf::from(format!("{prefix}-{:02}-positive.{}", i + 1, conv.format.unwrap_or(OutFormat::Tiff).ext())),
                        input: out,
                    });
                }
            }
            if invert {
                convert_roll(&scanned, &conv)?;
            }
            Ok(())
        }
        Command::Invert { inputs, output, no_ir, convert: args } => {
            let stem = |p: &PathBuf| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let inputs: Vec<PathBuf> = inputs.into_iter().filter(|p| !stem(p).ends_with("-ir") && !stem(p).ends_with("-positive")).collect();
            if inputs.len() > 1 && !output.is_dir() {
                bail!("with several inputs, -o must be an existing directory");
            }
            let frames: Vec<RollFrame> = inputs
                .iter()
                .map(|input| RollFrame {
                    input: input.clone(),
                    ir: Some(ir_path(input)).filter(|p| !no_ir && p.exists()),
                    output: if output.is_dir() {
                        output.join(format!("{}-positive.{}", stem(input), args.format.unwrap_or(OutFormat::Tiff).ext()))
                    } else {
                        output.clone()
                    },
                })
                .collect();
            for f in frames.iter().filter(|f| f.ir.is_some()) {
                eprintln!("{}: infrared pass {}", f.input.display(), f.ir.as_ref().unwrap().display());
            }
            convert_roll(&frames, &args)
        }
        Command::Dust { input, output, mask, dust } => {
            let img = tiff::read(&input).with_context(|| format!("read {}", input.display()))?;
            if img.color.samples_per_pixel() != 1 {
                bail!("dust removal works on gray images for now");
            }
            let mut gray = to_gray(&img);
            let rep = run_dust(&mut gray, &dust);
            write_gray(&gray, img.color.bits_per_sample() as u8, &output)?;
            if let Some(m) = mask {
                let out = escil::esci::job::Image {
                    width: img.width,
                    height: img.height,
                    color: ColorFormat::Gray8,
                    resolution: img.resolution,
                    data: rep.mask,
                };
                write_tiff(&out, &m)?;
            }
            Ok(())
        }
        Command::Sharpness { files } => {
            for f in files {
                let img = tiff::read(&f).with_context(|| format!("read {}", f.display()))?;
                let (score, mean) = sharpness(&img);
                println!("{:>8.4}  (mean {:.3})  {}", score, mean, f.display());
            }
            Ok(())
        }
        Command::Scan { output, resolution, source, mode, depth, area, linear, film, focus, ice, ir_depth, scan_mode, table_gain, samples } => {
            let scanner = select(cli.device.as_deref())?;
            if scanner.model.map(|m| m.command_set) != Some(CommandSet::Esci) {
                bail!("scanning is only implemented for ESC/I scanners so far");
            }
            let focus = match (focus, scanner.model) {
                (Some(_), Some(m)) if !m.has_focus => {
                    eprintln!(
                        "warning: the {} has no focus command; --focus is ignored. Its focus follows \
                         the source: --source tpu focuses on the holders (2.5 mm), --source tpu2 on the glass (0.0 mm).",
                        m.name
                    );
                    None
                }
                (f, _) => f,
            };
            let color = match (mode, depth) {
                (ModeArg::Color, 8) => ColorFormat::Rgb24,
                (ModeArg::Color, _) => ColorFormat::Rgb48,
                (ModeArg::Gray, 8) => ColorFormat::Gray8,
                (ModeArg::Gray, _) => ColorFormat::Gray16,
            };
            let req = ScanRequest {
                source: match source {
                    SourceArg::Flatbed => Source::Flatbed,
                    SourceArg::Tpu => Source::Transparency,
                    SourceArg::Tpu2 => Source::TransparencyArea2,
                },
                color,
                resolution,
                area: area.map(|(l, t, w, h)| (l / 25.4, t / 25.4, w / 25.4, h / 25.4)),
                gamma: if linear { escil::esci::job::gamma::LINEAR } else { escil::esci::job::gamma::G18 },
                film_type: match film {
                    FilmArg::Positive => FilmType::Positive,
                    FilmArg::Negative | FilmArg::ColorNegative => FilmType::Negative,
                },
                focus,
                scanning_mode: scan_mode,
                table_gain,
                samples,
                ..Default::default()
            };
            if ice {
                return scan_ice(transport(&scanner)?, &req, ir_depth, &output);
            }
            scan(transport(&scanner)?, &req, &output)
        }
        Command::Raw { code, control } => {
            let code = parse_fcc(&code)?;
            let mut s = open(cli.device.as_deref())?;
            let modes: &[Mode] = if control { &[Mode::Control] } else { &[Mode::Inquiry] };
            let reply = s.request_in(modes, code, None)?;
            s.close()?;
            println!("reply  '{}'  payload {} bytes", reply.code, reply.payload.len());
            section("header", &reply.header);
            println!("tokens:");
            match Tokenizer::new(reply.payload.clone()).collect_all() {
                Ok(tokens) => {
                    for t in tokens {
                        println!("  {t}");
                    }
                }
                Err(e) => println!("  (cannot tokenize: {e})"),
            }
            println!("hex:");
            hexdump(&reply.payload);
            Ok(())
        }
    }
}

/// Per-channel median of the opaque holder in a color preview: pixels
/// outside every strip that let almost no light through.
fn holder_black(preview: &escil::esci::job::Image, det: &filmscan::frames::Detection) -> Option<[f32; 3]> {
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
fn ir_path(output: &std::path::Path) -> PathBuf {
    let stem = output.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    output.with_file_name(format!("{stem}-ir.tiff"))
}

fn scan_ice<T: escil::transport::Transport>(t: T, req: &ScanRequest, ir_depth: u8, output: &std::path::Path) -> Result<()> {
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

fn list() -> Result<()> {
    let found = escil::find_scanners()?;
    if found.is_empty() {
        println!("No Epson device found.");
    }
    for s in found {
        let d = &s.info;
        let name = match s.model {
            Some(m) => m.name.to_string(),
            None => format!("unknown ({})", d.product_string().unwrap_or("?")),
        };
        println!(
            "{:04x}:{:04x}  bus {} addr {}  {}",
            d.vendor_id(), d.product_id(), d.bus_id(), d.device_address(), name
        );
    }
    Ok(())
}

fn select(device: Option<&str>) -> Result<escil::FoundScanner> {
    let found = escil::find_scanners()?;
    let chosen = match device {
        Some(spec) => {
            let (vid, pid) = spec.split_once(':').context("--device must be VID:PID")?;
            let (vid, pid) = (u16::from_str_radix(vid, 16)?, u16::from_str_radix(pid, 16)?);
            found.into_iter().find(|s| s.info.vendor_id() == vid && s.info.product_id() == pid)
        }
        None => found.into_iter().find(|s| s.model.is_some()),
    };
    let Some(scanner) = chosen else { bail!("no matching scanner found (try `escil list`)") };
    if let Some(m) = scanner.model {
        eprintln!("Using {} ({:04x}:{:04x})", m.name, m.vid, m.pid);
    }
    Ok(scanner)
}

fn open_usb(device: Option<&str>) -> Result<UsbTransport> {
    let scanner = select(device)?;
    UsbTransport::open(&scanner.info).context("cannot open the scanner (permissions? see udev/60-escil.rules)")
}

/// Open the USB transport. Set ESCIL_TRACE=1 to print every exchange.
///
/// ESC/I scanners are first brought back to a known state (see
/// [`escil::esci::resync`]): an interrupted scan or another program can
/// leave them mid-transfer. If that fails, the USB port is reset and the
/// scanner opened again.
fn transport(scanner: &escil::FoundScanner) -> Result<Box<dyn Transport>> {
    let open = |s: &escil::FoundScanner| {
        UsbTransport::open(&s.info).context("cannot open the scanner (permissions? see udev/60-escil.rules)")
    };
    let mut usb = open(scanner)?;
    if scanner.model.map(|m| m.command_set) == Some(CommandSet::Esci) {
        match escil::esci::resync(&mut usb) {
            Ok(escil::esci::Resync::Clean) => {}
            Ok(escil::esci::Resync::Recovered { drained }) => {
                eprintln!("note: the scanner was left mid-transfer; cancelled it ({drained} bytes discarded)");
            }
            Err(e) => {
                eprintln!("note: the scanner does not answer ({e}); resetting its USB port...");
                usb.reset().context("USB reset")?;
                std::thread::sleep(Duration::from_secs(3));
                let (vid, pid) = (scanner.info.vendor_id(), scanner.info.product_id());
                let again = escil::find_scanners()?
                    .into_iter()
                    .find(|s| s.info.vendor_id() == vid && s.info.product_id() == pid)
                    .context("the scanner did not come back after the USB reset")?;
                usb = open(&again)?;
                escil::esci::resync(&mut usb).context("the scanner still does not answer after a USB reset; switch it off and on")?;
                eprintln!("note: the scanner answers again after the USB reset");
            }
        }
    }
    Ok(if std::env::var_os("ESCIL_TRACE").is_some() { Box::new(Trace(usb)) } else { Box::new(usb) })
}

/// Open an ESC/I-2 session.
fn open(device: Option<&str>) -> Result<Esci2<Box<dyn Transport>>> {
    Ok(Esci2::new(transport(&select(device)?)?))
}

fn esci_info(t: Box<dyn Transport>) -> Result<()> {
    let mut s = Esci::new(t);

    let ext = s.extended_identity().context("FS I")?;
    let inches = |px: u32| px as f64 / ext.basic_resolution.max(1) as f64;
    let area = |name: &str, (w, h): (u32, u32)| {
        if w > 0 && h > 0 {
            println!(
                "  {name:<16}{w} x {h} px  ({:.2} x {:.2} in, {:.1} x {:.1} mm)",
                inches(w), inches(h), inches(w) * 25.4, inches(h) * 25.4
            );
        }
    };
    println!("== FS I (extended identity)");
    println!("  product         {}", ext.product_name);
    println!("  firmware        {}", ext.rom_version);
    println!("  command level   {}", ext.command_level_str());
    println!("  resolution      basic {} dpi, {}..={} dpi", ext.basic_resolution, ext.min_resolution, ext.max_resolution);
    println!("  bit depth       in {}, out {}", ext.input_bit_depth, ext.output_bit_depth);
    println!("  max width       {} px", ext.max_width_pixels);
    area("flatbed", ext.fb_area);
    area("ADF", ext.adf_area);
    area("TPU area 1", ext.tpu_area);
    area("TPU area 2", ext.tpu2_area);
    println!(
        "  status bytes    {:#04x} {:#04x} {:#04x}",
        ext.main_status, ext.main_status2, ext.main_status3
    );

    let id = s.identity().context("ESC I")?;
    println!("== ESC I (identity)");
    println!("  command level   {}", String::from_utf8_lossy(&id.command_level));
    println!("  resolutions     {:?}", id.resolutions);
    println!("  max area        {} x {}", id.max_width, id.max_height);

    let st = s.status().context("FS F")?;
    println!("== FS F (status)");
    println!(
        "  main {:#04x}  main2 {:#04x}  ADF {:#04x}/{:#04x}  TPU {:#04x}/{:#04x}  holder {:#04x}",
        st.main, st.main2, st.adf, st.adf2, st.tpu, st.tpu2, st.holder
    );
    println!("  transparency unit {}", if st.tpu_installed() { "installed" } else { "not installed" });
    println!("  warming up        {}", st.is_warming_up());
    println!("  error             {}", st.error().map_or("none".to_string(), |e| e.to_string()));

    match s.extended_status() {
        Ok(es) => {
            println!("== ESC f (extended status)");
            println!("  product         {}", es.product_name);
            println!("  main size       {} x {}  (status {:#04x}/{:#04x})", es.size.0, es.size.1, es.status, es.status2);
            println!("  TPU size        {} x {}  (status {:#04x})", es.tpu_size.0, es.tpu_size.1, es.tpu_status);
        }
        Err(e) => println!("== ESC f failed: {e}"),
    }

    match s.scanning_parameters() {
        Ok(p) => {
            println!("== FS S (current scanning parameters)");
            println!("  {p:#?}");
        }
        Err(e) => println!("== FS S failed: {e}"),
    }

    match s.focus() {
        Ok(f) => println!("== ESC q (focus)\n  position {f:#04x}"),
        Err(e) => println!("== ESC q failed: {e}"),
    }
    Ok(())
}

fn probe(device: Option<&str>) -> Result<()> {
    let mut usb = open_usb(device)?;
    let wait = Duration::from_secs(3);
    usb.set_timeout(wait);

    let step = |usb: &mut UsbTransport, what: &str, bytes: &[u8]| -> Result<Vec<u8>> {
        println!("-- {what}");
        println!("   > {}", bytes.escape_ascii());
        usb.write(bytes)?;
        let mut got = Vec::new();
        loop {
            let chunk = usb.read_some(wait)?;
            if chunk.is_empty() {
                break;
            }
            got.extend(chunk);
            if got.len() >= 64 || got.len() == 1 {
                break;
            }
        }
        if got.is_empty() {
            println!("   < (nothing within {wait:?})");
        } else {
            println!("   < {}  [{}]", got.escape_ascii(), describe(&got));
        }
        Ok(got)
    };

    // Drain anything left over from an earlier session.
    let stale = usb.read_some(Duration::from_millis(300))?;
    if !stale.is_empty() {
        println!("-- stale data before probing: {}", stale.escape_ascii());
    }

    let r = step(&mut usb, "enter inquiry mode (FS Y)", &[0x1C, b'Y'])?;
    if r == [0x06] {
        step(&mut usb, "INFO", b"INFOx0000000")?;
        step(&mut usb, "leave mode (FIN)", b"FIN x0000000")?;
        return Ok(());
    }

    // Maybe still in a mode from a previous session: try to leave it.
    step(&mut usb, "leave a stale mode (FIN)", b"FIN x0000000")?;
    let r = step(&mut usb, "enter inquiry mode again (FS Y)", &[0x1C, b'Y'])?;
    if r == [0x06] {
        step(&mut usb, "INFO", b"INFOx0000000")?;
        step(&mut usb, "leave mode (FIN)", b"FIN x0000000")?;
        return Ok(());
    }

    let r = step(&mut usb, "enter control mode (FS X)", &[0x1C, b'X'])?;
    if r == [0x06] {
        step(&mut usb, "INFO", b"INFOx0000000")?;
        step(&mut usb, "leave mode (FIN)", b"FIN x0000000")?;
        return Ok(());
    }

    // Legacy ESC/I identification (read-only).
    step(&mut usb, "legacy ESC/I identity (ESC I)", &[0x1B, b'I'])?;
    step(&mut usb, "legacy ESC/I extended identity (FS I)", &[0x1C, b'I'])?;
    Ok(())
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum SourceArg {
    Flatbed,
    /// Transparency unit, area 1: film holders (V850: focus at 2.5 mm)
    Tpu,
    /// Transparency unit, area 2: film on the glass (V850: focus at 0.0 mm)
    Tpu2,
}

#[cfg(test)]
mod tests {
    use super::rotate_plane;

    #[test]
    fn rotation_per_frame() {
        use clap::Parser;
        let cli = super::Cli::try_parse_from(["escil", "invert", "in.tiff", "-o", "o.tiff", "--rotate", "180,90"]).unwrap();
        let super::Command::Invert { convert, .. } = cli.command else { panic!() };
        assert_eq!((convert.rotation(0), convert.rotation(1), convert.rotation(5)), (180, 90, 90));
        assert!(super::Cli::try_parse_from(["escil", "invert", "i", "-o", "o", "--rotate", "45"]).is_err());
    }

    #[test]
    fn mirror() {
        assert_eq!(super::mirror_plane(3, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0], true), vec![3.0, 2.0, 1.0, 6.0, 5.0, 4.0]);
        assert_eq!(super::mirror_plane(3, vec![1.0, 2.0, 3.0], false), vec![1.0, 2.0, 3.0]);
    }

    #[test]
    fn rotations() {
        // 3 x 2:  a b c / d e f
        let p = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        assert_eq!(rotate_plane(3, 2, p.clone(), 90), (2, 3, vec![4.0, 1.0, 5.0, 2.0, 6.0, 3.0]));
        assert_eq!(rotate_plane(3, 2, p.clone(), 180), (3, 2, vec![6.0, 5.0, 4.0, 3.0, 2.0, 1.0]));
        assert_eq!(rotate_plane(3, 2, p, 270), (2, 3, vec![3.0, 6.0, 2.0, 5.0, 1.0, 4.0]));
    }
}

#[derive(clap::Args, Clone)]
struct ConvertArgs {
    /// Film base transmission (0..1); default: estimated on the frames (median over a roll)
    #[arg(long)]
    base: Option<f32>,
    /// Film contrast: about 0.55-0.7 for normal development (lower = more contrast)
    #[arg(long, default_value_t = 0.6)]
    film_gamma: f32,
    /// Percent of pixels clipped to black
    #[arg(long, default_value_t = 0.1)]
    black_clip: f64,
    /// Percent of pixels clipped to white
    #[arg(long, default_value_t = 0.1)]
    white_clip: f64,
    /// Exposure of the positive: auto (log-average at 18% grey) or stops,
    /// where 0 puts white on the brightest highlight
    #[arg(long, default_value = "auto", value_parser = parse_exposure, allow_hyphen_values = true)]
    exposure: ExposureArg,
    /// Highlight shoulder knee (0..1): highlights above it roll off to white
    /// instead of clipping; 1 disables it
    #[arg(long, default_value_t = 0.6)]
    shoulder: f32,
    /// Color: 0..1, how much the per-channel contrast is set to make the
    /// near-gray midtones neutral instead of following the film's density
    /// ranges (removes a cast in the midtones, e.g. on Portra); 0 disables
    #[arg(long, default_value_t = 1.0)]
    neutral_mids: f32,
    /// Color correction in stops per channel, r,g,b, on top of the automatic
    /// balance (e.g. 0,-0.2,0 removes green; +0.1,0,-0.1 warms)
    #[arg(long, value_parser = parse_rgb, allow_hyphen_values = true)]
    balance: Option<[f32; 3]>,
    /// Mirror the positive left-right before rotating (film scanned emulsion
    /// side up: text reads backwards)
    #[arg(long)]
    mirror: bool,
    /// Analyse and render each frame on its own instead of the whole roll
    /// with one film base, color balance and exposure
    #[arg(long)]
    per_frame: bool,
    /// Rotate the positive clockwise by 0, 90, 180 or 270 degrees. A list
    /// (180,90,180) gives one angle per frame; the last one repeats.
    #[arg(long, default_value = "0", value_delimiter = ',', value_parser = parse_rotation)]
    rotate: Vec<u16>,
    /// Bits per sample of a TIFF positive
    #[arg(long = "out-depth", default_value_t = 16, value_parser = parse_depth)]
    out_depth: u8,
    /// Positive file format; by default taken from the -o file name, else
    /// TIFF. dng: linear DNG before the tone curve (exposure as
    /// BaselineExposure, 1 stop of headroom), for raw converters
    #[arg(long, value_enum)]
    format: Option<OutFormat>,
    /// JPEG quality (1-100)
    #[arg(long, default_value_t = 92, value_parser = clap::value_parser!(u8).range(1..=100))]
    jpeg_quality: u8,
    /// Scanner black level per channel, r,g,b (what the opaque holder reads).
    /// scan-frames measures it on the preview for color negatives.
    #[arg(long, value_parser = parse_rgb)]
    black: Option<[f32; 3]>,
    /// Infrared cleaning: widest defect removed, in mm
    #[arg(long, default_value_t = 0.4)]
    ice_width: f64,
    /// Infrared cleaning: drop in infrared that marks a defect (fraction)
    #[arg(long, default_value_t = 0.08)]
    ice_threshold: f32,
    /// Remove dust specks from the positive (gray scans, no infrared)
    #[arg(long)]
    dust: bool,
    #[command(flatten)]
    dust_args: DustArgs,
}

#[derive(clap::Args, Clone)]
struct DustArgs {
    /// Largest speck removed, in mm
    #[arg(long, default_value_t = 0.5)]
    dust_size: f64,
    /// Detection threshold (higher removes less), in multiples of the local texture
    #[arg(long, default_value_t = 6.0)]
    dust_strength: f32,
    /// Required contrast over the speck's surroundings, in their standard deviations
    /// (higher spares more image highlights; 0 disables)
    #[arg(long, default_value_t = 12.0)]
    dust_uniformity: f32,
}

fn run_dust(gray: &mut filmscan::frames::Gray, a: &DustArgs) -> filmscan::dust::DustReport {
    let start = Instant::now();
    let rep = filmscan::dust::remove_dust(
        gray,
        &filmscan::dust::DustParams {
            max_size_mm: a.dust_size,
            strength: a.dust_strength,
            grow: a.dust_strength / 2.0,
            uniformity: a.dust_uniformity,
            ..Default::default()
        },
    );
    eprintln!(
        "  dust: {} specks removed ({} px); left alone: {} larger marks, {} on texture; {:.1} s",
        rep.removed,
        rep.pixels,
        rep.skipped_large,
        rep.skipped_textured,
        start.elapsed().as_secs_f64()
    );
    rep
}

/// Write a 0..1 gray plane as an 8- or 16-bit TIFF.
fn write_gray(g: &filmscan::frames::Gray, depth: u8, path: &std::path::Path) -> Result<()> {
    write_plane(g.width, g.height, &g.data, depth, g.dpi as u32, path)
}

fn write_plane(w: usize, h: usize, data: &[f32], depth: u8, dpi: u32, path: &std::path::Path) -> Result<()> {
    let (color, bytes) = if depth == 8 {
        (ColorFormat::Gray8, data.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect::<Vec<u8>>())
    } else {
        (ColorFormat::Gray16, data.iter().flat_map(|v| ((v.clamp(0.0, 1.0) * 65535.0).round() as u16).to_le_bytes()).collect())
    };
    let out = escil::esci::job::Image { width: w as u32, height: h as u32, color, resolution: dpi, data: bytes };
    write_positive(&out, path)
}

/// Linear samples of one channel, 0..1.
fn plane(img: &escil::esci::job::Image, channel: usize) -> Vec<f32> {
    let spp = img.color.samples_per_pixel() as usize;
    let n = (img.width * img.height) as usize;
    if img.color.bits_per_sample() == 16 {
        (0..n)
            .map(|p| {
                let i = 2 * (p * spp + channel);
                u16::from_le_bytes([img.data[i], img.data[i + 1]]) as f32 / 65535.0
            })
            .collect()
    } else {
        (0..n).map(|p| img.data[p * spp + channel] as f32 / 255.0).collect()
    }
}

fn bw_params(a: &ConvertArgs) -> filmscan::negative::BwParams {
    filmscan::negative::BwParams {
        base: a.base,
        film_gamma: a.film_gamma,
        black_clip: a.black_clip / 100.0,
        white_clip: a.white_clip / 100.0,
        neutral_mids: a.neutral_mids,
        tone: filmscan::negative::Tone { exposure: a.exposure.0, shoulder: a.shoulder, balance: a.balance.unwrap_or([0.0; 3]), ..Default::default() },
        ..Default::default()
    }
}

fn report_analysis(an: &filmscan::negative::Analysis, a: &ConvertArgs) {
    let names: &[&str] = if an.bases.len() == 3 { &["R: ", "G: ", "B: "] } else { &[""] };
    for (c, name) in names.iter().enumerate() {
        let (d_black, d_white) = an.ends[c];
        eprintln!(
            "  {name}film base {:.3} (D {:.3}), density above base: black {:.3}, white {:.3} (range {:.2}, {:.1} stops at gamma {:.2})",
            an.bases[c],
            -an.bases[c].log10(),
            d_black,
            d_white,
            d_white - d_black,
            (d_white - d_black) / an.gammas[c] / 2f32.log10(),
            an.gammas[c]
        );
    }
    if let Some(m) = &an.mid_gammas {
        eprintln!("  contrast for neutral midtones: R {:.2}, G {:.2}, B {:.2} ({:.0}% of pixels near gray)", m[0], m[1], m[2], an.neutral_share * 100.0);
    }
    let how = if a.exposure.0.is_none() { "auto" } else { "set" };
    let knee = if a.shoulder >= 1.0 { "no shoulder".to_string() } else { format!("shoulder at {}", a.shoulder) };
    eprintln!("  exposure {:+.2} stops ({how}), {knee}", an.exposure);
}

impl ConvertArgs {
    /// Rotation of frame `i` (0-based): its entry, or the last one.
    fn rotation(&self, i: usize) -> u16 {
        self.rotate.get(i).or(self.rotate.last()).copied().unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
enum OutFormat {
    Tiff,
    Jpeg,
    Dng,
}

impl OutFormat {
    fn ext(self) -> &'static str {
        match self {
            OutFormat::Tiff => "tiff",
            OutFormat::Jpeg => "jpg",
            OutFormat::Dng => "dng",
        }
    }

    /// From a file name: .jpg/.jpeg, .dng, anything else TIFF.
    fn of_path(p: &std::path::Path) -> OutFormat {
        match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
            Some("jpg" | "jpeg") => OutFormat::Jpeg,
            Some("dng") => OutFormat::Dng,
            _ => OutFormat::Tiff,
        }
    }
}

/// One negative to convert: a linear scan, its infrared pass if any, and
/// where the positive goes.
struct RollFrame {
    input: PathBuf,
    ir: Option<PathBuf>,
    output: PathBuf,
}

impl RollFrame {
    fn format(&self, a: &ConvertArgs) -> OutFormat {
        a.format.unwrap_or_else(|| OutFormat::of_path(&self.output))
    }
}

/// A frame's linear planes (1 or 3), after infrared cleaning when the frame
/// has an infrared pass. `mask`: the defects found, so that a second load
/// can repair them without detecting again.
/// The scan, its planes and the infrared defect mask.
type Loaded = (escil::esci::job::Image, Vec<Vec<f32>>, Option<Vec<u8>>);

fn load_frame(f: &RollFrame, a: &ConvertArgs, mask: Option<&[u8]>) -> Result<Loaded> {
    let img = tiff::read(&f.input).with_context(|| format!("read {}", f.input.display()))?;
    let (w, h) = (img.width as usize, img.height as usize);
    if img.color.samples_per_pixel() == 1 {
        if f.ir.is_some() {
            eprintln!("  note: infrared cleaning does not work on silver B&W film; ignoring it (try --dust)");
        }
        let planes = vec![to_gray(&img).data];
        return Ok((img, planes, None));
    }
    let mut planes: Vec<Vec<f32>> = (0..3).map(|c| plane(&img, c)).collect();
    let Some(ir_path) = &f.ir else {
        if a.dust {
            eprintln!("  note: --dust works on gray scans; for color use the infrared pass");
        }
        return Ok((img, planes, None));
    };
    let p = filmscan::ice::IceParams { max_width_mm: a.ice_width, threshold: a.ice_threshold, ..Default::default() };
    let mask = match mask {
        Some(m) => m.to_vec(),
        None => {
            let ir = tiff::read(ir_path).with_context(|| format!("read {}", ir_path.display()))?;
            if (ir.width, ir.height) != (img.width, img.height) {
                bail!("infrared is {}x{}, image {}x{}", ir.width, ir.height, img.width, img.height);
            }
            let t = Instant::now();
            let vis: Vec<f32> = (0..w * h).map(|i| (planes[0][i] + planes[1][i] + planes[2][i]) / 3.0).collect();
            let rep = filmscan::ice::defect_mask(&plane(&ir, 0), &vis, w, h, img.resolution as f64, &p);
            if let Ok(path) = std::env::var("ESCIL_ICE_MASK") {
                let m = escil::esci::job::Image { width: img.width, height: img.height, color: ColorFormat::Gray8, resolution: img.resolution, data: rep.mask.clone() };
                write_tiff(&m, std::path::Path::new(&path))?;
            }
            eprintln!(
                "  infrared cleaning: crosstalk {:.3}, noise {:.4}; {} defect px ({:.2}%), {:.1} s",
                rep.crosstalk,
                rep.noise,
                rep.defect_pixels,
                rep.defect_pixels as f64 * 100.0 / (w * h) as f64,
                t.elapsed().as_secs_f64()
            );
            rep.mask
        }
    };
    let [r, g, b] = &mut planes[..] else { unreachable!() };
    filmscan::ice::repair(&mut [r, g, b], w, h, &mask, filmscan::ice::fill_radius(img.resolution as f64, &p));
    Ok((img, planes, Some(mask)))
}

/// Negatives (linear scans) to sRGB positive TIFFs: gray for gray scans,
/// RGB for color ones.
///
/// The frames are analysed together (film base, end points, per-channel
/// contrast, exposure: see [`filmscan::negative::Collector`]) so the whole
/// roll gets one rendering, like prints made at one enlarger setting; with
/// `--per-frame`, each frame gets its own. A roll is read twice: once to
/// analyse, once to render.
fn refs(planes: &[Vec<f32>]) -> Vec<&[f32]> {
    planes.iter().map(|p| &p[..]).collect()
}

fn convert_roll(frames: &[RollFrame], a: &ConvertArgs) -> Result<()> {
    if frames.is_empty() {
        bail!("nothing to convert");
    }
    let params = bw_params(a);
    let render = |i: usize, an: &filmscan::negative::Analysis, img: &escil::esci::job::Image, planes: Vec<Vec<f32>>| -> Result<()> {
        let start = Instant::now();
        let f = &frames[i];
        let format = f.format(a);
        let (w, h) = (img.width as usize, img.height as usize);
        let black = a.black.unwrap_or([0.0; 3]);
        let black_of = |c: usize| if planes.len() == 3 { black[c] } else { 0.0 };
        let mut out: Vec<Vec<f32>> = planes.iter().enumerate().map(|(c, p)| an.render(c, p, black_of(c), &params.tone)).collect();
        let mut linear: Option<Vec<Vec<f32>>> =
            (format == OutFormat::Dng).then(|| planes.iter().enumerate().map(|(c, p)| an.render_linear(c, p, black_of(c), &params.tone)).collect());
        drop(planes);
        if out.len() == 1 && a.dust {
            let mut positive = filmscan::frames::Gray { width: w, height: h, dpi: img.resolution as f64, data: std::mem::take(&mut out[0]) };
            let rep = run_dust(&mut positive, &a.dust_args);
            out[0] = positive.data;
            if let Some(lin) = linear.as_mut() {
                filmscan::dust::fill(&mut lin[0], w, h, &rep.mask, 0);
            }
        }
        let rot = a.rotation(i);
        let orient = |d: Vec<f32>| rotate_plane(w, h, mirror_plane(w, d, a.mirror), rot);
        let mut ow_oh = (0, 0);
        let mut oriented = |planes: Vec<Vec<f32>>| -> Vec<Vec<f32>> {
            planes
                .into_iter()
                .map(|d| {
                    let (ow, oh, d) = orient(d);
                    ow_oh = (ow, oh);
                    d
                })
                .collect()
        };
        match format {
            OutFormat::Dng => {
                drop(out);
                let lin = oriented(linear.take().unwrap());
                let (ow, oh) = ow_oh;
                // One stop of headroom above the white point.
                let q = |v: f32| ((v / 2.0).clamp(0.0, 1.0) * 65535.0).round() as u16;
                let ch = lin.len();
                let data: Vec<u16> = (0..ow * oh).flat_map(|p| lin.iter().map(move |l| q(l[p])).collect::<Vec<u16>>()).collect();
                let file = std::io::BufWriter::new(std::fs::File::create(&f.output).with_context(|| format!("create {}", f.output.display()))?);
                tiff::write_dng(file, ow as u32, oh as u32, ch as u32, &data, img.resolution, an.exposure + 1.0)?;
            }
            OutFormat::Jpeg => {
                let out = oriented(out);
                let (ow, oh) = ow_oh;
                if ow > 65535 || oh > 65535 {
                    bail!("{} x {} px is too large for JPEG", ow, oh);
                }
                let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                let ch = out.len();
                let data: Vec<u8> = (0..ow * oh).flat_map(|p| out.iter().map(move |o| q(o[p])).collect::<Vec<u8>>()).collect();
                let mut enc = jpeg_encoder::Encoder::new_file(&f.output, a.jpeg_quality).with_context(|| format!("create {}", f.output.display()))?;
                enc.set_density(jpeg_encoder::PixelDensity::dpi(img.resolution.min(65535) as u16));
                enc.add_icc_profile(&if ch == 1 { icc::gray_srgb() } else { icc::srgb() }).map_err(|e| anyhow::anyhow!("{e}"))?;
                let color = if ch == 1 { jpeg_encoder::ColorType::Luma } else { jpeg_encoder::ColorType::Rgb };
                enc.encode(&data, ow as u16, oh as u16, color).map_err(|e| anyhow::anyhow!("JPEG: {e}"))?;
            }
            OutFormat::Tiff => {
                let out = oriented(out);
                let (ow, oh) = ow_oh;
                if out.len() == 1 {
                    write_plane(ow, oh, &out[0], a.out_depth, img.resolution, &f.output)?;
                } else {
                    let (r, g, b) = (&out[0], &out[1], &out[2]);
                    let n = ow * oh;
                    let (color, bytes) = if a.out_depth == 8 {
                        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                        (ColorFormat::Rgb24, (0..n).flat_map(|i| [q(r[i]), q(g[i]), q(b[i])]).collect::<Vec<u8>>())
                    } else {
                        let q = |v: f32| ((v.clamp(0.0, 1.0) * 65535.0).round() as u16).to_le_bytes();
                        (ColorFormat::Rgb48, (0..n).flat_map(|i| [q(r[i]), q(g[i]), q(b[i])].concat()).collect())
                    };
                    let img = escil::esci::job::Image { width: ow as u32, height: oh as u32, color, resolution: img.resolution, data: bytes };
                    write_positive(&img, &f.output)?;
                }
            }
        }
        let (ow, oh) = ow_oh;
        eprintln!("  positive {} x {} px ({:?}) in {:.1} s -> {}", ow, oh, format, start.elapsed().as_secs_f64(), f.output.display());
        Ok(())
    };
    let collector = |planes: &[Vec<f32>]| {
        let black = if planes.len() == 3 { a.black.unwrap_or([0.0; 3]).to_vec() } else { vec![0.0] };
        filmscan::negative::Collector::new(&black, params.inset)
    };
    let analyze = |col: &filmscan::negative::Collector| {
        let bases: Option<Vec<f32>> = a.base.map(|b| vec![b; col.channels()]);
        col.analyze(&params, bases.as_deref())
    };

    if a.per_frame || frames.len() == 1 {
        for (i, f) in frames.iter().enumerate() {
            eprintln!("{}:", f.input.display());
            let (img, planes, _) = load_frame(f, a, None)?;
            let mut col = collector(&planes);
            col.add(&refs(&planes), img.width as usize, img.height as usize);
            let an = analyze(&col);
            report_analysis(&an, a);
            render(i, &an, &img, planes)?;
        }
        return Ok(());
    }

    eprintln!("Analysing {} frames as one roll...", frames.len());
    let mut col: Option<filmscan::negative::Collector> = None;
    let mut masks = Vec::with_capacity(frames.len());
    for f in frames {
        eprintln!("{}:", f.input.display());
        let (img, planes, mask) = load_frame(f, a, None)?;
        let c = col.get_or_insert_with(|| collector(&planes));
        if c.channels() != planes.len() {
            bail!("{}: a roll is all gray or all color", f.input.display());
        }
        c.add(&refs(&planes), img.width as usize, img.height as usize);
        masks.push(mask);
    }
    let an = analyze(col.as_ref().unwrap());
    eprintln!("Roll:");
    report_analysis(&an, a);
    for (i, f) in frames.iter().enumerate() {
        eprintln!("{}:", f.input.display());
        let (img, planes, _) = load_frame(f, a, masks[i].as_deref())?;
        render(i, &an, &img, planes)?;
    }
    Ok(())
}

#[derive(clap::Args, Clone)]
struct DetectArgs {
    /// Film type: negatives have bright gaps between frames, slides dark ones
    #[arg(long, value_enum, default_value_t = FilmArg::Negative)]
    film: FilmArg,
    /// Margin around each frame in mm (negative crops inside)
    #[arg(long, default_value_t = 1.0, allow_hyphen_values = true)]
    margin: f64,
    /// Shortest frame in mm
    #[arg(long, default_value_t = 15.0)]
    min_frame: f64,
}

fn to_gray(img: &escil::esci::job::Image) -> filmscan::frames::Gray {
    let spp = img.color.samples_per_pixel() as usize;
    let sixteen = img.color.bits_per_sample() == 16;
    let n = (img.width * img.height) as usize;
    let sample = |i: usize| -> f32 {
        if sixteen {
            u16::from_le_bytes([img.data[2 * i], img.data[2 * i + 1]]) as f32 / 65535.0
        } else {
            img.data[i] as f32 / 255.0
        }
    };
    let data = (0..n).map(|p| (0..spp).map(|c| sample(p * spp + c)).sum::<f32>() / spp as f32).collect();
    filmscan::frames::Gray { width: img.width as usize, height: img.height as usize, dpi: img.resolution as f64, data }
}

fn frames_in(img: &escil::esci::job::Image, a: &DetectArgs) -> filmscan::frames::Detection {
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

fn print_frames(det: &filmscan::frames::Detection, dpi: f64) {
    for (i, s) in det.strips.iter().enumerate() {
        let (l, t, w, h) = s.to_mm(dpi);
        println!("strip {}: {l:.1},{t:.1},{w:.1},{h:.1} mm  (film base {:.3})", i + 1, det.base_levels[i]);
    }
    for (i, f) in det.frames.iter().enumerate() {
        let (l, t, w, h) = f.to_mm(dpi);
        println!("frame {}: --area {l:.1},{t:.1},{w:.1},{h:.1}   ({w:.1} x {h:.1} mm)", i + 1);
    }
}

/// Write an sRGB-encoded positive with its ICC profile (sRGB or gray).
fn write_positive(img: &escil::esci::job::Image, path: &std::path::Path) -> Result<()> {
    let icc = if img.color.samples_per_pixel() == 1 { icc::gray_srgb() } else { icc::srgb() };
    let file = std::io::BufWriter::new(std::fs::File::create(path).with_context(|| format!("create {}", path.display()))?);
    tiff::write_with_profile(file, img, Some(&icc))?;
    Ok(())
}

fn write_tiff(img: &escil::esci::job::Image, path: &std::path::Path) -> Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path).with_context(|| format!("create {}", path.display()))?);
    tiff::write(file, img)?;
    Ok(())
}

/// 8-bit gray copy with gamma 2.2, strips outlined in gray, frames in white.
fn write_annotated(img: &escil::esci::job::Image, det: &filmscan::frames::Detection, path: &std::path::Path) -> Result<()> {
    let g = to_gray(img);
    let mut data: Vec<u8> = g.data.iter().map(|v| (v.max(0.0).powf(1.0 / 2.2) * 255.0).round() as u8).collect();
    let mut outline = |r: &filmscan::frames::Rect, value: u8, thick: usize| {
        for t in 0..thick {
            for x in r.x..r.x + r.width {
                for y in [r.y + t, (r.y + r.height).saturating_sub(1 + t)] {
                    if y < g.height && x < g.width {
                        data[y * g.width + x] = if (x / 4) % 2 == 0 { value } else { 0 };
                    }
                }
            }
            for y in r.y..r.y + r.height {
                for x in [r.x + t, (r.x + r.width).saturating_sub(1 + t)] {
                    if y < g.height && x < g.width {
                        data[y * g.width + x] = if (y / 4) % 2 == 0 { value } else { 0 };
                    }
                }
            }
        }
    };
    for s in &det.strips {
        outline(s, 128, 1);
    }
    for f in &det.frames {
        outline(f, 255, 2);
    }
    let out = escil::esci::job::Image {
        width: img.width,
        height: img.height,
        color: ColorFormat::Gray8,
        resolution: img.resolution,
        data,
    };
    write_tiff(&out, path)
}

#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum FilmArg {
    /// Slides
    Positive,
    /// Negatives (scan-frames: B&W, scanned as raw transmission)
    Negative,
    /// Color negatives: the scanner exposes each channel for the orange mask
    ColorNegative,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum ModeArg {
    Color,
    Gray,
}

fn parse_depth(s: &str) -> std::result::Result<u8, String> {
    match s {
        "8" => Ok(8),
        "16" => Ok(16),
        _ => Err("depth must be 8 or 16".into()),
    }
}

/// `--exposure`: `None` is automatic.
#[derive(Debug, Clone, Copy)]
struct ExposureArg(Option<f32>);

fn parse_exposure(s: &str) -> std::result::Result<ExposureArg, String> {
    if s == "auto" {
        return Ok(ExposureArg(None));
    }
    s.parse::<f32>().map(|v| ExposureArg(Some(v))).map_err(|_| "exposure must be auto or a number of stops".to_string())
}

fn parse_rgb(s: &str) -> std::result::Result<[f32; 3], String> {
    let v: Vec<f32> = s.split(',').map(|p| p.trim().parse::<f32>()).collect::<std::result::Result<_, _>>().map_err(|e| e.to_string())?;
    <[f32; 3]>::try_from(v).map_err(|_| "expected r,g,b".to_string())
}

fn parse_rotation(s: &str) -> std::result::Result<u16, String> {
    match s.parse::<u16>() {
        Ok(r @ (0 | 90 | 180 | 270)) => Ok(r),
        _ => Err("rotation must be 0, 90, 180 or 270".into()),
    }
}

/// Rotate a single-channel plane clockwise.
/// Mirror a plane left-right when `on`.
fn mirror_plane(w: usize, mut data: Vec<f32>, on: bool) -> Vec<f32> {
    if on {
        data.chunks_mut(w).for_each(|row| row.reverse());
    }
    data
}

fn rotate_plane(w: usize, h: usize, data: Vec<f32>, degrees: u16) -> (usize, usize, Vec<f32>) {
    match degrees {
        90 => {
            let mut out = vec![0.0; w * h];
            for y in 0..h {
                for x in 0..w {
                    out[x * h + (h - 1 - y)] = data[y * w + x];
                }
            }
            (h, w, out)
        }
        180 => {
            let mut out = data;
            out.reverse();
            (w, h, out)
        }
        270 => {
            let mut out = vec![0.0; w * h];
            for y in 0..h {
                for x in 0..w {
                    out[(w - 1 - x) * h + y] = data[y * w + x];
                }
            }
            (h, w, out)
        }
        _ => (w, h, data),
    }
}

fn parse_area(s: &str) -> std::result::Result<(f64, f64, f64, f64), String> {
    let v: Vec<f64> = s.split(',').map(|x| x.trim().parse::<f64>()).collect::<std::result::Result<_, _>>()
        .map_err(|e| e.to_string())?;
    match v[..] {
        [l, t, w, h] => Ok((l, t, w, h)),
        _ => Err("expected left,top,width,height in mm".into()),
    }
}

fn scan(t: Box<dyn Transport>, req: &ScanRequest, output: &std::path::Path) -> Result<()> {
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

/// Standard deviation of the Laplacian of the first channel, divided by the
/// mean level, over the central 90% of the image. Higher is sharper.
fn sharpness(img: &escil::esci::job::Image) -> (f64, f64) {
    let (w, h) = (img.width as usize, img.height as usize);
    let spp = img.color.samples_per_pixel() as usize;
    let sixteen = img.color.bits_per_sample() == 16;
    let max = if sixteen { 65535.0 } else { 255.0 };
    let at = |x: usize, y: usize| -> f64 {
        let i = (y * w + x) * spp;
        if sixteen {
            u16::from_le_bytes([img.data[2 * i], img.data[2 * i + 1]]) as f64 / max
        } else {
            img.data[i] as f64 / max
        }
    };
    let (x0, x1, y0, y1) = (w / 20 + 1, w - w / 20 - 1, h / 20 + 1, h - h / 20 - 1);
    let (mut sum, mut sum2, mut level, mut n) = (0.0, 0.0, 0.0, 0.0);
    for y in y0..y1 {
        for x in x0..x1 {
            let c = at(x, y);
            let lap = at(x - 1, y) + at(x + 1, y) + at(x, y - 1) + at(x, y + 1) - 4.0 * c;
            sum += lap;
            sum2 += lap * lap;
            level += c;
            n += 1.0;
        }
    }
    let mean_lap = sum / n;
    let sd = (sum2 / n - mean_lap * mean_lap).max(0.0).sqrt();
    let mean = level / n;
    (sd / mean.max(1e-9), mean)
}

fn describe(b: &[u8]) -> &'static str {
    match b {
        [0x06] => "ACK",
        [0x15] => "NAK",
        [0x02, ..] => "STX: legacy ESC/I data block",
        _ => "data",
    }
}

fn parse_fcc(s: &str) -> Result<Fcc> {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 4 || !s.is_ascii() {
        bail!("request code must be 1 to 4 ASCII characters");
    }
    let mut code = [b' '; 4];
    code[..b.len()].copy_from_slice(b);
    Ok(Fcc(code))
}

fn section(title: &str, dict: &Dict) {
    println!("== {title}");
    let mut out = String::new();
    write_tree(&mut out, dict, 2).unwrap();
    print!("{out}");
}

fn hexdump(data: &[u8]) {
    for (i, chunk) in data.chunks(16).enumerate() {
        let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
        let ascii: String =
            chunk.iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' }).collect();
        println!("  {:06x}  {:<47}  {ascii}", i * 16, hex.join(" "));
    }
}
