# Speed

## See where the time goes

The **Performance** window, in the **?** menu (or <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>),
shows how long the work takes:

- **the jobs under way**: a frame measured, a preview, the frame view's render,
  the variants, a frame exported. Each kind of work has its own **Stop**;
- **the latest jobs**, as bars cut in their stages: the scan read, the infrared
  cleaning, the deskew, the local tone, the grain… Hover a stage for its time;
- **each stage**: its median time, its slowest tenth, and the time per million
  pixels.

To report slowness, send these times along: they tell where the time goes on
your machine. **Copy the summary** copies the table as text. **Keep
statistics** (on by default) adds each stage's time to a file a day, kept 14
days, in your [configuration folder](files.md#configuration) (`perf/`); **Open the folder** shows
them.

## How long a scan takes

The scanner sets the pace, by the number of lines: the resolution times the
length of the frame. To compare with another program, use the same settings
in both:

- **Infrared cleaning** scans each frame a second time, so it takes about
  twice as long. It is on by default for color film.
- **Multisampling** (`--samples N`) reads each line N times: N times longer.
- A higher **resolution** reads more lines.

A frame's files are written, and its dust measured, while the scanner goes
on with the next frame. The Performance window shows both, as **scan** (the
wait for the lamp and the carriage, the transfer, `host` for the
computer's own time; `ir-` for the infrared pass) and **scan written**.

## The graphics card

The frame view's slow filters (deblur, grain and color noise, sharpening)
can run on the graphics card when there is one: Intel, AMD, Nvidia or
Apple, through Vulkan, Metal or DirectX 12.

**Graphics acceleration**, in the gear's menu, is kept between runs:

- **Auto** uses the card if there is a usable one;
- **Off** leaves all the work to the processor, as does the `PLENKA_GPU=0`
  environment variable.

The line under it says where the work runs: the card's name and the filters it
runs, or why the processor does it. The Performance window shows each stage's
engine (`cpu` or `gpu`).

**Why the card does not do it all.** When it is first opened, plenka times each
filter on the card and on the processor (about a second) and leaves it only
those it runs faster. On a processor with many cores it often runs none of
them; on a four-core laptop it takes the grain. A software card (such as
llvmpipe) is never used, and if the card fails the processor takes the work
over.

**The files do not change.** The export always runs on the processor: it writes
the same on any machine. On the screen, the card's values differ by about a
millionth, which does not show.

## The processor

plenka uses the processor's vector instructions (AVX2, AVX-512) when
it has them and runs on any 64-bit processor otherwise; the files are the
same either way. The Performance window names them (**Vector
instructions**); `PLENKA_SIMD=scalar` (or `avx2`) asks for fewer, to
compare.
