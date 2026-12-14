# Installing

## Download or build

Each [release on GitHub](https://github.com/mathgl67/plenka/releases) has
archives for Linux (x86_64), macOS (Apple Silicon) and Windows (x86_64),
with both programs, `plenka` and `plenka-gui`.

To build them from the sources instead (Rust 1.96 or later), install
them from crates.io:

```sh
cargo install plenka plenka-gui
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
> Scanning on macOS has not been tried yet. Converting works.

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

Releases after 0.1.0 need nothing else; 0.1.0 needs Microsoft's
`vc_redist.x64.exe`.

## Check

```sh
plenka list     # the scanner should be listed
plenka info     # and it should answer
```

If `plenka info` does not answer, see [Troubleshooting](troubleshooting.md).
