use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "escil", version, about = "Open-source Epson scanner tool")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List connected Epson devices
    Info,
    /// List models known to escil
    Models,
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Info => info(),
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
    }
}

fn info() -> Result<()> {
    let found = escil::find_scanners()?;
    if found.is_empty() {
        println!("No Epson device found.");
        return Ok(());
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
