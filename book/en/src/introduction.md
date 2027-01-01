# plenka

<img class="logo" src="images/logo.svg" alt="" width="128" height="128">

<p class="lead">Open-source film scanning, roll by roll: scan a holder of
negatives, find the frames, clean them with infrared, and turn a whole roll
into positives that look alike, as prints made at one enlarger setting.</p>

![A color negative, and its positive](images/negative-positive.webp)
*Kodak Portra 160NC: the scan as it comes, and what plenka makes of it.*

plenka talks to the scanner itself, over USB: it needs neither SANE nor
Epson's driver. It runs on Linux, macOS and Windows, and is tested on the
Epson Perfection V850 Pro. The [supported scanners](scanners.md) have their
own page.

It comes as two programs that share everything:

- **`plenka-gui`**, the interface: a scan screen, the sheet of the
  roll, a view of each frame, and an export;
- **`plenka`**, the command line: the same scans and conversions, for
  scripts and batches.

## Where to start

- To install plenka and give it the scanner: [Installing](install.md).
- To scan a first roll, step by step: [Your first roll](quick-start.md), or
  [at the command line](first-roll-cli.md).
- To do one thing (dust, color, crop, export…): the **How to** pages, from
  [Scan a whole roll](scan-rolls.md) on.
- To know why a positive looks as it does: [From negative to
  positive](conversion.md).
- To look up a button, an option or a file: the **Reference** pages, such as
  [the window](interface.md), [`convert`](converting.md),
  [`plenka.toml`](settings-file.md).
- A word you do not know (density, stop, grade…): [The words of this
  guide](glossary.md).
- To get out of trouble: [Troubleshooting](troubleshooting.md).

## What it does

- **Scans** the transparency unit (film holders or film on the glass) and
  the flatbed, in 8 or 16 bits, linear or gamma 1.8, tested up to 3200 dpi.
- **Imports** pictures already scanned, by a lab or another program, and film
  [photographed with a digital camera](importing.md#film-photographed-with-a-digital-camera),
  some being driven by USB (Nikon, Fujifilm; Canon, Sony, Olympus and Panasonic to be tried).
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
