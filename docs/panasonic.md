# Panasonic Lumix by USB

Never tried on a camera yet: `plenka-drivers/src/ptp/panasonic.rs` and its simulator are made from what
libgphoto2 says (LGPL-2.1-or-later, `camlibs/ptp2`, and the GH5 recorded in its `cameras/`). What is
marked (?) is to be checked first on a recording (`plenka dev camera --record`).

PTP on the Still Image interface. Driven: those that tell the operations `0x9402`, `0x9403`, `0x9404`
and `0x9108`: the GH5 since its firmware 2.3, the G9 (the same USB number). The GX8 releases by the
standard's operations only, without live view nor focus: not driven. Most other Lumix give their files only.

- **Settings:** numbers of 32 bits, by groups. `0x9402` with a group gives its settings, each its
  number, its length and its value; `0x9403` writes one, in the same form; `0x9108` gives the lists: after
  the setting, an entry 1, whose body is 4 numbers, the kind (4: 16 bits, 6: 32), 2 for a list, the
  value, how many, then the choices.
- **Exposure:** ISO `0x02000020` (all ones and the like: automatic), time `0x02000030` (thousandths of a second with the
  highest bit, else what 1 is divided by, in thousandths), aperture `0x02000040` (tenths); the one
  written is the next number. The mode's numbers are not known: plenka deduces the mode from what can be set (?);
  with a lens without contacts, S cannot be told from M.
- **Pictures:** `0x940B` writes where they go in `0x08000091`: 0 the card, 1 the **memory** (asked by plenka), 2
  both; `0x940A` reads it. Told by an event on the interrupt endpoint, `0xC108`, or `0xC109` from the
  memory (?), its first parameter being the object's number; a folder's too. `0xC101` is answered by `0x9401`, as Panasonic's
  program does. Then the standard's `0x1008` and `0x1009`. plenka asks nothing to be erased: whether the
  memory frees itself, and how many it holds, is to be seen on a whole roll (?).
- **Release:** `0x9404` with `0x03000011`.
- **Files:** `0x020000A2`, its numbers not known: RAW is to be chosen on the camera.
- **Live view:** `0x9412` with `0x0D000010` on, `0x0D000011` off; `0x9706` gives 128 bytes, then a JPEG,
  of 640 x 480 (?). Larger ones exist (`0x9414`, `0x9415`): not asked.
- **Focus:** `0x9416`, `0x03010011`: 2 and 1 nearer, slowly and fast, 3 and 4 further. libgphoto2 has
  the other way round in another place (?): the search finds the focus either way,
  but the arrows and the parallelism's check would be the wrong way round. That a fast one is as 10 slow ones is
  plenka's guess (?). On manual by `0x02000070` = 3, or by the camera's switch.
