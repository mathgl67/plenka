# USB captures of Epson Scan and VueScan

Recorded with usbmon on the Linux host (pcapng, open with Wireshark or
tshark), as `book/en/src/new-scanner.md` explains. Findings are in `docs/epsonscan.md` (V850) and `docs/v600.md`
(V600); the captures still to make are listed in `docs/v600-captures.md`.

**Do not share or commit these files.** The VueScan one holds the V600's
firmware, which belongs to Epson. usbmon records the whole bus: on 2026-12-31
the packets of the computer's other USB devices were taken out of every
capture, the scanner's kept byte for byte with their date.

Times "at N s", here and in `docs/`, count from the first packet of the
original recording, often another device's: `usbseq.py` now gives a little
less. Take off 0.6 s for `epsonscan`, 1.0 s for `epsonscan2`, 0.3 s for
`epson-v600-epson-scan`, 8.4 s for `v600-epson-scan-a1-cold-start`, 2.9 s for
`v600-vuescan-c5-ice`, under 1 s for the others of `v600/`, nothing for
`epson-v600-vuescan`.

## V850 (04b8:0151)

- **`epsonscan.pcapng`:** Epson Scan 1 on Windows in a KVM guest,
  2026-12-14 19:21, 135 s. Scanner at device 22.
- **`epsonscan2.pcapng`:** Epson Scan 2, same setup, 2026-12-14 19:26,
  223 s. Scanner at device 22.

## V600 (04b8:013a, GT-X820, firmware 1.10)

- **`epson-v600-epson-scan.pcapng`:** Epson Scan, 2026-12-15 17:34,
  459 s. Scanner at device 2, already running: no firmware upload.
- **`epson-v600-vuescan.pcapng`:** VueScan, 2026-12-15 17:45, 1061 s.
  Scanner at device 8, firmware uploaded at 16.9 s.

What was scanned, as the programs asked for it (`1E 57`; offsets and sizes
in pixels at the resolution given):

| Capture | At | Resolution | Offset | Size | What |
|---|---|---|---|---|---|
| Epson Scan | 63 s | 300x320 | 0, 0 | 810 x 3052 | film preview, RGB 8 bits |
| Epson Scan | 118 s | 3200x1600 | 5056, 725 | 2730 x 2207 | film frame, RGB 16 bits |
| Epson Scan | 195 s | 3200x1600 | 5056, 3093 | 2730 x 2213 | the same |
| Epson Scan | 286 s | 3200x1600 | 5056, 5471 | 2730 x 2213 | the same |
| Epson Scan | 350 s | 3200x1600 | 5056, 7850 | 2730 x 2223 | the same |
| VueScan | 343 s | 400x400 | 0, 0 | 3304 x 4677 | whole glass, reflective, RGB 8 bits |
| VueScan | 372 s | 400x400 | 0, 0 | 1080 x 3816 | film preview, RGB 16 bits |
| VueScan | 418, 476 s | 3200x3200 | 4932, 1416 | 2984 x 4528 | film frame, RGB 16 bits, then infrared |
| VueScan | 583, 644 s | 3200x3200 | 4936, 6120 | 2992 x 4560 | the same |
| VueScan | 737, 799 s | 3200x3200 | 4944, 10892 | 2976 x 4552 | the same |
| VueScan | 893, 955 s | 3200x3200 | 4900, 15644 | 3032 x 4568 | the same |

The film, the holder and the programs' settings were not noted.

**Cut transfers:** usbmon kept at most 245,760 bytes of each transfer. Epson
Scan's images are complete; VueScan's lose about 2 to 6 %, and the white
and dark calibration reads at 3200 dpi lose their end in both.

## FS4000US (04a9:3042), in `fs4000/`

VueScan on Windows in a virtual machine, 2026-12-31, the scanner's packets
only: device 16, then 23 for the slides. Findings in `docs/fs4000.md`.
`usbseq.py` does not read these commands.

- **`a1-cold-start`:** the scanner just switched on.
- **`a2-first-num-with-preview-2000dpi`:** a preview, then a scan with infrared.
- **`a3-second-num-without-preview-2000dpi`:** the scan again, without preview.
- **`ax-preview-frame2-500dpi`** to **`frame6`:** the preview of each picture
  of a strip of six.
- **`ax-scan-frame6-2000dpi`:** the sixth picture, scanned with infrared.
- **`ax-preview-slides-4-1-4-500dpi`:** the slide holder, empty: pictures 4, 1,
  then 4 again. The holder slips on the last move (sense 9, 80 1d) and VueScan
  goes on: the two pictures 4 differ.

## Reading them

`../usbseq.py` lists the commands of a V600 capture, or sums up its scans:

```sh
python3 -I captures/usbseq.py captures/dumps/epson-v600-epson-scan.pcapng
python3 -I captures/usbseq.py --scans captures/dumps/epson-v600-vuescan.pcapng
```

## Files

<!-- desc
epsonscan.pcapng: Epson Scan 1, V850: a preview and a scan
epsonscan2.pcapng: Epson Scan 2, V850: a preview and a scan
epson-v600-epson-scan.pcapng: Epson Scan, V600: a preview and four film frames
epson-v600-vuescan.pcapng: VueScan, V600: firmware upload, two previews, four film frames with infrared
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `epson-v600-epson-scan.pcapng` | 168.6 MB |  | Epson Scan, V600: a preview and four film frames |
| `epson-v600-vuescan.pcapng` | 780.2 MB |  | VueScan, V600: firmware upload, two previews, four film frames with infrared |
| `epsonscan.pcapng` | 22.1 MB |  | Epson Scan 1, V850: a preview and a scan |
| `epsonscan2.pcapng` | 25.3 MB |  | Epson Scan 2, V850: a preview and a scan |
<!-- /files -->
