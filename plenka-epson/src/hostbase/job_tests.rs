// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

use std::collections::{HashMap, VecDeque};

use super::super::simulator::{Commands, Heard, Sent, V600};
use super::*;

fn session<T: Transport>(t: T) -> HostBase<T> {
    let mut s = HostBase::new(t);
    s.poll = Duration::ZERO;
    s
}

/// A film whose samples tell where they were taken.
fn film(x: i64, y: i64, c: usize) -> u16 {
    ((x * 31 + y * 7 + c as i64 * 5000) & 0xFFFF) as u16
}

const SMALL: Pass = Pass { mode: Mode::Full, light: Beam::Visible, film: FilmType::Negative, x: 4932, y: 1416, width: 61, height: 30 };

/// The film's lines, from the sensor's home at the scan's line 0: where
/// the calibration ends (740 steps, 1780 in infrared) and the way there.
fn expected(p: &Pass, calibrated: i64) -> Vec<u8> {
    let d = p.mode.y_divisor() as i64;
    let top = (calibrated + 768 - 349 + 32) * d + p.y as i64;
    let late = LineOffsets::at(p.mode.x_resolution(), p.mode.y_resolution()).unwrap();
    let left = p.mode.first_pixel() + p.x;
    let left = if p.light == Beam::Infrared { infrared_pixel(left as f64) as i64 - 2 } else { left as i64 };
    assert!(late.extra_lines() > 0);
    (0..p.height as i64)
        .flat_map(|y| (0..p.width as i64).flat_map(move |x| (0..3).flat_map(move |c| film(left + x, top + y, c).to_le_bytes())))
        .collect()
}

#[test]
fn passes_bring_the_film_back_line_by_line() {
    for (mode, light, home) in [(Mode::Full, Beam::Visible, 740), (Mode::Quad, Beam::Visible, 740), (Mode::Half, Beam::Visible, 740), (Mode::Full, Beam::Infrared, 1780)] {
        let p = Pass { mode, light, ..SMALL };
        // Twice as far on the same film, and on the pixel read first.
        let p = if mode == Mode::Quad { Pass { x: 2 * p.x, y: 2 * p.y, width: 122, height: 60, ..p } } else { p };
        let mut s = session(V600::new(film));
        let mut last = (0, 0);
        let image = s.pass(&p, &mut |got, total| { last = (got, total); true }).unwrap().unwrap();
        assert_eq!(last.0, last.1);
        assert!(image.columns(p.width as usize) == expected(&p, home), "{mode:?} {light:?}");
        // And again, from home.
        assert!(s.pass(&p, &mut |_, _| true).unwrap().is_some());
    }
}

#[test]
fn the_preview_starts_at_the_holders_corner() {
    let req = ScanRequest {
        source: Source::Transparency,
        color: ColorFormat::Rgb48,
        resolution: 400,
        gamma: gamma::LINEAR,
        film_type: FilmType::Negative,
        ..Default::default()
    };
    let mut s = session(V600::new(film));
    let image = s.scan_image(&req, &mut |_, _| true).unwrap().unwrap();
    assert_eq!((image.width, image.height, image.resolution), (1077, 3813, 400));
    assert_eq!(image.data.len(), 1077 * 3813 * 6);
    // 740 steps after the calibration, then 67 slowly and 128 to start;
    // three columns and a line are left out.
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1076, 3812)] {
        let at = (y * 1077 + x) * 6;
        let want: Vec<u8> = (0..3).flat_map(|c| film(2360 + 2 * (x as i64 + 3), 740 + 67 + 128 + 4 * (y as i64 + 1), c).to_le_bytes()).collect();
        assert_eq!(image.data[at..at + 6], want, "{x}, {y}");
    }
    // The mark moves the whole scan with it, and the carriages stay in
    // their range (the simulator panics outside).
    for mark in calibrate::MARK_LINES {
        let mut v = V600::new(film);
        v.mark = mark as u32;
        let mut s = session(v);
        let image = s.scan_image(&req, &mut |_, _| true).unwrap().unwrap();
        let y = 740 + 8 * (mark as i64 - 69) + 67 + 128 + 4;
        assert_eq!(image.data[..2], film(2360 + 6, y, 0).to_le_bytes(), "{mark}");
    }
    let mut s = session(V600::new(film));
    let part = ScanRequest { area: Some((0.0, 0.0, 1.0, 1.0)), ..req.clone() };
    assert!(s.scan_image(&part, &mut |_, _| true).is_err());
    assert!(s.scan_ice(&req, ColorFormat::Gray16, false, &mut |_, _| true).is_err());
    assert!(s.transport.log.is_empty());
}

/// Slides and B&W: the colors lit alike, the same image.
#[test]
fn slides_are_lit_alike_in_the_three_colors() {
    for mode in [Mode::Full, Mode::Quad, Mode::Preview] {
        let small = Pass { mode, film: FilmType::Positive, ..SMALL };
        let p = match mode {
            Mode::Preview => Pass { x: 0, y: 0, width: PREVIEW.0, height: PREVIEW.1, ..small },
            Mode::Quad => Pass { x: 2 * small.x, y: 2 * small.y, ..small },
            _ => small,
        };
        let mut s = session(V600::new(film));
        let image = s.pass(&p, &mut |_, _| true).unwrap().unwrap();
        if mode != Mode::Preview {
            assert!(image.columns(p.width as usize) == expected(&p, 740));
        }
        let log = &s.transport.log;
        // No color has a time of its own.
        assert!(log.iter().filter(|c| c.0 == 0x21).all(|c| c.1[3..12] == [0; 9]));
        assert_eq!(log.iter().find(|c| c.0 == 0x57).unwrap().1[37], 0, "film type");
        let lamp = log.iter().rev().find(|c| c.0 == 0x22).unwrap();
        let time = u16::from_le_bytes([lamp.1[6], lamp.1[7]]);
        let near = if mode != Mode::Preview { 2300..2600 } else { 1200..1400 };
        assert!(near.contains(&time), "{time}");
    }
}

#[test]
fn a_medium_format_frame_with_its_infrared() {
    let p = Pass { x: 400, width: 7087, height: 20, ..SMALL };
    let mut s = session(V600::new(film));
    for light in [Beam::Visible, Beam::Infrared] {
        let p = Pass { light, ..p };
        let home = if light == Beam::Visible { 740 } else { 1780 };
        let image = s.pass(&p, &mut |_, _| true).unwrap().unwrap();
        assert!(image.columns(p.width as usize) == expected(&p, home));
        // The last column is in the infrared image too.
        let last = infrared_pixel((p.mode.first_pixel() + p.x + p.width) as f64);
        assert!(light == Beam::Visible || last < (image.start + p.used()) as f64);
    }
}

#[test]
fn the_captured_frame_is_asked_for() {
    let captured = ScanRequest { source: Source::Transparency, color: ColorFormat::Rgb48, resolution: 3200, area: Some(CAPTURED_FRAME), gamma: gamma::LINEAR, film_type: FilmType::Negative, ..Default::default() };
    assert_eq!(full_pass(&captured, Beam::Visible).unwrap(), Pass { width: 2984, height: 4528, ..SMALL });
}

#[test]
fn a_request_with_its_infrared_pass() {
    let req = ScanRequest {
        source: Source::Transparency,
        color: ColorFormat::Rgb48,
        resolution: 3200,
        area: Some((4932.5 / 3200.0, 1416.5 / 3200.0, 40.5 / 3200.0, 20.5 / 3200.0)),
        gamma: gamma::LINEAR,
        film_type: FilmType::Negative,
        ..Default::default()
    };
    let mut s = session(V600::new(film));
    let (rgb, ir) = s.scan_ice(&req, ColorFormat::Gray16, false, &mut |_, _| true).unwrap().unwrap();
    assert_eq!((rgb.width, rgb.height, rgb.data.len()), (40, 20, 40 * 20 * 6));
    assert_eq!((ir.width, ir.height, ir.data.len()), (40, 20, 40 * 20 * 2));
    // What no capture shows is refused, before anything is sent.
    let mut s = session(V600::new(film));
    for bad in [
        ScanRequest { source: Source::TransparencyArea2, ..req.clone() },
        ScanRequest { resolution: 2400, ..req.clone() },
        ScanRequest { color: ColorFormat::Gray16, ..req.clone() },
        ScanRequest { area: None, ..req.clone() },
        ScanRequest { area: Some((1.5, 0.1, 0.5, 0.5)), ..req.clone() },
        ScanRequest { area: Some((1.5, 9.9, 0.5, 2.0)), ..req.clone() },
        ScanRequest { area: Some((2.4, 1.0, 0.5, 0.5)), ..req.clone() },
    ] {
        assert!(matches!(s.scan_image(&bad, &mut |_, _| true), Err(Error::Invalid(_))), "{bad:?}");
    }
    assert!(s.transport.log.is_empty());
}

/// 1600 dpi is read at 3200 x 1600, 6400 has its infrared from 3200.
#[test]
fn the_other_resolutions() {
    let smooth: crate::hostbase::simulator::Film = |x, _, _| x as u16;
    let req = ScanRequest {
        source: Source::Transparency,
        color: ColorFormat::Rgb48,
        resolution: 1600,
        area: Some((1.5414, 0.4427, 0.0251, 0.0251)),
        gamma: gamma::LINEAR,
        film_type: FilmType::Negative,
        ..Default::default()
    };
    let mut s = session(V600::new(smooth));
    let i = s.scan_image(&req, &mut |_, _| true).unwrap().unwrap();
    assert_eq!((i.width, i.height, i.resolution, i.data.len()), (40, 40, 1600, 40 * 40 * 6));
    let at = |d: &[u8], i: usize| u16::from_le_bytes([d[i], d[i + 1]]) as i64;
    let left = 9517 + 4932;
    assert!((0..40).all(|x| at(&i.data, 6 * x) == left + 2 * x as i64 + 1), "the mean of two columns");
    assert!(s.scan_ice(&req, ColorFormat::Gray16, false, &mut |_, _| true).is_err());

    let req = ScanRequest { resolution: 6400, ..req };
    let mut s = session(V600::new(smooth));
    let (rgb, ir) = s.scan_ice(&req, ColorFormat::Gray16, false, &mut |_, _| true).unwrap().unwrap();
    assert_eq!((rgb.width, rgb.height, rgb.resolution, rgb.data.len()), (160, 160, 6400, 160 * 160 * 6));
    assert_eq!((ir.width, ir.height, ir.resolution, ir.data.len()), (160, 160, 6400, 160 * 160 * 2));
    // Both see the same place of the film, counted in 3200 dpi pixels.
    for x in [4, 80, 150] {
        let visible = (at(&rgb.data, 6 * x) as f64 - FINE_ORIGIN as f64) / 2.0;
        let seen = infrared_pixel(visible);
        assert!((at(&ir.data, 2 * x) as f64 - seen).abs() < 1.5, "{x}: {} for {seen}", at(&ir.data, 2 * x));
    }
    let asked: Vec<u8> = s.transport.log.iter().filter(|c| c.0 == 0x57).map(|c| c.1[1]).collect();
    assert_eq!(asked, [0x19, 0x0C], "6400, then 3200 dpi");
}

#[test]
fn a_cancelled_pass_is_stopped() {
    let mut s = session(V600::new(film));
    // Several blocks: the scanner is told after the first.
    let p = Pass { width: 2984, ..SMALL };
    let mut blocks = 0;
    assert_eq!(s.pass(&p, &mut |_, _| { blocks += 1; false }).unwrap(), None);
    assert!(s.transport.cancelled && blocks == 1);
    assert!(s.pass(&SMALL, &mut |_, _| true).unwrap().is_some(), "the scanner is left in order");
}

#[test]
fn frames_near_the_top_take_the_short_move() {
    for (y, kind) in [(567, None), (568, Some(255)), (1175, Some(255)), (1225, Some(511))] {
        let p = Pass { y: y & !1, ..SMALL };
        let mut s = session(V600::new(film));
        match kind {
            None => assert!(s.pass(&p, &mut |_, _| true).is_err()),
            Some(accelerate) => {
                let image = s.pass(&p, &mut |_, _| true).unwrap().unwrap();
                assert!(image.columns(p.width as usize) == expected(&p, 740), "{y}");
                let way = s.transport.log.iter().filter(|c| c.0 == 1).nth_back(1).unwrap();
                assert_eq!(u16::from_le_bytes([way.1[6], way.1[7]]), accelerate, "{y}");
            }
        }
    }
}

/// The commands sent before the error, and the error.
fn failing(v: V600) -> (Vec<Sent>, String) {
    let mut s = session(v);
    let e = s.pass(&SMALL, &mut |_, _| true).map(|_| ()).unwrap_err().to_string();
    (s.transport.log, e)
}

#[test]
fn it_stops_at_the_first_thing_wrong() {
    let with = |change: &dyn Fn(&mut V600)| {
        let mut v = V600::new(film);
        change(&mut v);
        v
    };
    let moves = |log: &[Sent]| log.iter().filter(|c| c.0 == 0x01).count();
    // A carriage that is not where it should be: before any move, then
    // after the first.
    let (log, e) = failing(with(&|v| v.lost = -8));
    assert!(e.contains("carriages are at 0 and 8"), "{e}");
    assert_eq!(moves(&log), 0);
    // An error status, after the first move.
    let (log, e) = failing(with(&|v| v.fail = Some((12, 0x98))));
    assert!(e.contains("reports an error"), "{e}");
    assert_eq!(moves(&log), 1);
    // No light unit: nothing moves.
    let (log, e) = failing(with(&|v| v.no_lid = true));
    assert!(e.contains("lid's cable"), "{e}");
    assert_eq!(moves(&log), 0);
    // The document mat, as in the capture with it.
    let (log, e) = failing(with(&|v| v.mat = true));
    assert!(e.contains("document mat"), "{e}");
    assert_eq!(moves(&log), 3);
    assert_eq!(log.last().unwrap(), &(0x45, vec![1]), "sent home");
    // Too little light, or too much: the film is never reached.
    for brightness in [0.1, 1.8] {
        let (log, e) = failing(with(&|v| v.brightness = brightness));
        assert!(e.contains("light"), "{e}");
        assert_eq!(moves(&log), 3, "{e}");
    }
}

/// VueScan's commands for a preview, a frame and its infrared pass, as captured
/// up to the film's read: a code and its parameters, a table as its header
/// and CRC-32. The searches being the simulator's, they follow the capture.
#[test]
fn the_commands_are_the_captured_ones() {
    let frame = |light| Pass { light, width: 2984, height: 4528, ..SMALL };
    for (p, list, settled) in [
        (Pass { mode: Mode::Preview, x: 0, y: 0, width: 1080, height: 3816, ..SMALL }, include_str!("testdata/preview.txt"), vec![("red", 2092), ("green", 1372), ("blue", 1406)]),
        (frame(Beam::Visible), include_str!("testdata/visible.txt"), vec![("red", 4244), ("blue", 2816)]),
        (frame(Beam::Infrared), include_str!("testdata/infrared.txt"), vec![("gains", 0x0F1510), ("gains", 0x0F1510), ("gains", 0x020A05), ("gains", 0x020A05)]),
    ] {
        let mut v = V600::new(film);
        v.no_film = true;
        let mut s = session(v);
        let mut settled = settled.into_iter();
        s.settle = Some(Box::new(move |what, ours| {
            if what == "first pixel" {
                // VueScan starts the infrared one 8 pixels further.
                return if p.light == Beam::Infrared { 14454 } else { ours };
            }
            if what == "lamp unit" {
                return ours;
            }
            let (name, value) = settled.next().unwrap_or((what, ours));
            assert_eq!(name, what);
            value
        }));
        let e = s.pass(&p, &mut |_, _| true).unwrap_err().to_string();
        assert!(e.contains("timeout"), "{e}");
        let log = &s.transport.log;
        let list: Vec<&str> = list.lines().collect();
        for (i, ((code, sent), want)) in log.iter().zip(&list).enumerate() {
            let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02x}")).collect::<String>();
            let mut got = format!("{code:02x} {}", hex(&sent[..sent.len().min(42)]));
            let mut want = want.to_string();
            match code {
                0x84 => {
                    got = format!("84 {} {:08x}", hex(&sent[..8]), super::super::firmware::crc32(&sent[8..]));
                    // The shading is the sensor's, the first tables the
                    // program's curves: their headers only.
                    if [3, 6].contains(&sent[0]) {
                        (got, want) = (got[..19].into(), want[..19].into());
                    }
                }
                // The step is the sensor's too.
                0x41 if sent[11] == 0x83 => {
                    got.replace_range(33..34, "_");
                    want.replace_range(33..34, "_");
                }
                0x8A => (got, want) = (got[..9].into(), want[..9].into()),
                // The sensor's levels.
                0x42 => (got, want) = (got[..2].into(), want[..2].into()),
                _ => {}
            }
            assert_eq!(got.trim(), want, "command {i} of {p:?}");
        }
        assert_eq!(log.len(), list.len());
    }
}

// The replay of the captured passes: `captures/usbseq.py --replay
// target/v600-replay` writes them, with the bytes the capture lost filled
// from the line before. They hold pictures of the user's film: not in the
// repository.

struct Exchange {
    sent: Sent,
    reply: Vec<u8>,
}

struct Replay {
    commands: Commands,
    script: VecDeque<Exchange>,
    n: usize,
    out: VecDeque<u8>,
    /// Differences allowed, by what they are in: the largest seen.
    worst: HashMap<&'static str, i32>,
    /// The last levels (`1E 42`), ours and theirs, and the table's step.
    levels: Option<(Vec<i32>, Vec<i32>)>,
    white_step: i32,
    their_step: i32,
    dark_bits: u32,
    /// Epson Scan's passes: the parameters it sends otherwise than VueScan,
    /// which plenka copies at 3200 dpi, or from one day to another, are let
    /// through.
    epson: bool,
}

/// The shading's dark bits, from its window's bytes.
fn dark_bits(window: &[u8]) -> u32 {
    8 - (window[11] & 3) as u32
}

fn words(b: &[u8]) -> Vec<i32> {
    b.as_chunks::<2>().0.iter().map(|w| u16::from_le_bytes([w[0], w[1]]) as i32).collect()
}

impl Replay {
    fn compare(&mut self, ours: &Sent, theirs: &Sent, n: usize) {
        if ours.0 == 0x41 && ours.1[11] & 0x80 != 0 {
            self.dark_bits = dark_bits(&theirs.1);
            let step = |s: &Sent| 1 << (s.1[15] >> 4);
            (self.white_step, self.their_step) = (step(ours), step(theirs));
        }
        if ours == theirs {
            return;
        }
        assert_eq!(ours.0, theirs.0, "command {n}");
        if ours.0 == 0x8A && ours.1[..3] == theirs.1[..3] {
            // VueScan's last byte changes from one day to another.
            return;
        }
        if self.epson && [0x57, 0x5A].contains(&ours.0) {
            return;
        }
        if ours.0 == 0x57 && ours.1[..12] == theirs.1[..12] && ours.1[16..] == theirs.1[16..] {
            // The infrared pass's first line: see `captured_passes`.
            return;
        }
        assert_eq!(ours.1.len(), theirs.1.len(), "command {n}, 1E {:02X}", ours.0);
        let mut worst = |what, d: i32, most: i32| {
            assert!(d <= most, "command {n}: {what} differ by {d}");
            let w = self.worst.entry(what).or_default();
            *w = d.max(*w);
        };
        match ours.0 {
            // Levels measured on reads the capture cut. The white ones are
            // each color's lowest pixel: compared with the table, below.
            0x42 => {
                let (a, b) = (words(&ours.1), words(&theirs.1));
                for i in 3..9 {
                    worst("dark references", (a[i] - b[i]).abs(), 8);
                }
                self.levels = Some((a, b));
            }
            0x84 if ours.1[0] == 6 => {
                assert_eq!(ours.1[..8], theirs.1[..8], "command {n}");
                let (a, b) = self.levels.take().expect("the levels come before the table");
                let (step, their_step) = (self.white_step, self.their_step);
                let bits = self.dark_bits;
                let low = (1 << bits) - 1;
                let (ours, theirs) = (words(&ours.1[8..]), words(&theirs.1[8..]));
                for c in 0..3 {
                    let white = |step: i32, l: &[i32], t: &[i32], x: usize| l[c] + step * (t[3 * x + c] >> bits);
                    let dark = |l: &[i32], t: &[i32], x: usize| l[3 + 2 * c + x % 2] + (t[3 * x + c] & low);
                    // Padding has no word; the lowest pixel, 0, has a level.
                    let used: Vec<usize> = (0..ours.len() / 3).filter(|&x| ours[3 * x + c] > low && theirs[3 * x + c] > low).collect();
                    let spread = |mut d: Vec<i32>| {
                        d.sort_unstable();
                        (d[d.len() / 2], d[d.len() * 99 / 100].max(-d[d.len() / 100]))
                    };
                    let (middle, most) = spread(used.iter().map(|&x| white(step, &a, &ours, x) - white(their_step, &b, &theirs, x)).collect());
                    worst(["red's white", "green's white", "blue's white"][c], middle.abs(), 300);
                    worst("white, 99 % of the pixels", most, 450);
                    let (middle, most) = spread(used.iter().map(|&x| dark(&a, &ours, x) - dark(&b, &theirs, x)).collect());
                    worst("dark", middle.abs(), 3);
                    worst("dark, 99 % of the pixels", most, 12);
                }
            }
            // The tables before the scan are the program's own curves.
            0x84 if ours.1[0] == 3 => assert_eq!(ours.1[..8], theirs.1[..8], "command {n}"),
            c => panic!("command {n}, 1E {c:02X}:\n  ours   {:02x?}\n  theirs {:02x?}", &ours.1[..ours.1.len().min(80)], &theirs.1[..theirs.1.len().min(80)]),
        }
    }
}

impl Transport for Replay {
    fn write(&mut self, data: &[u8]) -> Result<()> {
        assert!(self.out.is_empty(), "command {}: {} bytes left unread", self.n, self.out.len());
        match self.commands.write(data) {
            Heard::Ack => self.out.push_back(6),
            Heard::Silent => {}
            Heard::Status => self.out.extend([0x18, 1]),
            Heard::Done(ours) => {
                let x = self.script.pop_front().unwrap_or_else(|| panic!("one command too many: 1E {:02X}", ours.0));
                self.compare(&ours, &x.sent, self.n);
                self.n += 1;
                self.out.extend(x.reply);
            }
        }
        Ok(())
    }

    fn read_exact(&mut self, len: usize) -> Result<Vec<u8>> {
        assert!(self.out.len() >= len, "command {}: {} bytes to read instead of {len}", self.n, self.out.len());
        Ok(self.out.drain(..len).collect())
    }
}

/// The passes of a file: for each command its code, what was sent and what
/// came, each after its length (u32).
fn load(path: &std::path::Path) -> Vec<Exchange> {
    let d = std::fs::read(path).unwrap();
    let mut at = 0;
    let mut part = || {
        let n = u32::from_le_bytes(d[at..at + 4].try_into().unwrap()) as usize;
        at += 4 + n;
        (d[at - n..at].to_vec(), at == d.len())
    };
    let mut out = Vec::new();
    loop {
        let (command, (sent, _), (reply, end)) = (part().0[0], part(), part());
        out.push(Exchange { sent: (command, sent), reply });
        if end {
            return out;
        }
    }
}

/// What the capture's searches found, for the driver to go on with.
fn found(script: &[Exchange]) -> HashMap<&'static str, VecDeque<u32>> {
    let mut f: HashMap<&'static str, VecDeque<u32>> = HashMap::new();
    // Slides and B&W: gains follow red's time, in two goes.
    let sent = &script.iter().find(|x| x.sent.0 == 0x57).unwrap().sent.1;
    let neutral = sent[26] != 3 && sent[37] == 0;
    let mut lit = VecDeque::from(if neutral { vec!["red"] } else { vec!["red", "green", "blue"] });
    // The last lamp time, gains and window; the lamp time of the last read
    // of the light.
    let (mut lamp, mut gains, mut window, mut read) = (0, 0, Vec::new(), 0);
    let mut dimmed = None;
    for (i, x) in script.iter().enumerate() {
        let p = &x.sent.1;
        let code = |p: &[u8]| u32::from_be_bytes([0, p[8], p[9], p[10]]);
        match x.sent.0 {
            0x22 => lamp = u16::from_le_bytes([p[6], p[7]]) as u32,
            0x41 => window = p.clone(),
            0x31 => gains = code(p),
            0x47 if window[4..6] == [0xEA, 1] => f.entry("lamp unit").or_default().push_back(u16::from_le_bytes([window[0], window[1]]) as u32),
            // 8 bits, 4 lines: the light.
            0x47 if window[8] == 1 && window[4..6] == [4, 0] => {
                read = lamp;
                if lamp == 0 || lit.is_empty() && neutral {
                    // New gains at once, or the same for good.
                    let next = &script[i + 1].sent;
                    f.entry("gains").or_default().push_back(if next.0 == 0x31 { code(&next.1) } else { gains });
                }
            }
            // The end of a search of the lamp's time.
            0x5A if read > 0 => {
                if let Some(color) = lit.pop_front() {
                    f.entry(color).or_default().push_back(read);
                } else if neutral && dimmed.is_none() {
                    // The lamp's time that comes next.
                    dimmed = script[i..].iter().find(|x| x.sent.0 == 0x22).map(|x| u16::from_le_bytes([x.sent.1[6], x.sent.1[7]]) as u32);
                }
                read = 0;
            }
            _ => {}
        }
    }
    let table = &script.iter().rev().find(|x| x.sent.0 == 0x84 && x.sent.1[0] == 7).unwrap().sent.1;
    let slot = (u16::from_le_bytes([table[24], table[25]]) as u32).saturating_sub(16) / 24;
    let start = u16::from_le_bytes([window[0], window[1]]) as u32;
    // The preview's lines do not tell a slot.
    let each = match sent[..2] {
        [0x90, 1] => 0,
        [0, 0x19] => 72,
        _ => 24,
    };
    f.entry("first pixel").or_default().push_back(start + each * slot.saturating_sub(12));
    if neutral {
        f.entry("dimmed").or_default().extend(dimmed);
        f.entry("film's light").or_default().push_back(lamp);
    }
    f
}

#[test]
#[ignore]
fn captured_passes() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/v600-replay");
    let mut files: Vec<_> = std::fs::read_dir(&dir).expect("run usbseq.py --replay first").map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "replay")).collect();
    files.sort();
    assert!(!files.is_empty());
    let mut visible: Option<Scanned> = None;
    for path in files {
        let script = load(&path);
        let p = ScanParameters::parse(&[&script.iter().find(|x| x.sent.0 == 0x57).unwrap().sent.1[..], &[0; 22]].concat()).unwrap();
        let epson = p.gamma_correction == gamma::G18;
        // Epson Scan reads 168 to 171 lines more than the image's.
        let film = script.iter().rev().find(|x| x.sent.0 == 0x41).unwrap();
        let read = u16::from_le_bytes([film.sent.1[4], film.sent.1[5]]) as u32;
        let height = match p.y_resolution {
            3200 if epson => read - 170,
            6400 => read - 420,
            _ => p.height,
        };
        // The programs start some infrared passes a few lines before the
        // visible one: the way to the film tells.
        let way = &script.iter().filter(|x| x.sent.0 == 1).nth_back(1).unwrap().sent.1;
        let way = way[0] as u32 + 256 * way[1] as u32 + way[6] as u32 + 256 * way[7] as u32 + 257;
        let y = if p.option_control == 3 { 2 * (way + ORIGIN - 768) } else { p.y_offset };
        let pass = Pass {
            mode: match p.y_resolution {
                400 => Mode::Preview,
                1600 => Mode::Half,
                6400 => Mode::Quad,
                _ => Mode::Full,
            },
            light: if p.option_control == 3 { Beam::Infrared } else { Beam::Visible },
            film: if p.film_type == 0 { FilmType::Positive } else { FilmType::Negative },
            x: p.x_offset,
            y,
            width: p.width,
            height,
        };
        let mut theirs = found(&script);
        let total = script.len();
        let script: VecDeque<Exchange> = script.into();
        let mut s = session(Replay { commands: Commands::default(), script, n: 0, out: VecDeque::new(), worst: HashMap::new(), levels: None, white_step: 8, their_step: 8, dark_bits: 5, epson });
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let label = name.clone();
        s.settle = Some(Box::new(move |what, ours| {
            let t = theirs.get_mut(what).and_then(|q| q.pop_front()).unwrap_or_else(|| panic!("{label}: no {what} left"));
            if t != ours {
                eprintln!("{label}: {what} {ours:#x} here, {t:#x} there");
            }
            if ["red", "green", "blue"].contains(&what) {
                assert!((t as f64 / ours as f64 - 1.0).abs() < 0.012, "{label}: {what} {ours} here, {t} there");
            }
            t
        }));
        let image = s.pass(&pass, &mut |_, _| true).unwrap().unwrap();
        assert_eq!(s.transport.script.len(), 0, "{name}");
        eprintln!("{name}: {total} commands, {:?}", s.transport.worst);
        let width = pass.width as usize;
        let data: Vec<u8> = if let (Beam::Infrared, Some(v)) = (pass.light, &visible) {
            // Over the visible pass before it, the same frame's.
            let ir = over(v, &image, width);
            let green: Vec<u16> = words(&v.columns(width)).as_chunks::<3>().0.iter().map(|p| p[1] as u16).collect();
            assert!(line_shift(&green, &ir, width).abs() <= 1, "{name}");
            ir.iter().flat_map(|v| v.to_le_bytes().repeat(3)).collect()
        } else {
            image.columns(width)
        };
        let mut ppm = format!("P6\n{} {}\n65535\n", pass.width, pass.height).into_bytes();
        ppm.extend(data.as_chunks::<2>().0.iter().flat_map(|b| [b[1], b[0]]));
        visible = Some(image);
        std::fs::write(path.with_extension("ppm"), ppm).unwrap();
    }
}
