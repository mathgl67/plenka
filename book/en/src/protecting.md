# Protect the raw scans

A disk can lose a few bytes over the years without a word, and one is enough
to spoil a strip of a scan. plenka writes *parity* beside a roll's raw scans:
extra data from which the damaged parts can be made again, exactly.

It does not replace a backup: parity is lost with the disk it is on. Copy the
roll with its parity files, and each copy can be checked and repaired by
itself.

This is done at the command line, for now.

## Protect a roll

```sh
plenka protect roll/
```

This writes two files in the roll's folder, for the scans and their infrared
passes:

- `scans.par2`, the checksums;
- `scans.vol000+202.par2`, the parity (202: its number of blocks).

`plenka.toml`, `roll.toml` and the positives are not protected: the first two
change, the others can be exported again.

By default the parity is 10% of the scans' size. That repairs many small
damages; whether it also makes a whole lost frame again depends on how many
frames share it. To be sure of that:

```sh
plenka protect roll/ --parity frame
```

makes enough for the largest frame, with its infrared pass: about 6% for a roll
of 18 frames, 25% for one of 4.

Protect the roll again after scanning more frames, or
[renumbering](light-table.md#renumbering-the-frames) them: all the parity is
then computed again.

## Check a roll

```sh
plenka verify roll/
```

reads all the scans, changes nothing, and names those that are damaged,
missing, or not protected yet. Frames renumbered since are known by what they
hold. The command fails (exit status 1) when something is not as it was, for a
script to know.

## Repair a roll

The files are in the PAR2 format: any program that reads it repairs the roll,
with or without plenka. With
[par2cmdline](https://github.com/Parchive/par2cmdline), in the roll's folder:

```sh
par2 repair scans.par2
```

It keeps each damaged file beside the repaired one, as `01.tiff.1`. If the
frames were renumbered since they were protected, it gives them their old
names back: copy the folder first, and repair the copy.

## A scan you changed yourself

`plenka protect` checks the scans against the parity there is before making
new parity, and refuses when one changed: the damage would be protected too.
For a frame you scanned again or deleted, say so with its number:

```sh
plenka protect roll/ --accept 7
```
