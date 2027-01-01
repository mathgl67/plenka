# Plustek OpticFilm 135, 135i, 8200i and 8300i

Code: `plenka-drivers/src/plustek/`, ported from
[OptiScan 135](https://github.com/sasha-nordiclab/optiscan135) (MIT; the
notice is in `mod.rs`). USB `07b3:1422`, `07b3:1436`, `07b3:1825`,
`07b3:181f`. Version followed: 0.4.0 (commit 6a6b322, compared on
2027-01-01). From cf6b9f1, the one before, nothing changed in the
calibration, start, loading, eject and scan sequences sent here.

**No scanner was available**: the code was checked against OptiScan's USB
recordings (`replay.rs`) and a simulator (`simulator.rs`), never on a real
machine.

## The machines

The computer drives a chip of the GL126 family: registers, motor tables,
lamp, calibration.

| | Holder | Passes (dpi) | Infrared |
|---|---|---|---|
| 135 | drawn in, scanned whole | 300, 3600 | none |
| 135i | drawn in, scanned whole | 600, 1200, 3600, 7200 | in the 3600 dpi pass |
| 8200i | pushed by hand, the carriage moves inside | 600, 1200, 2400, 3600, 7200 | a second pass at 600, 1200 or 3600 |
| 8300i | as the 8200i | 1200, 3600 | a second pass |

The moves of the 135 must never be sent to the 8200i and 8300i. For these only
the recorded windows are used: an area asked for is intersected with them.

What ran on scanners, by OptiScan or the makers' programs, not by plenka:

- **135i at 7200 dpi:** Plustek's program on two owners' scanners, as the first
  scan after the start, and OptiScan's on a third, whole. Both rows of the
  sensor are read, 10512 pixels a line, the even ones 4 lines ahead; 541 to
  566 s, 4.6 GB. After plenka's preview it is a later scan, sent by the rule of
  the later scans at the other resolutions: that one is on no recording. No holder is known to be loaded after it without a new start: the
  eject closes the scanner (`eject_i`), and the next `prepare` starts it.
- **8200i, longer exposures:** 1.7, 2, 3.7 and 6.8. Exposure 2 at 1200 dpi is
  replayed.
- **8300i:** the registers and motor tables at every start of its motor are
  compared with an owner's (`testdata/of8300i.txt`), at 1200 and 3600 dpi, with
  infrared or not. It takes other USB request numbers (`usb::request`), another
  clock and other motor curves (`machine.rs`), and its whole start-up block
  before each scan. Its infrared pass goes through the chip's shading, where
  their program flattens the lines itself. No way home is known for a carriage
  left away: the scanner has to be switched off for 30 s.

## Choices

- **Levels:** calibrated so that open light is 0xC000 (three quarters of
  full scale) and black 0, linear, where Plustek's program clips.
- **The pass is kept** (135, 135i): frames with an area are cut from the
  last whole pass at the same resolution; a request without area scans
  again. About 1.1 GB at 3600 dpi, more with infrared, 4.6 GB at 7200: the
  free memory is checked first, on Linux (`plenka-roll`'s `plustek::fits`).
- **The holder:** `Plustek::prepare` asks the person (`Ask`), shown through
  `Event::Ask`. No standby command is sent: the holder stays in until
  `plenka eject`.
- **Frames:** the holder has one window per picture, with opaque bars that
  hide the film base; `frames::windows` finds them (`Scanner::windows`)
  instead of `frames::detect`.
- **Infrared** is laid on the color (`register.rs`), from 1200 dpi. 135i: across
  only, by the two edges of the holder's window, which the lens puts -0.6 to
  +1.6 pixels aside. 8200i and 8300i, a second pass: by the dust, whole lines and
  pixels, the same for the whole frame. Where nothing sure is found it stays.
- **Exposure** (`exposure.rs`): the 8200i's color pass above 600 dpi lasts up to
  6.8 times longer (4.6 at 7200), as far as the thinnest place of the frame
  stays below 0.9 of the converter's range; it is then brought back to the scale
  of exposure 1. Told by the preview of the same session, else by a quick 600 dpi
  pass. Less than 1.3 is not worth it. The infrared and the 8300i stay at 1.

## Tests

`testdata/*.txt` are command lists made from OptiScan's recordings by
`testdata/from_usbtrace.py`; `cargo test -p plenka-drivers plustek` replays
them and runs whole sessions on the simulator. The `mock` feature makes the
simulator public, for `plenka-roll`'s tests.

## To check on a scanner

The holder's asking and ejecting, the measured levels, the place of the
frames, the infrared's registration, which was only tried on made-up images
(the recordings have none), the two rows of a 135i at 7200 dpi, and the levels
of a long exposure.
