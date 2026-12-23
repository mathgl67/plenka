# Adding a scanner

How a model is added, the Perfection V600 as the example. Owners record
and send captures by the user guide's page, `book/en/src/new-scanner.md`
(issue template `.github/ISSUE_TEMPLATE/new-scanner.md`); this page is
what happens next.

## Which case it is

Look the PID up in Epson Scan 2's model files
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

## The captures

- **Exploratory first.** Two programs if possible: Epson Scan (the
  reference) and VueScan (which uploaded the V600's firmware in its
  capture, Epson Scan finding it already there). `captures/dumps/README.md`
  describes those of the V600.
- **Then a list** changing one thing at a time from a reference scan
  (`docs/v600-captures.md`; the guide's section 6 is its generic form):
  noise between two identical scans (A2/A3), positions (top, bottom,
  sideways), sizes, a cancel, resolutions, film modes, an empty holder.
- **Recording.** On Linux, usbmon (`dumpcap -i usbmonN`, filtered with
  `tshark -Y 'usb.device_address == N' -w`); the V600's Windows programs ran
  in a KVM guest with the scanner passed through, recorded on the host.
  usbmon keeps at most 245,760 bytes of a transfer (the kernel's ring is
  at most 1200 KiB and an event at most a fifth of it, `mon_bin.c`):
  `usb.urb_len` > `usb.data_len` in Wireshark marks a cut one. The V600's
  calibration reads (262,656) and some of VueScan's image blocks lost
  their end. USBPcap on Windows should keep them whole; untried.
- **Privacy.** Files go in `captures/dumps/` (gitignored), never in the
  repository: they hold Epson's firmware, and, unfiltered, other devices
  of the bus.

## From captures to a driver

1. **A decoder.** `captures/usbseq.py` lists the commands of the bulk
   pipe with their replies (status polls left out), sums up the scans
   (`--scans`), writes the image data (`--raw`), each pass for replay
   (`--replay`) and the firmware (`--firmware`). It reads usbmon pcapng
   only (link type 220): USBPcap's files (link type 249) will need a
   reader of their own header.
2. **The findings** in `docs/<model>.md`, each marked **seen** (checked on
   the captures) or **guess**: commands, the firmware upload, motor,
   sensor windows, calibration, how the image is realigned.
3. **The driver checked on the captures before any scanner.** The
   ignored test `captured_passes` (`hostbase/job_tests.rs`) replays every
   captured pass: each command must be the captured one, byte for byte,
   save the tolerances `docs/v600.md` lists. `captured_scans`
   (`hostbase/image.rs`) realigns the captured images. `simulator.rs` is
   a V600 that panics at a move outside the captured range; `motor.rs`
   bounds moves the same way.
4. **The first session** by the scanner, its power switch within reach,
   `PLENKA_TRACE=1` kept in a file, one step at a time (`plenka dev v600`;
   `docs/v600.md`, "The first session"). What the scanner showed that the
   captures had not goes back into `docs/<model>.md`.
5. **Opened to the rest:** a `Scanner` (`plenka-roll/src/v600.rs`), its
   checks before anything moves, the `MODELS` entry, the user guide's
   table of models (`book/*/src/introduction.md`).
