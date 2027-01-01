# A graphical interface for plenka

Design notes of December 2026, written before `plenka-gui` and kept for
the reasons behind it. Most of it is built, sometimes otherwise than
planned: how the interface works today is in the user guide (`book/`), and
what was built is told at the end.

## What it is for

Scanning a roll of negatives, not one picture at a time. VueScan and
Epson Scan are built around a single preview and a single image: the
user frames it, sets it, scans it, and starts again. A roll is different:
its frames share a film, a development and a camera, and they should be
rendered alike. plenka already works that way on the command line
(`scan-frames`, the roll analysis, the contact sheet); the interface
should make that workflow quick and visible.

Decided:
- **egui** (eframe, wgpu backend), in Rust, sharing `plenka-roll` and
  `plenka-filmscan` with the command line.
- **Linux, macOS and Windows.** A native look is welcome but not needed:
  it must be functional and pleasant to use.

## The workflow

### 1. The holder

- A preview of the whole holder (the 100 dpi pass `scan-frames` does),
  with the frames found drawn on it, numbered as on the roll.
- The frames can be corrected by hand: move an edge, split two frames
  that touch, add a frame detection missed, drop one. The film format
  (`--frame-size`) is chosen once for the roll and keeps them the same
  size.
- Holder, slot and film type are chosen here; numbering follows on from
  the frames already scanned (`--first next`).

### 2. The scan queue

- Scanning shows its progress frame by frame (RGB pass, infrared pass).
- While the next frames scan, the frames already scanned are converted
  and appear on the light table: nobody waits for the whole holder.
- A frame can be rescanned alone (higher resolution, more samples, a
  dust warning) without touching the others.

### 3. The light table

The main view: the whole roll as a contact sheet, rendered the same way.
This is where a wrong orientation, a crop, a dusty frame or a frame
darker than its neighbours shows at a glance.
- Keys to turn, mirror, exclude, mark; a click opens a frame.
- Badges: dust found, infrared cleaning, a frame turned on its own, a
  setting that differs from the roll's.

### 4. Settings by inheritance

- Settings belong to the roll: exposure, colour balance, contrast,
  saturation, local tone, grain, sharpening, crop, orientation.
- A frame only holds its differences from the roll, and the light table
  shows which frames have some. Changing the roll changes every frame
  that does not override it.
- Every change shows at once on the light table and on the open frame:
  the previews are rendered small, from cached data (see below).

### 5. The frame

- The positive large, zoom to 100 %, before/after.
- Overlays: the dust and defects removed, the crop's edges, the picture
  edges found.
- The roll information (`roll.toml`) and the frame's (`[frames.N]`) are
  edited here: title, place, date, notes.

### 6. Export

- Nothing is fixed: the raw scans stay, the settings are saved next to
  them, and any frame can be rendered again when the processing improves.
- Export presets: for instance a 16-bit TIFF for the archive and a JPEG
  for the web (`--extra`), a DNG, the contact sheet.

## Architecture

```
plenka-drivers (driver)   plenka-filmscan (processing)
           \              /
         plenka-roll (rolls: settings, scanning, conversion, outputs)
          /                 \
   plenka-cli (plenka)     plenka-gui (egui)
```

- **One code path.** Whatever the command line does, the interface does
  with the same functions; only how the user gives settings differs.
- **Threads.** The interface thread only draws. Scanning runs on a
  worker that owns the scanner; conversion and previews on others. They
  report through channels (events), and the interface can cancel them.
- **The roll document.** A roll is a folder: the raw scans (`NN.tiff`,
  `NN-ir.tiff`), `roll.toml` (information), and a settings file next to
  it: the roll's settings and each frame's overrides, with the frames'
  geometry (crop, rotation). The command line can read it too, so a roll
  set up in the interface converts the same with `plenka convert`.
- **Previews.** Opening a roll loads each frame reduced (about 1000 px)
  and keeps what the settings do not change: the cleaned planes, the
  borders, the side densities. The roll analysis runs once on them. A
  change of exposure or contrast then only reruns the render, well
  under 100 ms a frame. Full size is rendered for the open frame, in the
  background, and for export.
- **Colour.** Previews are shown as sRGB. Display profiles can come
  later (the positives already carry their ICC profiles).

## What plenka-roll needs first

In this order; each step keeps the command line's outputs byte-identical.

1. **Done: the roll code is a library** (`plenka-roll`, December 2026).
2. **Done: progress as events** (`progress.rs`). Work functions take a
   `&dyn Report` and send it `Event`s: a line of the report, a frame
   reached in a pass, a positive written, a transfer's percentage. The
   command line's `Stderr` prints each one as before. `Report::cancelled`
   is asked before each frame and during scan transfers, and the work then
   ends with the `Cancelled` error. Lines are still text: the interface
   will need the measurements (analysis, dirt) as data in step 3.
3. **Done: render to memory.** `convert_roll` is the composition of
   steps the interface calls: `measure_frame` (a frame's `Measured`:
   samples, infrared mask, borders, lean, side light, dirt; kept per
   frame), `analyse_roll` (a `RollAnalysis` from the measurements:
   analysis, `--frame-exposure`, `--adapt`, picture size, rotations), `load_frame` with
   `RollAnalysis::picture`, `render` (a `Rendered`: planes in memory,
   turned) and `write_positive`. Changing a frame's measurement or
   adding one only re-runs `analyse_roll`, which is fast
   (`Collector::merge`).
4. **Done: settings as data** (`settings_file.rs`). `ConvertArgs` has
   `Default` (the command line's). The settings file, `plenka.toml` next
   to the scans, holds the roll's options by their long names and
   `[frames.N]` tables of a frame's own (render options only); values go
   through the command line's parsers, not serde, so the checks and the
   help are shared. The command line's options override the file's roll
   settings, a frame's own win; `RollFrame::args` carries them. The
   interface edits `SettingsFile`'s tables, saves them and resolves.
5. **Done: scanning as steps.** `scan_frames_with` is `preview` (the
   100 dpi scan, the frames found, the holder's black level) then
   `scan_frame` for each area, in mm, which the interface may have
   corrected in between (tested on the mock; not yet on the scanner).
6. **Done: the preview path.** `measure_with_proxy` reads a frame once
   and keeps, besides its `Measured`, a `Proxy`: the frame cleaned and
   straightened, reduced (about 1000 px), not cropped. `Proxy::frame`
   cuts it to the roll's picture at that size, and the same `render`
   draws it, its resolution reduced so that settings in micrometres look
   the same. It matches the full render reduced (mean difference 0.004).
   On the Ektar roll: 3.2 s to measure a frame, 0.16 s per preview of
   954 x 697 px on one thread.

Then the interface itself, screen by screen in the order of the workflow,
starting with the light table on a roll already scanned (no hardware
needed), then the holder and the scan queue.

**Begun:** `plenka-gui` (eframe 0.38, without craft-ui, which pins egui
0.36 and brings the Craft suite's identity) opens a roll's folder,
measures its frames in the background and shows them on a light table;
roll and frame settings are edited, saved to `plenka.toml` and exported.
Since then: the frame view (full size, zoom and pan, the negative with
the crop outlined), the roll information (`roll.toml`), and scanning: the
holder's preview with the frames found, corrected by hand (moved,
resized, drawn, removed), then each frame scanned into the roll's folder,
numbered on after the scans there, the roll opened on the light table
at the first frame and each next one converted as soon as it is
scanned; before and after in the frame view (the frame before the
first change since it was shown, against now, split by a line you drag).
Tested on the scripted scanner, and tried on the V850 (works; the
interface has much to improve).
Left to do when this was written: rescanning one
frame, splitting two frames that touch, export presets (the recipes, since).

## Points to check

- **Windows and USB.** `nusb` works on Windows through WinUSB; with
  Epson's driver installed, the scanner is claimed by it. A WinUSB driver
  (e.g. installed with Zadig) may be needed: to test.
- **macOS.** `nusb` works there; check that no system driver claims the
  scanner, and code signing for distribution.
- **Memory.** A 4800 dpi frame is about 6000 x 9000 pixels, three
  channels in f32: about 650 MB. The interface keeps reduced planes and
  renders full size one frame at a time.
