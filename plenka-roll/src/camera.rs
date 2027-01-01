// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A camera connected by USB (`plenka_drivers::ptp`): its pictures written to a
//! folder as they come. `trial` is `plenka dev camera`; `drive`, what the interface's Scan
//! screen has: live view, focus, exposure, release.

use crate::atomic::{write_with, Durable};
use crate::progress::Report;
use anyhow::{bail, ensure, Context, Result};
use plenka_drivers::ptp::{self, find_cameras, Abilities, Bus, Choices, Dial, Error, ObjectInfo, Picture, Steps, Tethered, UsbBus};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

mod aim;
mod exposure;
mod focus;
mod tilt;
mod trial;
mod view;

pub use aim::Exposed;
pub use exposure::{step, Levels, Verdict, AIM, PARTS, STOPS, WELL};
pub use focus::Found;
pub use tilt::{Compared, Tilt};
pub use trial::{parse_time, trial, Trial};
pub use view::Seen;
use view::Print;

const NOT_DRIVEN: &str = "this camera cannot be driven: its model has not what plenka needs, or its USB mode is another (a Fujifilm: USB tether shooting; a Sony: PC Remote)";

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
    /// The film's sides compared, whether it is parallel to the sensor ([`Told::Compared`]);
    /// then the focus searched, the lens having moved.
    Compare,
    Magnify(Option<u32>),
    /// The live view as the film's positive.
    Positive(bool),
    Shoot,
    /// A picture taken for its [`Levels`] alone, then dropped.
    Test,
    /// The shutter speed searched that exposes the film well, by such pictures; then
    /// [`Told::Exposed`].
    Expose,
    /// That search given up, or the focus', or the comparison.
    Enough,
}

/// The camera as it is now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub model: String,
    pub battery: String,
    /// Its exposure mode (`M`), and the one it had before plenka took the exposure over.
    pub mode: String,
    pub was: String,
    /// It changes the ISO by itself, and could not be kept from it.
    pub auto_iso: bool,
    pub dials: Vec<(Dial, Choices)>,
    /// What it lets do from here.
    pub can: Abilities,
}

/// What a camera driven tells.
pub enum Told {
    State(State),
    Seen(Seen),
    /// The shutter is released, or the picture on its way.
    Shooting(bool),
    /// A picture is in this file.
    Taken(PathBuf),
    /// How the last picture is exposed; `test`: one taken for that alone.
    Levels { levels: Levels, test: bool },
    /// The exposure's search is over.
    Exposed(Exposed),
    /// The focus is being searched.
    Searching,
    Searched(Found),
    /// The film's sides are compared; the focus is searched next.
    Compared(Compared),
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

/// The camera connected; one with a driver first, a phone may be charging beside it.
pub fn connect() -> Result<Box<dyn Bus + Send>> {
    let found = find_cameras()?;
    let (ours, others): (Vec<_>, Vec<_>) = found.iter().partition(|d| ptp::has_driver(d.vendor_id()));
    match (&ours[..], &others[..]) {
        ([], []) => bail!("no camera found: is it on, its USB cable in, and its USB mode not that of a card reader?"),
        ([info], _) | ([], [info]) => Ok(Box::new(UsbBus::open(info)?)),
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
    let was = setting(&camera.settings()?, "mode");
    camera.take_control()?;
    let (measured, levels) = std::sync::mpsc::channel();
    let mut s = Session { camera, to, r, tell, was, print: Print::new(positive), wide: None, live: false, near: false, changed: true, since: None, waiting: VecDeque::new(), asked, later: Default::default(), measured, tests: 0, shutter: None, aiming: None };
    s.state()?;
    // Without live view (its battery low, too warm), it still takes pictures.
    s.live = s.camera.abilities().live_view && refused(s.camera.live_view(true), s.tell)?.is_some();
    let _awake = crate::awake::keep();
    let (mut told, mut looked) = (Instant::now(), Instant::now());
    // Stopped, it waits for the picture just taken.
    while !r.cancelled() || s.expects() {
        let round = Instant::now();
        loop {
            let next = s.later.borrow_mut().pop_front();
            match next.map_or_else(|| asked.try_recv(), Ok) {
                Ok(what) => s.obey(what)?,
                Err(TryRecvError::Disconnected) if !s.expects() => return Ok(()),
                Err(_) => break,
            }
        }
        if looked.elapsed() > PICTURES {
            s.pictures()?;
            looked = Instant::now();
        }
        while let Ok((test, l)) = levels.try_recv() {
            // One of before says nothing to the exposure's search.
            let last = test == Some(s.tests);
            let test = test.is_some();
            match l {
                Ok(levels) => {
                    (s.tell)(Told::Levels { levels: levels.clone(), test });
                    // Stopped, no other picture is taken for it.
                    if last && !r.cancelled() {
                        s.aim(&levels)?;
                    }
                }
                Err(e) if test => {
                    (s.tell)(Told::Trouble(format!("the picture cannot be measured: {e:#}")));
                    if last {
                        s.give_up();
                    }
                }
                // Its import tells what is wrong with it.
                Err(_) => {}
            }
        }
        s.put_back()?;
        if s.changed || told.elapsed() > STATE {
            s.state()?;
            told = Instant::now();
        }
        if s.live {
            s.view()?;
        }
        std::thread::sleep(VIEW.saturating_sub(round.elapsed()));
    }
    Ok(())
}

/// A picture the camera holds, not here yet.
struct Waiting {
    number: u32,
    /// Asked from here, not by its button; a test.
    asked: bool,
    test: bool,
    since: Instant,
}

/// A camera driven, between two rounds of [`session`].
struct Session<'a> {
    camera: &'a mut dyn Tethered,
    to: &'a Path,
    r: &'a dyn Report,
    tell: &'a mut dyn FnMut(Told),
    /// Its mode before the session.
    was: String,
    print: Print,
    /// What is magnified.
    wide: Option<u32>,
    live: bool,
    /// The focus was searched, or set by hand: the camera's own, which may take the lens away,
    /// no longer comes first.
    near: bool,
    /// Its state is to be told.
    changed: bool,
    /// When the shutter was released from here, for a test or not: its picture is to come.
    since: Option<(Instant, bool)>,
    waiting: VecDeque<Waiting>,
    asked: &'a Receiver<Do>,
    /// What was asked while the lens was moving: done after.
    later: RefCell<VecDeque<Do>>,
    /// Pictures are measured apart, a test with its number: the live view goes on.
    measured: Sender<(Option<usize>, Result<Levels>)>,
    /// The tests released.
    tests: usize,
    /// The speeds, as last told.
    shutter: Option<Choices>,
    aiming: Option<Aiming>,
}

/// The exposure being searched.
struct Aiming {
    search: aim::Search,
    /// The speeds, on the one of the last picture.
    shutter: Choices,
    /// The speed of before.
    from: u32,
    /// Given up: the speed is put back once no picture is to come.
    over: bool,
}

impl Session<'_> {
    /// Whether a picture is still to come here.
    fn expects(&self) -> bool {
        self.since.is_some() || !self.waiting.is_empty()
    }

    fn obey(&mut self, what: Do) -> Result<()> {
        let (r, asked, later) = (self.r, self.asked, &self.later);
        // While the lens goes through the focus.
        let stop = || r.cancelled() || asked.try_iter().any(|what| {
            let enough = what == Do::Enough;
            if !enough {
                later.borrow_mut().push_back(what);
            }
            enough
        });
        match what {
            Do::Set(dial, v) => {
                refused(self.camera.set(dial, v), self.tell)?;
                self.changed = true;
            }
            Do::Focus(steps) => {
                self.near = true;
                if refused(self.camera.move_focus(steps), self.tell)? == Some(false) {
                    (self.tell)(Told::AtTheEnd);
                }
            }
            Do::Search => {
                (self.tell)(Told::Searching);
                let near = self.near;
                let found = refused(find_focus(self.camera, near, self.wide, &mut self.print, &stop, self.tell), self.tell)?;
                // Stopped, the camera may not have had the time to focus.
                self.near = near || found != Some(Found::Stopped);
                (self.tell)(Told::Searched(found.unwrap_or(Found::Lost)));
            }
            Do::Compare => {
                (self.tell)(Told::Searching);
                let compared = refused(compare_sides(self.camera, &mut self.print, &stop, self.tell), self.tell)?;
                (self.tell)(Told::Compared(compared.unwrap_or(Compared::Stopped)));
                // Refused, the search would be too.
                let found = match compared {
                    Some(Compared::Sides(_) | Compared::Nothing) => refused(find_focus(self.camera, true, self.wide, &mut self.print, &stop, self.tell), self.tell)?.unwrap_or(Found::Lost),
                    _ => {
                        refused(self.camera.magnify(self.wide), self.tell)?;
                        Found::Stopped
                    }
                };
                (self.tell)(Told::Searched(found));
            }
            Do::Magnify(to) => {
                self.wide = to;
                refused(self.camera.magnify(to), self.tell)?;
            }
            Do::Positive(on) => self.print.positive = on,
            // The search's own pictures come first.
            Do::Shoot | Do::Test if self.since.is_none() && self.aiming.is_none() => self.release(what == Do::Test)?,
            Do::Shoot | Do::Test => {}
            Do::Expose if self.since.is_none() && self.aiming.is_none() => match self.shutter.clone().filter(|c| c.free) {
                Some(shutter) => {
                    self.aiming = Some(Aiming { search: aim::Search::default(), from: shutter.now, shutter, over: false });
                    self.release(true)?;
                }
                None => (self.tell)(Told::Exposed(Exposed::Stopped)),
            },
            Do::Expose => {}
            Do::Enough => self.give_up(),
        }
        Ok(())
    }

    /// The shutter released, for a test or not.
    fn release(&mut self, test: bool) -> Result<()> {
        (self.tell)(Told::Shooting(true));
        self.tests += usize::from(test);
        // Those of its button before it are not the test.
        let shot = if test {
            self.camera.arrived().and_then(|before| {
                self.wait_for(before);
                self.camera.shoot()
            })
        } else {
            self.camera.shoot()
        };
        self.since = refused(shot, self.tell)?.map(|()| (Instant::now(), test));
        if self.since.is_none() {
            (self.tell)(Told::Shooting(false));
            if test {
                self.give_up();
            }
        }
        Ok(())
    }

    /// The exposure's search goes on after the picture measured `l`, if there is one.
    fn aim(&mut self, l: &Levels) -> Result<()> {
        let Some(a) = self.aiming.as_mut().filter(|a| !a.over) else { return Ok(()) };
        let next = a.search.next(l, &a.shutter);
        let (aim::Next::Test(v) | aim::Next::End(v, _)) = next;
        if v != a.shutter.now {
            if refused(self.camera.set(Dial::Shutter, v), self.tell)?.is_none() {
                self.give_up();
                return Ok(());
            }
            a.shutter.now = v;
            self.changed = true;
        }
        let aim::Next::End(_, how) = next else { return self.release(true) };
        self.state()?;
        if let Some(levels) = self.aiming.take().and_then(|a| a.search.judged_on()) {
            (self.tell)(Told::Levels { levels, test: true });
        }
        (self.tell)(Told::Exposed(how));
        Ok(())
    }

    fn give_up(&mut self) {
        if let Some(a) = &mut self.aiming {
            a.over = true;
        }
    }

    /// After a search given up, the speed of before.
    fn put_back(&mut self) -> Result<()> {
        if self.expects() {
            return Ok(());
        }
        if let Some(a) = self.aiming.take_if(|a| a.over) {
            if a.from != a.shutter.now {
                refused(self.camera.set(Dial::Shutter, a.from), self.tell)?;
                self.changed = true;
            }
            (self.tell)(Told::Exposed(Exposed::Stopped));
        }
        Ok(())
    }

    /// The pictures `numbers` are to be fetched; the first is the one asked from here, if any.
    fn wait_for(&mut self, numbers: Vec<u32>) {
        for number in numbers {
            let asked = self.since.take();
            self.waiting.push_back(Waiting { number, asked: asked.is_some(), test: asked.is_some_and(|a| a.1), since: Instant::now() });
        }
    }

    /// What is new in the camera, brought here.
    fn pictures(&mut self) -> Result<()> {
        match self.camera.arrived() {
            Ok(new) => self.wait_for(new),
            Err(e) if e.is_busy() => {}
            Err(e) => return Err(e.into()),
        }
        while let Some(w) = self.waiting.front() {
            match self.camera.fetch(w.number) {
                Ok(p) => {
                    let w = self.waiting.pop_front().expect("the one fetched");
                    self.came(&w, p)?;
                }
                // Told once only, its number is kept: asked again the next time.
                Err(e) if e.is_busy() && w.since.elapsed() < COMES => return Ok(()),
                Err(e) => {
                    let (asked, test) = (w.asked, w.test);
                    self.waiting.pop_front();
                    if test {
                        self.give_up();
                    }
                    refused::<()>(Err(e), self.tell)?;
                    if asked {
                        (self.tell)(Told::Shooting(false));
                    }
                }
            }
        }
        if self.since.is_some_and(|(s, _)| s.elapsed() > COMES) {
            if self.since.take().is_some_and(|s| s.1) {
                self.give_up();
            }
            (self.tell)(Told::Shooting(false));
            (self.tell)(Told::Trouble("the camera released, but no picture came".into()));
        }
        Ok(())
    }

    /// The picture `w` is `p`: kept, or measured alone.
    fn came(&mut self, w: &Waiting, p: Picture) -> Result<()> {
        if w.test {
            // Written all the same, for a camera that frees only what is safe.
            let tests = self.to.join(TESTS);
            std::fs::create_dir_all(&tests).with_context(|| format!("create {}", tests.display()))?;
            let path = save(self.camera, w.number, &p, &tests)?;
            std::fs::remove_file(&path).with_context(|| format!("remove {}", path.display()))?;
            let _ = std::fs::remove_dir(&tests);
        } else {
            let path = save(self.camera, w.number, &p, self.to)?;
            (self.tell)(Told::Taken(path));
        }
        let (measured, test) = (self.measured.clone(), w.test.then_some(self.tests));
        std::thread::spawn(move || measured.send((test, crate::import::levels(&p.data))));
        if w.asked {
            (self.tell)(Told::Shooting(false));
        }
        Ok(())
    }

    /// Its state told; asked again the next time while it is busy.
    fn state(&mut self) -> Result<()> {
        match state(self.camera) {
            Err(e) if e.is_busy() => self.changed = true,
            s => {
                self.changed = false;
                if let Some(s) = refused(s, self.tell)? {
                    self.shutter = s.dials.iter().find(|(d, _)| *d == Dial::Shutter).map(|(_, c)| c.clone());
                    (self.tell)(Told::State(State { was: self.was.clone(), ..s }));
                }
            }
        }
        Ok(())
    }

    fn view(&mut self) -> Result<()> {
        match self.camera.seen() {
            Ok(v) => {
                if let Some(s) = v.and_then(|v| self.print.of(&v)) {
                    (self.tell)(Told::Seen(s));
                }
            }
            Err(Error::Refused { code, .. }) if code == LIVE_VIEW_OFF => {
                // It ends by itself after a while, or by its button: once again.
                self.camera.live_view(false).ok();
                self.live = refused(self.camera.live_view(true), self.tell)?.is_some();
            }
            // None yet.
            Err(Error::Refused { .. }) => {}
            Err(e) => return Err(e.into()),
        }
        Ok(())
    }
}

/// The picture `number`, `p`, written to `to`: its file.
fn save(camera: &mut dyn Tethered, number: u32, p: &Picture, to: &Path) -> Result<PathBuf> {
    let path = free_name(to, &p.info);
    keep(camera, number, &path, &p.data)?;
    Ok(path)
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

/// The lens moved by `steps`, then what is seen: how sharp its middle is and its parts, over a
/// few views, shown meanwhile, and whether the lens was stopped by the end of its travel.
/// `whole`: only the views of the whole picture. None: stopped by `stop`.
fn look(camera: &mut dyn Tethered, steps: i32, whole: bool, print: &mut Print, stop: &dyn Fn() -> bool, tell: &mut dyn FnMut(Told)) -> std::result::Result<Option<(f32, tilt::Parts, bool)>, Error> {
    /// The live view follows the lens after this; then so many are looked at. The tests'
    /// has no lens to wait for.
    const SETTLES: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 150 });
    const NEXT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 35 });
    const VIEWS: usize = 4;
    if stop() {
        return Ok(None);
    }
    let end = !camera.move_focus(steps)?;
    std::thread::sleep(SETTLES);
    let (mut middle, mut parts, mut n) = (0.0, [0.0; 9], 0);
    for _ in 0..3 * VIEWS {
        std::thread::sleep(NEXT);
        if let Some(s) = camera.seen()?.and_then(|v| print.of(&v)) {
            if !whole || s.shown == s.whole {
                middle += s.sharpness;
                parts.iter_mut().zip(s.parts).for_each(|(sum, v)| *sum += v);
                n += 1;
            }
            tell(Told::Seen(s));
        }
        if n == VIEWS {
            break;
        }
    }
    if n == 0 {
        // The search alone fails: the session goes on.
        return Err(Error::Refused { what: "focusing", code: LIVE_VIEW_OFF });
    }
    Ok(Some((middle / n as f32, parts.map(|v| v / n as f32), end)))
}

/// Compare the film's sides on the whole picture, the live view shown meanwhile. The lens is
/// left near its best, the whole picture shown.
fn compare_sides(camera: &mut dyn Tethered, print: &mut Print, stop: &dyn Fn() -> bool, tell: &mut dyn FnMut(Told)) -> std::result::Result<Compared, Error> {
    let steps = steps(camera)?;
    if camera.abilities().magnifier {
        camera.magnify(None)?;
    }
    let mut failed = None;
    let compared = tilt::compare(&steps, &mut |steps| match look(camera, steps, true, print, stop, tell) {
        Ok(v) => Ok(v.map(|(_, parts, end)| (parts, end))),
        Err(e) => {
            failed = Some(e);
            bail!("the comparison failed")
        }
    });
    compared.map_err(|e| failed.unwrap_or_else(|| Error::Protocol(e.to_string())))
}

/// The moves that suit its lens; refused without a motor driven from here.
fn steps(camera: &dyn Tethered) -> std::result::Result<Steps, Error> {
    camera.abilities().focus.ok_or(Error::Refused { what: "focusing", code: UNKNOWN })
}

/// Search the focus on the grain of the middle, the live view shown meanwhile; then `wide`
/// is magnified again. The camera focuses first by itself, if it can, unless the lens is `near`
/// already: then only if nothing is sharp there.
fn find_focus(camera: &mut dyn Tethered, near: bool, wide: Option<u32>, print: &mut Print, stop: &dyn Fn() -> bool, tell: &mut dyn FnMut(Told)) -> std::result::Result<Found, Error> {
    const PIXELS: u32 = 640;
    let (steps, magnifier) = (steps(camera)?, camera.abilities().magnifier);
    if magnifier {
        camera.magnify(Some(PIXELS))?;
    }
    let mut failed = None;
    let at_the_end = std::cell::Cell::new(false);
    let mut go = |camera: &mut dyn Tethered, steps: i32| -> std::result::Result<Option<f32>, Error> {
        Ok(look(camera, steps, false, print, stop, tell)?.map(|(middle, _, end)| {
            at_the_end.set(end);
            middle
        }))
    };
    let mut go = |camera: &mut dyn Tethered, steps: i32| go(camera, steps).map_err(|e| {
        failed = Some(e);
        anyhow::anyhow!("the search failed")
    });
    // It could not, or has no such thing: the search tells.
    let brought = !near && match camera.autofocus() {
        Ok(()) => true,
        Err(Error::Refused { .. }) => false,
        Err(e) => return Err(e),
    };
    let mut found = focus::search(&steps, &mut |steps| go(camera, steps));
    if !brought && matches!(found, Ok(Found::Nothing | Found::Lost)) {
        // Far from it: the camera's own brings it near; without one, all the lens' travel is seen.
        found = match camera.autofocus() {
            Ok(()) => focus::search(&steps, &mut |steps| go(camera, steps)),
            Err(Error::Refused { code: UNKNOWN, .. }) => match focus::sweep(&steps, &mut |steps| go(camera, steps), &at_the_end) {
                Ok(None) => focus::search(&steps, &mut |steps| go(camera, steps)),
                Ok(Some(f)) => Ok(f),
                Err(e) => Err(e),
            },
            Err(_) => found,
        };
    }
    let back = if magnifier { camera.magnify(wide) } else { Ok(()) };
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

fn state(camera: &mut dyn Tethered) -> std::result::Result<State, Error> {
    let dials = [Dial::Aperture, Dial::Shutter, Dial::Iso].into_iter().map(|d| Ok((d, camera.choices(d)?))).collect::<std::result::Result<_, Error>>()?;
    let all = camera.settings()?;
    let (battery, mode) = (setting(&all, "battery"), setting(&all, "mode"));
    let auto_iso = setting(&all, ptp::AUTO_ISO_NAME) == "on";
    let can = camera.abilities();
    Ok(State { can, model: camera.info().model.clone(), battery, was: mode.clone(), mode, auto_iso, dials })
}

/// The setting `name` in words; empty: the camera does not tell it.
fn setting(all: &[ptp::Setting], name: &str) -> String {
    all.iter().find(|s| s.name == name).map(|s| s.value.clone()).unwrap_or_default()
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
