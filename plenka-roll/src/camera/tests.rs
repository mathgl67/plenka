// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

use super::*;

struct Quiet(std::sync::atomic::AtomicBool);

impl Report for Quiet {
    fn event(&self, _: crate::progress::Event<'_>) {}
    fn cancelled(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
}

#[test]
fn a_camera_driven() {
    use plenka_drivers::ptp::simulator::Camera;
    let d = crate::testutil::tmp_dir("camera-driven");
    let room = waiting_room(&d).unwrap();
    let (ask, asked) = std::sync::mpsc::channel();
    for what in [Do::Set(Dial::Shutter, 1 << 16 | 60), Do::Focus(5000), Do::Set(Dial::Aperture, 800), Do::Shoot] {
        ask.send(what).unwrap();
    }
    let r = Quiet(false.into());
    let (mut taken, mut last, mut end, mut shooting) = (Vec::new(), State::default(), false, Vec::new());
    drive(Camera::with(|c| c.files = vec![("NEF", b"raw".to_vec()), ("JPG", vec![1])]), &room, &asked, true, &r, &mut |t| match t {
        Told::Taken(p) => {
            taken.push(p);
            r.0.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        Told::State(s) => last = s,
        Told::AtTheEnd => end = true,
        Told::Shooting(on) => shooting.push(on),
        Told::Trouble(e) => panic!("{e}"),
        _ => {}
    }).unwrap();
    assert_eq!(left_there(&room), taken);
    assert_eq!((taken.len(), std::fs::read(&taken[0]).unwrap()), (1, b"raw".to_vec()));
    assert_eq!((last.model.as_str(), last.battery.as_str(), end), ("D750", "80%", true));
    // Its dial is on A.
    assert_eq!((last.mode.as_str(), last.was.as_str(), last.auto_iso), ("M", "A", false));
    assert_eq!(last.dials.iter().map(|(_, c)| c.now).collect::<Vec<_>>(), [800, 1 << 16 | 60, 100]);
    assert_eq!(shooting, [true, false]);
}

/// Its own pictures deleted there once they are here, a test too; the one it had is imported
/// and stays.
#[test]
fn a_fujifilm_driven() {
    use plenka_drivers::ptp::simulator::FujiCamera;
    let d = crate::testutil::tmp_dir("camera-fuji");
    let (ask, asked) = std::sync::mpsc::channel();
    for what in [Do::Set(Dial::Aperture, 800), Do::Focus(5000), Do::Test, Do::Shoot] {
        ask.send(what).unwrap();
    }
    let r = Quiet(false.into());
    let (mut taken, mut trouble, mut end, mut shot, mut again) = (Vec::new(), Vec::new(), false, 0, false);
    let mut camera = FujiCamera::with(|c| c.file = b"raw".to_vec());
    camera.press();
    let closed = drive(camera, &d, &asked, true, &r, &mut |t| match t {
        Told::Taken(p) => taken.push(p),
        Told::AtTheEnd => end = true,
        Told::Shooting(false) => {
            shot += 1;
            // The one asked while the test was taken is not kept for later.
            if !std::mem::replace(&mut again, true) {
                ask.send(Do::Shoot).unwrap();
            } else {
                r.0.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        Told::Trouble(e) => trouble.push(e),
        _ => {}
    });
    assert_eq!((taken.len(), shot, end), (2, 2, true));
    assert!(trouble.iter().all(|t| t.contains("cannot be measured")), "{trouble:?}");
    assert!(!d.join(TESTS).exists());
    // The picture it had holds its priority back.
    assert!(closed.unwrap_err().to_string().contains("busy"));
}

/// The session on the camera plugged in: its focus searched, its exposure tested;
/// `PLENKA_CAMERA_OUT`: where what it gives goes.
#[test]
#[ignore]
fn the_camera_plugged_in() {
    let Some(out) = std::env::var_os("PLENKA_CAMERA_OUT").map(PathBuf::from) else { return };
    let (ask, asked) = std::sync::mpsc::channel();
    let r = Quiet(false.into());
    let (began, mut views, mut step, mut left, mut now_on) = (Instant::now(), 0, 0, 5, State::default());
    // The speed it proposes set after each test, until one is well exposed.
    let plan = [(1.0, Do::Magnify(Some(640))), (1.5, Do::Focus(150)), (2.0, Do::Magnify(None)), (2.5, Do::Search), (2.7, Do::Compare), (3.0, Do::Test)];
    drive(connect().unwrap(), &out, &asked, false, &r, &mut |t| {
        let now = began.elapsed().as_secs_f64();
        if let Some((_, what)) = plan.get(step).filter(|p| now > p.0) {
            println!("{now:.1} s: {what:?}");
            ask.send(what.clone()).unwrap();
            step += 1;
        }
        match t {
            Told::Seen(s) => {
                views += 1;
                if views % 150 == 0 {
                    println!("{now:.1} s: view {views}, {} x {}, {} of {}, sharpness {:.4}", s.width, s.height, s.shown, s.whole, s.sharpness);
                }
            }
            Told::State(s) => now_on = s,
            Told::Shooting(on) => println!("{now:.1} s: shooting {on}"),
            Told::Taken(p) => println!("{now:.1} s: {}", p.display()),
            Told::Levels { levels: l, .. } => {
                let stops = |s: &Vec<f32>| s.chunks(PARTS).map(|p| (p.iter().sum::<f32>() * 100.0).round()).collect::<Vec<_>>();
                println!("{now:.1} s: clear {}, burnt {}, {:?}, {:?} {:?}", l.clear, l.burnt, l.verdict(0.0), l.exposure, l.spread.each_ref().map(stops));
                left -= 1;
                match l.better(&now_on) {
                    Some(v) if left > 0 => {
                        println!("  now {}", Dial::Shutter.told(v));
                        ask.send(Do::Set(Dial::Shutter, v)).unwrap();
                        ask.send(Do::Test).unwrap();
                    }
                    _ => left = 0,
                }
            }
            Told::Exposed(e) => println!("{now:.1} s: {e:?}"),
            Told::Searching => println!("{now:.1} s: searching"),
            Told::Searched(f) => println!("{now:.1} s: {f:?}"),
            Told::Compared(c) => println!("{now:.1} s: {c:?}"),
            Told::AtTheEnd => println!("{now:.1} s: end of travel"),
            Told::Trouble(e) => println!("{now:.1} s: {e}"),
        }
        if left == 0 || now > 120.0 {
            r.0.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }).unwrap();
}

/// A test is measured, not kept; one of the button before it is.
#[test]
fn a_test_does_not_join_the_roll() {
    use plenka_drivers::ptp::simulator::Camera;
    let d = crate::testutil::tmp_dir("camera-test");
    let (ask, asked) = std::sync::mpsc::channel();
    ask.send(Do::Test).unwrap();
    let (r, mut taken, mut trouble) = (Quiet(false.into()), 0, Vec::new());
    drive(Camera::with(|c| {
        c.media = 1;
        c.files = vec![("NEF", b"not one".to_vec())];
        c.press();
    }), &d, &asked, true, &r, &mut |t| match t {
        Told::Taken(_) => taken += 1,
        // The button's came first: it is the one kept.
        Told::Shooting(false) => assert_eq!(taken, 1),
        Told::Trouble(e) => {
            trouble.push(e);
            r.0.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        _ => {}
    }).unwrap();
    assert_eq!((taken, std::fs::read_dir(&*d).unwrap().count()), (1, 1));
    assert!(trouble.len() == 1 && trouble[0].contains("cannot be measured"), "{trouble:?}");
}

/// A picture for the shutter speed `v`: film whose base is at `level` for 1 s, in a light three
/// times brighter.
fn film(v: u32, level: f32) -> Vec<u8> {
    use crate::import::tests::{dng_of, sensor};
    let t = Dial::Shutter.number(v).unwrap() as f32 * level;
    dng_of(400, 200, &sensor(400, 200, |x, y| {
        let v = if y < 40 { 3.0 * t } else if x < 200 { t } else { t / 16.0 };
        [v * 0.5, v, v * 0.9]
    }), Some((v >> 16, v & 0xFFFF)), |_| ())
}

/// What a search of the exposure told, on a camera whose pictures are `lit`: its end, the speed
/// then, how many pictures it took and the last levels told. `stop`: given up at that one.
fn exposed(name: &str, lit: fn(u32) -> Vec<u8>, stop: usize) -> (Exposed, u32, usize, Option<Levels>, Vec<String>) {
    use plenka_drivers::ptp::simulator::Camera;
    let d = crate::testutil::tmp_dir(name);
    let (ask, asked) = std::sync::mpsc::channel();
    ask.send(Do::Expose).unwrap();
    let r = Quiet(false.into());
    let (mut end, mut speed, mut shot, mut last, mut trouble) = (None, 0, 0, None, Vec::new());
    drive(Camera::with(|c| c.lit = Some(lit)), &d, &asked, true, &r, &mut |t| match t {
        Told::State(s) => {
            speed = s.dials[1].1.now;
            if end.is_some() {
                r.0.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        Told::Shooting(true) => {
            shot += 1;
            if shot == stop {
                ask.send(Do::Enough).unwrap();
            }
        }
        Told::Levels { levels, .. } => last = Some(levels),
        // Its state is told again within two seconds.
        Told::Exposed(e) => end = Some(e),
        Told::Taken(p) => panic!("{} kept", p.display()),
        Told::Trouble(e) => trouble.push(e),
        _ => {}
    }).unwrap();
    assert_eq!(std::fs::read_dir(&*d).unwrap().count(), 0);
    (end.unwrap(), speed, shot, last, trouble)
}

#[test]
fn the_exposure_is_searched() {
    // Its speeds: 1/60, 1/40 (its own), 0.4 and 1 s. Right at 0.4 s, where the light is lost.
    let (how, speed, shot, last, trouble) = exposed("camera-expose", |v| film(v, 1.6), 0);
    assert_eq!((how, speed, trouble), (Exposed::Right, 10 << 16 | 25, vec![]));
    assert!((2..=5).contains(&shot), "{shot}");
    let l = last.unwrap();
    assert!(!l.burnt && l.light, "{}", l.clear);
    // Darker than the slowest speed can do; brighter than the fastest.
    assert!(matches!(exposed("camera-dark-film", |v| film(v, 0.06), 0), (Exposed::Dark(_), s, ..) if s == 1 << 16 | 1));
    assert!(matches!(exposed("camera-bright-film", |v| film(v, 900.0), 0), (Exposed::Bright, s, ..) if s == 1 << 16 | 60));
}

#[test]
fn a_search_of_the_exposure_given_up_leaves_the_speed() {
    let (how, speed, shot, _, trouble) = exposed("camera-enough", |v| film(v, 1.6), 1);
    assert_eq!((how, speed, shot, trouble), (Exposed::Stopped, 1 << 16 | 40, 1, vec![]));
    // The speed changed already is put back.
    let (how, speed, shot, _, trouble) = exposed("camera-enough-later", |v| film(v, 1.6), 2);
    assert_eq!((how, speed, shot, trouble), (Exposed::Stopped, 1 << 16 | 40, 2, vec![]));
    // Pictures that cannot be measured.
    let (how, speed, shot, _, trouble) = exposed("camera-unread", |_| b"not one".to_vec(), 0);
    assert_eq!((how, speed, shot, trouble.len()), (Exposed::Stopped, 1 << 16 | 40, 1, 1));
}

#[test]
fn stopped_it_waits_for_the_picture_taken() {
    use plenka_drivers::ptp::simulator::Camera;
    let d = crate::testutil::tmp_dir("camera-stopped");
    let (ask, asked) = std::sync::mpsc::channel();
    ask.send(Do::Shoot).unwrap();
    drop(ask);
    let (r, mut taken) = (Quiet(false.into()), 0);
    drive(Camera::default(), &d, &asked, true, &r, &mut |t| match t {
        Told::Shooting(true) => r.0.store(true, std::sync::atomic::Ordering::Relaxed),
        Told::Taken(_) => taken += 1,
        _ => {}
    }).unwrap();
    assert_eq!(taken, 1);
}

#[test]
fn a_refusal_does_not_end_the_session() {
    use plenka_drivers::ptp::simulator::Camera;
    let d = crate::testutil::tmp_dir("camera-refusal");
    let (ask, asked) = std::sync::mpsc::channel();
    ask.send(Do::Search).unwrap();
    ask.send(Do::Set(Dial::Iso, 200)).unwrap();
    drop(ask);
    let (mut trouble, mut states) = (Vec::new(), 0);
    drive(Camera::with(|c| c.refuse = Some((0x9204, 0xA004))), &d, &asked, false, &Quiet(false.into()), &mut |t| match t {
        Told::Trouble(e) => trouble.push(e),
        Told::State(_) => states += 1,
        _ => {}
    }).unwrap();
    assert_eq!(trouble.len(), 1);
    assert!(trouble[0].contains("moving the focus"), "{trouble:?}");
    assert!(states >= 1);
}

/// Exposing, it answers that it is busy: what it holds is asked again, nothing is lost.
#[test]
fn a_busy_camera_does_not_end_the_session() {
    use plenka_drivers::ptp::simulator::Camera;
    // Its settings described, once the session has begun; a picture's name; the picture.
    for (what, before) in [(0x1014, 4), (0x1008, 0), (0x1009, 0)] {
        let d = crate::testutil::tmp_dir("camera-busy");
        let (ask, asked) = std::sync::mpsc::channel();
        ask.send(Do::Set(Dial::Aperture, 800)).unwrap();
        ask.send(Do::Shoot).unwrap();
        let (r, mut taken, mut states) = (Quiet(false.into()), 0, 0);
        drive(Camera::with(|c| {
            c.files = vec![("NEF", b"raw".to_vec())];
            c.occupied = vec![(what, before, 3)];
        }), &d, &asked, true, &r, &mut |t| match t {
            Told::Taken(_) => {
                taken += 1;
                r.0.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            Told::State(_) => states += 1,
            _ => {}
        }).unwrap_or_else(|e| panic!("{what:#x}: {e:#}"));
        assert_eq!((taken, states >= 1), (1, true), "{what:#x}");
    }
}

/// What is changed on the camera itself is shown: its state is asked again now and then, not at
/// each round, which would slow its live view.
#[test]
fn the_state_is_asked_again_now_and_then() {
    struct For(Instant, Duration);
    impl Report for For {
        fn event(&self, _: crate::progress::Event<'_>) {}
        fn cancelled(&self) -> bool {
            self.0.elapsed() > self.1
        }
    }
    let d = crate::testutil::tmp_dir("camera-state");
    let (_ask, asked) = std::sync::mpsc::channel();
    let mut states = 0;
    drive(plenka_drivers::ptp::simulator::Camera::default(), &d, &asked, true, &For(Instant::now(), Duration::from_millis(2500)), &mut |t| states += usize::from(matches!(t, Told::State(_)))).unwrap();
    assert_eq!(states, 2);
}

#[test]
fn values_asked_find_the_camera_s() {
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

/// Its pictures are removed once imported: another folder's never are.
#[test]
#[cfg(unix)]
fn the_waiting_room_is_never_a_link() {
    let (d, elsewhere) = (crate::testutil::tmp_dir("camera-room"), crate::testutil::tmp_dir("camera-elsewhere"));
    std::fs::create_dir(d.join(".plenka")).unwrap();
    assert!(waiting_room(&d).is_ok());
    for to in [&*elsewhere, &*d] {
        std::os::unix::fs::symlink(to, d.join(".plenka/camera")).unwrap();
        assert!(waiting_room(&d).unwrap_err().to_string().contains("a link"));
        std::fs::remove_file(d.join(".plenka/camera")).unwrap();
    }
    std::fs::remove_dir(d.join(".plenka")).unwrap();
    std::os::unix::fs::symlink(&*elsewhere, d.join(".plenka")).unwrap();
    assert!(waiting_room(&d).is_err());
}

/// Stripes seen through a lens at `place`, sharpest at 900.
fn stripes(place: i16) -> Vec<u8> {
    const W: usize = 240;
    const H: usize = 160;
    let near = 1.0 / (1.0 + ((f64::from(place) - 900.0) / 45.0).powi(2));
    let rgb: Vec<u8> = (0..W * H).flat_map(|i| [if (i % W / 4).is_multiple_of(2) { 120.0 + 60.0 * near } else { 110.0 - 60.0 * near } as u8; 3]).collect();
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, 95).encode(&rgb, W as u16, H as u16, jpeg_encoder::ColorType::Rgb).unwrap();
    out
}

/// Without an autofocus, all the lens' travel is seen, and the lens left where it is sharp; the
/// magnifier is as it was.
#[test]
fn the_focus_of_a_lens_is_found() {
    use plenka_drivers::ptp::simulator::FujiCamera;
    let search = |view: fn(i16) -> Vec<u8>, stopped: bool| {
        let mut camera = ptp::open(FujiCamera::with(|c| c.view = Some(view))).unwrap();
        camera.to_memory().unwrap();
        camera.take_control().unwrap();
        camera.live_view(true).unwrap();
        let (mut views, mut last) = (0, 0.0);
        let found = find_focus(&mut *camera, false, None, &mut Print::new(false), &|| stopped, &mut |t| if let Told::Seen(s) = t { (views, last) = (views + 1, s.sharpness) }).unwrap();
        let whole = camera.seen().unwrap().unwrap();
        assert_eq!(whole.shown, whole.whole);
        camera.close().unwrap();
        (found, views, last)
    };
    let sharpest = Print::new(false).of(&plenka_drivers::ptp::View { jpeg: stripes(900), whole: (3, 2), shown: (3, 2), center: (1, 1) }).unwrap().sharpness;
    let (found, views, last) = search(stripes, false);
    assert_eq!(found, Found::Sharp);
    assert!(views > 100 && last > 0.8 * sharpest, "{views} views, {last} of {sharpest}");
    assert_eq!(search(|_| stripes(0), false).0, Found::Nothing);
    assert_eq!(search(stripes, true).0, Found::Stopped);
}

/// A Nikon far from the film's place focuses first by itself; then no more, the lens being near.
#[test]
fn the_camera_focuses_first_once() {
    use plenka_drivers::ptp::simulator::Camera;
    fn near(place: i32) -> Vec<u8> {
        stripes(900 + (place - 560) as i16 / 2)
    }
    let tried = |asked: &[Do], set: fn(&mut Camera)| {
        let mut bus = Camera::with(|c| (c.seen_from, c.focuses_at) = (Some(near as fn(i32) -> Vec<u8>), Some(600)));
        set(&mut bus);
        let d = crate::testutil::tmp_dir("camera-first");
        let (ask, todo) = std::sync::mpsc::channel();
        asked.iter().for_each(|w| ask.send(w.clone()).unwrap());
        drop(ask);
        let mut found = Vec::new();
        drive(&mut bus, &d, &todo, false, &Quiet(false.into()), &mut |t| if let Told::Searched(f) = t { found.push(f) }).unwrap();
        (found, bus.focused)
    };
    assert_eq!(tried(&[Do::Search, Do::Search, Do::Compare], |_| ()), (vec![Found::Sharp; 3], 1));
    // Brought near by hand: never taken away from there.
    assert_eq!(tried(&[Do::Focus(500), Do::Search], |_| ()), (vec![Found::Sharp], 0));
    // It cannot, its lens on manual: searched from where it is.
    assert_eq!(tried(&[Do::Search], |c| (c.focus, c.refuse) = (600, Some((0x90C1, 0xA002)))), (vec![Found::Sharp], 0));
    // It hunts for longer than it is waited for: the session goes on all the same.
    assert_eq!(tried(&[Do::Search], |c| c.occupied = vec![(0x90C8, 3, 210)]), (vec![Found::Sharp], 1));
}

/// Lenses that move by three sizes of steps, and do not say where their travel ends.
#[test]
fn the_focus_of_the_other_makes_is_found() {
    use plenka_drivers::ptp::simulator::{EosCamera, OlympusCamera, PanasonicCamera, SonyCamera};
    /// Sharpest at 560, the lens at 500 first.
    fn near(place: i32) -> Vec<u8> {
        stripes(900 + (place - 560) as i16 * 2)
    }
    fn tried<B: Bus>(name: &str, bus: B, model: &str, battery: &str, was: &str) {
        let d = crate::testutil::tmp_dir(name);
        let (ask, asked) = std::sync::mpsc::channel();
        for what in [Do::Search, Do::Compare, Do::Test, Do::Shoot] {
            ask.send(what).unwrap();
        }
        let r = Quiet(false.into());
        let (mut found, mut last, mut sharp) = (Vec::new(), State::default(), 0.0);
        drive(bus, &d, &asked, false, &r, &mut |t| match t {
            Told::Searched(f) => found.push(f),
            Told::Seen(s) => sharp = s.sharpness,
            Told::State(s) => last = s,
            // The test, then the picture kept, asked too soon: once again.
            Told::Shooting(false) if r.cancelled() => {}
            Told::Shooting(false) => {
                ask.send(Do::Shoot).unwrap();
            }
            Told::Taken(_) => r.0.store(true, std::sync::atomic::Ordering::Relaxed),
            Told::Trouble(e) => assert!(e.contains("cannot be measured"), "{e}"),
            _ => {}
        }).unwrap();
        assert_eq!(found, [Found::Sharp; 2]);
        assert!(sharp > 0.0);
        assert_eq!((last.model.as_str(), last.battery.as_str(), last.mode.as_str(), last.was.as_str(), last.auto_iso), (model, battery, "M", was, false));
        assert_eq!(left_there(&d).len(), 1);
    }
    let view = Some(near as fn(i32) -> Vec<u8>);
    tried("camera-eos", EosCamera::with(|c| (c.view, c.file) = (view, b"raw".to_vec())), "Canon EOS R8", "75%", "Av");
    tried("camera-sony", SonyCamera::with(|c| (c.view, c.file) = (view, b"raw".to_vec())), "ILCE-7M4", "80%", "A");
    tried("camera-olympus", OlympusCamera::with(|c| (c.view, c.file) = (view, b"raw".to_vec())), "E-M1MarkIII", "80%", "M");
    tried("camera-panasonic", PanasonicCamera::with(|c| (c.view, c.file) = (view, b"raw".to_vec())), "DC-GH5", "75%", "M");
}

/// A live view that shows nothing any more: told, the session goes on.
#[test]
fn a_live_view_gone_ends_the_search_alone() {
    use plenka_drivers::ptp::simulator::FujiCamera;
    let d = crate::testutil::tmp_dir("camera-dark");
    let (ask, asked) = std::sync::mpsc::channel();
    ask.send(Do::Search).unwrap();
    drop(ask);
    let (mut trouble, mut found) = (Vec::new(), Vec::new());
    drive(FujiCamera::with(|c| c.none = true), &d, &asked, false, &Quiet(false.into()), &mut |t| match t {
        Told::Trouble(e) => trouble.push(e),
        Told::Searched(f) => found.push(f),
        _ => {}
    }).unwrap();
    assert!(trouble.len() == 1 && trouble[0].starts_with("focusing"), "{trouble:?}");
    assert_eq!(found, [Found::Lost]);
}

/// A film further on its right, seen by the camera: the side is told, then the focus found again.
#[test]
fn the_sides_of_the_film_are_compared() {
    use plenka_drivers::ptp::simulator::FujiCamera;
    /// Stripes sharpest at 700 on the left, 900 in the middle, 1100 on the right.
    fn leaning(place: i16) -> Vec<u8> {
        const W: usize = 240;
        const H: usize = 160;
        let rgb: Vec<u8> = (0..W * H).flat_map(|i| {
            let best = 700.0 + 400.0 * (i % W) as f64 / W as f64;
            let near = 1.0 / (1.0 + ((f64::from(place) - best) / 200.0).powi(2));
            [if (i % W / 4).is_multiple_of(2) { 120.0 + 60.0 * near } else { 110.0 - 60.0 * near } as u8; 3]
        }).collect();
        let mut out = Vec::new();
        jpeg_encoder::Encoder::new(&mut out, 95).encode(&rgb, W as u16, H as u16, jpeg_encoder::ColorType::Rgb).unwrap();
        out
    }
    let d = crate::testutil::tmp_dir("camera-sides");
    let (ask, asked) = std::sync::mpsc::channel();
    ask.send(Do::Search).unwrap();
    ask.send(Do::Compare).unwrap();
    drop(ask);
    let (mut told, mut found) = (Vec::new(), Vec::new());
    drive(FujiCamera::with(|c| c.view = Some(leaning)), &d, &asked, false, &Quiet(false.into()), &mut |t| match t {
        Told::Compared(c) => told.push(c),
        Told::Searched(f) => found.push(f),
        Told::Trouble(e) => panic!("{e}"),
        _ => {}
    }).unwrap();
    let [Compared::Sides(t)] = told[..] else { panic!("{told:?}") };
    assert!(t.across.unwrap() > 2.0 && t.down.unwrap().abs() < 0.5, "{t:?}");
    assert_eq!(found, [Found::Sharp; 2]);
}

/// Asked while a test is still being measured, the search does not take it for its own picture:
/// it would release while another is on its way.
#[test]
fn a_test_before_the_search_is_not_the_search_s() {
    use plenka_drivers::ptp::simulator::Camera;
    let d = crate::testutil::tmp_dir("camera-test-then-expose");
    let (ask, asked) = std::sync::mpsc::channel();
    ask.send(Do::Test).unwrap();
    let r = Quiet(false.into());
    let (mut under_way, mut shot, mut end) = (false, 0, None);
    drive(Camera::with(|c| c.lit = Some(|v| film(v, 1.6))), &d, &asked, true, &r, &mut |t| match t {
        Told::Shooting(on) => {
            assert_ne!(under_way, on, "two at once");
            under_way = on;
            shot += usize::from(on);
            // The test is here, not measured yet.
            if !on && shot == 1 {
                ask.send(Do::Expose).unwrap();
            }
        }
        Told::Exposed(e) => {
            end = Some(e);
            r.0.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        Told::Trouble(e) => panic!("{e}"),
        _ => {}
    }).unwrap();
    assert_eq!(end, Some(Exposed::Right));
    assert!((3..=6).contains(&shot), "{shot}");
}

/// The comparison given up: told, the lens left there; what was asked meanwhile is done after.
#[test]
fn the_comparison_is_given_up() {
    use plenka_drivers::ptp::simulator::FujiCamera;
    let d = crate::testutil::tmp_dir("camera-sides-enough");
    let (ask, asked) = std::sync::mpsc::channel();
    ask.send(Do::Compare).unwrap();
    let r = Quiet(false.into());
    let (mut views, mut told) = (0, Vec::new());
    drive(FujiCamera::with(|c| c.view = Some(stripes)), &d, &asked, false, &r, &mut |t| match t {
        Told::Seen(_) => {
            views += 1;
            assert!(views < 500, "the aperture is not set");
            if views == 5 {
                ask.send(Do::Set(Dial::Aperture, 800)).unwrap();
                ask.send(Do::Enough).unwrap();
            }
        }
        Told::Compared(c) => {
            assert!(views < 12, "{views}");
            told.push(format!("{c:?}"));
        }
        Told::Searched(f) => told.push(format!("{f:?}")),
        Told::State(s) if s.dials[0].1.now == 800 => r.0.store(true, std::sync::atomic::Ordering::Relaxed),
        Told::Trouble(e) => panic!("{e}"),
        _ => {}
    }).unwrap();
    assert_eq!(told, ["Stopped", "Stopped"]);
}

/// The session stopped as a picture of the search is measured: no other one is taken.
#[test]
fn stopped_the_search_takes_no_other_picture() {
    use plenka_drivers::ptp::simulator::Camera;
    let d = crate::testutil::tmp_dir("camera-expose-stopped");
    let (ask, asked) = std::sync::mpsc::channel();
    ask.send(Do::Expose).unwrap();
    let r = Quiet(false.into());
    let mut shot = 0;
    drive(Camera::with(|c| c.lit = Some(|v| film(v, 1.6))), &d, &asked, true, &r, &mut |t| match t {
        Told::Shooting(on) => shot += usize::from(on),
        Told::Levels { .. } => r.0.store(true, std::sync::atomic::Ordering::Relaxed),
        Told::Trouble(e) => panic!("{e}"),
        _ => {}
    }).unwrap();
    assert_eq!(shot, 1);
}

/// What the camera refuses ends the exposure's search, never the session nor in silence.
#[test]
fn a_refusal_ends_the_search_of_the_exposure() {
    use plenka_drivers::ptp::simulator::Camera;
    type Case = (&'static str, fn(&mut Camera), usize);
    /// The release refused; the speed; the picture. How many pictures end before.
    const CASES: [Case; 3] = [
        ("releasing", |c| c.refuse = Some((0x9207, 0xA004)), 0),
        ("setting", |c| c.kept.push(0xD100), 1),
        ("picture", |c| c.refuse = Some((0x1009, 0x2009)), 1),
    ];
    for (name, change, came) in CASES {
        let d = crate::testutil::tmp_dir("camera-expose-refused");
        let (ask, asked) = std::sync::mpsc::channel();
        ask.send(Do::Expose).unwrap();
        let r = Quiet(false.into());
        let (mut shooting, mut shot, mut trouble, mut end) = (false, 0, Vec::new(), None);
        drive(Camera::with(|c| {
            c.lit = Some(|v| film(v, 1.6));
            change(c);
        }), &d, &asked, true, &r, &mut |t| match t {
            Told::Shooting(on) => (shooting, shot) = (on, shot + usize::from(!on)),
            Told::Trouble(e) => trouble.push(e),
            Told::Exposed(e) => {
                end = Some(e);
                r.0.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            _ => {}
        }).unwrap_or_else(|e| panic!("{name}: {e:#}"));
        assert_eq!((end, shooting, trouble.len()), (Some(Exposed::Stopped), false, 1), "{name}: {trouble:?}");
        assert!(shot >= came, "{name}");
    }
}

/// A lens without a motor: refused, told, nothing searched next.
#[test]
fn the_sides_need_a_lens_that_moves() {
    use plenka_drivers::ptp::simulator::Camera;
    let d = crate::testutil::tmp_dir("camera-sides-refused");
    let (ask, asked) = std::sync::mpsc::channel();
    ask.send(Do::Compare).unwrap();
    drop(ask);
    let (mut trouble, mut told) = (Vec::new(), Vec::new());
    drive(Camera::with(|c| c.refuse = Some((0x9204, 0xA004))), &d, &asked, false, &Quiet(false.into()), &mut |t| match t {
        Told::Trouble(e) => trouble.push(e),
        Told::Compared(c) => told.push(format!("{c:?}")),
        Told::Searched(f) => told.push(format!("{f:?}")),
        _ => {}
    }).unwrap();
    assert!(trouble.len() == 1 && trouble[0].contains("moving the focus"), "{trouble:?}");
    assert_eq!(told, ["Stopped", "Stopped"]);
}

/// What `asked` does to the camera on `bus`, then the end: what it told, and how it ended.
fn told<B: Bus>(name: &str, bus: B, asked: Vec<Do>) -> (Vec<Told>, Result<()>) {
    let d = crate::testutil::tmp_dir(name);
    let (ask, todo) = std::sync::mpsc::channel();
    asked.into_iter().for_each(|w| ask.send(w).unwrap());
    drop(ask);
    let mut all = Vec::new();
    let ended = drive(bus, &d, &todo, false, &Quiet(false.into()), &mut |t| all.push(t));
    (all, ended)
}

fn troubles(all: &[Told]) -> Vec<&str> {
    all.iter().filter_map(|t| if let Told::Trouble(e) = t { Some(e.as_str()) } else { None }).collect()
}

/// A release without its picture is told, and what waited for it goes on or is given up.
#[test]
fn a_release_without_a_picture() {
    use plenka_drivers::ptp::simulator::Camera;
    // A JPEG alone, while the raw file alone is asked for.
    let none = || Camera::with(|c| c.files = vec![("JPG", vec![1])]);
    for what in [Do::Shoot, Do::Expose] {
        let (all, ended) = told("camera-no-picture", none(), vec![what.clone()]);
        ended.unwrap();
        assert_eq!(troubles(&all), ["the camera released, but no picture came"], "{what:?}");
        let shooting: Vec<bool> = all.iter().filter_map(|t| if let Told::Shooting(on) = t { Some(*on) } else { None }).collect();
        assert_eq!(shooting, [true, false], "{what:?}");
        let given_up = all.iter().any(|t| matches!(t, Told::Exposed(Exposed::Stopped)));
        assert_eq!(given_up, what == Do::Expose);
    }
}

/// A picture the camera does not give: told, and no longer waited for.
#[test]
fn a_picture_refused() {
    use plenka_drivers::ptp::simulator::Camera;
    for what in [Do::Shoot, Do::Expose] {
        let (all, ended) = told("camera-refused", Camera::with(|c| (c.files, c.refuse) = (vec![("NEF", b"raw".to_vec())], Some((0x1009, 0x2009)))), vec![what.clone()]);
        ended.unwrap();
        let t = troubles(&all);
        assert!(t.len() == 1 && t[0].starts_with("sending the picture"), "{t:?}");
        assert!(matches!(all.iter().rfind(|t| matches!(t, Told::Shooting(_))), Some(Told::Shooting(false))));
        assert!(!all.iter().any(|t| matches!(t, Told::Taken(_))));
        assert_eq!(all.iter().any(|t| matches!(t, Told::Exposed(Exposed::Stopped))), what == Do::Expose);
    }
}

/// Not asked what is new, it cannot be driven: the session ends with the reason.
#[test]
fn a_camera_that_does_not_say_what_is_new() {
    use plenka_drivers::ptp::simulator::Camera;
    let (_, ended) = told("camera-mute", Camera::with(|c| (c.files, c.refuse) = (vec![("NEF", b"raw".to_vec())], Some((0x90C7, 0x2002)))), vec![Do::Shoot]);
    let e = format!("{:#}", ended.unwrap_err());
    assert!(e.contains("asking what is new"), "{e}");
}

/// Its live view ends by itself after a while: it is begun again, nothing told.
#[test]
fn a_live_view_that_ends_is_begun_again() {
    use plenka_drivers::ptp::simulator::Camera;
    let d = crate::testutil::tmp_dir("camera-view-ends");
    let (_ask, asked) = std::sync::mpsc::channel();
    let (r, mut views) = (Quiet(false.into()), 0);
    let mut bus = Camera::with(|c| (c.view, c.views) = (stripes(900), Some(3)));
    drive(&mut bus, &d, &asked, false, &r, &mut |t| match t {
        Told::Seen(_) => {
            views += 1;
            if views == 6 {
                r.0.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        Told::Trouble(e) => panic!("{e}"),
        _ => {}
    }).unwrap();
    // Ended after the third, then begun again.
    assert_eq!((views, bus.views), (6, None));
}

/// The part magnified and the way the view is shown are the ones asked last.
#[test]
fn what_is_shown_is_what_was_asked() {
    use plenka_drivers::ptp::simulator::Camera;
    let shown = |asked: Vec<Do>| {
        let d = crate::testutil::tmp_dir("camera-shown");
        let (ask, todo) = std::sync::mpsc::channel();
        asked.into_iter().for_each(|w| ask.send(w).unwrap());
        let (r, mut last) = (Quiet(false.into()), None);
        drive(Camera::with(|c| c.view = stripes(900)), &d, &todo, false, &r, &mut |t| if let Told::Seen(s) = t {
            last = Some(s);
            r.0.store(true, std::sync::atomic::Ordering::Relaxed);
        }).unwrap();
        last.unwrap()
    };
    let (whole, part) = (shown(vec![]), shown(vec![Do::Magnify(Some(640)), Do::Positive(true)]));
    assert_eq!((whole.shown, part.shown), (whole.whole, 640));
    assert_ne!(whole.rgb, part.rgb);
}

/// A speed that the dial of the camera decides is not searched.
#[test]
fn an_exposure_not_to_be_set_is_not_searched() {
    use plenka_drivers::ptp::simulator::SonyCamera;
    let (all, ended) = told("camera-dial", SonyCamera::with(|c| c.dial_decides = true), vec![Do::Expose]);
    ended.unwrap();
    assert!(all.iter().any(|t| matches!(t, Told::Exposed(Exposed::Stopped))));
    assert!(!all.iter().any(|t| matches!(t, Told::Shooting(_))));
}

/// One that does not let the pictures come to the computer: nothing is begun.
#[test]
fn a_camera_that_cannot_be_driven() {
    use plenka_drivers::ptp::simulator::EosCamera;
    let bare = EosCamera::with(|c| _ = c.settings.remove(&0xD11C));
    let (all, ended) = told("camera-undriven", bare, vec![Do::Shoot]);
    assert_eq!(ended.unwrap_err().to_string(), NOT_DRIVEN);
    assert!(all.is_empty());
}

/// Brought near by hand where nothing is sharp after all: the camera's own focus brings it back,
/// if it has one that answers.
#[test]
fn nothing_sharp_near_asks_the_camera_s_own_focus() {
    use plenka_drivers::ptp::simulator::Camera;
    fn narrow(place: i32) -> Vec<u8> {
        // Blurred all the same past there.
        stripes(if place < 450 { (900 + place - 300) as i16 } else { i16::MAX })
    }
    let tried = |refuse| {
        let mut bus = Camera::with(|c| (c.seen_from, c.focuses_at, c.focus, c.refuse) = (Some(narrow as fn(i32) -> Vec<u8>), Some(310), 1000, refuse));
        let (all, ended) = told("camera-near", &mut bus, vec![Do::Focus(-1), Do::Search]);
        ended.unwrap();
        (all.iter().find_map(|t| if let Told::Searched(f) = t { Some(*f) } else { None }).unwrap(), bus.focused)
    };
    assert_eq!(tried(None), (Found::Sharp, 1));
    let (found, focused) = tried(Some((0x90C1, 0xA002)));
    assert_eq!((found, focused), (Found::Nothing, 0));
}
