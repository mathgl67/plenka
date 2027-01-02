# The window

```sh
plenka-gui 2026-014/     # a folder of scans: 01.tiff, 02.tiff…
plenka-gui               # no folder: Scan, for a new roll
```

The column on the left leads through the work, from top to bottom. One step is
lit at a time, and the panel on the right is that step's:

| | |
|---|---|
| **Scan** | [scan a roll](scan-screen.md) in the holder |
| **Sheet** | [every frame of the roll](light-table.md), and the settings they share |
| **Frame** | [one frame large](frame-view.md), and its own settings |
| **Crop**, **Masks**, **Retouch**, **Print**, **Variants** | [the tools](frame-view.md#the-tools), each on one frame |
| **Info** | [what is known](information.md) about the roll and its frames |
| **Export** | [write the positives](export.md) |

Under its title, the panel says whose it is: **The whole roll**, or, in amber,
the frames it is about. The selection decides: a frame selected, its own; none, the whole roll's.

A number on **Scan** or **Export** is the work under way there: go on with
another step meanwhile.

![The sheet of a roll](images/light-table.webp)
*The sheet: the roll's frames, and their settings on the right.*

## The bar {#the-top-bar}

| | |
|---|---|
| the roll's menu | named after its folder (**Open a roll…** before one is open): [open a roll, and what concerns the whole of it](#the-rolls-menu) |
| the two arrows | [undo and redo](history.md#undo) |
| in the middle | what the step needs: [the selection](light-table.md#several-frames-at-once) on the sheet, [the view](frame-view.md#the-bar) on a frame |
| at the right | **saved**: the roll's settings are on disk; or what is being measured or rendered |

### The roll's menu

To open a roll:

- type its folder, then **Open** (**New roll** when it does not exist yet);
- **New roll…** asks for a name, and the folder to put it in;
- **Open a folder of scans…** opens one already there; a folder dropped on the
  window opens too;
- **Import pictures…** makes one of [pictures already scanned](importing.md);
- the rolls opened before are below.

Without a roll open, the window shows those opened before, each with its
first frame: click one to open it.

For the roll open, the one the scans go to:

- **Recompute** measures every frame again from the scans on disk, taking new
  ones, and renders the roll again;
- **Renumber…** gives the frames [the numbers of the
  negative](light-table.md#renumbering-the-frames);
- **Protect the scans…** [keeps them safe from the disk](protecting.md);
- **History** shows the [versions of the settings](history.md#earlier-versions)
  kept in the roll.

### At the foot of the column

| | |
|---|---|
| **?** | the [keys](keyboard.md) (also <kbd>F1</kbd>), the [list of actions](keyboard.md#find-an-action) (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd>), this guide, the report, the [report for support](testing.md#5-save-the-report), the Performance window, the version |
| the gear | the [preferences](#preferences): theme, language, size of the interface, graphics card, notifications, statistics, keys |

### Stop the work

**Stop**, at the right of the bar while frames are measured or rendered
(or <kbd>Escape</kbd> on the sheet), stops that work within a few
tenths of a second, even on a large scan. The previews shown stay; the
frames not yet measured say *not measured* until the next measuring
(**Recompute**, or a setting the measuring depends on).

## The report and the errors

**Report**, in the **?** menu, opens a window with what the work said:
frames measured, dusty frames, files written, errors.

An error (an export that failed, a frame that could not be read, a file
that could not be saved) also shows in a red band under the bar,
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
another roll opens. The bar then shows **saved**. `plenka convert`
reads the same files, so the command line renders the roll exactly as the
interface shows it.

## Preferences

The gear, at the foot of the left column, holds what is yours and not the
roll's. It is kept between runs, as are the groups folded,
the size of the sheet's frames and the width of the side panel (drag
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

Texts and buttons at 90, 100, 110, 125 or 150%, on top of the system's own
scale; also <kbd>Ctrl</kbd>+<kbd>+</kbd>, <kbd>Ctrl</kbd>+<kbd>-</kbd> and
<kbd>Ctrl</kbd>+<kbd>0</kbd> (100%). The smallest window grows with it.

### Notifications

Off at first. **Notify when a scan or an export ends** shows a notification of the
desktop for work of more than 20 seconds (a preview too) that ends, well or not,
while another window is in front; not for what you stopped yourself. On macOS it
comes under the name of Script Editor; on Windows there is none, the window's button in the
taskbar is lit.

### Graphics card, statistics

See [Speed](performance.md).
