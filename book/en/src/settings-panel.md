# The settings panel

The panel on the right, on the [sheet](light-table.md) and on a [frame
large](frame-view.md): the histogram, then the settings, by group.

## The roll's settings and a frame's own

The selection says whose the settings are, and the panel writes it under its
title:

- no frame selected, **The whole roll**: what every frame does;
- a frame selected on the sheet, or [large](frame-view.md), **Frame N alone**: what it
  does differently;
- [several frames selected](light-table.md#several-frames-at-once), those frames.

To go back to the whole roll, on the [sheet](light-table.md): **Whole roll** at the top of
the panel, <kbd>Escape</kbd>, or a click beside the frames.

The panel is amber while they are not the whole roll's. A line under the
histogram tells, for the roll, the picture's size and the frames with settings of
their own; for a frame, its dust, its sharpness and how much it
leaned: hover them for more. The foot of the panel says what the active
setting does, or the one the pointer rests on; **In the guide** opens its page
here.

![A frame's own settings](images/frame-settings.webp)
*Frame 2 with its own exposure: the settings with a dot are the frame's, the others follow the roll.*

On a frame, each control shows the roll's value. Changing it gives the frame its
own: it turns amber, with a dot before its name, and a small mark under a slider
shows where the roll's value is.

Before a setting's name:

- **a dot**: it is changed, on the roll as on a frame. A click on it (an arrow
  under the pointer) sets it back to its default, or, on a frame, to the
  roll's. So does a double-click on the name or on the slider;
- an **A**: its value is automatic, measured on the roll. A click keeps it as it
  is, set by hand.

To keep on a frame the value it has from the roll, whatever the roll's becomes:
right-click the name, **Keep this value for the frame**. **Reset frame**
(<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd>) puts all of a frame's back.

A small line on a slider's rail shows where the default is. With
<kbd>Shift</kbd> held, a drag moves the value five times slower. The rails of the
exposure and of the angle cover the range used most; type the number, or
drag it, for more.

Each group is a section: click its title to fold it, which plenka
remembers; the round arrow on the title, there while something in it is changed, puts
the whole group back. **More…** shows a group's seldom used settings, with a dot
when one of them is changed. **Changed only** leaves the settings changed, those of
every group.

## The histogram

At the top of the panel, the histogram of the selected frame's preview
(the roll's, all its frames', when none is selected): red, green and blue,
the luminance outlined; gray for B&W. Its bottom corners light up when
the shadows (left) or the highlights (right) are clipped: hover them for
the share of pixels. <kbd>F8</kbd> hides or shows it.

## The settings

Every option of [`plenka convert`](converting.md) that changes the
positives has a control, by group. Controls show only for the film they
apply to (color, B&W, scans with an infrared pass).

| Group | Settings |
|---|---|
| **Essentials** | Exposure (auto or stops), Contrast, Black point and White point (negatives: auto, or set; see [the pipette](tone.md#black-and-white-points-the-pipette)), Saturation, Balance (R, G, B in stops) |
| **Tone** | Curve (see [the curve](tone.md#the-curve)), Local tone, Highlights and Shadows (see [highlights and shadows](tone.md#a-pale-sky-a-dark-corner-highlights-and-shadows)), Clarity, Vignette and Vignette size (see [the vignette](tone.md#darker-corners-the-vignette)), Shoulder, Keep hue (color), Toning (black and white: see [toning](black-and-white.md#toning)), Even out |
| **Color** | Shadows and Highlights (a balance of their own), Vibrance, Slide colors (slides), Faded colors |
| **Film** | Film, Frame size, Film gamma, Film base |
| **Geometry** | Rotate, Angle, Mirror, Crop, Ratio, Straighten |
| **Sharpness** | Deblur, Sharpen, Grain, Color noise |
| **Cleaning** | Dust specks (B&W, and color without infrared), Infrared mm, Infrared threshold |

Under **More…**: Black clip % and White clip % (**Tone**), Neutral mids
(**Color**), Adapt frames, Each frame alone and Black level (**Film**), Sharpen µm and
Sharpen threshold (**Sharpness**), the dust details and the dusty-frame thresholds
(**Cleaning**).

What each one does is told with its option in
[Converting](converting.md#options); hovering a setting's name tells it too.

Changing the crop, the straightening, the infrared cleaning or the black
level measures the frames again, once the mouse button is released.

## Copying settings

<kbd>Ctrl</kbd>+<kbd>C</kbd> copies the selected frame's own settings,
<kbd>Ctrl</kbd>+<kbd>V</kbd> pastes them on the frames selected (a picture
drawn by hand is not copied). To give several frames the settings of one,
select it, then the others with it, copy and paste. The copy is the frame's `plenka.toml` text, so it
can also be pasted into a text editor, or from one.

## Quick changes from the keyboard

<kbd>1</kbd> to <kbd>5</kbd> make exposure, contrast, the black point, the
white point or saturation the active setting (or click any setting's name);
<kbd>Alt</kbd>+<kbd>Left</kbd> and <kbd>Alt</kbd>+<kbd>Right</kbd> go to the
previous or next one. <kbd>Alt</kbd>+<kbd>Up</kbd> and
<kbd>Alt</kbd>+<kbd>Down</kbd> then move it a step, for the roll or the frame
as the panel shows (in the frame view, <kbd>Up</kbd> and <kbd>Down</kbd>
alone), and <kbd>Backspace</kbd> puts it back. The mouse wheel over a
setting does the same with <kbd>Ctrl</kbd> held. See [Keyboard and mouse](keyboard.md).
