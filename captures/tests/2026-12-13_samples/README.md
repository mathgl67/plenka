# Number of samples: 1 vs 2 readings per line

2026-12-13 01:46–01:48. escil d7d4b2e (`--samples N`, VueScan's "Number
of samples": the scan runs at N times the vertical resolution and lines
are averaged).

## Film and area

Frame 1 of the Kodak Ektar 100 strip
([film/2026-12-12_ektar-100-645](../../film/2026-12-12_ektar-100-645/)):
area `3.4,36.3,56.6,42.2` mm, 800 dpi, RGB 16-bit linear, film type
negative.

## Scans

Each setting was scanned twice, so that the difference of the two scans
gives the scanner's own (temporal) noise:

```sh
for n in 1 2; do
  escil scan --source tpu -r 800 --depth 16 --linear --film color-negative --area 3.4,36.3,56.6,42.2 --samples $n -o samples-$n.tiff
done
for n in 1 2; do
  escil scan --source tpu -r 800 --depth 16 --linear --film color-negative --area 3.4,36.3,56.6,42.2 --samples $n -o samples-$n-b.tiff
done
# today: escil scan --source holder -r 800 --depth 16 --film color --area 3.4,36.3,56.6,42.2 --samples $n -o ...
python3 -I tnoise.py samples-1.tiff samples-1-b.tiff samples-2.tiff samples-2-b.tiff
```

## Results

Densest 15% of the frame (16x16 blocks). Scanner noise is the standard
deviation of the difference of the two scans, divided by √2:

| | R | G | B | Scan time |
|---|---|---|---|---|
| 1 sample | 0.00095 | 0.00096 | 0.00083 | 19 s |
| 2 samples | 0.00062 | 0.00062 | 0.00056 | 37 s |

- **Scanner noise:** it drops by 1.5, where √2 was expected.
- **Total noise:** in flat dense areas the total signal-to-noise ratio
  improves much less: R +2%, G +4%, B +12%.
- **Why:** film grain and fixed-pattern noise, which a second reading
  repeats, dominate there.
- **Default:** `--samples` stays at 1.

## Files

<!-- desc
samples-1.tiff: 1 sample, first scan
samples-1-b.tiff: 1 sample, second identical scan
samples-2.tiff: 2 samples, first scan
samples-2-b.tiff: 2 samples, second identical scan
tnoise.py: the temporal noise measurement used for the table
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `samples-1-b.tiff` | 13.6 MB | 1782 x 1329, RGB 16-bit, 800 dpi | 1 sample, second identical scan |
| `samples-1.tiff` | 13.6 MB | 1782 x 1329, RGB 16-bit, 800 dpi | 1 sample, first scan |
| `samples-2-b.tiff` | 13.6 MB | 1782 x 1329, RGB 16-bit, 800 dpi | 2 samples, second identical scan |
| `samples-2.tiff` | 13.6 MB | 1782 x 1329, RGB 16-bit, 800 dpi | 2 samples, first scan |
| `tnoise.py` | 1.3 KB |  | the temporal noise measurement used for the table |
<!-- /files -->
