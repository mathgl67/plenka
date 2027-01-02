# Changelog

## 0.6.0 (not released)

- **Even out** (`--frame-exposure 0..1`): each frame's automatic exposure goes part of the
  way from the roll's to its own, the film base, contrasts and colors staying the roll's.
  0.5 by default on negatives: rolls converted again look different, but for the frames set by
  hand; 0 renders them as before. Slides keep one exposure for the roll. **Adapt frames** (`--adapt`) now moves the black and white points only.
- **Canon CanoScan FS4000US** (USB), experimental: strips of six negatives, with
  infrared, panoramic pictures (24x65) put together from pieces, and, not tried with film yet,
  the holder of four slides. With or without a preview.
- **Plustek OpticFilm**, still experimental and never tried by plenka on a scanner: the
  **8300i** is added (1200 and 3600 dpi, with infrared); the **135i** scans at 7200 dpi, without
  infrared, in about 9 minutes and with 4.6 GB of memory; the infrared of the 135i and 8200i is
  laid on the color, where the dust was up to 2 pixels aside; the 8200i exposes dense film longer.
- **Turn the preview** (R, Shift+R) on the Scan screen: the holder is seen turned by
  quarters, on the screen only; the scans stay as they are.
- **Import pictures…** (`plenka import`): JPEGs and TIFFs a lab or another program made
  are brought into a roll. Positives are shown as they are; negatives are inverted as
  plenka's own scans, with the infrared of a four-channel TIFF. Pictures dropped on the
  window are imported too.
- **Import a camera's raw files** (NEF, CR3, ARW, DNG…): film photographed with a digital
  camera. The holder around it is cut off, the resolution is measured on the pictures'
  edges, exposures that differ are made alike, film that saturates the sensor is told, and
  `--keep-raw` keeps the raw files in the roll as DNG. Color negatives are experimental.
  Bayer and X-Trans (Fujifilm's) sensors are read.
- **Film photographed frame by frame**: the Scan screen takes a camera in the scanner's
  place, watching the folder its program saves in; each picture joins the roll as it comes
  (`plenka import --watch`). Tried with a Nikon D750 and gphoto2: reports on
  other cameras are welcome.
- **A Nikon or a Fujifilm driven by USB** (tried on a D750 and an X-T3): live view, as a positive and magnified, focus,
  aperture, shutter speed, ISO and release from the Scan screen, without a memory card.
  **Set the exposure** searches the shutter speed by a few test pictures (not tried on a real
  film yet); the dials go by a third of a stop or a stop; the camera focuses by itself if it
  can, then the focus is searched on the film's grain, and said sharp or not.
  **Check the parallelism** says which side of the film is further from the camera, to set a
  stand up (tried on simulated cameras only).
- **Canon EOS, Sony Alpha** (in PC Remote), **Olympus OM-D and OM System, Panasonic GH5 and G9**
  driven by USB as well, experimental: made from what libgphoto2 knows of them, never tried on a
  camera yet. An Olympus needs a memory card, where its pictures stay. Canon's EOS M and
  PowerShot, and the other Lumix, are not driven.
- **Your camera can be tried**, whatever its make: `plenka dev camera --record` writes down what
  goes through its cable, without the pictures, the serial number nor your name, for a
  driver to be made from. One plenka does not drive says so. See "Test your camera" in the guide.
- **Automatic crop**: the picture's edge is found beside perforations that let the bare light
  through, as on film photographed with a camera, and up to 6 mm in, for film photographed
  over its whole width. Black strips left on some scans are gone too.
- **The guide says which side of the film to scan**: the emulsion towards the
  sensor or the lens.
- **Several scanners connected**: the Scan screen chooses one, and scans the frames on the
  preview's. `--device` also takes the USB port shown by `plenka list`
  (`04b8:0151@1.4`), for two of the same model: `VID:PID` alone is refused then.
- **Ctrl+C stops a scan cleanly** on the command line, between two blocks, the scanner's
  carriages sent home; so does SIGTERM. A second one quits at once. The exit code
  is then 130 (143), not 0. A V600 was left stuck. Thanks to afternoonwork (issue #1).
- Two weaknesses of the library plenka-gui speaks to the desktop with are fixed
  (RUSTSEC-2026-0740 and 0741).
- **A Flatpak** for Linux is attached to the releases; the udev rule is still to be installed
  on the system.
- **The selection says whose the settings are**, at every step: a frame selected on the
  sheet, its own; none, the whole roll's. Before, one frame selected on the sheet left the
  panel to the roll.
- **Numbers can be typed** in the settings, the crop and the masks: a click on one had no
  effect. A decimal comma is taken too.
- **The wheel scrolls the panel**, and moves a setting only with Ctrl held: it changed
  the exposure of the roll by surprise.
- A frame large is turned, mirrored, rejected and deleted from the bar, and says when it is
  rejected. Escape and Enter put the variants and the comparison down before going back to
  the sheet; cropping, the keys of the settings no longer act on what is not shown.
- **Highlights** and **Shadows** (`--highlights`, `--shadows`): the light areas alone darker
  or lighter, or the dark ones; a pale sky gets its clouds back. Off by default. The balances
  that had these names, in Color, are now **Shadow balance** and **Highlight balance**.
- **Toning** of black and white (`--toning`): selenium, sepia, gold, selenium and gold, or your
  own tints for the shadows and the highlights. Off by default.
- **Notify when a scan or an export ends** (in the preferences, off by default): a
  notification of the desktop, when another window is in front. Linux and macOS.
- After an export, a button opens the **contact sheet**: it is at the roll's root, and only the
  positives' folders could be opened.
- In **Print**, Up makes the picture lighter and Down darker, as everywhere else.
- The curve's graph is as wide as the panel, and seen whole.
- French texts reread, in the interface and the guide: clumsy or ambiguous phrases put right.
- The Scan button, its progress and its messages stay in sight at the bottom of the Scan panel.
- A roll's `plenka.toml` that cannot be read is no longer written over with other settings.
- `plenka` no longer crashes in the middle of its work when the program reading its
  messages (`2>&1 | tee`) ends first.

## 0.5.0 (2026-12-28)

### Coming from 0.4.0

- **Slides look different**: those scanned on a V700, V750, V800 or V850 have the
  scanner's own colors corrected. `--slide-color 0` (**Slide colors**) renders them
  as before.
- **Signatures are the roll's**, no longer the export recipe's, as are the new
  borders: choose them at the Export step. A recipe of 0.4.0 that names a signature
  still signs with it, until the roll chooses another.
- **An export keeps the other files of its folders**, which it used to empty.
- **Older versions may not read a roll again**: 0.4.0 refuses a `plenka.toml` with a
  key it does not know (`reference`, written when a frame is set by eye,
  `perspective`, `border`…) or a contrast past 1.

### One column for every step

- A column at the left leads through the work: **Scan**, **Sheet** (the light
  table), **Frame** and its tools, **Info**, **Export**. It replaces the tabs, the
  buttons between screens and the second bar. Ctrl+1 to 5 go to its steps.
- The step says whose the settings are, and the panel writes it under its title:
  the whole roll's on the sheet, the frame's own on a frame or with a tool. There
  is nothing to switch any more, nor a V key; the variants change the frame alone.
- **Info** has one form: the roll's, or the selected frames'; what is noted of each
  frame is under it on the sheet.
- **Export** says what is written, how it is dressed and where; its button stays at
  the foot of the panel.
- One bar: the roll's menu, which now holds **History**, undo and redo, and what the
  step needs. **Positive**, **Negative** and **Before/after** (it was **Compare**)
  are one choice; what is seen with the picture, and its background, are in **Show**.
- A tool's key works from the sheet too: the frame selected opens with it.

### A frame set stays set while the roll is scanned

- A frame given a tone or a color of its own keeps the roll's analysis it was set
  on (`reference` in `plenka.toml`): the frames scanned after it no longer change
  it, on the screen nor in the export. The others follow the roll.
- Marked **off the roll** once the roll has moved, it is brought to it on request,
  its look kept or its settings.
- While a batch is scanned, its frames to come count as the holder's preview shows
  them: the first frame starts near its look with the whole load, and turns over less as the
  others come.
- **Leave out of the roll's analysis** (`uncounted = true`), for a leader or a
  test chart.

### Print, as under the enlarger

- **Print** (T), in the frame view: the exposure in stops (1/3, 1/6, 1/12; more
  darkens) and, in black and white, the paper's grade by halves, 00 to 5. A grade
  holds the highlights the exposure found.
- Test strips: seven exposures or seven grades, across the whole picture or of one
  place again and again; a click takes one.
- The variants (black and white) and the masks can count in the same stops:
  **EV** or **Stops**.

### Tone

- `--contrast` goes from -1.5 to 4 (it was -1 to 1), as soft and as hard as the
  papers of a darkroom; what was allowed renders the same. The slider still goes
  from -1 to 1, its box takes the rest.

### Raw scans protected

- **Protect the scans…**, in the roll's menu: a window that protects, checks and
  repairs them; the bar says when the protection is out of date.
- `plenka protect` writes parity beside a roll's raw scans, from which parts a
  disk lost over the years can be made again: 10% of their size and enough for a
  whole frame at least, or that alone (`--parity frame`). The files are PAR2: any program that reads it
  checks and repairs the roll, without plenka.
- `plenka verify` checks the scans, and names those damaged or missing; when they
  were last found intact is kept. Each scan is read once, even when a whole roll
  was scanned again since.
- `plenka repair` makes these again, exactly as they were, and keeps the damaged
  files beside them; frames renumbered since keep their new numbers.

### Perspective

- Leaning walls put upright, in the crop tool (C): **Straighten by itself**,
  by the picture's straight lines, **Verticals only**, **Draw lines** (P) along
  what should be straight, sliders for both tilts and a stretch. The first
  leaves a picture alone, and says why, when its lines are too few or do not
  agree.
- `--perspective` (`V,H[,F]` or `auto`) and `--stretch` at the command line
  and in `plenka.toml`; off by default. On DNG too.

### Presets

- Settings kept under a name, for any roll: **Presets**, at the top of the
  settings, lays one on the whole roll or on the frames selected. It changes
  the settings it holds, and leaves the others; one undo takes it back.
- **Save these settings…** keeps those changed, each ticked or not; **Manage
  presets…** renames, copies and removes them (`presets.toml` in the
  configuration folder). Five come with plenka.
- `plenka presets` lists them; `--preset`, on `convert` and
  `scan-frames --convert`, uses them.

### Export

- The positives say in EXIF too, not in XMP alone, the camera, lens, aperture,
  speed, sensitivity, date, author and description of the roll's information:
  more viewers and galleries show them (a DNG has all but the camera there).
- A DNG holds a preview: file managers show the picture, where they showed
  nothing.
- `{film}`, `{camera}`, `{date}` and `{recipe}` in the positives' names; what the
  information does not say is left out with its separator.
- A border around the positives, of any color, wider at the bottom if asked,
  with a thin line whose edge can be uneven, as that of a negative carrier
  filed by hand. None by default; never on DNG.
- The signature and the border are chosen by the roll, no longer by the export
  recipe: **Signature** and **Border** at the Export step (`signature` and
  `border` in `plenka.toml`), and other ones, or none, for the frames selected.
  They go on all the files but the DNG ones, or on those of some recipes
  (`signature-on`, `border-on`). Recipes of 0.4.0 that name a signature still
  sign with it, until the roll chooses another.
- The borders are kept for all rolls in `borders.toml`, with a window to edit
  them (one removed can be put back) and `plenka borders` to list them; `--border`
  takes a name, or values such as `width=5,color=black`.
- A recipe can bring its files to a ratio (a square, 4:5…) without cutting the
  picture.
- The frames are shown with their signature and border at the Export
  step, on the sheet and large (this replaces the frame view's
  **Signature** button); the recipes' window shows a frame as the recipe
  writes it.
- A signature can be a caption **In the border**, under the photograph or over
  it (`place = "border"` in `signatures.toml`).

### Slides

- Slides scanned on a V700, V750, V800 or V850 have the scanner's own colors
  corrected: blues and greens are no longer dull, grays stay. **Slide colors**
  (`--slide-color 0..1`), 1 by default on slides: a roll converted again looks
  different; `0` gives it as before.

### Scanning

- The computer does not go to sleep by itself while the scanner works (on
  Linux, where there is systemd).
- A scan that would not fit on the disk is refused before it starts, with the
  room it needs.
- Holders that lay the strips across the scanner, as the Expression 1680's: the
  frames are found, numbered from left to right row by row, and the contact
  sheet and the strip by strip renumbering follow them.

### Interface

- A frame's menu also opens it large and mirrors it. Every tool can be taken from
  the negative, and goes back to the positive.
- **Renumber…**, in the roll's menu, gives the frames the numbers of the negative,
  for a film scanned from its last frame or emulsion side up: the last one
  first, strip by strip, from a number, or by hand, for the roll or the frames
  selected, shown in the new order before it is done. The scans are renamed, and
  each frame's settings and information follow; undo takes it back. At the
  command line, `plenka renumber`. On the contact sheet, a strip numbered
  backwards stays one strip, as the film lies.
- **Clipping** (J, or a click on the histogram's corners) shows on the picture
  where it is clipped: white in red, black in blue.
- A gray pipette by **Balance** (I): click what should be gray, and the balance
  makes it so without changing its brightness; on slides too, which had no
  pipette.
- Frames can be rejected (X, or their menu): dimmed, kept in the roll, and left
  out of every export, `plenka convert`'s too (`reject = true` in
  `plenka.toml`).
- **Dust** (D) shows on the picture what the infrared cleaning repairs, to set
  its threshold by.
- The values under the pointer, in the frame view: the positive's and the
  film's densities.
- The shadows and the highlights have a balance of their own (**Shadows** and
  **Highlights** in Color, `--balance-shadows`, `--balance-highlights`), for a
  cast that is not the same in both. On DNG too.
- The information offers the cameras, lenses, films, developers… of the rolls
  opened before.
- A mask can keep to the light or the dark tones (**Tones** in its settings,
  `tones=FROM,TO` in `--zone`): a gradient darkens the sky and leaves the tree in
  front of it alone.
- Cropping is the crop tool's alone, on the positive (C, or **Crop frame N…** in
  Geometry): the Negative view only shows where the crop fell. The outline, the
  angle and now the ratio are this frame's; **Use this ratio for the roll** gives
  the ratio to the others. The crop, the masks and the retouching have a
  **Done** button.
- The sheet's bar has a button to reject frames, and its **Show** menu chooses all,
  **Those kept** or **Those rejected**: with the rejected ones hidden, a frame rejected gives
  way to the next.
- Clearer words: **Ring** is now **Variants**, **Set as before** is **Compare from
  here**, a frame **set apart** has its **own settings**, "soft?" is "maybe soft";
  a line says what Shoulder, Keep hue and Adapt frames do.
- A first start offers **New roll…** (a name, and the folder to put it in,
  remembered) and **Open a folder of scans…**; a folder dropped on the window
  opens. The recent rolls show their frames, film and date.
- The Scan screen tells the frames' size, in pixels and on the disk, and how long
  the batch takes once this scanner was timed; what the preview is doing; which
  frames found are to be looked at before the scan. A preview made for another
  film or format is dimmed.
- The information's fields are in groups, and **As the last roll** fills in the
  camera and the film. The contact sheet's language is at the Export step.
- Masks: the brush that refines a circle or a gradient comes after its settings;
  **Clear all** says what it removed, there and in the retouching.
- The control that has the keyboard (Tab) is ringed, and the shortcuts still
  work meanwhile, but Enter, Space and the arrows, which are its own.
- The settings' panel: longer sliders, at the same place for the roll and a frame;
  a dot before the name of a setting changed, which puts it back, in place of the
  ticks, the arrows and **auto** (an **A** says it is automatic). **Advanced** is
  gone: its settings are in their groups, under **More…**, with a new group,
  **Film**. **Changed only** hides the others. <kbd>Shift</kbd> while dragging a
  slider moves it five times slower.
- An export replaces only the files it writes (the former ones go to the trash);
  it no longer empties the recipes' folders. The other files there are counted in
  the Export step, which can send them to the trash after listing them.
- One button exports, at the foot of its panel, and says the frames and the
  recipes.
- After an export: how many files, in how long, and a button to open each folder.
  An export or a scan over while another window is in front marks plenka's.
- The Export step shows what each recipe writes, and inserts the fields of a name.
- Several frames selected on the sheet take the settings changed, as they
  took the turns and the resets: the whole roll took them. One frame selected still leaves them to the whole roll.
- The messages say whose setting changed.
- Undo and redo are two arrows in the bar, no longer in the **History**
  menu, and say what they changed and whose it is.
- A question has the keyboard on the answer that loses nothing (Enter gives it),
  and what removes something apart, in red.
- A click beside the frames of the sheet, or Escape again, selects none.
- The gray around a selected frame no longer gets lighter, which made its
  picture look darker than the others.
- Messages stay as long as they take to read; a text pasted that is no settings
  is told by one, not by an error to dismiss.
- The errors often met, and the History's versions, are in French too.
- On black and white, the variants (G) are in tone: exposure and contrast. Its
  color variants, which changed nothing there, are no longer offered.
- A gear holds the preferences: theme, language, graphics card,
  statistics, and the **size of the interface**, 90 to 150 % (Ctrl +, -, 0). The
  **?** menu keeps the help, with a link to the guide; the sun and the moon are
  gone.
- F1 shows the keys of the screen or of the tool in hand, the others folded, and
  finds one by a key or a word.
- The foot of the settings' panel says what the active setting does, or the one
  under the pointer, with a link to its page of the guide.
- The side panel can be dragged from 300 to 420 points; the filmstrip is lower in
  a window that is not tall. The size of the sheet's frames is
  kept between runs.
- The recipes' window is laid out as the signatures' and the borders', and says
  which recipes export this roll.
- The online guide has the version published, the earlier ones from 0.4.0 on and
  the one to come: chosen at the top of each page.
- The downloads contain the licenses of what plenka is built with
  (`THIRD-PARTY.txt`) and this changelog.
- On Linux, `install.sh` puts plenka in the menus with its icon, which the
  window lacked on Wayland.

### Speed

- Converting takes a tenth to a quarter less time, most on large sheets, with
  `--dust` and with `--angle`; the files are the same to the last bit.

### Fixed

- Linux: `zbus`, which the interface uses for screen readers, could be cut off
  from the desktop by one message (RUSTSEC-2026-0724): updated to 5.19.1.
- A file of recipes, signatures, borders or curves broken by hand while the
  interface is open is no longer written over: it is left as it is, and said.
- What was changed by hand in the files of recipes, signatures, borders, presets
  or curves while the interface is open was lost at the next change made there:
  they are read again when its window is come back to, and it asks before
  replacing one changed on both sides.
- In the windows of recipes, signatures, borders and presets, a field typed in
  lost the keyboard when what was typed did not do.
- A curve of one's own no longer widens the narrowest side panel in French.
- A scan that failed after its first frame looked complete: its error was only
  on the Scan screen. It is shown wherever you are.
- Changes that cannot be saved (disk full, folder read-only) were lost without a
  word when another roll was opened or the window closed: asked first.
- The keys still acted on the roll behind the question of changes not saved.
- The interface closed by itself when a frame of the holder was deleted during
  its drag, or at a click just left of the curve's graph.
- A turn of the crop, given up by going to another frame or by leaving the
  tool, turned the next frame shown.
- Page Up and Page Down wrote a setting of the whole roll in a frame, which
  stopped the rendering.
- Escape while a slider was held could leave the frames measured for the value
  before, and export them so.
- The infrared pass of an earlier scan was taken for that of a scan made over
  it without infrared: removed with the scan it replaces, and refused where a
  roll's frame is to be scanned.
- One or two frames of 35 mm, or a single 6x6, alone in the holder's window
  were not found.
- `plenka convert scan.tiff -o …` could replace a scan of the roll, or its
  infrared pass, by a positive: refused.
- A roll received from someone may hold links: a positive, the cover and the
  versions kept in `.plenka` are no longer written through them to a file
  outside the roll. An export folder that is a link out of the roll is refused
  (`-o` writes elsewhere), and so is a `plenka.toml` or `roll.toml` that is a
  link to a file of another name.
- The window closed during a scan when a frame just scanned was selected, with
  **Adapt frames** or **Each frame alone**.
- Frames scanned after **Stop** were never measured, and the previews stayed
  as they were.
- `--dust` on black and white filled pieces of long thin lines (wires, masts).
- **Reset** of the Geometry settings did not straighten the frames again, nor
  look for their borders.
- `scan-frames --convert` ignored `plenka.toml` and rendered the batches before
  without their settings; it reads it now, and says what it replaces.
- A frame scanned again with `plenka scan` has its place, the scanner and the
  date in its TIFF, and so its place on the contact sheet.
- `--extra tiff:…` next to the scans made files taken for scans: refused.
- The comments of `recipes.toml`, `signatures.toml` and `borders.toml` were lost
  when an entry was duplicated, renamed or moved.
- `recipes.toml` without `default`: an error rather than an export of nothing.
- The support report and the contact sheet no longer hold the user's name, as
  a disk's path or the command typed gave it.
- Damaged or hostile TIFFs that ask for far more memory than they hold, or say
  an absurd resolution, are refused or read without it. `--sharpen-radius`,
  `--deblur`, `--ice-width` and `--dust-size` have an upper bound.
- A V600 whose scan was interrupted answers again without being switched off,
  where its carriages are at rest. A scanner that does not answer in time is
  told as such.
- `--restore` could fail on very faded color negatives.
- Interface: a double click on the perspective's sliders gives 0, as told; the
  finest step moves **Sharpen threshold**; **Before/after** keeps the frame before a
  crop or another setting that is measured again; a frame drawn from the
  margin of the holder's preview stops at its edge; a preview that cannot be
  made is told in the banner, no longer in the report alone; the question on
  replacing an export goes away with its roll.
- Two pieces of film with open glass between them no longer get blank frames
  there.
- `--extra` copies named as another frame's positive replaced it: refused.
- `scan-frames --film slide` spoiled a `plenka.toml` beginning with a byte
  order mark (some Windows editors), and `scan-frames --ice --convert` ignored
  a frame's own `ice-width` and `ice-threshold`.
- A scan the scanner sends short, or at another resolution than asked, is an
  error, no longer an image cut or misplaced.
- An OpticFilm 8200i stopped at the very end of its visible pass still made the
  infrared one.
- Options that would do nothing are refused: conversion options of
  `scan-frames` without `--convert`, `--signature-on` and `--border-on` with
  `-o` alone. So are `frames --annotate` and `dust` over their own input, or
  `dust --mask` over its output.

## 0.4.0 (2026-12-24)

### Scanners

- Plustek OpticFilm 135, 135i and 8200i, experimental: the driver was checked
  on recordings, never yet on a scanner. The holder is asked for, and given
  back by `plenka eject` or the Scan screen's button; infrared on the 135i
  and the 8200i.
- Untested entries for older Epson scanners: Perfection 1650 (it speaks the
  commands plenka uses), 1640SU, 1660, 2400, 2450, 3200 and Expression 1600.
- **Report for support…**, in the **?** menu: one text file to send, with
  what the scanner answers, the exchanges with it and the errors; no picture.
  The guide's page [Test your scanner](https://mathgl67.github.io/plenka/en/testing.html)
  says what is wanted, model by model.

### Conversion

- `--dust` (**Dust specks**) also works on color scans without an infrared
  pass, negatives and slides: small specks on even areas, off by default. It
  was ignored there: a color roll whose plenka.toml has it now uses it.
- `--vignette`, in stops, and `--vignette-size`: the picture's corners
  burnt in, or lighter; off by default. In the interface, **Vignette** in
  the Tone group.

### Masks

- A part of the picture lighter or darker: **Masks** (M) in the frame view, a
  circle, a gradient or brush strokes, each with its exposure, contrast,
  clarity, saturation, balance, grain and sharpness. **Follow the edges**
  stops a mask at the picture's own. Copied to other frames with Ctrl+C and
  Ctrl+V; `--zone` at the command line, `zone` in `plenka.toml`; never on DNG.

### Retouching

- Dust, hairs and scratches covered by hand in the frame view: **Retouch**
  (S). Click a speck or paint along a hair: a clean place near covers it,
  which can be moved. **Heal** takes its grain and the tone around the
  defect, **Clone** copies it. `--retouch` at the command line, `retouch` in
  `plenka.toml`, for one frame; never on DNG.

### Export

- A DNG keeps the specks `--dust` removes from the other positives: it is a
  raw, edited again. The infrared cleaning is still applied to it.
- Signatures and watermarks: a text (with the roll's information) or a PNG
  laid over the positives by the recipes that name it, in a corner, turned
  or repeated; never on DNG. Seen in the frame view before the export; a
  frame can have another one, or none. `--signature` at the command line.

- What a new export replaces goes to the system's trash, no longer away for
  good; the question before says how many files each folder holds.

### Interface

- Several frames selected at once (Ctrl+click, Shift+click, Ctrl+A): set,
  turned, reset, deleted or exported together.
- A first start says what to do; a new folder's name typed makes a new roll.
  The window fits 960 x 600, and Tab goes through the controls.
- Closing the window during a scan or an export asks first.
- <kbd>Escape</kbd> closes the list or the window in front, and no more the
  frame view behind it; no key reaches the roll behind a question or a window.
- The wheel changes the active setting only, or any with <kbd>Ctrl</kbd>;
  elsewhere it scrolls the panel.
- A recipe takes its new name once the field is left; renaming or removing one
  warns that other rolls may name it.
- The keyboard is chosen anew, the same on QWERTY and AZERTY: <kbd>C</kbd>
  crops, <kbd>M</kbd> the masks, <kbd>S</kbd> retouches, <kbd>A</kbd> compares
  (held: the picture before), <kbd>I</kbd> the pipette, <kbd>H</kbd> mirrors,
  <kbd>Z</kbd> zooms to 100 % and back, <kbd>1</kbd> to <kbd>5</kbd> choose a
  setting that <kbd>Up</kbd> and <kbd>Down</kbd> move in the frame view,
  <kbd>F6</kbd> to <kbd>F9</kbd> show or hide the panels,
  <kbd>Ctrl</kbd>+<kbd>1</kbd> <kbd>2</kbd> <kbd>3</kbd> the tabs. The former
  keys K, E, T, L, B, P, J, / and Ctrl+I are gone; <kbd>F1</kbd> lists
  the new ones, those of the screen shown first.
- <kbd>Ctrl</kbd>+<kbd>E</kbd> shows the Export tab, and exports when pressed
  there; <kbd>Ctrl</kbd>+<kbd>P</kbd> shows the Scan screen, and previews when
  pressed there. <kbd>Ctrl</kbd>+<kbd>O</kbd> opens a roll.
- What is chosen (tabs, modes, tools) is gray; amber is left to the main action,
  the active frame and what is one frame's own: its ticked settings are amber,
  the others, which follow the roll, no more look disabled.
- Contrasts: sliders' rails, boxes to tick, the letters R, G, B and "failed" are
  seen in both themes; the active frame's edge and the crop's guides have dark
  sides, seen on any picture.
- Turning, mirroring and deleting the selected frames are icons, named under the
  pointer.
- The frame view's tools stand in a column left of the picture, an icon, a name
  and a key each. The crop's ratio, angle and guide are in the side panel: the
  picture no longer shrinks when cropping.
- The settings begin with the **Essentials**: exposure, contrast, black and
  white points, saturation, balance. Longer sliders, with a line at the
  default; auto and the pipette on the setting's own row, the curve's presets
  on the curve's.
- Dust, sharpness and lean of a frame in one line; the band that repeated whose
  settings are edited is gone: the switch turns amber, with the panel.
- The light table's rows fill the width; what acts on the selected frames shows
  once some are.
- "own" is replaced by small sliders beside the frame's number, its hover text
  saying what sets it apart (*exposure +0.3*); a frame only turned has none.
- The Scan screen in four steps: film, preview, frames, scan.
- Without a roll open, those opened before are shown with their first frame
  (kept in the roll's `.plenka/cover.tiff`).
- **Recompute** is in the roll's menu, **Export positives** at the right end of
  the top bar.
- The recipes' and the signatures' windows are made anew: centered over the
  dimmed roll, a card for each recipe (what it writes) or signature (drawn), the
  settings in groups. A recipe shows an example of the file it writes, and opens
  its signature with a way back; a signature is seen large, dragged to one of
  the nine places, and its fields without a value are said.
- A slider double-clicked goes back to its default, as the guide said: only the
  double click on its name did.
- "exported" is no longer said of a roll opened after the one exported.

### Command line

- Options that would do nothing are refused with a message: `--format`,
  `--resize` and the others that only `-o` uses, a signature that does not
  exist, `-o` without a format it knows. `-h` keeps the everyday options.
- `plenka signatures` lists the signatures.

### Packaging

- The crate of the scanner drivers, `plenka-epson`, is now `plenka-drivers`.

### Security

- A small damaged or crafted TIFF asking for more memory than there is free,
  for giant tiles, without pixels or with empty tags is refused with a
  message, instead of ending plenka. Fewer frames are measured at once when
  the scans are compressed: their size once read counts, not the file's.
- A scan stops with a message when an ESC/I scanner answers an image size far
  from the one asked.
- Control characters in file names, `roll.toml` or a scanner's answer no
  longer reach the terminal, nor the positives' XMP.
- The report for support leaves out the serial number newer Epson scanners
  give.
- A scan numbered at the very end of what a number can hold (4294967295) no
  longer makes the next batch start again at 0: it is not taken for a frame.
- Adding a point to a curve between two that barely leave it room no longer
  stops the interface.
- Temporary files never follow a link already there.
- Releases come with `SHA256SUMS` and a build attestation; how to report a
  vulnerability: [SECURITY.md](SECURITY.md).

### Fixed

- Settings, scans and positives are written whole or not at all: a crash or
  a full disk no longer leaves a cut `plenka.toml` or half a scan.
- The interface's export empties its folders only once it can start: a
  mistake in `roll.toml` or a signature's picture missing cost the positives
  of the export before. A recipe's folder may lie inside another's.
- Scans of more than 4 GiB of pixels (4x5 inches in color at 6400 dpi) are
  read back, and written as BigTIFF where the file itself is over 4 GiB.
- In the interface, a mistake of plenka's in its background work is told, and
  the work ends: the measuring, the scan or the export stayed under way for
  good.
- In the interface, the dust an export finds is marked on the frames it
  exported, even when another roll was opened meanwhile, and **Recompute**
  with new scans never shows a frame's preview on another.
- The interface keeps the comments and the order of a `plenka.toml` edited by
  hand.
- The contact sheet names the scanner's maker once, and a scan's TIFF gives
  the right one (Plustek's were Epson's).
- `plenka convert` on two scans of the same number gives both the settings of
  `[frames.N]`; the second had the roll's.
- The command told for scanning a dusty frame again keeps `--source glass`.
- `scan-frames --convert` in the current folder names the positives and the
  contact sheet after the folder, as `convert` does, not `roll`.
- A frame's own `exposure`, `black-point` or `white-point = "auto"` in
  `plenka.toml` makes it automatic again where the roll sets it.
- Exposure times in decimals (`0.004`) are written exactly in the positives'
  XMP, no longer rounded to tenths of a second.
- A recipe can no longer be named `default`: `recipes.toml` did not read
  afterwards.
- Dusty frames and frames with an error are told by their numbers, not their
  places in the roll.
- In the interface, a black or white point picked after moving to another
  frame goes to the frame clicked.
- In the interface, the Negative view shows the scan as measured again
  (after **Recompute**, or another straightening).

## 0.3.0 (2026-12-22)

### Scanners

- The Perfection V600, whose motor and calibration the computer drives:
  previews, frames with infrared, slides and black and white, every
  resolution up to 6400 dpi, from the command line and the interface.
  Its firmware is sent when the scanner asks for it.
- Untested entries for more ESC/I film scanners: Perfection 4870 and 4990,
  GT-X970, Expression 1680 and Expression XL (owners' captures welcome:
  see the guide's page on adding a scanner).
- macOS: the programs holding the scanner are named; the scanner is
  configured when no driver has.

### Conversion

- Slides (`--film slide`): converted without inversion.
- Faded colors restored (`--restore`).
- A point curve (`--curve`, with classic presets), and black and white
  points set by hand (`--black-point`, `--white-point`).
- Crop to a ratio (`--ratio`), free rotation (`--angle`).
- Frames are turned automatically by default (`--rotate auto`).
- `--deblur`: capture sharpening by deconvolution on the linear scan.
- `--grain` measures the grain at each level; `--dust` fills specks with
  grain, as infrared defects are; infrared cleaning keeps the picture
  under faint dust, and ignores the holder's band along the sides.
- `--preserve-hue`: highlights that keep their hue; saturation in Oklab,
  `--vibrance`, colors brought into the gamut.
- Export recipes (`recipes.toml`, `--export`): each a format, size, color
  space and compression, into its own folder of the roll.
- TIFF and DNG files are compressed without loss by default
  (`--compression none` writes them uncompressed, as before).
- Scans are named `01.tiff`… in the roll's folder; positives after the
  roll's number (`--name`, e.g. `2026-06-01.jpg`). Rolls scanned by 0.2
  keep their names.
- The contact sheet's page in portrait or landscape
  (`--contact-orientation`).
- Faster: deskew and borders searched once, vector instructions (AVX2,
  AVX-512) where the processor has them, more steps in parallel. Outputs
  are the same on every processor.

### Interface (`plenka-gui`)

- The settings follow the view (the roll's, or the frame shown), in
  folding sections; a histogram at the top of the side panel; an Export
  tab with the contact sheet.
- Cropping on the negative or the positive (K): a ratio, a turn by
  dragging or along a level line, composition guides (O).
- A curve editor with presets and the user's own curves; black and white
  points picked on the picture.
- A ring-around of color and tone variants (G); a filmstrip under the
  frame view (B); each frame's focus, and a "soft?" mark.
- At full size only the tiles seen are rendered; a setting moved starts
  from the step before it; work can be stopped (Stop, Escape).
- The graphics card for the slow filters on the screen, where it is
  faster than the processor (**?** menu: Graphics acceleration).
- A Performance window (Ctrl+Shift+P); errors shown in a banner until
  dismissed; the report in a window; frames deleted to the trash; the
  pictures on middle gray, black or white (J).
- An export asks before replacing an earlier one.

### Packaging

- macOS: the interface as an application, `plenka.app`, in a disk image
  (`.dmg`).
- Every crate is named `plenka-*`: `plenka-filmscan` (was `filmscan`), and
  the command's crate `plenka-cli` (was `plenka`; the binary is still
  `plenka`): `cargo install plenka-cli plenka-gui`.
- Nightly builds, the dependencies audited against RustSec, the
  interface tested on Linux, macOS and Windows.
- The user guide laid out by task, with real photographs.
- Damaged TIFF and lossless JPEG files are refused, never a crash.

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
