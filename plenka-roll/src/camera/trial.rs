// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! `plenka dev camera`: what a camera says, and each thing a session does, tried apart.

use super::{connect, free_name, keep, nearest, COMES, NOT_DRIVEN};
use crate::progress::{Cancelled, Report};
use anyhow::{bail, Context, Result};
use plenka_drivers::ptp::{self, Bus, Dial, Tethered};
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
    /// Pictures to take from here.
    pub shoot: u32,
    /// How long those taken with the camera's button are waited for.
    pub wait: Duration,
    /// Where the pictures go.
    pub output: PathBuf,
}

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
    on(connect()?, t, r)
}

/// [`trial`] of the camera on `bus`.
fn on<B: Bus>(bus: B, t: &Trial, r: &dyn Report) -> Result<()> {
    let mut camera = ptp::open(bus)?;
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
    use plenka_drivers::ptp::simulator::{Camera, FujiCamera};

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
}
