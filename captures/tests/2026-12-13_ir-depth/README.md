# Infrared pass in 8 or 16 bits

2026-12-13 01:56–01:57. escil 6575495/c4ee71c (`--ir-depth`).
- **Epson Scan 2** reads the infrared pass in 8 bits.
- **VueScan** reads it in 16 bits.

## Film and area

A 20 x 15 mm patch of frame 1 of the Kodak Ektar 100 strip
([film/2026-12-12_ektar-100-645](../../film/2026-12-12_ektar-100-645/)):
area `18,46,20,15` mm, 2400 dpi, RGB 16-bit linear, film type negative,
with Digital ICE.

## Scans

```sh
for d in 8 16; do
  escil scan --source tpu -r 2400 --depth 16 --linear --film color-negative --area 18,46,20,15 --ice --ir-depth $d -o ir$d.tiff
done
# today: escil scan --source holder -r 2400 --depth 16 --film color --area 18,46,20,15 --ice --ir-depth $d -o ir$d.tiff
for d in 8 16; do
  ESCIL_ICE_MASK=mask$d.tiff escil convert ir$d.tiff --black 0.0008,0.0016,0.0023 --rotate 180 -o pos$d.tiff
done
```

## Results

| Infrared depth | Infrared noise | Defect pixels found |
|---|---|---|
| 8 bits | 0.0062 | 16,160 |
| 16 bits | 0.0060 | 15,848 |

- **The masks match:** they find the same specks and hairs; the
  differences are edge pixels, as between any two scans.
- **8 bits is enough:** the infrared noise is far above the 8-bit step
  (0.004).
- **Default:** escil keeps 8 bits; `--ir-depth 16` is available.

## Files

<!-- desc
ir8.tiff: RGB pass
ir8-ir.tiff: infrared pass, 8-bit
ir16.tiff: RGB pass
ir16-ir.tiff: infrared pass, 16-bit
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `ir16-ir.tiff` | 3.9 MB | 1889 x 1417, gray 16-bit, 2400 dpi | infrared pass, 16-bit |
| `ir16.tiff` | 11.2 MB | 1889 x 1417, RGB 16-bit, 2400 dpi | RGB pass |
| `ir8-ir.tiff` | 928.8 KB | 1889 x 1417, gray 8-bit, 2400 dpi | infrared pass, 8-bit |
| `ir8.tiff` | 11.2 MB | 1889 x 1417, RGB 16-bit, 2400 dpi | RGB pass |
<!-- /files -->
