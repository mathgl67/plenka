# Test your camera

plenka drives some cameras by USB: live view, focus, exposure, release. Two
were tried, a Nikon D750 and a Fujifilm X-T3. Its author does not own the others:
your camera, plugged in for ten minutes, tells whether plenka can drive it, or
what is missing. You take no picture of anything private, and you need no film.

Any make is welcome. Nikon and Fujifilm have a driver already; so have Canon's EOS,
Sony's Alpha, Olympus' OM-D (OM System) and Panasonic's GH5 and G9, which **no one has tried
yet**: they need you most.

> [!NOTE]
> This page uses the command line. Linux is the simplest: on Windows and macOS, the
> system often keeps the camera for itself, and this has not been tried.

## 1. Get ready

1. Install the [nightly version](https://github.com/mathgl67/plenka/releases/tag/nightly).
   On Linux, install [its udev rule](install.md#give-plenka-the-scanner) too: an
   older one does not know all cameras.
2. Look in the camera's menus for its USB setting:
   - **Fujifilm**: **USB tether shooting auto**;
   - **Sony**: **PC Remote**, or **MTP** if it has no such choice;
   - **Olympus**, **OM System**: on the camera's screen, when the cable is plugged in, the connection
     that lets the computer control it; put a memory card in;
   - **another make**: **PTP**, or **MTP/PTP**; never **Mass storage**, nor **Card reader**.
3. Turn the camera on, plug its cable in, and quit any program that opens it. If the
   desktop shows it as a disk, eject it there.

## 2. What the camera says of itself

Nothing is changed in the camera, and no picture is taken:

```sh
plenka dev camera --record camera-1.txt
```

**You should see** its name, then a list. A camera without a driver ends with "plenka
does not drive this camera by USB" (so does an Olympus in another USB mode, or a GH5 whose firmware is
older than 2.3), or a Sony that is not in PC Remote with "it takes no order from the
computer": that is expected, and the file is what we need.
If no camera is found, try its other USB settings.

## 3. If plenka has a driver for it

Put the lens on manual focus if it has a switch (on a Canon, leave it on AF: the focus cannot be
moved otherwise), the dial on **M**, and point it at
anything well lit. Then, one after the other:

```sh
plenka dev camera --probe --record camera-2.txt
plenka dev camera --seen view.jpg --focus 300 --record camera-3.txt
plenka dev camera --shutter 1/60 --shoot 1 -o pictures --record camera-4.txt
```

They change the shutter speed and look at the live view, move the lens a little, then
take one picture into the folder `pictures`. plenka puts the settings back at the end, and never
erases anything on the card (an Olympus' pictures stay there). Check that the picture opens, and that the camera's
settings are as before.

If a command stops with an error, go on with the next one: its file says why.

## 4. Send the files

Open an issue at <https://github.com/mathgl67/plenka/issues/new/choose> with the
template "A camera tested", and attach the files `camera-….txt`.

They are text files: read them before sending them. They hold what goes through the cable, but
**not** the pictures, the serial number, nor the texts kept in the camera, as your name
or your copyright: only their length is there. The names of the pictures taken and their
date are.
