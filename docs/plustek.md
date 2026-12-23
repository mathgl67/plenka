# Plustek OpticFilm 135, 135i and 8200i

Code: `plenka-drivers/src/plustek/`, ported from
[OptiScan 135](https://github.com/sasha-nordiclab/optiscan135) (MIT; the
notice is in `mod.rs`). USB `07b3:1422`, `07b3:1436`, `07b3:1825`.

**No scanner was available**: the code was checked against OptiScan's USB
recordings (`replay.rs`) and a simulator (`simulator.rs`), never on a real
machine.

## The machines

The computer drives a chip of the GL126 family: registers, motor tables,
lamp, calibration.

| | Holder | Passes (dpi) | Infrared |
|---|---|---|---|
| 135 | drawn in, scanned whole | 300, 3600 | none |
| 135i | drawn in, scanned whole | 600, 1200, 3600 | in the 3600 dpi pass |
| 8200i | pushed by hand, the carriage moves inside | 600, 1200, 2400, 3600, 7200 | a second pass at 600, 1200 or 3600 |

The moves of the 135 must never be sent to the 8200i. For the 8200i only the
recorded windows are used: an area asked for is intersected with them.

## Choices

- **Levels:** calibrated so that open light is 0xC000 (three quarters of
  full scale) and black 0, linear, where Plustek's program clips.
- **The pass is kept** (135, 135i): frames with an area are cut from the
  last whole pass at the same resolution; a request without area scans
  again. About 1.1 GB at 3600 dpi, more with infrared.
- **The holder:** `Plustek::prepare` asks the person (`Ask`), shown through
  `Event::Ask`. No standby command is sent: the holder stays in until
  `plenka eject`.
- **Frames:** the holder has one window per picture, with opaque bars that
  hide the film base; `frames::windows` finds them (`Scanner::windows`)
  instead of `frames::detect`.
- **Infrared** is not registered to the color: 0 to 2 pixels off on the
  recordings of the 135i and 8200i.

## Tests

`testdata/*.txt` are command lists made from OptiScan's recordings by
`testdata/from_usbtrace.py`; `cargo test -p plenka-drivers plustek` replays
them and runs whole sessions on the simulator. The `mock` feature makes the
simulator public, for `plenka-roll`'s tests.

## To check on a scanner

The holder's asking and ejecting, the measured levels, the place of the
frames, and the infrared's registration. The 8300i (`07b3:181f`) is left out.
