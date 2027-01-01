# Set the exposure and the contrast

Work on the **whole roll** first: the frames were analysed together, and
one setting usually suits them all. Then give a frame its own settings when
it needs them: double-click it.

## By the sliders

1. **Exposure**: automatic by default. Moving the slider sets it by hand,
   in stops; the dot before its name goes back to automatic.
2. **Contrast**: more or less, around middle gray.
3. **Local tone**: opens the shadows and holds the skies, as a printer
   dodges and burns.
4. **Highlights** and **Shadows**: the light areas alone, or the dark ones. See
   [below](#a-pale-sky-a-dark-corner-highlights-and-shadows).
5. **Clarity**: brings out texture, bark or clouds, without a halo.

![Local tone at 0, 0.5 and 1](images/local-tone.webp)
*Local tone at 0, at 0.5 (the default) and at 1: the sky and the dome come back.*

The histogram at the top of the panel shows what is clipped. To see what a
change did, **Before/after** (<kbd>A</kbd>):

![Before and after](images/compare.webp)
*More contrast. Before on the left, after on the right.*

## By eye: the variants {#by-eye-the-ring}

You know what you want when you see it? **Variants** (<kbd>G</kbd>), then
**Tone**, shows the frame among eight variants: lighter on top, darker
below, less contrast on the left, more on the right. Click the best one,
and the variants start again around it. On black and white, they are always
in tone.

![The variants in tone](images/ring-tone.webp)
*The variants in tone: exposure up and down, contrast left and right.*

Its **step** (0.1, 0.2 or 0.4) moves the exposure by that many stops and
the contrast by as much. A click sets the **Exposure** and the **Contrast** of
this frame alone. The whole roll's are set on the [sheet](light-table.md), no frame selected.

In black and white, **Stops** instead of **EV** goes by stops under the enlarger and
by half grades: see [Print as under the enlarger](darkroom.md).

## One part of the picture

A sky too light, a face in the shade: **Masks** (<kbd>M</kbd>), see
[Lighten or darken a part of the picture](masks.md).

## A pale sky, a dark corner: highlights and shadows

**Highlights** and **Shadows** (in **Tone**) move the light areas alone, or the
dark ones, as a printer burns in a sky and holds back a dark corner:

- **Highlights** below 0 brings back a sky that is nearly white; above 0, it makes
  the light areas lighter.
- **Shadows** above 0 opens what lies in the dark; below 0, it deepens it.

Middle gray, the texture within each area and the colors stay. **Local tone** does
both at once, and is on by default: use these two where one end only is to move.
For one sky among others, a [mask](masks.md).

## Black and white points: the pipette

A negative's black and white points (in the settings' **Essentials**) are
automatic by default, an **A** before their name: measured on the roll, a small
share of its pixels clipped (**Black clip %**, **White clip %**, under
**Tone**, **More…**).

**With the pipette**, on what should be black or white:

1. Click the pipette by the point's name, or press <kbd>I</kbd> (twice for the
   white point). The frame view opens on the positive: the selected frame, else
   the first.
2. Click what should be black (a deep shadow), or white (a highlight with no
   detail, a white wall). The film's densities there, over 0.3 mm, become the
   point. <kbd>Escape</kbd> puts the pipette down, nothing changed.

Taken from the sheet with no frame selected, the pipette sets the whole roll, and the sheet then comes back;
taken from a frame's own settings, that frame. On color film, the point is also
made neutral: a gray wall picked as white comes out without a cast.

**With the sliders**: click the **A**. The values measured stay, as densities of
the film above its base (R, G, B for color), and can be dragged. The slider
above them moves every channel alike: their balance, the color a pick made
neutral, stays. <kbd>Ctrl</kbd>+wheel over it does the same, as do <kbd>Up</kbd> and
<kbd>Down</kbd> once its name is clicked, or <kbd>3</kbd>, <kbd>4</kbd>
pressed. Moved while automatic, it sets the point.

A white point set is white: the automatic exposure is then 0 (the point
picked just under white, the shoulder above it). **Exposure** still moves
it.

![The curve and the pipette](images/curve-pick.webp)
*A curve on the roll, its histogram behind; the pipette waiting for a click on what should be black.*

## The curve

**Curve** (in **Tone**) changes the positive's gray levels. **Graph** shows or
folds its graph, as wide as the panel: across, the level as it was; up, as it
becomes; the roll's histogram (or the frame's) behind.

- **A point**: click to add it, drag it; double-click or right-click it to
  remove it.
- **More contrast**: an S, a point lowered in the shadows, one raised in the
  highlights.
- **Gray blacks, dimmer whites**: lift the left end, lower the right one.
- **Take it all away**: the round arrow at the end of its row.

It acts on the luminance: colors keep their hue, and a bright color is held in
rather than clipped.

### The classic curves, and yours

The list on the curve's row starts from a classic curve: Linear, Low contrast,
Medium contrast, Strong contrast, Matte (gray blacks, dimmer whites), Brighter,
Darker, Open shadows; then your own. It shows which one the curve is, or
"custom" once moved.

**Save…**, under the graph, keeps the curve under a name of yours, for any
roll; **Remove** forgets the one shown. Your curves are in
[`curves.toml`](files.md#curvestoml-your-curves). A roll keeps
the points of the one chosen, not its name: it renders the same on another
computer.

![The curves to choose from](images/curve-presets.webp)
*The classic curves, then the user's.*

## Darker corners: the vignette

**Vignette** (in **Tone**) burns the corners in, as a printer does to hold
the eye in the picture: at -1, they get one stop less. To the right, it
lights them up, against a lens that darkened them. It follows the crop, and
0 takes it away. **Vignette size** is how much of the picture it leaves
alone: raise it to keep the effect to the corners, lower it for a softer
fall-off. While you crop, the scan is shown without it.

## At the command line

```sh
plenka convert 2026-014/ --exposure 0.5 --contrast 0.2 --local 0.7
plenka convert 2026-014/ --curve medium-contrast
plenka convert 2026-014/ --highlights -0.5 --shadows 0.3
plenka convert 2026-014/ --vignette -0.7
```

The values and their defaults are in [Tone](converting.md#tone).
