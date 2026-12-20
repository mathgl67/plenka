# plenka

<img class="logo" src="images/logo.svg" alt="" width="128" height="128">

<p class="lead">Open-source film scanning, roll by roll: scan a holder of
negatives, find the frames, clean them with infrared, and turn a whole roll
into positives that look alike, as prints made at one enlarger setting.</p>

plenka talks to the scanner itself, over USB: it needs neither SANE nor
Epson's driver. It runs on Linux, macOS and Windows, and comes as two
programs that share everything:

- **`plenka-gui`**, the interface: a scan screen, a light table of the
  roll, a frame view with before/after comparison, and an export;
- **`plenka`**, the command line: the same scans and conversions, for
  scripts and batches.

## Scanners

plenka is tested on the **Epson Perfection V850 Pro**, with its film
holders.

| Scanner | USB ID | Status |
|---|---|---|
| Perfection V850 Pro | `04b8:0151` | tested |
| Perfection V800 Photo | `04b8:0151` | the same scanner as the V850 for software; should work as is |
| Perfection V700 Photo / V750 Pro | `04b8:012c` | tested on a V700 by a user: slides and color negatives, infrared included; the V750 Pro has the same ID |
| Perfection V600 Photo | `04b8:013a` | experimental: film in the holder; color negatives with infrared and B&W tried on a scanner; see [its firmware](install.md#the-perfection-v600s-firmware) |
| Perfection 4990 Photo, 4870 Photo, GT-X970 | `04b8:012a`, `0128`, `0135` | untested: the same commands as the V850 (FS, Digital ICE); film on the glass only where the scanner reports a second film area (the 4990 does) |
| Expression 1680 / 1680 Pro | `04b8:010e` | untested; older than the V850: if it lacks the FS commands, `plenka info` says so and gives its ESC/I level; no infrared |
| Expression 10000XL, 11000XL, 12000XL | `04b8:0129`, `014b`, `015b` | untested: the same commands as the V850; film with the optional transparency unit, no infrared |

Other Epson models are known to the code (`plenka models`) but untested.
If you own one, a report is welcome: the output of
`plenka info` and of `plenka scan-frames --dry-run` is a good start.
A model plenka does not know at all can be added from recordings of
Epson's program: see [Getting your scanner supported](new-scanner.md).

## What it does

- **Scans** the transparency unit (film holders or film on the glass) and
  the flatbed, in 8 or 16 bits, linear or gamma 1.8, tested up to 3200 dpi.
- **Finds the frames** on a 100 dpi preview of the holder and scans each
  one; touching frames are split, blank ones kept so the numbering
  follows the film.
- **Digital ICE**: an infrared pass, and a defect mask made from it that
  removes dust and scratches on color film.
- **Converts negatives** (B&W and color) to positives: film base and orange
  mask removed, per-channel contrast, automatic exposure with a soft
  highlight shoulder, local tone, clarity, sharpening, grain and color
  noise reduction, all from one analysis of the whole roll.
- **Straightens and crops** each frame to its picture, and turns it the
  way the camera was held.
- **Removes dust from B&W** scans, which have no infrared (silver blocks
  it).
- **Writes** TIFF, JPEG or linear DNG positives with an ICC profile
  (sRGB, Adobe RGB, ProPhoto) and the roll's information as XMP, plus an
  A4 **contact sheet** in PDF.

The raw scans are kept: every conversion can be done again later, with
other settings, without scanning again.

## How this guide is organised

- [Getting started](install.md): install, give plenka access to the
  scanner, scan and convert a first roll.
- [The interface](interface.md): everything `plenka-gui` does, screen by
  screen.
- [The command line](scanning.md): `scan-frames`, `convert` and the other
  commands, with every option.
- [Reference](settings-file.md): the files plenka reads and writes next to
  a roll, and what to do when the scanner does not answer.
