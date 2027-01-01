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

## Toning

**Toning** (in **Tone**, on black and white scans) colors the positive as a print is
in a toner's bath. The tones do not move; black and paper white stay neutral.

| | |
|---|---|
| **selenium** | a cold, slightly purple brown, in the shadows |
| **sepia** | a warm brown, stronger in the light tones |
| **gold** | a cool blue, in the light tones |
| **selenium and gold** | one bath after the other: the shadows of selenium, the light tones of gold (`selenium-gold`) |

Once one is chosen, two tints appear under it, the shadows' then the highlights': the
hue, its color shown before it, and the strength. Moving them makes the toning yours:
a cold shadow under a warm light, for a split tone.

The files are then in color. A DNG is not toned.

```sh
plenka convert 2026-015/ --toning sepia
plenka convert 2026-015/ --toning 250:10,70:30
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
