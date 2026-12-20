# The frame view

Double-click a frame (or <kbd>Enter</kbd>) to see it large: the positive as
the export writes it. <kbd>Escape</kbd> or **Light table** goes back.

![The frame view](images/5-frame.png)
*The frame view: the positive, with the frame's settings beside it.*

The frame is read and cleaned once, then rendered at the size the zoom
shows (at full size close up, once the pointer is released), so a setting
changed here shows within a fraction of a second. The other frames'
previews are rendered once it is shown.

Under the frame, the **filmstrip** holds the roll's frames, with the same
marks as the light table (**own**, **dusty**, **soft?**): click one to show
it instead, right-click it for the same menu as on the light table. It
follows the frame shown.

## Moving around

| | |
|---|---|
| wheel | zoom around the pointer |
| drag, or <kbd>Space</kbd>+drag | move the view |
| double-click, **100%**, <kbd>1</kbd> | one pixel of the image per pixel of the screen |
| **Fit**, <kbd>F</kbd> | the whole frame |
| <kbd>+</kbd> <kbd>-</kbd> | zoom in, out |
| <kbd>Left</kbd> <kbd>Right</kbd>, **‹** **›** | previous, next frame |
| a click in the filmstrip | that frame |

## Compare

**Compare** (<kbd>C</kbd>) shows before and after: on the left the frame as
it was before the first change since the view showed it, on the right as it
is now, at the same zoom. Drag the line between them.

![Before and after](images/6b-compare.png)
*Compare: the contrast raised, before on the left, after on the right.*

**Set as before** takes the frame as it is now as the new "before".
Another frame starts again.

## Ring: the color by eye

**Ring** (<kbd>G</kbd>) shows the frame in the middle, with six variants
around it: redder, yellower, greener, more cyan, bluer, more magenta. Click
the one that looks right: its color becomes the frame's, and the ring
starts again around it. Click until the middle looks right.

![The ring](images/6c-ring.png)
*The ring: the frame in the middle, marked **Current** (its balance in its hover text).*

- **Color**, **Tone** and **step** are on a second row under the bar.
  **step** chooses how far a click moves the color: 0.05, 0.1 or 0.2
  stops.
- Each step keeps the brightness: what one channel gains, the others lose.
  Two opposite clicks (bluer, then yellower) cancel.
- A click sets **Balance**: the whole roll's, or the frame's when
  **Frame N** is chosen in the settings or the frame has its own balance.

**Tone** shows eight variants instead: lighter on top, darker below, less
contrast on the left, more on the right. Its **step** (0.1, 0.2 or 0.4)
moves the exposure by that many stops and the contrast by as much. A click
sets **Exposure** and **Contrast** the same way, the roll's or the frame's;
the roll's automatic exposure then becomes a set one. **Color** goes back
to the six colors.

![The ring in tone](images/6d-ring-tone.png)
*The ring in tone: exposure up and down, contrast left and right.*

## Negative: the crop by hand

**Negative** (<kbd>N</kbd>) shows the negative as scanned and straightened,
with the picture's place outlined and the rest darkened: how the automatic
crop fell. **Positive** goes back.

![The negative view](images/7-negative.png)
*The negative view: the outline is the picture the crop keeps.*

Drag the outline's edges, or the whole outline, to set the frame's picture
by hand. It is saved as the frame's `picture` setting and replaces the
automatic crop; **Reset crop** (on the crop bar, or in the frame's
settings) goes back to the automatic one. Drag outside the outline to move
the view.

## Crop: on the positive, to a ratio

**Crop picture** (<kbd>K</kbd>) crops on the positive instead: the whole
frame is rendered, turned as it will be, with the picture's outline over it
and the thirds drawn inside. It is the same outline as on the negative,
dragged the same way; <kbd>Escape</kbd> or <kbd>K</kbd> ends it.

![Cropping on the positive](images/6e-crop.png)
*Cropping on the positive: a square (6x6) cut from a 3:2 frame.*

The crop bar, over the frame in both views, holds the picture to
proportions:

- **Ratio**: a film format (135, half, XPan, 645, 6x6, 6x7, 6x9, 4x5…), a
  common ratio (3:2, 4:3, 5:4, 1:1, 16:9, 2:1), **Custom…** for any W:H
  (7:5, 2.35:1), or **free**. The roll's frame size, when it is set, comes
  first.
- The ratio is long side to short and follows the picture: the same 3:2
  for a landscape and a portrait frame. The picture, found or drawn, is cut
  to it about its center; dragged, its other side follows.
- **For the roll** or **For this frame**: the roll's ratio, for every
  frame without its own, or this frame's alone. A frame of a 3:2 roll may
  be 6x6, or **free**: any proportions drawn by hand.
- **Turn**: the picture the other way, portrait for landscape (a vertical
  picture cut from a horizontal frame).

Under the outline, its size in mm and its proportions (`1.50:1 ~3:2`, the
common one it is close to).
