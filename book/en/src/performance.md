# Speed

## See where the time goes

The **Performance** window, in the **?** menu (or <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>),
shows how long the work takes: the jobs under way (a frame measured, a
preview, the frame view's render, the ring-around, a frame exported), the
latest jobs as bars cut in their stages (the scan read, the infrared
cleaning, the deskew, the local tone, the grain…; hover a stage for its
time; each kind of work under way has its own **Stop**), and each stage's median time, slowest tenth and time per million
pixels. **Keep statistics** (on by default) adds each stage's time to a file
a day in plenka's configuration folder (`perf/`), kept 14 days; **Open the
folder** shows them, **Copy the summary** copies the table as text. Sent
along with a report of slowness, they tell where the time goes on your
machine.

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
Apple, through Vulkan, Metal or DirectX 12. Its values differ from the
processor's by about a millionth, which no screen shows. When the card is
first opened, plenka times each filter on the card and on the processor
(about a second) and keeps the card only for those it runs faster: the
processor's filters are fast, and on a processor with many cores the card
often runs none of them, while on a four-core laptop it takes the grain.
The export always runs on the processor, so the files written stay the
same on any machine.

**Graphics acceleration** in the **?** menu: **Auto** uses the card if
there is a usable one, **Off** leaves all the work to the processor. The
choice is kept between runs. The line under it says where the work runs:
the card's name and the filters it runs, or why the processor does it. A software card (such as
llvmpipe) is never used, and if the card fails the processor takes the work
over. The `PLENKA_GPU=0` environment variable also turns the card off, and
the Performance window shows each stage's engine (`cpu` or `gpu`).

## The processor

plenka uses the processor's vector instructions (AVX2, AVX-512) when
it has them and runs on any 64-bit processor otherwise; the files are the
same either way. The Performance window names them (**Vector
instructions**); `PLENKA_SIMD=scalar` (or `avx2`) asks for fewer, to
compare.
