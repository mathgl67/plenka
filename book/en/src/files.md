# Where your files are

plenka has no catalog and no database: a roll is a folder, and what serves every
roll is in your configuration folder.

## A roll's folder

| File | |
|---|---|
| `01.tiff`, `02.tiff`… | the raw scans: [what to keep](conversion.md#what-the-scan-holds) |
| `01-ir.tiff`… | their infrared passes |
| `01-raw.dng`… | the camera's raw files they were made from ([`--keep-raw`](importing.md#film-photographed-with-a-digital-camera)) |
| `preview.tiff`, `preview-frames.tiff` | the holder's preview, alone and with the frames found |
| `plenka.toml` | [the settings](settings-file.md) of the roll and of its frames |
| `roll.toml` | [its information](roll-information.md) |
| `tiff/`, `jpeg/`… | the positives, a folder for each [recipe](exporting.md#recipes) |
| `2026-014-contact.pdf` | the [contact sheet](contact-sheet.md) |
| `scans.par2`, `scans.vol….par2` | the [protection of the scans](protecting.md) |
| `.plenka/` | the [earlier versions](history.md#earlier-versions) of the settings, and what plenka remembers for this roll |

A roll is moved, copied or renamed like any folder.

## Your configuration folder {#configuration}

| System | Folder |
|---|---|
| Linux | `~/.config/plenka/` (or `$XDG_CONFIG_HOME/plenka/`) |
| Linux, [Flatpak](install.md#flatpak) | `~/.var/app/io.github.mathgl67.plenka/config/plenka/` |
| macOS | `~/Library/Application Support/plenka/` |
| Windows | `%APPDATA%\plenka\` |

What it holds:

| File | |
|---|---|
| [`recipes.toml`](recipes-file.md) | your export recipes |
| [`signatures.toml`](signatures-file.md) | your signatures |
| [`borders.toml`](borders-file.md) | your borders |
| [`presets.toml`](presets-file.md) | your presets |
| [`curves.toml`](#curvestoml-your-curves) | your curves |
| [`keys.toml`](#keystoml-your-keys) | the keys you changed |
| `v600-firmware.bin` | [the V600's firmware](scanners.md#the-perfection-v600), if you gave it |
| `perf/` | the [statistics](performance.md), 14 days |

A file is there only once something was saved. All the `.toml` ones can be
edited by hand, [even while plenka is open](recipes-file.md#changed-by-hand).

The interface keeps apart its preferences, the rolls opened before and the size
of its window, in `app.ron`: in `~/.local/share/plenka/` on Linux, in the
configuration folder on macOS, in its `data\` folder on Windows. Without it, the
interface starts again from its defaults.

## curves.toml: your curves

The curves saved under a name ([The curve](tone.md#the-curve)) are in a
`[curves]` table:

```toml
[curves]
"soft S" = "0.2:0.16,0.8:0.86"
"lifted blacks" = "0:0.05,0.5:0.5"
```

The points are written as for [`--curve`](converting.md#the-values-of---curve).
A name cannot be that of a classic curve, nor `none`. At the command line, give
the points: the name of a curve of yours is not known there.

## keys.toml: your keys

The keys changed in the window of <kbd>F1</kbd> ([Change a key](keyboard.md#change-a-key)) are in
a `[keys]` table, a list for each action:

```toml
[keys]
crop = ["K"]
undo = ["Ctrl+Z", "F2"]
masks = []                      # no key
```

Only the actions changed are there: take a line away, and the action has its own keys again.
Change a key in the window to see the name its action has here. `Ctrl` is <kbd>Cmd</kbd> on a
Mac. The report (**?** menu) tells the names and the keys plenka does not know, and the keys
given twice.

## What to back up

- **The rolls' folders, whole.** The scans cannot be made again without the
  film; `plenka.toml` and `roll.toml` hold your work. The positives can be
  exported again.
- **The configuration folder**, to find your recipes, signatures, borders,
  presets, curves and keys again on another computer.

A damaged copy can be repaired if the roll is [protected](protecting.md).
