# borders.toml: the borders

What a border is, and the window that edits them, are in [Sign and frame the
positives](signatures.md#borders).

They are saved, as soon as they are changed, in `borders.toml`, next to
[`recipes.toml`](recipes-file.md) in plenka's configuration folder. The file
can be written by hand, [even while plenka is
open](recipes-file.md#changed-by-hand):

```toml
["Warm print"]
width = 6
color = "off-white"
bottom = 2
line = 0.9
line-color = "black"
rough = 40

["Line alone"]
line = 0.4
```

Each table is a border, its name the table's, in quotes when it has a space
(`none`, a number or a name with `=` are not names: they have their own
meaning). Lengths are percentages of the photograph's short edge.

| Key | Default | |
|---|---|---|
| `width` | 0 | on every side, 0 to 50 |
| `color` | `white` | `white`, `black`, `gray`, `off-white` or `#rrggbb` |
| `bottom` | 0 | added at the bottom, 0 to 100 |
| `line` | 0 | the thickness of the line around the picture, 0 (none) to 10 |
| `line-color` | `black` | as `color` |
| `gap` | 0 | between the picture and the line; the line stays within `width`, unless that is 0 |
| `rough` | 0 | how uneven the line's outer edge is, 0 (straight) to 100 |

The file's ratio is not a border's: it is the
[recipe's](recipes-file.md). Once the file is there, it holds all the
borders: those plenka comes with are only used without it. `plenka borders`
shows where it is, and lists them.
