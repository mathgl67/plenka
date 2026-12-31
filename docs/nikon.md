# Nikon cameras by USB

`plenka-drivers/src/ptp`, tried on a D750 (04b0:0437, firmware V1.15) on 2026-12-29:

```sh
plenka dev camera                     # what it says; nothing is changed
plenka dev camera --shoot 2 -o folder # two pictures taken from the computer
plenka dev camera --wait 60 -o folder # those taken with its button for a minute
plenka dev camera --aperture 8 --shutter 1/2 --iso 100 --shoot 1 -o folder
plenka dev camera --focus -200 --seen view.jpg   # focus nearer; the live view before and after
plenka dev camera --autofocus
```

With `plenka import folder -o roll/ --watch`, or the Scan screen's **Camera**, each picture
joins a roll.

PTP (ISO 15740) on the Still Image interface (class 6, 1, 1), with operations of Nikon's.
What the D750 does:

- **Settings:** the standard's description lists 22; Nikon's own come from `0x90CA`
  (239 in all).
- **Destination:** `0xD10B`, 0 the card, 1 the camera's memory. Without a card it only
  releases with 1. It goes back to 0 by itself when the session ends; the driver puts it
  back all the same.
- **Release:** `0x9207` with `0xFFFFFFFF` (no focusing) and 1 (memory), then `0x90C8` until
  it is no longer busy: 0.5 to 1.2 s at 1/50 s.
- **Exposure:** aperture `0x5007`, time `0xD100` (a fraction, 16 bits each), ISO `0x500F`,
  their choices in the settings' descriptions (`0x1014`). The time is refused unless the
  mode is M: `0x90C2` with 1 gives the settings to the computer, then `0x500E` = 1 is M
  whatever the mode dial says; all is put back at the end. With the dial on M,
  none of it is needed, and the camera's dials stay usable. Seen in the picture's EXIF.
- **Automatic ISO:** `0xD054` = 1, on M too: turned off with the exposure taken over, put back at the
  end.
- **Meter:** `0xD1B1`, 6 a stop (libgphoto2 says 12): -40, -28, -16, -4, 6 at the five speeds above.
- **Live view:** `0x9201`, `0x9202`; `0x9203` gives a JPEG of 640 x 424 after a header of
  384 bytes, faster than it changes (112 a second asked). `0xD1A3` magnifies: 3, 5, 6, 7
  show 1920, 960, 640 (1:1) and 320 pixels of the width; the header says what is shown
  (big-endian, from byte 12: whole, shown, middle). Its brightness follows the
  shutter speed only with the exposure preview, `0xD1A5` = 1 (tried on 2026-12-31): the JPEG's mean
  was 5, 15, 33, 70, 123 at 1/250, 1/60, 1/15, 1/4 and 1 s, and 97 at all of them without it. It
  can be written in live view only, and the camera keeps it: put back before the end. A picture can be
  taken without leaving it (0.6 s, the raw file there 1.7 s later), and it goes on.
- **Focus:** `0x9204` (1 nearer, 2 further; steps), in live view only; `0xA00C` at the end
  of the travel. Works with the AF Micro-Nikkor 60 mm f/2.8 D, moved by the body's motor:
  300 steps hardly show, 1000 do clearly. The way back does not land quite where it began
  (play), so a search must end from the same side. `0x90C1` is the autofocus. The focus is
  not put back at the end.
- **Sharpness by the focus:** magnified 1:1, at f/4.5, one peak, 20% over the level around it (the
  noise: 2%), within some 100 steps; the play is about 200. A move takes 0.1 to 0.7 s.
  `camera/focus.rs` goes past the peak, back, and comes to it again from the same side: 15 s.
- **Pictures:** `0x90C7` gives the events since the last time; `0xC101` has the picture's
  number (`0x0F00000N` a NEF, `0x2F00000N` a JPEG). In NEF+JPEG the two come in any
  order, with the same name and time. Their storage is 0, never a card's.
- **Memory:** reading a picture frees its place, its number serves again: nothing has to be
  erased, and the driver cannot. One not read comes with the next session.
- **Speed:** about 40 MB/s, 0.7 s for a NEF of 29 MB.
- **Names:** always `DSC_0000`: the time in the name is what tells them apart, by the
  camera's clock.

Another program that has the camera (`gphoto2`, the desktop's file manager) keeps it:
plenka says so and stops.
