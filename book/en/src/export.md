# The Export tab

**Export positives** writes the positives into the roll's folder, as
[`plenka convert`](converting.md) would, with the roll's information
written into each one. What is written comes from **recipes**: each
recipe is a format, a size and a color space, and writes into its own
folder of the roll. A roll can be exported by several at once: full-size
TIFFs in `tiff/` and 1920-pixel JPEGs in `jpeg-1920/`, for example.

The **Export** tab of the side panel sets the roll's export; it is saved
in `plenka.toml` with the other settings. Its sections: **Positives** (the
names and the recipes), **Signature and border**, **Contact sheet**, **Frames** (the whole roll or
the selection), and **Files** (where they go), then the export's button.
<kbd>Ctrl</kbd>+<kbd>E</kbd> shows the tab; pressed again there, it does what
this button says.

![The Export tab](images/export.webp)
*The Export tab, a contact sheet asked.*

| Setting | |
|---|---|
| **Name** | the positives' names, `{number}-{frame}` by default: see [Names](exporting.md#names) |
| **Recipes** | a box per recipe: those ticked export the roll (the `export` key of `plenka.toml`); none ticked, the recipes exported by default |
| **Recipes…** | the recipes' window: see [Recipes](exporting.md#recipes) |
| **Signature**, **Border** | the roll's [signature](exporting.md#signatures-and-watermarks) and [border](exporting.md#borders), none by default (the `signature` and `border` keys of `plenka.toml`); **Edit…** opens the window of yours |
| **on:** | the recipes of the roll whose files get it: a box of the recipe's, for all the rolls it exports |
| **Frame N** | shown for the selected frames, under each: as the roll, another one, or none (their `signature` and `border` keys) |
| **Make a contact sheet** | also `<number>-contact.pdf` at the roll's root, with the frames per strip (**Per strip**), the strips' turn (**Strips**) and the page's orientation (**Page**) |

**Files** shows where the files go: each recipe's first file and the
contact sheet. After an export, the report lists the files and the dusty
frames, and a version of the settings is kept in the
[history](history.md#earlier-versions).

When a recipe's folder already holds files (an earlier export), **Export
positives** asks first: **Move to trash and export** sends these
folders to the system's trash, with all they hold (your own files too), then
writes the positives, so that no file of the earlier export is left among
the new ones (a frame removed since, a former name); **Cancel** leaves
everything as it is. A folder holding the roll's scans or its
`plenka.toml` is never emptied: the export stops and the report says why. So it does
where there is no trash (some network drives): empty the folder yourself.

## Some frames only

[Select the frames](light-table.md#several-frames-at-once), then choose
**Selection** under **Frames**, or **Export selection** over the light
table or in a frame's menu. Only their positives are written:

- each is the same as in an export of the whole roll, whose analysis is
  still used;
- the folders are not emptied: the files of these frames are replaced, the
  others stay;
- the contact sheet, which shows the whole roll, is left as it is.

**Export positives** in the top bar always exports the whole roll, whatever
is selected.
