# Your first roll

From the strips to the files, with the interface. To do it from a terminal,
see [the same at the command line](first-roll-cli.md).

## 1. Load the film

Put the strips in the holder, the [emulsion
down](importing.md#which-side-of-the-film), and the holder on the glass. Switch the
scanner on, and quit whatever else could use it (VueScan, Epson Scan).

## 2. Choose the roll's folder

Start `plenka-gui`: without a folder, it opens on **Scan**.
Click **New roll…**, in its middle, and give the roll a name, `2026-014` for
example, and the folder to put it in, kept for the next one. One roll is one
folder: its scans, settings and positives all go there.

Scans already made? **Open a folder of scans…**, or drop the folder on the
window. A lab's JPEGs, or another program's files? [Import
them](importing.md).

## 3. Preview

![The Scan screen after a preview](images/scan.webp)
*A holder of 6x6 black and white negatives: three frames found.*

1. Set **Film** (color negative, B&W negative or slide), **Format** (`135`,
   `6x7`… or `auto`) and **Resolution**. For color film, leave
   **Infrared cleaning** ticked; it is grayed when the scanner
   [has no infrared](scanners.md).
2. Click **Preview**. The holder is scanned quickly, and the frames found
   are drawn on it, numbered.
3. Check them. A frame is wrong? Drag its edges, or draw the one that was
   missed.

## 4. Scan

Click **Scan N frames**. The roll opens on the sheet, and each frame
appears there as soon as it is scanned.

![The sheet of a roll](images/light-table.webp)
*The sheet: the roll's frames, and its settings on the right.*

More strips than the holder takes? Load the next ones and go back to
**Scan**: the next batch is numbered on from the frames already there.

## 5. Adjust

With no frame selected, what you change on the right applies to the **whole roll**. Start with
**Exposure** and **Contrast**. When one frame needs something else,
double-click it: it opens large, and the settings are now its own.

![The frame view](images/frame.webp)
*One frame, large: what you change here is for this frame only.*

There is nothing to save: the settings are written as you go, and the scans
are never changed.

## 6. Export

Click **Export** in the left column, then the button at the bottom of the
panel. The files go to `2026-014/tiff/`: 16-bit TIFFs at full size. For JPEGs,
tick `jpeg` there first.

## And then

- Dust left? [Remove dust and scratches](dust.md).
- A cast, or dull colors? [Set the color](color.md).
- A horizon that leans? [Crop, straighten and turn](crop.md).
- Something to print and file with the negatives? [Make a contact
  sheet](contact-sheet.md).

The scans keep everything: open the folder again any day, change the
settings, and export again.
