# Fujifilm cameras by USB

An X-T3 (04cb:02dd, firmware 5.11), on 2026-12-29. Nothing of plenka's drives it yet:
`plenka-drivers/src/ptp/fuji.rs` holds the trials.

PTP on the Still Image interface, as [Nikon's](nikon.md), but other operations:

- **Connection mode:** a menu of the camera. As a card reader it says it takes no picture and
  refuses its settings; in "USB tether shooting" it has two stores of its own memory,
  not the card.
- **Priority:** `0xD207`, 1 the camera, 2 the computer. The release is refused (busy) with 1.
- **Quality:** `0xD018`, 1 is the raw file alone. `0xD20C` = 4: nothing on the card.
- **Release:** `0xD208` = `0x0200` then the standard's `0x100E` focuses (`0xD209` goes from 1 to
  2, in 0.4 s); `0x0304` then `0x100E` releases. The picture is then in the list of the
  objects (`0x1007`), 1.8 s later: a RAF of 56 MB, not compressed, read in 1.3 s.
- **Memory:** the picture read stays there, across sessions too (`0xD20E`, the places left: 32 at
  first). While one is there, the priority cannot be given back to the camera: it is busy.
  Whether it takes the standard's deletion (`0x100B`) to free it was not tried.
- **Others seen:** aperture `0x5007`, time `0x500D`, ISO `0x500F`; the live view's zoom `0xD01B`,
  its following the exposure `0xD359`.
