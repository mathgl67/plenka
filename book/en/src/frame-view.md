# The frame view

Double-click a frame (or <kbd>Enter</kbd>, or **Frame** in the left column: the
frame selected, else the last one seen) to see it large: the positive as
the export writes it. <kbd>Escape</kbd> or **Sheet** goes back.

![The frame view](images/frame.webp)
*The positive, the filmstrip under it, and the frame's settings beside it.*

The frame is read and cleaned once, then rendered at the size the zoom
shows (at full size close up, once the pointer is released), so a setting
changed here shows within a fraction of a second. Each step of the
render is kept, so a setting moved redoes only the steps from its own (the
sharpening alone, for instance). Close up at full size, only the part seen
is rendered, the rest as you move around in it: on a large scan (4x5)
that is a few seconds saved each time, with exactly the pixels the export
writes. The other frames' previews are rendered once it is shown.

Under the frame, the **filmstrip** holds the roll's frames, with the same
marks as the sheet (its own settings, **dusty**, **maybe soft**): click one to show
it instead, right-click it for the same menu as on the sheet. It
follows the frame shown. **Filmstrip** in the **Show** menu (or <kbd>F6</kbd>) hides
it, for a larger frame; <kbd>F7</kbd> hides the side panel too, and
<kbd>F11</kbd> puts the window full screen.

The settings are then **this frame's alone**, and the panel turns amber. To
change what every frame shares, go back to the sheet and [select none](settings-panel.md#the-rolls-settings-and-a-frames-own).

## The tools

In the left column, under **Frame**, each with its key. From the sheet too: the
frame selected opens with the tool in hand.

| | |
|---|---|
| **Crop** (<kbd>C</kbd>) | [crop to a ratio, turn, level](crop.md#crop-to-a-ratio), [straighten a building](crop.md#straighten-a-building) |
| **Masks** (<kbd>M</kbd>) | [make a part of the picture lighter or darker](masks.md) |
| **Retouch** (<kbd>S</kbd>) | [cover dust, a hair or a scratch by hand](retouch.md) |
| **Print** (<kbd>T</kbd>) | [the exposure in stops, the paper's grade, test strips](darkroom.md) |
| **Variants** (<kbd>G</kbd>) | the frame among variants of its [color](color.md#a-cast-the-ring) or its [tone](tone.md#by-eye-the-ring) |

What a tool needs (the crop's ratio, the masks, the strokes, the print) takes the place of
the settings in the side panel while it is in hand.
**Done**, <kbd>Enter</kbd> or another step puts it down and keeps what it did.
With **Variants**, the variant clicked becomes the frame's setting. From the
negative, each goes back to the positive.

## The bar

| | |
|---|---|
| **‹** **›** | the previous, the next frame |
| **Positive**, **Negative** (<kbd>N</kbd>), **Before/after** (<kbd>A</kbd>) | the picture, the scan with [the crop's place](crop.md#see-where-the-automatic-crop-fell), or [both sides of your changes](#compare) |
| **Fit**, **100%** | the whole frame, or one pixel for one pixel |
| **Show** | what is seen with the picture, each with its key: |
| – **Filmstrip** (<kbd>F6</kbd>) | the roll's frames |
| – **Clipping** (<kbd>J</kbd>) | [where the picture is clipped](#clipping-and-values) |
| – **Dust** (<kbd>D</kbd>) | [what the infrared cleaning repairs](dust.md#see-what-is-repaired) |
| – **Background** (<kbd>F9</kbd>) | [gray, black or white](#the-background) |
| – **Compare from here** | [a new "before"](#compare) |
| the icons (**Actions** in a small window) | turn, mirror, reset, reject or delete the frame, as on the [sheet](light-table.md#several-frames-at-once) |

The [pipette](tone.md#black-and-white-points-the-pipette) also works here.

## Moving around

| | |
|---|---|
| wheel | zoom around the pointer |
| drag, or <kbd>Space</kbd>+drag | move the view |
| double-click, **100%**, <kbd>Z</kbd> | one pixel of the image per pixel of the screen |
| **Fit**, <kbd>F</kbd> | the whole frame |
| <kbd>+</kbd> <kbd>-</kbd> | zoom in, out |
| <kbd>Left</kbd> <kbd>Right</kbd>, **‹** **›** | previous, next frame |
| a click in the filmstrip | that frame |

## Clipping and values

**Clipping** (**Show** menu, <kbd>J</kbd>), or a click on a bottom corner of the histogram,
colors what is lost: in red where a channel is at its white, in blue where one
is at its black. A saturated color can be clipped in one channel alone and still
look right; large patches on a face or a sky do not. The "before" of a comparison is shown
without these marks.

With the pointer on the picture, the bottom left corner gives the values there,
the mean over 0.3 mm of the film: the positive's, from 0 to 255, and the
densities of the film. On a negative, those are above the film base, the same as
in the [black and white points](tone.md#black-and-white-points-the-pipette).

## Before and after {#compare}

**Before/after** (<kbd>A</kbd>) shows both: on the left the frame as
it was before the first change since the view showed it, on the right as it
is now, at the same zoom. Drag the line between them.

![Before and after](images/compare.webp)
*The contrast raised: before on the left, after on the right.*

**Compare from here**, in the **Show** menu, takes the frame as it is now as the new "before".
Another frame starts again.

<kbd>A</kbd> held down shows the frame before the changes alone, until it is
released; the masks and the retouching stay in hand.

## The background

The pictures are shown on a mat of middle gray, a gray card's 18%, a
margin around each (the rest of the window follows the theme): on white a
picture looks darker and duller, on black lighter and more contrasted, than
it will on paper or on another screen. The three squares in the
**Show** menu, or <kbd>F9</kbd>, show it on black or on white instead, to see
how it will look there. The sheet, the filmstrip and the frame view
share the choice, which is kept between runs.
