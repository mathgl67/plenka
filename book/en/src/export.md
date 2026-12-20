# Exporting

**Export positives** writes the positives into the roll's folder, as
[`plenka convert`](converting.md) would, with the roll's information
written into each one. What is written comes from **recipes**: each
recipe is a format, a size and a color space, and writes into its own
folder of the roll. A roll can be exported by several at once: full-size
TIFFs in `tiff/` and 1920-pixel JPEGs in `jpeg-1920/`, for example.

The **Export** tab of the side panel sets the roll's export; it is saved
in `plenka.toml` with the other settings. Its sections: **Positives** (the
names and the recipes), **Contact sheet**, and **Files** (where they go),
then the export's button. <kbd>Ctrl</kbd>+<kbd>E</kbd> exports too.

![The Export tab](images/8e-export.png)
*The Export tab, a contact sheet asked.*

| Setting | |
|---|---|
| **Name** | the positives' names, `{number}-{frame}` by default: see [Names](#names) |
| **Recipes** | a box per recipe: those ticked export the roll (the `export` key of `plenka.toml`); none ticked, the recipes exported by default |
| **Recipes…** | the recipes' window: see [Recipes](#recipes) |
| **Make a contact sheet** | also `<number>-contact.pdf` at the roll's root, with the frames per strip (**Per strip**), the strips' turn (**Strips**) and the page's orientation (**Page**) |

**Files** shows where the files go: each recipe's first file and the
contact sheet. After an export, the report lists the files and the dusty
frames, and a version of the settings is kept in the
[history](information.md#history).

When a recipe's folder already holds files (an earlier export), **Export
positives** asks first: **Empty and export** empties these folders, then
writes the positives, so that no file of the earlier export is left among
the new ones (a frame removed since, a former name); **Cancel** leaves
everything as it is. A folder holding the roll's scans or its
`plenka.toml` is never emptied: the export stops and the report says why.

## Recipes

The recipes are yours, not the roll's: every roll can use them. plenka
comes with three, `tiff` (16 bits, full size, exported by default), `jpeg`
and `dng`. **Recipes…** opens a window where they are added, duplicated,
removed and set:

![The export recipes](images/8d-recipes.png)

| Field | |
|---|---|
| **Recipe** | its name, the one rolls tick |
| **Folder** | the folder it writes into, in the roll's folder (its name by default) |
| **Format** | TIFF, JPEG or DNG (see [Output formats](output-formats.md)) |
| **Reduce to** | the positives reduced to this long edge (not for DNG) |
| **Color space** | sRGB, Adobe RGB or ProPhoto, for color positives (not for DNG) |
| **Quality** | JPEG quality |
| **Bits** | 8 or 16, for TIFF |
| **Compression** | lossless (ticked by default) or none, for TIFF and DNG (see [Compression](output-formats.md#compression)) |
| **File names** | names of its own, as the roll's **Name**; empty, the roll's |
| **Exported by default** | by the rolls that tick none |

A frame is rendered once for each color space its recipes use, then each
recipe writes its file from it. Changing a recipe changes what the next
export of every roll that uses it writes.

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
```

Each table is a recipe, its name the table's. Its keys: `folder` (the
recipe's name if not given), `format` (`tiff`, `jpeg`, `dng`), `size`
(pixels, long edge), `quality` (92), `bits` (16), `color-space` (`srgb`,
`adobe-rgb`, `prophoto`), `compression` (`lossless`, `none`) and `name`. `default` lists the recipes exported
by default. Once the file is there, it holds all the recipes: those
plenka comes with are only used without it.

## Names

The positives are named after the roll's **Number** (in the
[information](information.md)) and the frame's: a roll numbered `2026-06`
gives `2026-06-01.jpg`, `2026-06-02.jpg`… Without a number, the roll's
folder name stands in for it. The name can hold:

| Field | |
|---|---|
| `{number}` | the roll's number, else its folder's name |
| `{frame}` | the frame's number, two digits: `01`, `02`… |
| `{roll}` | the roll's folder name |
| `{scan}` | the scan's file name, without `.tiff` |

`{frame}` (or `{scan}`) must be in it, so that each frame gets its own
file. The section shows the first names, or why a name will not do. It is
the `name` key of `plenka.toml`, and `--name` of `plenka convert` and
`plenka scan-frames --convert`. A recipe with names of its own uses them
instead.

With `plenka convert`, positives exported before under other names stay
as they are: the report says so, and they can be removed by hand.
