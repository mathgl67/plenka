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

/// A progress no one follows.
fn quiet() -> Progress<'static> {
    Progress { done: 0, total: u64::MAX, r: &NoOne }
}

struct NoOne;

impl Report for NoOne {
    fn event(&self, _: Event<'_>) {}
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
    let e = verify(&VerifyArgs { roll: d.to_path_buf() }, &t).map_err(|e| format!("{e:#}"));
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
    assert!(!ok && said.contains("01.tiff, now 02.tiff: DAMAGED, 1 of its 25") && said.contains("1 block lost"), "{said}");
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
    // Asked for as much as is left, the index whole: the damaged one is made
    // again all the same.
    protected(&d, "20", None).unwrap();
    change(&volumes(&d)[0].0, |b| {
        let n = b.len() / 2;
        b[n] ^= 1;
    });
    assert!(verified(&d).1.contains("10 of 11 parity blocks"));
    let said = protected(&d, "18", None).unwrap();
    assert!(said.contains("10 of parity") && !said.contains("protected already"), "{said}");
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
        if let Some((set, made)) = load(&d, &open, &mut quiet()).unwrap() {
            let (c, _) = check(&d, &set, made, &open, &mut quiet()).unwrap();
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
        assert!(packet::read(&[d.join("x")], &open, &mut |_| Ok(())).unwrap().is_empty(), "{at} {new:?}");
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
        let (set, made) = load(&d, &failing, &mut quiet()).unwrap().unwrap();
        let (c, _) = check(&d, &set, made, &failing, &mut quiet()).unwrap();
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
    let (id, set) = packet::read(files, &open, &mut |_| Ok(())).unwrap().pop().unwrap();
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

/// What [`repair`] says, or its error.
fn repaired(d: &Path) -> std::result::Result<String, String> {
    let t = Told::default();
    repair(&RepairArgs { roll: d.to_path_buf() }, &t).map(|()| t.text()).map_err(|e| format!("{e:#}"))
}

fn bytes(d: &Path) -> Vec<(String, Vec<u8>)> {
    paths(d).iter().map(|p| (name_of(p), std::fs::read(p).unwrap())).collect()
}

/// Files that are neither scans nor parity.
fn others(d: &Path) -> Vec<String> {
    let known: Vec<String> = paths(d).iter().map(|p| name_of(p)).chain(parity_files(d)).chain(["plenka.toml", "preview.tiff", "01-positive.tiff", ".plenka"].map(String::from)).collect();
    let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| name_of(&e.unwrap().path())).filter(|n| !known.contains(n)).collect();
    v.sort();
    v
}

#[test]
fn a_roll_is_repaired() {
    let d = roll("parity-repair");
    assert!(repaired(&d).unwrap_err().contains("no parity there"));
    protected(&d, "frame", None).unwrap();
    let whole = bytes(&d);
    assert!(repaired(&d).unwrap().contains("5 files intact: nothing to repair"));
    // The largest frame lost.
    std::fs::remove_file(d.join("01.tiff")).unwrap();
    std::fs::remove_file(d.join("01-ir.tiff")).unwrap();
    let said = repaired(&d).unwrap();
    assert!(said.contains("01.tiff: made again") && said.contains("2 files repaired, all 5 intact"), "{said}");
    assert!(bytes(&d) == whole && others(&d).is_empty());
    // Every kind of damage at once; the damaged files are kept.
    change(&d.join("01.tiff"), |b| b[399_999] ^= 1);
    change(&d.join("02.tiff"), |b| b.truncate(100_000));
    change(&d.join("03.tiff"), |b| b.extend([1, 2, 3]));
    std::fs::remove_file(d.join("02-ir.tiff")).unwrap();
    std::fs::write(d.join("01.tiff.damaged"), "older").unwrap();
    let said = repaired(&d).unwrap();
    assert!(said.contains("01.tiff: repaired; the damaged one is kept as 01.tiff.damaged-2"), "{said}");
    assert!(bytes(&d) == whole);
    assert_eq!(others(&d), ["01.tiff.damaged", "01.tiff.damaged-2", "02.tiff.damaged", "03.tiff.damaged"]);
    assert_eq!(std::fs::read(d.join("02.tiff.damaged")).unwrap(), whole[2].1[..100_000]);
}

#[test]
fn the_memory_changes_nothing_of_a_repair() {
    for memory in [1, 200_000, MEMORY] {
        let d = roll("parity-repair-memory");
        protected(&d, "frame", None).unwrap();
        let whole = bytes(&d);
        std::fs::remove_file(d.join("02.tiff")).unwrap();
        change(&d.join("03.tiff"), |b| b[4_999] ^= 1);
        repair_within(&d, memory, &open, &Told::default()).unwrap();
        assert!(bytes(&d) == whole, "{memory}");
    }
}

#[test]
fn what_cannot_be_repaired_is_left_alone() {
    let d = roll("parity-repair-not");
    protected(&d, "5", None).unwrap();
    change(&d.join("01.tiff"), |b| b[..100_000].fill(0));
    let before = bytes(&d);
    let left = |why: &str| {
        let e = repaired(&d).unwrap_err();
        assert!(e.contains(why), "{why} in {e}");
        assert!(bytes(&d) == before && !others(&d).iter().any(|n| n.ends_with("damaged") || n.ends_with(".part")), "{why}");
    };
    left("too much is lost");
    // The new file cannot be written.
    change(&d.join("01.tiff"), |b| b.copy_from_slice(&noise(1, 400_001)));
    change(&d.join("01.tiff"), |b| b[7] ^= 1);
    let before = bytes(&d);
    std::fs::create_dir_all(d.join("01.tiff.repaired/x")).unwrap();
    assert!(repaired(&d).is_err());
    std::fs::remove_dir_all(d.join("01.tiff.repaired")).unwrap();
    // Stopped, while checking then while computing.
    for stop in [1, 6] {
        let e = repair(&RepairArgs { roll: d.to_path_buf() }, &Told { stop: Some(stop), ..Default::default() }).unwrap_err();
        assert!(e.is::<Cancelled>(), "{e:#}");
    }
    assert!(bytes(&d) == before && others(&d).is_empty(), "{:?}", others(&d));
    repaired(&d).unwrap();
}

/// A repair cut short between the damaged file put aside and the new one
/// put in its place.
#[test]
fn a_repair_cut_short_is_ended() {
    let d = roll("parity-repair-cut");
    protected(&d, "5", None).unwrap();
    let whole = bytes(&d);
    std::fs::rename(d.join("01.tiff"), d.join("01.tiff.repaired")).unwrap();
    let said = repaired(&d).unwrap();
    assert!(said.contains("put in its place") && bytes(&d) == whole, "{said}");
    // One that is not it is found out.
    std::fs::rename(d.join("01.tiff"), d.join("01.tiff.repaired")).unwrap();
    change(&d.join("01.tiff.repaired"), |b| b[0] ^= 1);
    repaired(&d).unwrap();
    assert!(bytes(&d) == whole);
}

#[test]
fn a_repair_keeps_the_new_numbers() {
    let d = roll("parity-repair-renumbered");
    std::fs::remove_file(d.join("plenka.toml")).unwrap();
    let renumber = |map: &str| {
        let frames: Vec<u32> = files::roll_scans(&d).iter().map(|s| s.0).collect();
        renumber::apply(&d, &renumber::Renumbering::new(&frames, &renumber::parse_moves(map).unwrap()).unwrap()).unwrap();
    };
    // One before the parity, which has nothing to say of it.
    renumber("1=2,2=1");
    protected(&d, "frame", None).unwrap();
    renumber("1=3,3=1");
    renumber("2=9");
    let whole = bytes(&d);
    std::fs::remove_file(d.join("03.tiff")).unwrap();
    std::fs::remove_file(d.join("03-ir.tiff")).unwrap();
    change(&d.join("09.tiff"), |b| b[0] ^= 1);
    let said = repaired(&d).unwrap();
    assert!(said.contains("03.tiff: made again") && said.contains("09.tiff: repaired") && said.contains("plenka protect"), "{said}");
    assert!(bytes(&d) == whole);
    // Renamed by hand: no telling what the missing one is called.
    std::fs::rename(d.join("09.tiff"), d.join("20.tiff")).unwrap();
    std::fs::remove_file(d.join("03.tiff")).unwrap();
    let e = repaired(&d).unwrap_err();
    assert!(e.contains("cannot tell its name now"), "{e}");
}

#[test]
fn a_missing_file_does_not_take_anothers_place() {
    let d = roll("parity-repair-place");
    std::fs::remove_file(d.join("plenka.toml")).unwrap();
    protected(&d, "frame", None).unwrap();
    renumber::apply(&d, &renumber::Renumbering::new(&[1, 2, 3], &renumber::parse_moves("1=7").unwrap()).unwrap()).unwrap();
    // Another scan in the place of the one missing.
    std::fs::write(d.join("07.tiff"), noise(20, 9_000)).unwrap();
    let before = bytes(&d);
    let e = repaired(&d).unwrap_err();
    assert!(e.contains("07.tiff is to be made again, but another file has its name"), "{e}");
    assert!(bytes(&d) == before);
    assert!(others(&d).is_empty());
}

#[test]
fn an_infrared_pass_is_there_without_its_scan() {
    let d = roll("parity-ir-alone");
    protected(&d, "10", None).unwrap();
    std::fs::remove_file(d.join("01.tiff")).unwrap();
    let (_, said) = verified(&d);
    assert!(said.contains("01.tiff: MISSING") && !said.contains("01-ir.tiff"), "{said}");
    // The frame's scan gone for good, by the user: its pass is let go.
    protected(&d, "10", Some("1")).unwrap();
    let (ok, said) = verified(&d);
    assert!(ok && said.contains("3 of 3 files intact") && !said.contains("01-ir"), "{said}");
    assert!(protected(&d, "10", None).unwrap().contains("protected already"));
}

#[test]
fn a_sector_that_cannot_be_read_is_repaired() {
    let d = roll("parity-repair-sector");
    protected(&d, "10", None).unwrap();
    let whole = bytes(&d);
    // Unreadable where it is: once put aside, the new file reads.
    let bad = std::sync::atomic::AtomicUsize::new(0);
    let failing = |p: &Path| -> io::Result<(Box<dyn Source>, u64)> {
        let f = std::fs::File::open(p)?;
        let n = f.metadata()?.len();
        let old = name_of(p) == "02.tiff" && !d.join("02.tiff.damaged").exists();
        bad.fetch_add(old as usize, std::sync::atomic::Ordering::Relaxed);
        Ok((Box::new(Failing(f, if old { 200_000..204_096 } else { 0..0 })), n))
    };
    let t = Told::default();
    repair_within(&d, MEMORY, &failing, &t).unwrap();
    assert!(bad.into_inner() > 0 && t.text().contains("02.tiff: DAMAGED, 1 of its 22 blocks"), "{}", t.text());
    assert!(bytes(&d) == whole);
}

/// A set par2cmdline made, under plenka's names.
#[test]
fn a_set_of_par2cmdline_is_repaired() {
    let d = roll("parity-par2-theirs-repaired");
    let Some((ok, said)) = par2(&d, &["create", "-s16384", "-c30", INDEX, "01.tiff", "01-ir.tiff", "02.tiff", "02-ir.tiff", "03.tiff"]) else { return };
    assert!(ok, "{said}");
    let whole = bytes(&d);
    std::fs::remove_file(d.join("01.tiff")).unwrap();
    change(&d.join("02.tiff"), |b| b[90_000] ^= 1);
    repaired(&d).unwrap();
    assert!(bytes(&d) == whole);
    let e = protected(&d, "10", None).unwrap_err();
    assert!(e.contains("made by another program"), "{e}");
}

#[test]
fn a_glance_tells_what_is_no_longer_protected() {
    let d = roll("parity-standing");
    assert_eq!(standing(&d), Standing::Unprotected);
    protected(&d, "10", None).unwrap();
    assert_eq!(standing(&d), Standing::Current);
    std::fs::write(d.join("04.tiff"), "new").unwrap();
    std::fs::rename(d.join("03.tiff"), d.join("05.tiff")).unwrap();
    change(&d.join("02.tiff"), |b| b.truncate(9));
    assert_eq!(standing(&d), Standing::Stale { new: 2, gone: 2 });
    protected(&d, "10", Some("2")).unwrap();
    assert_eq!(standing(&d), Standing::Current);
    std::fs::remove_file(&volumes(&d)[0].0).unwrap();
    assert!(matches!(standing(&d), Standing::Stale { .. }));
}

/// A disk that counts what is read of it.
struct Counting<'a>(std::fs::File, &'a std::sync::atomic::AtomicU64);

impl Source for Counting<'_> {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<()> {
        self.1.fetch_add(buf.len() as u64, std::sync::atomic::Ordering::Relaxed);
        self.0.read_at(offset, buf)
    }
}

/// Packets one in the other, each said to go to the end of the file.
#[test]
fn packets_that_lie_do_not_take_for_ever() {
    let d = tmp_dir("parity-lies");
    let n = 1 << 19;
    let lies: Vec<u8> = (0..n / 64).flat_map(|i| [&b"PAR2\0PKT"[..], &(n as u64 - i as u64 * 64).to_le_bytes(), &[7; 48]].concat()).collect();
    std::fs::write(d.join(INDEX), lies).unwrap();
    let read: &'static std::sync::atomic::AtomicU64 = Box::leak(Box::default());
    let counting = |p: &Path| -> io::Result<(Box<dyn Source>, u64)> {
        let f = std::fs::File::open(p)?;
        let n = f.metadata()?.len();
        Ok((Box::new(Counting(f, read)), n))
    };
    assert!(packet::read(&[d.join(INDEX)], &counting, &mut |_| Ok(())).unwrap().is_empty());
    let times = read.load(std::sync::atomic::Ordering::Relaxed) / n as u64;
    assert!(times < 100, "read {times} times");
}

/// A whole roll scanned again, each scan as long as before: compared with one
/// another, but read once. One renamed, its beginning damaged, is still known.
#[test]
fn a_roll_scanned_again_is_read_once() {
    let d = tmp_dir("parity-again");
    let (n, size) = (12u32, 100_000);
    let scan = |n: u32| d.join(format!("{n:02}.tiff"));
    (1..=n).for_each(|i| std::fs::write(scan(i), noise(i, size)).unwrap());
    protected(&d, "10", None).unwrap();
    std::fs::rename(scan(3), scan(20)).unwrap();
    change(&scan(20), |b| b[0] ^= 1);
    (1..=n).filter(|i| *i != 3).for_each(|i| std::fs::write(scan(i), noise(i + 100, size)).unwrap());
    let read: &'static std::sync::atomic::AtomicU64 = Box::leak(Box::default());
    let counting = |p: &Path| -> io::Result<(Box<dyn Source>, u64)> {
        let f = std::fs::File::open(p)?;
        let n = f.metadata()?.len();
        Ok((Box::new(Counting(f, read)), n))
    };
    let (set, made) = load(&d, &open, &mut quiet()).unwrap().unwrap();
    let (c, _) = check(&d, &set, made, &counting, &mut quiet()).unwrap();
    for f in &c.files {
        let expected = if f.name == "03.tiff" { (State::Damaged(1), Some("20.tiff".to_string())) } else { (State::Damaged(f.blocks), None) };
        assert_eq!((f.state.clone(), f.now.clone()), expected, "{}", f.name);
    }
    // Their beginnings, then all of each.
    let most = n as u64 * (size + packet::HEAD) as u64;
    assert!(read.load(std::sync::atomic::Ordering::Relaxed) <= most, "{read:?} of {most}");
}

#[test]
fn a_frame_scanned_again_to_the_same_size_is_seen() {
    let d = roll("parity-standing-same");
    protected(&d, "10", None).unwrap();
    std::fs::write(d.join("02.tiff"), noise(99, 350_000)).unwrap();
    assert_eq!(standing(&d), Standing::Stale { new: 0, gone: 1 });
}

/// The files made again before the one that fails are not left there.
#[test]
fn a_repair_that_fails_leaves_nothing() {
    let d = roll("parity-repair-fails");
    protected(&d, "10", None).unwrap();
    for f in ["01.tiff", "02.tiff", "03.tiff"] {
        change(&d.join(f), |b| b[4_000] ^= 1);
    }
    for f in ["01.tiff", "02.tiff", "03.tiff"] {
        std::fs::create_dir_all(d.join(format!("{f}.repaired/x"))).unwrap();
        assert!(repaired(&d).is_err());
        assert_eq!(others(&d), [format!("{f}.repaired")]);
        std::fs::remove_dir_all(d.join(format!("{f}.repaired"))).unwrap();
    }
}

/// A frame scanned while the missing one of its number is made again.
#[test]
fn a_scan_come_meanwhile_is_not_replaced() {
    let d = roll("parity-repair-meanwhile");
    protected(&d, "frame", None).unwrap();
    std::fs::remove_file(d.join("03.tiff")).unwrap();
    let new = noise(50, 7_000);
    let failing = |p: &Path| -> io::Result<(Box<dyn Source>, u64)> {
        if d.read_dir()?.flatten().any(|e| name_of(&e.path()).ends_with(".repair.part")) {
            std::fs::write(d.join("03.tiff"), &new)?;
        }
        open(p)
    };
    let e = repair_within(&d, MEMORY, &failing, &Told::default());
    assert!(std::fs::read(d.join("03.tiff")).unwrap() == new, "the new scan is gone");
    assert!(format!("{:#}", e.unwrap_err()).contains("03.tiff"));
}

#[cfg(unix)]
#[test]
fn what_is_not_a_file_is_not_opened() {
    let d = roll("parity-pipe");
    assert!(Command::new("mkfifo").arg(d.join(INDEX)).status().unwrap().success());
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = d.to_path_buf();
    std::thread::spawn(move || tx.send(standing(&dir)));
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok(Standing::Stale { new: 5, gone: 0 }));
}

/// Parity too damaged to check with: said, not passed over.
#[test]
fn scans_that_could_not_be_checked_are_told() {
    let d = roll("parity-unchecked");
    protected(&d, "10", None).unwrap();
    for f in parity_files(&d) {
        change(&d.join(f), |b| b.fill(0));
    }
    let again = || protect_roll(&d, Amount::Percent(10), None, &Told::default()).unwrap();
    assert_eq!(again(), Outcome::Protected { files: 5, unchecked: true });
    assert_eq!(again(), Outcome::Already(5));
}

/// A scan that changes while its parity is computed: the parity there was
/// stays.
#[test]
fn a_scan_changed_meanwhile_stops_the_parity() {
    struct Meddling<'a>(&'a Path, Cell<bool>, &'a dyn Fn(&Path));
    impl Report for Meddling<'_> {
        fn event(&self, e: Event<'_>) {
            match e {
                Event::Parity(Step::Protect) => self.1.set(true),
                Event::Transfer { .. } if self.1.take() => (self.2)(self.0),
                _ => {}
            }
        }
    }
    let d = roll("parity-changed");
    protected(&d, "5", None).unwrap();
    let before: Vec<Vec<u8>> = parity_files(&d).iter().map(|f| std::fs::read(d.join(f)).unwrap()).collect();
    let longer = |d: &Path| FILES.iter().for_each(|(f, _)| change(&d.join(f), |b| b.push(0)));
    let shorter = |d: &Path| FILES.iter().for_each(|(f, _)| change(&d.join(f), |b| b.truncate(10)));
    // As long, by its date alone.
    let other = |d: &Path| FILES.iter().for_each(|(f, _)| {
        change(&d.join(f), |b| b[9] ^= 1);
        std::fs::File::options().write(true).open(d.join(f)).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
    });
    let whole = bytes(&d);
    for (meddle, why) in [(&longer as &dyn Fn(&Path), "changed while"), (&shorter, ""), (&other, "changed while")] {
        let e = format!("{:#}", protect(&args(&d, "10", None), &Meddling(&d, Cell::default(), meddle)).unwrap_err());
        assert!(e.contains(why), "{e}");
        assert!(parity_files(&d).iter().map(|f| std::fs::read(d.join(f)).unwrap()).eq(before.iter().cloned()));
        assert!(others(&d).is_empty());
        whole.iter().for_each(|(f, b)| std::fs::write(d.join(f), b).unwrap());
    }
}

/// Parity that is not of a roll's scans: a file elsewhere is not touched.
#[test]
fn parity_of_files_elsewhere_is_refused() {
    for name in ["../01.tiff", "/tmp/01.tiff", "C:01.tiff", ".01.tiff"] {
        let d = roll("parity-elsewhere");
        let file = packet::File { name: name.to_string(), length: 5, md5: [1; 16], head: [2; 16] };
        let main = packet::main_body(16384, &[file.id()]);
        std::fs::write(d.join(INDEX), packet::vital(&packet::md5(&[&main]), &main, &[(file, vec![Default::default()])], "plenka x")).unwrap();
        for e in [repaired(&d).unwrap_err(), protected(&d, "10", None).unwrap_err()] {
            assert!(e.contains("not one of a roll's scans"), "{name}: {e}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_repair_does_not_write_through_a_link() {
    let d = roll("parity-repair-link");
    protected(&d, "10", None).unwrap();
    let other = d.join("other");
    std::fs::write(&other, "kept").unwrap();
    change(&d.join("03.tiff"), |b| b[0] ^= 1);
    std::os::unix::fs::symlink(&other, d.join("03.tiff.repaired")).unwrap();
    assert!(repaired(&d).unwrap_err().contains("a link"));
    assert_eq!(std::fs::read(&other).unwrap(), b"kept");
}

/// A disk that does not give back what was just repaired.
#[test]
fn a_repair_that_does_not_read_back_is_told() {
    let d = roll("parity-repair-again");
    protected(&d, "20", None).unwrap();
    change(&d.join("02.tiff"), |b| b[0] ^= 1);
    let failing = |p: &Path| -> io::Result<(Box<dyn Source>, u64)> {
        let f = std::fs::File::open(p)?;
        let n = f.metadata()?.len();
        let bad = name_of(p) == "02.tiff" && d.join("02.tiff.damaged").exists();
        Ok((Box::new(Failing(f, if bad { 0..512 } else { 0..0 })), n))
    };
    let e = repair_within(&d, MEMORY, &failing, &Told::default()).unwrap_err();
    assert!(e.to_string().contains("not to be trusted"), "{e:#}");
}

#[test]
fn what_parity_costs_and_is_worth() {
    let d = roll("parity-cost");
    let frame = cost(&d, Amount::Frame).unwrap();
    // The first frame: 25 blocks of its scan, 2 of its infrared pass.
    assert_eq!(frame, Cost { bytes: 27 * 16384, frames: 1 });
    assert_eq!(cost(&d, Amount::Percent(10)).unwrap().frames, 0);
    assert_eq!(cost(&d, Amount::Percent(100)).unwrap().frames, 1);
    assert_eq!(cost(&d.join("none"), Amount::Frame), None);
}

/// By default, any frame lost whole can be made again, however few there are.
#[test]
fn the_usual_parity_is_enough_for_a_frame() {
    assert_eq!(parse_amount("usual"), Ok(Amount::Usual));
    let recovery = |frames: u32, a| Plan::new(&(1..=frames).map(|n| (n, 30_000_000)).collect::<Vec<_>>(), a).unwrap().recovery;
    for few in [1, 2, 9] {
        assert_eq!(recovery(few, Amount::Usual), recovery(few, Amount::Frame));
    }
    assert!(recovery(36, Amount::Usual) == recovery(36, Amount::Percent(10)) && recovery(36, Amount::Usual) > recovery(36, Amount::Frame));
    let d = roll("parity-usual");
    protected(&d, "usual", None).unwrap();
    let whole = bytes(&d);
    std::fs::remove_file(d.join("01.tiff")).unwrap();
    std::fs::remove_file(d.join("01-ir.tiff")).unwrap();
    repaired(&d).unwrap();
    assert!(bytes(&d) == whole);
}

/// The date is that of the last time all was well, not of a check that
/// found damage.
#[test]
fn when_the_scans_were_last_intact_is_kept() {
    let d = roll("parity-last");
    let kept = d.join(INTACT);
    let old = || std::fs::write(&kept, "time = 86400\n").unwrap();
    assert_eq!(last_intact(&d), None);
    protected(&d, "usual", None).unwrap();
    assert!(last_intact(&d).unwrap() > 1_700_000_000);
    old();
    change(&d.join("01.tiff"), |b| b[0] ^= 1);
    let (ok, said) = verified(&d);
    assert!(!ok && said.contains("All were intact on 1970-01-02"), "{said}");
    protected(&d, "usual", None).unwrap_err();
    assert_eq!(last_intact(&d), Some(86400));
    repaired(&d).unwrap();
    assert!(last_intact(&d).unwrap() > 86400);
    for work in [&(|| verified(&d).0) as &dyn Fn() -> bool, &|| protected(&d, "usual", None).is_ok(), &|| repaired(&d).is_ok()] {
        old();
        assert!(work() && last_intact(&d).unwrap() > 86400);
    }
    // Protected without having been checked: not known to be intact.
    old();
    for f in parity_files(&d) {
        change(&d.join(f), |b| b.fill(0));
    }
    protected(&d, "usual", None).unwrap();
    assert_eq!(last_intact(&d), Some(86400));
    // Nonsense there; then a place that cannot be written: checked anyway.
    for text in ["time = -5", "time = \"x\"", "\0", &"#".repeat(2000), "time = 9223372036854775807"] {
        std::fs::write(&kept, text).unwrap();
        last_intact(&d).map(day);
    }
    std::fs::remove_file(&kept).unwrap();
    std::fs::create_dir(&kept).unwrap();
    let (ok, said) = verified(&d);
    assert!(ok && said.contains("not kept"), "{said}");
}

#[cfg(unix)]
#[test]
fn the_date_is_not_written_through_a_link() {
    let (d, elsewhere) = (roll("parity-last-link"), tmp_dir("parity-last-elsewhere"));
    std::os::unix::fs::symlink(&*elsewhere, d.join(".plenka")).unwrap();
    protected(&d, "usual", None).unwrap();
    assert_eq!(std::fs::read_dir(&*elsewhere).unwrap().count(), 0);
}
