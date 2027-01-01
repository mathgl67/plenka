# Performance

Where the time goes, measured with `PLENKA_PERF=dir plenka convert …` and
`plenka dev perf dir` (the stages are `plenka_roll::perf`'s; the interface
keeps the same records, see its Performance window). Times are medians per
frame, on the development machine (20 cores, 31 GiB) unless said.

## Baseline, 2026-12-20 (commit 5ca417e)

### 135 color, 6 frames with infrared (`2026-12-15-portra-160-135`, 3343 x 2250, 7.5 Mpx)

`convert` with `--grain 0.5 --color-noise 0.5 --sharpen 0.5 --clarity 0.3
--deblur 6 --saturation 0.2 --curve strong-contrast --format dng --extra
jpeg:1200`: 16.9 s wall, 1.7 GB peak. With the defaults (TIFF): 8.0 s.

| Pass | Stage | ms | ms/Mpx |
|---|---|---:|---:|
| measure | read (TIFF, Deflate) | 35 | |
| measure | ice-detect | 271 | 29 |
| measure | ice-repair | 44 | 4.7 |
| measure | deskew | 31 | 3.3 |
| measure | straighten | 46 | 5.0 |
| measure | borders | 35 | 3.7 |
| measure | sides (orientation) | 52 | 6.9 |
| measure | whole frame | 578 | |
| roll | analysis (6 frames) | 572 | |
| export | deskew, borders again | 71 | |
| export | deblur | 1106 | 147 |
| export | grain (with color noise) | 358 | 48 |
| export | color (contrast…encode) | 85 | 11 |
| export | write-jpeg (with its Lanczos reduction) | 274 | 37 |
| export | whole frame | 2263 | 302 |

### 4x5 B&W, one sheet (`2026-12-14-bw_4x5-01`, 11233 x 8835, 99 Mpx)

`convert` with the defaults: 21.3 s wall, 2.1 GB peak (run under a 3.8 GB
memory cap).

| Stage | ms | ms/Mpx |
|---|---:|---:|
| read | 174 | |
| deskew | 9526 | 96 |
| borders | 9656 | 97 |
| scene, local tone, color | 686 | 7 |
| sharpen | 420 | 4.2 |
| write-tiff | 548 | 5.5 |
| whole frame | 21326 | 215 |

## What this shows

- The deskew and the borders both search the scan's edges
  (`deskew::sides`): on a straight frame they find the same thing, twice.
  On grainy 4x5 that is 19 of the 21 s.
- The interface measures each frame (deskew, borders), then measures them
  again when the frame view opens (`load_proxy`) and again twice when it
  exports (`convert_roll`'s analysis pass, then its render pass): a 4x5
  sheet costs about 20 s each time.
- Of the rendering, `--deblur` (Richardson-Lucy) and `--grain` are the
  slow stages; the reduced copies' Lanczos resize is next.

## Step 1: what is known is not searched again (byte-identical outputs)

- `deskew::sides` is searched once: `deskew::skew_of` gives the lean,
  `crop::borders_with` takes the same sides for the borders when the frame
  is not turned.
- `Known` (`Measured::known`: lean, borders, sharpness) is given back to
  the loads that follow a measuring: the frame view's (`load_proxy`), the
  export's render pass, a frame measured again after a crop, ratio or
  picture change (`RECROP` in the GUI; the frame stays shown meanwhile).
- The interface exports on its own measurements (`convert_roll_measured`):
  no analysis pass.
- The frame view keeps its last frames loaded (`KeptFrames`, a quarter of
  the memory free); the measuring takes as many frames at once as three
  quarters of the memory free allow.

| | before | after |
|---|---:|---:|
| 4x5 sheet, `convert` (one frame) | 21.3 s | 11.6 s |
| 4x5 sheet, frame view opened in the interface (load) | ~19 s | ~0.3 s |
| 4x5 sheet, its crop changed in the interface (measured again) | ~19 s | ~1 s |
| 135 roll of 6, export pass per frame | 2.26 s | 2.16 s |

The deskew's line search itself (9.4 s on the grainy sheet, 95 ms/Mpx) is
unchanged.

## Step 2: a stop acts within the step

The slow operations of `plenka-filmscan` take a `Stop` (`stop.rs`) and ask
it between bands, passes and iterations (`deskew::sides_until`,
`ice::defect_mask_until`, `deblur_until`, `tone::local_gain_until`,
`clarity_gain_until`, `grain::reduce_until` and the guided filter's box
passes, `sharpen::unsharp_until` and its blur passes). `plenka-roll` gives
the report's (`Report::halt`, `progress::stop_of`); the command line's never
stops, so its outputs are unchanged (sha256 of the 135 roll, both sets of
settings). Measured by the ignored `stop_latency` (convert/tests.rs), the
time from the stop to the return:

| | before | after |
|---|---:|---:|
| 4x5 sheet (99 Mpx), measuring (deskew…) | up to ~10 s (end of the deskew) | 50–330 ms |
| 4x5 sheet, render with deblur, grain, clarity, sharpen | up to ~3 s (end of a step) | 130–380 ms |
| 135 frame (7.5 Mpx), same render | up to ~1 s | 15–30 ms |

What is left on the 4x5 is a single pass over 99 Mpx (a box filter, a
blur, the deblur's range limits, the straightening): rows would have to
ask too.

## Step 3: the render's steps kept (byte-identical)

`convert::render_cached` keeps a frame's render steps in a `StageCache`:
the deblurred scan, the scene after local tone and clarity, the encoded
positive (dust removed), the positive after the grain; each under a key,
the hash of what it depends on. The frame view's frame in front has one
(a quarter of the memory free), so a setting moved starts from the step
before it. `render` (the export, the command line) keeps nothing.
Measured by the ignored `stage_cache_timing` (convert/tests.rs), full size:

| Change | 135 frame (deblur, clarity, grain, sharpen) | 4x5 sheet (clarity, grain, sharpen) |
|---|---:|---:|
| none (first render) | 2.03 s → 2.24 s | 4.64 s → 4.70 s |
| sharpening | 2.13 s → 0.08 s | 4.20 s → 0.58 s |
| grain | 2.17 s → 0.61 s | 4.17 s → 3.09 s |
| contrast, curve, colors | 2.21 s → 0.69 s | 4.28 s → 3.44 s |
| exposure, balance (from the deblurred scan) | 2.23 s → 0.92 s | (no deblur) 4.28 s |

The first render pays the copies kept (about 10%). On the 4x5 the grain
reduction (its guided filter over 99 Mpx, about 2.5 s) is what is left.

## Step 4: only what is seen, at full size

The frame view at full size asks for the 2048 px tiles it sees (and half a
tile around: `work::tiles_seen`), then those it is moved to; they are drawn
over the reduced render shown before (`DetailView::under`). The viewer
renders the steps to the encoded positive over the whole frame (kept, step
3), then the grain reduction and the sharpening on each tile alone, with
the pixels around it they read (`convert::render_parts`,
`grain::reach`, `sharpen::reach`), the grain profile measured once over the
whole frame (`grain::profile_of`, kept). `a_part_renders_as_the_whole_frame_does`
checks each part against the whole render, turned and mirrored.

For that the guided filter's box means (the grain and color noise
reduction) sum each window (`filter::window_row`) instead of running
sums, whose rounding depends on where a row starts: a one-time change of
the grain and color noise reduction's last bit (at most 1/65535 on a
16-bit TIFF, a few pixels of a frame; 8-bit outputs unchanged on the
sample roll). The other steps' outputs are unchanged.

4x5 sheet (clarity, grain, sharpen), the four tiles seen against the whole
frame, the earlier steps kept: grain 3.4 s → 1.1 s, sharpening 0.59 s →
0.32 s; the first render 4.9 s → 2.8 s.

## Step 5: the graphics card, for the screen

`plenka_filmscan::gpu` (cargo feature `gpu`, on in `plenka-gui` by
default): the guided filter (grain, color noise), the blur (sharpening)
and Richardson-Lucy (deblur) as WGSL compute kernels through wgpu
(Vulkan, Metal, DirectX 12), within the downlevel limits (4 storage
buffers a stage; a frame goes in bands of rows of at most 8 Mpx, each with
the rows its filter reads around it). A `Stop` carries the `Accel` that
the filters use when given one (`Stop::with`, `Report::accel`); only the
screen's reports give one (the frame view, the previews), never the export
or the command line, whose outputs stay byte-identical. Under 1 Mpx
(`ACCEL_MIN_PIXELS`) the processor is faster than the transfers.

The interface opens its own device (not egui's, which may be OpenGL with
no room for storage buffers, and whose errors would take the window down),
off the interface thread, and warms the kernels up (`Gpu::warm`). A
software adapter (llvmpipe) is refused; an error in a filter gives None
and the processor's filter runs. Setting: **Graphics acceleration**
Auto/Off in the gear's menu (`accel.rs`), `PLENKA_GPU=0`.

`gpu_matches_cpu`: largest difference from the processor's values about
2e-6 for the guided filter, 2e-7 to 8e-7 for the others (tolerance 1/1023;
one 16-bit level is 1.5e-5), on the Nvidia RTX A1000 and the Intel Iris Xe
of the development laptop, with bands of 8 Mpx and of 64 rows. Skipped
without a graphics card.

30 Mpx frame (`gpu_speed`, ignored), processor (20 threads) → card:

| filter | Nvidia RTX A1000 | Intel Iris Xe |
|---|---|---|
| guided, r = 6 | 502 → 258 ms | 586 → 471 ms |
| blur, σ = 2.5 | 136 → 120 ms | 144 → 155 ms |
| deblur | 1613 → 645 ms | 1670 → 1105 ms |
| grain and color noise | 2076 → 1030 ms | 2061 → 1438 ms |

With 4 threads the processor takes 1114, 407, 3098 and 3927 ms: there the
card gains three to four times.

4x5 sheet (B&W, 2800 dpi, deblur 6, grain, clarity, sharpen;
`stage_cache_timing` with `PLENKA_GPU=1`):

| | processor | Nvidia | Intel | 4 threads | 4 threads, Intel |
|---|---|---|---|---|---|
| whole render | 10.2 s | 6.3 s | 8.4 s | 18.8 s | 12.6 s |
| grain changed | 4.0 s | 3.0 s | 3.5 s | 6.2 s | 4.3 s |
| exposure changed (from the deblurred scan) | 6.0 s | 5.4 s | 5.4 s | 10.1 s | 8.0 s |
| sharpening changed | 0.66 s | 0.80 s | 0.81 s | 0.88 s | 0.90 s |
| the four tiles seen | 3.3 s | 3.5 s | 3.2 s | 6.1 s | 5.8 s |

The deblur gains most; a tile (2048 px, radius 2 for B&W grain) is too
small a piece of work for the card to gain on it (guided 49 → 35 ms, blur
16 → 19 ms), and the sharpening's single blur is limited by the transfers.
What is left on the processor: the steps between (densities, local tone,
colors), which a later step could move to the card, keeping the data there
between filters instead of sending it back after each.

## Step 6: loops the processor runs fast (byte-identical)

`plenka_filmscan::simd`: the binaries are still built for any x86-64
(SSE2); `versions!` compiles a hot loop again for AVX2 and for AVX-512,
chosen when the program runs by what the processor has (`simd::level`,
`PLENKA_SIMD=scalar|avx2|avx512` to ask for less). Every version computes
the same values in the same order (no fused multiply-add, no sum
reordered), so the outputs are the same at every level and as before:
135 roll (both sets of settings) and 4x5 sheet, same sha256 with AVX2 and
with `PLENKA_SIMD=scalar`.

What made the difference is the loops, not the instruction set:

- the box and window means sum down the columns directly (no two
  transposes per mean), a row's windows 16 at a time, each in its own
  order;
- min/max: no `if max` in the inner loop, small radii over the window;
- the blur: the inside of a row without clamped indices; bands of rows
  blurred along the rows into a buffer of their own, then down the
  columns (`blur_with`), and the deblur takes its ratios and corrections
  on those rows: 8 passes over the planes per iteration instead of 16;
- the resize's rows and planes in parallel (it was serial);
- quarter turns by 64 x 64 squares; the deskew's straightening without
  calls to `floor`; the local tone's bilinear places found once per row
  and column;
- the deskew's line search: whether a band has an edge near a line is
  read from a table of fine steps (an exact look only where a step holds
  the end of an edge's reach), instead of a bisection whose branches the
  processor cannot foresee. On the grainy 4x5 it looked 2.2 billion times
  per side, 94% of the candidate lines kept.

12 Mpx (`kernel_speed`, speed.rs), 20 threads:

| | before | AVX2 | SSE2 (`PLENKA_SIMD=scalar`) | AVX2, 4 threads |
|---|---:|---:|---:|---:|
| guided filter, r = 6 | 200 ms | 97 ms | 99 ms | 164 ms |
| blur, sigma = 2.5 | 56 ms | 9 ms | 11 ms | 18 ms |
| deblur | 641 ms | 143 ms | 138 ms | 189 ms |
| grain and color noise | 783 ms | 451 ms | 474 ms | 697 ms |
| resize to 1200 px | 387 ms | 55 ms | 55 ms | 109 ms |
| box mean | 40 ms | 29 ms | 30 ms | 36 ms |
| ICE defect mask | 279 ms | 212 ms | 213 ms | 292 ms |

AVX2 gains little over SSE2: these filters wait on the memory, and SSE2
already does four `f32` at a time. AVX-512 is not on the development
machine (untested there, the same code).

`convert`:

| | before | after |
|---|---:|---:|
| 135 roll of 6, heavy settings (Step 1's) | 16.8 s | 8.5 s |
| 135 roll of 6, defaults | 7.9 s | 6.1 s |
| 4x5 sheet, defaults | 12.3 s | 3.3 s (deskew 9.9 → 1.4 s) |

Tried and dropped: `powf`, `log10f`, `exp2f` written as branch-free `f64`
polynomials (vectorized): 5.2 ns a value with AVX2, 8.9 ns with SSE2,
against 4.4 ns for glibc's, which already picks its FMA version
(`__powf_fma`) at run time; and they would have changed the last bit.

The vignette (`tone::vignette`) is where a polynomial does pay: `f32`,
only -3 to 3 stops, 1e-6 being enough. 12 Mpx, three planes, against the
same written with an `if` and a `powf` for each pixel:

| | 1 thread | 20 threads |
|---|---:|---:|
| `if` and `powf` | 80 ms | 11 ms |
| SSE2 | 21 ms | 4.4 ms |
| AVX2 | 15 ms | 4.5 ms |

With every thread, it waits on the memory: the level no longer counts.

What is left on the 135 roll with the defaults (perf): the TIFF's Deflate
(about 13%, zlib-rs), the straightening's bilinear samples (8%, gathers
the compiler does not vectorize), libm's `powf` and `log10f` (7%), the
window means (9%), all bound by the memory or already the library's best.

## Where it stands, 2026-12-21 (commit 40182d1)

`convert`, 20 threads, AVX2: 135 roll of 6 with the defaults 6.1 s (CPU
920%, 1.5 GB peak), with Step 1's heavy settings 8.5 s (1.7 GB); 4x5 sheet
3.4 s (CPU 1200%, 2.1 GB). The frames are measured, then rendered, one
after another, each stage in parallel within the frame.

Stages of the 135 roll (defaults), seconds for the 6 frames, alone
(`RAYON_NUM_THREADS=1`) and on 20 threads:

| Stage | 1 thread | 20 threads | gain |
|---|---:|---:|---:|
| measure: ice-detect | 4.00 | 1.25 | 3.2 |
| measure: sides (orientation) | 0.26 | 0.32 | 0.8 |
| measure: borders, crop, deskew | 0.71 | 0.31 | 2.3 |
| measure, whole | 9.40 | 2.70 | 3.5 |
| analysis (`Collector::analyze`) | 0.53 | 0.58 | 0.9 |
| export: grain | 3.20 | 0.60 | 5.3 |
| export: write-tiff | 5.85 | 0.86 | 6.8 |
| export, whole | 16.79 | 2.72 | 6.2 |

Heavy settings: deblur 1.30 s, ice-detect 1.25, grain 1.12, analysis
0.56, color (with saturation) 0.48. 4x5: deskew 1.44 s of 3.43, write-tiff
0.61, local tone 0.38, sharpen 0.30.

What is left, by the time it would save on the 135 roll:

- The measuring pass keeps 3.5 of 20 cores busy on 7.5 Mpx frames: frames
  measured several at once (as the interface does, `measure_workers`).
- The ICE detection gains 3.2 on 20 threads (`ice::clean_around`, the
  crosstalk histograms of `compensate`).
- Serial: the roll analysis (0.6 s for 6 frames, about 2 s for 18) and the
  orientation cues (`orient::side_cues`, a `log10` per sample of a grid,
  52 ms a frame).
- The writers interleave planes per pixel through `flat_map_iter` (3% of
  the processor time), where a buffer of known size filled by rows would
  do.

## Step 7: what the interface makes wait

The interface times a change until it is on the screen: a `latency` job
(`perf::lapse`) from the last change (`App::changed`), or the frame view
opened, to its previews all shown (`previews`, the filmstrip's included),
the frame view's render shown (`view`), then at full size (`view-full`).
The Performance window and `plenka dev perf` show them with the rest.

A preview (an 800 px `Proxy`, `--clarity 0.2 --grain 0.3 --sharpen 0.3`,
the Portra roll's first frame; the ignored `preview_speed`): 49 ms alone
(local tone 14, clarity 15, grain 17 ms); eight at once, as the interface
renders a roll's, 168 ms each but 22 ms a preview of wall time. The
interface's medians (local 94, clarity 144 ms) are the previews sharing
the processor, not one preview's cost.

The frame view's pixels for the screen (`work::rgb_of`, `halve`, `tiles`)
were made on one thread, as bytes copied again into `Color32`: now
`Color32` directly, rows and tiles in parallel, the same pixels
(`pixels_halved_and_tiled_as_before`). On a 40 Mpx frame: 382 → 67 ms,
the halved levels about 200 → 56 ms. The proxy's planes are reduced in
parallel (`Proxy::new`, `Proxy::reduced`).

The roll's analysis (`Collector::analyze`) ran on one thread: densities,
luminances and the samples that vote now in parallel, the histograms
counted in pieces (`negative::histogram`), the float sums still in the
samples' order; the log average's sort in parallel (values equal in the
total order are the same bits: any sort, the same sum), and
`filter::percentile` selects instead of sorting (the same value). The
orientation cues' grid (`orient::side_cues`): blocks in parallel, each its
own sum. 135 roll of 6: analysis 580 → 117 ms, cues 53 → 5 ms a frame;
`convert` with the defaults 6.1 → 5.3 s, heavy settings 8.5 → 7.8 s. Same
outputs: the five sets above, and slides (`--film slide`, with `--restore`
and `--adapt`) against the previous binary.

`convert` measures three frames at once (`measure_roll`, as the interface
does; `convert::frames_at_once` is the memory rule both use). Each frame's
report lines are kept (`Kept`) and given in the roll's order after its
`Event::Frame`, so the command line prints what it printed; the first frame
that fails in that order is the error. More frames at once wait on the
memory: the measuring pass of the 135 roll takes 2.5 s one at a time,
1.9 s two, 1.7 s three, 1.8 s four, 2.2 s six. `convert` with the defaults
5.3 → 5.0 s, heavy settings 7.8 → 7.5 s (the development machine is a
laptop: times vary by a few tenths).

The infrared detection (`ice::defect_mask_until`), timed step by step on a
Portra frame (7.5 Mpx, about 205 ms): the two background passes' box means
73 ms, dilation and encoding 25, the visible mean (`infrared_defects`, one
thread) 19, the hysteresis (one flood over the frame, one thread) 19, the
holder at the edges (one thread) 14. Now: the film's box mean computed once
for both passes (it was twice), the visible mean in parallel, the
hysteresis grown in bands of 64 rows in parallel, a region reaching a
band's edge seeding the next band for another round until none does (the
same regions: `hysteresis_by_bands_is_one_flood`), the holder's lines in
parallel, the two dilations at once, the counts in parallel. One frame
about 215 → 180 ms; the rest is the box means, which wait on the memory.
Same outputs.

The writers interleaved the planes pixel by pixel through rayon's
`flat_map_iter`, a collect of unknown size: now a buffer of known size
filled in pieces (`output::interleaved`), for TIFF (8 and 16 bits, gray and
color), JPEG and DNG. write-tiff 144 → 132 ms a 135 frame. Same files.

How many previews to render at once (`preview_speed` simulates a roll of
24 on `k` threads taking the next one): one at a time, the first is shown
in 50 ms but the last in 1.1 s; eight at once (as the interface did), the
first in 150 ms, the eighth in 300, the last in 610; four, 90, 270 and
670. The interface now renders the first (the frame selected, else the
first seen) alone with every core, then four at once
(`work::PREVIEWS_AT_ONCE`): the first in 50 ms, the eighth in 260, the
last in 670 (times vary by a tenth from run to run).

The grain reduction on the 4x5 sheet (B&W, 99 Mpx, `--grain 0.5`), step
by step: the grain profile 750 ms (the 3 x 3 mean over the whole sheet
taken twice, by `grain_level` and `grain_profile`, and the plane copied),
the luminance copied twice 280 ms (a gray plane is its own luminance), the
guided filter 750 ms (guided by itself: two of its six window means were
the same as two others). Now the 3 x 3 mean once (`level_of`), no copy of
a gray plane (`luminance` gives it borrowed, the reduction works in
place), and `filter::guided_until` takes the means once when the guide is
the input. Grain 1807 → 980 ms, `convert --grain 0.5 --sharpen 0.3` on
the sheet 5.1 → 4.1 s; 12 Mpx color, grain and color noise 451 → 406 ms
(`kernel_speed`). Same files (the 4x5, and color frames with color noise,
against the previous binary). The 3 x 3 mean takes running sums along
whole rows and columns: taken only at the sampled pixels it would differ
in the last bit, so it stays whole.

## Step 5d: the graphics card where it is faster

Step 5's table no longer holds: since the processor's filters were made
faster (Step 6, the grain above), the card loses to the processor on most
filters. 30 Mpx (`gpu_speed`, ms):

| filter | processor, 20 threads | Nvidia | processor, 4 threads | Nvidia | Intel |
|---|---:|---:|---:|---:|---:|
| guided, r = 6 | 239 | 251 | 432 | 262 | 488 |
| blur, σ = 2.5 | 26 | 113 | 51 | 121 | 148 |
| deblur | 372 | 552 | 491 | 580 | 1031 |
| grain and color noise | 1056 | 865 | 1567 | 972 | 1337 |

The frame view on the 4x5 sheet (`stage_cache_timing`, deblur, grain,
clarity, sharpen): the whole render 3.2 s on the processor against 4.4 s
with the Nvidia card; with 4 threads 4.8 s against 5.6 s. The card made
the screen slower. Keeping the data on the card between filters, which
Step 5 left for later, would still pay a transfer each way for steps the
processor now does as fast: not done.

Instead, `Gpu::choose` times each filter on both (a 4 Mpx frame, the best
of three each, in turn; about a second, when the interface first opens the
card) and keeps the card only for the filters it runs at least a tenth
faster (`Gpu::runs`; the others give None, and the processor works). On
the development machine: none with 20 threads, on either card; the guided
filter (grain) with 4 threads on the Nvidia card. The gear's menu says which
(`accel::State::On`).

## Step 8: the scan itself (2026-12-22, without the scanner)

A user finds plenka slower than VueScan. What the captures and the scans'
file times already tell, no new scan made:

| Case | plenka | VueScan |
|---|---|---|
| V850, 3200 dpi with infrared, a frame | 171–180 s, about 4800 lines × 2 passes | about 189 s, 5312 lines × 2 |
| V600, 3200 dpi with infrared, a frame | 147–161 s | about 154 s |
| V850, 800 dpi, 1329 lines, no infrared | about 21 s | no comparable capture |
| V850, 800 dpi with infrared | at most 109 s | about 60 s, two readings a line in the visible pass |

The V850's times are between two files written, so they hold everything:
the passes, the files, a pause of the user's if there was one. At 3200 dpi
both programs read about 55 lines a second whatever the width: the scanner
sets the pace. At 800 dpi with infrared plenka looks slower, on one scan
whose 109 s may hold a pause: to be measured. The visible pass is asked
differently there (`ESC e` 0x04, as Epson Scan 2; VueScan 0x01).

What changed:

- **The next frame does not wait.** `scan_frame` compressed the TIFFs and
  looked for the infrared defects before the next frame's scan. It is now
  `scanning::scan_batch`: a frame is finished on a thread while the scanner
  goes on, one at most behind (two frames in memory). The gain is that
  work's time for each frame but the last; not measured on a scanner.
- **Scans are timed.** Job `scan`: `setup` (settings sent), `wait` (lamp and
  carriage, to the first block), `transfer` (waiting for blocks), `host`
  (the computer's, from a block to its ACK), the same with `ir-` for the
  infrared pass (ESC/I scanners; the V600 gives the total only). Job
  `scan-write`: `write-scan`, `ice-detect`.

To do with the scanner, lamp warm, the same frame twice each at 800, 2400
and 3200 dpi (`PLENKA_PERF=dir`, then `plenka dev perf dir`):

```sh
S="plenka dev scan --source holder --film color --depth 16 --area L,T,W,H -o x.tiff -r 2400"
$S                                  # no infrared
$S --ice                            # as today
$S --ice --ice-rgb-option 1         # as VueScan
$S --ice --ice-lite                 # Epson's quicker infrared?
$S --ice --block-lines 2            # VueScan's blocks (visible pass)
$S --scan-mode 1                    # "high speed": no gain at 800 dpi
```

Then the same frame in VueScan, and a batch of three frames with the
version before this step and this one. A setting becomes the default only
if noise (`captures/tests/2026-12-13_vuescan-settings/snr.py`), the two
passes' registration and the defect mask stay the same. If `host` is
large, read ahead on USB (`UsbTransport`).

## Masks (`--zone`), 2026-12-24

One mask on a synthetic 24 Mpx picture (i7-12800H, AVX2; median of 7, old
and new code taken in turn):

| Mask | 20 threads, ms | one core, ms |
|---|---:|---:|
| saturation, gradient | 67 → 9 | 488 → 65 |
| contrast, gradient | 19 → 6.5 | 150 → 37 |
| exposure, small circle | 5.6 → 2.1 | 37 → 9 |
| exposure, 200 strokes | 152 → 79 | 940 → 477 |
| exposure, following the edges | 15.5 → 11 | 134 → 111 |
| exposure or clarity, gradient or whole picture | 6 to 12, about the same | 40 to 93, about the same |

- **Calls per pixel** (`cbrtf`, `powf`) kept the saturation and the contrast
  from being vectorized: `quick::cbrt` and `quick::log2` are polynomials.
- **Only what a mask reaches:** a row gives the columns outside of which
  its weights are 0; a stroke's piece, those near its line.
- **`f32` distances** to the strokes: twice the pixels per instruction.
- **Mispredicted branches** are not a cost here: by `perf`, a few tens of
  millions for tens of billions of cycles.
- With 20 threads AVX2 gains little over SSE2: probably the memory's pace.
  AVX-512 was not measured (this processor has none).

Exposure (but a brush's), clarity and the edges followed are the same to
the last bit as before; the rest is within 1.3e-5 of a scale of 1 in linear
light.

## Perspective (`--perspective`), 2026-12-25

Three planes of 24 Mpx (synthetic noise; same processor, AVX2; median of
5), tilted by 5° and 3° and turned by `--angle`, ms:

| Angle | by rows, one core | by squares, one core | by rows, 20 threads | by squares, 20 threads |
|---|---:|---:|---:|---:|
| 0° | 387 | 366 | 62 | 67 |
| 2° | 376 | 368 | 67 | 102 |
| 10° | 471 | 393 | 280 | 132 |
| 30° | 620 | 452 | 374 | 147 |
| 45° | 690 | 490 | 415 | 152 |

- **Squares of 64 pixels:** a row of a picture turned crosses many rows of
  the scan. They cost a little at small angles, on all threads.
- **One place for three planes:** the bicubic, 16 pixels read, takes about
  half the time on one core of the turn's bilinear, 4 pixels read (12 Mpx:
  174 ms against 342), which works its places out again for each plane.
- **No gathers:** a pixel's 16 neighbors are four runs of four. The places
  are vectorized (`divpd` on `ymm`), the sums are on 128 bits at any level:
  SSE2 is about a quarter slower on one core (366 to 466 ms), a tenth on 20
  threads at 0°, up to a third at 2°.
- **`--perspective auto`:** 81 ms to find the lines on a B&W scan of
  28 Mpx, the reduction to 1024 pixels included; the interface's Auto, on the
  800 pixels preview, 68 ms, borders included. No trigonometry per pixel: a
  gradient's angle is kept doubled, as a cosine and a sine.
- **No test per pixel inside:** the run of a row whose neighbors are all in
  the scan is worked out for the row; only the rest is held to the edges.

## Step 9: vectors and memory reviewed, 2026-12-26 (byte-identical)

`perf` on the Portra 135 roll and a 4x5 sheet (without their own settings),
then the loops that weigh. Same sha256 with AVX2 and scalar. 20 threads,
AVX2, old and new binaries in the order old, new, new, old, each run started
once the processor had cooled: a laptop's times double when it is hot, so
measures taken one after another mislead.

| `convert` | before | after | processor cycles |
|---|---:|---:|---:|
| 135 roll, defaults | 4.55 s | 4.0 s | -17% |
| 135 roll, Step 1's heavy settings | 7.1 s | 6.4 s | -11% |
| 135 roll, `--no-ice --dust --angle 1.5`, Adobe RGB, JPEG | 4.0 s | 3.35 s | -26% |
| 4x5 sheet, defaults | 2.95 s | 2.35 s | -29% |
| 4x5 sheet, `--dust --grain 0.5 --sharpen 0.3` | 4.8 s | 3.6 s | -29% |

| Stage (summed over the 6 frames of the roll) | before | after |
|---|---:|---:|
| planes read, measuring | 165 ms | 84 ms |
| straighten, measuring | 273 ms | 140 ms |
| turn by 1.5°, export | 150 ms | 87 ms |
| grain and color noise, defaults | 681 ms | 448 ms |
| sharpen | 89 ms | 64 ms |
| deskew, 4x5 sheet | 1319 ms | 789 ms |
| `--dust`, 4x5 sheet | 1043 ms | 717 ms |
| grain, 4x5 sheet | 843 ms | 529 ms |

- **Straightening, turn** (`bilinear.rs`): places once for the three planes;
  runs of neighbors read by whole vectors, no gather.
- **Samples** (`samples.rs`): `f32::round` was a call for each sample on the
  baseline, which has no instruction for it.
- **Guided filter:** a row at a time, in rings of `2r + 1` rows that stay in
  the cache, where each of its six means crossed the whole picture; sums in
  registers.
- **Min, max:** no transposing; three steps a value down the columns
  whatever the radius.
- **Deskew's line search:** the table by steps, then by bands: what a line
  asks lies together; 16 places worked out at once.
- **Box means:** four rows' running sums at once, each addition waiting only
  for its own row's: a fifth faster on one core, a few percent on 20 threads.
- **`--dust`:** the specks found one after another, judged in parallel.

Tried and dropped: `lto = "fat"` with one codegen unit (at most 1%, within the
noise, for a build three times as long); the blur down the columns with its
sums in registers (20.7 against 20.9 ms).

Left as they are:

- `powf`, `log10f`, `expf`, `cbrtf` (about a tenth of the time): any faster
  version changes the last bits (Step 6).
- Deflate (about 15% of the defaults, zlib-rs has its own vectors), the
  infrared detection on many threads (the memory's pace), the deblur.
- The other loops on single pixels (`color::transform`, `into_gamut`, the
  gains): each under 1%.
- AVX-512 and NEON: not measured, no such machine here.

Seen, not done: large memory pages. Before these changes a roll took 3.3
million page faults, 7 s of the kernel's time over all threads. Measured after
them with `GLIBC_TUNABLES=glibc.malloc.hugetlb=1` (Linux, glibc; same outputs;
medians of 3, normal and large pages in turn, with pauses to cool):

| `convert` | Normal | Large |
|---|---:|---:|
| 135 roll, defaults | 3.58 s | 3.49 s |
| 135 roll, heavy settings | 5.93 s | 5.65 s |
| 135 roll, `--dust --angle 1.5`, no infrared | 3.25 s | 2.89 s |
| 4x5 sheet, defaults | 2.27 s | 2.13 s |
| 4x5 sheet, dust, grain and sharpening | 3.47 s | 3.14 s |

The peak memory changes little. Having it without the variable would take an
allocator of our own, for Linux only, with `unsafe` code.

## The shadows' and highlights' balance, 2026-12-26

`--balance-shadows` and `--balance-highlights` called the system's `log2f` and
`powf` for each value. With `quick::log2` and `quick::exp2`, by runs of 4096
values (`negative::tint_row`; a prototype's loop alone, one core, ns a value):

| | ns |
|---|---:|
| `log2f`, `powf` | 7.6 |
| polynomials, SSE2 | 2.5 |
| polynomials, AVX2 | 1.3 |

Two 135 frames converted with both: 87 G processor cycles before, 74 to 81
after, 80 to 84 without them. The values differ from the former ones by at most
4e-7; those of a conversion without these balances are the same to the last
bit.

## The raw scans' parity, 2026-12-27 (byte-identical)

`plenka protect` and `plenka repair` on a roll of 36 frames (1.29 GB, in memory,
10%: 202 blocks of parity), 20 threads, before and after in turn:

| | Before | After |
|---|---:|---:|
| protect | 8.5 to 11.6 s | 3.6 to 4.1 s |
| its processor time | 152 to 204 s | 57 to 66 s |
| repair (frames damaged, one lost) | 5.5 to 5.8 s | 2.6 s |

- Instead of tables of products, sums of whole blocks, doubled between two
  powers of 2 (`gf::add_products`): XORs and shifts that the compiler
  vectorizes on any processor (SSE2, NEON). The blocks are added four by
  four beforehand.
- What is added beforehand must stay in the second cache: at 1.6 MB a thread,
  protect took 4.2 s or 8.3 s from one run to the next; at 512 KB, it is
  steady.
- One batch is read while the former is computed.

`plenka verify` reads each scan from one end to the other, for hard disks, no
longer by blocks from all the threads: 0.84 s rather than 0.58 s on an NVMe disk
with nothing in memory (0.60 and 0.42 s in memory). Not measured on a hard
disk, no such one here.

AVX2, tried on the same code: 3.4 to 3.75 s for protect, about 6% less. Left
out: it takes `unsafe` code, here where the originals are protected. NEON is
not measured, no such machine here.

## The infrared's defects, 2026-12-30 (byte-identical)

The largest stage of a measuring. Three things of `ice::defect_mask` took more than
their work: the masks were grown as `f32` (`filter::dilate_mask`, now on the bytes),
two maps were copied whole by one thread, and the transmission had a frame of its own,
filled first (it takes the first background's place). 135 frames of 9.3 Mpx, 20 threads:

| `ice-detect` | Before | After |
|---|---:|---:|
| a frame alone | 179 ms | 134 ms |
| six at once | 363 ms | 309 ms |

The time of the whole roll (4.2 s) does not change measurably. What is left is mostly
the box means, held back by the memory: 583 ms on one thread, before.

## The FS4000US, and since 0.5.0, 2027-01-01 (byte-identical)

On 20 threads, an image of 4000 dpi; the same bytes at any number of threads:

| | before | after |
|---|---:|---:|
| FS4000US, a picture turned and put together (`turned`) | 420 ms | 40 ms |
| its infrared, lamp evened out | 180 ms | 37 ms |
| infrared laid over the picture (`laid_over`) | 290 ms | 15 ms |
| panorama of three pieces: placed (`pieces::Place`, a lookup per column) | 1.95 s | 0.42 s |
| and joined (`join::summed`, eight lanes) | 1.6 s | 0.47 s |

`convert`, v0.5.0 against this (`--frame-exposure 0`, the same files):
Portra 160, 135, 4 frames: 5.2 to 5.5 s with both. HP5, 6x6, 2 frames: 1.6 s, then 2.1 s.
The difference is all in the measuring, in the deskew (160 ms a frame, then 570 ms): where no edge
is near, it searches further (`FURTHER_MM`), and grain gives each band of the wider window some
170 edges to fit lines through. Left so: searching only the part further in saves a quarter of
that time, but took a line of the picture for its edge in 2 of 444 searches on the sample rolls.
