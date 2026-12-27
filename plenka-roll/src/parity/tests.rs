// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

use super::*;
use crate::progress::{Cancelled, Event};
use crate::testutil::{tmp_dir, TmpDir};
use std::cell::{Cell, RefCell};
use std::process::Command;

/// The lines told; stops at the `stop`th progress told.
#[derive(Default)]
struct Told {
    lines: RefCell<Vec<String>>,
    steps: Cell<usize>,
    stop: Option<usize>,
}

impl Told {
    fn text(&self) -> String {
        self.lines.borrow().join("\n")
    }
}

impl Report for Told {
    fn event(&self, e: Event<'_>) {
        match e {
            Event::Transfer { got, total } => {
                assert!(got <= total, "{got} of {total}");
                self.steps.set(self.steps.get() + 1);
            }
            e => self.lines.borrow_mut().push(e.to_string()),
        }
    }

    fn cancelled(&self) -> bool {
        self.stop.is_some_and(|n| self.steps.get() >= n)
    }
}

/// Bytes that depend on `seed` alone.
fn noise(seed: u32, n: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9e37_79b9) | 1;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        (x >> 11) as u8
    };
    (0..n).map(|_| next()).collect()
}

const FILES: [(&str, usize); 5] = [("01.tiff", 400_001), ("01-ir.tiff", 30_000), ("02.tiff", 350_000), ("02-ir.tiff", 16_384), ("03.tiff", 5_000)];

/// A roll of three frames, files of any bytes, and some not to protect.
fn roll(name: &str) -> TmpDir {
    let d = tmp_dir(name);
    for (i, (f, n)) in FILES.iter().enumerate() {
        std::fs::write(d.join(f), noise(i as u32 + 1, *n)).unwrap();
    }
    for f in ["plenka.toml", "preview.tiff", "01-positive.tiff"] {
        std::fs::write(d.join(f), "other").unwrap();
    }
    d
}

fn args(d: &Path, parity: &str, accept: Option<&str>) -> ProtectArgs {
    ProtectArgs { roll: d.to_path_buf(), parity: parse_amount(parity).unwrap(), accept: accept.map(|a| parse_frames(a).unwrap()) }
}

/// What [`protect`] says, or its error.
fn protected(d: &Path, parity: &str, accept: Option<&str>) -> std::result::Result<String, String> {
    let t = Told::default();
    protect(&args(d, parity, accept), &t).map(|()| t.text()).map_err(|e| format!("{e:#}"))
}

/// What [`verify`] says, its error last.
fn verified(d: &Path) -> (bool, String) {
    let t = Told::default();
    let e = verify(&VerifyArgs { roll: d.to_path_buf() }, &t).map(drop).map_err(|e| format!("{e:#}"));
    (e.is_ok(), t.text() + "\n" + &e.err().unwrap_or_default())
}

fn change(path: &Path, f: impl FnOnce(&mut Vec<u8>)) {
    let mut b = std::fs::read(path).unwrap();
    f(&mut b);
    std::fs::write(path, b).unwrap();
}

fn parity_files(d: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| name_of(&e.unwrap().path())).filter(|n| n.contains("par")).collect();
    v.sort();
    v
}

#[test]
fn amounts_are_percentages_or_a_frame() {
    assert_eq!(parse_amount("10"), Ok(Amount::Percent(10)));
    assert_eq!(parse_amount("5%"), Ok(Amount::Percent(5)));
    assert_eq!(parse_amount("frame"), Ok(Amount::Frame));
    for s in ["0", "101", "", "-3", "a"] {
        assert!(parse_amount(s).is_err(), "{s}");
    }
}

#[test]
fn a_plan_follows_the_scans() {
    // A roll of 18 frames of 70 MB.
    let files: Vec<(u32, u64)> = (1..=18).map(|n| (n, 70_000_000)).collect();
    let p = Plan::new(&files, Amount::Percent(10)).unwrap();
    assert_eq!((p.block, p.blocks, p.recovery), (630_784, 18 * 111, 200));
    assert_eq!(Plan::new(&files, Amount::Frame).unwrap().recovery, 111);
    // A frame is its infrared pass too.
    let p = Plan::new(&[(1, 20_000), (1, 100), (2, 16_384)], Amount::Frame).unwrap();
    assert_eq!((p.block, p.blocks, p.recovery), (16_384, 4, 3));
    assert!(Plan::new(&[], Amount::Frame).is_err());
}

#[test]
fn a_roll_is_protected_then_checked() {
    let d = roll("parity");
    assert!(verified(&d).1.contains("no parity there"));
    let said = protected(&d, "10", None).unwrap();
    assert!(said.contains("5 files to protect"), "{said}");
    assert_eq!(parity_files(&d), ["scans.par2", "scans.vol000+6.par2"]);
    let (ok, said) = verified(&d);
    assert!(ok && said.contains("5 of 5 files intact, 6 of 6 parity blocks"), "{said}");
    // Nothing to do again, then more parity asked for.
    assert!(protected(&d, "10", None).unwrap().contains("protected already"));
    protected(&d, "frame", None).unwrap();
    assert_eq!(parity_files(&d), ["scans.par2", "scans.vol000+27.par2"]);
    assert!(verified(&d).0);
    assert!(protected(&d.join("none"), "10", None).unwrap_err().contains("not a roll's folder"));
    assert!(protected(&tmp_dir("parity-empty"), "10", None).unwrap_err().contains("no scans"));
    std::fs::write(d.join("04.tiff"), "").unwrap();
    assert!(protected(&d, "10", None).unwrap_err().contains("04.tiff is empty"));
}

#[test]
fn damage_is_counted_by_blocks_and_not_protected() {
    let d = roll("parity-damage");
    protected(&d, "20", None).unwrap();
    change(&d.join("01.tiff"), |b| b[100_000] ^= 4);
    change(&d.join("02.tiff"), |b| b.truncate(330_000));
    change(&d.join("03.tiff"), |b| b.push(0));
    std::fs::remove_file(d.join("02-ir.tiff")).unwrap();
    let (ok, said) = verified(&d);
    assert!(!ok);
    for s in ["01.tiff: DAMAGED, 1 of its 25 blocks", "02.tiff: DAMAGED, 2 of its 22 blocks", "03.tiff: DAMAGED, bytes added", "02-ir.tiff: MISSING", "4 files damaged or missing; can be repaired: 4 blocks lost, 11 of parity"] {
        assert!(said.contains(s), "{s} in\n{said}");
    }
    let before = std::fs::read(d.join(INDEX)).unwrap();
    assert!(protected(&d, "20", None).unwrap_err().contains("the damage would be kept"));
    assert!(protected(&d, "20", Some("1,3")).unwrap_err().contains("the damage would be kept"));
    assert_eq!(std::fs::read(d.join(INDEX)).unwrap(), before);
    // Changed by the user.
    protected(&d, "20", Some("1-3")).unwrap();
    assert!(verified(&d).1.contains("4 of 4 files intact"));
    // Too much lost.
    change(&d.join("01.tiff"), |b| b[..300_000].fill(0));
    let (_, said) = verified(&d);
    assert!(said.contains("too much is lost"), "{said}");
    change(&d.join("01.tiff"), |b| b.fill(0));
    assert!(verified(&d).1.contains("or replaced"));
}

#[test]
fn frames_renumbered_are_known_by_what_they_hold() {
    let d = roll("parity-renumbered");
    protected(&d, "10", None).unwrap();
    for (a, b) in [("01.tiff", "x"), ("02.tiff", "01.tiff"), ("x", "02.tiff"), ("03.tiff", "07.tiff")] {
        std::fs::rename(d.join(a), d.join(b)).unwrap();
    }
    let (ok, said) = verified(&d);
    assert!(ok && said.contains("01.tiff, now 02.tiff: intact") && said.contains("03.tiff, now 07.tiff: intact"), "{said}");
    // Damaged where it is known by, too.
    change(&d.join("02.tiff"), |b| b[5] ^= 1);
    let (ok, said) = verified(&d);
    assert!(!ok && said.contains("01.tiff, now 02.tiff: DAMAGED, 1 of its 25") && said.contains("1 block lost") && said.contains("old numbers back"), "{said}");
    change(&d.join("02.tiff"), |b| b[5] ^= 1);
    // A new frame; all made again under the new names.
    std::fs::write(d.join("08.tiff"), noise(9, 40_000)).unwrap();
    assert!(verified(&d).1.contains("08.tiff: not protected yet"));
    protected(&d, "10", None).unwrap();
    let (ok, said) = verified(&d);
    assert!(ok && said.contains("6 of 6 files intact") && !said.contains("now"), "{said}");
}

#[test]
fn damaged_parity_is_told_and_made_again() {
    let d = roll("parity-parity");
    protected(&d, "20", None).unwrap();
    let vol = volumes(&d)[0].0.clone();
    // The index lost, a recovery block and the first vital packets damaged.
    std::fs::remove_file(d.join(INDEX)).unwrap();
    change(&vol, |b| {
        b[70] ^= 1;
        let n = b.len() / 2;
        b[n] ^= 1;
    });
    let (ok, said) = verified(&d);
    assert!(!ok && said.contains("5 of 5 files intact, 10 of 11 parity blocks") && said.contains("their parity is damaged"), "{said}");
    protected(&d, "20", None).unwrap();
    assert!(verified(&d).0);
    // Nothing left of it.
    for f in parity_files(&d) {
        change(&d.join(f), |b| b.fill(0));
    }
    assert!(verified(&d).1.contains("too little is left"));
    assert!(protected(&d, "20", None).unwrap().contains("Too little is left"));
    assert!(verified(&d).0);
}

/// Bytes changed anywhere in the parity: told, never a panic nor a file
/// taken for damaged.
#[test]
fn damaged_parity_never_misleads() {
    let d = roll("parity-fuzz");
    protected(&d, "5", None).unwrap();
    let whole: Vec<(PathBuf, Vec<u8>)> = parity_files(&d).iter().map(|f| (d.join(f), std::fs::read(d.join(f)).unwrap())).collect();
    let places = noise(77, 4000);
    for turn in places.chunks(40) {
        for (path, bytes) in &whole {
            let mut b = bytes.clone();
            for c in turn.chunks(4) {
                // Most in the vital packets, at the beginning.
                let at = u32::from_le_bytes([c[0], c[1], c[2], 0]) as usize % if c[3] < 200 { b.len().min(4000) } else { b.len() };
                b[at] = c[3];
            }
            std::fs::write(path, b).unwrap();
        }
        if let Some((set, made)) = load(&d, &open) {
            let c = check(&d, &set, made, &open, &Told::default()).unwrap();
            assert!(c.files.len() == 5 && c.lost() == 0, "{c:?}");
        }
    }
}

/// Packets with a right checksum that say nonsense.
#[test]
fn damaged_sizes_are_refused() {
    let d = roll("parity-sizes");
    protected(&d, "5", None).unwrap();
    let index = std::fs::read(d.join(INDEX)).unwrap();
    let sealed = |at: usize, new: &[u8]| {
        // The main packet, first.
        let size = u64::from_le_bytes(index[8..16].try_into().unwrap()) as usize;
        let mut b = index[..size].to_vec();
        b[at..at + new.len()].copy_from_slice(new);
        let sum = packet::md5(&[&b[32..]]);
        b[16..32].copy_from_slice(&sum);
        b
    };
    for (at, new) in [(64, u64::MAX.to_le_bytes().to_vec()), (64, vec![0; 8]), (64, 7u64.to_le_bytes().to_vec()), (72, vec![255; 4]), (72, vec![0; 4]), (8, u64::MAX.to_le_bytes().to_vec()), (8, vec![0; 8])] {
        let b = [&sealed(at, &new)[..], &index[132 + 12..]].concat();
        std::fs::write(d.join("x"), b).unwrap();
        assert!(packet::read(&[d.join("x")], &open).is_empty(), "{at} {new:?}");
    }
}

/// A disk whose bytes `bad` of one file cannot be read.
struct Failing(std::fs::File, std::ops::Range<u64>);

impl Source for Failing {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        if offset < self.1.end && offset + buf.len() as u64 > self.1.start {
            return Err(io::Error::other("Input/output error"));
        }
        self.0.read_at(offset, buf)
    }
}

#[test]
fn a_sector_that_cannot_be_read_costs_a_block() {
    let d = roll("parity-sector");
    protected(&d, "20", None).unwrap();
    let vol = name_of(&volumes(&d)[0].0);
    // The first sector of the volume has the beginning of its first block too.
    for (file, bad, lost, recovery) in [("01.tiff", 200_000..200_512, 1, 11), ("01.tiff", 0..512, 1, 11), (&*vol, 0..4096, 0, 10), (&*vol, 100_000..100_512, 0, 10)] {
        let failing = |p: &Path| -> io::Result<(Box<dyn Source>, u64)> {
            let f = std::fs::File::open(p)?;
            let n = f.metadata()?.len();
            Ok((Box::new(Failing(f, if name_of(p) == file { bad.clone() } else { 0..0 })), n))
        };
        let (set, made) = load(&d, &failing).unwrap();
        let c = check(&d, &set, made, &failing, &Told::default()).unwrap();
        assert_eq!((c.lost(), c.recovery, c.recovery_made), (lost, recovery, 11), "{file} {bad:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_is_not_written_through() {
    let d = roll("parity-link");
    let other = d.join("other");
    std::fs::write(&other, "kept").unwrap();
    for name in [INDEX, "scans.vol000+6.par2"] {
        std::os::unix::fs::symlink(&other, d.join(name)).unwrap();
        assert!(protected(&d, "10", None).unwrap_err().contains("a link"));
        std::fs::remove_file(d.join(name)).unwrap();
    }
    assert_eq!(std::fs::read(&other).unwrap(), b"kept");
}

#[test]
fn stopped_it_leaves_what_there_was() {
    let d = roll("parity-stop");
    let stopped = |t: &Told| protect(&args(&d, "10", None), t).unwrap_err().is::<Cancelled>();
    assert!(stopped(&Told { stop: Some(2), ..Default::default() }));
    assert!(parity_files(&d).is_empty());
    protected(&d, "10", None).unwrap();
    let e = verify(&VerifyArgs { roll: d.to_path_buf() }, &Told { stop: Some(1), ..Default::default() }).unwrap_err();
    assert!(e.is::<Cancelled>());
}

fn plan_of(paths: &[PathBuf], block: u64, recovery: usize) -> Plan {
    let blocks = paths.iter().map(|p| std::fs::metadata(p).unwrap().len().div_ceil(block) as usize).sum();
    Plan { block, blocks, recovery }
}

fn paths(d: &Path) -> Vec<PathBuf> {
    scans(d).into_iter().map(|s| s.1).collect()
}

/// The recovery blocks' bytes, by exponent, and the name of the set.
fn blocks(files: &[PathBuf]) -> (packet::Hash, Vec<(u32, Vec<u8>)>) {
    let (id, set) = packet::read(files, &open).pop().unwrap();
    let read = |(e, (r, n)): (&u32, &(packet::Recovery, u64))| {
        let mut b = vec![0; *n as usize];
        open(&r.file).unwrap().0.read_at(r.offset, &mut b).unwrap();
        (*e, b)
    };
    (id, set.recovery.iter().map(read).collect())
}

#[test]
fn threads_and_passes_change_nothing() {
    let d = roll("parity-threads");
    let paths = paths(&d);
    let plan = plan_of(&paths, 16_384, 9);
    let mut all = Vec::new();
    for (threads, memory) in [(1, 1 << 30), (5, 1 << 30), (3, 4 * 16_384), (2, 1)] {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        let (dir, paths) = (d.to_path_buf(), paths.clone());
        let names = pool.install(move || create::create_within(&dir, &paths, plan, memory, &Told::default()).unwrap());
        all.push(names.map(|n| std::fs::read(d.join(n)).unwrap()));
    }
    assert!(all.windows(2).all(|w| w[0] == w[1]));
}

/// The files of the reference set, which `par2 create -s256 -c5` (par2cmdline
/// 1.3.0) made.
fn reference(d: &Path) -> Vec<PathBuf> {
    [("01.tiff", 3001), ("01-ir.tiff", 1024), ("02.tiff", 700)].iter().zip(50..).map(|((f, n), seed)| {
        std::fs::write(d.join(f), noise(seed, *n)).unwrap();
        d.join(f)
    }).collect()
}

/// The same blocks as par2cmdline's, where it is not installed.
#[test]
fn the_blocks_are_those_of_the_reference() {
    let d = tmp_dir("parity-reference");
    let files = reference(&d);
    std::fs::write(d.join("ref.par2"), include_bytes!("reference.par2")).unwrap();
    create::create(&d, &files, plan_of(&files, 256, 5), &Told::default()).unwrap();
    let ours: Vec<PathBuf> = parity_files(&d).iter().filter(|f| *f != "ref.par2").map(|f| d.join(f)).collect();
    let (set, theirs) = blocks(&[d.join("ref.par2")]);
    assert_eq!(theirs.len(), 5);
    assert!((set, theirs) == blocks(&ours));
}

/// par2cmdline, run in `d`; None where it is not installed (`PLENKA_PAR2`,
/// set in the CI: it must be).
fn par2(d: &Path, args: &[&str]) -> Option<(bool, String)> {
    match Command::new("par2").args(args).current_dir(d).output() {
        Ok(o) => Some((o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))),
        Err(e) if std::env::var_os("PLENKA_PAR2").is_none() => {
            eprintln!("par2 not run: {e}");
            None
        }
        Err(e) => panic!("par2: {e}"),
    }
}

#[test]
fn par2cmdline_makes_the_same_blocks() {
    let d = roll("parity-par2-same");
    let other = roll("parity-par2-theirs");
    let paths = paths(&d);
    for block in [16_384, 20_000, 4_100] {
        let size = format!("-s{block}");
        let Some((ok, said)) = par2(&other, &["create", &size, "-c7", "t.par2", "01.tiff", "01-ir.tiff", "02.tiff", "02-ir.tiff", "03.tiff"]) else { return };
        assert!(ok, "{said}");
        create::create(&d, &paths, plan_of(&paths, block, 7), &Told::default()).unwrap();
        let of = |d: &Path| parity_files(d).iter().map(|f| d.join(f)).collect::<Vec<_>>();
        let (ours, theirs) = (blocks(&of(&d)), blocks(&of(&other)));
        assert_eq!(theirs.1.len(), 7);
        assert!(ours == theirs, "blocks of {block}");
        parity_files(&other).iter().for_each(|f| std::fs::remove_file(other.join(f)).unwrap());
    }
}

#[test]
fn par2cmdline_repairs_a_roll_with_our_parity() {
    let d = roll("parity-par2-repair");
    protected(&d, "frame", None).unwrap();
    let whole: Vec<Vec<u8>> = paths(&d).iter().map(|p| std::fs::read(p).unwrap()).collect();
    let Some((ok, said)) = par2(&d, &["verify", INDEX]) else { return };
    assert!(ok && said.contains("All files are correct"), "{said}");
    // A frame lost, whole; the index too.
    std::fs::remove_file(d.join("01.tiff")).unwrap();
    std::fs::remove_file(d.join("01-ir.tiff")).unwrap();
    std::fs::remove_file(d.join(INDEX)).unwrap();
    let vol = name_of(&volumes(&d)[0].0);
    let (ok, said) = par2(&d, &["repair", &vol]).unwrap();
    assert!(ok, "{said}");
    // Damage here and there, and a file cut short.
    change(&d.join("02.tiff"), |b| [0, 90_000, 349_999].iter().for_each(|&i| b[i] ^= 128));
    change(&d.join("01.tiff"), |b| b.truncate(200_000));
    let (ok, said) = par2(&d, &["repair", &vol]).unwrap();
    assert!(ok, "{said}");
    assert!(paths(&d).iter().map(|p| std::fs::read(p).unwrap()).eq(whole));
    assert!(verified(&d).1.contains("5 of 5 files intact"));
}
