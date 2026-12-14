# plenka

Open-source film scanning, starting with Epson scanners: without SANE
and without Epson's driver. Written in Rust from the ESC/I protocol as Epson Scan 2's
LGPL sources describe it, checked against USB captures.

Tested on the **Epson Perfection V850 Pro** (GT-X980, USB `04b8:0151`),
which speaks legacy ESC/I (`FS` commands, level B8), with its film
holders.

| Scanner | USB ID | Status |
|---|---|---|
| Perfection V850 Pro | `04b8:0151` | tested |
| Perfection V800 Photo | `04b8:0151` | same scanner as the V850 for software (same ID, same Epson model file); should work as is |
| Perfection V700 Photo / V750 Pro | `04b8:012c` | untested; same command set and film features as the V850 in Epson Scan 2 |
| Perfection V600 Photo | `04b8:013a` | not supported: needs Epson's closed "interpreter" plugin and a firmware upload |

Other ESC/I and ESC/I-2 models are known to the code (`plenka models`)
but untested. Reports from V700/V750 owners are welcome: `plenka info`
and a `scan-frames --dry-run` are a good start.

What it does:

- scans the transparency unit (holders or glass) and the flatbed, 8 or
  16 bits, linear or gamma 1.8 (tested up to 3200 dpi; the V850 reports a
  4800 dpi optical resolution);
- finds the frames on a holder from a 100 dpi preview and scans each one;
- Digital ICE: an infrared pass, and a defect mask built from it to
  remove dust and scratches on color film;
- converts B&W and color negatives to positives (film base and orange
  mask removed, per-channel contrast, automatic exposure with a highlight
  shoulder), one rendering for the whole roll;
- removes dust from B&W scans (no infrared there: silver blocks it);
- writes TIFFs with an embedded sRGB (or gray) ICC profile.

## Workspace

| Crate | |
|---|---|
| `plenka-epson` | the Epson driver library: USB transport, ESC/I and ESC/I-2 |
| `filmscan` | hardware-independent processing: frame detection, negative conversion, infrared cleaning, dust |
| `plenka-roll` | rolls: scanning, conversion, outputs, contact sheet; shared by the command and the interface |
| `plenka-cli` | the `plenka` command |
| `plenka-gui` | the `plenka-gui` interface (egui), early: the light table of a scanned roll |

## Install

Each release on GitHub has archives for Linux (x86_64), macOS (Apple
Silicon) and Windows (x86_64), with both programs, `plenka` and
`plenka-gui`. Or build them:

```sh
cargo build --release          # binaries: target/release/plenka, plenka-gui
```

Then give plenka access to the scanner, and check with `plenka list`
(it should show the scanner) and `plenka info` (it should answer).

- **Linux:** install the udev rule (it is in the archive), then unplug
  and replug the scanner:

  ```sh
  sudo cp udev/60-plenka.rules /etc/udev/rules.d/ && sudo udevadm control --reload
  ```

- **macOS:** the binaries are not signed: remove the quarantine once,
  `xattr -d com.apple.quarantine plenka plenka-gui`. Scanning on macOS
  has not been tried yet.
- **Windows:** plenka talks to the scanner through the WinUSB driver,
  not Epson's (`plenka list` shows which driver the scanner is on).
  Install it with [Zadig](https://zadig.akeo.ie/): Options > List All
  Devices, pick the scanner (USB ID 04B8 0151), WinUSB, Replace Driver.
  Epson Scan 2 and VueScan then no longer see the scanner, until Epson's
  driver is put back. Zadig cannot do that (it installs only generic
  drivers); use the Device Manager:
  1. Find the scanner, now under *Universal Serial Bus devices*, open
     it, *Driver* tab, **Roll Back Driver**.
  2. If that button is greyed out: right-click the scanner, **Uninstall
     device**, tick *Attempt to remove the driver for this device*, then
     unplug and replug the scanner. Windows installs Epson's driver again
     (if it does not, reinstall Epson Scan 2).

  Back to plenka: Zadig again. After 0.1.0, the Windows
  binaries need no Visual C++ Redistributable; 0.1.0 needs
  `vc_redist.x64.exe` from Microsoft.

## Scanning film

Put the holder in, then:

```sh
# Color negatives, with infrared cleaning, converted at the end
plenka scan-frames --film color --ice --convert -o roll1

# B&W negatives, with dust removal
plenka scan-frames --film bw --convert --dust -o roll2

# Slides: frames only, no conversion
plenka scan-frames --film slide -o slides
```

A roll longer than the holder takes several batches: load the next
strips and run the same command again. The frames are numbered on from
the ones already scanned (`--first N` sets the number, rarely needed), a
scan is never overwritten, and `--convert` on the last batch converts the
whole roll at once. Convert at the end only, so that the roll is analysed
together and its contact sheet holds every strip:

```sh
plenka scan-frames --film color --ice -o 2026-014/        # strips 1-3
plenka scan-frames --film color --ice -o 2026-014/        # strips 4-6: frames 19-36
plenka scan-frames --film color --ice -o 2026-014/ --convert --contact 2026-014/sheet.pdf
```

`-o` is a prefix, or a directory (ending with `/`, or existing) that holds
the roll: `-o 2026-014/` writes `2026-014/2026-014-01.tiff`, … (put
`roll.toml` there too). `scan-frames` writes:

| File | Content |
|---|---|
| `<prefix>-preview.tiff`, `-preview-frames.tiff` | the preview, and the detected frames drawn on it (`-preview-NN` for a batch starting at frame NN) |
| `<prefix>-NN.tiff` | each frame, linear: the raw scan to keep |
| `<prefix>-NN-ir.tiff` | its infrared pass (`--ice`) |
| `<prefix>-NN-positive.tiff` | the positive (`--convert`; `.jpg`/`.dng` with `--format`) |

Dusty film: with `--ice`, each frame's infrared pass is measured right
after it is scanned, and a frame with too many defects (`--dust-warn`) is
flagged at once. At the end, `scan-frames` lists the dusty frames with the
`plenka scan` command that scans each one again: clean the strip (blower,
antistatic brush; Epson's holders collect dust) and run it. B&W frames
are measured by `--dust` during the conversion. The measure is a guide,
not a count: it moves by a few tenths of a percent between two scans of
the same frame, and is a little higher at low resolution.

Useful options:

- `--dry-run`: preview and detection only, to check the frames first.
- `-r 3200`: resolution (default 2400 dpi). Around 2400 dpi a 645 frame
  takes about 2 min 20 s with infrared.
- `--margin -1`: crop 1 mm inside the frames instead of 1 mm outside.
- `--frame-size 135`: the film's format: `135`, `half`, `xpan`, `645`,
  `6x6`, `6x7`, `6x8`, `6x9`, `6x12`, `6x17`, sheets `4x5`, `5x7`, `8x10`,
  or `LxW` in mm (along the film x across). Detection then:
  - splits frames that touch (a dark night shot runs into its neighbour);
  - keeps blank frames between two pictures, so that the numbering
    follows the film;
  - sets the width across the film to the format's (1 mm more, cameras
    differ) where the film's rebate could not be seen;
  - takes a sheet as one frame.

  Without it, a strip with at least three pictures of the same length
  (within 5%) gives its own pitch, and the first two are done with it:
  touching frames split, blank frames kept. The frame list says which
  frames were split or are blank; a blank frame is scanned too, so that
  the numbers follow the film.

  With `--convert`, the format also gives the crop its picture size when
  the roll has too few frames to measure it. `convert --frame-size` does
  the same on scans already made, and so does `frame-size = "half"` in
  the roll's `plenka.toml` (written by the interface's Scan screen).
- `--ice --ir-depth 16`: 16-bit infrared pass, as VueScan does (default 8,
  as Epson Scan). On the V850 both give the same defect mask.
- `--preview-resolution 300`: the holder's preview at 300 dpi (a
  multiple of 100 up to 800; default 100), to see the frames when placing
  them by hand. Frames are still found on it reduced to 100 dpi.
- `--source glass`: film laid on the glass instead of in a holder (8x10
  and other sheets, or film no holder takes): the glass' area, focused on
  the glass. No infrared pass there (the scanner's Digital ICE works in
  the holders' area only), and no holder's black level is measured (set
  `--black` if needed). Detection looks for the film as in a holder; if
  it misses, draw the frame by hand in the interface.
- `--samples 2`: read each line twice and average (scan at twice the
  vertical resolution). Cuts the scanner's own noise by 1.5, twice as
  slow; on film, grain usually dominates, so the visible gain is small
  except in very dense areas (blue of color negatives).

Focus: the V850 focuses for the holders when scanning with `--source
holder` (`scan-frames`' default) and for film laid on the glass with
`--source glass` (for `scan` and `scan-frames`).

## Converting again

The linear scans hold everything, so a conversion can be redone without
rescanning:

```sh
plenka convert roll1-*.tiff -o positives/ --rotate 180,180,90
```

`--rotate auto` turns the positives the way the camera was held. Each
side of each frame is measured: how bright the positive is there, how
smooth (sky, ceilings and walls above, a busier ground below) and, on
color film, how blue (the sky). A frame takes the side its cues point to,
pulled towards the side most frames of the roll point to: a roll shot
with the camera held one way follows it unless a frame clearly says
otherwise, and in a roll with no common side each frame decides alone.
The choices are printed; correct a frame by its number:
`--rotate auto,10=270`. On the sample rolls it is right on 47 of 52
frames (all 12 half frames, 16 of 18 on a 35 mm color roll, every 6x4.5
frame, 11 of 14 on 6x7 B&W). A portrait among many landscapes is often
missed: one frame must say more than the whole roll.

With several scans, `-o` is a directory. `<name>-ir.tiff` next to a scan is
used as its infrared pass (`--no-ice` to skip it), and `*-ir`/`*-positive`
files are skipped, so a glob over the roll works.

| Option | Default | |
|---|---|---|
| `--exposure auto\|<stops>` | auto | auto puts the log-average at 18% grey, but less on bright scenes (white interiors, backlit sun) so that their brightest 5% keep detail; `0` puts white on the brightest highlight |
| `--shoulder <knee>` | 0.6 | highlights above it roll off to white; `1` disables it |
| `--film-gamma` | 0.6 | film contrast: lower gives more contrast |
| `--black-clip`, `--white-clip` | 0.1 | percent of pixels clipped |
| `--color-noise 0..1` | 1 | color film: removes the colored speckle of the grain; the color is smoothed along the picture's edges, the luminance is untouched |
| `--grain 0..1` | 0 | softens the luminance grain, edge-preserving, set from the grain measured on each frame; `0.5` softens, `1` starts to look smooth |
| `--sharpen <amount>` | 0.5 | unsharp mask on the luminance (no color fringes): `0` off, `1` the detail doubled; not on DNG |
| `--sharpen-radius <µm>` | 10 | radius on the film, so a setting looks the same at any resolution (the V850 resolves about 10 µm) |
| `--sharpen-threshold` | 0.01 | detail fainter than this is not sharpened, which spares fine grain and noise |
| `--contrast -1..1` | 0 | contrast around middle grey (tones' slope × 1 + contrast/2), on the luminance so hues stay |
| `--saturation -1..1` | 0 | color saturation with the luminance kept; `-1` gives gray, `1` doubles the colors' distance from gray (color scans) |
| `--local 0..1` | 0.5 | local tone, as a printer dodges and burns: large bright and dark areas move towards middle grey, fine detail stays (edge-preserving, no halo around windows): white interiors keep their texture, rooms against a window open up, white skies get their clouds back; `0` turns it off, `1` looks flat |
| `--clarity 0..1` | 0 | clarity, local contrast: texture of a few hundredths of the picture (a face's modelling, bark, clouds) stands out; edges of more than a third of a stop get no halo, grain is left to `--sharpen` and `--grain`, the boost fades in deep shadows and near white; `1` doubles that texture's contrast (at most 1 stop) |
| `--adapt 0..1` | 0 | how far each frame of a roll departs from the roll's setting towards its own black and white points and exposure, measured against the roll's typical frame; at most 0.15 density, a small part of its color cast and 1 stop; the film base and contrasts stay the roll's. Small effect; for a roll of very uneven exposures |
| `--per-frame` | | one analysis per frame instead of one per roll |
| `--deskew auto\|none` | auto | straighten each frame before the crop: the picture's edges against the clear film are measured, and the top and bottom edges and the sides are made square on their own (V850 scans show the top and bottom edges leaning by 0.2–0.7° while the sides stay upright: a slight shear, not only a turned film); at most 3°; about 1.5 s per frame |
| `--crop auto\|none` | auto | cut each frame to the picture: trims the holder and the clear film around it (at most 2.5 mm a side), before the analysis: where the picture meets clear film, at the picture's own edge, where the holder covers it, past the holder's edge (its lip and shadow), elsewhere at the flat border lines; over a roll, the frames share one picture size, which places the edges a frame could not find, never back over the holder |
| `--picture L,T,W,H` | | the picture set by hand instead of `--crop`: left, top, width and height in mm in the straightened scan (a frame's setting in `plenka.toml`; the interface's **Negative** view draws it) |
| `--rotate 180,90,...` | 0 | clockwise, one angle per frame, the last one repeats; `N=angle` sets frame N of the roll (the number in its file name); `auto`: see below |
| `--mirror` | | flip left-right first, for film scanned emulsion side up (text reads backwards) |
| `--neutral-mids 0..1` | 1 | color: make the near-gray midtones neutral by adjusting each channel's contrast (removes midtone casts; strongly colored subjects do not count); 0 uses the density ranges only |
| `--balance r,g,b` | 0,0,0 | color correction in stops on top of the automatic balance, e.g. `0.1,-0.15,0` removes a green cast |
| `--black r,g,b` | measured | scanner black level; `scan-frames` measures it on the holder |
| `--base <t>` or `--base r,g,b` | estimated | film base transmission: one value for gray scans, one per channel for color; by default the median of the frames |
| `--ice-width`, `--ice-threshold` | 0.4 mm, 0.08 | infrared cleaning |
| `--dust`, `--dust-size`, `--dust-strength` | 0.5 mm, 6 | B&W dust removal: largest speck, and threshold (higher removes less) |
| `--dust-uniformity` | 12 | B&W dust: a speck must stand out this many standard deviations from its surroundings, which spares image highlights; 0 disables |
| `--dust-warn <percent>` | 1.5 | flag frames whose infrared pass finds more defects than this (clean rolls: 0.2–0.6%); 0 disables |
| `--dust-warn-specks <per cm²>` | 15 | B&W with `--dust`: flag frames with more specks than this (clean rolls: 5–11); 0 disables |
| `--color-space` | srgb | color positives in `srgb`, `adobe-rgb` or `prophoto`, with the matching ICC profile. The wider spaces keep saturated colors sRGB clips, for editing; use them with 16-bit TIFF (ProPhoto in an 8-bit JPEG bands). The contact sheet stays sRGB; DNG has its own color |
| `--output-depth 8` | 16 | bits per sample (TIFF) |
| `--resize <px>` | | the positive itself reduced to this long edge, instead of the full scan size (never enlarged; resolution scaled so the print size stays; not for DNG) |
| `--extra <format:px>` | | also write a reduced copy of each positive, `jpeg` or `tiff`, at this long edge, as `<positive>-<px>.<ext>`; repeat it for several (e.g. `--extra jpeg:2048 --extra jpeg:800`). Works next to a DNG too. Reduced on linear values (Lanczos), so fine light detail keeps its brightness |
| `--format tiff\|jpeg\|dng` | from `-o`, else tiff | file format of the positives; `-o photo.jpg` picks JPEG |
| `--jpeg-quality` | 92 | JPEG quality |

Output formats:

- **TIFF**: 8 or 16 bits, sRGB (or gray) ICC profile.
- **JPEG**: 8 bits, sRGB (or gray) ICC profile.
- **DNG**: linear DNG (LinearRaw, 16 bits) of the positive *before* the
  tone curve: film base, balance, infrared/dust cleaning, rotation and
  mirror applied, but no shoulder or sRGB encoding. The automatic
  exposure is stored as BaselineExposure, with one stop of headroom above
  the white point, so Lightroom, darktable or RawTherapee open it like a
  raw file with full latitude. (Tools that ignore BaselineExposure, like
  ImageMagick, show it darker.)

A whole roll is analysed together (film base, color balance, exposure),
like prints made at one enlarger setting; `--per-frame` analyses each
frame on its own.

### Settings file

A roll's settings can be kept in `plenka.toml` next to its scans (or a
file given with `--settings`), so that a later `plenka convert` renders the
roll the same way. The keys are the options above without their `--`, and
`[frames.N]` holds what a frame does differently (N is the number in its
file name):

```toml
contrast = 0.1
rotate = "auto"
extra = ["jpeg:2048", "jpeg:800"]   # an option given several times
dust = true                         # a switch

[frames.7]
exposure = 1.2   # this frame only
rotate = 180
dust = false
```

Options given on the command line replace the file's roll settings; a
frame's own values still win. A frame may set how it is rendered:
`exposure`, `shoulder`, `balance`, `contrast`, `saturation`, `local`,
`grain`, `color-noise`, the `sharpen` options, `crop`, `picture`, `deskew`,
`rotate`, `mirror`, the `ice` and `dust` options. The rest (the roll's
analysis, the outputs) is the roll's, and so is `frame-size` (as
`--frame-size`: the picture size for the crop). The command line's
`--frame-size` replaces the file's. A key that is not an option, or a
value the option refuses, stops the conversion with its place in the
file. `scan-frames --convert` does not read it yet.

## Interface (first version)

```sh
plenka-gui roll1/        # a folder of scans: roll1-01.tiff, roll1-02.tiff…
plenka-gui               # scan a new roll
```

`plenka-gui` shows a scanned roll on a light table. Each frame appears
once it is measured, at first on its own analysis (dimmed), then on the
roll's once all are measured. The panel on the right sets the whole
roll (**Whole roll**) or, with **Frame N**, what the selected frame does
differently (V switches): a frame's control shows the roll's value
faintly, and changing it (or ticking it) gives the frame its own value;
untick it to take the roll's again (**Reset frame** unticks them all). Moving the exposure
slider turns the automatic exposure off (tick **auto** to go back). Every option of `plenka convert` that changes the
positives has a control there, by group: tone (exposure, contrast, local
tone, shoulder), color (saturation, balance), geometry (rotation, mirror,
crop, straightening, frame size), sharpness (sharpening, grain, color
noise), cleaning (dust specks, B&W); **Advanced** holds the others
(film gamma, neutral midtones, clipping, adapt, each frame alone
(`--per-frame`), the sharpening, infrared and dust details, the
dusty-frame thresholds, black level, film base).
Controls show for the film they apply to (color, B&W, scans with an
infrared pass). Changing the crop, the straightening, the infrared
cleaning or the black level measures the frames again. Left to the
command line: the paths given for one run (`--contact`, `--roll`,
`--settings`); any option can also be written in `plenka.toml` by hand.
Frames dustier than the thresholds (infrared, or specks removed by the
last export) are marked **dusty** on the light table, and listed in the
report after an export.
Double-click a frame for the frame view: the positive as the export
writes it, rendered at the size the zoom shows (at full size close up,
once the pointer is released); the frame is read and cleaned once, so a
setting changed there shows within a fraction of a second, and the other
frames' previews wait for the light table, where the frames in view are
rendered first. Scroll to
zoom around the pointer, drag to move, double-click (or **100%**, key 1)
for one pixel of the image per pixel of the screen, **Fit** (F) for the
whole frame, + and - zoom in and out, Space and a drag move the view; the
left and right arrows go to the previous and next frame. **Compare** (C)
shows before and after: on the left the frame as it was before the first
change since the frame view showed it, on the right as it is now, at the
same zoom; drag the line between them. **Set as before** takes the frame
as it is now as the new before; another frame starts again. **Negative** (N)
shows the negative as scanned, straightened, with the picture's place
outlined and the rest darkened: how the crop fell. Drag the outline's
edges (or the whole outline) to set the frame's picture by hand: it is
saved as the frame's `picture` and replaces the automatic crop; **Reset
crop** in the frame's settings goes back to it. There, drag outside the
outline to move the view. Escape or **Light table** returns.
The **Information** tab edits what is known about the roll and the
selected frame (the fields of `roll.toml`, below): a frame's field shows
the roll's value faintly until the frame sets its own; lists are
comma-separated. The file keeps its comments and layout.
The settings are saved to the roll's `plenka.toml`, which `plenka
convert` reads too, and the information to `roll.toml`, a second after
the last change (once the mouse button is released), and when the window
closes or another roll opens; the top bar shows **saved**. Ctrl+Z undoes
a change, Ctrl+Shift+Z (or Ctrl+Y) redoes it. **History** keeps versions
of both files in the roll's `.plenka/history/`: one when the roll opens
(as it was before), one at each export, one before a restore (the newest
50 of these), and the snapshots kept by name (**Snapshot**, **Keep**:
never removed); **Restore** brings one back (undo undoes it).
**Recompute** measures every frame again from the scans on disk, taking
the scans that came in the folder since, then renders the roll again.
**Export positives** writes the positives in `positives/` as
`plenka convert` would (with the information: it goes into each
positive). The **Export** section of the settings sets their format
(TIFF, JPEG, DNG), color space, TIFF bits, JPEG quality, a reduced size
and reduced copies (`jpeg:2048`…), saved in `plenka.toml` with the other
settings, and **Contact sheet** adds `positives/<roll>-contact.pdf`
(`contact-sheet = true`), with the frames per strip (`--contact-row`) and
the strips' turn (`--contact-turn`). It shows where the files go.
**Browse…** chooses a roll's folder, **Recent** reopens one opened before
(to change its information, settings or crops and export again). Without
a folder on the command line, the interface starts on **Scan**, for a new
roll. It keeps the scan's settings and its window's size.

### Language

The interface is in English or French: the system's language at first,
then the one chosen in the **?** menu of the top bar (kept between runs).
Only what is shown changes: the keys and values of `plenka.toml` and
`roll.toml` stay in English, as does the report. (The **Contact sheet
labels** of the Information tab are another matter: the language printed
on the contact sheet, `lang` in `roll.toml`.)

### Keyboard and mouse

A few keys do most of the work on a roll; **?** in the top bar (or F1)
lists them all. They act unless text is being typed.

| Key | Does |
|---|---|
| Left, Right, Home, End | previous, next, first, last frame (light table and frame view) |
| Enter, Escape | the selected frame large, back to the light table |
| E, T, S, L | make Exposure, Contrast, Saturation or Local tone the active setting, highlighted in the panel (or click any setting's name) |
| Up, Down | move the active setting a step (Shift: a fifth of a step), for the whole roll or the frame, as the panel shows |
| V | the whole roll's settings, or the selected frame's |
| R, Shift+R | turn the selected frame a quarter turn right, left (its own rotation) |
| Ctrl+C, Ctrl+V | copy the selected frame's own settings (as `plenka.toml` text), paste them on another frame (its picture drawn by hand kept) |
| Ctrl+Z, Ctrl+Shift+Z | undo, redo |

The mouse wheel over a setting moves it a step a notch (Shift: a fine
step); the panel goes on scrolling when the wheel was scrolling it. A
double-click on a setting's name sets the roll's back to its default. A
right click on a frame of the light table turns it, copies or pastes its
settings, or resets them. Ctrl+wheel makes the light table's frames larger
or smaller. A short note over the view says what a key did.

**Scan** scans a roll in the holder, as `plenka scan-frames` does. Set
the roll's folder (**Browse…** chooses or creates it; the screen shows
the files' names and the frame the batch starts at), the film, where it
lies (**Film on**: the holder, or the glass for 8x10 and other sheets,
`--source glass`, without infrared cleaning), its format, the resolution, the preview's resolution, multisampling
(`--samples`) and infrared cleaning (**Detection** has the margin around
each frame and the shortest frame, `--margin` and `--min-frame`), then
**Preview**: the holder, with
the frames found drawn and numbered. Drag a frame to move it, its edges
to resize it, or drag on the holder to draw one detection missed; Delete
removes the selected one, the arrows move it 0.1 mm (1 mm with Shift).
Scroll (or + and -) to zoom, drag with Space held, or with the right (or
middle) button, to move the view. **Scan N frames** scans them into the folder, numbered on
after the scans already there (a second strip is the next batch); the
holder's black level and the format chosen go into `plenka.toml`. The
roll opens on the light table with the first frame, and each next frame
appears there as soon as it is scanned, its preview converted while the
scan goes on (the top bar shows the scan's progress and **Stop scan**).
Stopped, the frames scanned stay and **Scan** goes on with the rest.

## Contact sheet

`--contact sheet.pdf` (with `convert`, or `scan-frames --convert`) also
writes a contact sheet of the roll: one A4 page to print and file with the
negatives. `--contact-sheet` (or `contact-sheet = true` in `plenka.toml`)
writes it as `<roll>-contact.pdf` next to the positives, `<roll>` being
the scans' folder.

- Frames as on the film: one row per strip, not rotated, at real size when
  they fit (otherwise scaled down to one page, portrait or landscape).
  Each frame is cropped to its picture and drawn in an even black border.
- Strips: `scan-frames` records where each frame lies in the holder, so
  the rows follow the real strips, also when a roll is scanned in several
  batches. Older scans get rows of 6 (24x36), 12 (half frame), 4 (645) or
  3 (6x6 to 6x9) frames; `--contact-row N` sets it.
- `--contact-turn auto|0|180`: strips as scanned (frame 1 on the left) or
  turned upside down (frame 1 on the right). `auto` turns them when most
  frames are brighter at the bottom than at the top.
- At the bottom: scan date, scanner, resolution, scale, plenka version and
  the command.

What you know about the roll goes in an optional `roll.toml` next to the
scans (or `--roll file.toml`). Every field is optional; `[frames.N]`
(N = the number at the end of the scan's name) adds or replaces fields for
one frame, and its note and details print under that frame.

```toml
lang        = "fr"                       # labels: "en" (default) or "fr"
number      = "2026-014"                 # negative number, as title
description = "Vacances à la maison, été"
location    = "Ardèche"
author      = "…"
shot        = "2026-07-12 / 2026-07-20"
format      = "135 demi-format"
camera      = "Olympus Pen F"
lenses      = ["F.Zuiko 38 mm f/1.8", "G.Zuiko 25 mm f/4"]
filters     = ["jaune", "orange"]
film        = "Ilford HP5+"
ei          = 400
developer   = "Rodinal"
dilution    = "1+50"
time        = "11 min"
temperature = "20 °C"
agitation   = "10 s / min"
developed   = 2026-08-02
lab         = "…"
note        = "…"

[frames.12]
note     = "La vache, au crépuscule"
lens     = "F.Zuiko 38 mm f/1.8"
filters  = ["orange"]                    # [] = no filter
aperture = "f/2.8"
speed    = "1/30"
location = "Col de l'Escrinet"           # also: camera, ei, shot
```

The same information goes into each positive (TIFF, JPEG, DNG) as XMP,
which Lightroom, darktable, digiKam or exiftool read, with or without
`--contact`:
- title: number / frame;
- description: the description and the frame's note;
- creator: the author;
- keywords: the film and the format;
- location, camera, lens, aperture, shutter speed, and the EI as ISO;
- shooting date, when `shot` is a single date.

The film, filters and development go in plenka's own XMP namespace.
A frame gets the roll's lens or filter only when the roll lists one; with
several, say which in `[frames.N]`.

## Other commands

- `plenka scan` scans one area: `--source flatbed|holder|glass`,
  `--area left,top,width,height` in mm, `--film bw|color|slide`, `--ice`
  for an infrared pass, `--gamma 1.0|1.8` (default 1.0 for film, 1.8 on
  the flatbed). `--ice` needs `--source holder`, `--mode color` and color
  film (or slides): silver B&W film blocks infrared, so `scan` and
  `scan-frames` refuse it there before touching the scanner.
- `plenka frames` runs frame detection on a preview.
- `plenka dust` cleans a positive gray TIFF.
- `plenka info` queries the scanner; `plenka list` and `plenka models` list
  the connected and the known scanners.
- `-d VID:PID` picks a scanner when several are connected (`info`,
  `scan`, `scan-frames`, `dev`).

`plenka dev` holds the protocol tools: `dev scan` (with the experimental
`--scan-mode` and `--table-gain`), `dev focus`, `dev sharpness` (compare
focus test scans), `dev probe` and `dev raw`. `PLENKA_TRACE=1` prints
every USB exchange. `PLENKA_ICE_MASK=mask.tiff` makes `convert` write the
infrared defect mask it finds (white = repaired), to check the cleaning.

## When the scanner does not answer

A scan interrupted by Ctrl-C, or another program (VueScan, Epson Scan),
can leave the scanner mid-transfer. plenka cancels the pending transfer
when it opens the scanner, and resets the USB port if that is not
enough. If another program still holds the scanner, quit it first; if
nothing helps, switch the scanner off and on.

## License

LGPL-2.1-or-later (`COPYING`), like the Epson Scan 2 sources the
protocol code is based on.
