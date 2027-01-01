# `plenka-filmscan`: processing, no hardware

The rules, the commands and the scans to check against are in the
repository's `CLAUDE.md`.

- **`frames`:** strip and frame detection on a 100 dpi linear preview.
  With `Options::frame_size` (`--frame-size`, `FRAME_SIZES`),
  `fit_pitch` splits touching frames and adds blank ones, sheets are
  one frame; without it, `measured_pitch` (≥3 frames of one length on a
  strip) gives the pitch for the same. `Detection::fits` says how each
  frame came (`Found`, `Split`, `Blank`). Strips are looked for down the
  holder; where those are all wider than long, across it, on the preview
  transposed (`detect`; sheets excepted).
- **`crop`:** the picture in a frame scan (`--crop auto`): the picture's
  edge against clear film (`deskew::sides`; the bare light of perforations dimmed,
  which would hide that edge; searched `FURTHER_MM` further only where none is near: further in,
  the picture's own lines look like it) where found, else border lines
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
  centre, cut by `cut_turned` (`bilinear`; 0° is `crop_plane`,
  outputs unchanged) after the deskew, shrunk by `fit_turned` /
  `turned_fit_scale` until no corner is outside the placed picture (auto)
  or the scan (by hand). One `convert::cut_rect` serves `crop_loaded` and
  `Proxy::picture`; `Proxy::frame_turned`, `Proxy::cut`, `Proxy::sample`
  take the angle. `Known` and the proxy stay straight: an angle is a
  `RECROP` key in the GUI.
- **`bilinear`:** the deskew's straightening and `--angle`'s turn: a frame's
  planes read together (`resampled`), by runs of neighbors.
- **`samples`:** 8 and 16-bit samples to planes and back, for the files and
  the screen: no `f32::round` in a loop (a call on SSE2).
- **`filter`:** `guided_until` works a row at a time (`guided_rows`); its
  values do not depend on how the rows are shared between threads.
- **Measuring a kernel:** `speed.rs` (`kernel_speed`), on one thread too; a
  hot laptop runs at half its speed: old and new in turn, from a cool one.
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
    points around the roll's, measured against the median frame.
  - `Collector::exposure_on` (`--frame-exposure`): a frame's automatic
    exposure metered on the roll's analysis; `AnalysisCache::around`
    (plenka-roll) mixes it with the roll's, `settings::FRAME_EXPOSURE` is the
    default. The base, contrasts and balance stay the roll's: measured on one
    frame, they are often wrong.
  - Black and white points by hand (`--black-point`, `--white-point`,
    `BwParams::black_point`/`white_point`; `auto` by default, r,g,b for
    color): densities above the base (after the restoration's curves)
    replacing the measured ends in `analyze` before the gammas and
    `midtone_gammas`; a white point set with auto exposure makes it 0;
    `adapt` leaves them. A frame's own: `convert::frame_analysis`
    swaps its ends, the roll's gammas kept.
    `Analysis::density_of` gives the GUI's pipette the density of a pixel;
    `gray_balance`, the balance that makes a color gray (its scene values by
    `scene_of`, through the slides' matrix: `Proxy::scene_of`).
  - `Tone::shadows`, `highlights` (`--balance-shadows`, `--balance-highlights`):
    `tint`, a curve per channel on its own value (`tint_row`), in every render,
    DNG included; bounded by `MOST_TINT` so that it keeps growing; at 0, nothing
    is worked out.
  - Slides (`BwParams::positive`, from `ConvertArgs::film`, key `film` of
    plenka.toml): no inversion, only a roll exposure (`slide_stops`);
    `SLIDE_DEFAULTS` (settings_file.rs) replace some defaults; crop and
    deskew look for dark film around the picture (`Film::Positive`). The
    scanner's colors to linear sRGB by `color::slide_matrix`, by the name in
    the scan (`Loaded::colors`), applied in `Steps` (`--slide-color`), DNG
    included: `docs/slide-colors.md`; the exposure is measured through it
    (`Collector::set_colors`, `BwParams::slide_color`). No matrix for the V600 and Plustek.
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
  OptiScan's second look (a small dark spot in every color, confirmed by a
  pale one in the infrared) was tried on 2027-01-01 and left out: on eight
  sample rolls it adds under 1% to the marks, or a quarter to a half of false
  ones with looser thresholds (told by laying the infrared 40 pixels aside).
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
- **`print`:** exposure and contrast in a darkroom's terms, for the interface's
  Print tool, variants and masks: `Print` turns stops under the enlarger (`stop`: over the
  film's gamma, and local tone's part given back) and grades (`GRADES`, ISO R by
  `range`) into settings, and back. A grade moves the exposure too (`held`), to
  keep the tone of density `LIGHT` where it was: the contrast turns around middle
  gray. `tone::before_local` undoes local tone on a large area, its limit
  included: change it with `local_gain`. On real rolls: the ignored
  `grades_of_a_roll` (convert/tests.rs in `plenka-roll`; prints in
  `target/print-check`).
- **`tone`:** `--local`: gain map from a fast guided filter of log
  luminance (base towards grey, detail kept), then `--highlights` and
  `--shadows` (`lights_gain_until`: the same base, its light or its dark end
  alone moved; `by_area` is what both share), then `--clarity`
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
- **`toning`:** `--toning`: a gray positive made R, G, B by a table, each level's gray given
  a color in Oklab at its luminance (`Toning::of`: the shadows' tint to the highlights', none
  at black and white); the render's last step, after the sharpening, on one channel only.
- **`zone`:** masks (`--zone`, repeated; `Zone::parse`/`text`, checked and
  bounded: `MAX_ZONES`, `MAX_POINTS`): a `Shape` (gradient, circle, brush),
  strokes that add or erase (weight by the distance to the path, `invert`
  only the shape's: `turned_over` for the whole mask) and settings, their
  weights summed in stops row by row (no plane per mask; `Drawn::row` returns
  the columns outside of which they are 0, the rest is skipped; `quick`'s
  `cbrt` and `log2`, vectorized); shapes adapted from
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
  (`Loaded::film`: a crop does not move it); `tones` (`Tones`): these weights
  times a slope on the scan's tone, its grain smoothed (`Analysis::tone_fn`:
  neither exposure nor balance move it); both (`Zone::fitted`) kept in the `StageCache`; `Laid` is a mask with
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
  Tried against it on 2027-01-01, in numpy, and left out: a 16 x 16 block
  transform (the grain's spectrum read on the quiet blocks, as Digital GEM
  does). At its best strength, grain laid over a known picture: +0.1 to 0.4 dB
  on HP5 and Ultramax, +0.4 to 1.3 dB on Portra 400; no clear gain to the eye.
- **`overlay`:** a mark (mask, or picture with its colors) laid over an
  encoded positive: `Place` (anchor, margins, angle, opacity, shadow, tile),
  `Stamp::draw` into the planes (export) and `Stamp::layer` for the screen,
  by the same `cover`.
- **`align`:** `slipped`, by how many lines the dust of an infrared image is off
  its picture's (the FS4000's holder, moved between the two passes).
- **`frames::panoramic`:** after `frames::windows`, one frame where a picture 55 to
  69 mm long goes over two windows (`Opening`), or as `--frame-size xpan` says.
- **`join`:** `lay`, how a piece of a picture lies over the one before, from what both
  show (patches compared, a shift that changes across the width: `Lay`).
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
  values; reduced copies are written last (`convert::write_outputs`).
- **`sharpen`:** `--sharpen`: unsharp mask on the encoded luminance,
  radius in µm on the film, soft threshold; not on DNG.
- **`demosaic`:** a camera's Bayer mosaic made a picture (Hamilton-Adams, both
  directions weighted: a hard choice draws mazes in the grain); channels balanced by the
  caller first. RCD and AHD codes at hand are GPL: not ported.
  `demosaic/xtrans.rs`: Fujifilm's, our own method: green by the least-error weights of the
  7 x 7 pixels around, for four directions, each counting by how well it foretells the known
  pixels; then red and blue by their differences to it. Both by rows, in `versions!`; an
  X-Trans' weights are laid out by eight neighbors (`Side`), 2.7 times faster than a pixel at a
  time: 0.16 s for 26 million pixels, a Bayer's 24 million in 0.03 s (`speed`).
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
  without transposing (min/max too, `down_rows`). `tone::local_gain` keeps its own guided
  fit (not byte-identical to `guided`).
- **`quick`:** `exp2`, `log2`, `cbrt` as polynomials (about 1e-6), for
  vectorized loops: the vignette, the masks, the balance of the shadows and
  highlights (`negative::tint_row`).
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
