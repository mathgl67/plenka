# `plenka-gui`: the `plenka-gui` interface (eframe/egui 0.38)

The rules, the commands and the scans to check against are in the
repository's `CLAUDE.md`.

- **`work.rs`:** the work off the interface thread, results as `Msg`
  through a channel (`ToApp`, a `Report` that wakes the window):
  `measure` (frames a few at a time, `measure_with_proxy`, a provisional
  preview on the frame's own analysis), `render` (the roll's analysis,
  sent first, then previews in parallel, those in view first; a newer
  generation stops it, mid-render too: `Stale`), `Viewer` (the frame
  view's thread: the frame loaded once, rendered at the zoom's size or
  full size, the latest request replacing one waiting and stopping the
  one under way: `Superseded`, checked between the steps of
  `convert::render` and `load_proxy`), `export` (`convert::export_roll`: checks, converts, each frame's
  files replaced sent to the trash; a selection's are written over).
  `measure_workers` measures fewer frames at once for large scans;
  `main` leaves a core out of rayon's pool for the interface. With
  `PLENKA_TRACE` set, the time of each render goes to stderr. Its test
  runs them without a window. Each work runs in `guarded`: a panic is its
  error message, not a work that never ends.
- **`accel.rs`:** the graphics card for the screen (`plenka_filmscan::gpu`,
  feature `gpu`): its own device (not egui's), opened and warmed off the
  interface thread when first allowed (never under `cfg(test)`);
  `accel()` for `Stale` and `Superseded`; **Graphics acceleration**
  Auto/Off in the gear's menu (`Remembered::gpu_off`, `App::gpu_choice`),
  `PLENKA_GPU=0`; `state()` shown there and in the Performance window.
- **`app/`:** `steps.rs` (`Step`, the left column, the way from one thing to
  another: read from what is on the screen (`App::step`), changed by `App::go`
  alone; `can_go`, `take_tool`, `badge`, the work under way there; `step_header`,
  over every panel: whose it is, **Done**, **Whole roll**; a new tool or step goes in
  `Step::GROUPS`),
  `mod.rs` (the `App`, `open`, the one bar, `top_bar`: the roll's menu, undo, what
  the step needs, `work_state` in a width of its own; its state in
  parts: `saving`, `work`, `panel`, `reciping`), `messages.rs`
  (`Work`: generations, channel, `Viewer`, what is stale
  (`work::Which`: all the frames, or some); `measure`,
  `receive`, one method per message, `scanned`, `render_stale`;
  `recompute`, **Recompute**: new scans added, every frame
  measured again; `places_changed`: frames gone, sorted or another roll's, what
  the work under way sends for the former places dropped (`Work::placed`); `stop_work`, the bar's **Stop** and Escape on the
  sheet: `stop_measuring` (frames left `Frame::stopped`, "not
  measured", taken by the next measuring), `stop_previews` (a generation
  counted done), `stop_view` (`Viewer::stop`); the Performance window stops
  one kind, `stop_kind`), `saving.rs` (`Saving`; automatic, `autosave` a second
  after the last change with the pointer released, also on `open` and
  eframe's `save` at exit),
  `help.rs` (the "?" menu; `open_guide`, a page of the
  guide in the browser, `dev/` for a build of `main`), `preferences.rs` (the
  gear's menu; `SIZES`, the interface's, applied by `follow_size` with the
  smallest window; egui's own zoom keys are off),
  `perf.rs` (the Performance window, in the "?" menu: jobs
  under way, the latest as bars of their stages, a table by stage; Keep
  statistics, remembered), `reference.rs` (a
  frame set by eye keeps its analysis: put with its first `TONE` key by
  `changed_in`, renewed by `analysis_came`, `keep_all` before frames come or go;
  `bring_to_roll`, `count_frames`; `foreseen`, the batch seen on its preview;
  whatever drops the measurements calls `forget_analyses`), `history.rs` (undo/redo, Ctrl+Z, of `saving.rs`'s `Step`s: the saved texts, a renumbering; `undo_buttons`; `changes`
  says what they changed and whose; the History menu, in the roll's:
  snapshots, restore through `apply`, which measures again only if a
  `REMEASURE` key changed), `keys.rs` (what the keys do,
  `App::shortcuts`; which key does what, where (`App::place`) is the table of
  `src/keymap.rs`: `ENTRIES`, an action a row, its name in `keys.toml` (never changed), its
  categories (`Cat`, to show it), its place and its default keys; the keys in force, the
  user's over them (`keymap::set`), are what `App::pressed`, the F1
  window, the hover texts (`keymap::hint`) and the tool buttons read: never write a key in
  a text; `keymap::run`, an action done without its key; its tests
  refuse two actions on one key in one place; letters by what the key bears,
  digits by its place, for AZERTY; a new action is a row there, done
  here (or in `more_keys.rs`, those without a default key), its conditions in `can.rs`; `step_setting` moves the active setting; Ctrl+C/V are
  `Event::Copy`/`Event::Paste` text;
  `App::asked`: a question is open, every one listed there;
  `keys_in_front`, before all: a list, a question or a window (recipes,
  signatures, the report) in front takes the keys (`App::front`), Escape
  closes the window; a new window or question goes there),
  `can.rs` (`App::can`: whether an action can be done now, else why; read by the F1
  window's "Here" and the palette; `what_can_be_done_is_done` tries every one on every
  screen), `keyboard.rs` (the F1 window, where keys are changed: `Window`, `keyboard_in_front`
  takes the key pressed, `InTheWay`, `change_keys` saves and keeps a step for undo; nothing
  moves meanwhile), `palette.rs` (Ctrl+Shift+P: `rank`, `palette_rows`; the last actions in
  `Remembered::actions`, never those of `once`), `more_keys.rs` (the actions without a default
  key; `version_window`),
  `away.rs` (`tell_away`: a scan, a preview or an export over, the window behind:
  `plenka_roll::notify`, if the gear's menu asks for it),
  `quit.rs` (the window closed during a scan or an export: asked, the work
  stopped, then closed; `Leaving`: another roll opened or the window closed with
  changes that cannot be saved, asked),
  `notice.rs` (`error`, `warning`: a tinted box with a "!" mark, for
  every error or warning shown in a panel); `App::fail` (mod.rs) for an
  error the report alone would hide: logged and shown (`in_words.rs`: the common
  ones translated, a device's too: one met often goes in `causes`, as it is written in its crate) in the banner under
  the bar until **Dismiss**; the report (`App::log`) is a window
  (`report_window`), opened from the "?" menu, the banner or a failed
  export's link;
  `selection.rs` (`selected`, the active frame, and `also`, those selected
  with it: `selection()`; clicks as `Click`, `selection_bar`, the sheet's part of the bar,
  as high whatever is selected: `selecting_a_frame_moves_nothing`; `actions`, what is done to frames, the frame view's too, as icons or, without room, a menu;
  `spread` gives the others what changed in the active frame's own
  settings, but `picture` and `angle`; a new action on a frame takes
  `selection()`; `reject_frames`, X: the frame's `reject`, no render;
  `Showing`: all, the kept or the rejected ones: what goes through the frames takes
  `frames_shown`, `follow_showing` keeps the selection among them), `delete.rs` (`discard`, the trash, by `gio` in a Flatpak; frames deleted after a `Modal`: `files::frame_files` sent
  to the system's trash by the `trash` crate, plain removal under
  `cfg(test)`; its `[frames.N]` dropped from both files
  (`RollFile::remove_frame`), a snapshot first; refused while
  `files_busy`; the generation bumped so work in flight, which knows frames
  by their index, is dropped);
  `settings_panel.rs` (its `points.rs`, `curves.rs` and `presets.rs`: the rows of the black
  and white points and of the curve; the presets: `presets_menu`, `lay_preset`, a
  `save()` before and after it: one step for undo, `of_use`: what the film and
  the target take, `Draft`, the window that saves one, `presets_window`; the roll's or the selected frame's settings,
  `Target`: `follow_target` alone sets it, from the selection: the frames' selected, at
  every step, the roll's when none is, or while the
  pipette picks for it (`picks_for_the_roll`; `close_view` then selects none); the panel is amber for a frame;
  `roll_line`, `frame_line`, `several_line` under it, one line
  each (`the_sliders_stay_where_they_are`), then `filter_line`;
  `set_apart`: what makes a frame differ (a turn alone does not), `apart_text`
  in words, the tiles' `Icon::Sliders`; `groups`: folding
  sections with a reset, their `Part`s (`Control::more` under **More…**; `Panel::changed_only`),
  `rows` for the roll and a frame alike, in `lay_out`'s columns, the same for both; `mark`, before
  each name: a dot that resets, an A for automatic (`State`, `Asked`; the name's menu keeps a value);
  a slider double-clicked resets, `roll_mark` under a frame's rail; `default_mark`; `fine_slider`: Shift, and a `rail`
  shorter than the range; each
  the foot of the panel, `setting_help`: the setting the pointer rests on
  (`Foot`, `explained`), else the active one, and its `page` of the guide; a
  new setting is given one there; each
  number's step in `Kind::Number`, for the keys and Ctrl+wheel,
  `wheel_over`; `stepped_keys` for Alt+Left, Right), `export.rs` (the Export step:
  names, `recipe_rows`: a box per recipe (the `export` key); `mark_rows`: the
  roll's signature and border (`Mark`), the files that have them (`files_with`),
  the frames that have their own, given by `mark_menus` (a frame's menu) or, frames selected,
  by the panel (`own_mark_rows`); a list is as wide as the panel lets it, else a long name
  widens the panel for good; the contact sheet, where the
  files go, `other_files_row` (`convert::other_files`, kept unless
  `App::others_window` is answered); `export_button`, at the panel's foot; `Panel::no_recipe`, the last recipe unticked, not saved;
  `export_outcome`, `Made`; `ask_export`, the whole roll; `ask_export_selection`: every frame given to `convert_roll`, those
  not selected without `outputs`, analysed but not rendered; no contact
  sheet), `histogram.rs`
  (`Histogram` of a frame's preview, RGB and luminance, clipping; at the
  top of the side panel, the roll's mean when no frame is selected, F8
  hides it; a click on its corners is J's), `gauges.rs` (over the frame view:
  `clips`, the marks of what is clipped (J, `FrameView::clipping`), made of a
  render's tiles as they are uploaded (`DetailView::clips`, a render without them
  asked again) and of the preview (`Frame::clips`); `readout`, the values under
  the pointer, on `Frame::image`; `densities_at`, the pipette's too),
  `defects.rs` (D: what the infrared cleaning found, drawn once by
  `work::defects` through `Proxy::defects`, a proxy of the mask, whatever the
  zoom, its levels halved without losing a speck),
  `by_hand.rs` (the user's files, `File`, changed outside plenka: every one is
  saved by `App::store`; `come_back`, those changed read again when the window has
  the focus again and nothing waits to be saved; `by_hand_window`, the question
  when both sides changed, once no text is typed nor slider dragged (`asking`): the
  keys that follow would answer it; `catch_up`, before one more is added),
  `library.rs` (what the recipes', signatures' and borders' windows
  share: `Window<T: Thing>` (open, shown, the name typed, the one removed;
  `list`, `drawn`, `put_back`, `afresh`), `Frame`, a modal of a fixed size, `card`, `columns`, `typed`: a name
  taken once its field is left, dropped with a thing removed; `Gone`: the last one removed, put back while the window is open), `recipes.rs` (the recipes' window: added, duplicated, removed,
  edited, saved to `App::recipes_path` on each change that does; the
  tests use the built-in recipes and save none), `borders.rs`
  (`Bordering`: the borders' window), `border.rs` (a border's rows, a recipe's
  ratio, the photograph beside them (`recipe_preview`, `dressed_preview`),
  and `Dress`, painted by the export's `Border::layout` around the frame
  view's picture, which `canvas` then fits as a whole; `keep_center`), `signature.rs`
  (`Signing`: the signatures' window with its live preview; the frames
  seen as `recipe_shown` writes them at the Export step: `paint_tile`,
  `border_shown`, `paint_signature`, a layer by the export's code
  over the render, drawn anew only when its key changes; `dressing_recipes`, those that give
  something, alike ones once; `name_changed`, the roll follows a new name;
  `Frame::light` for the automatic color),
  `new_roll.rs` (`NewRoll`, a window that asks its name and place, `refused` why not;
  `open_folder`: the sheet, or the Scan screen without scans; `dropped`: a
  folder dropped on the window),
  `import.rs` (`Importing`, the window that imports pictures: each `Row` looked at off the
  interface thread (`work::see_pictures`), its verdict given again when `Asked`
  changes; `propose`, the film; saved before, the roll opened again after; it counts in
  `files_busy`),
  `scan/camera.rs` (beside `scan.rs`: a camera in the scanner's place, `Camera`; `Job::Watch`,
  `work::watch`; `App::start_watch`, `App::photographed`, which writes the settings each
  picture needs; `scan/tether.rs`, a camera driven by USB: `Tether` (`Focus`, whether it
  is sharp; `sides`, whether it is parallel; `exposure`, whether the film is well exposed, and the button that sets it, `aiming` then `aimed`; both in a `part` folded once right, but
  never by a dial; `wanted`, the values asked for and not told yet, stepped from; `tether_foot`,
  the last frame and the release, always in sight), `work::tether`, its
  live view in a `Slot`, its pictures joining the roll as those of a folder; `Camera::connect`,
  the simulator in the tests; it counts in `ScanScreen::busy`, but holds the window's closing only while a
  picture is imported, `taking`),
  `renumber.rs` (`Asking`, the window that numbers the frames again, shown in
  their new order; `renumber` does it, `follow_numbers` keeps the
  measurements and the selection; one that fails half-way opens the roll again),
  `protection.rs` (`Protection`: the window that protects, checks and repairs the raw
  scans (`work::parity`, `ParityJob`; `round`: what another roll's sends is dropped);
  `standing`, off the interface thread, looked at again (`look_at_protection`) when scans
  come, go or are renumbered: what changes them calls it; `ScanScreen::held`: no scan
  begins meanwhile; `protection_mark`, the bar's;
  a repair measures the roll again; scans protected as they are only once asked),
  `start.rs` (no roll open: the recent rolls, their `facts` and covers, the first
  frame's preview written to `.plenka/cover.tiff` when the roll closes),
  `views.rs` (`FrameView`; the sheet, the frame and scan views; `frame_view_bar`,
  `look_switch`, `show_menu`), `information.rs` (`Info`: the roll's form, or the selected frames';
  `Part`: the roll's fields in groups, a new one goes there),
  `tests/`.
  The sheet, the roll's and the selected frame's
  settings (edited as `SettingsFile` tables, resolved on every change),
  saved to `plenka.toml`, export. `settings_panel::CONTROLS` lists every
  convert option with a control (kind, group, film it shows for); a new
  option gets a line there (`every_control_is_a_setting` checks the
  keys). Settings the measurement depends on (`REMEASURE`: crop, deskew,
  ice, black, film, ratio, picture) measure the frames again
  (`App::measure`, a `round` drops older results) once the pointer is
  released; for `RECROP` keys alone (crop, ratio, picture: `Work::recrop`)
  with their `Known` lean and borders, the frames shown meanwhile
  (`Frame::remeasuring`). The export uses the frames' measurements when
  current. The `Viewer` keeps its last frames loaded (`KeptFrames`, a
  quarter of the memory free; `Kept::holds`: same scan, mask and lean). A frame's `dirt` (its
  infrared measure, or the export's specks) marks it dusty. The frame view (`frame_view`):
  `App::detail_wanted` asks the `Viewer` for the selected frame on the
  newest analysis, reduced to what the zoom needs (`screen_edge`) or at
  full size once the pointer is released (only the tiles around what is
  seen, `FrameView::seen`, `work::tiles_seen`, `render_parts`; a partial
  `DetailView` has `have`, drawn over `under`, tiles added as it is moved),
  in 2048 px tiles and halved
  levels (egui-wgpu makes no mipmaps: a large texture drawn small
  aliases), sent to the graphics card `UPLOAD_PER_FRAME` bytes a frame,
  coarsest first (`FrameView::uploading`), shown once all are there;
  while it is open, the other frames' previews are deferred until it has
  its render (`view_idle`), then rendered on the same generation (the
  frame's render stays good); the filmstrip (`filmstrip`, views.rs, a
  bottom panel while the view is open) shows them, its tiles drawn and
  menued as the sheet's (`App::tile`, `frame_action`); the scan view draws
  `Proxy::whole` with `Proxy::picture`, the outline edited into the
  frame's `picture` (`--picture`, mm; `crop_loaded` cuts to it first).
  The pipette's `Aim` (black, white, gray; `App::aims`: the film's): gray sets
  `balance` (`gray_at`: `Proxy::scene_of`, `negative::gray_balance`).
  Black and white points (`Kind::Point`: auto, unticked keeps the
  analysis' ends, densities, **Pick**): the pipette (`views::Pick`,
  `start_pick`, `pick_at`) opens the frame view, a click turned back through
  the `Orient` reads `Proxy::sample` (0.3 mm) on the frame's proxy, made
  densities by `density_of` (`densities_at`); a slider (their mean) moves every channel
  alike (`shifted`), also by Ctrl+wheel and the keys (`step_setting`).
  Toning (`Kind::Toning`, `toning_widget`): the toners, then the two tints.
  The curve (`Kind::Curve`, `app/curve.rs`): points added, dragged,
  removed on a graph over the frame's preview histogram
  (`Frame::histogram`; the roll's: their mean); folded until **Graph** (`curves::graph_button`); above it the Preset list
  (`curve_presets`: `curve::NAMES`, then `App::curves`), Save…, Remove
  (`App::store` to `App::curves_path`; none in the tests).
  Cropping (`app/crop.rs`, `CropTool`): on the positive alone (`App::cropping`, `start_crop`,
  C: `ViewRequest::whole` renders the whole
  scan, `DetailView::whole`): the picture kept in mm of the straightened
  scan, shown through the render's `Orient` (`to_shown`/`to_scan`), the
  outline held to the ratio (`rects::resized_keeping`), a guide drawn
  (`Overlay`: thirds, golden ratio, `spiral_points`, diagonals, grid; O,
  Shift+O; remembered); the picture turned (`--angle`, always the frame's,
  `App::set_angle`) by a drag outside the outline (`Gesture::Turn`) or a
  level line (`Gesture::Level`, `level_angle`; **Draw a level line** or
  Ctrl+drag): the whole render is unturned and drawn turned on the screen
  (`paint_detail`'s `bend`, `crop::paint_bent`), the outline fitted live
  (`CropState::picture_at`); the crop's panel (`crop_panel`, in the side panel in place of the
  settings: ratio list of film formats and `RATIOS`, custom W:H, the frame's,
  a button gives it to the roll; Angle, Guide, Reset crop, which drops the
  angle too). The Negative view (`scan_view`, `crop_shown`) only shows.
  Its **Perspective** section (`perspective_rows`): sliders as the picture is
  shown (`tilts_shown`, `stretch_shown`; the file has the scan's axes), Straighten by
  itself and Verticals only (`put_upright`, on the preview, written as numbers), Draw lines (P,
  `edit_lines`, a place of its own in the keymap, `LINES`: Delete is theirs,
  not the frames'). They are kept in the frame's `perspective-lines`
  (`PERSPECTIVE_LINES`, not a flag, never read by the rendering). The image is
  bent on the screen by a mesh (`Bend`, `paint_bent`).
  The pictures' background (`views::Backdrop`: middle gray, sRGB 119, by
  default; black, white; F9, the **Show** menus' squares; remembered): a mat
  around the pictures only, the rest is the theme's: `canvas`'s `mat`
  (`rects::mat_margin` of air around the image), the ring's tiles, the
  sheet's and filmstrip's cells (`Backdrop::cell`: the same selected or
  not, a ring says it).
  Masks (M, `app/zones.rs`, `ZoneTool` in `FrameView::zones`; `masking()`):
  the side panel then shows `zones_panel` for the settings, `zone_keys` replaces
  `setting_keys` (Delete is the mask's). `Shown` leads from the screen to mm of
  the scan (picture, angle, `Orient`; checked against `Loaded::place`);
  `OnPicture::grabs` tells `canvas` which drags are the tool's; `drawn` and
  `dragged` are pure. The tint (`paint_tint`) is `Zone::weights` in a texture,
  made again only when the area changes; shown while a slider of the
  mask's **Tones** is held (`toning`), hidden for the others. Always the active frame's `zone`
  (`set_zones`), a `save()` around each gesture: a step for undo. Copied as
  `masks = […]`, placed from the picture's center as it is shown
  (`Shown::lifted`, `laid`: a frame turned otherwise has it at the same place).
  The brush (`painting`, `paint_strokes`): in hand until Escape, on the chosen
  mask or a new one; Escape goes through `put_zone_down` (a shape under way is
  dropped, a stroke kept), `put_down` ends every gesture; the path simplified (`zone::simplified`), refused past
  `MAX_POINTS` (the settings would no longer parse); `Zoom::keep_clicks`: no
  double-click zoom meanwhile; the area tinted while in hand (O: `bare`).
  A render is drawn over its `work::Span` (what it covers of the picture, from
  `Proxy::covered`), and the bar shows nothing that comes and goes with the
  renders (`rendering_mark`, over the picture): else the image jumps at each
  change (`the_image_stays_still_while_painting`, `the_bar_keeps_its_height…`).
  Retouching (S, `app/retouch.rs`, `RetouchTool`; `retouching()`): built as
  the masks, `retouch_panel` and `retouch_keys`; always the active frame's
  `retouch` (`ALONE`, `NOT_COPIED`). A stroke is laid when the button is
  released, its source searched on the scan the `Viewer` has at full size
  (`Viewer::loaded`, a `Weak` to it), else on the preview. A tool taken up
  leaves the others: `leave_tools`.
  Printing (T, `app/print.rs`, `PrintTool`; `printing()`): the active frame's
  `exposure` and `contrast` as an enlarger's stops and a paper's grade
  (`plenka_filmscan::print`); no setting of its own. `App::easel` is the frame under
  the enlarger, the roll's settings its 0 (none on a slide, nor unanalysed; no grade
  on color); `expose` writes. A test strip (`Strip`, `strip_view`, in place of the
  picture as the ring) is made around what the frame has, and stays when one of its
  prints is taken (`taken`); its tiles are `work::ring`'s (`Tiles::Strip`, a part of
  the picture each), from the scan the `Viewer` has, made again when `Asked` differs,
  not at each analysis. `App::stops` (`Stops`, remembered): EV or stops, for the
  variants (`ring_easel`: B&W) and the masks (`local_exposure`; kept in EV).
  One tool in hand at a time: `FrameView::tool` (`Tool`: crop, masks, retouch,
  print, ring, compare, pipette; `has`, `App::toggle`); a new one goes there.
  From the Negative view a tool shows the positive (`show_positive`); another
  step puts it down (`put_tools_down`).
  `App::on_frame_alone`: the crop, the masks, the retouching and the print are the
  frame's alone; `step_header` says so, with **Done**.
  Before/after (A; held, `FrameView::peek`): `FrameView::before`, what the view showed (`on_screen`:
  the render, or the preview) when the first change came (`keep_before`,
  from `App::changed`), drawn left of a split you drag; textures shared,
  nothing rendered again (each render carries its `work::Orient`, mirror
  and quarter turns: the before is drawn turned to the after's); cleared on another frame or when the view closes.
  Variants (G, `Tool::Ring`, `ring.rs`): the frame's preview among variants (`App::ring_mode`:
  always the tone on B&W, `is_bw`; `Ring::mode` is the one chosen on color), `Mode::Color`
  (six of `balance`, `ring::moved`, a step in stops made luminance-neutral)
  or `Mode::Tone` (eight of exposure and contrast, `TONES`, around
  `App::number`'s values), rendered from its `Proxy` by `work::ring`
  (`Msg::RingTile`, a newer key stops it); a click writes each key it
  changes, always the frame's own.
  eframe's storage keeps `Remembered`: recent rolls (the Recent menu),
  the scan's `Choices`, the background, the crop's guide, the language, the
  theme, the interface's size, the sheet's. The side panel's width
  (`PANEL`) and the groups folded are in egui's own memory, kept too: what the
  panel holds must fit its narrowest, in French too (the shots `narrow*`), else
  it widens for good. Started without a folder, it shows the Scan
  screen.
  `known.rs` (`Known`, in `Remembered`): the cameras, lenses, films… of the rolls
  opened, by roll (learnt when one is opened or saved, so that a name corrected
  goes), offered under the field that has the keyboard (`information.rs`, `Offer`).
  The information (rows, no `egui::Grid`: it keeps its widths and would widen a
  panel made narrower) edits `roll.toml` through `roll::RollFile`
  (`toml_edit`: comments, order and untouched values kept).
- **`scan.rs`:** the Scan screen (`controls`: five steps, `step` the one to do
  now, alone in the accent; without a roll, the first alone; `foot`, pinned under them:
  the Scan button, the progress, how it ended): `work::scan_preview` then
  `work::scan_frames` (both on `scanning::preview`/`scan_batch`) into
  the roll open (`set_folder`, from `App::open`: no folder of its own; a
  batch under way keeps its `running` prefix) through an `Opener` (`work::usb_scanner`, or a scripted scanner in the tests:
  `a_roll_scanned_from_the_interface`); `scanner_row`: which scanner, shown when
  there are several (`Lister`, none in the tests); `can`: what it can do
  (`device::Can`), the only choices offered and sent, the others kept for another scanner;
  `ejector`: the holder given back at any time at rest, by the scanner to be used;
  `without_preview`: the holder's pictures at their known places (FS4000US), a drawing in the preview's place; the frames go to the preview's (`on`);
  areas edited by hand in mm
  of the scanner's axes, on the preview turned (`turned`, in `Choices`, on the screen
  only: `rects::to_shown`, `to_scan`); `takes`: size
  and time in words, by `scanning::frame_makes` and `Paces` (in `Remembered`: what
  the batches took on this scanner with these settings); `doubts`: the frames to
  look at, by detection's `Fit` and their size; `stale`: a preview for another film; the
  holder's black level and the format written to `plenka.toml`. Each
  frame is sent as written (`Msg::FrameScanned`): a batch's first opens
  the roll (an open roll takes the keys in memory, not reopened), the
  others join it (`App::add_frame`, measured alone), so previews are
  converted while the scan goes on (`frames_join_the_roll_as_they_are_scanned`).
  `scan/preview.rs`: the holder's preview, seen turned, its frames edited (`preview_ui`).
- **`look.rs`:** the colors and sizes of both themes (`set`): grays for what is
  chosen, amber (`accent`, `own`) only for the main action, the active frame and
  a frame's own settings; `over`: the colors laid on pictures; `TIGHT`, `GAP`,
  `WIDE`, `CORNER`, `TEXT`, `SMALL`: no other sizes. Its tests hold the contrasts
  (4.5:1 text, 3:1 what is used): a new color goes there with its check.
- **`icons.rs`:** the painted icons (`Icon`), their `button`, named on hover,
  and `labelled`, an icon before a text.
- **`question.rs`:** `ask`, for every question asked over the window: `safe`
  answers first, the first with the focus, `danger` ones apart in the errors'
  color; Enter never loses anything.
- **`widgets.rs`:** painted pieces the panels share: `segmented`
  choices, `focus_ring`, `section_header`, `heading`, `checkbox` (never
  `ui.checkbox`: outlined),
  `primary_button`, `accent`.
- **`rects.rs`:** `canvas` (zoom and pan of an image; a main-button drag
  it `grabs` is left to the caller) and `Editor` (rectangles in mm moved,
  resized, drawn), shared by the Scan screen and the scan view; the
  geometry (`moved`, `resized`, `drawn`, `clamp`; `to_shown`, `to_scan`: a
  rectangle through an `Orient`, the crop's too) is in pure, tested functions.
- kittest checks that every widget has an accessible name: label sliders
  and combo boxes with `labelled_by`. Its label queries skip a widget
  that labels another (a frame's own checkbox): find it with
  `By::new().label(..).include_labels()`.
- **Translation** (`i18n.rs`): every text shown goes through `tr!("English
  {}", v)` (a literal) or `i18n::t` (a table's text, listed in that
  module's `texts()`); the English is the key of its line in
  `plenka-gui/i18n/fr.toml`. `every_text_has_its_french` reads the
  sources: a text added or changed needs its French, and a French line
  no longer used fails too. Never translate what is written to
  `plenka.toml`/`roll.toml` (keys, values such as "auto") nor the report's
  lines. The tests run in English (`i18n::system` gives English under
  `cfg(test)`); `shots` takes each picture in both languages.
- Text drawn must be in egui's fonts (no "↺", no arrows "←↑", no "−": a
  test panics on a missing glyph; hover texts are not drawn in tests, so
  check those by eye).
- **The keyboard's focus** (Tab): `widgets::focus_ring` rings whatever has it,
  once a frame; it takes Enter, Space and the arrows (`keymap::count`), the
  other keys still act, unless a text is typed (`text_edit_focused`).
- **Keys:** a slider gives the keyboard back after a drag
  (`pointer_slider`), else egui gives it the arrows; not after a click, which is its
  number's, to be typed. Every `DragValue` and `Slider` takes `typed_number`: a comma is a point. `canvas` (rects.rs)
  takes the zooms (`Act::ZoomToggle`…) and Space+drag itself.
- **Tests:** `app/tests/`, a file by theme (`steps`, `crop`, `export`…), what
  they share in its `mod.rs`. `egui_kittest` runs the app without a window (`settle`
  steps it until the work is done). `a_frame_gets_its_own_exposure`
  clicks through the settings. `shots` (ignored) renders the window with
  wgpu to `target/plenka-gui-shots/{en,fr}/*.png`, without a compositor. It uses
  the roll in `PLENKA_GUI_ROLL`, else a synthetic one:
  `PLENKA_GUI_ROLL=dir cargo test --release -p plenka-gui shots -- --ignored --test-threads=1`
  (one at a time: the language is the program's).
  `perspective_shot` (ignored) makes the guide's picture of the perspective
  (`book/PHOTOS.md`). Look at these PNGs after a change to the interface.
- **Sliders** go through `slider()` (`SliderClamping::Edits`). egui's
  default rounds a value to the step when it is drawn, which counts as a
  change and would write a setting nobody set.
- **Logo:** `assets/logo.svg`; `plenka-gui/assets/logo-256.png` (the window icon,
  `main.rs`), `book/theme/favicon.{svg,png}` and the books'
  `images/logo.svg` are made from it (`magick -background none`).
- On a locked screen the compositor stops asking for frames: the window
  then does not repaint, which is not a bug.
