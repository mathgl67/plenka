# The Export tab

The export writes the positives into the roll's folder, as
[`plenka convert`](converting.md) would, with the roll's information
written into each one. What is written comes from **recipes**: each
recipe is a format, a size and a color space, and writes into its own
folder of the roll. A roll can be exported by several at once: full-size
TIFFs in `tiff/` and 1920-pixel JPEGs in `jpeg-1920/`, for example.

The **Export** tab of the side panel sets the roll's export; it is saved
in `plenka.toml` with the other settings. Its sections: **Frames** (the whole roll or
the selection), **Positives** (the recipes and the names), **Signature and
border**, **Contact sheet** and **Files** (where they go), then the button that
exports, which says how many frames and by which recipes.
**Export…** in the top bar, or <kbd>Ctrl</kbd>+<kbd>E</kbd>, shows the tab;
<kbd>Ctrl</kbd>+<kbd>E</kbd> pressed again there does what the button says.

![The Export tab](images/export.webp)
*The Export tab, a contact sheet asked.*

| Setting | |
|---|---|
| **Name** | the positives' names, `{number}-{frame}` by default: see [Names](exporting.md#names); **Insert a field** adds one at the end |
| **Recipes** | a box per recipe, what it writes under its name: those ticked export the roll (the `export` key of `plenka.toml`); without this key, the recipes exported by default. With none ticked, nothing can be exported |
| **Edit…** | under the recipes: the recipes' window: see [Recipes](exporting.md#recipes) |
| **Signature**, **Border** | the roll's [signature](exporting.md#signatures-and-watermarks) and [border](exporting.md#borders), none by default (the `signature` and `border` keys of `plenka.toml`); **Edit…** opens the window of yours |
| **on:** | with two recipes or more: the files that get it, all of them by default (the `signature-on` and `border-on` keys); never a DNG |
| **frame N has its own** | the frames whose signature or border is not the roll's; **As the roll** brings them back to it. To give one to some frames: their menu (right-click), or **Signature** and **Border** over the light table |
| **Seen as** | when the recipes do not all give the same: the one the frames are shown as |
| **Make a contact sheet** | also `<number>-contact.pdf` at the roll's root, with the frames per strip (**Per strip**), the strips' turn (**Strips**) and the page's orientation (**Page**) |

While the tab is open, the frames are shown with their signature and their
border, on the light table and large, as the export will write them.

**Files** shows where the files go: each recipe's first file and the
contact sheet. After an export, the tab says how many files were written and in how
long, with a button to open each folder; the report lists the files and the dusty
frames, and a version of the settings is kept in the
[history](history.md#earlier-versions).

An export of the whole roll replaces the files it writes, and only them: those of
an earlier export go to the system's trash. Where there is no trash (some
network drives), the export stops and the report says why: remove them
yourself.

The other files of these folders stay: those of a frame removed since or of a former
name, or yours. **Files** counts them; **Move to trash…** lists them, then
sends them to the trash once you agree. A folder that holds scans of the roll
or a `plenka.toml` is left out of this.

## Some frames only

[Select the frames](light-table.md#several-frames-at-once), then choose
**Selection** under **Frames**, or the export in a frame's menu. Only their positives are written:

- each is the same as in an export of the whole roll, whose analysis is
  still used;
- the files of these frames are written over, without going to the trash; the
  others stay;
- the contact sheet, which shows the whole roll, is left as it is.
