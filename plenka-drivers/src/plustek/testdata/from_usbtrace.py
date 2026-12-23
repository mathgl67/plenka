#!/usr/bin/env python3
# SPDX-License-Identifier: LGPL-2.1-or-later
# Copyright (C) 2026 mathgl67
"""Shorten a recording of optiscan135 (captures/*/usb.log, MIT, (c) 2026
sasha_nordiclab) to what the tests replay:

    python3 -I from_usbtrace.py .../2026-12-06-usbtrace-3600 > session.txt
    python3 -I from_usbtrace.py .../135i-schabert68/logs/usb-...-open.log > ...

A recording is a folder, or a log alone (the tables' data is then not known).

One transfer a line, its time (ms) first:
    O value index data       control OUT
    I value index data xN T  control IN, N times the same, the last at T
    B length data            bulk OUT (the data of the motor tables only)
    D length xN T            bulk IN; with xN, N read requests of that length
                             (their control OUT 0082 included), the last at T
    S byte                   interrupt byte (08 where the recording lacks it)
Left out: the SPI flash requests (008b, 008a but for the gpio)."""
import re
import sys
from pathlib import Path

log = Path(sys.argv[1])
tables = None
if log.is_dir():
    tables = sorted((log / "bulk-out").iterdir())
    log = log / "usb.log"
ctl = re.compile(r"t=(\S+) CTL (IN|OUT) rt=\w+ rq=\w+ val=(\w+) idx=(\w+) len=\d+ ret=0 data=(\w*)")
bulk = re.compile(r"t=(\S+) BULK (IN|OUT) pipe=(\d) len=(\d+) ret=0")
out = []  # [time, kind, fields, count, last time]
for line in log.read_text().splitlines():
    if m := ctl.match(line):
        t, way, value, index, data = float(m[1]) * 1000, m[2], m[3], m[4], m[5]
        if value[2:] == "8b" or (value[2:] == "8a" and index != "26fe"):
            continue
        item = [t, "I" if way == "IN" else "O", [value, index, data], 1, t]
        if way == "IN" and out and out[-1][1:3] == item[1:3]:
            out[-1][3] += 1
            out[-1][4] = t
        else:
            out.append(item)
    elif m := re.search(r"NOTE interrupt byte (\w\w)", line):
        out[-1][2] = [m[1]]
    elif m := bulk.match(line):
        t, n = float(m[1]) * 1000, int(m[4])
        if m[3] == "3":
            out.append([t, "S", ["08"], 1, t])
        elif m[2] == "OUT":
            data = tables.pop(0).read_bytes() if tables else b""
            assert len(data) in (0, n)
            motor = n == 512 and out[-1][1] != "B"
            out.append([t, "B", [str(n), data.hex() if motor else ""], 1, t])
        elif out[-1][1] == "D":
            out[-1][2] = [str(int(out[-1][2][0]) + n)]
        else:
            out.append([t, "D", [str(n)], 1, t])
# The read requests of the pass, one after the other.
short = []
for item in out:
    if (item[1] == "D" and len(short) > 1 and short[-1][1] == "O" and short[-2][1:3] == item[1:3]):
        short.pop()
        short[-1][3] += 1
        short[-1][4] = item[4]
    else:
        short.append(item)
for t, kind, fields, n, last in short:
    print(f"{t:.1f}", kind, *[f for f in fields if f], *([f"x{n}", f"{last:.1f}"] if n > 1 else []))
