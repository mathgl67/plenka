# Converting: convert

The linear scans hold everything, so a roll can be converted again at any
time, without scanning:

```sh
plenka convert roll1/
plenka convert roll1/ --export jpeg --export dng
plenka convert roll1/ -o elsewhere/ --format jpeg --resize 2048
plenka convert roll1/03.tiff -o frame3.jpg
```

- A roll's folder stands for its frame scans.
- Without `-o`, the roll is exported by its [recipes](export.md#recipes)
  (the `export` key of its `plenka.toml`, else the recipes exported by
  default), each into its folder of the roll: `roll1/tiff/`… `--export`
  names the recipes instead; with `-o` too, their folders go there.
- With `-o` and no `--export`, the positives are written as the options
  say (`--format`, `--resize`, `--extra`…): with several scans `-o` is an
  existing directory, with one a file name (`-o photo.jpg` picks JPEG).
- `<name>-ir.tiff` next to a scan is used as its infrared pass (`--no-ice`
  to skip it). Infrared passes, previews and positives are skipped:
  `roll1/*.tiff` takes the frames only.
- The roll's [`plenka.toml`](settings-file.md) is read if it is there:
  the settings made in the interface apply.

## One roll, one rendering

The whole roll is analysed together: film base, color balance, contrast
and exposure, like prints made at one enlarger setting. Frames of one
scene then look alike, and a dark frame stays dark. `--per-frame` analyses
each frame on its own instead (frames of different films, test strips),
and `--adapt` lets each frame depart a little from the roll.

## Slides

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

## Faded colors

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

## Turning the frames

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

## Options

Every option below is also a setting of the interface and a key of
[`plenka.toml`](settings-file.md) (without its `--`).

### Tone

| Option | Default | |
|---|---|---|
| `--exposure auto\|<stops>` | auto | auto puts the log-average at 18% grey, but less on bright scenes (white interiors, backlit sun) so that their brightest 5% keep detail; `0` puts white on the brightest highlight |
| `--contrast -1..1` | 0 | contrast around middle grey (the tones' slope × 1 + contrast/2), on the luminance so hues stay |
| `--curve x:y,…` | none | a point curve on the positive's gray levels (0 to 1, as displayed), on the luminance so hues stay; the curve goes through the points smoothly, never beyond them. `0.25:0.2,0.75:0.8` gives more contrast; the ends are `0:0` and `1:1` unless given (`0:0.05` lifts the blacks, `1:0.95` dims the whites). Or a classic one by its name: `linear`, `low-contrast`, `medium-contrast`, `strong-contrast`, `matte`, `brighter`, `darker`, `open-shadows`. Not on DNG |
| `--black-point auto\|<d>\|r,g,b` | auto | negatives: the film density (above the base) rendered black: one value for B&W, r,g,b for color (the shadows made neutral). auto: measured on the roll (`--black-clip`) |
| `--white-point auto\|<d>\|r,g,b` | auto | the same for white (the highlights made neutral). A white point set is white: the automatic exposure is then 0 |
| `--local 0..1` | 0.5 | local tone, as a printer dodges and burns: large bright and dark areas move towards middle grey, fine detail stays, no halo around windows. White interiors keep their texture, rooms against a window open up, white skies get their clouds back. `0` off, `1` looks flat |
| `--clarity 0..1` | 0 | local contrast: texture of a few hundredths of the picture (a face's modelling, bark, clouds) stands out; strong edges get no halo, grain is left alone, the boost fades in deep shadows and near white. `1` doubles that texture's contrast (at most 1 stop) |
| `--shoulder <knee>` | 0.6 | highlights above it roll off to white instead of clipping; `1` disables it |
| `--preserve-hue <0..1>` | 0 | color: how much the shoulder keeps the hue of bright colors (rolled off channel by channel, an orange sunset goes yellow and a blue sky cyan) |
| `--film-gamma` | 0.6 | film contrast, about 0.55–0.7 for normal development: lower gives more contrast |
| `--black-clip`, `--white-clip` | 0.1 | percent of pixels clipped to black, to white, where the black and white points are automatic |
| `--adapt 0..1` | 0 | how far each frame departs from the roll's analysis towards its own black and white points and exposure (at most 0.15 density, a small part of its color cast and 1 stop). Small effect, for a roll of very uneven exposures |
| `--per-frame` | | one analysis per frame instead of one per roll |
| `--black r,g,b` | measured | the scanner's black level; `scan-frames` measures it on the holder |
| `--base <t>` or `--base r,g,b` | estimated | film base transmission: one value for B&W, one per channel for color; by default the median of the frames |

### Color

| Option | Default | |
|---|---|---|
| `--saturation -1..1` | 0 | saturation: the colors' chroma scaled in a perceptual space (Oklab), hue and luminance kept; `-1` gives gray, `1` doubles the chroma. A color made more vivid than the output space holds is brought to its edge with its hue |
| `--vibrance -1..1` | 0 | saturation of the muted colors only: skin and foliage gain, vivid colors are left as they are |
| `--balance r,g,b` | 0,0,0 | correction in stops on top of the automatic balance: `0,-0.15,0` removes a green cast, `+0.1,0,-0.1` warms |
| `--restore 0..1` | 0 | restore the colors of faded film: see [Faded colors](#faded-colors) |
| `--neutral-mids 0..1` | 1 | make the near-gray midtones neutral by adjusting each channel's contrast (removes midtone casts; strongly colored subjects do not count); `0` uses the density ranges only |
| `--color-space` | srgb | `srgb`, `adobe-rgb` or `prophoto`: see [Output formats](output-formats.md#color-spaces) |

### Geometry

| Option | Default | |
|---|---|---|
| `--crop auto\|none` | auto | cut each frame to the picture: the holder and the clear film around it are trimmed (at most 2.5 mm a side). Over a roll, the frames share one picture size, which places the edges a frame could not find |
| `--picture L,T,W,H` | | the picture set by hand instead of `--crop`: left, top, width, height in mm in the straightened scan (a frame's setting; the interface's Negative view draws it) |
| `--ratio` | free | the picture's proportions, long side to short: a film format (`135`, `645`, `6x6`, `6x7`, `4x5`…), `W:H` (`3:2`, `7:5`, `2.35:1`) or a number; turned as the picture is, which is cut to it about its center (found or set by hand); `free` keeps it as it is. A frame may have its own, `free` included |
| `--angle` | 0 | turn the picture by a few degrees, -45 to 45, clockwise positive as the positive is seen (a horizon made level). The picture, found or set by hand, is cut from the scan turned so, shrunk about its center until no corner shows what is outside it (the holder, or beyond the scan for a picture set by hand). Usually a frame's setting |
| `--deskew auto\|none` | auto | straighten each frame before the crop, from the picture's edges against the clear film (at most 3°; about 1.5 s a frame) |
| `--rotate` | auto | clockwise: `0`, `90`, `180`, `270` or `auto`, one per frame, `N=angle` for frame N (see above) |
| `--mirror` | | flip left-right first, for film scanned emulsion side up (text reads backwards) |
| `--frame-size` | | the film's format: the picture size for the crop when the roll has too few frames to measure it |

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
| `--dust` | | B&W dust removal (no infrared on silver film) |
| `--dust-size`, `--dust-strength` | 0.5 mm, 6 | largest speck removed, and threshold (higher removes less) |
| `--dust-uniformity` | 12 | a speck must stand out this many standard deviations from its surroundings, which spares image highlights; `0` disables |
| `--dust-warn <percent>` | 1.5 | flag frames whose infrared pass finds more defects than this (clean rolls: 0.2–0.6%); `0` disables |
| `--dust-warn-specks <per cm²>` | 15 | B&W with `--dust`: flag frames with more specks than this (clean rolls: 5–11); `0` disables |

### Output

| Option | Default | |
|---|---|---|
| `--name <template>` | `{number}-{frame}` | the positives' names in the output folder (see [Names](export.md#names)) |
| `--export <recipe>` | the roll's, else the default ones | export by this [recipe](export.md#recipes), into its folder; repeat it for several |

With `-o` and no `--export` only:

| Option | Default | |
|---|---|---|
| `--format tiff\|jpeg\|dng` | from `-o`, else tiff | file format of the positives |
| `--output-depth 8\|16` | 16 | bits per sample of a TIFF |
| `--compression lossless\|none` | lossless | TIFF and DNG compressed without loss, or not (see [Compression](output-formats.md#compression)) |
| `--jpeg-quality` | 92 | JPEG quality |
| `--resize <px>` | | the positive reduced to this long edge (never enlarged; not for DNG) |
| `--extra <format:px>` | | also a reduced copy, `jpeg` or `tiff`, as `<positive>-<px>.<ext>`; repeat it for several |
| `--color-space` | srgb | see above |

| Option | Default | |
|---|---|---|
| `--settings <file>` | `plenka.toml` | the roll's settings file |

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
