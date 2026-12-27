# Set the sharpness and the grain

Judge both at 100% (<kbd>Z</kbd> in the frame view): reduced to the
screen's size, a frame hides them.

## Sharpness

- **Sharpen** is on by default, at 0.5: it makes edges crisper, and spares
  the finest grain. Its radius is measured on the film, so that a setting
  looks the same at any resolution.
- **Deblur** goes further: it undoes the scanner's own blur, on the scan,
  before the conversion. Try 5 to 10 µm. It is slower, and leaves no halo.

A frame marked **maybe soft** on the light table holds less detail than the
others of the roll. Sharpening does not bring back what the lens missed;
but if the film was curved in the holder, scan the frame again.

## Grain

- **Grain** softens it, and keeps the picture's edges. It is measured on
  each frame, in the shadows, the midtones and the highlights: 0.5 softens,
  1 starts to look smooth.
- **Color noise** removes only the colored speckle of color film. It is on
  by default.

```sh
plenka convert 2026-014/ --deblur 7 --sharpen 0.4 --grain 0.3
```

The other settings are in [Sharpness and
grain](converting.md#sharpness-and-grain).
