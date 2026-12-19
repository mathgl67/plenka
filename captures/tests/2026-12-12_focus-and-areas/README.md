# Focus test, and transparency unit area 1 vs area 2

## Film

The same B&W 120 strip (two 6x7 frames) as
[film/2026-12-12_bw-120-6x7](../../film/2026-12-12_bw-120-6x7/), in the
right slot of the 120 holder. It was not touched between these scans and
the roll1 and roll2 runs.

## Scans

All with escil 52d9b9d–3dfc41e (debug build), 2026-12-12 22:58–23:12.
Old option names; today `--source tpu` is `--source holder`, `tpu2` is
`--source glass`, and `--linear` is the default for film.

**1. First holder preview** (22:58): RGB at 200 dpi, film type positive.

```sh
escil scan --source tpu -r 200 --depth 16 --linear -o captures/tpu-preview-200-48bit.tiff
```

**2. `ESC p` focus test** (23:01–23:05):
- The same 38.1 x 15.2 mm patch of frame 1, at 2400 dpi, gray 16-bit,
  with `--focus` 0, 1, 2 and 3 mm.
- Then again with the corrected value mapping (`ESC p` = 0x40 + tenths
  of mm), at 2.5 and 0 mm.

```sh
for f in 0 1 2 3; do escil scan --source tpu -r 2400 --mode gray --depth 16 --linear \
  --area 53.3,38.1,38.1,15.2 --focus $f -o captures/focus-$f.tiff; done
for f in 2.5 0; do escil scan --source tpu -r 2400 --mode gray --depth 16 --linear \
  --area 53.3,38.1,38.1,15.2 --focus $f -o captures/focus-exact-$f.tiff; done
```

**3. Area 1 vs area 2** (23:05–23:07): whole-area previews at 100 dpi,
then the same patch through area 2. Area 2's origin is offset by about
+27.4 mm in x and −8.1 mm in y.

```sh
escil scan --source tpu2 -r 100 --mode gray --depth 16 --linear -o captures/tpu2-preview-100.tiff
escil scan --source tpu  -r 100 --mode gray --depth 16 --linear -o captures/tpu1-preview-100.tiff
escil scan --source tpu2 -r 2400 --mode gray --depth 16 --linear --area 80.7,30.0,38.1,15.2 -o captures/focus-area2.tiff
# today: --source holder / --source glass, and `escil dev sharpness` to compare
```

**4. First frame detection** (23:11, escil 190f48a) on the area 1
preview: `tpu1-frames.tiff`.

## Results

Sharpness is the standard deviation of the Laplacian over the mean
level, central 90%. It was measured again on 2026-12-13 with `escil dev
sharpness`:

| Scan | Sharpness | Mean |
|---|---|---|
| focus-0, -1, -2, -3 | 0.0365, 0.0365, 0.0364, 0.0364 | 0.444 |
| focus-exact-0, -2.5 | 0.0365, 0.0364 | 0.444 |
| focus-area2 (area 2, same patch) | 0.0251 | 0.446 |

- **`ESC p` is ignored on the V850:**
  - The scanner ACKs it, but `ESC q` always reads 0x40 and sharpness does
    not change.
  - Its model file (ES00FE.json) has no ESFocus key.
- **Focus follows the area instead:**
  - Area 1 (`ESC e 0x01`) is focused for the holders (Windows Epson
    Scan's "2.5 mm").
  - Area 2 (`ESC e 0x05`, film-area guide) is focused on the glass
    ("0.0 mm").
  - The same film in a holder is 31% softer through area 2.
- **In escil:** `--source holder` and `--source glass`. The V850's
  `--focus` is ignored with a warning.
- **Fine-tuning a holder:** use its mechanical height adjusters, and
  compare test scans with `escil dev sharpness`.

## Files

<!-- desc
tpu-preview-200-48bit.tiff: first holder preview, area 1, RGB 16-bit linear at 200 dpi
tpu-preview.png: the same, gamma 2.2, 50%
tpu-strip-positive.png: the strip negated (quick look, ImageMagick)
focus-?.tiff: frame 1 patch at 2400 dpi with --focus 0/1/2/3 mm (old ESC p mapping)
focus-exact-*.tiff: same patch with --focus 0 / 2.5 mm (ESC p 0x40 / 0x59)
focus-crop-100pct.png: 100% crop of focus-0, negated
focus-area2.tiff: same patch through area 2 (--source tpu2, now glass)
focus-0-crop.png: crop of focus-0 (area 1)
focus-area2-crop.png: same crop of focus-area2 (area 2)
area1-vs-area2-crop.png: the two crops side by side, normalised: area 2 is visibly softer
tpu1-preview-100.tiff: whole area 1 at 100 dpi, gray 16-bit linear
tpu2-preview-100.tiff: whole area 2 at 100 dpi, gray 16-bit linear (larger, offset area)
tpu1-preview-100.png: tpu1 preview, gamma 2.2
tpu2-preview-100.png: tpu2 preview, gamma 2.2
tpu1-vs-tpu2.png: the two previews side by side
tpu1-frames.tiff: first frame detection on the area 1 preview (190f48a): strip gray, frames white
tpu1-frames.png: the same at 70%
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `area1-vs-area2-crop.png` | 190.9 KB | 1200 x 400, gray 8-bit PNG | the two crops side by side, normalised: area 2 is visibly softer |
| `focus-0-crop.png` | 86.6 KB | 600 x 400, gray 8-bit PNG | crop of focus-0 (area 1) |
| `focus-0.tiff` | 8.4 MB | 3600 x 1436, gray 16-bit, 2400 dpi | frame 1 patch at 2400 dpi with --focus 0/1/2/3 mm (old ESC p mapping) |
| `focus-1.tiff` | 8.4 MB | 3600 x 1436, gray 16-bit, 2400 dpi | frame 1 patch at 2400 dpi with --focus 0/1/2/3 mm (old ESC p mapping) |
| `focus-2.tiff` | 8.4 MB | 3600 x 1436, gray 16-bit, 2400 dpi | frame 1 patch at 2400 dpi with --focus 0/1/2/3 mm (old ESC p mapping) |
| `focus-3.tiff` | 8.4 MB | 3600 x 1436, gray 16-bit, 2400 dpi | frame 1 patch at 2400 dpi with --focus 0/1/2/3 mm (old ESC p mapping) |
| `focus-area2-crop.png` | 78.1 KB | 600 x 400, gray 8-bit PNG | same crop of focus-area2 (area 2) |
| `focus-area2.tiff` | 8.3 MB | 3600 x 1436, gray 16-bit, 2400 dpi | same patch through area 2 (--source tpu2, now glass) |
| `focus-crop-100pct.png` | 141.5 KB | 700 x 450, gray 8-bit PNG | 100% crop of focus-0, negated |
| `focus-exact-0.tiff` | 8.4 MB | 3600 x 1436, gray 16-bit, 2400 dpi | same patch with --focus 0 / 2.5 mm (ESC p 0x40 / 0x59) |
| `focus-exact-2.5.tiff` | 8.4 MB | 3600 x 1436, gray 16-bit, 2400 dpi | same patch with --focus 0 / 2.5 mm (ESC p 0x40 / 0x59) |
| `tpu-preview-200-48bit.tiff` | 5.3 MB | 1180 x 1939, RGB 16-bit, 200 dpi | first holder preview, area 1, RGB 16-bit linear at 200 dpi |
| `tpu-preview.png` | 439.8 KB | 590 x 970, RGB 8-bit PNG | the same, gamma 2.2, 50% |
| `tpu-strip-positive.png` | 255.3 KB | 460 x 1200, gray 8-bit PNG | the strip negated (quick look, ImageMagick) |
| `tpu1-frames.png` | 80.8 KB | 413 x 678, gray 8-bit PNG | the same at 70% |
| `tpu1-frames.tiff` | 162.2 KB | 590 x 969, gray 8-bit, 100 dpi | first frame detection on the area 1 preview (190f48a): strip gray, frames white |
| `tpu1-preview-100.png` | 163.6 KB | 590 x 969, gray 8-bit PNG | tpu1 preview, gamma 2.2 |
| `tpu1-preview-100.tiff` | 510.9 KB | 590 x 969, gray 16-bit, 100 dpi | whole area 1 at 100 dpi, gray 16-bit linear |
| `tpu1-vs-tpu2.png` | 131.1 KB | 845 x 600, gray 8-bit PNG | the two previews side by side |
| `tpu2-preview-100.png` | 290.5 KB | 800 x 1000, gray 8-bit PNG | tpu2 preview, gamma 2.2 |
| `tpu2-preview-100.tiff` | 808.4 KB | 800 x 1000, gray 16-bit, 100 dpi | whole area 2 at 100 dpi, gray 16-bit linear (larger, offset area) |
<!-- /files -->
