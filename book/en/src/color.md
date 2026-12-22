# Set the color

## A cast: the ring

**Ring** (<kbd>G</kbd>) shows the frame in the middle, with six variants
around it: redder, yellower, greener, more cyan, bluer, more magenta. Click
the one that looks right: its color becomes the frame's, and the ring
starts again around it. Click until the middle looks right.

![The ring](images/ring.webp)
*The ring: the frame in the middle, marked **Current** (its balance in its hover text).*

- **Color**, **Tone** and **step** are on a second row under the bar.
  **step** chooses how far a click moves the color: 0.05, 0.1 or 0.2
  stops.
- Each step keeps the brightness: what one channel gains, the others lose.
  Two opposite clicks (bluer, then yellower) cancel.
- A click sets **Balance**: the whole roll's, or the frame's when
  **Frame N** is chosen in the settings or the frame has its own balance.

At the command line, the same setting is `--balance`, in stops for red,
green and blue: `--balance 0,-0.15,0` removes a green cast,
`--balance 0.1,0,-0.1` warms.

## Something that should be gray

If the picture holds a white wall or a deep shadow, pick it with the
[pipette](tone.md#black-and-white-points-the-pipette): the point becomes
white or black, and neutral too.

## Livelier colors

- **Vibrance** raises the muted colors only: foliage and skin gain, vivid
  colors stay as they are. Start with it.
- **Saturation** raises them all.
- **Keep hue** keeps bright colors from turning as they near white: an
  orange sunset stays orange instead of going yellow.

## Faded film

The dyes of old color film fade, each at its own pace and not in
proportion (the dense parts lose more), while a stain rises: old
Ektachromes turn red or magenta, old negatives lose a layer's contrast.
`--restore 0..1` (**Restore faded colors** in the interface) matches each
layer's densities back to the least faded layer's (green on a negative),
measured over the near-gray pixels of the whole roll, so strongly colored
subjects do not vote. A faded negative also gets back the contrast it
lost, and the colors are made livelier as much as the film faded. Each
slide is restored half on its own (slides fade by how long each was
projected), half as the roll. `1` goes the whole way, `0` (the default)
leaves the rendering as it was.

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
