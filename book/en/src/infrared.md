# What infrared cleaning sees

The dyes of color film let infrared through; dust and scratches stop or
scatter it. A second pass in infrared therefore shows the defects without
the picture. Epson calls it Digital ICE.

![The scan, its infrared pass, and the frame repaired](images/infrared.webp)
*A detail of a sky, much enlarged. Left: the frame without cleaning. Middle: its infrared pass. Right: repaired, except a chip in the emulsion.*

## What is repaired

- Dust, hair and scratches: the opaque part is filled from what is around
  it, with the picture's own grain.
- Faint defects, through which the picture still shows: they are lightened
  rather than filled, so that the detail under them stays.

## What is not

- **Missing emulsion.** In the picture above, a chip of the film's layer is
  gone. Infrared goes through it as through the rest: only its edge shows.
  plenka cannot know there is something to fill. Crop it out, or [retouch it](retouch.md).
- **Defects wider than the limit** (0.4 mm by default), so that large dark
  shapes are not taken for dust: see [the settings](dust.md#color-film-and-slides-infrared).
- **Marks on silver film.** The silver of black and white film stops
  infrared as dust does: the pass would show the picture itself. Kodachrome
  slides, which keep traces of silver, may suffer from it too.
- **Film on the glass.** The scanner's infrared works in the holders' area
  only: there, [`--dust`](dust.md#color-without-infrared-small-specks) takes
  the small specks out.
