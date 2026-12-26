# Roll information: roll.toml

What you know about the roll goes in an optional `roll.toml` next to the
scans (or a file given with `--roll`). The interface's
[Information tab](information.md) edits it; it can be written by hand too.

Every field is optional. `[frames.N]` (N = the number at the end of the
scan's name) adds or replaces fields for one frame, and its note and
details are printed under that frame on the contact sheet.

```toml
lang        = "en"                       # contact sheet labels: "en" (default) or "fr"
number      = "2026-014"                 # negative number, as title
description = "Summer holidays at home"
location    = "Ardèche"
author      = "…"
shot        = "2026-07-12 / 2026-07-20"
format      = "135 half frame"
camera      = "Olympus Pen F"
lenses      = ["F.Zuiko 38 mm f/1.8", "G.Zuiko 25 mm f/4"]
filters     = ["yellow", "orange"]
film        = "Ilford HP5+"
ei          = 400
developer   = "Rodinal"
dilution    = "1+50"
time        = "11 min"
temperature = "20 °C"
agitation   = "10 s / min"
developed   = 2026-08-02
lab         = "…"
note        = "…"

[frames.12]
note     = "The cow, at dusk"
lens     = "F.Zuiko 38 mm f/1.8"
filters  = ["orange"]                    # [] = no filter
aperture = "f/2.8"
speed    = "1/30"
location = "Col de l'Escrinet"           # also: camera, ei, shot
```

A frame gets the roll's lens or filter only when the roll lists one; with
several, say which in `[frames.N]`.

## In the positives

The same information goes into each positive (TIFF, JPEG, DNG) as XMP,
which Lightroom, darktable, digiKam or exiftool read, with or without a
contact sheet:

- title: number / frame;
- description: the description and the frame's note;
- creator: the author;
- keywords: the film and the format;
- location, camera, lens, aperture, shutter speed, and the EI as ISO;
- shooting date, when `shot` is a single date.

The film, filters and development go in plenka's own XMP namespace.

What a camera would write goes in as EXIF too, for the viewers and phone
galleries that read nothing else: camera, lens, aperture, shutter speed, ISO,
author, description, and the date when `shot` is a whole day (EXIF then
shows it at midnight). In a DNG the camera is in the XMP alone: raw converters
choose their color profile by the EXIF one.
