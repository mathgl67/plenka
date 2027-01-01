# The settings file: plenka.toml

A roll's settings are kept in `plenka.toml`, next to its scans, so that the
roll is rendered the same way every time: by the interface, which writes
it, and by `plenka convert`, which reads it (or another file given with
`--settings`).

The keys are the [options of convert](converting.md#options) without their
`--`; `[frames.N]` holds what frame N does differently (N is the number in
its file name):

```toml
contrast = 0.1
rotate = "auto"
export = ["tiff", "web"]            # an option given several times
dust = true                         # a switch
frame-size = "half"                 # the roll's format, for the crop
ratio = "3:2"                       # the pictures' proportions
film = "negative"                   # or "slide"

[frames.7]
exposure = 1.2   # this frame only
rotate = 180
ratio = "free"   # cropped by hand, any proportions
dust = false
```

It can be edited by hand: the interface keeps its comments and its order.

## Which value wins

From the weakest to the strongest:

1. the defaults;
2. the file's roll settings;
3. the command line's [`--preset`](presets.md#at-the-command-line);
4. its other options;
5. a frame's own values in `[frames.N]`.

## A frame's own settings

A frame may set how it is rendered:

| | Keys |
|---|---|
| Tone | `exposure`, `contrast`, `black-point`, `white-point`, `shoulder`, `curve`, `local`, `highlights`, `shadows`, `clarity`, `vignette`, `vignette-size`, `toning` |
| Color | `balance`, `balance-shadows`, `balance-highlights`, `saturation`, `vibrance`, `preserve-hue`, `slide-color` |
| Geometry | `crop`, `picture`, `ratio`, `angle`, `perspective`, `stretch`, `deskew`, `rotate`, `mirror` |
| Sharpness and grain | `grain`, `color-noise`, `deblur`, the `sharpen` options |
| Cleaning | the `ice` and `dust` options, `retouch` (its [strokes](retouch.md)) |
| A part of the picture | `zone` (its [masks](masks.md)) |
| Export | `signature` (one of [`signatures.toml`](signatures-file.md), or `none`), `border` (one of [`borders.toml`](borders-file.md), a border's own values such as `"width=5,color=black"`, or `none`) |

The rest (the roll's analysis, the outputs) is the roll's, and so are
`frame-size` and `film`.

`perspective-lines`, a frame's too, keeps the [lines drawn](crop.md#straighten-a-building)
to be taken up again: the conversion only reads `perspective`, `stretch` and
`angle`.

`reject = true`, a frame's too, leaves the frame out of what is written; it
still counts in the roll's analysis ([rejected frames](light-table.md)).
`uncounted = true` does the reverse: written, but left out of the analysis.

`reference`, written by the interface, keeps the roll's analysis a frame was
[set on](scan-rolls.md#a-frame-set-while-the-roll-grows); `plenka convert` reads
it too. Remove the line and the frame follows the roll.

`export` names the roll's [recipes](exporting.md#recipes). `format`,
`resize`, `extra`, `color-space`, `output-depth`, `compression` and
`jpeg-quality` only apply to `plenka convert -o`: the export takes them
from its recipes.

## Errors

A key that is not an option, or a value the option refuses, stops the
conversion with its place in the file.

## History

The interface keeps earlier versions of the file in `.plenka/history/`:
see [History](history.md#earlier-versions).
