# Troubleshooting

## The scanner

### The scanner does not answer

A scan ended abruptly (<kbd>Ctrl</kbd>+<kbd>C</kbd> twice, a crash), or another
program (VueScan, Epson Scan), can leave the scanner in the middle of a transfer.
plenka cancels the pending transfer when it opens the scanner, and resets
the USB port if that is not enough.

- If another program still holds the scanner, quit it first: only one
  program at a time can use it, plenka included: one scan at a time.
- If nothing helps, switch the scanner off and on.
- **Perfection V600**: a scan ended abruptly leaves its carriages away from
  their place. plenka then asks to switch the scanner off and on.

To stop a scan from the command line, press <kbd>Ctrl</kbd>+<kbd>C</kbd> once and
wait: plenka stops as soon as the scanner can, and sends its carriages back. That
may take a while when the scanner is calibrating. A second
<kbd>Ctrl</kbd>+<kbd>C</kbd> quits at once.

### macOS: "could not open interface for exclusive access"

The error ends with `(error 0xe00002c5)`: another program on the Mac has
the scanner open, and macOS lets only one program use it. It is not a
matter of permissions.

1. Quit the programs that may hold it:
   - **Epson Event Manager**, which Epson Scan 2's installer adds. It runs
     in the background, for the scanner's buttons, and starts with the
     session: quit it, and remove it from System Settings → General →
     Login Items.
   - **Epson Scan 2**, **VueScan**, another **plenka** (the command line
     and the interface at the same time).
   - **Image Capture**, **Preview** and **Photos**, which open the scanner
     through Epson's driver. In Image Capture, select the scanner and set
     what connecting it opens to **No application**.
2. Unplug the scanner and plug it in again, then try once more.

To see which of them are running, in the Terminal:

```sh
ps aux | grep -i -E 'epson|vuescan|plenka|image ?capture' | grep -v grep
```

### The scanner is not listed

- **Linux**: the udev rule is missing, or the scanner was not plugged in
  again after installing it. See [Installing](install.md#linux).
- **Windows**: the scanner is still on Epson's driver. `plenka list` shows
  the driver; install WinUSB with Zadig, see
  [Installing](install.md#windows). If it is on WinUSB already and does not
  open, another program is probably using it.
- Check the cable and that the scanner is on: `plenka list` shows every
  scanner connected that plenka knows, and any other Epson device.
- `unknown` after the identifier: plenka does not know this model yet.
  See [Getting your scanner supported](new-scanner.md).

### Infrared cleaning is refused

- **B&W film**: the silver of the picture blocks infrared. Use **Dust
  specks** (`--dust`), or see [Films without
  silver](black-and-white.md#films-without-silver) for Ilford XP2 and the
  like.
- **Film on the glass**: the scanner's infrared works in the holders' area
  only.
- **Scanner without infrared** (see [the list](scanners.md)): the box is
  grayed in the interface, and `--ice` is refused. Use [**Dust
  specks**](dust.md#color-without-infrared-small-specks).

## The frames

### Frames are missed or cut wrong

- Give the film's format (**Format**, `--frame-size`): touching frames are
  split and blank ones kept.
- In the interface, move, resize or draw the frames on the preview before
  scanning.
- After the scan, the **Negative** view shows how the crop fell; the
  [crop tool](crop.md#crop-to-a-ratio) (<kbd>C</kbd>) sets the picture by hand.

### The frames are in the wrong order

The film was loaded the other way round, or emulsion side up: the last frame
comes first. [**Renumber…**](light-table.md#renumbering-the-frames) gives them
the numbers of the negative; **Mirror** puts right the pictures that read
backwards.

### Many frames are marked dusty

Clean the strips (blower, antistatic brush), clean the holder (Epson's
holders collect dust), and scan the dusty frames again: `scan-frames`
prints the command for each one.

### A frame is marked "maybe soft"

It holds less fine detail than the roll's other frames. A sky or a plain
wall does too: look at it at 100%. If it really is soft, the film may have
been curved in the holder: flatten it, and scan the frame again.

## The positives

### Too dark, or too light

The whole roll: move **Exposure**. One frame among others: give it its own
([Set the exposure](tone.md)). A dark scene stays dark on purpose: see [Why
a frame stays dark](conversion.md#why-a-frame-stays-dark).

If every frame is wrong, check that **Film** is right in the settings: a
slide converted as a negative comes out inverted.

### A color cast

Use the [variants](color.md#a-cast-the-ring), or pick something that should be
white. If the roll mixes different films, tick **Each frame alone**
(**Film** group, **More…**): they do not share one base.

### White spots that infrared cleaning leaves

The emulsion is chipped there: see [what infrared cleaning
sees](infrared.md#what-is-not).

### The colors are pale in another program

The file may be in Adobe RGB or ProPhoto, and the program ignore its
profile. Export in sRGB for the web and for simple viewers.

### The DNG looks too dark

Its exposure is stored beside the picture, and some tools ignore it: see
[DNG](output-formats.md#dng).
