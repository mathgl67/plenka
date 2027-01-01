# Trials of the Canon FS4000US

2026-12-31 and the night after, while its driver was written (`2b68e20` to
`9c90e30`). Findings in [docs/fs4000.md](../../../docs/fs4000.md); VueScan's
USB captures are in [dumps](../../dumps/).

## Film

- **`strip-1`, `strip-2`, `1000dpi`:** the strip of six Kodak Portra 400
  negatives of `film/2026-12-31-fs4000-negcoul-portra-400`, which has it
  again at 2000 and 4000 dpi, with the finished driver.
- **`pano`:** a 24x65 black and white negative.
- **`empty-*`:** the two holders without film.

## What they are for

- **The infrared as the scanner gives it:** in `strip-1` and `strip-2` it is not yet
  laid over the picture (1 % smaller across). Made before `808c0b0`.
- **A slip:** the infrared of `strip-1/b-06` is 92 lines off its picture, the holder
  having slipped between the two passes; the same picture in `strip-2` did not.
- **Pieces of a panoramic picture:** the overlapping windows, to check how they are put
  together (`plenka-roll`'s `pieces.rs`).
- **Empty places:** `PLENKA_PREVIEWS=<path>:<path> cargo test -p plenka-roll
  scanned_previews -- --ignored --nocapture` tells the pictures found on the previews
  (absolute paths); none on the empty ones.

The panorama's windows:

```sh
plenka scan --source holder --film bw --depth 16 --gamma 1.0 -r 500 --area 0,Y,25.4,37.3888 -o pano/p500-a.tiff   # Y = 0, 32.385 (b), 38.1 (c)
plenka scan ... -r 2000 --area 0,Y,25.4,37.3888 -o pano/p2000-a.tiff                                              # Y = 6.0325, 38.1 (c)
plenka scan ... -r 2000 --area 0,7,25.4,68.4 -o pano/whole.tiff
```

## Files

<!-- desc
strip-1/b-06-ir.tiff: infrared 92 lines off: the holder slipped
strip-?/b-*-ir.tiff: infrared, not laid over the picture
strip-?/b-*.tiff: picture, color negative
strip-1/preview.tiff: preview of the strip
strip-1/preview-frames.tiff: the same, its frames drawn
strip-?/strip.log: time, position and focus of each picture
1000dpi-ir.tiff: its infrared
1000dpi.tiff: first picture at 1000 dpi
pano/p500-*.tiff: one window
pano/p2000-*.tiff: one window
pano/w[ac].tiff: one window, scanned again during the work on the lamp
pano/whole.tiff: the whole picture, put together by plenka
pano/preview-mixed.tiff: preview of a strip with the panoramic picture among others
empty-slides-preview.tiff: slide holder, empty, the lamp cold
empty-strip-preview.tiff: strip holder, empty, xpan format at 500 dpi
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `1000dpi-ir.tiff` | 785.9 KB | 1000 x 1472, gray 8-bit, 1000 dpi | its infrared |
| `1000dpi.tiff` | 6.4 MB | 1000 x 1472, RGB 16-bit, 1000 dpi | first picture at 1000 dpi |
| `empty-slides-preview.tiff` | 250.4 KB | 100 x 876, RGB 16-bit, 100 dpi | slide holder, empty, the lamp cold |
| `empty-strip-preview.tiff` | 8.7 MB | 500 x 4480, RGB 16-bit, 500 dpi | strip holder, empty, xpan format at 500 dpi |
| `pano/p2000-a.tiff` | 33.7 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | one window |
| `pano/p2000-c.tiff` | 33.7 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | one window |
| `pano/p500-a.tiff` | 1.6 MB | 500 x 736, RGB 16-bit, 500 dpi | one window |
| `pano/p500-b.tiff` | 1.6 MB | 500 x 736, RGB 16-bit, 500 dpi | one window |
| `pano/p500-c.tiff` | 1.6 MB | 500 x 736, RGB 16-bit, 500 dpi | one window |
| `pano/preview-mixed.tiff` | 525.3 KB | 100 x 896, RGB 16-bit, 100 dpi | preview of a strip with the panoramic picture among others |
| `pano/wa.tiff` | 1.7 MB | 500 x 736, RGB 16-bit, 500 dpi | one window, scanned again during the work on the lamp |
| `pano/wc.tiff` | 1.6 MB | 500 x 736, RGB 16-bit, 500 dpi | one window, scanned again during the work on the lamp |
| `pano/whole.tiff` | 48.5 MB | 2000 x 5384, RGB 16-bit, 2000 dpi | the whole picture, put together by plenka |
| `strip-1/b-01-ir.tiff` | 3.5 MB | 2000 x 2944, gray 8-bit, 2000 dpi | infrared, not laid over the picture |
| `strip-1/b-01.tiff` | 25.4 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | picture, color negative |
| `strip-1/b-02-ir.tiff` | 3.5 MB | 2000 x 2944, gray 8-bit, 2000 dpi | infrared, not laid over the picture |
| `strip-1/b-02.tiff` | 25.4 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | picture, color negative |
| `strip-1/b-03-ir.tiff` | 3.5 MB | 2000 x 2944, gray 8-bit, 2000 dpi | infrared, not laid over the picture |
| `strip-1/b-03.tiff` | 24.8 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | picture, color negative |
| `strip-1/b-04-ir.tiff` | 3.5 MB | 2000 x 2944, gray 8-bit, 2000 dpi | infrared, not laid over the picture |
| `strip-1/b-04.tiff` | 24.2 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | picture, color negative |
| `strip-1/b-05-ir.tiff` | 3.5 MB | 2000 x 2944, gray 8-bit, 2000 dpi | infrared, not laid over the picture |
| `strip-1/b-05.tiff` | 24.8 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | picture, color negative |
| `strip-1/b-06-ir.tiff` | 3.5 MB | 2000 x 2944, gray 8-bit, 2000 dpi | infrared 92 lines off: the holder slipped |
| `strip-1/b-06.tiff` | 25.6 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | picture, color negative |
| `strip-1/preview-frames.tiff` | 41.7 KB | 100 x 896, gray 8-bit, 100 dpi | the same, its frames drawn |
| `strip-1/preview.tiff` | 131.4 KB | 100 x 896, gray 16-bit, 100 dpi | preview of the strip |
| `strip-1/strip.log` | 562 B |  | time, position and focus of each picture |
| `strip-2/b-01-ir.tiff` | 3.5 MB | 2000 x 2944, gray 8-bit, 2000 dpi | infrared, not laid over the picture |
| `strip-2/b-01.tiff` | 25.3 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | picture, color negative |
| `strip-2/b-02-ir.tiff` | 3.5 MB | 2000 x 2944, gray 8-bit, 2000 dpi | infrared, not laid over the picture |
| `strip-2/b-02.tiff` | 25.4 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | picture, color negative |
| `strip-2/b-03-ir.tiff` | 3.5 MB | 2000 x 2944, gray 8-bit, 2000 dpi | infrared, not laid over the picture |
| `strip-2/b-03.tiff` | 24.8 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | picture, color negative |
| `strip-2/b-04-ir.tiff` | 3.5 MB | 2000 x 2944, gray 8-bit, 2000 dpi | infrared, not laid over the picture |
| `strip-2/b-04.tiff` | 24.2 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | picture, color negative |
| `strip-2/b-05-ir.tiff` | 3.5 MB | 2000 x 2944, gray 8-bit, 2000 dpi | infrared, not laid over the picture |
| `strip-2/b-05.tiff` | 24.7 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | picture, color negative |
| `strip-2/b-06-ir.tiff` | 3.5 MB | 2000 x 2944, gray 8-bit, 2000 dpi | infrared, not laid over the picture |
| `strip-2/b-06.tiff` | 25.4 MB | 2000 x 2944, RGB 16-bit, 2000 dpi | picture, color negative |
| `strip-2/strip.log` | 585 B |  | time, position and focus of each picture |
<!-- /files -->
