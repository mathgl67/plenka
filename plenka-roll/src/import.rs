// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Pictures other programs made (a lab's JPEGs, another scanner's TIFFs), or a
//! camera's raw files of the film, brought into a roll. Each becomes a scan of plenka's: `NN.tiff`, 16 bits,
//! linear, turned upright, at the resolution it has on the film. From there on
//! the roll is as any other. The originals are only read.
//!
//! Positives are shown as they are, by settings that change nothing
//! ([`NEUTRAL`]), until someone moves them. Negatives are inverted as plenka's own
//! scans are: only the tone curve of their profile is taken off, the channels
//! staying what the scanner saw.

mod color;
mod picture;
mod raw;
mod stand;
mod watch;

pub use color::Reading;
pub(crate) use picture::small_jpeg;
pub(crate) use raw::levels;
pub use watch::{pictures_in, watch, Watched};
use color::linear;
use picture::{channels, decode, one_hue, orange, read, reduced, Head};

use crate::files::{folder_prefix, inside, ir_path, is_scan, raw_path, read_as_scan, roll_file, roll_scans, LAST_NUMBER};
use crate::imageops::upright;
use crate::perf;
use crate::progress::{Event, Report};
use crate::settings::{Compression, FilmArg};
use crate::settings_file::{SettingsFile, FILE_NAME, FILM, FRAME_SIZE};
use crate::tiff::{self, Exposure, ScanMeta};
use anyhow::{bail, ensure, Context, Result};
use plenka_drivers::esci::job::{ColorFormat, Image};
use plenka_filmscan::color::Space;
use plenka_filmscan::frames::{Film, FrameSize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// `plenka import`.
#[derive(clap::Args, Debug, Clone)]
pub struct ImportArgs {
    /// The pictures, JPEG, TIFF or camera raw (NEF, CR3, ARW, DNG…), or folders of them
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
    /// Keep camera raw files in the roll too, as DNG (NN-raw.dng)
    ///
    /// Keep camera raw files in the roll too, beside their scans, as DNG
    /// (NN-raw.dng): the sensor's values, unchanged, to make the scans again from
    #[arg(long)]
    pub keep_raw: bool,
    /// Import again the pictures the roll has already
    #[arg(long)]
    pub again: bool,
    /// Go on with the pictures that arrive in the folder, until Ctrl+C
    ///
    /// Import the pictures of the folder, then each one that arrives there, until
    /// stopped by Ctrl+C: a camera's, tethered by its maker's program or gphoto2
    #[arg(long, conflicts_with = "dry_run")]
    pub watch: bool,
    /// Say what would be imported, and write nothing
    #[arg(long)]
    pub dry_run: bool,
    /// Others will come after it, at exposures not known yet.
    #[arg(skip)]
    pub one_by_one: bool,
    /// The settings its frames need ([`settle`]) are written by the caller, who has the
    /// roll open.
    #[arg(skip)]
    pub settled: bool,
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
    /// The scans, of those written, whose film saturates the camera.
    pub saturated: Vec<u32>,
    /// Stopped before the last one.
    pub stopped: bool,
}

/// `plenka import`: [`import`], an error when a picture could not be.
pub fn run(a: &ImportArgs, r: &dyn Report) -> Result<()> {
    if a.watch {
        return watch(a, true, r, &mut |w| {
            if let Watched::Done(p, Err(e)) = w {
                r.line(format!("{}: not imported: {e:#}", p.display()));
            }
        });
    }
    let done = import(a, r)?;
    let (n, failed) = (done.scans.len(), done.failed.len());
    if !a.dry_run {
        r.line(format!("{n} picture{} imported into {}", if n == 1 { "" } else { "s" }, a.output.display()));
    }
    if done.stopped {
        return Err(crate::progress::Cancelled.into());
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
        roll.alike(&mut found, a, r)?;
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
        match roll.add(&f, a, gray, &scan_of) {
            Ok((n, path, lost)) => {
                r.line(format!("{} -> {} ({} x {} px, {} dpi, {}{})", f.source.path.display(), path.file_name().unwrap_or_default().to_string_lossy(), f.size.0, f.size.1, f.dpi, f.reading, if f.infrared { ", infrared" } else { "" }));
                // Lost for good: said of each picture.
                if lost.burnt >= BURNT {
                    done.saturated.push(n);
                    r.line(format!("warning: {}: {:.1}% of it is film that saturates the camera: its clearest parts are lost; expose less", f.source.path.display(), lost.burnt * 100.0));
                }
                if lost.clipped >= BURNT {
                    r.line(format!("warning: {}: exposed less than the roll's others, and brought to them {:.1}% of it goes past white: if it is film, import the whole roll again, at once, into another folder", f.source.path.display(), lost.clipped * 100.0));
                }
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
    /// Of its scans made from a camera's raw files: the exposure of the negatives, and the
    /// resolution.
    exposure: Option<Exposure>,
    dpi: Option<u32>,
}

/// What a picture lost of its clearest parts, of 1.
#[derive(Default)]
struct Lost {
    /// Where film saturates the camera.
    burnt: f64,
    /// Brought past white to the roll's exposure.
    clipped: f64,
}

impl Roll {
    fn open(dir: &Path, a: &ImportArgs) -> Result<Roll> {
        let file = dir.join(FILE_NAME);
        let settings = if file.exists() { SettingsFile::load(&file)? } else { SettingsFile::default() };
        let scans = roll_scans(dir);
        let slide = settings.roll.get(FILM).and_then(toml::Value::as_str) == Some("slide");
        let known = !scans.is_empty() || settings.roll.contains_key(FILM);
        if known && !a.settled && slide != (a.film == FilmArg::Slide) {
            let (is, are) = if slide { ("slides", "negatives") } else { ("negatives", "positives") };
            bail!("{}: a roll of {is}; the film is the whole roll's, import {are} into another folder", dir.display());
        }
        let gray = match scans.first() {
            Some((_, p)) => Some(tiff::samples(p).with_context(|| format!("read {}", p.display()))? == 1),
            None => None,
        };
        let metas: Vec<(&PathBuf, ScanMeta)> = scans.iter().filter_map(|(_, p)| Some((p, tiff::read_meta(p).ok()?))).collect();
        let originals: BTreeSet<u32> = metas.iter().filter_map(|(_, m)| crc_of(m.original.as_ref()?)).collect();
        let exposure = metas.iter().find_map(|(_, m)| m.exposure);
        let dpi = metas.iter().find(|(_, m)| m.original.as_deref().is_some_and(of_camera)).and_then(|(p, _)| tiff::dpi(p).ok()).filter(|d| (MIN_DPI..=MAX_DPI).contains(d));
        Ok(Roll { dir: dir.to_path_buf(), settings, fresh: scans.is_empty(), gray, last: scans.last().map_or(0, |s| s.0), scanned: originals.len() < scans.len(), originals, exposure, dpi })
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

    /// Give the pictures of a camera, taken one after the other from the same place, one
    /// resolution, and the negatives one exposure ([`stand`]): the roll's, or theirs in
    /// one that begins. (A slide is shown as it was taken.)
    fn alike(&mut self, found: &mut [Found], a: &ImportArgs, r: &dyn Report) -> Result<()> {
        let film = if a.film == FilmArg::Slide { Film::Positive } else { Film::Negative };
        if let Some(format) = a.frame_size {
            let of: Vec<&Found> = found.iter().filter(|f| f.source.camera()).collect();
            let mut sizes: Vec<u32> = of.iter().map(|f| f.dpi).collect();
            sizes.sort_unstable();
            let dpi = match self.dpi {
                Some(d) => Some(d),
                None if of.is_empty() => None,
                None => {
                    let _t = perf::stage("import-resolution", 0);
                    let by_edges = stand::measured(&of, format, film, &|| r.cancelled())?;
                    if let Some(d) = by_edges {
                        r.line(format!("{d:.0} dpi, measured on the edges of the pictures"));
                    }
                    Some(by_edges.map_or(sizes[sizes.len() / 2], |d| d.round() as u32))
                }
            };
            // Another distance shows: a detail, or several pictures joined.
            for f in found.iter_mut().filter(|f| f.source.camera()) {
                f.dpi = dpi.filter(|&d| (f64::from(f.dpi) / f64::from(d) - 1.0).abs() < ONE_PLACE).unwrap_or(f.dpi);
            }
        }
        if a.film == FilmArg::Slide {
            return Ok(());
        }
        let exposures = || found.iter().filter_map(|f| f.source.exposure());
        let first = || stand::shortest(exposures()).map(|e| if a.one_by_one { stand::with_room(e) } else { e });
        let Some(at) = self.exposure.or_else(first) else { return Ok(()) };
        if !a.one_by_one && exposures().any(|e| e.gain(&at) != 1.0) {
            r.line(format!("exposures that differ, brought to {at}"));
        }
        for f in found.iter().filter(|f| f.source.camera() && f.source.exposure().is_none()) {
            r.line(format!("note: {}: it does not say how it was exposed: taken to be as the others", f.source.path.display()));
        }
        found.iter_mut().filter(|f| f.source.camera()).for_each(|f| f.at = Some(at));
        self.exposure = Some(at);
        Ok(())
    }

    /// Write the settings frame `n` needs, a positive to be shown as it is: the
    /// roll's in a roll that begins, where it has none; else the frame's own, the
    /// others keeping theirs.
    fn settle(&mut self, n: u32, a: &ImportArgs) -> Result<()> {
        if a.settled {
            return Ok(());
        }
        let mut to = self.settings.clone();
        settle(&mut to, n, self.fresh, a);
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

    /// Write the picture `f` as the roll's next scan, `scan_of` its number.
    fn add(&mut self, f: &Found, a: &ImportArgs, gray: bool, scan_of: &dyn Fn(u32) -> PathBuf) -> Result<(u32, PathBuf, Lost)> {
        // Past what a scan taken away may have left, its infrared alone.
        let free = |&n: &u32| crate::scanning::earlier_file(&scan_of(n)).is_none();
        let n = (self.last + 1..=LAST_NUMBER).find(free).context("the roll has no number left for it")?;
        let (path, dir) = (scan_of(n), &a.output);
        if a.dry_run {
            return Ok((n, path, Lost::default()));
        }
        let irp = ir_path(&path);
        let job = perf::job("import", (n as usize).checked_sub(1));
        let (img, ir, meta, lost) = f.scan(gray)?;
        let px = img.width as usize * img.height as usize;
        job.pixels(px);
        std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        inside(dir, &path)?;
        inside(dir, &irp)?;
        let rawp = raw_path(&path);
        let kept = a.keep_raw && f.source.head.raw.is_some();
        inside(dir, &rawp)?;
        let keep = || {
            let name = f.source.path.file_name().unwrap_or_default().to_string_lossy();
            perf::timed("keep-raw", px, || raw::keep(&read(&f.source.path)?, &name, &rawp))
        };
        let write = |img: &Image, meta: &ScanMeta, path: &Path| perf::timed("write-scan", px, || crate::output::write_scan(img, meta, Compression::Lossless, path));
        // Before the scan: it is never seen without its settings and infrared.
        let before = self.settings.frames.clone();
        self.settle(n, a)?;
        let written = ir.as_ref().map_or(Ok(()), |ir| write(ir, &ScanMeta::default(), &irp)).and_then(|()| if kept { keep() } else { Ok(()) }).and_then(|()| write(&img, &meta, &path));
        if let Err(e) = written {
            // Alone, they would be taken for the next one's.
            if ir.is_some() {
                let _ = std::fs::remove_file(&irp);
            }
            if kept {
                let _ = std::fs::remove_file(&rawp);
            }
            let _ = self.take_back(before);
            return Err(e);
        }
        Ok((n, path, lost))
    }

    /// The frames' settings as they were `before` a scan that was not written.
    fn take_back(&mut self, before: BTreeMap<u32, toml::Table>) -> Result<()> {
        if self.settings.frames != before {
            self.settings.frames = before;
            self.settings.save(&self.dir.join(FILE_NAME))?;
        }
        Ok(())
    }
}

/// Put in `to` the settings frame `n` needs, imported as `a` says: the roll's in a
/// `fresh` one, without scans yet.
pub fn settle(to: &mut SettingsFile, n: u32, fresh: bool, a: &ImportArgs) {
    let slide = a.film == FilmArg::Slide;
    if slide {
        to.roll.entry(FILM).or_insert_with(|| toml::Value::String("slide".into()));
    } else if let Some(f) = a.frame_size.filter(|_| fresh) {
        to.roll.entry(FRAME_SIZE).or_insert_with(|| toml::Value::String(f.name()));
    }
    for (key, neutral) in if slide { NEUTRAL } else if a.no_crop { CUT } else { &[] } {
        match to.roll.get(*key) {
            Some(v) if neutral.is(v) => {}
            None if fresh => {
                to.roll.insert((*key).into(), neutral.value());
            }
            _ => {
                to.frames.entry(n).or_default().insert((*key).into(), neutral.value());
            }
        }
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
        all.extend(without_twins(list.flatten().map(|e| e.path()).filter(|p| p.is_file() && is_picture(p) && !hidden(p) && is_scan(p)).collect()));
        ensure!(all.len() > before, "{}: no JPEG, TIFF nor camera raw file there", p.display());
    }
    all.sort_by_cached_key(|p| (natural(&p.file_name().unwrap_or_default().to_string_lossy()), p.clone()));
    all.dedup();
    Ok(all)
}

/// The names of JPEGs and TIFFs, then of raw files.
pub fn extensions() -> impl Iterator<Item = &'static str> {
    ["jpg", "jpeg", "tif", "tiff"].into_iter().chain(raw::EXTENSIONS)
}

/// Whether a file of this name is a JPEG, a TIFF or a camera's raw file.
pub fn is_picture(p: &Path) -> bool {
    p.extension().is_some_and(|e| extensions().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Leave out of `list` the JPEGs a camera wrote beside its raw files, under their names.
fn without_twins(list: Vec<PathBuf>) -> impl Iterator<Item = PathBuf> {
    let raws: BTreeSet<PathBuf> = list.iter().filter(|p| raw::named(p)).map(|p| p.with_extension("")).collect();
    list.into_iter().filter(move |p| !twin_of_raw(p) || !raws.contains(&p.with_extension("")))
}

/// Whether `p` is what a camera may write beside a raw file.
fn twin_of_raw(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"))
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
    /// The exposure it is brought to, a camera's negative.
    at: Option<Exposure>,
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
        self.head.profile.is_none() && self.head.bits == 16 && self.head.raw.is_none()
    }

    /// Whether it is a raw scan, linear: such a file with infrared is.
    pub fn raw(&self) -> bool {
        self.unread() && self.head.fourth == Some(tiff::Fourth::Infrared)
    }

    /// Whether it is a camera's raw file.
    pub fn camera(&self) -> bool {
        self.head.raw.is_some()
    }

    /// How a camera exposed it, by its raw file.
    fn exposure(&self) -> Option<&Exposure> {
        self.head.raw.as_ref()?.exposure.as_ref()
    }

    /// The picture to import into `dir` as `a` says, or why it cannot be.
    pub fn asked(&self, dir: &Path, a: &ImportArgs) -> Result<Found> {
        // One of the roll's scans is there already, as a frame.
        let folder = |p: &Path| p.canonicalize().ok();
        if read_as_scan(&self.path) && self.path.parent().and_then(|p| folder(if p.as_os_str().is_empty() { Path::new(".") } else { p })).is_some_and(|p| Some(p) == folder(dir)) {
            bail!("its name makes it a scan of this roll already; put the originals in a folder of their own");
        }
        let (size, dpi) = (self.size(), self.dpi(a.frame_size, a.resolution)?);
        let reading = self.reading(a.profile.or(a.unsaid.filter(|_| self.unread())), a.film)?;
        // Silver stops infrared as dust does: of no use on black and white film.
        let infrared = self.head.fourth == Some(tiff::Fourth::Infrared) && !a.no_ir && a.film != FilmArg::Bw;
        Ok(Found { source: self.clone(), size, dpi, reading, infrared, film: a.film, at: None })
    }

    fn reading(&self, asked: Option<ProfileArg>, film: FilmArg) -> Result<Reading> {
        let h = &self.head;
        if let Some(raw) = &h.raw {
            ensure!(asked != Some(ProfileArg::Srgb), "a camera's raw file is linear: leave --profile out");
            let colors = raw.matrix.filter(|_| film == FilmArg::Slide && asked.is_none());
            return Ok(colors.map_or(Reading::Linear, |m| Reading::Camera(raw.balance, m)));
        }
        match (asked, h.profile.as_deref()) {
            (Some(ProfileArg::Srgb), _) => Ok(Reading::Srgb),
            (Some(ProfileArg::Linear), _) => Ok(Reading::Linear),
            (None, Some(Err(e))) => bail!("{e}"),
            (None, Some(Ok(p))) if p.srgb => Ok(Reading::Srgb),
            (None, Some(Ok(p))) if film == FilmArg::Slide => Ok(Reading::Profile(p.name.clone())),
            (None, Some(Ok(p))) => {
                ensure!(p.apart(), "its color profile mixes the channels, which a negative needs apart: scan it without one, or give --profile srgb or linear");
                Ok(Reading::Curve(p.name.clone()))
            }
            (None, None) if h.jpeg || h.bits == 8 => Ok(Reading::Srgb),
            (None, None) => bail!("16 bits without a color profile: say whether its values are --profile linear (a raw scan) or --profile srgb (a finished picture)"),
        }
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
        let (img, _) = decode(&read(&self.path)?, &self.head)?;
        let small = channels(upright(reduced(&img, edge), self.head.orientation), false, false)?;
        if let Some(raw) = &self.head.raw {
            let light = linear(small, &Reading::Camera(raw.balance, raw.matrix.unwrap_or(plenka_filmscan::color::SAME)), None)?;
            return Ok(shown(light, true));
        }
        // Values nothing says how to read are most often a raw scan's, linear.
        let reading = if self.unread() { Reading::Linear } else { Reading::Srgb };
        let light = linear(small, &reading, None)?;
        let (shown, film) = shown(light, false);
        // Nor is it seen in a raw scan exposed channel by channel, told by its infrared.
        Ok((shown, if self.raw() { FilmArg::Color } else { film }))
    }
}

/// Linear RGB as it is shown, 8 bits, and the film it seems to be; a `camera`'s raw file of
/// one hue is black and white film: nobody takes positives so.
fn shown(light: Image, camera: bool) -> (Image, FilmArg) {
    let v: Vec<f32> = light.data.as_chunks::<2>().0.iter().map(|b| f32::from(u16::from_le_bytes(*b)) / 65535.0).collect();
    let film = match () {
        () if orange(&v) => FilmArg::Color,
        () if camera && one_hue(&v) => FilmArg::Bw,
        () => FilmArg::Slide,
    };
    let data = v.iter().map(|&v| (Space::Srgb.encode(v) * 255.0).round() as u8).collect();
    (Image { color: ColorFormat::Rgb24, data, ..light }, film)
}

/// The share of a picture burnt from which it is said.
const BURNT: f64 = 0.005;

/// How far the resolution one picture's size gives may be from the roll's.
const ONE_PLACE: f64 = 0.3;

/// How far the resolution a file says may be from the one its format gives.
const AGREES: f64 = 0.25;

impl Found {
    /// What its scan takes on the disk at most, bytes.
    fn bytes(&self, gray: bool) -> u64 {
        u64::from(self.size.0) * u64::from(self.size.1) * (if gray { 2 } else { 6 } + if self.infrared { 2 } else { 0 })
    }

    /// The scan it becomes, in a roll of `gray` scans or of color ones, and its
    /// infrared.
    fn scan(&self, gray: bool) -> Result<(Image, Option<Image>, ScanMeta, Lost)> {
        let s = &self.source;
        let px = s.head.size.0 as usize * s.head.size.1 as usize;
        let ((img, ir), lost) = perf::timed("import-decode", px, || {
            let bytes = read(&s.path)?;
            // What was looked at is what is imported.
            ensure!(crc32fast::hash(&bytes) == s.crc, "the file changed meanwhile");
            if s.head.raw.is_some() {
                let gain = s.exposure().zip(self.at.as_ref()).map_or(1.0, |(e, at)| e.gain(at));
                ensure!((1.0 / stand::FAR..=stand::FAR).contains(&gain), "exposed too far from the roll's others: import it into another folder");
                let negative = (self.film != FilmArg::Slide).then_some(raw::Negative { gain: gain as f32, gray: self.film == FilmArg::Bw });
                return raw::decode(&bytes, &s.head, negative).map(|d| ((d.image, None), Lost { burnt: d.burnt, clipped: d.clipped }));
            }
            Ok((decode(&bytes, &s.head)?, Lost::default()))
        })?;
        let _t = perf::stage("import-color", px);
        let made = |img: Image, reading: &Reading| linear(upright(img, s.head.orientation), reading, s.head.profile.as_deref().and_then(|p| p.as_ref().ok()));
        // Its own channels first: a profile is made for them.
        let img = channels(made(img, &self.reading)?, gray, self.film == FilmArg::Bw)?;
        let img = Image { resolution: self.dpi, ..img };
        // No profile is infrared's.
        let of_ir = if self.reading == Reading::Srgb { Reading::Srgb } else { Reading::Linear };
        let ir = ir.filter(|_| self.infrared).map(|ir| made(ir, &of_ir)).transpose()?.map(|ir| Image { resolution: self.dpi, ..ir });
        // A name is the user's: nothing in it reaches a terminal as it is.
        let name = s.path.file_name().unwrap_or_default().to_string_lossy();
        let original = format!("{} (crc32 {:08x})", name.replace(|c: char| c.is_control(), "_"), s.crc);
        let (scanner, date) = s.head.raw.as_deref().map(|r| (r.camera.clone(), r.date.clone())).unwrap_or_default();
        Ok((img, ir, ScanMeta { scanner, date, original: Some(original), exposure: self.at, ..Default::default() }, lost))
    }
}

/// Whether the file [`Found::scan`] named was a camera's raw file, by its name.
fn of_camera(original: &str) -> bool {
    original.rsplit_once(" (crc32 ").is_some_and(|(n, _)| raw::named(Path::new(n)))
}

/// The checksum [`Found::scan`] wrote after a file's name.
fn crc_of(original: &str) -> Option<u32> {
    u32::from_str_radix(original.rsplit_once(" (crc32 ")?.1.strip_suffix(')')?, 16).ok()
}

#[cfg(test)]
pub(crate) mod tests;
