# Import pictures already scanned

A lab gave you JPEGs, or you scanned the film with another program: plenka can
sort, set, sign and export these pictures too. They are brought into a roll, where
each becomes a scan. The originals are only read, never changed.

Scanning the film with plenka gives more to work with: a lab's JPEG has lost part of
its shadows and highlights, and no setting brings them back.

## In the interface

1. **Import pictures…** is on the start screen and in the roll's menu, at the top
   left. You can also drop pictures, or a folder of them, on the window.
2. **Add pictures…** or **Add a folder…**. Under each name is what will come of the
   picture, or why it cannot be imported.
3. Say what they are:
   - **Positives**: slides, or a lab's scans of negatives. They are shown as they
     are until you change a setting.
   - **Color negatives** or **Black and white negatives**: scans still to be
     inverted. plenka inverts them as its own.

   plenka proposes one by what it sees. It cannot tell a black and white negative
   from a positive.
4. Choose the **Film format**: the resolution on the film is worked out from it.
   Files seldom say it (300 dpi is a print's).
5. Choose where they go: into the roll open, after its last frame, or into a new
   one. Positives and negatives do not go in the same roll.
6. **Import**.

A picture already in the roll is not imported again.

### 16 bits without a profile

Some 16-bit TIFFs do not say how their values are to be read, and plenka asks:

- **Raw scans**: a scanning program's raw files, such as VueScan's. They look very
  dark on the screen.
- **Finished pictures**: files that look right in any viewer.

The wrong choice gives pictures much too dark or too pale: undo it by importing them
into another folder.

## What to expect

- **Colors** are brought to sRGB: the most vivid ones of an Adobe RGB or Display P3
  picture are lost, and it is said beside the picture. A negative keeps its own
  channels: only the tone curve of its profile is taken off.
- **Negatives of 8 bits** (all JPEGs) have few values to stretch: strong settings
  show steps in a sky. Prefer 16-bit TIFFs.
- **Negatives in one roll** are analysed together. Scans made otherwise, or by a
  program that corrects each picture by itself, may not agree: give them a roll of
  their own.
- **Infrared**: the fourth channel of a 16-bit color scan is taken for it, and used
  to [remove the dust](dust.md). Black and white film has none that is of use.
- **Gray and color**: a roll is all one or the other. Gray pictures imported with
  color ones are made color.
- **Not read**: camera raw files, PNG, HEIC, CMYK JPEGs, big-endian TIFFs, and a
  strip of several frames in one file (it is not cut into frames).

Keep the originals out of the roll's folder, or in a folder of their own in it.

## At the command line

```sh
plenka import lab/*.jpg -o 2026-016/ --film slide --frame-size 135
plenka import vuescan/raw*.tif -o 2026-014/ --film color --frame-size 645 --profile linear
```

The pictures become `NN.tiff`, numbered after those there, in the order of their
names (2 before 10).

- `--film slide|color|bw`: positives, color negatives, black and white ones.
- `--frame-size 135`: the film's format; or `--resolution 2400`, when you know it.
- `--profile srgb|linear`: how the values are read, whatever the files say. By
  default the color profile is followed; without one, a JPEG or 8 bits are sRGB, and
  16 bits are asked for.
- `--no-crop`: negatives already cut to the picture are neither cropped nor
  straightened.
- `--no-ir`: leaves out the infrared.
- `--again`: imports again the pictures the roll has already.
- `--dry-run`: says what would be imported, and writes nothing.

One that cannot be imported is told, the others are, and the command ends with an
error.
