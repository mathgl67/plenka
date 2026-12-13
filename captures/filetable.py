#!/usr/bin/env python3
"""Fill the file table of each README.md under captures/.

Between the lines `<!-- files -->` and `<!-- /files -->`, writes one row per
file of the folder (and its subfolders): size, image geometry read from the
TIFF/PNG header, and the description given in the README's `<!-- desc ... -->`
block (lines `glob: text`, first match wins).

Usage: python3 -I filetable.py   (from anywhere; works on the folder it is in)
"""
import fnmatch
import os
import re
import struct

ROOT = os.path.dirname(os.path.abspath(__file__))


def tiff_info(path):
    with open(path, 'rb') as f:
        head = f.read(8)
        e = '<' if head[:2] == b'II' else '>'
        f.seek(struct.unpack(e + 'I', head[4:8])[0])
        n = struct.unpack(e + 'H', f.read(2))[0]
        ents = f.read(12 * n)
        t = {}
        for i in range(n):
            tag, ty, c, v = struct.unpack(e + 'HHI4s', ents[12 * i:12 * i + 12])
            if ty == 3 and c <= 2:
                t[tag] = struct.unpack(e + 'H', v[:2])[0]
            elif ty == 4 and c == 1:
                t[tag] = struct.unpack(e + 'I', v)[0]
            elif ty == 5:
                pos = f.tell()
                f.seek(struct.unpack(e + 'I', v)[0])
                a, b = struct.unpack(e + 'II', f.read(8))
                f.seek(pos)
                t[tag] = a / b if b else 0
            elif ty == 3:
                pos = f.tell()
                f.seek(struct.unpack(e + 'I', v)[0])
                t[tag] = struct.unpack(e + 'H', f.read(2))[0]
                f.seek(pos)
    spp = t.get(277, 1)
    kind = {1: 'gray', 3: 'RGB', 4: 'RGB+IR'}.get(spp, f'{spp} ch')
    dpi = t.get(282)
    return f"{t.get(256)} x {t.get(257)}, {kind} {t.get(258)}-bit" + (f", {dpi:.0f} dpi" if dpi else '')


def png_info(path):
    with open(path, 'rb') as f:
        d = f.read(26)
    w, h, depth, ct = struct.unpack('>IIBB', d[16:26])
    return f"{w} x {h}, {({0: 'gray', 2: 'RGB', 6: 'RGBA', 4: 'gray+alpha', 3: 'palette'}).get(ct, ct)} {depth}-bit PNG"


def size(n):
    for unit in ('B', 'KB', 'MB', 'GB'):
        if n < 1024 or unit == 'GB':
            return f"{n:.0f} {unit}" if unit == 'B' else f"{n:.1f} {unit}"
        n /= 1024


def info(path):
    low = path.lower()
    try:
        if low.endswith(('.tif', '.tiff')):
            return tiff_info(path)
        if low.endswith('.png'):
            return png_info(path)
    except Exception as err:  # noqa: BLE001
        return f'unreadable header ({err})'
    return ''


def fill(readme):
    folder = os.path.dirname(readme)
    text = open(readme).read()
    if '<!-- files -->' not in text:
        return
    m = re.search(r'<!-- desc\n(.*?)-->', text, re.S)
    desc = []
    if m:
        for line in m.group(1).strip().splitlines():
            pat, _, d = line.partition(':')
            desc.append((pat.strip(), d.strip()))
    rows = ['| File | Size | Image | Content |', '|---|---|---|---|']
    for dirpath, dirs, files in os.walk(folder):
        dirs.sort()
        if dirpath != folder and os.path.exists(os.path.join(dirpath, 'README.md')):
            dirs.clear()
            continue
        for name in sorted(files):
            if name == 'README.md':
                continue
            rel = os.path.relpath(os.path.join(dirpath, name), folder)
            d = next((t for p, t in desc if fnmatch.fnmatch(rel, p)), '')
            full = os.path.join(dirpath, name)
            rows.append(f"| `{rel}` | {size(os.path.getsize(full))} | {info(full)} | {d} |")
    table = '\n'.join(rows)
    text = re.sub(r'<!-- files -->.*?<!-- /files -->', lambda _: f'<!-- files -->\n{table}\n<!-- /files -->', text, flags=re.S)
    open(readme, 'w').write(text)
    print('filled', os.path.relpath(readme, ROOT), len(rows) - 2, 'files')


for dirpath, _, files in os.walk(ROOT):
    if 'README.md' in files:
        fill(os.path.join(dirpath, 'README.md'))
