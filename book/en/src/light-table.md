# The sheet

A roll opens on the sheet: every frame of the roll, rendered as the
export will write it.

![The sheet](images/light-table.webp)
*Each frame on its mat of middle gray, its number and its marks above it.*

Each frame appears once it is measured, at first on its own analysis
(dimmed), then on the roll's once all are measured. The frames in view
are rendered first.

- Click a frame to select it; double-click it (or <kbd>Enter</kbd>) for
  the [frame view](frame-view.md).
- [Select several](#several-frames-at-once) to turn, reset, set, export or
  delete them at once.
- Right-click a frame to open it large, turn it, mirror it, copy or paste its settings, reset them,
  export it, or delete it.
- **Delete frame…** (right click, or <kbd>Delete</kbd> on the selected
  frames) removes frames from the roll, after asking: their scans and
  infrared passes go to the system's trash, their own settings and
  information are removed (the roll's [history](history.md#earlier-versions)
  keeps them). The positives already exported stay. Not while frames are
  measured, exported or scanned.
- <kbd>X</kbd> (or **Reject**, in the bar and the right click) **rejects** the selected frames: a
  blank one, a missed one, the worse of two. They stay in the roll, dimmed,
  but no export writes them, nor does the contact sheet show them;
  <kbd>X</kbd> again takes them back. They still count in the roll's analysis,
  so that rejecting a frame does not change the others. Once one is rejected,
  the **Show** menu chooses the frames shown: all, **Those kept**, **Those rejected**. With
  **Those kept**, a frame rejected gives way to the next: <kbd>X</kbd> or
  <kbd>Right</kbd> on each sorts a roll in one pass.
- <kbd>+</kbd> <kbd>-</kbd>, <kbd>Ctrl</kbd>+wheel, or **Size** in the **Show**
  menu, makes the frames larger or smaller; the rows always fill the width.
- Each frame lies on a mat of middle gray; the three squares in the **Show**
  menu, or <kbd>F9</kbd>, put them on black or white
  ([the background](frame-view.md#the-background)).
- A frame with small sliders beside its number has its **own settings**: a setting, a
  crop by hand, masks or retouching of its own. Its hover text says which
  (*Own settings: exposure +0.3*). A frame only turned has no mark: the picture
  shows it.
- A frame marked **dusty** has more defects than the dusty-frame
  thresholds: in its infrared pass, or (B&W) in the specks removed by the
  last export. Clean the strip and scan that frame again.
- A frame marked **maybe soft** holds less fine detail than 70% of the roll's
  median: out of focus, moved, or a picture with little detail (sky, a
  plain wall). Look at it at 100%. Its score is in its hover text and its
  settings; it compares the frames of one roll only.

- A frame marked **off the roll** was set by eye, and the roll has changed since:
  see [below](#a-frame-set-while-the-roll-grows).

## Several frames at once

| To select | |
|---|---|
| one frame more, or one less | <kbd>Ctrl</kbd>+click |
| all those up to a frame | <kbd>Shift</kbd>+click, or <kbd>Shift</kbd> with the arrows, <kbd>Home</kbd> or <kbd>End</kbd> |
| every frame | **Select** > **Select all**, or <kbd>Ctrl</kbd>+<kbd>A</kbd> |
| the others, or those with their own settings, off the roll, dusty, soft, rejected | the **Select** menu |
| only one again | click it, or <kbd>Escape</kbd> |
| none | click beside the frames, <kbd>Escape</kbd> again, or **Whole roll** in the panel |

The filmstrip under the [frame view](frame-view.md) selects the same way.
The frame with the thicker edge is the active one: the histogram, the
values in the panel and the frame view are its own.

The icons in the bar (greyed while no frame is selected), a right click on a selected frame and the
keys then act on all of them:

- **Turn left**, **Turn right** (the icons are named under the pointer):
  each from its own rotation; **Mirror**:
  all alike;
- **Reset settings**: back to the roll's, pictures drawn by hand kept;
- **Signature** and **Border**, at the **Export** step or in the menu:
  [their own](exporting.md#borders), in place of the roll's;
- **Delete…**: asked once for all of them.

The panel then edits them, and turns amber: their numbers take the place of
**The whole roll**, and a setting you change gets the same value on each of them.
Back to one frame selected, it edits the whole roll again. The crop, its angle and
its perspective stay the active frame's. <kbd>Ctrl</kbd>+<kbd>Z</kbd> undoes the change on all
of them.

## Renumbering the frames

A film loaded the other way round, or emulsion side up, comes with its last
frame first. **Renumber…** (in the roll's menu, under its name at the top left, or a right click) gives the frames the
numbers they have on the negative. The window shows the roll in its new order,
each frame's number under it, before anything is done:

- **Last one first**: the whole order the other way round;
- **Strip by strip**: the same within each strip of film, the strips in their
  order. For scans that say where they were in the holder (those of
  `scan-frames` and of the Scan screen);
- **From a number**: the same order, from the first frame's number (a second
  half of a roll, from 19);
- **By hand**: type the number under each frame. Typing one goes there from
  the other ways too.

With several frames selected, only they are renumbered, unless **Whole roll**
is chosen. Two frames cannot have the same number: they are framed in red.

The scans and their infrared passes are renamed; each frame keeps its settings,
its information, its turn, its masks. <kbd>Ctrl</kbd>+<kbd>Z</kbd> takes it
back, and the [earlier versions](history.md#earlier-versions) are restored
under the new numbers. The positives already exported keep their former names:
export the roll again. Not while frames are measured, exported or scanned.

The order of the frames alone changes: pictures seen from the wrong side are
put right by [**Mirror**](crop.md). At the command line:
[`plenka renumber`](other-commands.md#renumber-the-frames-numbers).

## The roll's settings and a frame's own

Where you are says whose the settings are, and the panel writes it under its
title:

- on the **sheet**, **The whole roll**: what every frame does;
- with [several frames selected](#several-frames-at-once) there, those frames;
- on a [frame large](frame-view.md), or with a tool, **Frame N alone**: what it
  does differently.

The panel is amber while they are not the whole roll's. A line under the
histogram tells, for the roll, the picture's size and the frames with settings of
their own; for a frame, its dust, its sharpness and how much it
leaned: hover them for more. The foot of the panel says what the active
setting does, or the one the pointer rests on; **In the guide** opens its page
here.

![A frame's own settings](images/frame-settings.webp)
*Frame 2 with its own exposure: the settings with a dot are the frame's, the others follow the roll.*

On a frame, each control shows the roll's value. Changing it gives the frame its
own: it turns amber, with a dot before its name, and a small mark under a slider
shows where the roll's value is.

The dot before a name says that the setting is changed, on the roll as on a frame. A
click on it (an arrow under the pointer) sets it back to its default (a
frame's: to the roll's); so does a double-click on the name or on the
slider. An **A** there says that the value is automatic, measured on the roll; a
click keeps it as it is, set by hand. To keep on a frame the value it has from
the roll, whatever the roll's becomes: right-click the name, **Keep this value
for the frame**. **Reset frame**
(<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd>) puts all of a frame's back.

A small line on a slider's rail shows where the default is. With
<kbd>Shift</kbd> held, a drag moves the value five times slower. The rails of the
exposure and of the angle go through what is used most; type the number, or
drag it, for more.

Each group is a section: click its title to fold it, which plenka
remembers; the round arrow on the title, there while something in it is changed, puts
the whole group back. **More…** shows a group's seldom used settings, with a dot
when one of them is changed. **Changed only** leaves the settings changed, those of
every group.

## A frame set while the roll grows

The roll is analysed again with each frame scanned, so its exposure and its
contrast move until the last strip is in. A frame you have set does not move with
them: with its first setting of tone or color (exposure, contrast, balance,
curve, a mask…) it keeps the analysis you see it on, and the export writes what you
saw. The frames not set follow the roll. A change of the roll's own film
settings (film gamma, film base, clipping…) still reaches every frame.

When the roll has moved away from it by more than 0.05 stop, the frame is marked
**off the roll**, and the line under the histogram says by how much (*+0.40 stops
off the roll*). Nothing has to be done: the frame is as you set it. To have it match its
neighbours again, click that text, or right-click the frame, **Bring to the roll as
it is now**:

- **Keep its look**: its settings are converted, so that the picture stays the
  same. Exact in black and white; very near in color, and what differs is told;
- **Keep its settings**: the values stay, and the picture changes as the roll did.

For all of them at once, once the roll is scanned: **Select** > **Frames off the
roll**, then the right click.

Back at the roll's settings (**Reset frame**), a frame follows the roll again.
Settings copied to another frame of the roll bring their analysis with them, so
that both match; on another roll, they take that roll's.

A leader, a test chart or a frame of another film can pull the whole roll:
right-click it, **Leave out of the roll's analysis**. It is still rendered and
exported. A single odd picture rarely needs it: among twelve frames, one moves
the others by less than a tenth of a stop.

## The histogram

At the top of the panel, the histogram of the selected frame's preview
(the roll's, all its frames', when none is selected): red, green and blue,
the luminance outlined; gray for B&W. Its bottom corners light up when
the shadows (left) or the highlights (right) are clipped: hover them for
the share of pixels. <kbd>F8</kbd> hides or shows it.

## The settings

Every option of [`plenka convert`](converting.md) that changes the
positives has a control, by group. Controls show only for the film they
apply to (color, B&W, scans with an infrared pass).

| Group | Settings |
|---|---|
| **Essentials** | Exposure (auto or stops), Contrast, Black point and White point (negatives: auto, or set; see [the pipette](tone.md#black-and-white-points-the-pipette)), Saturation, Balance (R, G, B in stops) |
| **Tone** | Curve (see [the curve](tone.md#the-curve)), Local tone, Clarity, Vignette and Vignette size (see [the vignette](tone.md#darker-corners-the-vignette)), Shoulder, Keep hue (color) |
| **Color** | Shadows and Highlights (a balance of their own), Vibrance, Slide colors (slides), Faded colors |
| **Film** | Film, Frame size, Film gamma, Film base |
| **Geometry** | Rotate, Angle, Mirror, Crop, Ratio, Straighten |
| **Sharpness** | Deblur, Sharpen, Grain, Color noise |
| **Cleaning** | Dust specks (B&W, and color without infrared), Infrared mm, Infrared threshold |

Under **More…**: Black clip % and White clip % (**Tone**), Neutral mids
(**Color**), Adapt frames, Each frame alone and Black level (**Film**), Sharpen µm and
Sharpen threshold (**Sharpness**), the dust details and the dusty-frame thresholds
(**Cleaning**).

What each one does is told with its option in
[Converting](converting.md#options); hovering a setting's name tells it too.

Changing the crop, the straightening, the infrared cleaning or the black
level measures the frames again, once the mouse button is released.

## Copying settings

<kbd>Ctrl</kbd>+<kbd>C</kbd> copies the selected frame's own settings,
<kbd>Ctrl</kbd>+<kbd>V</kbd> pastes them on the frames selected (a picture
drawn by hand is not copied). To give several frames the settings of one,
select it, then the others with it, copy and paste. The copy is the frame's `plenka.toml` text, so it
can also be pasted into a text editor, or from one.

## Quick changes from the keyboard

<kbd>1</kbd> to <kbd>5</kbd> make exposure, contrast, the black point, the
white point or saturation the active setting (or click any setting's name);
<kbd>Alt</kbd>+<kbd>Left</kbd> and <kbd>Alt</kbd>+<kbd>Right</kbd> go to the
previous or next one. <kbd>Alt</kbd>+<kbd>Up</kbd> and
<kbd>Alt</kbd>+<kbd>Down</kbd> then move it a step, for the roll or the frame
as the panel shows (in the frame view, <kbd>Up</kbd> and <kbd>Down</kbd>
alone), and <kbd>Backspace</kbd> puts it back. The mouse wheel over the
active setting does the same. See [Keyboard and mouse](keyboard.md).
