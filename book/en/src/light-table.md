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
  keeps them). The positives already exported stay. This cannot be done while
  frames are measured, exported or scanned.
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

## A frame's marks

| Mark | What it says |
|---|---|
| small sliders, by the number | the frame has its **own settings**: a setting, a crop by hand, masks or retouching of its own. Its hover text says which (*Own settings: exposure +0.3*). A frame only turned has no mark: the picture shows it |
| **dusty** | more defects than the dusty-frame thresholds: in its infrared pass, or (B&W) in the specks removed by the last export. Clean the strip and scan that frame again |
| **maybe soft** | less fine detail than 70% of the roll's median: out of focus, moved, or a picture with little detail (sky, a plain wall). Look at it at 100%. Its score is in its hover text and its settings; it compares the frames of one roll only |
| **off the roll** | set by eye, and the roll has changed since: see [A frame set while the roll grows](scan-rolls.md#a-frame-set-while-the-roll-grows) |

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

The icons in the bar (grayed while no frame is selected), a right click on a selected frame and the
keys then act on all of them:

- **Turn left**, **Turn right** (the icons are named under the pointer):
  each from its own rotation; **Mirror**:
  all alike;
- **Reset settings**: back to the roll's, pictures drawn by hand kept;
- **Signature** and **Border**, at the **Export** step or in the menu:
  [their own](signatures.md#borders), in place of the roll's;
- **Delete…**: asked once for all of them.

The panel edits what is selected, one frame or several, and turns amber: their
numbers take the place of **The whole roll**, and a setting you change gets the same
value on each of them. With none selected, it edits the whole roll again. The crop, its angle and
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
export the roll again. This cannot be done while frames are measured, exported
or scanned.

The order of the frames alone changes: pictures seen from the wrong side are
put right by [**Mirror**](crop.md). At the command line:
[`plenka renumber`](other-commands.md#renumber-the-frames-numbers).

## Setting the frames, copying settings

The panel on the right sets what every frame does, or those selected: see
[The settings panel](settings-panel.md). <kbd>Ctrl</kbd>+<kbd>C</kbd> and
<kbd>Ctrl</kbd>+<kbd>V</kbd> [copy the settings](settings-panel.md#copying-settings)
of a frame to others.
