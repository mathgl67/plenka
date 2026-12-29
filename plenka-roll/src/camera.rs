// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A camera connected by USB (Nikon's, `plenka_drivers::ptp`): its pictures written to a
//! folder as they come. For now `plenka dev camera` alone.

use crate::atomic::{write_with, Durable};
use crate::progress::Report;
use anyhow::{bail, Context, Result};
use plenka_drivers::ptp::{find_cameras, Bus, Dial, Nikon, ObjectInfo, UsbBus};
use std::io::Write;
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
    let found = find_cameras()?;
    let [info] = &found[..] else {
        bail!(if found.is_empty() { "no Nikon camera found: is it on, and its USB cable in?" } else { "several cameras are connected: leave one" })
    };
    let mut camera = Nikon::open(UsbBus::open(info)?)?;
    let result = run(&mut camera, t, r);
    // Put back what was changed, whatever happened.
    let closed = camera.close();
    result?;
    Ok(closed?)
}

fn run<B: Bus>(camera: &mut Nikon<B>, t: &Trial, r: &dyn Report) -> Result<()> {
    let i = camera.info();
    r.line(format!("{} {}, firmware {}: {} operations, {} settings", i.maker, i.model, i.version, i.operations.len(), i.properties.len()));
    for s in camera.settings()? {
        r.line(format!("  {}: {}", s.name, s.value));
    }
    if !camera.can_shoot() {
        bail!("this camera cannot be driven: it does not have Nikon's operations");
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

/// The value of `all` nearest to `to`, in stops.
fn nearest(dial: Dial, all: &[u32], to: f64) -> Option<u32> {
    let far = |v: u32| dial.number(v).map(|n| (n / to).log2().abs());
    all.iter().copied().filter(|&v| far(v).is_some()).min_by(|&a, &b| far(a).unwrap().total_cmp(&far(b).unwrap()))
}

/// Move the focus and write what the lens sees.
fn focus<B: Bus>(camera: &mut Nikon<B>, t: &Trial, r: &dyn Report) -> Result<()> {
    camera.live_view(true)?;
    camera.magnify(t.magnify)?;
    let look = |camera: &mut Nikon<B>, end: &str| -> Result<()> {
        let Some(path) = &t.seen else { return Ok(()) };
        // The first ones may be from before.
        for _ in 0..5 {
            camera.seen()?;
            std::thread::sleep(PAUSE);
        }
        let path = path.with_extension(format!("{end}jpg"));
        std::fs::write(&path, camera.seen()?.jpeg).with_context(|| format!("write {}", path.display()))?;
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
fn receive<B: Bus>(camera: &mut Nikon<B>, dir: &Path, limit: Duration, quiet: Option<Duration>, r: &dyn Report) -> Result<usize> {
    let (began, mut last, mut count) = (Instant::now(), None::<Instant>, 0);
    while !r.cancelled() && began.elapsed() < limit && !last.zip(quiet).is_some_and(|(l, q)| l.elapsed() > q) {
        for number in camera.arrived()? {
            let t = Instant::now();
            let p = camera.fetch(number)?;
            let took = t.elapsed().as_secs_f64();
            let path = free_name(dir, &p.info);
            write_with(&path, Durable::Disk, |w| Ok(w.write_all(&p.data)?))?;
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
