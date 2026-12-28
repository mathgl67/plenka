# Print as under the enlarger

You know the darkroom better than the sliders? **Print** (<kbd>T</kbd>), in the
frame view, sets a negative with an enlarger's two controls: the **exposure
time**, in stops, and the paper's **grade**. It writes the frame's own
**Exposure** and **Contrast**, and nothing else: the settings show them, and you
go from one to the other as you like.

As on paper, **more exposure darkens**.

## Find the highlights, then the shadows

1. Open the frame and press <kbd>T</kbd>.
2. Under **Test strip**, choose **Exposure time**: seven prints side by side, from
   the lightest to the darkest. Click the one whose highlights are right.
3. Choose **Grade**: seven grades, from the softest to the hardest. Click the
   one whose shadows are right.
4. Refine: a finer **step** (1/6, 1/12), **Lighter** and **Darker**, **Softer** and
   **Harder**.

The highlights stay where the exposure put them when the grade changes: plenka
corrects the exposure, as a calibrated set of filters does. What it holds is a
white that begins to hold texture (a density of 0.10 on the paper). The
correction is written under the grade.

| | |
|---|---|
| <kbd>Up</kbd>, <kbd>Down</kbd> | a step darker, a step lighter |
| <kbd>Page Up</kbd>, <kbd>Page Down</kbd> | half a grade harder, softer |
| **As the roll** | back to the roll's exposure and contrast: 0 stops |
| <kbd>Escape</kbd> | the strip put away, then the tool |

The stops count from the roll's own exposure. A **≈** says that the value is
between two steps: set by a slider, for example.

## Test strips

**Whole picture** gives each print a band of the picture, as a strip exposed by
moving a card. **One place** shows the same place seven times: click or drag on
the small picture to choose it, on the highlight that matters for the exposure, on
a shadow for the grade. Each of the two strips keeps its place while you stay on
the frame.

The grades go by halves around the one the frame has. **Whole grades** shows them
from 00 to 5, for a first look.

A strip stays as it is once you click a print: click another to compare. A
print that is gray and empty is beyond what **Exposure** can do.

## The variants and the masks in stops

- [**Variants**](tone.md#by-eye-the-ring) (<kbd>G</kbd>), in black and white: **Stops**
  instead of **EV** puts a step of exposure up and down, half a grade left and
  right, the highlights held.
- [**Masks**](masks.md) (<kbd>M</kbd>): with **Stops**, **Local exposure** counts as
  under the enlarger. Burnt in, +1/3, darkens; dodged, -1/3, lightens.

The choice is the same for both, and is remembered.

## What a grade is here

The grades are those of a paper in general, by their ISO range R: 180 for grade
00, 110 for 2, 40 for 5. plenka works out the contrast that gives this range on
your film. So the same **Contrast** is not the same grade on two rolls, and a negative
that is itself soft needs a harder grade, as in the darkroom. No paper's own
curve is imitated.

- **Color negatives** have the exposure and its strips, not the grades. **Slides**
  have none of this: they are not printed from a negative.
- [**Local tone**](tone.md) softens the large areas, a sky above all, and so
  makes the hard grades look less hard. Set it to 0 for a straight print.
- A **DNG** takes the exposure but not the contrast, so without the grade that goes with it.
  Export a TIFF or a JPEG to keep the print.
