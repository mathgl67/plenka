# Remove dust and scratches

First, clean the film: a blower and an antistatic brush before each batch,
the holder too (Epson's collect dust). What is not on the film needs no
repair.

## Color film and slides: infrared

Tick **Infrared cleaning** before you scan, or give `--ice`:

```sh
plenka scan-frames --film color --ice -o 2026-014/
```

Each frame gets a second pass, in infrared, kept beside its scan
(`01-ir.tiff`). There is nothing else to do: the conversion finds it and
repairs the defects. It cannot be added later without scanning again.

If something is left, or if detail is taken for dust:

| | Interface (**Advanced**) | Option |
|---|---|---|
| a wider defect | raise **Infrared mm** | `--ice-width` |
| fainter defects | lower **Infrared threshold** | `--ice-threshold` |
| detail repaired by mistake | raise **Infrared threshold** | |
| no repair at all | | `--no-ice` |

### See what is repaired

**Dust** (<kbd>D</kbd>), in the frame view, covers in magenta all that the
infrared cleaning repairs, the thin margin around each defect included. Move
**Infrared threshold**, and the marks follow once the frame is measured again: a
hair without a mark asks for a lower threshold, branches or letters in magenta
for a higher one.

Some defects stay: see [what infrared cleaning sees](infrared.md), and
[retouch them by hand](retouch.md).

## Color without infrared: small specks

Some scanners have no infrared (the Perfection 1650), and an old scan may
have no infrared pass. Tick **Dust specks** (**Cleaning** group), or give
`--dust`:

```sh
plenka convert 2026-014/ --dust
```

It is off by default, and does much less than infrared. It removes white
specks (dark ones on a slide) of 0.15 mm at most, on even areas such as a
sky or a wall. On our test rolls, it found about one visible speck in four,
and about 95% of what it removed was real dust. It leaves hairs, scratches
and dust lying on detail: [retouch them by hand](retouch.md). Look at the
result at 100%.

Where the frame has an infrared pass, that pass does the work and `--dust`
is ignored.

## Black and white: specks

Silver blocks infrared, so black and white film is cleaned on the picture
itself: tick **Dust specks** (**Cleaning** group), or give `--dust`.

```sh
plenka convert 2026-015/ --dust
```

It looks for small light specks that stand out of an even surrounding.

> [!WARNING]
> Look at the result at 100%. In fine bright detail, such as leaves in the
> sun against a dark wood, some highlights may be taken for dust. Leave it
> off for that frame, or raise the strength threshold (`--dust-strength`).

Larger marks are left alone: [retouch them by
hand](retouch.md).

Chromogenic films (Ilford XP2) have no silver: see [Work with black and
white](black-and-white.md#films-without-silver).

## Frames to scan again

With `--ice`, each frame's infrared pass is measured right after it is
scanned, and a frame with too many defects (`--dust-warn`) is flagged at
once. At the end, `scan-frames` lists the dusty frames with the
`plenka scan` command that scans each one again: clean the strip (blower,
antistatic brush) and run it. B&W frames are measured by `--dust` during
the conversion.

The measure is a guide, not a count: it moves by a few tenths of a percent
between two scans of the same frame, and is a little higher at low
resolution.

On the light table, such a frame is marked **dusty**.
