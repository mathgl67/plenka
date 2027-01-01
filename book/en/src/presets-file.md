# presets.toml: the presets

What a preset is, and the windows that save and manage them, are in [Keep
settings, and use them again](presets.md).

They are saved, as soon as they are changed, in `presets.toml`, next to
[`recipes.toml`](recipes-file.md) in plenka's configuration folder. The file
can be written by hand, [even while plenka is
open](recipes-file.md#changed-by-hand):

```toml
["Portra, soft"]
contrast = -0.1
shoulder = 0.5
vibrance = 0.15

[print]
curve = "0.2:0.16,0.8:0.86"
sharpen = 0.8
```

Each table is a preset, its name the table's, in quotes when it has a space. The
keys and the values are those of [`plenka.toml`](settings-file.md), these only:

- tone: `exposure`, `contrast`, `black-point`, `white-point`, `black-clip`,
  `white-clip`, `curve`, `local`, `highlights`, `shadows`, `clarity`,
  `vignette`, `vignette-size`, `toning`,
  `shoulder`, `film-gamma`, `frame-exposure`,
  `adapt`;
- color: `balance`, `balance-shadows`, `balance-highlights`, `saturation`,
  `vibrance`, `preserve-hue`, `neutral-mids`, `slide-color`, `restore`;
- sharpness and grain: `deblur`, `sharpen`, `sharpen-radius`,
  `sharpen-threshold`, `grain`, `color-noise`;
- cleaning: `ice-width`, `ice-threshold`, `dust`, `dust-size`,
  `dust-strength`, `dust-uniformity`, `dust-warn`, `dust-warn-specks`.

Any other key, or a value the option refuses, is an error, told with its place;
the interface then leaves the file as it is, and shows the presets plenka comes
with. Once the file is there, it holds all the presets: those plenka comes with
are only used without it. `plenka presets` shows where it is, and lists them.
