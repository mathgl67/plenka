// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A camera connected by USB (Nikon's or Fujifilm's, `plenka_drivers::ptp`): its pictures written to a
//! folder as they come. `trial` is `plenka dev camera`; `drive`, what the interface's Scan
//! screen has: live view, focus, exposure, release.

use crate::atomic::{write_with, Durable};
use crate::progress::Report;
use anyhow::{bail, ensure, Context, Result};
use plenka_drivers::ptp::{self, find_cameras, Bus, Choices, Dial, Error, ObjectInfo, Tethered, UsbBus};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

mod exposure;
mod focus;
mod trial;
mod view;

pub use exposure::{Levels, Verdict, AIM, PARTS, STOPS, WELL};
pub use focus::Found;
pub use trial::{parse_time, trial, Trial};
pub use view::Seen;
use view::Print;

const NOT_DRIVEN: &str = "this camera cannot be driven: it is not one of the Nikon or Fujifilm ones that can, or its USB mode is another (a Fujifilm: USB tether shooting)";

/// The longest a picture takes to come once the shutter is released.
const COMES: Duration = Duration::from_secs(15);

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
/// is there no longer once it is a scan: never a link, which would have the pictures of
/// another folder, or the roll's own scans, imported and removed.
pub fn waiting_room(dir: &Path) -> Result<PathBuf> {
    let hidden = dir.join(".plenka");
    let room = hidden.join("camera");
    for p in [&hidden, &room] {
        ensure!(!p.is_symlink(), "{}: a link, not a folder of the roll: remove it", p.display());
    }
    Ok(room)
}

/// The folder there of the pictures taken for their exposure alone: removed once read.
const TESTS: &str = "tests";

/// The pictures that a session cut short left in the waiting room `room`.
pub fn left_there(room: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(room).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).collect();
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
    let mut print = Print::new(positive);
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
    /// The live view follows the lens after this; then so many are looked at. The tests'
    /// has no lens to wait for.
    const SETTLES: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 150 });
    const NEXT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 35 });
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
            // The search alone fails: the session goes on.
            return Err(Error::Refused { what: "focusing", code: LIVE_VIEW_OFF });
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

/// The value of `all` nearest to `to`, in stops.
fn nearest(dial: Dial, all: &[u32], to: f64) -> Option<u32> {
    let far = |v: u32| dial.number(v).map(|n| (n / to).log2().abs());
    all.iter().copied().filter(|&v| far(v).is_some()).min_by(|&a, &b| far(a).unwrap().total_cmp(&far(b).unwrap()))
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
mod tests;
