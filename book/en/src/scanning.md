# plenka scan-frames

`plenka scan-frames` previews the film holder, finds the frames, and scans
each one; with `--convert` it also makes the positives.

```sh
# Color negatives, with infrared cleaning, converted at the end
plenka scan-frames --film color --ice --convert -o roll1/

# B&W negatives, with dust removal
plenka scan-frames --film bw --convert --dust -o roll2/

# Slides
plenka scan-frames --film slide --ice --convert -o slides/
```

> [!TIP]
> Start with `--dry-run`: preview and detection only, to check the frames
> before scanning them.

A roll in several batches, the frame sizes and film on the glass are
explained in [Scan a whole roll](scan-rolls.md).

## Files written

`-o` is a directory (ending with `/`, or existing) that holds the roll:
`-o 2026-014/` writes `2026-014/01.tiff`, `02.tiff`… The folder is the
roll: its name is not repeated in the scans'. Put the roll's `roll.toml`
there too. `-o` can also be a prefix, `-o roll1` writing `roll1-01.tiff`…;
a folder whose scans have a prefix goes on with it.

| File | Content |
|---|---|
| `preview.tiff`, `preview-frames.tiff` | the preview, and the frames found drawn on it (`preview-NN` for a batch starting at frame NN) |
| `NN.tiff` | each frame, linear 16-bit: the raw scan to keep |
| `NN-ir.tiff` | its infrared pass (`--ice`) |
| `tiff/<number>-NN.tiff` | the positive (`--convert`), in each [recipe](exporting.md#recipes)'s folder (`--export`, else the default ones); named as [exported](exporting.md#names) |

## Options

| Option | Default | |
|---|---|---|
| `--film bw\|color\|slide` | bw | the film: negatives have bright gaps between frames, slides dark ones. Color negatives are exposed per channel for the orange mask |
| `-r`, `--resolution` | 2400 | dpi of the frame scans. Around 2400 dpi a 645 frame takes about 2 min 20 s with infrared |
| `--ice` | | Digital ICE: an infrared pass per frame, used by the conversion to remove dust and scratches. Color film and slides only |
| `--ir-depth 8\|16` | 8 | bits of the infrared pass (8 as Epson Scan, 16 as VueScan); on the V850 both give the same defect mask |
| `--samples N` | 1 | each line read N times and averaged: the scanner's own noise cut by √N, N times slower. Grain usually dominates, so the gain is small except in very dense areas |
| `--source holder\|glass` | holder | film in the holders, or laid on the glass (8x10 and other sheets): see [Film on the glass](scan-rolls.md#film-on-the-glass) |
| `--preview-resolution` | 100 | the preview's dpi, a multiple of 100 up to 800, to see the frames better; frames are still found on it reduced to 100 dpi |
| `--frame-size` | | the film's frame format: see [Frames that touch](scan-rolls.md#frames-that-touch-blank-frames) |
| `--preset <name>` | | the settings of a [preset](presets.md), over the roll's and under the options given; repeat for several, the last one wins (with `--convert`) |
| `--margin` | 1 | mm kept around each frame; negative crops inside (`--margin -1`) |
| `--min-frame` | 15 | shortest frame, mm |
| `--mode color\|gray` | color | color mode |
| `--depth` | 16 | bits per channel |
| `--compression lossless\|none` | lossless | the scans compressed without loss (Deflate), or not: see [Compression](output-formats.md#compression) |
| `--gamma 1.0\|1.8` | 1.0 | linear (what conversion needs) or gamma 1.8 to look at the scan as it is |
| `--dry-run` | | preview and detection only |
| `--first N` | next | number of this batch's first frame |
| `--convert` | | also make the positives, as one roll with the earlier batches |
| `-d`, `--device VID:PID` | | which scanner, when several are connected |

With `--convert`, every option of [convert](converting.md#options) can be
given too.

## Dusty frames

With `--ice`, each frame's infrared pass is measured right after it is
scanned, and a frame with too many defects (`--dust-warn`) is flagged at
once. At the end, `scan-frames` lists the dusty frames with the
`plenka scan` command that scans each one again: clean the strip (blower,
antistatic brush) and run it. B&W frames are measured by `--dust` during
the conversion.

The measure is a guide, not a count: it moves by a few tenths of a percent
between two scans of the same frame, and is a little higher at low
resolution.

> [!NOTE]
> Silver B&W film blocks infrared, so `--ice` is refused for `--film bw`
> before the scanner is touched. Use `--dust` at conversion instead.
