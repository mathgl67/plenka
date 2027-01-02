<img src="https://raw.githubusercontent.com/mathgl67/plenka/main/assets/logo.svg" alt="" width="128" height="128" align="right">

# plenka

[![CI](https://github.com/mathgl67/plenka/actions/workflows/ci.yml/badge.svg)](https://github.com/mathgl67/plenka/actions/workflows/ci.yml)
[![Coverage ≥97%](https://img.shields.io/badge/coverage-%E2%89%A597%25-brightgreen)](https://github.com/mathgl67/plenka/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/plenka-cli.svg)](https://crates.io/crates/plenka-cli)
[![docs.rs](https://img.shields.io/docsrs/plenka-drivers?label=docs.rs)](https://docs.rs/plenka-drivers)
[![User guide](https://img.shields.io/badge/user%20guide-en%20%7C%20fr-blue)](https://mathgl67.github.io/plenka/)
[![License: LGPL-2.1-or-later](https://img.shields.io/badge/license-LGPL--2.1--or--later-blue.svg)](COPYING)
[![MSRV](https://img.shields.io/badge/rustc-1.96%2B-orange.svg)](https://www.rust-lang.org)

Open-source film scanning, roll by roll: scan a holder of negatives, find
the frames, clean them with infrared, and turn a whole roll into positives
that look alike. It talks to the scanner itself, over USB, without SANE and
without Epson's driver, on Linux, macOS and Windows.

![The sheet: four frames of a roll, and its settings](https://raw.githubusercontent.com/mathgl67/plenka/main/book/en/src/images/light-table.webp)

**[User guide](https://mathgl67.github.io/plenka/)** in
[English](https://mathgl67.github.io/plenka/en/) and
[français](https://mathgl67.github.io/plenka/fr/): a first roll step by
step, how to do each thing, and every option.

## What it does

- Scans film in the holders or on the glass, and documents on the flatbed;
  finds the frames on a preview and scans each one.
- Imports a lab's pictures, and film photographed with a digital camera
  (experimental); drives some Nikon and Fujifilm cameras by USB,
  and Canon EOS, Sony Alpha, Olympus (OM System) and Panasonic ones, not tried yet.
- Removes dust and scratches: Digital ICE (infrared) on color film, a dust
  filter on black and white.
- Converts color and black and white negatives, and slides, with one
  rendering for the whole roll; straightens, crops and turns each frame, and
  can put leaning walls upright.
- Lets you adjust the roll and each frame: exposure, curve, color, crop,
  sharpness, grain, masks, retouching. The raw scans are never changed, and can be
  protected against a failing disk (PAR2).
- Writes TIFF, JPEG or linear DNG, with ICC profiles and the roll's
  information, and a contact sheet in PDF.

## Scanners

Tested on the **Epson Perfection V850 Pro**; the V800 is the same scanner
for software. The V700 was tested by a user, the V600 is experimental, and
other Epson film scanners are known but untested. Plustek's OpticFilm 135,
135i, 8200i and 8300i are experimental, not yet tried on a scanner; Canon's
CanoScan FS4000US is experimental, tried with negatives. See [Supported
scanners](https://mathgl67.github.io/plenka/en/scanners.html). Another
model can be added from recordings of a program that drives it: see [Getting
your scanner supported](https://mathgl67.github.io/plenka/en/new-scanner.html).

## Install

Each [release](https://github.com/mathgl67/plenka/releases) has archives
for Linux (x86_64), macOS (Apple Silicon) and Windows (x86_64), with both
programs; for macOS, also a `.dmg` with the interface as an application; for
Linux, from 0.6.0 on, a Flatpak.
Or build them (Rust 1.96 or later):

```sh
cargo install plenka-cli plenka-gui   # from crates.io
cargo build --release                 # or from a checkout: target/release/plenka, plenka-gui
```

Then give plenka access to the scanner: a udev rule on Linux, the WinUSB
driver on Windows. [Installing](https://mathgl67.github.io/plenka/en/install.html)
tells how. `plenka info` should then answer; if it does not, see
[Troubleshooting](https://mathgl67.github.io/plenka/en/troubleshooting.html).

## Use

```sh
plenka-gui                     # the interface: scan a roll, then adjust and export it
plenka-gui 2026-014/           # open a scanned roll on its sheet

# The command line: color negatives with infrared cleaning, in two batches
plenka scan-frames --film color --ice -o 2026-014/
plenka scan-frames --film color --ice -o 2026-014/ --convert --contact-sheet

# Convert again later, without scanning
plenka convert 2026-014/                # by the roll's export recipes, into 2026-014/tiff/…
```

## Workspace

| Crate | | |
|---|---|---|
| [`plenka-drivers`](https://crates.io/crates/plenka-drivers) | the scanner drivers: Epson (ESC/I, ESC/I-2, V600), Plustek OpticFilm and Canon FS4000US | [docs](https://docs.rs/plenka-drivers) |
| [`plenka-filmscan`](https://crates.io/crates/plenka-filmscan) | hardware-independent processing: frame detection, negative conversion, infrared cleaning, dust | [docs](https://docs.rs/plenka-filmscan) |
| [`plenka-roll`](https://crates.io/crates/plenka-roll) | rolls: scanning, conversion, outputs, contact sheet; shared by the command and the interface | [docs](https://docs.rs/plenka-roll) |
| [`plenka-cli`](https://crates.io/crates/plenka-cli) | the `plenka` command | |
| [`plenka-gui`](https://crates.io/crates/plenka-gui) | the `plenka-gui` interface (egui) | |

What changes from one version to the next is in
[`CHANGELOG.md`](https://github.com/mathgl67/plenka/blob/main/CHANGELOG.md).

The guide's sources are in `book/`; design and protocol notes are in
[`docs/`](https://github.com/mathgl67/plenka/tree/main/docs).

## License

LGPL-2.1-or-later (`COPYING`), like the Epson Scan 2 sources the
Epson protocol code is based on; the OpticFilm driver is ported from
OptiScan 135 (MIT). Each source file carries an SPDX header.

The photographs in the user guide are © mathgl67, all rights reserved; the
LGPL does not cover them.
