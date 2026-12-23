#!/usr/bin/env python3
"""List what a program sends a "host based" Epson scanner (Perfection V600).

Reads a usbmon capture (pcapng, Linux: link type 220) and prints one line per
command of the scanner's bulk pipe, with its parameters and replies; the
ESC 03 status polls are left out. docs/v600.md explains the commands.

Usage: python3 -I usbseq.py [options] file.pcapng
  --device N       USB device address (default: the one with most bulk bytes)
  --scans          only the summary of each scan, checked against docs/v600.md
  --raw DIR        write each 16-bit film scan's data to DIR, missing bytes as
                   zeros, for the test captured_scans of plenka-drivers
  --replay DIR     write each film pass, commands and replies, to DIR for the test
                   captured_passes of plenka-drivers; the bytes the capture lost
                   are those of the line before
  --firmware OUT   write the firmware the capture uploads to OUT. It belongs
                   to Epson: keep it to yourself, never commit it
"""
import argparse
import collections
import os
import signal
import struct
import sys

LINKTYPE_USB_LINUX_MMAPPED = 220


def urbs(path):
    """(time, type, transfer, endpoint, device, real length, data) of each URB."""
    with open(path, 'rb') as f:
        order, links, start = '<', [], None
        while True:
            head = f.read(8)
            if len(head) < 8:
                return
            kind = struct.unpack(order + 'I', head[:4])[0]
            if kind == 0x0A0D0D0A:  # section header: its magic gives the byte order
                magic = f.read(4)
                order = '<' if magic == b'\x4d\x3c\x2b\x1a' else '>'
                f.read(struct.unpack(order + 'I', head[4:])[0] - 12)
                links = []
                continue
            body = f.read(struct.unpack(order + 'I', head[4:])[0] - 8)[:-4]
            if kind == 1:
                links.append(struct.unpack(order + 'H', body[:2])[0])
            if kind != 6:
                continue
            link, _, _, cap, _ = struct.unpack(order + '5I', body[:20])
            if links[link] != LINKTYPE_USB_LINUX_MMAPPED:
                sys.exit(f'{path}: link type {links[link]}, not usbmon (220)')
            p = body[20:20 + cap]
            ty, xfer, ep, dev = struct.unpack('4B', p[8:12])
            sec, usec, _, length, n = struct.unpack('<qiiII', p[16:40])
            t = sec + usec / 1e6
            start = t if start is None else start
            yield t - start, chr(ty), xfer, ep, dev, length, p[64:64 + n]


def transfers(path, device):
    """The bulk data in order: (time, sent by the host, real length, data)."""
    rows, sizes = [], collections.Counter()
    for t, ty, xfer, ep, dev, length, data in urbs(path):
        inward = bool(ep & 0x80)
        # The data is in the submission on the way out, in the completion in.
        if xfer == 3 and data and ty == ('C' if inward else 'S'):
            sizes[dev] += len(data)
            rows.append((t, dev, not inward, length, data))
    if not rows:
        sys.exit(f'{path}: no bulk transfer')
    device = device or sizes.most_common(1)[0][0]
    return [(t, out, n, d) for t, dev, out, n, d in rows if dev == device]


def commands(rows):
    """[time, command, [(sent, real length, data)]], without status polls."""
    out, polling = [], False
    for t, sent, n, d in rows:
        if sent and d == b'\x1b\x03':
            polling = True
            continue
        if polling and not sent and n == 2:
            polling = False
            continue
        polling = False
        if sent and len(d) == 2 and d[0] in (0x1B, 0x1E) and not pending(out):
            out.append([t, d, []])
        elif out:
            out[-1][2].append((sent, n, d))
    return out


def pending(out):
    """Is the last command still waiting for its parameters?"""
    if not out or out[-1][1] != b'\x1e\x84':
        return False
    sent = [d for s, _, d in out[-1][2] if s]
    return bool(sent) and sum(map(len, sent[1:])) < int.from_bytes(sent[0][5:8], 'little')


def print_commands(cmds):
    last, same = None, 0
    for t, c, parts in cmds:
        text = c.hex()
        for sent, n, d in parts[:6]:
            cut = f' (captured {len(d)})' if len(d) < n else ''
            text += f" {'>' if sent else '<'}{n}:{d[:44].hex()}{cut}"
        if len(parts) > 6:
            text += f' ... {len(parts)} transfers'
        if text == last:
            same += 1
            continue
        if same:
            print(f'           + {same} the same')
        last, same = text, 0
        print(f'{t:10.3f} {text}')


def u16(b, i):
    return int.from_bytes(b[i:i + 2], 'little')


def print_scans(cmds):
    scan = None
    for t, c, parts in cmds:
        sent = [d for s, _, d in parts if s]
        if c == b'\x1e\x57' and sent:
            xres, yres, x, y, w, h = struct.unpack('<6I', sent[0][:24])
            b = sent[0]
            print(f'\n{t:8.1f} s  {xres}x{yres} dpi, offset {x},{y}, size {w}x{h}, color {b[24]:#04x}, '
                  f'{b[25]} bits, option {b[26]}, block {b[28]} lines, gamma {b[29]}, film {b[37]}')
            scan = (yres, y, h, b[24], b[26])
            moves, window = [], None
        elif scan and c == b'\x1e\x01' and sent and len(sent[0]) == 12:
            moves.append(int.from_bytes(sent[0][:4], 'little'))
        elif scan and c == b'\x1e\x41' and sent:
            window = [u16(sent[0], i) for i in (0, 2, 4)]
        elif scan and c == b'\x1e\x47' and window and window[2] > 1000:
            yres, y, h, color, option = scan
            got = sum(len(d) for s, _, d in parts if not s)
            real = sum(n for s, n, d in parts if not s)
            print(f'            window {window[0]}-{window[1]}, {window[2]} lines (+{window[2] - h}); '
                  f'moves {moves}; {real} bytes, {real - got} not captured')
            if option and yres >= 1600:
                step = yres // 1600
                want = [y // step - 349, window[2] // step + 32]
                print(f'            formulas give {want}: {"agree" if moves[-2:] == want else "DIFFER"}')


def write_raw(cmds, folder):
    os.makedirs(folder, exist_ok=True)
    scan = window = None
    for t, c, parts in cmds:
        sent = [d for s, _, d in parts if s]
        if c == b'\x1e\x57' and sent:
            scan = sent[0]
        elif c == b'\x1e\x41' and sent:
            window = [u16(sent[0], i) for i in (0, 2, 4)]
        elif c == b'\x1e\x47' and scan and window and window[2] > 1000 and scan[25] == 16:
            data = b''.join(d + bytes(n - len(d)) for s, n, d in parts if not s)
            first, last, lines = window
            # The infrared pass counts its block lines in one channel.
            block = scan[28] // (1 if scan[24] == 0x13 else 3)
            blocks = -(-lines // block)
            width = (len(data) - 8 * blocks) // lines // 6
            xres, yres = struct.unpack('<2I', scan[:8])
            name = f'{int(t)}-{xres}-{yres}-{first}-{width}-{block}.raw'
            # Rewritten on purpose: made from the capture each time.
            with open(os.path.join(folder, name), 'wb') as f:
                f.write(data)
            print(name, len(data))


def whole(parts, row):
    """The replies of a read, what the capture lost taken a line before."""
    out = bytearray()
    for sent, n, d in parts:
        if not sent:
            out += d
            for _ in range(n - len(d)):
                out.append(out[-row])
    return bytes(out)


def write_replay(cmds, folder):
    os.makedirs(folder, exist_ok=True)
    starts = [i for i, (_, c, _) in enumerate(cmds) if c == b'\x1e\x57']
    for k, start in enumerate(starts):
        first = [d for s, _, d in cmds[start][2] if s][0]
        yres = struct.unpack('<I', first[4:8])[0]
        if first[26] not in (1, 3) or yres not in (400, 1600, 3200, 6400):
            continue
        # From the three gamma tables sent before.
        i = max(i for i in range(start) if cmds[i][1] == b'\x1e\x84') - 2
        window, film, out = None, False, []
        while i < len(cmds) and not (film and out[-1][0] == b'\x47'):
            _, c, parts = cmds[i]
            sent = b''.join(d for s, _, d in parts if s)
            if c == b'\x1e\x41':
                window = sent
                film = sent[11] & 0x80 != 0
            if c == b'\x1e\x47':
                row = (u16(window, 2) - u16(window, 0)) * 3 * (1 if window[8] == 1 else 2) // (2 if film and window[10] == 4 else 1)
                reply = whole(parts, row)
            else:
                reply = b''.join(d for s, _, d in parts if not s)[1 if sent else 0:]
            out.append((c[1:], sent, reply))
            i += 1
        name = f'{int(cmds[start][0]):04}-{yres:04}-{"infrared" if first[26] == 3 else "visible"}.replay'
        # Rewritten on purpose: made from the capture each time.
        with open(os.path.join(folder, name), 'wb') as f:
            for x in out:
                for part in x:
                    f.write(struct.pack('<I', len(part)) + part)
        print(name, len(out), 'commands')


def firmware(cmds):
    for _, c, parts in cmds:
        sent = [d for s, _, d in parts if s]
        if c == b'\x1b\x06' and len(sent) >= 3 and len(sent[0]) == 4:
            body = b''.join(sent[1:])
            size = 65536
            return body[:size], body[size:size + 1]
    sys.exit('no firmware upload in this capture (start it before the scanner is switched on)')


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument('file')
    a.add_argument('--device', type=int)
    a.add_argument('--scans', action='store_true')
    a.add_argument('--raw', metavar='DIR')
    a.add_argument('--replay', metavar='DIR')
    a.add_argument('--firmware', metavar='OUT')
    a = a.parse_args()
    cmds = commands(transfers(a.file, a.device))
    if a.firmware:
        data, check = firmware(cmds)
        if len(data) != 65536 or len(check) != 1:
            sys.exit(f'incomplete firmware: {len(data)} bytes')
        # Not overwritten: "x" fails if the file is there.
        with open(a.firmware, 'xb') as f:
            f.write(data)
        total = sum(data) & 0xFF
        print(f'{os.path.basename(a.firmware)}: {len(data)} bytes, sum {total:#04x}, checksum sent {check[0]:#04x}')
    elif a.raw:
        write_raw(cmds, a.raw)
    elif a.replay:
        write_replay(cmds, a.replay)
    elif a.scans:
        print_scans(cmds)
    else:
        print_commands(cmds)


if __name__ == '__main__':
    if hasattr(signal, 'SIGPIPE'):
        signal.signal(signal.SIGPIPE, signal.SIG_DFL)  # quiet under `| head`
    main()
