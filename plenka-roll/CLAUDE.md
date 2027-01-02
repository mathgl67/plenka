# `plenka-roll`: rolls, shared by the command line and the GUI

The rules, the commands and the scans to check against are in the
repository's `CLAUDE.md`.

Everything the `plenka` command does besides parsing its command line, as
a library (the GUI is to use it too).
- **`settings/`:** `ConvertArgs`, `ScanArgs`, `ScanFramesArgs`,
  `DetectArgs`, `DustArgs` and their types: the settings, which are also
  the command line's flags (clap derive, help text); `parse.rs`, their
  value parsers (`parse_*`, `positive_f32`…, `shell_quote`), re-exported
  from `settings`. `lib.rs` has
  `testcli`, parsers of these alone for the tests.
- **`scanning.rs`:** `scan`, `scan-frames`, frame detection glue.
  Option and model checks run before the scanner is opened;
  `scan_frames_with` does the work on any transport, so tests drive it
  on the mock: `preview` (scan at `--preview-resolution`; detection and
  holder black on it reduced to `DETECTION_DPI`, 100), then
  `scan_batch` over the areas (mm, `AreaMm`; a frame's files written and
  its infrared defects found on a thread while the next is scanned, one at
  most behind, `BatchStep` told on the caller's thread), then
  `convert_roll`. The frame
  list goes to the report (`frame_lines`). **`device.rs`:** opening the
  scanner, chosen by `choose` (`Place`: VID, PID, USB ports; `id`, what
  `--device` takes; `Can`, what the interface offers for it); `scanner_lines` and `info` return text, notes go to the
  report: nothing in `plenka-roll` prints.
- **`canon.rs`, `pieces.rs`:** the FS4000US; a panoramic picture (`--pictures 1+2`,
  `scanning::Chosen`) scanned in pieces, each laid over the one before by
  `plenka_filmscan::join`, its infrared as the picture. `scanning::warmed`: a lamp waited
  for before each scan (`Scanner::warm_up`, `Event::Warming`).
- **`awake.rs`:** no sleep while a scanner works: `awake::keep()`, a guard
  held by `preview`, `scan_batch`, `scan`, `scan_ice` (nothing in the tests).
  **`sandbox.rs`:** `flatpak_id`, whether plenka runs in a Flatpak: `awake.rs` then asks
  the desktop's portal (`held_to_be_seen`, ignored: KDE lists it after 5 s).
  **`notify.rs`:** a notification of the desktop, by D-Bus or the portal (`shown_to_be_seen`,
  ignored), `osascript` on macOS, none on Windows.
  **`room.rs`:** the disk's room (`fs4`) checked before a scan starts.
- **`v600.rs`:** the V600 as a `Scanner` for any resolution up to 6400
  dpi (scanned at 400, 1600, 3200 or 6400, reduced; infrared at 3200), its firmware kept in the user's
  configuration folder and sent when missing, refusals before anything
  moves (`check`; `scanning::check_areas` for a roll's frames).
- **`plustek.rs`:** the OpticFilm as a `Scanner`: the holder asked for (`ASKS`), the
  resolutions of its passes reduced to what is asked.
- **`imageops.rs`:** planes: a channel taken out, reduced, turned, mirrored.
- **`files.rs`:** a roll's file names: the folder is the roll, its scans
  `NN.tiff` (older rolls `<name>-NN.tiff`, kept for their next batches:
  `folder_prefix`; a prefix ending with a separator is a folder,
  `roll_file`), `-ir` passes, positives and previews told apart
  (`is_scan`), `frame_number`, `roll_scans`, `roll_prefix`. The
  positives' names: `--name` (key `name`, `parse_name`, default `NAME`,
  `{number}-{frame}` from roll.toml's `number`, else the folder's name),
  given by `convert::recipe_outputs` (or `positive_paths` for `convert -o`)
  to `convert`, `scan-frames --convert` and the GUI's export (a recipe's
  own `name` first); refused where they would be read back as scans
  (`read_as_scan`).
- **`atomic.rs`:** every file kept is written through it (`write`,
  `write_with`): a temporary `.part` next to it, renamed over it once
  complete; `Durable::Disk` for settings and scans (synced), `Later` for
  what an export makes again.
- **`curves.rs`:** the user's own curves (`CurvePresets`,
  `config::dir()/curves.toml`, `[curves] name = "x:y,…"`, `toml_edit` keeping
  the file's comments): the interface's alone; choosing one writes its
  points, never its name, to plenka.toml.
- **`keys.rs`:** the keys the user changed (`Keys`, `config::dir()/keys.toml`,
  `[keys] action = ["Ctrl+K"]`), names and texts only: what they mean is
  `plenka-gui/src/keymap.rs`'s.
- **`config.rs`:** the files of the user's configuration folder (`dir`),
  read, written, and saved over the file there (`over`: comments and order
  kept, a table renamed followed). `UserFile`: recipes, signatures, borders,
  curves, presets and keys; its `save` alone writes them: never over one that does not
  read, nor (`Changed`) over one that says something else than `known`, what it
  held when last read or written; none: replaced all the same. It returns the next
  `known`, and never writes what would not read again.
- **`recipes.rs`:** the export recipes (`Recipe`: folder, format, size,
  quality, bits, color space, own names, `ratio`: the output file only, never
  what a roll chooses; `signature`: 0.4.0's recipes, theirs until the roll
  names one), the user's, in
  `config::dir()/recipes.toml` (`toml_edit`, `save` written over the file
  there, `to_toml_over`, its comments kept; without it the built-in
  tiff/jpeg/dng, `default = ["tiff"]`). A roll names those it is
  exported by (`export` key, `--export`; `Recipes::chosen`, empty: the
  default ones); each writes into its folder of the roll, the contact
  sheet at the roll's root (`convert::contact_name`). `plenka recipes`
  lists them. By recipes, `convert::check_given` refuses the command line's
  `--format`, `--resize`… Without `--export`, `convert -o` writes as `--format`,
  `--resize`, `--extra` say (`Output::of_args`).
- **`signatures.rs`:** the user's signatures (`Signature`, `Signatures`,
  `config::dir()/signatures.toml`): text (`expand`: `{field}`s of roll.toml,
  set with `ab_glyph` in the bundled Inter, `assets/fonts/`, OFL, or a font
  file) or PNG, lengths in % of the short edge. Named by the roll's
  `signature` key, `--signature` or a frame's; laid over all the recipes'
  files, or those of `signature-on` (`Recipe::takes`: never a DNG;
  `Signatures::of_recipe`), or what `-o` writes; `none`:
  no signature. `in_border` (`place = "border"`): a caption in
  `Layout::band` (`in_band`, `sign_border`), else on the picture. Resolved into `Output::signature`, drawn by `write_outputs`
  after the reduction (`Signing`, its files read before the work), never on
  DNG nor the contact sheet.
- **`borders.rs`:** the user's borders by name (`Borders`,
  `config::dir()/borders.toml`; without it `BUILT_IN`, named in English, which
  the GUI's `shown_name` translates), as the signatures: the `border` key (`border-on`), a
  `Choice` (a name, or its values: what `is_values` reads is refused as a
  name), `Borders::of_recipe` (with the recipe's `ratio`, white without a
  border). None by default.
- **`presets.rs`:** the presets (`Presets`, `config::dir()/presets.toml`,
  without it `BUILT_IN`): tables of `plenka.toml`'s keys, those of `KEYS` alone (a
  new option goes there or in the test's `NOT_KEPT`), checked as the roll's file.
  A roll's or a frame's table is extended with it: the values, never the name. The
  command line's (`presets::under`) travel in `Layer` and are laid on the roll's
  table by `resolve`, so that `dust = false` turns off what the file turned on.
- **`library.rs`:** `Library`, the user's recipes, signatures and borders,
  given together to `convert_files`, `scan_frames` and `recipe_outputs`; the
  GUI's `App::library`.
- **`convert/`:** `convert_roll`, a two-pass roll conversion: analyse
  every frame, then render. It returns per-frame `Dirt` for the
  dusty-frame warnings. Its steps are public for the GUI:
  `measure_frame` → `Measured`, `analyse_roll` → `RollAnalysis`,
  `load_frame`, `render` → `Rendered` (planes in memory, `Need` says
  display and/or linear), `write_outputs` (each `RollFrame::outputs`, an
  `Output` per file: path, format, size, bits, quality, space; a frame is
  rendered once per color space, `by_space`); previews: `measure_with_proxy` → `Proxy`,
  `Proxy::frame` → a reduced `Loaded` for the same `render`;
  `load_proxy` keeps a frame loaded (full size: what `load_frame` gives,
  `Proxy::reduced` for the screen); `analyse_roll_cached` keeps the slow
  part (`Collector::analyze`, about 2 s for 18 frames) in an
  `AnalysisCache`, one per set of measurements.
  Every render takes a `Rendering` (analysis, rotation, need, settings,
  number) and goes through `Steps` (render.rs): one method a step, `keys`
  what each reads (a new setting goes in its step's key).
  `render_cached` keeps the render's steps in a `StageCache` (deblurred,
  after local tone, encoded, after grain; each keyed by the hash of what
  it reads, `key_of`; within a budget): the frame view's frame in front
  (`Kept::stages`); `the_stage_cache_renders_what_a_render_does` checks
  the bytes, `stage_cache_timing` (ignored) the time. `render_parts`:
  parts of the turned positive, the steps to the encoded positive over the
  whole frame (kept), then grain (the whole frame's `grain::profile_of`,
  `reduce_with`) and sharpening on each part with what it reads around
  (`grain::reach`, `sharpen::reach`), exactly the whole render's pixels
  (`a_part_renders_as_the_whole_frame_does`): the guided filter's box means
  sum each window (`filter::window_row`), so that a value does not depend
  on where the part starts.
  `Known` (`Measured::known`: lean, borders, focus) is given back to
  `load_frame`/`load_proxy`/`measure_with_proxy` so that a later load does
  not search them again (the deskew searches `deskew::sides` once;
  `skew_of`, and `crop::borders_with` takes the same sides on a frame not
  turned); `convert_roll_measured` converts on measurements already made
  (the GUI's export), skipping the analysis pass.
  `--per-frame` (and a one-frame roll) takes its own path in
  `convert_roll` (each frame read once); `analyse_roll` gives the same
  per-frame analyses, crops and rotations for the steps, which
  `the_steps_render_in_memory_what_the_roll_writes` checks.
  Files: `convert/mod.rs` (`RollFrame`, `convert_roll`, `convert_files`),
  `load.rs` (`Loaded`, `Proxy`), `measure.rs` (`Measured`,
  `RollAnalysis`, `AnalysisCache`, rotations; `measure_preview`, the frames of a
  batch foreseen on its preview, `AnalysisCache::with`), `reference.rs` (`Reference`,
  the analysis a frame was set on, `[frames.N] reference`: `of_frame` gives it,
  `of_roll` the roll's; ignored when its `key` (`key_of`: the settings the analysis
  depends on) is not the frame's; `apart`, `convert`), `render.rs` (`render`,
  `write_outputs`), `outputs.rs` (`Output`, the positives' and contact
  sheet's paths; `Discard`, `other_files`), `dirt.rs` (`Dirt`, infrared defects, `run_dust`),
  `tests.rs`; `mod.rs` re-exports them all, so callers write
  `convert::render`.
- **`output.rs`:** TIFF, JPEG and DNG writers; a DNG's `preview` (2048 px JPEG
  of its own linear values, exposed) goes in a SubIFD (`Val::Picture`), the raw
  picture staying the first directory's.
- **`tiff/`** (`read.rs`, `write.rs`, `dng.rs`)**:** minimal TIFF reader and writer, raw scans with their
  `ScanMeta` (scanner, date, place in the holder), plus a generic IFD
  writer for DNG. `Compression` (`--compression`, a recipe's
  `compression`; `lossless` by default): TIFF in Deflate strips with the
  horizontal predictor (level 6, strips compressed in parallel), DNG in
  256 px lossless JPEG tiles (`ljpeg.rs`, SOF3, predictor 1); `none`
  writes one uncompressed strip. The reader takes uncompressed, Deflate,
  LZW and lossless JPEG, strips or tiles (the tests read the DNGs back),
  through `Layout` (the tags) then the pixels. Over 4 GiB, a TIFF is a
  BigTIFF (`Kind::holding`; the ignored `over_4_gib` writes one).
  Measured: 16-bit color scans ~69% of their size, grainy 16-bit B&W
  ~86%, 8-bit infrared ~42%, 16-bit positives ~82%, DNG ~60%.
- **`icc.rs`:** sRGB, Adobe RGB, ProPhoto and gray ICC profiles.
- **`contact.rs`:** the contact sheet (`--contact`): frames as on the
  film, one row per strip (from the XPosition/YPosition `scan-frames`
  writes in each raw TIFF), cropped to the picture, strips turned by a
  roll vote. `strips_at`: the strips, numbered down the holder or up it (as few
  as can be), or along it where they lie `across` (Expression 1680; the
  scans' places and sizes tell: `tiff::read_place`; `Tile::lay_across`). **`pdf.rs`:** the minimal one-page PDF writer it uses
  (JPEG images, Helvetica text). **`roll.rs`:** `roll.toml`, the optional
  roll information (fields, `[frames.N]`, labels in English or French);
  `RollFile` edits it as a `toml_edit` document (the GUI's Information tab).
- **`history.rs`:** versions of `plenka.toml` and `roll.toml` in the
  roll's `.plenka/history/<time>[ name]/` (`snapshot`, `list`, `load`):
  automatic ones (not taken when unchanged, the newest `KEEP` kept) and
  named ones (never pruned); `load` gives one for the frames as they are
  numbered now.
- **`import.rs`, `import/`:** pictures of other programs (JPEG by `zune-jpeg`, TIFF by
  `tiff::parse_picture`, profiles by `moxcms`) made scans of a roll (`plenka
  import`, the GUI's window). `Source` (a file's headers; `preview`), `asked` with the
  options: `Found` (size, resolution, `Reading`), then `Found::scan`: decoded,
  `upright`, `linear`, `channels`; a fourth channel is the infrared
  (`tiff::Fourth`). `picture.rs`: the files (`Head`, `decode`) and their pixels;
  `color.rs`: `Reading`, `Profile`: its curves and matrix applied here (exact, the same
  bits everywhere), by `moxcms` only when it is a table. A negative is read by its
  profile's curves alone, never through its colors. `import_speed` and `raw_speed` (ignored): the time
  of each step. `NEUTRAL`: the settings that show a positive as it is, the roll's when it
  begins, else the frame's own; one that changes the rendering by default goes
  there (`a_positive_comes_out_as_it_went_in`). The original's name and checksum
  are in the scan (`ScanMeta::original`): it is not imported twice.
  `raw.rs`: a camera's raw files, by `rawler` (its panics caught; sizes checked before
  it allocates, `Tags::largest`; only the sensor's values taken from it: its own scaling
  differs with the processor). Recognized by content before anything else (`is_raw`): a
  NEF begins with a thumbnail that reads as a TIFF. `window` cuts the dark holder off,
  so that the size, thus the resolution, is the film's; `burnt`, film that saturates;
  `keep`, `NN-raw.dng` (`files::raw_path`, one of `frame_files`), which gives the same
  scan again. A negative keeps the sensor's channels, a slide goes through
  `Reading::Camera`. `Full::held`: film that fills a channel, found again in black and
  white by the one that gets the least light; the bare light stays white, never taken for
  the film's base. `Mosaic`: the filters over 6 x 6 pixels, looked at by blocks that have
  every color (2 x 2, or 3 x 3 for an X-Trans). `sensor` applies the curve a DNG
  may be stored by (its linearization table), which rawler leaves to its own scaling.
  `stand.rs`: what a roll's frames share (`Roll::alike`): the resolution (`measured`, by
  `deskew::sides`), and for negatives the exposure, the shortest of the import
  (`Exposure::gain`, by the real values: 1/60 is 1/64), written in the scans
  (`ScanMeta::exposure`) for the imports to come.
  `watch.rs`: a folder watched (`--watch`, the GUI's camera), listed again and again; a file
  is taken once it no longer changes (`Arrivals`, given the time by its tests);
  a JPEG is left out for its raw file, known by its name or written with it (`ONE_SHOT`:
  gphoto2 numbers them apart); each by an
  `import` of its own, `one_by_one`: the roll's first leaves two stops of room (`with_room`).
  `settled`: the caller writes the settings (`settle`), the GUI having the roll open.
  A camera's name, date and exposure are the scan's alone, never a positive's
  (`a_positive_says_nothing_of_the_camera_that_scanned`).
- **`camera.rs`:** a camera connected by USB, its pictures written to a folder as they come,
  where `import --watch` takes them (`plenka dev camera`, on `plenka_drivers::ptp`). `drive`,
  the interface's session (`Session`): `Do` asked, `Told` answered, a refusal never ending
  it, nor a busy camera (a picture is asked for again, up to `COMES`); the
  pictures go to `waiting_room` (`.plenka/camera`, refused when a link: they are removed once
  imported) until they are scans, those of a session cut short being imported by the next
  (`left_there`). `camera/view.rs`: `Print`, the live view as a positive. `camera/trial.rs`:
  `plenka dev camera` (`--probe`: whether the live view and the meter follow the exposure; `--record`;
  a camera without a driver is described, then refused).
  `camera/exposure.rs`: `step`, a dial's next value by stops of light; `Levels`, a picture's raw values (`raw::levels`, on a thread of its
  own), its `verdict`, and that of the settings changed since (`shift`); `Do::Test` measures a
  picture without keeping it. `camera/aim.rs`: `Search`, the speed searched by such pictures
  (`Do::Expose`, `Aiming`): 5 at most, one of them brighter to tell the bare light from the film. `camera/focus.rs`: `search`, the lens moved to both sides of the
  sharpest place, ending always by the same way (its motor has play); the camera's own autofocus comes
  first, once in a session (`Session::near`), then only if nothing is sharp. `camera/tilt.rs`: `compare`
  (`Do::Compare`), whether the film is parallel to the sensor: the lens goes through the focus, and the places
  where facing sides are sharpest are compared, never how sharp they are, which depends on the picture.
- **`renumber.rs`:** the frames' numbers changed (`plenka renumber`, the GUI's
  **Renumber…**): `Renumbering`, always a permutation, so `inverse` undoes it;
  `apply` renames the scans and moves `[frames.N]` and `rotate`, in two steps
  told by a journal (`.plenka/renumbering.toml`) that `resume` ends: call it
  before listing a roll's scans to work on them. Each one done is in
  `.plenka/renumbered.toml`, for `history.rs`. A new key of `plenka.toml` that names
  frames by number or by place is to be translated in `Renumbering::text`.
- **`parity.rs`, `parity/`:** the raw scans protected (`plenka protect`, `verify`,
  `repair`):
  PAR2 2.0 written from its specification (par2cmdline is GPL-2.0: never port it).
  `gf.rs`, the field (`add_products`: nearly all the time; no `unsafe`, its table kept in
  the second cache); `packet.rs`, the packets written, and found in damaged files
  (sizes checked); `create.rs`, `Plan` (about 2000 blocks a roll) and the blocks
  computed; `verify.rs`, `Check`: files known by what they hold, a sector that cannot
  be read costing its block (`Source`, `Open`: a failing disk in the tests).
  `repair.rs`: the lost blocks solved for, each file written whole as `NN.tiff.repaired`
  and checked, then the damaged one put aside (`.damaged`) and the new one in its
  place (`take_repaired` ends one cut short); `NamesNow`: a missing file's name after
  renumberings.
  `verify_roll`, `protect_roll`, `repair_roll` give an `Outcome` (the GUI's), which the
  command line's functions make an error of; `standing`: a glance, the
  index and the beginning of each scan (one scanned again often has the same size).
  `Amount::Usual`, the default: 10%, one frame at least. `last_intact`: the last time all
  was well (`.plenka/intact.toml`), not of a check that found damage.
  `Event::Parity(Step)`, then its transfers (`Progress`, which also stops).
  `protect` checks against the old parity first, and refuses to protect damage.
  The tests compare with par2cmdline where installed (`PLENKA_PAR2=1`: it must be,
  as in the CI), and with `parity/reference.par2`, which it made.
- **`exif.rs`:** `Info`, what a positive says of itself: the XMP packet and
  `Exif` (`tags` in TIFF and DNG, a directory of their own, `Val::Ifd`;
  `segment`, APP1 in JPEG); a DNG's Model stays plenka's.
- **`xmp.rs`:** the XMP packet of each positive from `roll.toml` (tag 700
  in TIFF and DNG, APP1 in JPEG); standard properties, plus film and
  development in plenka's namespace.
- **`settings_file.rs`:** `plenka.toml`, the roll's settings: keys are
  `convert`'s long option names, parsed by the same clap parsers
  (`Layer` → tokens → `ConvertArgs`; `ConvertArgs::default()` is the
  same). Defaults < file < command line (`Layer::given`) < `[frames.N]`
  (`PER_FRAME` keys only), resolved into `RollFrame::args`. Two keys (with `film`) are
  not a `ConvertArgs` flag: `frame-size` (`FRAME_SIZE`, the roll's,
  into `ConvertArgs::frame_size`), as `scan-frames` takes `--frame-size`
  with the detection's; a frame's `reject` (`REJECT`, into `ConvertArgs::reject`):
  its outputs are dropped (`leave_out_rejected`; the GUI's `start_export`), it is
  still analysed. `save` writes over the file there (`to_toml_over`): its
  comments and its order kept.
- **`support.rs`:** the report for support (the GUI's "?" menu,
  `app/support.rs`): version, system, what the scanner says, the latest
  exchanges (`transport::log`: `device::transport` records every session in
  memory, long messages by their length only: never the image nor a
  firmware), the interface's lines; the home folder written `~`. Owners send
  it by the guide's `testing.md`, which has a line per untested model.
- **`perf.rs`:** timing: `perf::job(kind, frame)` and `perf::stage(name,
  pixels)` guards record on drop (a stage belongs to the job open on its
  thread; `Ctx::enter` carries it); kept in memory (`recent`, `running`)
  for the GUI's Performance window, printed with `PLENKA_TRACE`, appended
  as JSON lines to `write_to`'s folder (the GUI's `config::dir()/perf`,
  14 days; the CLI's `PLENKA_PERF`), summed up by `plenka dev perf`.
  Measured figures and findings: `docs/performance.md`. A new slow step
  gets a stage.
- **`interrupt.rs`:** Ctrl+C and SIGTERM stop the CLI's work through
  `Stderr::cancelled` (exit code 130, 143), the second one ends it; only for the
  commands of `stops` (`plenka-cli/src/main.rs`): add there one that asks `cancelled()`.
- **`progress.rs`:** work reports through `&dyn Report` (`Event`s,
  `cancelled()`), never `eprintln!`, which panics once stderr's reader is gone
  (`tell` does not); the CLI passes `Stderr`, which prints
  what `plenka` always printed. Transfers are `Event::Transfer { got,
  total }` (bytes; `Stderr` rewrites one line). A cancelled job, scans
  included, ends with `Err(Cancelled)`; the CLI prints "Cancelled.".
- **`testutil.rs`:** `tmp_dir(name)`, a `TmpDir` removed when the test
  ends.
