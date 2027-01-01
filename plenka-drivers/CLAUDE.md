# `plenka-drivers`: the scanner drivers (formerly `plenka-epson`)

The rules, the commands and the scans to check against are in the
repository's `CLAUDE.md`.

- **`transport`:**
  - The `Transport` trait, and `Drain` (discard input, timeouts) for
    `esci::resync`.
  - `UsbTransport` (nusb), with `drain` and `reset`.
  - `pipe` (`transport/pipe.rs`): what every driver does with USB endpoints
    (stalls, short writes, images in parts, which interface), behind the trait
    `Pipe`, which the tests script.
  - `Trace`, a logging wrapper.
  - `mock` (`transport/mock.rs`), the scripted transport used by
    tests (`Unsolicited` bytes for `drain`, `Silence` for a timeout).
    With the `mock` cargo
    feature it is public: `plenka-roll`'s tests use it, with
    `scan_image_script`/`scan_ice_script` (a whole V850 scan exchange)
    and the captured `V850_FS_I`.
- **`model`:** the `MODELS` table: USB PID → model, `CommandSet`, and
  features (TPU, ICE, focus).
  - Adding a scanner should only add an entry here, unless it is host
    based: `docs/adding-a-scanner.md` (owners record captures by the
    guide's `new-scanner.md`, issue template `new-scanner`).
  - Epson Scan 2 maps a PID to a model through `ESProductID` in
    `Resources/Models/*/*.json`.
  - `false_cancel` (Perfection 1650, Expression 1600): the block status'
    cancel bit is ignored (`Esci::ignore_cancel`).
  - The Perfection 1640–3200, 4870, 4990, GT-X970, Expression 1680 and Expression XL entries are untested,
    from SANE's facts (its code is GPL-2.0: never port it):
    `docs/other-models.md`, with the models not added and why.
- **`esci`:** legacy ESC/I with FS commands (level B7/B8). This is what
  the V700–V850 speak.
  - `job.rs` turns a `ScanRequest` (source, color format, area in
    inches, gamma, film type, samples, `table_gain`) into FS W
    parameters.
  - It runs `scan_image` and `scan_ice`. `scan_ice` is the RGB pass,
    then `ESC #` with 32 encrypted bytes, then the infrared pass.
  - `resync` brings back a scanner left mid-transfer.
- **`scanner`:** the `Scanner` trait (`scan_image`, `scan_ice`), what
  `plenka-roll` and the GUI scan with (`device::session` opens it);
  `Esci` implements it.
- **`hostbase`:** the Perfection V600, whose motor and calibration the
  computer drives; from USB captures, as Epson's code for it is closed
  (`docs/v600.md`; captures still needed: `docs/v600-captures.md`).
  It ran on a scanner on 2026-12-16 (preview, frames with infrared,
  through `plenka dev v600`); `plenka-roll`'s `v600.rs` opens it to the
  other commands and the GUI (a holder of 12 color negatives scanned with
  infrared from the GUI on 2026-12-17, and B&W 6x7 on the 120 holder, both at
  2400 dpi; slides, 1600 and 6400 dpi not run on a scanner; reflective
  captured, not written).
  `firmware` (`plenka dev v600 --firmware`), `motor` (moves bounded
  to the range captured, positions checked against `1E 86`), `sensor`
  (windows, timing), `calibrate` (pure computations), `commands` (one
  exchange each: settings, tables, moves, lamp, windows, reads),
  `calibration` (mark, light, gains, offsets, white and dark, on the
  scanner), `job` (a pass at
  1600, 3200 or 6400 dpi (`Mode`), `FilmType` choosing the light; infrared put over the visible; the 400 dpi
  preview), `image`. `plenka dev v600 --preview/--frame [--ice]`
  (`device::V600Trial`) runs them on a scanner for the first session.
  Tests: `simulator.rs`, a V600 that panics at an unsafe move;
  `testdata/*.txt`, three captured command lists; the ignored
  `captured_passes` replays the captured passes byte for byte
  (`usbseq.py --replay target/v600-replay` first): run it after any
  change there. The firmware is Epson's: never commit it, nor the captures.
  `captures/usbseq.py` reads the captures.
- **`plustek`:** the OpticFilm 135, 135i, 8200i and 8300i (`docs/plustek.md`),
  ported from optiscan135 (`src/optiscan135`, MIT, notice in `mod.rs`);
  never run on a scanner. `Plustek<B: Bus>`: `prepare` (asks for the holder,
  `Ask`), `eject`; `chip` (registers), `holder` (135), `holder_i` (135i),
  `carriage` (8200i, 8300i: never send them the 135's moves) with `machine`
  (what each has of its own, `Take`: one pass), `scan`, `levels`, `shape`,
  `tables`, `image`, `register` (infrared laid on the color), `exposure`
  (8200i: longer for a dense frame, told by the preview). The last whole-holder pass is kept, frames cut
  from it. Tests: `replay.rs` (recordings, `testdata/`), `simulator.rs`
  (public with `mock`). `plenka-roll`'s `plustek.rs` opens it, reduces its
  resolutions, and sends its requests as `Event::Ask` (the GUI shows them,
  `ASKS`, and an Eject button); frames by `frames::windows`
  (`Scanner::windows`).
- **`canon`:** the CanoScan FS4000US (`docs/fs4000.md`), from VueScan's captures,
  tried on a scanner. `usb` (`Wire`: SCSI commands in control transfers; the
  port reset at the opening), `holder` (`Window`: the carriage's position and
  the window for an area; six pictures, one seen at a time), `image` (on every core; black,
  colors put together, half a turn; the infrared's lamp evened out, `laid_over`
  the picture), `mod` (`Canon`: `prepare`, `eject`, the
  passes; the status of a read is asked after its image, never before; `warm_up`, its
  light read until it is steady; `Holder`, `STRIP` and `SLIDES`, told by the scanner; `Pieces`, a panoramic picture over two windows;
  `Holder::after`, what a preview reads between them with `ScanRequest::across_windows`).
  `testdata/` has VueScan's commands, `simulator.rs` is public with `mock`.
  `plenka-roll`'s `canon.rs` opens it, reduces its resolutions and
  warns of an infrared that slipped (`Scanner::take_warnings`).
- **`esci2`:** ESC/I-2, ported for newer models. **The V850 does not
  speak it** (it NAKs FS X/FS Y).
- **`ptp`:** cameras by USB, Nikon's (`docs/nikon.md`, a D750), Canon's EOS (`docs/canon-eos.md`, never tried), Sony's Alpha (`docs/sony.md`, never tried) and Fujifilm's (`docs/fuji.md`, an
  X-T3). `mod.rs`: `Tethered`, what a camera driven does, `open` the driver by the maker (another: `Error::NoDriver`, `describe` reads what it says),
  `Abilities` what it has (the interface hides the rest) and its lens' `Steps`; `Ptp`,
  the transactions (lengths checked) and what the standard has for both (a session, a setting read,
  described, `Before` it was changed); `usb.rs`: `Bus`,
  `UsbBus` (never taken from another program; the read posted before the command, else an X-T3's
  answers are lost); `data.rs`: the camera's answers read, `Dial`, `Picture`;
  `nikon.rs`: `Nikon` (`to_memory`, `shoot`, `arrived`, `fetch`; `take_control`, `choices`,
  `set`: the exposure; `live_view`, `magnify`, `seen` (`View`), `move_focus`, `autofocus`; `close` puts back what
  `change` changed; the exposure preview, written in live view only, is put back by `live_view`).
  No operation that erases is written there, and none is to be.
  `fuji.rs`: `Fuji`: the apertures are the lens' (`lens_apertures`), not the camera's list; a live view's picture is deleted for the next one to come; `saved` deletes a
  picture there only if released from here (`ours`), safe on the computer, and in a store of fixed
  RAM: never anything else, never on a card (the user's rule, 2026-12-29). Never its autofocus.
  `canon_eos.rs`: `CanonEos`: its settings come by its events (`news`), none is asked for; `saved`
  tells it that the picture is here, which frees it: never before. Its codes are in tables.
  `sony.rs`: `Sony`: all its settings at once (`news`); before its version 300 they move by steps
  (`step_to`). A picture is read only once `IN_MEMORY` says it is there, else the camera crashes, and
  reading frees it there: `held` keeps it until `saved`.
  `olympus.rs`: `Olympus`, whose pictures go to its card: read there, never erased; `CONTROL` gives it
  back its buttons at the end, whatever happened. `panasonic.rs`: `Panasonic`: its settings by groups of 32 bits numbers
  (`each`, `listed`), its pictures to its memory. Both tell their pictures by events (`Bus::event`, the
  interrupt endpoint, read only if the driver asks; `Ptp::pictures` leaves the folders out).
  `record.rs`: `Recorder`, a `Bus` that writes down what goes through another (`--record`): what may name the owner or the
  camera, and an operation not known there, by its length only. A new driver adds its operations to `shown`, never a list that holds texts (`without_names` leaves them out of Canon's and Sony's).
  Tests: `simulator.rs`, a D750, and `simulator/fuji.rs`, `FujiCamera`, `canon_eos.rs`, `sony.rs`, `olympus.rs`, `panasonic.rs`, on the same `Wire`; `Undriven`, an RX100;
  `Replay`, which answers from a recording: an owner's becomes a test. `plenka-roll`'s `camera.rs` writes the pictures to a
  folder (`plenka dev camera`).
