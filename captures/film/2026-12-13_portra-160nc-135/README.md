# Kodak Portra 160NC, 135: three strips of six frames

## Film

- **Stock:** Kodak Portra 160NC, color negative (named by the user).
- **Format:** 135 (35 mm), 24 x 36 mm frames, portrait along the
  strips.
- **Subjects:** an Atlantic seaside town under an overcast sky: rocks,
  sea, beaches, streets, a portrait and a group photo with a banner.
  Much gray sky and sea, so 48% of the pixels are near gray.
- **Holder:** the V850's 35 mm strip holder, in area 1
  (`--source holder`).
  - Three strips of six frames, at x = 1.8, 62.0 and 121.9 mm.
  - The film was loaded **emulsion side down**: no `--mirror` (the
    banner text on frame 15 reads correctly).
- **Film base:** R 0.42, G 0.50, B 0.41 transmission, the same on the
  three strips.
- **Black level:** the 35 mm holder reads R 0.0002, G 0.0002, B 0.0003,
  measured by `scan-frames` on its opaque parts. The 120 holder reads
  0.0006–0.0008.

| Strip | Area (mm) |
|---|---|
| 1 | `1.8,16.5,25.4,227.3` |
| 2 | `62.0,16.3,25.4,227.1` |
| 3 | `121.9,16.0,25.4,227.1` |

The holder window is 25.4 mm wide, so the frame edges along the strip are
cropped by the holder; the frames include about 1 mm of margin lengthwise.

| Frame | Area (mm) |
|---|---|
| 1 | `1.8,16.5,25.4,38.1` |
| 2 | `1.8,54.1,25.4,38.4` |
| 3 | `1.8,91.9,25.4,38.6` |
| 4 | `1.8,130.0,25.4,38.4` |
| 5 | `1.8,167.9,25.4,38.6` |
| 6 | `1.8,206.0,25.4,37.8` |
| 7 | `62.0,16.3,25.4,38.6` |
| 8 | `62.0,54.1,25.4,38.6` |
| 9 | `62.0,91.9,25.4,38.4` |
| 10 | `62.0,130.0,25.4,38.4` |
| 11 | `62.0,168.1,25.4,38.4` |
| 12 | `62.0,206.0,25.4,37.3` |
| 13 | `121.9,16.0,25.4,38.1` |
| 14 | `121.9,53.3,25.4,38.6` |
| 15 | `121.9,91.2,25.4,38.6` |
| 16 | `121.9,129.3,25.4,38.6` |
| 17 | `121.9,167.1,25.4,38.6` |
| 18 | `121.9,205.2,25.4,37.8` |

## Scan

2026-12-13 12:04–12:57, escil d644bdd (scanning code of 5944908).

```sh
escil scan-frames --film color --dry-run -o portra160      # detection check: 18 frames
escil scan-frames --film color --ice -r 3200 -o portra160
```

- **Preview:** 100 dpi, RGB 16-bit, linear, film type negative.
- **Frames:** 3200 dpi, RGB 16-bit, linear, film type negative,
  3200 x 4700–4864 px.
- **Infrared:** an 8-bit infrared pass for each frame (`-ir.tiff`).
- **Time:** 171–180 s per frame with infrared, 53 min for the 18.

## Converting again

```sh
escil convert portra160-??.tiff --black 0.0002,0.0002,0.0003 \
  --rotate 270,270,180,270,270,270,180,180,180,270,270,270,270,270,270,270,270,180 -o out/
```

**Orientation:**
- Most frames are landscapes shot with the camera horizontal; they have
  the sky on the right of the scan and need 270°.
- Frames 3, 7, 8, 9 and 18 are portraits; they are upside down in the
  scan and need 180°.

The current escil prints for the roll:

```text
R: film base 0.421 (D 0.375), density above base: black 0.055, white 1.096 (range 1.04, 7.3 stops at gamma 0.47)
G: film base 0.496 (D 0.305), density above base: black 0.035, white 1.511 (range 1.48, 8.2 stops at gamma 0.60)
B: film base 0.405 (D 0.393), density above base: black 0.044, white 1.874 (range 1.83, 7.9 stops at gamma 0.77)
contrast for neutral midtones: R 0.47, G 0.60, B 0.77 (48% of pixels near gray)
exposure +1.26 stops (auto), shoulder at 0.6
```

**Infrared cleaning:** it repairs 0.7–2.4% of the pixels per frame.
- That is about 3x the 120 strips: these strips carry more dust.
- Frames 7 and 13, the first frames of strips 2 and 3, are the
  dustiest (2.4% and 2.2%).
- Checked on frame 7: hairs and specks are removed, image detail is left
  alone. The mask also takes the holder window's edges, which are
  outside the picture anyway.

## Files

<!-- desc
portra160-preview.tiff: preview of area 1, 100 dpi RGB 16-bit linear, film type negative
portra160-preview-frames.tiff: preview with the detected strips (gray) and frames (white)
portra160-??-ir.tiff: infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan**
portra160-??.tiff: frame scan, 3200 dpi linear RGB: **the sample to keep**
derived/portra160-??-positive.jpg: positive, JPEG quality 92, sRGB, from the command above (escil d644bdd)
derived/contact-escil-d644bdd.png: contact sheet of the 18 positives
-->
<!-- files -->
| File | Size | Image | Content |
|---|---|---|---|
| `portra160-01-ir.tiff` | 14.6 MB | 3200 x 4800, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-01.tiff` | 87.9 MB | 3200 x 4800, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-02-ir.tiff` | 14.7 MB | 3200 x 4832, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-02.tiff` | 88.5 MB | 3200 x 4832, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-03-ir.tiff` | 14.8 MB | 3200 x 4864, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-03.tiff` | 89.1 MB | 3200 x 4864, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-04-ir.tiff` | 14.7 MB | 3200 x 4832, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-04.tiff` | 88.5 MB | 3200 x 4832, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-05-ir.tiff` | 14.8 MB | 3200 x 4864, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-05.tiff` | 89.1 MB | 3200 x 4864, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-06-ir.tiff` | 14.6 MB | 3200 x 4768, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-06.tiff` | 87.3 MB | 3200 x 4768, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-07-ir.tiff` | 14.8 MB | 3200 x 4864, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-07.tiff` | 89.1 MB | 3200 x 4864, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-08-ir.tiff` | 14.8 MB | 3200 x 4864, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-08.tiff` | 89.1 MB | 3200 x 4864, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-09-ir.tiff` | 14.7 MB | 3200 x 4832, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-09.tiff` | 88.5 MB | 3200 x 4832, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-10-ir.tiff` | 14.7 MB | 3200 x 4832, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-10.tiff` | 88.5 MB | 3200 x 4832, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-11-ir.tiff` | 14.7 MB | 3200 x 4832, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-11.tiff` | 88.5 MB | 3200 x 4832, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-12-ir.tiff` | 14.4 MB | 3200 x 4703, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-12.tiff` | 86.1 MB | 3200 x 4703, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-13-ir.tiff` | 14.6 MB | 3200 x 4800, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-13.tiff` | 87.9 MB | 3200 x 4800, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-14-ir.tiff` | 14.8 MB | 3200 x 4864, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-14.tiff` | 89.1 MB | 3200 x 4864, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-15-ir.tiff` | 14.8 MB | 3200 x 4864, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-15.tiff` | 89.1 MB | 3200 x 4864, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-16-ir.tiff` | 14.8 MB | 3200 x 4864, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-16.tiff` | 89.1 MB | 3200 x 4864, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-17-ir.tiff` | 14.8 MB | 3200 x 4864, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-17.tiff` | 89.1 MB | 3200 x 4864, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-18-ir.tiff` | 14.6 MB | 3200 x 4768, gray 8-bit, 3200 dpi | infrared pass of the frame (Digital ICE), 8-bit: **keep with the scan** |
| `portra160-18.tiff` | 87.3 MB | 3200 x 4768, RGB 16-bit, 3200 dpi | frame scan, 3200 dpi linear RGB: **the sample to keep** |
| `portra160-preview-frames.tiff` | 558.5 KB | 590 x 969, gray 8-bit, 100 dpi | preview with the detected strips (gray) and frames (white) |
| `portra160-preview.tiff` | 3.3 MB | 590 x 969, RGB 16-bit, 100 dpi | preview of area 1, 100 dpi RGB 16-bit linear, film type negative |
| `derived/contact-escil-d644bdd.png` | 2.9 MB | 2484 x 1242, RGB 8-bit PNG | contact sheet of the 18 positives |
| `derived/portra160-01-positive.jpg` | 3.6 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-02-positive.jpg` | 3.5 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-03-positive.jpg` | 3.3 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-04-positive.jpg` | 3.6 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-05-positive.jpg` | 3.7 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-06-positive.jpg` | 3.5 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-07-positive.jpg` | 3.3 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-08-positive.jpg` | 3.1 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-09-positive.jpg` | 2.4 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-10-positive.jpg` | 2.7 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-11-positive.jpg` | 2.9 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-12-positive.jpg` | 2.7 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-13-positive.jpg` | 2.9 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-14-positive.jpg` | 2.9 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-15-positive.jpg` | 2.8 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-16-positive.jpg` | 3.0 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-17-positive.jpg` | 3.1 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
| `derived/portra160-18-positive.jpg` | 2.9 MB |  | positive, JPEG quality 92, sRGB, from the command above (escil d644bdd) |
<!-- /files -->

## What was learned

- **First 35 mm roll:**
  - The frame detection finds the three strips and the 18 frames with
    no setting changed.
  - The gaps between frames are clear on this film.
- **No mirror:** the film was loaded emulsion side down. The text reads
  correctly, unlike the Portra 400 strip loaded emulsion side up.
- **Rotation:** a 35 mm roll mixes landscape and portrait frames, so
  `--rotate` needs a list; a quick conversion without rotation shows
  which frame needs what.
