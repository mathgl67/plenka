# plenka convert

The linear scans hold everything, so a roll can be converted again at any
time, without scanning:

```sh
plenka convert 2026-014/
plenka convert 2026-014/ --export jpeg --export dng
plenka convert 2026-014/ -o elsewhere/ --format jpeg --resize 2048
plenka convert 2026-014/03.tiff -o frame3.jpg
```

- A roll's folder stands for its frame scans.
- Without `-o`, the roll is exported by its [recipes](exporting.md#recipes)
  (the `export` key of its `plenka.toml`, else the recipes exported by
  default), each into its folder of the roll: `2026-014/tiff/`… `--export`
  names the recipes instead; with `-o` too, their folders go there.
- With `-o` and no `--export`, the positives are written as the options
  say (`--format`, `--resize`, `--extra`…): with several scans `-o` is a
  directory (created if missing), with one a file name, `.tiff`, `.jpg` or
  `.dng` (`-o photo.jpg` picks JPEG), or a directory ending with `/`.
  Without `-o`, or with `--export`, these options are refused: the recipes
  decide.
- Files already there are replaced; a line says how many.
- `<name>-ir.tiff` next to a scan is used as its infrared pass (`--no-ice`
  to skip it). Infrared passes, previews and positives are skipped:
  `2026-014/*.tiff` takes the frames only.
- The roll's [`plenka.toml`](settings-file.md) is read if it is there:
  the settings made in the interface apply.

What the conversion does, step by step, is in [From negative to
positive](conversion.md).

## Options

`plenka convert -h` lists the everyday options, `--help` all of them.

The options below are also settings of the interface and keys of
[`plenka.toml`](settings-file.md) (without their `--`), except `--no-ice`,
`--contact`, `--roll` and `--settings`, which are for one run.

### Tone

| Option | Default | |
|---|---|---|
| `--exposure auto\|<stops>` | auto | auto puts the log-average at 18% gray, but less on bright scenes (white interiors, backlit sun) so that their brightest 5% keep detail; `0` puts white on the brightest highlight |
| `--contrast -1.5..4` | 0 | contrast around middle gray (the tones' slope × (1 + contrast/2)), on the luminance so hues stay. Past 1, as hard as the hardest papers; the interface's slider goes from -1 to 1, its box takes the rest |
| `--curve x:y,…` | none | a point [curve](tone.md#the-curve) on the positive's gray levels, or a classic one by its name: see [under the table](#the-values-of---curve). Not on DNG |
| `--black-point auto\|<d>\|r,g,b` | auto | negatives: the film density (above the base) rendered black: one value for B&W, r,g,b for color (the shadows made neutral). auto: measured on the roll (`--black-clip`) |
| `--white-point auto\|<d>\|r,g,b` | auto | the same for white (the highlights made neutral). A white point set is white: the automatic exposure is then 0 |
| `--local 0..1` | 0.5 | local tone, as a printer dodges and burns: large bright and dark areas move towards middle gray, fine detail stays, no halo around windows. White interiors keep their texture, rooms against a window open up, white skies get their clouds back. `0` off, `1` looks flat |
| `--highlights -1..1` | 0 | the light areas alone darker (below 0: a sky nearly white gets its clouds back) or lighter, by up to 1.25 stops; middle gray, the texture and the hues stay. Not on DNG |
| `--shadows -1..1` | 0 | the dark areas alone lighter (above 0) or darker, by up to 2 stops; the same. Not on DNG |
| `--clarity 0..1` | 0 | local contrast: texture of a few hundredths of the picture (a face's modelling, bark, clouds) stands out; strong edges get no halo, grain is left alone, the boost fades in deep shadows and near white. `1` doubles that texture's contrast (at most 1 stop) |
| `--toning <toner>` | none | black and white: the positive colored as by a toner, its tones unmoved: `selenium`, `sepia`, `gold`, `selenium-gold`, or the tints of the shadows and of the highlights, `HUE:STRENGTH,HUE:STRENGTH` (degrees: 30 red, 70 brown, 110 yellow, 145 green, 260 blue, 330 purple; strength 0 to 100). The files are then in color. See [Toning](black-and-white.md#toning). Not on DNG |
| `--vignette -3..3` | 0 | vignette: the exposure added in the picture's corners, in stops. Negative burns them in, as under the enlarger; positive lights them up. It follows the crop, the hues stay, and it comes before the shoulder: a bright sky in a corner gets its tones back. Not on DNG |
| `--vignette-size 0..1` | 0.2 | how much of the picture the vignette leaves alone, from the center (0) to the corners (1); the smaller, the wider and softer the fall-off |
| `--zone <mask>` | none | a part of the picture lighter, darker, livelier: a gradient, a circle or brush strokes, and what it changes, e.g. `"gradient:30,4,30,20;exposure=-0.8"`; repeat for several. See [Lighten or darken a part of the picture](masks.md). Not on DNG |
| `--shoulder <knee>` | 0.6 | highlights above it roll off to white instead of clipping; `1` disables it |
| `--preserve-hue <0..1>` | 0 | color: how much the shoulder keeps the hue of bright colors (rolled off channel by channel, an orange sunset goes yellow and a blue sky cyan) |
| `--film-gamma` | 0.6 | film contrast, about 0.55–0.7 for normal development: lower gives more contrast |
| `--black-clip`, `--white-clip` | 0.1 | percent of pixels clipped to black, to white, where the black and white points are automatic |
| `--frame-exposure 0..1` | 0.5, 0 on slides | how far each frame's automatic exposure goes from the roll's (0: a dark frame stays dark) to its own (1: every frame as light). An exposure given for the roll moves all its frames by as much. Not with a white point set by hand, nor `--per-frame` |
| `--adapt 0..1` | 0 | how far each frame departs from the roll's analysis towards its own black and white points (at most 0.15 density, and a small part of its color cast). Small effect |
| `--per-frame` | | one analysis per frame instead of one per roll |
| `--black r,g,b` | measured | the scanner's black level; `scan-frames` measures it on the holder |
| `--base <t>` or `--base r,g,b` | estimated | film base transmission: one value for B&W, one per channel for color; by default the median of the frames |

#### The values of `--curve`

- Points `x:y`, 0 to 1, as displayed: the curve goes through them smoothly,
  never beyond them. `0.25:0.2,0.75:0.8` gives more contrast.
- The ends are `0:0` and `1:1` unless given: `0:0.05` lifts the blacks,
  `1:0.95` dims the whites.
- A classic one, by its name: `linear`, `low-contrast`, `medium-contrast`,
  `strong-contrast`, `matte`, `brighter`, `darker`, `open-shadows`.

It acts on the luminance, so hues stay.

### Color

| Option | Default | |
|---|---|---|
| `--saturation -1..1` | 0 | saturation: the colors' chroma scaled in a perceptual space (Oklab), hue and luminance kept; `-1` gives gray, `1` doubles the chroma. A color made more vivid than the output space holds is brought to its edge with its hue |
| `--vibrance -1..1` | 0 | saturation of the muted colors only: skin and foliage gain, vivid colors are left as they are |
| `--balance r,g,b` | 0,0,0 | correction in stops on top of the automatic balance: `0,-0.15,0` removes a green cast, `+0.1,0,-0.1` warms |
| `--balance-shadows r,g,b`, `--balance-highlights r,g,b` | 0,0,0 | the same for the shadows or the highlights alone (-1 to 1), middle gray left as it is: [a cast in one of them](color.md#a-cast-in-the-shadows-or-the-highlights-only) |
| `--slide-color 0..1` | 1 on slides | slides: how much of the scanner's own colors is corrected; see [Work with slides](slides.md#the-scanners-colors) |
| `--restore 0..1` | 0 | restore the colors of faded film: see [Faded colors](color.md#faded-film) |
| `--neutral-mids 0..1` | 1 | make the near-gray midtones neutral by adjusting each channel's contrast (removes midtone casts; strongly colored subjects do not count); `0` uses the density ranges only |

### Geometry

| Option | Default | |
|---|---|---|
| `--crop auto\|none` | auto | cut each frame to the picture: the holder and the clear film around it are trimmed (2.5 mm a side; up to 6 mm where the edge of a negative's picture is seen further in, 8 mm on slides). Over a roll, the frames share one picture size, which places the edges a frame could not find |
| `--picture L,T,W,H` | | the picture set by hand instead of `--crop`: left, top, width, height in mm in the straightened scan (a frame's setting; the interface's crop tool draws it) |
| `--ratio` | free | the picture's proportions, long side to short: a film format (`135`, `645`, `6x6`, `6x7`, `4x5`…), `W:H` (`3:2`, `7:5`, `2.35:1`) or a number; turned as the picture is, which is cut to it about its center (found or set by hand); `free` keeps it as it is. A frame may have its own, `free` included |
| `--angle` | 0 | turn the picture by a few degrees, -45 to 45, clockwise positive as the positive is seen (a horizon made level). The picture, found or set by hand, is cut from the scan turned that way, shrunk about its center until no corner shows what is outside it (the holder, or beyond the scan for a picture set by hand). Usually a frame's setting |
| `--perspective` | none | put converging lines right: `V,H`, `V,H,F` or `auto`, see [under the table](#the-values-of---perspective). Usually a frame's setting |
| `--stretch` | 0 | after `--perspective` and `--angle`, percent added to the picture's height on the scan over its width, -50 to 100, its area kept |
| `--deskew auto\|none` | auto | straighten each frame before the crop, from the picture's edges against the clear film (at most 3°; less than a second a frame) |
| `--rotate` | auto | clockwise: `0`, `90`, `180`, `270` or `auto`, one per frame, `N=angle` for frame N (see [Turn a frame](crop.md#turn-a-frame)) |
| `--mirror` | | flip left-right first, for film scanned emulsion side up (text reads backwards) |
| `--frame-size` | | the film's format: the picture size for the crop when the roll has too few frames to measure it |

#### The values of `--perspective`

- `V,H`: as if the camera had not been pointed `V` degrees up and `H` degrees
  right (negative: down, left; -45 to 45). Up and right are the scan's, before
  `--rotate` and `--mirror`.
- `V,H,F`: with a lens of `F` mm for a 36 mm long picture (27 by default); it
  changes the proportions.
- `auto` finds it, and the turn that goes with it, by each frame's straight
  lines. Nothing changes when they are too few, do not agree or ask for more
  than 15°.

See [Straighten a building](crop.md#straighten-a-building).

### Sharpness and grain

| Option | Default | |
|---|---|---|
| `--deblur <µm>` | 0 | capture sharpening: the scanner's blur (a spot of this size on the film) undone by deconvolution on the linear scan, before the inversion, without halos; try 5 to 10. Slower: a few seconds a frame at full size |
| `--sharpen <amount>` | 0.5 | unsharp mask on the luminance (no color fringes): `0` off, `1` the detail doubled. Not on DNG |
| `--sharpen-radius <µm>` | 10 | radius on the film, so a setting looks the same at any resolution (the V850 resolves about 10 µm) |
| `--sharpen-threshold` | 0.01 | detail fainter than this is not sharpened, which spares fine grain and noise |
| `--grain 0..1` | 0 | softens the luminance grain, edge-preserving, set from the grain measured on each frame at each level (shadows, midtones, highlights); `0.5` softens, `1` starts to look smooth |
| `--color-noise 0..1` | 1 | color film: removes the colored speckle of the grain, the color smoothed along the picture's edges, the luminance untouched |

### Cleaning

| Option | Default | |
|---|---|---|
| `--no-ice` | | do not use the infrared passes found next to the scans |
| `--ice-width`, `--ice-threshold` | 0.4 mm, 0.08 | infrared cleaning: widest defect removed, and the drop in infrared that marks a defect |
| `--dust` | | [dust specks removed](dust.md) without infrared: B&W, and color scans that have no infrared pass |
| `--dust-size`, `--dust-strength` | 0.5 mm, 6 | largest speck removed (0.15 mm at most in color), and threshold (higher removes less) |
| `--dust-uniformity` | 12 | a speck must stand out this many standard deviations from its surroundings, which spares image highlights; `0` disables |
| `--dust-warn <percent>` | 1.5 | flag frames whose infrared pass finds more defects than this (clean rolls: 0.2–0.6%); `0` disables |
| `--dust-warn-specks <per cm²>` | 15 | with `--dust`: flag frames with more specks than this (clean rolls: 5–11); `0` disables |
| `--retouch <stroke>` | none | a defect covered with a clean place near, e.g. `"heal:0.3:12.4,8.1"`; repeat for several. See [Retouch by hand](retouch.md). Not on DNG |

### Output

| Option | Default | |
|---|---|---|
| `--name <template>` | `{number}-{frame}` | the positives' names in the output folder (see [Names](exporting.md#names)) |
| `--export <recipe>` | the roll's, else the default ones | export by this [recipe](exporting.md#recipes), into its folder; repeat it for several |
| `--signature <name>` | none | lay this [signature](signatures.md#signatures-and-watermarks) over the positives written by `-o`; with recipes, by those that take the signature, in place of the roll's; `none`: not signed |
| `--signature-on <recipe>` | all | sign the files of this recipe only; repeat for several |
| `--border <border>` | none | put this [border](signatures.md#borders) around the positives, as `--signature`: a name of yours, `5`, `width=5,color=black,line=0.3…`, or `none`; `--resize` is then the size with the border (not for DNG) |
| `--border-on <recipe>` | all | put the border on the files of this recipe only; repeat for several |

With `-o` and no `--export` only:

| Option | Default | |
|---|---|---|
| `--format tiff\|jpeg\|dng` | from `-o`, else tiff | file format of the positives |
| `--output-depth 8\|16` | 16 | bits per sample of a TIFF |
| `--compression lossless\|none` | lossless | TIFF and DNG compressed without loss, or not (see [Compression](output-formats.md#compression)) |
| `--jpeg-quality` | 92 | JPEG quality |
| `--resize <px>` | | the positive reduced to this long edge (never enlarged; not for DNG) |
| `--extra <format:px>` | | also a reduced copy, `jpeg` or `tiff`, as `<positive>-<px>.<ext>`; repeat it for several |
| `--color-space` | srgb | `srgb`, `adobe-rgb` or `prophoto`: see [Color spaces](output-formats.md#color-spaces) |

### Film and the roll's settings

| Option | Default | |
|---|---|---|
| `--film negative\|slide` | the roll's | the film: negatives inverted, slides only exposed (see [Work with slides](slides.md)); by default `film` in `plenka.toml`, else negative |
| `--settings <file>` | `plenka.toml` | the roll's settings file |
| `--preset <name>` | | the settings of a [preset](presets.md), over the roll's and under the options given; repeat for several, the last one wins |

### Contact sheet

| Option | Default | |
|---|---|---|
| `--contact <file.pdf>` | | also write a contact sheet |
| `--contact-sheet` | | the same, as `<number>-contact.pdf` in the roll's folder (or next to the positives, with `-o` alone) |
| `--roll <file>` | `roll.toml` | the roll's information |
| `--contact-row N` | | frames per strip, for scans that do not record their place |
| `--contact-turn auto\|0\|180` | auto | strips as scanned, or upside down |
| `--contact-orientation auto\|portrait\|landscape` | auto | the A4 page's orientation |

See [Contact sheet](contact-sheet.md).
