# plenka-drivers

[![crates.io](https://img.shields.io/crates/v/plenka-drivers.svg)](https://crates.io/crates/plenka-drivers)
[![docs.rs](https://img.shields.io/docsrs/plenka-drivers)](https://docs.rs/plenka-drivers)

Open-source drivers for film scanners, without SANE and without the
makers' drivers (formerly `plenka-epson`). Epson: USB transport (nusb), legacy ESC/I (`FS`
commands, levels B7/B8, as the Perfection 4870, 4990, V700–V850 and
the Expression XL speak) and ESC/I-2.
Ported from the LGPL sources of Epson Scan 2 and checked against USB
captures; tested on the Perfection V850 Pro.

Plustek: the OpticFilm 135, 135i, 8200i and 8300i, ported from
[OptiScan 135](https://github.com/sasha-nordiclab/optiscan135) (MIT);
checked against its recordings, not yet tried on a scanner.

Canon: the CanoScan FS4000US (USB), from USB captures; tried on a scanner.

The `mock` feature makes the scripted transport public, to test code
that drives a scanner without one.

Part of [plenka](https://github.com/mathgl67/plenka). License:
LGPL-2.1-or-later.
