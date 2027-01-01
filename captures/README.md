# escil samples

Scans made while reverse-engineering the Epson Perfection V850 Pro and
building escil, on 2026-12-12 and 2026-12-13. They are the reference
material for testing the conversion (B&W, color negatives, infrared
cleaning, dust) and for comparing with VueScan. They are not versioned
in git: the folder is about 9 GB.

escil was plenka's name until 2026-12-14: the READMEs, commands and
file names here keep it.

Each folder has a README with:
- the film and how it was loaded;
- the escil version (commit) and the exact command;
- the command with today's option names;
- what every file is;
- what was learned from it.

## Contents

| Folder | What | Keep for |
|---|---|---|
| [film/2026-12-12_bw-120-6x7](film/2026-12-12_bw-120-6x7/) | B&W negative, 120, two 6x7 frames, gray 16-bit at 2400 dpi, scanned twice | B&W conversion, dust removal without infrared |
| [film/2026-12-12_ektar-100-645](film/2026-12-12_ektar-100-645/) | Kodak Ektar 100, 120, four 6x4.5 frames, RGB 16-bit + infrared at 2400 dpi | color conversion, infrared cleaning, backlit frames (violet sky) |
| [film/2026-12-13_portra-400-645](film/2026-12-13_portra-400-645/) | Kodak Portra 400, 120, four 6x4.5 frames, RGB 16-bit + infrared at 2400 dpi, loaded emulsion side up | color casts (neutral midtones), mirror and rotation |
| [film/2026-12-13_portra-160nc-135](film/2026-12-13_portra-160nc-135/) | Kodak Portra 160NC, 135, three strips of six frames, RGB 16-bit + infrared at 3200 dpi, 35 mm holder | 35 mm detection, per-frame rotation, a full roll |
| [film/2026-12-13_bw-135-half-frame](film/2026-12-13_bw-135-half-frame/) | B&W negative, 135 half frame, one strip of twelve 18x24 frames, gray 16-bit at 3200 dpi, loaded emulsion side up | half-frame detection (frames with light edges), high-key exposure |
| [tests/2026-12-12_flatbed-first-scan](tests/2026-12-12_flatbed-first-scan/) | first scan ever made by escil, flatbed, 150 dpi | |
| [tests/2026-12-12_focus-and-areas](tests/2026-12-12_focus-and-areas/) | `ESC p` focus test, transparency unit area 1 vs area 2 | why the V850's focus follows `--source holder` / `glass` |
| [tests/2026-12-12_ice-first-frame](tests/2026-12-12_ice-first-frame/) | first infrared (Digital ICE) scan, Ektar frame 1 at 600 dpi | infrared cleaning development |
| [tests/2026-12-13_vuescan-settings](tests/2026-12-13_vuescan-settings/) | same area scanned with each setting VueScan sends | the ×3.6 gamma-table gain is digital |
| [tests/2026-12-13_samples](tests/2026-12-13_samples/) | 1 vs 2 samples per line, each scanned twice | scanner noise measurement |
| [tests/2026-12-13_ir-depth](tests/2026-12-13_ir-depth/) | infrared pass in 8 vs 16 bits | why `--ir-depth` defaults to 8 |
| [tests/2026-12-31_fs4000](tests/2026-12-31_fs4000/) | trials of the Canon FS4000US: a strip scanned twice, a panoramic picture in pieces, empty holders | its infrared, a holder that slips, joining pieces |
| [dumps](dumps/) | USB captures: Epson Scan 1 and 2 on the V850, Epson Scan and VueScan on a Perfection V600 | protocol, V600 driver |
| [vuescan](vuescan/) | VueScan 9.8.60 scans of the Ektar and Portra strips (raw and final), USB capture of VueScan | comparison, protocol |

Before this reorganisation everything was flat in `captures/`; the old to
new paths are in [MOVED.txt](MOVED.txt).

## Common facts

**Scanner:** Epson Perfection V850 Pro, USB 04b8:0151, firmware 1.11
(internal name GT-X980), legacy ESC/I level B8. Host: Fedora, escil
built from this repository.

**Holder:** the medium-format (120) film holder in the transparency unit,
area 1, which escil now calls `--source holder`. All film scans in this
folder use it, except the Portra 160NC, which uses the 35 mm strip
holder.
- The holder has two strip slots; the left one starts at x ≈ 2 mm and the
  right one at x ≈ 45 mm in area 1 coordinates.
- Coordinates are in mm from the top-left of area 1, as `--area` takes
  them.

**escil raw scans** (`<name>-NN.tiff`):
- Uncompressed little-endian TIFF, one strip.
- Linear (gamma 1.0) 16-bit, no ICC profile.
- The values are light transmission (0 to 1) as the scanner gives it.
- Color negatives use film type "negative": the scanner exposes each
  channel for the orange mask. That is still linear, but per channel.
- B&W film uses film type "positive" (raw transmission).

**Infrared passes** (`<name>-NN-ir.tiff`): 8-bit gray, same geometry as the
RGB scan, made in the same session (Digital ICE sequence). `escil
convert` finds them by name.

**Positives** (`derived/`): outputs of the escil of their time. They are
snapshots of a rendering that has changed since (exposure, color, ICC
profile), not references. Redo them from the raw scans with the current
escil; each README gives the command.

**Times** are local (CET, UTC+1). Commit hashes are from this repository,
after the author rewrite of 2026-12-13.

**escil option names changed** on 2026-12-13 (commit 5944908). The
original commands are quoted as run; each README also gives the
equivalent today.

| Then | Now |
|---|---|
| `escil invert` | `escil convert` |
| `scan-frames --invert`, `-p/--prefix` | `scan-frames --convert`, `-o/--output` |
| `--film color-negative` / `positive` | `--film color` / `slide` |
| `scan-frames --film negative` (B&W, raw transmission) | `--film bw` |
| `scan --film negative` (per-channel exposure, used on color film) | `scan --film color` |
| `--source tpu` / `tpu2` | `--source holder` / `glass` |
| `--linear` | `--gamma 1.0` (now the default for film) |
| `--scan-mode`, `--table-gain`, `escil focus`, `escil sharpness` | `escil dev scan …`, `escil dev focus`, `escil dev sharpness` |
| `invert --ir <file>` | automatic: `<name>-ir.tiff` next to the scan (`--no-ice` to skip) |

The file tables in the READMEs are filled by `python3 -I filetable.py`
(sizes and image headers); the descriptions are in each README.

`SHA256SUMS` holds the checksums of every data file as of 2026-12-13,
of the HP5 roll of 2026-12-14, of `dumps/` and of
`tests/2026-12-31_fs4000/`.
Check with `sha256sum -c SHA256SUMS` after a copy or a restore.

On 2026-12-19 the uncompressed TIFFs (434 files, those plenka wrote and
the uncompressed others with one image) were recompressed without loss:
Deflate with the horizontal predictor, every tag kept byte for byte, the
pixels checked identical before each file was replaced (19.95 GB down to
14.75 GB). The checksums above were updated to the compressed files.
VueScan's compressed files and its multi-image TIFFs were left as they
were.
