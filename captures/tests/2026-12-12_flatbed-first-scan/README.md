# First escil scan: flatbed, 150 dpi

2026-12-12 22:54. This is the first image escil got from the V850:
escil 470e60b, debug build, a paper document on the glass.

```sh
escil scan -r 150 -o captures/first-scan-150.tiff
# today (the flatbed defaults to gamma 1.8):
escil scan -r 150 -o first-scan-150.tiff
```

- **Settings:** flatbed, whole bed (8.5 x 11.7 in), RGB 8-bit, gamma
  1.8 (ESC/I gamma code 0x04).
- **Commands:** the FS W parameters were ported from Epson Scan 2's
  CreateScanningParametersParam.

<!-- desc
first-scan-150.tiff: the scan, RGB 8-bit, gamma 1.8, whole flatbed
first-scan-preview.png: the same at 50%
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `first-scan-150.tiff` | 6.4 MB | 1275 x 1755, RGB 8-bit, 150 dpi | the scan, RGB 8-bit, gamma 1.8, whole flatbed |
| `first-scan-preview.png` | 334.1 KB | 638 x 878, RGB 8-bit PNG | the same at 50% |
<!-- /files -->

Only of historical interest: it proved the legacy ESC/I scan sequence
(`ESC` setup, FS W, FS G, data blocks) on this scanner.
