// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! The driver against VueScan's commands, and whole scans on the simulator.

use super::simulator::{Sim, World};
use super::*;
use crate::esci::job::gamma;
use std::cell::RefCell;
use std::rc::Rc;

fn open(w: &Rc<RefCell<World>>) -> Canon<Sim> {
    let mut s = Canon::new(Sim(w.clone())).unwrap();
    s.prepare().unwrap();
    w.borrow_mut().told.clear();
    s
}

/// The commands told since the last call, as `testdata/` writes them.
fn told(w: &Rc<RefCell<World>>) -> Vec<String> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for c in w.borrow_mut().told.drain(..) {
        match out.last_mut() {
            Some((last, n)) if *last == c => *n += 1,
            _ => out.push((c, 1)),
        }
    }
    out.into_iter().map(|(c, n)| if n > 1 { format!("{c} x{n}") } else { c }).collect()
}

fn recorded(text: &str) -> Vec<&str> {
    text.lines().filter(|l| !l.starts_with('#')).collect()
}

fn gray(_: f64, _: f64, _: usize) -> f64 {
    0.5
}

#[test]
fn the_commands_of_vuescan() {
    let w = World::new(gray);
    let mut s = open(&w);
    let on = &mut |_| true;
    s.focus(&STRIP.whole(1)).unwrap();
    // VueScan asks for the state once more, at the end.
    assert_eq!(told(&w), recorded(include_str!("testdata/focus.txt"))[..10]);
    s.pass(&STRIP.whole(1), 500, VISIBLE, PREVIEW_SPEED, 0x76, on).unwrap().unwrap();
    assert_eq!(told(&w), recorded(include_str!("testdata/preview.txt"))[..14]);
    let part = Window { position: 3000, x: 104, y: 120, width: 3744, lines: 5744 };
    s.pass(&part, 2000, VISIBLE, FRAME_SPEED, 0x70, on).unwrap().unwrap();
    assert_eq!(told(&w), recorded(include_str!("testdata/frame.txt"))[..14]);
    s.pass(&part, 2000, INFRARED, INFRARED_SPEED, 0x70 - INFRARED_FOCUS, on).unwrap().unwrap();
    assert_eq!(told(&w), recorded(include_str!("testdata/infrared.txt"))[..14]);
}

fn request(resolution: u32, area: Option<(f64, f64, f64, f64)>) -> ScanRequest {
    ScanRequest { source: Source::Transparency, color: ColorFormat::Rgb48, resolution, area, gamma: gamma::LINEAR, film_type: FilmType::Negative, ..Default::default() }
}

fn px(i: &Image, x: usize, y: usize, c: usize) -> f64 {
    let n = i.color.samples_per_pixel() as usize;
    let at = 2 * ((y * i.width as usize + x) * n + c);
    u16::from_le_bytes([i.data[at], i.data[at + 1]]) as f64
}

/// Light that tells the place.
fn slope(x: f64, y: f64, c: usize) -> f64 {
    if c == 3 { 0.1 } else { 0.05 + 0.3 * x + 0.05 * y }
}

#[test]
fn a_frame_is_where_the_preview_shows_it() {
    let w = World::new(slope);
    let mut s = open(&w);
    let mut last = (0, 0);
    let whole = s.scan_image(&request(500, None), &mut |a, b| { last = (a, b); true }).unwrap().unwrap();
    assert_eq!((whole.width, whole.height), (500, 4480));
    assert_eq!(last.0, last.1);
    // Every picture's light, whatever its color, at its own place.
    let level = |x: f64, y: f64| slope(x, y, 0) * 2000.0 * 6.0 * 4.0;
    for (x, y) in [(20, 10), (400, 700), (250, 1800), (100, 4400)] {
        for c in 0..3 {
            let want = level(x as f64 / 500.0, y as f64 / 500.0);
            assert!((px(&whole, x, y, c) - want).abs() < 60.0, "{x} {y} {c}: {} for {want}", px(&whole, x, y, c));
        }
    }
    // Between two windows, black; not in an opening when asked, and the
    // carriage only goes forward.
    told(&w);
    let across = s.scan_image(&ScanRequest { across_windows: true, ..request(500, None) }, &mut |a, b| { last = (a, b); true }).unwrap().unwrap();
    assert_eq!((across.width, across.height, last.0), (500, 4480, last.1));
    for (i, y) in [743, 1490, 2240, 2988, 3738].into_iter().enumerate() {
        assert_eq!(px(&whole, 250, y, 1), 0.0, "{y}");
        let seen = if i % 2 == 0 { level(0.5, y as f64 / 500.0) } else { 0.0 };
        assert!((px(&across, 250, y, 1) - seen).abs() < 60.0, "{y}: {} for {seen}", px(&across, 250, y, 1));
    }
    let moves: Vec<String> = told(&w).into_iter().filter(|c| c.starts_with("> e6 0104")).collect();
    assert!(moves.len() == 9 && moves.is_sorted(), "{moves:?}");
    let area = (0.1, 3.3, 0.8, 1.2);
    let (rgb, ir) = s.scan_ice(&request(1000, Some(area)), ColorFormat::Gray16, false, &mut |_, _| true).unwrap().unwrap();
    assert_eq!((rgb.width, rgb.height, ir.width, ir.height), (800, 1200, 800, 1200));
    for c in 0..3 {
        assert!((px(&rgb, 300, 500, c) - level(0.4, 3.8)).abs() < 60.0);
    }
    assert!((px(&ir, 300, 500, 0) - 0.1 * 2000.0 * 12.0 * 4.0 * INFRARED_GAIN).abs() < 20.0);
    // The focus of a picture is searched once.
    let searches = |w: &Rc<RefCell<World>>| told(w).iter().filter(|c| c.starts_with("> e0 01")).count();
    assert_eq!(searches(&w), 1);
    s.scan_image(&request(500, Some(area)), &mut |_, _| true).unwrap().unwrap();
    assert_eq!(searches(&w), 0);
    drop(s);
    assert_eq!(w.borrow().lamp, [0, 0]);
    assert_eq!(w.borrow().told.last().unwrap(), "> 17 00");
}

/// The passes captured, put together as the driver does, to look at:
/// `target/fs4000/*.raw`, what the bulk pipe gave, become `.rgb` and `.ir`.
#[test]
#[ignore = "needs the captures"]
fn captured_images() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/fs4000");
    for (file, gain, colors, to) in [("frame.raw", 1.0, &[0, 1, 2][..], "rgb"), ("infrared.raw", INFRARED_GAIN, &[0], "ir")] {
        let data = std::fs::read(dir.join(file)).unwrap();
        let raw = Raw { data: &data, dark: 40, width: 1872, step: 2 };
        assert_eq!(raw.lines(), 2864);
        let black = raw.black();
        assert!(black.iter().zip([225.0, 331.0, 357.0]).all(|(b, w): (&f64, f64)| (b - w).abs() < 20.0), "{black:?}");
        let mut out = raw.turned(gain, colors);
        if colors.len() == 1 {
            image::even_out(&mut out, raw.width, 2000);
        }
        std::fs::write(dir.join(file).with_extension(to), out).unwrap();
    }
}

#[test]
fn a_scan_cancelled_is_ended() {
    let w = World::new(gray);
    let mut s = open(&w);
    for req in [request(500, None), request(500, Some((0.0, 0.0, 0.5, 0.5)))] {
        assert!(s.scan_image(&req, &mut |_, _| false).unwrap().is_none());
        assert_eq!(told(&w).last().unwrap(), "> e4 01");
        assert!(s.state().is_ok(), "the scanner is free again");
    }
    // In the infrared.
    let req = request(500, Some((0.0, 0.0, 0.5, 0.5)));
    assert!(s.scan_ice(&req, ColorFormat::Gray16, false, &mut |a, b| 2 * a <= b).unwrap().is_none());
}

#[test]
fn a_scanner_busy_or_failing() {
    let w = World::new(gray);
    (w.borrow_mut().busy, w.borrow_mut().started) = (3, true);
    let mut s = open(&w);
    assert_eq!(s.state().unwrap(), State { holder: 1, frames: 6, position: 0, focus: 0x76 });
    for code in [0x1c, 0x1d] {
        w.borrow_mut().fails = Some((9, 0x80, code));
        assert_eq!(s.state().unwrap().holder, 1, "a holder put in or taken out is news, not a failure");
    }
    for (sense, said) in [((4, 1, 2), "sense 4 01 02"), ((9, 0x80, 0x1d), "push it in again")] {
        w.borrow_mut().fails = Some(sense);
        let e = s.scan_image(&request(500, Some((0.0, 0.0, 0.5, 0.5))), &mut |_, _| true).unwrap_err();
        assert!(e.to_string().contains(said), "{e}");
    }
    w.borrow_mut().busy = usize::MAX;
    assert!(matches!(s.state(), Err(Error::Busy)));
}

#[test]
fn a_scan_left_in_the_middle_is_ended() {
    let w = World::new(gray);
    let left = || {
        let mut s = open(&w);
        s.read_pass(&STRIP.whole(0), 500, VISIBLE, PREVIEW_SPEED, 0x76, &mut |_| false).unwrap();
        // Killed: nothing is told to the scanner.
        std::mem::forget(s);
    };
    left();
    let mut s = Canon::new(Sim(w.clone())).unwrap();
    s.prepare().unwrap();
    assert!(s.scan_image(&request(500, Some((0.0, 0.0, 0.5, 0.5))), &mut |_, _| true).unwrap().is_some());
    drop(s);
    left();
    assert!(Canon::new(Sim(w.clone())).unwrap().eject().unwrap());
}

#[test]
fn a_scanner_that_answers_nothing_is_left_alone() {
    /// Nothing answers; how many times it was asked.
    struct Mute(Rc<RefCell<usize>>);
    impl Wire for Mute {
        fn send(&mut self, _: u8, _: &[u8]) -> Result<()> {
            *self.0.borrow_mut() += 1;
            Err(Error::Timeout)
        }
        fn ask(&mut self, _: u8, _: u8, _: usize) -> Result<Vec<u8>> {
            *self.0.borrow_mut() += 1;
            Err(Error::Timeout)
        }
        fn read(&mut self, _: usize, _: &mut Vec<u8>) -> Result<()> {
            unreachable!()
        }
    }
    let asked = Rc::default();
    assert!(matches!(Canon::new(Mute(Rc::clone(&asked))), Err(Error::Timeout)));
    assert_eq!(*asked.borrow(), 1, "each would last a minute");
}

#[test]
fn holders() {
    let w = World::new(gray);
    let mut s = Canon::new(Sim(w.clone())).unwrap();
    w.borrow_mut().holder = (3, 1);
    assert!(s.prepare().unwrap_err().to_string().contains("type 3, 1 pictures"));
    w.borrow_mut().holder = (2, 4);
    s.prepare().unwrap();
    assert_eq!(s.holder(), &holder::SLIDES);
    assert!(s.eject().unwrap() && !s.eject().unwrap());
    assert!(s.prepare().unwrap_err().to_string().contains("no film holder"));
}

/// The lamp warms up during a preview: an opening read across has one light.
#[test]
fn a_cold_preview_without_a_step() {
    let w = World::new(gray);
    w.borrow_mut().cold = true;
    let preview = |across_windows| open(&w).scan_image(&ScanRequest { across_windows, ..request(500, None) }, &mut |_, _| true).unwrap().unwrap();
    let step = |i: &Image| (px(i, 250, 900, 1) / px(i, 250, 600, 1) - 1.0).abs();
    assert!(step(&preview(false)) > 0.02);
    w.borrow_mut().warmth = Duration::ZERO;
    let across = preview(true);
    assert!(step(&across) < 0.002, "{}", step(&across));
    let rows: Vec<f64> = (600..900).map(|y| px(&across, 250, y, 0)).collect();
    assert!(rows.iter().all(|r| (r / rows[0] - 1.0).abs() < 0.002), "{rows:?}");
}

/// Each slide at its place, black between them; the carriage only goes
/// forward.
#[test]
fn slides_previewed_and_scanned() {
    let w = World::new(slope);
    w.borrow_mut().holder = (2, 4);
    let mut s = open(&w);
    told(&w);
    let positive = |area| ScanRequest { film_type: FilmType::Positive, across_windows: true, ..request(500, area) };
    let whole = s.scan_image(&positive(None), &mut |_, _| true).unwrap().unwrap();
    assert_eq!((whole.width, whole.height), (500, 4383));
    let level = |x: f64, y: f64| slope(x, y, 0) * 2000.0 * 2.0 * 4.0;
    for (y, seen) in [(10, true), (900, false), (1300, true), (2100, false), (2500, true), (4300, true)] {
        let want = if seen { level(0.5, y as f64 / 500.0) } else { 0.0 };
        assert!((px(&whole, 250, y, 1) - want).abs() < 60.0, "{y}: {} for {want}", px(&whole, 250, y, 1));
    }
    let moves: Vec<String> = told(&w).into_iter().filter(|c| c.starts_with("> e6 0104")).collect();
    assert_eq!(moves, ["> e6 0104022a00", "> e6 0104053400", "> e6 0104083e00", "> e6 01040b4800"]);
    let (rgb, ir) = s.scan_ice(&positive(Some((0.0, 4.9, 1.0, 1.4))), ColorFormat::Gray16, false, &mut |_, _| true).unwrap().unwrap();
    assert_eq!((rgb.height, ir.height), (700, 700));
    assert!((px(&rgb, 250, 300, 1) - level(0.5, 5.5)).abs() < 60.0);
}

#[test]
fn what_it_cannot_do() {
    let area = Some((0.0, 0.0, 0.9, 1.4));
    let ok = request(2000, area);
    assert!(check(&ok, true, &STRIP).is_ok() && check(&request(500, None), false, &STRIP).is_ok());
    for (req, ice) in [
        (request(500, None), true),
        (request(2000, None), false),
        (request(300, area), false),
        (request(500, Some((0.0, 0.0, 0.9, 5.0))), false),
        (ScanRequest { source: Source::Flatbed, ..ok.clone() }, false),
        (ScanRequest { samples: 2, ..ok.clone() }, false),
        (ScanRequest { color: ColorFormat::Rgb24, ..ok.clone() }, false),
    ] {
        assert!(check(&req, ice, &STRIP).is_err(), "{req:?}");
    }
    assert_eq!([1, 500, 600, 4000].map(|r| native(r).unwrap()), [500, 500, 1000, 4000]);
    assert!(native(0).is_err() && native(4800).is_err());
}

#[test]
fn the_lamp_is_warm_before_a_picture() {
    let w = World::new(gray);
    w.borrow_mut().cold = true;
    let mut s = open(&w);
    let req = request(500, Some((0.0, 0.0, 0.9, 1.4)));
    let mut go = || true;
    assert!(s.warm_up(&request(500, None), &mut go).unwrap() && told(&w).is_empty(), "not for a preview");
    assert!(s.warm_up(&req, &mut go).unwrap());
    let power = w.borrow().power();
    assert!(power > 0.99 && w.borrow().time < WARM_AT_MOST, "{power} at {:?}", w.borrow().time);
    // Warm: the next pictures wait for nothing more.
    s.scan_image(&req, &mut |_, _| true).unwrap().unwrap();
    let time = w.borrow().time;
    assert!(s.warm_up(&req, &mut go).unwrap());
    assert_eq!(w.borrow().time, time);
    // Unless the infrared came between.
    s.scan_ice(&req, ColorFormat::Gray16, false, &mut |_, _| true).unwrap().unwrap();
    let time = w.borrow().time;
    assert!(s.warm_up(&req, &mut go).unwrap());
    assert_eq!(w.borrow().time - time, AFTER_INFRARED);
}

#[test]
fn a_lamp_never_steady_or_a_wait_stopped() {
    let w = World::new(gray);
    let req = request(500, Some((0.0, 0.0, 0.9, 1.4)));
    // Stopped as it begins, then as the light is read.
    for times in [0, 2] {
        let mut asked = 0;
        let mut s = open(&w);
        assert!(!s.warm_up(&req, &mut || { asked += 1; asked <= times }).unwrap());
        assert!(s.state().is_ok(), "the scanner is free");
    }
    // Its light goes on changing: not waited for without end.
    w.borrow_mut().cold = true;
    let mut s = open(&w);
    let start = w.borrow().time;
    let world = w.clone();
    let mut go = || { let mut w = world.borrow_mut(); w.warmth = if w.warmth.is_zero() { Duration::from_secs(300) } else { Duration::ZERO }; true };
    assert!(s.warm_up(&req, &mut go).unwrap());
    let took = w.borrow().time - start;
    assert!(took < WARM_AT_MOST + Duration::from_secs(30), "{took:?}");
    // No light at all.
    w.borrow_mut().film = |_, _, _| 0.0;
    assert!(open(&w).warm_up(&req, &mut || true).unwrap());
}

/// What is printed or kept of the exchanges changes nothing to them.
#[test]
fn a_scan_traced() {
    let req = request(500, Some((0.0, 0.0, 0.2, 0.2)));
    let scan = |wire: Box<dyn Wire>| {
        let mut s = Canon::new(crate::transport::Trace(wire)).unwrap();
        s.prepare().unwrap();
        assert!(s.warm_up(&req, &mut || true).unwrap());
        s.scan_image(&req, &mut |_, _| true).unwrap().unwrap().data
    };
    let w = World::new(slope);
    w.borrow_mut().busy = 2;
    assert_eq!(scan(Box::new(Sim(w.clone()))), scan(Box::new(Sim(World::new(slope)))));
    w.borrow_mut().busy = usize::MAX;
    assert!(Canon::new(crate::transport::Trace(Sim(w))).is_err());
}

/// An image of another size than asked is refused before anything is allocated for it; what
/// was exchanged is told in the log, the image by its length.
#[test]
fn an_image_of_another_size_is_refused() {
    /// The scanner, which tells images `.1` bytes a line longer and `.2` lines longer.
    struct Bent(Sim, u32, u32);
    impl Wire for Bent {
        fn send(&mut self, op: u8, data: &[u8]) -> Result<()> {
            self.0.send(op, data)
        }
        fn ask(&mut self, op: u8, page: u8, len: usize) -> Result<Vec<u8>> {
            let mut d = self.0.ask(op, page, len)?;
            if op == op::DATA_STATUS {
                for (at, more) in [(12, self.1), (16, self.2)] {
                    let told = u32::from_be_bytes(d[at..at + 4].try_into().unwrap());
                    d[at..at + 4].copy_from_slice(&told.saturating_add(more).to_be_bytes());
                }
            }
            Ok(d)
        }
        fn read(&mut self, len: usize, into: &mut Vec<u8>) -> Result<()> {
            self.0.read(len, into)
        }
    }
    let log = crate::transport::log::ExchangeLog::default();
    let scan = |line, lines| {
        let mut s = Canon::new(log.record("FS4000US", Bent(Sim(World::new(gray)), line, lines))).unwrap();
        s.prepare().unwrap();
        s.scan_image(&request(500, Some((0.0, 0.0, 0.2, 0.2))), &mut |_, _| true)
    };
    for (line, lines) in [(1, 0), (6 * 200, 0), (u32::MAX, 0), (0, 1), (0, u32::MAX)] {
        assert!(matches!(scan(line, lines), Err(Error::Protocol(e)) if e.contains("bytes for")), "{line} {lines}");
    }
    assert!(scan(0, 0).unwrap().is_some());
    let text = log.text();
    assert!(text.contains("-- FS4000US") && text.contains("< 63840 bytes") && text.lines().all(|l| l.len() < 500), "{text}");
}

/// Answers of the sizes and kinds it should never have: each said, none read past its end.
#[test]
fn answers_that_are_not_the_scanner_s() {
    struct Says { name: &'static [u8], status: Vec<u8>, state: usize }
    impl Wire for Says {
        fn send(&mut self, _: u8, _: &[u8]) -> Result<()> {
            Ok(())
        }
        fn ask(&mut self, op: u8, _: u8, _: usize) -> Result<Vec<u8>> {
            Ok(match op {
                op::INQUIRY => self.name.to_vec(),
                op::STATUS => self.status.clone(),
                _ => vec![0; self.state],
            })
        }
        fn read(&mut self, _: usize, _: &mut Vec<u8>) -> Result<()> {
            unreachable!()
        }
    }
    let known: &[u8] = b"\x06\0\0\0\0\0\0\0CANON   IX-40015G       1.06";
    let of = |name, status: &[u8]| Canon::new(Says { name, status: status.to_vec(), state: 5 });
    let said = |r: Result<Canon<Says>>| r.err().unwrap().to_string();
    assert!(said(of(b"\x06\0\0\0\0\0\0\0CANON   IX-27015C       1.06", &[0; 4])).contains("an unknown scanner: CANON IX-27015C 1.06"));
    assert!(said(of(b"CANON", &[0; 4])).contains("5 bytes instead of 36"));
    assert!(said(of(known, &[0, 4, 0, 0])).contains("status [00, 04, 00, 00]"));
    assert!(said(of(known, &[])).contains("status []"));
    let e = of(known, &[0; 4]).unwrap().state().unwrap_err().to_string();
    assert!(e.contains("5 bytes instead of 28"), "{e}");
}
