# Getting your scanner supported

plenka talks to a scanner the way its maker's own program does. For a model
it does not know yet, a recording of what a program that works says to the
scanner while it scans is what lets plenka learn it. Epson's Perfection V600,
a flatbed, and Canon's FS4000US, a film scanner, were added this way.

If your scanner is already in the list of [Test your scanner](testing.md),
follow that page instead: it is shorter.

This page explains how to make these recordings and send them. You need
no programming knowledge: you install a free program, Wireshark, which
records what goes through the USB cable, and you scan as you always do.
Count about an hour. The recordings change nothing on your computer or
your scanner.

**Which kind is yours?** The recordings to make are not the same:

- a **flatbed** has a glass: the film lies on it in a holder, and you draw
  the crop you want anywhere on the preview;
- a **film scanner** has no glass: it takes a strip or slides in, often in a
  holder that it moves by itself, and scans one picture at a time.

## 1. First, open an issue

Some models only need a line added to plenka, and no recording. Before
you spend an hour on it, ask:

1. Find your scanner's USB identifier. It is two groups of four
   characters, the first being the maker's: `04b8` for Epson, `04a9` for
   Canon, `07b3` for Plustek:
   - with plenka: run `plenka list`, which prints for example
     `04b8:013a@2  bus 3 addr 8  unknown (EPSON Scanner)`;
   - on Linux without plenka: `lsusb`, the line with the maker's name
     ("Seiko Epson" for Epson);
   - on Windows without plenka: Device Manager, the scanner (under
     "Imaging devices"), Properties → Details → Hardware Ids:
     `VID_04B8&PID_013A` gives `04b8:013a`.
2. Open an issue at <https://github.com/mathgl67/plenka/issues/new/choose>
   with the template "A new scanner": your model, its identifier, whether it
   is a flatbed or a film scanner, your computer's system.

plenka drives scanners by USB only: if yours also has a SCSI or FireWire
socket, use the USB one, for the recordings too.

The answer will say whether recordings are needed. If they are, go on.

## 2. Before recording

- **A program that works with your scanner** on this computer; the rest of
  the page calls it "the scanning program".
  - Epson: Epson Scan or Epson Scan 2 on Windows; Epson Scan 2 on Linux
    (download it from Epson's support site for your model, with its
    "non-free plugin" if the site offers one). VueScan recordings help too,
    as a second source.
  - Another maker: its own program if it still runs. Those of older film
    scanners often do not on a recent system: VueScan alone is enough, as it
    was for the FS4000US.
- **On Windows, if you installed WinUSB for plenka with Zadig**, the scanning
  program no longer sees the scanner. Give it back its driver: Device
  Manager, the scanner, Uninstall device, tick "Delete the driver
  software", then unplug the scanner and plug it in again.
- **A strip of color negatives** in the 35 mm film holder, the one you
  use. Six frames are best, so that the top and the bottom of the holder
  are used. Choose pictures easy to tell from one another.
- **A film scanner in good order.** Scan the whole strip once without
  recording, and look at the pictures: a holder that slips or sticks gives
  recordings that mislead. If it does, say so in the issue first.
- **Close the other scanning programs.** Only one program can use the
  scanner at a time.
- **A folder** for the recordings, for example `scanner-captures` on your
  desktop.

## 3. Recording on Windows

**Install once.**

1. Download Wireshark from <https://www.wireshark.org/download.html>
   (Windows x64 Installer) and run it.
2. In the installer, on the "Packet Capture" page you may leave Npcap
   as it is; on the **USB Capture** page, tick **Install USBPcap**.
3. Restart the computer when the installer asks.

**For each recording.**

1. Open Wireshark. Its first screen lists interfaces: those named
   `USBPcap1`, `USBPcap2`… are your computer's USB ports, in groups.
2. Click the small gear left of `USBPcap1`. A window lists the devices
   of that group. If your scanner is not there, close it and try
   `USBPcap2`, and so on.
3. In the window of the group that has the scanner:
   - untick **Capture from all devices connected**, and tick the scanner
     alone, so that nothing else is recorded (your keyboard, for example);
   - tick **Capture from newly connected devices**: some scanners restart
     while the program sets them up;
   - set **Snapshot length** and **Capture buffer length** to the highest
     value offered (at least 1048576);
   - click **Start**. Wireshark now shows a line for each message.
4. Do what the list in section 6 asks with the scanning program.
5. Wait about 10 seconds after the scanner has stopped moving and gone
   quiet, then click the red square (Stop) in Wireshark.
6. **File → Save As**, in your folder, type "pcapng", named after the
   list: `a1-cold-start.pcapng`.

USBPcap has not been tried with plenka's tools yet: make the first
recording (A1 or F1), send it alone, and wait for the answer before the others.

## 4. Recording on Linux, with Wireshark's window

**Install once.** In a terminal, copy these lines:

```sh
# Fedora
sudo dnf install wireshark
sudo usermod -aG wireshark,usbmon $USER

# Debian, Ubuntu (answer "Yes" when asked whether non-superusers may capture)
sudo apt install wireshark tshark
sudo usermod -aG wireshark $USER
```

Log out and in again, so that the last line counts.

**Each time you start the computer**, before recording:

```sh
sudo modprobe usbmon
# Debian, Ubuntu only:
sudo setfacl -m u:$USER:r /dev/usbmon*
```

**For each recording.**

1. Plug the scanner in and switch it on, then run `lsusb` in a terminal.
   Its line reads for example `Bus 003 Device 008: ID 04b8:013a Seiko
   Epson Corp.`: note the bus (`3`) and the device (`8`).
2. Open Wireshark and double-click **usbmon3** (the bus's number). It
   records everything on that bus.
3. Do what the list in section 6 asks with the scanning program.
4. Wait about 10 seconds after the scanner has stopped moving and gone
   quiet, then click the red square (Stop).
5. **Keep only the scanner.** Run `lsusb` again: the device number
   changes when the scanner is plugged in or restarts. In the filter bar
   at the top of Wireshark, type `usb.device_address == 8` (your
   number) and press Enter. If the number changed during the recording,
   keep both: `usb.device_address == 7 || usb.device_address == 8`.
   Not sure which it is? **Statistics → Conversations**, tab USB: the
   scanner is the device with by far the most bytes.
6. **File → Export Specified Packets**, choose **All packets** and
   **Displayed**, type "pcapng", named after the list:
   `a1-cold-start.pcapng`. Do not send the unfiltered recording: it holds
   everything on the bus, a keyboard's keys included.

## 5. Recording on Linux, on the command line

The same, without Wireshark's window: install and prepare as in
section 4, then for each recording, in a terminal, with the bus and the
device `lsusb` gives:

```sh
dumpcap -i usbmon3 -B 64 -w all.pcapng
```

Do what the list asks, wait 10 seconds once the scanner is quiet, and
stop with <kbd>Ctrl</kbd>+<kbd>C</kbd>. Then keep the scanner's messages
only, named after the list, and delete the whole recording:

```sh
tshark -r all.pcapng -Y 'usb.device_address == 8' -w a1-cold-start.pcapng
rm all.pcapng
```

On Linux a single transfer is kept up to 245,760 bytes, whatever the
options: the system's limit. That was enough for the V600; Windows'
USBPcap keeps them whole.

## 6. What to record

One file per line of the list for your kind of scanner. Before each one,
start the recording; after it, stop and save.

For each file, write in a text file `notes.txt`: the program and its
version, the resolution, which picture or where the crop was, the film, the
holder, anything unusual (a noise, an error). Save the scanned images as
48-bit TIFF (16-bit for grayscale) in the same folder: they are compared
with what plenka reads.

### A flatbed

All but the first start from the same **reference scan**, and change one
thing only, so that each difference is seen:

> In the scanning program, professional mode, film holder, color negative,
> 48-bit color, every correction off (Digital ICE, dust removal,
> sharpening, color restoration, backlight correction). A preview, then a
> crop of one 35 mm frame in the middle of the holder, scanned at
> 3200 dpi (or the highest your scanner offers for film, if lower).

**A. Movement**

- **A1** Cold start: the scanner's power cable unplugged for 10 seconds;
  start the recording, plug it in, switch it on, open the scanning program,
  a preview, close the program.
- **A2** The reference scan.
- **A3** A2 again, nothing changed.
- **A4** A2 with the crop at the very top of the holder's film area.
- **A5** A2 with the crop at the very bottom.
- **A6** A2 with the crop moved sideways only (another strip of the
  holder).
- **A7** A2 with a crop twice as tall (two frames).
- **A8** A2 with a crop twice as wide.
- **A9** A2, cancelled halfway with the program's Cancel button.
- **A10** The whole film area at 300 dpi.

**B. Resolutions:** A2 at each of 400, 800, 1200, 1600, 2400, 4800 and
6400 dpi, those your scanner offers. Name them `b-400dpi.pcapng`…

**C. Films**

- **C1** A2 as positive film (slides).
- **C2** A2 in 16-bit grayscale.
- **C3** A2 with the holder empty.
- **C4** A2 with Digital ICE on.

**D. If you have time:** a small crop of a document on the glass at 300
and at 1200 dpi (holder out, the white mat back in the lid).

**If time is short:** A1 to A9, C3, C4 and the resolution you use most.

### A film scanner

Here the crop hardly matters: the scanner goes to a picture and reads it.
What plenka has to learn is where each picture is, the focus, the light, the
infrared and the holders. The **reference scan**:

> In the scanning program, color negative, 48-bit color, every correction off
> (infrared cleaning, dust removal, sharpening, color restoration), focus on
> automatic. The first picture of the strip, whole, at 2000 dpi or the
> nearest your scanner offers.

Between two recordings, take the holder out with the program's eject command
and put it in again, unless the line says otherwise: each one then starts
from the same place.

**F. Movement and holders**

- **F1** Cold start: the scanner switched off, the holder out; start the
  recording, switch it on, open the scanning program, put the holder in when
  the scanner is quiet, preview the first picture, eject the holder, close
  the program.
- **F2** A preview of the first picture, then the reference scan.
- **F3** The reference scan again, without a preview.
- **F4** A preview of every picture of the strip, one by one, in order from
  the first to the last. If the program only previews them all at once, do
  that and note it.
- **F5** The last picture, scanned as the reference.
- **F6** There and back: a preview of the last picture, of the first, then of
  the last again. Compare the two previews of the last one: if they do not
  show the same part of the film, the holder slips. Note it, and do not go on
  scanning backwards.
- **F7** The reference scan, cancelled halfway with the program's Cancel
  button, then the holder ejected.

**G. Light and infrared**

- **G1** The reference scan with infrared cleaning on (Digital ICE, FARE,
  "Infrared clean"…), if your scanner has it.
- **G2** The same on the last picture.
- **G3** The holder **without film**, infrared on: the first picture scanned
  three times in a row, the first time just after the scanner is switched on.
  It shows the lamp warming up, and whether it lights evenly.
- **G4** The reference scan as positive film (slides), then in 16-bit
  grayscale: one file each, `g4-positive.pcapng` and `g4-gray.pcapng`.

**H. Resolutions:** the reference scan at the lowest, at the highest and at
one or two between, those your scanner offers. Name them
`h-4000dpi.pcapng`…

**I. Each other holder you have** (mounted slides, APS, panoramic): with film
or slides in it, a preview of every picture in order, then a scan of the first
and of the last with infrared on; then a preview of the first with the holder
empty. Name them after the holder: `i-slides.pcapng`, `i-slides-empty.pcapng`.

**If time is short:** F1 to F6, G1 and G3, and the slide holder if you have
one.

## 7. Safety

- Never unplug the scanner or switch it off while its carriage or its
  holder moves.
- Never pull on a holder the scanner has taken in, nor hold it back: eject
  it from the program. If it does not come out, switch the scanner off and
  on, and see its manual.
- If the scanner makes a noise it does not usually make, switch it off.
- Record the scanner alone, or keep only its messages as shown above:
  a recording of the whole USB bus holds what other devices sent, a
  keyboard's keys included.

## 8. Sending

1. Compress the folder (recordings, `notes.txt`, images) into one zip
   file.
2. Put it on a file sharing service (Google Drive, Dropbox, WeTransfer…)
   and make a link.
3. In your issue, write that the recordings are ready. **Do not attach
   them to the issue and do not post the link there:** the recordings hold
   sometimes your scanner's firmware, which belongs to its maker, and
   issues are public.
   The answer will tell you where to send the link privately.

## 9. A Windows program on a Linux computer

This is how the V600 and the FS4000US were recorded. If the scanning program
exists only for Windows and you use Linux, Windows can run in a virtual machine
(virt-manager with KVM), with the scanner given to it: in the virtual
machine's settings, **Add Hardware → USB Host Device**, the
scanner. Install the scanning program in Windows, and record on Linux, as in
section 4 or 5: Linux sees every message the virtual machine sends to
the scanner. The scanner's device number changes when the virtual
machine takes it and when it gives it back: run `lsusb` while Windows
has it.
