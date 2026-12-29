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
}
