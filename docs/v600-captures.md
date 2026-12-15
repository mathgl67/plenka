# Captures needed for a Perfection V600 driver

The V600's motor, lamp and calibration are driven by the computer
(`docs/v600.md`), so plenka must copy what Epson Scan does. A wrong motor
value can drive the carriage into its stop. These captures are what makes
a driver reasonably safe; they cannot make it risk-free.

Tick them off as they are done.

## How to record

- **One file per line below**, named after it (`v600-a1-cold-start.pcapng`).
  Start recording before the program, stop about 10 s after the carriage
  is back home.
- **Whole transfers.** usbmon cut them at 245,760 bytes, and the
  calibration reads are about 262,656. Use USBPcap in the Windows guest,
  with the snapshot length and the buffer at 1 MB or more. This has not
  been tried: send A1 first, to check it. (`usbseq.py` reads usbmon files
  only and will need to learn USBPcap's format.)
- **Only the scanner.** Choose the scanner alone in USBPcap. Files with
  other devices can hold private data.
- **Never** unplug the scanner or force an error while the carriage moves.

Note for each: program and version, resolution, position and size of the
crop, film type, holder, and any odd noise. Keep the scanned image as a
48-bit TIFF. The files go in `captures/dumps/`, described in its README.

## A. Safe movement

Epson Scan, Professional mode, film holder, 48-bit color negative, every
correction off. A2 is the reference: change one thing at a time from it.

- [ ] **A1** Cold start: power unplugged for 10 s, plugged in, program
  opened, a preview, program closed
- [ ] **A2** Reference: crop of about 24x36 mm in the middle of the holder,
  3200 dpi
- [ ] **A3** A2 again, nothing changed (tells noise from settings)
- [ ] **A4** A2, crop at the very top of the film area
- [ ] **A5** A2, crop at the very bottom
- [ ] **A6** A2, crop moved sideways only
- [ ] **A7** A2, crop twice as tall
- [ ] **A8** A2, crop twice as wide
- [ ] **A9** A2, cancelled during the scan with the program's button
- [ ] **A10** The whole film area at 300 dpi

## B. Resolutions

A2's crop at each. Leave out those you can do without: plenka can scan
higher and reduce.

- [ ] **B1** 400 dpi
- [ ] **B2** 800 dpi
- [ ] **B3** 1200 dpi
- [ ] **B4** 1600 dpi
- [ ] **B5** 2400 dpi
- [ ] **B6** 4800 dpi
- [ ] **B7** 6400 dpi
- [ ] **B8** 6400 dpi, crop at the very top (as A4)
- [ ] **B9** 6400 dpi, crop at the very bottom (as A5)

## C. Calibration and film modes

- [ ] **C1** A2 as positive film
- [ ] **C2** A2 in 16-bit grayscale
- [ ] **C3** A2 with an empty holder
- [ ] **C4** A2 with Digital ICE (Epson's infrared has not been captured)
- [ ] **C5** A2 with infrared cleaning in VueScan, its raw file kept

## D. Optional

- [ ] **D1** Reflective, small crop, 300 dpi
- [ ] **D2** Reflective, small crop, 1200 dpi
- [ ] **D3** A scan after the scanner has gone to sleep
- [ ] **D4** A film scan with the document mat left in the lid: how the
  error is reported

## If time is short

A1 to A9, C3, C4 and the one resolution you use most.
