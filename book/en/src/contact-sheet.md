# Make a contact sheet

A contact sheet is one A4 page of the roll, in PDF, to print and file with
the negatives.

![A contact sheet](images/contact-sheet.webp)
*The top of a sheet: two strips of three 6x6 frames.*

## In the interface

1. Fill in **Info** (<kbd>Ctrl</kbd>+<kbd>4</kbd>): number,
   film, camera, development… It is printed at the top of the sheet, and a
   frame's note under the frame.
2. At the **Export** step, tick **Contact sheet (PDF)**. **Labels**, under it, is
   the language printed on the sheet: the interface's at first, then the one you choose.
3. Export. The sheet is written at the root of the roll's folder, not with the
   positives; a button under the export's opens it.

## At the command line

```sh
plenka convert 2026-014/ --contact 2026-014/sheet.pdf
plenka scan-frames --film color --ice -o 2026-014/ --convert --contact-sheet
```

- `--contact sheet.pdf` writes it to that file.
- `--contact-sheet` (or `contact-sheet = true` in `plenka.toml`, the
  **Contact sheet (PDF)** box of the **Export** step) writes it as
  `<number>-contact.pdf` in the roll's folder, `<number>` being the roll's
  number (else the folder's name); next to the positives with
  `convert -o` alone.

## What is on it

- **Frames as on the film**: one row per strip, not rotated, at real size
  when they fit (otherwise scaled down to one page).
  Each frame is cropped to its picture and drawn in an even black border.
- **Strips**: `scan-frames` records where each frame lies in the holder, so
  the rows follow the real strips, also when a roll is scanned in several
  batches. Older scans get rows of 6 (24x36), 12 (half frame), 4 (645) or
  3 (6x6 to 6x9) frames; `--contact-row N` sets it.
- **Turn**: `--contact-turn auto|0|180` draws the strips as scanned (frame
  1 on the left) or upside down (frame 1 on the right). `auto` turns them
  when most frames are brighter at the bottom than at the top.
- **Page**: A4, `--contact-orientation auto|portrait|landscape`; `auto`
  takes the orientation where the frames are drawn larger.
- **The roll's information** from [roll.toml](roll-information.md), and
  each frame's note and details under it.
- **At the bottom**: scan date, scanner, resolution, scale, plenka version
  and the command.
