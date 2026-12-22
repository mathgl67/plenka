# Work with slides

Set **Film** to slide before scanning, or give `--film slide`. With
infrared cleaning:

```sh
plenka scan-frames --film slide --ice -o slides/
plenka convert slides/
```

## What is different

`--film slide` (recorded as `film = "slide"` in `plenka.toml` when the roll
is scanned as slides, and **Film** in the interface's settings) does not
invert: the slide's own colors and contrast are kept, and one exposure is
set for the whole roll. Local tone is then off and the highlight shoulder
at 0.85, unless you set them; the film base, film gamma, neutral midtones
and clipping options do nothing.

Scan them as slides too: scanned as color negatives, their skies are
overexposed and their colors wrong.

> [!NOTE]
> Slides have been scanned this way on a V700, but their colors have not
> been compared with a slide on a light table yet. Infrared cleaning may
> mistake Kodachrome's silver traces for dust: use `--no-ice` if it does.

## Slides that turned red

Old slides fade: see [Faded film](color.md#faded-film).
