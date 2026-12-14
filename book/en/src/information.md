# Roll information and history

## Information

The **Information** tab, beside **Settings**, edits what is known about the
roll and the selected frame: camera, lenses, film, development, dates,
places, notes. It is saved in `roll.toml`, printed on the
[contact sheet](contact-sheet.md) and written into each positive as XMP.
<kbd>Ctrl</kbd>+<kbd>I</kbd> opens it from anywhere, ready to type in its
first field; pressed again, even while typing, it goes back to the
settings.

![The Information tab](images/8-information.png)
*The roll's information; a frame's fields show the roll's value faintly.*

A frame's field shows the roll's value faintly until the frame sets its
own. Lists (lenses, filters) are comma-separated. The file keeps its
comments and layout, so it can be edited by hand too: its fields are in
[roll.toml](roll-information.md). **Contact sheet labels** is the language
printed on the contact sheet, not the interface's.

## Undo

<kbd>Ctrl</kbd>+<kbd>Z</kbd> undoes a change, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd>
(or <kbd>Ctrl</kbd>+<kbd>Y</kbd>) redoes it. Both are also in the
**History** menu.

## History

**History** keeps versions of `plenka.toml` and `roll.toml` in the roll's
`.plenka/history/` folder:

- one when the roll opens (as it was before);
- one at each export;
- one before a restore;
- the snapshots kept by name: type a name beside **Snapshot**, then
  **Keep**. They are never removed.

The automatic ones are kept only when something changed, the newest 50 of
them. **Restore** brings a version back (and undo undoes the restore).

## Recompute

**Recompute** in the top bar measures every frame again from the scans on
disk, taking the scans that came into the folder since (a batch scanned
with the command line, for example), then renders the roll again.
