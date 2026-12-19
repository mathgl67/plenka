# B&W negative, 120, 6x7: two frames

## Film

- **Format:** black and white negative, 120 roll film, 6x7 frames.
  The detected frames measure 58.4 x 72.6–73.2 mm.
- **Stock:** not recorded. Film base transmission ≈ 0.88 (fairly clear
  base).
- **Strip:** two frames, in the right slot of the 120 holder.
  - Strip: `45.5,32.8,58.4,201.2` mm.
  - Frame 1: `45.5,36.1,58.4,72.6`.
  - Frame 2: `45.5,112.5,58.4,73.2`.
- **Same strip elsewhere:** this strip, untouched, is also the subject of
  [tests/2026-12-12_focus-and-areas](../../tests/2026-12-12_focus-and-areas/).
- **Infrared:** silver film blocks infrared too, so Digital ICE cannot
  work on it; dust is removed with `--dust` instead.

## Scans

Two scan runs of the same strip, without touching it in between (the
previews differ by 0.5% RMS, which is noise).

**roll1**, 2026-12-12 23:12. escil 190f48a (first `scan-frames`), debug
build:

```sh
escil scan-frames -r 2400 --mode gray --prefix captures/roll1
# today:
escil scan-frames --film bw -r 2400 --mode gray -o roll1
```

**roll2**, 2026-12-12 23:21. escil 35bb242 (`scan-frames --invert`):

```sh
escil scan-frames -r 2400 --mode gray --invert --rotate 180 --prefix captures/roll2
# today:
escil scan-frames --film bw -r 2400 --mode gray --convert --rotate 180 -o roll2
```

Both runs share the same settings:
- Preview: 100 dpi, gray 16-bit, linear, film type positive.
- Frames: 2400 dpi, gray 16-bit, linear (raw transmission).
- Frame margin: 1 mm outside the detected frame.

## Converting again

```sh
escil convert roll2-01.tiff roll2-02.tiff --rotate 180,90 --dust -o out/
```

- **Orientation:** frame 1 is a portrait (a hiker; it needs 180°), frame 2
  a landscape (grass and a rock in front of mountains; it needs 90°).
  The film was loaded emulsion side down: no `--mirror`.
- **Roll analysis (current escil, roll2):** film base 0.895, density
  range 0.77 (4.3 stops at film gamma 0.6), auto exposure −0.13 stops.

## Files

<!-- desc
roll1-preview.tiff: preview of the whole area 1 (100 dpi, linear), run roll1
roll1-preview-frames.tiff: preview with the detected strip (gray) and frames (white)
roll2-preview.tiff: preview, run roll2
roll2-preview-frames.tiff: preview with the detected strip and frames, run roll2
roll?-0?.tiff: frame scan, raw linear transmission: **the sample to keep**
derived/roll1-01-positive.tiff: `escil invert roll1-01.tiff --rotate 180` (bd09a66, per frame, first B&W conversion, no ICC)
derived/roll1-02-positive.tiff: `escil invert roll1-02.tiff --rotate 90` (bd09a66)
derived/roll2-0?-positive.tiff: written by the roll2 `scan-frames --invert --rotate 180` (35bb242, no ICC)
derived/roll2-01-clean.tiff: `escil dust roll2-01-positive.tiff -o roll2-01-clean.tiff --mask roll2-01-mask.tiff` (98df6d3)
derived/roll2-01-mask.tiff: what the dust removal filled (white), same command
derived/roll2-02-clean.tiff: frame 2 positive after dust removal, from the dust tuning runs (98df6d3)
derived/roll1-0?-view.png: quick look at the negative (negated, auto-levelled, ImageMagick), before any conversion existed
derived/roll1-view.png: both quick looks side by side
derived/roll1-positives.png: the two roll1 positives, 12%
derived/roll2-positives.png: the two roll2 positives, 12%
derived/roll2-0?-maskview.png: positive at 12% with the dust removal's filled pixels in red
derived/hiker-dust.png: crop of frame 1: positive, after dust removal, mask
derived/sky-dust.png: crop of frame 1's sky: positive, after dust removal
derived/contact-escil-5944908.png: both frames as converted by escil 5944908 (2026-12-13) with the command above
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `roll1-01.tiff` | 59.2 MB | 5496 x 7104, gray 16-bit, 2400 dpi | frame scan, raw linear transmission: **the sample to keep** |
| `roll1-02.tiff` | 57.4 MB | 5496 x 6912, gray 16-bit, 2400 dpi | frame scan, raw linear transmission: **the sample to keep** |
| `roll1-preview-frames.tiff` | 163.6 KB | 590 x 969, gray 8-bit, 100 dpi | preview with the detected strip (gray) and frames (white) |
| `roll1-preview.tiff` | 508.4 KB | 590 x 969, gray 16-bit, 100 dpi | preview of the whole area 1 (100 dpi, linear), run roll1 |
| `roll2-01.tiff` | 58.1 MB | 5496 x 6864, gray 16-bit, 2400 dpi | frame scan, raw linear transmission: **the sample to keep** |
| `roll2-02.tiff` | 57.3 MB | 5496 x 6912, gray 16-bit, 2400 dpi | frame scan, raw linear transmission: **the sample to keep** |
| `roll2-preview-frames.tiff` | 162.4 KB | 590 x 969, gray 8-bit, 100 dpi | preview with the detected strip and frames, run roll2 |
| `roll2-preview.tiff` | 511.3 KB | 590 x 969, gray 16-bit, 100 dpi | preview, run roll2 |
| `derived/contact-escil-5944908.png` | 1.0 MB | 2400 x 1200, RGB 8-bit PNG | both frames as converted by escil 5944908 (2026-12-13) with the command above |
| `derived/hiker-dust.png` | 176.7 KB | 1620 x 660, gray 8-bit PNG | crop of frame 1: positive, after dust removal, mask |
| `derived/roll1-01-positive.tiff` | 60.4 MB | 5496 x 7104, gray 16-bit, 2400 dpi | `escil invert roll1-01.tiff --rotate 180` (bd09a66, per frame, first B&W conversion, no ICC) |
| `derived/roll1-01-view.png` | 172.8 KB | 550 x 710, gray 8-bit PNG | quick look at the negative (negated, auto-levelled, ImageMagick), before any conversion existed |
| `derived/roll1-02-positive.tiff` | 56.2 MB | 6912 x 5496, gray 16-bit, 2400 dpi | `escil invert roll1-02.tiff --rotate 90` (bd09a66) |
| `derived/roll1-02-view.png` | 172.8 KB | 550 x 691, gray 8-bit PNG | quick look at the negative (negated, auto-levelled, ImageMagick), before any conversion existed |
| `derived/roll1-positives.png` | 583.4 KB | 1489 x 852, gray 8-bit PNG | the two roll1 positives, 12% |
| `derived/roll1-view.png` | 353.1 KB | 1100 x 710, gray 8-bit PNG | both quick looks side by side |
| `derived/roll2-01-clean.tiff` | 58.3 MB | 5496 x 6864, gray 16-bit, 2400 dpi | `escil dust roll2-01-positive.tiff -o roll2-01-clean.tiff --mask roll2-01-mask.tiff` (98df6d3) |
| `derived/roll2-01-mask.tiff` | 43.0 KB | 5496 x 6864, gray 8-bit, 2400 dpi | what the dust removal filled (white), same command |
| `derived/roll2-01-maskview.png` | 445.7 KB | 660 x 824, RGB 8-bit PNG | positive at 12% with the dust removal's filled pixels in red |
| `derived/roll2-01-positive.tiff` | 58.3 MB | 5496 x 6864, gray 16-bit, 2400 dpi | written by the roll2 `scan-frames --invert --rotate 180` (35bb242, no ICC) |
| `derived/roll2-02-clean.tiff` | 56.1 MB | 6912 x 5496, gray 16-bit, 2400 dpi | frame 2 positive after dust removal, from the dust tuning runs (98df6d3) |
| `derived/roll2-02-maskview.png` | 395.2 KB | 829 x 660, RGB 8-bit PNG | positive at 12% with the dust removal's filled pixels in red |
| `derived/roll2-02-positive.tiff` | 56.2 MB | 6912 x 5496, gray 16-bit, 2400 dpi | written by the roll2 `scan-frames --invert --rotate 180` (35bb242, no ICC) |
| `derived/roll2-positives.png` | 596.1 KB | 1320 x 829, gray 8-bit PNG | the two roll2 positives, 12% |
| `derived/sky-dust.png` | 160.0 KB | 1440 x 540, gray 8-bit PNG | crop of frame 1's sky: positive, after dust removal |
<!-- /files -->

## What was learned

- **Frame detection:**
  - Strips are runs of lit columns in the opaque holder.
  - Frames are rows that are neither uniform film base nor open holder.
  - The film base is estimated on stable plateaus only (ecf75c3, made on
    this strip).
- **B&W conversion:** works in density above the film base. The black
  and white points come from density percentiles over the frame's
  centre, and the film contrast (`--film-gamma` 0.6) gives the scene
  luminance.
- **Dust:**
  - Specks are bright on the positive.
  - Detection is a top-hat, kept only where the speck stands out from a
    uniform surrounding.
  - Shape test: anything longer than `--dust-size` (hairs, scratches,
    image detail) is left alone.
  - `hiker-dust.png` and `sky-dust.png` show it.
  - On roll2 frame 2 the current version (2026-12-13) removes 219 specks
    (17,034 px) and leaves 22 larger marks and 96 on texture alone.
