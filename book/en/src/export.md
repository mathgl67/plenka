# Exporting

**Export positives** writes the positives in the roll's `positives/`
folder, as [`plenka convert`](converting.md) would, with the roll's
information written into each one.

The **Export** section of the settings, below the others, sets what is
written; it is saved in `plenka.toml` with the other settings.

| Setting | |
|---|---|
| **Name** | the positives' names, `{number}-{frame}` by default: see [Names](#names) |
| **Format** | TIFF, JPEG or DNG (see [Output formats](output-formats.md)) |
| **Color space** | sRGB, Adobe RGB or ProPhoto, for color positives |
| **Bits** | 8 or 16, for TIFF |
| **Quality** | JPEG quality |
| **Reduce to** | the positive itself reduced to this long edge |
| **Copies** | reduced copies next to each positive, such as `jpeg:2048, jpeg:800` |
| **Contact sheet** | also `positives/<roll>-contact.pdf`, with the frames per strip (**Per strip**) and the strips' turn (**Strips**) |

The section shows where the files go. After an export, the report lists
the files and the dusty frames, and a version of the settings is kept in
the [history](information.md#history).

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
file. The section shows the first name, or why a name will not do. It is
the `name` key of `plenka.toml`, and `--name` of `plenka convert` and
`plenka scan-frames --convert`.

Positives exported before under other names stay as they are: the report
says so, and they can be removed by hand.
