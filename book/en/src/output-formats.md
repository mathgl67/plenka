# Output formats

| Format | |
|---|---|
| **TIFF** | 8 or 16 bits (`--output-depth`), with an ICC profile: sRGB, Adobe RGB or ProPhoto for color, gray for B&W; compressed without loss (see [Compression](#compression)) |
| **JPEG** | 8 bits, with the same ICC profiles; quality `--jpeg-quality` (92) |
| **DNG** | linear DNG of the positive *before* the tone curve, for raw converters; compressed without loss |

An export [recipe](exporting.md#recipes) sets these for its positives; the
options below are those of `plenka convert -o`. Every positive carries
the roll's information as XMP: see
[roll.toml](roll-information.md#in-the-positives).

## DNG

The DNG (LinearRaw, 16 bits) holds the positive with the film base,
balance, infrared cleaning, rotation and mirror applied, but no shoulder,
no sharpening, no output curve, and without your [retouching](retouch.md);
the specks `--dust` removes are left in:
it is a raw, to be edited again. The automatic exposure is
stored as BaselineExposure, with one stop of headroom above the white
point, so Lightroom, darktable or RawTherapee open it like a raw file with
full latitude. Tools that ignore BaselineExposure, such as ImageMagick,
show it darker.

It also holds a preview, a JPEG of 2048 pixels, which file managers show without
developing the file: the picture with its exposure, but without the settings that
the DNG leaves out.

## Compression

TIFF and DNG files are compressed without loss by default: the pixels read
back are exactly those written. A TIFF uses Deflate with the horizontal
predictor (which every program that reads TIFF knows, as "ZIP"), a DNG
lossless JPEG (the usual compression of DNG files). The gain depends on
the grain: a 16-bit color scan takes about 70% of its uncompressed size, a
grainy 16-bit B&W scan about 85%, an 8-bit infrared pass about 40%, a
16-bit positive about 80%, a DNG about 60%. `--compression none` writes
them uncompressed, which is a little faster; a [recipe](exporting.md#recipes)
has the same choice. The raw scans of `scan-frames` and `scan` are
compressed the same way, and plenka reads uncompressed, Deflate and LZW
TIFFs. A TIFF of more than 4 GiB is written as BigTIFF, which some programs
do not read; a DNG stops at 4 GiB.

## Color spaces

`--color-space` sets the space of color positives: `srgb` (the default),
`adobe-rgb` or `prophoto`, with the matching ICC profile embedded. The
wider spaces keep saturated colors that sRGB clips, for editing: use them
with 16-bit TIFF (ProPhoto in an 8-bit JPEG bands). The contact sheet
stays sRGB; the DNG has its own color.

## Reduced sizes

- `--resize 3000` writes the positive itself at 3000 pixels on its long
  edge, instead of the scan's full size (never enlarged; the resolution in
  the file is scaled so the print size stays).
- `--extra jpeg:2048` also writes a reduced copy beside each positive, as
  `<positive>-2048.jpg`; repeat it for several sizes
  (`--extra jpeg:2048 --extra jpeg:800`). It works beside a DNG too.

Both are reduced on linear values (Lanczos), so fine light detail keeps
its brightness.
