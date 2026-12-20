<img src="https://raw.githubusercontent.com/mathgl67/plenka/main/assets/logo.svg" alt="" width="128" height="128" align="right">

# plenka

[![CI](https://github.com/mathgl67/plenka/actions/workflows/ci.yml/badge.svg)](https://github.com/mathgl67/plenka/actions/workflows/ci.yml)
[![Coverage ≥95%](https://img.shields.io/badge/coverage-%E2%89%A595%25-brightgreen)](https://github.com/mathgl67/plenka/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/plenka-cli.svg)](https://crates.io/crates/plenka-cli)
[![docs.rs](https://img.shields.io/docsrs/plenka-epson?label=docs.rs)](https://docs.rs/plenka-epson)
[![User guide](https://img.shields.io/badge/user%20guide-en%20%7C%20fr-blue)](https://mathgl67.github.io/plenka/)
[![License: LGPL-2.1-or-later](https://img.shields.io/badge/license-LGPL--2.1--or--later-blue.svg)](COPYING)
[![MSRV](https://img.shields.io/badge/rustc-1.96%2B-orange.svg)](https://www.rust-lang.org)

Open-source film scanning, starting with Epson scanners: without SANE
and without Epson's driver. Written in Rust from the ESC/I protocol as Epson Scan 2's
LGPL sources describe it, checked against USB captures.

Tested on the **Epson Perfection V850 Pro** (GT-X980, USB `04b8:0151`),
which speaks legacy ESC/I (`FS` commands, level B8), with its film
holders.

| Scanner | USB ID | Status |
|---|---|---|
| Perfection V850 Pro | `04b8:0151` | tested |
| Perfection V800 Photo | `04b8:0151` | same scanner as the V850 for software (same ID, same Epson model file); should work as is |
| Perfection V700 Photo / V750 Pro | `04b8:012c` | tested on a V700 by a user: slides and color negatives, infrared included; the V750 Pro has the same ID and should work as is |
| Perfection V600 Photo | `04b8:013a` | experimental: film in the holder; color negatives with infrared and B&W tried on a scanner; needs Epson's firmware file (see the guide) |
| Perfection 4990 Photo, 4870 Photo, GT-X970 | `04b8:012a`, `0128`, `0135` | untested: the same commands as the V850 (FS, Digital ICE); film on the glass only where the scanner reports a second film area (the 4990 does) |
| Expression 1680 / 1680 Pro | `04b8:010e` | untested; older than the V850: if it lacks the FS commands, `plenka info` says so and gives its ESC/I level; no infrared |
| Expression 10000XL, 11000XL, 12000XL | `04b8:0129`, `014b`, `015b` | untested: the same commands as the V850; film with the optional transparency unit, no infrared |

Other ESC/I and ESC/I-2 models are known to the code (`plenka models`)
but untested. Reports from their owners are welcome: `plenka info`
and a `scan-frames --dry-run` are a good start.

What it does:

- scans the transparency unit (holders or glass) and the flatbed, 8 or
  16 bits, linear or gamma 1.8 (tested up to 3200 dpi; the V850 reports a
  4800 dpi optical resolution);
- finds the frames on a holder from a 100 dpi preview and scans each one;
- Digital ICE: an infrared pass, and a defect mask built from it to
  remove dust and scratches on color film;
- converts B&W and color negatives to positives (film base and orange
  mask removed, per-channel contrast, automatic exposure with a highlight
  shoulder), one rendering for the whole roll; slides are exposed, not
  inverted;
- removes dust from B&W scans (no infrared there: silver blocks it);
- writes TIFFs with an embedded sRGB (or gray) ICC profile.

## Workspace

| Crate | | |
|---|---|---|
| [`plenka-epson`](https://crates.io/crates/plenka-epson) | the Epson driver library: USB transport, ESC/I and ESC/I-2 | [docs](https://docs.rs/plenka-epson) |
| [`plenka-filmscan`](https://crates.io/crates/plenka-filmscan) | hardware-independent processing: frame detection, negative conversion, infrared cleaning, dust | [docs](https://docs.rs/plenka-filmscan) |
| [`plenka-roll`](https://crates.io/crates/plenka-roll) | rolls: scanning, conversion, outputs, contact sheet; shared by the command and the interface | [docs](https://docs.rs/plenka-roll) |
| [`plenka-cli`](https://crates.io/crates/plenka-cli) | the `plenka` command | |
| [`plenka-gui`](https://crates.io/crates/plenka-gui) | the `plenka-gui` interface (egui) | |

## Install

Each release on GitHub has archives for Linux (x86_64), macOS (Apple
Silicon) and Windows (x86_64), with both programs, `plenka` and
`plenka-gui`. Or build them:

```sh
cargo install plenka-cli plenka-gui   # from crates.io
cargo build --release                 # or from a checkout: target/release/plenka, plenka-gui
```

Then give plenka access to the scanner, and check with `plenka list`
(it should show the scanner) and `plenka info` (it should answer).

- **Linux:** install the udev rule (in the archive, or `udev/` in the
  repository), then unplug and replug the scanner:

  ```sh
  sudo cp udev/60-plenka.rules /etc/udev/rules.d/ && sudo udevadm control --reload
  ```

- **macOS:** the binaries are not signed: remove the quarantine once,
  `xattr -d com.apple.quarantine plenka plenka-gui`. Scanning on macOS
  has not been tried yet.
- **Windows:** plenka talks to the scanner through the WinUSB driver,
  not Epson's (`plenka list` shows which driver the scanner is on).
  Install it with [Zadig](https://zadig.akeo.ie/): Options > List All
  Devices, pick the scanner (USB ID 04B8 0151), WinUSB, Replace Driver.
  Epson Scan 2 and VueScan then no longer see the scanner, until Epson's
  driver is put back. Zadig cannot do that (it installs only generic
  drivers); use the Device Manager:
  1. Find the scanner, now under *Universal Serial Bus devices*, open
     it, *Driver* tab, **Roll Back Driver**.
  2. If that button is greyed out: right-click the scanner, **Uninstall
     device**, tick *Attempt to remove the driver for this device*, then
     unplug and replug the scanner. Windows installs Epson's driver again
     (if it does not, reinstall Epson Scan 2).

  Back to plenka: Zadig again. Since 0.2.0, the Windows
  binaries need no Visual C++ Redistributable; 0.1.0 needs
  `vc_redist.x64.exe` from Microsoft.

## Using it

The **user guide**, in English and French, covers the interface, every
command and option, and the files plenka keeps next to a roll:
<https://mathgl67.github.io/plenka/> ([English](https://mathgl67.github.io/plenka/en/),
[français](https://mathgl67.github.io/plenka/fr/)). Its sources are in
`book/`.

In short:

```sh
plenka-gui                     # the interface: scan a roll, then adjust and export it
plenka-gui roll1/              # open a scanned roll on the light table

# The command line: color negatives with infrared cleaning, in two batches
plenka scan-frames --film color --ice -o roll1/
plenka scan-frames --film color --ice -o roll1/ --convert --contact-sheet

# Convert again later, without scanning
plenka convert roll1/                    # by the roll's export recipes, into roll1/tiff/…
```

## When the scanner does not answer

A scan interrupted by Ctrl-C, or another program (VueScan, Epson Scan),
can leave the scanner mid-transfer. plenka cancels the pending transfer
when it opens the scanner, and resets the USB port if that is not
enough. If another program still holds the scanner, quit it first; if
nothing helps, switch the scanner off and on.

## License

LGPL-2.1-or-later (`COPYING`), like the Epson Scan 2 sources the
protocol code is based on. Each source file carries an SPDX header.
