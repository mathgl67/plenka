# Film photographed with a Pentax K-5

One frame of 135 B&W film (the user's), 2026-12-15: PEF 14 bits, 1/25 s, f/5.6,
ISO 100, and the camera's JPEG.

- `VIII23-III4.pef`: the raw file; black level 67, white balance "Shade".
- `VIII23-III4.jpg`: the camera's own rendering, "Bleach bypass", contrast +4: its blocked
  shadows and green tint are that, not a reference for colors.

What was learned (2026-12-29, branch `apn-lot3`):

- `plenka import VIII23-III4.pef -o roll/ --film bw --frame-size 135`: 4928 x 3264 px,
  3120 dpi by the picture's edges; the DNG kept gives the same scan again.
