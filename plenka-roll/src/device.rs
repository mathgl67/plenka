// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Finding and opening scanners, and the `info` command. Nothing is
//! printed here: notes go to the [`Report`], what is asked for is returned.

use crate::progress::Report;
use crate::settings::AreaMm;
use crate::v600;
use anyhow::{bail, Context, Result};
use plenka_epson::esci::job::{gamma, ColorFormat, FilmType, ScanRequest, Source};
use plenka_epson::esci::Esci;
use plenka_epson::esci2::parse::write_tree;
use plenka_epson::esci2::{Dict, Esci2};
use plenka_epson::transport::{Trace, Transport, UsbTransport};
use plenka_epson::hostbase::{self, HostBase};
use plenka_epson::{CommandSet, Scanner};
use std::path::PathBuf;
use std::time::Duration;

/// The Epson devices plugged in, one line each (`plenka list`).
pub fn scanner_lines() -> Result<Vec<String>> {
    let found = plenka_epson::find_scanners()?;
    if found.is_empty() {
        return Ok(vec!["No Epson device found.".to_string()]);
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
pub fn select(device: Option<&str>, r: &dyn Report) -> Result<plenka_epson::FoundScanner> {
    let found = plenka_epson::find_scanners()?;
    let chosen = match device {
        Some(spec) => {
            let (vid, pid) = spec.split_once(':').context("--device must be VID:PID")?;
            let (vid, pid) = (u16::from_str_radix(vid, 16)?, u16::from_str_radix(pid, 16)?);
            found.into_iter().find(|s| s.info.vendor_id() == vid && s.info.product_id() == pid)
        }
        // One plenka can scan with first, if there are several.
        None => found.into_iter().filter(|s| s.model.is_some()).min_by_key(|s| s.model.is_some_and(|m| m.command_set == CommandSet::HostBase)),
    };
    let Some(scanner) = chosen else { bail!("no matching scanner found (try `plenka list`)") };
    if let Some(m) = scanner.model {
        r.line(format!("Using {} ({:04x}:{:04x})", m.name, m.vid, m.pid));
    }
    Ok(scanner)
}

/// The USB transport of the scanner `device` names, as it is: not
/// brought back to a known state (`plenka dev probe`).
pub fn open_usb(device: Option<&str>, r: &dyn Report) -> Result<UsbTransport> {
    open_scanner(&select(device, r)?)
}

/// On Windows, the driver the scanner is on: plenka needs WinUSB.
#[cfg(windows)]
fn driver_note(d: &plenka_epson::nusb::DeviceInfo) -> String {
    match d.driver() {
        Some(drv) if drv.eq_ignore_ascii_case("winusb") => "  (driver WinUSB)".to_string(),
        Some(drv) => format!("  (driver {drv}: plenka needs WinUSB, install it with Zadig, see the README)"),
        None => "  (no driver: install WinUSB with Zadig, see the README)".to_string(),
    }
}

#[cfg(not(windows))]
fn driver_note(_: &plenka_epson::nusb::DeviceInfo) -> String {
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

fn open_scanner(s: &plenka_epson::FoundScanner) -> Result<UsbTransport> {
    #[cfg(windows)]
    let hint = windows_hint(s.info.driver());
    #[cfg(not(windows))]
    let hint = "cannot open the scanner (permissions? see udev/60-plenka.rules)".to_string();
    UsbTransport::open(&s.info).context(hint)
}

/// Open the USB transport. Set PLENKA_TRACE=1 to print every exchange.
///
/// ESC/I scanners are first brought back to a known state (see
/// [`plenka_epson::esci::resync`]): an interrupted scan or another program can
/// leave them mid-transfer. If that fails, the USB port is reset and the
/// scanner opened again.
pub fn transport(scanner: &plenka_epson::FoundScanner, r: &dyn Report) -> Result<Box<dyn Transport>> {
    let mut usb = open_scanner(scanner)?;
    if scanner.model.map(|m| m.command_set) == Some(CommandSet::Esci) {
        match plenka_epson::esci::resync(&mut usb) {
            Ok(plenka_epson::esci::Resync::Clean) => {}
            Ok(plenka_epson::esci::Resync::Recovered { drained }) => {
                r.line(format!("note: the scanner was left mid-transfer; cancelled it ({drained} bytes discarded)"));
            }
            Err(e) => {
                r.line(format!("note: the scanner does not answer ({e}); resetting its USB port..."));
                usb.reset().context("USB reset")?;
                std::thread::sleep(Duration::from_secs(3));
                let (vid, pid) = (scanner.info.vendor_id(), scanner.info.product_id());
                let again = plenka_epson::find_scanners()?
                    .into_iter()
                    .find(|s| s.info.vendor_id() == vid && s.info.product_id() == pid)
                    .context("the scanner did not come back after the USB reset")?;
                usb = open_scanner(&again)?;
                plenka_epson::esci::resync(&mut usb).context("the scanner still does not answer after a USB reset; switch it off and on")?;
                r.line("note: the scanner answers again after the USB reset".to_string());
            }
        }
    }
    Ok(if std::env::var_os("PLENKA_TRACE").is_some() { Box::new(Trace(usb)) } else { Box::new(usb) })
}

/// Open a scanner to scan with it.
pub fn session(scanner: &plenka_epson::FoundScanner, r: &dyn Report) -> Result<Box<dyn Scanner>> {
    match scanner.model.map(|m| m.command_set) {
        Some(CommandSet::Esci) => Ok(Box::new(Esci::new(transport(scanner, r)?))),
        Some(CommandSet::HostBase) => Ok(Box::new(v600::open(transport(scanner, r)?, &v600::firmware_path()?, r)?)),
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
            let done = if ice { crate::scanning::scan_ice(s, &req, 16, path, r) } else { crate::scanning::scan(s, &req, path, r) };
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
    let mut s = HostBase::new(transport(&scanner, r)?);
    let needed = s.status()?.needs_firmware();
    if let Some(fw) = fw.filter(|_| needed) {
        r.line("Uploading the firmware; the scanner then starts and may move its carriage...".to_string());
        s.upload_firmware(&fw)?;
    }
    let mut info = hostbase_info(&mut s)?;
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
    trial.run(&mut s, r)?;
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
    use plenka_epson::transport::mock::{MockTransport, Step};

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

    #[test]
    fn zadig_is_advised_only_without_winusb() {
        assert!(!windows_hint(Some("WinUSB")).contains("Zadig"));
        assert!(windows_hint(Some("usbscan")).contains("driver usbscan") && windows_hint(None).contains("Zadig"));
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
