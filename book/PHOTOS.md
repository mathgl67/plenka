# The guide's photographs

The pictures in `en/src/images/` and `fr/src/images/`, screenshots
included, show photographs © mathgl67, all rights reserved. They are
reproduced with the guide only; the LGPL does not cover them. The logo is
plenka's, under its license.

No one is to be seen in them, not even far away: check at 100% before
adding one.

## How they are made

| Pictures | From (`captures/film/`) |
|---|---|
| screenshots, `negative-positive` | `2026-12-13_portra-160nc-135`: 02, 06, 03 and 08, copied as 01 to 04 |
| `perspective` | the 6x6's 01, 04, 08 and 10, copied as 01 to 04 |
| `help-menu` | the same roll and shots, cropped to 980 x 480 at the bottom left |
| `help` | the same: the F1 window over the sheet, a frame selected |
| `frame-settings` | the same, cropped to 376 x 482 at the top right: the panel |
| `preferences` | the same, cropped to 700 x 440 at the bottom left |
| `scan` | `2026-12-14-bw_6x6/preview-10.tiff` |
| `export`, in French | the shot `export-french`, its labels in French |
| `infrared` | the Portra's 02, a detail of the sky: `--no-ice`, `-ir.tiff`, cleaned |
| `local-tone` | the 6x6's 04, `--local 0`, `0.5` and `1` |
| `contact-sheet` | the 6x6's 01, 02, 04, 06, 08 and 10, `--contact-row 3 --contact-turn 0`, the top of the page |
| `black-and-white` | `2026-12-14_bw_6x7_hp5`: 05 and 09; the 6x6's 10 |

The screenshots come from the `shots` test, which writes to the roll it
opens: give it a copy, in a folder whose path may be shown.

```sh
PLENKA_GUI_ROLL=/media/photos/2026-014 PLENKA_GUI_PREVIEW=$PWD/captures/film/2026-12-14-bw_6x6/preview-10.tiff \
    cargo test --release -p plenka-gui shots::shots -- --ignored --test-threads=1
magick target/plenka-gui-shots/en/frame.png -strip -define webp:use-sharp-yuv=1 -quality 85 book/en/src/images/frame.webp
```

Without a `/media/photos`, `bwrap --dev-bind / / --tmpfs /media --bind <folder> /media/photos
<command>` shows the copies there, for the command alone.

The roll's `plenka.toml`:

```toml
black = "0.0002,0.0002,0.0003"
clarity = 0.15
contrast = 0.2
frame-size = "135"
vibrance = 0.35

[frames.4]
rotate = "180"

[frames.1]
picture = "0.90,19.30,23.40,17.55"

[frames.3]
picture = "0.90,4.80,19.20,28.80"
rotate = "180"
```

Its `roll.toml`:

```toml
number = "2026-014"
location = "Biarritz"
format = "135"
film = "Kodak Portra 160NC"
```

The perspective's has a test and a roll of its own, in a folder named `2026-015` (`PLENKA_GUI_PERSPECTIVE=…
cargo test --release -p plenka-gui perspective_shot -- --ignored`), whose
`plenka.toml` is:

```toml
frame-size = "6x6"
mirror = true

[frames.1]
clarity = 0.25
contrast = 0.4
exposure = 0.793
perspective-lines = "50.88,19.09,51.77,38.47;8.1,25.93,6.7,42"
rotate = "0"
```

The test changes the copy: put both files back, and remove its `.plenka/`,
before running it again.
