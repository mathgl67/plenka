# Work with slides

Set **Film** to slide before scanning, or give `--film slide`. With
infrared cleaning:

```sh
plenka scan-frames --film slide --ice -o 2026-016/
plenka convert 2026-016/
```

## What is different

`--film slide` (recorded as `film = "slide"` in `plenka.toml` when the roll
is scanned as slides, and **Film** in the interface's settings) does not
invert: the slide's own contrast is kept, the scanner's colors are
[corrected](#the-scanners-colors), and one exposure is set for the whole roll. Local tone is then off and the highlight shoulder
at 0.85, unless you set them; the film base, film gamma, neutral midtones
and clipping options do nothing.

Scan them as slides too: scanned as color negatives, their skies are
overexposed and their colors wrong.

> [!NOTE]
> Infrared cleaning may mistake Kodachrome's silver traces for dust: use
> `--no-ice` if it does.

## The scanner's colors

A scanner's red, green and blue are not those of a screen: shown as they
are, blue skies and grass are dull. **Slide colors** (`--slide-color 0..1`)
corrects them, 1 by default on slides; grays do not change. `0` gives the
scanner's colors as they are, as plenka did up to 0.4.0. DNG files have the
correction too.

It works on scans of the Epson V700, V750, V800 and V850, which the file
names; on others it does nothing, and `convert` says so. It was measured
with Velvia slides scanned on a V700, against VueScan's scans of the same
slides, not with a color target: use **Saturation** and **Balance** if another
film looks wrong. The pipette by **Balance** makes [what should be
gray](color.md#something-that-should-be-gray) so.

## Slides that turned red

Old slides fade: see [Faded film](color.md#faded-film).
