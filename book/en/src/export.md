# Exporting

**Export positives** writes the positives in the roll's `positives/`
folder, as [`plenka convert`](converting.md) would, with the roll's
information written into each one.

The **Export** section of the settings, below the others, sets what is
written; it is saved in `plenka.toml` with the other settings.

| Setting | |
|---|---|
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
