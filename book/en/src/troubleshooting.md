# Troubleshooting

## The scanner does not answer

A scan interrupted by <kbd>Ctrl</kbd>+<kbd>C</kbd>, or another program
(VueScan, Epson Scan), can leave the scanner in the middle of a transfer.
plenka cancels the pending transfer when it opens the scanner, and resets
the USB port if that is not enough.

- If another program still holds the scanner, quit it first: only one
  program at a time can use it, plenka included: one scan at a time.
- If nothing helps, switch the scanner off and on.
- **Perfection V600**: a scan interrupted by <kbd>Ctrl</kbd>+<kbd>C</kbd>
  leaves its carriages away from their place. plenka then asks to switch
  the scanner off and on.

## macOS: "could not open interface for exclusive access"

The error ends with `(error 0xe00002c5)`: another program on the Mac has
the scanner open, and macOS lets only one program use it. It is not a
matter of permissions.

1. Quit the programs that may hold it:
   - **Epson Event Manager**, which Epson Scan 2's installer adds. It runs
     in the background, for the scanner's buttons, and starts with the
     session: quit it, and remove it from System Settings → General →
     Login Items.
   - **Epson Scan 2**, **VueScan**, another **plenka** (the command line
     and the interface at the same time).
   - **Image Capture**, **Preview** and **Photos**, which open the scanner
     through Epson's driver. In Image Capture, select the scanner and set
     what connecting it opens to **No application**.
2. Unplug the scanner and plug it in again, then try once more.

To see which of them are running, in the Terminal:

```sh
ps aux | grep -i -E 'epson|vuescan|plenka|image ?capture' | grep -v grep
```

## The scanner is not listed

- **Linux**: the udev rule is missing, or the scanner was not plugged in
  again after installing it. See [Installing](install.md#linux).
- **Windows**: the scanner is still on Epson's driver. `plenka list` shows
  the driver; install WinUSB with Zadig, see
  [Installing](install.md#windows). If it is on WinUSB already and does not
  open, another program is probably using it.
- Check the cable and that the scanner is on: `plenka list` shows every
  connected Epson device.
- `unknown` after the identifier: plenka does not know this model yet.
  See [Getting your scanner supported](new-scanner.md).

## Infrared cleaning is refused

Silver B&W film blocks infrared, so Digital ICE cannot see dust on it:
`--ice` is refused for B&W before the scanner is touched. Use **Dust
specks** (`--dust`) instead. Chromogenic B&W films (Ilford XP2 and the
like) have no silver: scan them as color negatives with infrared cleaning,
and turn **Saturation** down to -1 for a gray positive.

There is no infrared pass for film on the glass either: the scanner's
infrared works in the holders' area only.

## Frames are missed or cut wrong

- Give the film's format (**Format**, `--frame-size`): touching frames are
  split and blank ones kept.
- In the interface, move, resize or draw the frames on the preview before
  scanning.
- After the scan, the **Negative** view shows how the crop fell; drag the
  outline to set the picture by hand.

## Many frames are marked dusty

Clean the strips (blower, antistatic brush), clean the holder (Epson's
holders collect dust), and scan the dusty frames again: `scan-frames`
prints the command for each one.
