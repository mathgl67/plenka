# Sign and frame the positives

A signature, a watermark, a caption or a border is added at the
[export](exporting.md) only. The scans, the frames' settings and the DNG files
never change.

## Signatures and watermarks

A signature is a text or a picture (your handwritten signature, a logo)
laid over the positives when they are exported.

The signatures are yours, for all your rolls; each roll chooses its own, none
by default.

1. At the **Export** step, **Edit…** beside **Signature** opens their window:
   **Add** one, and see it on a frame as you set it; drag it there to one of
   the nine places.
2. Tick **Use for this roll** there, or choose it in the **Signature** list.
3. It goes on all the roll's files but the DNG ones, and the frames are shown
   with it, on the sheet and large, at the **Export** step.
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

For some frames, select them: **Signature**, in the panel or in their menu,
signs them with another one (another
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

A border can be put around the positives when they are exported. As the signatures,
the borders are yours, for all your rolls, and each roll chooses its own;
there is none by default.

1. At the **Export** step, choose one in the **Border** list: thin white, a
   line around the picture, mat, instant print… **Black line on white** is
   that of the prints that show the edge of the negative: against the
   picture, on white paper. Photographers printed it so that the press would
   not crop their choice; **Filed carrier** has the uneven edge of a carrier
   filed by hand.
2. It goes on all the roll's files but the DNG ones, and the frames are shown
   in it at this step. With several recipes, **on:** says which files
   get it.

For some frames, select them: **Border**, in the panel or in their
menu, gives them another one, or none.

**Edit…** opens the borders' window, to change them or make your own: the
list on the left (**Add** under it, the icons on a border duplicate or
remove it), the selected frame in the border, and its settings; **Use for this
roll** chooses it. One removed can be **put back** until the window is closed;
the signatures' window does the same. A border renamed is followed by the
roll open; the other rolls that name it say so at their **Export** step.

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
the **Ratio** of the [recipe](exporting.md#recipes); without recipes, with `-o`, the key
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
