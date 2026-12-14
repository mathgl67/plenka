# What VueScan does with the V850

Notes from USB captures of VueScan 9.8.60 (Flatpak `com.hamrick.VueScan`,
Professional edition) driving the Epson Perfection V850 Pro, December 2026,
and from comparisons with plenka on the same film (Kodak Ektar 100, 645, in
the medium-format holder). They show which VueScan settings reach the
scanner and which are software, and what plenka does about each.

## Summary

- VueScan speaks the same legacy ESC/I as plenka (`FS` commands, level B8).
  Nothing it sends is unknown to plenka.
- On the V850, its only settings that change what the scanner measures are
  the source/mode, resolution, bit depth, focus, infrared (Digital ICE) and
  *Number of samples*. Everything else is processing on the computer.
- **"Analog gain" and "RGB exposure" are not analog**: they are the slope
  of the `ESC z` gamma tables, a digital gain with clipping.
- **"Number of samples = N"** scans at N times the vertical resolution and
  averages the lines. This is a real noise reduction; plenka has it as
  `--samples N`.
- Same signal-to-noise as plenka once scaled to the same resolution: there
  is no hidden exposure control.
- Its rendering of color negatives is brighter and less saturated than
  plenka's; plenka's automatic exposure with a highlight shoulder came from
  that comparison.

## Commands on the wire

### Preview (Transparency, Color negative, *Preview dpi* 300)

```
ESC e 01                      option unit: TPU area 1
ESC z R/G/B + 256-byte tables  gamma tables (identity, or the gains below)
ESC m 20 00 00 00 20 00 00 00 20   color matrix: identity (0x20 = 1.0)
FS W  (64 bytes)              400 x 400 dpi, whole area 1 (2360 x 3880 px),
                              color 0x13, 16 bits, option 0x01,
                              scanning mode 1, 2 lines per block,
                              gamma 0x03 (linear), film type 1 (negative)
FS F, FS G                    status, start; then data blocks, each ACKed
```

The preview asked for 300 dpi went out as 400 dpi. There is no infrared
pass in the preview.

### Final scan with *Infrared clean* (800 dpi, *Number of samples* 2)

```
ESC z R/G/B   linear tables with gain 3.57 (00 04 07 0b 0e 12 ...)
FS W          x 800, y 1600 dpi, color 0x13, 16 bits, option 0x01,
              scanning mode 1, 2 lines per block, gamma 0x03
FS F, FS G    RGB pass
FS S
ESC # + 32 bytes   Digital ICE handshake (encrypted block)
ESC z R/G/B   identity tables
FS W          800 x 800 dpi (same area, offsets halved vertically),
              color 0x00 (gray), 16 bits, option 0x03 (DICE infrared),
              8 lines per block
FS F, FS G    infrared pass
```

Compared with Epson Scan 2 (`ScanForFilmICE`), which plenka follows by
default: VueScan does the RGB pass with option 0x01 instead of 0x04, and the
infrared pass in 16 bits instead of 8. Both work. Option 0x04 vs 0x01 and
scanning mode 0 vs 1 made no measurable difference to the data (800 dpi
tests on the same area).

## Settings, one by one

| VueScan setting (Input tab) | What reaches the scanner | plenka |
|---|---|---|
| Mode: Transparency, Media | `ESC e`, `FS W` option, film type 1 for color negatives (per-channel exposure in the scanner) | `--source holder`, `--film` |
| Preview / Scan dpi | `FS W` resolution | `-r` |
| Bits per pixel | `FS W` data format (16 bits for 48/64-bit) | `--depth` |
| Number of samples | `FS W` y resolution × N, lines averaged in software | `--samples N` |
| Red/Green/Blue analog gain | `ESC z` table slope per channel (2 → `00 02 04 ...`, saturating at mid-range) | `plenka dev scan --table-gain` (all three) |
| RGB exposure (ini `RGBExposure`, ×1000) | `ESC z` table slope: 3568 → gain 3.57 | `plenka dev scan --table-gain 3.6` |
| Infrared clean | Infrared pass after `ESC #`, option 0x03, 16 bits | `--ice`, `--ir-depth 16` |
| Auto focus / Focus | Holder vs glass focus (area 1 / area 2) | `--source holder` / `glass` |
| Lock exposure, Lock film base color | Software (reuse values between frames) | roll analysis (one rendering per roll) |

The V850 does not get *Multi exposure*, *Number of passes*, *Lamp* or
*Infrared exposure* in VueScan: those settings are hidden for this model.

The Filter, Color and Output tabs are all software: infrared cleaning
strength, grain reduction, restore fading/colors, sharpen, color balance,
black/white points, curve, brightness per channel, film profiles
(vendor/brand/type, e.g. Kodak Ektar 100 Gen 3), color spaces, file
formats. The complete option list, taken from the program, is in
[vuescan-options.txt](vuescan-options.txt).

## Measurements

### The ×3.6 table is a digital gain

Same area of frame 1 at 800 dpi, color negative; SNR in flat dense-blue
blocks:

| Scan | R | G | B |
|---|---|---|---|
| plain (table untouched) | 18.8 | 12.2 | 7.1 |
| scanning mode 1 | same | same | same |
| table gain 3.6 | 19.4 | 11.9 | 9.6 (2–3% clipped) |
| table gain 1 | 18.9 | 11.4 | 8.2 |
| ICE RGB pass (option 0x04) | 19.1 | 11.6 | 8.4 |
| VueScan raw, averaged down to 800 dpi | 19.3 | 12.1 | 11.0 |

Red and green do not change: the gain is applied after the
analog-to-digital conversion, then clips. VueScan's raw files at the same
resolution have the same noise as plenka's. (An earlier claim of a 4×
better blue in VueScan came from comparing 2400 and 3200 dpi scans
without scaling: it was wrong.)

### Number of samples

Same area, 800 dpi, densest 15% of the frame. Scanner noise measured as
the difference of two identical scans divided by √2:

| | R | G | B | time |
|---|---|---|---|---|
| 1 sample | 0.00095 | 0.00096 | 0.00083 | 19 s |
| 2 samples | 0.00062 | 0.00062 | 0.00056 | 37 s |

The scanner's own noise drops by 1.5 (√2 expected). In flat dense areas
the total noise improves less (SNR R +2%, G +4%, B +12%): film grain and
fixed-pattern noise, which the second reading repeats, dominate there.

### Infrared in 8 or 16 bits

Same 20 x 15 mm area of frame 1 at 2400 dpi, infrared pass in 8 bits
(Epson Scan 2, plenka's default) and in 16 bits (VueScan), cleaned by
plenka: infrared noise 0.0062 vs 0.0060, defect masks of 16,160 vs
15,848 px finding the same specks and hairs; the differences are edge
pixels, as between any two scans. The infrared noise is well above the
8-bit step, so 16 bits does not help; plenka keeps 8 (`--ir-depth 16`
is there).

### Rendering

Frame 1 (2400 dpi), VueScan's final TIFF against plenka's positive:

| | mean lightness | mean saturation |
|---|---|---|
| VueScan | 0.55 | 0.42 |
| plenka, white on the brightest highlight | 0.27 | 0.53 |
| plenka, automatic exposure + shoulder (now the default) | 0.43 | 0.54 |

Hues are close; the difference is the tone curve.

## Practical notes

- VueScan and plenka cannot use the scanner at the same time: the second
  one gets "Device or resource busy" (VueScan: "No scanner found").
- After VueScan quits, the V850 has stopped answering once (60 s timeouts)
  until it was switched off and on. plenka now cancels a pending transfer
  and resets the USB port when it opens the scanner.
- VueScan's settings live in
  `~/.var/app/com.hamrick.VueScan/.vuescan/vuescan.ini`; only values that
  differ from the defaults are saved. Keys are the labels without spaces
  (`RGB exposure` → `RGBExposure`), sections per scanner and mode
  (`[Input-PerfectionV850-Transparency]`). Its log, `vuescan.log`, lists
  the device it found and why it could not open it.

## How these were obtained

USB traffic recorded with `tshark -i usbmon5` while VueScan scanned. To
test settings one at a time, VueScan was driven from a script on KDE
Wayland: `ydotool` for keys and clicks (flat pointer acceleration on its
virtual device, separate press and release), KWin scripts over D-Bus to
focus the window and read its position, `spectacle -a` to capture the
window. The option list comes from the strings in the VueScan binary.
