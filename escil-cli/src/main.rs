use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use escil::esci::job::ColorFormat;
use std::path::PathBuf;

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
use output::*;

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
        /// files named *-ir.tiff or *-positive.* are skipped
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Output file, or with several inputs a directory, where each
        /// positive is named <name>-positive.tiff (or .jpg, .dng)
        #[arg(short, long)]
        output: PathBuf,
        /// Do not use the infrared passes found next to the scans
        #[arg(long)]
        no_ice: bool,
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
    let cli = Cli::parse();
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
        Command::Scan(a) => scanning::scan_command(&a, 0, None),
        Command::ScanFrames(a) => scanning::scan_frames(a),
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
        Command::Convert { inputs, output, no_ice, convert } => convert::convert_files(inputs, output, no_ice, &convert),
        Command::Dust { input, output, mask, dust } => {
            let img = tiff::read(&input).with_context(|| format!("read {}", input.display()))?;
            if img.color.samples_per_pixel() != 1 {
                bail!("dust removal works on gray images for now");
            }
            let mut gray = imageops::to_gray(&img);
            let rep = imageops::run_dust(&mut gray, &dust);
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
            DevCommand::Scan { scan, scan_mode, table_gain } => scanning::scan_command(&scan, scan_mode, table_gain),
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
        assert_eq!((convert.rotation(0), convert.rotation(1), convert.rotation(5)), (180, 90, 90));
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
