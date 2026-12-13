use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use escil::esci2::codec::Tokenizer;
use escil::esci::job::{ColorFormat, FilmType, ScanRequest, Source};
use escil::esci::Esci;
use escil::esci2::{Esci2, Mode};
use escil::CommandSet;
mod args;
mod convert;
mod dev;
mod device;
mod icc;
mod imageops;
mod output;
mod scanning;
mod tiff;

use args::*;
use convert::*;
use dev::*;
use device::*;
use imageops::*;
use output::*;
use scanning::*;

use std::path::PathBuf;
use std::time::{Duration, Instant};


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

#[cfg(test)]
mod tests {
    

    #[test]
    fn rotation_per_frame() {
        use clap::Parser;
        let cli = super::Cli::try_parse_from(["escil", "invert", "in.tiff", "-o", "o.tiff", "--rotate", "180,90"]).unwrap();
        let super::Command::Invert { convert, .. } = cli.command else { panic!() };
        assert_eq!((convert.rotation(0), convert.rotation(1), convert.rotation(5)), (180, 90, 90));
        assert!(super::Cli::try_parse_from(["escil", "invert", "i", "-o", "o", "--rotate", "45"]).is_err());
    }

}
