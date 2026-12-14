# The frame view

Double-click a frame (or <kbd>Enter</kbd>) to see it large: the positive as
the export writes it. <kbd>Escape</kbd> or **Light table** goes back.

![The frame view](images/5-frame.png)
*The frame view: the positive, with the frame's settings beside it.*

The frame is read and cleaned once, then rendered at the size the zoom
shows (at full size close up, once the pointer is released), so a setting
changed here shows within a fraction of a second. Meanwhile the other
frames' previews wait.

## Moving around

| | |
|---|---|
| wheel | zoom around the pointer |
| drag, or <kbd>Space</kbd>+drag | move the view |
| double-click, **100%**, <kbd>1</kbd> | one pixel of the image per pixel of the screen |
| **Fit**, <kbd>F</kbd> | the whole frame |
| <kbd>+</kbd> <kbd>-</kbd> | zoom in, out |
| <kbd>Left</kbd> <kbd>Right</kbd>, **‹** **›** | previous, next frame |

## Compare

**Compare** (<kbd>C</kbd>) shows before and after: on the left the frame as
it was before the first change since the view showed it, on the right as it
is now, at the same zoom. Drag the line between them.

![Before and after](images/6b-compare.png)
*Compare: the contrast raised, before on the left, after on the right.*

**Set as before** takes the frame as it is now as the new "before".
Another frame starts again.

## Negative: the crop by hand

**Negative** (<kbd>N</kbd>) shows the negative as scanned and straightened,
with the picture's place outlined and the rest darkened: how the automatic
crop fell. **Positive** goes back.

![The negative view](images/7-negative.png)
*The negative view: the outline is the picture the crop keeps.*

Drag the outline's edges, or the whole outline, to set the frame's picture
by hand. It is saved as the frame's `picture` setting and replaces the
automatic crop; **Reset crop** in the frame's settings goes back to the
automatic one. Drag outside the outline to move the view.
