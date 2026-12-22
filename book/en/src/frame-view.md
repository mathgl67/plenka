# The frame view

Double-click a frame (or <kbd>Enter</kbd>) to see it large: the positive as
the export writes it. <kbd>Escape</kbd> or **Light table** goes back.

![The frame view](images/5-frame.png)
*The frame view: the positive, with the frame's settings beside it.*

The frame is read and cleaned once, then rendered at the size the zoom
shows (at full size close up, once the pointer is released), so a setting
changed here shows within a fraction of a second. Each step of the
render is kept, so a setting moved redoes only the steps from its own (the
sharpening alone, for instance). Close up at full size, only the part seen
is rendered, the rest as you move around in it: on a large scan (4x5)
that is a few seconds saved each time, with exactly the pixels the export
writes. The other frames' previews are rendered once it is shown.

Under the frame, the **filmstrip** holds the roll's frames, with the same
marks as the light table (**own**, **dusty**, **soft?**): click one to show
it instead, right-click it for the same menu as on the light table. It
follows the frame shown. **Filmstrip** in the bar (or <kbd>B</kbd>) hides
it, for a larger frame; <kbd>Tab</kbd> hides the side panel too, and
<kbd>F11</kbd> puts the window full screen.

The view edits **this frame**: opening it switches the settings to the
frame's own, and the tag beside the frame's number in the bar says so
(**editing this frame**, in the accent). Click it, or press <kbd>V</kbd>,
to edit the whole roll from here (**editing the whole roll**); back on the
light table, the settings are the roll's again.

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

## Black and white points: the pipette

A negative's black and white points (in the settings' **Tone** group) are
**auto** by default: measured on the roll, a small share of its pixels
clipped (**Black clip %**, **White clip %**). Untick **auto** to set them:
the values measured stay, as densities of the film above its base (R, G, B
for color), and can be dragged. The slider above them moves every channel
alike (their balance, the color a pick made neutral, stays), as do the
mouse wheel over it and <kbd>Page Up</kbd>/<kbd>Page Down</kbd> once its
name is clicked; moved while **auto**, it sets the point.

**Pick** takes up the pipette: the frame view opens on the positive (the
selected frame, else the first) and waits for a click. Click what should
be black (a deep shadow), or white (a highlight with no detail, a white
wall): the film's densities there, over 0.3 mm, become the point, of the
whole roll or of the frame when **Frame N** is chosen. On color film, the
point is also made neutral: a gray wall picked as white comes out without
a cast. <kbd>Escape</kbd> puts the pipette down.

A white point set is white: the automatic exposure is then 0 (the point
picked just under white, the shoulder above it). **Exposure** still moves
it.

![The curve and the pipette](images/6f-curve-pick.png)
*A curve on the roll, its histogram behind; the pipette waiting for a click on what should be black.*

## The curve

**Curve** (in **Tone**) changes the positive's gray levels: across, the
level as it was; up, as it becomes; the roll's histogram (or the frame's)
behind. Click to add a point, drag it; double-click or right-click a point
to remove it. The ends move up and down: lift the left one for gray
blacks, lower the right one for dimmer whites. An S (a point lowered in
the shadows, one raised in the highlights) gives more contrast. It acts on
the luminance: colors keep their hue, and a bright color is held in rather
than clipped. The round arrow at the end of its row takes it away. The
graph is as wide as the panel; **Preset** and **Save…** are under it.

**Preset** starts from a classic curve: Linear, Low contrast, Medium
contrast, Strong contrast, Matte (gray blacks, dimmer whites), Brighter,
Darker, Open shadows; then your own. It shows which one the curve is, or
"custom" once moved. **Save…** keeps the curve under a name of yours, for
any roll; **Remove** forgets the one shown. Your curves are kept in your
configuration folder (`curves.toml` next to `recipes.toml`, see
[Exporting](export.md)); a roll keeps the points of the one chosen, not
its name, so it renders the same on another computer.

![The curves to choose from](images/6g-curve-presets.png)
*The classic curves, then the user's.*

## Negative: the crop by hand

**Negative** (<kbd>N</kbd>) shows the negative as scanned and straightened,
with the picture's place outlined and the rest darkened: how the automatic
crop fell. **Positive** goes back.

![The negative view](images/7-negative.png)
*The negative view: the outline is the picture the crop keeps.*

Drag the outline's edges, or the whole outline, to set the frame's picture
by hand. It is saved as the frame's `picture` setting and replaces the
automatic crop; **Reset crop** (on the crop bar, or in the frame's
settings) goes back to the automatic one. Drag outside the outline to turn
the picture ([below](#turning-the-picture)); <kbd>Space</kbd>+drag, or the
right button, moves the view.

## Crop: on the positive, to a ratio

**Crop picture** (<kbd>K</kbd>) crops on the positive instead: the whole
frame is rendered, turned as it will be, with the picture's outline over it
and a guide drawn inside (the thirds, unless another is chosen). It is the same outline as on the negative,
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

**Guide** chooses what is drawn inside the outline: the rule of thirds, the
golden ratio's lines, the golden spiral (**Turn the spiral**, or
<kbd>Shift</kbd>+<kbd>O</kbd>, winds it to another corner), the diagonals,
a grid, or no guide. <kbd>O</kbd> goes to the next one. The choice is kept
between runs.

## Turning the picture

A horizon that leans, a wall that tilts: the picture can be turned by a few
degrees (up to 45° either way; the frame's menu turns it by quarters). In
the Negative view and while cropping on the positive:

- drag outside the outline: the picture turns around it at once, a fine
  grid over it while you drag; with <kbd>Shift</kbd>, by half degrees;
- **Level**, then draw a line along what should be level (a horizon) or
  upright (a wall); or <kbd>Ctrl</kbd>+drag, without taking the tool. The
  picture is turned to make the line level or upright, whichever it is
  nearer;
- **Angle** on the crop bar, to the hundredth of a degree.

The outline keeps its proportions and shrinks just enough that no corner
shows what is outside the picture: the holder and the film's edge, or,
for a picture drawn by hand, what is beyond the scan. The angle is the
frame's own (`angle`, also under **Geometry** in the settings, where the
roll can have one too); **Reset crop** takes it back with the picture.

![The picture turned](images/6h-crop-turned.png)
*Turned by 3°: the outline shrunk to stay within the picture, the golden spiral in it.*

## The background

The pictures are shown on a mat of middle gray, a gray card's 18 %, a
margin around each (the rest of the window follows the theme): on white a
picture looks darker and duller, on black lighter and more contrasted, than
it will on paper or on another screen. The three squares at the right of
the top bar, or <kbd>J</kbd>, show it on black or on white instead, to see
how it will look there. The light table, the filmstrip and the frame view
share the choice, which is kept between runs.
