# Other commands

## scan: one area

```sh
plenka scan --source holder --area 10,20,40,30 --film color -r 2400 --ice -o frame.tiff
```

Scans one area to a TIFF.

- `--source flatbed|holder|glass`: prints and documents on the glass
  (default), film in a holder, film laid on the glass.
- `--area left,top,width,height` in mm (default: the whole source).
- `--film bw|color|slide`, `--mode color|gray`, `--depth`, `-r`.
- `--gamma 1.0|1.8`: default 1.0 for film, 1.8 on the flatbed.
- `--ice`: an infrared pass to `<output>-ir.tiff`. It needs `--source
  holder`, `--mode color` and color film or slides.
- `--samples N`, `--ir-depth`, `--compression lossless|none`.
- `--focus <mm>` sets the focus on scanners that take it; the V850
  ignores it and focuses by the source.

`scan-frames` prints this command for each dusty frame, to scan it again.

## import: pictures already scanned

```sh
plenka import lab/*.jpg -o 2026-016/ --film slide --frame-size 135
```

Brings JPEGs or TIFFs made by a lab or another program into a roll. Each becomes a
scan (`NN.tiff`, 16 bits), numbered after those there, in the order of the files'
names. The originals are only read. Then the roll is opened, set and exported as
any other. Scanning the film with plenka gives more to work with: a JPEG has lost
part of its shadows and highlights.

- `--film slide`: positives, slides or a lab's scans of negatives. They are shown
  as they are until you change a setting. Negatives cannot be imported yet.
- `--frame-size 135`: the film's format, from which the resolution is worked out;
  or `--resolution 2400`, when you know it. Files seldom say the film's.
- `--profile srgb|linear`: how the values are read, whatever the file says. By
  default its color profile is followed; without one, a JPEG or 8 bits are read as
  sRGB, and 16 bits are asked for.
- `--dry-run`: says what would be imported, and writes nothing.
- `--again`: imports again the pictures the roll has already.

Colors are brought to sRGB: the most vivid ones of an Adobe RGB or Display P3
picture are lost, and the report says so. A roll is all gray or all color: with
color pictures, gray ones are made color. Positives do not go into a roll of
negatives. Keep the originals out of the roll's folder, or in a folder of their own
in it. A CMYK JPEG, a big-endian TIFF and one with a fourth channel are refused.

## renumber: the frames' numbers

```sh
plenka renumber 2026-014/ --reverse
```

Gives the frames of a roll the numbers they have on the negative, as
[**Renumber…**](light-table.md#renumbering-the-frames) does: the scans are
renamed, and what `plenka.toml` and `roll.toml` say of each frame follows.

- `--reverse`: the last one first.
- `--reverse-strips`: the last one first within each strip of film, by where the
  scans say they were in the holder.
- `--first N`: in the same order, from N.
- `--map OLD=NEW,…`: frame by frame (`1=36,2=35`).
- `--frames 1-6,9`: only these frames (not with `--map`).
- `--dry-run`: says what would change, and changes nothing.

The same command with `--reverse` or `--reverse-strips` again puts everything
back. Two frames never get the same number, and no file is written over: it is
refused before anything moves. Cut short (a power cut), it is ended the next
time the roll is opened, converted or renumbered. Do not use it on a roll
open in the interface, which would not follow: use **Renumber…** there.

## protect, verify, repair: the raw scans kept whole

`plenka protect 2026-014/` writes parity beside a roll's raw scans, `plenka verify
2026-014/` checks them against it, `plenka repair 2026-014/` makes again those damaged:
see [Protect the raw scans](protecting.md).

## frames: detection on a preview

```sh
plenka frames preview.tiff --film color --frame-size 135 --annotate found.tiff
```

Runs frame detection on a preview of the holder and prints the frames;
`--annotate` draws them on a copy. `--margin` and `--min-frame` are those of
[`scan-frames`](scanning.md#options).

## dust: a single positive

```sh
plenka dust positive.tiff -o clean.tiff --mask mask.tiff
```

Removes dust specks from a positive gray TIFF, with the same `--dust-*`
options as `convert`.

## recipes: the export recipes

```sh
plenka recipes
```

Shows where your [recipes](exporting.md#recipes) file is, and lists the
recipes: name, folder, what they write, and those exported by default.

## signatures: the signatures

```sh
plenka signatures
```

Shows where your [signatures](signatures.md#signatures-and-watermarks) file
is, and lists them: name, text or picture.

## borders: the borders

```sh
plenka borders
```

Shows where your [borders](signatures.md#borders) file is, and lists them:
name, and the values `--border` would take.

## presets: the presets

```sh
plenka presets
```

Shows where your [presets](presets.md) file is, and lists them: name, and
settings.

## The scanner

| Command | |
|---|---|
| `plenka list` | the connected scanners (and, on Windows, their driver) |
| `plenka models` | the models plenka knows |
| `plenka info` | queries the scanner: identity, capabilities, status |
| `plenka eject` | gives back the film holder an OpticFilm 135 or 135i drew in |

`-d VID:PID` (`--device`) picks a scanner when several are connected (`info`, `eject`, `scan`,
`scan-frames`, `dev`).

## For developers

`plenka dev` holds the protocol tools: `dev scan`, `dev focus`,
`dev sharpness`, `dev probe` and `dev raw`. `dev perf [paths…]` sums up
timing statistics (files or folders of `*.jsonl`; the interface's folder
without a path), each path apart, to compare two runs.

| Variable | |
|---|---|
| `PLENKA_TRACE=1` | print every USB exchange, and each stage's time |
| `PLENKA_PERF=folder` | write each stage's time to that folder (`1`: the interface's), for `dev perf` |
| `PLENKA_ICE_MASK=mask.tiff` | `convert` writes the infrared defect mask it finds (white = repaired), to check the cleaning |
