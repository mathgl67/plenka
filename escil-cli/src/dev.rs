//! Protocol exploration and test tools.

use crate::device::*;
use crate::tiff;
use anyhow::{bail, Context, Result};
use escil::esci::Esci;
use escil::esci2::codec::Tokenizer;
use escil::esci2::{Fcc, Mode};
use escil::transport::{Transport, UsbTransport};
use std::path::PathBuf;
use std::time::Duration;

pub(crate) fn probe(device: Option<&str>) -> Result<()> {
    let mut usb = open_usb(device)?;
    let wait = Duration::from_secs(3);
    usb.set_timeout(wait);

    let step = |usb: &mut UsbTransport, what: &str, bytes: &[u8]| -> Result<Vec<u8>> {
        println!("-- {what}");
        println!("   > {}", bytes.escape_ascii());
        usb.write(bytes)?;
        let mut got = Vec::new();
        loop {
            let chunk = usb.read_some(wait)?;
            if chunk.is_empty() {
                break;
            }
            got.extend(chunk);
            if got.len() >= 64 || got.len() == 1 {
                break;
            }
        }
        if got.is_empty() {
            println!("   < (nothing within {wait:?})");
        } else {
            println!("   < {}  [{}]", got.escape_ascii(), describe(&got));
        }
        Ok(got)
    };

    // Drain anything left over from an earlier session.
    let stale = usb.read_some(Duration::from_millis(300))?;
    if !stale.is_empty() {
        println!("-- stale data before probing: {}", stale.escape_ascii());
    }

    let r = step(&mut usb, "enter inquiry mode (FS Y)", &[0x1C, b'Y'])?;
    if r == [0x06] {
        step(&mut usb, "INFO", b"INFOx0000000")?;
        step(&mut usb, "leave mode (FIN)", b"FIN x0000000")?;
        return Ok(());
    }

    // Maybe still in a mode from a previous session: try to leave it.
    step(&mut usb, "leave a stale mode (FIN)", b"FIN x0000000")?;
    let r = step(&mut usb, "enter inquiry mode again (FS Y)", &[0x1C, b'Y'])?;
    if r == [0x06] {
        step(&mut usb, "INFO", b"INFOx0000000")?;
        step(&mut usb, "leave mode (FIN)", b"FIN x0000000")?;
        return Ok(());
    }

    let r = step(&mut usb, "enter control mode (FS X)", &[0x1C, b'X'])?;
    if r == [0x06] {
        step(&mut usb, "INFO", b"INFOx0000000")?;
        step(&mut usb, "leave mode (FIN)", b"FIN x0000000")?;
        return Ok(());
    }

    // Legacy ESC/I identification (read-only).
    step(&mut usb, "legacy ESC/I identity (ESC I)", &[0x1B, b'I'])?;
    step(&mut usb, "legacy ESC/I extended identity (FS I)", &[0x1C, b'I'])?;
    Ok(())
}

/// Standard deviation of the Laplacian of the first channel, divided by the
/// mean level, over the central 90% of the image. Higher is sharper.
/// `None` for an image too small to measure (under 3 x 3).
pub(crate) fn sharpness(img: &escil::esci::job::Image) -> Option<(f64, f64)> {
    let (w, h) = (img.width as usize, img.height as usize);
    if w < 3 || h < 3 {
        return None;
    }
    let spp = img.color.samples_per_pixel() as usize;
    let sixteen = img.color.bits_per_sample() == 16;
    let max = if sixteen { 65535.0 } else { 255.0 };
    let at = |x: usize, y: usize| -> f64 {
        let i = (y * w + x) * spp;
        if sixteen {
            u16::from_le_bytes([img.data[2 * i], img.data[2 * i + 1]]) as f64 / max
        } else {
            img.data[i] as f64 / max
        }
    };
    let (x0, x1, y0, y1) = (w / 20 + 1, w - w / 20 - 1, h / 20 + 1, h - h / 20 - 1);
    let (mut sum, mut sum2, mut level, mut n) = (0.0, 0.0, 0.0, 0.0);
    for y in y0..y1 {
        for x in x0..x1 {
            let c = at(x, y);
            let lap = at(x - 1, y) + at(x + 1, y) + at(x, y - 1) + at(x, y + 1) - 4.0 * c;
            sum += lap;
            sum2 += lap * lap;
            level += c;
            n += 1.0;
        }
    }
    let mean_lap = sum / n;
    let sd = (sum2 / n - mean_lap * mean_lap).max(0.0).sqrt();
    let mean = level / n;
    Some((sd / mean.max(1e-9), mean))
}

pub(crate) fn describe(b: &[u8]) -> &'static str {
    match b {
        [0x06] => "ACK",
        [0x15] => "NAK",
        [0x02, ..] => "STX: legacy ESC/I data block",
        _ => "data",
    }
}

pub(crate) fn parse_fcc(s: &str) -> Result<Fcc> {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 4 || !s.is_ascii() {
        bail!("request code must be 1 to 4 ASCII characters");
    }
    let mut code = [b' '; 4];
    code[..b.len()].copy_from_slice(b);
    Ok(Fcc(code))
}

pub(crate) fn hexdump(data: &[u8]) {
    for (i, chunk) in data.chunks(16).enumerate() {
        let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
        let ascii: String =
            chunk.iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' }).collect();
        println!("  {:06x}  {:<47}  {ascii}", i * 16, hex.join(" "));
    }
}

/// `escil dev focus`: optionally select the transparency unit, set ESC p,
/// read ESC q.
pub(crate) fn focus(device: Option<&str>, value: Option<String>, tpu: bool) -> Result<()> {
    let mut s = Esci::new(transport(&select(device)?)?);
    if tpu {
        s.set_option_unit(escil::esci::option_control::ENABLE)?;
        println!("ESC e 01 -> ACK");
    }
    println!("ESC q before: {:#04x}", s.focus()?);
    if let Some(v) = value {
        let v = u8::from_str_radix(v.trim_start_matches("0x"), 16)?;
        match s.set_focus(v) {
            Ok(()) => println!("ESC p {v:#04x} -> ACK"),
            Err(e) => println!("ESC p {v:#04x} -> {e}"),
        }
        for i in 0..3 {
            println!("ESC q after ({i}): {:#04x}", s.focus()?);
            std::thread::sleep(Duration::from_millis(500));
        }
        let st = s.status()?;
        println!("FS F main {:#04x} main2 {:#04x} tpu {:#04x}", st.main, st.main2, st.tpu);
    }
    Ok(())
}

/// `escil dev raw`: one ESC/I-2 request, reply dumped.
pub(crate) fn raw(device: Option<&str>, code: &str, control: bool) -> Result<()> {
    let code = parse_fcc(code)?;
    let mut s = open(device)?;
    let modes: &[Mode] = if control { &[Mode::Control] } else { &[Mode::Inquiry] };
    let reply = s.request_in(modes, code, None)?;
    s.close()?;
    println!("reply  '{}'  payload {} bytes", reply.code, reply.payload.len());
    section("header", &reply.header);
    println!("tokens:");
    match Tokenizer::new(reply.payload.clone()).collect_all() {
        Ok(tokens) => {
            for t in tokens {
                println!("  {t}");
            }
        }
        Err(e) => println!("  (cannot tokenize: {e})"),
    }
    println!("hex:");
    hexdump(&reply.payload);
    Ok(())
}

/// `escil dev sharpness`.
pub(crate) fn sharpness_files(files: Vec<PathBuf>) -> Result<()> {
    for f in files {
        let img = tiff::read(&f).with_context(|| format!("read {}", f.display()))?;
        let Some((score, mean)) = sharpness(&img) else { bail!("{}: too small to measure", f.display()) };
        println!("{:>8.4}  (mean {:.3})  {}", score, mean, f.display());
    }
    Ok(())
}
