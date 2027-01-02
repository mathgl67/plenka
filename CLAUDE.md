# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

plenka (formerly escil) is a Rust film-scanning tool, written without
SANE; its drivers support Epson scanners and, experimentally, Plustek's OpticFilm 135, 135i, 8200i and 8300i, and Canon's FS4000US. Development targets the Perfection V850 Pro (USB 04b8:0151,
the same scanner as the V800). The protocol code is ported from the
LGPL-2.1 Epson Scan 2 sources, so the project is LGPL-2.1-or-later.
- The Epson Scan 2 tarball is in `src/`, unpacked in
  `vendor/epsonscan2-6.7.94.0-1/`. Both are gitignored.
- Read `vendor/.../ES2Command/Src/Command/ESCI/` and
  `Resources/Models/ES00FE/` before guessing protocol behavior.

## Commands

```sh
cargo build --release                        # binary: target/release/plenka
cargo test                                   # all crates
cargo test -p plenka-filmscan midtone        # one test (substring of its name)
cargo test -p plenka-roll rendering_is_unchanged   # golden hashes of a synthetic roll
cargo test -p plenka-roll detection_on_the_sample  # frame detection on the captures/ previews
cargo test --release -p plenka-gui shots -- --ignored --test-threads=1   # pictures of the interface in target/plenka-gui-shots/
cargo test --release -p plenka-filmscan kernel_speed -- --ignored --nocapture   # filter times (PLENKA_SIMD=scalar to compare)
cargo clippy --all-targets                   # keep it warning-free
cargo build -p plenka-gui --no-default-features   # without the graphics card (feature `gpu`)
PLENKA_TRACE=1 target/release/plenka info      # print every USB exchange
```

- **Formatting:** do not run `cargo fmt` on whole crates. The code is
  not rustfmt-formatted, and it would reformat unrelated files; format
  only what you touch, by hand.
- **Test speed:** `[profile.dev]` is at `opt-level = 1` for every crate:
  unoptimized, the suite takes ten times longer and the interface's tests
  miss their limits. Optimizing our crates alone gains far less.
- **Hardware:** commands that open the scanner (`info`, `scan`,
  `scan-frames`, `dev …`) need it plugged in and free. Only one program
  can hold it: VueScan or a user's running plenka make it busy.
- **Other people's processes:** never kill a process you did not start;
  ask the user to close it.

## Architecture

Five crates (Cargo workspace):

- **`plenka-drivers`:** the scanner drivers (formerly `plenka-epson`): USB
  transports (one scripted, for the tests), the models' table, Epson's ESC/I
  (V850), the V600's host-based driver, Plustek's OpticFilm.
- **`plenka-filmscan`:** processing, no hardware: frame detection, negative to
  positive, crop, perspective, infrared cleaning, tone, masks, retouching,
  borders, on planes of `f32`.
- **`plenka-roll`:** rolls: everything the `plenka` command does besides
  parsing its command line, as a library the GUI uses too. Settings
  (`plenka.toml`), scanning, conversion in two passes, TIFF, DNG, the user's
  recipes, signatures, borders and presets.
- **`plenka-cli`:** the `plenka` binary: `main.rs`, clap commands and dispatch
  to `plenka-roll`; `dev.rs`, protocol tools under `plenka dev`.
- **`plenka-gui`:** the `plenka-gui` interface (eframe/egui 0.38).

Each but `plenka-cli` has its own `CLAUDE.md`, module by module: read it
before working there, keep it up to date with the change, and put a new
module's lines there, not here.

What holds across the crates:

- **Same bits:** outputs do not depend on threads, vector instructions nor the
  graphics card (screen only). A setting read by a render step goes in its key
  (`Steps::keys`), which does not compile without it.
- **Files:** every one kept is written through `plenka-roll`'s `atomic.rs`; the
  user's own through `config.rs`, their comments kept.
- **Reports:** nothing in `plenka-roll` prints: `&dyn Report`
  (`progress.rs`). A slow step stops when asked (`Stop`) and has a
  `perf::stage`.
- **Texts of the interface:** `tr!`, with their French in
  `plenka-gui/i18n/fr.toml`; `plenka.toml` and the report's lines stay English.
- Ideas from darktable and Ansel (GPL-3) are taken, never their code;
  LightCraft (`src/lightcraft`, MIT/Apache) and optiscan135 (MIT) may be
  adapted with credit. SANE's code is GPL-2.0: never port it.

### Data conventions

- **Raw scans:** linear 16-bit TIFFs of transmission. Color negatives
  use film type "negative", which is per-channel exposure in the
  scanner. B&W uses raw transmission.
- **Infrared:** `<name>-ir.tiff` next to a scan is its infrared pass.
  `convert` finds it by name.
- **Camera raws:** `<name>-raw.dng` next to a scan is the camera's raw file it was made
  from (`plenka import --keep-raw`).
- **Positives:** carry an sRGB or gray ICC profile.

## V850 facts that are easy to get wrong

- **Focus:** `ESC p` is ACKed but ignored. Focus follows the area:
  `--source holder` (area 1) is set for the holders, `--source glass`
  (area 2) for film on the glass.
- **VueScan gets no extra exposure:** its "analog gain" and
  `RGBExposure` are `ESC z` gamma-table slopes, a digital gain.
  `docs/vuescan.md` has the measurements.
- **Gamma tables persist:** the scanner keeps the last `ESC z` tables,
  even through `ESC @`; Epson Scan leaves inverted ones. `scan_image`
  sends master, R, G, B tables and the identity `ESC m` every time
  (`docs/epsonscan.md`).
- **Holder black levels:** about 0.0006–0.0008 for the 120 holder and
  0.0002 for the 35 mm holder. `scan-frames` measures it on the preview.
- **Infrared and B&W:** silver B&W film blocks infrared, so `--ice` is
  refused there; use `--dust`.

## Sample scans (`captures/`)

`captures/` holds about 9 GB of reference scans (film rolls, protocol
tests, VueScan comparisons). Only the READMEs, `filetable.py`,
`usbseq.py` and `SHA256SUMS` are versioned.
- Each folder's README gives the film, holder slot, frame areas, black
  level, the commit and command (escil, plenka's former name, in the
  older ones), and the findings. Use these rolls
  to check rendering changes.
- New samples go in a dated folder with a README in the same style. Then
  run `python3 -I captures/filetable.py` and regenerate `SHA256SUMS`.
  Add the roll's preview and its detected areas (once checked by eye) to
  `ROLLS` in `scanning/tests.rs`.
- **Regression check:** convert a roll before and after a change. A
  refactor must give byte-identical outputs (compare checksums). The
  golden test `rendering_is_unchanged` (`convert/tests.rs`) checks the same on
  a synthetic roll; update its hashes only for an intended rendering
  change, after checking it on these rolls. The hashes are checked on
  Linux only: macOS and Windows maths libraries differ in the last bit.
- **Untrusted input:** a roll's folder and the scanner's answers may be wrong:
  sizes read from them are checked before allocating (`tiff::parse_within`,
  `esci::job::check_size`), text goes to the terminal through
  `progress::printable`; the `damaged_*` tests change bytes by a fixed seed.
- **Before 0.6.0:** `docs/before-0.6.0.md`, what the user has to try by hand; not tagged until
  it is gone through.
- **Release:** a tag `v*`, the workspace's version, runs `ci.yml` first;
  the archives hold `THIRD-PARTY.txt` (`licenses/third-party.py`).
- **Workflows:** actions pinned to commit SHAs (dependabot proposes updates);
  `release.yml` uses no cache, and publishes `SHA256SUMS` and an attestation.
- **Audit** (`.github/workflows/audit.yml`, `deny.toml`): `cargo deny check
  advisories` (RustSec) when the dependencies change, every Monday and before a
  release.
- **macOS application** (`macos/`): `bundle.sh` makes `plenka.app`
  (`plenka-gui`, ad hoc signature, Apple Silicon only) in a `.dmg`, run by
  `release.yml`; on a branch, the workflow only builds it, to check it.
  `plenka.icns` is made from the logo with the margin of macOS icons:
  `magick -background none -density 384 assets/logo.svg -resize 824x824
  -gravity center -extent 1024x1024 -depth 8 PNG32:icon.png`, then Pillow's
  `Image.open("icon.png").save("macos/plenka.icns")`.
- **Flatpak** (`flatpak/`): `build.sh` makes `target/flatpak/plenka.flatpak`
  (`flatpak-builder`, without network: `cargo-sources.py` lists `Cargo.lock`'s crates).
  `release.yml` attaches it. Before a tag, its version and date go in the metainfo's
  `releases`, without `type="development"`: the workflow checks it. In the sandbox (`plenka_roll::sandbox`), the trash and the sleep go through
  portals, and the configuration folder is `~/.var/app/<id>/config/plenka`.
- **Nightly:** `gh workflow run release.yml` on main replaces the public
  `nightly` prerelease (`plenka_roll::VERSION` then has the commit).
- **CI** (`.github/workflows/ci.yml`): build and tests on Linux, macOS
  and Windows, clippy on Linux (the GUI without `gpu` too), a check with the
  oldest Rust allowed (`rust-version`), coverage (cargo-llvm-cov: summary on the
  run's page, HTML report as its artifact, `--fail-under-lines 97`; raise
  the floor and the README's badge together) and `cargo package --workspace`.
  Measure as CI does: `cargo llvm-cov clean --workspace` first (old
  profiles inflate the count), then `RAYON_NUM_THREADS=1 cargo llvm-cov
  nextest --workspace --no-report` (threads sharing the counters made it up
  to 60 times slower) and `cargo llvm-cov report --summary-only
  --ignore-filename-regex 'src/main\.rs|plenka-filmscan/src/gpu/'` (its `IGNORED`:
  without it the figure is lower), in a worktree without `captures/` (CI
  has none: the sample-roll tests skip there).
- **Detection check:** `detection_on_the_sample_rolls_is_unchanged`
  (`scanning/tests.rs`) runs frame detection on each roll's preview and
  compares with the areas in its README. Where `captures/` is absent it
  skips the rolls and passes.

## Repository rules

- **License headers:** every `.rs` file starts with
  `// SPDX-License-Identifier: LGPL-2.1-or-later` and
  `// Copyright (C) 2026 mathgl67`; code ported from Epson Scan 2 adds a
  line crediting SEIKO EPSON. A new file gets the same.
- **crates.io:** the five crates publish together (one workspace
  version; path dependencies carry `version`). Each crate has a `COPYING`
  symlink and a README (the binaries use the root one). CI runs
  `cargo package --workspace`; files read with `include_bytes!` must be
  inside their crate. Publish in dependency order: `plenka-filmscan`,
  `plenka-drivers`, `plenka-roll`, `plenka-cli`, `plenka-gui`. All are named
  `plenka-*` (`filmscan` and `plenka`, 0.2.0 on crates.io, were renamed
  after it; `plenka-epson`, 0.3.0, became `plenka-drivers`).

- **Commits:** `git commit --no-gpg-sign` (the user's rule). Keep the
  co-author trailer.
- **Staging:** stage files by name, never `git add -A`. Large scan
  outputs (`out.tiff`, captures) must not be committed.
- **Docs:** user-facing options and the interface are documented in the
  user guide, `book/` (mdbook 0.5, published to GitHub Pages by
  `.github/workflows/book.yml`; `book/build.sh` builds it into
  `book/site/`; `book/versions.sh`, what is published: the latest release's at
  the root, `main`'s under `dev/`, the earlier ones by number). `book/en/src` and `book/fr/src` have the same files and
  are kept in step: a change goes in both; the French names the buttons as
  `plenka-gui/i18n/fr.toml` does. The French sources keep ordinary spaces:
  `book/french.py` (an mdbook preprocessor, needs python3) puts the no-break
  ones; `theme/french.js` translates mdbook's own texts. It is laid out by what the reader wants:
  getting started, how-to pages (one task each, the interface first, then
  the command line), understanding (`conversion`, `infrared`,
  `performance`), reference (screens, commands, files), help. A fact has
  one page, the others link to it; a section moved gets a line in
  `[output.html.redirect]` of both `book.toml` (accents percent-encoded).
  After a change: `book/build.sh && python3 -I book/check.py` (links, anchors,
  redirects, the two languages in step; `book.yml` runs it) and `cargo test -p
  plenka-cli the_guide` (every option in its page). Examples: `2026-014/` is a
  color roll, `2026-015/` a black and white one, `2026-016/` slides.
- **The guide's pictures** (`book/*/src/images/*.webp`, the same names in
  both languages) are the user's photographs, all rights reserved
  (`book/PHOTOS.md`: which, and how they are made). Never a picture with a
  person in it, however small (look at 100%), nor any from
  `captures/film/jmk`. Screenshots come from the `shots` test, on a copy of
  a roll: `PLENKA_GUI_ROLL`, `PLENKA_GUI_PREVIEW`. `README.md`
  stays short (overview, install, a link to the guide). Protocol findings
  go in `docs/`.
