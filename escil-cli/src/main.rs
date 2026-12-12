use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use escil::esci2::codec::Tokenizer;
use escil::esci2::parse::write_tree;
use escil::esci2::{Dict, Esci2, Fcc, Mode};
use escil::transport::UsbTransport;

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

fn open(device: Option<&str>) -> Result<Esci2<UsbTransport>> {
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
    let transport = UsbTransport::open(&scanner.info)
        .context("cannot open the scanner (permissions? see udev/60-escil.rules)")?;
    Ok(Esci2::new(transport))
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
