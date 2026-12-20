# Performance

Where the time goes, measured with `PLENKA_PERF=dir plenka convert …` and
`plenka dev perf dir` (the stages are `plenka_roll::perf`'s; the interface
keeps the same records, see its Performance window). Times are medians per
frame, on the development machine (20 cores, 31 GiB) unless said.

## Baseline, 2026-12-20 (commit 5ca417e)

### 135 color, 6 frames with infrared (`2026-12-15-portra-160-135`, 3343 x 2250, 7.5 Mpx)

`convert` with `--grain 0.5 --color-noise 0.5 --sharpen 0.5 --clarity 0.3
--deblur 6 --saturation 0.2 --curve strong-contrast --format dng --extra
jpeg:1200`: 16.9 s wall, 1.7 GB peak. With the defaults (TIFF): 8.0 s.

| Pass | Stage | ms | ms/Mpx |
|---|---|---:|---:|
| measure | read (TIFF, Deflate) | 35 | |
| measure | ice-detect | 271 | 29 |
| measure | ice-repair | 44 | 4.7 |
| measure | deskew | 31 | 3.3 |
| measure | straighten | 46 | 5.0 |
| measure | borders | 35 | 3.7 |
| measure | sides (orientation) | 52 | 6.9 |
| measure | whole frame | 578 | |
| roll | analysis (6 frames) | 572 | |
| export | deskew, borders again | 71 | |
| export | deblur | 1106 | 147 |
| export | grain (with color noise) | 358 | 48 |
| export | color (contrast…encode) | 85 | 11 |
| export | write-jpeg (with its Lanczos reduction) | 274 | 37 |
| export | whole frame | 2263 | 302 |

### 4x5 B&W, one sheet (`2026-12-14-bw_4x5-01`, 11233 x 8835, 99 Mpx)

`convert` with the defaults: 21.3 s wall, 2.1 GB peak (run under a 3.8 GB
memory cap).

| Stage | ms | ms/Mpx |
|---|---:|---:|
| read | 174 | |
| deskew | 9526 | 96 |
| borders | 9656 | 97 |
| scene, local tone, color | 686 | 7 |
| sharpen | 420 | 4.2 |
| write-tiff | 548 | 5.5 |
| whole frame | 21326 | 215 |

## What this shows

- The deskew and the borders both search the scan's edges
  (`deskew::sides`): on a straight frame they find the same thing, twice.
  On grainy 4x5 that is 19 of the 21 s.
- The interface measures each frame (deskew, borders), then measures them
  again when the frame view opens (`load_proxy`) and again twice when it
  exports (`convert_roll`'s analysis pass, then its render pass): a 4x5
  sheet costs about 20 s each time.
- Of the rendering, `--deblur` (Richardson-Lucy) and `--grain` are the
  slow stages; the reduced copies' Lanczos resize is next.
