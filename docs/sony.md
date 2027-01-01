# Sony Alpha by USB

Never tried on a camera yet: `plenka-drivers/src/ptp/sony.rs` and its simulator are made from what
libgphoto2 says (LGPL-2.1-or-later, `camlibs/ptp2`, and the recordings in its `cameras/`). Sony has a
documentation of its own ("Camera Remote Command"), for companies, behind an application and a
licence: it was not read. What is marked (?) is to be checked first on a recording
(`plenka dev camera --record`).

PTP on the Still Image interface, the camera's USB connection on **PC Remote**. On MTP or as a disk it does not
have the operations below, nor has an RX100 of 2012 in any mode: told, and refused.

- **Connection:** `0x9201` with 1, then 2; `0x9202` (300, 1), again until it is not empty: its version, then
  the lists of what it has; `0x9201` with 3. Version **300** and later (2020 on, about): settings are
  written. Before: the exposure is moved by steps.
- **Settings:** `0x9209`, all at once: 8 bytes, then for each its number, its kind, whether it can be
  written, whether it can now, its default, its value, then 1 and its limits, or 2 and its
  values; the newest have a second list of values, which is the right one. Texts are among them:
  none is kept. The standard's operations say nothing of them.
- **Writing:** `0x9205`, the setting as its parameter; then up to 3 s for `0x9209` to show it. `0x9207` the
  same for buttons, and for an old one's steps (a signed byte: how many places of its list; some
  values listed are jumped over). `0xD25A` = 1 first: the settings obey the computer.
- **Exposure:** mode `0x500E` (1 M, 3 A; refused (?) where the dial alone decides), aperture `0x5007` (×100),
  time `0xD20D` (a fraction, 16 bits each; whole seconds told in tenths too), ISO `0xD21E`
  (`0xFFFFFF` automatic).
- **Files:** `0x5004`, 16 a raw alone; since 300, `0xD253`, 1. Size and compression of the raw are not written.
- **Pictures to the computer:** `0xD222` = 1 (16 the card, 17 both). An old one has no choice.
- **Release:** the buttons `0xD2C1` (half) then `0xD2C2` (fully), 2 pressed, 1 let go, in the other order.
  Nothing for some 3 s after the connection, on several. The focus is put on manual (`0x500A` = 1)
  before, else it focuses.
- **A picture is there** when `0xD215` is 0x8000 or more, at the number `0xFFFFC001`. **Read before, the
  camera crashes.** Reading it frees it in the camera: plenka keeps it in the computer's memory
  until its file is written and read again. Nothing is read nor erased on the card.
- **Live view:** always there, at `0xFFFFC002`; the first number of its header says where the
  JPEG begins. `0x2009` and `0x200F`: not ready, up to a second. `0xD231` = 1: as bright as the picture.
  `0xD254` magnifies it (the ratio's tenths, then the place, in 640 × 480 (?)).
- **Focus:** `0xD2D1` by `0x9207`, 1 to 7, negative the other way; positive is taken to be further (?). That
  1, 4 and 7 are as 1, 10 and 100 steps is plenka's guess (?). Offered since 300 only. The end of the
  travel is not told.
- Sony says that these commands may stop working on some models from 2027, a newer protocol replacing
  them.
