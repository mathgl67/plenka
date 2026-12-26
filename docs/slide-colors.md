# The colors of slides

Up to 0.4.0, plenka took the scanner's linear red, green and blue for those of
sRGB. Slides came out dull, blue skies most of all. Since 0.5.0 they go
through a matrix (`plenka_filmscan::color::slide_matrix`, `--slide-color`):

```
R'   1.33 -0.40  0.07   R
G' = 0.07  0.98 -0.05 x G      (linear; each row adds up to 1: grays stay)
B'   0.03 -0.42  1.39   B
```

The automatic exposure is measured on the corrected colors
(`Collector::set_colors`): slides whose lightest parts are strongly colored
would else come out up to about a third of a stop off. On the roll below it
changes nothing visible (0.2% at most).

## How it was measured (2026-12-26)

Eight Velvia 645 slides scanned on one V700, by plenka at 1200 dpi
(`captures/film/jmk/2026-12-16-01 diapos`) and by VueScan at 2400 dpi
(`captures/film/jmk/avec Vuescan`: its raws, and its JPEGs in sRGB, which are
mirrored top to bottom).

- Both reduced in linear light to 150 dpi, moved over each other by phase
  correlation; only even areas kept, neither near black nor near white.
- VueScan's raw is plenka's scan, but for a gain: the scanner's colors are
  the same, the difference is in VueScan's rendering.
- VueScan's positive is that raw through one matrix, and a gain per channel of
  each frame's own (its white balance). Matrix and gains fitted together, the
  matrix's rows held to a sum of 1, outliers (its watermark) weighed down.

The matrix fitted without a frame, tried on that frame (median error of the
worst channel, gains fitted in both cases):

| Frame | Gains alone | With the matrix |
|---|---:|---:|
| 2 | 4.1% | 2.1% |
| 3 | 5.6% | 2.6% |
| 5 | 3.3% | 2.2% |
| 6 | 3.7% | 1.6% |
| 8 | 10.0% | 1.6% |
| 1, 4, 7 (backlit, few even areas) | 12–20% | 7–17% |

The coefficients move by about 0.05 at most from one of these fits to the
next, frame 7's left out apart (0.12).

## What it is not

- VueScan is a reference, not the truth: an IT8 target on slide film would
  give the real matrix.
- One film, one scanner. The V750 is the V700; the V800 and V850 are taken to
  see the same colors, not measured.
- VueScan's balance of each frame is not taken: a warm backlit sky stays
  warm, one exposure and one balance for the roll.
- SANE has coefficients of this kind for Epson's scanners. Its code is GPL-2.0:
  they are not used here.
