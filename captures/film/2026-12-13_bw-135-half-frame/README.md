# B&W negative, 135 half frame: one strip of twelve frames

## Film

- **Stock:** black and white negative, not recorded.
- **Format:** 135 (35 mm), half frame (18 x 24 mm). The frames lie
  across the strip, so twelve of them fit on one strip of the 35 mm
  holder, at a pitch of about 19 mm.
- **Subjects:** holiday house and garden in summer: people reading in
  armchairs and sofas (white clothes, white leather, bright windows),
  apples on a table, washing on a line, a cow in a field at dusk.
- **Holder:** the V850's 35 mm strip holder, left slot, in area 1
  (`--source holder`).
  - The film was loaded **emulsion side up**: it needs `--mirror` (the
    "ARGENTINA" T-shirt on frame 1 reads backwards without it).
- **Film base:** 0.81 transmission (D 0.09).
- **Infrared:** silver film blocks infrared, so no `--ice`; dust is
  removed with `--dust`.

| Strip | Area (mm) |
|---|---|
| 1 | `2.0,19.1,27.2,226.3` |

| Frame | Area (mm) |
|---|---|
| 1 | `2.0,19.1,27.2,19.3` |
| 2 | `2.0,37.8,27.2,19.6` |
| 3 | `2.0,56.6,27.2,19.8` |
| 4 | `2.0,75.9,27.2,19.3` |
| 5 | `2.0,95.0,27.2,19.3` |
| 6 | `2.0,113.5,27.2,19.6` |
| 7 | `2.0,132.6,27.2,19.6` |
| 8 | `2.0,151.9,27.2,19.3` |
| 9 | `2.0,170.7,27.2,19.6` |
| 10 | `2.0,189.7,27.2,19.6` |
| 11 | `2.0,209.0,27.2,19.6` |
| 12 | `2.0,227.6,27.2,17.8` |

## Scan

2026-12-13 15:15–15:25, escil 66b6b14 plus the strip-median frame width
fix in `filmscan/src/frames.rs` (see below).

```sh
escil scan-frames --film bw --mode gray --dry-run -o roll1   # detection check
escil scan-frames --film bw --mode gray -r 3200 --convert --dust -o roll1
```

- **Preview:** 100 dpi, gray 16-bit, linear.
- **Frames:** 3200 dpi, gray 16-bit, linear (raw transmission),
  3424 x 2240–2464 px.
- **Time:** 45 s per frame, 9 min for the twelve.

## Converting again

```sh
escil convert roll1-??.tiff --dust --mirror --rotate 90 -o out/
```

- **Orientation:** all frames are portraits shot with the camera held
  normally (a half-frame camera's natural format). In the scan the top
  is on the right; after `--mirror` it is on the left, so `--rotate 90`.
- **Exposure:** the positives in `derived/` were made with
  `--exposure 2.5`: the auto exposure of then gave +3.49 stops, and the
  high-key interiors (frames 1, 2) lost the texture of white clothes and
  leather (40% of their pixels above 0.95). The auto exposure now limits
  the highlights and gives +2.49 by itself.

The current escil prints for the roll:

```text
film base 0.813 (D 0.090), density above base: black 0.241, white 1.566 (range 1.32, 7.3 stops at gamma 0.60)
exposure +2.49 stops (auto), shoulder at 0.6
```

**Dust:** 1–6 specks removed per frame.

## Files

<!-- desc
roll1-preview.tiff: preview of area 1, 100 dpi gray 16-bit linear
roll1-preview-frames.tiff: preview with the detected strips (gray) and frames (white)
roll1-??.tiff: frame scan, 3200 dpi linear gray: **the sample to keep**
derived/roll1-??-positive.jpg: positive, JPEG quality 92, gray, from the command above
derived/contact-escil-66b6b14.png: contact sheet of the 12 positives
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `plenka.toml` | 100 B |  |  |
| `roll1-01.tiff` | 11.0 MB | 3424 x 2432, gray 16-bit, 3200 dpi | frame scan, 3200 dpi linear gray: **the sample to keep** |
| `roll1-02.tiff` | 11.2 MB | 3424 x 2464, gray 16-bit, 3200 dpi | frame scan, 3200 dpi linear gray: **the sample to keep** |
| `roll1-03.tiff` | 11.7 MB | 3424 x 2495, gray 16-bit, 3200 dpi | frame scan, 3200 dpi linear gray: **the sample to keep** |
| `roll1-04.tiff` | 12.2 MB | 3424 x 2432, gray 16-bit, 3200 dpi | frame scan, 3200 dpi linear gray: **the sample to keep** |
| `roll1-05.tiff` | 11.5 MB | 3424 x 2432, gray 16-bit, 3200 dpi | frame scan, 3200 dpi linear gray: **the sample to keep** |
| `roll1-06.tiff` | 12.5 MB | 3424 x 2464, gray 16-bit, 3200 dpi | frame scan, 3200 dpi linear gray: **the sample to keep** |
| `roll1-07.tiff` | 12.2 MB | 3424 x 2464, gray 16-bit, 3200 dpi | frame scan, 3200 dpi linear gray: **the sample to keep** |
| `roll1-08.tiff` | 11.7 MB | 3424 x 2432, gray 16-bit, 3200 dpi | frame scan, 3200 dpi linear gray: **the sample to keep** |
| `roll1-09.tiff` | 12.3 MB | 3424 x 2464, gray 16-bit, 3200 dpi | frame scan, 3200 dpi linear gray: **the sample to keep** |
| `roll1-10.tiff` | 11.8 MB | 3424 x 2464, gray 16-bit, 3200 dpi | frame scan, 3200 dpi linear gray: **the sample to keep** |
| `roll1-11.tiff` | 11.8 MB | 3424 x 2464, gray 16-bit, 3200 dpi | frame scan, 3200 dpi linear gray: **the sample to keep** |
| `roll1-12.tiff` | 10.5 MB | 3424 x 2240, gray 16-bit, 3200 dpi | frame scan, 3200 dpi linear gray: **the sample to keep** |
| `roll1-preview-frames.tiff` | 132.9 KB | 590 x 969, gray 8-bit, 100 dpi | preview with the detected strips (gray) and frames (white) |
| `roll1-preview.tiff` | 763.1 KB | 590 x 969, gray 16-bit, 100 dpi | preview of area 1, 100 dpi gray 16-bit linear |
| `derived/contact-escil-66b6b14.png` | 755.5 KB | 1836 x 852, gray 8-bit PNG | contact sheet of the 12 positives |
| `derived/roll1-01-positive.jpg` | 757.1 KB |  | positive, JPEG quality 92, gray, from the command above |
| `derived/roll1-02-positive.jpg` | 870.1 KB |  | positive, JPEG quality 92, gray, from the command above |
| `derived/roll1-03-positive.jpg` | 810.8 KB |  | positive, JPEG quality 92, gray, from the command above |
| `derived/roll1-04-positive.jpg` | 1.0 MB |  | positive, JPEG quality 92, gray, from the command above |
| `derived/roll1-05-positive.jpg` | 769.6 KB |  | positive, JPEG quality 92, gray, from the command above |
| `derived/roll1-06-positive.jpg` | 1.2 MB |  | positive, JPEG quality 92, gray, from the command above |
| `derived/roll1-07-positive.jpg` | 1.1 MB |  | positive, JPEG quality 92, gray, from the command above |
| `derived/roll1-08-positive.jpg` | 814.1 KB |  | positive, JPEG quality 92, gray, from the command above |
| `derived/roll1-09-positive.jpg` | 1011.5 KB |  | positive, JPEG quality 92, gray, from the command above |
| `derived/roll1-10-positive.jpg` | 859.5 KB |  | positive, JPEG quality 92, gray, from the command above |
| `derived/roll1-11-positive.jpg` | 771.7 KB |  | positive, JPEG quality 92, gray, from the command above |
| `derived/roll1-12-positive.jpg` | 668.8 KB |  | positive, JPEG quality 92, gray, from the command above |
<!-- /files -->

## What was learned

- **Half frames are detected** along the strip with no setting changed,
  but frames 3, 8 and 12 were first cut at 20.6, 22.4 and 10.2 mm across
  instead of 27.2: their edge is as light as the film base (bright
  window, white wall), and the per-frame column trim took it for
  rebate. Fixed: when a strip has 3 frames or more, all take the
  strip's median left and right edges. Previews of the other rolls give
  the same frames as before.
- **Auto exposure overexposed high-key frames:** putting the roll's
  log-average at 18% gray was too bright for a roll of white interiors;
  about one stop less is right here. Fixed: the auto exposure now keeps
  the brightest 5% of the pixels below 1.35 times the white point (94%
  after the shoulder). It gives +2.49 here, and takes 0.5 stop off the
  sunlit Ektar roll, 0.1 off Portra 160; the other rolls are unchanged.
