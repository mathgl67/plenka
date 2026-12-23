# Lighten or darken a part of the picture

A sky too light, a face in the shade: a **mask** changes one part of the
picture and leaves the rest, as a printer dodges and burns under the
enlarger.

> [!NOTE]
> The interface shows and exports the masks, but does not draw them yet:
> for now they are written in the roll's `plenka.toml`, or given to
> `plenka convert`.

## A mask for a frame

In [`plenka.toml`](settings-file.md), under the frame's number:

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
so stays on its subject whatever the crop, and at any size of export. The
Negative view (<kbd>N</kbd>) shows the scan that way.

| Shape | |
|---|---|
| `gradient:x0,y0,x1,y1` | whole at the first place and before it, fading to nothing at the second; two places close together give an almost sharp limit |
| `circle:x,y,rx,ry` | an ellipse: its center, its two radii; a fifth number turns it, in degrees |
| `brush` | nothing but its strokes |

`feather=0..1` sets how soft a circle's edge is (0.5), and `invert` turns the
shape inside out.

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
| `amount=0..1` | how much of all this is applied (1) |
| `off` | the mask kept, but not applied |

The masks come before the highlights' shoulder: a sky made darker gets its
clouds back rather than turning gray. A linear DNG has none: it is there to
be edited elsewhere.

## At the command line

```sh
plenka convert 2026-014/2026-014-07.tiff -o sky.tiff --zone "gradient:30,4,30,20;exposure=-0.8"
```

`--zone` is given once per mask, and applies to every frame converted that
has no masks of its own.
