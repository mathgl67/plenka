use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use escil::esci2::codec::Tokenizer;
use escil::esci2::parse::write_tree;
use escil::esci2::{Dict, Esci2, Fcc, Mode};
use std::time::Duration;

use escil::transport::{Trace, Transport, UsbTransport};

#[derive(Parser)]
#[command(name = "escil", version, about = "Open-source Epson scanner tool")]
struct Cli {
    /// Device to use, as VID:PID in hex (default: first known scanner)
    #[arg(long, short, global = true)]
    device: Option<String>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List connected Epson devices
    List,
    /// List models known to escil
    Models,
    /// Query the scanner: INFO, CAPA and STAT
    Info,
    /// Try safe handshakes with short timeouts and print the raw replies
    Probe,
    /// Send one request and dump the raw reply (for protocol exploration)
    Raw {
        /// Four-character request code, e.g. INFO, CAPA, STAT, RESA
        code: String,
        /// Send it in control mode instead of inquiry mode
        #[arg(long)]
        control: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::List => list(),
        Command::Models => {
            for m in escil::MODELS {
                println!(
                    "{:04x}:{:04x}  {} ({}, {})  {:?}{}{}",
                    m.vid, m.pid, m.name, m.alt_name, m.es2_id, m.command_set,
                    if m.has_tpu { " TPU" } else { "" },
                    if m.has_ice { " ICE" } else { "" },
                );
            }
            Ok(())
        }
        Command::Info => {
            let mut s = open(cli.device.as_deref())?;
            section("INFO", &s.info()?);
            section("CAPA", &s.capabilities()?);
            section("STAT", &s.status()?);
            s.close()?;
            Ok(())
        }
        Command::Probe => probe(cli.device.as_deref()),
        Command::Raw { code, control } => {
            let code = parse_fcc(&code)?;
            let mut s = open(cli.device.as_deref())?;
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
    }
}

fn list() -> Result<()> {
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

fn select(device: Option<&str>) -> Result<escil::FoundScanner> {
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

fn open_usb(device: Option<&str>) -> Result<UsbTransport> {
    let scanner = select(device)?;
    UsbTransport::open(&scanner.info).context("cannot open the scanner (permissions? see udev/60-escil.rules)")
}

/// Open an ESC/I-2 session. Set ESCIL_TRACE=1 to print every exchange.
fn open(device: Option<&str>) -> Result<Esci2<Box<dyn Transport>>> {
    let usb = open_usb(device)?;
    let transport: Box<dyn Transport> =
        if std::env::var_os("ESCIL_TRACE").is_some() { Box::new(Trace(usb)) } else { Box::new(usb) };
    Ok(Esci2::new(transport))
}

fn probe(device: Option<&str>) -> Result<()> {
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

fn describe(b: &[u8]) -> &'static str {
    match b {
        [0x06] => "ACK",
        [0x15] => "NAK",
        [0x02, ..] => "STX: legacy ESC/I data block",
        _ => "data",
    }
}

fn parse_fcc(s: &str) -> Result<Fcc> {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 4 || !s.is_ascii() {
        bail!("request code must be 1 to 4 ASCII characters");
    }
    let mut code = [b' '; 4];
    code[..b.len()].copy_from_slice(b);
    Ok(Fcc(code))
}

fn section(title: &str, dict: &Dict) {
    println!("== {title}");
    let mut out = String::new();
    write_tree(&mut out, dict, 2).unwrap();
    print!("{out}");
}

fn hexdump(data: &[u8]) {
    for (i, chunk) in data.chunks(16).enumerate() {
        let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
        let ascii: String =
            chunk.iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' }).collect();
        println!("  {:06x}  {:<47}  {ascii}", i * 16, hex.join(" "));
    }
}
