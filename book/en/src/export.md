# The Export tab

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

![The Export tab](images/export.webp)
*The Export tab, a contact sheet asked.*

| Setting | |
|---|---|
| **Name** | the positives' names, `{number}-{frame}` by default: see [Names](exporting.md#names) |
| **Recipes** | a box per recipe: those ticked export the roll (the `export` key of `plenka.toml`); none ticked, the recipes exported by default |
| **Recipes…** | the recipes' window: see [Recipes](exporting.md#recipes) |
| **Signatures…** | the signatures' window: see [Signatures and watermarks](exporting.md#signatures-and-watermarks) |
| **Frame N** | shown for the selected frame when a recipe signs: signed as the recipes say, by another signature, or not (its `signature` key) |
| **Make a contact sheet** | also `<number>-contact.pdf` at the roll's root, with the frames per strip (**Per strip**), the strips' turn (**Strips**) and the page's orientation (**Page**) |

**Files** shows where the files go: each recipe's first file and the
contact sheet. After an export, the report lists the files and the dusty
frames, and a version of the settings is kept in the
[history](history.md#earlier-versions).

When a recipe's folder already holds files (an earlier export), **Export
positives** asks first: **Empty and export** empties these folders, then
writes the positives, so that no file of the earlier export is left among
the new ones (a frame removed since, a former name); **Cancel** leaves
everything as it is. A folder holding the roll's scans or its
`plenka.toml` is never emptied: the export stops and the report says why.
