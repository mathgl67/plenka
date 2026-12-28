# signatures.toml: the signatures

What a signature is, and the window that edits them, are in [Sign and frame the
positives](signatures.md#signatures-and-watermarks).

They are saved, as soon as they are changed, in `signatures.toml`, next to
[`recipes.toml`](recipes-file.md) in plenka's configuration folder. The file
can be written by hand, [even while plenka is
open](recipes-file.md#changed-by-hand):

```toml
[small]
text = """
© {year} {author}
{film} · {camera}"""
anchor = "bottom-right"
size = 3.5
margin = [2.5, 2.5]
opacity = 70
color = "auto"

[hand]
image = "signature.png"
anchor = "bottom-left"
size = 10

[proof]
text = "Proof"
tile = true
angle = -30
opacity = 30
```

Each table is a signature, its name the table's (`none` is taken: it stands
for no signature). Lengths are percentages of the photograph's short edge.

| Key | Default | |
|---|---|---|
| `text` | `© {author}` | its lines and fields |
| `image` | | a PNG drawn instead of the text |
| `font` | Inter | a `.ttf` or `.otf` file |
| `anchor` | `bottom-right` | `top-left`, `top`, `top-right`, `left`, `center`, `right`, `bottom-left`, `bottom`, `bottom-right` |
| `place` | `photo` | `photo`, or `border`: a caption in the [border](signatures.md#borders), under the photograph (`anchor` at the bottom) or over it (at the top); `tile`, `shadow` and the top margin are then unused. On the photograph where there is no border wide enough |
| `size` | 3.5 (picture: 10) | the height of a line, or of the picture, 0.5 to 100 |
| `margin` | 2.5 | from the edges, 0 to 40: one number, or `[side, top or bottom]` |
| `angle` | 0 | degrees, clockwise positive |
| `opacity` | 70 | percent |
| `color` | `auto` (picture: `own`) | `auto`, `own` (the picture's) or `#rrggbb` |
| `shadow` | `true` | a soft shadow |
| `tile` | `false` | repeated over the whole photograph; `anchor` and `margin` are then unused |
| `gap` | 15 | between the repeated marks |

A picture or a font given without a folder is looked for next to the file. A
signature too wide for a photograph is reduced to fit it.

The fields are the keys of [`roll.toml`](roll-information.md) (`{author}`,
`{film}`, `{camera}`, `{lens}`, `{location}`, `{number}`…), the frame's own
values first, and `{frame}` (the frame's number), `{roll}` (the folder's
name) and `{year}` (the year in `shot`, else in `developed`).
