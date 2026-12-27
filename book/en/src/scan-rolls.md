# Scan a whole roll, in any format

## A roll longer than the holder

**In the interface**, load the next strips and preview again: the next
batch joins the roll, numbered on from the frames already there. The
keyboard does it: <kbd>Ctrl</kbd>+<kbd>P</kbd> shows the Scan screen, pressed
again there it previews the holder,
<kbd>Ctrl</kbd>+<kbd>Enter</kbd> scans the frames found.

**At the command line**, load the next strips and run the same command
again. The frames are numbered on from the ones
already scanned (`--first N` sets the number, rarely needed), and a scan is
never overwritten. `--convert` on the last batch converts the whole roll at
once. Convert at the end only, so that the roll is analysed together and
its contact sheet holds every strip:

```sh
plenka scan-frames --film color --ice -o 2026-014/     # strips 1-3: frames 1-18
plenka scan-frames --film color --ice -o 2026-014/     # strips 4-6: frames 19-36
plenka scan-frames --film color --ice -o 2026-014/ --convert --contact-sheet
```

## Frames that touch, blank frames

Give the film's format, with **Format** in the interface or `--frame-size`
at the command line, and plenka knows what to expect. It is `135`, `half`, `xpan`, `645`,
`6x6`, `6x7`, `6x8`, `6x9`, `6x12`, `6x17`, sheets `4x5`, `5x7`, `8x10`, or
`LxW` in mm (along the film x across). Detection then:

- splits frames that touch (a dark night shot runs into its neighbour);
- keeps blank frames between two pictures, so that the numbering follows
  the film;
- sets the width across the film to the format's (1 mm more, cameras
  differ) where the film's edge could not be seen;
- takes a sheet as one frame.

Without it, a strip with at least three pictures of the same length
(within 5%) gives its own pitch, and the first two are done with it:
touching frames split, blank frames kept. The frame list says which frames
were split or are blank; a blank frame is scanned too, so that the numbers
follow the film.

With `--convert`, the format also gives the crop its picture size when the
roll has too few frames to measure it.

The strips may lie down the holder (V600 to V850) or across it (Expression
1680): plenka sees which. Across, the frames are numbered from left to right,
row by row.

## Correct the frames by hand

In the interface, on the preview, before scanning:

- Drag a frame to move it, its edges to resize it.
- Drag on the holder to draw a frame detection missed.
- <kbd>Delete</kbd> removes the selected frame; the arrows move it 0.1 mm
  (1 mm with <kbd>Shift</kbd>).
- Scroll (or <kbd>+</kbd> <kbd>-</kbd>) to zoom; drag with <kbd>Space</kbd>
  held, or with the right or middle button, to move the view.

To place frames more precisely, set **Preview at** to a finer resolution.

## Which resolution

2400 dpi is the default, and a good one: the V850 resolves details of about
10 µm on the film. A higher resolution makes larger files, mostly of grain.
**Multisampling** (`--samples`) lowers the scanner's own noise, which shows
only in very dense areas.

## Film on the glass

For 8x10 and other sheets, or film no holder takes: **Film on** > **Glass**
in the interface, `--source glass` at the command line. The scanner then uses the
glass' area and focuses on the glass. There is no infrared pass there (the
scanner's Digital ICE works in the holders' area only), and no holder's
black level is measured (set `--black` if needed). Detection looks for the
film as in a holder; if it misses, draw the frame by hand in the interface.

## Focus

The V850 focuses for the holders with `--source holder` (the default of
`scan-frames`) and on the glass with `--source glass`. There is no manual
focus: the scanner ignores it.
