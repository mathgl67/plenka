// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A camera connected by USB (Nikon's or Fujifilm's, `plenka_drivers::ptp`): its pictures written to a
//! folder as they come. `trial` is `plenka dev camera`; `drive`, what the interface's Scan
//! screen has: live view, focus, exposure, release.

use crate::atomic::{write_with, Durable};
use crate::progress::Report;
use anyhow::{bail, Context, Result};
use plenka_drivers::ptp::{self, find_cameras, Bus, Choices, Dial, Error, ObjectInfo, Tethered, UsbBus, View};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

mod exposure;
mod focus;

pub use exposure::{Levels, Verdict, AIM, PARTS, STOPS, WELL};
pub use focus::Found;

/// What `plenka dev camera` does; nothing: it only tells what the camera says.
#[derive(Debug, Clone, Default)]
pub struct Trial {
    pub aperture: Option<f64>,
    /// In seconds.
    pub shutter: Option<f64>,
    pub iso: Option<f64>,
    pub autofocus: bool,
    /// Steps of the lens' motor, away from the camera if positive.
    pub focus: Option<i32>,
    /// What the lens sees, written to this file; with `focus`, before and after.
    pub seen: Option<PathBuf>,
    /// A part so many pixels of the picture wide.
    pub magnify: Option<u32>,
    /// Pictures to take from here.
    pub shoot: u32,
    /// How long those taken with the camera's button are waited for.
    pub wait: Duration,
    /// Where the pictures go.
    pub output: PathBuf,
}

const NOT_DRIVEN: &str = "this camera cannot be driven: it is not one of the Nikon or Fujifilm ones that can, or its USB mode is another (a Fujifilm: USB tether shooting)";

/// The longest a picture takes to come once the shutter is released.
const COMES: Duration = Duration::from_secs(15);
/// With nothing more for this long, a release has given all its files (raw and JPEG).
const QUIET: Duration = Duration::from_millis(1500);
const PAUSE: Duration = Duration::from_millis(100);

/// An exposure time: `0.5`, `2`, `1/60`.
pub fn parse_time(s: &str) -> std::result::Result<f64, String> {
    let n = |s: &str| s.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0);
    match s.split_once('/') {
        Some((a, b)) => n(a).zip(n(b)).map(|(a, b)| a / b),
        None => n(s),
    }
    .ok_or_else(|| format!("{s}: a time in seconds is like 0.5 or 1/60"))
}

/// `plenka dev camera`.
pub fn trial(t: &Trial, r: &dyn Report) -> Result<()> {
    let mut camera = ptp::open(connect()?)?;
    let result = run(&mut *camera, t, r);
    // Put back what was changed, whatever happened.
    let closed = camera.close();
    result?;
    Ok(closed?)
}

fn run(camera: &mut dyn Tethered, t: &Trial, r: &dyn Report) -> Result<()> {
    let i = camera.info();
    r.line(format!("{} {}, firmware {}: {} operations, {} settings", i.maker, i.model, i.version, i.operations.len(), i.properties.len()));
    for s in camera.settings()? {
        r.line(format!("  {}: {}", s.name, s.value));
    }
    if !camera.can_shoot() {
        bail!(NOT_DRIVEN);
    }
    let dials = [(Dial::Aperture, t.aperture), (Dial::Shutter, t.shutter), (Dial::Iso, t.iso)];
    if dials.iter().any(|(_, v)| v.is_some()) {
        camera.take_control()?;
        for (dial, to) in dials.into_iter().filter_map(|(d, v)| Some((d, v?))) {
            let c = camera.choices(dial)?;
            let to = nearest(dial, &c.all, to).with_context(|| format!("{dial:?}: nothing to choose from"))?;
            camera.set(dial, to)?;
            r.line(format!("  {dial:?}: {} -> {}", dial.told(c.now), dial.told(to)));
        }
    }
    if t.autofocus {
        camera.autofocus()?;
        r.line("  focused".into());
    }
    if t.focus.is_some() || t.seen.is_some() {
        focus(camera, t, r)?;
    }
    if t.shoot == 0 && t.wait.is_zero() {
        return Ok(());
    }
    std::fs::create_dir_all(&t.output).with_context(|| format!("create {}", t.output.display()))?;
    camera.to_memory()?;
    for n in 1..=t.shoot {
        r.line(format!("picture {n} of {}", t.shoot));
        let began = Instant::now();
        camera.shoot()?;
        r.line(format!("  released in {:.1} s", began.elapsed().as_secs_f64()));
        if receive(camera, &t.output, COMES, Some(QUIET), r)? == 0 {
            bail!("the camera released, but no picture came");
        }
    }
    if !t.wait.is_zero() {
        r.line(format!("release the shutter: the pictures are waited for {} s", t.wait.as_secs()));
        receive(camera, &t.output, t.wait, None, r)?;
    }
    Ok(())
}

/// What is asked of the camera while it is driven.
#[derive(Debug, Clone, PartialEq)]
pub enum Do {
    Set(Dial, u32),
    /// Steps of the lens' motor, away from the camera if positive.
    Focus(i32),
    /// The sharpest focus searched, on what the middle of the picture shows.
    Search,
    Magnify(Option<u32>),
    /// The live view as the film's positive.
    Positive(bool),
    Shoot,
    /// A picture taken for its [`Levels`] alone, then dropped.
    Test,
}

/// The camera as it is now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub model: String,
    pub battery: String,
    pub dials: Vec<(Dial, Choices)>,
}

/// A picture of the live view, to show.
pub struct Seen {
    pub width: usize,
    pub height: usize,
    /// 8 bits.
    pub rgb: Vec<u8>,
    /// The width of what is shown and of the whole picture, in the camera's pixels.
    pub shown: u32,
    pub whole: u32,
    /// How sharp it is, against others of the same subject only.
    pub sharpness: f32,
}

/// What a camera driven tells.
pub enum Told {
    State(State),
    Seen(Seen),
    /// The shutter is released, or the picture on its way.
    Shooting(bool),
    /// A picture is in this file.
    Taken(PathBuf),
    /// How the last picture, or a test, is exposed.
    Levels(Levels),
    /// The focus is being searched.
    Searching,
    Searched(Found),
    /// The lens is at the end of its travel.
    AtTheEnd,
    /// Something was refused; the camera goes on.
    Trouble(String),
}

/// Where the pictures of a camera driven wait to be imported into the roll in `dir`. One
/// is there no longer once it is a scan.
pub fn waiting_room(dir: &Path) -> PathBuf {
    dir.join(".plenka").join("camera")
}

/// The folder there of the pictures taken for their exposure alone: removed once read.
const TESTS: &str = "tests";

/// The pictures that a session cut short left there.
pub fn left_there(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(waiting_room(dir)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).collect();
    all.sort();
    all
}

/// The camera connected.
pub fn connect() -> Result<Box<dyn Bus + Send>> {
    let found = find_cameras()?;
    match &found[..] {
        [] => bail!("no Nikon or Fujifilm camera found: is it on, and its USB cable in?"),
        [info] => Ok(Box::new(UsbBus::open(info)?)),
        _ => bail!("several cameras are connected: leave one"),
    }
}

/// Drive the camera on `bus` until `r` stops it or `asked` ends: its live view shown, what is
/// asked done, its pictures (of its button too) written to `to`. Its settings are put
/// back at the end.
pub fn drive<B: Bus>(bus: B, to: &Path, asked: &Receiver<Do>, positive: bool, r: &dyn Report, tell: &mut dyn FnMut(Told)) -> Result<()> {
    let mut camera = ptp::open(bus)?;
    let result = session(&mut *camera, to, asked, positive, r, tell);
    let closed = camera.close();
    result?;
    Ok(closed?)
}

fn session(camera: &mut dyn Tethered, to: &Path, asked: &Receiver<Do>, positive: bool, r: &dyn Report, tell: &mut dyn FnMut(Told)) -> Result<()> {
    /// How often its state is asked, its pictures, its live view.
    const STATE: Duration = Duration::from_secs(2);
    const PICTURES: Duration = Duration::from_millis(200);
    const VIEW: Duration = Duration::from_millis(33);
    if !camera.can_shoot() {
        bail!(NOT_DRIVEN);
    }
    std::fs::create_dir_all(to).with_context(|| format!("create {}", to.display()))?;
    camera.to_memory()?;
    camera.raw_only()?;
    camera.take_control()?;
    tell(Told::State(state(camera)?));
    // Without live view (its battery low, too warm), it still takes pictures.
    let mut live = refused(camera.live_view(true), tell)?.is_some();
    let _awake = crate::awake::keep();
    let mut print = Print { positive, tones: None };
    let (mut told, mut looked, mut since) = (Instant::now(), Instant::now(), None::<(Instant, bool)>);
    // Pictures are measured apart: the live view goes on.
    let (measured, levels) = std::sync::mpsc::channel();
    let measure = |data: Vec<u8>, test: bool| {
        let measured = measured.clone();
        std::thread::spawn(move || measured.send((test, crate::import::levels(&data))));
    };
    let mut wide = None;
    // Stopped, it waits for the picture just taken.
    while !r.cancelled() || since.is_some() {
        let round = Instant::now();
        let mut changed = false;
        loop {
            let what = match asked.try_recv() {
                Ok(what) => what,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) if since.is_none() => return Ok(()),
                Err(TryRecvError::Disconnected) => break,
            };
            match what {
                Do::Set(dial, v) => {
                    refused(camera.set(dial, v), tell)?;
                    changed = true;
                }
                Do::Focus(steps) => {
                    if refused(camera.move_focus(steps), tell)? == Some(false) {
                        tell(Told::AtTheEnd);
                    }
                }
                Do::Search => {
                    tell(Told::Searching);
                    let found = refused(find_focus(camera, wide, &mut print, r, tell), tell)?;
                    tell(Told::Searched(found.unwrap_or(Found::Lost)));
                }
                Do::Magnify(to) => {
                    wide = to;
                    refused(camera.magnify(wide), tell)?;
                }
                Do::Positive(on) => print.positive = on,
                Do::Shoot | Do::Test if since.is_none() => {
                    tell(Told::Shooting(true));
                    let test = what == Do::Test;
                    if test {
                        // Those of its button before it are not the test.
                        for number in camera.arrived()? {
                            tell(Told::Taken(save(camera, number, to)?.0));
                        }
                    }
                    since = refused(camera.shoot(), tell)?.map(|()| (Instant::now(), test));
                    if since.is_none() {
                        tell(Told::Shooting(false));
                    }
                }
                Do::Shoot | Do::Test => {}
            }
        }
        if looked.elapsed() > PICTURES {
            for number in camera.arrived()? {
                let expected = since.take();
                if expected.is_some_and(|(_, test)| test) {
                    // Written all the same, for a camera that frees only what is safe.
                    let tests = to.join(TESTS);
                    std::fs::create_dir_all(&tests).with_context(|| format!("create {}", tests.display()))?;
                    let (path, data) = save(camera, number, &tests)?;
                    std::fs::remove_file(&path).with_context(|| format!("remove {}", path.display()))?;
                    let _ = std::fs::remove_dir(&tests);
                    measure(data, true);
                } else {
                    let (path, data) = save(camera, number, to)?;
                    tell(Told::Taken(path));
                    measure(data, false);
                }
                if expected.is_some() {
                    tell(Told::Shooting(false));
                }
            }
            if since.is_some_and(|(s, _)| s.elapsed() > COMES) {
                since = None;
                tell(Told::Shooting(false));
                tell(Told::Trouble("the camera released, but no picture came".into()));
            }
            looked = Instant::now();
        }
        while let Ok((test, l)) = levels.try_recv() {
            match l {
                Ok(l) => tell(Told::Levels(l)),
                Err(e) if test => tell(Told::Trouble(format!("the picture cannot be measured: {e:#}"))),
                // Its import tells what is wrong with it.
                Err(_) => {}
            }
        }
        if changed || told.elapsed() > STATE {
            tell(Told::State(state(camera)?));
            told = Instant::now();
        }
        if live {
            match camera.seen() {
                Ok(v) => {
                    if let Some(s) = v.and_then(|v| print.of(&v)) {
                        tell(Told::Seen(s));
                    }
                }
                Err(Error::Refused { code, .. }) if code == LIVE_VIEW_OFF => {
                    // It ends by itself after a while, or by its button: once again.
                    camera.live_view(false).ok();
                    live = refused(camera.live_view(true), tell)?.is_some();
                }
                // None yet.
                Err(Error::Refused { .. }) => {}
                Err(e) => return Err(e.into()),
            }
        }
        std::thread::sleep(VIEW.saturating_sub(round.elapsed()));
    }
    Ok(())
}

/// The picture `number` written to `to`: its file and what is in it.
fn save(camera: &mut dyn Tethered, number: u32, to: &Path) -> Result<(PathBuf, Vec<u8>)> {
    let p = camera.fetch(number)?;
    let path = free_name(to, &p.info);
    keep(camera, number, &path, &p.data)?;
    Ok((path, p.data))
}

/// Write the picture `number`, `data`, to `path`; read again and the same, the camera may
/// free its place.
fn keep(camera: &mut dyn Tethered, number: u32, path: &Path, data: &[u8]) -> Result<()> {
    write_with(path, Durable::Disk, |w| Ok(w.write_all(data)?))?;
    if std::fs::read(path).with_context(|| format!("read {}", path.display()))? != data {
        bail!("{}: not what the camera sent", path.display());
    }
    match camera.saved(number) {
        // Kept there: no harm to the file.
        Ok(_) | Err(Error::Refused { .. }) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Search the focus on the grain of the middle, the live view shown meanwhile; then `wide`
/// is magnified again.
fn find_focus(camera: &mut dyn Tethered, wide: Option<u32>, print: &mut Print, r: &dyn Report, tell: &mut dyn FnMut(Told)) -> std::result::Result<Found, Error> {
    /// The live view follows the lens after this; then so many are looked at.
    const SETTLES: Duration = Duration::from_millis(150);
    const NEXT: Duration = Duration::from_millis(35);
    const VIEWS: usize = 4;
    const PIXELS: u32 = 640;
    camera.magnify(Some(PIXELS))?;
    let mut failed = None;
    let at_the_end = std::cell::Cell::new(false);
    let mut go = |camera: &mut dyn Tethered, steps: i32| -> std::result::Result<Option<f32>, Error> {
        if r.cancelled() {
            return Ok(None);
        }
        at_the_end.set(!camera.move_focus(steps)?);
        std::thread::sleep(SETTLES);
        let mut all = Vec::new();
        for _ in 0..3 * VIEWS {
            std::thread::sleep(NEXT);
            if let Some(s) = camera.seen()?.and_then(|v| print.of(&v)) {
                all.push(s.sharpness);
                tell(Told::Seen(s));
            }
            if all.len() == VIEWS {
                break;
            }
        }
        if all.is_empty() {
            return Err(Error::Protocol("no picture in the live view".into()));
        }
        Ok(Some(all.iter().sum::<f32>() / all.len() as f32))
    };
    let mut go = |camera: &mut dyn Tethered, steps: i32| go(camera, steps).map_err(|e| {
        failed = Some(e);
        anyhow::anyhow!("the search failed")
    });
    let mut found = focus::search(&mut |steps| go(camera, steps));
    if matches!(found, Ok(Found::Nothing | Found::Lost)) {
        // Far from it: the camera's own brings it near; without one, all the lens' travel is seen.
        found = match camera.autofocus() {
            Ok(()) => focus::search(&mut |steps| go(camera, steps)),
            Err(Error::Refused { code: UNKNOWN, .. }) => match focus::sweep(&mut |steps| go(camera, steps), &at_the_end) {
                Ok(None) => focus::search(&mut |steps| go(camera, steps)),
                Ok(Some(f)) => Ok(f),
                Err(e) => Err(e),
            },
            Err(_) => found,
        };
    }
    let back = camera.magnify(wide);
    match (found, failed) {
        (Ok(found), _) => back.map(|()| found),
        (Err(_), Some(e)) => Err(e),
        (Err(e), None) => Err(Error::Protocol(e.to_string())),
    }
}

/// What it says of an operation it does not have.
const UNKNOWN: u16 = 0x2005;
/// What the camera says once its live view is off.
const LIVE_VIEW_OFF: u16 = 0xA00B;

/// A refusal is told and the session goes on; anything else ends it.
fn refused<T>(result: std::result::Result<T, Error>, tell: &mut dyn FnMut(Told)) -> Result<Option<T>> {
    match result {
        Ok(v) => Ok(Some(v)),
        Err(e @ Error::Refused { .. }) => {
            tell(Told::Trouble(e.to_string()));
            Ok(None)
        }
        Err(e) => Err(e.into()),
    }
}

fn state(camera: &mut dyn Tethered) -> Result<State> {
    let dials = [Dial::Aperture, Dial::Shutter, Dial::Iso].into_iter().map(|d| Ok((d, camera.choices(d)?))).collect::<Result<_>>()?;
    let battery = camera.settings()?.into_iter().find(|s| s.name == "battery").map(|s| s.value).unwrap_or_default();
    Ok(State { model: camera.info().model.clone(), battery, dials })
}

/// The live view made a picture to show, positive or as it is.
struct Print {
    positive: bool,
    /// What each channel's values become, by the last whole view: a part magnified has not
    /// the film's base nor its densest parts.
    tones: Option<[[u8; 256]; 3]>,
}

impl Print {
    /// None: a view that does not read, the next one will.
    fn of(&mut self, v: &View) -> Option<Seen> {
        let (width, height, rgb) = crate::import::small_jpeg(&v.jpeg)?;
        let (height, mut rgb) = without_bars(width, height, rgb, v.shown);
        let sharpness = sharpness(&rgb, width, height);
        if v.shown == v.whole || self.tones.is_none() {
            self.tones = Some(tones(&rgb));
        }
        if let Some(t) = self.tones.as_ref().filter(|_| self.positive) {
            rgb.as_chunks_mut::<3>().0.iter_mut().for_each(|p| (0..3).for_each(|c| p[c] = t[c][usize::from(p[c])]));
        }
        Some(Seen { width, height, rgb, shown: v.shown.0, whole: v.whole.0, sharpness })
    }
}

/// The rows of a view that show the picture, `shown` its size: a Fujifilm's is between two
/// black bars, which are not the film's densest parts.
fn without_bars(width: usize, height: usize, mut rgb: Vec<u8>, shown: (u32, u32)) -> (usize, Vec<u8>) {
    let of = (width as f64 * f64::from(shown.1) / f64::from(shown.0.max(1))).round() as usize;
    if of == 0 || of * 100 > height * 97 {
        return (height, rgb);
    }
    // Two rows less at each end: the JPEG blurs the bars into them.
    let (from, rows) = ((height - of) / 2 + 2, of.saturating_sub(4).max(1));
    rgb.drain(..from * width * 3);
    rgb.truncate(rows * width * 3);
    (rows, rgb)
}

/// The curves that turn a negative seen by the camera (encoded for a screen) into a
/// positive: densities above the film's base, each channel's from its clearest to its
/// densest values. To frame and focus, not to judge the colors.
fn tones(rgb: &[u8]) -> [[u8; 256]; 3] {
    let count = (rgb.len() / 3).max(1);
    std::array::from_fn(|c| {
        let mut n = [0usize; 256];
        rgb.iter().skip(c).step_by(3).for_each(|&v| n[usize::from(v)] += 1);
        let at = |share: f64| {
            let mut sum = 0;
            n.iter().position(|&k| {
                sum += k;
                sum as f64 >= share * count as f64
            }).unwrap_or(255)
        };
        // Densities are straight enough in the logarithm of the encoded values.
        let log = |v: usize| (v.max(1) as f32).ln();
        let (dense, clear) = (log(at(0.005)), log(at(0.995)));
        let range = (clear - dense).max(0.1);
        std::array::from_fn(|v| (((clear - log(v)) / range).clamp(0.0, 1.0) * 255.0).round() as u8)
    })
}

/// The energy of the differences between neighbours, whatever the light.
fn sharpness(rgb: &[u8], w: usize, h: usize) -> f32 {
    // The green channel, its middle: the corners of a lens are softer.
    let at = |x: usize, y: usize| f64::from(rgb[(y * w + x) * 3 + 1]);
    let (mut sum, mut squares, mut n) = (0.0, 0.0, 0.0f64);
    for y in h / 5..(h * 4 / 5).min(h.saturating_sub(2)) {
        for x in w / 5..(w * 4 / 5).min(w.saturating_sub(2)) {
            // Two pixels apart: less of the noise.
            let (v, dx, dy) = (at(x, y), at(x + 2, y) - at(x, y), at(x, y + 2) - at(x, y));
            sum += v;
            squares += dx * dx + dy * dy;
            n += 1.0;
        }
    }
    let mean = sum / n.max(1.0);
    if mean < 1.0 { 0.0 } else { ((squares / n).sqrt() / mean) as f32 }
}

/// The value of `all` nearest to `to`, in stops.
fn nearest(dial: Dial, all: &[u32], to: f64) -> Option<u32> {
    let far = |v: u32| dial.number(v).map(|n| (n / to).log2().abs());
    all.iter().copied().filter(|&v| far(v).is_some()).min_by(|&a, &b| far(a).unwrap().total_cmp(&far(b).unwrap()))
}

/// Move the focus and write what the lens sees.
fn focus(camera: &mut dyn Tethered, t: &Trial, r: &dyn Report) -> Result<()> {
    camera.live_view(true)?;
    camera.magnify(t.magnify)?;
    let look = |camera: &mut dyn Tethered, end: &str| -> Result<()> {
        let Some(path) = &t.seen else { return Ok(()) };
        // The first ones may be from before.
        for _ in 0..5 {
            camera.seen()?;
            std::thread::sleep(PAUSE);
        }
        let path = path.with_extension(format!("{end}jpg"));
        std::fs::write(&path, camera.seen()?.context("no picture in the live view")?.jpeg).with_context(|| format!("write {}", path.display()))?;
        r.line(format!("  {}: what the lens sees", path.display()));
        Ok(())
    };
    if let Some(steps) = t.focus {
        look(camera, "before.")?;
        let whole = camera.move_focus(steps)?;
        r.line(format!("  focus moved by {steps} steps{}", if whole { "" } else { ", to the end of its travel" }));
    }
    look(camera, "")?;
    Ok(camera.live_view(false)?)
}

/// Write the pictures that come within `limit`, or until none does for `quiet` after one.
/// How many came.
fn receive(camera: &mut dyn Tethered, dir: &Path, limit: Duration, quiet: Option<Duration>, r: &dyn Report) -> Result<usize> {
    let (began, mut last, mut count) = (Instant::now(), None::<Instant>, 0);
    while !r.cancelled() && began.elapsed() < limit && !last.zip(quiet).is_some_and(|(l, q)| l.elapsed() > q) {
        for number in camera.arrived()? {
            let t = Instant::now();
            let p = camera.fetch(number)?;
            let took = t.elapsed().as_secs_f64();
            let path = free_name(dir, &p.info);
            keep(camera, number, &path, &p.data)?;
            let mb = p.data.len() as f64 / 1e6;
            r.line(format!("  {}: {mb:.1} MB in {took:.1} s ({:.0} MB/s)", path.display(), mb / took.max(1e-6)));
            (last, count) = (Some(Instant::now()), count + 1);
        }
        std::thread::sleep(PAUSE);
    }
    Ok(count)
}

/// A name of its own in `dir`: when the picture was taken, then its name in the camera,
/// which begins again with each session. Both come from the camera: letters and digits only.
fn free_name(dir: &Path, i: &ObjectInfo) -> PathBuf {
    let clean = |s: &str| s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(40).collect::<String>();
    let (stem, ext) = i.name.rsplit_once('.').unwrap_or((&i.name, "bin"));
    let parts = [clean(&i.taken), clean(stem)];
    let stem = parts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join("-");
    let stem = if stem.is_empty() { "picture".to_string() } else { stem };
    let ext = clean(ext);
    let named = |n: u32| dir.join(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem}-{n}.{ext}") });
    (1..).map(named).find(|p| !p.exists()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A film's picture as a camera sees it, sharp or not.
    fn seen_through(blur: usize) -> Vec<u8> {
        let v = |x: usize| if (x / 8).is_multiple_of(2) { 40.0 } else { 200.0 };
        (0..60 * 80).flat_map(|i| {
            let x = i % 80;
            let v = (0..=blur).map(|d| v(x + d)).sum::<f64>() / (blur + 1) as f64;
            [v as u8, (v * 0.7) as u8, (v * 0.4) as u8]
        }).collect()
    }

    #[test]
    fn the_live_view_as_a_positive() {
        let rgb = seen_through(0);
        let t = tones(&rgb);
        // The base black, the densest white, in each channel: the orange mask is gone.
        for (c, share) in [1.0, 0.7, 0.4].into_iter().enumerate() {
            assert_eq!((t[c][(200.0 * share) as usize], t[c][(40.0 * share) as usize]), (0, 255));
            assert!(t[c].windows(2).all(|w| w[0] >= w[1]));
        }
        // All of one value: no division by nothing.
        assert_eq!(tones(&[7; 300])[0][7], 0);
    }

    #[test]
    fn sharper_is_more() {
        let of = |blur| sharpness(&seen_through(blur), 80, 60);
        assert!(of(0) > of(2) && of(2) > of(5) && of(5) > 0.0);
        // Not a matter of light.
        let dim: Vec<u8> = seen_through(0).iter().map(|v| v / 2).collect();
        assert!((sharpness(&dim, 80, 60) / of(0) - 1.0).abs() < 0.03);
        assert_eq!(sharpness(&[0; 12], 2, 2), 0.0);
    }

    struct Quiet(std::sync::atomic::AtomicBool);

    impl Report for Quiet {
        fn event(&self, _: crate::progress::Event<'_>) {}
        fn cancelled(&self) -> bool {
            self.0.load(std::sync::atomic::Ordering::Relaxed)
        }
    }

    #[test]
    fn a_camera_driven() {
        use plenka_drivers::ptp::simulator::Camera;
        let d = crate::testutil::tmp_dir("camera-driven");
        let room = waiting_room(&d);
        let (ask, asked) = std::sync::mpsc::channel();
        for what in [Do::Set(Dial::Shutter, 1 << 16 | 60), Do::Focus(5000), Do::Set(Dial::Aperture, 800), Do::Shoot] {
            ask.send(what).unwrap();
        }
        let r = Quiet(false.into());
        let (mut taken, mut last, mut end, mut shooting) = (Vec::new(), State::default(), false, Vec::new());
        drive(Camera::with(|c| c.files = vec![("NEF", b"raw".to_vec()), ("JPG", vec![1])]), &room, &asked, true, &r, &mut |t| match t {
            Told::Taken(p) => {
                taken.push(p);
                r.0.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            Told::State(s) => last = s,
            Told::AtTheEnd => end = true,
            Told::Shooting(on) => shooting.push(on),
            Told::Trouble(e) => panic!("{e}"),
            _ => {}
        }).unwrap();
        assert_eq!(left_there(&d), taken);
        assert_eq!((taken.len(), std::fs::read(&taken[0]).unwrap()), (1, b"raw".to_vec()));
        assert_eq!((last.model.as_str(), last.battery.as_str(), end), ("D750", "80%", true));
        assert_eq!(last.dials.iter().map(|(_, c)| c.now).collect::<Vec<_>>(), [800, 1 << 16 | 60, 100]);
        assert_eq!(shooting, [true, false]);
    }

    #[test]
    fn black_bars_are_left_out() {
        let rgb: Vec<u8> = (0..480).flat_map(|y| [if (27..453).contains(&y) { 90 } else { 0 }; 640 * 3]).collect();
        let (rows, kept) = without_bars(640, 480, rgb.clone(), (6240, 4160));
        assert_eq!((rows, kept.len()), (423, 423 * 640 * 3));
        assert!(kept.iter().all(|&v| v == 90));
        // A Nikon's, magnified or not.
        assert_eq!(without_bars(640, 480, rgb.clone(), (640, 480)).0, 480);
        assert_eq!(without_bars(640, 424, rgb[..640 * 424 * 3].to_vec(), (6016, 4016)).0, 424);
        assert_eq!(without_bars(2, 2, vec![0; 12], (0, 0)).0, 2);
    }

    /// Its own pictures deleted there once they are here, a test too; the one it had is imported
    /// and stays.
    #[test]
    fn a_fujifilm_driven() {
        use plenka_drivers::ptp::simulator::FujiCamera;
        let d = crate::testutil::tmp_dir("camera-fuji");
        let (ask, asked) = std::sync::mpsc::channel();
        for what in [Do::Set(Dial::Aperture, 800), Do::Focus(5000), Do::Test, Do::Shoot] {
            ask.send(what).unwrap();
        }
        let r = Quiet(false.into());
        let (mut taken, mut trouble, mut end, mut shot, mut again) = (Vec::new(), Vec::new(), false, 0, false);
        let mut camera = FujiCamera::with(|c| c.file = b"raw".to_vec());
        camera.press();
        let closed = drive(camera, &d, &asked, true, &r, &mut |t| match t {
            Told::Taken(p) => taken.push(p),
            Told::AtTheEnd => end = true,
            Told::Shooting(false) => {
                shot += 1;
                // The one asked while the test was taken is not kept for later.
                if !std::mem::replace(&mut again, true) {
                    ask.send(Do::Shoot).unwrap();
                } else {
                    r.0.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Told::Trouble(e) => trouble.push(e),
            _ => {}
        });
        assert_eq!((taken.len(), shot, end), (2, 2, true));
        assert!(trouble.iter().all(|t| t.contains("cannot be measured")), "{trouble:?}");
        assert!(!d.join(TESTS).exists());
        // The picture it had holds its priority back.
        assert!(closed.unwrap_err().to_string().contains("busy"));
    }

    /// The session on the camera plugged in: its focus searched, its exposure tested;
    /// `PLENKA_CAMERA_OUT`: where what it gives goes.
    #[test]
    #[ignore]
    fn the_camera_plugged_in() {
        let Some(out) = std::env::var_os("PLENKA_CAMERA_OUT").map(PathBuf::from) else { return };
        let (ask, asked) = std::sync::mpsc::channel();
        let r = Quiet(false.into());
        let (began, mut views, mut step, mut left, mut now_on) = (Instant::now(), 0, 0, 5, State::default());
        // The speed it proposes set after each test, until one is well exposed.
        let plan = [(1.0, Do::Magnify(Some(640))), (1.5, Do::Focus(150)), (2.0, Do::Magnify(None)), (2.5, Do::Search), (3.0, Do::Test)];
        drive(connect().unwrap(), &out, &asked, false, &r, &mut |t| {
            let now = began.elapsed().as_secs_f64();
            if let Some((_, what)) = plan.get(step).filter(|p| now > p.0) {
                println!("{now:.1} s: {what:?}");
                ask.send(what.clone()).unwrap();
                step += 1;
            }
            match t {
                Told::Seen(s) => {
                    views += 1;
                    if views % 150 == 0 {
                        println!("{now:.1} s: view {views}, {} x {}, {} of {}, sharpness {:.4}", s.width, s.height, s.shown, s.whole, s.sharpness);
                    }
                }
                Told::State(s) => now_on = s,
                Told::Shooting(on) => println!("{now:.1} s: shooting {on}"),
                Told::Taken(p) => println!("{now:.1} s: {}", p.display()),
                Told::Levels(l) => {
                    let stops = |s: &Vec<f32>| s.chunks(PARTS).map(|p| (p.iter().sum::<f32>() * 100.0).round()).collect::<Vec<_>>();
                    println!("{now:.1} s: clear {}, burnt {}, {:?}, {:?} {:?}", l.clear, l.burnt, l.verdict(0.0), l.exposure, l.spread.each_ref().map(stops));
                    left -= 1;
                    match l.better(&now_on) {
                        Some(v) if left > 0 => {
                            println!("  now {}", Dial::Shutter.told(v));
                            ask.send(Do::Set(Dial::Shutter, v)).unwrap();
                            ask.send(Do::Test).unwrap();
                        }
                        _ => left = 0,
                    }
                }
                Told::Searching => println!("{now:.1} s: searching"),
                Told::Searched(f) => println!("{now:.1} s: {f:?}"),
                Told::AtTheEnd => println!("{now:.1} s: end of travel"),
                Told::Trouble(e) => println!("{now:.1} s: {e}"),
            }
            if left == 0 || now > 60.0 {
                r.0.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }).unwrap();
    }

    /// A test is measured, not kept; one of the button before it is.
    #[test]
    fn a_test_does_not_join_the_roll() {
        use plenka_drivers::ptp::simulator::Camera;
        let d = crate::testutil::tmp_dir("camera-test");
        let (ask, asked) = std::sync::mpsc::channel();
        ask.send(Do::Test).unwrap();
        let (r, mut taken, mut trouble) = (Quiet(false.into()), 0, Vec::new());
        drive(Camera::with(|c| {
            c.media = 1;
            c.files = vec![("NEF", b"not one".to_vec())];
            c.press();
        }), &d, &asked, true, &r, &mut |t| match t {
            Told::Taken(_) => taken += 1,
            Told::Trouble(e) => {
                trouble.push(e);
                r.0.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            _ => {}
        }).unwrap();
        assert_eq!((taken, std::fs::read_dir(&*d).unwrap().count()), (1, 1));
        assert!(trouble.len() == 1 && trouble[0].contains("cannot be measured"), "{trouble:?}");
    }

    #[test]
    fn stopped_it_waits_for_the_picture_taken() {
        use plenka_drivers::ptp::simulator::Camera;
        let d = crate::testutil::tmp_dir("camera-stopped");
        let (ask, asked) = std::sync::mpsc::channel();
        ask.send(Do::Shoot).unwrap();
        drop(ask);
        let (r, mut taken) = (Quiet(false.into()), 0);
        drive(Camera::default(), &d, &asked, true, &r, &mut |t| match t {
            Told::Shooting(true) => r.0.store(true, std::sync::atomic::Ordering::Relaxed),
            Told::Taken(_) => taken += 1,
            _ => {}
        }).unwrap();
        assert_eq!(taken, 1);
    }

    #[test]
    fn a_refusal_does_not_end_the_session() {
        use plenka_drivers::ptp::simulator::Camera;
        let d = crate::testutil::tmp_dir("camera-refusal");
        let (ask, asked) = std::sync::mpsc::channel();
        ask.send(Do::Search).unwrap();
        ask.send(Do::Set(Dial::Iso, 200)).unwrap();
        drop(ask);
        let (mut trouble, mut states) = (Vec::new(), 0);
        drive(Camera::with(|c| c.refuse = Some((0x9204, 0xA004))), &d, &asked, false, &Quiet(false.into()), &mut |t| match t {
            Told::Trouble(e) => trouble.push(e),
            Told::State(_) => states += 1,
            _ => {}
        }).unwrap();
        assert_eq!(trouble.len(), 1);
        assert!(trouble[0].contains("moving the focus"), "{trouble:?}");
        assert!(states >= 1);
    }

    #[test]
    fn values_asked_find_the_camera_s() {
        assert_eq!((parse_time("1/4"), parse_time("0.5"), parse_time("2")), (Ok(0.25), Ok(0.5), Ok(2.0)));
        assert!(["", "0", "1/0", "-1", "f/8", "inf"].iter().all(|s| parse_time(s).is_err()));
        let times = [1 << 16 | 60, 1 << 16 | 40, 10 << 16 | 25, 0xFFFF_FFFF];
        assert_eq!(nearest(Dial::Shutter, &times, 1.0 / 50.0), Some(1 << 16 | 60));
        assert_eq!(nearest(Dial::Shutter, &times, 30.0), Some(10 << 16 | 25), "never bulb");
        assert_eq!(nearest(Dial::Aperture, &[320, 800], 8.0), Some(800));
        assert_eq!(nearest(Dial::Iso, &[], 100.0), None);
    }

    #[test]
    fn pictures_have_names_of_their_own() {
        let d = crate::testutil::tmp_dir("camera-names");
        let i = |name: &str, taken: &str| ObjectInfo { size: 1, name: name.into(), taken: taken.into() };
        let one = i("capt0000.nef", "20261229T184502");
        let p = free_name(&d, &one);
        assert_eq!(p, d.join("20261229T184502-capt0000.nef"));
        std::fs::write(&p, "x").unwrap();
        assert_eq!(free_name(&d, &one), d.join("20261229T184502-capt0000-2.nef"));
        // Never out of the folder.
        assert_eq!(free_name(&d, &i("../../a b.n/ef", "")), d.join("ab.nef"));
        assert_eq!(free_name(&d, &i("", "")), d.join("picture.bin"));
    }
}
