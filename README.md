<img src="assets/logo.svg" alt="" width="128" height="128" align="right">

# plenka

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
| Perfection V700 Photo / V750 Pro | `04b8:012c` | untested; same command set and film features as the V850 in Epson Scan 2 |
| Perfection V600 Photo | `04b8:013a` | not supported: needs Epson's closed "interpreter" plugin and a firmware upload |

Other ESC/I and ESC/I-2 models are known to the code (`plenka models`)
but untested. Reports from V700/V750 owners are welcome: `plenka info`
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
  shoulder), one rendering for the whole roll;
- removes dust from B&W scans (no infrared there: silver blocks it);
- writes TIFFs with an embedded sRGB (or gray) ICC profile.

## Workspace

| Crate | |
|---|---|
| `plenka-epson` | the Epson driver library: USB transport, ESC/I and ESC/I-2 |
| `filmscan` | hardware-independent processing: frame detection, negative conversion, infrared cleaning, dust |
| `plenka-roll` | rolls: scanning, conversion, outputs, contact sheet; shared by the command and the interface |
| `plenka-cli` | the `plenka` command |
| `plenka-gui` | the `plenka-gui` interface (egui), early: the light table of a scanned roll |

## Install

Each release on GitHub has archives for Linux (x86_64), macOS (Apple
Silicon) and Windows (x86_64), with both programs, `plenka` and
`plenka-gui`. Or build them:

```sh
cargo build --release          # binaries: target/release/plenka, plenka-gui
```

Then give plenka access to the scanner, and check with `plenka list`
(it should show the scanner) and `plenka info` (it should answer).

- **Linux:** install the udev rule (it is in the archive), then unplug
  and replug the scanner:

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

  Back to plenka: Zadig again. After 0.1.0, the Windows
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
plenka convert roll1/roll1-[0-9]*.tiff -o roll1/positives/ --rotate auto
```

## When the scanner does not answer

A scan interrupted by Ctrl-C, or another program (VueScan, Epson Scan),
can leave the scanner mid-transfer. plenka cancels the pending transfer
when it opens the scanner, and resets the USB port if that is not
enough. If another program still holds the scanner, quit it first; if
nothing helps, switch the scanner off and on.

## License

LGPL-2.1-or-later (`COPYING`), like the Epson Scan 2 sources the
protocol code is based on.
