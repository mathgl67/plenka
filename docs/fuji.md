# Fujifilm cameras by USB

An X-T3 (04cb:02dd, firmware 5.11), on 2026-12-29; `plenka-drivers/src/ptp/fuji.rs` drives it.

PTP on the Still Image interface, as [Nikon's](nikon.md), but other operations:

- **Connection mode:** a menu of the camera. As a card reader it says it takes no picture and
  refuses its settings; in "USB tether shooting" it has two stores of its own memory,
  not the card.
- **Priority:** `0xD207`, 1 the camera, 2 the computer. The release is refused (busy) with 1.
- **Quality:** `0xD018`, 1 is the raw file alone. `0xD20C` = 4: nothing on the card.
- **Release:** `0xD208` = `0x0200` then the standard's `0x100E` focuses (`0xD209` goes from 1 to
  2, in 0.4 s; to 4 at once with the focus by hand); `0x0304` then `0x100E` releases, refused
  (`0x2002`) if not half pressed first. The picture is then in the list of the
  objects (`0x1007`), 1.8 s later: a RAF of 56 MB, not compressed, read in 1.3 s.
- **Memory:** the picture read stays there, across sessions too (`0xD20E`, the places left).
  While one is there, the priority cannot be given back to the camera nor the live view
  started: it is busy. The
  standard's deletion (`0x100B`) frees it. The user allowed it (2026-12-29) for the pictures
  that plenka took and saved, in the camera's own memory (a store of kind 3, fixed RAM) only.
- **Settings:** mode `0x500E` (1 is M), aperture `0x5007`, time `0x500D` (microseconds), ISO
  `0x500F`, with their choices in M. 0.05 s each, but only with the priority to the computer and
  once more when it says it is busy.
- **Apertures:** the choices of `0x5007` are f/1.2 to f/22 with any lens; `0xD38D` has the lens' own, a
  text (`200,220,...,1600` for a 18 mm f/2). The times over 60 s are codes, `64000030` to `64000120`:
  left out. The mode 6 is P. No light meter was found.
- **Exposure preview:** `0xD359` = 1, as it was: the live view follows the speed (mean of the JPEG 1,
  3, 11, 33 at 1/60, 1/15, 1/4 and 1 s).
- **Live view:** `0x101C` starts it, `0x1018` with that transaction's number ends it; the object
  `0x80000001` is a JPEG of 640 x 480, black above and under the picture. The camera keeps
  the first one, and gives it again and again until it is deleted (`0x100B`): then 60 a
  second, the settings and the focus changed meanwhile. The user allowed that deletion too. It
  follows the exposure set. `0xD01B` = 2, 3 magnify it, 2.5 and 6.1 times, in manual
  focus only. This setting and the focus' mode are refused as long as it is on, and it needs
  the priority.
- **Silences:** its answer to a deletion or a setting was lost now and then, 20 s waited for
  nothing, while its status (the class' request `0x67`) said it was ready: 2 in 308 views. With
  the read posted before the command is sent, none in 1650. Its events' endpoint tells nothing.
- **Focus:** `0x500A` = 1 is manual, whatever the camera's switch says. `0xD171` is then the
  lens' place, written in 0.05 s and come back to exactly. Its description
  gives its limits (-13 to 1364 for the lens tried) only some time after; before, all
  is 0, and the 0 read is not the lens' place.
- **Sharpness by the focus:** magnified (3), at f/2.2 on an object near: 0.03 at 0, 0.10 at 1040,
  0.33 at 1280, 0.56 at 1360, rising to the end of the travel.
- **Autofocus:** `0xD208` = `0x0200` and `0x100E`; in the live view it fails and the picture
  freezes; after it, the camera stays busy, then stopped answering any writing until turned
  off. Not to be used: the focus can be searched by the lens' place.

- **A whole session** (the driver, 2026-12-29): the focus found in 20 s, a test of the exposure
  in 2 s, three of them to a good one, all the settings put back.

## What libgphoto2 says

Read in its source (LGPL-2.1-or-later, `camlibs/ptp2`):

- **Live view:** its picture is described (`0x1008`), read, then deleted, each time; it is
  stopped before a release.
- **`0xD208`:** `0x0200` half press, `0x0004` lets it go, `0x0300` releases, `0x0304` releases
  and lets go, `0x0500` and `0x000C` begin and end a bulb exposure.
- **`0xD209`:** 1 focusing, 2 focused, 3 not; let go (`0x0004`) after a failure.
- **Long exposures:** from 10 s, twice the time is waited for: the camera takes a dark picture
  too (`0xD322`, its setting).
