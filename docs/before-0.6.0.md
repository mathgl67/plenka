# To try before releasing 0.6.0

What the tests and the simulators cannot tell. Tick a line once it is tried, with the date;
what goes wrong is put right before the tag `v0.6.0`.

## On the copy stand, a film under the camera

With the D750, then the X-T3 (its aperture ring on A).

- [ ] **Check the parallelism** (Vérifier le parallélisme). Focus first, at the aperture used
      for the roll. Tilt the film on purpose, right side further, then the left, the top, the
      bottom: the side told is the right one each time, and the number falls as the tilt does.
- [ ] **Stop** (Arrêter) during the check: the panel is free at once, and **Focus** works again.
- [ ] Once both ways are **parallel**, take a frame: its four corners are sharp at 1:1. If they
      are not, or if "parallel" cannot be reached, what is allowed is wrong (`ALLOWED` in
      `plenka-roll/src/camera/tilt.rs`, an estimate).
- [ ] **Set the exposure** (Régler l'exposition), begun far too dark (about 1/1000 s), then far
      too bright (about 2 s): the same speed both times, within 2/3 of a stop.
- [ ] **Stop** (Arrêter) during that search: the speed of before is back.
- [ ] On the D750, the lens far from the film's place: the first **Focus** (Mise au point) has the camera
      focus by itself, then searches; the second only searches.
- [ ] **Focus** (Mise au point): when it says **Sharp**, the middle is sharp at 1:1 in the
      frame taken. Frame 4 of the first trial (2026-12-31) was soft there.
- [ ] A film photographed over its whole width, perforations included: the automatic crop
      leaves the picture alone (tried on made-up pictures only).
- [ ] The camera's own button, with the Scan screen connected: the frame joins the roll.
- [ ] A whole roll, one exposure for all: the frames look alike once inverted.

## With each camera, without a film

The guide's page "Test your camera", its commands one after the other.

- [ ] The **D750**: steps 2 and 3; its settings are as before, and the files `camera-….txt` hold neither
      its serial number nor a name.
- [ ] The **X-T3**: the same.
- [ ] The **RX100**, its USB setting on MTP: step 2 tells its name, then that it takes no order from
      the computer; on **Scan**, **Camera**, **By USB**, **Connect the camera** says so too.

## On the scanner

- [ ] **Turn the preview** (R), then scan the frames: they are the ones outlined, numbered as
      usual.
- [ ] **Even out** (Égaliser les vues) on a color roll: the default, 0.5, suits.
- [ ] The USB reads and writes were moved to one place on 2027-01-01. On the V850:
      `PLENKA_TRACE=1 target/release/plenka info`, then, from `PLENKA_TRACE=1
      target/release/plenka-gui`, a preview of the holder and one frame scanned. The same on the
      V600, the Canon or a Plustek at hand.
- [ ] Two scanners connected: the one chosen makes the preview and the frames.
- [x] A scan from the Flatpak (told on 2026-12-31).
- [ ] A Canon FS4000US: the preview of the **xpan** format has no black line across the
      pictures; that of the empty slide holder finds no frame.
- [ ] The same with four slides: light, colors, sharpness and infrared cleaning.
- [ ] The same with a panoramic picture in color, infrared cleaning on.
- [ ] A V600: Ctrl+C during a scan sends its carriages home (issue 1).

## On the computer

- [ ] On the sheet, one frame selected: the panel sets that frame, and **Whole roll** (Tout le
      rouleau) or Escape goes back to the roll. It suits over a whole roll's work.
- [ ] The keys (F1), on your own keyboard: a letter, a digit, a sign and an F key given to
      actions, and seen to work; one given back. Compare (A) held, with another key too.
- [ ] The list of actions (Ctrl+Shift+P, Ctrl+Maj+P): an action by its name; closed and opened
      again after a restart, the last ones first.
- [ ] A number typed in the settings, with a comma; the wheel over the panel scrolls it.
- [ ] **Import pictures…** with JPEGs or TIFFs from a lab.
- [ ] **Highlights** and **Shadows** (Hautes lumières, Ombres; group Tone) on a sky too light
      and on a dark foreground: no halo along the edges.
- [ ] **Notify when a scan or an export ends** (Prévenir à la fin…; the gear's menu), then a
      long scan with another window in front: one notification. From the Flatpak too.
- [ ] **Toning** (Virage) on a black and white roll: selenium, sepia, gold, and both baths
      as you expect them on paper; the exported JPEG looks as the frame view does.
