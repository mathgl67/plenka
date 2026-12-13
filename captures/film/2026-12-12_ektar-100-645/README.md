# Kodak Ektar 100, 120, 6x4.5: four frames

## Film

- **Stock:** Kodak Ektar 100, color negative. Named so by the user's
  VueScan folder; spelled "extar-100" there.
- **Format:** 120, 6x4.5. Frames 59.2 x 44.5 mm, landscape across the
  strip.
- **Subjects:** an autumn park in low sun.
  - Frame 1: trees, backlit sky.
  - Frame 2: a person by a tree, a pond.
  - Frames 3 and 4: rocks and a grotto by water, strongly backlit.
- **Position:** one strip of four frames in the left slot of the 120
  holder, emulsion side down (no mirror needed).

| | Area (mm) |
|---|---|
| Strip | `2.3,16.5,59.2,223.3` |
| Frame 1 | `2.3,35.3,59.2,44.5` |
| Frame 2 | `2.3,84.3,59.2,44.5` |
| Frame 3 | `2.3,131.6,59.2,44.7` |
| Frame 4 | `2.3,181.6,59.2,44.5` |

- **Black level:** the opaque holder reads R 0.0008, G 0.0016, B 0.0023
  (scanner black level, measured on the preview).
- **Same strip elsewhere:** in
  [tests/2026-12-12_ice-first-frame](../../tests/2026-12-12_ice-first-frame/)
  (frame 1 at 600 dpi), the noise and settings tests, and VueScan's scans
  in [vuescan/ektar-100-645](../../vuescan/ektar-100-645/).

## Scan

2026-12-12 23:45–23:54. escil 10b4106 (first color negatives and Digital
ICE), release build. A dry run with `--dry-run` came first.

```sh
escil scan-frames --film color-negative --ice --invert --rotate 180 -r 2400 --prefix captures/ektar
# today:
escil scan-frames --film color --ice --convert --rotate 180 -r 2400 -o ektar
```

- **Preview:** 100 dpi, RGB 16-bit, linear, film type negative.
- **Frames:** 2400 dpi, RGB 16-bit, linear, film type negative. The
  scanner exposes each channel for the orange mask.
- **Digital ICE:** a second, infrared pass for each frame, 8-bit,
  same geometry: `ektar-NN-ir.tiff`.
- **Time:** about 2 min 20 s per frame with infrared.

## Converting again

```sh
escil convert ektar-0?.tiff --black 0.0008,0.0016,0.0023 --rotate 180 -o out/
```

The infrared passes are found by name. The current escil prints for the
roll (the exposure was +2.27 before the highlight limit of the auto
exposure; the rest is as in 5944908):

```text
R: film base 0.500 (D 0.301), density above base: black 0.044, white 1.343 (range 1.30, 9.4 stops at gamma 0.46)
G: film base 0.545 (D 0.264), density above base: black 0.051, white 1.831 (range 1.78, 9.9 stops at gamma 0.60)
B: film base 0.587 (D 0.231), density above base: black 0.160, white 2.399 (range 2.24, 9.8 stops at gamma 0.76)
contrast for neutral midtones: R 0.46, G 0.60, B 0.76 (2% of pixels near gray)
exposure +1.49 stops (auto), shoulder at 0.6
infrared cleaning: 0.47%, 0.35%, 0.25%, 0.21% of the pixels repaired (frames 1-4)
```

## Files

<!-- desc
ektar-preview.tiff: preview of area 1, 100 dpi RGB 16-bit linear, film type negative
ektar-preview-frames.tiff: preview with the detected strip (gray) and frames (white)
ektar-0?.tiff: frame scan, linear RGB: **the sample to keep**
ektar-0?-ir.tiff: infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan**
derived/ektar-0?-positive.tiff: written by the `scan-frames --invert` above (10b4106): per frame, white on the brightest highlight, no auto exposure, no ICC
derived/ektar-0?-auto.tiff: `escil invert ektar-NN.tiff --ir ektar-NN-ir.tiff --black 0.0008,0.0016,0.0023 --rotate 180` (c7767f7, first auto exposure + shoulder, per frame)
derived/ektar-contact.png: the four `-positive` frames (10b4106)
derived/ektar-auto-contact.png: the four `-auto` frames (c7767f7)
derived/ektar-roll-contact.png: first conversion as one roll, shared base, balance and exposure (84e1b2f)
derived/ektar-ice-crop.png: crop of frame 4: without / with infrared cleaning
derived/ektar-neutral-mids.png: roll before / after neutral midtones (8c01d1f): nearly unchanged, only 2% of the pixels are near gray
derived/sky-patches.png: frame 4's sky, VueScan raw vs escil scan: the violet sky is the blue channel near the scanner's floor, in every software
derived/vuescan-raw-thumbs.png: thumbnails of VueScan's four raw scans of this strip
derived/vs-final.png: frame 1, VueScan's final TIFF (vuescan/ektar-100-645/tif0001.tif), 640 px
derived/ours-final.png: frame 1, escil 10b4106 positive, same crop
derived/auto-final.png: frame 1, escil c7767f7 (auto exposure + shoulder), same crop
derived/ours-vs-vuescan.png: ours-final / vs-final side by side
derived/three-way.png: ours-final / auto-final / vs-final
derived/contact-escil-5944908.png: the four frames as converted by escil 5944908 (2026-12-13) with the command above
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `ektar-01-ir.tiff` | 22.4 MB | 5592 x 4200, gray 8-bit, 2400 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `ektar-01.tiff` | 134.4 MB | 5592 x 4200, RGB 16-bit, 2400 dpi | frame scan, linear RGB: **the sample to keep** |
| `ektar-02-ir.tiff` | 22.4 MB | 5592 x 4200, gray 8-bit, 2400 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `ektar-02.tiff` | 134.4 MB | 5592 x 4200, RGB 16-bit, 2400 dpi | frame scan, linear RGB: **the sample to keep** |
| `ektar-03-ir.tiff` | 22.5 MB | 5592 x 4223, gray 8-bit, 2400 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `ektar-03.tiff` | 135.1 MB | 5592 x 4223, RGB 16-bit, 2400 dpi | frame scan, linear RGB: **the sample to keep** |
| `ektar-04-ir.tiff` | 22.4 MB | 5592 x 4200, gray 8-bit, 2400 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `ektar-04.tiff` | 134.4 MB | 5592 x 4200, RGB 16-bit, 2400 dpi | frame scan, linear RGB: **the sample to keep** |
| `ektar-preview-frames.tiff` | 558.5 KB | 590 x 969, gray 8-bit, 100 dpi | preview with the detected strip (gray) and frames (white) |
| `ektar-preview.tiff` | 3.3 MB | 590 x 969, RGB 16-bit, 100 dpi | preview of area 1, 100 dpi RGB 16-bit linear, film type negative |
| `derived/auto-final.png` | 682.7 KB | 640 x 473, RGB 8-bit PNG | frame 1, escil c7767f7 (auto exposure + shoulder), same crop |
| `derived/contact-escil-5944908.png` | 1.9 MB | 2400 x 600, RGB 8-bit PNG | the four frames as converted by escil 5944908 (2026-12-13) with the command above |
| `derived/ektar-01-auto.tiff` | 134.4 MB | 5592 x 4200, RGB 16-bit, 2400 dpi | `escil invert ektar-NN.tiff --ir ektar-NN-ir.tiff --black 0.0008,0.0016,0.0023 --rotate 180` (c7767f7, first auto exposure + shoulder, per frame) |
| `derived/ektar-01-positive.tiff` | 134.4 MB | 5592 x 4200, RGB 16-bit, 2400 dpi | written by the `scan-frames --invert` above (10b4106): per frame, white on the brightest highlight, no auto exposure, no ICC |
| `derived/ektar-02-auto.tiff` | 134.4 MB | 5592 x 4200, RGB 16-bit, 2400 dpi | `escil invert ektar-NN.tiff --ir ektar-NN-ir.tiff --black 0.0008,0.0016,0.0023 --rotate 180` (c7767f7, first auto exposure + shoulder, per frame) |
| `derived/ektar-02-positive.tiff` | 134.4 MB | 5592 x 4200, RGB 16-bit, 2400 dpi | written by the `scan-frames --invert` above (10b4106): per frame, white on the brightest highlight, no auto exposure, no ICC |
| `derived/ektar-03-auto.tiff` | 135.1 MB | 5592 x 4223, RGB 16-bit, 2400 dpi | `escil invert ektar-NN.tiff --ir ektar-NN-ir.tiff --black 0.0008,0.0016,0.0023 --rotate 180` (c7767f7, first auto exposure + shoulder, per frame) |
| `derived/ektar-03-positive.tiff` | 135.1 MB | 5592 x 4223, RGB 16-bit, 2400 dpi | written by the `scan-frames --invert` above (10b4106): per frame, white on the brightest highlight, no auto exposure, no ICC |
| `derived/ektar-04-auto.tiff` | 134.4 MB | 5592 x 4200, RGB 16-bit, 2400 dpi | `escil invert ektar-NN.tiff --ir ektar-NN-ir.tiff --black 0.0008,0.0016,0.0023 --rotate 180` (c7767f7, first auto exposure + shoulder, per frame) |
| `derived/ektar-04-positive.tiff` | 134.4 MB | 5592 x 4200, RGB 16-bit, 2400 dpi | written by the `scan-frames --invert` above (10b4106): per frame, white on the brightest highlight, no auto exposure, no ICC |
| `derived/ektar-auto-contact.png` | 1.4 MB | 1006 x 758, RGB 8-bit PNG | the four `-auto` frames (c7767f7) |
| `derived/ektar-contact.png` | 1.3 MB | 1006 x 758, RGB 8-bit PNG | the four `-positive` frames (10b4106) |
| `derived/ektar-ice-crop.png` | 729.2 KB | 1400 x 450, RGB 8-bit PNG | crop of frame 4: without / with infrared cleaning |
| `derived/ektar-neutral-mids.png` | 1.9 MB | 1000 x 1068, RGB 8-bit PNG | roll before / after neutral midtones (8c01d1f): nearly unchanged, only 2% of the pixels are near gray |
| `derived/ektar-roll-contact.png` | 1.4 MB | 1006 x 758, RGB 8-bit PNG | first conversion as one roll, shared base, balance and exposure (84e1b2f) |
| `derived/ours-final.png` | 635.7 KB | 640 x 473, RGB 8-bit PNG | frame 1, escil 10b4106 positive, same crop |
| `derived/ours-vs-vuescan.png` | 1.3 MB | 1280 x 473, RGB 8-bit PNG | ours-final / vs-final side by side |
| `derived/sky-patches.png` | 180.7 KB | 400 x 400, RGB 8-bit PNG | frame 4's sky, VueScan raw vs escil scan: the violet sky is the blue channel near the scanner's floor, in every software |
| `derived/three-way.png` | 1.9 MB | 1920 x 473, RGB 8-bit PNG | ours-final / auto-final / vs-final |
| `derived/vs-final.png` | 645.4 KB | 640 x 473, RGB 8-bit PNG | frame 1, VueScan's final TIFF (vuescan/ektar-100-645/tif0001.tif), 640 px |
| `derived/vuescan-raw-thumbs.png` | 1017.1 KB | 1715 x 319, RGB 8-bit PNG | thumbnails of VueScan's four raw scans of this strip |
<!-- /files -->

## What was learned

- **Color conversion:**
  - Per channel: scanner black subtracted, then density above that
    channel's film base.
  - End points come from pixels measurable in all three channels
    (cf24773).
  - One analysis per roll (84e1b2f): one film base, one balance and one
    exposure for the four frames.
- **Violet skies in frames 3 and 4:**
  - The sky is the densest part of the negative. There the blue channel
    sits near the scanner's floor (blue signal-to-noise about 7).
  - VueScan's raw has the same noise at equal pixel size: it is the
    film and the scanner, not the software.
  - See [docs/vuescan.md](../../../docs/vuescan.md).
- **Exposure:**
  - Putting white on the brightest highlight made backlit frames very
    dark (mean lightness 0.27 against VueScan's 0.55).
  - Automatic exposure (log-average at 18% grey) with a highlight
    shoulder gives 0.43 (`three-way.png`).
  - The user found VueScan's version overexposed.
- **Infrared:** cleaning finds 0.2–0.5% of the pixels per frame. The
  crosstalk factor between infrared and visible density is fitted per
  frame (0.70–0.92).
