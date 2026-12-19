# B&W 120, 6x7 (HP5 by its folder name): ten frames, emulsion side up

## Film

- **Stock:** B&W negative, named HP5 by the user's folder (Ilford HP5
  Plus, to confirm). Silver film: no infrared cleaning.
- **Format:** 120, 6x7, frames 59.2 x 69.6–72.4 mm (the scan areas, with
  1 mm of margin).
- **Subjects:** a mountain walk in summer.
  - Frames 1, 3, 5, 7, 8: rock faces, a gorge and forest.
  - Frame 2: a rock and a fallen trunk under trees.
  - Frame 4: trees seen through a rock arch, from inside.
  - Frame 6: two walkers at a summit cross, clouds; frame 10: the cross
    and a walker on the rocks.
  - Frame 9: a valley with water, clouds.
- **Position:** the left slot of the 120 holder, scanned in four
  batches (3 + 3 + 3 + 1 frames), **emulsion side up**: convert with
  `--mirror`.

| | Area (mm) |
|---|---|
| Frame 1 | `2.0,17.0,59.2,71.4` |
| Frame 2 | `2.0,92.7,59.2,71.9` |
| Frame 3 | `2.0,169.9,59.2,69.6` |
| Frame 4 | `2.0,17.0,59.2,70.1` |
| Frame 5 | `2.0,90.9,59.2,72.4` |
| Frame 6 | `2.0,168.1,59.2,71.4` |
| Frame 7 | `2.0,17.0,59.2,72.1` |
| Frame 8 | `2.0,93.2,59.2,72.4` |
| Frame 9 | `2.0,168.9,59.2,70.6` |
| Frame 10 | `1.8,87.1,59.4,72.1` |

The areas are those in each scan's TIFF tags (XPosition, YPosition and
size); `plenka frames` on each batch's preview finds the same.

## Scan

2026-12-14, 09:47–10:30, by plenka of that morning (between 8d8ca8d and
594f3c5; the scans say "plenka 0.1.0"). Four batches: `-preview` for
frames 1–3, `-preview-04`, `-preview-07` and `-preview-10` for the next
ones, as `scan-frames --first next` names them.

- Preview 100 dpi gray 16-bit; frames 2400 dpi, gray 16-bit, linear.

## Positives

`positives/` was exported by plenka-gui at 12:41–12:46 with the roll's
`plenka.toml` (kept in this folder): JPEG, `--resize 1920`, contrast
0.45, `--mirror`, rotation per frame, the contact sheet (3 frames a
row), and per-frame exposure, contrast, shoulder, local tone and two
pictures cropped by hand (frames 5 and 8).

**Orientation** (the user's, in `plenka.toml`; after `--mirror`):

| Frame | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
|---|---|---|---|---|---|---|---|---|---|---|
| `--rotate` | 180 | 270 | 180 | 90 | 180 | 270 | 90 | 180 | 90 | 0 |

The roll mixes all four ways, landscapes turned both left and right:
`--rotate auto` cannot lean on a roll vote here. It is one of the rolls
the ignored test `orientation_on_the_sample_rolls` scores (7 of 10
right, 2026-12-14).

## Files

<!-- desc
*-preview.tiff: preview of the holder for frames 1-3, 100 dpi gray 16-bit linear
*-preview-??.tiff: preview of the holder for the batch from that frame on, 100 dpi gray 16-bit linear
*-preview*-frames.tiff: preview with the detected strip (gray) and frames (white)
*-??.tiff: frame scan, linear gray, mirror image: **the sample to keep**
plenka.toml: the roll's settings, as the interface saved them
.plenka/*: the interface's history of plenka.toml
positives/*-positive.jpg: positive exported by plenka-gui with plenka.toml
positives/*-contact.pdf: contact sheet of the same export
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `2026-12-14_bw_6x7_hp5-01.tiff` | 61.5 MB | 5592 x 6744, gray 16-bit, 2400 dpi | frame scan, linear gray, mirror image: **the sample to keep** |
| `2026-12-14_bw_6x7_hp5-02.tiff` | 58.0 MB | 5592 x 6792, gray 16-bit, 2400 dpi | frame scan, linear gray, mirror image: **the sample to keep** |
| `2026-12-14_bw_6x7_hp5-03.tiff` | 55.8 MB | 5592 x 6575, gray 16-bit, 2400 dpi | frame scan, linear gray, mirror image: **the sample to keep** |
| `2026-12-14_bw_6x7_hp5-04.tiff` | 58.7 MB | 5592 x 6624, gray 16-bit, 2400 dpi | frame scan, linear gray, mirror image: **the sample to keep** |
| `2026-12-14_bw_6x7_hp5-05.tiff` | 62.4 MB | 5592 x 6840, gray 16-bit, 2400 dpi | frame scan, linear gray, mirror image: **the sample to keep** |
| `2026-12-14_bw_6x7_hp5-06.tiff` | 54.7 MB | 5592 x 6744, gray 16-bit, 2400 dpi | frame scan, linear gray, mirror image: **the sample to keep** |
| `2026-12-14_bw_6x7_hp5-07.tiff` | 56.8 MB | 5592 x 6816, gray 16-bit, 2400 dpi | frame scan, linear gray, mirror image: **the sample to keep** |
| `2026-12-14_bw_6x7_hp5-08.tiff` | 57.0 MB | 5592 x 6840, gray 16-bit, 2400 dpi | frame scan, linear gray, mirror image: **the sample to keep** |
| `2026-12-14_bw_6x7_hp5-09.tiff` | 56.2 MB | 5592 x 6671, gray 16-bit, 2400 dpi | frame scan, linear gray, mirror image: **the sample to keep** |
| `2026-12-14_bw_6x7_hp5-10.tiff` | 56.5 MB | 5616 x 6816, gray 16-bit, 2400 dpi | frame scan, linear gray, mirror image: **the sample to keep** |
| `2026-12-14_bw_6x7_hp5-preview-04-frames.tiff` | 182.3 KB | 590 x 969, gray 8-bit, 100 dpi | preview with the detected strip (gray) and frames (white) |
| `2026-12-14_bw_6x7_hp5-preview-04.tiff` | 529.9 KB | 590 x 969, gray 16-bit, 100 dpi | preview of the holder for the batch from that frame on, 100 dpi gray 16-bit linear |
| `2026-12-14_bw_6x7_hp5-preview-07-frames.tiff` | 173.3 KB | 590 x 969, gray 8-bit, 100 dpi | preview with the detected strip (gray) and frames (white) |
| `2026-12-14_bw_6x7_hp5-preview-07.tiff` | 519.5 KB | 590 x 969, gray 16-bit, 100 dpi | preview of the holder for the batch from that frame on, 100 dpi gray 16-bit linear |
| `2026-12-14_bw_6x7_hp5-preview-10-frames.tiff` | 92.3 KB | 590 x 969, gray 8-bit, 100 dpi | preview with the detected strip (gray) and frames (white) |
| `2026-12-14_bw_6x7_hp5-preview-10.tiff` | 307.4 KB | 590 x 969, gray 16-bit, 100 dpi | preview of the holder for the batch from that frame on, 100 dpi gray 16-bit linear |
| `2026-12-14_bw_6x7_hp5-preview-frames.tiff` | 183.2 KB | 590 x 969, gray 8-bit, 100 dpi | preview with the detected strip (gray) and frames (white) |
| `2026-12-14_bw_6x7_hp5-preview.tiff` | 533.4 KB | 590 x 969, gray 16-bit, 100 dpi | preview of the holder for frames 1-3, 100 dpi gray 16-bit linear |
| `plenka.toml` | 598 B |  | the roll's settings, as the interface saved them |
| `.plenka/history/2026-12-14_11-56-59/plenka.toml` | 598 B |  | the interface's history of plenka.toml |
| `.plenka/history/2026-12-14_11-56-59/version.toml` | 77 B |  | the interface's history of plenka.toml |
| `positives/2026-12-14_bw_6x7_hp5-01-positive.jpg` | 994.7 KB |  | positive exported by plenka-gui with plenka.toml |
| `positives/2026-12-14_bw_6x7_hp5-02-positive.jpg` | 860.0 KB |  | positive exported by plenka-gui with plenka.toml |
| `positives/2026-12-14_bw_6x7_hp5-03-positive.jpg` | 819.5 KB |  | positive exported by plenka-gui with plenka.toml |
| `positives/2026-12-14_bw_6x7_hp5-04-positive.jpg` | 814.7 KB |  | positive exported by plenka-gui with plenka.toml |
| `positives/2026-12-14_bw_6x7_hp5-05-positive.jpg` | 968.5 KB |  | positive exported by plenka-gui with plenka.toml |
| `positives/2026-12-14_bw_6x7_hp5-06-positive.jpg` | 601.4 KB |  | positive exported by plenka-gui with plenka.toml |
| `positives/2026-12-14_bw_6x7_hp5-07-positive.jpg` | 714.1 KB |  | positive exported by plenka-gui with plenka.toml |
| `positives/2026-12-14_bw_6x7_hp5-08-positive.jpg` | 749.1 KB |  | positive exported by plenka-gui with plenka.toml |
| `positives/2026-12-14_bw_6x7_hp5-09-positive.jpg` | 692.6 KB |  | positive exported by plenka-gui with plenka.toml |
| `positives/2026-12-14_bw_6x7_hp5-10-positive.jpg` | 602.1 KB |  | positive exported by plenka-gui with plenka.toml |
| `positives/2026-12-14_bw_6x7_hp5-contact.pdf` | 1.4 MB |  | contact sheet of the same export |
<!-- /files -->
