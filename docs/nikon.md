# Nikon cameras by USB

`plenka-drivers/src/ptp`, tried on a D750 (04b0:0437, firmware V1.15) on 2026-12-29:

```sh
plenka dev camera                     # what it says; nothing is changed
plenka dev camera --shoot 2 -o folder # two pictures taken from the computer
plenka dev camera --wait 60 -o folder # those taken with its button for a minute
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
