# Other Epson models

Which Epson film scanners plenka could drive, from SANE's
`sane-backends` (`backend/epson2*`, `doc/descriptions/epson2.desc`,
`epson2_usb.c`) checked against the Epson Scan 2 model files
(`Resources/Models/*/WW/*.json`: `ESProductID`, `ESCommandType`).

**Licence:** SANE's `epson2` backend is GPL-2.0 only, and plenka is
LGPL-2.1-or-later: no code is ported from it, only facts (USB IDs,
names, which protocol a model speaks). Its infrared exchange (`ESC #`,
32 bytes XORed with the scanning parameters) is the one already ported
from Epson Scan 2.

## Added (untested)

The ESC/I `FS` driver takes its geometry, resolutions and film areas
from `FS I`, so these are entries of `MODELS` only:

| Model | PID | Source | Notes |
|---|---|---|---|
| Perfection 4990 Photo (GT-X800) | 012a | SANE ("good") | TPU area 2 read from `FS I` as for the GT-X900/X980; Digital ICE |
| Perfection 4870 Photo (GT-X700) | 0128 | SANE ("complete") | Digital ICE; SANE adds 4800–12800 dpi to the list the scanner reports |
| GT-X970 (Japan) | 0135 | SANE ("good") | Digital ICE |
| Expression 1680 / 1680 Pro (ES-2200) | 010e | SANE ("complete") | images read with `FS G`, as for the Expression 1600; `FS I`/`FS W` not known; no ICE |
| Perfection 1650 / 1650 Photo (GT-8200) | 0110 | SANE ("complete"), its logs | film area 48 x 231 mm; false cancel bit (below); no ICE |
| Perfection 1640SU (GT-8700) | 010a | SANE ("complete") | `FS I`/`FS W` not known; no ICE |
| Perfection 1660 Photo (GT-8300UF) | 011e | SANE ("complete") | the same |
| Perfection 2400 Photo (GT-9300UF) | 011b | SANE ("complete") | the same |
| Perfection 2450 Photo (GT-9700F) | 0112 | SANE ("complete") | the same |
| Perfection 3200 Photo (GT-9800F) | 011c | SANE ("complete") | the same |
| Expression 1600 (ES-2000) | 0107 | SANE ("complete") | the same; false cancel bit |
| Expression 10000XL | 0129 | ES003F, SANE ("good") | A3; optional transparency unit, no ICE |
| Expression 11000XL | 014b | ES00DF, SANE ("good") | as the 10000XL |
| Expression 12000XL | 015b | ES012C, SANE ("complete") | as the 10000XL |

`ScanRequest::to_parameters` refuses a source `FS I` gives no area for
(no transparency unit attached, no second film area). A scanner that
answers `FS F` with a lone NAK, before and after `CAN`, lacks the FS
commands: `esci::resync` returns `Refused` and the opening says so with
the `ESC I` level, without a USB reset. A refused master gamma table
(`ESC z` `M`) is skipped, the R, G and B tables loaded: SANE loads only
those three.

The Perfection 1650's answers are in the logs of Debian bug 597922: level
B8, `FS I` (80 bytes: basic 1600 dpi, 25 to 12800 dpi, flatbed 13600 x
18720, film 3040 x 14560, 16 bits), `FS F`, `FS W`, `FS G`. Scan it at
1600 dpi, its basic resolution: more is mostly interpolation. Its `FS G` and block status is
`0x12`: the cancel bit (`0x10`) set with nothing cancelled, which stopped
SANE too (Launchpad bug 1219583). `Model::false_cancel` has
`Esci::ignore_cancel` ignore it. Not seen in those logs: `ESC z`, `FS S`,
`ESC f`. SANE sends `ESC @` to the 1640 and 1650 when the source changes
(glass, film): plenka does not, to be added if a scanner needs it.

Owners follow the guide's `testing.md` and send the interface's report
(`plenka_roll::support`). At the command line, in order: `PLENKA_TRACE=1 plenka info`, a preview
(`plenka scan-frames --dry-run`), then a frame. SANE masks a wrong
cancel bit in the block status of the 1650, the Expression 1600 (and a
few others); if a scan of another of these models ends at once with
"Cancelled.", that is the same bug: `false_cancel` in its entry.

## Not added

- **Hostbase models** (Epson Scan 2 `ESCommandType` 3, SANE: "supported
  by the epkowa backend plus non-free interpreter"): Perfection V500
  (0130), V550 (013b), 4490 (0119), 4180 (0118), V30–V370, GT-F/GT-S
  series. The computer drives their motor and calibration as for the
  V600 (`docs/v600.md`); each would need its own USB captures
  (`docs/v600-captures.md`) and a scanner to try on. SANE has nothing on
  them.
- **Older ESC/I models** (below level B7):
  without the FS commands; plenka would need the older `ESC` setting
  commands. One of the models added above may turn out to be such.
- **SnapScan models** (Perfection 2480/2580, 3490/3590, 0121/0122):
  another protocol with a firmware upload (SANE's `snapscan` backend);
  SANE does not scan film on the 2580 and 3590.
