# Work with black and white

![Three black and white frames](images/black-and-white.webp)
*Two frames of 6x7 and one of 6x6, converted by plenka.*

## Scan

Set **Film** to B&W negative, or give `--film bw`. **Infrared cleaning**
does not apply: the silver of the picture blocks infrared, and plenka
refuses it before touching the scanner.

```sh
plenka scan-frames --film bw -o 2026-015/
```

## Convert

The settings are those of color, without the color ones. What usually
matters:

- **Contrast**, or a [curve](tone.md#the-curve): the automatic rendering is
  rather soft, to keep every tone;
- **Clarity**, for texture;
- **Grain**, to [soften it](sharpness.md#grain);
- **Film gamma** (**Film** group), if the film was pushed or pulled: a higher
  value for a contrasty development, so that the positive is softer.

To choose exposure and contrast by eye, open a frame and press
<kbd>G</kbd>: [the variants](tone.md#by-eye-the-ring) show it among eight
variants. Used to the darkroom? <kbd>T</kbd>, [Print](darkroom.md), goes by stops, grades
and test strips.

```sh
plenka convert 2026-015/ --contrast 0.3 --clarity 0.1
```

## Dust

Without infrared, dust shows more. Clean the film well, then try [Dust
specks](dust.md#black-and-white-specks), and look at the result at 100%.

## Films without silver

Silver B&W film blocks infrared, so Digital ICE cannot see dust on it:
`--ice` is refused for B&W before the scanner is touched. Use **Dust
specks** (`--dust`) instead. Chromogenic B&W films (Ilford XP2 and the
like) have no silver: scan them as color negatives with infrared cleaning,
and turn **Saturation** down to -1 for a gray positive.
