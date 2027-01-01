// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Protocol exploration and test tools.

use plenka_roll::device::*;
use plenka_roll::progress::Report;
use plenka_roll::tiff;
use anyhow::{bail, Context, Result};
use plenka_drivers::esci::Esci;
use plenka_drivers::CommandSet;
use plenka_drivers::esci2::codec::Tokenizer;
use plenka_drivers::esci2::{Esci2, Fcc, Mode};
use plenka_drivers::transport::{Transport, UsbTransport};
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

/// What [`probe`] needs of a port: writes, and whatever comes back.
pub(crate) trait Probe {
    fn send(&mut self, bytes: &[u8]) -> Result<()>;
    /// What came within `wait`, possibly nothing.
    fn read_some(&mut self, wait: Duration) -> Result<Vec<u8>>;
}

impl Probe for UsbTransport {
    fn send(&mut self, bytes: &[u8]) -> Result<()> {
        Ok(self.write(bytes)?)
    }

    fn read_some(&mut self, wait: Duration) -> Result<Vec<u8>> {
        Ok(UsbTransport::read_some(self, wait)?)
    }
}

/// Refuse to send a scanner known to have other commands (`sets`: those the
/// tool sends) what it would take for something else; one not known is tried.
fn speaks(model: Option<&plenka_drivers::Model>, sets: &[CommandSet]) -> Result<()> {
    match model {
        Some(m) if !sets.contains(&m.command_set) => bail!("the {} does not have these commands ({:?})", m.name, m.command_set),
        _ => Ok(()),
    }
}

/// `plenka dev probe`.
pub(crate) fn probe(device: Option<&str>, r: &dyn Report) -> Result<()> {
    let scanner = select(device, r)?;
    speaks(scanner.model, &[CommandSet::Esci, CommandSet::Esci2])?;
    let mut usb = open_usb(&scanner)?;
    let wait = Duration::from_secs(3);
    usb.set_timeout(wait);
    probe_on(&mut usb, wait, &mut std::io::stdout())
}

/// Which protocol the scanner on `port` speaks, tried as told in `out`.
pub(crate) fn probe_on(port: &mut dyn Probe, wait: Duration, out: &mut dyn Write) -> Result<()> {
    // Drain anything left over from an earlier session.
    let stale = port.read_some(Duration::from_millis(300))?;
    if !stale.is_empty() {
        writeln!(out, "-- stale data before probing: {}", stale.escape_ascii())?;
    }
    let mut step = |what: &str, bytes: &[u8]| -> Result<Vec<u8>> {
        writeln!(out, "-- {what}")?;
        writeln!(out, "   > {}", bytes.escape_ascii())?;
        port.send(bytes)?;
        let mut got = Vec::new();
        loop {
            let chunk = port.read_some(wait)?;
            if chunk.is_empty() {
                break;
            }
            got.extend(chunk);
            if got.len() >= 64 || got.len() == 1 {
                break;
            }
        }
        if got.is_empty() {
            writeln!(out, "   < (nothing within {wait:?})")?;
        } else {
            writeln!(out, "   < {}  [{}]", got.escape_ascii(), describe(&got))?;
        }
        Ok(got)
    };

    // Inquiry mode, again after leaving a stale mode, then control mode.
    let tries: [(&str, &[u8], Option<&str>); 3] = [
        ("enter inquiry mode (FS Y)", &[0x1C, b'Y'], None),
        ("enter inquiry mode again (FS Y)", &[0x1C, b'Y'], Some("leave a stale mode (FIN)")),
        ("enter control mode (FS X)", &[0x1C, b'X'], None),
    ];
    for (what, bytes, before) in tries {
        if let Some(leave) = before {
            step(leave, b"FIN x0000000")?;
        }
        if step(what, bytes)? == [0x06] {
            step("INFO", b"INFOx0000000")?;
            step("leave mode (FIN)", b"FIN x0000000")?;
            return Ok(());
        }
    }

    // Legacy ESC/I identification (read-only).
    step("legacy ESC/I identity (ESC I)", &[0x1B, b'I'])?;
    step("legacy ESC/I extended identity (FS I)", &[0x1C, b'I'])?;
    Ok(())
}

/// [`plenka_filmscan::focus::score`] of the first channel, over the central 90%
/// of the image. `None` for an image too small to measure.
pub(crate) fn sharpness(img: &plenka_drivers::esci::job::Image) -> Option<(f64, f64)> {
    let (w, h) = (img.width as usize, img.height as usize);
    let spp = img.color.samples_per_pixel() as usize;
    let plane: Vec<f32> = (0..w * h).map(|i| plenka_roll::imageops::sample(img, i * spp)).collect();
    plenka_filmscan::focus::score(&plane, w, h, 20)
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

pub(crate) fn hexdump(data: &[u8], out: &mut dyn Write) -> std::io::Result<()> {
    for (i, chunk) in data.chunks(16).enumerate() {
        let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
        let ascii: String =
            chunk.iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' }).collect();
        writeln!(out, "  {:06x}  {:<47}  {ascii}", i * 16, hex.join(" "))?;
    }
    Ok(())
}

/// `plenka dev focus`: optionally select the transparency unit, set ESC p,
/// read ESC q.
pub(crate) fn focus(device: Option<&str>, value: Option<String>, tpu: bool, r: &dyn Report) -> Result<()> {
    let scanner = select(device, r)?;
    speaks(scanner.model, &[CommandSet::Esci])?;
    let mut s = Esci::new(transport(&scanner, r)?);
    focus_on(&mut s, value.as_deref(), tpu, Duration::from_millis(500), &mut std::io::stdout())
}

/// [`focus`] on a session, `pause` between the reads after ESC p.
pub(crate) fn focus_on<T: Transport>(s: &mut Esci<T>, value: Option<&str>, tpu: bool, pause: Duration, out: &mut dyn Write) -> Result<()> {
    if tpu {
        s.set_option_unit(plenka_drivers::esci::option_control::ENABLE)?;
        writeln!(out, "ESC e 01 -> ACK")?;
    }
    writeln!(out, "ESC q before: {:#04x}", s.focus()?)?;
    if let Some(v) = value {
        let v = u8::from_str_radix(v.trim_start_matches("0x"), 16)?;
        match s.set_focus(v) {
            Ok(()) => writeln!(out, "ESC p {v:#04x} -> ACK")?,
            Err(e) => writeln!(out, "ESC p {v:#04x} -> {e}")?,
        }
        for i in 0..3 {
            writeln!(out, "ESC q after ({i}): {:#04x}", s.focus()?)?;
            std::thread::sleep(pause);
        }
        let st = s.status()?;
        writeln!(out, "FS F main {:#04x} main2 {:#04x} tpu {:#04x}", st.main, st.main2, st.tpu)?;
    }
    Ok(())
}

/// `plenka dev raw`: one ESC/I-2 request, reply dumped.
pub(crate) fn raw(device: Option<&str>, code: &str, control: bool, r: &dyn Report) -> Result<()> {
    let code = parse_fcc(code)?;
    let scanner = select(device, r)?;
    speaks(scanner.model, &[CommandSet::Esci, CommandSet::Esci2])?;
    raw_on(&mut Esci2::new(transport(&scanner, r)?), code, control, &mut std::io::stdout())
}

/// [`raw`] on a session.
pub(crate) fn raw_on<T: Transport>(s: &mut Esci2<T>, code: Fcc, control: bool, out: &mut dyn Write) -> Result<()> {
    let modes: &[Mode] = if control { &[Mode::Control] } else { &[Mode::Inquiry] };
    let reply = s.request_in(modes, code, None)?;
    s.close()?;
    writeln!(out, "reply  '{}'  payload {} bytes", reply.code, reply.payload.len())?;
    write!(out, "{}", section("header", &reply.header))?;
    writeln!(out, "tokens:")?;
    match Tokenizer::new(reply.payload.clone()).collect_all() {
        Ok(tokens) => {
            for t in tokens {
                writeln!(out, "  {t}")?;
            }
        }
        Err(e) => writeln!(out, "  (cannot tokenize: {e})")?,
    }
    writeln!(out, "hex:")?;
    hexdump(&reply.payload, out)?;
    Ok(())
}

/// `plenka dev sharpness`.
pub(crate) fn sharpness_files(files: Vec<PathBuf>, out: &mut dyn Write) -> Result<()> {
    for f in files {
        let img = tiff::read(&f).with_context(|| format!("read {}", f.display()))?;
        let Some((score, mean)) = sharpness(&img) else { bail!("{}: too small to measure", f.display()) };
        writeln!(out, "{:>8.4}  (mean {:.3})  {}", score, mean, f.display())?;
    }
    Ok(())
}

/// `plenka dev perf`: each path's statistics summed up (the interface's
/// folder without one), with the machines that recorded them.
pub(crate) fn perf(paths: Vec<PathBuf>, out: &mut dyn Write) -> Result<()> {
    let paths = if paths.is_empty() { vec![plenka_roll::perf::default_dir()?] } else { paths };
    for p in paths {
        let (records, sessions) = plenka_roll::perf::read(std::slice::from_ref(&p))?;
        writeln!(out, "{}: {} records", p.display(), records.len())?;
        let mut machines: Vec<String> = sessions
            .iter()
            .filter_map(|s| plenka_roll::perf::parse_object(s))
            .map(|f| {
                let v = |k: &str| f.iter().find(|(n, _)| n == k).map_or("?".to_string(), |(_, v)| match v {
                    plenka_roll::perf::Value::Number(n) => n.to_string(),
                    plenka_roll::perf::Value::Text(s) => s.clone(),
                    plenka_roll::perf::Value::Null => "none".to_string(),
                });
                format!("plenka {} on {}, {} cores ({} threads), {} MiB, GPU {}, SIMD {}", v("version"), v("os"), v("cores"), v("threads"), v("ram_mb"), v("gpu"), v("simd"))
            })
            .collect();
        machines.dedup();
        for m in machines {
            writeln!(out, "  {m}")?;
        }
        write!(out, "{}", plenka_roll::perf::summary_text(&plenka_roll::perf::summary(&records)))?;
        writeln!(out)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use plenka_drivers::esci::job::{ColorFormat, Image};
    use plenka_drivers::transport::mock::{MockTransport, Step::*};
    use std::collections::VecDeque;

    #[test]
    fn perf_sums_up_the_records_with_their_machines() {
        let dir = plenka_roll::testutil::tmp_dir("dev-perf");
        let r = plenka_roll::perf::Record { unix: 1.0, job: 1, kind: "export".into(), frame: Some(0), stage: "grain".into(), ms: 40.0, pixels: 4_000_000, status: plenka_roll::perf::Status::Done, engine: "cpu".into() };
        let header = r#"{"session":"2026:12:21 10:00:00","version":"0.3.0","os":"linux","cores":8,"threads":8,"ram_mb":16000,"gpu":null,"simd":"avx2"}"#;
        std::fs::write(dir.join("a.jsonl"), format!("{header}\n{}\n{}\n", r.json(), r.json())).unwrap();
        let mut out = Vec::new();
        perf(vec![dir.to_path_buf()], &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains(": 2 records"), "{text}");
        assert!(text.contains("plenka 0.3.0 on linux, 8 cores (8 threads), 16000 MiB, GPU none, SIMD avx2"), "{text}");
        assert!(text.contains("grain"), "{text}");
    }

    /// A port answering each write with its replies, in order.
    struct Port {
        sent: Vec<Vec<u8>>,
        replies: VecDeque<Vec<Vec<u8>>>,
        now: VecDeque<Vec<u8>>,
    }

    impl Port {
        fn new(stale: &[u8], replies: Vec<Vec<Vec<u8>>>) -> Self {
            Port { sent: Vec::new(), replies: replies.into(), now: [stale.to_vec()].into() }
        }
    }

    impl Probe for Port {
        fn send(&mut self, bytes: &[u8]) -> Result<()> {
            self.sent.push(bytes.to_vec());
            self.now = self.replies.pop_front().expect("a reply for each write").into();
            Ok(())
        }

        fn read_some(&mut self, _: Duration) -> Result<Vec<u8>> {
            Ok(self.now.pop_front().unwrap_or_default())
        }
    }

    fn probed(port: &mut Port) -> String {
        let mut out = Vec::new();
        probe_on(port, Duration::ZERO, &mut out).unwrap();
        assert!(port.replies.is_empty(), "every reply was asked for");
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn probing_an_esci2_scanner() {
        let info = b"#---".to_vec();
        let mut port = Port::new(b"", vec![vec![vec![6]], vec![info], vec![b"FIN ".to_vec()]]);
        let out = probed(&mut port);
        assert_eq!(port.sent, [vec![0x1C, b'Y'], b"INFOx0000000".to_vec(), b"FIN x0000000".to_vec()]);
        assert!(out.contains("< \\x06  [ACK]") && out.contains("[data]"), "{out}");
    }

    #[test]
    fn probing_a_legacy_scanner() {
        // Stale bytes, then NAK to every mode; the identity comes in pieces.
        let nak = || vec![vec![0x15]];
        let id: Vec<Vec<u8>> = vec![vec![0x02, 0, 4], vec![0; 64]];
        let replies = vec![nak(), vec![], nak(), nak(), id, vec![]];
        let mut port = Port::new(b"zz", replies);
        let out = probed(&mut port);
        assert!(out.starts_with("-- stale data before probing: zz"), "{out}");
        assert!(out.contains("leave a stale mode") && out.contains("[NAK]") && out.contains("[STX: legacy ESC/I data block]"), "{out}");
        assert!(out.ends_with("< (nothing within 0ns)\n"), "{out}");
        assert_eq!(port.sent.last().unwrap(), &[0x1C, b'I']);
    }

    #[test]
    fn small_helpers() {
        assert_eq!(parse_fcc("FIN").unwrap(), Fcc(*b"FIN "));
        assert!(parse_fcc("").is_err() && parse_fcc("TOOLONG").is_err() && parse_fcc("é").is_err());
        let mut out = Vec::new();
        hexdump(b"0123456789abcdef\x01", &mut out).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), format!("  000000  {}  0123456789abcdef\n  000010  01{}  .\n", (b'0'..=b'9').chain(b'a'..=b'f').map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "), " ".repeat(45)));
    }

    fn gray(w: u32, h: u32, f: impl Fn(u32, u32) -> u16) -> Image {
        let data = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).flat_map(|(x, y)| f(x, y).to_le_bytes()).collect();
        Image { width: w, height: h, color: ColorFormat::Gray16, resolution: 100, data }
    }

    #[test]
    fn sharpness_of_flat_and_edged_images() {
        assert!(sharpness(&gray(2, 9, |_, _| 1)).is_none());
        let (flat, mean) = sharpness(&gray(20, 20, |_, _| 30000)).unwrap();
        assert!(flat == 0.0 && (mean - 30000.0 / 65535.0).abs() < 1e-3, "{flat} {mean}");
        let (edged, _) = sharpness(&gray(20, 20, |x, y| if (x + y) % 2 == 0 { 40000 } else { 20000 })).unwrap();
        assert!(edged > 1.0, "{edged}");

        let dir = plenka_roll::testutil::tmp_dir("dev-sharpness");
        let (sharp, small) = (dir.join("sharp.tiff"), dir.join("small.tiff"));
        tiff::write(std::fs::File::create(&sharp).unwrap(), &gray(20, 20, |x, _| (x % 2) as u16 * 50000 + 1000)).unwrap();
        tiff::write(std::fs::File::create(&small).unwrap(), &gray(2, 2, |_, _| 1)).unwrap();
        let mut out = Vec::new();
        sharpness_files(vec![sharp.clone()], &mut out).unwrap();
        assert!(String::from_utf8(out).unwrap().ends_with(&format!("{}\n", sharp.display())));
        let e = sharpness_files(vec![small], &mut Vec::new()).unwrap_err().to_string();
        assert!(e.contains("too small"), "{e}");
        assert!(sharpness_files(vec![dir.join("none.tiff")], &mut Vec::new()).is_err());
    }

    #[test]
    fn focus_set_and_read_back() {
        use plenka_drivers::esci::{ACK, ESC, FS};
        let q = |at: u8| [Write(vec![ESC, b'q']), Read(vec![0x02, 0, 2, 0, 0, at])];
        let mut script = vec![Write(vec![ESC, b'e']), Read(vec![ACK]), Write(vec![1]), Read(vec![ACK])];
        script.extend(q(0x40));
        script.extend([Write(vec![ESC, b'p']), Read(vec![ACK]), Write(vec![0x59]), Read(vec![0x15])]);
        script.extend(q(0x40).into_iter().chain(q(0x40)).chain(q(0x40)));
        script.extend([Write(vec![FS, b'F']), Read(vec![0; 16])]);
        let mut s = Esci::new(MockTransport::new(script));
        let mut out = Vec::new();
        focus_on(&mut s, Some("0x59"), true, Duration::ZERO, &mut out).unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(out.starts_with("ESC e 01 -> ACK\nESC q before: 0x40\nESC p 0x59 -> ESC p refused"), "{out}");
        assert!(out.contains("ESC q after (2): 0x40") && out.ends_with("tpu 0x00\n"), "{out}");
        assert!(s.into_inner().finished());
    }

    /// Nothing asked to be set: the place alone is read. One that takes it says so.
    #[test]
    fn focus_read_alone_and_taken() {
        use plenka_drivers::esci::{ACK, ESC, FS};
        let q = |at: u8| vec![Write(vec![ESC, b'q']), Read(vec![0x02, 0, 2, 0, 0, at])];
        let run = |script, value| {
            let (mut s, mut out) = (Esci::new(MockTransport::new(script)), Vec::new());
            let r = focus_on(&mut s, value, false, Duration::ZERO, &mut out);
            (r, String::from_utf8(out).unwrap())
        };
        assert_eq!(run(q(0x40), None).1, "ESC q before: 0x40\n");
        let taken = [q(0x40), vec![Write(vec![ESC, b'p']), Read(vec![ACK]), Write(vec![0x59]), Read(vec![ACK])], q(0x59), q(0x59), q(0x59), vec![Write(vec![FS, b'F']), Read(vec![0; 16])]].concat();
        assert!(run(taken, Some("59")).1.contains("ESC p 0x59 -> ACK\nESC q after (0): 0x59"));
        assert!(run(q(0x40), Some("far")).0.is_err());
    }

    #[test]
    fn a_tool_only_for_the_scanners_of_its_commands() {
        let model = |set: CommandSet| plenka_drivers::MODELS.iter().find(|m| m.command_set == set);
        let esci = [CommandSet::Esci, CommandSet::Esci2];
        assert!(model(CommandSet::Esci).is_some() && speaks(model(CommandSet::Esci), &esci).is_ok() && speaks(None, &esci).is_ok());
        for set in [CommandSet::HostBase, CommandSet::OpticFilm, CommandSet::Canon] {
            assert!(speaks(model(set), &esci[..1]).is_err());
            assert!(speaks(model(set), &esci).unwrap_err().to_string().contains("does not have"));
        }
    }

    #[test]
    fn a_raw_request_dumped() {
        use plenka_drivers::esci2::codec::Encoder;
        let header = |code: &[u8; 4], size: usize| {
            let mut h = Encoder::new();
            h.code(Fcc(*code)).hex(size as u32).unwrap();
            let mut v = h.into_bytes();
            v.extend_from_slice(b"#---");
            v.resize(64, 0);
            v
        };
        let payload = b"#PRDh004V850#xyz".to_vec();
        let script = vec![
            Write(vec![0x1C, b'Y']),
            Read(vec![6]),
            Write(b"INFOx0000000".to_vec()),
            Read(header(b"INFO", payload.len())),
            Read(payload),
            Write(b"FIN x0000000".to_vec()),
            Read(header(b"FIN ", 0)),
        ];
        let mut s = Esci2::new(MockTransport::new(script));
        let mut out = Vec::new();
        raw_on(&mut s, parse_fcc("INFO").unwrap(), false, &mut out).unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(out.starts_with("reply  'INFO'  payload 16 bytes\n== header\n"), "{out}");
        assert!(out.contains("tokens:\n") && out.contains("hex:\n  000000  23 50 52 44"), "{out}");
        // A payload that makes no sense is dumped all the same.
        let script = vec![Write(vec![0x1C, b'X']), Read(vec![6]), Write(b"STATx0000000".to_vec()), Read(header(b"STAT", 8)), Read(b"#PRDhZZZ".to_vec()), Write(b"FIN x0000000".to_vec()), Read(header(b"FIN ", 0))];
        let mut out = Vec::new();
        raw_on(&mut Esci2::new(MockTransport::new(script)), parse_fcc("STAT").unwrap(), true, &mut out).unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("(cannot tokenize: ") && out.contains("000000  23 50 52 44 68 5a 5a 5a"), "{out}");
    }
}
