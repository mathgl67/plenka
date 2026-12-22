# The same at the command line

The [first roll](quick-start.md) again, from a terminal. Both programs read
and write the same files: a roll scanned here opens in the interface, and
the other way round.

## 1. Check the scanner

```sh
plenka info
```

It should print the scanner's name and what it can do. If not, see
[Troubleshooting](troubleshooting.md).

## 2. Look before you scan

```sh
plenka scan-frames --film color --dry-run -o 2026-014/
```

`--dry-run` only previews the holder and finds the frames. Open
`2026-014/preview-frames.tiff` to see them drawn. Frames missed, or two
taken as one? Give the format, `--frame-size 135`: see [Scan a whole
roll](scan-rolls.md).

## 3. Scan

```sh
# Strips 1 to 3, with an infrared pass for the dust
plenka scan-frames --film color --ice -o 2026-014/

# Load strips 4 to 6 and run it again: the numbers go on
plenka scan-frames --film color --ice -o 2026-014/
```

For black and white: `--film bw`, without `--ice`. For slides:
`--film slide`.

## 4. Convert

```sh
plenka convert 2026-014/
```

The positives go to `2026-014/tiff/`. Convert once every strip is scanned:
the [whole roll is analysed together](conversion.md).

## 5. Adjust, and convert again

Try options on the command line, then keep the good ones in the roll's
[`plenka.toml`](settings-file.md), so that the roll is rendered the same
way every time:

```toml
contrast = 0.2
vibrance = 0.3

[frames.7]
exposure = 1.2      # this frame only
```

```sh
plenka convert 2026-014/ --export jpeg --contact-sheet
```

Every option is in [plenka convert](converting.md).
