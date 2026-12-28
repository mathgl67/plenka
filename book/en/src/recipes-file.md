# recipes.toml: the export recipes

What a recipe is, and the window that edits them, are in [Export the
positives](exporting.md#recipes).

The recipes are saved, as soon as they are changed, in `recipes.toml` in
plenka's configuration folder (`~/.config/plenka/` on Linux,
`~/Library/Application Support/plenka/` on macOS, `%APPDATA%\plenka\` on
Windows); `plenka recipes` shows where, and lists them. The file can be
written by hand:

```toml
default = ["tiff"]

[tiff]
format = "tiff"

[web]
folder = "jpeg-1920"
format = "jpeg"
size = 1920
quality = 90

[prints]
format = "tiff"
bits = 16
color-space = "adobe-rgb"
name = "{number}-{frame}-print"

[square]
format = "jpeg"
size = 1080
ratio = "1:1"
```

Each table is a recipe, its name the table's. Its keys: `folder` (the
recipe's name if not given), `format` (`tiff`, `jpeg`, `dng`), `size`
(pixels, long edge), `quality` (92), `bits` (16), `color-space` (`srgb`,
`adobe-rgb`, `prophoto`), `compression` (`lossless`, `none`), `name`,
`ratio` (the file's
`W:H`, `free` if not given) and `turn` (`false`: the ratio taken as written,
not turned as the picture). `default` lists the recipes exported by default.

`signature`, in the files of plenka 0.4.0, names one of
[`signatures.toml`](signatures-file.md): the recipe signs with it the rolls that
choose none. Rolls choose [theirs](signatures.md#signatures-and-watermarks) now,
and their border.

Once the file is there, it holds all the recipes: those plenka comes with are
only used without it.

## Changed while plenka is open {#changed-by-hand}

`recipes.toml`, [`signatures.toml`](signatures-file.md),
[`borders.toml`](borders-file.md), [`presets.toml`](presets-file.md) and
`curves.toml` can be edited while plenka is open:

- When you come back to its window, plenka reads again those that changed, and
  says so.
- If something changed on both sides, plenka asks before it saves. **Read the
  file again** takes the file: what you changed in plenka is to be done again.
  **Replace the file** keeps what is in plenka: what was changed in the file is
  lost. **Cancel** writes nothing, and plenka asks again at the next change.
- A file that does not read, a bracket missing for example, is never written
  over. The report (**?** menu) says what is wrong.
