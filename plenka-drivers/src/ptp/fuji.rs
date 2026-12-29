// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! A Fujifilm in its "USB tether shooting" mode. Being found out, on an X-T3.

#[cfg(test)]
mod tests {
    use super::super::*;
    use std::time::Instant;

    const VID: u16 = 0x04cb;

    /// What an X-T3 plugged in does of a picture; what is changed is put back. Nothing is deleted.
    #[test]
    #[ignore]
    fn probe() {
        use nusb::MaybeFuture;
        let out = std::path::PathBuf::from(std::env::var_os("PLENKA_CAMERA_OUT").unwrap());
        let info = nusb::list_devices().wait().unwrap().find(|d| d.vendor_id() == VID).expect("no Fujifilm");
        let mut p = Ptp { bus: UsbBus::open(&info).unwrap(), transaction: 0 };
        println!("open {:#x}", p.run(0x1002, &[1], None).unwrap().0);
        p.transaction = p.transaction.max(1);
        let get = |p: &mut Ptp<UsbBus>, c: u32| p.run(0x1015, &[c], None).unwrap();
        let set = |p: &mut Ptp<UsbBus>, c: u32, v: u16| p.run(0x1016, &[c], Some(&v.to_le_bytes())).unwrap().0;
        let handles = |p: &mut Ptp<UsbBus>| p.run(0x1007, &[0xFFFF_FFFF, 0, 0], None).unwrap();
        println!("handles {:x?}", handles(&mut p));
        let was = [0xD207u32, 0xD018, 0xD20C, 0xD208].map(|c| (c, get(&mut p, c)));
        println!("was {was:x?}");
        println!("priority {:#x}", set(&mut p, 0xD207, 2));
        std::thread::sleep(Duration::from_millis(300));
        println!("raw {:#x}", set(&mut p, 0xD018, 1));
        println!("state {:x?}, buffer {:x?}", get(&mut p, 0xD212), get(&mut p, 0xD20E));
        let t = Instant::now();
        let mut last = Vec::new();
        for (name, v) in [("S1", 0x0200), ("S2", 0x0304)] {
            println!("{:?} {name} {:#x}, capture {:#x}", t.elapsed(), set(&mut p, 0xD208, v), p.run(0x100E, &[0, 0], None).unwrap().0);
            // Focused, or not, in three seconds.
            for _ in 0..30 {
                let now = vec![get(&mut p, 0xD209).1, get(&mut p, 0xD212).1];
                if now != last {
                    println!("  {:?} af, state {now:x?}", t.elapsed());
                    last = now;
                }
                if v == 0x0304 || last[0] != [1, 0] {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        let mut found = Vec::new();
        while t.elapsed() < Duration::from_secs(20) {
            let (_, h) = handles(&mut p);
            if h.len() > 4 {
                found = h[4..].as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        println!("{:?}: {found:x?}, state {:x?}, af {:x?}, buffer {:x?}", t.elapsed(), get(&mut p, 0xD212), get(&mut p, 0xD209), get(&mut p, 0xD20E));
        for &n in &found {
            let (code, i) = p.run(0x1008, &[n], None).unwrap();
            println!("info {code:#x} {:?}", ObjectInfo::parse(&i));
            let t = Instant::now();
            let (code, d) = p.run(0x1009, &[n], None).unwrap();
            println!("object {code:#x}, {} bytes in {:?}, begins {:x?}", d.len(), t.elapsed(), &d[..d.len().min(16)]);
            std::fs::write(out.join(format!("{n:x}.raf")), &d).unwrap();
        }
        std::thread::sleep(Duration::from_millis(500));
        println!("once read: {:x?}, buffer {:x?}", handles(&mut p), get(&mut p, 0xD20E));
        println!("quality back {:#x}", p.run(0x1016, &[0xD018], Some(&was[1].1 .1)).unwrap().0);
        println!("release back {:#x}", p.run(0x1016, &[0xD208], Some(&was[3].1 .1)).unwrap().0);
        println!("priority back {:#x}", p.run(0x1016, &[0xD207], Some(&was[0].1 .1)).unwrap().0);
        println!("close {:#x}", p.run(0x1003, &[], None).unwrap().0);
        // Another session: is the picture still there?
        p.transaction = 0;
        println!("open {:#x}", p.run(0x1002, &[1], None).unwrap().0);
        println!("then: {:x?}, quality {:x?}", handles(&mut p), get(&mut p, 0xD018));
        println!("close {:#x}", p.run(0x1003, &[], None).unwrap().0);
    }

    /// Its priority given back to the camera, as it was found; what it holds.
    #[test]
    #[ignore]
    fn put_back() {
        use nusb::MaybeFuture;
        let info = nusb::list_devices().wait().unwrap().find(|d| d.vendor_id() == VID).expect("no Fujifilm");
        let mut p = Ptp { bus: UsbBus::open(&info).unwrap(), transaction: 0 };
        println!("open {:#x}", p.run(0x1002, &[1], None).unwrap().0);
        for _ in 0..30 {
            let code = p.run(0x1016, &[0xD207], Some(&[1, 0])).unwrap().0;
            println!("priority {code:#x}");
            if code == OK {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        for c in [0xD207u32, 0xD018, 0xD20C, 0xD208, 0xD20E, 0xD212] {
            println!("{c:x} {:x?}", p.run(0x1015, &[c], None).unwrap());
        }
        println!("holds {:x?}", p.run(0x1007, &[0xFFFF_FFFF, 0, 0], None).unwrap());
        println!("close {:#x}", p.run(0x1003, &[], None).unwrap().0);
    }

    /// The picture `number` deleted from the camera's own memory: only if it is there, not on
    /// a card, and if `kept`, the file it was saved to, is the same.
    fn delete(p: &mut Ptp<UsbBus>, number: u32, kept: &std::path::Path) -> Result<bool> {
        const FIXED_RAM: u16 = 3;
        let info = p.ask("describing the picture", 0x1008, &[number], None)?;
        let store = u32::from_le_bytes(info[..4].try_into().unwrap());
        let of = p.ask("describing its memory", 0x1005, &[store], None)?;
        let kind = u16::from_le_bytes([of[0], of[1]]);
        let data = p.ask("sending the picture", 0x1009, &[number], None)?;
        if kind != FIXED_RAM || data.is_empty() || std::fs::read(kept).ok().as_ref() != Some(&data) {
            println!("kept: store {store:#x} of kind {kind}, {} bytes", data.len());
            return Ok(false);
        }
        p.ask("freeing its memory", 0x100B, &[number], None)?;
        Ok(true)
    }

    fn open() -> Ptp<UsbBus> {
        use nusb::MaybeFuture;
        let info = nusb::list_devices().wait().unwrap().find(|d| d.vendor_id() == VID).expect("no Fujifilm");
        let mut p = Ptp { bus: UsbBus::open(&info).unwrap(), transaction: 0 };
        println!("open {:#x}", p.run(0x1002, &[1], None).unwrap().0);
        p.transaction = p.transaction.max(1);
        p
    }

    #[test]
    #[ignore]
    fn free_the_first() {
        let out = std::path::PathBuf::from(std::env::var_os("PLENKA_CAMERA_OUT").unwrap());
        let mut p = open();
        let held = p.run(0x1007, &[0xFFFF_FFFF, 0, 0], None).unwrap().1;
        println!("holds {held:x?}, places {:x?}, priority {:x?}", p.run(0x1015, &[0xD20E], None).unwrap(), p.run(0x1015, &[0xD207], None).unwrap());
        if held.len() == 8 {
            println!("deleted: {:?}", delete(&mut p, u32::from_le_bytes(held[4..].try_into().unwrap()), &out.join("1.raf")));
        }
        std::thread::sleep(Duration::from_millis(300));
        println!("holds {:x?}, places {:x?}", p.run(0x1007, &[0xFFFF_FFFF, 0, 0], None).unwrap(), p.run(0x1015, &[0xD20E], None).unwrap());
        println!("priority back {:#x}", p.run(0x1016, &[0xD207], Some(&[1, 0])).unwrap().0);
        println!("close {:#x}", p.run(0x1003, &[], None).unwrap().0);
    }

    /// A setting written, again while the camera is busy: the answer, and after how long.
    fn put(p: &mut Ptp<UsbBus>, c: u32, v: &[u8]) -> (u16, Duration) {
        let t = Instant::now();
        loop {
            let code = p.run(0x1016, &[c], Some(v)).unwrap().0;
            if code != BUSY || t.elapsed() > Duration::from_secs(4) {
                return (code, t.elapsed());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Live view, settings, focus: what is asked and answered; all put back.
    #[test]
    #[ignore]
    fn live() {
        let out = std::path::PathBuf::from(std::env::var_os("PLENKA_CAMERA_OUT").unwrap());
        let mut p = open();
        let get = |p: &mut Ptp<UsbBus>, c: u32| p.run(0x1015, &[c], None).unwrap();
        let about = |p: &mut Ptp<UsbBus>, c: u32| {
            let (code, d) = p.run(0x1014, &[c], None).unwrap();
            println!("  {c:x}: {code:#x} {:x?}", &d[..d.len().min(150)]);
        };
        let all = [0xD207u32, 0x500E, 0x5007, 0x500D, 0x500F, 0x500A, 0xD359, 0xD01B, 0xD171, 0xD174];
        let was = all.map(|c| (c, get(&mut p, c)));
        println!("was {was:x?}");
        println!("priority {:x?}", put(&mut p, 0xD207, &[2, 0]));
        println!("mode M {:x?}", put(&mut p, 0x500E, &[1, 0]));
        for c in [0x500E, 0x5007, 0x500D, 0x500F, 0x500A, 0xD171, 0xD209] {
            about(&mut p, c);
        }
        let mut id = p.transaction;
        for _ in 0..20 {
            id = p.transaction;
            let code = p.run(0x101C, &[0, 0], None).unwrap().0;
            println!("live view {code:#x}");
            if code != BUSY {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let (t, mut n, mut last) = (Instant::now(), 0, Vec::new());
        let mut codes = std::collections::BTreeMap::new();
        while t.elapsed() < Duration::from_secs(3) {
            let (code, d) = p.run(0x1009, &[0x8000_0001], None).unwrap();
            *codes.entry(code).or_insert(0) += 1;
            if code == OK && d != last {
                n += 1;
                if n == 1 || n == 20 {
                    println!("  view {n} at {:?}: {} bytes, {:x?}", t.elapsed(), d.len(), &d[..d.len().min(16)]);
                }
                last = d;
            }
        }
        println!("  {n} views in 3 s, answers {codes:x?}");
        std::fs::write(out.join("view.jpg"), &last).unwrap();
        for c in [0xD171, 0xD01B, 0xD359, 0x500A] {
            about(&mut p, c);
        }
        println!("end {:#x}", p.run(0x1018, &[id], None).unwrap().0);
        for (c, (code, v)) in was.iter().rev().filter(|w| w.1 .0 == OK && w.0 != 0xD171) {
            if get(&mut p, *c).1 != *v {
                println!("back {c:x} ({code:x}) {:x?}", put(&mut p, *c, v));
            }
        }
        println!("now {:x?}", all.map(|c| (c, get(&mut p, c).1)));
        println!("close {:#x}", p.run(0x1003, &[], None).unwrap().0);
    }

    /// A trial of the live view: what is asked in it, and all put back whatever happens.
    struct Trial {
        p: Ptp<UsbBus>,
        live: Option<u32>,
        out: std::path::PathBuf,
    }

    impl Trial {
        fn start(&mut self) -> Result<u16> {
            let id = self.p.transaction;
            let code = self.p.run(0x101C, &[0, 0], None)?.0;
            self.live = (code == OK).then_some(id);
            // Nothing else is asked before its first picture.
            let t = Instant::now();
            while self.live.is_some() && self.view()?.is_empty() && t.elapsed() < Duration::from_secs(2) {
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(code)
        }

        fn stop(&mut self) -> Result<u16> {
            std::thread::sleep(Duration::from_millis(50));
            Ok(match self.live.take() {
                Some(id) => self.p.run(0x1018, &[id], None)?.0,
                None => OK,
            })
        }

        fn view(&mut self) -> Result<Vec<u8>> {
            Ok(self.p.run(0x1009, &[0x8000_0001], None)?.1)
        }

        #[expect(dead_code)]
        /// A setting written, the live view stopped for the time: in it, the camera refuses, then
        /// answers no more.
        fn set(&mut self, c: u32, v: &[u8]) -> Result<()> {
            let t = Instant::now();
            let (stopped, code) = (self.stop()?, put(&mut self.p, c, v));
            println!("  {c:x} <- {v:x?}: stopped {stopped:#x}, {code:x?}, started {:#x}, {:?} in all", self.start()?, t.elapsed());
            Ok(())
        }

        fn run(&mut self) -> Result<()> {
            put(&mut self.p, 0xD207, &[2, 0]);
            for (c, v) in [(0x500E, [1, 0]), (0x500A, [1, 0]), (0xD01B, [3, 0])] {
                std::thread::sleep(Duration::from_millis(200));
                println!("{c:x} {:x?}", put(&mut self.p, c, &v));
            }
            std::thread::sleep(Duration::from_millis(200));
            println!("live view {:#x}", self.start()?);
            std::thread::sleep(Duration::from_millis(200));
            let t = Instant::now();
            loop {
                let (_, d) = self.p.run(0x1014, &[0xD171], None)?;
                if d[10..].iter().any(|&v| v != 0) || t.elapsed() > Duration::from_secs(3) {
                    println!("  focus {:?} after {:?}", d.as_chunks::<2>().0.iter().map(|&b| i16::from_le_bytes(b)).collect::<Vec<_>>(), t.elapsed());
                    println!("  raw {d:x?}");
                    break;
                }
                self.view()?;
                std::thread::sleep(Duration::from_millis(30));
            }
            let v = self.p.run(0x1015, &[0xD171], None)?.1;
            let first = i16::from_le_bytes(v[..].try_into().map_err(|_| Error::Protocol("no place".into()))?);
            println!("first {first}");
            for (name, places) in [("w", (1200i16..=1360).step_by(20).chain((900..1360).step_by(20)).collect::<Vec<_>>()), ("b", vec![first])] {
                for at in places {
                    let t = Instant::now();
                    self.stop()?;
                    std::thread::sleep(Duration::from_millis(50));
                    let code = put(&mut self.p, 0xD171, &at.to_le_bytes()).0;
                    std::thread::sleep(Duration::from_millis(50));
                    self.start()?;
                    let mut last = Vec::new();
                    for _ in 0..5 {
                        let d = self.view()?;
                        if !d.is_empty() {
                            last = d;
                        }
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    let now = self.p.run(0x1015, &[0xD171], None)?.1;
                    std::fs::write(self.out.join(format!("{name}{at}.jpg")), last).unwrap();
                    print!("{at}:{code:x}:{now:x?}:{} ", t.elapsed().as_millis());
                }
                println!();
            }
            Ok(())
        }
    }

    #[test]
    #[ignore]
    fn focus() {
        let mut p = open();
        let was = [0xD207u32, 0x500E, 0x5007, 0x500D, 0x500F, 0xD01B, 0x500A].map(|c| (c, p.run(0x1015, &[c], None).unwrap().1));
        let mut t = Trial { p, live: None, out: std::env::var_os("PLENKA_CAMERA_OUT").unwrap().into() };
        println!("was {was:x?}");
        println!("{:?}, live view ended {:x?}", t.run(), t.stop());
        std::thread::sleep(Duration::from_millis(300));
        for (c, v) in was.iter().rev() {
            if t.p.run(0x1015, &[*c], None).unwrap().1 != *v {
                println!("back {c:x} {:x?}", put(&mut t.p, *c, v));
            }
        }
        println!("close {:#x}", t.p.run(0x1003, &[], None).unwrap().0);
    }

    /// After a trial cut short: the settings as they were found on 2026-12-29.
    #[test]
    #[ignore]
    fn repair() {
        let mut p = open();
        println!("end of live view {:?}", p.run(0x1018, &[0xFFFF_FFFF], None).map(|r| r.0));
        println!("holds {:x?}", p.run(0x1007, &[0xFFFF_FFFF, 0, 0], None).map(|r| r.1));
        println!("priority {:x?}", put(&mut p, 0xD207, &[2, 0]));
        std::thread::sleep(Duration::from_millis(500));
        for (c, v) in [(0x500Au32, &[2u8, 0x80][..]), (0xD01B, &[1, 0]), (0x500D, &[0x71, 0x30, 0, 0]), (0x5007, &[0xfa, 0]), (0x500E, &[6, 0]), (0xD207, &[1, 0])] {
            let now = p.run(0x1015, &[c], None).unwrap().1;
            println!("{c:x} {now:x?}{}", if now == v { String::new() } else { format!(" back {:x?}", put(&mut p, c, v)) });
        }
        println!("then {:x?}", [0x500Au32, 0xD01B, 0x500E, 0xD207, 0xD018].map(|c| p.run(0x1015, &[c], None).unwrap().1));
        println!("close {:#x}", p.run(0x1003, &[], None).unwrap().0);
    }

    /// What makes the live view go on to its next picture; nothing is deleted.
    #[test]
    #[ignore]
    fn next_view() {
        let mut t = Trial { p: open(), live: None, out: Default::default() };
        let r = (|| -> Result<()> {
            println!("priority {:x?}", put(&mut t.p, 0xD207, &[2, 0]));
            std::thread::sleep(Duration::from_millis(300));
            println!("start {:#x}", t.start()?);
            for way in ["object", "info, object", "handles, info, object", "events, object"] {
                let (began, mut seen, mut empty) = (Instant::now(), std::collections::BTreeSet::new(), 0);
                while began.elapsed() < Duration::from_millis(1500) {
                    if way.contains("handles") {
                        t.p.run(0x1007, &[0xFFFF_FFFF, 0, 0], None)?;
                    }
                    if way.contains("info") {
                        t.p.run(0x1008, &[0x8000_0001], None)?;
                    }
                    if way.contains("events") {
                        t.p.run(0x1015, &[0xD212], None)?;
                    }
                    let d = t.view()?;
                    if d.is_empty() { empty += 1 } else { seen.insert(d); }
                    std::thread::sleep(Duration::from_millis(25));
                }
                println!("{way}: {} different, {empty} empty", seen.len());
            }
            let (_, h) = t.p.run(0x1007, &[0xFFFF_FFFF, 0, 0], None)?;
            println!("objects {h:x?}");
            Ok(())
        })();
        println!("{r:?} stop {:x?}", t.stop());
        std::thread::sleep(Duration::from_millis(300));
        println!("priority back {:x?}", put(&mut t.p, 0xD207, &[1, 0]));
        println!("close {:#x}", t.p.run(0x1003, &[], None).unwrap().0);
    }
}
