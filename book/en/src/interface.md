# The window

```sh
plenka-gui 2026-014/     # a folder of scans: 01.tiff, 02.tiff…
plenka-gui               # no folder: the Scan screen, for a new roll
```

The window has two screens, chosen at the top left:

- **Roll**: the [light table](light-table.md) of a scanned roll, its
  [frames one by one](frame-view.md), its [information](information.md),
  and its [export](export.md);
- **Scan**: [scanning a roll](scan-screen.md) in the holder.

![The light table of a roll](images/light-table.webp)
*The Roll screen: the light table, and the roll's settings on the right.*

## The top bar

| | |
|---|---|
| **Roll**, **Scan** | the two screens |
| the roll's menu | named after the roll's folder (**Open a roll…** before one is open): type the folder and **Open** (**New roll** when it does not exist yet), **New roll…** (a name, and the folder to put it in), or **Open a folder of scans…**; a folder dropped on the window opens too; below, the rolls opened before, and **Recompute**: measure every frame again from the scans on disk, taking new ones, and render the roll again, **Renumber…**: [the numbers of the negative](light-table.md#renumbering-the-frames), and **Protect the scans…**: [keep them safe from the disk](protecting.md). The scans go to the roll open |
| **History** | the versions of the settings kept in the roll (see [History](history.md#earlier-versions)) |
| the two arrows | [undo and redo](history.md#undo) |
| **?** | keyboard and mouse help (also <kbd>F1</kbd>), the report, this guide, the report, the [report for support](testing.md#5-save-the-report), the Performance window, the version |
| **saved** | the roll's settings are on disk; beside it, what is being measured or rendered |
| the three squares | the pictures' background: middle gray, black, white (<kbd>F9</kbd>) |
| the gear | the [preferences](#preferences): theme, language, size of the interface, graphics card, statistics |
| **Export…** | at the right end: the **Export** tab, which writes the positives (see [Exporting](export.md)) |

**History**, the arrows and **Export…** are the Roll screen's: the bar
shows them there only.

Under it, a second bar begins with **Light table** and **Frame view**: where
you are in the roll, and the way from one to the other.

Without a roll open, the window shows those opened before, each with its
first frame: click one to open it.

**Stop**, at the right of the bar while frames are measured or rendered
(or <kbd>Escape</kbd> on the light table), stops that work within a few
tenths of a second, even on a large scan. The previews shown stay; the
frames not yet measured say *not measured* until the next measuring
(**Recompute**, or a setting the measuring depends on).

## The report and the errors

**Report**, in the **?** menu, opens a window with what the work said:
frames measured, dusty frames, files written, errors.

An error (an export that failed, a frame that could not be read, a file
that could not be saved) also shows in a red band under the top bar,
until **Dismiss**; **Report** opens the report. While errors are shown,
the report's title is red and counts them. A frame's own error, and the
settings' errors, show in a red box in the settings; warnings (dust, a
soft frame) in an orange one.

The **Performance** window, in the **?** menu too, shows how long the work
takes: see [Speed](performance.md).

## Saving

There is no Save button. The roll's settings go to `plenka.toml` and its
information to `roll.toml`, in the roll's folder, a second after the last
change (once the mouse button is released), and when the window closes or
another roll opens. The top bar then shows **saved**. `plenka convert`
reads the same files, so the command line renders the roll exactly as the
interface shows it.

## Preferences

The gear, at the right of the top bar, holds what is yours and not the
roll's. It is kept between runs, as are the tab shown, the groups folded,
the size of the light table's frames and the width of the side panel (drag
its edge).

![The gear's menu](images/preferences.webp)
*The preferences, in the gear's menu.*

### Theme

The interface is dark or light. At first it follows the system (**As the
system**); **Light** and **Dark** hold it. The theme changes only the
interface, never the frames.

![The light theme](images/light-theme.webp)
*The light theme.*

### Language

The interface is in English or French: the system's language at first,
then the one chosen. Only what is
shown changes: the keys and values written in `plenka.toml` and
`roll.toml` stay in English, as does the report.

### Size of the interface

Texts and buttons at 90, 100, 110, 125 or 150 %, on top of the system's own
scale; also <kbd>Ctrl</kbd>+<kbd>+</kbd>, <kbd>Ctrl</kbd>+<kbd>-</kbd> and
<kbd>Ctrl</kbd>+<kbd>0</kbd> (100 %). The smallest window grows with it.

### Graphics card, statistics

See [Speed](performance.md).
