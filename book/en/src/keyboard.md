# Keyboard and mouse

A few keys do most of the work on a roll; <kbd>F1</kbd>
opens a window that lists them and [changes them](#change-a-key). They act unless text is being
typed. A letter is the one the key bears; <kbd>1</kbd> to
<kbd>5</kbd> are the keys' places, without <kbd>Shift</kbd> on AZERTY too.
The tables below give the keys plenka comes with. On a Mac, <kbd>Ctrl</kbd> is
<kbd>Cmd</kbd>.

## Find an action

<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> opens a list of every action: type a word of
its name, "crop" or "turn", and <kbd>Enter</kbd> does it. Its key is shown at the right, to
learn it on the way.

- <kbd>Up</kbd> and <kbd>Down</kbd> choose another one; <kbd>Escape</kbd> closes the list.
- Nothing typed, the last actions done come first, then those of the screen or of the tool in
  hand. So <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> then <kbd>Enter</kbd> does the last
  one again. Exporting, scanning, ejecting the holder, recomputing the roll and deleting frames
  never come back there.
- An action that cannot be done now comes last, in gray: the line at the foot says why.

## Change a key

Press <kbd>F1</kbd>, or **?** at the foot of the left column, then **Keyboard and mouse**.

![The keys' window](images/help.webp)
*F1: what can be done on this screen, and its keys.*

The window opens on what can be done where you are. Type an action or a key to find it, or
choose a category at the left.

1. Click the key of the action.
2. Press the new one. It is saved at once, for every roll.

- **+**, on the row pointed at, gives the action one more key; the cross takes one away.
- If another action has the key, **Replace** takes it from that one, **Cancel** leaves both as
  they were.
- <kbd>Escape</kbd>, <kbd>Tab</kbd> and <kbd>Space</kbd> cannot be given, nor the keys that
  copy, cut and paste.
- While a text is being typed, only keys with <kbd>Ctrl</kbd> act, and <kbd>F1</kbd> and the
  like: an action given a letter waits for the end of the typing.

To go back:

- **Undo**, at the foot, or <kbd>Ctrl</kbd>+<kbd>Z</kbd>: the last change.
- The dot before an action: its own keys again. **Changed** lists those that have one.
- **Reset all the keys…**: every action, after asking.

Your keys are in [`keys.toml`](files.md#keystoml-your-keys).

## Everywhere

| Key | Does |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>O</kbd> | open a roll |
| <kbd>Ctrl</kbd>+<kbd>S</kbd> | save now; the settings also are by themselves, after each change |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd> (or <kbd>Ctrl</kbd>+<kbd>Y</kbd>) | undo, redo |
| <kbd>Ctrl</kbd>+<kbd>1</kbd>, <kbd>Ctrl</kbd>+<kbd>2</kbd>, <kbd>Ctrl</kbd>+<kbd>3</kbd>, <kbd>Ctrl</kbd>+<kbd>4</kbd>, <kbd>Ctrl</kbd>+<kbd>5</kbd> | the steps of the left column: Scan, Sheet, Frame, Info, Export, even while typing; Info is ready to type in its first field |
| <kbd>Ctrl</kbd>+<kbd>E</kbd> | Export; pressed again there, export |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> | the sheet, from any screen, even while typing |
| <kbd>F7</kbd>, <kbd>F8</kbd> | show or hide the side panel, the histogram |
| <kbd>F9</kbd> | the pictures' background: middle gray, black, white |
| <kbd>F11</kbd>, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F</kbd> | the window full screen, or back |
| <kbd>Ctrl</kbd>+<kbd>+</kbd>, <kbd>Ctrl</kbd>+<kbd>-</kbd>, <kbd>Ctrl</kbd>+<kbd>0</kbd> | a larger, a smaller interface; back to 100% |
| <kbd>Tab</kbd>, <kbd>Shift</kbd>+<kbd>Tab</kbd> | the next, the previous control, ringed; it takes <kbd>Space</kbd> and <kbd>Enter</kbd> (a click) and the arrows, until <kbd>Escape</kbd>: the other keys do what is said here |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> | [find an action](#find-an-action) by its name |
| <kbd>F1</kbd>, <kbd>?</kbd> | the keys, and to change them |

## Frames

| Key | Does |
|---|---|
| <kbd>Left</kbd> <kbd>Right</kbd> <kbd>Home</kbd> <kbd>End</kbd> | previous, next, first, last frame |
| <kbd>R</kbd>, <kbd>Shift</kbd>+<kbd>R</kbd> | turn the selected frames a quarter turn right, left |
| <kbd>H</kbd> | mirror the selected frames, or back |
| <kbd>X</kbd> | reject the selected frames, or take them back |
| <kbd>Ctrl</kbd>+<kbd>C</kbd>, <kbd>Ctrl</kbd>+<kbd>V</kbd> | copy the frame's own settings, paste them on the selected frames |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd> | the selected frames back to the roll's settings |
| <kbd>Delete</kbd>, <kbd>Ctrl</kbd>+<kbd>Backspace</kbd> | delete the selected frames: their scans to the trash, after asking |

## The sheet

| Key | Does |
|---|---|
| <kbd>Up</kbd> <kbd>Down</kbd> | the frame above, below |
| <kbd>Enter</kbd> | the frame large |
| <kbd>+</kbd> <kbd>-</kbd> | larger or smaller frames |
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | select every frame |
| <kbd>Ctrl</kbd>+click, <kbd>Shift</kbd>+click | add a frame to the selection or take it out; select all those up to it |
| <kbd>Shift</kbd>+<kbd>Left</kbd>, <kbd>Shift</kbd>+<kbd>Right</kbd>, <kbd>Shift</kbd>+<kbd>Up</kbd>, <kbd>Shift</kbd>+<kbd>Down</kbd>, <kbd>Shift</kbd>+<kbd>Home</kbd>, <kbd>Shift</kbd>+<kbd>End</kbd> | extend the selection |
| <kbd>Escape</kbd> | stop the measuring and the renders under way; else back to one frame selected, then none |

## Settings

| Key | Does |
|---|---|
| <kbd>1</kbd> <kbd>2</kbd> <kbd>3</kbd> <kbd>4</kbd> <kbd>5</kbd> | make exposure, contrast, black point, white point or saturation the active setting (or click any setting's name) |
| <kbd>Up</kbd> <kbd>Down</kbd> | in the frame view: move the active setting a step (<kbd>Shift</kbd>+<kbd>Up</kbd>, <kbd>Shift</kbd>+<kbd>Down</kbd>: a fifth of a step) |
| <kbd>Alt</kbd>+<kbd>Up</kbd>, <kbd>Alt</kbd>+<kbd>Down</kbd> | the same, on the sheet too; also <kbd>Page Up</kbd> <kbd>Page Down</kbd>. A fifth of a step: <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>Up</kbd>, <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>Down</kbd>, <kbd>Shift</kbd>+<kbd>Page Up</kbd>, <kbd>Shift</kbd>+<kbd>Page Down</kbd> |
| <kbd>Alt</kbd>+<kbd>Left</kbd>, <kbd>Alt</kbd>+<kbd>Right</kbd> | the previous, the next setting active, in the panel's order |
| <kbd>Backspace</kbd> | the active setting back to its default (a frame's: to the roll's) |
| <kbd>I</kbd> | the pipette: for the black point; again: for the white point, then for a gray (slides: a gray alone; B&W: no gray) |

## The frame view

| Key | Does |
|---|---|
| <kbd>C</kbd> | [crop](crop.md#crop-to-a-ratio) on the positive; this tool and the next four, from the sheet too |
| <kbd>M</kbd> | [the masks](masks.md): a part of the picture lighter or darker |
| <kbd>S</kbd> | [retouch](retouch.md), the stamp: dust, a hair, a scratch |
| <kbd>T</kbd> | [print](darkroom.md): the exposure in stops, the paper's grade, test strips |
| <kbd>G</kbd> | variants: the frame among others of its color or tone |
| <kbd>N</kbd> | the negative and the picture's place |
| <kbd>A</kbd> | before and after side by side; held down: the picture before the changes, until released |
| <kbd>Z</kbd> | 100%, or the whole image |
| <kbd>F</kbd> | the whole image |
| <kbd>+</kbd> <kbd>-</kbd> | zoom in, out |
| <kbd>J</kbd> | show or hide where the picture is clipped |
| <kbd>D</kbd> | show or hide what the infrared cleaning repairs |
| <kbd>F6</kbd> | show or hide the filmstrip |
| <kbd>Enter</kbd>, <kbd>Escape</kbd> | done with the tool in hand; then back to the sheet |

In a tool:

| Key | Does |
|---|---|
| <kbd>O</kbd> | cropping: the next guide (thirds, golden ratio, spiral, diagonals, grid, none), <kbd>Shift</kbd>+<kbd>O</kbd> turns the spiral; masks: the chosen one in red; retouching: the outlines |
| <kbd>[</kbd> <kbd>]</kbd>, <kbd>Shift</kbd>+wheel | a smaller, a larger brush or stroke |
| <kbd>Up</kbd>, <kbd>Down</kbd> | print: a step less exposure, lighter; a step more, darker |
| <kbd>Page Up</kbd>, <kbd>Page Down</kbd> | print: half a grade harder, softer (black and white) |
| <kbd>X</kbd> | retouching: another source |
| <kbd>P</kbd> | cropping: [the perspective's lines](crop.md#straighten-a-building), drawn along what should be upright or level |
| <kbd>Delete</kbd>, <kbd>Backspace</kbd> | delete the chosen mask, stroke or line |
| <kbd>Ctrl</kbd>+<kbd>C</kbd>, <kbd>Ctrl</kbd>+<kbd>V</kbd> | masks: copy them, paste them on the selected frames |
| drag outside the outline | cropping: turn the picture; with <kbd>Shift</kbd>, in half-degree steps |
| <kbd>Ctrl</kbd>+drag | cropping: draw a line that should be level or upright, the picture is turned to make it so; with a brush: erase |

## Scanning

| Key | Does |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>P</kbd> | the Scan screen; pressed again there, preview the holder |
| <kbd>Ctrl</kbd>+<kbd>Enter</kbd> | on that screen: scan the frames of the preview; the roll comes back on the sheet with the first one |
| <kbd>R</kbd>, <kbd>Shift</kbd>+<kbd>R</kbd> | on that screen: turn the preview right, left, on the screen only |
| <kbd>Delete</kbd> (or <kbd>Backspace</kbd>), arrows | remove, move the selected frame of the holder (<kbd>Shift</kbd>: 1 mm) |

## Actions without a key

These have none until you [give them one](#change-a-key); the
[list of actions](#find-an-action) has them too.

| | Actions |
|---|---|
| Display | Show all the frames, Show the frames kept, Show the rejected frames |
| Frames | Leave the frames out of the analysis; Bring the frames to the roll, their look kept; Bring the frames to the roll, their settings kept |
| Selection | Invert the selection, Select the frames with their own settings, Select the frames off the roll, Select the dusty frames, Select the soft frames, Select the rejected frames |
| Crop | Turn the outline, Draw a level line, Straighten the perspective by itself, Straighten the verticals only, Reset the crop |
| Masks | Draw a circle, Draw a gradient, Paint a mask |
| Print | Test strip of the exposure, Test strip of the grade |
| Scan | Eject the holder |
| Roll | New roll…, Import pictures…, Recompute the roll, Renumber the frames…, Protect the scans…, Keep a version… |
| Libraries | Edit the recipes…, Edit the signatures…, Edit the borders…, Manage the presets…, Save these settings as a preset… |
| Application | Show the performance, Show the report, Open the user guide |

## The mouse

- <kbd>Ctrl</kbd>+**wheel over a setting** moves it a step a notch
  (with <kbd>Shift</kbd> too: a fine step). Alone, the wheel scrolls the
  panel, whatever it is over.
- A **click on a setting's number** lets you type it, with a point or a
  comma; <kbd>Enter</kbd> ends it.
- A **double-click on a setting's name or its slider** sets it back to
  its default (a frame's: to the roll's).
- A **right click on a frame** of the sheet or the filmstrip turns
  it, copies or pastes its settings, resets them, or deletes the frame.
- <kbd>Ctrl</kbd>+**wheel** over the sheet makes its frames larger
  or smaller.
- In the frame view and on the Scan screen: the wheel zooms, a drag (with
  <kbd>Space</kbd> held, or the right or middle button on the scan's
  frames) moves the image.

A short note over the view says what a key did.
