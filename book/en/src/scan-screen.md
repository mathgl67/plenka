# The Scan screen

**Scan** scans the film in the holder, as
[`plenka scan-frames`](scanning.md) does, into the roll open, which shows
the frames on the sheet as they come in.

![The Scan screen after a preview](images/scan.webp)
*The holder's preview with the frames found, and the scan's settings.*

The panel follows the work in five steps, the one to do now marked: the roll,
the film, the preview, the frames to check, the scan.

At the top, **Scanner** or **Camera**: with a camera, the panel is
[another one](#with-a-camera).

With several scanners connected, **Scanner** at the top chooses one, kept for the
next times; two of the same model are shown with their USB port. **Refresh** looks for
them again. The frames are always scanned on the preview's scanner: after choosing
another, make the preview again. If the one chosen is not connected, the preview uses
the first found, and the panel says so.

## 1. Roll

Until a roll is open, the other steps wait. In the middle of the window:

- **New roll…** asks for a name and the folder to put it in, kept for the next
  one. The roll's own folder is created by the first preview.
- **Open a folder of scans…** opens one already there.
- **Recent** lists the rolls opened before, with their frames, film and date.

A folder dropped on the window opens too, and pictures dropped there are
[imported](importing.md); the roll's menu, at the top left, opens one as well. Once a roll is open, this step shows the scans' names and the frame this
batch starts at.

## 2. Film

| | |
|---|---|
| **Film** | color negative, B&W negative or slide |
| **Film on** | **Holder**, or **Glass** for 8x10 and other sheets laid on the glass (focused on the glass, no infrared cleaning) |
| **Format** | the film's frame format (`135`, `half`, `645`, `6x7`, `4x5`…) or `auto`: see [frame sizes](scan-rolls.md#frames-that-touch-blank-frames) |

Only what the scanner can do is offered: without a glass for film (V600,
OpticFilm, FS4000US), **Film on** is not shown, nor **Multisampling** below,
and **Resolution** lists the scanner's own (OpticFilm, FS4000US).

## 3. Preview

| | |
|---|---|
| **Preview at** | the preview's resolution: finer to place frames by hand, slower |
| **Detection** | the margin kept around each frame, and the shortest frame |

**Preview** scans the holder and draws the frames found, numbered. Meanwhile it
says what the scanner is doing, and for how long.

If you then choose another film, place or format, the preview is dimmed and
marked **Out of date**: make it again.

**Without a preview** (FS4000US only) goes without: the holder's pictures are always at
the same places, to tick in the next step, as well as the
[panoramic ones](scanners.md#the-canon-canoscan-fs4000us), over two of them.

**Turn the preview** (<kbd>R</kbd>, <kbd>Shift</kbd>+<kbd>R</kbd>) shows it turned by
quarters, to see the pictures upright. It is on the screen only: the frames are
scanned, numbered and saved as before. The next previews are shown turned
the same way.

## 4. Frames

Check the frames found. One with a **?** by its number is to be looked at first;
the panel says why: smaller than the others (cut at the edge?), no picture seen
there, or cut from a longer run.

**Editing the frames** unfolds how to change them:

- Drag a frame to move it, its edges to resize it.
- Drag on the holder to draw a frame detection missed.
- <kbd>Delete</kbd> removes the selected frame; the arrows move it 0.1 mm
  (1 mm with <kbd>Shift</kbd>).
- Scroll (or <kbd>+</kbd> <kbd>-</kbd>) to zoom; drag with <kbd>Space</kbd>
  held, or with the right or middle button, to move the view.

## 5. Scan

| | |
|---|---|
| **Resolution** | of the frame scans; 2400 dpi by default. Choose one in the list, or **Custom…** to type any other |
| **Multisampling** | each line read several times and averaged: less noise in dense areas, as many times slower |
| **Infrared cleaning** | Digital ICE (color film and slides in the holder; off for the others) |

Under them, what they make: the frames' size in pixels and on the disk, and, once
frames were scanned like that on this scanner, about how long the batch takes.

**Scan N frames** scans them into the roll's folder, numbered on after the scans
already there: a second load of strips is simply the next batch. The
holder's black level and the format go into `plenka.toml`.

The roll opens on the sheet with the first frame, and each next
frame appears as soon as it is scanned, its preview converted while the
scan goes on. **Scan**, in the left column, shows the progress at any step, and its
panel has **Stop scan**. Stopped,
the frames scanned stay, and **Scan** goes on with the rest.

Until they are scanned, the batch's other frames count in the roll's analysis as
the holder's preview shows them: the first frame is at once near what it will be with
the whole load, the right way up more often too. The next strips can still move the roll; a frame you have set
[stays as you set it](scan-rolls.md#a-frame-set-while-the-roll-grows).

While the scanner works, the computer does not go to sleep by itself (the
screen may go dark, and closing a laptop's lid still puts it to sleep). A batch
that would not fit on the disk is refused before it starts.

The next batch needs only the keyboard: <kbd>Ctrl</kbd>+<kbd>P</kbd> shows
this screen from the roll, pressed again it previews the holder;
<kbd>Ctrl</kbd>+<kbd>Enter</kbd> scans the frames found.

A batch under way goes on into its roll if another one is opened
meanwhile; the next batch goes to the roll open.

The screen remembers its settings and the window's size for next time.

## With a camera

**Camera** is for film photographed with a digital camera: each picture joins the roll as
you take it, inverted and shown on the sheet, so that a frame out of focus or badly placed
is seen while the film is still there. How to expose, and which side of the film to
photograph: see
[Film photographed with a digital camera](importing.md#film-photographed-with-a-digital-camera).

### By USB: a camera driven by plenka

Turn the camera on and plug its USB cable in. Choose the film and its
**format**, then **Connect the camera**. No memory card is needed: the pictures go through the
camera's memory, and a card in it is neither written nor erased. An Olympus is the exception, see below.

A **Fujifilm** needs two more things: in its menu, the connection mode **USB tether shooting
auto**, and its automatic power off disabled. It keeps in its own memory each picture sent:
plenka deletes there those it took itself, once they are written on the computer and read
again, never another one, never on the card.

A **Sony** has to be on **PC Remote** in its menu (USB connection). plenka drives the **Alpha** that have it,
and a **Canon**, the **EOS** but for the EOS M: neither has been tried yet, see the end of this part.
On Canon's oldest (40D, 450D, 1000D), put the lens' switch on MF. On the other Canons, leave it
on AF, or plenka cannot move the focus: it does not focus at the release.

An **Olympus** or **OM System** (the OM-D E-M1 and E-M5 Mark II, the OM-1) **needs a memory card**:
its pictures, those that test the exposure too, go there and stay there, plenka only copies them. When the cable is plugged in, choose on its
screen the connection that lets the computer control it. Of the **Panasonic**, plenka drives the
**GH5** (with its firmware 2.3 or later) and the **G9**; set their files to **RAW** and their focus to
**MF** in the camera. Set the mode dial of both makes to **M**: plenka cannot change it. Neither
has been tried yet.

plenka puts the camera on **M** and turns its automatic ISO off for the session, and says so; if
it cannot, it warns you. On a Fujifilm, put the lens' aperture ring on **A**, so that plenka
sets the aperture.

What is done once for the roll is in two parts, which fold once they are right; a click on
their title opens them again.

1. **Focus** moves the lens to both sides of the sharpest place, on the grain in the middle of
   the picture, and leaves it there: **Sharp** is then said, about 20 seconds later. Do not
   touch the stand meanwhile. The first time, a Nikon or a Canon starts by focusing itself.
   When nothing is sharp nearby, they focus again; with a Fujifilm, plenka goes through the lens'
   whole travel, some 10 seconds more; with a Sony, an Olympus or a Panasonic, bring the focus near by hand.
   **By hand** has arrows that move the lens, nearer or further, and the **sharpness** bar,
   highest where it is sharpest; a click on it begins again.

   **Check the parallelism**, once it is sharp, is for setting the stand up: a film that is not
   parallel to the sensor has a blurred side, whatever the focus. Put a frame with detail up to
   its edges, then wait some 40 seconds. plenka looks where the lens has to be for each side to
   be sharpest, and says which is further from the camera, by how many times what is allowed.
   Move the film or the camera, and check again, until both ways are **parallel**. Close the
   aperture to the one you will use: it allows more. The lens has to have a focus motor.
   **Stop** gives the search or the check up.
2. **Exposure**: choose the aperture and the ISO, put a part of the film with its clear edge
   under the lens, then **Set the exposure**. plenka searches the shutter speed by a few
   pictures, 5 at most, which do not join the roll. If no speed suits, it says whether to
   change the aperture, the ISO or the light. Then keep the same settings for the whole roll:
   plenka does not change them by itself.

To set the exposure by hand:

- **Aperture**, **Shutter**, **ISO** have the values of the lens and the camera. **+** always
  gives more light and **-** less, by a third of a stop or a stop (**Step**).
- **Test without changing anything** takes a picture, measures its raw values and drops it.
  plenka says by how much the film is not well exposed, and proposes a shutter speed. The
  film's clearest parts, on the right of the graph, are to end in the lit band; the graph
  moves with the settings. If they were lost, test again after the change.

Over the live view, **3x**, **6x** and **1:1** magnify its middle, a click on it too, and **As a
positive** inverts the film, to frame it. The live view does not tell whether the film is
well exposed: only a picture does.

Then, for each frame, **Take frame …** (<kbd>Ctrl</kbd>+<kbd>Enter</kbd>), or the camera's own
button: the frame joins the roll while the live view goes on. It is taken without focusing
again. The last one is shown above the button, with its exposure, measured each time.

**Disconnect** gives the camera its own settings back.

If the camera is said to be in use, another program has it: `gphoto2`, or the desktop's file
manager; eject it there.

> [!NOTE]
> Tried on a Nikon D750 and a Fujifilm X-T3 only, on Linux, and not with a film yet. Other
> Fujifilm cameras with tether shooting (X-T2, X-T4, X-T5, X-H1, X-H2, X-Pro2, X-Pro3, GFX)
> are driven by the same commands, but have not been tried. **Canon EOS**, **Sony Alpha**, **Olympus**
> and **Panasonic** are experimental: no one has tried them with plenka. With any of them, or another make, see [Test your camera](new-camera.md).

### By its folder: any camera

plenka does not drive the camera: its program (the maker's, or `gphoto2`) saves the pictures
in a folder, which plenka watches.

> [!NOTE]
> Tried with a Nikon D750 and `gphoto2`, without a film yet. If you use it with another
> camera, [tell us](https://github.com/mathgl67/plenka/issues) how it went, with the
> camera and the program.

1. **Roll**: as above.
2. **Film**: the film and its **format**, from which the resolution is worked out.
3. **Pictures**: the folder the camera's program saves in, not the roll's own. The pictures
   there already are left alone, unless you tick **Also the … pictures there already**.
   **Keep them in the roll, as DNG** keeps the raw files beside the scans.
4. **Watch the folder**. The sheet opens with the first picture. **Scan**, in the left
   column, shows how many came, and its panel has **Stop watching**.

With `gphoto2`, in the folder watched:

```sh
gphoto2 --set-config recordingmedia=1 --capture-tethered --filename '%Y%m%d-%H%M%S-%f.%C'
```

`recordingmedia=1` is for a Nikon without a memory card, which otherwise does not release:
the pictures go through its own memory. The names given keep each picture apart.

A frame whose film saturates the camera is told at once: expose less and take it again.
A JPEG saved beside a raw file is left out. Opening another roll ends the watching.

> [!TIP]
> Epson's holders collect dust. With infrared cleaning, a frame with too
> many defects is marked **dusty**: blow the strip, then scan that frame
> again.
