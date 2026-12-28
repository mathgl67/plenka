# Retouch dust, hairs and scratches by hand

What [the cleaning](dust.md) leaves, a hair on a face, a scratch across a
sky, dust on black and white film, is covered by hand: a clean place nearby is
laid over the defect.

## Cover a defect

Open the frame, then click **Retouch** (<kbd>S</kbd>). Zoom in to 100%
(<kbd>Z</kbd>): defects are judged there.

1. Set the width, a little more than the defect's: <kbd>[</kbd>
   <kbd>]</kbd>, <kbd>Shift</kbd>+wheel, or **Width mm** in the panel.
2. Click a speck. For a hair or a scratch, paint along it.
3. Look at the result. The amber outline is what you covered, the dashed one
   the clean place it was covered with.

If the clean place is badly chosen, drag the dashed outline to a better one,
or press <kbd>X</kbd> for another.

> [!TIP]
> Keep strokes narrow. A wide one laid across an edge, a branch against the
> sky, smears it.

## Heal or Clone

| | |
|---|---|
| **Heal** | the grain of the clean place, with the tone of what is around the defect: for nearly everything |
| **Clone** | the clean place copied as it is: along an edge, or on a pattern, where you choose the source yourself |

**Softness** sets how soft the stroke's edge is.

## Change a stroke

Click a stroke to choose it. Then:

| | |
|---|---|
| drag it | move it, with its clean place |
| drag the dashed outline | choose another clean place |
| the panel | change its kind, its width, its softness |
| <kbd>X</kbd>, **Another source** | let plenka find another clean place |
| <kbd>Delete</kbd>, **Delete stroke** | remove it |
| <kbd>O</kbd> | hide or show the outlines |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd> | undo, one gesture at a time |

<kbd>Space</kbd>+drag moves the image. <kbd>Escape</kbd> lets go of the
stroke, then leaves the tool. **Clear all** removes every stroke of the frame.

Strokes belong to one frame: they are not copied with its settings, and
**Reset frame** keeps them. They stay on their defect when you crop,
straighten or turn the picture.

## Not in the DNG

The strokes are in the TIFF and JPEG positives. A
[DNG](output-formats.md#dng) is a raw, made to be edited again: it is left
without them, as it keeps the specks `--dust` removes. The infrared cleaning
is in it.

## In plenka.toml and at the command line

The strokes are written in [`plenka.toml`](settings-file.md), under the
frame's number:

```toml
[frames.7]
retouch = [
  "heal:0.3:12.4,8.1",                                 # a speck
  "heal:0.2:20,5 21.5,6.2 22,8;from=0.8,-0.4",         # a hair
  "clone:0.4:30.2,15;from=0,1.2;feather=0.5",
]
```

Each is its kind, its width in mm, then the places it goes through, in mm
from the top left corner of the scan as it is in the file, before it is
straightened, cropped or turned.

| After it, with `;` | |
|---|---|
| `from=<right>,<down>` | how far the clean place is, in mm; `heal` finds one without it, `clone` needs it |
| `feather=<0 to 1>` | the softness, 0.3 by default |

`plenka convert` takes the same with `--retouch`, once per stroke; it is
meant for one frame:

```sh
plenka convert 2026-014/07.tiff -o 07-positive.tiff --retouch "heal:0.3:12.4,8.1"
```

A width goes up to 5 mm, and a frame has 1000 strokes at most.
