# Set the color

## A cast: the variants {#a-cast-the-ring}

**Variants** (<kbd>G</kbd>) shows the frame in the middle, with six variants
around it: redder, yellower, greener, more cyan, bluer, more magenta. Click
the one that looks right: its color becomes the frame's, and the variants
start again around it. Click until the middle looks right.

![The variants](images/ring.webp)
*The variants: the frame in the middle, marked **Current** (its balance in its hover text).*

- **Color**, **Tone** and **step** are on a second row under the bar.
  **step** chooses how far a click moves the color: 0.05, 0.1 or 0.2
  stops.
- Each step keeps the brightness: what one channel gains, the others lose.
  Two opposite clicks (bluer, then yellower) cancel.
- A click sets the **Balance** of this frame alone. For the whole roll's, move
  **Balance** on the [sheet](light-table.md).

At the command line, the same setting is `--balance`, in stops for red,
green and blue: `--balance 0,-0.15,0` removes a green cast,
`--balance 0.1,0,-0.1` warms.

## Something that should be gray

Click the pipette by **Balance** (or <kbd>I</kbd>: on a negative, the third one,
after black and white; on a slide, the only one), then what should be gray in
the picture: a road, a stone, a cloud, a gray card. The balance that makes it
gray is set, its brightness kept, for the whole roll when the
pipette is taken from the [sheet](light-table.md) with no frame selected, or for the frame when it is
taken from the frame's own settings. Neither the
deepest shadows nor a vivid color will do: plenka says so and changes nothing.

A thing gray by itself may be colored by its light: snow in the shade is blue, a
wall in the evening orange. Made gray, the light is lost; go back a little
with the variants.

On a negative that holds a white wall or a deep shadow, pick it with the other
[pipette](tone.md#black-and-white-points-the-pipette): the point becomes
white or black, and neutral too.

## A cast in the shadows or the highlights only

Green shadows under good highlights, a violet sky over a neutral ground: the
layers of the film did not follow one another, and one balance for the whole
picture only moves the cast elsewhere. Set **Balance** first, on the midtones,
then **Shadow balance** or **Highlight balance** (in **Color**): the three sliders of each act
there alone, in stops, and middle gray stays as it is. To take a green cast
away, lower G; a violet one, raise G.

At the command line: `--balance-shadows 0,-0.2,0`, `--balance-highlights 0,0.1,0`.

## Livelier colors

- **Vibrance** raises the muted colors only: foliage and skin gain, vivid
  colors stay as they are. Start with it.
- **Saturation** raises them all.
- **Keep hue** keeps bright colors from turning as they near white: an
  orange sunset stays orange instead of going yellow.

## Faded film

The dyes of old color film fade, each at its own pace, while a stain rises: old
Ektachromes turn red or magenta, old negatives lose a layer's contrast.

**Faded colors** (`--restore`) brings them back: `1` goes the whole way, `0`
(the default) leaves the rendering as it was.

- Each layer's densities are matched back to the least faded layer's (green on
  a negative). The dense parts, which lost more, come back from further.
- It is measured over the near-gray pixels of the whole roll: strongly colored
  subjects do not vote.
- A negative also gets back the contrast it lost, and the colors are made
  livelier as much as the film faded.
- A slide is restored half on its own (it fades by how long it was projected),
  half as the roll.

On film that did not fade it acts as a strong gray balance over the roll:
a roll that mixes warm interiors with daylight comes out cooler in
daylight. Keep it for faded film.

> [!NOTE]
> Tried on synthetic faded film and on slides scanned with a cast, not yet
> on a really faded roll: a scan of one is welcome.

## Colors for editing

To go on in a photo editor, export in Adobe RGB or ProPhoto with a [recipe
of yours](exporting.md#recipes): they keep saturated colors that sRGB
clips. See [Color spaces](output-formats.md#color-spaces).
