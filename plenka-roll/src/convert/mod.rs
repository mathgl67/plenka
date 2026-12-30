// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Negative to positive conversion of a roll, or slides to pictures.
//!
//! - [`load`]: a frame read, cleaned, straightened and cut; its [`Proxy`].
//! - [`measure`]: the analysis pass, and the roll's analysis.
//! - [`reference`]: the analysis a frame was set on, kept with it.
//! - [`render`]: a frame rendered in memory, and its files written.
//! - [`outputs`]: the files a positive goes to, and their names.
//! - [`dirt`]: infrared defects and dust.

mod dirt;
mod load;
mod measure;
mod outputs;
mod reference;
mod render;

pub use dirt::*;
pub use load::*;
pub use measure::*;
pub use outputs::*;
pub use reference::*;
pub use render::*;

use crate::contact;
use crate::files::{self, frame_number, ir_path};
use crate::library::Library;
use crate::recipes::Recipe;
use crate::settings::{ConvertArgs, OutFormat, RollFilm};
use crate::progress::{Cancelled, Event, Pass, Report};
use crate::signatures::Signing;
use crate::settings_file::{Layer, SettingsFile, FILM, REFERENCE};
use crate::perf;
use crate::tiff;
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Stop here if the work is cancelled (between the steps of a frame: a
/// newer render asked, in the interface).
fn check(r: &dyn Report) -> Result<()> {
    if r.cancelled() {
        return Err(Cancelled.into());
    }
    Ok(())
}

/// A conversion pass reaches a frame; the work stops here if cancelled.
fn frame_event(r: &dyn Report, pass: Pass, index: usize, count: usize, f: &RollFrame) -> Result<()> {
    check(r)?;
    r.event(Event::Frame { pass, index, count, input: &f.input });
    Ok(())
}

/// One negative to convert: a linear scan, its infrared pass if any, and
/// the files its positive goes to.
#[derive(Clone)]
pub struct RollFrame {
    pub input: PathBuf,
    pub ir: Option<PathBuf>,
    pub outputs: Vec<Output>,
    /// The infrared defects, when already found (by `scan-frames`).
    pub mask: Option<Vec<u8>>,
    /// The frame's own settings, when it has some (`[frames.N]` of the
    /// settings file): the roll's with the frame's differences.
    pub args: Option<ConvertArgs>,
}

/// Negatives (linear scans) to positives (TIFF, JPEG or DNG): gray for gray scans,
/// RGB for color ones.
///
/// The frames are analysed together (film base, end points, per-channel
/// contrast, exposure: see [`plenka_filmscan::negative::Collector`]) so the whole
/// roll gets one rendering, like prints made at one enlarger setting; with
/// `--per-frame`, each frame gets its own. A roll is read twice: once to
/// measure ([`measure_frame`], then [`analyse_roll`]), once to render
/// ([`load_frame`], [`render`], [`write_outputs`]).
///
/// Returns how dusty each frame is, when the cleaning measured it
/// (infrared pass, or `--dust` on B&W).
pub fn convert_roll(frames: &[RollFrame], a: &ConvertArgs, r: &dyn Report) -> Result<Vec<Option<Dirt>>> {
    convert_roll_measured::<Measured>(frames, None, a, r)
}

/// [`convert_roll`] on frames already measured (`measured[i]` is
/// `frames[i]`'s, with these settings: what the interface keeps), whose
/// analysis pass is then skipped. `None`: measured here.
pub fn convert_roll_measured<M: std::borrow::Borrow<Measured>>(frames: &[RollFrame], measured: Option<&[M]>, a: &ConvertArgs, r: &dyn Report) -> Result<Vec<Option<Dirt>>> {
    convert_ready(frames, measured, ready(frames, measured, a)?, None, a, r)
}

/// [`convert_roll_measured`] for the interface's export: the files a frame's
/// positives replace are given to `discard` once that frame is ready to be
/// written, so that a mistake, a border that does not do or a stop does not
/// cost the positives not made again. Nothing else is removed.
pub fn export_roll<M: std::borrow::Borrow<Measured>>(frames: &[RollFrame], measured: Option<&[M]>, discard: Discard<'_>, a: &ConvertArgs, r: &dyn Report) -> Result<Vec<Option<Dirt>>> {
    convert_ready(frames, measured, ready(frames, measured, a)?, Some(discard), a, r)
}

/// What a conversion reads besides the scans, read before its work.
struct Ready {
    /// What the photographer wrote about the roll, for the positives'
    /// metadata and the contact sheet.
    roll: crate::roll::Roll,
    signing: Signing,
}

/// Check what can be before the long work of a conversion (nothing is
/// written), and read what it needs besides the scans.
fn ready<M>(frames: &[RollFrame], measured: Option<&[M]>, a: &ConvertArgs) -> Result<Ready> {
    if measured.is_some_and(|m| m.len() != frames.len()) {
        bail!("{} frames, {} measured", frames.len(), measured.map_or(0, <[M]>::len));
    }
    if frames.is_empty() {
        bail!("nothing to convert");
    }
    if frames.iter().flat_map(|f| &f.outputs).any(|o| o.format == OutFormat::Dng && o.size.is_some()) {
        bail!("--resize does not apply to DNG (a raw file is kept at full size); use --extra for a reduced copy");
    }
    let bordered: Vec<&Output> = frames.iter().flat_map(|f| &f.outputs).filter(|o| o.border.is_some()).collect();
    if !bordered.is_empty() && bordered.iter().all(|o| o.format == OutFormat::Dng) {
        bail!("--border does not apply to DNG (a raw file); use --extra for a copy with its border");
    }
    for f in frames.iter().filter(|f| !f.outputs.is_empty()) {
        std::fs::File::open(&f.input).with_context(|| format!("read {}", f.input.display()))?;
    }
    spare_scans(frames, a)?;
    let mut paths = std::collections::HashSet::new();
    if let Some(o) = frames.iter().flat_map(|f| &f.outputs).find(|o| !paths.insert(&o.path)) {
        bail!("two files would be written to {}: a reduced copy (--extra) has the name of another positive; name them otherwise (--name)", o.path.display());
    }
    let roll = crate::roll::Roll::find(a.roll.as_deref(), &frames[0].input)?;
    let signing = Signing::load(frames.iter().flat_map(|f| &f.outputs).filter(|o| o.format != OutFormat::Dng).filter_map(|o| o.signature.as_ref()))?;
    Ok(Ready { roll, signing })
}

/// Refuse to write a positive or the contact sheet over one of the scans
/// or its infrared pass, however its path is written; or a positive, a
/// reduced copy too, where the roll would read it as a scan.
fn spare_scans(frames: &[RollFrame], a: &ConvertArgs) -> Result<()> {
    let scans: std::collections::HashSet<PathBuf> =
        frames.iter().flat_map(|f| [Some(f.input.clone()), f.ir.clone(), Some(ir_path(&f.input))]).flatten().filter_map(|p| p.canonicalize().ok()).collect();
    let contact = contact_path(frames, a);
    for p in frames.iter().flat_map(|f| &f.outputs).map(|o| &o.path).chain(&contact) {
        if p.canonicalize().is_ok_and(|p| scans.contains(&p)) {
            bail!("{} is a scan of the roll: write to another folder (positives/), or under another name", p.display());
        }
    }
    for f in frames {
        if let Some(o) = f.outputs.iter().find(|o| taken_for_a_scan(&o.path, &f.input)) {
            bail!("{} would be taken for a scan of the roll: write to another folder (positives/), or under another name", o.path.display());
        }
    }
    Ok(())
}

/// [`convert_roll_measured`], once [`ready`]. `discard`: takes the files
/// replaced away (none: written over).
fn convert_ready<M: std::borrow::Borrow<Measured>>(frames: &[RollFrame], measured: Option<&[M]>, Ready { roll, signing }: Ready, discard: Option<Discard<'_>>, a: &ConvertArgs, r: &dyn Report) -> Result<Vec<Option<Dirt>>> {
    roll.notes.iter().for_each(|n| r.line(n.clone()));
    older_positives(frames, r);
    let mut tiles: Vec<contact::Tile> = Vec::new();
    // Render frame `i` (once for each color space its outputs use) and
    // write its outputs; the dust `--dust` found. `plain`: a retouched
    // frame as before it, for its DNG.
    let mut finish = |i: usize, (frame, mut plain): (Loaded, Option<Loaded>), an: &plenka_filmscan::negative::Analysis, rotation: u16| -> Result<Option<Dirt>> {
        let start = Instant::now();
        let f = &frames[i];
        let number = frame_number(&f.input, i);
        let an = frame_analysis(an, f);
        let fa = f.args.as_ref().unwrap_or(a);
        let groups = by_space(&f.outputs, plain.is_some());
        let (mut frame, mut dirt) = (Some(frame), None);
        for (k, (space, outputs)) in groups.iter().enumerate() {
            let raw = outputs.iter().all(|o| o.format == OutFormat::Dng);
            let this = match plain.take_if(|_| raw) {
                Some(plain) => plain,
                None => if k + 1 < groups.len() { frame.clone() } else { frame.take() }.expect("a frame for each render"),
            };
            let sa = ConvertArgs { color_space: *space, ..fa.clone() };
            let how = Rendering { an: &an, rotation, need: Need::of(outputs), a: &sa, number };
            // After the others, a DNG's own frame needs nothing but itself.
            let mut done = if raw && k > 0 { render_raw(this, &how, r) } else { render(this, &how, r) }?;
            check(r)?;
            check_layouts(&f.outputs, (done.width, done.height))?;
            if let Some(discard) = discard {
                discard_replaced(outputs.iter().copied(), discard)?;
            }
            write_outputs(&done, outputs, &signing, &roll, (number, &f.input), i, start, r)?;
            if k == 0 {
                tiles.extend(done.tile.take());
                dirt = done.dirt;
            }
        }
        Ok(dirt)
    };

    // A frame without outputs (an export of some frames of the roll) counts
    // in the roll's analysis, but is not rendered.
    let written = frames.iter().filter(|f| !f.outputs.is_empty()).count();
    let mut at = 0;
    let mut dirt = Vec::with_capacity(frames.len());
    if a.per_frame || frames.len() == 1 {
        // Each frame alone, read once.
        for (i, f) in frames.iter().enumerate() {
            // Measured already: its defects, lean and borders as found.
            let m = measured.map(|m| m[i].borrow());
            if f.outputs.is_empty() {
                dirt.push(m.and_then(|m| m.dirt));
                continue;
            }
            frame_event(r, Pass::Render, at, written, f)?;
            at += 1;
            let job = perf::job("export", Some(i));
            let fa = f.args.as_ref().unwrap_or(a);
            let Pair { frame: retouched, plain, flat } = load_pair(f, fa, m.and_then(|m| m.mask.as_deref()).or(f.mask.as_deref()), m.map(Measured::known).as_ref(), None, (true, true), r)?;
            // Analysed as if it were not retouched, nor its perspective put
            // right.
            let frame = flat.as_ref().or(plain.as_ref()).unwrap_or(&retouched);
            check_base(frame, fa, r)?;
            let mut col = collector(&frame.planes, fa);
            col.add(&refs(&frame.planes), frame.img.width as usize, frame.img.height as usize);
            col.set_colors(frame.colors);
            let mut an = col.analyze(&bw_params(fa), fa.base.as_ref().map(|b| &b.0[..]));
            // A frame of a roll converted on its own: as it was set there.
            if !a.per_frame
                && let Some(held) = held(f, frame_key(a, f), &an, r)
            {
                an = held;
            }
            report_analysis(&an, fa, r);
            let rotation = rotations(a, &[side_cues(frame, fa)], frames, i, r)[0];
            let ice_dirt = frame.dirt.or(m.and_then(|m| m.dirt));
            job.pixels(frame.img.width as usize * frame.img.height as usize);
            let done = finish(i, (retouched, plain.filter(|_| has_dng(f))), &an, rotation);
            job.outcome(&done);
            dirt.push(done?.or(ice_dirt));
        }
        write_contact(frames, tiles, &roll, a, r)?;
        return Ok(dirt);
    }

    r.line(format!("Analysing {} frames as one roll...", frames.len()));
    let own: Vec<Measured> = if measured.is_none() { measure_roll(frames, a, r)? } else { Vec::new() };
    let measured: Vec<&Measured> = match measured {
        Some(m) => m.iter().map(|m| m.borrow()).collect(),
        None => own.iter().collect(),
    };
    if let Some((f, _)) = frames.iter().zip(&measured).find(|(_, m)| m.samples.channels() != measured[0].samples.channels()) {
        bail!("{}: a roll is all gray or all color", f.input.display());
    }
    let roll_an = analyse_roll(frames, &measured, a, r)?;
    for (i, f) in frames.iter().enumerate() {
        let m = measured[i];
        if f.outputs.is_empty() {
            dirt.push(m.dirt);
            continue;
        }
        frame_event(r, Pass::Render, at, written, f)?;
        at += 1;
        let job = perf::job("export", Some(i));
        // Read again, its lean and borders as measured.
        let d = load_pair(f, f.args.as_ref().unwrap_or(a), m.mask.as_deref(), Some(&m.known()), roll_an.picture(m), (has_dng(f), false), r).and_then(|Pair { frame, plain, .. }| {
            job.pixels(frame.img.width as usize * frame.img.height as usize);
            // Not where the frame keeps another analysis, or has its exposure.
            let own = f.args.as_ref().is_some_and(|fa| fa.exposure.0.is_some() && !fa.exposure_of_roll);
            if let Some(adapted) = roll_an.adapted.as_ref().filter(|_| !own && !roll_an.held.contains_key(&i)) {
                report_adapted(&roll_an.analysis, &adapted[i], r);
            }
            finish(i, (frame, plain), roll_an.of_frame(i), roll_an.rotations[i])
        });
        job.outcome(&d);
        dirt.push(d?.or(m.dirt));
    }
    write_contact(frames, tiles, &roll, a, r)?;
    Ok(dirt)
}

/// Whether a DNG is written of `f`.
fn has_dng(f: &RollFrame) -> bool {
    f.outputs.iter().any(|o| o.format == OutFormat::Dng)
}

/// How many frames the command line measures at once, at most: more wait
/// on the memory (135 roll of 6, the measuring pass: 2.5 s one at a time,
/// 1.9 s two, 1.7 s three, 1.8 s four, 2.2 s six).
const MEASURED_AT_ONCE: usize = 3;

/// The analysis pass of [`convert_roll`]: each frame measured, a few at
/// once ([`frames_at_once`]); its report's lines given in the frames'
/// order, each frame's after its [`Event::Frame`], as when measured in turn.
fn measure_roll(frames: &[RollFrame], a: &ConvertArgs, r: &dyn Report) -> Result<Vec<Measured>> {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    let at_once = frames_at_once(frames.iter().map(|f| f.input.as_path()), MEASURED_AT_ONCE).min(frames.len());
    let stop = AtomicBool::new(false);
    let next = AtomicUsize::new(0);
    let (tx, rx) = std::sync::mpsc::channel::<(usize, Result<Measured>, Vec<String>)>();
    std::thread::scope(|s| {
        for _ in 0..at_once {
            let tx = tx.clone();
            let (stop, next) = (&stop, &next);
            s.spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(f) = frames.get(i) else { break };
                    let kept = Kept { lines: Default::default(), stop };
                    let job = perf::job("measure", Some(i));
                    let m = measure_frame(f, a, &kept);
                    job.outcome(&m);
                    drop(job);
                    if tx.send((i, m, kept.lines.into_inner().unwrap_or_else(|e| e.into_inner()))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        let in_order = || -> Result<Vec<Measured>> {
            let mut done = std::collections::BTreeMap::new();
            let mut measured: Vec<Measured> = Vec::with_capacity(frames.len());
            for (i, f) in frames.iter().enumerate() {
                let (m, lines) = loop {
                    if let Some(got) = done.remove(&i) {
                        break got;
                    }
                    check(r)?;
                    match rx.recv_timeout(std::time::Duration::from_millis(50)) {
                        Ok((k, m, lines)) => {
                            done.insert(k, (m, lines));
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => bail!("the measuring stopped before frame {}", i + 1),
                    }
                };
                frame_event(r, Pass::Analysis, i, frames.len(), f)?;
                lines.into_iter().for_each(|l| r.line(l));
                let m = m?;
                if measured.first().is_some_and(|first| first.samples.channels() != m.samples.channels()) {
                    bail!("{}: a roll is all gray or all color", f.input.display());
                }
                measured.push(m);
            }
            Ok(measured)
        };
        let result = in_order();
        // The frames still under way stop (an error, or cancelled).
        stop.store(true, Ordering::Relaxed);
        result
    })
}

/// A frame's report while it is measured with others: its lines kept, to
/// be given in order; stopped with the others.
struct Kept<'a> {
    lines: std::sync::Mutex<Vec<String>>,
    stop: &'a std::sync::atomic::AtomicBool,
}

impl Report for Kept<'_> {
    fn event(&self, e: Event<'_>) {
        // The measuring only reports lines.
        self.lines.lock().unwrap_or_else(|e| e.into_inner()).push(e.to_string());
    }

    fn cancelled(&self) -> bool {
        self.stop.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn halt(&self) -> Option<&dyn crate::progress::Halt> {
        Some(self.stop)
    }
}

/// The contact sheet of a converted roll, when asked (`--contact`): what
/// each raw scan records (place in the holder, scanner, date; the file's
/// date otherwise) goes with its frame.
fn write_contact(frames: &[RollFrame], mut tiles: Vec<contact::Tile>, roll: &crate::roll::Roll, a: &ConvertArgs, r: &dyn Report) -> Result<()> {
    let Some(path) = &contact_path(frames, a) else { return Ok(()) };
    for (t, f) in tiles.iter_mut().zip(frames.iter().filter(|f| !f.outputs.is_empty())) {
        let meta = tiff::read_meta(&f.input).unwrap_or_default();
        t.place_mm = tiff::read_place(&f.input).ok().flatten();
        t.scanner = meta.scanner;
        t.scanned = meta.date.or_else(|| std::fs::metadata(&f.input).and_then(|m| m.modified()).ok().map(tiff::exif_date));
    }
    let command = command_shown(std::env::args_os().skip(1).map(|s| s.to_string_lossy().into_owned()), crate::support::home().as_deref());
    contact::write(path, tiles, roll, contact::Sheet { per_row: a.contact_row.map(usize::from), turn: a.contact_turn, page: a.contact_orientation }, &command, r)
}

/// The command typed, the program as `plenka`, for a sheet that is given to
/// others: of a whole path (`/home/ada/films/12`) the last name alone.
fn command_shown(args: impl Iterator<Item = String>, home: Option<&str>) -> String {
    let short = |s: &str| {
        let p = Path::new(s);
        p.file_name().filter(|_| p.is_absolute()).map_or_else(|| s.to_string(), |n| n.to_string_lossy().into_owned())
    };
    let shown = args.map(|s| {
        let s = match s.split_once('=') {
            Some((option, v)) if option.starts_with("--") => format!("{option}={}", short(v)),
            _ => short(&s),
        };
        crate::settings::shell_quote(&crate::support::without_name(&s, home))
    });
    std::iter::once("plenka".to_string()).chain(shown).collect::<Vec<_>>().join(" ")
}

/// Tell of the positives an earlier export left under their former names
/// (`<scan>-positive`) beside the new ones: they are not replaced.
fn older_positives(frames: &[RollFrame], r: &dyn Report) {
    let positive = |p: &Path| p.file_stem().is_some_and(|s| s.to_string_lossy().ends_with("-positive"));
    let Some(first) = frames.iter().find_map(|f| f.outputs.first()).filter(|o| !positive(&o.path)) else { return };
    let Some(dir) = first.path.parent().filter(|d| !d.as_os_str().is_empty()) else { return };
    let older = std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| positive(&e.path())).count();
    if older > 0 {
        let name = first.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        r.line(format!("note: {} holds {older} positives under their former names (…-positive); these are named {name}…, the older ones are left as they are", dir.display()));
    }
}

/// What `plenka convert` is given besides the conversion settings.
pub struct ConvertFiles {
    /// Scans, or a roll's folder (its frame scans; previews, `*-ir` and
    /// `*-positive` files skipped).
    pub inputs: Vec<PathBuf>,
    /// `-o`: a file, or a folder for several inputs; none: the roll's
    /// recipes, into its folder.
    pub output: Option<PathBuf>,
    /// Leave the infrared passes found next to the scans unused.
    pub no_ice: bool,
    /// Negatives or slides, over the settings file's.
    pub film: Option<RollFilm>,
}

/// The options a recipe decides instead: they are for the files `-o`
/// names.
const FOR_OUTPUT: [&str; 6] = ["format", "resize", "extra", "output-depth", "color-space", "jpeg-quality"];

/// Say which of `--signature` and `--border`, when `given`, does nothing:
/// none of the recipes `chosen` gives it.
pub(crate) fn tell_unused(a: &ConvertArgs, given: impl Fn(&str) -> bool, chosen: &[&Recipe], r: &dyn Report) {
    if given("signature") && a.signature.as_deref().is_some_and(|s| s != crate::signatures::NONE) && !chosen.iter().any(|c| c.takes(&a.signature_on)) {
        r.line("note: --signature signs nothing here: no signature on a DNG, nor on a recipe that `signature-on` leaves out".into());
    }
    if given("border") && a.border.as_ref().is_some_and(|b| *b != crate::borders::Choice::None) && !chosen.iter().any(|c| c.takes(&a.border_on)) {
        r.line("note: --border does nothing here: no border on a DNG, nor on a recipe that `border-on` leaves out".into());
    }
}

/// Refuse the options `given` on the command line that an export by
/// recipes would leave unused, rather than write something else than
/// asked; `scanning`: by `scan-frames`, whose `-o` names the scans and
/// whose `--compression` is theirs too. A signature or a border that
/// does not exist is refused as well.
pub fn check_given(given: &Layer, args: &ConvertArgs, library: &Library, scanning: bool) -> Result<()> {
    let mut unused: Vec<String> = FOR_OUTPUT.iter().filter(|o| given.has(o)).map(|o| format!("--{o}")).collect();
    if given.has("compression") && !scanning {
        unused.push("--compression".into());
    }
    if !unused.is_empty() {
        let instead = if scanning { "convert the roll afterwards with `plenka convert … -o`" } else { "give -o a folder or a file (without --export)" };
        bail!("{} would do nothing here: the export's recipes decide it (`plenka recipes`). Choose a recipe with --export, or {instead}", unused.join(", "));
    }
    if let Some(name) = args.signature.as_deref().filter(|_| given.has("signature")) {
        library.signatures.chosen(name)?;
    }
    if let Some(border) = args.border.as_ref().filter(|_| given.has("border")) {
        library.borders.chosen(border)?;
    }
    Ok(())
}

/// Tell how many of the files `frames` are written to are there already,
/// and in which folders: they are replaced.
pub(crate) fn replaced(frames: &[RollFrame], r: &dyn Report) {
    let mut folders: std::collections::BTreeMap<PathBuf, usize> = Default::default();
    for o in frames.iter().flat_map(|f| &f.outputs).filter(|o| o.path.exists()) {
        *folders.entry(o.path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf()).or_default() += 1;
    }
    for (folder, n) in folders {
        let files = if n == 1 { "1 file".to_string() } else { format!("{n} files") };
        r.line(format!("note: replacing {files} already in {}", folder.display()));
    }
}

/// The options that say on which recipes: for an export by them.
const FOR_RECIPES: [&str; 2] = ["signature-on", "border-on"];

/// The options `scan-frames` uses without `--convert`: how its scans are
/// stored, and which dust it finds on them and tells.
const FOR_SCANS: [&str; 4] = ["compression", "dust-warn", "ice-width", "ice-threshold"];

/// Refuse the conversion options `given` to a `scan-frames` that does not
/// convert, which would leave them unused.
pub fn check_unconverted(given: &Layer) -> Result<()> {
    let unused: Vec<String> = given.names().filter(|o| !FOR_SCANS.contains(o)).map(|o| format!("--{o}")).collect();
    let unused: Vec<String> = given.has_preset().then(|| "--preset".to_string()).into_iter().chain(unused).collect();
    if !unused.is_empty() {
        bail!("{} would do nothing here: the frames are only scanned. Add --convert, or give it to `plenka convert` afterwards", unused.join(", "));
    }
    Ok(())
}

/// The settings of the roll `scan` is of, and those of its frames by number:
/// its settings file's (`--settings`, else the one beside it) under the
/// options `given` on the command line, which `args` has over the defaults;
/// `film`: the command line's, else the file's.
pub(crate) fn roll_settings(args: &ConvertArgs, given: &Layer, film: Option<RollFilm>, scan: &Path, r: &dyn Report) -> Result<(ConvertArgs, std::collections::BTreeMap<u32, ConvertArgs>)> {
    let file = SettingsFile::find(args.settings.as_deref(), scan)?;
    // The command line's film, else the file's.
    let file = match (file, film) {
        (None, Some(RollFilm::Slide)) => Some(SettingsFile::default()),
        (None, _) if given.has_preset() => Some(SettingsFile::default()),
        (file, _) => file,
    };
    Ok(match file {
        Some(mut file) => {
            if let Some(film) = film {
                let name = if film == RollFilm::Slide { "slide" } else { "negative" };
                file.roll.insert(FILM.into(), toml::Value::String(name.into()));
            }
            let name = file.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            if file.path.is_some() {
                r.line(format!("Settings: {name}"));
            }
            for (n, t) in &file.frames {
                let own: Vec<String> = t.iter().map(|(k, v)| if k == REFERENCE { "kept as it was set".to_string() } else { format!("{k} = {v}") }).collect();
                r.line(format!("  frame {n}: {}", own.join(", ")));
            }
            let mut res = file.resolve(given, &name)?;
            // The command line's frame size, else the file's.
            let size = args.frame_size.or(res.roll.frame_size);
            res.roll.frame_size = size;
            res.frames.values_mut().for_each(|f| f.frame_size = size);
            (res.roll, res.frames)
        }
        None => (args.clone(), Default::default()),
    })
}

/// The rejected frames (`reject` in plenka.toml) without files to write: they
/// only count in the roll's analysis. Whether some are left to write.
pub(crate) fn leave_out_rejected(frames: &mut [RollFrame], r: &dyn Report) -> bool {
    for f in frames.iter_mut().filter(|f| f.args.as_ref().is_some_and(|a| a.reject)) {
        r.line(format!("{}: rejected, left out", f.input.display()));
        f.outputs.clear();
    }
    frames.iter().any(|f| !f.outputs.is_empty())
}

/// `plenka convert`: the scans of `job` as one roll, each with the
/// infrared pass found next to it unless `no_ice`. `given`: the options
/// given on the command line, over the roll's settings file if there is
/// one. `library`: the user's, which the recipes, the signatures and the
/// borders named are of.
pub fn convert_files(job: ConvertFiles, args: &ConvertArgs, given: &Layer, library: &Library, r: &dyn Report) -> Result<()> {
    let ConvertFiles { inputs, output, no_ice, film } = job;
    for dir in inputs.iter().filter(|p| p.is_dir()) {
        crate::renumber::resume_telling(dir, r)?;
    }
    let inputs: Vec<PathBuf> = inputs
        .into_iter()
        .flat_map(|p| if p.is_dir() { files::roll_scans(&p).into_iter().map(|(_, s)| s).collect() } else { vec![p] })
        .filter(|p| files::is_scan(p))
        .collect();
    let (mut args, own) = match inputs.first() {
        Some(first) => roll_settings(args, given, film, first, r)?,
        None => bail!("nothing to convert"),
    };
    let Some(first) = inputs.first() else { bail!("nothing to convert") };
    let roll = crate::roll::Roll::find(args.roll.as_deref(), first)?;
    let numbered: Vec<(u32, &Path)> = inputs.iter().enumerate().map(|(i, p)| (frame_number(p, i), p.as_path())).collect();
    // Without recipes, what the options or the frame's settings name.
    let dressed = |p: &Path, n: u32| -> Result<Vec<Output>> {
        let a = own.get(&n).unwrap_or(&args);
        let signature = a.signature.as_deref().map(|s| library.signatures.chosen(s)).transpose()?.flatten();
        let border = a.border.as_ref().map(|b| library.borders.chosen(b)).transpose()?.flatten();
        // The roll's border leaves a DNG alone; one asked here is refused.
        let has = |o: &Output| o.format != OutFormat::Dng || given.has("border");
        Ok(Output::of_args(p, &args).into_iter().map(|o| { let border = border.clone().filter(|_| has(&o)); o.dressed(signature.clone(), border) }).collect())
    };
    // The roll's recipes (or --export's), into the roll's folder (or -o's);
    // else -o as the options say.
    let outputs: Vec<Vec<Output>> = match &output {
        Some(o) if !given.has("export") => {
            let unused: Vec<String> = FOR_RECIPES.iter().filter(|o| given.has(o)).map(|o| format!("--{o}")).collect();
            if !unused.is_empty() {
                bail!("{} would do nothing here: it chooses among the export's recipes, and -o alone uses none. Add --export, or leave it out", unused.join(", "));
            }
            // A folder: there already, ending with / or for several inputs;
            // created when missing, as scan-frames does.
            let folder = o.is_dir() || o.to_string_lossy().ends_with(std::path::is_separator) || (inputs.len() > 1 && !o.exists() && o.extension().is_none());
            if inputs.len() > 1 && !folder {
                bail!("{}: with several inputs, -o is a directory (end it with /)", o.display());
            }
            if folder {
                let ext = args.format.unwrap_or(OutFormat::Tiff).ext();
                let paths = positive_paths(&numbered, o, args.name.as_deref().unwrap_or(files::NAME), (ext, None), &roll)?;
                paths.iter().zip(&numbered).map(|(p, (n, _))| dressed(p, *n)).collect::<Result<_>>()?
            } else {
                OutFormat::of_output(o, args.format)?;
                vec![dressed(o, numbered[0].0)?]
            }
        }
        _ => {
            check_given(given, &args, library, false)?;
            let base = output.clone().unwrap_or_else(|| first.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf());
            let chosen = library.recipes.to_export(&args.export)?;
            r.line(format!("Export: {}", chosen.iter().map(|c| format!("{} ({}/: {})", c.name, c.folder, c.summary())).collect::<Vec<_>>().join(", ")));
            if args.contact_sheet && args.contact.is_none() {
                args.contact = Some(base.join(contact_name(&roll, first)));
            }
            let outputs = recipe_outputs(&numbered, &base, &args, &own, &roll, library)?;
            tell_unused(&args, |o| given.has(o), &chosen, r);
            outputs
        }
    };
    let args = &args;
    let mut frames: Vec<RollFrame> = inputs
        .iter()
        .zip(outputs)
        .enumerate()
        .map(|(i, (input, outputs))| RollFrame {
            input: input.clone(),
            ir: Some(ir_path(input)).filter(|p| !no_ice && p.exists()),
            outputs,
            mask: None,
            args: own.get(&frame_number(input, i)).cloned(),
        })
        .collect();
    for f in &frames {
        if let Some(ir) = &f.ir {
            r.line(format!("{}: infrared pass {}", f.input.display(), ir.display()));
        }
    }
    if !leave_out_rejected(&mut frames, r) {
        bail!("nothing to convert: every frame is rejected (`reject` in {})", crate::settings_file::FILE_NAME);
    }
    replaced(&frames, r);
    let dirt = convert_roll(&frames, args, r)?;
    let named: Vec<(usize, String, Dirt)> = dirt
        .iter()
        .enumerate()
        .filter_map(|(i, d)| d.map(|d| (frame_number(&frames[i].input, i) as usize, frames[i].input.display().to_string(), d)))
        .collect();
    report_dirt(&named, args, &|_| None, r);
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
