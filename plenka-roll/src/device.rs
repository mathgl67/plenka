// SPDX-License-Identifier: LGPL-2.1-or-later
// Copyright (C) 2026 mathgl67

//! Finding and opening scanners, and the `info` command. Nothing is
//! printed here: notes go to the [`Report`], what is asked for is returned.

use crate::progress::Report;
use crate::settings::AreaMm;
use crate::{canon, plustek, v600};
use anyhow::{bail, Context, Result};
use plenka_drivers::esci::job::{gamma, ColorFormat, FilmType, ScanRequest, Source};
use plenka_drivers::esci::Esci;
use plenka_drivers::esci2::parse::write_tree;
use plenka_drivers::esci2::{Dict, Esci2};
use plenka_drivers::transport::{Drain, Trace, Transport, UsbTransport};
use plenka_drivers::plustek::{Bus, OpticFilm, UsbBus};
use plenka_drivers::canon::{UsbWire, Wire};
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
            Place::of(s).line(d.product_string(), d.bus_id(), d.device_address()) + &driver_note(d)
        })
        .collect())
}

/// A scanner that can be scanned with: what `--device` calls it, and its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Connected {
    pub id: String,
    pub name: String,
    pub can: Can,
}

/// What a scanner can do with film: the choices offered for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Can {
    /// Film laid on a glass, not only in a holder.
    pub glass: bool,
    pub infrared: bool,
    /// The finest scan with infrared, where it is less than without.
    pub infrared_to: u32,
    /// Each line read several times.
    pub samples: bool,
    /// The resolutions it scans at, finest last; empty: any.
    pub resolutions: &'static [u32],
    /// The pictures of its holder are at known places: no preview needed.
    pub pictures: bool,
    /// It draws the holder in, and gives it back when asked.
    pub ejects: bool,
}

impl Can {
    /// What is offered before the scanner is known.
    pub const ALL: Can = Can { glass: true, infrared: true, infrared_to: u32::MAX, samples: true, resolutions: &[], pictures: false, ejects: false };

    fn of(m: &plenka_drivers::Model) -> Can {
        let esci = m.command_set == CommandSet::Esci;
        let resolutions = match m.command_set {
            CommandSet::Canon => &plenka_drivers::canon::holder::RESOLUTIONS,
            CommandSet::OpticFilm => plustek::of(m).map_or(&[][..], |f| f.resolutions()),
            _ => &[],
        };
        let canon = m.command_set == CommandSet::Canon;
        let ejects = canon || plustek::of(m).is_some_and(|f| f.draws());
        let infrared_to = plustek::of(m).map_or(u32::MAX, |f| f.finest_infrared());
        Can { glass: esci, infrared: m.has_ice, infrared_to, samples: esci, resolutions, pictures: canon, ejects }
    }
}

/// The scanners plugged in that plenka knows, the one taken by default first.
pub fn connected() -> Result<Vec<Connected>> {
    Ok(known(&plenka_drivers::find_scanners()?.iter().map(Place::of).collect::<Vec<_>>()))
}

fn known(found: &[Place]) -> Vec<Connected> {
    by_default(found).into_iter().filter_map(|i| {
        let model = found[i].model?;
        Some(Connected { id: found[i].id(), name: model.name.to_string(), can: Can::of(model) })
    }).collect()
}

/// What tells a scanner from the others.
#[derive(Clone)]
struct Place {
    vid: u16,
    pid: u16,
    /// The ports from the computer to it: the same after a reset or a
    /// restart, unlike its address. Empty where the system does not tell.
    ports: Vec<u8>,
    model: Option<&'static plenka_drivers::Model>,
}

impl Place {
    fn of(s: &plenka_drivers::FoundScanner) -> Place {
        Place { vid: s.info.vendor_id(), pid: s.info.product_id(), ports: s.info.port_chain().to_vec(), model: s.model }
    }

    /// As `--device` takes it: `04b8:0151@1.4`.
    fn id(&self) -> String {
        let at = if self.ports.is_empty() { "" } else { "@" };
        format!("{:04x}:{:04x}{at}{}", self.vid, self.pid, self.ports.iter().map(u8::to_string).collect::<Vec<_>>().join("."))
    }

    /// Its line in `plenka list`; `product`: what it calls itself.
    fn line(&self, product: Option<&str>, bus: &str, address: u8) -> String {
        let name = match self.model {
            Some(m) => m.name.to_string(),
            None => format!("unknown ({})", product.unwrap_or("?")),
        };
        format!("{}  bus {bus} addr {address}  {name}", self.id())
    }

    fn told(&self) -> String {
        format!("{} ({})", self.model.map_or("unknown", |m| m.name), self.id())
    }
}

/// `scanner` as `--device` takes it.
pub fn id(scanner: &plenka_drivers::FoundScanner) -> String {
    Place::of(scanner).id()
}

/// The scanner `device` (VID:PID in hex, @ its port) names, else the first
/// known one; the others are told.
pub fn select(device: Option<&str>, r: &dyn Report) -> Result<plenka_drivers::FoundScanner> {
    let found = plenka_drivers::find_scanners()?;
    let i = pick(&found.iter().map(Place::of).collect::<Vec<_>>(), device, r)?;
    found.into_iter().nth(i).context("the scanner chosen")
}

/// Which of `found` [`select`] takes, told to `r`.
fn pick(found: &[Place], device: Option<&str>, r: &dyn Report) -> Result<usize> {
    let i = choose(found, device)?.with_context(|| match device {
        Some(d) => format!("the scanner {d} is not connected (try `plenka list`)"),
        None => "no matching scanner found (try `plenka list`)".to_string(),
    })?;
    if found[i].model.is_some() {
        r.line(format!("Using {}", found[i].told()));
    }
    if let Some(note) = others(found, i).filter(|_| device.is_none()) {
        r.line(note);
    }
    Ok(i)
}

/// [`pick`] among those that draw their film holder in.
fn pick_film(found: &[Place], device: Option<&str>, r: &dyn Report) -> Result<usize> {
    let film: Vec<usize> = (0..found.len()).filter(|&i| found[i].model.is_some_and(is_film)).collect();
    if device.is_none() {
        if film.is_empty() {
            bail!("no scanner that draws its film holder in was found");
        }
        let places: Vec<Place> = film.iter().map(|&i| found[i].clone()).collect();
        return Ok(film[pick(&places, None, r)?]);
    }
    let i = pick(found, device, r)?;
    if !film.contains(&i) {
        bail!("this scanner does not draw its film holder in");
    }
    Ok(i)
}

/// The known ones of `found`, the one taken by default first: as the system
/// lists them, a host based one (V600) after the others.
fn by_default(found: &[Place]) -> Vec<usize> {
    let mut known: Vec<usize> = (0..found.len()).filter(|&i| found[i].model.is_some()).collect();
    known.sort_by_key(|&i| found[i].model.is_some_and(|m| m.command_set == CommandSet::HostBase));
    known
}

/// Which of the devices `found` `device` names (an error if several are);
/// with none, the first by default.
fn choose(found: &[Place], device: Option<&str>) -> Result<Option<usize>> {
    let Some(spec) = device else { return Ok(by_default(found).first().copied()) };
    let (ids, port) = spec.split_once('@').map_or((spec, None), |(ids, port)| (ids, Some(port)));
    let wrong = || format!("--device must be VID:PID or VID:PID@PORT, as `plenka list` shows them, not {spec}");
    let (vid, pid) = ids.split_once(':').with_context(wrong)?;
    let (vid, pid) = (u16::from_str_radix(vid, 16).with_context(wrong)?, u16::from_str_radix(pid, 16).with_context(wrong)?);
    let ports = port.map(|p| p.split('.').map(str::parse).collect::<Result<Vec<u8>, _>>()).transpose().with_context(wrong)?;
    let named: Vec<usize> = (0..found.len()).filter(|&i| (found[i].vid, found[i].pid) == (vid, pid) && ports.as_ref().is_none_or(|p| *p == found[i].ports)).collect();
    if named.len() > 1 {
        let all: Vec<String> = named.iter().map(|&i| found[i].told()).collect();
        // Two at the same port of two controllers: nothing to type tells them.
        let how = if all.iter().any(|t| *t != all[0]) { "add its port to --device" } else { "unplug one, or plug it in elsewhere" };
        bail!("{spec} names {} scanners: {}; {how}", named.len(), all.join(", "));
    }
    Ok(named.first().copied())
}

/// The other known scanners when `chosen` was taken without being named.
fn others(found: &[Place], chosen: usize) -> Option<String> {
    let all: Vec<String> = by_default(found).into_iter().filter(|&i| i != chosen).map(|i| found[i].told()).collect();
    (!all.is_empty()).then(|| format!("note: also connected: {}; --device chooses the scanner", all.join(", ")))
}

/// The USB transport of `scanner`, as it is: not brought back to a known
/// state (`plenka dev probe`).
pub fn open_usb(scanner: &plenka_drivers::FoundScanner) -> Result<UsbTransport> {
    open_scanner(scanner)
}

/// On Windows, the driver the scanner is on: plenka needs WinUSB.
#[cfg(windows)]
fn driver_note(d: &plenka_drivers::nusb::DeviceInfo) -> String {
    match d.driver() {
        Some(drv) if drv.eq_ignore_ascii_case("winusb") => "  (driver WinUSB)".to_string(),
        Some(drv) => format!("  (driver {drv}: plenka needs WinUSB, install it with Zadig, see \"Installing\" in the guide)"),
        None => "  (no driver: install WinUSB with Zadig, see \"Installing\" in the guide)".to_string(),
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
        d => format!("cannot open the scanner (driver {}; plenka needs WinUSB: install it with Zadig, see \"Installing\" in the guide)", d.unwrap_or("none")),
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

/// The USB of an FS4000US, recorded and printed as [`transport`] does.
fn canon_wire(s: &plenka_drivers::FoundScanner) -> Result<Box<dyn Wire>> {
    let name = s.model.map_or("unknown", |m| m.name);
    let wire = crate::support::EXCHANGES.record(name, UsbWire::open(&s.info).with_context(|| open_hint(s))?);
    Ok(if std::env::var_os("PLENKA_TRACE").is_some() { Box::new(Trace(wire)) } else { Box::new(wire) })
}

/// `plenka eject`: give the film holder back.
pub fn eject(device: Option<&str>, r: &dyn Report) -> Result<&'static str> {
    let found = plenka_drivers::find_scanners()?;
    let i = pick_film(&found.iter().map(Place::of).collect::<Vec<_>>(), device, r)?;
    let scanner = found.into_iter().nth(i).context("the scanner chosen")?;
    eject_on(port(&scanner, r)?)
}

fn eject_on(port: Port) -> Result<&'static str> {
    match port {
        Port::Canon(wire) => canon::eject(wire),
        Port::Film(model, bus) => plustek::eject(model, bus),
        Port::Bytes(_) => bail!("this scanner does not draw its film holder in"),
    }
}

/// The USB of a scanner opened, as its driver takes it.
enum Port {
    Bytes(Box<dyn Transport>),
    Film(OpticFilm, Box<dyn Bus>),
    Canon(Box<dyn Wire>),
}

fn port(scanner: &plenka_drivers::FoundScanner, r: &dyn Report) -> Result<Port> {
    Ok(match scanner.model.map(|m| m.command_set) {
        Some(CommandSet::OpticFilm) => {
            let (model, bus) = film_bus(scanner)?;
            Port::Film(model, bus)
        }
        Some(CommandSet::Canon) => Port::Canon(canon_wire(scanner)?),
        _ => Port::Bytes(transport(scanner, r)?),
    })
}

fn is_film(m: &plenka_drivers::Model) -> bool {
    matches!(m.command_set, CommandSet::OpticFilm | CommandSet::Canon)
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
            // At the same place: there may be another one of this model.
            let place = |s: &plenka_drivers::FoundScanner| (id(s), s.info.bus_id().to_string());
            let again = plenka_drivers::find_scanners()?
                .into_iter()
                .find(|s| place(s) == place(scanner))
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
    let model = scanner.model.filter(|m| m.command_set != CommandSet::Esci2).context("plenka cannot scan with this scanner yet")?;
    session_on(model, port(scanner, r)?, r)
}

fn session_on(model: &plenka_drivers::Model, port: Port, r: &dyn Report) -> Result<Box<dyn Scanner>> {
    Ok(match port {
        Port::Bytes(t) if model.command_set == CommandSet::HostBase => Box::new(v600::open(t, &v600::firmware_path()?, r)?),
        Port::Bytes(t) => {
            let mut s = Esci::new(t);
            s.ignore_cancel = model.false_cancel;
            Box::new(s)
        }
        Port::Film(model, bus) => Box::new(plustek::open(model, bus, r)?),
        Port::Canon(wire) => Box::new(canon::open(wire)?),
    })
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
    info_of(&select(device, r)?, r)
}

/// What every known scanner plugged in says, for the report for support.
pub(crate) fn info_all(r: &dyn Report) -> Result<String> {
    let known: Vec<_> = plenka_drivers::find_scanners()?.into_iter().filter(|s| s.model.is_some()).collect();
    if known.len() < 2 {
        return info(None, r);
    }
    Ok(each(&known, |s| Place::of(s).told(), |s| info_of(s, r)))
}

/// What `ask` gets of each scanner, under its name; one that fails does not
/// hide the others.
fn each<S>(all: &[S], name: impl Fn(&S) -> String, ask: impl Fn(&S) -> Result<String>) -> String {
    all.iter().map(|s| format!("-- {}\n{}\n", name(s), ask(s).unwrap_or_else(|e| format!("error: {e:#}")).trim_end())).collect()
}

fn info_of(scanner: &plenka_drivers::FoundScanner, r: &dyn Report) -> Result<String> {
    info_on(scanner.model.map(|m| m.command_set), port(scanner, r)?)
}

/// `set`: none for a scanner not known, asked as the recent ones.
fn info_on(set: Option<CommandSet>, port: Port) -> Result<String> {
    let t = match port {
        Port::Film(model, bus) => return plustek::info(model, bus),
        Port::Canon(wire) => return canon::info(wire),
        Port::Bytes(t) if set == Some(CommandSet::Esci) => return esci_info(t),
        Port::Bytes(t) if set == Some(CommandSet::HostBase) => return hostbase_info(&mut HostBase::new(t)),
        Port::Bytes(t) => t,
    };
    let mut s = Esci2::new(t);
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

    /// Whatever is plugged in: listed without being opened, and a scanner that
    /// is not there is said to be missing by every command.
    #[test]
    fn a_scanner_that_is_not_there() {
        // A system without USB has no list: nothing to check.
        let Ok(lines) = scanner_lines() else { return };
        assert!(!lines.is_empty());
        assert!(connected().unwrap().len() <= lines.len());
        let (r, none) = (Recorder::default(), Some("ffff:ffff"));
        let errors = [select(none, &r).err(), eject(none, &r).err(), info(none, &r).err(), v600_command(none, None, &V600Trial::default(), &r).err()];
        for e in errors {
            assert!(e.unwrap().to_string().contains("ffff:ffff is not connected"));
        }
    }

    /// A device at `ports`.
    fn at(pid: u16, ports: &[u8]) -> Place {
        Place { vid: 0x04b8, pid, ports: ports.to_vec(), model: plenka_drivers::MODELS.iter().find(|m| m.pid == pid) }
    }

    #[test]
    fn only_a_scanner_that_draws_the_holder_in_gives_it_back() {
        let ejects: Vec<_> = plenka_drivers::MODELS.iter().filter(|m| Can::of(m).ejects).map(|m| m.name).collect();
        assert_eq!(ejects, ["Plustek OpticFilm 135", "Plustek OpticFilm 135i", "Canon CanoScan FS4000US"]);
    }

    /// What the interface offers is what the scanner takes.
    #[test]
    fn infrared_is_offered_up_to_the_finest_scan_that_has_it() {
        for m in plenka_drivers::MODELS {
            let (Some(of), can) = (plustek::of(m), Can::of(m)) else { continue };
            assert_eq!(can.infrared, can.infrared_to > 0, "{}", m.name);
            for &r in can.resolutions {
                assert!(of.native(r, false).is_ok(), "{}: {r}", m.name);
                assert_eq!(of.native(r, true).is_ok(), r <= can.infrared_to, "{}: {r}", m.name);
            }
        }
    }

    #[test]
    fn the_scanner_named_else_the_first_known() {
        let (v850, v600, unknown) = (at(0x0151, &[1, 4]), at(0x013a, &[2]), at(0x0001, &[3]));
        let all = |p: &[&Place]| p.iter().map(|&p| p.clone()).collect::<Vec<_>>();
        // An ESC/I scanner first, whatever the order; an unknown one never.
        assert_eq!(choose(&all(&[&unknown, &v600, &v850]), None).unwrap(), Some(2));
        assert_eq!(choose(&all(&[&unknown, &v600]), None).unwrap(), Some(1));
        assert_eq!(choose(&all(&[&unknown]), None).unwrap(), None);
        // Named, even unknown.
        assert_eq!(choose(&all(&[&v850, &unknown]), Some("04b8:0001")).unwrap(), Some(1));
        let one = all(&[&v850]);
        assert_eq!(choose(&one, Some("04B8:013A")).unwrap(), None);
        for wrong in ["04b8", "04b8:zz", "04b8:0151@", "04b8:0151@1.x", "04b8:0151@1.999"] {
            let e = choose(&one, Some(wrong)).unwrap_err().to_string();
            assert!(e.contains("VID:PID@PORT") && e.ends_with(wrong), "{e}");
        }
    }

    /// Two of the same model: told apart by their ports, never one for the
    /// other.
    #[test]
    fn two_scanners_of_a_model() {
        let two = [at(0x0151, &[1, 4]), at(0x0151, &[2])];
        assert_eq!(two.each_ref().map(Place::id), ["04b8:0151@1.4", "04b8:0151@2"]);
        assert_eq!(choose(&two, Some("04b8:0151@1.4")).unwrap(), Some(0));
        assert_eq!(choose(&two, Some(&two[1].id())).unwrap(), Some(1));
        assert_eq!(choose(&two, Some("04b8:0151@1")).unwrap(), None);
        let e = choose(&two, Some("04b8:0151")).unwrap_err().to_string();
        assert!(e.contains("names 2 scanners") && e.contains("04b8:0151@2") && e.contains("add its port"), "{e}");
        let same = [at(0x0151, &[2]), at(0x0151, &[2])];
        assert!(choose(&same, Some("04b8:0151@2")).unwrap_err().to_string().contains("unplug one"));
        // Without ports, as before.
        let bare = at(0x0151, &[]);
        assert_eq!((bare.id().as_str(), choose(std::slice::from_ref(&bare), Some("04b8:0151")).unwrap()), ("04b8:0151", Some(0)));
        // The first by default, the other told.
        assert_eq!(choose(&two, None).unwrap(), Some(0));
        assert!(others(&two, 0).unwrap().contains("04b8:0151@2"));
        assert_eq!(others(&[at(0x0151, &[2]), at(0x0001, &[3])], 0), None);
    }

    /// What is taken is told, and what is not there named.
    #[test]
    fn the_scanner_taken_is_told() {
        let rec = crate::progress::tests::Recorder::default();
        let found = [at(0x013a, &[3]), at(0x0151, &[1, 4]), at(0x0001, &[5])];
        assert_eq!(known(&found).iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["04b8:0151@1.4", "04b8:013a@3"]);
        assert_eq!(known(&found).iter().map(|c| (c.can.glass, c.can.infrared, c.can.samples)).collect::<Vec<_>>(), [(true, true, true), (false, true, false)]);
        assert_eq!(pick(&found, None, &rec).unwrap(), 1);
        let said = rec.lines.take();
        assert!(said.len() == 2 && said[0].starts_with("Using ") && said[0].contains("04b8:0151@1.4") && said[1].contains("04b8:013a@3"), "{said:?}");
        // Named: the others are no news.
        assert_eq!(pick(&found, Some("04b8:013a"), &rec).unwrap(), 0);
        assert_eq!(rec.lines.take().len(), 1);
        assert_eq!(pick(&found, Some("04b8:0001"), &rec).unwrap(), 2);
        assert!(rec.lines.take().is_empty());
        let e = |found: &[Place], d| pick(found, d, &rec).unwrap_err().to_string();
        assert!(e(&found, Some("04b8:0151@9")).contains("04b8:0151@9 is not connected"));
        assert!(e(&found[2..], None).contains("no matching scanner"));
    }

    /// The holder given back is never asked of another kind of scanner.
    #[test]
    fn the_scanner_that_gives_its_holder_back() {
        let rec = crate::progress::tests::Recorder::default();
        let m = plenka_drivers::MODELS.iter().find(|m| is_film(m)).unwrap();
        let film = |port| Place { vid: m.vid, pid: m.pid, ports: vec![port], model: Some(m) };
        let found = [at(0x0151, &[1]), film(2), film(3)];
        assert_eq!(pick_film(&found, None, &rec).unwrap(), 1);
        assert_eq!(pick_film(&found, Some(&found[2].id()), &rec).unwrap(), 2);
        assert!(pick_film(&found, Some("04b8:0151"), &rec).unwrap_err().to_string().contains("does not draw"));
        assert!(pick_film(&found[..1], None, &rec).unwrap_err().to_string().contains("no scanner that draws"));
    }

    #[test]
    fn one_scanner_silent_does_not_hide_the_other() {
        let t = each(&[1, 2], |n| format!("scanner {n}"), |&n| if n == 1 { bail!("no answer") } else { Ok("ready\n".into()) });
        assert_eq!(t, "-- scanner 1\nerror: no answer\n-- scanner 2\nready\n");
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

    #[test]
    fn a_scanner_s_line() {
        assert_eq!(at(0x0151, &[1, 4]).line(Some("EPSON Scanner"), "001", 7), format!("04b8:0151@1.4  bus 001 addr 7  {}", at(0x0151, &[]).model.unwrap().name));
        assert_eq!(at(0x0001, &[]).line(Some("Printer"), "002", 3), "04b8:0001  bus 002 addr 3  unknown (Printer)");
        assert!(at(0x0001, &[]).line(None, "002", 3).ends_with("unknown (?)"));
    }

    fn of_135(place: plenka_drivers::plustek::simulator::Place) -> Port {
        use plenka_drivers::plustek::simulator::{Sim, World};
        Port::Film(OpticFilm::Of135, Box::new(Sim(World::new(OpticFilm::Of135, place))))
    }

    fn fs4000() -> Port {
        use plenka_drivers::canon::simulator::{Sim, World};
        Port::Canon(Box::new(Sim(World::new(|_, _, _| 0.5))))
    }

    /// Each scanner is asked, opened and ejected by its own driver.
    #[test]
    fn each_scanner_by_its_driver() {
        use plenka_drivers::plustek::simulator::Place;
        let rec = Recorder::default();
        let model = |set| plenka_drivers::MODELS.iter().find(|m| m.command_set == set).unwrap();
        let bytes = |script| Port::Bytes(Box::new(MockTransport::new(script)));
        assert!(info_on(Some(CommandSet::OpticFilm), of_135(Place::Home)).unwrap().starts_with("state: "));
        assert!(info_on(Some(CommandSet::Canon), fs4000()).unwrap().contains("film holder: "));
        let v600 = vec![Step::Write(vec![0x1B, 3]), Step::Read(vec![0x28, 0])];
        assert!(info_on(Some(CommandSet::HostBase), bytes(v600)).unwrap().contains("no firmware"));
        assert!(info_on(Some(CommandSet::Esci), bytes(vec![Step::Write(vec![0x1C, b'I']), Step::Silence])).unwrap_err().to_string().contains("FS I"));

        assert!(session_on(model(CommandSet::Canon), fs4000(), &rec).unwrap().pictures().is_some());
        // One that draws nothing in: a 135 would wait for its holder.
        let of_8200i = Port::Film(OpticFilm::Of8200i, Box::new(plenka_drivers::plustek::simulator::Sim(plenka_drivers::plustek::simulator::World::new(OpticFilm::Of8200i, Place::Slot))));
        let film = session_on(model(CommandSet::OpticFilm), of_8200i, &rec).unwrap();
        assert!(film.pictures().is_none());
        // Nothing is sent to open an ESC/I one.
        session_on(model(CommandSet::Esci), bytes(vec![]), &rec).unwrap();
        let mut v600: Vec<Step> = v600_status(0x18).into();
        for (w, r) in [(vec![0x1E, 0xE1], vec![6]), (vec![0x0B, 0, 0x64, 0x65, 0, 0], vec![6]), (vec![0x1B, 0x40], vec![6]), (vec![0x1E, 0xA1], vec![3]), (vec![0x1E, 0x65], vec![0]), (vec![0x1E, 0x86], vec![0; 4])] {
            v600.extend([Step::Write(w), Step::Read(r)]);
        }
        session_on(model(CommandSet::HostBase), bytes(v600), &rec).unwrap();

        assert!(plustek::EJECTED.contains(&eject_on(of_135(Place::Home)).unwrap()));
        assert!(plustek::EJECTED.contains(&eject_on(fs4000()).unwrap()));
        assert!(eject_on(bytes(vec![])).unwrap_err().to_string().contains("does not draw"));
    }

    /// One not known is asked as the recent ones are.
    #[test]
    fn what_an_unknown_scanner_says() {
        use Step::{Read, Write};
        let header = |code: &[u8], n: usize| {
            let mut h = [code, format!("x{n:07X}#---").as_bytes()].concat();
            h.resize(64, 0);
            Read(h)
        };
        let mut script = Vec::new();
        for (code, payload) in [(b"INFO", &b"#PRDh004V850"[..]), (b"CAPA", b""), (b"STAT", b"")] {
            script.extend([Write(vec![0x1C, b'Y']), Read(vec![6]), Write([&code[..], b"x0000000"].concat()), header(code, payload.len())]);
            if !payload.is_empty() {
                script.push(Read(payload.to_vec()));
            }
            script.extend([Write(b"FIN x0000000".to_vec()), header(b"FIN ", 0)]);
        }
        let out = info_on(None, Port::Bytes(Box::new(MockTransport::new(script)))).unwrap();
        assert!(["== INFO", "V850", "== CAPA", "== STAT"].iter().all(|t| out.contains(t)), "{out}");
    }

    /// Without its firmware, it is sent before anything else is asked.
    #[test]
    fn the_v600_command_sends_the_firmware() {
        use Step::{Read, Write};
        let fw = Firmware::unchecked(vec![7; hostbase::firmware::SIZE]);
        let mut script: Vec<Step> = [v600_status(0x28), v600_status(0x28)].concat();
        for w in [vec![0x1B, 6], hostbase::firmware::HEADER.to_vec(), fw.bytes()[..65520].to_vec(), fw.bytes()[65520..].to_vec(), vec![fw.checksum()], vec![0x1B, 0x16], vec![0x80]] {
            let answered = w.len() <= 2 && w != hostbase::firmware::HEADER;
            script.push(Write(w));
            if answered {
                script.push(Read(vec![6]));
            }
        }
        script.extend(v600_status(0x18));
        // Its identity then refused: the command ends there.
        script.extend([v600_status(0x18), [Write(vec![0x1B, 0x13]), Step::Silence]].concat());
        let (out, said) = v600_command_on(script, Some(fw), &V600Trial::default());
        assert!(out.is_err() && said.contains("Uploading the firmware"), "{said}");
    }
}
