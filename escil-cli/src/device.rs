//! Finding and opening scanners, and the `info` command.

use anyhow::{bail, Context, Result};
use escil::esci::Esci;
use escil::esci2::parse::write_tree;
use escil::esci2::{Dict, Esci2};
use escil::transport::{Trace, Transport, UsbTransport};
use escil::CommandSet;
use std::time::Duration;
pub(crate) fn list() -> Result<()> {
    let found = escil::find_scanners()?;
    if found.is_empty() {
        println!("No Epson device found.");
    }
    for s in found {
        let d = &s.info;
        let name = match s.model {
            Some(m) => m.name.to_string(),
            None => format!("unknown ({})", d.product_string().unwrap_or("?")),
        };
        println!(
            "{:04x}:{:04x}  bus {} addr {}  {}",
            d.vendor_id(), d.product_id(), d.bus_id(), d.device_address(), name
        );
    }
    Ok(())
}

pub(crate) fn select(device: Option<&str>) -> Result<escil::FoundScanner> {
    let found = escil::find_scanners()?;
    let chosen = match device {
        Some(spec) => {
            let (vid, pid) = spec.split_once(':').context("--device must be VID:PID")?;
            let (vid, pid) = (u16::from_str_radix(vid, 16)?, u16::from_str_radix(pid, 16)?);
            found.into_iter().find(|s| s.info.vendor_id() == vid && s.info.product_id() == pid)
        }
        None => found.into_iter().find(|s| s.model.is_some()),
    };
    let Some(scanner) = chosen else { bail!("no matching scanner found (try `escil list`)") };
    if let Some(m) = scanner.model {
        eprintln!("Using {} ({:04x}:{:04x})", m.name, m.vid, m.pid);
    }
    Ok(scanner)
}

pub(crate) fn open_usb(device: Option<&str>) -> Result<UsbTransport> {
    let scanner = select(device)?;
    UsbTransport::open(&scanner.info).context("cannot open the scanner (permissions? see udev/60-escil.rules)")
}

/// Open the USB transport. Set ESCIL_TRACE=1 to print every exchange.
///
/// ESC/I scanners are first brought back to a known state (see
/// [`escil::esci::resync`]): an interrupted scan or another program can
/// leave them mid-transfer. If that fails, the USB port is reset and the
/// scanner opened again.
pub(crate) fn transport(scanner: &escil::FoundScanner) -> Result<Box<dyn Transport>> {
    let open = |s: &escil::FoundScanner| {
        UsbTransport::open(&s.info).context("cannot open the scanner (permissions? see udev/60-escil.rules)")
    };
    let mut usb = open(scanner)?;
    if scanner.model.map(|m| m.command_set) == Some(CommandSet::Esci) {
        match escil::esci::resync(&mut usb) {
            Ok(escil::esci::Resync::Clean) => {}
            Ok(escil::esci::Resync::Recovered { drained }) => {
                eprintln!("note: the scanner was left mid-transfer; cancelled it ({drained} bytes discarded)");
            }
            Err(e) => {
                eprintln!("note: the scanner does not answer ({e}); resetting its USB port...");
                usb.reset().context("USB reset")?;
                std::thread::sleep(Duration::from_secs(3));
                let (vid, pid) = (scanner.info.vendor_id(), scanner.info.product_id());
                let again = escil::find_scanners()?
                    .into_iter()
                    .find(|s| s.info.vendor_id() == vid && s.info.product_id() == pid)
                    .context("the scanner did not come back after the USB reset")?;
                usb = open(&again)?;
                escil::esci::resync(&mut usb).context("the scanner still does not answer after a USB reset; switch it off and on")?;
                eprintln!("note: the scanner answers again after the USB reset");
            }
        }
    }
    Ok(if std::env::var_os("ESCIL_TRACE").is_some() { Box::new(Trace(usb)) } else { Box::new(usb) })
}

/// Open an ESC/I-2 session.
pub(crate) fn open(device: Option<&str>) -> Result<Esci2<Box<dyn Transport>>> {
    Ok(Esci2::new(transport(&select(device)?)?))
}

pub(crate) fn esci_info(t: Box<dyn Transport>) -> Result<()> {
    let mut s = Esci::new(t);

    let ext = s.extended_identity().context("FS I")?;
    let inches = |px: u32| px as f64 / ext.basic_resolution.max(1) as f64;
    let area = |name: &str, (w, h): (u32, u32)| {
        if w > 0 && h > 0 {
            println!(
                "  {name:<16}{w} x {h} px  ({:.2} x {:.2} in, {:.1} x {:.1} mm)",
                inches(w), inches(h), inches(w) * 25.4, inches(h) * 25.4
            );
        }
    };
    println!("== FS I (extended identity)");
    println!("  product         {}", ext.product_name);
    println!("  firmware        {}", ext.rom_version);
    println!("  command level   {}", ext.command_level_str());
    println!("  resolution      basic {} dpi, {}..={} dpi", ext.basic_resolution, ext.min_resolution, ext.max_resolution);
    println!("  bit depth       in {}, out {}", ext.input_bit_depth, ext.output_bit_depth);
    println!("  max width       {} px", ext.max_width_pixels);
    area("flatbed", ext.fb_area);
    area("ADF", ext.adf_area);
    area("TPU area 1", ext.tpu_area);
    area("TPU area 2", ext.tpu2_area);
    println!(
        "  status bytes    {:#04x} {:#04x} {:#04x}",
        ext.main_status, ext.main_status2, ext.main_status3
    );

    let id = s.identity().context("ESC I")?;
    println!("== ESC I (identity)");
    println!("  command level   {}", String::from_utf8_lossy(&id.command_level));
    println!("  resolutions     {:?}", id.resolutions);
    println!("  max area        {} x {}", id.max_width, id.max_height);

    let st = s.status().context("FS F")?;
    println!("== FS F (status)");
    println!(
        "  main {:#04x}  main2 {:#04x}  ADF {:#04x}/{:#04x}  TPU {:#04x}/{:#04x}  holder {:#04x}",
        st.main, st.main2, st.adf, st.adf2, st.tpu, st.tpu2, st.holder
    );
    println!("  transparency unit {}", if st.tpu_installed() { "installed" } else { "not installed" });
    println!("  warming up        {}", st.is_warming_up());
    println!("  error             {}", st.error().map_or("none".to_string(), |e| e.to_string()));

    match s.extended_status() {
        Ok(es) => {
            println!("== ESC f (extended status)");
            println!("  product         {}", es.product_name);
            println!("  main size       {} x {}  (status {:#04x}/{:#04x})", es.size.0, es.size.1, es.status, es.status2);
            println!("  TPU size        {} x {}  (status {:#04x})", es.tpu_size.0, es.tpu_size.1, es.tpu_status);
        }
        Err(e) => println!("== ESC f failed: {e}"),
    }

    match s.scanning_parameters() {
        Ok(p) => {
            println!("== FS S (current scanning parameters)");
            println!("  {p:#?}");
        }
        Err(e) => println!("== FS S failed: {e}"),
    }

    match s.focus() {
        Ok(f) => println!("== ESC q (focus)\n  position {f:#04x}"),
        Err(e) => println!("== ESC q failed: {e}"),
    }
    Ok(())
}

pub(crate) fn section(title: &str, dict: &Dict) {
    println!("== {title}");
    let mut out = String::new();
    write_tree(&mut out, dict, 2).unwrap();
    print!("{out}");
}

/// `escil info`.
pub(crate) fn info(device: Option<&str>) -> Result<()> {
    let scanner = select(device)?;
    let set = scanner.model.map_or(CommandSet::Esci2, |m| m.command_set);
    if set == CommandSet::Esci {
        return esci_info(transport(&scanner)?);
    }
    let mut s = Esci2::new(transport(&scanner)?);
    section("INFO", &s.info()?);
    section("CAPA", &s.capabilities()?);
    section("STAT", &s.status()?);
    s.close()?;
    Ok(())
}
