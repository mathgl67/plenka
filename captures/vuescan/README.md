# VueScan: scans and USB capture

The user scanned the same strips with VueScan 9.8.60 (flatpak
com.hamrick.VueScan, x64) on the same V850, as a reference. Findings
are in [docs/vuescan.md](../../docs/vuescan.md).

VueScan's settings file is
`~/.var/app/com.hamrick.VueScan/.vuescan/vuescan.ini`; it keeps only the
values that differ from the defaults. The values below are what it held
or what the user reported, not a full dump.

## ektar-100-645

The Kodak Ektar 100 strip of
[film/2026-12-12_ektar-100-645](../film/2026-12-12_ektar-100-645/), same
holder and position. Scanned by the user on 2026-12-13 00:11–00:27.

- **Settings:** Transparency, color negative, *Infrared clean* on; the
  user said "the rest seems okay", so mostly defaults.
- **Raw files** (`raw000N.tif`):
  - 3200 dpi, 16-bit, **4 channels: R, G, B and infrared**.
  - Compressed TIFF (Adobe deflate), Make "Epson", Model "PerfectionV850".
  - They hold what the scanner sent, after VueScan's ×3.6 gamma table.
- **Final file** (`tif0001.tif`, first saved as
  `captures/vuescan/2026-12-13-0001.tif`): frame 1, 2400 dpi, RGB 16-bit,
  VueScan's rendering.

## portra-400-645

The Kodak Portra 400 strip of
[film/2026-12-13_portra-400-645](../film/2026-12-13_portra-400-645/),
same holder and position. Scanned by the user on 2026-12-13.

**`auto/`** (11:03–11:13): the four frames.
- Raw files at 3200 dpi, 16-bit RGB+infrared.
- Final TIFFs at 3200 dpi, RGB 16-bit, 7152 x 5312.
- Color balance "Auto levels" (`ColorBalance=6`), white point 1%.

**`neutral/`** (11:20): frame 1 again, Color balance "Neutral"
(`ColorBalance=2`).

What vuescan.ini held after these scans:

| Setting | Value |
|---|---|
| Scan resolution | 800 dpi |
| `RGBExposure` | 3718, i.e. a gain of 3.72 |
| `Rotation` | 2 (180°) |
| `Media` | 2 |
| Film base color (R, G, B) | 259, 158, 96 |
| Film profile | `NegativeVendor=5`, `NegativeBrand=10`, `NegativeType=2` (VueScan's Kodak Portra entry; the exact type was not checked) |
| White points | 312 |

The user found VueScan's rendering overexposed. The comparison is in
`film/2026-12-13_portra-400-645/derived/portra-vs-vuescan.png`.

## usb-capture

`vuescan.pcapng` is a capture of VueScan driving the scanner while it
was steered from a script.
- **Recording:** `tshark -i usbmon5`, 2026-12-13 01:31:49–01:45:02,
  433,696 packets, of which the scanner's 32,448 were kept on 2026-12-31.
  The V850 identified as 04b8:0151.
- **Sequence**, with the Ektar strip in the holder:
  - A preview with *Red/Green/Blue analog gain 2*.
  - A preview with *Number of samples 2*.
  - A scan.
- **Lost capture:** an earlier capture of VueScan scanning the Ektar
  strip (2026-12-13 00:3x) was overwritten by this one.

What it shows, in short:
- **Before the RGB pass:**
  - linear R, G, B `ESC z` gamma tables with gain 3.6 (`RGBExposure`)
    or 2 (analog gain);
  - FS W scanning mode 1, gamma code 0x03, film type 1.
- **Samples:** "Number of samples 2" doubles the FS W vertical
  resolution.
- **Infrared:** the ICE RGB pass uses option 0x01; the infrared pass is
  16-bit with option 0x03.
- **No other command:** no exposure or lamp command beyond those.

`vuescan-options.txt` lists every option label in VueScan's binary
(strings, GUI order). A copy is in `docs/`.

## Files

<!-- desc
ektar-100-645/raw000?.tif: VueScan raw, frame N, 3200 dpi, R G B + infrared, 16-bit, compressed
ektar-100-645/tif0001.tif: VueScan final TIFF of frame 1, 2400 dpi
portra-400-645/auto/raw000?.tif: VueScan raw, frame N, 3200 dpi, R G B + infrared
portra-400-645/auto/2026-12-13-000?.tif: VueScan final TIFF, frame N, auto levels
portra-400-645/neutral/raw0001.tif: VueScan raw, frame 1, neutral balance run
portra-400-645/neutral/2026-12-13-0001.tif: VueScan final TIFF, frame 1, neutral color balance
usb-capture/vuescan.pcapng: usbmon capture of VueScan (open with Wireshark or tshark)
usb-capture/vuescan-options.txt: VueScan option labels from its binary
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `ektar-100-645/raw0001.tif` | 228.4 MB | 7144 x 5310, RGB+IR 16-bit, 3200 dpi | VueScan raw, frame N, 3200 dpi, R G B + infrared, 16-bit, compressed |
| `ektar-100-645/raw0002.tif` | 223.2 MB | 7128 x 5310, RGB+IR 16-bit, 3200 dpi | VueScan raw, frame N, 3200 dpi, R G B + infrared, 16-bit, compressed |
| `ektar-100-645/raw0003.tif` | 215.6 MB | 7136 x 5318, RGB+IR 16-bit, 3200 dpi | VueScan raw, frame N, 3200 dpi, R G B + infrared, 16-bit, compressed |
| `ektar-100-645/raw0004.tif` | 220.1 MB | 7160 x 5310, RGB+IR 16-bit, 3200 dpi | VueScan raw, frame N, 3200 dpi, R G B + infrared, 16-bit, compressed |
| `ektar-100-645/tif0001.tif` | 100.7 MB | 5328 x 3936, RGB 16-bit, 2400 dpi | VueScan final TIFF of frame 1, 2400 dpi |
| `portra-400-645/auto/2026-12-13-0001.tif` | 171.5 MB | 7152 x 5312, RGB 16-bit, 3200 dpi | VueScan final TIFF, frame N, auto levels |
| `portra-400-645/auto/2026-12-13-0002.tif` | 173.5 MB | 7152 x 5312, RGB 16-bit, 3200 dpi | VueScan final TIFF, frame N, auto levels |
| `portra-400-645/auto/2026-12-13-0003.tif` | 171.9 MB | 7152 x 5312, RGB 16-bit, 3200 dpi | VueScan final TIFF, frame N, auto levels |
| `portra-400-645/auto/2026-12-13-0004.tif` | 174.2 MB | 7152 x 5312, RGB 16-bit, 3200 dpi | VueScan final TIFF, frame N, auto levels |
| `portra-400-645/auto/raw0001.tif` | 214.8 MB | 7152 x 5312, RGB+IR 16-bit, 3200 dpi | VueScan raw, frame N, 3200 dpi, R G B + infrared |
| `portra-400-645/auto/raw0002.tif` | 213.8 MB | 7152 x 5312, RGB+IR 16-bit, 3200 dpi | VueScan raw, frame N, 3200 dpi, R G B + infrared |
| `portra-400-645/auto/raw0003.tif` | 219.5 MB | 7152 x 5312, RGB+IR 16-bit, 3200 dpi | VueScan raw, frame N, 3200 dpi, R G B + infrared |
| `portra-400-645/auto/raw0004.tif` | 217.9 MB | 7152 x 5312, RGB+IR 16-bit, 3200 dpi | VueScan raw, frame N, 3200 dpi, R G B + infrared |
| `portra-400-645/neutral/2026-12-13-0001.tif` | 173.8 MB | 7152 x 5312, RGB 16-bit, 3200 dpi | VueScan final TIFF, frame 1, neutral color balance |
| `portra-400-645/neutral/raw0001.tif` | 218.0 MB | 7152 x 5312, RGB+IR 16-bit, 3200 dpi | VueScan raw, frame 1, neutral balance run |
| `usb-capture/vuescan-options.txt` | 4.4 KB |  | VueScan option labels from its binary |
| `usb-capture/vuescan.pcapng` | 139.6 MB |  | usbmon capture of VueScan (open with Wireshark or tshark) |
<!-- /files -->
