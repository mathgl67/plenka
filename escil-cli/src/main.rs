use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use escil::esci::job::ColorFormat;
use std::path::PathBuf;

mod dev;

use escil_roll::settings::*;
use escil_roll::output::*;
use escil_roll::{convert, device, imageops, scanning, settings, tiff};

#[derive(Parser)]
#[command(name = "escil", version, about = "Open-source Epson film scanner tool")]
struct Cli {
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
    Info {
        #[command(flatten)]
        device: DeviceArgs,
    },
    /// Scan one area to a TIFF file
    Scan(ScanArgs),
    /// Preview the film holder, find the frames, scan each one
    /// (and with --convert make the positives)
    ScanFrames(ScanFramesArgs),
    /// Find the frames in a preview TIFF of the film holder
    Frames {
        /// Preview written by `escil scan --source holder ...`
        preview: PathBuf,
        #[command(flatten)]
        detect: DetectArgs,
        /// Write an annotated 8-bit copy of the preview with the frames drawn
        #[arg(long)]
        annotate: Option<PathBuf>,
    },
    /// Convert negative scans (linear TIFFs, B&W or color) to positives
    Convert {
        /// Linear negative scans; several are converted as one roll.
        /// <name>-ir.tiff next to a color scan is used as its infrared pass;
        /// files named *-ir.tiff, *-positive.* or *-positive-<PX>.* are
        /// skipped
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Output file, or with several inputs a directory, where each
        /// positive is named <name>-positive.tiff (or .jpg, .dng)
        #[arg(short, long)]
        output: PathBuf,
        /// Do not use the infrared passes found next to the scans
        #[arg(long)]
        no_ice: bool,
        /// The film's frame format (135, half, 645, 6x7, ... or LxW in mm,
        /// along x across the film): the picture size for --crop when the
        /// roll has too few frames to measure it
        #[arg(long, value_parser = settings::parse_frame_size, help_heading = "Geometry")]
        frame_size: Option<filmscan::frames::FrameSize>,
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
    /// Protocol exploration and test tools
    #[command(subcommand)]
    Dev(DevCommand),
}

#[derive(Subcommand)]
enum DevCommand {
    /// `escil scan` with experimental protocol settings
    Scan {
        #[command(flatten)]
        scan: ScanArgs,
        /// FS W scanning mode byte (VueScan uses 1)
        #[arg(long, default_value_t = 0, help_heading = "Experimental")]
        scan_mode: u8,
        /// Send linear R,G,B gamma tables with this gain (VueScan: 3.6)
        #[arg(long, help_heading = "Experimental")]
        table_gain: Option<f64>,
    },
    /// Experiment with focus: optionally select the transparency unit, set ESC p, read ESC q
    Focus {
        #[command(flatten)]
        device: DeviceArgs,
        /// Raw ESC p value in hex (e.g. 40, 59, ff), or nothing to only read
        value: Option<String>,
        /// Select the transparency unit (ESC e 1) first
        #[arg(long)]
        tpu: bool,
    },
    /// Compare the sharpness of TIFF files written by `escil scan`
    Sharpness { files: Vec<PathBuf> },
    /// Try safe handshakes with short timeouts and print the raw replies
    Probe {
        #[command(flatten)]
        device: DeviceArgs,
    },
    /// Send one ESC/I-2 request and dump the raw reply
    Raw {
        #[command(flatten)]
        device: DeviceArgs,
        /// Four-character request code, e.g. INFO, CAPA, STAT, RESA
        code: String,
        /// Send it in control mode instead of inquiry mode
        #[arg(long)]
        control: bool,
    },
}

fn main() -> Result<()> {
    // The matches too: which conversion options were given, over the
    // roll's settings file.
    let matches = <Cli as clap::CommandFactory>::command().get_matches();
    let cli = <Cli as clap::FromArgMatches>::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    // Everything the work reports is printed on stderr.
    let r = &escil_roll::progress::Stderr;
    match cli.command {
        Command::List => device::list(),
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
        Command::Info { device } => device::info(device.get()),
        Command::Scan(a) => scanning::scan_command(&a, 0, None, r),
        Command::ScanFrames(a) => scanning::scan_frames(a, r),
        Command::Frames { preview, detect, annotate } => {
            let img = tiff::read(&preview).with_context(|| format!("read {}", preview.display()))?;
            let det = scanning::frames_in(&img, &detect);
            scanning::print_frames(&det, img.resolution as f64);
            if let Some(out) = annotate {
                write_annotated(&img, &det, &out)?;
                eprintln!("Annotated preview: {}", out.display());
            }
            Ok(())
        }
        Command::Convert { inputs, output, no_ice, frame_size, mut convert } => {
            convert.frame_size = frame_size;
            let given = matches.subcommand_matches("convert").map(escil_roll::settings_file::Layer::given).unwrap_or_default();
            convert::convert_files(inputs, output, no_ice, &convert, &given, r)
        }
        Command::Dust { input, output, mask, dust } => {
            let img = tiff::read(&input).with_context(|| format!("read {}", input.display()))?;
            if img.color.samples_per_pixel() != 1 {
                bail!("dust removal works on gray images for now");
            }
            let mut gray = imageops::to_gray(&img);
            let rep = imageops::run_dust(&mut gray, &dust, r);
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
        Command::Dev(cmd) => match cmd {
            DevCommand::Scan { scan, scan_mode, table_gain } => scanning::scan_command(&scan, scan_mode, table_gain, r),
            DevCommand::Focus { device, value, tpu } => dev::focus(device.get(), value, tpu),
            DevCommand::Sharpness { files } => dev::sharpness_files(files),
            DevCommand::Probe { device } => dev::probe(device.get()),
            DevCommand::Raw { device, code, control } => dev::raw(device.get(), &code, control),
        },
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    #[test]
    fn rotation_per_frame() {
        let cli = super::Cli::try_parse_from(["escil", "convert", "in.tiff", "-o", "o.tiff", "--rotate", "180,90"]).unwrap();
        let super::Command::Convert { convert, .. } = cli.command else { panic!() };
        use escil_roll::settings::Rotate::{Angle, Auto};
        assert_eq!((convert.rotation(0, 1), convert.rotation(1, 2), convert.rotation(5, 6)), (Angle(180), Angle(90), Angle(90)));
        // One frame corrected by its number, the others in order.
        let cli = super::Cli::try_parse_from(["escil", "convert", "i", "-o", "o", "--rotate", "auto,10=270,12=auto,180"]).unwrap();
        let super::Command::Convert { convert, .. } = cli.command else { panic!() };
        assert_eq!([convert.rotation(0, 9), convert.rotation(1, 10), convert.rotation(2, 11), convert.rotation(3, 12)], [Auto, Angle(270), Angle(180), Auto]);
        assert!(escil_roll::settings::parse_rotate_entry("0=90").is_err() && escil_roll::settings::parse_rotate_entry("3=45").is_err());
        assert_eq!(escil_roll::settings::parse_rotation("auto"), Ok(escil_roll::settings::Rotate::Auto));
        assert!(escil_roll::settings::parse_rotation("45").is_err());
        assert!(super::Cli::try_parse_from(["escil", "convert", "i", "-o", "o", "--rotate", "45"]).is_err());
    }

    #[test]
    fn dust_warning_thresholds() {
        use super::convert::Dirt;
        let args = |extra: &[&str]| {
            let mut a = vec!["escil", "convert", "i.tiff", "-o", "o.tiff"];
            a.extend_from_slice(extra);
            let super::Command::Convert { convert, .. } = super::Cli::try_parse_from(a).unwrap().command else { panic!() };
            convert
        };
        let default = args(&[]);
        assert!(Dirt::Infrared(2.4).too_much(&default) && !Dirt::Infrared(0.9).too_much(&default));
        assert!(Dirt::Specks(20.0).too_much(&default) && !Dirt::Specks(11.0).too_much(&default));
        let off = args(&["--dust-warn", "0", "--dust-warn-specks", "0"]);
        assert!(!Dirt::Infrared(50.0).too_much(&off) && !Dirt::Specks(500.0).too_much(&off));
    }

    #[test]
    fn option_ranges() {
        let ok = |extra: &[&str]| {
            let mut a = vec!["escil", "convert", "i.tiff", "-o", "o.tiff"];
            a.extend_from_slice(extra);
            super::Cli::try_parse_from(a).is_ok()
        };
        assert!(ok(&["--base", "0.8"]) && ok(&["--base", "0.34,0.23,0.17"]));
        assert!(!ok(&["--base", "0.3,0.2"]) && !ok(&["--base", "0"]) && !ok(&["--base", "1.5"]));
        assert!(ok(&["--black", "0.0006,0.0013,0.0019"]) && !ok(&["--black", "1,1,1"]) && !ok(&["--black", "-0.1,0,0"]));
        assert!(ok(&["--shoulder", "1"]) && !ok(&["--shoulder", "1.5"]) && !ok(&["--neutral-mids", "-1"]));
        assert!(!ok(&["--film-gamma", "0"]) && !ok(&["--black-clip", "60"]) && !ok(&["--white-clip", "-1"]));
        assert!(!ok(&["--ice-width", "0"]) && !ok(&["--dust-size", "nan"]) && !ok(&["--exposure", "inf"]));
        assert!(ok(&["--exposure", "-0.5"]) && ok(&["--dust-warn", "0"]) && !ok(&["--dust-warn", "-1"]));
        let scan = |extra: &[&str]| super::Cli::try_parse_from([&["escil", "scan"][..], extra].concat()).is_ok();
        assert!(scan(&["--area", "0,12.5,36,24"]) && scan(&["--focus", "-1.5"]) && scan(&["--focus", "6"]));
        for bad in ["nan,0,1,1", "0,0,inf,1", "-1,0,1,1", "0,0,0,1", "0,0,1", "a,b,c,d"] {
            assert!(!scan(&["--area", bad]), "--area {bad}");
        }
        assert!(!scan(&["--focus", "7"]) && !scan(&["--focus", "-2.5"]));
        let frames = |extra: &[&str]| super::Cli::try_parse_from([&["escil", "frames", "p.tiff"][..], extra].concat()).is_ok();
        assert!(frames(&["--margin", "-2"]) && !frames(&["--margin", "nan"]));
        assert!(!frames(&["--min-frame", "0"]) && !frames(&["--min-frame", "-5"]));
    }

    /// Split a command line the way a shell does, for single quotes and
    /// backslashes only.
    fn shell_words(s: &str) -> Vec<String> {
        let (mut words, mut cur, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            match c {
                '\'' => quoted = !quoted,
                '\\' if !quoted => cur.extend(chars.next()),
                ' ' if !quoted => {
                    if any {
                        words.push(std::mem::take(&mut cur));
                    }
                    any = false;
                    continue;
                }
                _ => cur.push(c),
            }
            any = true;
        }
        if any {
            words.push(cur);
        }
        words
    }

    #[test]
    fn rescan_command_parses_back() {
        use escil_roll::settings::*;
        let a = ScanArgs {
            device: DeviceArgs { device: Some("04b8:0151".into()) },
            output: "my roll/it's-03.tiff".into(),
            resolution: 3200,
            source: SourceArg::Holder,
            mode: ModeArg::Color,
            depth: 16,
            area: Some((12.04, 30.0, 36.5, 24.25)),
            gamma: Some(GammaArg::G18),
            film: Some(FilmArg::Color),
            focus: Some(-1.5),
            ice: true,
            ir_depth: 16,
            samples: 2,
        };
        let line = a.command_line();
        let super::Command::Scan(b) = super::Cli::try_parse_from(shell_words(&line)).unwrap().command else { panic!("{line}") };
        assert_eq!(b.command_line(), line);
        assert_eq!(b.output, a.output);
        assert_eq!((b.resolution, b.depth, b.ir_depth, b.samples, b.focus, b.ice), (3200, 16, 16, 2, Some(-1.5), true));
        assert_eq!(b.area, Some((12.0, 30.0, 36.5, 24.2)), "the area is printed to 0.1 mm");
        assert!(b.film == Some(FilmArg::Color) && b.gamma == Some(GammaArg::G18) && b.source == SourceArg::Holder);
        assert_eq!(escil_roll::settings::shell_quote("roll-01.tiff"), "roll-01.tiff");
    }

    #[test]
    fn scans_refused_before_the_scanner_is_opened() {
        use escil_roll::settings::*;
        use super::scanning::{check_scan_options, check_scanner};
        let err = |r: anyhow::Result<()>| r.unwrap_err().to_string();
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

    #[test]
    fn renamed_options() {
        let ok = |a: &[&str]| super::Cli::try_parse_from(a).is_ok();
        assert!(ok(&["escil", "scan", "--source", "holder", "--film", "color", "--gamma", "1.0"]));
        assert!(ok(&["escil", "scan-frames", "--film", "bw", "-o", "roll", "--convert", "--output-depth", "8"]));
        assert!(ok(&["escil", "dev", "scan", "--table-gain", "3.6"]));
        assert!(!ok(&["escil", "invert", "a.tiff", "-o", "b.tiff"]));
        assert!(!ok(&["escil", "scan", "--source", "tpu"]));
        assert!(!ok(&["escil", "scan", "--film", "negative"]));
        assert!(!ok(&["escil", "convert", "a.tiff", "-o", "b.tiff", "-d", "04b8:0151"]));
    }
}
