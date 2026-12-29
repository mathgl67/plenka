// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

use super::*;
use crate::settings_file::SettingsFile;
use crate::testutil::{tmp_dir, TmpDir};

fn map(s: &str) -> BTreeMap<u32, u32> {
    parse_moves(s).unwrap()
}

const SETTINGS: &str = "# mine\nexposure = 0.5\n\n# the first\n[frames.1]\ncontrast = 0.2 # soft\n\n[frames.3]\nmirror = true\n";
const INFO: &str = "film = \"HP5\"\n\n[frames.1]\nnote = \"one\"\n";

/// A roll of three frames, each file holding its first name; frame 2 has
/// no infrared pass.
fn roll(name: &str) -> TmpDir {
    let d = tmp_dir(name);
    for f in ["01.tiff", "01-ir.tiff", "02.tiff", "03.tiff", "03-ir.tiff"] {
        std::fs::write(d.join(f), f).unwrap();
    }
    std::fs::write(d.join("plenka.toml"), SETTINGS).unwrap();
    std::fs::write(d.join("roll.toml"), INFO).unwrap();
    d
}

/// Every file of the folder's top level, with its text.
fn state(d: &Path) -> BTreeMap<String, String> {
    let files = std::fs::read_dir(d).unwrap().flatten().filter(|e| e.file_type().unwrap().is_file());
    files.map(|e| (e.file_name().into_string().unwrap(), std::fs::read_to_string(e.path()).unwrap())).collect()
}

fn backwards() -> Renumbering {
    Renumbering::new(&[1, 2, 3], &reversed(&[1, 2, 3])).unwrap()
}

#[test]
fn numbers_asked_for() {
    assert_eq!(reversed(&[7, 2, 4]), map("2=7,4=4,7=2"));
    assert_eq!(numbered_from(&[2, 5, 3], 10), map("2=10,3=11,5=12"));
    // Past the end, and taken by a frame that keeps it: told by frame.
    assert_eq!(conflicts(&[1, 2, 3], &map("1=2")), BTreeSet::from([1, 2]));
    assert_eq!(conflicts(&[1, 2], &BTreeMap::from([(1, 0)])), BTreeSet::from([1]));
    assert_eq!(conflicts(&[1, 2], &numbered_from(&[1, 2], LAST_NUMBER)), BTreeSet::from([2]));
    assert!(conflicts(&[1, 2, 3], &map("1=3,3=1")).is_empty());
    for (frames, wanted, why) in [(&[1, 2][..], map("1=2"), "two frames would be number 2"), (&[1], map("4=5"), "no frame 4"), (&[1, 1], map("1=2"), "same number"), (&[1], BTreeMap::from([(1, 0)]), "not a frame number")] {
        assert!(Renumbering::new(frames, &wanted).unwrap_err().to_string().contains(why), "{why}");
    }
    for bad in ["1", "0=2", "1=x", "1=2,1=3", "1=4294967295"] {
        assert!(parse_moves(bad).is_err(), "{bad}");
    }
}

/// Numbers no frame leaves give theirs to what the settings held there.
#[test]
fn always_undone_by_its_inverse() {
    let how = Renumbering::new(&[1, 2], &map("1=5,2=6")).unwrap();
    assert_eq!(how.changes(), [(1, 5), (2, 6)]);
    let text = "[frames.1]\nmirror = true\n\n[frames.5]\ncontrast = 0.5\n";
    let after = how.settings(text).unwrap();
    let f = SettingsFile::parse(&after, "t").unwrap();
    assert!(f.frames[&5].contains_key("mirror") && f.frames[&1].contains_key("contrast"), "{after}");
    let back = SettingsFile::parse(&how.inverse().settings(&after).unwrap(), "t").unwrap();
    assert_eq!(back.frames, SettingsFile::parse(text, "t").unwrap().frames);
    assert_eq!(how.inverse().inverse(), how);
    // Undone once frame 2, now 6, was deleted and another scanned.
    assert_eq!(how.inverse().on(&[7, 5]).changes(), [(5, 1)]);
}

#[test]
fn the_texts_keep_their_comments() {
    let how = backwards();
    assert_eq!(how.settings(SETTINGS).unwrap(), SETTINGS.replace("[frames.1]", "[frames.9]").replace("[frames.3]", "[frames.1]").replace("[frames.9]", "[frames.3]"));
    // As a number, inline, and nothing to move.
    assert_eq!(how.info("[frames.01]\nnote = \"a\"\n").unwrap(), "[frames.3]\nnote = \"a\"\n");
    assert!(how.info("frames = { 1 = { note = \"a\" } }\n").unwrap().contains("3 ="));
    assert_eq!(how.info("film = \"HP5\"\n").unwrap(), "film = \"HP5\"\n");
    assert!(how.info("[frames.1]\nnote = \"a\"\n[frames.01]\nnote = \"b\"\n").is_err());
}

/// Whatever `rotate` says, each frame is turned as it was, and so is the next
/// one scanned.
#[test]
fn every_frame_stays_turned_as_it_was() {
    let all: Vec<u32> = (1..=5).collect();
    let hows = [reversed(&all), map("1=2,2=1"), numbered_from(&all, 11)].map(|w| Renumbering::new(&all, &w).unwrap());
    let texts = ["\"90\"", "90", "\"0,90,180\"", "[\"0\", \"90,2=270\", \"180\"]", "[0, 90]", "\"3=90,auto,180\"", "\"0,90,180,270,0,90,180\"", "\"1=90\""];
    for how in &hows {
        for text in texts {
            let before = format!("rotate = {text} # turned\n");
            let after = how.settings(&before).unwrap();
            assert!(after.contains("# turned"), "{after}");
            let args = |t: &str| SettingsFile::parse(t, "t").unwrap().resolve(&Default::default(), "t").unwrap().roll;
            let (a, b) = (args(&before), args(&after));
            let mut order: Vec<u32> = all.iter().map(|&n| how.of(n)).collect();
            order.sort_unstable();
            for (i, &n) in all.iter().enumerate() {
                let place = order.iter().position(|&m| m == how.of(n)).unwrap();
                assert_eq!(a.rotation(i, n), b.rotation(place, how.of(n)), "{before}{after}frame {n}");
            }
            assert_eq!(a.rotation(5, 99), b.rotation(5, 99), "{before}{after}");
        }
    }
    // What plenka does not read stays, for its error.
    assert_eq!(backwards().settings("rotate = \"45,0\"\n").unwrap(), "rotate = \"45,0\"\n");
}

#[test]
fn a_roll_renumbered_and_back() {
    let d = roll("renumber");
    let before = state(&d);
    apply(&d, &backwards()).unwrap();
    let after = state(&d);
    let of = |n: &str| after.get(n).map(String::as_str);
    assert_eq!((new_name("01-raw.dng", 3).as_deref(), of_a_scan("01-raw.dng")), (Some("03-raw.dng"), Some(1)));
    assert_eq!((of("01.tiff"), of("01-ir.tiff"), of("02.tiff"), of("03.tiff"), of("03-ir.tiff")), (Some("03.tiff"), Some("03-ir.tiff"), Some("02.tiff"), Some("01.tiff"), Some("01-ir.tiff")));
    assert_eq!(after.len(), before.len());
    assert!(of("roll.toml").unwrap().contains("[frames.3]\nnote"));
    assert!(!d.join(JOURNAL).exists());
    apply(&d, &backwards().inverse()).unwrap();
    assert_eq!(state(&d), before);
    assert_eq!(done(&d).unwrap().len(), 2);
    // Nothing to change: nothing done.
    apply(&d, &Renumbering::new(&[1, 2, 3], &BTreeMap::new()).unwrap()).unwrap();
    assert_eq!(done(&d).unwrap().len(), 2);
}

/// An older roll's names, `.tif`, a frame with an infrared pass taking the
/// number of one without; no settings.
#[test]
fn names_keep_their_prefix() {
    let d = tmp_dir("renumber-prefix");
    for f in ["2026-014-01.tif", "2026-014-02.tiff", "2026-014-02-ir.tiff", "2026-014-preview-04.tiff"] {
        std::fs::write(d.join(f), f).unwrap();
    }
    apply(&d, &Renumbering::new(&[1, 2], &map("1=2,2=1")).unwrap()).unwrap();
    assert_eq!(state(&d).into_keys().collect::<Vec<_>>(), ["2026-014-01-ir.tiff", "2026-014-01.tiff", "2026-014-02.tif", "2026-014-preview-04.tiff"]);
}

/// What would not end well is refused, nothing touched.
#[test]
fn refused_before_anything_moves() {
    type Prepare = fn(&Path);
    let shift = || Renumbering::new(&[1, 2, 3], &numbered_from(&[1, 2, 3], 4)).unwrap();
    let cases: [(&str, Prepare); 6] = [
        ("no longer those", |d| std::fs::write(d.join("04.tiff"), "x").unwrap()),
        ("05-ir.tiff already exists", |d| std::fs::write(d.join("05-ir.tiff"), "x").unwrap()),
        (".04.tiff.renumbering already exists", |d| std::fs::write(d.join(".04.tiff.renumbering"), "x").unwrap()),
        ("plenka.toml", |d| std::fs::write(d.join("plenka.toml"), "exposure = \"much\"").unwrap()),
        ("roll.toml", |d| std::fs::write(d.join("roll.toml"), "film = ").unwrap()),
        ("renumbered.toml", |d| {
            std::fs::create_dir(d.join(".plenka")).unwrap();
            std::fs::write(d.join(LOG), "x").unwrap();
        }),
    ];
    for (why, prepare) in cases {
        let d = roll("renumber-refused");
        prepare(&d);
        let before = state(&d);
        let e = format!("{:#}", apply(&d, &shift()).unwrap_err());
        assert!(e.contains(why), "{why}: {e}");
        assert_eq!(state(&d), before, "{why}");
        assert!(!d.join(JOURNAL).exists());
    }
}

/// Cut short after any of its renames or writes, it is ended the same.
#[test]
fn cut_short_anywhere_it_is_ended() {
    let whole = roll("renumber-whole");
    apply(&whole, &backwards()).unwrap();
    let want = state(&whole);
    let j = |d: &Path| {
        let name = |s: &str, n| (s.to_string(), new_name(s, n).unwrap());
        let files = vec![name("01.tiff", 3), name("01-ir.tiff", 3), name("03.tiff", 1), name("03-ir.tiff", 1)];
        let text = |f: &str| std::fs::read_to_string(d.join(f)).unwrap();
        let how = backwards();
        Journal { step: Step::Out, before: 0, files, settings: how.settings(&text("plenka.toml")).ok(), info: how.info(&text("roll.toml")).ok(), how }
    };
    for cut in 0..=11 {
        let d = roll("renumber-cut");
        let journal = j(&d);
        journal.write(&d).unwrap();
        for (old, new) in journal.files.iter().take(cut) {
            rename(&d.join(old), &away(&d, new)).unwrap();
        }
        if cut >= 5 {
            write_texts(&d, journal.settings.as_deref(), None).unwrap();
        }
        if cut >= 6 {
            write_texts(&d, None, journal.info.as_deref()).unwrap();
            Journal { step: Step::In, ..journal.clone() }.write(&d).unwrap();
        }
        for (_, new) in journal.files.iter().take(cut.saturating_sub(6)) {
            rename(&away(&d, new), &d.join(new)).unwrap();
        }
        if cut == 11 {
            // Kept in the log, the journal still there.
            come_in(&d, &journal).unwrap();
            Journal { step: Step::In, ..journal.clone() }.write(&d).unwrap();
        }
        assert!(resume(&d).unwrap(), "{cut}");
        assert_eq!(state(&d), want, "{cut}");
        assert_eq!(done(&d).unwrap(), [backwards()], "{cut}");
        assert!(!resume(&d).unwrap());
    }
}

/// A rename that fails on the way: all as it was.
#[test]
fn a_failure_goes_back() {
    let d = roll("renumber-back");
    let before = state(&d);
    let how = backwards();
    let mut j = Journal { step: Step::Out, before: 0, files: vec![("01.tiff".into(), "03.tiff".into()), ("09.tiff".into(), "08.tiff".into())], settings: None, info: None, how };
    j.write(&d).unwrap();
    assert!(go_out(&d, &j).is_err());
    assert!(!d.join("01.tiff").exists());
    go_back(&d, &j, Some(SETTINGS), Some(INFO)).unwrap();
    assert_eq!(state(&d), before);
    assert!(!d.join(JOURNAL).exists());
    // Never over a file that came meanwhile.
    j.files.truncate(1);
    std::fs::write(away(&d, "03.tiff"), "other").unwrap();
    assert!(go_out(&d, &j).unwrap_err().to_string().contains("already exists"));
    assert_eq!(std::fs::read_to_string(away(&d, "03.tiff")).unwrap(), "other");
}

/// A file that cannot be written, met with the scans out of their names: all
/// as it was, and done once it can.
#[test]
fn a_read_only_file_loses_nothing() {
    for name in ["plenka.toml", "roll.toml"] {
        let d = roll("renumber-read-only");
        let before = state(&d);
        let path = d.join(name);
        let free = std::fs::metadata(&path).unwrap().permissions();
        let mut locked = free.clone();
        locked.set_readonly(true);
        std::fs::set_permissions(&path, locked).unwrap();
        if std::fs::File::options().write(true).open(&path).is_ok() {
            // Root writes everywhere.
            return;
        }
        let e = format!("{:#}", apply(&d, &backwards()).unwrap_err());
        assert!(e.contains("nothing was renumbered") && e.contains(name), "{e}");
        assert_eq!(state(&d), before);
        assert!(!pending(&d));
        std::fs::set_permissions(&path, free).unwrap();
        apply(&d, &backwards()).unwrap();
        assert_ne!(state(&d), before);
    }
}

/// A journal or a log from elsewhere moves nothing but this roll's scans.
#[test]
fn a_forged_journal_is_refused() {
    let d = roll("renumber-forged");
    std::fs::create_dir(d.join(".plenka")).unwrap();
    let before = state(&d);
    let head = "moves = \"1=3,3=1\"\nframes = \"1,2,3\"\nstep = \"out\"\nbefore = 0\n";
    let files = |a: &str, b: &str| format!("{head}files = [[{a:?}, {b:?}]]\n");
    let bad = [
        "x".to_string(),
        head.into(),
        files("../01.tiff", "../03.tiff"),
        files("/tmp/01.tiff", "/tmp/03.tiff"),
        files("..\\01.tiff", "..\\03.tiff"),
        files("01.tiff", "../03.tiff"),
        files("01.tiff", "02.tiff"),
        files("plenka.toml", "roll.toml"),
        files("01.tiff", "03.tiff").replace("1=3,3=1", "1=3"),
        files("01.tiff", "03.tiff").replace("\"out\"", "\"up\""),
        files("01.tiff", "03.tiff").replace("before = 0", "before = -1"),
        format!("{}settings = \"exposure = 'x'\"\n", files("01.tiff", "03.tiff")),
    ];
    for text in bad {
        std::fs::write(d.join(JOURNAL), &text).unwrap();
        assert!(resume(&d).is_err(), "{text}");
        assert_eq!(state(&d), before, "{text}");
    }
}

/// A journal and a log with bytes changed: refused, or the scans still all
/// there, each once.
#[test]
fn damaged_journals_lose_no_scan() {
    let d = roll("renumber-damaged");
    apply(&d, &backwards()).unwrap();
    let log = std::fs::read(d.join(LOG)).unwrap();
    let name = |s: &str, n| (s.to_string(), new_name(s, n).unwrap());
    let files = vec![name("01.tiff", 3), name("01-ir.tiff", 3), name("03.tiff", 1), name("03-ir.tiff", 1)];
    Journal { step: Step::Out, how: backwards(), before: 1, files, settings: Some(SETTINGS.into()), info: Some(INFO.into()) }.write(&d).unwrap();
    let journal = std::fs::read(d.join(JOURNAL)).unwrap();
    let mut seed = 7u32;
    let mut random = |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % n
    };
    let (mut refused, mut ended) = (0, 0);
    for round in 0..400 {
        let d = roll("renumber-damaged-one");
        let scans = |d: &Path| {
            let mut held: Vec<String> = state(d).into_iter().filter(|(n, _)| n.contains(".tiff")).map(|(_, text)| text).collect();
            held.sort();
            held
        };
        let before = scans(&d);
        std::fs::create_dir(d.join(".plenka")).unwrap();
        let (mut j, mut l) = (journal.clone(), log.clone());
        let bytes = if round % 4 == 0 { &mut l } else { &mut j };
        for _ in 0..1 + random(3) {
            let at = random(bytes.len());
            bytes[at] = b"0123456789=,\"[]./x\n"[random(19)];
        }
        std::fs::write(d.join(JOURNAL), &j).unwrap();
        std::fs::write(d.join(LOG), &l).unwrap();
        match resume(&d) {
            Ok(_) => ended += 1,
            Err(_) => refused += 1,
        }
        assert_eq!(scans(&d), before, "{}", String::from_utf8_lossy(&j));
    }
    assert!(refused > 50 && ended > 20, "{refused} refused, {ended} ended");
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let out = tmp_dir("renumber-out");
    // Settings shared with other rolls.
    let d = roll("renumber-links");
    std::fs::rename(d.join("plenka.toml"), out.join("plenka.toml")).unwrap();
    symlink(out.join("plenka.toml"), d.join("plenka.toml")).unwrap();
    assert!(apply(&d, &backwards()).unwrap_err().to_string().contains("other rolls"));
    assert_eq!(std::fs::read_to_string(out.join("plenka.toml")).unwrap(), SETTINGS);
    // Nor by a journal that came with the roll.
    std::fs::create_dir(d.join(".plenka")).unwrap();
    std::fs::write(d.join(JOURNAL), "moves = \"1=3,3=1\"\nframes = \"1,2,3\"\nstep = \"in\"\nbefore = 0\nfiles = []\nsettings = \"exposure = 2.0\"\n").unwrap();
    for step in ["in", "out"] {
        let text = std::fs::read_to_string(d.join(JOURNAL)).unwrap().replace("\"in\"", &format!("{step:?}"));
        std::fs::write(d.join(JOURNAL), text).unwrap();
        assert!(resume(&d).unwrap_err().to_string().contains("other rolls"), "{step}");
        assert_eq!(std::fs::read_to_string(out.join("plenka.toml")).unwrap(), SETTINGS);
    }
    assert!(pending(&d));
    // plenka's own folder, led elsewhere.
    let d = roll("renumber-links-2");
    symlink(&*out, d.join(".plenka")).unwrap();
    assert!(apply(&d, &backwards()).unwrap_err().to_string().contains("outside"));
    assert!(d.join("01.tiff").exists() && !out.join("renumbering.toml").exists());
}

/// A version kept before a renumbering is restored for the frames as they
/// are numbered now.
#[test]
fn the_history_follows() {
    let d = roll("renumber-history");
    let old = crate::history::snapshot(&d, true, "old").unwrap().unwrap();
    apply(&d, &backwards()).unwrap();
    let files = crate::history::load(&old).unwrap();
    assert_eq!(files, crate::history::Files::read(&d).unwrap());
    // The same thing once translated: not kept twice.
    assert_eq!(crate::history::snapshot(&d, false, "opened").unwrap(), None);
    // The old text again, for other frames now: kept.
    std::fs::write(d.join("plenka.toml"), SETTINGS).unwrap();
    let new = crate::history::snapshot(&d, false, "opened").unwrap().unwrap();
    assert_eq!(crate::history::load(&new).unwrap().settings.as_deref(), Some(SETTINGS));
    assert_eq!(crate::history::list(&d)[0], new);
}

#[test]
fn strips_by_the_scans_places() {
    let d = tmp_dir("renumber-strips");
    let scan = |n: u32, y: Option<f64>| {
        let path = d.join(format!("{n:02}.tiff"));
        let meta = crate::tiff::ScanMeta { position_mm: y.map(|y| (2.0, y)), ..Default::default() };
        let img = crate::convert::tests::image16(2, 2, 1, |_, _, _| 0.5);
        crate::tiff::write_scan(std::fs::File::create(&path).unwrap(), &img, &meta, Default::default()).unwrap();
        (n, path)
    };
    let mut scans: Vec<_> = [16.0, 54.0, 91.0, 16.0, 54.0].iter().zip(1..).map(|(&y, n)| scan(n, Some(y))).collect();
    assert_eq!(strips_reversed(&scans, &[1, 2, 3, 4, 5]).unwrap(), map("1=3,2=2,3=1,4=5,5=4"));
    assert_eq!(strips_reversed(&scans, &[1, 2, 4]).unwrap(), map("1=2,2=1,4=4"));
    scans.push(scan(6, None));
    assert!(strips_reversed(&scans, &[1]).is_err());
}

/// Strips across the holder: the scans' own sizes tell it.
#[test]
fn strips_across_by_the_scans_places() {
    let d = tmp_dir("renumber-across");
    let scan = |(n, (x, y)): (u32, (f64, f64))| {
        let path = d.join(format!("{n:02}.tiff"));
        let meta = crate::tiff::ScanMeta { position_mm: Some((x, y)), ..Default::default() };
        // 86 x 58 mm at 10 dpi.
        let img = plenka_drivers::esci::job::Image { resolution: 10, ..crate::convert::tests::image16(34, 23, 1, |_, _, _| 0.5) };
        crate::tiff::write_scan(std::fs::File::create(&path).unwrap(), &img, &meta, Default::default()).unwrap();
        let (l, t, w, h) = crate::tiff::read_place(&path).unwrap().unwrap();
        assert!((l - x).abs() < 0.01 && (t - y).abs() < 0.01 && (w - 86.36).abs() < 0.01 && (h - 58.42).abs() < 0.01);
        (n, path)
    };
    let scans: Vec<_> = (1..).zip([(20.0, 15.0), (107.0, 15.0), (20.0, 100.0), (107.0, 100.0)]).map(scan).collect();
    assert_eq!(strips_reversed(&scans, &[1, 2, 3, 4]).unwrap(), map("1=2,2=1,3=4,4=3"));
}

#[test]
fn from_the_command_line() {
    use clap::Parser;
    #[derive(Parser)]
    struct Cli {
        #[command(flatten)]
        args: RenumberArgs,
    }
    let d = roll("renumber-cli");
    let run = |flags: &[&str]| -> Result<Vec<String>> {
        let args = Cli::try_parse_from([&["renumber", d.to_str().unwrap()][..], flags].concat())?.args;
        let r = crate::progress::tests::Recorder::default();
        super::run(&args, &r)?;
        Ok(r.lines.take())
    };
    let before = state(&d);
    assert!(run(&["--reverse", "--dry-run"]).unwrap().iter().any(|l| l == "  frame 1 -> 3"));
    assert_eq!(state(&d), before);
    for (flags, why) in [
        (&[][..], "required"),
        (&["--reverse", "--first", "2"], "cannot be used"),
        (&["--map", "1=3", "--frames", "1"], "cannot be used"),
        (&["--first", "0"], "invalid value"),
        (&["--reverse", "--frames", "3-1"], "expected frame numbers"),
        (&["--reverse", "--frames", "7-4000000000"], "no frame 7 to 4000000000"),
        (&["--reverse", "--frames", "1,8"], "no frame 8"),
        (&["--first", "3", "--frames", "1-2"], "two frames would be number 3"),
        (&["--reverse-strips"], "do not say where"),
    ] {
        let e = format!("{:#}", run(flags).unwrap_err());
        assert!(e.contains(why), "{flags:?}: {e}");
        assert_eq!(state(&d), before);
    }
    assert_eq!(run(&["--reverse", "--frames", "8"]).unwrap_err().to_string(), "the roll has no frame 8");
    run(&["--first", "11", "--frames", "2-3"]).unwrap();
    assert_eq!(files::roll_scans(&d).iter().map(|(n, _)| *n).collect::<Vec<_>>(), [1, 11, 12]);
    run(&["--map", "11=2,12=3"]).unwrap();
    assert_eq!(state(&d), before);
    assert!(run(&["--first", "1"]).unwrap()[0].contains("already"));
    let none = tmp_dir("renumber-cli-none");
    for (roll, why) in [(none.to_path_buf(), "no scans"), (none.join("x"), "not a roll's folder")] {
        let args = RenumberArgs { roll, reverse: true, reverse_strips: false, first: None, map: None, frames: None, dry_run: false };
        assert!(super::run(&args, &crate::progress::Stderr).unwrap_err().to_string().contains(why));
    }
}
