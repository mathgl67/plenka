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
signature = true
border = true
ratio = "1:1"
```

Each table is a recipe, its name the table's. Its keys: `folder` (the
recipe's name if not given), `format` (`tiff`, `jpeg`, `dng`), `size`
(pixels, long edge), `quality` (92), `bits` (16), `color-space` (`srgb`,
`adobe-rgb`, `prophoto`), `compression` (`lossless`, `none`), `name`,
`signature` and `border` (`true`: its files get the roll's
[signature](exporting.md#signatures-and-watermarks), its
[border](exporting.md#borders); `false` if not given), `ratio` (the file's
`W:H`, `free` if not given) and `turn` (`false`: the ratio taken as written,
not turned as the picture). `default` lists the recipes exported by default.

`signature` may also name one of [`signatures.toml`](signatures-file.md), as
in plenka 0.4.0: the recipe then signs with it the rolls that choose none.

Once the file is there, it holds all the recipes: those plenka comes with are
only used without it.
