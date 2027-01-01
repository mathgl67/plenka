// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use plenka_drivers::esci::job::ColorFormat;
use std::path::PathBuf;

mod dev;

use plenka_roll::library::Library;
use plenka_roll::interrupt;
use plenka_roll::progress::{printable, tell};
use plenka_roll::settings::*;
use plenka_roll::output::*;
use plenka_roll::{camera, convert, device, imageops, presets, scanning, settings, tiff};

/// Under the short help, which leaves the finer options out.
const MORE: &str = "The everyday options; --help has them all, in full.";

#[derive(Parser)]
#[command(name = "plenka", version = plenka_roll::VERSION, about = "Open-source film scanning tool")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List connected scanners
    List,
    /// List models known to plenka
    Models,
    /// Query the scanner (identity, capabilities, status)
    Info {
        #[command(flatten)]
        device: DeviceArgs,
    },
    /// Give back the film holder a Plustek OpticFilm 135 or 135i, or a Canon FS4000US, drew in
    Eject {
        #[command(flatten)]
        device: DeviceArgs,
    },
    /// Scan one area to a TIFF file
    Scan(ScanArgs),
    /// Preview the film holder, find the frames, scan each one
    /// (and with --convert make the positives)
    #[command(after_help = MORE)]
    ScanFrames(ScanFramesArgs),
    /// List the export recipes (the user's recipes.toml)
    Recipes,
    /// List the signatures (the user's signatures.toml)
    Signatures,
    /// List the borders (the user's borders.toml)
    Borders,
    /// List the presets (the user's presets.toml)
    Presets,
    /// Find the frames in a preview TIFF of the film holder
    Frames {
        /// Preview written by `plenka scan --source holder ...`
        preview: PathBuf,
        #[command(flatten)]
        detect: DetectArgs,
        /// Write an annotated 8-bit copy of the preview with the frames drawn
        #[arg(long, value_parser = parse_tiff_path)]
        annotate: Option<PathBuf>,
    },
    /// Convert scans (linear TIFFs) to positives: negatives, B&W or color, and slides
    #[command(after_help = MORE)]
    Convert {
        /// Linear scans, or a roll's folder
        ///
        /// Linear scans, or a roll's folder (its frame scans); several are
        /// converted as one roll. <name>-ir.tiff next to a color scan is used
        /// as its infrared pass; previews and files named *-ir.tiff,
        /// *-positive.* or *-positive-<PX>.* are skipped
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Output file or folder, instead of the export recipes
        ///
        /// Output file (.tiff, .jpg or .dng), or a directory (several
        /// inputs, or ending with /; created if needed), where the
        /// positives are named by --name (2026-06-01.tiff, or .jpg, .dng),
        /// as --format, --resize, --extra say. Without it, the roll is
        /// exported by its recipes (--export) into its folder
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Do not use the infrared passes found next to the scans
        #[arg(long)]
        no_ice: bool,
        /// The film's frame format (135, half, 645, 6x7, ... or LxW in mm,
        /// along x across the film): the picture size for --crop when the
        /// roll has too few frames to measure it
        #[arg(long, hide_short_help = true, value_parser = settings::parse_frame_size, help_heading = "Geometry")]
        frame_size: Option<plenka_filmscan::frames::FrameSize>,
        /// The film: negative, inverted, or slide, only exposed (default:
        /// `film` in plenka.toml, else negative)
        #[arg(long, value_enum)]
        film: Option<settings::RollFilm>,
        /// A preset's settings, under the options given
        ///
        /// The settings of a preset (`plenka presets` lists them), over the
        /// roll's and under the options given here; repeat for several, the
        /// last one's settings first
        #[arg(long, value_name = "NAME")]
        preset: Vec<String>,
        #[command(flatten)]
        convert: ConvertArgs,
    },
    /// Bring pictures already scanned into a roll
    ///
    /// Bring pictures already scanned (JPEG or TIFF, a lab's or another
    /// program's) into a roll: each becomes a scan of plenka's (NN.tiff, 16 bits,
    /// linear), numbered after those there. The originals are only read.
    Import(plenka_roll::import::ImportArgs),
    /// Renumber a roll's frames, as the negative numbers them
    ///
    /// Renumber a roll's frames, as the negative numbers them: film scanned
    /// emulsion side up often comes last frame first. The scans are renamed,
    /// what plenka.toml and roll.toml say of each frame follows it; the
    /// positives already exported keep their names. Close the roll in
    /// plenka-gui first: it would save the settings it knows over these.
    Renumber(plenka_roll::renumber::RenumberArgs),
    /// Protect a roll's raw scans from a disk's decay
    ///
    /// Protect a roll's raw scans from a disk's decay: parity is written
    /// beside them (scans.par2, scans.vol*.par2), from which damaged parts can
    /// be made again, by any PAR2 program. Run it again after scanning more
    /// frames or renumbering them: the scans are checked first. It does not
    /// replace a backup.
    Protect(plenka_roll::parity::ProtectArgs),
    /// Check a roll's raw scans against their parity
    ///
    /// Check a roll's raw scans, infrared passes too, against the parity
    /// `plenka protect` wrote. No scan is changed (the date all was found
    /// intact is kept in .plenka); the exit status says whether it is.
    Verify(plenka_roll::parity::VerifyArgs),
    /// Repair a roll's raw scans with their parity
    ///
    /// Make again a roll's raw scans that are damaged or missing, from the
    /// parity `plenka protect` wrote. The damaged ones are kept
    /// (01.tiff.damaged). All or nothing: when too much is lost, nothing is
    /// changed.
    Repair(plenka_roll::parity::RepairArgs),
    /// Remove dust specks from a positive gray TIFF (bright specks)
    Dust {
        /// The positive, a gray TIFF
        input: PathBuf,
        /// The cleaned copy, a TIFF
        #[arg(short, long, value_parser = parse_tiff_path)]
        output: PathBuf,
        /// Also write the filled mask (white = filled)
        #[arg(long, value_parser = parse_tiff_path)]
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
    /// `plenka scan` with experimental protocol settings
    Scan {
        #[command(flatten)]
        scan: ScanArgs,
        #[command(flatten)]
        experiments: Experiments,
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
    /// The Perfection V600's status and identity, and its driver's first scans:
    /// it is new, stay by the scanner (docs/v600.md)
    V600 {
        #[command(flatten)]
        device: DeviceArgs,
        /// The scanner's firmware (Epson's file, or the one captures/usbseq.py
        /// takes out of a USB capture): kept for the next times, and sent if
        /// the scanner has none
        #[arg(long)]
        firmware: Option<PathBuf>,
        /// Scan the whole film area at 400 dpi to this TIFF file
        #[arg(long, value_name = "FILE")]
        preview: Option<PathBuf>,
        /// Scan a frame at 3200 dpi to this TIFF file (color negative)
        #[arg(long, value_name = "FILE")]
        frame: Option<PathBuf>,
        /// The frame's place, in mm: a captured one if not given
        /// (39.15,11.24,23.69,35.94)
        #[arg(long, value_name = "L,T,W,H", value_parser = plenka_roll::settings::parse_area, requires = "frame")]
        area: Option<plenka_roll::settings::AreaMm>,
        /// Scan the frame's infrared too
        #[arg(long, requires = "frame")]
        ice: bool,
    },
    /// What a camera connected by USB says and, for a Nikon or a Fujifilm, its driver's first
    /// pictures. They go through its memory: no card is needed, the one there is not touched
    Camera {
        /// The f-number, the nearest the lens has; what is changed is put back at the end
        #[arg(long, value_parser = plenka_roll::settings::positive_f64)]
        aperture: Option<f64>,
        /// The exposure time in seconds, 0.5 or 1/60
        #[arg(long, value_name = "SECONDS", value_parser = plenka_roll::camera::parse_time)]
        shutter: Option<f64>,
        #[arg(long, value_parser = plenka_roll::settings::positive_f64)]
        iso: Option<f64>,
        /// Let the camera focus
        #[arg(long)]
        autofocus: bool,
        /// Move the focus by so many steps of the lens' motor, away if positive
        #[arg(long, value_name = "STEPS", allow_negative_numbers = true)]
        focus: Option<i32>,
        /// Write what the lens sees to this JPEG file
        #[arg(long, value_name = "FILE")]
        seen: Option<PathBuf>,
        /// Magnify it: a part this many pixels of the picture wide (1920, 960, 640, 320)
        #[arg(long, value_name = "PIXELS", requires = "seen")]
        magnify: Option<u32>,
        /// What it says of its exposure, and whether its live view and its meter follow it; no
        /// picture is taken
        #[arg(long)]
        probe: bool,
        /// Take this many pictures from here, without focusing
        #[arg(long, value_name = "N", default_value_t = 0)]
        shoot: u32,
        /// Then wait this many seconds for those taken with the camera's button
        #[arg(long, value_name = "SECONDS", default_value_t = 0)]
        wait: u32,
        /// Write what goes through the cable to this text file, to have a camera supported:
        /// neither the pictures, nor the owner's name, nor the serial number
        #[arg(long, value_name = "FILE")]
        record: Option<PathBuf>,
        /// The folder they are written to
        #[arg(short, long, value_name = "FOLDER", default_value = ".")]
        output: PathBuf,
    },
    /// Compare the sharpness of TIFF files written by `plenka scan`
    Sharpness { files: Vec<PathBuf> },
    /// Sum up the timing statistics (files or folders of *.jsonl, the
    /// interface's by default; `PLENKA_PERF=folder` makes the command line
    /// write them too): each path is summed up apart, to compare runs
    Perf { paths: Vec<PathBuf> },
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

fn main() -> std::process::ExitCode {
    match run() {
        Err(e) if e.downcast_ref::<plenka_roll::progress::Cancelled>().is_some() => {
            tell("Cancelled.\n");
            // By its button, on the scanner: not a failure. By a signal: what follows
            // (`plenka scan && ...`) must not go on.
            interrupt::came().map_or(std::process::ExitCode::SUCCESS, |n| interrupt::exit_code(n).into())
        }
        Err(e) => {
            tell(&format!("Error: {}\n", printable(&format!("{e:?}"))));
            std::process::ExitCode::FAILURE
        }
        Ok(()) => std::process::ExitCode::SUCCESS,
    }
}

/// Whether the command asks its report if it should stop: Ctrl+C then does so, between two
/// blocks of a scan. It ends the others at once.
fn stops(c: &Command) -> bool {
    use Command::*;
    matches!(
        c,
        Scan(_) | ScanFrames(_) | Convert { .. } | Import(_) | Protect(_) | Verify(_) | Repair(_)
            | Dev(DevCommand::Scan { .. } | DevCommand::V600 { .. } | DevCommand::Camera { .. })
    )
}

/// Refuse a command whose `files` (what it reads, what it writes) are not
/// each their own, however their paths are written: one would be lost.
fn apart(files: &[Option<&PathBuf>]) -> Result<()> {
    let place = |p: &PathBuf| {
        p.canonicalize().ok().or_else(|| {
            let dir = p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
            Some(dir.canonicalize().ok()?.join(p.file_name()?))
        }).unwrap_or_else(|| p.clone())
    };
    let mut seen = Vec::new();
    for p in files.iter().flatten() {
        let at = place(p);
        if seen.contains(&at) {
            bail!("{} is given twice: writing it would lose the other; give another name", p.display());
        }
        seen.push(at);
    }
    Ok(())
}

fn run() -> Result<()> {
    // The matches too: which conversion options were given, over the
    // roll's settings file.
    let matches = <Cli as clap::CommandFactory>::command().get_matches();
    let cli = <Cli as clap::FromArgMatches>::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    // Everything the work reports is printed on stderr.
    let r = &plenka_roll::progress::Stderr;
    if stops(&cli.command) {
        interrupt::listen();
    }
    // Timing statistics, when asked: PLENKA_PERF=1 for the usual folder.
    if let Some(dir) = std::env::var_os("PLENKA_PERF").filter(|v| !v.is_empty()) {
        let dir = if dir == "1" { plenka_roll::perf::default_dir()? } else { PathBuf::from(dir) };
        plenka_roll::perf::write_to(Some(&dir));
    }
    match cli.command {
        Command::List => {
            device::scanner_lines()?.iter().for_each(|l| println!("{}", printable(l)));
            Ok(())
        }
        Command::Models => {
            for m in plenka_drivers::MODELS {
                println!(
                    "{:04x}:{:04x}  {}{}  {:?}{}{}{}",
                    m.vid, m.pid, m.name,
                    match (m.alt_name, m.es2_id) {
                        ("", "") => String::new(),
                        (alt, "") => format!(" ({alt})"),
                        (alt, id) => format!(" ({alt}, {id})"),
                    },
                    m.command_set,
                    if m.has_tpu { " TPU" } else { "" },
                    if m.has_ice { " ICE" } else { "" },
                    if m.command_set != plenka_drivers::CommandSet::Esci && m.command_set != plenka_drivers::CommandSet::Esci2 { "  (film in the holder only)" } else { "" },
                );
            }
            Ok(())
        }
        Command::Info { device } => {
            print!("{}", printable(&device::info(device.get(), r)?));
            Ok(())
        }
        Command::Eject { device } => {
            println!("{}", device::eject(device.get(), r)?);
            Ok(())
        }
        Command::Scan(a) => scanning::scan_command(&a, &Experiments::default(), r),
        Command::ScanFrames(mut a) => {
            let given = presets::under(matches.subcommand_matches("scan-frames").map(plenka_roll::settings_file::Layer::given).unwrap_or_default(), &a.preset)?;
            if a.convert {
                convert::check_given(&given, &a.convert_args, &Library::load()?, true)?;
            } else {
                convert::check_unconverted(&given)?;
            }
            if a.detect.film == FilmArg::Slide {
                a.convert_args = plenka_roll::settings_file::slides(&given)?;
            }
            scanning::scan_frames(a, &given, &Library::load()?, r)
        }
        Command::Recipes => {
            let path = plenka_roll::recipes::user_path()?;
            let all = plenka_roll::recipes::Recipes::load(&path)?;
            println!("{}{}", path.display(), if path.exists() { "" } else { " (not there: the recipes plenka comes with)" });
            let name = all.list.iter().map(|c| c.name.chars().count()).max().unwrap_or(0);
            let folder = all.list.iter().map(|c| c.folder.chars().count() + 1).max().unwrap_or(0);
            for c in &all.list {
                let default = if all.default.contains(&c.name) { "  (default)" } else { "" };
                println!("  {:<name$}  {:<folder$}  {}{default}", c.name, format!("{}/", c.folder), c.summary());
            }
            Ok(())
        }
        Command::Signatures => {
            let path = plenka_roll::signatures::user_path()?;
            let all = plenka_roll::signatures::Signatures::load(&path)?;
            println!("{}{}", path.display(), if path.exists() { "" } else { " (not there: no signatures yet)" });
            let name = all.list.iter().map(|s| s.name.chars().count()).max().unwrap_or(0);
            for s in &all.list {
                let what = match &s.image {
                    Some(p) => format!("picture {}", p.display()),
                    None => format!("text {:?}", s.text),
                };
                println!("  {:<name$}  {}", printable(&s.name), printable(&what));
            }
            Ok(())
        }
        Command::Borders => {
            let path = plenka_roll::borders::user_path()?;
            let all = plenka_roll::borders::Borders::load(&path)?;
            println!("{}{}", path.display(), if path.exists() { "" } else { " (not there: the borders plenka comes with)" });
            let name = all.list.iter().map(|b| b.name.chars().count()).max().unwrap_or(0);
            for b in &all.list {
                println!("  {:<name$}  {}", printable(&b.name), b.border.text());
            }
            Ok(())
        }
        Command::Presets => {
            let path = presets::user_path()?;
            let all = presets::Presets::load(&path)?;
            println!("{}{}", path.display(), if path.exists() { "" } else { " (not there: the presets plenka comes with)" });
            let name = all.list.iter().map(|p| p.name.chars().count()).max().unwrap_or(0);
            for p in &all.list {
                println!("  {:<name$}  {}", printable(&p.name), printable(&p.summary()));
            }
            Ok(())
        }
        Command::Frames { preview, detect, annotate } => {
            apart(&[Some(&preview), annotate.as_ref()])?;
            let img = tiff::read(&preview).with_context(|| format!("read {}", preview.display()))?;
            let det = scanning::frames_in(&img, &detect);
            scanning::frame_lines(&det, img.resolution as f64).iter().for_each(|l| println!("{l}"));
            if let Some(out) = annotate {
                write_annotated(&img, &det, &out)?;
                tell(&format!("Annotated preview: {}\n", out.display()));
            }
            Ok(())
        }
        Command::Convert { inputs, output, no_ice, frame_size, film, preset, mut convert } => {
            convert.frame_size = frame_size;
            let given = presets::under(matches.subcommand_matches("convert").map(plenka_roll::settings_file::Layer::given).unwrap_or_default(), &preset)?;
            convert::convert_files(convert::ConvertFiles { inputs, output, no_ice, film }, &convert, &given, &Library::load()?, r)
        }
        Command::Import(a) => plenka_roll::import::run(&a, r),
        Command::Renumber(a) => plenka_roll::renumber::run(&a, r),
        Command::Protect(a) => plenka_roll::parity::protect(&a, r),
        Command::Verify(a) => plenka_roll::parity::verify(&a, r),
        Command::Repair(a) => plenka_roll::parity::repair(&a, r),
        Command::Dust { input, output, mask, dust } => {
            apart(&[Some(&input), Some(&output), mask.as_ref()])?;
            let img = tiff::read(&input).with_context(|| format!("read {}", input.display()))?;
            if img.color.samples_per_pixel() != 1 {
                bail!("dust removal works on gray images for now");
            }
            let mut gray = imageops::to_gray(&img);
            let rep = plenka_roll::convert::run_dust(&mut gray, &dust, r);
            write_gray(&gray, img.color.bits_per_sample() as u8, &output)?;
            if let Some(m) = mask {
                let out = plenka_drivers::esci::job::Image {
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
            DevCommand::Scan { scan, experiments } => scanning::scan_command(&scan, &experiments, r),
            DevCommand::Focus { device, value, tpu } => dev::focus(device.get(), value, tpu, r),
            DevCommand::V600 { device, firmware, preview, frame, area, ice } => {
                let trial = device::V600Trial { preview, frame, area, ice };
                print!("{}", printable(&device::v600_command(device.get(), firmware.as_deref(), &trial, r)?));
                Ok(())
            }
            DevCommand::Camera { aperture, shutter, iso, autofocus, focus, seen, magnify, probe, shoot, wait, record, output } => camera::trial(&camera::Trial { aperture, shutter, iso, autofocus, focus, seen, magnify, probe, shoot, wait: std::time::Duration::from_secs(wait.into()), record, output }, r),
            DevCommand::Sharpness { files } => dev::sharpness_files(files, &mut std::io::stdout()),
            DevCommand::Perf { paths } => dev::perf(paths, &mut std::io::stdout()),
            DevCommand::Probe { device } => dev::probe(device.get(), r),
            DevCommand::Raw { device, code, control } => dev::raw(device.get(), &code, control, r),
        },
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    // The settings' own parsing is tested in plenka-roll: here, the
    // commands and how their options are named.

    #[test]
    fn renamed_options() {
        let ok = |a: &[&str]| super::Cli::try_parse_from(a).is_ok();
        assert!(ok(&["plenka", "scan", "--source", "holder", "--film", "color", "--gamma", "1.0"]));
        assert!(ok(&["plenka", "scan-frames", "--film", "bw", "-o", "roll", "--convert", "--output-depth", "8"]));
        assert!(ok(&["plenka", "dev", "scan", "--table-gain", "3.6"]));
        assert!(ok(&["plenka", "dev", "v600", "--firmware", "esfwa1.bin"]));
        assert!(ok(&["plenka", "dev", "v600", "--preview", "p.tiff", "--frame", "f.tiff", "--ice", "--area", "39.2,11.2,23.7,35.9"]));
        assert!(!ok(&["plenka", "dev", "v600", "--ice"]));
        assert!(!ok(&["plenka", "invert", "a.tiff", "-o", "b.tiff"]));
        assert!(!ok(&["plenka", "scan", "--source", "tpu"]));
        assert!(!ok(&["plenka", "scan", "--film", "negative"]));
        assert!(!ok(&["plenka", "convert", "a.tiff", "-o", "b.tiff", "-d", "04b8:0151"]));
    }

    #[test]
    fn a_file_is_not_written_over_another_of_the_command() {
        let d = plenka_roll::testutil::tmp_dir("apart");
        let (a, b) = (d.join("a.tiff"), d.join("b.tiff"));
        std::fs::write(&a, "").unwrap();
        std::fs::create_dir(d.join("sub")).unwrap();
        assert!(super::apart(&[Some(&a), Some(&b), None]).is_ok());
        assert!(super::apart(&[Some(&a), Some(&d.join("sub/../a.tiff"))]).is_err());
        // Neither there yet.
        assert!(super::apart(&[Some(&a), Some(&b), Some(&d.join("sub/../b.tiff"))]).is_err());
        let ok = |a: &[&str]| super::Cli::try_parse_from(a).is_ok();
        assert!(!ok(&["plenka", "frames", "p.tiff", "--film", "color", "--annotate", "a.jpg"]));
        assert!(!ok(&["plenka", "dust", "a.tiff", "-o", "b.tiff", "--mask", "m.png"]));
    }

    #[test]
    fn ctrl_c_asks_only_what_can_stop() {
        let stops = |a: &[&str]| super::stops(&super::Cli::try_parse_from(a).unwrap().command);
        for a in [&["plenka", "scan", "-o", "a.tiff"][..], &["plenka", "scan-frames", "-o", "r/", "--film", "bw"], &["plenka", "convert", "a.tiff"], &["plenka", "dev", "v600"], &["plenka", "dev", "camera"]] {
            assert!(stops(a), "{a:?}");
        }
        for a in [&["plenka", "list"][..], &["plenka", "info"], &["plenka", "dust", "a.tiff", "-o", "b.tiff"], &["plenka", "dev", "probe"]] {
            assert!(!stops(a), "{a:?}");
        }
    }

    /// `-h`: the everyday options on a line each; `--help`: all of them.
    #[test]
    fn the_short_help_is_short() {
        use clap::CommandFactory;
        for name in ["convert", "scan-frames"] {
            let mut cmd = super::Cli::command();
            let sub = cmd.find_subcommand_mut(name).unwrap();
            let (short, long) = (sub.render_help().to_string(), sub.render_long_help().to_string());
            assert!(short.lines().count() < 75, "{name}: {} lines", short.lines().count());
            for o in ["--exposure", "--contrast", "--export", "--rotate"] {
                assert!(short.contains(o), "{name} {o}");
            }
            assert!(!short.contains("--sharpen-threshold") && long.contains("--sharpen-threshold"));
        }
        assert!(super::Cli::try_parse_from(["plenka", "signatures"]).is_ok() && super::Cli::try_parse_from(["plenka", "borders"]).is_ok());
        assert!(super::Cli::try_parse_from(["plenka", "dust", "a.tiff", "-o", "b.png"]).is_err());
    }

    /// The guide (`book/`) has every option of the commands but `dev`'s, in
    /// the pages of its command, and none that does not exist, in both
    /// languages. Its links and the rest: `book/check.py`.
    #[test]
    fn the_guide_has_every_option() {
        use clap::CommandFactory;
        use std::collections::BTreeSet;
        fn longs(cmd: &clap::Command, all: &mut BTreeSet<String>) {
            all.extend(cmd.get_arguments().filter_map(|a| a.get_long()).map(String::from));
            cmd.get_subcommands().for_each(|c| longs(c, all));
        }
        // The `--options` of a text: not a link's anchor, nor a table's rule.
        fn written(text: &str) -> BTreeSet<String> {
            let ends = |c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            text.match_indices("--")
                .filter(|&(i, _)| text[..i].chars().next_back().is_none_or(|c| c.is_whitespace() || "`([|/".contains(c)))
                .map(|(i, _)| text[i + 2..].split(ends).next().unwrap_or("").trim_end_matches('-').to_string())
                .filter(|o| o.starts_with(|c: char| c.is_ascii_lowercase()))
                .collect()
        }
        let book = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../book");
        if !book.is_dir() {
            return; // the crate alone, from crates.io
        }
        let mut cmd = super::Cli::command();
        cmd.build();
        let mut known: BTreeSet<String> = ["help", "version"].map(String::from).into();
        longs(&cmd, &mut known);
        // Other programs': cargo's, udevadm's, install.sh's, gphoto2's, flatpak's.
        known.extend(["release", "reload", "remove", "capture-tethered", "filename", "set-config", "user", "command"].map(String::from));
        let mut wrong = Vec::new();
        for lang in ["en", "fr"] {
            let src = book.join(lang).join("src");
            let read = |name: &str| std::fs::read_to_string(src.join(name)).unwrap();
            let page = |name: &str| written(&read(name));
            for sub in cmd.get_subcommands().filter(|c| !["dev", "help"].contains(&c.get_name())) {
                let pages: &[&str] = match sub.get_name() {
                    "convert" => &["converting.md"],
                    "scan-frames" => &["scanning.md", "converting.md"],
                    "import" => &["importing.md"],
                    "protect" | "verify" | "repair" => &["protecting.md"],
                    // `dust` has the options of `convert`.
                    "dust" => &["other-commands.md", "converting.md"],
                    _ => &["other-commands.md"],
                };
                let there: BTreeSet<String> = pages.iter().flat_map(|p| page(p)).collect();
                // `-o` will do for `--output`.
                let short = |a: &clap::Arg| a.get_short().is_some_and(|c| pages.iter().any(|p| read(p).contains(&format!(" -{c} ")) || read(p).contains(&format!("`-{c}`"))));
                for a in sub.get_arguments() {
                    let Some(o) = a.get_long().filter(|&o| o != "help" && !there.contains(o)) else { continue };
                    if short(a) {
                        continue;
                    }
                    wrong.push(format!("{lang}/{}: no --{o} of `plenka {}`", pages[0], sub.get_name()));
                }
            }
            for file in std::fs::read_dir(&src).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "md")) {
                let name = file.file_name().unwrap().to_str().unwrap();
                for o in page(name).iter().filter(|o| !known.contains(*o)) {
                    wrong.push(format!("{lang}/{name}: --{o} does not exist"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn presets_are_the_command_s() {
        assert!(super::Cli::try_parse_from(["plenka", "presets"]).is_ok());
        let cli = super::Cli::try_parse_from(["plenka", "convert", "a.tiff", "--preset", "Soft", "--preset", "Vivid colors"]).unwrap();
        let super::Command::Convert { preset, .. } = cli.command else { panic!("not convert") };
        assert_eq!(preset, ["Soft", "Vivid colors"]);
        let cli = super::Cli::try_parse_from(["plenka", "scan-frames", "--convert", "--preset", "Soft"]).unwrap();
        let super::Command::ScanFrames(a) = cli.command else { panic!("not scan-frames") };
        assert_eq!(a.preset, ["Soft"]);
    }

    #[test]
    fn convert_takes_the_frame_size_and_the_settings() {
        let cli = super::Cli::try_parse_from(["plenka", "convert", "a.tiff", "b.tiff", "-o", "out/", "--frame-size", "645", "--no-ice", "--local", "0"]).unwrap();
        let super::Command::Convert { inputs, no_ice, frame_size, convert, .. } = cli.command else { panic!("not convert") };
        assert_eq!(inputs.len(), 2);
        assert!(no_ice && frame_size.is_some() && convert.local == 0.0);
        assert!(super::Cli::try_parse_from(["plenka", "convert", "-o", "out/"]).is_err(), "inputs are required");
        assert!(super::Cli::try_parse_from(["plenka", "frames", "p.tiff", "--film", "color", "--annotate", "a.tiff"]).is_ok());
    }
}
