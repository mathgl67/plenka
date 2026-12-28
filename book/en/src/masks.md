# Lighten or darken a part of the picture

A sky too light, a face in the shade: a **mask** changes one part of the
picture and leaves the rest, as a printer dodges and burns under the
enlarger.

## Draw a mask

Open the frame, then click **Masks** (<kbd>M</kbd>). The side panel shows the
frame's masks instead of its settings.

1. Take a shape: **Circle**, **Gradient** or [**Brush**](#the-brush).
2. Drag on the picture. A circle starts from the middle of what to change, a
   gradient from where the effect is whole to where it ends. Hold
   <kbd>Shift</kbd> for a perfect circle or a straight gradient. A click alone
   sets one of a usual size.
3. Move its sliders in the panel. The mask's area is shown in red until it
   changes something.

Each mask has a pin: drag it to move the mask, or click it to choose the mask.
The chosen one shows its handles: a circle's radii and the ring that turns it,
a gradient's two ends. A drag anywhere else moves the image.

| | |
|---|---|
| point at a pin, or a mask in the list | see where it acts |
| **Always show the mask in red** (<kbd>O</kbd>) | color in red the part of the picture the chosen mask changes, even once it changes something; never in the export |
| the eye | see the picture without this mask |
| **Invert** | act everywhere but on the shape |
| **Follow the edges** | stop at the picture's own edges, [see below](#follow-the-edges) |
| **Tones** | act on the light or the dark tones only, [see below](#only-some-tones) |
| **Grain and sharpness** | soften the grain or sharpen here more than elsewhere (below 0, less); judge it at 100% (<kbd>Z</kbd>) |
| **EV**, **Stops** | how the exposure is counted: in stops of light, or [as under the enlarger](darkroom.md#the-variants-and-the-masks-in-stops), where more darkens (not on slides) |
| double-click a slider | back to its default |
| <kbd>Delete</kbd> | delete the chosen mask |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd> | undo the last gesture |
| <kbd>Escape</kbd> | put the shape back, then leave the tool (as **Done**) |

A mask is always the frame's own, even with several frames selected. It stays
when the frame goes back to the roll's settings; **Clear all** removes them.

## The brush

**Brush** paints a mask by hand: each stroke goes on the same mask, until
<kbd>Escape</kbd> puts the brush down. It also corrects the other shapes:
choose a mask, then, under **Refine with the brush**, **Paint** adds to it and **Erase** takes away from it, a
tree out of a darkened sky for instance.

| | |
|---|---|
| drag, or click | paint a stroke, or a dot |
| <kbd>Ctrl</kbd> held when starting | erase instead (or paint, when erasing) |
| <kbd>[</kbd> <kbd>]</kbd>, <kbd>Shift</kbd>+wheel | a smaller, a larger brush |
| <kbd>Space</kbd>+drag, wheel | move the image, zoom |

While the brush is in hand, the mask is in red over the picture, even once it
changes something: <kbd>O</kbd> takes the red away to judge the effect, and it
hides while a slider moves.

**Brush mm**, **Brush edge** and **Brush opacity** are for the next strokes;
those already painted stay as they are. Going over a stroke again, to paint or
to erase, does not make it stronger: erasing at 0.5 leaves half of the effect
at most, once or ten times.

## Follow the edges

Tick **Follow the edges** and the mask stops at the limits it meets in the
picture: paint a sky roughly, going a little over the roofs and the trees, and
they stay as they were. The red shows the result.

It needs a clear difference of brightness between the two sides, and only
looks near the mask's own edge: what is well inside stays inside. Where there
is no limit, in the middle of a plain sky, the mask's edge gets softer. The
exposure and the other settings do not move the mask.

## Only some tones

A gradient over a sky also darkens the tree in front of it. Open **Tones** and
raise **Darkest**: the mask then leaves alone what is darker, and the tree
keeps its light. Lower **Lightest** instead to act on the shadows alone. The red
shows what is left of the mask while you move them.

**Softness** says how gradually the mask fades beyond these tones. With a strong
exposure, keep it wide: a narrow one leaves visible contours, or makes what was
lighter darker than its surroundings.

The tones are those of the film, from 0 (its black point) to 1 (its white
point): the exposure and the balance do not move the mask. It combines with
**Follow the edges**.

## The same mask on other frames

For a series under the same sky: in the tool, <kbd>Ctrl</kbd>+<kbd>C</kbd> copies the
chosen mask (all of them if none is chosen). Select the other frames, then
<kbd>Ctrl</kbd>+<kbd>V</kbd> adds it to each, at the same place of its picture. Adjust it
frame by frame if need be.

Outside the tool, <kbd>Ctrl</kbd>+<kbd>C</kbd> copies the frame's settings without its
masks.

## In plenka.toml

The masks are written in [`plenka.toml`](settings-file.md), under the frame's
number, where they can be edited too:

```toml
[frames.7]
zone = [
  "gradient:30,4,30,20;exposure=-0.8;clarity=0.3",  # the sky
  "circle:22,31,6,8;feather=0.7;exposure=0.6",      # a face
]
```

A mask is a shape, then what it changes, with `;` between. Several masks
add up. A frame's list replaces the roll's; `zone = []` leaves none.

## The shape

Places are in millimetres of the film, from the top left corner of the
**scan as it was made**: before it is cropped, turned or mirrored. The mask
thus stays on its subject whatever the crop, and at any size of export. The
Negative view (<kbd>N</kbd>) shows the scan that way.

| Shape | |
|---|---|
| `gradient:x0,y0,x1,y1` | whole at the first place and before it, fading to nothing at the second; two places close together give an almost sharp limit |
| `circle:x,y,rx,ry` | an ellipse: its center, its two radii; a fifth number turns it, in degrees |
| `brush` | nothing but its strokes |

`feather=0..1` sets how soft a circle's edge is (0.5), and `invert` turns the
shape inside out. `follow` draws the mask to the picture's edges.
`tones=0.6,1` keeps it to the tones from 0.6 to 1; a third number is the
softness (0.3).

**Strokes** add to any shape, or erase it: `paint=` or `erase=`, then the
brush's diameter in mm, its softness and its opacity (0 to 1), then the
places it goes through. A tree taken out of a darkened sky:

```toml
zone = ["gradient:30,4,30,20;exposure=-0.8;erase=3,0.5,1:41,18 41.5,12 40,7"]
```

Going over a stroke again does not make it stronger.

## What it changes

| Setting | |
|---|---|
| `exposure=-3..3` | in stops |
| `contrast=-1..1` | as [`--contrast`](converting.md#tone) |
| `clarity=-1..1` | texture brought out (clouds, bark), or smoothed below 0 |
| `saturation=-1..1` | color only |
| `balance=r,g,b` | color only, in stops: `0.1,0,-0.1` warms |
| `grain=-1..1`, `sharpen=-1..1` | added to the frame's [`--grain` and `--sharpen`](converting.md): softer grain, more sharpness, or less of them |
| `amount=0..1` | how much of all this is applied (1) |
| `off` | the mask kept, but not applied |

The masks come before the highlights' shoulder: a sky made darker gets its
clouds back rather than turning gray. A linear DNG has none: it is there to
be edited elsewhere.

## At the command line

```sh
plenka convert 2026-014/07.tiff -o sky.tiff --zone "gradient:30,4,30,20;exposure=-0.8"
```

`--zone` is given once per mask, and applies to every frame converted that
has no masks of its own.
