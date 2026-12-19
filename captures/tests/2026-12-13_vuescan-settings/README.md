# What VueScan's settings do: same area, one setting at a time

2026-12-13 00:43–00:51. escil work in progress toward 8eecc53
("Experimental scan settings from a VueScan USB capture"), right after
recording VueScan's USB traffic
([vuescan/usb-capture](../../vuescan/usb-capture/)).

## Film and area

Frame 1 of the Kodak Ektar 100 strip
([film/2026-12-12_ektar-100-645](../../film/2026-12-12_ektar-100-645/)):
area `3.4,36.3,56.6,42.2` mm, 800 dpi, RGB 16-bit linear, film type
negative.

## Scans

```sh
A=3.4,36.3,56.6,42.2
escil scan --source tpu -r 800 --depth 16 --linear --film negative --area $A -o vtest-a.tiff                      # a: plain
escil scan ... --scan-mode 1 -o vtest-b.tiff                                                                     # b: FS W scanning mode 1, as VueScan
escil scan ... --table-gain 3.6 -o vtest-c.tiff                                                                  # c: linear ESC z tables x3.6, as VueScan
escil scan ... --scan-mode 1 --table-gain 3.6 -o vtest-d.tiff                                                    # d: both
escil scan ... --table-gain 1 -o vtest-e.tiff                                                                    # e: identity tables sent explicitly
escil scan ... --ice -o vtest-f.tiff                                                                             # f: ICE RGB pass (option 0x04) + infrared
# today:
escil dev scan --source holder -r 800 --depth 16 --film color --area $A [--scan-mode 1] [--table-gain 3.6] -o vtest-x.tiff
```

- **Scanner state:** VueScan had left the scanner unresponsive; it was
  power-cycled before the final series.
- **Measurement:** `snr.py` measures the signal-to-noise ratio in flat,
  dense-blue 16x16 blocks (the densest 15%, flattest third):
  `python3 -I snr.py vtest-a.tiff vtest-b.tiff ...`.

## Results

| Scan | R | G | B |
|---|---|---|---|
| a, plain | 18.8 | 12.2 | 7.1 |
| b, scanning mode 1 | same | same | same |
| c, table gain 3.6 | 19.4 | 11.9 | 9.6 (2–3% clipped) |
| e, table gain 1 | 18.9 | 11.4 | 8.2 |
| f, ICE RGB pass | 19.1 | 11.6 | 8.4 |
| VueScan raw0001, averaged down to 800 dpi | 19.3 | 12.1 | 11.0 |

- **The table gain is digital:** red and green do not move, so the gain
  is applied after the analog-to-digital conversion. It helps blue a
  little and clips thin areas.
- **No hidden exposure:** VueScan gets no more light from the V850.
  The "4x better blue" seen at first came from comparing 2400 and
  3200 dpi without scaling.
- **Details:** in [docs/vuescan.md](../../../docs/vuescan.md).

## Files

<!-- desc
vtest-a.tiff: plain scan
vtest-b.tiff: --scan-mode 1
vtest-c.tiff: --table-gain 3.6
vtest-d.tiff: --scan-mode 1 --table-gain 3.6
vtest-e.tiff: --table-gain 1
vtest-f.tiff: --ice: RGB pass of the ICE sequence (option 0x04)
vtest-f-ir.tiff: --ice: its infrared pass, 8-bit
snr.py: the signal-to-noise measurement used for the table
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `snr.py` | 2.2 KB |  | the signal-to-noise measurement used for the table |
| `vtest-a.tiff` | 11.1 MB | 1782 x 1329, RGB 16-bit, 800 dpi | plain scan |
| `vtest-b.tiff` | 11.1 MB | 1782 x 1329, RGB 16-bit, 800 dpi | --scan-mode 1 |
| `vtest-c.tiff` | 12.0 MB | 1782 x 1329, RGB 16-bit, 800 dpi | --table-gain 3.6 |
| `vtest-d.tiff` | 12.0 MB | 1782 x 1329, RGB 16-bit, 800 dpi | --scan-mode 1 --table-gain 3.6 |
| `vtest-e.tiff` | 10.9 MB | 1782 x 1329, RGB 16-bit, 800 dpi | --table-gain 1 |
| `vtest-f-ir.tiff` | 851.4 KB | 1782 x 1329, gray 8-bit, 800 dpi | --ice: its infrared pass, 8-bit |
| `vtest-f.tiff` | 10.9 MB | 1782 x 1329, RGB 16-bit, 800 dpi | --ice: RGB pass of the ICE sequence (option 0x04) |
<!-- /files -->
