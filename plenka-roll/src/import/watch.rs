// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A folder watched: each picture that arrives there, from a camera tethered by its maker's
//! program or gphoto2, is imported into the roll. The folder is listed again and again rather
//! than the system asked to tell: that is the same on every system and over a network.

use super::{import, is_picture, natural, raw, twin_of_raw, ImportArgs, Imported, Source};
use crate::files::is_scan;
use crate::progress::Report;
use anyhow::{ensure, Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// Between two looks at the folder.
const EVERY: Duration = Duration::from_millis(300);

/// A JPEG and a raw file written so near one another are of one picture, whatever their
/// names: gphoto2 numbers them apart (`capt0000.jpg`, `capt0001.nef`).
const ONE_SHOT: Duration = Duration::from_secs(4);

/// How long things are waited for.
#[derive(Clone, Copy)]
struct Patience {
    /// A file no longer changes: it is whole.
    still: Duration,
    /// A JPEG alone: its raw file may be coming.
    twin: Duration,
    /// A file that cannot be read may not be whole; a folder not there may come back.
    broken: Duration,
}

const PATIENCE: Patience = Patience { still: Duration::from_millis(900), twin: Duration::from_secs(8), broken: Duration::from_secs(10) };

/// What a file was when last seen.
type Look = (u64, Option<SystemTime>);

struct File {
    look: Look,
    /// Since when it has been so.
    since: Instant,
    /// Imported, or given up: nothing more to do unless it changes.
    done: bool,
}

/// The pictures of a folder, as they come.
struct Arrivals {
    dir: PathBuf,
    patience: Patience,
    files: BTreeMap<PathBuf, File>,
    /// The JPEGs left out for their raw files, not told yet.
    twins: Vec<PathBuf>,
}

/// The pictures of `dir`, and what they are now.
fn list(dir: &Path) -> std::io::Result<BTreeMap<PathBuf, Look>> {
    let hidden = |p: &Path| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
    let look = |p: PathBuf| {
        let m = std::fs::metadata(&p).ok().filter(std::fs::Metadata::is_file)?;
        Some((p, (m.len(), m.modified().ok())))
    };
    Ok(std::fs::read_dir(dir)?.flatten().map(|e| e.path()).filter(|p| is_picture(p) && !hidden(p) && is_scan(p)).filter_map(look).collect())
}

/// How many pictures there are in `dir`, a JPEG beside its raw file not counted.
pub fn pictures_in(dir: &Path) -> usize {
    super::without_twins(list(dir).unwrap_or_default().into_keys().collect()).count()
}

impl Arrivals {
    /// Those in `dir` already are left out, or not (`there`).
    fn new(dir: &Path, there: bool, patience: Patience, now: Instant) -> std::io::Result<Arrivals> {
        let files = list(dir)?.into_iter().map(|(p, look)| (p, File { look, since: now, done: !there })).collect();
        Ok(Arrivals { dir: dir.into(), patience, files, twins: Vec::new() })
    }

    /// Look at the folder; the pictures that can be imported, in the order of their names.
    fn look(&mut self, now: Instant) -> std::io::Result<Vec<PathBuf>> {
        let all = list(&self.dir)?;
        self.files.retain(|p, _| all.contains_key(p));
        for (p, look) in all {
            let f = self.files.entry(p).or_insert(File { look, since: now, done: false });
            if f.look != look {
                *f = File { look, since: now, done: false };
            }
        }
        let raws: BTreeSet<PathBuf> = self.files.keys().filter(|p| raw::named(p)).map(|p| p.with_extension("")).collect();
        let times: Vec<SystemTime> = self.files.iter().filter(|(p, _)| raw::named(p)).filter_map(|(_, f)| f.look.1).collect();
        let with_a_raw = |at: SystemTime| times.iter().any(|t| t.duration_since(at).or_else(|_| at.duration_since(*t)).is_ok_and(|d| d < ONE_SHOT));
        let Patience { still, twin, .. } = self.patience;
        let mut ready = Vec::new();
        for (p, f) in self.files.iter_mut().filter(|(_, f)| !f.done && f.look.0 > 0) {
            let jpeg = twin_of_raw(p);
            if jpeg && (raws.contains(&p.with_extension("")) || f.look.1.is_some_and(with_a_raw)) {
                f.done = true;
                self.twins.push(p.clone());
            } else if now.duration_since(f.since) >= if jpeg { twin } else { still } {
                ready.push(p.clone());
            }
        }
        ready.sort_by_cached_key(|p| natural(&p.file_name().unwrap_or_default().to_string_lossy()));
        Ok(ready)
    }

    /// Whether `p`, which cannot be read, may still be being written.
    fn may_come(&self, p: &Path, now: Instant) -> bool {
        self.files.get(p).is_some_and(|f| now.duration_since(f.since) < self.patience.broken)
    }

    fn done(&mut self, p: &Path) {
        if let Some(f) = self.files.get_mut(p) {
            f.done = true;
        }
    }
}

/// What the watching tells.
pub enum Watched {
    /// A picture is being imported.
    Begins(PathBuf),
    /// It is, or why it is not.
    Done(PathBuf, Result<Imported>),
}

/// Import the pictures that arrive in the folder `a` names, and those already `there`
/// if asked, until `r` stops it. Each is told to `tell`; one that cannot be imported stops
/// nothing.
pub fn watch(a: &ImportArgs, there: bool, r: &dyn Report, tell: &mut dyn FnMut(Watched)) -> Result<()> {
    watch_with(a, there, PATIENCE, r, tell)
}

fn watch_with(a: &ImportArgs, there: bool, patience: Patience, r: &dyn Report, tell: &mut dyn FnMut(Watched)) -> Result<()> {
    let [dir] = &a.inputs[..] else { anyhow::bail!("one folder is watched at a time") };
    ensure!(dir.is_dir(), "{}: not a folder", dir.display());
    ensure!(!same(dir, &a.output), "{}: the roll's own folder: the pictures arrive in another", dir.display());
    let gone = || format!("read {}", dir.display());
    let mut arrivals = Arrivals::new(dir, there, patience, Instant::now()).with_context(gone)?;
    r.line(format!("watching {}", dir.display()));
    let _awake = crate::awake::keep();
    let mut seen = Instant::now();
    while !r.cancelled() {
        let ready = match arrivals.look(Instant::now()) {
            Ok(ready) => {
                seen = Instant::now();
                ready
            }
            // A share, or a card, that comes back.
            Err(_) if seen.elapsed() < patience.broken => Vec::new(),
            Err(e) => return Err(e).with_context(gone),
        };
        for p in arrivals.twins.drain(..) {
            r.line(format!("{}: left out, its raw file is there", p.display()));
        }
        for p in ready {
            if r.cancelled() {
                break;
            }
            if arrivals.may_come(&p, Instant::now()) && Source::open(&p).is_err() {
                continue;
            }
            tell(Watched::Begins(p.clone()));
            let one = ImportArgs { inputs: vec![p.clone()], one_by_one: true, ..a.clone() };
            let result = import(&one, r);
            // Stopped before it: not given up.
            if !result.as_ref().is_ok_and(|d| d.stopped) {
                arrivals.done(&p);
            }
            tell(Watched::Done(p, result));
        }
        std::thread::sleep(EVERY.min(patience.still));
    }
    Ok(())
}

/// Whether both are one folder.
fn same(a: &Path, b: &Path) -> bool {
    a.canonicalize().is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{a_raw, raw_args};
    use super::*;
    use crate::settings::FilmArg;
    use crate::testutil::tmp_dir;
    use std::sync::Mutex;

    const S: Duration = Duration::from_secs(1);
    const SLOW: Patience = Patience { still: S, twin: Duration::from_secs(5), broken: Duration::from_secs(10) };

    #[test]
    fn a_file_is_taken_once_whole_and_once_only() {
        let d = tmp_dir("watch-arrivals");
        let write = |n: &str, s: &str| std::fs::write(d.join(n), s).unwrap();
        write("old.nef", "x");
        let t = Instant::now();
        let mut a = Arrivals::new(&d, false, SLOW, t).unwrap();
        let names = |v: Vec<PathBuf>| v.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        write("10.nef", "1");
        write("2.nef", "1");
        write("notes.txt", "1");
        write(".hidden.nef", "1");
        write("empty.nef", "");
        assert!(a.look(t).unwrap().is_empty());
        // Still being written.
        write("10.nef", "12");
        assert_eq!(names(a.look(t + S).unwrap()), ["2.nef"]);
        assert_eq!(names(a.look(t + 2 * S).unwrap()), ["2.nef", "10.nef"]);
        a.done(&d.join("2.nef"));
        a.done(&d.join("10.nef"));
        assert!(a.look(t + 9 * S).unwrap().is_empty());
        // Written again under its name (a camera's counter): another one.
        write("2.nef", "another");
        assert!(a.look(t + 10 * S).unwrap().is_empty());
        assert_eq!(names(a.look(t + 11 * S).unwrap()), ["2.nef"]);
        // Those there from the start, if asked.
        assert_eq!(names(Arrivals::new(&d, true, SLOW, t).unwrap().look(t + S).unwrap()), ["2.nef", "10.nef", "old.nef"]);
        assert_eq!(pictures_in(&d), 4);
    }

    #[test]
    fn a_jpeg_waits_for_its_raw_file() {
        let d = tmp_dir("watch-twins");
        let t = Instant::now();
        let mut a = Arrivals::new(&d, false, SLOW, t).unwrap();
        // Written `s` seconds after the first.
        let day = SystemTime::now() - Duration::from_secs(1000);
        let write = |n: &str, s: u64| {
            let f = std::fs::File::create(d.join(n)).unwrap();
            std::io::Write::write_all(&mut &f, b"x").unwrap();
            f.set_modified(day + Duration::from_secs(s)).unwrap();
        };
        write("1.JPG", 0);
        write("2.JPG", 100);
        assert!(a.look(t).unwrap().is_empty() && a.look(t + 4 * S).unwrap().is_empty());
        write("1.NEF", 30);
        assert_eq!(a.look(t + 5 * S).unwrap(), [d.join("2.JPG")]);
        a.done(&d.join("2.JPG"));
        assert_eq!(a.look(t + 9 * S).unwrap(), [d.join("1.NEF")]);
        assert_eq!(pictures_in(&d), 2);
        // Named apart, written together.
        write("capt0000.jpg", 200);
        write("capt0001.nef", 202);
        a.done(&d.join("1.NEF"));
        assert!(a.look(t + 10 * S).unwrap().is_empty());
        assert_eq!(a.look(t + 20 * S).unwrap(), [d.join("capt0001.nef")]);
        assert_eq!(a.twins, [d.join("1.JPG"), d.join("capt0000.jpg")]);
    }

    /// Stopped once the picture `last` is done.
    #[derive(Default)]
    struct Until(Mutex<bool>);

    impl Report for Until {
        fn event(&self, _: crate::progress::Event) {}
        fn line(&self, _: String) {}
        fn cancelled(&self) -> bool {
            *self.0.lock().unwrap()
        }
    }

    #[test]
    fn what_arrives_becomes_the_roll() {
        let d = tmp_dir("watch-roll");
        let (from, into) = (d.join("card"), d.join("roll"));
        std::fs::create_dir(&from).unwrap();
        a_raw(&from.join("1.NEF"), 0.4, (1, 2));
        let quick = Patience { still: Duration::from_millis(20), twin: Duration::from_millis(20), broken: Duration::from_millis(60) };
        let a = raw_args(&from, &into, FilmArg::Color);
        assert!(watch_with(&ImportArgs { output: from.clone(), ..a.clone() }, true, quick, &Until::default(), &mut |_| ()).is_err());
        let (r, mut told) = (Until::default(), Vec::new());
        watch_with(&a, true, quick, &r, &mut |w| {
            let Watched::Done(p, result) = w else { return };
            let done = result.unwrap();
            told.push((p.file_name().unwrap().to_string_lossy().into_owned(), done.scans.len(), done.failed.len()));
            match told.len() {
                // Not a picture, then one exposed less than the first.
                1 => std::fs::write(from.join("2.NEF"), "no picture").unwrap(),
                2 => a_raw(&from.join("3.NEF"), 0.4, (1, 8)),
                _ => *r.0.lock().unwrap() = true,
            }
        }).unwrap();
        assert_eq!(told, [("1.NEF".into(), 1, 0), ("2.NEF".into(), 0, 1), ("3.NEF".into(), 1, 0)]);
        // The first left room: at an eighth, 0.4 is 1.6 at the first's exposure, and holds.
        let green = |n: u32| {
            let img = crate::tiff::read(&into.join(format!("{n:02}.tiff"))).unwrap();
            f32::from(u16::from_le_bytes([img.data[2], img.data[3]])) / 65535.0
        };
        assert!((green(1) - 0.1).abs() < 0.002 && (green(2) - 0.4).abs() < 0.002, "{} {}", green(1), green(2));
    }
}
