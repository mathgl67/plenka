# Undo, and go back to an earlier version

The scans are never changed: whatever you do to a roll can be undone.

## Undo

<kbd>Ctrl</kbd>+<kbd>Z</kbd> undoes a change, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd>
(or <kbd>Ctrl</kbd>+<kbd>Y</kbd>) redoes it. Both are also in the
**History** menu.

To undo one setting only, double-click its name: it goes back to its
default (a frame's, to the roll's). **Reset frame** puts all the frame's
settings back.

## Earlier versions

**History** keeps versions of `plenka.toml` and `roll.toml` in the roll's
`.plenka/history/` folder:

- one when the roll opens (as it was before);
- one at each export;
- one before a restore;
- the snapshots kept by name: type a name beside **Snapshot**, then
  **Keep**. They are never removed.

The automatic ones are kept only when something changed, the newest 50 of
them. **Restore** brings a version back (and undo undoes the restore).

## Measure everything again

**Recompute**, in the roll's menu at the top left, measures every frame again from the scans on
disk, taking the scans that came into the folder since (a batch scanned
with the command line, for example), then renders the roll again.
