# Canon EOS by USB

Never tried on a camera yet: `plenka-drivers/src/ptp/canon_eos.rs` and its simulator are made from
what libgphoto2 says (LGPL-2.1-or-later, `camlibs/ptp2`, and the recordings in its `cameras/`).
What is marked (?) is to be checked first on a recording (`plenka dev camera --record`).

PTP on the Still Image interface, as [Nikon's](nikon.md), but the settings are not the standard's:

- **Remote mode:** `0x9114` = 1, then the events, `0x9115` = 1. At the end remote mode 0 then 1 (its
  screen comes back), events 0. Some no longer answer once their session is closed (5D Mark IV, 80D,
  5DS, R, RP, 2000D): it is left open there, and taken up the next time.
- **Events:** `0x9116` gives records, each with its length (itself included), its kind, then what it
  holds; the first answer has all the settings. `0xC189`: a setting's value. `0xC18A`: those it
  can have (form 3: a count, then the values); an empty list, the mode decides. `0xC186`, `0xC1A9`,
  `0xC1B8`: a picture to take to the computer. Nothing comes by the interrupt endpoint.
- **Writing a setting:** `0x9110`, no parameter; the length, the setting, the value.
- **Exposure:** mode `0xD105` (0 P, 1 Tv, 2 Av, 3 M; refused (?) where the dial alone decides), aperture
  `0xD101`, time `0xD102`, ISO `0xD103` (0 or 1 automatic): codes, eight for a stop.
- **Files:** `0xD120`, for each file of a picture 16, its type (6 raw, 1 JPEG), its size, its
  compression (4 a raw without loss, 3 with).
- **Pictures to the computer:** `0xD11C` = 4, then the room there, `0x911A`; released before
  `0xD11B` (the shots left) is more than 0, the picture is lost. Read by parts of 1 MB (`0x101B`):
  more at once stops some of them. `0x9117` says that the picture is here: plenka sends it only
  once the file is written and read again. Nothing is written, read nor erased on the card.
- **Release:** `0x9128` (1 half, 2 fully; the second parameter 1: without focusing), `0x9129` lets go. Those
  of 2007 and 2008 (40D, 450D, 1000D) have only `0x910F`, which focuses first: plenka wants their
  lens on MF.
- **Live view:** `0xD1B1` = 1, then the bit 2 of `0xD1B0`; `0x9153` gives records of the same form, the JPEG
  in 1, 9 or 11. `0xA102`: not ready, for a second or more while the mirror goes up. `0x9158`
  magnifies it 5 or 10 times.
- **Exposure preview:** `0xD1B7` = 1 is taken for it (?); it is read, never written.
- **Focus:** `0x9155` moves the lens by 1, 2 or 3, `0x8000` more away from the camera (?), with the lens
  on AF. How many small moves make a large one depends on the lens: 1, 10 and 100 are
  plenka's guess (?). The end of the travel is not told.
- **EOS M and PowerShot:** other modes for each model: told from the others, and refused.
