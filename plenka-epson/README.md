# plenka-epson

[![crates.io](https://img.shields.io/crates/v/plenka-epson.svg)](https://crates.io/crates/plenka-epson)
[![docs.rs](https://img.shields.io/docsrs/plenka-epson)](https://docs.rs/plenka-epson)

An open-source driver library for Epson scanners, without SANE and
without Epson's driver: USB transport (nusb), legacy ESC/I (`FS`
commands, levels B7/B8, as the Perfection 4870, 4990, V700–V850 and
the Expression XL speak) and ESC/I-2.
Ported from the LGPL sources of Epson Scan 2 and checked against USB
captures; tested on the Perfection V850 Pro.

The `mock` feature makes the scripted transport public, to test code
that drives a scanner without one.

Part of [plenka](https://github.com/mathgl67/plenka). License:
LGPL-2.1-or-later.
