# Installing

Download plenka, then give it the scanner: a system setting, to be made
only once.

## Download or build

Each [release on GitHub](https://github.com/mathgl67/plenka/releases) has
archives for Linux (x86_64), macOS (Apple Silicon) and Windows (x86_64),
with both programs, `plenka` and `plenka-gui`. For macOS there is also a
disk image (`.dmg`) with the interface as an application: see
[macOS](#macos); for Linux, a [Flatpak](#flatpak).

To try what comes next, the
[nightly](https://github.com/mathgl67/plenka/releases/tag/nightly) has the
same archives built from the main branch, less tested. `plenka --version`,
or the interface's **?** menu, shows the version and the nightly's commit:
give it when you report a problem. The
[changelog](https://github.com/mathgl67/plenka/blob/main/CHANGELOG.md) says
what each version changes.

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
sources), then unplug the scanner and plug it in again:

```sh
sudo cp 60-plenka.rules /etc/udev/rules.d/        # in the archive's folder
sudo cp udev/60-plenka.rules /etc/udev/rules.d/   # or in the sources
sudo udevadm control --reload
```

After `cargo install`, which leaves it out, take it from
[the sources](https://raw.githubusercontent.com/mathgl67/plenka/main/udev/60-plenka.rules) first.

The rule is also for the Nikon and Fujifilm cameras
[driven by USB](scan-screen.md#by-usb-a-nikon-or-a-fujifilm-driven-by-plenka). One installed
before version 0.6.0 does not have them: install it again.

To have plenka in the menus of your desktop, with its icon (on Wayland the
window has none otherwise), run once:

```sh
./install.sh                                   # in the archive's folder
linux/install.sh target/release/plenka-gui     # in the sources
```

Run it again if you move the program; `install.sh --remove` takes plenka out
of the menus.

### Linux, with Flatpak {#flatpak}

The `.flatpak` file has both programs and puts plenka in the menus. It needs
Flatpak 1.16 or later and [Flathub](https://flathub.org/setup), where its runtime comes
from. A Flatpak cannot give access to the scanner by itself: install the
udev rule it holds, then unplug the scanner and plug it in again.

```sh
flatpak install --user plenka-*.flatpak
flatpak run --command=cat io.github.mathgl67.plenka /app/share/plenka/60-plenka.rules | sudo tee /etc/udev/rules.d/60-plenka.rules
sudo udevadm control --reload
```

- The command line is `flatpak run --command=plenka io.github.mathgl67.plenka`,
  followed by `list`, `convert`…
- It sees your home folder and the disks under `/run/media`, `/media` and `/mnt`.
- Its settings are its own, in [another folder](files.md#configuration): copy
  your files there to find your recipes, signatures and presets again.
- It does not update itself: install the next release's file over it.

### macOS

Open the `.dmg` and drag **plenka** into **Applications**.

The application is not signed by a developer known to Apple, so macOS
refuses to open it the first time. Allow it once:

1. Open plenka, and close the message.
2. In *System Settings > Privacy & Security*, near the bottom, click
   **Open Anyway**, then confirm.

For the command line, take the `.tar.gz` and remove the quarantine from its
programs once:

```sh
xattr -d com.apple.quarantine plenka plenka-gui
```

The downloads are for Apple Silicon (M1 and later). On an Intel Mac, build
plenka with `cargo install`, as above; this has not been tried.

> [!NOTE]
> If the scanner does not open ("exclusive access"), another program holds
> it: see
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
2. If that button is grayed out: right-click the scanner, **Uninstall
   device**, tick *Attempt to remove the driver for this device*, then
   unplug the scanner and plug it in again. Windows installs Epson's driver
   again (if it does not, reinstall Epson Scan 2).

To come back to plenka, run Zadig again.

### Perfection V600

This scanner needs one more thing, its firmware, which plenka cannot come
with: see [its page](scanners.md#the-perfection-v600).

## Check

```sh
plenka list     # the scanner should be listed
plenka info     # and it should answer
```

If `plenka info` does not answer, see [Troubleshooting](troubleshooting.md).

Next: [your first roll](quick-start.md).
