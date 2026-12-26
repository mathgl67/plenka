// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Finding and opening scanners, and the `info` command. Nothing is
//! printed here: notes go to the [`Report`], what is asked for is returned.

use crate::progress::Report;
use crate::settings::AreaMm;
use crate::{plustek, v600};
use anyhow::{bail, Context, Result};
use plenka_drivers::esci::job::{gamma, ColorFormat, FilmType, ScanRequest, Source};
use plenka_drivers::esci::Esci;
use plenka_drivers::esci2::parse::write_tree;
use plenka_drivers::esci2::{Dict, Esci2};
use plenka_drivers::transport::{Drain, Trace, Transport, UsbTransport};
use plenka_drivers::plustek::{Bus, OpticFilm, UsbBus};
use plenka_drivers::hostbase::firmware::Firmware;
use plenka_drivers::hostbase::{self, HostBase};
use plenka_drivers::{CommandSet, Scanner};
use std::path::PathBuf;
use std::time::Duration;

/// The scanners plugged in, one line each (`plenka list`).
pub fn scanner_lines() -> Result<Vec<String>> {
    let found = plenka_drivers::find_scanners()?;
    if found.is_empty() {
        return Ok(vec!["No scanner found.".to_string()]);
    }
    Ok(found
        .iter()
        .map(|s| {
            let d = &s.info;
            let name = match s.model {
                Some(m) => m.name.to_string(),
                None => format!("unknown ({})", d.product_string().unwrap_or("?")),
            };
            format!("{:04x}:{:04x}  bus {} addr {}  {name}{}", d.vendor_id(), d.product_id(), d.bus_id(), d.device_address(), driver_note(d))
        })
        .collect())
}

/// The scanner `device` (VID:PID in hex) names, else the first known one.
pub fn select(device: Option<&str>, r: &dyn Report) -> Result<plenka_drivers::FoundScanner> {
    let found = plenka_drivers::find_scanners()?;
    let ids: Vec<_> = found.iter().map(|s| (s.info.vendor_id(), s.info.product_id(), s.model)).collect();
    let Some(i) = choose(&ids, device)? else { bail!("no matching scanner found (try `plenka list`)") };
    let scanner = found.into_iter().nth(i).context("the scanner chosen")?;
    if let Some(m) = scanner.model {
        r.line(format!("Using {} ({:04x}:{:04x})", m.name, m.vid, m.pid));
    }
    Ok(scanner)
}

/// Which of the devices `found` (VID, PID, model) `device` names: with
/// none, the first known one, an ESC/I scanner before a host based one
/// (one plenka can scan with first, if there are several).
fn choose(found: &[(u16, u16, Option<&plenka_drivers::Model>)], device: Option<&str>) -> Result<Option<usize>> {
    let all = found.iter().enumerate();
    Ok(match device {
        Some(spec) => {
            let (vid, pid) = spec.split_once(':').context("--device must be VID:PID")?;
            let (vid, pid) = (u16::from_str_radix(vid, 16)?, u16::from_str_radix(pid, 16)?);
            all.clone().find(|(_, s)| (s.0, s.1) == (vid, pid)).map(|(i, _)| i)
        }
        None => all
            .filter(|(_, s)| s.2.is_some())
            .min_by_key(|(_, s)| s.2.is_some_and(|m| m.command_set == CommandSet::HostBase))
            .map(|(i, _)| i),
    })
}

/// The USB transport of the scanner `device` names, as it is: not
/// brought back to a known state (`plenka dev probe`).
pub fn open_usb(device: Option<&str>, r: &dyn Report) -> Result<UsbTransport> {
    open_scanner(&select(device, r)?)
}

/// On Windows, the driver the scanner is on: plenka needs WinUSB.
#[cfg(windows)]
fn driver_note(d: &plenka_drivers::nusb::DeviceInfo) -> String {
    match d.driver() {
        Some(drv) if drv.eq_ignore_ascii_case("winusb") => "  (driver WinUSB)".to_string(),
        Some(drv) => format!("  (driver {drv}: plenka needs WinUSB, install it with Zadig, see the README)"),
        None => "  (no driver: install WinUSB with Zadig, see the README)".to_string(),
    }
}

#[cfg(not(windows))]
fn driver_note(_: &plenka_drivers::nusb::DeviceInfo) -> String {
    String::new()
}

/// Why Windows did not open a scanner on `driver`: the driver, or with
/// WinUSB most likely another program.
#[cfg(any(windows, test))]
fn windows_hint(driver: Option<&str>) -> String {
    match driver {
        Some(d) if d.eq_ignore_ascii_case("winusb") => {
            "cannot open the scanner (its driver is WinUSB, as needed; another program may be using it, another plenka included: close it, or unplug the scanner and plug it in again)".to_string()
        }
        d => format!("cannot open the scanner (driver {}; plenka needs WinUSB: install it with Zadig, see the README)", d.unwrap_or("none")),
    }
}

/// Why macOS did not open a scanner: another program holds its interface
/// (`kIOReturnExclusiveAccess`, 0xe00002c5), most often Epson's own.
#[cfg(any(target_os = "macos", test))]
const MACOS_HINT: &str = "cannot open the scanner (another program is using it: quit Epson Event Manager, Epson Scan 2, Image Capture, VueScan or another plenka, then unplug the scanner and plug it in again; see Troubleshooting in the guide)";

/// Why the system did not open a scanner.
fn open_hint(s: &plenka_drivers::FoundScanner) -> String {
    let _ = s;
    #[cfg(windows)]
    let hint = windows_hint(s.info.driver());
    #[cfg(target_os = "macos")]
    let hint = MACOS_HINT.to_string();
    #[cfg(not(any(windows, target_os = "macos")))]
    let hint = "cannot open the scanner (permissions? see udev/60-plenka.rules)".to_string();
    hint
}

fn open_scanner(s: &plenka_drivers::FoundScanner) -> Result<UsbTransport> {
    UsbTransport::open(&s.info).with_context(|| open_hint(s))
}

/// The bus of an OpticFilm, recorded and printed as [`transport`] does.
fn film_bus(s: &plenka_drivers::FoundScanner) -> Result<(OpticFilm, Box<dyn Bus>)> {
    let model = s.model.context("a scanner known")?;
    let of = plustek::of(model).context("an OpticFilm")?;
    let bus = crate::support::EXCHANGES.record(model.name, UsbBus::open(&s.info).with_context(|| open_hint(s))?);
    Ok((of, if std::env::var_os("PLENKA_TRACE").is_some() { Box::new(Trace(bus)) } else { Box::new(bus) }))
}

/// `plenka eject`: give the film holder back.
pub fn eject(device: Option<&str>, r: &dyn Report) -> Result<&'static str> {
    let found = plenka_drivers::find_scanners()?;
    let scanner = if device.is_none() { found.into_iter().find(|s| s.model.is_some_and(is_film)).context("no scanner that draws its film holder in was found")? } else { select(device, r)? };
    if !scanner.model.is_some_and(is_film) {
        bail!("this scanner does not draw its film holder in");
    }
    let (model, bus) = film_bus(&scanner)?;
    plustek::eject(model, bus)
}

fn is_film(m: &plenka_drivers::Model) -> bool {
    m.command_set == CommandSet::OpticFilm
}

/// Open the USB transport. Set PLENKA_TRACE=1 to print every exchange.
///
/// ESC/I scanners are first brought back to a known state (see
/// [`plenka_drivers::esci::resync`]): an interrupted scan or another program can
/// leave them mid-transfer. If that fails, the USB port is reset and the
/// scanner opened again.
pub fn transport(scanner: &plenka_drivers::FoundScanner, r: &dyn Report) -> Result<Box<dyn Transport>> {
    let name = scanner.model.map_or("unknown", |m| m.name);
    // Kept for the report a user sends (`support`), the opening included.
    let open = |s: &plenka_drivers::FoundScanner| Ok::<_, anyhow::Error>(crate::support::EXCHANGES.record(name, open_scanner(s)?));
    let mut usb = open(scanner)?;
    if scanner.model.map(|m| m.command_set) == Some(CommandSet::Esci) {
        usb = resynced(usb, |usb| {
            usb.into_inner().reset().context("USB reset")?;
            std::thread::sleep(Duration::from_secs(3));
            let (vid, pid) = (scanner.info.vendor_id(), scanner.info.product_id());
            let again = plenka_drivers::find_scanners()?
                .into_iter()
                .find(|s| s.info.vendor_id() == vid && s.info.product_id() == pid)
                .context("the scanner did not come back after the USB reset")?;
            open(&again)
        }, r)?;
    }
    if scanner.model.map(|m| m.command_set) == Some(CommandSet::HostBase) {
        usb = silenced(usb, r)?;
    }
    Ok(if std::env::var_os("PLENKA_TRACE").is_some() { Box::new(Trace(usb)) } else { Box::new(usb) })
}

/// What a V600 still sends from a scan that was interrupted, discarded: its
/// next answers would be read from the image.
fn silenced<T: Drain>(mut port: T, r: &dyn Report) -> Result<T> {
    let n = port.drain(Duration::from_millis(300))?;
    if n > 0 {
        r.line(format!("note: the scanner was left mid-transfer ({n} bytes discarded)"));
    }
    Ok(port)
}

/// The ESC/I scanner on `port` brought back to a known state; if it does
/// not answer, `reopen` resets its port and opens it again, once.
fn resynced<T: Drain>(mut port: T, reopen: impl FnOnce(T) -> Result<T>, r: &dyn Report) -> Result<T> {
    match plenka_drivers::esci::resync(&mut port) {
        Ok(plenka_drivers::esci::Resync::Clean) => Ok(port),
        Ok(plenka_drivers::esci::Resync::Recovered { drained }) => {
            r.line(format!("note: the scanner was left mid-transfer; cancelled it ({drained} bytes discarded)"));
            Ok(port)
        }
        Err(plenka_drivers::Error::Refused { .. }) => {
            // It answers, but not to FS: an older ESC/I level.
            let mut s = Esci::new(port);
            let level = s.identity().map_or("unknown".to_string(), |id| String::from_utf8_lossy(&id.command_level).into_owned());
            bail!(
                "the scanner refuses the FS commands (it reports ESC/I level {level}): plenka scans only \
                 with them (levels B7 and B8), so it cannot drive this scanner yet"
            )
        }
        Err(e) => {
            r.line(format!("note: the scanner does not answer ({e}); resetting its USB port..."));
            let mut port = reopen(port)?;
            plenka_drivers::esci::resync(&mut port).context("the scanner still does not answer after a USB reset; switch it off and on")?;
            r.line("note: the scanner answers again after the USB reset".to_string());
            Ok(port)
        }
    }
}

/// Open a scanner to scan with it.
pub fn session(scanner: &plenka_drivers::FoundScanner, r: &dyn Report) -> Result<Box<dyn Scanner>> {
    match scanner.model.map(|m| m.command_set) {
        Some(CommandSet::Esci) => {
            let mut s = Esci::new(transport(scanner, r)?);
            s.ignore_cancel = scanner.model.is_some_and(|m| m.false_cancel);
            Ok(Box::new(s))
        }
        Some(CommandSet::HostBase) => Ok(Box::new(v600::open(transport(scanner, r)?, &v600::firmware_path()?, r)?)),
        Some(CommandSet::OpticFilm) => {
            let (model, bus) = film_bus(scanner)?;
            Ok(Box::new(plustek::open(model, bus, r)?))
        }
        _ => bail!("plenka cannot scan with this scanner yet"),
    }
}

/// What a host based scanner (V600) says about itself.
pub fn hostbase_info<T: Transport>(s: &mut HostBase<T>) -> Result<String> {
    let st = s.status().context("ESC 03")?;
    let mut out = format!("status: {:02x} {:02x}", st.0[0], st.0[1]);
    if st.needs_firmware() {
        out.push_str("\nno firmware: the scanner needs it uploaded after each start (docs/v600.md)\n");
        return Ok(out);
    }
    let id = s.identity().context("ESC 13")?;
    out.push_str(&format!("{}\n{} {}, firmware {}\n", if st.is_busy() { " (busy)" } else { "" }, id.vendor, id.product, id.version));
    Ok(out)
}

/// The V600's scans as its driver makes them (`plenka dev v600`).
#[derive(Debug, Clone, Default)]
pub struct V600Trial {
    /// The whole film area at 400 dpi, written here.
    pub preview: Option<PathBuf>,
    /// A frame at 3200 dpi, written here.
    pub frame: Option<PathBuf>,
    /// The frame's place in the holder, else the captures' first one.
    pub area: Option<AreaMm>,
    /// The frame's infrared pass too.
    pub ice: bool,
}

impl V600Trial {
    /// The scans asked for, the preview first.
    fn requests(&self) -> Vec<(&std::path::Path, bool, ScanRequest)> {
        let request = |resolution, area| ScanRequest {
            source: Source::Transparency,
            color: ColorFormat::Rgb48,
            resolution,
            area,
            gamma: gamma::LINEAR,
            film_type: FilmType::Negative,
            ..Default::default()
        };
        let area = self.area.map_or(hostbase::job::CAPTURED_FRAME, |(l, t, w, h)| (l / 25.4, t / 25.4, w / 25.4, h / 25.4));
        let preview = self.preview.as_deref().map(|p| (p, false, request(400, None)));
        let frame = self.frame.as_deref().map(|p| (p, self.ice, request(3200, Some(area))));
        preview.into_iter().chain(frame).collect()
    }

    /// What would fail after the scan, or before it, told at once.
    fn check(&self) -> Result<()> {
        for (path, ice, req) in self.requests() {
            hostbase::job::check(&req, ice)?;
            let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
            if folder.is_some_and(|f| !f.is_dir()) {
                bail!("{}: no such folder", path.display());
            }
        }
        Ok(())
    }

    /// Scan on a scanner that is ready.
    pub fn run<T: Transport>(&self, s: &mut HostBase<T>, r: &dyn Report) -> Result<()> {
        for (path, ice, req) in self.requests() {
            let done = if ice { crate::scanning::scan_ice(s, Some("Perfection V600"), &req, (16, false), path, Default::default(), r) } else { crate::scanning::scan(s, Some("Perfection V600"), &req, path, Default::default(), r) };
            done.context("the V600 trial stopped: if the scanner is not back at rest, switch it off and on")?;
        }
        Ok(())
    }
}

/// `plenka dev v600`: its status, after uploading `firmware` if given, then
/// the scans of `trial`.
pub fn v600_command(device: Option<&str>, firmware: Option<&std::path::Path>, trial: &V600Trial, r: &dyn Report) -> Result<String> {
    // Read and checked before the scanner is opened.
    let fw = firmware.map(v600::read_firmware).transpose()?;
    if let Some(fw) = &fw {
        let kept = v600::firmware_path()?;
        v600::keep_firmware(fw, &kept)?;
        r.line(format!("Firmware kept in {}", kept.display()));
    }
    trial.check()?;
    let scanner = select(device.or(Some("04b8:013a")), r)?;
    if scanner.model.map(|m| m.command_set) != Some(CommandSet::HostBase) {
        bail!("this is not a Perfection V600");
    }
    v600_session(&mut HostBase::new(transport(&scanner, r)?), fw, trial, r)
}

/// [`v600_command`] on a scanner opened.
fn v600_session<T: Transport>(s: &mut HostBase<T>, fw: Option<Firmware>, trial: &V600Trial, r: &dyn Report) -> Result<String> {
    let needed = s.status()?.needs_firmware();
    if let Some(fw) = fw.filter(|_| needed) {
        r.line("Uploading the firmware; the scanner then starts and may move its carriage...".to_string());
        s.upload_firmware(&fw)?;
    }
    let mut info = hostbase_info(s)?;
    if !s.status()?.needs_firmware() {
        s.start()?;
        let st = s.state()?;
        info.push_str(&format!("light unit {:02x}, fault {:02x}, carriages at {} (lamp) and {} (sensor)\n", st.light, st.fault, st.at.lamp, st.at.sensor));
    }
    if trial.requests().is_empty() {
        return Ok(info);
    }
    if s.status()?.needs_firmware() {
        bail!("the scanner has no firmware: give it with --firmware");
    }
    r.line(info.trim_end().to_string());
    r.line("This driver is new: stay by the scanner, and switch it off at any unusual noise.".to_string());
    trial.run(s, r)?;
    Ok(String::new())
}

/// Open an ESC/I-2 session.
pub fn open(device: Option<&str>, r: &dyn Report) -> Result<Esci2<Box<dyn Transport>>> {
    Ok(Esci2::new(transport(&select(device, r)?, r)?))
}

/// What an ESC/I scanner says about itself (`plenka info`).
pub fn esci_info<T: Transport>(t: T) -> Result<String> {
    let mut s = Esci::new(t);
    let mut out: Vec<String> = Vec::new();

    let ext = s.extended_identity().context("FS I")?;
    let inches = |px: u32| px as f64 / ext.basic_resolution.max(1) as f64;
    out.push("== FS I (extended identity)".into());
    out.push(format!("  product         {}", ext.product_name));
    out.push(format!("  firmware        {}", ext.rom_version));
    out.push(format!("  command level   {}", ext.command_level_str()));
    out.push(format!("  resolution      basic {} dpi, {}..={} dpi", ext.basic_resolution, ext.min_resolution, ext.max_resolution));
    out.push(format!("  bit depth       in {}, out {}", ext.input_bit_depth, ext.output_bit_depth));
    out.push(format!("  max width       {} px", ext.max_width_pixels));
    for (name, (w, h)) in [("flatbed", ext.fb_area), ("ADF", ext.adf_area), ("TPU area 1", ext.tpu_area), ("TPU area 2", ext.tpu2_area)] {
        if w > 0 && h > 0 {
            let (wi, hi) = (inches(w), inches(h));
            out.push(format!("  {name:<16}{w} x {h} px  ({wi:.2} x {hi:.2} in, {:.1} x {:.1} mm)", wi * 25.4, hi * 25.4));
        }
    }
    out.push(format!("  status bytes    {:#04x} {:#04x} {:#04x}", ext.main_status, ext.main_status2, ext.main_status3));

    let id = s.identity().context("ESC I")?;
    out.push("== ESC I (identity)".into());
    out.push(format!("  command level   {}", String::from_utf8_lossy(&id.command_level)));
    out.push(format!("  resolutions     {:?}", id.resolutions));
    out.push(format!("  max area        {} x {}", id.max_width, id.max_height));

    let st = s.status().context("FS F")?;
    out.push("== FS F (status)".into());
    out.push(format!(
        "  main {:#04x}  main2 {:#04x}  ADF {:#04x}/{:#04x}  TPU {:#04x}/{:#04x}  holder {:#04x}",
        st.main, st.main2, st.adf, st.adf2, st.tpu, st.tpu2, st.holder
    ));
    out.push(format!("  transparency unit {}", if st.tpu_installed() { "installed" } else { "not installed" }));
    out.push(format!("  warming up        {}", st.is_warming_up()));
    out.push(format!("  error             {}", st.error().map_or("none".to_string(), |e| e.to_string())));

    match s.extended_status() {
        Ok(es) => {
            out.push("== ESC f (extended status)".into());
            out.push(format!("  product         {}", es.product_name));
            out.push(format!("  main size       {} x {}  (status {:#04x}/{:#04x})", es.size.0, es.size.1, es.status, es.status2));
            out.push(format!("  TPU size        {} x {}  (status {:#04x})", es.tpu_size.0, es.tpu_size.1, es.tpu_status));
        }
        Err(e) => out.push(format!("== ESC f failed: {e}")),
    }
    match s.scanning_parameters() {
        Ok(p) => out.push(format!("== FS S (current scanning parameters)\n  {p:#?}")),
        Err(e) => out.push(format!("== FS S failed: {e}")),
    }
    match s.focus() {
        Ok(f) => out.push(format!("== ESC q (focus)\n  position {f:#04x}")),
        Err(e) => out.push(format!("== ESC q failed: {e}")),
    }
    out.push(String::new());
    Ok(out.join("\n"))
}

/// An ESC/I-2 reply's dictionary under a title.
pub fn section(title: &str, dict: &Dict) -> String {
    let mut out = format!("== {title}\n");
    write_tree(&mut out, dict, 2).expect("writing to a String");
    out
}

/// `plenka info`.
pub fn info(device: Option<&str>, r: &dyn Report) -> Result<String> {
    let scanner = select(device, r)?;
    let set = scanner.model.map_or(CommandSet::Esci2, |m| m.command_set);
    if set == CommandSet::Esci {
        return esci_info(transport(&scanner, r)?);
    }
    if set == CommandSet::OpticFilm {
        let (model, bus) = film_bus(&scanner)?;
        return plustek::info(model, bus);
    }
    if set == CommandSet::HostBase {
        return hostbase_info(&mut HostBase::new(transport(&scanner, r)?));
    }
    let mut s = Esci2::new(transport(&scanner, r)?);
    let out = [section("INFO", &s.info()?), section("CAPA", &s.capabilities()?), section("STAT", &s.status()?)].concat();
    s.close()?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress::tests::Recorder;
    use plenka_drivers::transport::mock::{MockTransport, Step};

    #[test]
    fn a_v600_trial_is_checked_before_the_scanner_is_opened() {
        let dir = crate::testutil::tmp_dir("v600-trial");
        let at = |name: &str| Some(dir.join(name));
        let all = V600Trial { preview: at("p.tiff"), frame: at("f.tiff"), area: None, ice: true };
        all.check().unwrap();
        let of: Vec<_> = all.requests().iter().map(|(_, ice, q)| (q.resolution, *ice, q.area.is_some())).collect();
        assert_eq!(of, [(400, false, false), (3200, true, true)]);
        assert!(V600Trial::default().requests().is_empty());
        let top = V600Trial { area: Some((39.0, 1.0, 24.0, 36.0)), ..all.clone() };
        assert!(top.check().unwrap_err().to_string().contains("close to the top"));
        let lost = V600Trial { frame: at("no/f.tiff"), ..all };
        assert!(lost.check().unwrap_err().to_string().contains("no such folder"));
    }

    fn model(pid: u16) -> Option<&'static plenka_drivers::Model> {
        plenka_drivers::MODELS.iter().find(|m| m.pid == pid)
    }

    #[test]
    fn the_scanner_named_else_the_first_known() {
        let (v850, v600) = ((0x04b8, 0x0151, model(0x0151)), (0x04b8, 0x013a, model(0x013a)));
        let unknown = (0x04b8, 0x0001, None);
        // An ESC/I scanner first, whatever the order; an unknown one never.
        assert_eq!(choose(&[unknown, v600, v850], None).unwrap(), Some(2));
        assert_eq!(choose(&[unknown, v600], None).unwrap(), Some(1));
        assert_eq!(choose(&[unknown], None).unwrap(), None);
        // Named, even unknown.
        assert_eq!(choose(&[v850, unknown], Some("04b8:0001")).unwrap(), Some(1));
        assert_eq!(choose(&[v850], Some("04B8:013A")).unwrap(), None);
        assert!(choose(&[v850], Some("04b8")).unwrap_err().to_string().contains("VID:PID"));
        assert!(choose(&[v850], Some("04b8:zz")).is_err());
    }

    #[test]
    fn a_v600_left_mid_transfer_is_silenced() {
        use Step::{Read, Unsolicited, Write};
        let rec = Recorder::default();
        let mut t = silenced(MockTransport::new(vec![Unsolicited(vec![7; 9]), Write(vec![1]), Read(vec![2])]), &rec).unwrap();
        t.write(&[1]).unwrap();
        assert_eq!(t.read_exact(1).unwrap(), [2]);
        assert!(rec.lines.take().join("").contains("9 bytes discarded"));
        silenced(MockTransport::new(vec![]), &rec).unwrap();
        assert!(rec.lines.take().is_empty());
    }

    #[test]
    fn a_scanner_that_does_not_answer_is_reset_once() {
        use plenka_drivers::esci::{FS, CAN, NAK};
        use Step::{Read, Silence, Unsolicited, Write};
        let status = || vec![Write(vec![FS, b'F']), Read(vec![0; 16])];
        let silent = || vec![Write(vec![FS, b'F']), Silence, Write(vec![CAN]), Write(vec![FS, b'F']), Silence];
        let run = |first: Vec<Step>, after: Option<Vec<Step>>| {
            let rec = Recorder::default();
            let reopened = std::cell::Cell::new(false);
            let got = resynced(MockTransport::new(first), |_| {
                reopened.set(true);
                Ok(MockTransport::new(after.expect("no reset expected")))
            }, &rec);
            (got.map(|t| t.finished()), reopened.get(), rec.lines.take().join("\n"))
        };
        let (ok, reset, said) = run(status(), None);
        assert!(ok.unwrap() && !reset && said.is_empty());
        let mut mid = vec![Unsolicited(vec![7; 9]), Write(vec![CAN]), Unsolicited(vec![6])];
        mid.extend(status());
        let (ok, reset, said) = run(mid, None);
        assert!(ok.unwrap() && !reset && said.contains("mid-transfer; cancelled it (10 bytes"), "{said}");
        let (ok, reset, said) = run(silent(), Some(status()));
        assert!(ok.unwrap() && reset && said.contains("resetting its USB port") && said.contains("answers again"), "{said}");
        let (ok, _, _) = run(silent(), Some(silent()));
        assert!(ok.unwrap_err().to_string().contains("switch it off and on"));
        // No FS commands: told, with the level, and no USB reset.
        let mut old = vec![
            Write(vec![FS, b'F']),
            Read(vec![NAK]),
            Silence,
            Write(vec![CAN]),
            Write(vec![FS, b'F']),
            Read(vec![NAK]),
            Silence,
            Write(vec![plenka_drivers::esci::ESC, b'I']),
        ];
        old.push(block(0, b"B5R2\x00A@j@\x92"));
        let (ok, reset, _) = run(old, None);
        let e = ok.unwrap_err().to_string();
        assert!(!reset && e.contains("refuses the FS commands") && e.contains("level B5"), "{e}");
    }

    /// An ESC/I info block and its data.
    fn block(status: u8, data: &[u8]) -> Step {
        let mut v = vec![0x02, status];
        v.extend((data.len() as u16).to_le_bytes());
        v.extend(data);
        Step::Read(v)
    }

    #[test]
    fn what_an_esci_scanner_says_about_itself() {
        use plenka_drivers::esci::{ESC, FS};
        use plenka_drivers::transport::mock::V850_FS_I;
        use Step::{Read, Write};
        let mut ext = vec![0u8; 42];
        ext[26..33].copy_from_slice(b"GT-X980");
        let first = || {
            vec![
                Write(vec![FS, b'I']),
                Read(V850_FS_I.to_vec()),
                Write(vec![ESC, b'I']),
                block(0, b"B8R2\x00A@j@\x92"),
                Write(vec![FS, b'F']),
                Read(vec![0; 16]),
            ]
        };
        let mut script = first();
        script.extend([Write(vec![ESC, b'f']), block(0, &ext), Write(vec![FS, b'S']), Read(vec![0; 64]), Write(vec![ESC, b'q']), block(0, &[0, 0x59])]);
        let info = esci_info(MockTransport::new(script)).unwrap();
        for part in ["product         GT-X980", "firmware        1.11", "== ESC I", "resolutions     [50]", "error             none", "TPU size", "== FS S", "position 0x59"] {
            assert!(info.contains(part), "{part} in\n{info}");
        }
        // The last three may fail: told, not stopped.
        let mut script = first();
        script.extend([Write(vec![ESC, b'f']), Read(vec![0x15]), Write(vec![FS, b'S']), Step::Silence, Write(vec![ESC, b'q']), block(0, &[3, 0])]);
        let info = esci_info(MockTransport::new(script)).unwrap();
        for part in ["== ESC f failed", "== FS S failed", "== ESC q failed: protocol error: focus error 0x03"] {
            assert!(info.contains(part), "{part} in\n{info}");
        }
    }

    /// The exchanges of a V600 telling its status, `a`.
    fn v600_status(a: u8) -> [Step; 2] {
        [Step::Write(vec![0x1B, 3]), Step::Read(vec![a, if a == 0x28 { 0 } else { 0x81 }])]
    }

    fn v600_command_on(script: Vec<Step>, fw: Option<Firmware>, trial: &V600Trial) -> (Result<String>, String) {
        let rec = Recorder::default();
        let mut s = HostBase::new(MockTransport::new(script));
        s.poll = Duration::ZERO;
        let out = v600_session(&mut s, fw, trial, &rec);
        (out, rec.lines.take().join("\n"))
    }

    #[test]
    fn the_v600_command_starts_the_scanner_and_tells_its_state() {
        use Step::{Read, Write};
        let mut script: Vec<Step> = v600_status(0x18).into();
        script.extend(v600_status(0x18));
        script.extend([Write(vec![0x1B, 0x13]), Read(b"EPSON   GT-X820         1.10".to_vec())]);
        script.extend(v600_status(0x18));
        for w in [vec![0x1E, 0xE1], vec![0x0B, 0, 0x64, 0x65, 0, 0], vec![0x1B, 0x40]] {
            script.extend([Write(w), Read(vec![6])]);
        }
        script.extend([Write(vec![0x1E, 0xA1]), Read(vec![3]), Write(vec![0x1E, 0x65]), Read(vec![0]), Write(vec![0x1E, 0x86]), Read(vec![10, 0, 20, 0])]);
        // The firmware is there: not sent again.
        let (out, said) = v600_command_on(script, Some(Firmware::unchecked(vec![0; 16])), &V600Trial::default());
        assert_eq!(out.unwrap(), "status: 18 81\nEPSON GT-X820, firmware 1.10\nlight unit 03, fault 00, carriages at 10 (lamp) and 20 (sensor)\n");
        assert!(said.is_empty(), "{said}");
    }

    #[test]
    fn the_v600_trial_needs_the_firmware() {
        let dir = crate::testutil::tmp_dir("v600-no-firmware");
        let trial = V600Trial { preview: Some(dir.join("p.tiff")), ..Default::default() };
        let script = [0; 4].iter().flat_map(|_| v600_status(0x28)).collect();
        let (out, _) = v600_command_on(script, None, &trial);
        assert!(out.unwrap_err().to_string().contains("give it with --firmware"));
        assert!(!dir.join("p.tiff").exists());
    }

    #[test]
    fn a_v600_trial_scans_on_the_simulator() {
        use plenka_drivers::hostbase::simulator::V600;
        let dir = crate::testutil::tmp_dir("v600-trial-run");
        let film = |x: i64, y: i64, c: usize| ((x * 31 + y * 7 + c as i64 * 5000) & 0xFFFF) as u16;
        let mut s = HostBase::new(V600::new(film));
        s.poll = Duration::ZERO;
        let trial = V600Trial { frame: Some(dir.join("f.tiff")), area: Some((40.0, 12.0, 1.0, 1.0)), ice: true, ..Default::default() };
        trial.check().unwrap();
        trial.run(&mut s, &Recorder::default()).unwrap();
        let scan = crate::tiff::read(&dir.join("f.tiff")).unwrap();
        assert_eq!((scan.width, scan.height, scan.resolution), (125, 125, 3200));
        assert!(dir.join("f-ir.tiff").exists());
        // A carriage that lost its way stops the trial, with what to do.
        let mut lost = V600::new(film);
        lost.lost = 40;
        let mut s = HostBase::new(lost);
        s.poll = Duration::ZERO;
        let e = format!("{:#}", trial.run(&mut s, &Recorder::default()).unwrap_err());
        assert!(e.contains("switch it off and on"), "{e}");
    }

    #[test]
    fn zadig_is_advised_only_without_winusb() {
        assert!(!windows_hint(Some("WinUSB")).contains("Zadig"));
        assert!(windows_hint(Some("usbscan")).contains("driver usbscan") && windows_hint(None).contains("Zadig"));
    }

    #[test]
    fn macos_names_the_programs_that_hold_the_scanner() {
        assert!(MACOS_HINT.contains("Epson Event Manager") && !MACOS_HINT.contains("udev"));
    }

    #[test]
    fn a_v600_with_and_without_its_firmware() {
        let info = |status: [u8; 2], more: Vec<Step>| {
            let mut script = vec![Step::Write(vec![0x1B, 3]), Step::Read(status.to_vec())];
            script.extend(more);
            hostbase_info(&mut HostBase::new(MockTransport::new(script))).unwrap()
        };
        // Without it, nothing more is asked.
        assert!(info([0x28, 0], vec![]).contains("no firmware"));
        let id = vec![Step::Write(vec![0x1B, 0x13]), Step::Read(b"EPSON   GT-X820         1.10".to_vec())];
        assert_eq!(info([0x18, 0x81], id), "status: 18 81\nEPSON GT-X820, firmware 1.10\n");
    }
}
