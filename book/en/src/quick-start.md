# Your first roll

Put the strips in the holder, the holder on the glass, the scanner on, and
nothing else using it (quit VueScan or Epson Scan).

## With the interface

1. Start `plenka-gui` without a folder: it opens on **Scan**.
2. **Open a roll…** then **Browse…**, at the top left, to choose or create the roll's folder, for
   example `2026-014/`: the scans go to the roll open.
3. Set **Film** (color negative, B&W negative or slide), **Format** (`135`,
   `6x7`… or `auto`), the **Resolution**, and **Infrared cleaning** for
   color film.
4. **Preview**: the holder is scanned at 100 dpi and the frames found are
   drawn on it, numbered. Fix them by hand if needed.
5. **Scan N frames**. The roll opens on the light table, and each frame
   appears as soon as it is scanned.
6. Adjust the roll's settings on the right, a frame's own if one needs it,
   then **Export positives**: they are written to `2026-014/tiff/`, or the
   folders of the [recipes](export.md#recipes) ticked.

More strips than the holder takes? Load the next ones and go back to
**Scan**: the next batch is numbered on from the frames already there.

## With the command line

```sh
# Color negatives, with infrared cleaning
plenka scan-frames --film color --ice -o 2026-014/

# Next strips of the same roll: numbered on from the first batch
plenka scan-frames --film color --ice -o 2026-014/ --convert --contact-sheet
```

`--convert` on the last batch converts the whole roll at once (convert at
the end only, so the roll is analysed together). The positives are written
by the roll's [recipes](export.md#recipes), to `2026-014/tiff/` by default,
as `2026-014-01.tiff`… (after the roll's number, see
[Names](export.md#names)).

Other films:

```sh
plenka scan-frames --film bw --convert --dust -o roll2/   # B&W, dust removed
plenka scan-frames --film slide --convert -o slides/      # slides
```

## Later

The raw scans keep everything. Open the folder again with
`plenka-gui 2026-014/`, change the settings and export again, or run
`plenka convert` on the scans: see [Converting](converting.md).
