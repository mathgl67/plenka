# Olympus OM-D and OM System by USB

Never tried on a camera yet: `plenka-drivers/src/ptp/olympus.rs` and its simulator are made from what
libgphoto2 says (LGPL-2.1-or-later, `camlibs/ptp2`, and the recordings in its `cameras/`). What is
marked (?) is to be checked first on a recording (`plenka dev camera --record`).

PTP on the Still Image interface. Driven: those that tell the operations `0x9481` and `0x9486`, as
the E-M5 Mark II recorded; libgphoto2 has the E-M1 (I to III) and the OM-1 (I, II) too. Recorded
without them, perhaps in another USB mode (?): OM-3, OM-5 Mark II, PEN, E-M10 Mark IV. The older
E-series wrap everything in XML: not driven. Maker: `OLYMPUS`, or `OMSYSTEM` since the OM-1.

- **Control:** `0xD052` = 1, the computer drives it, up to 5 s to be so; 2 at the end, always: it has
  its buttons back.
- **Pictures:** on the **card**, where they stay: plenka erases nothing. `0xD0DC` says which (2 on all
  those recorded; the meaning of 1 and 3 is not known, and it is not written). Told by an event
  on the interrupt endpoint, `0xC002`, `0xC102` since the OM-1, or the standard's `0x4002`, its first
  parameter being the object's number; a folder's too. Then the standard's `0x1008` and `0x1009`.
  Without a card: stores without a number, or one that ends by 0 (?), which some tell under the
  computer's control with a card in; so the pictures it has room for are asked too, `0xD058` and `0xD126`
  for the second card. plenka releases all the same, and says that it has no card if nothing comes.
- **Release:** `0x9481` with 3 (pressed), then 6 (let go), then `0x9486` (what changed), not read.
- **Settings:** the standard's `0x1014` to `0x1016`. Aperture `0xD002` in tenths; time `0xD01C`, a
  fraction of 16 bits each, often both in tenths; ISO `0xD007`, `0xD1C0` (32 bits) since the OM-1, all ones:
  automatic; files `0xD00D`, `0x20` a raw alone; focus `0xD003`, 1 by hand. The mode `0xD006` is the
  dial's, read only: 1 M, 2 P, 3 A, 4 S.
- **Live view:** its size in `0xD06D` (width, then height, 16 bits each; 0 off), 1024 x 768; `0x9484`
  with 1 gives some header, then a JPEG; almost nothing until the first one.
- **Focus:** `0x9487` with 1 (nearer) or 2 (further), then 0x03, 0x0E or 0x3C: taken to be as 1, 10
  and 100 steps, plenka's guess (?). Whether the lens moves so once on manual (?).
- **Magnifier:** `0x9483` and `0x9488`, the ratio in `0xD0CF`: the parameters are not sure, not offered.
