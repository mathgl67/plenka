# Protect the raw scans

A disk can lose a few bytes over the years without a word, and one is enough
to spoil a strip of a scan. plenka writes *parity* beside a roll's raw scans:
extra data from which the damaged parts can be made again, exactly.

It does not replace a backup: parity is lost with the disk it is on. Copy the
roll with its parity files, and each copy can be checked and repaired by
itself.

In the interface, all is done in one window: **Protect the scans…**, in the
roll's menu at the top left, which also says how the protection stands.

## Protect a roll

**Protect**: the size of the parity, and the lost frames it is enough for, are
written above the button.
You can close the window meanwhile: the bar shows how far the work is.

When scans are added, renumbered or deleted afterwards, **Protection out of
date** appears in the bar (in a narrow window, in the roll's menu alone).

At the command line:

```sh
plenka protect 2026-014/
```

This writes two files in the roll's folder, for the scans, their infrared
passes and the camera's raw files kept with them (`NN-raw.dng`):

- `scans.par2`, the checksums;
- `scans.vol000+202.par2`, the parity (202: its number of blocks).

`plenka.toml`, `roll.toml` and the positives are not protected: the first two
change, the others can be exported again.

The parity is 10% of the scans' size, and always enough to make the largest
frame again, with its infrared pass: 25% for a roll of 4 frames. On a roll of
many frames, **A whole frame** makes smaller files, enough for one frame and no
more (about 3% for 36 frames). At the command line:

```sh
plenka protect 2026-014/ --parity frame   # or a percentage: --parity 20
```

Protect the roll again after scanning more frames, or
[renumbering](light-table.md#renumbering-the-frames) them: all the parity is
then computed again.

## Check a roll

**Check**, or

```sh
plenka verify 2026-014/
```

reads all the scans, changes none, and names those that are damaged,
missing, or not protected yet. The window then says when they were last found
intact (kept in the roll's folder, in `.plenka/intact.toml`): check an archive
once or twice a year, and after copying it. Frames renumbered since are known by what they
hold. The command fails (exit status 1) when something is not as it was, for a
script to know.

## Repair a roll

**Repair**, which appears when a check finds damage the parity can make again, or

```sh
plenka repair 2026-014/
```

makes again the scans that are damaged or missing, exactly as they were, under
the frames' numbers of today. Each is checked whole before it takes its place,
and the damaged one is kept beside it (`01.tiff.damaged`): remove it when all is
well. When too much is lost for the parity there is, nothing is changed.

A scan you replaced yourself since the roll was protected is, for the parity,
a damaged one: the old scan is made again, and yours kept as `01.tiff.damaged`.
Give it its name back afterwards, then
[accept it](#a-scan-you-changed-yourself).

A disk that damages files will do it again: copy the roll to another one.

The files are in the PAR2 format: any program that reads it repairs the roll,
without plenka. With
[par2cmdline](https://github.com/Parchive/par2cmdline), in the roll's folder:

```sh
par2 repair scans.par2
```

It gives the frames renumbered since they were protected their old names back:
use it on a copy of the folder then.

## A scan you changed yourself

Before making new parity, plenka checks the scans against the one there is, and
refuses when one changed: the damage would be protected too. For frames you
scanned again or deleted, **I changed them myself…** protects them as they are;
at the command line, give their numbers:

```sh
plenka protect 2026-014/ --accept 7
```
