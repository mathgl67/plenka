# Epson Scan on the V850: what it sends

USB captures of Epson Scan 1 and Epson Scan 2 on Windows (in a KVM
guest, recorded with usbmon on the Linux host), one preview and one
scan of a color negative in the 35 mm holder each:
`captures/dumps/epsonscan.pcapng` (Epson Scan 1) and
`captures/dumps/epsonscan2.pcapng` (Epson Scan 2), scanner at USB device 22.

## Epson Scan 1

```
ESC @                          initialize
ESC e 01                       TPU area 1
ESC m 20 00 00 00 20 00 00 00 20   identity matrix (preview only)
ESC z R/G/B                    preview: near identity (R a step lower
                               from 15, G a step higher from 29)
                               scan: inverted curves (R 255 251 161 91
                               49 16 0 0 every 32 values)
FS W                           300 dpi, color 0x13, preview 8 bits,
                               scan 16 bits, gamma 0x04, film type 0,
                               color correction 1 (preview) / 0 (scan)
FS F, FS G                     data
ESC ), ESC @                   at the end
```

## Epson Scan 2

```
ESC @, ESC I, FS I, FS F       on opening
ESC e 01 05 01 05 00           it tries the sources
ESC 0xE2 (GET_LOGINFO)         twice: usage counters
ESC e 01
ESC z R/G/B                    preview: identity
ESC z M                        scan: one inverted master table
                               (255 244 147 86 48 18 0 0 every 32)
ESC m (identity)               both
FS W                           preview 300 dpi 8 bits, scan 600 dpi
                               16 bits; gamma 0x04, color correction 1,
                               halftone 1, film type 0
FS G                           data
ESC @, ESC e 01                after the scan
```

The V850 ACKs the master table in color mode, and it applies to all
three channels: the 16-bit scan data comes out inverted.

## Findings

- **Neither uses the scanner's negative mode.** Both scan film as a
  positive (film type 0, gamma 0x04) and invert it with the gamma
  tables, at 16 bits too.
- **The gamma tables survive `ESC @`.** Both programs end with `ESC @`,
  yet a plenka scan made after Epson Scan, sending no tables, came out
  inverted. plenka therefore sends its own tables (master, R, G, B:
  identity, or `dev scan --table-gain`) and the identity matrix before
  every scan.
