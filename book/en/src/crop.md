# Crop, straighten and turn

plenka already straightens each frame, cuts it to its picture and turns it
the way the camera was held. This page is for when you want something else.

## Turn a frame

A frame is on its side or upside down: <kbd>R</kbd> turns it a quarter turn
right, <kbd>Shift</kbd>+<kbd>R</kbd> left. It also is in the menu of a
right click on the frame. Text reads backwards? The film was loaded
emulsion side up: tick **Mirror** for the whole roll.

How the automatic turn chooses, and how to correct it at the command line:

By default (`--rotate auto`) the positives are turned the way the camera
was held; `--rotate 0` keeps them as scanned. Each side
of each frame is measured: how bright the positive is there, how smooth
(sky, ceilings and walls above, a busier ground below) and, on color film,
how blue (the sky). A frame takes the side its cues point to, pulled
towards the side most frames of the roll point to: a roll shot with the
camera held one way follows it unless a frame clearly says otherwise.

The choices are printed; correct a frame by its number:
`--rotate auto,10=270`. A list gives one angle per frame, the last one
repeating: `--rotate 180,180,90`.

> [!NOTE]
> On the sample rolls it is right on 47 of 52 frames. A portrait among
> many landscapes is often missed: one frame must say more than the whole
> roll.

## Crop to a ratio

**Crop picture** (<kbd>C</kbd>) crops on the positive: the whole
frame is rendered, turned as it will be, with the picture's outline over it
and a guide drawn inside (the thirds, unless another is chosen). Drag its
edges, or the whole of it; <kbd>Enter</kbd>, <kbd>Escape</kbd>, <kbd>C</kbd> or **Done** ends it.

![Cropping on the positive](images/crop.webp)
*A square (6x6) cut from a 3:2 frame.*

The side panel, in place of the settings (over them in the Negative view),
holds the picture to proportions:

- **Ratio**: a film format (135, half, XPan, 645, 6x6, 6x7, 6x9, 4x5…), a
  common ratio (3:2, 4:3, 5:4, 1:1, 16:9, 2:1), **Custom…** for any W:H
  (7:5, 2.35:1), or **free**. The roll's frame size, when it is set, comes
  first.
- The ratio is long side to short and follows the picture: the same 3:2
  for a landscape and a portrait frame. The picture, found or drawn, is cut
  to it about its center; dragged, its other side follows.
- **Ratio for** **the whole roll** or **this frame**: the ratio chosen is
  that of every frame without its own, or of this frame alone. The outline and the angle are always this
  frame's. A frame of a 3:2 roll may
  be 6x6, or **free**: any proportions drawn by hand.
- **Turn**: the picture the other way, portrait for landscape (a vertical
  picture cut from a horizontal frame).

Under the outline, its size in mm and its proportions (`1.50:1 ~3:2`, the
common one it is close to).

**Guide** chooses what is drawn inside the outline: the rule of thirds, the
golden ratio's lines, the golden spiral (**Turn the spiral**, or
<kbd>Shift</kbd>+<kbd>O</kbd>, winds it to another corner), the diagonals,
a grid, or no guide. <kbd>O</kbd> goes to the next one. The choice is kept
between runs.

At the command line: `--ratio 6x6`, `--ratio 3:2`.

## Level a horizon

A horizon that leans, a wall that tilts: the picture can be turned by a few
degrees (up to 45° either way; the frame's menu turns it by quarters). In
the Negative view and while cropping on the positive:

- drag outside the outline: the picture turns around it at once, a fine
  grid over it while you drag; with <kbd>Shift</kbd>, by half degrees;
- **Level**, then draw a line along what should be level (a horizon) or
  upright (a wall); or <kbd>Ctrl</kbd>+drag, without taking the tool. The
  picture is turned to make the line level or upright, whichever it is
  nearer;
- **Angle** in the side panel, to the hundredth of a degree.

The outline keeps its proportions and shrinks just enough that no corner
shows what is outside the picture: the holder and the film's edge, or,
for a picture drawn by hand, what is beyond the scan. The angle is the
frame's own (`angle`, also under **Geometry** in the settings, where the
roll can have one too); **Reset crop** takes it back with the picture.

![The picture turned](images/crop-turned.webp)
*A leaning horizon made level by turning the picture 3.6°, the golden spiral over it: the outline shrinks to stay within the picture.*

## Straighten a building

A camera pointed up makes walls lean towards each other; from the side, a
front gets smaller to one end. In the **Perspective** section of the crop's
panel (<kbd>C</kbd>), these lines are made parallel again, as if the camera
had been held straight:

- **Auto** goes by the straight lines of the picture, upright and level;
  with a horizon alone, it levels the picture.
- **Verticals** puts the upright lines right, those alone, however strong
  the correction. Take it for a front seen from the side: Auto does not know
  which way is up, and may straighten its level lines.
- **Lines** (<kbd>P</kbd>): draw up to four lines along what should be
  upright or level, the edges of a wall or a window. One alone is made
  straight; two of a kind are made parallel; two of each also tell the
  lens's focal length. Drag an end to correct a line; click a line, then
  <kbd>Delete</kbd>, to remove it. <kbd>Escape</kbd> puts the tool down.
- **Vertical** and **Horizontal**, in degrees, to adjust the result or do
  it all by eye.
- **Stretch** makes the picture taller, or wider: a strong correction may
  leave it out of proportion.

![Lines drawn on a church](images/perspective.webp)
*Two lines drawn, on the edge of the tower and on a window: both are upright now, and so is the church. Darkened, what the correction loses.*

The more a picture is corrected, the more is cut from its corners. The
outline moves as well as shrinks to keep the most of it; one you set by hand
stays about its center.

When Auto does nothing, the panel says why: too few straight lines, lines
that lean different ways (trees, people), or a correction over 15°, which
would cut too much to be made without being asked: try **Verticals**, or
**Lines**.

All of it is this frame's own, and **Reset perspective** takes it back with
its lines, and the angle they (or Auto) gave. It applies to DNG files too, as the crop
does.

For a whole roll, `perspective = "auto"` in `plenka.toml`, or
`--perspective auto` at the command line, looks at each frame by itself. It
is off by default: look at the pictures after it. The options are in
[Convert](converting.md#geometry).

## See where the automatic crop fell

**Negative** (<kbd>N</kbd>) shows the negative as scanned and straightened,
with the picture's place outlined and the rest darkened: how the automatic
crop fell. **Positive** goes back.

Drag the outline's edges, or the whole outline, to set the frame's picture
by hand. It is saved as the frame's `picture` setting and replaces the
automatic crop; **Reset crop** (in the side panel) goes back to the automatic one. Drag outside the outline to turn
the picture ([above](#level-a-horizon)); <kbd>Space</kbd>+drag, or the
right button, moves the view.

![The negative view](images/negative.webp)
*The negative view: the outline is the picture the crop keeps.*
