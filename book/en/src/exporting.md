# Export the positives

## In the interface

Click **Export positives**, or press <kbd>Ctrl</kbd>+<kbd>E</kbd>. The
files go into the roll's folder: `tiff/` by default. To choose what is
written, open the **Export** tab and tick one or several recipes.

![The Export tab](images/export.webp)
*The Export tab, a contact sheet asked.*

If the folders already hold an earlier export, plenka asks before emptying
them: see [The Export tab](export.md).

## At the command line

```sh
plenka convert 2026-014/                                  # the roll's recipes
plenka convert 2026-014/ --export jpeg                    # this one
plenka convert 2026-014/ -o elsewhere/ --format jpeg --resize 2048
```

## Recipes

The recipes are yours, not the roll's: every roll can use them. plenka
comes with three, `tiff` (16 bits, full size, exported by default), `jpeg`
and `dng`. **Recipes…** opens a window where they are added, duplicated,
removed and set:

![The export recipes](images/recipes.webp)
*The recipes' window.*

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

The recipes are saved, as soon as they are changed, in
[`recipes.toml`](recipes-file.md), which can also be written by hand.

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

## For another program

- **Lightroom, darktable, RawTherapee**: the `dng` recipe. It holds the
  positive before the tone curve, with full latitude: see
  [DNG](output-formats.md#dng).
- **A photo editor**: 16-bit TIFF, in Adobe RGB or ProPhoto if you will push
  the colors.
- **The web**: JPEG in sRGB, reduced to 1920 pixels or so.
