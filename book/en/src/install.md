# Installing

## Download or build

Each [release on GitHub](https://github.com/mathgl67/plenka/releases) has
archives for Linux (x86_64), macOS (Apple Silicon) and Windows (x86_64),
with both programs, `plenka` and `plenka-gui`.

To try what comes next, the
[nightly](https://github.com/mathgl67/plenka/releases/tag/nightly) has the
same archives built from the main branch, less tested. `plenka --version`,
or the interface's **?** menu, shows the version and the nightly's commit:
give it when you report a problem.

To build them from the sources instead (Rust 1.96 or later), install
them from crates.io:

```sh
cargo install plenka-cli plenka-gui
```

or build a checkout:

```sh
git clone https://github.com/mathgl67/plenka
cd plenka
cargo build --release      # target/release/plenka and target/release/plenka-gui
```

## Give plenka the scanner

plenka opens the scanner directly over USB, so the system must let it.

### Linux

Install the udev rule (it is in the archive, and in `udev/` in the
sources), then unplug and plug the scanner again:

```sh
sudo cp udev/60-plenka.rules /etc/udev/rules.d/
sudo udevadm control --reload
```

### macOS

The binaries are not signed. Remove the quarantine once:

```sh
xattr -d com.apple.quarantine plenka plenka-gui
```

> [!NOTE]
> Scanning on macOS has not been tried yet. Converting works. If the scanner
> does not open ("exclusive access"), another program holds it: see
> [Troubleshooting](troubleshooting.md#macos-could-not-open-interface-for-exclusive-access).

### Windows

plenka talks to the scanner through Microsoft's generic **WinUSB** driver,
not Epson's. `plenka list` shows which driver the scanner is on.

1. Download [Zadig](https://zadig.akeo.ie/).
2. *Options > List All Devices*, pick the scanner (USB ID `04B8 0151` for
   the V850), choose **WinUSB**, then **Replace Driver**.

> [!WARNING]
> With WinUSB, Epson Scan 2 and VueScan no longer see the scanner, until
> Epson's driver is put back.

To put Epson's driver back (Zadig cannot: it installs only generic drivers),
use the Device Manager:

1. Find the scanner, now under *Universal Serial Bus devices*, open it,
   *Driver* tab, **Roll Back Driver**.
2. If that button is greyed out: right-click the scanner, **Uninstall
   device**, tick *Attempt to remove the driver for this device*, then
   unplug and plug the scanner again. Windows installs Epson's driver
   again (if it does not, reinstall Epson Scan 2).

To come back to plenka, run Zadig again.

Since 0.2.0 nothing else is needed; 0.1.0 needs Microsoft's
`vc_redist.x64.exe`.

## The Perfection V600's firmware

The V600 forgets its firmware when it is switched off: the program that
scans sends it. It belongs to Epson, so plenka does not come with it. Give
it once:

```sh
plenka dev v600 --firmware v600-firmware.bin
```

plenka checks the file, keeps it in its configuration folder
(`~/.config/plenka/` on Linux) and sends it from then on, from the
interface too. The only known way to get the file is to take it out of a
USB capture of VueScan or Epson Scan started with the scanner just switched
on: `captures/usbseq.py --firmware` in the sources does it.

What works with the V600 so far: film in the holder, at any resolution up
to 6400 dpi; color negatives with or without infrared, slides and B&W.
Tried on a scanner: color negatives with infrared and B&W, at 2400 and 3200
dpi, in the 35 mm and 120 holders, from the interface too. Slides and 1600
and 6400 dpi were only checked against USB captures of Epson Scan.
Documents on the glass (reflective scans) are not supported yet. The scanner reads at 1600, 3200
or 6400 dpi and plenka reduces the image to what you ask: up to 1600 dpi is
the fastest, above 3200 takes about three times longer than 3200 and shows
little more detail. The infrared pass is always read at 3200 dpi, so with
it a lower resolution is not faster. Take the document mat out of the lid.

> The V600's motor is driven by plenka itself, and this is new: stay by the
> scanner, and switch it off at any unusual noise.

## Check

```sh
plenka list     # the scanner should be listed
plenka info     # and it should answer
```

If `plenka info` does not answer, see [Troubleshooting](troubleshooting.md).
