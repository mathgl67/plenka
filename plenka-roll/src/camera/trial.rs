// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! `plenka dev camera`: what a camera says, and each thing a session does, tried apart.

use super::{connect, free_name, keep, nearest, COMES, NOT_DRIVEN};
use crate::atomic;
use crate::progress::{Cancelled, Report};
use anyhow::{bail, Context, Result};
use plenka_drivers::ptp::{self, Bus, Dial, Error, Recorder, Tethered};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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
    /// What it says of its exposure, and whether its live view and its meter follow it.
    pub probe: bool,
    /// Pictures to take from here.
    pub shoot: u32,
    /// How long those taken with the camera's button are waited for.
    pub wait: Duration,
    /// What goes through the cable, written to this file, without the pictures nor anything
    /// that names the owner or the camera.
    pub record: Option<PathBuf>,
    /// Where the pictures go.
    pub output: PathBuf,
}

/// With nothing more for this long, a release has given all its files (raw and JPEG).
const QUIET: Duration = Duration::from_millis(1500);
const PAUSE: Duration = Duration::from_millis(100);
/// How long the live view takes to follow a setting, and how many of its pictures are looked at.
const SETTLES: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 1200 });
const VIEWS: usize = 3;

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
    let bus = connect()?;
    match &t.record {
        Some(path) => recorded(bus, path, t, r),
        None => on(bus, t, r),
    }
}

/// [`on`], what goes through the cable written to `path`, a failure's too.
fn recorded<B: Bus>(bus: B, path: &Path, t: &Trial, r: &dyn Report) -> Result<()> {
    let (bus, log) = Recorder::new(bus);
    let result = on(bus, t, r);
    let log = log.lock().unwrap_or_else(|e| e.into_inner());
    let end = match &result {
        Ok(()) => String::new(),
        Err(e) => format!("# {e:#}\n"),
    };
    let written = atomic::write(path, format!("# plenka camera recording 1\n# plenka {}, {} {}\n{log}{end}", crate::VERSION, std::env::consts::OS, std::env::consts::ARCH));
    if written.is_ok() {
        r.line(format!("  {}: what went through the cable, without the pictures, the texts nor the serial number", path.display()));
    }
    result.and(written)
}

/// [`trial`] of the camera on `bus`.
fn on<B: Bus>(mut bus: B, t: &Trial, r: &dyn Report) -> Result<()> {
    let why = match ptp::open(&mut bus) {
        Ok(mut camera) => {
            let result = run(&mut *camera, t, r);
            // Put back what was changed, whatever happened.
            let closed = camera.close();
            result?;
            return Ok(closed?);
        }
        Err(e @ (Error::NoDriver(_) | Error::NotRemote(_))) => e,
        Err(e) => return Err(e.into()),
    };
    // What a driver would be made from.
    let (i, all) = ptp::describe(&mut bus)?;
    r.line(format!("{} {}, firmware {}", i.maker, i.model, i.version));
    r.line(format!("  operations: {}", i.operations.iter().map(|o| format!("{o:#06x}")).collect::<Vec<_>>().join(" ")));
    for (property, value) in all {
        r.line(format!("  {property:#06x}: {value}"));
    }
    Err(why.into())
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
    if t.probe {
        probe(camera, r)?;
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
        if r.cancelled() {
            return Err(Cancelled.into());
        }
    }
    if !t.wait.is_zero() {
        r.line(format!("release the shutter: the pictures are waited for {} s", t.wait.as_secs()));
        receive(camera, &t.output, t.wait, None, r)?;
    }
    Ok(())
}

/// What the camera says of its exposure before anything, then with its live view on, at speeds
/// two stops apart: how bright the live view is, and what its meter says. No picture is taken.
fn probe(camera: &mut dyn Tethered, r: &dyn Report) -> Result<()> {
    let all = |camera: &mut dyn Tethered, when: &str| -> Result<()> {
        r.line(format!("{when}:"));
        for &(property, name) in camera.unsure() {
            r.line(format!("  {property:#06x} {name}: {}", camera.raw(property)?));
        }
        Ok(())
    };
    all(camera, "as it is")?;
    camera.take_control()?;
    for s in camera.settings()? {
        r.line(format!("  {}: {}", s.name, s.value));
    }
    for dial in [Dial::Aperture, Dial::Shutter, Dial::Iso] {
        let c = camera.choices(dial)?;
        r.line(format!("  {dial:?} ({}): {}", if c.free { "free" } else { "read only" }, c.all.iter().map(|&v| dial.told(v)).collect::<Vec<_>>().join(", ")));
    }
    camera.live_view(true)?;
    all(camera, "in live view")?;
    let times = camera.choices(Dial::Shutter)?;
    for preview in [false, true] {
        if preview && !camera.preview_exposure()? {
            r.line("no exposure preview".into());
            break;
        }
        r.line(format!("the exposure's preview {}:", if preview { "on" } else { "as it was" }));
        for to in [1.0 / 250.0, 1.0 / 60.0, 1.0 / 15.0, 1.0 / 4.0, 1.0] {
            let Some(to) = nearest(Dial::Shutter, &times.all, to) else { continue };
            camera.set(Dial::Shutter, to)?;
            std::thread::sleep(SETTLES);
            let mut light = None;
            for _ in 0..VIEWS {
                if let Some(v) = camera.seen()? {
                    light = crate::import::small_jpeg(&v.jpeg).map(|(.., rgb)| rgb.iter().map(|&v| f64::from(v)).sum::<f64>() / rgb.len().max(1) as f64);
                }
                std::thread::sleep(PAUSE);
            }
            let meter = match camera.unsure().iter().find(|u| u.1 == ptp::METER_NAME) {
                Some(u) => camera.raw(u.0)?,
                None => "none".into(),
            };
            r.line(format!("  {}: live view {}, meter {meter}", Dial::Shutter.told(to), light.map_or("dark".into(), |l| format!("{l:.0} of 255"))));
            if r.cancelled() {
                return Err(Cancelled.into());
            }
        }
    }
    Ok(camera.live_view(false)?)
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
/// How many came. Stopped, it still waits for the one just taken.
fn receive(camera: &mut dyn Tethered, dir: &Path, limit: Duration, quiet: Option<Duration>, r: &dyn Report) -> Result<usize> {
    let (began, mut last, mut count) = (Instant::now(), None::<Instant>, 0);
    while !(r.cancelled() && (quiet.is_none() || count > 0)) && began.elapsed() < limit && !last.zip(quiet).is_some_and(|(l, q)| l.elapsed() > q) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{tmp_dir, Lines};
    use plenka_drivers::ptp::simulator::{Camera, EosCamera, FujiCamera, OlympusCamera, PanasonicCamera, SonyCamera, Undriven};

    #[test]
    fn times_are_read() {
        assert_eq!((parse_time("1/4"), parse_time("0.5"), parse_time("2")), (Ok(0.25), Ok(0.5), Ok(2.0)));
        assert!(["", "0", "1/0", "-1", "f/8", "inf"].iter().all(|s| parse_time(s).is_err()));
    }

    #[test]
    fn a_nikon_tried() {
        let d = tmp_dir("trial-nikon");
        let t = Trial { aperture: Some(8.0), shutter: Some(0.5), autofocus: true, focus: Some(5000), seen: Some(d.join("seen.jpg")), magnify: Some(640), shoot: 1, output: d.join("out"), ..Trial::default() };
        let r = Lines::default();
        on(Camera::with(|c| c.files = vec![("NEF", b"raw".to_vec()), ("JPG", vec![1])]), &t, &r).unwrap();
        let told = r.text();
        for text in ["Nikon Corporation D750", "battery: 80%", "Aperture: f/3.2 -> f/8", "Shutter: 1/40 s -> 0.4 s", "focused", "to the end of its travel", "released in"] {
            assert!(told.contains(text), "no {text} in {told}");
        }
        assert!(d.join("seen.before.jpg").exists() && d.join("seen.jpg").exists());
        // The raw file and its JPEG: all that a release gives is waited for.
        assert_eq!(std::fs::read_dir(d.join("out")).unwrap().count(), 2);
    }

    #[test]
    fn one_without_a_driver_tells_what_it_is_then_is_refused() {
        let (d, r) = (tmp_dir("trial-undriven"), Lines::default());
        let e = recorded(Undriven::default(), &d.join("sony.txt"), &Trial { shoot: 1, output: d.join("out"), ..Trial::default() }, &r).unwrap_err().to_string();
        assert!(e.starts_with("Sony Corporation DSC-RX100: it takes no order from the computer"), "{e}");
        let told = r.text();
        assert!(told.contains("0x9801") && told.contains("0x5001: 80") && !told.contains(Undriven::OWNER), "{told}");
        let text = std::fs::read_to_string(d.join("sony.txt")).unwrap();
        assert!(text.starts_with("# plenka camera recording 1\n") && text.contains("> 0x1001") && text.contains("# Sony Corporation DSC-RX100"), "{text}");
        assert!(!d.join("out").exists());
    }

    #[test]
    fn its_exposure_is_probed_then_put_back() {
        for fuji in [false, true] {
            let r = Lines::default();
            let t = Trial { probe: true, ..Trial::default() };
            if fuji { on(FujiCamera::default(), &t, &r) } else { on(Camera::default(), &t, &r) }.unwrap();
            let told = r.text();
            for text in ["as it is", "in live view", "exposure preview", "preview on", "1 s: live view", if fuji { "meter none" } else { "meter -6" }] {
                assert!(told.contains(text), "no {text} in {told}");
            }
        }
    }

    #[test]
    fn stopped_it_keeps_the_picture_just_taken() {
        struct Stopped;
        impl Report for Stopped {
            fn event(&self, _: crate::progress::Event<'_>) {}
            fn cancelled(&self) -> bool {
                true
            }
        }
        let d = tmp_dir("trial-stopped");
        let e = on(FujiCamera::with(|c| c.file = b"raw".to_vec()), &Trial { shoot: 3, output: d.join("out"), ..Trial::default() }, &Stopped).unwrap_err();
        assert!(e.is::<Cancelled>(), "{e:#}");
        assert_eq!(std::fs::read_dir(d.join("out")).unwrap().count(), 1);
    }

    #[test]
    fn an_eos_tried() {
        let (d, r) = (tmp_dir("trial-eos"), Lines::default());
        let t = Trial { aperture: Some(8.0), shutter: Some(0.5), iso: Some(200.0), focus: Some(25), seen: Some(d.join("seen.jpg")), probe: true, shoot: 2, output: d.join("out"), ..Trial::default() };
        on(EosCamera::with(|c| c.file = b"raw".to_vec()), &t, &r).unwrap();
        let told = r.text();
        for text in ["Canon.Inc Canon EOS R8", "Aperture: f/5.6 -> f/8", "Shutter: 1/60 s -> 0.4 s", "Iso: 100 -> 200", "focus moved by 25 steps\n", "preview on", "meter none"] {
            assert!(told.contains(text), "no {text} in {told}");
        }
        // Their raw files and their JPEGs.
        assert_eq!(std::fs::read_dir(d.join("out")).unwrap().count(), 4);
    }

    #[test]
    fn an_olympus_tried() {
        let (d, r) = (tmp_dir("trial-olympus"), Lines::default());
        let t = Trial { aperture: Some(8.0), shutter: Some(2.0), iso: Some(200.0), focus: Some(25), seen: Some(d.join("seen.jpg")), probe: true, shoot: 2, output: d.join("out"), ..Trial::default() };
        on(OlympusCamera::with(|c| c.file = b"raw".to_vec()), &t, &r).unwrap();
        let told = r.text();
        for text in ["OLYMPUS E-M1MarkIII", "Aperture: f/5.6 -> f/8", "Shutter: 1/60 s -> 2 s", "pictures go to: the card", "focus moved by 25 steps\n"] {
            assert!(told.contains(text), "no {text} in {told}");
        }
        assert_eq!(std::fs::read_dir(d.join("out")).unwrap().count(), 4);
        let e = on(OlympusCamera::with(|c| c.stores.clear()), &Trial { shoot: 1, output: d.join("out"), ..Trial::default() }, &r).unwrap_err();
        assert!(e.to_string().contains("it has no card"), "{e}");
    }

    #[test]
    fn a_panasonic_tried() {
        let (d, r) = (tmp_dir("trial-panasonic"), Lines::default());
        let t = Trial { aperture: Some(8.0), shutter: Some(2.0), iso: Some(200.0), focus: Some(25), seen: Some(d.join("seen.jpg")), probe: true, shoot: 2, output: d.join("out"), ..Trial::default() };
        on(PanasonicCamera::with(|c| c.file = b"raw".to_vec()), &t, &r).unwrap();
        let told = r.text();
        for text in ["Panasonic DC-GH5", "Aperture: f/5.6 -> f/8", "Shutter: 1/60 s -> 2 s", "pictures go to: the card", "focus moved by 25 steps\n"] {
            assert!(told.contains(text), "no {text} in {told}");
        }
        assert_eq!(std::fs::read_dir(d.join("out")).unwrap().count(), 2);
    }

    #[test]
    fn a_sony_tried() {
        let (d, r) = (tmp_dir("trial-sony"), Lines::default());
        let t = Trial { aperture: Some(8.0), shutter: Some(0.5), iso: Some(200.0), focus: Some(25), seen: Some(d.join("seen.jpg")), probe: true, shoot: 2, output: d.join("out"), ..Trial::default() };
        on(SonyCamera::with(|c| c.file = b"raw".to_vec()), &t, &r).unwrap();
        let told = r.text();
        for text in ["Sony Corporation ILCE-7M4", "Aperture: f/5.6 -> f/8", "Shutter: 1/60 s -> 0.5 s", "Iso: ", "focus moved by 25 steps\n"] {
            assert!(told.contains(text), "no {text} in {told}");
        }
        assert_eq!(std::fs::read_dir(d.join("out")).unwrap().count(), 4);
        // Not in PC Remote: what it is, then what to do.
        let r = Lines::default();
        let e = on(SonyCamera::with(|c| c.bare = true), &Trial::default(), &r).unwrap_err();
        assert!(r.text().contains("operations: 0x1001") && e.to_string().contains("PC Remote"));
    }

    #[test]
    fn a_fujifilm_tried() {
        let d = tmp_dir("trial-fuji");
        let r = Lines::default();
        on(FujiCamera::with(|c| c.file = b"raw".to_vec()), &Trial { shoot: 2, output: d.join("out"), ..Trial::default() }, &r).unwrap();
        assert_eq!(std::fs::read_dir(d.join("out")).unwrap().count(), 2);
        // Asked nothing, it tells what it is and takes nothing.
        let r = Lines::default();
        on(FujiCamera::default(), &Trial { output: d.join("none"), ..Trial::default() }, &r).unwrap();
        assert!(r.text().contains("X-T3") && !d.join("none").exists());
        // Its own autofocus is never asked: refused, and told.
        assert!(on(FujiCamera::default(), &Trial { autofocus: true, ..Trial::default() }, &Lines::default()).is_err());
    }

    #[test]
    fn what_ends_a_trial_is_told() {
        let d = tmp_dir("trial-ends");
        let shoot = || Trial { shoot: 1, output: d.join("out"), ..Trial::default() };
        let fails = |bus: Camera| on(bus, &shoot(), &Lines::default()).unwrap_err().to_string();
        assert!(fails(Camera::with(|c| {
            c.files = vec![("JPG", vec![1])];
            c.settings.insert(0x5004, vec![4]);
        })).contains("no picture came"));
        // It does not even open: nothing to describe.
        assert!(!fails(Camera::with(|c| c.refuse = Some((0x1001, 0x2002)))).is_empty());
        let bare = EosCamera::with(|c| _ = c.settings.remove(&0xD11C));
        assert_eq!(on(bare, &shoot(), &Lines::default()).unwrap_err().to_string(), NOT_DRIVEN);
    }

    /// The pictures of its button, until the time is over; what went through the cable kept.
    #[test]
    fn the_button_is_waited_for() {
        let (d, r) = (tmp_dir("trial-button"), Lines::default());
        let t = Trial { wait: Duration::from_millis(300), output: d.join("out"), ..Trial::default() };
        let mut camera = FujiCamera::with(|c| c.file = b"raw".to_vec());
        camera.press();
        // (A Fujifilm with a picture of its button left is busy when closed.)
        let _ = recorded(camera, &d.join("log.txt"), &t, &r);
        assert!(r.text().contains("waited for 0 s") && r.text().contains("what went through the cable"), "{}", r.text());
        assert_eq!(std::fs::read_dir(d.join("out")).unwrap().count(), 1);
        assert!(std::fs::read_to_string(d.join("log.txt")).unwrap().starts_with("# plenka camera recording 1\n"));
    }

    #[test]
    fn a_probe_is_stopped() {
        struct Stopped;
        impl Report for Stopped {
            fn event(&self, _: crate::progress::Event<'_>) {}
            fn cancelled(&self) -> bool {
                true
            }
        }
        let mut camera = Camera::default();
        let e = on(&mut camera, &Trial { probe: true, ..Trial::default() }, &Stopped).unwrap_err();
        assert!(e.is::<Cancelled>() && !camera.session, "{e:#}");
    }
}
