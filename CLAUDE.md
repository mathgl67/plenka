# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

plenka (formerly escil) is a Rust film-scanning tool, written without
SANE; its drivers support Epson scanners and, experimentally, Plustek's OpticFilm 135, 135i and 8200i. Development targets the Perfection V850 Pro (USB 04b8:0151,
the same scanner as the V800). The protocol code is ported from the
LGPL-2.1 Epson Scan 2 sources, so the project is LGPL-2.1-or-later.
- The Epson Scan 2 tarball is in `src/`, unpacked in
  `vendor/epsonscan2-6.7.94.0-1/`. Both are gitignored.
- Read `vendor/.../ES2Command/Src/Command/ESCI/` and
  `Resources/Models/ES00FE/` before guessing protocol behavior.

## Commands

```sh
cargo build --release                        # binary: target/release/plenka
cargo test                                   # all crates
cargo test -p plenka-filmscan midtone        # one test (substring of its name)
cargo test -p plenka-roll rendering_is_unchanged   # golden hashes of a synthetic roll
cargo test -p plenka-roll detection_on_the_sample  # frame detection on the captures/ previews
cargo test --release -p plenka-gui shots -- --ignored   # pictures of the interface in target/plenka-gui-shots/
cargo test --release -p plenka-filmscan kernel_speed -- --ignored --nocapture   # filter times (PLENKA_SIMD=scalar to compare)
cargo clippy --all-targets                   # keep it warning-free
cargo build -p plenka-gui --no-default-features   # without the graphics card (feature `gpu`)
PLENKA_TRACE=1 target/release/plenka info      # print every USB exchange
```

- **Formatting:** do not run `cargo fmt` on whole crates. The code is
  not rustfmt-formatted, and it would reformat unrelated files; format
  only what you touch, by hand.
- **Test speed:** `[profile.dev]` is at `opt-level = 1` for every crate:
  unoptimized, the suite takes ten times longer and the interface's tests
  miss their limits. Optimizing our crates alone gains far less.
- **Hardware:** commands that open the scanner (`info`, `scan`,
  `scan-frames`, `dev …`) need it plugged in and free. Only one program
  can hold it: VueScan or a user's running plenka make it busy.
- **Other people's processes:** never kill a process you did not start;
  ask the user to close it.

## Architecture

Five crates (Cargo workspace):

### `plenka-drivers`: the scanner drivers (formerly `plenka-epson`)

- **`transport`:**
  - The `Transport` trait, and `Drain` (discard input, timeouts) for
    `esci::resync`.
  - `UsbTransport` (nusb), with `drain` and `reset`.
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
- **`plustek`:** the OpticFilm 135, 135i and 8200i (`docs/plustek.md`),
  ported from optiscan135 (`src/optiscan135`, MIT, notice in `mod.rs`);
  never run on a scanner. `Plustek<B: Bus>`: `prepare` (asks for the holder,
  `Ask`), `eject`; `chip` (registers), `holder` (135), `holder_i` (135i),
  `carriage` (8200i: never send it the 135's moves), `scan`, `levels`,
  `shape`, `tables`, `image`. The last whole-holder pass is kept, frames cut
  from it. Tests: `replay.rs` (recordings, `testdata/`), `simulator.rs`
  (public with `mock`). `plenka-roll`'s `plustek.rs` opens it, reduces its
  resolutions, and sends its requests as `Event::Ask` (the GUI shows them,
  `ASKS`, and an Eject button); frames by `frames::windows`
  (`Scanner::windows`).
- **`esci2`:** ESC/I-2, ported for newer models. **The V850 does not
  speak it** (it NAKs FS X/FS Y).

### `plenka-filmscan`: processing, no hardware

- **`frames`:** strip and frame detection on a 100 dpi linear preview.
  With `Options::frame_size` (`--frame-size`, `FRAME_SIZES`),
  `fit_pitch` splits touching frames and adds blank ones, sheets are
  one frame; without it, `measured_pitch` (≥3 frames of one length on a
  strip) gives the pitch for the same. `Detection::fits` says how each
  frame came (`Found`, `Split`, `Blank`).
- **`crop`:** the picture in a frame scan (`--crop auto`): the picture's
  edge against clear film (`deskew::sides`) where found, else border lines
  that are flat and denser or clearer than the picture's middle, and at
  least past the holder's edge where the holder covers the picture (a
  straight edge with a much darker outside: the 120 holder's lip and its
  uneven shadow); a roll's frames share one picture size (`picture_size`,
  `Borders::place`), never placed back over the holder (`Borders::holder`).
  `convert_roll` measures the borders in its analysis pass and places
  them in the render pass; the converter's unit tests use `--crop none`.
  `fit_ratio`: the largest rectangle of a ratio (long over short) centered
  in one, turned as it is: `--ratio` (`settings::Ratio`, `parse_ratio`:
  `free`, a `FRAME_SIZES` name, `W:H`, a number; a frame may have its own,
  `free` included), applied by `convert::framed` in `crop_loaded` and
  `Proxy::picture` to whatever picture was chosen (by hand, auto, the whole
  scan).
  `--angle` (degrees, ±45, clockwise on the positive; `scan_angle` flips it
  for `--mirror`): the picture is a rectangle of the scan turned about its
  centre, cut by `cut_turned` (bilinear, `versions!`; 0° is `crop_plane`,
  outputs unchanged) after the deskew, shrunk by `fit_turned` /
  `turned_fit_scale` until no corner is outside the placed picture (auto)
  or the scan (by hand). One `convert::cut_rect` serves `crop_loaded` and
  `Proxy::picture`; `Proxy::frame_turned`, `Proxy::cut`, `Proxy::sample`
  take the angle. `Known` and the proxy stay straight: an angle is a
  `RECROP` key in the GUI.
- **`perspective`:** `--perspective V,H[,F]` and `--stretch`: a camera's
  rotation (`K R K⁻¹`), then the angle, then the stretch, in one resampling
  (`Warp`, `cut`: Catmull-Rom held to its 4 neighbors, by squares of 64 px).
  In the scan's axes, before mirror and turns. A turn alone (`is_turn`) stays
  `crop::cut_turned`, bit for bit. What is seen stays in the middle
  (`Warp::onto`); `fit` shrinks the picture until no corner is outside, and
  moves an automatic one (`largest`: a small linear program), never one set by
  hand. `of_lines`: the lines drawn → tilts, angle, focal length. Models and
  lines adapted from LightCraft (MIT, notice in the file); darktable's code is
  GPL-3: ideas only.
- **`upright`:** `--perspective auto` (`find`): straight edges on the scan
  reduced to 1024 px, within the borders found on the frame alone; their
  meeting points; `trusted` and `auto` hold back (`Refused` says why; 15° at
  most, `MOST_TILT`). The frame's up is not known: either family may be put
  right. In `plenka-roll`, found by `load_straight`, kept in
  `Known`/`Measured::upright`, given to `warp_of(a, found)`; it adds to
  `--angle`. The analysis is made on the frame `flattened` (without
  perspective nor stretch): tones and `--rotate auto` do not depend on it.
- **`negative`:** conversion in density space.
  - A `Collector` gathers film base and samples over all frames of a
    roll.
  - `Analysis` holds per-channel bases, end points, gammas, optional
    neutral-midtone gammas and exposure. It renders every frame the same
    way: `render` applies tone with auto exposure and shoulder;
    `render_linear` feeds the DNG output.
  - `Collector::adapt` (`--adapt`) gives each frame bounded black/white
    points and exposure around the roll's, measured against the median
    frame.
  - Black and white points by hand (`--black-point`, `--white-point`,
    `BwParams::black_point`/`white_point`; `auto` by default, r,g,b for
    color): densities above the base (after the restoration's curves)
    replacing the measured ends in `analyze` before the gammas and
    `midtone_gammas`; a white point set with auto exposure makes it 0;
    `adapt` leaves them. A frame's own: `convert::frame_analysis` (was
    `with_own_exposure`) swaps its ends, the roll's gammas kept.
    `Analysis::density_of` gives the GUI's pipette the density of a pixel.
  - Slides (`BwParams::positive`, from `ConvertArgs::film`, key `film` of
    plenka.toml): no inversion, only a roll exposure (`slide_stops`);
    `SLIDE_DEFAULTS` (settings_file.rs) replace some defaults; crop and
    deskew look for dark film around the picture (`Film::Positive`). Colors
    scanned on a V700 (`captures/film/jmk/`), not yet compared with a
    reference (another program's scan, or the slide on a light box).
  - Faded colors (`BwParams::restore`, `--restore`, color only, 0 by
    default: `curves: None`, rendering unchanged): `fade_curves` matches
    each layer's densities (a slide's `light_density`) at `RESTORE_KNOTS`
    percentiles to the reference layer's (slides: the widest; negatives:
    green), over the pixels the curves so far make near-gray
    (`Collector::percentiles`); then a negative's short scene range is
    stretched towards `RESTORE_SPAN`, and `Analysis::saturation` is added
    to `--saturation` in `render`. Restored slides get half their own
    curves in `adapt` (run without `--adapt` too). Idea of the percentile
    match from optiscan135 (`src/optiscan135`, MIT). On healthy film it is a
    strong roll gray balance; not yet tried on a really faded roll.
- **`ice`:** infrared defect mask with crosstalk compensation; the mask
  keeps each defect pixel's infrared transmission (0 clean, 255 filled,
  1–254 faint). `repair` fills a defect with an opaque core (with grain
  from a mirrored clean donor) and divides a faint one out (`t^γ`, γ per
  frame and channel), unless divided it would still stand out of the
  grain (the infrared pass is blurrier than the visible).
- **`deskew`:** `--deskew auto`: per side, the straight edges most 1 mm
  bands agree on; the picture's is the innermost with even clear film
  outside (not the holder's). Horizontal and vertical lean are corrected
  separately (the V850 shears: top/bottom edges lean, sides upright), in
  `load_frame` before the crop. `straight_lines` tries every candidate
  as the plain search did (its test keeps that search as the oracle),
  with early exits, a table of fine steps telling whether a band has an
  edge near a line (`reach`; exact `nearest` only at a step's end), and in
  parallel, merged in the same order: grainy B&W
  at 2800 dpi peaks every few pixels (a 4x5 sheet took 8 minutes, now
  40 s).
- **`orient`:** `--rotate auto`: per frame, each side's density,
  smoothness and (color) blueness on a coarse grid (`side_cues` →
  `Sides`, `Measured::sides`, measured in the analysis pass), each cue
  scaled by its RMS over the roll; a frame's best side, pulled by the log
  share of the roll's votes (`PULL`). Scored on the sample rolls by the
  ignored `orientation_on_the_sample_rolls` (convert/tests.rs; frames cached
  in target/orient-cache): 47/52.
- **`tone`:** `--local`: gain map from a fast guided filter of log
  luminance (base towards grey, detail kept), then `--clarity`
  (`clarity_gain`: the same filter at 1/100 of the side, its detail
  boosted, grain and strong edges spared), applied between
  `Analysis::render_scene` and `negative::finish`; `vignette`
  (`--vignette`, stops in the corners, `--vignette-size`: on the cropped
  picture, right after `contrast_saturation`, not on DNG, off in the crop
  tool's whole scan; `versions!` rows, `exp2` a polynomial, no branch); `contrast_saturation`
  (`--contrast`, `--saturation`, `--vibrance`: chroma scaled in Oklab,
  luminance put back) is applied there too, after them, then
  `color::into_gamut` (when saturation or vibrance act) and the shoulder
  (`negative::shoulder_rgb` with `--preserve-hue`: the middle channel put
  back between the others).
- **`zone`:** masks (`--zone`, repeated; `Zone::parse`/`text`, checked and
  bounded: `MAX_ZONES`, `MAX_POINTS`): a `Shape` (gradient, circle, brush),
  strokes that add or erase (weight by the distance to the path, `invert`
  only the shape's: `turned_over` for the whole mask) and settings, their
  weights summed in stops row by row (no plane per mask; `Drawn::row` returns
  the columns outside of which they are 0, the rest is skipped; `cbrt` and
  `log2` of its own, vectorized); shapes adapted from
  LightCraft (MIT, notice in the file). Places are in mm of the straightened
  scan, before angle, crop and mirror: `Loaded::place` (`Place`, pixels to
  mm) follows every cut (`Place::cut`, as `cut_turned`). `apply_until`, in
  `render`'s `finish` after the vignette and before the shoulder, not on DNG;
  the masks' clarity takes a share, below 0 too, of a `tone::ClarityMap` kept
  in the `StageCache` under the scene's key. A frame's list replaces the
  roll's (`zone = []`: none); in the GUI, `ALONE` and `NOT_COPIED`.
  `grain`, `sharpen`: added to the frame's by pixel (`strengths` →
  `filter::Strength`) in the steps after the tone; the strongest
  (`Steps::strongest`) says the grain profile and a part's margins.
  `follow`: `Fit`, the weights through a guided filter by the scan's densities
  (never the positive: no setting moves the mask), at `FIT_EDGE` at most
  whatever the render's size, its reach a share of the whole scan
  (`Loaded::film`: a crop does not move it), kept in the `StageCache`; `Laid` is a mask with
  its `Fit`. Preview and full size agree within 0.04 (the ignored
  `following_the_edges_on_a_real_scan`).
- **`curve`:** `--curve x:y,…` (`Curve`, monotone cubic through the
  points, ends 0:0 and 1:1 unless given): on the luminance encoded with
  the sRGB curve, one gain on every channel (a channel past 1 drawn towards
  gray), after the shoulder and before the encoding, in `render`'s
  scene-linear path (`Space::luma`); not on DNG. `PRESETS`: the classic
  curves by name (`--curve strong-contrast`; `name_of`).
- **`grain`:** `--grain`, `--color-noise`: guided filters on luminance
  (through `Stabiliser`, built from `grain_profile`, the grain measured in
  16 levels: one edge threshold for every level) and on the color
  differences (guided by luminance); before the sharpening, not on DNG.
- **`overlay`:** a mark (mask, or picture with its colors) laid over an
  encoded positive: `Place` (anchor, margins, angle, opacity, shadow, tile),
  `Stamp::draw` into the planes (export) and `Stamp::layer` for the screen,
  by the same `cover`.
- **`deblur`:** `--deblur` (µm): Richardson-Lucy on each linear plane of
  the scan, first thing in `convert::render`; each value held within the
  scan's local range (no halo); nothing under 0.4 px (previews).
- **`border`:** how a border is drawn (`Border::parse`/`text`, its values;
  whose it is: `plenka-roll`'s `borders`): lengths in % of the picture's short edge.
  `Border::layout` gives the pixels (the output's `size` is the file's, border
  included, to the pixel; never enlarged), `Layout::draw` the planes; in
  `write_outputs` after the reduction and the signature, the dpi the
  picture's. Not on DNG nor the contact sheet. `Layout::check` refuses a file
  far larger than its picture (a roll's own ratio). `rough`: `Edge`, the line's
  outer edge filed (only taken from, so that the layout does not change; a
  fixed pattern, by the short edge), drawn by `Cover` and on the screen by the
  GUI's `uneven`.
- **`resize`:** `--resize`, `--extra`: Lanczos-3 on decoded (linear)
  values; reduced copies are written last in `render_frame`.
- **`sharpen`:** `--sharpen`: unsharp mask on the encoded luminance,
  radius in µm on the film, soft threshold; not on DNG.
- **`color`:** `--color-space`: sRGB, Adobe RGB, ProPhoto; matrix from
  the D50 colorants the ICC profiles (`icc::rgb`) carry, applied to
  scene-linear values before the shoulder and the space's curve.
- Ideas from darktable and Ansel (GPL-3) are taken, never their code;
  LightCraft (`src/lightcraft`, MIT/Apache) may be adapted with credit.
- **`focus`:** `score`, the SD of the Laplacian over the mean level
  (`plenka dev sharpness`; `Loaded::focus` → `Measured::focus`, the green
  plane's middle half before deskew). It follows the picture as much as
  the focus: the GUI marks a frame "soft?" under `SOFT` (0.7) of the
  roll's median.
- **`retouch`:** `--retouch`, a frame's strokes (`Stamp::parse`/`text`,
  bounded: `MAX_STAMPS`, `MAX_POINTS`, `MAX_SIZE`): `Heal` (the source's
  grain, the tone from around by `Membrane`, a multigrid smooth fill: an
  onion-peel fill left a cross-shaped seam) or `Clone`. A stroke costs what it
  covers, not the box around it (a diagonal scratch): its pixels are numbered
  in `Tiles`, and all that does not depend on the picture (`Patch`) is worked
  out once for the planes, the strokes in parallel. AVX2 gains nothing there. Places are in mm of the
  scan as read, before the deskew (`Skew::read`/`straightened`), unlike the
  masks'. `source` finds the clean place. Laid in `load_frame`
  (`load_pair`: the plain frame kept for the analysis and the DNG, which
  never have the strokes) and `Proxy::frame_retouched`. A DNG beside other
  positives is then made by `render_raw`. By eye: the ignored
  `a_real_scan_retouched` (`PLENKA_RETOUCH_SCAN`).
- **`dust`:** specks filled with grain by `ice::fill_with_grain`, without
  infrared. B&W: `remove_dust`. Color scans that no infrared pass cleaned
  (`Loaded::cleaned`, kept by `Proxy`): `color_specks`, on the encoded
  positive, standing out of the three channels at once, near white (dark on
  a slide), alone (`goes_on`: not a wire nor a pattern), `for_color`: half
  the threshold, 0.15 mm at most. Judged by the ignored
  `color_dust_against_the_infrared` (convert/tests.rs; pictures in
  target/dust-check): 716 removed, 677 confirmed by the infrared, 418 of
  1575 visible defects.
- **`stop`:** `Stop`, asked by the slow operations' `*_until` forms
  (deskew's `sides_until`, `defect_mask_until`, `deblur_until`, the tone
  gains, `reduce_until`, `unsharp_until`, the guided filter and blurs) between
  bands, passes and iterations; `Err(Stopped)`. The plain forms pass
  `Stop::NEVER`. `plenka-roll` passes the report's (`Report::halt`, a
  report asked from any thread; `progress::stop_of`, `unless_stopped` →
  `Cancelled`); `stop_latency` (ignored) measures it on a real scan.
- **`gpu`** (cargo feature `gpu`, on in `plenka-gui` by default): the
  guided filter, the blur and Richardson-Lucy as WGSL kernels
  (`gpu/kernels.wgsl`, wgpu 30 as eframe's; downlevel limits, frames in row
  bands with margins), `Gpu` an `stop::Accel`: a `Stop` carrying one
  (`Stop::with`, `Report::accel` in `plenka-roll`, `progress::stop_of`)
  has `filter::guided_until`, `sharpen::blur_until` and `deblur` run there
  above `ACCEL_MIN_PIXELS`, None from it (an error, or a filter it does
  not run) falls back to the processor. `Gpu::choose` (the GUI calls it
  after `warm`) times each filter on both and keeps the card (`runs`,
  `FILTERS`) only where it is a tenth faster: on the 20-core development
  machine it runs none, with 4 threads the guided filter. Only the screen's
  reports give one: exports and the CLI stay on the processor,
  byte-identical. `gpu_matches_cpu` (skipped without a card; ~1e-6 of the
  processor's), `gpu_speed` and `the_card_keeps_what_it_runs_faster`
  (ignored; `--features gpu`); `WGPU_POWER_PREF=low` picks the integrated
  card.
- **`filter`:** the filters the others share: box mean, running
  min/max, guided filter, percentile, mask dilation and hole filling,
  rows in parallel (`par_rows`); columns summed down directly (box means
  through running sums kept for the last `2r + 2` rows, `box_block`),
  without transposing (min/max over large radii still transpose). `tone::local_gain` keeps its own guided
  fit (not byte-identical to `guided`).
- **`simd`:** the processor's vector instructions when it has them:
  `level()` (AVX-512, AVX2, else the x86-64 baseline every binary runs on;
  `PLENKA_SIMD=scalar|avx2|avx512` asks for less), `versions!` compiles a
  hot loop per level (box/window means, min/max, blur, deblur, resize,
  straighten), chosen per row or plane. Every level gives the same bits:
  no fused multiply-add, no sum reordered; each kernel's test compares
  every `available()` level with `Level::SCALAR`. Write a `versions!` body
  with plain or indexed loops: a large `for_each` closure is left as a
  call to an iterator's `fold`, compiled without the level's instructions
  (check with `objdump -d` that the `::avx2` symbol has `ymm`). The loops'
  shape gained far more than AVX2 over SSE2 (memory-bound;
  `docs/performance.md` step 6). `speed.rs`: `kernel_speed` (ignored),
  the filters' times. glibc's `powf`/`log10f` already dispatch to FMA and
  beat a vectorized polynomial: keep them.
- **Parallelism:** rayon, in `plenka-filmscan` and `plenka-roll`, with outputs
  byte-identical to serial code: per-pixel maps, rows, planes and
  independent filters in parallel; histograms of counts folded per chunk;
  float sums and other reductions keep their order (serial, or per
  reduced row as in `tone::reduce`). Check a change of this kind with
  checksums of sample-roll outputs, not only the golden test.

### `plenka-roll`: rolls, shared by the command line and the GUI

Everything the `plenka` command does besides parsing its command line, as
a library (the GUI is to use it too).
- **`settings/`:** `ConvertArgs`, `ScanArgs`, `ScanFramesArgs`,
  `DetectArgs`, `DustArgs` and their types: the settings, which are also
  the command line's flags (clap derive, help text); `parse.rs`, their
  value parsers (`parse_*`, `positive_f32`…, `shell_quote`), re-exported
  from `settings`. `lib.rs` has
  `testcli`, parsers of these alone for the tests.
- **`scanning.rs`:** `scan`, `scan-frames`, frame detection glue.
  Option and model checks run before the scanner is opened;
  `scan_frames_with` does the work on any transport, so tests drive it
  on the mock: `preview` (scan at `--preview-resolution`; detection and
  holder black on it reduced to `DETECTION_DPI`, 100), then
  `scan_batch` over the areas (mm, `AreaMm`; a frame's files written and
  its infrared defects found on a thread while the next is scanned, one at
  most behind, `BatchStep` told on the caller's thread), then
  `convert_roll`. The frame
  list goes to the report (`frame_lines`). **`device.rs`:** opening the
  scanner; `scanner_lines` and `info` return text, notes go to the
  report: nothing in `plenka-roll` prints.
- **`v600.rs`:** the V600 as a `Scanner` for any resolution up to 6400
  dpi (scanned at 400, 1600, 3200 or 6400, reduced; infrared at 3200), its firmware kept in the user's
  configuration folder and sent when missing, refusals before anything
  moves (`check`; `scanning::check_areas` for a roll's frames).
- **`files.rs`:** a roll's file names: the folder is the roll, its scans
  `NN.tiff` (older rolls `<name>-NN.tiff`, kept for their next batches:
  `folder_prefix`; a prefix ending with a separator is a folder,
  `roll_file`), `-ir` passes, positives and previews told apart
  (`is_scan`), `frame_number`, `roll_scans`, `roll_prefix`. The
  positives' names: `--name` (key `name`, `parse_name`, default `NAME`,
  `{number}-{frame}` from roll.toml's `number`, else the folder's name),
  given by `convert::recipe_outputs` (or `positive_paths` for `convert -o`)
  to `convert`, `scan-frames --convert` and the GUI's export (a recipe's
  own `name` first); refused where they would be read back as scans
  (`read_as_scan`).
- **`atomic.rs`:** every file kept is written through it (`write`,
  `write_with`): a temporary `.part` next to it, renamed over it once
  complete; `Durable::Disk` for settings and scans (synced), `Later` for
  what an export makes again.
- **`curves.rs`:** the user's own curves (`CurvePresets`,
  `config_dir()/curves.toml`, `[curves] name = "x:y,…"`, `toml_edit` keeping
  the file's comments): the interface's alone; choosing one writes its
  points, never its name, to plenka.toml.
- **`recipes.rs`:** the export recipes (`Recipe`: folder, format, size,
  quality, bits, color space, own names, `ratio`: the output file only, never
  what a roll chooses; `signature`: 0.4.0's recipes, theirs until the roll
  names one), the user's, in
  `config_dir()/recipes.toml` (`toml_edit`, `save` written over the file
  there, `to_toml_over`, its comments kept; without it the built-in
  tiff/jpeg/dng, `default = ["tiff"]`). A roll names those it is
  exported by (`export` key, `--export`; `Recipes::chosen`, empty: the
  default ones); each writes into its folder of the roll, the contact
  sheet at the roll's root (`convert::contact_name`). `plenka recipes`
  lists them. By recipes, `convert::check_given` refuses the command line's
  `--format`, `--resize`… Without `--export`, `convert -o` writes as `--format`,
  `--resize`, `--extra` say (`Output::of_args`).
- **`signatures.rs`:** the user's signatures (`Signature`, `Signatures`,
  `config_dir()/signatures.toml`): text (`expand`: `{field}`s of roll.toml,
  set with `ab_glyph` in the bundled Inter, `assets/fonts/`, OFL, or a font
  file) or PNG, lengths in % of the short edge. Named by the roll's
  `signature` key, `--signature` or a frame's; laid over all the recipes'
  files, or those of `signature-on` (`Recipe::takes`: never a DNG;
  `Signatures::of_recipe`), or what `-o` writes; `none`:
  no signature. `in_border` (`place = "border"`): a caption in
  `Layout::band` (`in_band`, `sign_border`), else on the picture. Resolved into `Output::signature`, drawn by `write_outputs`
  after the reduction (`Signing`, its files read before the work), never on
  DNG nor the contact sheet.
- **`borders.rs`:** the user's borders by name (`Borders`,
  `config_dir()/borders.toml`; without it `BUILT_IN`, named in English, which
  the GUI's `shown_name` translates), as the signatures: the `border` key (`border-on`), a
  `Choice` (a name, or its values: what `is_values` reads is refused as a
  name), `Borders::of_recipe` (with the recipe's `ratio`, white without a
  border). None by default.
- **`library.rs`:** `Library`, the user's recipes, signatures and borders,
  given together to `convert_files`, `scan_frames` and `recipe_outputs`; the
  GUI's `App::library`.
- **`convert/`:** `convert_roll`, a two-pass roll conversion: analyse
  every frame, then render. It returns per-frame `Dirt` for the
  dusty-frame warnings. Its steps are public for the GUI:
  `measure_frame` → `Measured`, `analyse_roll` → `RollAnalysis`,
  `load_frame`, `render` → `Rendered` (planes in memory, `Need` says
  display and/or linear), `write_outputs` (each `RollFrame::outputs`, an
  `Output` per file: path, format, size, bits, quality, space; a frame is
  rendered once per color space, `by_space`); previews: `measure_with_proxy` → `Proxy`,
  `Proxy::frame` → a reduced `Loaded` for the same `render`;
  `load_proxy` keeps a frame loaded (full size: what `load_frame` gives,
  `Proxy::reduced` for the screen); `analyse_roll_cached` keeps the slow
  part (`Collector::analyze`, about 2 s for 18 frames) in an
  `AnalysisCache`, one per set of measurements.
  Every render takes a `Rendering` (analysis, rotation, need, settings,
  number) and goes through `Steps` (render.rs): one method a step, `keys`
  what each reads (a new setting goes in its step's key).
  `render_cached` keeps the render's steps in a `StageCache` (deblurred,
  after local tone, encoded, after grain; each keyed by the hash of what
  it reads, `key_of`; within a budget): the frame view's frame in front
  (`Kept::stages`); `the_stage_cache_renders_what_a_render_does` checks
  the bytes, `stage_cache_timing` (ignored) the time. `render_parts`:
  parts of the turned positive, the steps to the encoded positive over the
  whole frame (kept), then grain (the whole frame's `grain::profile_of`,
  `reduce_with`) and sharpening on each part with what it reads around
  (`grain::reach`, `sharpen::reach`), exactly the whole render's pixels
  (`a_part_renders_as_the_whole_frame_does`): the guided filter's box means
  sum each window (`filter::window_rows`), so that a value does not depend
  on where the part starts.
  `Known` (`Measured::known`: lean, borders, focus) is given back to
  `load_frame`/`load_proxy`/`measure_with_proxy` so that a later load does
  not search them again (the deskew searches `deskew::sides` once;
  `skew_of`, and `crop::borders_with` takes the same sides on a frame not
  turned); `convert_roll_measured` converts on measurements already made
  (the GUI's export), skipping the analysis pass.
  `--per-frame` (and a one-frame roll) takes its own path in
  `convert_roll` (each frame read once); `analyse_roll` gives the same
  per-frame analyses, crops and rotations for the steps, which
  `the_steps_render_in_memory_what_the_roll_writes` checks.
  Files: `convert/mod.rs` (`RollFrame`, `convert_roll`, `convert_files`),
  `load.rs` (`Loaded`, `Proxy`), `measure.rs` (`Measured`,
  `RollAnalysis`, `AnalysisCache`, rotations), `render.rs` (`render`,
  `write_outputs`), `outputs.rs` (`Output`, the positives' and contact
  sheet's paths), `dirt.rs` (`Dirt`, infrared defects, `run_dust`),
  `tests.rs`; `mod.rs` re-exports them all, so callers write
  `convert::render`.
- **`output.rs`:** TIFF, JPEG and DNG writers.
- **`tiff/`** (`read.rs`, `write.rs`, `dng.rs`)**:** minimal TIFF reader and writer, raw scans with their
  `ScanMeta` (scanner, date, place in the holder), plus a generic IFD
  writer for DNG. `Compression` (`--compression`, a recipe's
  `compression`; `lossless` by default): TIFF in Deflate strips with the
  horizontal predictor (level 6, strips compressed in parallel), DNG in
  256 px lossless JPEG tiles (`ljpeg.rs`, SOF3, predictor 1); `none`
  writes one uncompressed strip. The reader takes uncompressed, Deflate,
  LZW and lossless JPEG, strips or tiles (the tests read the DNGs back),
  through `Layout` (the tags) then the pixels. Over 4 GiB, a TIFF is a
  BigTIFF (`Kind::holding`; the ignored `over_4_gib` writes one).
  Measured: 16-bit color scans ~69% of their size, grainy 16-bit B&W
  ~86%, 8-bit infrared ~42%, 16-bit positives ~82%, DNG ~60%.
- **`icc.rs`:** sRGB, Adobe RGB, ProPhoto and gray ICC profiles.
- **`contact.rs`:** the contact sheet (`--contact`): frames as on the
  film, one row per strip (from the XPosition/YPosition `scan-frames`
  writes in each raw TIFF), cropped to the picture, strips turned by a
  roll vote. **`pdf.rs`:** the minimal one-page PDF writer it uses
  (JPEG images, Helvetica text). **`roll.rs`:** `roll.toml`, the optional
  roll information (fields, `[frames.N]`, labels in English or French);
  `RollFile` edits it as a `toml_edit` document (the GUI's Information tab).
- **`history.rs`:** versions of `plenka.toml` and `roll.toml` in the
  roll's `.plenka/history/<time>[ name]/` (`snapshot`, `list`, `load`):
  automatic ones (not taken when unchanged, the newest `KEEP` kept) and
  named ones (never pruned).
- **`xmp.rs`:** the XMP packet of each positive from `roll.toml` (tag 700
  in TIFF and DNG, APP1 in JPEG); standard properties, plus film and
  development in plenka's namespace.
- **`settings_file.rs`:** `plenka.toml`, the roll's settings: keys are
  `convert`'s long option names, parsed by the same clap parsers
  (`Layer` → tokens → `ConvertArgs`; `ConvertArgs::default()` is the
  same). Defaults < file < command line (`Layer::given`) < `[frames.N]`
  (`PER_FRAME` keys only), resolved into `RollFrame::args`. Two keys (with `film`) are
  not a `ConvertArgs` flag: `frame-size` (`FRAME_SIZE`, the roll's,
  into `ConvertArgs::frame_size`), as `scan-frames` takes `--frame-size`
  with the detection's. `save` writes over the file there (`to_toml_over`): its
  comments and its order kept.
- **`support.rs`:** the report for support (the GUI's "?" menu,
  `app/support.rs`): version, system, what the scanner says, the latest
  exchanges (`transport::log`: `device::transport` records every session in
  memory, long messages by their length only: never the image nor a
  firmware), the interface's lines; the home folder written `~`. Owners send
  it by the guide's `testing.md`, which has a line per untested model.
- **`perf.rs`:** timing: `perf::job(kind, frame)` and `perf::stage(name,
  pixels)` guards record on drop (a stage belongs to the job open on its
  thread; `Ctx::enter` carries it); kept in memory (`recent`, `running`)
  for the GUI's Performance window, printed with `PLENKA_TRACE`, appended
  as JSON lines to `write_to`'s folder (the GUI's `config_dir()/perf`,
  14 days; the CLI's `PLENKA_PERF`), summed up by `plenka dev perf`.
  Measured figures and findings: `docs/performance.md`. A new slow step
  gets a stage.
- **`progress.rs`:** work reports through `&dyn Report` (`Event`s,
  `cancelled()`), never `eprintln!`; the CLI passes `Stderr`, which prints
  what `plenka` always printed. Transfers are `Event::Transfer { got,
  total }` (bytes; `Stderr` rewrites one line). A cancelled job, scans
  included, ends with `Err(Cancelled)`; the CLI prints "Cancelled.".
- **`testutil.rs`:** `tmp_dir(name)`, a `TmpDir` removed when the test
  ends.

### `plenka-cli`: the `plenka` binary

- **`main.rs`:** clap commands and dispatch to `plenka-roll`.
- **`dev.rs`:** protocol tools under `plenka dev`.

### `plenka-gui`: the `plenka-gui` interface (eframe/egui 0.38)

- **`work.rs`:** the work off the interface thread, results as `Msg`
  through a channel (`ToApp`, a `Report` that wakes the window):
  `measure` (frames a few at a time, `measure_with_proxy`, a provisional
  preview on the frame's own analysis), `render` (the roll's analysis,
  sent first, then previews in parallel, those in view first; a newer
  generation stops it, mid-render too: `Stale`), `Viewer` (the frame
  view's thread: the frame loaded once, rendered at the zoom's size or
  full size, the latest request replacing one waiting and stopping the
  one under way: `Superseded`, checked between the steps of
  `convert::render` and `load_proxy`), `export` (`convert::export_roll`: checks, sends to the trash the recipes'
  folders that hold files, once asked (`App::replace_window`,
  `convert::export_folders`), then converts).
  `measure_workers` measures fewer frames at once for large scans;
  `main` leaves a core out of rayon's pool for the interface. With
  `PLENKA_TRACE` set, the time of each render goes to stderr. Its test
  runs them without a window. Each work runs in `guarded`: a panic is its
  error message, not a work that never ends.
- **`accel.rs`:** the graphics card for the screen (`plenka_filmscan::gpu`,
  feature `gpu`): its own device (not egui's), opened and warmed off the
  interface thread when first allowed (never under `cfg(test)`);
  `accel()` for `Stale` and `Superseded`; **Graphics acceleration**
  Auto/Off in the "?" menu (`Remembered::gpu_off`, `App::gpu_choice`),
  `PLENKA_GPU=0`; `state()` shown there and in the Performance window.
- **`app/`:** `mod.rs` (the `App`, `open`, the top bar; its state in
  parts: `saving`, `work`, `panel`, `recipes_window`), `messages.rs`
  (`Work`: generations, channel, `Viewer`, what is stale
  (`work::Which`: all the frames, or some); `measure`,
  `receive`, one method per message, `scanned`, `render_stale`;
  `recompute`, the top bar's **Recompute**: new scans added, every frame
  measured again; `places_changed`: frames gone, sorted or another roll's, what
  the work under way sends for the former places dropped (`Work::placed`); `stop_work`, the top bar's **Stop** and Escape on the
  light table: `stop_measuring` (frames left `Frame::stopped`, "not
  measured", taken by the next measuring), `stop_previews` (a generation
  counted done), `stop_view` (`Viewer::stop`); the Performance window stops
  one kind, `stop_kind`), `saving.rs` (`Saving`; automatic, `autosave` a second
  after the last change with the pointer released, also on `open` and
  eframe's `save` at exit),
  `perf.rs` (the Performance window, Ctrl+Shift+P or the "?" menu: jobs
  under way, the latest as bars of their stages, a table by stage; Keep
  statistics, remembered), `history.rs` (undo/redo of the saved texts, Ctrl+Z; the History menu:
  snapshots, restore through `apply`, which measures again only if a
  `REMEASURE` key changed), `keys.rs` (what the keys do,
  `App::shortcuts`; which key does what, where (`App::place`) is the table of
  `src/keymap.rs`, `Act` and its `Press`es, which `App::pressed`, the F1
  window, the hover texts (`keymap::hint`) and the tool buttons read; its test
  refuses two actions on one key in one place; letters by what the key bears,
  digits by its place, for AZERTY; a new key is a row there and its action
  here; `step_setting` moves the active setting; Ctrl+C/V are
  `Event::Copy`/`Event::Paste` text;
  `keys_in_front`, before all: a list, a question or a window (recipes,
  signatures, the report) in front takes the keys (`App::front`), Escape
  closes the window; a new window or question goes there),
  `quit.rs` (the window closed during a scan or an export: asked, the work
  stopped, then closed),
  `notice.rs` (`error`, `warning`: a tinted box with a "!" mark, for
  every error or warning shown in a panel); `App::fail` (mod.rs) for an
  error the report alone would hide: logged and shown in the banner under
  the top bar until **Dismiss**; the report (`App::log`) is a window
  (`report_window`), opened from the "?" menu, the banner or a failed
  export's link;
  `selection.rs` (`selected`, the active frame, and `also`, those selected
  with it: `selection()`; clicks as `Click`, the bar over the light table;
  `spread` gives the others what changed in the active frame's own
  settings, but `picture` and `angle`; a new action on a frame takes
  `selection()`), `delete.rs` (frames deleted after a `Modal`: `files::frame_files` sent
  to the system's trash by the `trash` crate, plain removal under
  `cfg(test)`; its `[frames.N]` dropped from both files
  (`RollFile::remove_frame`), a snapshot first; refused while
  `files_busy`; the generation bumped so work in flight, which knows frames
  by their index, is dropped);
  `settings_panel.rs` (its `points.rs` and `curves.rs`: the rows of the black
  and white points and of the curve; the roll's or the selected frame's settings,
  `Target`, which follows the view: `open_view` sets the frame,
  `close_view` the roll, V switches; `target_header`, the switch, amber
  with the panel while a frame is edited; `roll_line`, `frame_line` under it;
  `set_apart`: what makes a frame differ (a turn alone does not), `apart_text`
  in words, the tiles' `Icon::Sliders`; groups in folding
  `section`s (Advanced too) with a reset, rows of `lay_out`'s columns, a
  slider double-clicked resets, `roll_mark` under a frame's rail; `default_mark`, `auto_box`; each
  number's step in `Kind::Number`, for the keys and the wheel,
  `wheel_over`; `stepped_keys` for Alt+Left, Right), `export.rs` (the Export tab:
  names, `recipe_rows`: a box per recipe (the `export` key); `mark_rows`: the
  roll's signature and border (`Mark`), the files that have them (`files_with`),
  the frames that have their own, given by `mark_menus` (a frame's menu, the
  selection's bar while the tab is open); a list is as wide as the panel lets it, else a long name
  widens the panel for good; the contact sheet, where the
  files go, `export_button`, `ask_export`, always the whole
  roll; `ask_export_selection`: every frame given to `convert_roll`, those
  not selected without `outputs`, analysed but not rendered; no folder
  emptied, no contact sheet), `histogram.rs`
  (`Histogram` of a frame's preview, RGB and luminance, clipping; at the
  top of the side panel, the roll's mean when no frame is selected, F8
  hides it), `library.rs` (what the recipes', signatures' and borders' windows
  share: `Frame`, a modal of a fixed size, `card`, `columns`, `typed`: a name
  taken once its field is left, dropped with a thing removed; `Gone`: the last one removed, put back while the window is open), `recipes.rs` (the recipes' window: added, duplicated, removed,
  edited, saved to `App::recipes_path` on each change that does; the
  tests use the built-in recipes and save none), `borders.rs`
  (`Bordering`: the borders' window), `border.rs` (a border's rows, a recipe's
  ratio, the photograph beside them (`recipe_preview`, `dressed_preview`),
  and `Dress`, painted by the export's `Border::layout` around the frame
  view's picture, which `canvas` then fits as a whole; `keep_center`), `signature.rs`
  (`Signing`: the signatures' window with its live preview; the frames
  seen as `recipe_shown` writes them while the Export tab is open: `paint_tile`,
  `border_shown`, `paint_signature`, a layer by the export's code
  over the render, drawn anew only when its key changes; `dressing_recipes`, those that give
  something, alike ones once; `name_changed`, the roll follows a new name;
  `Frame::light` for the automatic color),
  `start.rs` (no roll open: the recent rolls and their covers, the first
  frame's preview written to `.plenka/cover.tiff` when the roll closes),
  `views.rs` (`FrameView`:
  light table, frame and scan views), `information.rs` (`Info`),
  `tests/`.
  The light table, the roll's and the selected frame's
  settings (edited as `SettingsFile` tables, resolved on every change),
  saved to `plenka.toml`, export. `settings_panel::CONTROLS` lists every
  convert option with a control (kind, group, film it shows for); a new
  option gets a line there (`every_control_is_a_setting` checks the
  keys). Settings the measurement depends on (`REMEASURE`: crop, deskew,
  ice, black, film, ratio, picture) measure the frames again
  (`App::measure`, a `round` drops older results) once the pointer is
  released; for `RECROP` keys alone (crop, ratio, picture: `Work::recrop`)
  with their `Known` lean and borders, the frames shown meanwhile
  (`Frame::remeasuring`). The export uses the frames' measurements when
  current. The `Viewer` keeps its last frames loaded (`KeptFrames`, a
  quarter of the memory free; `Kept::holds`: same scan, mask and lean). A frame's `dirt` (its
  infrared measure, or the export's specks) marks it dusty. The frame view (`frame_view`):
  `App::detail_wanted` asks the `Viewer` for the selected frame on the
  newest analysis, reduced to what the zoom needs (`screen_edge`) or at
  full size once the pointer is released (only the tiles around what is
  seen, `FrameView::seen`, `work::tiles_seen`, `render_parts`; a partial
  `DetailView` has `have`, drawn over `under`, tiles added as it is moved),
  in 2048 px tiles and halved
  levels (egui-wgpu makes no mipmaps: a large texture drawn small
  aliases), sent to the graphics card `UPLOAD_PER_FRAME` bytes a frame,
  coarsest first (`FrameView::uploading`), shown once all are there;
  while it is open, the other frames' previews are deferred until it has
  its render (`view_idle`), then rendered on the same generation (the
  frame's render stays good); the filmstrip (`filmstrip`, views.rs, a
  bottom panel while the view is open) shows them, its tiles drawn and
  menued as the light table's (`App::tile`, `frame_action`); the scan view draws
  `Proxy::whole` with `Proxy::picture`, the outline edited into the
  frame's `picture` (`--picture`, mm; `crop_loaded` cuts to it first).
  Black and white points (`Kind::Point`: auto, unticked keeps the
  analysis' ends, densities, **Pick**): the pipette (`views::Pick`,
  `start_pick`, `pick_at`) opens the frame view, a click turned back through
  the `Orient` reads `Proxy::sample` (0.3 mm) on the frame's proxy, made
  densities by `density_of`; a slider (their mean) moves every channel
  alike (`shifted`), also by the wheel and the keys (`step_setting`).
  The curve (`Kind::Curve`, `app/curve.rs`): points added, dragged,
  removed on a graph over the frame's preview histogram
  (`Frame::histogram`; the roll's: their mean); folded until **Graph** (`curves::graph_button`); above it the Preset list
  (`curve_presets`: `curve::NAMES`, then `App::curves`), Save…, Remove
  (`save_curves` to `App::curves_path`; none in the tests).
  Cropping (`app/crop.rs`, `CropTool`): one tool for the Negative view
  and the positive (`cropping`, C: `ViewRequest::whole` renders the whole
  scan, `DetailView::whole`): the picture kept in mm of the straightened
  scan, shown through the render's `Orient` (`to_shown`/`to_scan`), the
  outline held to the ratio (`rects::resized_keeping`), a guide drawn
  (`Overlay`: thirds, golden ratio, `spiral_points`, diagonals, grid; O,
  Shift+O; remembered); the picture turned (`--angle`, always the frame's,
  `App::set_angle`) by a drag outside the outline (`Gesture::Turn`) or a
  level line (`Gesture::Level`, `level_angle`; the Level button or
  Ctrl+drag): the whole render is unturned and drawn turned on the screen
  (`paint_detail`'s `turn`, `crop::paint_turned`), the outline fitted live
  (`CropState::picture_at`); the crop's panel (`crop_panel`, in the side panel in place of the
  settings, over them in the Negative view: ratio list of film
  formats and `RATIOS`, custom W:H, for the roll or this frame, Turn, Angle,
  Level, Guide, Reset crop, which drops the angle too).
  Its **Perspective** section (`perspective_rows`): sliders as the picture is
  shown (`tilts_shown`, `stretch_shown`; the file has the scan's axes), Auto
  and Verticals (`put_upright`, on the preview, written as numbers), Lines (P,
  `edit_lines`, a place of its own in the keymap, `LINES`: Delete is theirs,
  not the frames'). They are kept in the frame's `perspective-lines`
  (`PERSPECTIVE_LINES`, not a flag, never read by the rendering). The image is
  bent on the screen by a mesh (`Bend`, `paint_bent`).
  The pictures' background (`views::Backdrop`: middle gray, sRGB 119, by
  default; black, white; F9, the top bar's squares; remembered): a mat
  around the pictures only, the rest is the theme's: `canvas`'s `mat`
  (`rects::mat_margin` of air around the image), the ring's tiles, the
  light table's and filmstrip's cells (`Backdrop::cell`).
  Masks (M, `app/zones.rs`, `ZoneTool` in `FrameView::zones`; `masking()`):
  the side panel then shows `zones_panel` for the settings, `zone_keys` replaces
  `setting_keys` (Delete is the mask's). `Shown` leads from the screen to mm of
  the scan (picture, angle, `Orient`; checked against `Loaded::place`);
  `OnPicture::grabs` tells `canvas` which drags are the tool's; `drawn` and
  `dragged` are pure. The tint (`paint_tint`) is `Zone::weights` in a texture,
  made again only when the area changes. Always the active frame's `zone`
  (`set_zones`), a `save()` around each gesture: a step for undo. Copied as
  `masks = […]`, placed from the picture's center as it is shown
  (`Shown::lifted`, `laid`: a frame turned otherwise has it at the same place).
  The brush (`painting`, `paint_strokes`): in hand until Escape, on the chosen
  mask or a new one; Escape goes through `put_zone_down` (a shape under way is
  dropped, a stroke kept), `put_down` ends every gesture; the path simplified (`zone::simplified`), refused past
  `MAX_POINTS` (the settings would no longer parse); `Zoom::keep_clicks`: no
  double-click zoom meanwhile; the area tinted while in hand (O: `bare`).
  A render is drawn over its `work::Span` (what it covers of the picture, from
  `Proxy::covered`), and the bar shows nothing that comes and goes with the
  renders (`rendering_mark`, over the picture): else the image jumps at each
  change (`the_image_stays_still_while_painting`, `the_bar_keeps_its_height…`).
  Retouching (S, `app/retouch.rs`, `RetouchTool`; `retouching()`): built as
  the masks, `retouch_panel` and `retouch_keys`; always the active frame's
  `retouch` (`ALONE`, `NOT_COPIED`). A stroke is laid when the button is
  released, its source searched on the scan the `Viewer` has at full size
  (`Viewer::loaded`, a `Weak` to it), else on the preview. A tool taken up
  leaves the others: `leave_tools`.
  Compare (A; held, `FrameView::peek`): `FrameView::before`, what the view showed (`on_screen`:
  the render, or the preview) when the first change came (`keep_before`,
  from `App::changed`), drawn left of a split you drag; textures shared,
  nothing rendered again (each render carries its `work::Orient`, mirror
  and quarter turns: the before is drawn turned to the after's); cleared on another frame or when the view closes.
  Ring (G, `ring.rs`): the frame's preview among variants (`App::ring_mode`:
  always the tone on B&W, `is_bw`; `Ring::mode` is the one chosen on color), `Mode::Color`
  (six of `balance`, `ring::moved`, a step in stops made luminance-neutral)
  or `Mode::Tone` (eight of exposure and contrast, `TONES`, around
  `App::number`'s values), rendered from its `Proxy` by `work::ring`
  (`Msg::RingTile`, a newer key stops it); a click writes each key it
  changes, the roll's, or the frame's (`Target::Frame`, or the frame has
  its own; the roll's moves by the variant's step).
  eframe's storage keeps `Remembered`: recent rolls (the Recent menu),
  the scan's `Choices`, the background, the crop's guide, the language and
  the theme (`theme_toggle`, a
  painted sun or moon; the "?" menu also has the system's). Started without a folder, it shows the Scan
  screen.
  The Information tab edits `roll.toml` through `roll::RollFile`
  (`toml_edit`: comments, order and untouched values kept).
- **`scan.rs`:** the Scan screen (`controls`: four steps, `step` the one to do
  now, alone in the accent): `work::scan_preview` then
  `work::scan_frames` (both on `scanning::preview`/`scan_batch`) into
  the roll open (`set_folder`, from `App::open`: no folder of its own; a
  batch under way keeps its `running` prefix) through an `Opener` (`work::usb_scanner`, or a scripted scanner in the tests:
  `a_roll_scanned_from_the_interface`); areas edited by hand in mm; the
  holder's black level and the format written to `plenka.toml`. Each
  frame is sent as written (`Msg::FrameScanned`): a batch's first opens
  the roll (an open roll takes the keys in memory, not reopened), the
  others join it (`App::add_frame`, measured alone), so previews are
  converted while the scan goes on (`frames_join_the_roll_as_they_are_scanned`).
- **`look.rs`:** the colors and sizes of both themes (`set`): grays for what is
  chosen, amber (`accent`, `own`) only for the main action, the active frame and
  a frame's own settings; `over`: the colors laid on pictures; `TIGHT`, `GAP`,
  `WIDE`, `CORNER`, `TEXT`, `SMALL`: no other sizes. Its tests hold the contrasts
  (4.5:1 text, 3:1 what is used): a new color goes there with its check.
- **`icons.rs`:** the painted icons (`Icon`) and their `button`, named on hover.
- **`widgets.rs`:** painted pieces the panels share: `segmented`
  choices, `tool_band`, `focus_ring`, `section_header`, `heading`, `checkbox` (never
  `ui.checkbox`: outlined),
  `primary_button`, `accent`.
- **`rects.rs`:** `canvas` (zoom and pan of an image; a main-button drag
  it `grabs` is left to the caller) and `Editor` (rectangles in mm moved,
  resized, drawn), shared by the Scan screen and the scan view; the
  geometry (`moved`, `resized`, `drawn`, `clamp`) is in pure, tested
  functions.
- kittest checks that every widget has an accessible name: label sliders
  and combo boxes with `labelled_by`. Its label queries skip a widget
  that labels another (a frame's own checkbox): find it with
  `By::new().label(..).include_labels()`.
- **Translation** (`i18n.rs`): every text shown goes through `tr!("English
  {}", v)` (a literal) or `i18n::t` (a table's text, listed in that
  module's `texts()`); the English is the key of its line in
  `plenka-gui/i18n/fr.toml`. `every_text_has_its_french` reads the
  sources: a text added or changed needs its French, and a French line
  no longer used fails too. Never translate what is written to
  `plenka.toml`/`roll.toml` (keys, values such as "auto") nor the report's
  lines. The tests run in English (`i18n::system` gives English under
  `cfg(test)`); `shots` takes each picture in both languages.
- Text drawn must be in egui's fonts (no "↺", no arrows "←↑", no "−": a
  test panics on a missing glyph; hover texts are not drawn in tests, so
  check those by eye).
- **Keys:** a slider gives the keyboard back after a drag
  (`pointer_slider`), else egui gives it the arrows. `canvas` (rects.rs)
  takes + - F 1 and Space+drag itself.
- **Tests:** `app/tests/`, a file by theme (`crop`, `export`, `keys`…), what
  they share in its `mod.rs`. `egui_kittest` runs the app without a window (`settle`
  steps it until the work is done). `a_frame_gets_its_own_exposure`
  clicks through the settings. `shots` (ignored) renders the window with
  wgpu to `target/plenka-gui-shots/{en,fr}/*.png`, without a compositor. It uses
  the roll in `PLENKA_GUI_ROLL`, else a synthetic one:
  `PLENKA_GUI_ROLL=dir cargo test --release -p plenka-gui shots -- --ignored`.
  `perspective_shot` (ignored) makes the guide's picture of the perspective
  (`book/PHOTOS.md`). Look at these PNGs after a change to the interface.
- **Sliders** go through `slider()` (`SliderClamping::Edits`). egui's
  default rounds a value to the step when it is drawn, which counts as a
  change and would write a setting nobody set.
- **Logo:** `assets/logo.svg`; `plenka-gui/assets/logo-256.png` (the window icon,
  `main.rs`), `book/theme/favicon.{svg,png}` and the books'
  `images/logo.svg` are made from it (`magick -background none`).
- On a locked screen the compositor stops asking for frames: the window
  then does not repaint, which is not a bug.

### Data conventions

- **Raw scans:** linear 16-bit TIFFs of transmission. Color negatives
  use film type "negative", which is per-channel exposure in the
  scanner. B&W uses raw transmission.
- **Infrared:** `<name>-ir.tiff` next to a scan is its infrared pass.
  `convert` finds it by name.
- **Positives:** carry an sRGB or gray ICC profile.

## V850 facts that are easy to get wrong

- **Focus:** `ESC p` is ACKed but ignored. Focus follows the area:
  `--source holder` (area 1) is set for the holders, `--source glass`
  (area 2) for film on the glass.
- **VueScan gets no extra exposure:** its "analog gain" and
  `RGBExposure` are `ESC z` gamma-table slopes, a digital gain.
  `docs/vuescan.md` has the measurements.
- **Gamma tables persist:** the scanner keeps the last `ESC z` tables,
  even through `ESC @`; Epson Scan leaves inverted ones. `scan_image`
  sends master, R, G, B tables and the identity `ESC m` every time
  (`docs/epsonscan.md`).
- **Holder black levels:** about 0.0006–0.0008 for the 120 holder and
  0.0002 for the 35 mm holder. `scan-frames` measures it on the preview.
- **Infrared and B&W:** silver B&W film blocks infrared, so `--ice` is
  refused there; use `--dust`.

## Sample scans (`captures/`)

`captures/` holds about 9 GB of reference scans (film rolls, protocol
tests, VueScan comparisons). Only the READMEs, `filetable.py`,
`usbseq.py` and `SHA256SUMS` are versioned.
- Each folder's README gives the film, holder slot, frame areas, black
  level, the commit and command (escil, plenka's former name, in the
  older ones), and the findings. Use these rolls
  to check rendering changes.
- New samples go in a dated folder with a README in the same style. Then
  run `python3 -I captures/filetable.py` and regenerate `SHA256SUMS`.
  Add the roll's preview and its detected areas (once checked by eye) to
  `ROLLS` in `scanning/tests.rs`.
- **Regression check:** convert a roll before and after a change. A
  refactor must give byte-identical outputs (compare checksums). The
  golden test `rendering_is_unchanged` (`convert/tests.rs`) checks the same on
  a synthetic roll; update its hashes only for an intended rendering
  change, after checking it on these rolls. The hashes are checked on
  Linux only: macOS and Windows maths libraries differ in the last bit.
- **Untrusted input:** a roll's folder and the scanner's answers may be wrong:
  sizes read from them are checked before allocating (`tiff::parse_within`,
  `esci::job::check_size`), text goes to the terminal through
  `progress::printable`; the `damaged_*` tests change bytes by a fixed seed.
- **Release:** a tag `v*`, the workspace's version, runs `ci.yml` first;
  the archives hold `THIRD-PARTY.txt` (`licenses/third-party.py`).
- **Workflows:** actions pinned to commit SHAs (dependabot proposes updates);
  `release.yml` uses no cache, and publishes `SHA256SUMS` and an attestation.
- **Audit** (`.github/workflows/audit.yml`, `deny.toml`): `cargo deny check
  advisories` (RustSec) when the dependencies change and every Monday.
- **macOS application** (`macos/`): `bundle.sh` makes `plenka.app`
  (`plenka-gui`, ad hoc signature, Apple Silicon only) in a `.dmg`, run by
  `release.yml`; on a branch, the workflow only builds it, to check it.
  `plenka.icns` is made from the logo with the margin of macOS icons:
  `magick -background none -density 384 assets/logo.svg -resize 824x824
  -gravity center -extent 1024x1024 -depth 8 PNG32:icon.png`, then Pillow's
  `Image.open("icon.png").save("macos/plenka.icns")`.
- **Nightly:** `gh workflow run release.yml` on main replaces the public
  `nightly` prerelease (`plenka_roll::VERSION` then has the commit).
- **CI** (`.github/workflows/ci.yml`): build and tests on Linux, macOS
  and Windows, clippy on Linux (the GUI without `gpu` too), a check with the
  oldest Rust allowed (`rust-version`), coverage (cargo-llvm-cov: summary on the
  run's page, HTML report as its artifact, `--fail-under-lines 95`; raise
  the floor and the README's badge together) and `cargo package --workspace`.
  Measure as CI does: `cargo llvm-cov clean --workspace` first (old
  profiles inflate the count), then `RAYON_NUM_THREADS=1 cargo llvm-cov
  nextest --workspace --no-report` (threads sharing the counters made it up
  to 60 times slower) and `cargo llvm-cov report`, in a worktree without `captures/` (CI
  has none: the sample-roll tests skip there).
- **Detection check:** `detection_on_the_sample_rolls_is_unchanged`
  (`scanning/tests.rs`) runs frame detection on each roll's preview and
  compares with the areas in its README. Where `captures/` is absent it
  skips the rolls and passes.

## Repository rules

- **License headers:** every `.rs` file starts with
  `// SPDX-License-Identifier: LGPL-2.1-or-later` and
  `// Copyright (C) 2026 mathgl67`; code ported from Epson Scan 2 adds a
  line crediting SEIKO EPSON. A new file gets the same.
- **crates.io:** the five crates publish together (one workspace
  version; path dependencies carry `version`). Each crate has a `COPYING`
  symlink and a README (the binaries use the root one). CI runs
  `cargo package --workspace`; files read with `include_bytes!` must be
  inside their crate. Publish in dependency order: `plenka-filmscan`,
  `plenka-drivers`, `plenka-roll`, `plenka-cli`, `plenka-gui`. All are named
  `plenka-*` (`filmscan` and `plenka`, 0.2.0 on crates.io, were renamed
  after it; `plenka-epson`, 0.3.0, became `plenka-drivers`).

- **Commits:** `git commit --no-gpg-sign` (the user's rule). Keep the
  co-author trailer.
- **Staging:** stage files by name, never `git add -A`. Large scan
  outputs (`out.tiff`, captures) must not be committed.
- **Docs:** user-facing options and the interface are documented in the
  user guide, `book/` (mdbook 0.5, published to GitHub Pages by
  `.github/workflows/book.yml`; `book/build.sh` builds it into
  `book/site/`; `book/versions.sh`, what is published: the latest release's at
  the root, `main`'s under `dev/`, the earlier ones by number). `book/en/src` and `book/fr/src` have the same files and
  are kept in step: a change goes in both; the French names the buttons as
  `plenka-gui/i18n/fr.toml` does. It is laid out by what the reader wants:
  getting started, how-to pages (one task each, the interface first, then
  the command line), understanding (`conversion`, `infrared`,
  `performance`), reference (screens, commands, files), help. A fact has
  one page, the others link to it; a section moved gets a line in
  `[output.html.redirect]` of both `book.toml` (accents percent-encoded).
- **The guide's pictures** (`book/*/src/images/*.webp`, the same names in
  both languages) are the user's photographs, all rights reserved
  (`book/PHOTOS.md`: which, and how they are made). Never a picture with a
  person in it, however small (look at 100%), nor any from
  `captures/film/jmk`. Screenshots come from the `shots` test, on a copy of
  a roll: `PLENKA_GUI_ROLL`, `PLENKA_GUI_PREVIEW`. `README.md`
  stays short (overview, install, a link to the guide). Protocol findings
  go in `docs/`.
