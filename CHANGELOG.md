# Changelog

## 0.2.0 (2026-12-14)

### Interface (`plenka-gui`)

- In English and French: the language follows the system, or the **?**
  menu.
- Light and dark themes (the sun or moon at the right of the top bar), and
  a logo.
- Keyboard and mouse throughout, listed by F1:
  - Left, Right, Up, Down, Home, End through the light table's frames;
    Enter shows a frame large, Escape goes back.
  - E, T, S, L make Exposure, Contrast, Saturation or Local tone the
    active setting; Page Up and Page Down move it a step (Shift: a fine
    step); the wheel over a setting does the same.
  - V switches between the whole roll's settings and the selected
    frame's; R and Shift+R turn a frame; Ctrl+C and Ctrl+V copy a frame's
    settings to another; a menu on each frame of the light table.
  - Ctrl+P previews the holder for the next batch, Ctrl+Enter scans it,
    from any screen; Ctrl+I opens the Information tab, Ctrl+L the light
    table, even while typing.
  - + and - (or Ctrl+wheel) size the light table's frames.
- Compare shows both sides the same way round when a frame is mirrored or
  turned after the "before" was kept.
- Faster: previews and the frame view stop a render that a newer change
  has made useless; large scans are measured fewer at a time; one core is
  left to the interface.

### Conversion

- `--clarity`: local contrast at mid scale, without halos or grain (off
  by default).
- Processing runs in parallel; outputs are identical to 0.1.0's. Sample
  rolls convert 3 to 4 times faster, deskew of grainy 4x5 sheets at
  2800 dpi about 12 times.

### Scanning

- The scanner gets identity gamma tables before every scan: after Epson
  Scan, which leaves inverted ones in the scanner, plenka's scans came out
  inverted.
- Frame detection: a 4x5 sheet whose film base does not show is detected
  whole; open glass past a strip's ends is no longer taken for film.

### Windows

- The binaries no longer need the Visual C++ Redistributable, and the
  interface opens without a console window.
- `plenka list` shows the scanner's driver and points to Zadig when it is
  not WinUSB.

### Documentation and packaging

- A user guide in English and French: <https://mathgl67.github.io/plenka/>.
- The crates are published on crates.io: `cargo install plenka plenka-gui`.
  The command's crate is now named `plenka`. Rust 1.96 or later.
- Every source file carries an SPDX license header (LGPL-2.1-or-later).

## 0.1.0 (2026-12-14)

First release: scanning with the Epson Perfection V850 Pro (frame
detection, Digital ICE), conversion of color and B&W negatives, the
`plenka` command and the first `plenka-gui`.
