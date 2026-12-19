# First infrared (Digital ICE) scan: Ektar frame 1 at 600 dpi

## Film

Frame 1 of the Kodak Ektar 100 strip in
[film/2026-12-12_ektar-100-645](../../film/2026-12-12_ektar-100-645/),
left slot of the 120 holder, before its `scan-frames` run.

## Scans

2026-12-12 23:34–23:43, escil work in progress toward 10b4106 (Digital
ICE on ESC/I, ported from Epson Scan 2's ScanForFilmICE).

```sh
# preview, film type positive (raw), color
# (the exact command was not recorded; it produced c645-preview.tiff and c645-frames.tiff)
escil scan --source tpu -r 100 --depth 16 --linear --film negative -o captures/c645-preview-neg.tiff
escil scan --source tpu -r 600 --depth 16 --linear --film negative \
  --area 2.3,35.3,59.2,44.2 --ice -o captures/c645-f1-ice600.tiff
# today:
escil scan --source holder -r 600 --depth 16 --film color --area 2.3,35.3,59.2,44.2 --ice -o c645-f1-ice600.tiff
```

- **Film type:** `--film negative` in `scan` then meant film type
  negative, the per-channel exposure, as `--film color` does today.
- **Infrared:**
  - The infrared pass is 8-bit, written as `c645-f1-ice600-ir.tiff`.
  - The RGB pass of the ICE sequence used option 0x04, as Epson Scan
    does. VueScan uses 0x01; that changes nothing (see
    [tests/2026-12-13_vuescan-settings](../2026-12-13_vuescan-settings/)).

## Conversions

```sh
escil invert c645-f1-ice600.tiff --black 0.001,0.002,0.0028 --rotate 180 -o c645-f1-pos-noice.tiff
ESCIL_ICE_MASK=ice-mask.tiff escil invert c645-f1-ice600.tiff --ir c645-f1-ice600-ir.tiff \
  --black 0.0009,0.0017,0.0025 --rotate 180 -o c645-f1-pos.tiff
# today the -ir.tiff is found by name:
ESCIL_ICE_MASK=ice-mask.tiff escil convert c645-f1-ice600.tiff --black 0.0008,0.0016,0.0023 --rotate 180 -o c645-f1-pos.tiff
```

## Files

<!-- desc
c645-preview.tiff: preview of area 1, RGB 16-bit linear, 100 dpi, film type positive (raw)
c645-preview.png: the same, viewable
c645-preview-neg.tiff: same preview with film type negative (per-channel exposure), to compare the two
c645-frames.tiff: frame detection on the preview (strip gray, frames white)
c645-frames.png: the same, viewable
c645-f1-ice600.tiff: frame 1, 600 dpi, RGB 16-bit linear, film type negative: the RGB pass of the ICE sequence
c645-f1-ice600-ir.tiff: its infrared pass, 8-bit
c645-f1-rgb-ir.png: RGB (auto-levelled) and infrared side by side, 50%
c645-f1-pos-noice.tiff: positive without infrared cleaning (old renderer, no ICC)
c645-f1-pos.tiff: positive with infrared cleaning (old renderer, no ICC)
c645-f1-pos.png: the cleaned positive, viewable
ice-mask.tiff: the defect mask found in the infrared (white = repaired), dumped with ESCIL_ICE_MASK
ice-mask.png: the mask at 50%
ice-crop.png: crop: without cleaning / with cleaning / infrared
blob.png: crop x2: RGB / infrared / mask, used to tune the detection (holder edges, crosstalk)
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `blob.png` | 231.9 KB | 1800 x 440, RGB 8-bit PNG | crop x2: RGB / infrared / mask, used to tune the detection (holder edges, crosstalk) |
| `c645-f1-ice600-ir.tiff` | 636.1 KB | 1398 x 1044, gray 8-bit, 600 dpi | its infrared pass, 8-bit |
| `c645-f1-ice600.tiff` | 6.9 MB | 1398 x 1044, RGB 16-bit, 600 dpi | frame 1, 600 dpi, RGB 16-bit linear, film type negative: the RGB pass of the ICE sequence |
| `c645-f1-pos-noice.tiff` | 6.9 MB | 1398 x 1044, RGB 16-bit, 600 dpi | positive without infrared cleaning (old renderer, no ICC) |
| `c645-f1-pos.png` | 968.0 KB | 839 x 626, RGB 8-bit PNG | the cleaned positive, viewable |
| `c645-f1-pos.tiff` | 7.0 MB | 1398 x 1044, RGB 16-bit, 600 dpi | positive with infrared cleaning (old renderer, no ICC) |
| `c645-f1-rgb-ir.png` | 881.6 KB | 1398 x 522, RGB 8-bit PNG | RGB (auto-levelled) and infrared side by side, 50% |
| `c645-frames.png` | 74.2 KB | 413 x 678, gray 8-bit PNG | the same, viewable |
| `c645-frames.tiff` | 146.0 KB | 590 x 969, gray 8-bit, 100 dpi | frame detection on the preview (strip gray, frames white) |
| `c645-preview-neg.tiff` | 1.4 MB | 590 x 969, RGB 16-bit, 100 dpi | same preview with film type negative (per-channel exposure), to compare the two |
| `c645-preview.png` | 426.4 KB | 590 x 969, RGB 8-bit PNG | the same, viewable |
| `c645-preview.tiff` | 1.3 MB | 590 x 969, RGB 16-bit, 100 dpi | preview of area 1, RGB 16-bit linear, 100 dpi, film type positive (raw) |
| `ice-crop.png` | 1.0 MB | 1470 x 525, RGB 8-bit PNG | crop: without cleaning / with cleaning / infrared |
| `ice-mask.png` | 20.7 KB | 699 x 522, gray 8-bit PNG | the mask at 50% |
| `ice-mask.tiff` | 9.6 KB | 1398 x 1044, gray 8-bit, 600 dpi | the defect mask found in the infrared (white = repaired), dumped with ESCIL_ICE_MASK |
<!-- /files -->

## What was learned

- **Dyes and infrared:** color dyes are nearly transparent to infrared;
  dust, hairs and scratches are not. A drop in infrared therefore marks a
  defect.
- **The infrared is not clean, though:**
  - It carries some of the visible density (crosstalk), which is
    compensated per density.
  - The opaque holder must be kept out of the statistics.
- **Detection:** relative to the local infrared background, with a noise
  estimated from the residual.
- **Repair:** inpainting from the outside of each defect, in all three
  channels.
