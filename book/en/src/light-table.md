# The light table

A roll opens on the light table: every frame of the roll, rendered as the
export will write it.

![The light table while the frames are measured](images/1-measuring.png)
*While the roll opens: each frame appears once it is measured.*

Each frame appears once it is measured, at first on its own analysis
(dimmed), then on the roll's once all are measured. The frames in view
are rendered first.

- Click a frame to select it; double-click it (or <kbd>Enter</kbd>) for
  the [frame view](frame-view.md).
- Right-click a frame to turn it, copy or paste its settings, reset them,
  or delete the frame.
- **Delete frame…** (right click, or <kbd>Delete</kbd> on the selected
  frame) removes a frame from the roll, after asking: its scan and its
  infrared pass go to the system's trash, its own settings and its
  information are removed (the roll's [history](information.md#history)
  keeps them). The positives already exported stay. Not while frames are
  measured, exported or scanned.
- <kbd>+</kbd> <kbd>-</kbd>, <kbd>Ctrl</kbd>+wheel, or **Size** in the top
  bar, makes the frames larger or smaller.
- A frame marked **own** has settings of its own (with its own turn, as
  **own 90°**).
- A frame marked **dusty** has more defects than the dusty-frame
  thresholds: in its infrared pass, or (B&W) in the specks removed by the
  last export. Clean the strip and scan that frame again.
- A frame marked **soft?** holds less fine detail than 70% of the roll's
  median: out of focus, moved, or a picture with little detail (sky, a
  plain wall). Look at it at 100%. Its score is in its hover text and its
  settings; it compares the frames of one roll only.

## The roll's settings and a frame's own

The panel on the right holds the **Settings** (and the
[Information](information.md) tab). It sets either:

- **Whole roll**: what every frame does;
- **Frame N**: what the selected frame does differently.

<kbd>V</kbd> switches between the two.

![A frame's own settings](images/3-frame-settings.png)
*Frame 2 with its own exposure: the ticked setting is the frame's, the others show the roll's value faintly.*

On a frame, each control shows the roll's value faintly. Changing it (or
ticking it) gives the frame its own value; unticking it takes the roll's
again. **Reset frame** unticks them all. Moving the exposure slider turns
the automatic exposure off; tick **auto** to go back.

A double-click on a setting's name sets it back to its default; so does
the **reset** button beside it.

## The settings

Every option of [`plenka convert`](converting.md) that changes the
positives has a control, by group. Controls show only for the film they
apply to (color, B&W, scans with an infrared pass).

| Group | Settings |
|---|---|
| **Tone** | Exposure (auto or stops), Black point and White point (negatives: auto, or set; see [the frame view](frame-view.md#black-and-white-points-the-pipette)), Contrast, Curve (see [the frame view](frame-view.md#the-curve)), Local tone, Clarity, Shoulder, Keep hue (color) |
| **Color** | Saturation, Vibrance, Restore faded colors, Balance (R, G, B in stops) |
| **Geometry** | Rotate, Mirror, Crop, Straighten, Frame size |
| **Sharpness** | Deblur, Sharpen, Grain, Color noise |
| **Cleaning** | Dust specks (B&W) |
| **Advanced** | Film gamma, Neutral mids, Black clip %, White clip %, Adapt frames, Each frame alone, Sharpen µm, Sharpen threshold, Infrared mm, Infrared threshold, the dust details, the dusty-frame thresholds, Black level, Film base |
| **Export** | names, recipes and contact sheet of the positives: see [Exporting](export.md) |

What each one does is told with its option in
[Converting](converting.md#options); hovering a setting's name tells it too.

Changing the crop, the straightening, the infrared cleaning or the black
level measures the frames again, once the mouse button is released.

## Copying settings

<kbd>Ctrl</kbd>+<kbd>C</kbd> copies the selected frame's own settings,
<kbd>Ctrl</kbd>+<kbd>V</kbd> pastes them on another frame (a picture drawn
by hand is not copied). The copy is the frame's `plenka.toml` text, so it
can also be pasted into a text editor, or from one.

## Quick changes from the keyboard

<kbd>E</kbd>, <kbd>T</kbd>, <kbd>S</kbd> and <kbd>L</kbd> make Exposure,
Contrast, Saturation or Local tone the active setting (or click any
setting's name); <kbd>Page Up</kbd> and <kbd>Page Down</kbd> then move it
a step, for the roll or the frame as the panel shows. The mouse wheel over a setting
does the same. See [Keyboard and mouse](keyboard.md).
