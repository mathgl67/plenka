# The interface

```sh
plenka-gui 2026-014/     # a folder of scans: 01.tiff, 02.tiff…
plenka-gui               # no folder: the Scan screen, for a new roll
```

The window has two screens, chosen at the top left:

- **Roll**: the [light table](light-table.md) of a scanned roll, its
  [frames one by one](frame-view.md), its [information](information.md),
  and the [export](export.md);
- **Scan**: [scanning a roll](scan-screen.md) in the holder.

![The light table of a roll](images/2-light-table.png)
*The light table: the frames of the roll, and the roll's settings on the right.*

## The top bar

| | |
|---|---|
| **Roll**, **Scan** | the two screens |
| the roll's menu | named after the roll's folder (**Open a roll…** before one is open): type the folder and **Open**, or **Browse…**, which also creates one for a new roll; below, the rolls opened before. The scans go to the roll open |
| **Recompute** | measure every frame again from the scans on disk, taking new ones, and render the roll again |
| **History** | undo, redo, and the versions of the settings kept in the roll (see [History](information.md#history)) |
| **?** | keyboard and mouse help (also <kbd>F1</kbd>), the report, the Performance window, the theme, the graphics acceleration and the language |
| **Export positives** | write the positives (see [Exporting](export.md)) |
| **saved** | the roll's settings are on disk; beside it, what is being measured or rendered |
| **Size** | the size of the frames on the light table (or <kbd>Ctrl</kbd>+wheel) |
| sun or moon | switch to the light or the dark theme |

**Recompute**, **History** and **Export positives** are the Roll screen's,
and **Size** the light table's: the bar shows them there only.

**Stop**, at the right of the bar while frames are measured or rendered
(or <kbd>Escape</kbd> on the light table), stops that work within a few
tenths of a second, even on a large scan. The previews shown stay; the
frames not yet measured say *not measured* until the next measuring
(**Recompute**, or a setting the measuring depends on).

**Report**, in the **?** menu, opens a window with what the work said:
frames measured, dusty frames, files written, errors.

**Performance**, in the **?** menu (or <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>),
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

An error (an export that failed, a frame that could not be read, a file
that could not be saved) also shows in a red band under the top bar,
until **Dismiss**; **Report** opens the report. While errors are shown,
the report's title is red and counts them. A frame's own error, and the
settings' errors, show in a red box in the settings; warnings (dust, a
soft frame) in an orange one.

## Saving

There is no Save button. The roll's settings go to `plenka.toml` and its
information to `roll.toml`, in the roll's folder, a second after the last
change (once the mouse button is released), and when the window closes or
another roll opens. The top bar then shows **saved**. `plenka convert`
reads the same files, so the command line renders the roll exactly as the
interface shows it.

## Theme

The interface is dark or light. At first it follows the system; the sun
or the moon at the right of the top bar switches to the light or the dark
theme, and the **?** menu also has **As the system**. The choice is kept
between runs. The theme changes only the interface, never the frames.

![The light theme](images/8c-light.png)
*The light theme.*

## Graphics acceleration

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

On the processor, plenka uses its vector instructions (AVX2, AVX-512) when
it has them and runs on any 64-bit processor otherwise; the files are the
same either way. The Performance window names them (**Vector
instructions**); `PLENKA_SIMD=scalar` (or `avx2`) asks for fewer, to
compare.

## Language

The interface is in English or French: the system's language at first,
then the one chosen in the **?** menu, kept between runs. Only what is
shown changes: the keys and values written in `plenka.toml` and
`roll.toml` stay in English, as does the report.
