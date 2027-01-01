# Supported scanners

plenka is tested on the **Epson Perfection V850 Pro**, with its film
holders.

| Scanner | USB ID | Status |
|---|---|---|
| Perfection V850 Pro | `04b8:0151` | tested |
| Perfection V800 Photo | `04b8:0151` | the same scanner as the V850 for software; should work as is |
| Perfection V700 Photo / V750 Pro | `04b8:012c` | tested on a V700 by a user: slides and color negatives, infrared included; the V750 Pro has the same ID |
| Perfection V600 Photo | `04b8:013a` | experimental: film in the holder; color negatives with infrared and B&W tried on a scanner; see [its firmware](#the-perfection-v600) |
| Perfection 4990 Photo, 4870 Photo, GT-X970 | `04b8:012a`, `0128`, `0135` | untested: the same commands as the V850 (FS, Digital ICE); film on the glass only where the scanner reports a second film area (the 4990 does) |
| Expression 1680 / 1680 Pro | `04b8:010e` | untested; older than the V850: if it lacks the FS commands, `plenka info` says so and gives its ESC/I level; no infrared |
| Perfection 1650 / 1650 Photo | `04b8:0110` | untested, but it speaks the V850's commands: 35 mm strips and slides (the film area is 48 mm wide), no infrared; scan at 1600 dpi, its own resolution |
| Perfection 1640SU, 1660, 2400, 2450, 3200 Photo, Expression 1600 | `04b8:010a`, `011e`, `011b`, `0112`, `011c`, `0107` | untested; whether they have the commands plenka needs is not known: if not, plenka says so and scans nothing; no infrared |
| Expression 10000XL, 11000XL, 12000XL | `04b8:0129`, `014b`, `015b` | untested: the same commands as the V850; film with the optional transparency unit, no infrared |
| Plustek OpticFilm 135 | `07b3:1422` | experimental, never tried by plenka on a scanner: see [the OpticFilm scanners](#the-plustek-opticfilm-scanners); no infrared |
| Plustek OpticFilm 135i | `07b3:1436` | the same; with infrared |
| Plustek OpticFilm 8200i SE, 8200i Ai | `07b3:1825` | the same; with infrared, one frame at a time |
| Plustek OpticFilm 8300i | `07b3:181f` | the same; with infrared, one frame at a time |
| Canon CanoScan FS4000US | `04a9:3042` | experimental: negatives scanned by USB, in color with their infrared and in black and white: see [its particulars](#the-canon-canoscan-fs4000us) |

Other Epson models are known to the code (`plenka models`) but untested.
If you own one, a report is welcome: [Test your scanner](testing.md) says
what to do, step by step.
A model plenka does not know at all can be added from recordings of
a program that drives it, the maker's or VueScan: see [Getting your scanner supported](new-scanner.md).

## The Perfection V600

The V600 forgets its firmware when it is switched off: the program that
scans sends it. It belongs to Epson, so plenka does not come with it. Give
it once:

```sh
plenka dev v600 --firmware v600-firmware.bin
```

plenka checks the file, keeps it in your [configuration
folder](files.md#configuration) and sends it from then on, from the
interface too. The only known way to get the file is to take it out of a
USB capture of VueScan or Epson Scan started with the scanner just switched
on: `captures/usbseq.py --firmware` in the sources does it.

| With the V600 | |
|---|---|
| **Tried on a scanner** | color negatives with infrared and B&W, at 2400 and 3200 dpi, in the 35 mm and 120 holders, from the interface too |
| **Checked against USB captures of Epson Scan only** | slides, 1600 and 6400 dpi |
| **Not supported yet** | documents on the glass (reflective scans) |

The scanner reads at 1600, 3200 or 6400 dpi, and plenka reduces the image to
what you ask:

- up to 1600 dpi is the fastest;
- above 3200 takes about three times longer than 3200, and shows little more
  detail;
- the infrared pass is always read at 3200 dpi: with it, a lower resolution is
  not faster.

Take the document mat out of the lid.

> [!WARNING]
> The V600's motor is driven by plenka itself, and this is new: stay by the
> scanner, and switch it off at any unusual noise.

## The Plustek OpticFilm scanners

The commands of these four scanners come from
[OptiScan 135](https://github.com/sasha-nordiclab/optiscan135). plenka was
checked against its recordings and against a simulated scanner, not on a
real one yet.

> [!WARNING]
> plenka drives the motor of these scanners itself. Stay by the scanner,
> and switch it off at any unusual noise.

| | Resolutions read | Infrared |
|---|---|---|
| OpticFilm 135 | 300, 3600 dpi | none: use [`--dust`](dust.md) |
| OpticFilm 135i | 600, 1200, 3600, 7200 dpi | read at 3600 dpi |
| OpticFilm 8200i | 600, 1200, 2400, 3600, 7200 dpi | read at 600, 1200 or 3600 dpi |
| OpticFilm 8300i | 1200, 3600 dpi | read at 1200 or 3600 dpi |

Any other resolution is read at one of these and reduced.

**OpticFilm 135 and 135i.** plenka asks for the film holder when it needs
it: put it at the slot, or push it in, as the message says. The scanner
draws it in and keeps it. The whole holder is scanned in one pass, and the
frames are cut from it: the first frame takes long, the next ones come at
once. The pass is kept in memory, about 1.1 GB at 3600 dpi, more with
infrared. At 7200 dpi the 135i takes about 9 minutes and 4.6 GB of memory:
on Linux, plenka refuses if there is not enough. When you are done, **Eject
the holder** on the Scan screen, or `plenka eject`, gives it back.

**Infrared cleaning** is grayed on the 135, and at 7200 dpi on the others.

**OpticFilm 8200i and 8300i.** Push the holder by hand to the frame you want, then
preview and scan that frame; move the holder and preview again for the
next one.

Above 600 dpi, the 8200i exposes a dense frame longer, up to almost 7 times,
for less noise in its dark parts. plenka chooses how long from the preview, and
brings the frame back to the level of the others; the scan takes that much
longer.

If plenka says that the carriage of an 8300i is not at home, switch the scanner
off, wait 30 seconds and switch it on again.

## The Canon CanoScan FS4000US

plenka drives it by USB, not by SCSI, with the holder for a strip of six
pictures or the one for four mounted slides: push it in before the
preview, the scanner draws it in. **Eject the holder** on the Scan screen, or `plenka eject`, gives it back.

> [!WARNING]
> On an old scanner, the holder can slip when it moves back from the last
> pictures to the first ones: plenka says that the scanner lost it, or the
> pictures are off. VueScan has the same trouble. Unplug the scanner, then:
>
> - look at the two metal springs at the top of the rail: they press the holder
>   on the toothed wheel that moves it. If they are slack, tighten them gently;
> - take off the fibres wound round that wheel.
>
> Then push the holder in again.

- No preview is needed: **Without a preview** on the Scan screen (`--pictures 1-6`)
  takes the six pictures at their places, whole; untick those not to scan. The
  holder then only moves forward: better if it slips. After a preview, eject
  the holder and push it in again before the scan: the frames found are kept.
- It reads 500, 1000, 2000 and 4000 dpi; any other resolution is read at the
  next one and reduced.
- Do not touch the holder while it scans: moved between a picture and its
  infrared, the dust cannot be cleaned. plenka then says so, and the picture is
  to be scanned again.
- A panoramic picture (24 x 65 mm, an XPan's) fits in one of the holder's three
  openings: under pictures 1 and 2, 3 and 4, or 5 and 6, never across the bars between
  them. The preview finds it, with a thin black line across its middle, which
  the scan does not have; with the **xpan** format, the preview reads what is
  under that line too, a little longer. If the picture is not found, or without a
  preview, choose the **xpan** format, or tick **1+2**, **3+4** or **5+6** (`--pictures 1+2`). The scanner sees one
  picture at a time, so plenka reads it in two or three pieces that overlap and puts them
  together: count two to three times the time of a picture.
  Without a preview the whole opening is scanned: crop its empty end by hand.
- Its lamp warms up before the pictures, until its light is steady: two to three
  minutes from cold, and less than one after each infrared pass, which cools it.
  Without this wait, one end of a picture would be up to 10 % darker.
- Its USB is slow: count a minute and a half for the preview, and at 2000 dpi
  four minutes for a picture with its infrared. At 4000 dpi, count nine and a
  half: the grain is finer, with little more detail than at 2000.
- Stop a scan with plenka's own button or Ctrl+C, once. Killed in the middle, plenka can
  leave the scanner without an answer: switch it off and on.
- Four mounted slides are scanned in the slide holder: put them in with their long
  side along the holder, the scanner sees no more than 25 mm across. Choose the film
  **Slide**: **Without a preview** then takes the four places (`--pictures 1-4`). This
  holder was tried empty, not with slides yet.
