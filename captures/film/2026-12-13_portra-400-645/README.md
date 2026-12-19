# Kodak Portra 400, 120, 6x4.5: four frames, emulsion side up

## Film

- **Stock:** Kodak Portra 400, color negative. When loading it the user
  wrote "Portra 400H"; the VueScan folder said "portra-400nc". Both are
  older names of Portra 400, so the exact variant is to confirm.
- **Format:** 120, 6x4.5, frames 59.2 x 44.5–44.7 mm.
- **Subjects:** a waterfront seen from a boat.
  - Frames 1 and 2: landscape views of the shore and boats.
  - Frame 3: a portrait of two people at a ship's rail.
  - Frame 4: a bridge and the shore, portrait.
  - Much sky and sea: many pixels are near gray, which is what showed
    the cast.
- **Position:** one strip of four frames in the left slot of the 120
  holder, **emulsion side up**. The scans are mirror images; convert
  with `--mirror`.

| | Area (mm) |
|---|---|
| Strip | `2.0,16.5,59.2,223.3` |
| Frame 1 | `2.0,23.9,59.2,44.7` |
| Frame 2 | `2.0,74.2,59.2,44.7` |
| Frame 3 | `2.0,123.4,59.2,44.7` |
| Frame 4 | `2.0,173.2,59.2,44.5` |

- **Black level:** R 0.0006, G 0.0013, B 0.0019, measured by
  `scan-frames` on the holder.
- **Film base:** much denser than the Ektar's (R 0.34, G 0.23, B 0.17
  transmission).
- **Same strip in VueScan:** scanned by VueScan right after, in
  [vuescan/portra-400-645](../../vuescan/portra-400-645/).

## Scan

2026-12-13 10:45–10:55. escil d3aee47 (V700/V750 entries added; the
scanning code is that of c4ee71c).

```sh
escil scan-frames --film color-negative --dry-run -p captures/portra     # detection check
escil scan-frames --film color-negative --ice --invert --rotate 180 -p captures/portra
# today:
escil scan-frames --film color --ice --convert --mirror --rotate 0,0,270,270 -o portra
```

- **Settings:** same as the Ektar strip. Preview at 100 dpi; frames at
  2400 dpi, RGB 16-bit, linear, film type negative; infrared 8-bit.
- **Positives of that run:** the conversion used `--rotate 180` for all
  frames and no mirror. They were redone afterwards (see `derived/`).

## Converting again

```sh
escil convert portra-0?.tiff --black 0.0006,0.0013,0.0019 --mirror --rotate 0,0,270,270 -o out/
```

The current escil (5944908) prints for the roll:

```text
R: film base 0.340 (D 0.469), density above base: black 0.032, white 0.821 (range 0.79, 5.1 stops at gamma 0.52)
G: film base 0.233 (D 0.632), density above base: black 0.054, white 1.083 (range 1.03, 5.7 stops at gamma 0.60)
B: film base 0.168 (D 0.774), density above base: black 0.089, white 1.443 (range 1.35, 5.8 stops at gamma 0.78)
contrast for neutral midtones: R 0.52, G 0.60, B 0.78 (34% of pixels near gray)
exposure +0.43 stops (auto), shoulder at 0.6
infrared cleaning: 0.58%, 0.52%, 0.40%, 0.26% of the pixels repaired (frames 1-4)
```

The user preferred a manual correction for the sky and the sea:
`--balance 0.1,-0.15,0`. Neutral midtones alone leave a slight teal.

## Files

<!-- desc
portra-preview.tiff: preview of area 1, 100 dpi RGB 16-bit linear, film type negative
portra-preview-frames.tiff: preview with the detected strip (gray) and frames (white)
portra-0?.tiff: frame scan, linear RGB, mirror image: **the sample to keep**
portra-0?-ir.tiff: infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan**
derived/portra-0?-positive.tiff: `escil invert portra-0?.tiff --black 0.0006,0.0013,0.0019 --mirror --rotate 0,0,270,270 --balance 0.1,-0.15,0` (06c1401, roll analysis, before neutral midtones), sRGB ICC
derived/portra-04-positive.jpg: JPEG copy of the frame 4 positive (made before escil wrote JPEG; carries escil's sRGB profile)
derived/portra-contact.png: the four positives above
derived/portra-vs-vuescan.png: escil positives vs VueScan's final TIFFs (auto levels)
derived/portra-neutral-mids.png: roll without / with neutral midtones (8c01d1f): the green-teal cast in the midtones goes
derived/contact-escil-5944908.png: the four frames as converted by escil 5944908 (2026-12-13) with the command above, no manual balance
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `portra-01-ir.tiff` | 9.4 MB | 5592 x 4223, gray 8-bit, 2400 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra-01.tiff` | 92.7 MB | 5592 x 4223, RGB 16-bit, 2400 dpi | frame scan, linear RGB, mirror image: **the sample to keep** |
| `portra-02-ir.tiff` | 9.3 MB | 5592 x 4223, gray 8-bit, 2400 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra-02.tiff` | 91.7 MB | 5592 x 4223, RGB 16-bit, 2400 dpi | frame scan, linear RGB, mirror image: **the sample to keep** |
| `portra-03-ir.tiff` | 9.3 MB | 5592 x 4223, gray 8-bit, 2400 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra-03.tiff` | 96.4 MB | 5592 x 4223, RGB 16-bit, 2400 dpi | frame scan, linear RGB, mirror image: **the sample to keep** |
| `portra-04-ir.tiff` | 9.1 MB | 5592 x 4200, gray 8-bit, 2400 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra-04.tiff` | 95.8 MB | 5592 x 4200, RGB 16-bit, 2400 dpi | frame scan, linear RGB, mirror image: **the sample to keep** |
| `portra-preview-frames.tiff` | 121.1 KB | 590 x 969, gray 8-bit, 100 dpi | preview with the detected strip (gray) and frames (white) |
| `portra-preview.tiff` | 1.3 MB | 590 x 969, RGB 16-bit, 100 dpi | preview of area 1, 100 dpi RGB 16-bit linear, film type negative |
| `derived/contact-escil-5944908.png` | 1.5 MB | 2400 x 600, RGB 8-bit PNG | the four frames as converted by escil 5944908 (2026-12-13) with the command above, no manual balance |
| `derived/portra-01-positive.tiff` | 106.8 MB | 5592 x 4223, RGB 16-bit, 2400 dpi | `escil invert portra-0?.tiff --black 0.0006,0.0013,0.0019 --mirror --rotate 0,0,270,270 --balance 0.1,-0.15,0` (06c1401, roll analysis, before neutral midtones), sRGB ICC |
| `derived/portra-02-positive.tiff` | 109.3 MB | 5592 x 4223, RGB 16-bit, 2400 dpi | `escil invert portra-0?.tiff --black 0.0006,0.0013,0.0019 --mirror --rotate 0,0,270,270 --balance 0.1,-0.15,0` (06c1401, roll analysis, before neutral midtones), sRGB ICC |
| `derived/portra-03-positive.jpg` | 3.2 MB |  |  |
| `derived/portra-03-positive.tiff` | 111.1 MB | 4223 x 5592, RGB 16-bit, 2400 dpi | `escil invert portra-0?.tiff --black 0.0006,0.0013,0.0019 --mirror --rotate 0,0,270,270 --balance 0.1,-0.15,0` (06c1401, roll analysis, before neutral midtones), sRGB ICC |
| `derived/portra-04-positive.jpg` | 3.6 MB |  | JPEG copy of the frame 4 positive (made before escil wrote JPEG; carries escil's sRGB profile) |
| `derived/portra-04-positive.tiff` | 111.7 MB | 4200 x 5592, RGB 16-bit, 2400 dpi | `escil invert portra-0?.tiff --black 0.0006,0.0013,0.0019 --mirror --rotate 0,0,270,270 --balance 0.1,-0.15,0` (06c1401, roll analysis, before neutral midtones), sRGB ICC |
| `derived/portra-contact.png` | 1.1 MB | 1000 x 907, RGB 8-bit PNG | the four positives above |
| `derived/portra-neutral-mids.png` | 1.2 MB | 1052 x 840, RGB 8-bit PNG | roll without / with neutral midtones (8c01d1f): the green-teal cast in the midtones goes |
| `derived/portra-vs-vuescan.png` | 1.0 MB | 1230 x 820, RGB 8-bit PNG | escil positives vs VueScan's final TIFFs (auto levels) |
<!-- /files -->

## What was learned

- **Mirror:** film scanned emulsion side up gives mirror images (text
  reads backwards on frame 3), hence `--mirror` (06c1401).
- **Per-frame rotation:** frames 3 and 4 are portraits, hence
  `--rotate 0,0,270,270` (285033e).
- **Midtone cast:**
  - Following each channel's density range left a green-teal cast in the
    midtones.
  - Fitting each channel's contrast on near-gray pixels (green 3–60% of
    white, all channels within 0.1 log10) moves R from 0.46 to 0.52; 34%
    of the pixels are near gray.
  - On the Ektar strip only 2% are, and nothing changes there.
- **Compared with VueScan:** its "Auto levels" and 1% white point make
  the Portra brighter and more contrasty; the user judged it overexposed.
  escil keeps its automatic exposure and only fixes color.
- **Tonal range:** much shorter than Ektar's (5–6 stops against 9–10):
  low-contrast scenes on a low-contrast film.
