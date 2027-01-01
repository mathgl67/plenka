# Keep settings, and use them again

A **preset** is settings kept under a name: a look you like, for any roll.
Used on a roll, it changes the settings it holds and leaves the others: a
preset of contrast and one of grain go together.

## Use one

1. Go where what it is for is set: the **sheet**, for the frames selected
   there, or for the whole roll when none is; **Frame** for one alone.
2. **Presets**, then its name. The settings it holds show under the pointer;
   the first line of the menu says what it will change.

It is done at once, and one <kbd>Ctrl</kbd>+<kbd>Z</kbd> takes it back.
**Before/after** (<kbd>A</kbd>) shows the frame before. A preset already in force
is marked in the menu.

A message says what was left alone:

- on the whole roll, the frames that have their own value of a setting keep it;
- on frames, what is the roll's (the film gamma, the clipping) is not used;
- nor is what the film has no use for: saturation, on black and white.

plenka comes with five, none used unless you ask:

| | |
|---|---|
| **Soft**, **Contrasty**, **Hard black and white** | the contrast and the clarity: one replaces another |
| **Vivid colors** | the muted colors mostly |
| **Soft grain** | less grain, less sharpening |

## Save one

1. Set a roll, or a frame, as you like it.
2. **Presets**, then **Save these settings…**
3. Name it, untick what is not to be kept, then **Save**.

The settings changed are listed, on a frame the roll's too. The exposure, the
black and white points and the balances are not ticked: they seldom suit
another film. The crop, the masks, the retouching, the film and the export are
never in a preset.

A name already taken replaces that preset: this is also how its values are
changed.

## Rename, copy, remove

**Presets**, then **Manage presets…**: each preset, and its settings, which
can be taken out one by one. One removed can be put back until the window is
closed. The rolls it was used on do not change: they keep the values, not the
name. They are saved in [`presets.toml`](presets-file.md).

## At the command line

```sh
plenka presets                                        # those there are
plenka convert 2026-014/ --preset "Soft"
plenka convert 2026-014/ --preset "Soft" --preset "Soft grain" --contrast 0
```

`--preset` goes over the roll's settings and under the other options given,
and leaves `plenka.toml` as it is. Of several, the last one wins.
`plenka scan-frames --convert` takes it too.
