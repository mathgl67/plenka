// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Pictures other programs made (a lab's JPEGs, another scanner's TIFFs)
//! brought into a roll. Each becomes a scan of plenka's: `NN.tiff`, 16 bits,
//! linear, turned upright, at the resolution it has on the film. From there on
//! the roll is as any other. The originals are only read.
//!
//! Positives are shown as they are, by settings that change nothing
//! ([`NEUTRAL`]), until someone moves them. Negatives are inverted as plenka's own
//! scans are: only the tone curve of their profile is taken off, the channels
//! staying what the scanner saw.

use crate::files::{folder_prefix, inside, ir_path, is_scan, read_as_scan, roll_file, roll_scans, LAST_NUMBER};
use crate::progress::{Event, Report};
use crate::settings::{Compression, FilmArg};
use crate::settings_file::{SettingsFile, FILE_NAME, FILM, FRAME_SIZE};
use crate::tiff::{self, ScanMeta};
use anyhow::{bail, ensure, Context, Result};
use plenka_drivers::esci::job::{ColorFormat, Image};
use plenka_filmscan::color::Space;
use plenka_filmscan::frames::FrameSize;
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// `plenka import`.
#[derive(clap::Args, Debug, Clone)]
pub struct ImportArgs {
    /// The pictures, JPEG or TIFF, or folders of them
    #[arg(required = true)]
    pub inputs: Vec<PathBuf>,
    /// The roll's folder, made if needed
    #[arg(short, long, value_name = "FOLDER")]
    pub output: PathBuf,
    /// What the pictures are: slide, positives already (a lab's scans too)
    ///
    /// What the pictures are: slide for positives, slides or a lab's scans of
    /// negatives, shown as they are; color or bw for negatives still to be
    /// inverted
    #[arg(long, value_enum)]
    pub film: FilmArg,
    /// The film's format, from which the resolution is worked out: 135, 645, 6x7…
    ///
    /// The film's format (135, half, 645, 6x6, 6x7, 4x5… or LxW in mm), from
    /// which the resolution is worked out: the one the files give is seldom the
    /// film's
    #[arg(long, value_name = "SIZE", value_parser = crate::settings::parse_frame_size, conflicts_with = "resolution")]
    pub frame_size: Option<FrameSize>,
    /// The resolution on the film, dpi, when it is known
    #[arg(short, long, value_name = "DPI", value_parser = clap::value_parser!(u32).range(MIN_DPI as i64..=MAX_DPI as i64))]
    pub resolution: Option<u32>,
    /// Read the values so, whatever the files say
    ///
    /// Read the values so, whatever the files say: srgb, or linear. By default,
    /// by the color profile in the file; without one, a JPEG or 8 bits are sRGB,
    /// and 16 bits are asked for
    #[arg(long, value_enum)]
    pub profile: Option<ProfileArg>,
    /// Leave out the infrared a color scan has in its fourth channel
    #[arg(long)]
    pub no_ir: bool,
    /// Negatives already cut to the picture: not cropped nor straightened
    #[arg(long)]
    pub no_crop: bool,
    /// How the values nothing in a file says how to read are: the interface's, whose
    /// pictures may be of several kinds.
    #[arg(skip)]
    pub unsaid: Option<ProfileArg>,
    /// Import again the pictures the roll has already
    #[arg(long)]
    pub again: bool,
    /// Say what would be imported, and write nothing
    #[arg(long)]
    pub dry_run: bool,
}

/// How the values of a picture are read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum ProfileArg {
    /// The usual pictures
    Srgb,
    /// Proportional to the light
    Linear,
}

/// The resolutions believed on film. What a file says under `SAID_DPI` is a
/// print's or a screen's (300, 72).
const MIN_DPI: u32 = 100;
const MAX_DPI: u32 = 20_000;
const SAID_DPI: u32 = 600;

/// A picture's long side on the film when only its file says it, mm.
const LONG_MM: std::ops::RangeInclusive<f64> = 10.0..=300.0;

/// The settings by which a positive is shown as it is: nothing exposed, rolled
/// off, cut, turned nor sharpened. Each may be a frame's own.
const NEUTRAL: &[(&str, Neutral)] = &[
    ("exposure", Neutral::Number(0)),
    ("shoulder", Neutral::Number(1)),
    ("crop", Neutral::Text("none")),
    ("deskew", Neutral::Text("none")),
    ("rotate", Neutral::Text("0")),
    ("sharpen", Neutral::Number(0)),
    ("color-noise", Neutral::Number(0)),
    // Known scanners' alone: it would do nothing, and say so for each frame.
    ("slide-color", Neutral::Number(0)),
];

/// The settings of negatives cut to the picture (`--no-crop`).
const CUT: &[(&str, Neutral)] = &[("crop", Neutral::Text("none")), ("deskew", Neutral::Text("none"))];

#[derive(Clone, Copy)]
enum Neutral {
    Number(i64),
    Text(&'static str),
}

impl Neutral {
    fn value(self) -> toml::Value {
        match self {
            Neutral::Number(n) => toml::Value::Integer(n),
            Neutral::Text(t) => toml::Value::String(t.into()),
        }
    }

    /// Whether `v`, a setting's value, says the same (`0`, `0.0`, `"0"`).
    fn is(self, v: &toml::Value) -> bool {
        let text = v.as_str().map_or_else(|| v.to_string(), str::to_string);
        match self {
            Neutral::Number(n) => text.trim().parse::<f64>().is_ok_and(|x| x == n as f64),
            Neutral::Text(t) => text.trim() == t,
        }
    }
}

/// What an import did.
#[derive(Clone, Debug, Default)]
pub struct Imported {
    /// The scans written, by number.
    pub scans: Vec<(u32, PathBuf)>,
    /// The pictures the roll had already, not imported.
    pub known: Vec<PathBuf>,
    /// Those that could not be, and why.
    pub failed: Vec<(PathBuf, String)>,
    /// Stopped before the last one.
    pub stopped: bool,
}

/// `plenka import`: [`import`], an error when a picture could not be.
pub fn run(a: &ImportArgs, r: &dyn Report) -> Result<()> {
    let done = import(a, r)?;
    let (n, failed) = (done.scans.len(), done.failed.len());
    if !a.dry_run {
        r.line(format!("{n} picture{} imported into {}", if n == 1 { "" } else { "s" }, a.output.display()));
    }
    ensure!(failed == 0, "{failed} picture{} could not be imported", if failed == 1 { "" } else { "s" });
    Ok(())
}

/// Import the pictures of `a`, in the order of their names. One that cannot be
/// is told and left out; stopped by `r`, those written are kept.
pub fn import(a: &ImportArgs, r: &dyn Report) -> Result<Imported> {
    let dir = &a.output;
    ensure!(dir.is_dir() || !dir.exists(), "{}: not a folder", dir.display());
    let files = pictures(&a.inputs)?;
    if !a.dry_run {
        crate::renumber::resume_telling(dir, r)?;
    }
    let mut roll = Roll::open(dir, a)?;
    let mut done = Imported::default();
    let mut found = Vec::new();
    for path in files {
        if r.cancelled() {
            done.stopped = true;
            return Ok(done);
        }
        match Source::open(&path).and_then(|s| s.asked(dir, a)) {
            Ok(f) if !a.again && !roll.originals.insert(f.source.crc) => {
                r.line(format!("{}: in the roll already, not imported again (--again to import it)", path.display()));
                done.known.push(path);
            }
            Ok(f) => found.push(f),
            Err(e) => done.fail(path, &e, r),
        }
    }
    if !found.is_empty() {
        roll.warn(&found, a, r);
    }
    // Gray or color, the whole roll: as its scans are, else gray for black and
    // white film, else color as soon as one picture is.
    let gray = roll.gray.unwrap_or_else(|| a.film == FilmArg::Bw || found.iter().all(|f| f.source.head.gray));
    let prefix = folder_prefix(dir);
    let scan_of = |n: u32| roll_file(&prefix, &format!("{n:02}.tiff"));
    if !a.dry_run {
        crate::room::check(&scan_of(roll.last + 1), found.iter().map(|f| f.bytes(gray)).sum())?;
    }
    let count = found.len();
    for (index, f) in found.into_iter().enumerate() {
        if r.cancelled() {
            done.stopped = true;
            break;
        }
        r.event(Event::Import { index, count });
        let mut one = || -> Result<(u32, PathBuf)> {
            // Past what a scan taken away may have left, its infrared alone.
            let free = |&n: &u32| crate::scanning::earlier_file(&scan_of(n)).is_none();
            let n = (roll.last + 1..=LAST_NUMBER).find(free).context("the roll has no number left for it")?;
            let path = scan_of(n);
            if a.dry_run {
                return Ok((n, path));
            }
            let (img, ir, meta) = f.scan(gray)?;
            std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
            inside(dir, &path)?;
            inside(dir, &ir_path(&path))?;
            // Before the scan: it is never seen without them.
            roll.settle(n, a)?;
            let write = |img: &Image, meta: &ScanMeta, path: &Path| crate::output::write_scan(img, meta, Compression::Lossless, path);
            let irp = ir_path(&path);
            if let Some(ir) = &ir {
                write(ir, &ScanMeta::default(), &irp)?;
            }
            if let Err(e) = write(&img, &meta, &path) {
                // Alone, it would be taken for the next one's.
                if ir.is_some() {
                    let _ = std::fs::remove_file(&irp);
                }
                return Err(e);
            }
            Ok((n, path))
        };
        match one() {
            Ok((n, path)) => {
                r.line(format!("{} -> {} ({} x {} px, {} dpi, {}{})", f.source.path.display(), path.file_name().unwrap_or_default().to_string_lossy(), f.size.0, f.size.1, f.dpi, f.reading, if f.infrared { ", infrared" } else { "" }));
                roll.last = n;
                done.scans.push((n, path));
            }
            Err(e) => done.fail(f.source.path, &e, r),
        }
    }
    Ok(done)
}

impl Imported {
    fn fail(&mut self, path: PathBuf, e: &anyhow::Error, r: &dyn Report) {
        let why = format!("{e:#}");
        r.line(format!("{}: not imported: {why}", path.display()));
        self.failed.push((path, why));
    }
}

/// The roll pictures are brought into.
struct Roll {
    dir: PathBuf,
    settings: SettingsFile,
    /// It has no scan yet: its settings are those of what comes.
    fresh: bool,
    /// Its scans are gray, or color; none yet.
    gray: Option<bool>,
    /// The number of its last scan.
    last: u32,
    /// The checksums of the pictures imported before.
    originals: BTreeSet<u32>,
    /// It has scans that were not imported.
    scanned: bool,
}

impl Roll {
    fn open(dir: &Path, a: &ImportArgs) -> Result<Roll> {
        let file = dir.join(FILE_NAME);
        let settings = if file.exists() { SettingsFile::load(&file)? } else { SettingsFile::default() };
        let scans = roll_scans(dir);
        let slide = settings.roll.get(FILM).and_then(toml::Value::as_str) == Some("slide");
        let known = !scans.is_empty() || settings.roll.contains_key(FILM);
        if known && slide != (a.film == FilmArg::Slide) {
            let (is, are) = if slide { ("slides", "negatives") } else { ("negatives", "positives") };
            bail!("{}: a roll of {is}; the film is the whole roll's, import {are} into another folder", dir.display());
        }
        let gray = match scans.first() {
            Some((_, p)) => Some(tiff::samples(p).with_context(|| format!("read {}", p.display()))? == 1),
            None => None,
        };
        let originals: BTreeSet<u32> = scans.iter().filter_map(|(_, p)| crc_of(&tiff::read_meta(p).ok()?.original?)).collect();
        Ok(Roll { dir: dir.to_path_buf(), settings, fresh: scans.is_empty(), gray, last: scans.last().map_or(0, |s| s.0), scanned: originals.len() < scans.len(), originals })
    }

    /// Say what of the pictures `found` will not go as well as plenka's own scans.
    fn warn(&self, found: &[Found], a: &ImportArgs, r: &dyn Report) {
        if a.film == FilmArg::Slide {
            return;
        }
        if found.iter().any(|f| f.source.head.bits == 8) {
            r.line("note: negatives of 8 bits: inverting them stretches few values, strong settings will show steps in the smooth parts".into());
        }
        if self.scanned {
            r.line("note: the roll is analysed as a whole, and has scans made otherwise: if the colors do not agree, import these into a folder of their own".into());
        }
    }

    /// Write the settings frame `n` needs, a positive to be shown as it is: the
    /// roll's in a roll that begins, where it has none; else the frame's own, the
    /// others keeping theirs.
    fn settle(&mut self, n: u32, a: &ImportArgs) -> Result<()> {
        let mut to = self.settings.clone();
        let slide = a.film == FilmArg::Slide;
        if slide {
            to.roll.entry(FILM).or_insert_with(|| toml::Value::String("slide".into()));
        } else if let Some(f) = a.frame_size.filter(|_| self.fresh) {
            to.roll.entry(FRAME_SIZE).or_insert_with(|| toml::Value::String(f.name()));
        }
        for (key, neutral) in if slide { NEUTRAL } else if a.no_crop { CUT } else { &[] } {
            match to.roll.get(*key) {
                Some(v) if neutral.is(v) => {}
                None if self.fresh => {
                    to.roll.insert((*key).into(), neutral.value());
                }
                _ => {
                    to.frames.entry(n).or_default().insert((*key).into(), neutral.value());
                }
            }
        }
        if (&to.roll, &to.frames) == (&self.settings.roll, &self.settings.frames) {
            return Ok(());
        }
        let path = self.dir.join(FILE_NAME);
        to.check(&path.display().to_string())?;
        crate::history::snapshot(&self.dir, false, "import")?;
        to.save(&path)?;
        self.settings = to;
        Ok(())
    }
}

/// The files to import: those given, those of the folders given, in the order of
/// their names, the numbers in them counted.
pub fn pictures(inputs: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut all = Vec::new();
    for p in inputs {
        if !p.is_dir() {
            all.push(p.clone());
            continue;
        }
        let hidden = |p: &PathBuf| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
        let list = std::fs::read_dir(p).with_context(|| format!("read {}", p.display()))?;
        let before = all.len();
        all.extend(list.flatten().map(|e| e.path()).filter(|p| p.is_file() && is_picture(p) && !hidden(p) && is_scan(p)));
        ensure!(all.len() > before, "{}: no JPEG nor TIFF there", p.display());
    }
    all.sort_by_cached_key(|p| (natural(&p.file_name().unwrap_or_default().to_string_lossy()), p.clone()));
    all.dedup();
    Ok(all)
}

/// Whether a file of this name is a JPEG or a TIFF.
pub fn is_picture(p: &Path) -> bool {
    p.extension().is_some_and(|e| ["jpg", "jpeg", "tif", "tiff"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// A name's parts, for its place: 2 comes before 10.
fn natural(name: &str) -> Vec<(u8, usize, String)> {
    let mut parts: Vec<(u8, usize, String)> = Vec::new();
    for c in name.to_lowercase().chars() {
        let digit = u8::from(!c.is_ascii_digit());
        match parts.last_mut() {
            Some(p) if p.0 == digit => p.2.push(c),
            _ => parts.push((digit, 0, c.into())),
        }
    }
    // A number by its length without zeros in front, then its digits.
    for p in parts.iter_mut().filter(|p| p.0 == 0) {
        p.2 = p.2.trim_start_matches('0').to_string();
        p.1 = p.2.len();
    }
    parts
}

/// A file that can be imported: what it says, not decoded yet.
#[derive(Clone)]
pub struct Source {
    path: PathBuf,
    /// The checksum of the file.
    crc: u32,
    head: Head,
}

/// A picture to import, as asked.
pub struct Found {
    source: Source,
    /// As it will be, turned upright.
    pub size: (u32, u32),
    pub dpi: u32,
    pub reading: Reading,
    /// Its fourth channel will be the scan's infrared pass.
    pub infrared: bool,
    film: FilmArg,
}

/// How a picture's values are read.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    Srgb,
    Linear,
    /// By its own profile, into sRGB: its name.
    Profile(String),
    /// By the tone curve of its profile alone (a negative's): its name.
    Curve(String),
}

impl std::fmt::Display for Reading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reading::Srgb => f.write_str("sRGB"),
            Reading::Linear => f.write_str("linear"),
            Reading::Profile(name) => write!(f, "{name}: colors past sRGB's are lost"),
            Reading::Curve(name) => write!(f, "tones of {name}"),
        }
    }
}

impl Source {
    pub fn open(path: &Path) -> Result<Source> {
        let bytes = read(path)?;
        Ok(Source { path: path.to_path_buf(), crc: crc32fast::hash(&bytes), head: Head::of(&bytes)? })
    }

    /// The size it will have, turned upright.
    pub fn size(&self) -> (u32, u32) {
        let (w, h) = self.head.size;
        if self.head.orientation >= 5 { (h, w) } else { (w, h) }
    }

    /// Whether nothing says how its values are read: `--profile` will.
    pub fn unread(&self) -> bool {
        self.head.icc.is_none() && self.head.bits == 16
    }

    /// Whether it is a raw scan, linear: such a file with infrared is.
    pub fn raw(&self) -> bool {
        self.unread() && self.head.fourth == Some(tiff::Fourth::Infrared)
    }

    /// The picture to import into `dir` as `a` says, or why it cannot be.
    pub fn asked(self, dir: &Path, a: &ImportArgs) -> Result<Found> {
        // One of the roll's scans is there already, as a frame.
        let folder = |p: &Path| p.canonicalize().ok();
        if read_as_scan(&self.path) && self.path.parent().and_then(|p| folder(if p.as_os_str().is_empty() { Path::new(".") } else { p })).is_some_and(|p| Some(p) == folder(dir)) {
            bail!("its name makes it a scan of this roll already; put the originals in a folder of their own");
        }
        let (size, dpi) = (self.size(), self.dpi(a.frame_size, a.resolution)?);
        let reading = self.head.reading(a.profile.or(a.unsaid.filter(|_| self.unread())), a.film)?;
        // Silver stops infrared as dust does: of no use on black and white film.
        let infrared = self.head.fourth == Some(tiff::Fourth::Infrared) && !a.no_ir && a.film != FilmArg::Bw;
        Ok(Found { source: self, size, dpi, reading, infrared, film: a.film })
    }

    /// The resolution on the film: as given, or worked out from its format, unless
    /// what the file says agrees with it (a raw scan, wider than the picture).
    pub fn dpi(&self, format: Option<FrameSize>, given: Option<u32>) -> Result<u32> {
        let (w, h) = self.size();
        let long = f64::from(w.max(h));
        let said = Some(f64::from(self.head.dpi)).filter(|&d| d >= SAID_DPI.into() && LONG_MM.contains(&(long / d * 25.4)));
        let dpi = match (format, given) {
            (Some(f), _) => {
                let by = long * 25.4 / f.along_mm.max(f.across_mm);
                said.filter(|d| (by / d - 1.0).abs() < AGREES).unwrap_or(by)
            }
            (None, Some(dpi)) => dpi.into(),
            (None, None) => said.with_context(|| {
                let says = if self.head.dpi == 0 { "it does not say its resolution".to_string() } else { format!("it says {} dpi, which is not the film's", self.head.dpi) };
                format!("{says}: give the film's format, --frame-size 135, or --resolution")
            })?,
        }
        .round();
        ensure!((MIN_DPI.into()..=MAX_DPI.into()).contains(&dpi), "{dpi} dpi on the film: is the format right?");
        Ok(dpi as u32)
    }

    /// The picture reduced to `edge` pixels at most, 8 bits of sRGB, to be
    /// shown; and the film it seems to be, a color negative by its orange mask. A black
    /// and white negative does not show.
    pub fn preview(&self, edge: u32) -> Result<(Image, FilmArg)> {
        let p = decode(&read(&self.path)?)?;
        let small = channels(upright(reduced(&p.image, edge), p.orientation), false, false)?;
        // Values nothing says how to read are most often a raw scan's, linear.
        let reading = if self.unread() { Reading::Linear } else { Reading::Srgb };
        let light = linear(&small, &reading, None)?;
        let v: Vec<f32> = light.data.as_chunks::<2>().0.iter().map(|b| f32::from(u16::from_le_bytes(*b)) / 65535.0).collect();
        // Nor is it seen in a raw scan exposed channel by channel, told by its infrared.
        let film = if self.raw() || orange(&v) { FilmArg::Color } else { FilmArg::Slide };
        let data = v.iter().map(|&v| (Space::Srgb.encode(v) * 255.0).round() as u8).collect();
        Ok((Image { color: ColorFormat::Rgb24, data, ..light }, film))
    }
}

/// How far the resolution a file says may be from the one its format gives.
const AGREES: f64 = 0.25;

/// Whether linear RGB values are a color negative's: its mask leaves the clear
/// parts orange, and red over green over blue nearly everywhere.
fn orange(v: &[f32]) -> bool {
    let px = v.as_chunks::<3>().0;
    if px.is_empty() {
        return false;
    }
    let clear = |c: usize| {
        let mut all: Vec<f32> = px.iter().map(|p| p[c]).collect();
        let k = all.len() * 95 / 100;
        *all.select_nth_unstable_by(k, f32::total_cmp).1
    };
    let ordered = px.iter().filter(|p| p[0] >= p[1] && p[1] >= p[2]).count();
    ordered * 100 >= px.len() * 85 && clear(0) > 1.3 * clear(1) && clear(0) > 2.0 * clear(2)
}

/// `img` with a long side of `edge` pixels at most, one of its pixels for each.
fn reduced(img: &Image, edge: u32) -> Image {
    let (w, h, px) = (img.width as usize, img.height as usize, img.color.bytes_per_pixel() as usize);
    let step = w.max(h).div_ceil(edge.max(1) as usize).max(1);
    let (nw, nh) = (w / step, h / step);
    if step == 1 || nw == 0 || nh == 0 {
        return img.clone();
    }
    let at = |k: usize| k * step + step / 2;
    let data = (0..nh).flat_map(|y| (0..nw).flat_map(move |x| (at(y) * w + at(x)) * px..(at(y) * w + at(x)) * px + px)).map(|i| img.data[i]).collect();
    Image { width: nw as u32, height: nh as u32, data, ..img.clone() }
}

impl Found {
    /// What its scan takes on the disk at most, bytes.
    fn bytes(&self, gray: bool) -> u64 {
        u64::from(self.size.0) * u64::from(self.size.1) * (if gray { 2 } else { 6 } + if self.infrared { 2 } else { 0 })
    }

    /// The scan it becomes, in a roll of `gray` scans or of color ones, and its
    /// infrared.
    fn scan(&self, gray: bool) -> Result<(Image, Option<Image>, ScanMeta)> {
        let s = &self.source;
        let bytes = read(&s.path)?;
        ensure!(crc32fast::hash(&bytes) == s.crc, "the file changed meanwhile");
        let p = decode(&bytes)?;
        drop(bytes);
        // Its own channels first: a profile is made for them.
        let img = linear(&upright(p.image, p.orientation), &self.reading, p.icc.as_deref())?;
        let mut img = channels(img, gray, self.film == FilmArg::Bw)?;
        img.resolution = self.dpi;
        let ir = match p.infrared.filter(|_| self.infrared) {
            // No profile is infrared's.
            Some(ir) => Some(Image { resolution: self.dpi, ..linear(&upright(ir, p.orientation), if self.reading == Reading::Srgb { &Reading::Srgb } else { &Reading::Linear }, None)? }),
            None => None,
        };
        // A name is the user's: nothing in it reaches a terminal as it is.
        let name = s.path.file_name().unwrap_or_default().to_string_lossy();
        let original = format!("{} (crc32 {:08x})", name.replace(|c: char| c.is_control(), "_"), s.crc);
        Ok((img, ir, ScanMeta { original: Some(original), ..Default::default() }))
    }
}

/// The checksum [`Found::scan`] wrote after a file's name.
fn crc_of(original: &str) -> Option<u32> {
    u32::from_str_radix(original.rsplit_once(" (crc32 ")?.1.strip_suffix(')')?, 16).ok()
}

/// What a file says before it is decoded.
#[derive(Clone)]
struct Head {
    size: (u32, u32),
    gray: bool,
    jpeg: bool,
    bits: u32,
    /// 0: it does not say.
    dpi: u32,
    orientation: u32,
    icc: Option<Vec<u8>>,
    fourth: Option<tiff::Fourth>,
}

/// The bytes of a file: one of a disk, that the memory holds.
fn read(path: &Path) -> Result<Vec<u8>> {
    let m = std::fs::metadata(path)?;
    ensure!(m.is_file(), "not a file");
    ensure!(crate::perf::available_mb().is_none_or(|mb| m.len() < mb << 20), "not enough memory for a file of this size");
    Ok(std::fs::read(path)?)
}

fn is_jpeg(d: &[u8]) -> bool {
    d.starts_with(&[0xff, 0xd8, 0xff])
}

impl Head {
    fn of(d: &[u8]) -> Result<Head> {
        if is_jpeg(d) {
            let mut j = jpeg(d);
            j.decode_headers().map_err(|e| anyhow::anyhow!("not a JPEG that can be read: {e:?}"))?;
            let info = j.info().context("a JPEG without a picture")?;
            let gray = match info.components {
                1 => true,
                3 => false,
                4 => bail!("a CMYK JPEG, for a press: save it as RGB first"),
                n => bail!("a JPEG of {n} channels"),
            };
            whole(d)?;
            let exif = j.exif().map(|e| Exif::read(e)).unwrap_or_default();
            let dpi = exif.dpi.unwrap_or_else(|| match info.pixel_density {
                // Per inch, per centimetre.
                1 => info.x_density.into(),
                2 => (f64::from(info.x_density) * 2.54).round() as u32,
                _ => 0,
            });
            return Ok(Head { size: (info.width.into(), info.height.into()), gray, jpeg: true, bits: 8, dpi, orientation: exif.orientation.unwrap_or(1), icc: j.icc_profile(), fourth: None });
        }
        if d.starts_with(b"MM\0") {
            bail!("a big-endian TIFF: save it again as an ordinary (Intel) one");
        }
        if !d.starts_with(b"II") {
            bail!("neither a JPEG nor a TIFF");
        }
        let h = tiff::picture_head(d)?;
        let gray = match h.samples {
            1 => true,
            3 | 4 => false,
            n => bail!("a TIFF of {n} channels"),
        };
        ensure!(matches!(h.bits, 8 | 16), "a TIFF of {} bits: 8 or 16 are read", h.bits);
        Ok(Head { size: (h.width, h.height), gray, jpeg: false, bits: h.bits, dpi: h.dpi, orientation: if (1..=8).contains(&h.orientation) { h.orientation } else { 1 }, icc: h.icc, fourth: h.fourth })
    }

    fn reading(&self, asked: Option<ProfileArg>, film: FilmArg) -> Result<Reading> {
        match (asked, &self.icc) {
            (Some(ProfileArg::Srgb), _) => Ok(Reading::Srgb),
            (Some(ProfileArg::Linear), _) => Ok(Reading::Linear),
            (None, Some(icc)) => {
                let t = Transform::new(icc, self.gray)?;
                if t.is_srgb()? {
                    return Ok(Reading::Srgb);
                }
                if film == FilmArg::Slide {
                    return Ok(Reading::Profile(t.name));
                }
                curves(icc)?;
                Ok(Reading::Curve(t.name))
            }
            (None, None) if self.jpeg || self.bits == 8 => Ok(Reading::Srgb),
            (None, None) => bail!("16 bits without a color profile: say whether its values are --profile linear (a raw scan) or --profile srgb (a finished picture)"),
        }
    }
}

/// What an EXIF block says that matters here: a small TIFF, in either order of
/// bytes.
#[derive(Debug, Default, PartialEq)]
struct Exif {
    orientation: Option<u32>,
    dpi: Option<u32>,
}

impl Exif {
    fn read(d: &[u8]) -> Exif {
        let d = d.strip_prefix(b"Exif\0\0").unwrap_or(d);
        let big = d.starts_with(b"MM");
        let num = |at: usize, n: usize| -> Option<u32> {
            let b = d.get(at..at.checked_add(n)?)?;
            let add = |v: u32, &x: &u8| v << 8 | u32::from(x);
            Some(if big { b.iter().fold(0, add) } else { b.iter().rev().fold(0, add) })
        };
        let mut exif = Exif::default();
        if num(2, 2) != Some(42) {
            return exif;
        }
        let Some(ifd) = num(4, 4).map(|v| v as usize) else { return exif };
        let (mut density, mut unit) = (None, 2);
        for i in 0..num(ifd, 2).unwrap_or(0) as usize {
            let at = ifd + 2 + 12 * i;
            let short = || num(at + 8, 2);
            match num(at, 2) {
                Some(274) => exif.orientation = short().filter(|o| (1..=8).contains(o)),
                Some(282) => {
                    density = num(at + 8, 4).map(|v| v as usize).and_then(|p| Some((num(p, 4)?, num(p.checked_add(4)?, 4)?))).filter(|d| d.1 > 0).map(|(a, b)| f64::from(a) / f64::from(b));
                }
                Some(296) => unit = short().unwrap_or(2),
                None => break,
                _ => {}
            }
        }
        exif.dpi = density.map(|v| if unit == 3 { v * 2.54 } else { v }).map(|v| v.round()).filter(|&v| v >= 1.0 && v <= MAX_DPI.into()).map(|v| v as u32);
        exif
    }
}

/// A JPEG's decoder: color given as RGB, gray as gray.
fn jpeg(d: &[u8]) -> zune_jpeg::JpegDecoder<zune_jpeg::zune_core::bytestream::ZCursor<&[u8]>> {
    use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
    let options = DecoderOptions::default().set_max_width(u16::MAX.into()).set_max_height(u16::MAX.into());
    let mut j = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(d), options);
    if j.decode_headers().is_ok() && j.info().is_some_and(|i| i.components == 1) {
        return zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(d), options.jpeg_set_out_colorspace(ColorSpace::Luma));
    }
    zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(d), options)
}

/// Refuse a JPEG cut short, which the decoder ends in gray: its end comes after
/// its last scan (that of a small copy in its EXIF is before).
fn whole(d: &[u8]) -> Result<()> {
    let last = |mark: u8| d.windows(2).rposition(|w| w == [0xff, mark]);
    ensure!(last(0xd9) > last(0xda), "a JPEG cut short");
    Ok(())
}

/// How many bytes of pixels one of a JPEG may give, even a blank one.
const MOST_EXPANDED: usize = 4096;

/// The pixels of a file, not turned yet.
fn decode(d: &[u8]) -> Result<tiff::Picture> {
    if !is_jpeg(d) {
        return Ok(tiff::parse_picture(d)?);
    }
    let head = Head::of(d)?;
    let (color, n) = if head.gray { (ColorFormat::Gray8, 1) } else { (ColorFormat::Rgb24, 3) };
    let size = head.size.0 as usize * head.size.1 as usize * n;
    // Checked against the file before allocating: a header alone asks for nothing.
    ensure!(size / MOST_EXPANDED <= d.len(), "damaged JPEG: larger than the file can hold");
    // It, and the 16 bits made of it.
    if crate::perf::available_mb().is_some_and(|mb| (size as u64).saturating_mul(4) > mb << 20) {
        bail!("not enough memory for the picture ({} x {} pixels)", head.size.0, head.size.1);
    }
    let data = jpeg(d).decode().map_err(|e| anyhow::anyhow!("damaged JPEG: {e:?}"))?;
    ensure!(data.len() == size, "damaged JPEG: {} bytes of pixels for {size}", data.len());
    Ok(tiff::Picture { image: Image { width: head.size.0, height: head.size.1, color, resolution: 0, data }, orientation: head.orientation, icc: head.icc, infrared: None })
}

/// `img` turned and mirrored as `orientation` (EXIF's, 1 to 8) asks.
fn upright(img: Image, orientation: u32) -> Image {
    if !(2..=8).contains(&orientation) {
        return img;
    }
    let (w, h, px) = (img.width as usize, img.height as usize, img.color.bytes_per_pixel() as usize);
    let (nw, nh) = if orientation >= 5 { (h, w) } else { (w, h) };
    // The pixel shown at (x, y).
    let from = |x: usize, y: usize| match orientation {
        2 => (w - 1 - x, y),
        3 => (w - 1 - x, h - 1 - y),
        4 => (x, h - 1 - y),
        5 => (y, x),
        6 => (y, h - 1 - x),
        7 => (w - 1 - y, h - 1 - x),
        _ => (w - 1 - y, x),
    };
    let mut data = vec![0; img.data.len()];
    data.par_chunks_mut((nw * px).max(1)).enumerate().for_each(|(y, row)| {
        for (x, out) in row.chunks_exact_mut(px).enumerate() {
            let (sx, sy) = from(x, y);
            out.copy_from_slice(&img.data[(sy * w + sx) * px..][..px]);
        }
    });
    Image { width: nw as u32, height: nh as u32, data, ..img }
}

/// `img` in one channel (`gray`) or three. A color picture is only made gray
/// when it is, within what a JPEG adds: gray saved as RGB; or when `tinted`,
/// black and white film whose base has a color. Green, the sharpest, is kept.
fn channels(img: Image, gray: bool, tinted: bool) -> Result<Image> {
    let (n, bytes) = (img.color.samples_per_pixel() as usize, img.color.bits_per_sample() as usize / 8);
    if (n == 1) == gray {
        return Ok(img);
    }
    let deep = bytes == 2;
    if !gray {
        let data = img.data.par_chunks_exact(bytes).flat_map_iter(|v| v.repeat(3)).collect();
        return Ok(Image { color: if deep { ColorFormat::Rgb48 } else { ColorFormat::Rgb24 }, data, ..img });
    }
    let value = |b: &[u8]| {
        let v = if deep { f32::from(u16::from_le_bytes([b[0], b[1]])) / 65535.0 } else { f32::from(b[0]) / 255.0 };
        (Space::Srgb.encode(v) * 255.0) as i32
    };
    let neutral = tinted || img.data.par_chunks_exact(3 * bytes).all(|p| {
        let v = [value(p), value(&p[bytes..]), value(&p[2 * bytes..])];
        v.iter().all(|x| x.abs_diff(v[1]) <= NEAR_GRAY)
    });
    ensure!(neutral, "a color picture, and the roll's scans are gray: import it into another folder");
    let data = img.data.par_chunks_exact(3 * bytes).flat_map_iter(|p| p[bytes..2 * bytes].iter().copied()).collect();
    Ok(Image { color: if deep { ColorFormat::Gray16 } else { ColorFormat::Gray8 }, data, ..img })
}

/// How far apart the channels of a gray picture are at most, of a JPEG's 255.
const NEAR_GRAY: u32 = 4;

/// `img` in 16 bits, linear, its colors sRGB's.
fn linear(img: &Image, reading: &Reading, icc: Option<&[u8]>) -> Result<Image> {
    let gray = img.color.samples_per_pixel() == 1;
    let deep = img.color.bits_per_sample() == 16;
    let out = |v: f32| (v.clamp(0.0, 1.0) * 65535.0).round() as u16;
    let srgb = |v: f32| out(Space::Srgb.decode(v));
    let mut data = vec![0u8; img.data.len() * if deep { 1 } else { 2 }];
    if let (Reading::Profile(_), Some(icc)) = (reading, icc) {
        let t = Transform::new(icc, gray)?;
        let n = if gray { 1 } else { 3 };
        // 4096 pixels at a time.
        let (from, to) = (4096 * n * if deep { 2 } else { 1 }, 4096 * n * 2);
        data.par_chunks_mut(to).zip(img.data.par_chunks(from)).try_for_each(|(to, from)| -> Result<()> {
            let v: Vec<f32> = if deep { from.as_chunks::<2>().0.iter().map(|b| f32::from(u16::from_le_bytes(*b)) / 65535.0).collect() } else { from.iter().map(|&b| f32::from(b) / 255.0).collect() };
            for (o, v) in to.as_chunks_mut::<2>().0.iter_mut().zip(t.to_srgb(&v)?) {
                *o = srgb(v).to_le_bytes();
            }
            Ok(())
        })?;
    } else {
        // A table for each channel, or the same for all.
        let top = if deep { 65535u32 } else { 255 };
        let table = |curve: &(dyn Fn(f32) -> f32 + Sync)| -> Vec<[u8; 2]> { (0..=top).into_par_iter().map(|v| out(curve(v as f32 / top as f32)).to_le_bytes()).collect() };
        let tables = match (reading, icc) {
            (Reading::Linear, _) => vec![table(&|v| v)],
            (Reading::Curve(_), Some(icc)) => curves(icc)?.iter().map(|c| table(&|v| c.evaluate_value(v))).collect(),
            _ => vec![table(&|v| Space::Srgb.decode(v))],
        };
        let of = |i: usize| &tables[i % tables.len()];
        let to = data.as_chunks_mut::<2>().0;
        if deep {
            to.par_iter_mut().zip(img.data.as_chunks::<2>().0).enumerate().for_each(|(i, (o, b))| *o = of(i)[usize::from(u16::from_le_bytes(*b))]);
        } else {
            to.par_iter_mut().zip(&img.data).enumerate().for_each(|(i, (o, &b))| *o = of(i)[usize::from(b)]);
        }
    }
    let color = if gray { ColorFormat::Gray16 } else { ColorFormat::Rgb48 };
    Ok(Image { width: img.width, height: img.height, color, resolution: img.resolution, data })
}

/// The tone curves of a profile, one or three: what a negative is read by, its
/// channels left as they are. Colors mixed by a table have none.
fn curves(icc: &[u8]) -> Result<Vec<Box<dyn moxcms::ToneCurveEvaluator + Send + Sync>>> {
    let p = moxcms::ColorProfile::new_from_slice(icc).map_err(|e| anyhow::anyhow!("its color profile cannot be read ({e})"))?;
    let table = p.lut_a_to_b_perceptual.is_some() || p.lut_a_to_b_colorimetric.is_some() || p.lut_a_to_b_saturation.is_some();
    let all = if p.gray_trc.is_some() { vec![&p.gray_trc] } else { vec![&p.red_trc, &p.green_trc, &p.blue_trc] };
    let all = all.into_iter().map(|c| c.as_ref()?.make_linear_evaluator().ok()).collect::<Option<Vec<_>>>();
    all.filter(|_| !table).context("its color profile mixes the channels, which a negative needs apart: scan it without one, or give --profile srgb or linear")
}

/// From the colors of a profile to sRGB, encoded: linear values would lose the
/// shadows in the transform's 14 bits.
struct Transform {
    /// The profile's name, for the report.
    name: String,
    channels: usize,
    by: std::sync::Arc<moxcms::TransformF32Executor>,
}

impl Transform {
    fn new(icc: &[u8], gray: bool) -> Result<Transform> {
        use moxcms::{ColorProfile, DataColorSpace, Layout, ProfileText, TransformOptions};
        let hint = "give --profile srgb or linear";
        let from = ColorProfile::new_from_slice(icc).map_err(|e| anyhow::anyhow!("its color profile cannot be read ({e}): {hint}"))?;
        let (space, layout) = if gray { (DataColorSpace::Gray, Layout::Gray) } else { (DataColorSpace::Rgb, Layout::Rgb) };
        ensure!(from.color_space == space, "its color profile is not for {} values: {hint}", if gray { "gray" } else { "RGB" });
        let mut to = ColorProfile::new_srgb();
        if gray {
            let curve = to.green_trc.take();
            to = ColorProfile::new_gray_with_gamma(1.0);
            to.gray_trc = curve;
        }
        let by = from.create_transform_f32(layout, &to, layout, TransformOptions::default()).map_err(|e| anyhow::anyhow!("its color profile cannot be used ({e}): {hint}"))?;
        let name = match &from.description {
            Some(ProfileText::PlainString(s)) => s.clone(),
            Some(ProfileText::Localizable(all)) => all.first().map(|s| s.value.clone()).unwrap_or_default(),
            Some(ProfileText::Description(d)) => d.ascii_string.clone(),
            None => String::new(),
        };
        let name = name.trim_matches(['\0', ' ']).chars().take(60).collect::<String>();
        Ok(Transform { name: if name.is_empty() { "its own profile".into() } else { name }, channels: if gray { 1 } else { 3 }, by })
    }

    fn to_srgb(&self, v: &[f32]) -> Result<Vec<f32>> {
        let mut out = vec![0.0; v.len()];
        self.by.transform(v, &mut out).map_err(|e| anyhow::anyhow!("its color profile cannot be used: {e}"))?;
        Ok(out)
    }

    /// Whether the profile is sRGB's, whatever its name: it changes no color by
    /// as much as one of 255. The values are then read exactly.
    fn is_srgb(&self) -> Result<bool> {
        let steps = 0..=8u8;
        let at = |i: u8| f32::from(i) / 8.0;
        let probe: Vec<f32> = if self.channels == 1 {
            steps.map(at).collect()
        } else {
            steps.clone().flat_map(|r| (0..=8).flat_map(move |g| (0..=8).flat_map(move |b| [at(r), at(g), at(b)]))).collect()
        };
        Ok(self.to_srgb(&probe)?.iter().zip(&probe).all(|(a, b)| (a - b).abs() < 1.0 / 255.0))
    }
}

#[cfg(test)]
mod tests;
