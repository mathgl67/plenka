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

## frames: detection on a preview

```sh
plenka frames preview.tiff --film color --frame-size 135 --annotate found.tiff
```

Runs frame detection on a preview of the holder and prints the frames;
`--annotate` draws them on a copy.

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

Shows where your [signatures](exporting.md#signatures-and-watermarks) file
is, and lists them: name, text or picture.

## borders: the borders

```sh
plenka borders
```

Shows where your [borders](exporting.md#borders) file is, and lists them:
name, and the values `--border` would take.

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
