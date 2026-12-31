# Test your scanner

plenka knows more scanners than its author owns. If yours is in the table
below, a test of about half an hour tells whether it works, or what is
missing. You need no special knowledge: you scan one strip of film, then
send back one or two files.

> [!WARNING]
> Stay by the scanner during the test. If it makes a noise it does not
> usually make, switch it off, and say so in your answer.

## What is wanted for your scanner

| Your scanner | What to test |
|---|---|
| **Perfection 1650**, **1650 Photo** | Steps 1 to 6, with a strip of 35 mm film or slides, at **1600** dpi. Say whether the film lamp is in the lid (the Photo model) or was bought separately |
| **Perfection 1640SU**, **1660**, **2400**, **2450**, **3200 Photo**, **Expression 1600** | Steps 1 to 6. If plenka refuses the scanner at the preview, that is an answer too: go straight to step 5: the report says what we need |
| **Perfection 4870**, **4990 Photo**, **GT-X970** | Steps 1 to 6 with a color negative, **Infrared cleaning** ticked. On the 4990, if you can, once more with **Film on** set to **Glass** |
| **Expression 1680**, **10000XL**, **11000XL**, **12000XL** | Steps 1 to 6, with the transparency unit (the lamp for film) mounted |
| **Plustek OpticFilm 135**, **135i**, **8200i** | Steps 1 to 6, after reading [what is particular to them](scanners.md#the-plustek-opticfilm-scanners). **Infrared cleaning** ticked on the 135i and the 8200i, unticked on the 135 |
| **Canon CanoScan FS4000US** | Slides, mounted or in a strip: only negatives were tried, in color and in black and white |
| **Perfection V600** | Nothing is needed: it works. A real slide, or a frame at 1600 or 6400 dpi, would still be welcome |
| **Perfection V700**, **V750**, **V800**, **V850** | Nothing: they are tested |

Your scanner is not in the table? See [Getting your scanner
supported](new-scanner.md).

## 1. Install plenka

1. Take the [nightly
   version](https://github.com/mathgl67/plenka/releases/tag/nightly): the
   latest, which knows these scanners.
2. Follow [Installing](install.md#give-plenka-the-scanner) for your
   system, so that plenka may use the scanner. On Windows, Epson's program
   no longer sees the scanner afterwards; the same page tells how to go
   back.

## 2. Get ready

1. Quit Epson Scan, VueScan and any other scanning program.
2. Take the white document mat out of the lid, if yours has one: it hides
   the lamp for film.
3. Put a strip of film in the holder, the holder on the glass, and close
   the lid. Take pictures you do not mind showing.
4. Switch the scanner on and wait until its light stops blinking.

## 3. Preview

1. Start plenka (`plenka-gui`). It opens on **Scan**.
2. Click **New roll…**, in the middle: name it `scanner-test` and put it on
   your desktop, for example.
3. Choose your **Film**. Leave **Format** on `auto`.
4. Click **Preview**.

![The Scan screen after a preview](images/scan.webp)
*After the preview: the film in its holder, and a numbered outline on each
frame.*

**You should see** your film, with an outline on each frame. If the film is
there but an outline is missing or wrong, draw it with the mouse and go on.
If a message in red comes instead, or nothing within three minutes, go to
step 5.

## 4. Scan one frame

1. Keep one outline only: click each of the others and press
   <kbd>Delete</kbd>.
2. Set **Resolution** to **1600**.
3. Untick **Infrared cleaning**, unless the table above wants it ticked: on a
   scanner without infrared, plenka would refuse to scan.
4. Click **Scan 1 frame**, and wait: a few minutes.

**You should see** your picture, as a positive, on the sheet. Is it
sharp, whole, with colors that make sense? They need not be perfect.

## 5. Save the report

Do it now, before you close plenka, whether all went well or not.

1. At the foot of the left column, click **?**, then **Report for
   support…**.
2. Save the file `plenka-report.txt` in your test folder.
3. Wait for the message **Report written**. With a scanner that no longer
   answers, it may take a few minutes.

![The ? menu](images/help-menu.webp)
*Report for support, in the ? menu.*

The report holds plenka's version, your system, what the scanner answered
and the errors. It has no picture in it, and nothing is sent by itself. It
names the folders you opened: read it before you send it, it is plain
text.

## 6. Send it

Send to the person who gave you this page, by e-mail or as you usually
write to each other:

- **`plenka-report.txt`**;
- from your test folder, **`preview.tiff`** and **`01.tiff`**, if they are
  there (and `01-ir.tiff`, with infrared cleaning). They are large: use a
  file sharing service (WeTransfer, Google Drive…);
- your answers to these questions:
  1. Which scanner is it, exactly as written on it?
  2. Which film did you scan?
  3. Did it make an unusual noise, or stop?
  4. Is the picture right? If not, what is wrong with it?

Nobody gave you this page? [Open an
issue](https://github.com/mathgl67/plenka/issues/new?template=test-report.md)
instead. Issues are public: attach the report, but not a picture you want
to keep to yourself.

Thank you: your test is what lets this scanner be marked as working, for
everyone who has one.
