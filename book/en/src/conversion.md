# From negative to positive

Inverting a negative's values does not give a photograph. This page explains
what plenka does instead, and which setting acts where.

![A color negative, and its positive](images/negative-positive.webp)
*The scan, linear and still orange, and the positive.*

## What the scan holds

A scan is a measure: how much light goes through the film at each point, in
16 bits, without any correction. Nothing is decided at that moment, except
the resolution and the infrared pass. This is why a roll can be converted
again at any time, and why the scans are the files to keep.

## One roll, one rendering

The whole roll is analysed together: film base, color balance and contrast,
like prints made at one enlarger setting. The exposure is the exception:
each frame goes half of the way from the roll's to its own, as a printer times each
print. Frames of one scene then look alike, and a dark frame stays rather dark.
`--frame-exposure` sets how far they go: 0, one exposure for the roll (a
panorama, a bracketed series); 1, each frame as light as the others.
`--per-frame` analyses each frame on its own instead (frames of different films,
test strips).

This is the main difference with a program that sets each picture on its
own, where two frames of one scene may come out with two skies.

## The steps

1. **Repair.** Defects seen in [infrared](infrared.md) are filled, and
   those you [retouched](retouch.md) covered. The
   frame is straightened, then cut to its picture.
2. **Film base.** The clear film between the frames gives the base, and for
   color its orange mask. Densities are counted from there.
3. **Black, white and balance.** The roll's darkest and lightest densities
   give the ends of the scale. Color film has three layers of unequal
   contrast: each channel is brought to the same scale, and the near-gray
   midtones are made neutral.
4. **Exposure.** The roll is set so that its average falls on middle gray,
   less on bright scenes so that they keep their detail; then each frame goes
   half of the way to where its own would.
5. **Local tone**, **highlights** and **shadows**, **clarity**, **contrast** and **saturation** act on the
   scene's light; then the **vignette** and the [masks](masks.md), if any.
6. **Shoulder.** The highlights roll off towards white instead of clipping,
   as on photographic paper.
7. **Curve**, then the color space of the file.
8. **Grain** and **sharpening**; then the [toning](black-and-white.md#toning) of a black and
   white positive.

Each of these has its setting, with its default, in [plenka
convert](converting.md#options). The defaults are meant to give a correct
positive, not a finished one: neutral, rather soft, with every tone kept.

## Why a frame stays dark

A night shot analysed alone would come out gray. Among the roll, it stays
nearer to what it was: a dark picture, only half as far from the others. When
that is not what you want, open the frame and move its **Exposure**, or move
**Even out** (`--frame-exposure`) for the whole roll: 0 leaves the dark frames
dark, 1 makes every frame as light. The film base and the colors stay the
roll's; for film that is not one roll, **Each frame alone** analyses each by
itself.
