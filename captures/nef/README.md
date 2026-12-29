# Film photographed with a Nikon D750

B&W negatives, NEF 14 bits, f/8, ISO 100, a 55 mm lens by the EXIF, October
and November 2022: the user's first trials of camera scanning, before a stand
was built. No bare-light picture, no color film.

| Folder | What | Keep for |
|---|---|---|
| `2022-XXX-001`, `-002`, `-003` | 37 frames 6x6 in a holder, 1/6 to 1/3 s | the holder cut off, about 1720 dpi |
| `2022-XXX-004` | 3 sheets 4x5; `HighRES`: one sheet in 6 pictures, and the DNG Lightroom merged from them | dense film; stitching, if it is built |
| `2022-XXX-005` | 15 frames 135, whole width, 0.5 to 3 s; text reads backwards (`--mirror`) | saturated film, exposures that differ, 135 resolution |

What was learned (2026-12-29, branch `raw-apn`):

- `plenka import` of 0.6.0's main took the NEF's 160 x 120 thumbnail.
- `rawler` 0.8 reads the 61 files; the DNG kept gives the same scan again.
- 6x6: `plenka import 2022-XXX-003 -o roll/ --film bw --frame-size 6x6`.
- 135: 3888 dpi by the pictures' edges (4244 by the sensor's size). The clear
  film is 1.03 of the sensor's range a second, within 2%, by the real times
  (1/3 stops), not by those shown; the green is full from 1 s on, the red at 2 s.

Photographs of people: never in the guide.
