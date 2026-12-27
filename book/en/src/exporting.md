# Export the positives

## In the interface

Click **Export…** in the top bar, or press <kbd>Ctrl</kbd>+<kbd>E</kbd>: the
**Export** tab opens. Tick one or several recipes, then click the button at the
bottom of the tab, or press <kbd>Ctrl</kbd>+<kbd>E</kbd> again. The files go into
the roll's folder: `tiff/` by default.

![The Export tab](images/export.webp)
*The Export tab, a contact sheet asked.*

An earlier export's files are replaced, the other files of the folders kept: see [The Export tab](export.md). To export a few frames, select them
and choose **Selection** in the tab: see
[Some frames only](export.md#some-frames-only).

## At the command line

```sh
plenka convert 2026-014/                                  # the roll's recipes
plenka convert 2026-014/ --export jpeg                    # this one
plenka convert 2026-014/ -o elsewhere/ --format jpeg --resize 2048
```

## Recipes

The recipes are yours, not the roll's: every roll can use them. plenka
comes with three, `tiff` (16 bits, full size, exported by default), `jpeg`
and `dng`. **Edit…**, under them in the **Export** tab, opens a window where they are set: the list on the
left says what each one writes (**Add** under it, the icons on a recipe
duplicate or remove it) and which export **this roll**; in the middle, the
selected frame as the recipe writes it, its signature and its border; on the
right its fields, with an example of the file it writes at the bottom.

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
| **Ratio** | the file's width and height, `1:1`, `4:5`…, free by default: the picture is never cut, its [border](#borders) grows to reach it, or white is added without one (not for DNG) |
| **turned as the picture** | the ratio follows the picture, 3:2 being 2:3 around an upright one; unticked, taken as written, for an upright 4:5 whatever the picture |
| **File names** | names of its own, as the roll's **Name**; empty, the roll's |
| **Exported by default** | by the rolls that tick none |

A frame is rendered once for each color space its recipes use, then each
recipe writes its file from it. Changing a recipe changes what the next
export of every roll that uses it writes.

The recipes are saved, as soon as they are changed, in
[`recipes.toml`](recipes-file.md), which can also be written by hand.

## Signatures and watermarks

A signature is a text or a picture (your handwritten signature, a logo)
laid over the positives when they are exported. The scans, the frames'
settings and the DNG files never change.

The signatures are yours, for all your rolls; each roll chooses its own, none
by default.

1. In the **Export** tab, **Edit…** beside **Signature** opens their window:
   **Add** one, and see it on a frame as you set it; drag it there to one of
   the nine places.
2. Tick **Use for this roll** there, or choose it in the **Signature** list.
3. It goes on all the roll's files but the DNG ones, and the frames are shown
   with it, on the light table and large, while the **Export** tab is open.
4. With several recipes, **on:** says which files get it: the JPEG for the web
   for instance, and not the prints. This is the roll's: the others are left
   alone.

| Setting | |
|---|---|
| **Content** | a text, or a picture: a PNG, transparent around the signature |
| **Text** | one or several lines; **Insert a field** adds one of the roll's [information](information.md), such as `© {year} {author}` |
| **Font** | Inter, or a font file of yours (`.ttf`, `.otf`) |
| **Size** | of a line, or of the picture, in percent of the short edge: the same look at every export size |
| **Laid** | on the photograph, or in the border: [a caption](#a-caption-in-the-border) |
| **Place**, margins, **Angle** | one of nine places, how far from the edges, and any turn |
| **Color** | auto: white, or dark where the photograph is light under it; or the one you choose; or the picture's own. On black and white, always gray |
| **Opacity**, **Shadow** | how much it shows, and a soft shadow to read it on any background |
| **Repeat over the picture** | a watermark over the whole photograph, for proofs |

A field without a value goes with what separates it from the one before: `{film} ·
{camera}` gives the film alone when the camera is not known. A line whose
fields are all empty is not written. The window says, under the text, which
fields have no value on the frame shown.

For some frames, select them: **Signature**, over the light table (the
**Export** tab open) or in their menu, signs them by another one (another
corner) or not at all.

The roll's is the `signature` key of `plenka.toml`, a frame's that of its
`[frames.N]`. At the command line, `--signature <name>` takes the place of
the roll's, `--signature none` leaves the positives unsigned, and
`--signature-on <recipe>` signs the files of this recipe alone (repeat it for
several; the `signature-on` key):

```sh
plenka convert 2026-014/ -o web/ --format jpeg --resize 2048 --signature small
```

They are saved in [`signatures.toml`](signatures-file.md).

## Borders

A border can be put around the positives when they are exported: the scans
and the frames' settings never change, nor do DNG files. As the signatures,
the borders are yours, for all your rolls, and each roll chooses its own;
there is none by default.

1. In the **Export** tab, choose one in the **Border** list: thin white, a
   line around the picture, mat, instant print… **Black line on white** is
   that of the prints that show the edge of the negative: against the
   picture, on white paper. Photographers printed it so that the press would
   not crop their choice; **Filed carrier** has the uneven edge of a carrier
   filed by hand.
2. It goes on all the roll's files but the DNG ones, and the frames are shown
   in it while the tab is open. With several recipes, **on:** says which files
   get it.

For some frames, select them: **Border**, over the light table or in their
menu, gives them another one, or none.

**Edit…** opens the borders' window, to change them or make your own: the
list on the left (**Add** under it, the icons on a border duplicate or
remove it), the selected frame in the border, and its settings; **Use for this
roll** chooses it. One removed can be **put back** until the window is closed;
the signatures' window does the same. A border renamed is followed by the
roll open; the other rolls that name it say so in their **Export** tab.

![The borders](images/borders.webp)
*The borders' window.*

| Setting | Key | |
|---|---|---|
| **Width** | `width` | the border on every side |
| **Border color** | `color` | `white`, `black`, `gray`, `off-white` or any (`#rrggbb`). On black and white, always gray |
| **More below** | `bottom` | added at the bottom, as on an instant print or a mat |
| **Line** | `line` | the thickness of a thin line around the picture, with a border or alone |
| **Line color**, **Gap** | `line-color`, `gap` | its color, and how far it is from the picture (0: against it) |
| **Uneven edge** | `rough` | how uneven the line's outer edge is, 0 (straight) to 100; the same on every frame, as a roll is printed through one carrier |

Lengths (all but `rough`) are in percent of the picture's short edge: the
same look at every size. The recipe's size is the file's, border included;
the print's resolution stays the picture's. For a square or a 4:5 file, set
the **Ratio** of the [recipe](#recipes); without recipes, with `-o`, the key
`ratio` (`ratio=4:5`), and `turn=false` for it to be taken as written.

They are saved in [`borders.toml`](borders-file.md). The roll's is the
`border` key of `plenka.toml`, a frame's that of its `[frames.N]`; it may
also be a border's own values. At the command line, `--border` takes the
place of the roll's, by name or by the keys above; a number alone is the
width:

```sh
plenka convert 2026-014/ --border "Black line on white"    # on all but the DNG ones
plenka convert 2026-014/ --border 5 --border-on jpeg          # on the JPEG alone
plenka convert 2026-014/ -o web/ --format jpeg --resize 1920 --border 5
plenka convert 2026-014/ -o web/ --format jpeg --resize 1080 --border width=4,color=black,ratio=1:1
```

### A caption in the border

A [signature](#signatures-and-watermarks) can be written in the border rather
than on the photograph: in the signatures' window, **Laid**: **In the
border**. It goes under the photograph, or over it, aligned with its sides or
its middle. Its text may be the roll's information, such as `{film} ·
{camera} · {year}`. Choose it as the roll's **Signature**, with a border wide
at the bottom (**Instant print**, **Mat**).
Where the border is too thin, it is reduced to fit; without a border, it goes
on the photograph.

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
| `{film}`, `{camera}` | from the [information](information.md) |
| `{date}` | the frame's **Shot**, as it is written there |
| `{recipe}` | the recipe's name |

What the information does not say is left out, with what separates it:
`{date}-{film}-{frame}` gives `2026-07-20-Portra 400-01`, or `Portra 400-01`
without a date.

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
