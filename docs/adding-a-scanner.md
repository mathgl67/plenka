# Adding a scanner

How a model is added, two as examples: the Perfection V600, a flatbed, and
Canon's FS4000US, a film scanner. Owners record
and send captures by the user guide's page, `book/en/src/new-scanner.md`
(issue template `.github/ISSUE_TEMPLATE/new-scanner.md`); this page is
what happens next.

## Which case it is

**Another maker's:** no source to port, as a rule, so captures (below). Look
first for a program under a license that may be adapted (the OpticFilm came from
optiscan135, MIT); SANE's code is GPL-2.0, never ported.

**An Epson:** look the PID up in Epson Scan 2's model files
(`vendor/epsonscan2-*/Resources/Models/*/*/*.json`: `ESProductID`, then
`ESCommandType` in the same file).

- **ESC/I with FS commands** (the V700, V850, 4990…): the driver takes the
  geometry, resolutions and film areas from `FS I`, so the model is an
  entry of `MODELS` (`plenka-drivers/src/model.rs`) and nothing else. The
  owner checks it by the guide's `testing.md`, which gets a line for the
  model (or at the command line, `docs/other-models.md`). No capture needed, unless it
  misbehaves.
- **ESC/I-2** (`esci2`): ported from the LGPL sources, also an entry.
- **Host based** (`ESCommandType` 3, `ESUseInterpreter`, the V600): the
  program drives the motor, lamp and calibration, through Epson's closed
  `es2intif`. The captures are the only source: the rest of this page.

## A flatbed or a film scanner

What is to be learned differs, and so do the captures (the guide's section 6
has a list for each):

| | Flatbed (V600) | Film scanner (FS4000US) |
|---|---|---|
| Who drives the motor and the lamp | the computer, for the host based ones | often the scanner: a position is asked for, its status says when it is done |
| What moves | the carriage, under a still film | the holder: it may slip, and the scanner counts its steps without seeing it |
| Area | any crop, so crops moved and resized | one window, one picture: a position per picture, so every picture previewed in order |
| Focus | fixed, or by the source | searched on each picture; another for the infrared |
| Calibration | read by the program, a large part of the captures | maybe none: what the lamp does then shows in the image |
| Empty holder | the light without film | the light's level, its evenness, the openings' edges |
| State to handle | carriage home | holder in, out, its type, eject |

What the FS4000US taught, to look for on the next one (`docs/fs4000.md`):

- **The mechanism first.** Much time went on a holder lost after a move back, taken
  for a wrong command: VueScan loses it too. Record VueScan going last, first,
  last (F6) *before* writing moves, and compare the two pictures; then move the
  holder forward only, if that is what works.
- **Every picture's position.** They are not quite evenly spaced (480, 478, 480,
  478, 480 steps): one capture each, no interpolation when it can be had.
- **The infrared is another scan:** its own pass, lamp, focus (36 steps lower) and
  speed; 1 % smaller across, lit 40 % less in the middle. It needs a picture with
  dust to be registered, and an empty holder to be evened out.
- **The lamp warms up** for two minutes, and cools during the infrared pass.
  The captures made did not tell it; three scans of an empty holder from cold
  would (G3).
- **The colors of a line** are not read at the same place (8 and 16 lines
  at 4000 dpi), and the direction of the lines is to be checked by moving the
  window.
- **What captures do not show:** the port to be reset before the first command, a
  status that must be asked after the image and never before, a scan left in the
  middle to be ended, "holder changed" told once as an error. Keep a trial for
  each: switched on cold, cancelled, program killed, holder out.
- **Holders the program does not offer** (a panoramic picture over two windows):
  positions between two pictures may be accepted; try them on an empty holder.

## The captures

- **Exploratory first.** Two programs if possible: Epson Scan (the
  reference) and VueScan (which uploaded the V600's firmware in its
  capture, Epson Scan finding it already there). `captures/dumps/README.md`
  describes those of the V600.
- **One program may be all there is:** the FS4000US had VueScan alone, and its
  trials on the scanner did the rest.
- **Then a list** changing one thing at a time from a reference scan
  (for a flatbed `docs/v600-captures.md`, the guide's section 6 being its generic
  form; for a film scanner, the guide's list F to I, what was captured
  for the FS4000US and what was missing):
  noise between two identical scans (A2/A3), positions (top, bottom,
  sideways), sizes, a cancel, resolutions, film modes, an empty holder.
- **Recording.** On Linux, usbmon (`dumpcap -i usbmonN`, filtered with
  `tshark -Y 'usb.device_address == N' -w`); the Windows programs of both ran
  in a KVM guest with the scanner passed through, recorded on the host.
  usbmon keeps at most 245,760 bytes of a transfer (the kernel's ring is
  at most 1200 KiB and an event at most a fifth of it, `mon_bin.c`):
  `usb.urb_len` > `usb.data_len` in Wireshark marks a cut one. The V600's
  calibration reads (262,656) and some of VueScan's image blocks lost
  their end. USBPcap on Windows should keep them whole; untried.
- **Privacy.** Files go in `captures/dumps/` (gitignored), never in the
  repository: they may hold the maker's firmware (the V600's do), and, unfiltered, other devices
  of the bus.

## From captures to a driver

1. **A decoder.** `captures/usbseq.py` lists the commands of the bulk
   pipe with their replies (status polls left out), sums up the scans
   (`--scans`), writes the image data (`--raw`), each pass for replay
   (`--replay`) and the firmware (`--firmware`). It reads usbmon pcapng
   only (link type 220): USBPcap's files (link type 249) will need a
   reader of their own header. It knows the V600's commands only: another
   protocol needs its own. See first where the commands are: the FS4000US's
   are SCSI commands in control transfers, only its image in the bulk pipe.
2. **The findings** in `docs/<model>.md`, each marked **seen** (checked on
   the captures) or **guess**: commands, the firmware upload, motor,
   sensor windows, calibration, how the image is realigned.
3. **The driver checked on the captures before any scanner.** The
   ignored test `captured_passes` (`hostbase/job_tests.rs`) replays every
   captured pass: each command must be the captured one, byte for byte,
   save the tolerances `docs/v600.md` lists. `captured_scans`
   (`hostbase/image.rs`) realigns the captured images. `simulator.rs` is
   a V600 that panics at a move outside the captured range; `motor.rs`
   bounds moves the same way. For the FS4000US, `the_commands_of_vuescan`
   (`canon/tests.rs`) compares the commands of a preview, a focus, a frame and
   its infrared with `canon/testdata/`, and `canon/simulator.rs` panics the same
   way.
4. **The first session** by the scanner, its power switch within reach,
   `PLENKA_TRACE=1` kept in a file, one step at a time (`plenka dev v600`;
   `docs/v600.md`, "The first session"). A film scanner: the state read without
   moving, the first picture, the next ones in order, eject, and only then a
   move back; someone watches the holder. What the scanner showed that the
   captures had not goes back into `docs/<model>.md`.
5. **Opened to the rest:** a `Scanner` (`plenka-roll/src/v600.rs`,
   `canon.rs`), its
   checks before anything moves, the `MODELS` entry, the user guide's
   table of models (`book/*/src/scanners.md`). For a film scanner, also in the
   interface: no glass in **Film on**, its own resolutions, an Eject button (after
   a preview cancelled too), the wait while the lamp warms up, a scan without a
   preview, empty places left out (`Holder::empty`).
